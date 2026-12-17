//! Small vector and spatial queries for design curves and sampled surfaces.
use super::{Parser, Result, Value, number, scalar};
use glam::DVec3;

pub(super) fn known(name: &str) -> bool {
    matches!(
        name,
        "dot"
            | "length"
            | "normalize"
            | "distance"
            | "cross"
            | "matmul"
            | "project_plane"
            | "intersect_plane"
            | "arc_length"
            | "arc_point"
            | "nearest_index"
            | "project_path"
            | "project_grid"
            | "intersect_grid"
    )
}

fn array(v: &Value, n: usize) -> Result<&[Value]> {
    v.as_array()
        .filter(|v| v.len() == n)
        .map(Vec::as_slice)
        .ok_or_else(|| format!("expected {n} entries"))
}
fn xyz(v: &Value, n: usize) -> Result<DVec3> {
    let a = array(v, n)?;
    Ok(DVec3::new(
        scalar(&a[0])?,
        scalar(&a[1])?,
        if n == 2 { 0. } else { scalar(&a[2])? },
    ))
}
fn vector(v: DVec3, n: usize) -> Result<Value> {
    v.to_array()[..n]
        .iter()
        .copied()
        .map(number)
        .collect::<Result<Vec<_>>>()
        .map(Value::Array)
}
fn unit(v: DVec3) -> Result<DVec3> {
    v.try_normalize()
        .ok_or_else(|| "zero or singular direction".into())
}
fn dims(v: &Value) -> Result<usize> {
    v.as_array()
        .map(Vec::len)
        .filter(|n| (2..=3).contains(n))
        .ok_or_else(|| "expected a 2D or 3D vector".into())
}

pub(super) fn evaluate(p: &mut Parser<'_>, name: &str, d: usize) -> Result<Value> {
    // Paths and grids are often queried repeatedly at many stations.
    let key = if p.tokens.get(1).is_some_and(|s| s == "," || s == ")")
        && super::super::identifier(p.peek())
    {
        Some(p.next()?)
    } else {
        None
    };
    let temp;
    let first = if let Some(key) = key {
        p.bindings
            .and_then(|m| m.get(key))
            .or_else(|| p.vars.get(key))
            .ok_or_else(|| format!("unknown variable {key}"))?
    } else {
        temp = p.expr(0, d + 1)?;
        &temp
    };
    let mut args = Vec::new();
    while p.eat(",") {
        args.push(p.expr(0, d + 1)?)
    }
    p.expect(")")?;
    let rest = args.as_slice();
    match (name, rest) {
        ("matmul", [b]) => matrix_product(first, b),
        ("arc_length" | "arc_point" | "project_path" | "nearest_index", _) => {
            p.functions.query(first.as_array().map_or(0, Vec::len))?;
            path_query(name, first, rest)
        }
        ("project_grid" | "intersect_grid", _) => {
            let count = first
                .as_array()
                .map_or(0, Vec::len)
                .saturating_mul(first.get(0).and_then(Value::as_array).map_or(0, Vec::len));
            p.functions.query(count)?;
            grid_query(name, first, rest)
        }
        ("project_plane", [origin, normal]) => {
            let p = xyz(first, 3)?;
            let n = unit(xyz(normal, 3)?)?;
            vector(p - n * (p - xyz(origin, 3)?).dot(n), 3)
        }
        ("intersect_plane", [dir, origin, normal]) => {
            let p = xyz(first, 3)?;
            let r = unit(xyz(dir, 3)?)?;
            let n = unit(xyz(normal, 3)?)?;
            let denom = n.dot(r);
            if denom.abs() < 1e-12 {
                return Err("line parallel to plane".into());
            }
            vector(p + r * ((xyz(origin, 3)? - p).dot(n) / denom), 3)
        }
        _ => {
            let n = dims(first)?;
            let a = xyz(first, n)?;
            match (name, rest) {
                ("dot", [b]) => number(a.dot(xyz(b, n)?)),
                ("length", []) => number(a.length()),
                ("normalize", []) => vector(unit(a)?, n),
                ("distance", [b]) => number(a.distance(xyz(b, n)?)),
                ("cross", [b]) if n == 3 => vector(a.cross(xyz(b, n)?), 3),
                _ => Err("incorrect arguments or vector dimension".into()),
            }
        }
    }
}

fn matrix_product(a: &Value, b: &Value) -> Result<Value> {
    let size = |v: &Value| {
        v.as_array()
            .map(Vec::len)
            .filter(|n| (2..=4).contains(n))
            .ok_or("expected dimensions between 2 and 4")
    };
    let rows = size(a)?;
    let inner = size(&a[0])?;
    let right = array(b, inner)?;
    let vector = right[0].is_number();
    let cols = if vector { 1 } else { size(&right[0])? };
    let mut out = Vec::new();
    for row in array(a, rows)? {
        let mut values = Vec::new();
        for j in 0..cols {
            let mut sum = 0.;
            for (x, y) in array(row, inner)?.iter().zip(right) {
                sum += scalar(x)? * scalar(if vector { y } else { &array(y, cols)?[j] })?;
            }
            values.push(number(sum)?);
        }
        out.push(if vector {
            values.remove(0)
        } else {
            Value::Array(values)
        });
    }
    Ok(Value::Array(out))
}

