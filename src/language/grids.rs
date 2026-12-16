//! Assemble and query rectangular samples without losing correspondence at joins.
use super::{Parser, Result, Value, number, scalar};
use glam::DVec3;
const LIMIT: usize = 150_000;

pub(super) fn known(name: &str) -> bool {
    matches!(
        name,
        "min_value"
            | "max_value"
            | "grid_at"
            | "grid_normal"
            | "cat"
            | "flip"
            | "slice"
            | "reflect_grid"
            | "slope_integral"
    )
}
fn xyz(p: &Value) -> Result<DVec3> {
    let a = p
        .as_array()
        .filter(|a| a.len() == 3)
        .ok_or("expected [x,y,z]")?;
    Ok(DVec3::new(scalar(&a[0])?, scalar(&a[1])?, scalar(&a[2])?))
}
fn vec3(v: DVec3) -> Result<Value> {
    Ok(Value::Array(vec![number(v.x)?, number(v.y)?, number(v.z)?]))
}
fn axis(t: f64, n: usize) -> Result<(usize, f64)> {
    if n < 2 || !(-1e-10..=1.0000000001).contains(&t) {
        return Err(format!(
            "expected at least two samples and a coordinate in [0,1], received {n} and {t}"
        ));
    }
    let x = t.clamp(0., 1.) * (n - 1) as f64;
    let i = (x as usize).min(n - 2);
    Ok((i, x - i as f64))
}
fn evaluate(rows: &[Value], u: f64, v: f64, normal: bool) -> Result<Value> {
    let (j, t) = axis(v, rows.len())?;
    let a = rows[j].as_array().ok_or("expected a grid")?;
    let b = rows[j + 1]
        .as_array()
        .filter(|r| r.len() == a.len())
        .ok_or("inconsistent grid rows")?;
    let (i, s) = axis(u, a.len())?;
    let (a0, a1, b0, b1) = (xyz(&a[i])?, xyz(&a[i + 1])?, xyz(&b[i])?, xyz(&b[i + 1])?);
    if normal {
        let du = (a1 - a0).lerp(b1 - b0, t);
        let dv = (b0 - a0).lerp(b1 - a1, s);
        vec3(du.cross(dv).try_normalize().ok_or("singular grid normal")?)
    } else {
        vec3(a0.lerp(a1, s).lerp(b0.lerp(b1, s), t))
    }
}
// Exact integral of a piecewise-linear slope field. A monotone input slope
// guarantees one curvature sign without fitting a spline to sampled heights.
fn integral(rows: &[Value], start: f64, end: f64) -> Result<Value> {
    let (lo, hi) = (start.min(end), start.max(end));
    let station = |p: &Value| -> Result<(f64, f64)> {
        let a = p
            .as_array()
            .filter(|a| a.len() == 2)
            .ok_or("expected [station,slope]")?;
        Ok((scalar(&a[0])?, scalar(&a[1])?))
    };
    if !(2..=4096).contains(&rows.len())
        || lo < station(&rows[0])?.0
        || hi > station(rows.last().unwrap())?.0
    {
        return Err("integration bounds must lie within 2..4096 slope stations".into());
    }
    let mut total = 0.;
    let (mut x, mut y) = station(&rows[0])?;
    for next in &rows[1..] {
        let (z, w) = station(next)?;
        if x >= z {
            return Err("slope stations must increase strictly".into());
        }
        let (a, b) = (x.max(lo), z.min(hi));
        if b > a {
            total += (b - a) * (y + ((a - x) + (b - x)) * 0.5 * (w - y) / (z - x));
        }
        (x, y) = (z, w);
    }
    number(total * (end - start).signum())
}
pub(super) fn parse(p: &mut Parser<'_>, name: &str, d: usize) -> Result<Value> {
    p.expect("(")?;
    let result = if matches!(name, "grid_at" | "grid_normal" | "slope_integral") {
        // Borrow stationary grids in sample loops. Copying one per evaluation
        // would turn a point query into an O(width * height) operation.
        let key = p.name()?;
        let rows = p
            .bindings
            .and_then(|m| m.get(key))
            .or_else(|| p.vars.get(key))
            .and_then(Value::as_array)
            .ok_or_else(|| format!("{name} expects a named array, got {key}"))?;
        p.expect(",")?;
        let u = scalar(&p.expr(0, d + 1)?)?;
        p.expect(",")?;
        let v = scalar(&p.expr(0, d + 1)?)?;
        if name == "slope_integral" {
            integral(rows, u, v)?
        } else {
            evaluate(rows, u, v, name == "grid_normal")?
        }
    } else {
        let Value::Array(mut a) = p.expr(0, d + 1)? else {
            return Err(format!("{name} expects an array"));
        };
        match name {
            "min_value" | "max_value" => {
                let mut values = a.iter().map(scalar);
                let mut best = values.next().ok_or("cannot reduce an empty list")??;
                for x in values {
                    best = if name == "min_value" {
                        best.min(x?)
                    } else {
                        best.max(x?)
                    };
                }
                p.expect(")")?;
                return number(best);
            }
            "cat" => {
                while p.eat(",") {
                    let Value::Array(b) = p.expr(0, d + 1)? else {
                        return Err("cat expects arrays".into());
                    };
                    if a.len() + b.len() > LIMIT {
                        return Err("cat exceeds 150000 entries".into());
                    }
                    a.extend(b);
                }
            }
            "flip" => a.reverse(),
            "slice" => {
                let mut index = || -> Result<usize> {
                    p.expect(",")?;
                    p.expr(0, d + 1)?
                        .as_u64()
                        .and_then(|i| usize::try_from(i).ok())
                        .ok_or_else(|| "slice expects nonnegative integer limits".into())
                };
                let (lo, hi) = (index()?, index()?);
                if lo > hi || hi > a.len() {
                    return Err(format!(
                        "invalid half-open slice [{lo},{hi}) of {} rows",
                        a.len()
                    ));
                }
                a.truncate(hi);
                a.drain(..lo);
            }
            "reflect_grid" => {
                let mut n = 0;
                let mut width = None;
                for row in &mut a {
                    let points = row
                        .as_array_mut()
                        .filter(|r| r.len() >= 2)
                        .ok_or("reflect_grid expects rows of 3D points")?;
                    if width
                        .replace(points.len())
                        .is_some_and(|k| k != points.len())
                        || xyz(&points[0])?.x.abs() > 1e-8
                    {
                        return Err(
                            "reflect_grid expects a regular half grid beginning on X=0".into()
                        );
                    }
                    n += points.len() * 2 - 1;
                    if n > LIMIT {
                        return Err("reflected grid exceeds 150000 points".into());
                    }
                    let mut joined = Vec::with_capacity(points.len() * 2 - 1);
                    for pt in points[1..].iter().rev() {
                        let mut v = xyz(pt)?;
                        v.x = -v.x;
                        joined.push(vec3(v)?);
                    }
                    joined.append(points);
                    *points = joined;
                }
            }
            _ => return Err(format!("unknown grid operation {name}")),
        }
        Value::Array(a)
    };
    p.expect(")")?;
    Ok(result)
}
