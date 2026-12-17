//! Refine parameter spans against actual samples. Splitting a whole row or column
//! preserves rectangular panel topology and eliminates hanging edge vertices.
use super::{Result, Value, number, scalar};
use glam::DVec3;
use std::collections::HashMap;

pub(super) fn knots(a: &Value) -> Result<Vec<f64>> {
    if let Some(n) = a.as_u64().filter(|n| (1..=4096).contains(n)) {
        return Ok((0..=n).map(|i| i as f64 / n as f64).collect());
    }
    let rows = a
        .as_array()
        .filter(|r| (2..=4097).contains(&r.len()))
        .ok_or("seed must be 1..4096 intervals or 2..4097 knots")?;
    let out = rows.iter().map(scalar).collect::<Result<Vec<_>>>()?;
    if out.windows(2).any(|p| p[0] >= p[1]) {
        return Err("knots must be strictly increasing".into());
    }
    Ok(out)
}

fn midpoint(a: f64, b: f64) -> f64 {
    a * 0.5 + b * 0.5
}

struct Sampler<F> {
    eval: F,
    dimensions: usize,
    tolerance: f64,
    turn: f64,
    probes: HashMap<(u64, u64), DVec3>,
}

impl<F: FnMut(f64, f64) -> Result<Value>> Sampler<F> {
    fn at(&mut self, u: f64, v: f64) -> Result<DVec3> {
        let key = (u.to_bits(), v.to_bits());
        if let Some(point) = self.probes.get(&key) {
            return Ok(*point);
        }
        if self.probes.len() >= 800_000 {
            return Err("adaptive sampling exceeded 800000 probes, loosen error limits".into());
        }
        let p = (self.eval)(u, v).map_err(|e| format!("at ({u}, {v}): {e}"))?;
        let a = p
            .as_array()
            .filter(|a| (2..=3).contains(&a.len()))
            .ok_or("expected XY or XYZ sample")?;
        if self.dimensions == 0 {
            self.dimensions = a.len()
        }
        if self.dimensions != a.len() {
            return Err("sample dimension changed or grid point is not XYZ".into());
        }
        let point = DVec3::new(
            scalar(&a[0])?,
            scalar(&a[1])?,
            if a.len() == 3 { scalar(&a[2])? } else { 0. },
        );
        self.probes.insert(key, point);
        Ok(point)
    }

    fn refine(&mut self, span: &[f64], station: f64, across: bool) -> Result<bool> {
        let tolerance = self.tolerance;
        let mut sample = |t| {
            if across {
                self.at(t, station)
            } else {
                self.at(station, t)
            }
        };
        let (a, b) = (span[0], span[1]);
        let m = midpoint(a, b);
        let start = sample(a)?;
        let end = sample(b)?;
        let chord = end - start;
        let length2 = chord.length_squared();
        let mut prev = start;
        let mut dir: Option<DVec3> = None;
        let mut total = 0.;
        for t in [midpoint(a, m), m, midpoint(m, b), b] {
            let point = sample(t)?;
            let along = if length2 > 0. {
                ((point - start).dot(chord) / length2).clamp(0., 1.)
            } else {
                0.
            };
            if point.distance(start + along * chord) > tolerance {
                return Ok(true);
            }
            if let Some(next) = (point - prev).try_normalize() {
                if let Some(d) = dir {
                    total += d.cross(next).length().atan2(d.dot(next));
                }
                dir = Some(next);
            }
            prev = point;
        }
        // Quarter-chord directions cover three quarters of a circular arc.
        Ok(total > 0.75 * self.turn + 1e-12)
    }
}

fn split(axis: &[f64], flags: &[bool]) -> Result<Vec<f64>> {
    let mut out = vec![axis[0]];
    for (w, yes) in axis.windows(2).zip(flags) {
        if *yes {
            let m = midpoint(w[0], w[1]);
            if m <= w[0] || m >= w[1] {
                return Err(format!(
                    "adaptive sampling reached parameter precision at {m}"
                ));
            }
            out.push(m);
        }
        out.push(w[1]);
    }
    Ok(out)
}

