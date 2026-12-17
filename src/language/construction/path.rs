use super::*;
use glam::DQuat;

fn segments(a: &mut Args, key: &str, default: usize) -> Result<usize> {
    let n = option(a, key, default)?;
    if !(1..=65535).contains(&n) {
        return Err(format!("{key} must be in 1..65535"));
    }
    Ok(n)
}

pub(super) fn evaluate(name: &str, mut a: Args, budget: &curves::Budget) -> Result<Value> {
    if name == "catenary" {
        return catenary(a);
    }
    let spline = name == "spline3";
    let p: Vec<DVec3> = take(&mut a, if spline { "points" } else { "path" })?;
    if !(2..=65536).contains(&p.len()) {
        return Err("expected 2..65536 XYZ points".into());
    }
    budget.query(p.len())?;
    let mut s = vec![0.];
    for pair in p.windows(2) {
        let d = pair[0].distance(pair[1]);
        if !d.is_finite() || d <= 1e-12 {
            return Err("path needs distinct consecutive points".into());
        }
        s.push(s.last().unwrap() + d);
    }
    if spline {
        return spline3(&p, a);
    }
    if name == "frames" || name == "sprout" {
        let basis = frames(&p, &s, &mut a)?;
        return if name == "sprout" {
            sprout(&basis, &s, a)
        } else {
            Ok(json!(basis))
        };
    }
    let start = option(&mut a, "start", 0.)?;
    let end = option(&mut a, "end", 1.)?;
    let n = segments(&mut a, "segments", 0)?;
    if !(0. <= start && start < end && end <= 1.) {
        return Err("expected 0 <= start < end <= 1".into());
    }
    let mut out = Vec::with_capacity(n + 1);
    let mut j = 1;
    for i in 0..=n {
        let t = i as f64 / n as f64;
        let x = (start * (1. - t) + end * t) * s[p.len() - 1];
        while j + 1 < p.len() && x > s[j] {
            j += 1
        }
        out.push(p[j - 1].lerp(p[j], (x - s[j - 1]) / (s[j] - s[j - 1])));
    }
    Ok(json!(out))
}

fn spline3(p: &[DVec3], mut a: Args) -> Result<Value> {
    let n = segments(&mut a, "steps", 8)?;
    let closed = option(&mut a, "closed", false)?;
    let m = p.len();
    let spans = m - 1 + usize::from(closed);
    if n * spans > 65535 {
        return Err("reduce steps to at most 65535 total intervals".into());
    }
    if closed && (m < 3 || p[0].distance(p[m - 1]) <= 1e-12) {
        return Err("a closed spline needs at least three knots, omit duplicate endpoint".into());
    }
    let mut tangents: Vec<_> = (0..m)
        .map(|i| {
            if !closed && i == 0 {
                p[1] - p[0]
            } else if !closed && i == m - 1 {
                p[m - 1] - p[m - 2]
            } else {
                (p[(i + 1) % m] - p[(i + m - 1) % m]) * 0.5
            }
        })
        .collect();
    if a.contains_key("tangents") {
        let t: Vec<DVec3> = take(&mut a, "tangents")?;
        if t.len() == m {
            tangents = t;
        } else if t.len() == 2 && !closed {
            tangents[0] = t[0];
            tangents[m - 1] = t[1];
        } else {
            return Err("give one tangent per knot or both open end tangents".into());
        }
    }
    let mut out = vec![];
    for i in 0..spans {
        let j = (i + 1) % m;
        for step in 0..n {
            let t = step as f64 / n as f64;
            out.push(
                p[i].lerp(p[j], t * t * (3. - 2. * t))
                    + (tangents[i] * (1. - t) - tangents[j] * t) * (t * (1. - t)),
            );
        }
    }
    out.push(p[spans % m]);
    Ok(json!(out))
}

// Parallel transport +Y through each turn. Distribute closure correction
// and authored twist by physical arc length, even for irregular knots.
fn frames(p: &[DVec3], s: &[f64], a: &mut Args) -> Result<Vec<[DVec3; 4]>> {
    let up = option(a, "up", DVec3::Y)?;
    let twist = option(a, "twist", 0_f64)?.to_radians();
    let m = p.len() - 1;
    let closed = p[0].distance(p[m]) < s[m] * 1e-9;
    let dirs: Vec<_> = p.windows(2).map(|v| (v[1] - v[0]).normalize()).collect();
    let mut axes: Vec<(DVec3, DVec3)> = vec![];
    for i in 0..=m {
        let prev = if i == 0 && !closed {
            0
        } else {
            (i + m - 1) % m
        };
        let next = if i == m && !closed { m - 1 } else { i % m };
        let z = (dirs[prev] + dirs[next])
            .try_normalize()
            .ok_or("cannot transport through a reversal")?;
        let y = if let Some(&(last, y)) = axes.last() {
            if last.dot(z) < -0.999999999 {
                return Err("cannot transport through a reversal".into());
            }
            DQuat::from_rotation_arc(last, z) * y
        } else {
            up
        };
        axes.push((
            z,
            (y - z * y.dot(z))
                .try_normalize()
                .ok_or("choose up away from first tangent")?,
        ));
    }
    let correction = if closed {
        let (z, y) = axes[m];
        z.dot(y.cross(axes[0].1)).atan2(y.dot(axes[0].1))
    } else {
        0.
    };
    let out = axes
        .into_iter()
        .enumerate()
        .map(|(i, (z, y))| {
            let y = DQuat::from_axis_angle(z, (correction + twist) * (s[i] / s[m])) * y;
            [p[i], y.cross(z), y, z]
        })
        .collect::<Vec<_>>();
    Ok(out)
}

