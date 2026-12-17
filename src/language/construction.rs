//! Bounded, pure construction operators. Values are ordinary arrays and a
//! sheet becomes an indexed cage, retaining the shared compiler's checks.
use super::{Args, Bindings, Parser, Result, Value, curves, decode, number, scalar};
use glam::DVec3;
use serde::de::DeserializeOwned;
use serde_json::json;

mod layout;
mod path;
mod population;
pub(super) mod sections;
mod settle;
mod sheet;
mod skin;
pub(super) use sheet::build as sheet;

use super::signatures::construction as params;

pub(super) fn known(name: &str) -> bool {
    params(name).is_some()
}

pub(super) fn parse(p: &mut Parser<'_>, name: &str, depth: usize) -> Result<Value> {
    // Keep callbacks statically visible to both pick and incremental cache
    // invalidation, including when a collection is nested inside a sampler.
    let mut callback = None;
    let a = p.args_with_source(params(name).unwrap(), depth + 1, |key, tokens| {
        if matches!(key, "fn" | "collider") {
            callback = Some((
                key.to_owned(),
                match tokens {
                    [id] if super::identifier(id) => Some(id.clone()),
                    _ => None,
                },
            ));
        }
    })?;
    if let Some((key, value)) = callback
        && (value.is_none() || a.get(&key).and_then(Value::as_str) != value.as_deref())
    {
        return Err(format!("{name} expects a bare fn name for {key}"));
    }
    let value = match name {
        "map" | "filter" | "fold" => collection(p, name, depth, a),
        "layout" => layout::solve(a, p.functions),
        "rand" => population::rand(a),
        "scatter" | "scatter_box" | "scatter_vessel" => population::scatter(a, p.functions),
        "settle" => settle::run(a, p),
        "skin" => skin::deform(a, p.functions),
        _ => path::evaluate(name, a, p.functions),
    }
    .map_err(|e| format!("{name}: {e}"))?;
    p.functions.charge(&value, name)?;
    Ok(value)
}

fn take<T: DeserializeOwned>(args: &mut Args, key: &str) -> Result<T> {
    decode(args.remove(key).ok_or_else(|| format!("missing {key}"))?)
        .map_err(|e| format!("{key}: {e}"))
}

fn option<T: DeserializeOwned>(args: &mut Args, key: &str, default: T) -> Result<T> {
    if args.contains_key(key) {
        take(args, key)
    } else {
        Ok(default)
    }
}

// Each callback runs in the same scope as sample(). A mutable argument frame
// avoids copying trailing arguments for every element of a large collection.
fn collection(p: &Parser<'_>, name: &str, depth: usize, mut a: Args) -> Result<Value> {
    let f: String = take(&mut a, "fn")?;
    let function = p
        .components
        .get(&f)
        .filter(|x| x.value)
        .ok_or("expected a defined fn")?;
    let items: Vec<Value> = take(&mut a, "items")?;
    if items.len() > 65536 {
        return Err("at most 65536 input items".into());
    }
    let fold = name == "fold";
    let args: Vec<Value> = option(&mut a, "args", vec![])?;
    let keys = &function.params;
    let n = 1 + usize::from(fold);
    if !(keys.len() - function.defaults.len()..=keys.len()).contains(&(n + args.len())) {
        return Err(format!(
            "expected {f}({}), pass remaining arguments in args=[...]",
            keys.join(", ")
        ));
    }
    let mut bindings = function.defaults.clone();
    bindings.extend(keys[n..].iter().cloned().zip(args));
    let mut state = if fold {
        take(&mut a, "initial")?
    } else {
        Value::Null
    };
    let mut out = vec![];
    for (i, item) in items.into_iter().enumerate() {
        if fold {
            bindings.insert(keys[0].clone(), state.take());
        }
        bindings.insert(keys[n - 1].clone(), item);
        let v = curves::invoke(p, &f, function, depth, Bindings::Named(&bindings))
            .map_err(|e| format!("item {i}: {e}"))?;
        match name {
            "fold" => state = v,
            "map" => out.push(v),
            _ => {
                if match v {
                    Value::Bool(b) => b,
                    _ => scalar(&v)? > 0.,
                } {
                    out.push(bindings.remove(&keys[0]).unwrap());
                }
            }
        }
    }
    Ok(if fold { state } else { Value::Array(out) })
}

struct Grid {
    points: Vec<DVec3>,
    width: usize,
    height: usize,
}

impl Grid {
    fn new(a: &mut Args, budget: &curves::Budget) -> Result<Self> {
        let rows: Vec<Vec<DVec3>> = take(a, "rows")?;
        let width = rows.first().map_or(0, Vec::len);
        let height = rows.len();
        if width < 2
            || height < 2
            || width.saturating_mul(height) > 150000
            || rows
                .iter()
                .any(|r| r.len() != width || r.iter().any(|p| !p.is_finite()))
        {
            return Err(
                "expected rectangular XYZ rows, at least 2 by 2 and at most 150000 finite samples"
                    .into(),
            );
        }
        budget.query(width * height)?;
        Ok(Self {
            points: rows.into_iter().flatten().collect(),
            width,
            height,
        })
    }
}