pub(super) fn evaluate(
    grid: bool,
    return_knots: bool,
    controls: &[Value],
    trace_axes: Option<&mut (Vec<f64>, Vec<f64>)>,
    eval: impl FnMut(f64, f64) -> Result<Value>,
) -> Result<Value> {
    let mut us = knots(&controls[0])?;
    let mut vs = if grid { knots(&controls[1])? } else { vec![0.] };
    let tolerance = scalar(&controls[controls.len() - 2])?;
    let turn = scalar(controls.last().unwrap())?;
    if tolerance <= 0. || !(turn > 0. && turn <= 180.) {
        return Err("expected positive chord tolerance and turn in (0,180] degrees".into());
    }
    let mut s = Sampler {
        eval,
        dimensions: if grid { 3 } else { 0 },
        tolerance,
        turn: turn.to_radians(),
        probes: HashMap::new(),
    };
    for _ in 0..=20 {
        if us.len() * vs.len() > 150_000 || (!grid && us.len() > 65_536) {
            return Err("adaptive point limit exceeded, loosen error limits".into());
        }
        let mut du = vec![false; us.len() - 1];
        let mut dv = vec![false; vs.len() - 1];
        for (i, u) in us.windows(2).enumerate() {
            for &v in &vs {
                if s.refine(u, v, true)? {
                    du[i] = true;
                    break;
                }
            }
        }
        for (j, v) in vs.windows(2).enumerate() {
            for &u in &us {
                if s.refine(v, u, false)? {
                    dv[j] = true;
                    break;
                }
            }
        }
        // A bilinear saddle has straight parameter lines but can still be
        // poorly approximated by a pair of triangles. Test the diagonal too.
        if grid && !du.contains(&true) && !dv.contains(&true) {
            for (j, v) in vs.windows(2).enumerate() {
                for (i, u) in us.windows(2).enumerate() {
                    let a = s.at(u[0], v[0])?;
                    let b = s.at(u[1], v[0])?;
                    let c = s.at(u[1], v[1])?;
                    let d = s.at(u[0], v[1])?;
                    let center = s.at(midpoint(u[0], u[1]), midpoint(v[0], v[1]))?;
                    let n = (b - a).cross(c - a).normalize_or_zero();
                    let m = (c - a).cross(d - a).normalize_or_zero();
                    // Triangle centroids expose interior bulges with planar
                    // boundaries and a zero crossing at the cell centre.
                    let q1 = s.at(u[0] + (u[1] - u[0]) * 2. / 3., v[0] + (v[1] - v[0]) / 3.)?;
                    let q2 = s.at(u[0] + (u[1] - u[0]) / 3., v[0] + (v[1] - v[0]) * 2. / 3.)?;
                    let error = (center - a)
                        .dot(n)
                        .abs()
                        .max((center - a).dot(m).abs())
                        .max((q1 - a).dot(n).abs())
                        .max((q2 - a).dot(m).abs());
                    if error > tolerance || n.dot(m) < s.turn.cos() - 1e-12 {
                        du[i] = true;
                        dv[j] = true;
                    }
                }
            }
        }
        if !du.contains(&true) && !dv.contains(&true) {
            if return_knots {
                let pack = |ts: Vec<f64>| {
                    ts.into_iter()
                        .map(number)
                        .collect::<Result<Vec<_>>>()
                        .map(Value::Array)
                };
                return if grid {
                    Ok(Value::Array(vec![pack(us)?, pack(vs)?]))
                } else {
                    pack(us)
                };
            }
            if let Some(axes) = trace_axes {
                *axes = (us.clone(), vs.clone());
            }
            let mut rows = Vec::new();
            for v in vs {
                let mut row = Vec::with_capacity(us.len());
                for &u in &us {
                    let p = s.at(u, v)?;
                    row.push(Value::Array(
                        p.to_array()[..s.dimensions]
                            .iter()
                            .copied()
                            .map(number)
                            .collect::<Result<_>>()?,
                    ));
                }
                if !grid {
                    return Ok(Value::Array(row));
                }
                rows.push(Value::Array(row))
            }
            return Ok(Value::Array(rows));
        }
        us = split(&us, &du)?;
        vs = split(&vs, &dv)?;
    }
    Err("adaptive sampling did not converge in 20 splits. Put a knot at each hard corner or loosen the limits".into())
}
