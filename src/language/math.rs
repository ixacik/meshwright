//! Pure bounded numerical expressions. Generated values lower to ordinary JSON.
use super::{Args, Parser, Result, Value, curves, number, scalar};
mod adaptive;
pub(super) mod cache;
mod geometry;
mod parametric;
pub(super) use parametric::parametric;

pub(super) fn binary(a: &Value, op: &str, b: &Value) -> Result<Value> {
    let apply = |x: &Value, y: &Value| {
        let (x, y) = (scalar(x)?, scalar(y)?);
        number(match op {
            "+" => x + y,
            "-" => x - y,
            "*" => x * y,
            _ => x / y,
        })
    };
    let (a1, b1) = (a.as_array(), b.as_array());
    if a1.is_none() && b1.is_none() {
        return apply(a, b);
    }
    let n = a1.or(b1).unwrap().len();
    if !(2..=4).contains(&n) || b1.is_some_and(|v| v.len() != n) {
        return Err("expected vectors of equal length (2–4)".into());
    }
    (0..n)
        .map(|i| apply(a1.map_or(a, |v| &v[i]), b1.map_or(b, |v| &v[i])))
        .collect::<Result<Vec<_>>>()
        .map(Value::Array)
}

fn callback(name: &str) -> bool {
    matches!(
        name,
        "sample"
            | "grid_sample"
            | "path_sample"
            | "fair_sample"
            | "fair_knots"
            | "fair_grid_knots"
            | "fair_grid"
            | "derivative"
            | "surface_normal"
            | "solve_root"
    )
}
pub(super) fn known(name: &str) -> bool {
    callback(name)
        || geometry::known(name)
        || matches!(
            name,
            "mix"
                | "pow"
                | "gauss"
                | "exp"
                | "floor"
                | "ceil"
                | "round"
                | "sign"
                | "smoothstep"
                | "pchip"
                | "interp"
        )
}
pub(super) fn evaluate(p: &mut Parser<'_>, name: &str, depth: usize) -> Result<Value> {
    p.expect("(")?;
    // A dense sampled skin may reference the same station table at every vertex.
    // Avoid deep cloning that table into the ordinary expression argument list.
    if matches!(name, "interp" | "pchip") && p.tokens.get(1).is_some_and(|t| t == ",") {
        let key = p.next()?;
        let rows = p
            .bindings
            .and_then(|m| m.get(key))
            .or_else(|| p.vars.get(key))
            .ok_or_else(|| format!("unknown station table {key}"))?;
        p.expect(",")?;
        let x = scalar(&p.expr(0, depth + 1)?)?;
        let column = if p.eat(",") {
            p.expr(0, depth + 1)?.as_u64().ok_or("invalid column")? as usize
        } else {
            1
        };
        p.expect(")")?;
        if p.bindings.is_none_or(|m| m.get(key).is_none()) {
            return p.functions.cache.station(rows, column, x, name == "pchip");
        }
        return interpolate(&stations(rows, column)?, x, name == "pchip");
    }
    if geometry::known(name) {
        return geometry::evaluate(p, name, depth);
    }
    let func = if callback(name) {
        let f = p.name()?;
        p.expect(",")?;
        Some(f)
    } else {
        None
    };
    let mut args = Vec::new();
    while !p.eat(")") {
        args.push(p.expr(0, depth + 1)?);
        if !p.eat(",") {
            p.expect(")")?;
            break;
        }
    }
    if let Some(f) = func {
        let grid = matches!(name, "grid_sample" | "fair_grid" | "fair_grid_knots");
        let adaptive = matches!(
            name,
            "fair_knots" | "fair_grid_knots" | "fair_sample" | "fair_grid"
        );
        let dim = if grid || name == "surface_normal" {
            2
        } else {
            1
        };
        let function = p
            .components
            .get(f)
            .filter(|f| f.value)
            .ok_or_else(|| format!("expected a defined fn, got {f}"))?;
        let n = if grid && adaptive {
            4
        } else if matches!(name, "grid_sample" | "derivative" | "solve_root") {
            2
        } else {
            3
        };
        if function.params.len() < dim
            || args.len() < n
            || !(function.params.len() - function.defaults.len()..=function.params.len())
                .contains(&(args.len() - n + dim))
        {
            return Err(format!(
                "expected {n} controls and remaining parameters for {f}({})",
                function.params.join(", ")
            ));
        }
        let params = &function.params;
        let mut bindings = function.defaults.clone();
        bindings.extend(params[dim..].iter().cloned().zip(args.drain(n..)));
        if adaptive || matches!(name, "derivative" | "surface_normal" | "solve_root") {
            let mut at = |u: f64, v: f64| {
                bindings.insert(params[0].clone(), number(u)?);
                if dim == 2 {
                    bindings.insert(params[1].clone(), number(v)?);
                }
                curves::invoke(p, f, function, depth, super::Bindings::Named(&bindings))
            };
            if adaptive {
                return p.functions.cache.sampling(|| {
                    adaptive::evaluate(grid, name.ends_with("_knots"), &args, None, at)
                });
            }
            let (a, b) = (scalar(&args[0])?, scalar(&args[1])?);
            return match name {
                "solve_root" => bisect(a, b, |x| scalar(&at(x, 0.)?)),
                "surface_normal" => geometry::normal(a, b, scalar(&args[2])?, at),
                _ => {
                    if b <= 0. || a - b == a + b {
                        return Err("use a positive resolvable step".into());
                    }
                    let delta = binary(&at(a + b, 0.)?, "-", &at(a - b, 0.)?)?;
                    binary(&delta, "/", &number(2. * b)?)
                }
            };
        }
        let intervals = |i: usize| {
            args[i]
                .as_u64()
                .filter(|n| (1..=65535).contains(n))
                .map(|n| n as usize)
                .ok_or("expected 1..65535 intervals")
        };
        let (a, b, nu, nv) = if grid {
            (0., 1., intervals(0)?, intervals(1)?)
        } else {
            (scalar(&args[0])?, scalar(&args[1])?, intervals(2)?, 0)
        };
        if (nu + 1) * (nv + 1) > 150_000 {
            return Err("grid exceeds 150000 samples".into());
        }
        // Divide before multiplying so an integral stride stays exact when
        // sampled parameters serve as indices (e.g. 15/22*22 rounds down).
        let step = (b - a) / nu as f64;
        return p.functions.cache.sampling(|| {
            let mut rows = Vec::with_capacity(nv + 1);
            for j in 0..=nv {
                if grid {
                    bindings.insert(params[1].clone(), number(j as f64 / nv as f64)?);
                }
                let mut row = Vec::with_capacity(nu + 1);
                bindings.insert(params[0].clone(), Value::Null);
                let columns = nu + usize::from(name != "path_sample");
                for i in 0..columns {
                    let u = if i == nu { b } else { a + step * i as f64 };
                    bindings[&params[0]] = number(u)?;
                    row.push(
                        curves::invoke(p, f, function, depth, super::Bindings::Named(&bindings))
                            .map_err(|e| format!("at sample [{j},{i}]: {e}"))?,
                    );
                }
                if !grid {
                    return Ok(Value::Array(row));
                }
                rows.push(Value::Array(row));
            }
            Ok(Value::Array(rows))
        });
    }
    match (name, args.as_slice()) {
        ("mix", [a, b, t]) => binary(a, "+", &binary(&binary(b, "-", a)?, "*", t)?),
        ("pow", [a, b]) => number(scalar(a)?.powf(scalar(b)?)),
        ("gauss", [position, center, width]) => {
            let offset = binary(position, "-", center)?;
            let sigma = width
                .as_array()
                .map_or_else(|| std::slice::from_ref(width), Vec::as_slice);
            if sigma.iter().any(|v| v.as_f64().is_none_or(|x| x <= 0.)) {
                return Err("positive Gaussian widths required".into());
            }
            let scaled = binary(&offset, "/", width)?;
            let coords = scaled
                .as_array()
                .map_or_else(|| std::slice::from_ref(&scaled), Vec::as_slice);
            let mut r = 0.;
            for x in coords {
                let d = scalar(x)?;
                r += d * d;
            }
            number((-r).exp())
        }
        ("exp", [x]) => number(scalar(x)?.exp()),
        ("floor", [x]) => number(scalar(x)?.floor()),
        ("ceil", [x]) => number(scalar(x)?.ceil()),
        ("round", [x]) => number(scalar(x)?.round()),
        ("sign", [x]) => number(if scalar(x)? == 0. {
            0.
        } else {
            scalar(x)?.signum()
        }),
        ("smoothstep", [lo, hi, x]) => {
            let t = ((scalar(x)? - scalar(lo)?) / (scalar(hi)? - scalar(lo)?)).clamp(0., 1.);
            if scalar(lo)? == scalar(hi)? {
                return Err("edges must differ".into());
            }
            number(t * t * (3. - 2. * t))
        }
        ("interp" | "pchip", [rows, x] | [rows, x, _]) => {
            let column = match args.get(2) {
                Some(v) => v.as_u64().ok_or("invalid column")? as usize,
                None => 1,
            };
            interpolate(&stations(rows, column)?, scalar(x)?, name == "pchip")
        }
        _ => Err("wrong argument count".into()),
    }
}

