//! Deterministic position-based settling of sampled grids. Rest lengths come
//! from the source grid before any pin target or contact moves a node.
use super::*;

struct Link {
    i: usize,
    j: usize,
    length: f64,
    weight: f64,
}

pub(super) fn run(mut a: Args, parser: &Parser<'_>) -> Result<Value> {
    let budget = parser.functions;
    let grid = Grid::new(&mut a, budget)?;
    let (w, h) = (grid.width, grid.height);
    let mut p = grid.points;
    let n = p.len();
    let steps = option(&mut a, "steps", 64_usize)?;
    let passes = option(&mut a, "passes", 6_usize)?;
    let dt = option(&mut a, "dt", 1. / 120.)?;
    let gravity = option(&mut a, "gravity", DVec3::new(0., -9.81, 0.))?;
    let damping = option(&mut a, "damping", 0.08)?;
    let stretch = option(&mut a, "stretch", 0.95)?;
    let bend = option(&mut a, "bend", 0.15)?;
    let floor = option(&mut a, "floor", f64::NEG_INFINITY)?;
    let supports: Vec<(DVec3, f64)> = option(&mut a, "supports", vec![])?;
    let field = if a.contains_key("collider") {
        Some(parser.field_program(&take::<String>(&mut a, "collider")?)?)
    } else {
        None
    };
    let clearance = option(&mut a, "clearance", 0.)?;
    let pressure = option(&mut a, "pressure", 0_f64)?;
    let friction = option(&mut a, "friction", 0.)?;
    let strain = option(&mut a, "max_strain", f64::INFINITY)?;
    if clearance < 0. || pressure.abs() > 100. || !(0.0..=1.0).contains(&friction) || strain < 0. {
        return Err(
            "use nonnegative clearance and max_strain, |pressure| <= 100 and friction in [0,1]"
                .into(),
        );
    }
    let distance = |v: DVec3| -> Result<f64> {
        let Some(f) = &field else {
            return Ok(f64::INFINITY);
        };
        let d = f.eval(v.x, v.y, v.z);
        if !d.is_finite() {
            return Err(format!("invalid collider at {v}"));
        }
        Ok(d - clearance)
    };
    if !(1..=1000).contains(&steps)
        || !(1..=64).contains(&passes)
        || !(dt > 0. && dt <= 0.05)
        || gravity.length() > 100.
        || [damping, stretch, bend]
            .iter()
            .any(|x| !(0.0..=1.0).contains(x))
    {
        return Err(
            "use 1..1000 steps, 1..64 passes, dt in (0,0.05], gravity <= 100 and weights in [0,1]"
                .into(),
        );
    }
    if supports.len() > 64 || supports.iter().any(|(_, r)| *r <= 0.) {
        return Err("use up to 64 [center,positiveRadius] supports".into());
    }
    let work = field.as_ref().map_or(0, |f| f.cost().div_ceil(8));
    budget.query((n * steps * passes).saturating_mul(1 + supports.len() + work))?;
    let index = |i: usize, j: usize| {
        if i < w && j < h {
            Ok(i + j * w)
        } else {
            Err("pin or stitch lies outside grid")
        }
    };
    let mut fixed = vec![false; n];
    let mut targets = vec![];
    let pins: Vec<Vec<Value>> = option(&mut a, "pins", vec![])?;
    for pin in pins {
        if !(2..=3).contains(&pin.len()) {
            return Err("pins need [column,row] with an optional XYZ target".into());
        }
        let i = index(decode(pin[0].clone())?, decode(pin[1].clone())?)?;
        if fixed[i] {
            return Err(format!("duplicate pin at {},{}", pin[0], pin[1]));
        }
        fixed[i] = true;
        let pos = if pin.len() == 3 {
            decode(pin[2].clone())?
        } else {
            p[i]
        };
        if pos.y < floor + clearance
            || supports
                .iter()
                .any(|(q, r)| pos.distance(*q) < *r + clearance - 1e-12)
            || distance(pos)? < -1e-12
        {
            return Err("pin target intersects floor or support".into());
        }
        targets.push((i, pos));
    }
    let mut links = vec![];
    let mut add = |i: usize, j: usize, length: f64, weight: f64| {
        if weight > 0. && (!fixed[i] || !fixed[j]) {
            links.push(Link {
                i,
                j,
                length,
                weight: if fixed[i] || fixed[j] {
                    weight
                } else {
                    weight * 0.5
                },
            });
        }
    };
    for j in 0..h {
        for i in 0..w {
            let from = i + j * w;
            for (dx, dy, k) in [
                (1, 0, stretch),
                (0, 1, stretch),
                (1, 1, stretch * 0.65),
                (-1, 1, stretch * 0.65),
                (2, 0, bend),
                (0, 2, bend),
            ] {
                let Some(x) = i.checked_add_signed(dx) else {
                    continue;
                };
                if x < w && j + dy < h {
                    let to = x + (j + dy) * w;
                    let len = p[from].distance(p[to]);
                    if len < 1e-12 {
                        return Err("rest grid contains coincident neighbors".into());
                    }
                    add(from, to, len, k);
                }
            }
        }
    }
    let stitches: Vec<[usize; 4]> = option(&mut a, "stitches", vec![])?;
    if stitches.len() > n {
        return Err("more stitches than grid points".into());
    }
    let seam = option(&mut a, "seam", 0.)?;
    if seam < 0. {
        return Err("seam distance must be nonnegative".into());
    }
    for [i, j, x, y] in stitches {
        let (u, v) = (index(i, j)?, index(x, y)?);
        if u == v || (fixed[u] && fixed[v]) {
            return Err("stitches require distinct nodes, at least one free".into());
        }
        add(u, v, seam, 1.);
    }
    let rest = strain.is_finite().then(|| p.clone());
    for (i, q) in targets {
        p[i] = q;
    }
    let mut previous = p.clone();
    let mut load = vec![gravity; n];
    for step in 0..steps {
        if pressure != 0. {
            for i in 0..n {
                let column = i % w;
                let du = p[i + usize::from(column + 1 < w)] - p[i - usize::from(column > 0)];
                let dv = p[if i + w < n { i + w } else { i }] - p[if i >= w { i - w } else { i }];
                load[i] = gravity
                    + du.cross(dv)
                        .try_normalize()
                        .ok_or("singular pressure normal")?
                        * pressure;
            }
        }
        for i in 0..n {
            if !fixed[i] {
                let old = p[i];
                p[i] += (old - previous[i]) * (1. - damping) + load[i] * (dt * dt);
                previous[i] = old;
            }
        }
        for pass in 0..passes {
            // Alternating direction avoids a permanent directional bias.
            for k in 0..links.len() {
                let Link {
                    i,
                    j,
                    length,
                    weight,
                } = links[if (step * passes + pass) % 2 == 0 {
                    k
                } else {
                    links.len() - 1 - k
                }];
                let d = p[j] - p[i];
                if let Some(axis) = d.try_normalize() {
                    let delta = (d - axis * length) * weight;
                    if !fixed[i] {
                        p[i] += delta;
                    }
                    if !fixed[j] {
                        p[j] -= delta;
                    }
                }
            }
            for (i, v) in p.iter_mut().enumerate() {
                if fixed[i] {
                    continue;
                }
                let before = *v;
                for &(center, radius) in &supports {
                    let r = radius + clearance;
                    let d = *v - center;
                    if d.length_squared() < r * r {
                        *v = center + d.try_normalize().unwrap_or(DVec3::Y) * r;
                    }
                }
                let gap = distance(*v)?;
                if gap < 0. {
                    let h = 1e-6;
                    let diff = |axis: DVec3| -> Result<f64> {
                        Ok(distance(*v + h * axis)? - distance(*v - h * axis)?)
                    };
                    let g = DVec3::new(diff(DVec3::X)?, diff(DVec3::Y)?, diff(DVec3::Z)?);
                    *v -= g
                        .try_normalize()
                        .ok_or("collider gradient vanishes inside the support")?
                        * gap;
                }
                v.y = v.y.max(floor + clearance);
                if friction > 0.
                    && let Some(normal) = (*v - before).try_normalize()
                {
                    let motion = *v - previous[i];
                    previous[i] += (motion - normal * motion.dot(normal)) * friction;
                }
            }
        }
    }
    if p.iter().any(|q| !q.is_finite()) {
        return Err("non-finite settlement".into());
    }
    for (i, &v) in p.iter().enumerate() {
        if distance(v)? < -1e-7
            || supports
                .iter()
                .any(|(q, r)| v.distance(*q) < r + clearance - 1e-7)
        {
            return Err(format!("node {i} remains inside a support after settling"));
        }
        if let Some(rest) = &rest {
            for j in [i + 1, i + w] {
                if j >= n || (j == i + 1 && j % w == 0) {
                    continue;
                }
                let stretch = v.distance(p[j]) / rest[i].distance(rest[j]) - 1.;
                if stretch > strain + 1e-10 {
                    return Err(format!(
                        "edge {i} to {j} extension {stretch} exceeds max_strain {strain}"
                    ));
                }
            }
        }
    }
    Ok(Value::Array(
        p.chunks_exact(w).map(|row| json!(row)).collect(),
    ))
}