fn path_query(name: &str, path: &Value, rest: &[Value]) -> Result<Value> {
    let points = path
        .as_array()
        .filter(|p| (2..=65536).contains(&p.len()))
        .ok_or("expected 2..65536 points")?;
    let n = dims(&points[0])?;
    let points = points
        .iter()
        .map(|p| xyz(p, n))
        .collect::<Result<Vec<_>>>()?;
    let segment = |w: &[DVec3]| w[0].distance(w[1]);
    let length = points.windows(2).map(segment).sum::<f64>();
    match (name, rest) {
        ("arc_length", []) => number(length),
        ("arc_point", [t]) => {
            let t = scalar(t)?;
            if !(0.0..=1.0).contains(&t) || length <= 0. {
                return Err("use a fraction in [0,1] and a nonzero path".into());
            }
            let mut remaining = length * t;
            for w in points.windows(2) {
                let step = segment(w);
                if step > 0. && remaining <= step {
                    return vector(w[0].lerp(w[1], remaining / step), n);
                }
                remaining -= step;
            }
            vector(*points.last().unwrap(), n)
        }
        ("nearest_index", [point]) => {
            let p = xyz(point, n)?;
            let index = (0..points.len())
                .min_by(|&a, &b| {
                    points[a]
                        .distance_squared(p)
                        .total_cmp(&points[b].distance_squared(p))
                })
                .unwrap();
            Ok(serde_json::json!(index))
        }
        ("project_path", [point]) => {
            let p = xyz(point, n)?;
            let mut nearest = points[0];
            for w in points.windows(2) {
                let q = on_edge(p, w[0], w[1]).0;
                if q.distance_squared(p) < nearest.distance_squared(p) {
                    nearest = q
                }
            }
            vector(nearest, n)
        }
        _ => Err("wrong argument count".into()),
    }
}

fn on_edge(p: DVec3, a: DVec3, b: DVec3) -> (DVec3, f64) {
    let ab = b - a;
    if ab.length_squared() == 0. {
        return (a, 0.);
    }
    let t = ((p - a).dot(ab) / ab.length_squared()).clamp(0., 1.);
    (a + ab * t, t)
}

// Unit-square derivatives. Use one-sided secants on the parameter boundaries.
pub(super) fn normal(
    u: f64,
    v: f64,
    h: f64,
    mut at: impl FnMut(f64, f64) -> Result<Value>,
) -> Result<Value> {
    if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) || !(0. < h && h <= 1.) {
        return Err("expected u,v in [0,1] and step in (0,1]".into());
    }
    let mut pt = |u, v| xyz(&at(u, v)?, 3);
    let du = pt((u + h).min(1.), v)? - pt((u - h).max(0.), v)?;
    let dv = pt(u, (v + h).min(1.))? - pt(u, (v - h).max(0.))?;
    vector(unit(du.cross(dv))?, 3)
}

// Return [position, [u,v], distance] for the closest point or first forward
// intersection with the untrimmed grid. Follow the uncut panel's A-C diagonal.
fn grid_query(name: &str, rows: &Value, rest: &[Value]) -> Result<Value> {
    use glam::DVec2;
    let (p, ray) = match (name, rest) {
        ("project_grid", [point]) => (xyz(point, 3)?, None),
        ("intersect_grid", [origin, dir]) => (xyz(origin, 3)?, Some(unit(xyz(dir, 3)?)?)),
        _ => return Err("wrong argument count".into()),
    };
    let rows = rows
        .as_array()
        .filter(|r| r.len() >= 2)
        .ok_or("expected grid with >=2 rows")?;
    let w = rows[0].as_array().map(Vec::len).ok_or("expected grid")?;
    if w < 2 || rows.len() > 150_000 / w {
        return Err("expected rectangular 2x2 to 150000 points".into());
    }
    let mut best = None;
    let mut visit = |q: DVec3, uv: DVec2| {
        let dist = q.distance(p);
        if best.as_ref().is_none_or(|(d, _, _)| dist < *d) {
            best = Some((dist, q, uv))
        }
    };
    let mut last = Vec::new();
    for (j, row) in rows.iter().enumerate() {
        let now = array(row, w)?
            .iter()
            .map(|q| xyz(q, 3))
            .collect::<Result<Vec<_>>>()?;
        if j > 0 {
            for i in 1..w {
                let base = DVec2::new((i - 1) as f64, (j - 1) as f64);
                let a = last[i - 1];
                let c = now[i];
                for (b, axis) in [(last[i], DVec2::X), (now[i - 1], DVec2::Y)] {
                    let e = b - a;
                    let f = c - a;
                    let n = e.cross(f);
                    let nn = n.length_squared();
                    if nn == 0. {
                        continue;
                    }
                    let q = if let Some(r) = ray {
                        let denom = r.dot(n);
                        if denom.abs() < 1e-12 * nn.sqrt() {
                            continue;
                        }
                        let t = (a - p).dot(n) / denom;
                        if t < 0. {
                            continue;
                        }
                        p + r * t
                    } else {
                        p + n * ((a - p).dot(n) / nn)
                    };
                    let u = (q - a).cross(f).dot(n) / nn;
                    let v = e.cross(q - a).dot(n) / nn;
                    if u >= -1e-12 && v >= -1e-12 && u + v <= 1. + 1e-12 {
                        visit(q, base + axis * u + DVec2::splat(v));
                    } else if ray.is_none() {
                        let vertices = [(a, DVec2::ZERO), (b, axis), (c, DVec2::ONE)];
                        for k in 0..3 {
                            let (x, s) = vertices[k];
                            let (y, t) = vertices[(k + 1) % 3];
                            let (q, w) = on_edge(p, x, y);
                            visit(q, base + s.lerp(t, w));
                        }
                    }
                }
            }
        }
        last = now;
    }
    let (d, q, uv) = best.ok_or("no nondegenerate grid face hit")?;
    let uv =
        (uv / DVec2::new((w - 1) as f64, (rows.len() - 1) as f64)).clamp(DVec2::ZERO, DVec2::ONE);
    Ok(Value::Array(vec![
        vector(q, 3)?,
        Value::Array(vec![number(uv.x)?, number(uv.y)?]),
        number(d)?,
    ]))
}