// Shape-preserving Hermite interpolation with one-sided endpoint tangents.
fn stations(rows: &Value, column: usize) -> Result<Vec<(f64, f64)>> {
    let a = rows
        .as_array()
        .filter(|a| (2..=4096).contains(&a.len()))
        .ok_or("expected 2..4096 station rows")?;
    let mut points = Vec::with_capacity(a.len());
    let mut prev = f64::NEG_INFINITY;
    for row in a {
        let station = scalar(row.get(0).ok_or("missing station")?)?;
        if station <= prev {
            return Err("stations must increase strictly".into());
        }
        prev = station;
        points.push((station, scalar(row.get(column).ok_or("missing column")?)?));
    }
    Ok(points)
}
fn interpolate(points: &[(f64, f64)], x: f64, cubic: bool) -> Result<Value> {
    let last = points.len() - 1;
    if x <= points[0].0 {
        return number(points[0].1);
    }
    if x >= points[last].0 {
        return number(points[last].1);
    }
    let i = points.partition_point(|p| p.0 <= x) - 1;
    let h = |i: usize| points[i + 1].0 - points[i].0;
    let d = |i: usize| (points[i + 1].1 - points[i].1) / h(i);
    let tangent = |j: usize| {
        if j == 0 || j == last {
            let (a, b) = if j == 0 { (0, 1) } else { (last - 1, last - 2) };
            let slope = ((2. * h(a) + h(b)) * d(a) - h(a) * d(b)) / (h(a) + h(b));
            if slope.signum() != d(a).signum() {
                0.
            } else {
                slope.signum() * slope.abs().min(3. * d(a).abs())
            }
        } else if d(j - 1) * d(j) <= 0. {
            0.
        } else {
            let (w1, w2) = (2. * h(j) + h(j - 1), h(j) + 2. * h(j - 1));
            (w1 + w2) / (w1 / d(j - 1) + w2 / d(j))
        }
    };
    let t = (x - points[i].0) / h(i);
    let (y0, y1) = (points[i].1, points[i + 1].1);
    if !cubic || last == 1 {
        return number(y0 + t * (y1 - y0));
    }
    number(
        y0 + (y1 - y0) * t * t * (3. - 2. * t)
            + h(i) * t * (1. - t) * ((1. - t) * tangent(i) - t * tangent(i + 1)),
    )
}

