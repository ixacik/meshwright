//! Closed, horizontal sections sampled from a pure XYZ function. Both fixed and
//! adaptive sampling lower to the exact same polygon loft as JSON.
use super::{Args, Parser, Result, Value, adaptive, curves, number, scalar};
use crate::language::Bindings;
use glam::DVec3;
use rayon::prelude::*;

pub(in crate::language) fn parametric(p: &mut Parser<'_>) -> Result<Value> {
    // A bare function identifier makes the callback's dependencies traceable
    // by the incremental evaluator as well as by pick.
    let f = p
        .tokens
        .get(1)
        .filter(|s| {
            crate::language::identifier(s) && p.tokens.get(2).is_some_and(|t| t == "," || t == ")")
        })
        .ok_or("parametric needs a bare fn name as its first argument")?;
    let function = p
        .components
        .get(f)
        .filter(|f| f.value)
        .ok_or_else(|| format!("parametric expected a defined fn, got {f}"))?;
    let mut args = p.args(&[
        "fn",
        "u",
        "v",
        "tolerance",
        "turn",
        "lod_error",
        "args",
        "wrap",
    ])?;
    if args.remove("wrap").is_some_and(|s| s != "u") {
        return Err("parametric closes u only. Use panel for an open grid".into());
    }
    let params = &function.params;
    let extras = match args.remove("args") {
        None => vec![],
        Some(Value::Array(x)) => x,
        _ => return Err("parametric args must be an array".into()),
    };
    if params.len() != 2 + extras.len() {
        return Err(format!(
            "parametric expects {f}(u,v,...) with remaining arguments passed in args=[...]"
        ));
    }
    let u = args.remove("u").unwrap_or(Value::from(16));
    let v = args.remove("v").unwrap_or(Value::from(8));
    let tolerance = args.remove("tolerance");
    if tolerance.is_none() && args.contains_key("turn") {
        return Err("parametric turn requires tolerance".into());
    }
    let us = adaptive::knots(&u)?;
    let vs = adaptive::knots(&v)?;
    bounds(us.len(), vs.len())?;
    let mut frame: Args = params[2..].iter().cloned().zip(extras).collect();
    frame.insert(params[0].clone(), Value::Null);
    frame.insert(params[1].clone(), Value::Null);
    let trace = p.functions.surface.as_ref();
    let mut axes = None;
    let rows = if let Some(tol) = tolerance {
        let turn = args.remove("turn").unwrap_or(Value::from(45));
        p.functions.cache.sampling(|| {
            adaptive::evaluate(
                true,
                false,
                &[u, v, tol, turn],
                trace.map(|_| axes.get_or_insert_with(Default::default)),
                |u, v| {
                    frame[&params[0]] = number(u)?;
                    frame[&params[1]] = number(v)?;
                    curves::invoke(p, f, function, 0, Bindings::Named(&frame))
                },
            )
        })
    } else {
        fixed_grid(p, f, function, &frame, &us, &vs)
    }
    .map_err(|e| format!("parametric {f}: {e}"))?;
    let rows = rows.as_array().unwrap();
    bounds(rows[0].as_array().unwrap().len(), rows.len())?;
    let mut sections = Vec::with_capacity(rows.len());
    let mut prev = f32::NEG_INFINITY;
    let mut samples = Vec::new();
    for (j, row) in rows.iter().enumerate() {
        let points = row
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                let a = p
                    .as_array()
                    .filter(|a| a.len() == 3)
                    .ok_or_else(|| format!("parametric {f} must return [x,y,z]"))?;
                Ok(DVec3::new(scalar(&a[0])?, scalar(&a[1])?, scalar(&a[2])?))
            })
            .collect::<Result<Vec<_>>>()?;
        let start = points[0];
        let span = points.iter().map(|q| q.distance(start)).fold(0., f64::max);
        let eps = 1e-9 * span.max(1.);
        if start.distance(*points.last().unwrap()) > eps {
            return Err(format!(
                "parametric {f} row {j}: u endpoints must coincide, got {} and {}",
                start,
                points.last().unwrap()
            ));
        }
        if points.iter().any(|q| (q.y - start.y).abs() > eps) || start.y as f32 <= prev {
            return Err(format!(
                "parametric {f} row {j}: Y must be constant within each row and increase with v"
            ));
        }
        prev = start.y as f32;
        if trace.is_some() {
            samples.extend(
                points[..points.len() - 1]
                    .iter()
                    .map(|q| glam::Vec3::new(q.x as f32, prev, q.z as f32)),
            );
        }
        let section = points[..points.len() - 1]
            .iter()
            .map(|p| Ok(Value::Array(vec![number(p.x)?, number(p.z)?])))
            .collect::<Result<Vec<_>>>()?;
        sections.push(Value::Array(vec![number(start.y)?, Value::Array(section)]));
    }
    if let Some(slot) = trace {
        let (u, v) = axes.unwrap_or((us, vs));
        slot.replace(Some(crate::language::provenance::Samples {
            function: f.clone(),
            u,
            v,
            points: samples,
        }));
    }
    let mut obj = Args::new();
    obj.insert("sections".into(), Value::Array(sections));
    obj.insert("smooth".into(), Value::Bool(false));
    if let Some(errors) = args.remove("lod_error") {
        obj.insert("lod_error".into(), errors);
    }
    Ok(Value::Object(obj))
}