// Attach by distance on the parent. Integrate a constant turning rate so a
// growth edit evaluates a shorter arc of the same branch rather than scaling
// its curvature and moving the old attachment.
fn sprout(frames: &[[DVec3; 4]], s: &[f64], mut a: Args) -> Result<Value> {
    let count: usize = take(&mut a, "count")?;
    let length: f64 = take(&mut a, "length")?;
    let n = segments(&mut a, "steps", 6)?;
    let angle = option(&mut a, "angle", 50_f64)?.to_radians();
    let phase = option(&mut a, "phase", 0_f64)?.to_radians();
    let pitch = option(&mut a, "pitch", 137.508_f64)?.to_radians();
    let bend = option(&mut a, "bend", 0_f64)?.to_radians();
    let growth = option(&mut a, "growth", 1.)?;
    let start = option(&mut a, "start", 0.15)?;
    let end = option(&mut a, "end", 1.)?;
    if count == 0
        || count.saturating_mul(n + 1) > 65536
        || length <= 0.
        || !(growth > 0. && growth <= 1.)
        || !(0. <= start && start <= end && end <= 1.)
        || bend.abs() > std::f64::consts::PI
    {
        return Err("give 1..65536 total samples, positive length, growth in (0,1], |bend| <= 180 and 0 <= start <= end <= 1".into());
    }
    let mut out = vec![];
    let mut k = 1;
    for i in 0..count {
        let dist =
            (start + (end - start) * (i as f64 / (count - 1).max(1) as f64)) * s[s.len() - 1];
        while k + 1 < s.len() && dist > s[k] {
            k += 1
        }
        let t = (dist - s[k - 1]) / (s[k] - s[k - 1]);
        let [root, _, y, z] = std::array::from_fn(|j| frames[k - 1][j].lerp(frames[k][j], t));
        let z = z.try_normalize().ok_or("reversing tangent")?;
        let x = y.cross(z).try_normalize().ok_or("singular parent frame")?;
        let radial = DQuat::from_axis_angle(z, phase + pitch * i as f64) * x;
        let path = (0..=n)
            .map(|j| {
                let t = growth * j as f64 / n as f64;
                let mid = bend * t * 0.5;
                let chord = if mid.abs() < 1e-8 {
                    1.
                } else {
                    mid.sin() / mid
                };
                root + (radial * (angle + mid).sin() + z * (angle + mid).cos())
                    * (length * t * chord)
            })
            .collect::<Vec<_>>();
        out.push(path);
    }
    Ok(json!(out))
}

fn catenary(mut a: Args) -> Result<Value> {
    let start: DVec3 = take(&mut a, "start")?;
    let end: DVec3 = take(&mut a, "end")?;
    let up = option(&mut a, "up", DVec3::Y)?
        .try_normalize()
        .ok_or("up needs a direction")?;
    let n = segments(&mut a, "segments", 32)?;
    let length: f64 = take(&mut a, "length")?;
    let d = end - start;
    let chord = d.length();
    if n < 2 || chord <= 0. || length < chord * (1. - 1e-14) {
        return Err(
            "use distinct ends, at least two segments and a length at least the chord".into(),
        );
    }
    if length <= chord * (1. + 1e-14) {
        return Ok(json!(
            (0..=n)
                .map(|i| start.lerp(end, i as f64 / n as f64))
                .collect::<Vec<_>>()
        ));
    }
    let rise = d.dot(up);
    let horizontal = d - up * rise;
    let span = horizontal.length();
    if span <= length * 1e-10 {
        return Err("slack cable requires horizontal separation".into());
    }
    // Eliminate horizontal offset from the equilibrium y=a*cosh((x-x0)/a).
    // For q=span/(2a), sinh(q)/q increases monotonically from one.
    let target = ((length - rise) / span).sqrt() * ((length + rise) / span).sqrt();
    let (mut lo, mut hi) = (0_f64, 32_f64);
    for _ in 0..64 {
        let q = (lo + hi) * 0.5;
        if q.sinh() / q < target {
            lo = q;
        } else {
            hi = q;
        }
    }
    let q = (lo + hi) * 0.5;
    let a = span / (2. * q);
    let from = (rise / (2. * a * q.sinh())).asinh() - q;
    let mut out = vec![start];
    for i in 1..n {
        let t = (from.sinh() + (length / a) * (i as f64 / n as f64)).asinh();
        let dy = 2. * a * ((t + from) * 0.5).sinh() * ((t - from) * 0.5).sinh();
        out.push(start + horizontal * ((t - from) / (2. * q)) + up * dy);
    }
    out.push(end);
    Ok(json!(out))
}