// Bracket a continuous scalar residual. A small interval alone is insufficient
// for success when a discontinuity or pole sits between the two signs.
fn bisect(mut lo: f64, mut hi: f64, mut f: impl FnMut(f64) -> Result<f64>) -> Result<Value> {
    if lo >= hi {
        return Err("increasing bracket required".into());
    }
    let (a, b) = (f(lo)?, f(hi)?);
    if a == 0. {
        return number(lo);
    }
    if b == 0. {
        return number(hi);
    }
    if a.signum() == b.signum() {
        return Err("root not bracketed (residuals must have opposite signs)".into());
    }
    let scale = a.abs().max(b.abs());
    let width_tolerance = (hi * 0.5 - lo * 0.5) * 2e-12;
    for _ in 0..80 {
        let mid = lo * 0.5 + hi * 0.5;
        let y = f(mid)?;
        // A single large endpoint residual can dwarf all samples near a root.
        // Confirm that both the parameter bracket and residual have shrunk.
        if y == 0. || (hi - lo <= width_tolerance && y.abs() <= scale * 1e-12) {
            return number(mid);
        }
        if mid == lo || mid == hi {
            break;
        }
        if y.signum() == a.signum() {
            lo = mid
        } else {
            hi = mid
        }
    }
    Err("residual did not converge within 80 bisections".into())
}