fn bounds(u: usize, v: usize) -> Result<()> {
    if !(4..=257).contains(&u) || !(2..=128).contains(&v) {
        return Err(format!(
            "parametric needs 3..256 u intervals and 2..128 v rows, got {} intervals and {v} rows. Reduce seeds or loosen tolerance/turn",
            u - 1
        ));
    }
    Ok(())
}

// Evaluate each ring against the same immutable environment. Worker-local
// caches never cross a ring, so the exact accounting and order of errors are
// independent of scheduling. Bounded batches avoid queueing a whole surface
// when a single bad input would exhaust the expansion budget.
fn fixed_grid(
    parser: &Parser<'_>,
    name: &str,
    function: &crate::language::Template,
    frame: &Args,
    us: &[f64],
    vs: &[f64],
) -> Result<Value> {
    let (vars, components) = (parser.vars, parser.components);
    let evaluate = |&v: &f64| {
        let budget = curves::Budget::default();
        let p = Parser {
            functions: &budget,
            vars,
            components,
            calls: 0,
            bindings: None,
            tokens: &[],
        };
        let row = budget.cache.sampling(|| {
            let mut row = Vec::with_capacity(us.len());
            let mut local = Args::new();
            local.insert(function.params[1].clone(), number(v)?);
            local.insert(function.params[0].clone(), Value::Null);
            for &u in us {
                local[&function.params[0]] = number(u)?;
                let bindings = Bindings::Locals(&local, &Bindings::Named(frame));
                let point = curves::invoke(&p, name, function, 0, bindings)
                    .map_err(|e| format!("at ({u}, {v}): {e}"))?;
                if point
                    .as_array()
                    .is_none_or(|a| a.len() != 3 || !a.iter().all(Value::is_number))
                {
                    return Err(format!("at ({u}, {v}): expected [x,y,z]"));
                }
                row.push(point);
            }
            Ok(Value::Array(row))
        })?;
        Ok::<_, String>((
            row,
            budget.calls.get(),
            budget.values.get(),
            budget.query_points.get(),
        ))
    };
    let mut rows = Vec::with_capacity(vs.len());
    let budget = parser.functions;
    for batch in vs.chunks(12) {
        let computed: Vec<_> = if us.len() * vs.len() >= 1024 {
            batch.par_iter().map(evaluate).collect()
        } else {
            batch.iter().map(evaluate).collect()
        };
        for result in computed {
            let (row, calls, values, queries) = result?;
            if budget.calls.get() + calls > 2_097_152 || budget.values.get() + values > 8_388_608 {
                return Err(
                    "function expansion or output limit exceeded. Reduce surface sampling".into(),
                );
            }
            budget.query(queries)?;
            budget.calls.set(budget.calls.get() + calls);
            budget.values.set(budget.values.get() + values);
            rows.push(row);
        }
    }
    Ok(Value::Array(rows))
}
