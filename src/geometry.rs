use crate::{Mesh, Result, spec::Form};
use glam::{Vec2, Vec3};
use std::f32::consts::{FRAC_PI_2, TAU};

pub fn require(ok: bool, msg: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(format!("E200 {msg}"))
    }
}

fn circle(n: usize, r: f32, y: f32) -> Vec<Vec3> {
    if r == 0. {
        return vec![Vec3::Y * y];
    }
    (0..n)
        .map(|i| {
            let (s, c) = (TAU * i as f32 / n as f32).sin_cos();
            Vec3::new(r * c, y, -r * s)
        })
        .collect()
}

// Join rings with a common correspondence. Axis endpoints collapse to one
// vertex; only texture coordinates wrap. A closed profile makes a through bore.
pub(crate) fn skin(rows: Vec<Vec<Vec3>>, closed: bool) -> Result<Mesh> {
    let mut mesh = Mesh::default();
    let n = rows.iter().map(Vec::len).max().unwrap_or(0);
    require(
        n >= 3 && rows.len() * n <= 300_000,
        "invalid or oversized surface grid",
    )?;
    let mut starts = Vec::new();
    let mut u = Vec::new();
    for row in &rows {
        starts.push(mesh.points.len());
        mesh.points.extend_from_slice(row);
        let mut lengths = vec![0.];
        for i in 0..n {
            lengths.push(lengths[i] + row[i % row.len()].distance(row[(i + 1) % row.len()]));
        }
        u.push(lengths);
    }
    let at = |j: usize, i: usize| starts[j] + i % rows[j].len();
    let mut v = 0.;
    for a in 0..rows.len() - usize::from(!closed) {
        let b = (a + 1) % rows.len();
        let dv = (0..n)
            .map(|i| mesh.points[at(a, i)].distance(mesh.points[at(b, i)]))
            .sum::<f32>()
            / n as f32;
        for i in 0..n {
            let ids = [at(a, i), at(a, i + 1), at(b, i + 1), at(b, i)];
            let width = if rows[a].len() == 1 { &u[b] } else { &u[a] };
            let upper = if rows[b].len() == 1 { width } else { &u[b] };
            let uv = [
                Vec2::new(width[i], v),
                Vec2::new(width[i + 1], v),
                Vec2::new(upper[i + 1], v + dv),
                Vec2::new(upper[i], v + dv),
            ];
            for order in [[0, 1, 2], [0, 2, 3]] {
                let t = order.map(|k| ids[k]);
                if t[0] != t[1] && t[1] != t[2] {
                    let normalized = std::array::from_fn::<_, 4, _>(|k| {
                        let row = if k < 2 { width } else { upper };
                        let x = if (k < 2 && rows[a].len() == 1) || (k >= 2 && rows[b].len() == 1) {
                            (row[i] + row[i + 1]) * 0.5
                        } else {
                            uv[k].x
                        };
                        Vec2::new(x / row[n], uv[k].y)
                    });
                    mesh.charts.push(0);
                    mesh.wrapped.push(order.map(|k| normalized[k]));
                    mesh.face(t, order.map(|k| uv[k]))
                }
            }
        }
        v += dv;
    }
    for uv in mesh.wrapped.iter_mut().flatten() {
        uv.y = 1. - uv.y / v;
    }
    if !closed {
        for j in [0, rows.len() - 1] {
            if rows[j].len() == 1 {
                continue;
            }
            let center = rows[j].iter().copied().sum::<Vec3>() / n as f32;
            let idx = mesh.points.len();
            mesh.points.push(center);
            let x = (rows[j][0] - center).normalize_or_zero();
            let y = x.cross(rows[j][1] - center).normalize_or_zero().cross(x);
            let project = |p: Vec3| Vec2::new((p - center).dot(x), (p - center).dot(y));
            let (lo, hi) = rows[j]
                .iter()
                .map(|&p| project(p))
                .fold((Vec2::INFINITY, Vec2::NEG_INFINITY), |(lo, hi), p| {
                    (lo.min(p), hi.max(p))
                });
            for i in 0..n {
                let mut t = [idx, at(j, i), at(j, i + 1)];
                if j == 0 {
                    t.swap(1, 2)
                }
                let uv = t.map(|k| project(mesh.points[k]));
                mesh.charts.push(if j == 0 { 1 } else { 2 });
                mesh.wrapped.push(uv.map(|p| (p - lo) / (hi - lo)));
                mesh.face(t, uv);
            }
        }
    }
    Ok(mesh)
}

// Shape-preserving cubic Hermite interpolation on non-uniform stations.
// Zero tangents at extrema keep radii within adjacent sample bounds.
fn sample<const N: usize>(keys: &[[f32; N]], steps: usize) -> Result<Vec<[f32; N]>> {
    require(
        (2..=128).contains(&keys.len()) && keys.windows(2).all(|p| p[1][0] > p[0][0]),
        "provide 2..128 stations in strictly increasing height order",
    )?;
    let slope = |i: usize, k: usize| (keys[i + 1][k] - keys[i][k]) / (keys[i + 1][0] - keys[i][0]);
    let tangent = |i: usize, k: usize| {
        if i == 0 {
            return slope(0, k);
        }
        if i + 1 == keys.len() {
            return slope(i - 1, k);
        }
        let (a, b) = (slope(i - 1, k), slope(i, k));
        if a * b <= 0. {
            0.
        } else {
            2. * a * b / (a + b)
        }
    };
    let mut out = Vec::new();
    for (i, p) in keys.windows(2).enumerate() {
        let h = p[1][0] - p[0][0];
        for s in 0..steps {
            let t = s as f32 / steps as f32;
            out.push(std::array::from_fn(|k| {
                let a = p[0][k];
                let b = p[1][k];
                a + (b - a) * t * t * (3. - 2. * t)
                    + h * t * (1. - t) * ((1. - t) * tangent(i, k) - t * tangent(i + 1, k))
            }));
        }
    }
    out.push(*keys.last().unwrap());
    Ok(out)
}

fn turned(n: usize, outer: f32, inner: f32, height: f32, b: f32) -> Result<Mesh> {
    require(
        outer > inner
            && inner >= 0.
            && height > 0.
            && b >= 0.
            && 2. * b < height
            && 2. * b < outer - inner,
        "need outer > inner >= 0 and bevel smaller than half the height and wall thickness",
    )?;
    let mut rows = Vec::new();
    let k = (n / 16).clamp(2, 8);
    for corner in 0..if inner > 0. { 4 } else { 2 } {
        let r = if corner < 2 { outer - b } else { inner + b };
        let y = if corner == 0 || corner == 3 {
            b
        } else {
            height - b
        };
        for i in 0..=if b > 0. { k } else { 0 } {
            let t = (corner as f32 - 1. + i as f32 / k as f32) * FRAC_PI_2;
            rows.push(circle(n, r + b * t.cos(), y + b * t.sin()))
        }
    }
    skin(rows, inner > 0.)
}

fn rounded([y, w, d, r]: [f32; 4], k: usize) -> Result<Vec<Vec3>> {
    require(
        r > 0. && 2. * r < w.min(d),
        "loft corner radius must be positive and less than half the smaller span",
    )?;
    let mut row = Vec::new();
    for j in 0..4 {
        let x = (0.5 * w - r) * if j == 0 || j == 3 { 1. } else { -1. };
        let z = (0.5 * d - r) * if j < 2 { -1. } else { 1. };
        for i in 0..=k {
            let t = FRAC_PI_2 * (j as f32 + i as f32 / k as f32);
            row.push(Vec3::new(x + r * t.cos(), y, z - r * t.sin()))
        }
    }
    Ok(row)
}

fn extrude(poly: &[Vec2], height: f32) -> Result<Mesh> {
    require(
        height > 0. && (3..=128).contains(&poly.len()),
        "use a positive height and 3..128 polygon corners",
    )?;
    let mut p = poly.to_vec();
    if (p[1] - p[0]).perp_dot(p[2] - p[0]) > 0. {
        p.reverse()
    }
    for i in 0..p.len() {
        let j = (i + 1) % p.len();
        require(
            p.iter()
                .enumerate()
                .all(|(k, &v)| k == i || k == j || (p[j] - p[i]).perp_dot(v - p[i]) < 0.),
            "extrude needs a strictly convex polygon without repeated or collinear points",
        )?;
    }
    skin(
        [0., height]
            .map(|y| p.iter().map(|q| Vec3::new(q.x, y, q.y)).collect())
            .to_vec(),
        false,
    )
}

// Exact circular fillets. Reject bends which would overlap on an intervening
// segment instead of silently folding the tube back through itself.
fn sweep(path: &[Vec3], r: f32, b: f32, n: usize) -> Result<Mesh> {
    require(
        (2..=128).contains(&path.len()) && r > 0. && b >= 0.,
        "sweep requires 2..128 points, positive radius and nonnegative bend",
    )?;
    let dirs = path
        .windows(2)
        .enumerate()
        .map(|(i, p)| {
            (p[1] - p[0]).try_normalize().ok_or_else(|| {
                format!(
                    "E211 coincident path points at stations {i} and {}. Remove a duplicate waypoint",
                    i + 1
                )
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let mut turns = vec![0.; path.len()];
    for (j, pair) in dirs.windows(2).enumerate() {
        let theta = pair[0].cross(pair[1]).length().atan2(pair[0].dot(pair[1]));
        if theta >= std::f32::consts::PI - 0.0005 {
            return Err(format!(
                "E200 path reverses direction at station {}. Add an intermediate waypoint",
                j + 1
            ));
        }
        if theta >= 1e-4 {
            turns[j + 1] = theta;
        }
    }
    // A circular fillet uses bend*tan(turn/2) on each adjacent segment.
    // Report the limiting pair even when the first failed pair is longer.
    let cut = |i: usize| (turns[i] * 0.5).tan();
    let mut limit = f32::INFINITY;
    let mut segment = 0;
    for (i, pair) in path.windows(2).enumerate() {
        let available = pair[0].distance(pair[1]) - 1e-6;
        if available <= 0. {
            return Err(format!(
                "E200 sweep segment too short at stations {i} and {}. Separate waypoints by more than 1 micrometre",
                i + 1
            ));
        }
        let cost = cut(i) + cut(i + 1);
        if cost > 0. && available / cost < limit {
            limit = available / cost;
            segment = i;
        }
    }
    if b >= limit || (path.len() > 2 && b <= r) {
        let hint = if limit.is_finite() {
            format!(
                "Stations {segment} and {} limit bend to below {limit} m. {}",
                segment + 1,
                if r >= limit {
                    "Reduce radius or space waypoints farther apart."
                } else {
                    "Choose bend strictly between radius and this limit."
                }
            )
        } else {
            "The path is straight. Remove intermediate stations or increase bend.".to_owned()
        };
        return Err(format!(
            "E200 sweep bend does not fit. Need bend > radius for corners, got bend {b} m and radius {r} m. {hint}"
        ));
    }
    let mut stations = vec![(path[0], dirs[0])];
    for i in 1..path.len() {
        let prev = dirs[i - 1];
        if i == dirs.len() {
            stations.push((path[i], prev));
            break;
        }
        let theta = turns[i];
        if theta == 0. {
            continue;
        }
        let axis = prev.cross(dirs[i]).normalize();
        let used = b * cut(i);
        let center = path[i] - used * prev + b * axis.cross(prev);
        let k = ((theta * n as f32 / TAU).ceil() as usize).max(3);
        for j in 0..=k {
            let d = glam::Quat::from_axis_angle(axis, theta * j as f32 / k as f32) * prev;
            stations.push((center - b * axis.cross(d), d))
        }
    }
    let mut x = dirs[0].any_orthonormal_vector();
    let mut last = dirs[0];
    let mut rows = Vec::new();
    for (p, d) in stations {
        x = glam::Quat::from_rotation_arc(last, d) * x;
        x = (x - x.dot(d) * d).normalize();
        last = d;
        let z = x.cross(d);
        rows.push(
            circle(n, r, 0.)
                .iter()
                .map(|q| p + x * q.x + z * q.z)
                .collect(),
        )
    }
    skin(rows, false)
}

// Build all six patches on the same integer lattice. Project the boundary
// onto a box dilated by a sphere, with exact planar faces and round corners.
fn rounded_box(size: Vec3, b: f32, n: usize) -> Result<Mesh> {
    let mut mesh = Mesh::default();
    let mut vertices = std::collections::HashMap::new();
    let k = (n / 32).clamp(1, 5);
    let half = size * 0.5;
    let core = half - b;
    let dims = size.to_array().map(|d| {
        let spans = ((d - 2. * b) * k as f32 / (b * 55.)).ceil().clamp(1., 64.) as usize;
        spans + 2 * k
    });
    let point = |coord: [usize; 3]| {
        let p = Vec3::from_array(std::array::from_fn(|i| {
            let j = coord[i];
            if j < k {
                -half[i] + b * j as f32 / k as f32
            } else if j > dims[i] - k {
                half[i] - b * (dims[i] - j) as f32 / k as f32
            } else {
                core[i] * (2. * (j - k) as f32 / (dims[i] - 2 * k) as f32 - 1.)
            }
        }));
        let q = p.clamp(-core, core);
        let normal = (p - q).normalize();
        (q + normal * b + Vec3::Y * half.y, normal)
    };
    for axis in 0..3 {
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        for high in [false, true] {
            let chart = (axis * 2 + usize::from(high)) as u32;
            for x in 0..dims[u] {
                for y in 0..dims[v] {
                    let ids = [(x, y), (x + 1, y), (x + 1, y + 1), (x, y + 1)].map(|(i, j)| {
                        let mut coord = [0; 3];
                        if high {
                            coord[axis] = dims[axis]
                        }
                        coord[u] = i;
                        coord[v] = j;
                        *vertices.entry(coord).or_insert_with(|| {
                            let (pos, normal) = point(coord);
                            mesh.points.push(pos);
                            mesh.implicit_normals.push(normal);
                            mesh.points.len() - 1
                        })
                    });
                    for mut t in [[ids[0], ids[1], ids[2]], [ids[0], ids[2], ids[3]]] {
                        if !high {
                            t.swap(1, 2)
                        }
                        let uv = t.map(|i| {
                            let p = mesh.points[i] + half - Vec3::Y * half.y;
                            Vec2::new(p[u], p[v])
                        });
                        mesh.charts.push(chart);
                        mesh.wrapped
                            .push(uv.map(|p| p / Vec2::new(size[u], size[v])));
                        mesh.face(t, uv);
                    }
                }
            }
        }
    }
    Ok(mesh)
}

// Only undeformed axial solids have this chart convention and a known cap
// plane. Pin both sides of a smooth rim, leaving sharp walls independent.
// Otherwise even a tiny fillet tips the normals across an entire cap fan.
fn planar_caps(mesh: &mut Mesh, crease: f32) {
    let mut rim = vec![0i8; mesh.points.len()];
    for ((tri, &chart), ns) in mesh
        .triangles
        .iter()
        .zip(&mesh.charts)
        .zip(&mut mesh.normals)
    {
        let sign = match chart {
            1 => -1,
            2 => 1,
            _ => continue,
        };
        *ns = [Vec3::Y * f32::from(sign); 3];
        for &i in tri {
            rim[i] = sign;
        }
    }
    for ((tri, &chart), ns) in mesh
        .triangles
        .iter()
        .zip(&mesh.charts)
        .zip(&mut mesh.normals)
    {
        if chart == 0 {
            for (&i, n) in tri.iter().zip(ns) {
                let y = f32::from(rim[i]);
                if n.y * y > crease.to_radians().cos() {
                    *n = Vec3::Y * y;
                }
            }
        }
    }
}

pub(crate) fn shade(form: &Form, mesh: &mut Mesh, crease: f32) {
    match form {
        Form::Box { bevel, .. } if *bevel > 0. => {
            // Use the sphere gradient computed before translating the box.
            // Reconstructing it from final positions loses precision on small fillets.
            for (tri, ns) in mesh.triangles.iter().zip(&mut mesh.normals) {
                *ns = tri.map(|i| mesh.implicit_normals[i]);
            }
        }
        Form::Panel {
            rows,
            back,
            edge_radius,
            ..
        } => {
            crate::adaptive::shade(mesh);
            if edge_radius.is_some() {
                crate::panel::shade_fillets(rows, *back, mesh);
            }
        }
        Form::Loft { .. } | Form::ProfileLoft(_) | Form::Cylinder { .. } | Form::Revolve { .. } => {
            planar_caps(mesh, crease);
        }
        _ => {}
    }
    crate::profiles::shade(form, mesh);
}

pub fn build(form: &Form, n: usize, route: &[Vec3], lod: usize) -> Result<(Mesh, f32)> {
    let mut crease = 55.;
    let steps = (n / 8).clamp(2, 10);
    let mesh = match form {
        Form::PrintOn(_) | Form::Reflect(_) | Form::Blend(_) | Form::Bridge(_) | Form::Patch(_) => {
            return Err("form needs scene inputs".into());
        }
        Form::Indexed(i) => {
            crease = i
                .crease
                .unwrap_or(if i.subdivisions == 0 { 55. } else { 180. });
            i.build(lod)?
        }
        Form::Envelope(e) => {
            crease = 120.;
            e.build(n, lod)?
        }
        Form::Sdf(sdf) => {
            crease = 120.;
            sdf.build(n, lod)?
        }
        Form::Implicit(field) => {
            crease = 120.;
            field.build(n, lod)?
        }
        Form::Plate(p) => {
            // Keep machined faces flat across a 45-degree chamfer.
            crease = 36.;
            p.build(n, lod)?
        }
        Form::ProfileLoft(p) => p.build_lod(n, lod)?,
        Form::ProfileSweep(p) => p.build(n)?,
        Form::Panel {
            openings,
            rows,
            back,
            tolerance,
            edge_radius,
            edge_steps,
            ..
        } => {
            require(
                edge_steps.is_none() || edge_radius.is_some(),
                "panel edge_steps requires edge_radius",
            )?;
            if let Some(radius) = edge_radius {
                require(
                    tolerance.is_none() && openings.is_empty(),
                    "panel edge_radius needs a standalone skin without whole-row tolerance or openings",
                )?;
                crate::panel::build_fillets(rows, *back, *radius, edge_steps.unwrap_or(5))?
            } else if let Some(t) = tolerance {
                require(
                    openings.is_empty(),
                    "adaptive panels with openings need a fixed grid. Remove tolerance",
                )?;
                crate::adaptive::build(rows, *back, t * (1 << lod) as f32)?
            } else {
                crate::panel::build_openings(rows, *back, openings)?
            }
        }
        Form::Box {
            width,
            height,
            depth,
            bevel,
        } => {
            let (w, h, d, b) = (*width, *height, *depth, *bevel);
            require(
                b >= 0. && 2. * b < w.min(h).min(d),
                "box needs positive spans and bevel smaller than half any span",
            )?;
            if b == 0. {
                crease = 0.5;
                extrude(
                    &[
                        Vec2::new(-w, -d),
                        Vec2::new(-w, d),
                        Vec2::new(w, d),
                        Vec2::new(w, -d),
                    ]
                    .map(|p| p * 0.5),
                    h,
                )?
            } else {
                rounded_box(Vec3::new(w, h, d), b, n)?
            }
        }
        Form::Ellipsoid { radii } => {
            require(radii.min_element() > 0., "ellipsoid radii must be positive")?;
            let k = n / 2;
            let rows = (0..=k)
                .map(|i| {
                    let a = FRAC_PI_2 * (2. * i as f32 / k as f32 - 1.);
                    let r = if i == 0 || i == k { 0. } else { a.cos() };
                    circle(n, r, a.sin() + 1.)
                        .into_iter()
                        .map(|p| p * *radii)
                        .collect()
                })
                .collect();
            skin(rows, false)?
        }
        Form::Cylinder {
            radius,
            height,
            bevel,
            sides,
        } => {
            let count = sides.unwrap_or(n);
            require((3..=192).contains(&count), "sides must be 3..192")?;
            if sides.is_some() {
                crease = 0.5
            }
            turned(count, *radius, 0., *height, *bevel)?
        }
        Form::Ring {
            outer,
            inner,
            height,
            bevel,
        } => {
            require(*inner > 0., "ring inner radius must be positive")?;
            turned(n, *outer, *inner, *height, *bevel)?
        }
        Form::Revolve { profile, smooth } => {
            let keys = profile.iter().map(|p| [p.y, p.x]).collect::<Vec<_>>();
            let data = sample(&keys, if *smooth { steps } else { 1 })?;
            require(
                data.iter()
                    .enumerate()
                    .all(|(i, p)| p[1] > 0. || (p[1] == 0. && (i == 0 || i + 1 == data.len()))),
                "radius must be positive except at the two poles",
            )?;
            skin(data.iter().map(|p| circle(n, p[1], p[0])).collect(), false)?
        }
        Form::Loft { sections, smooth } => {
            let data = sample(sections, if *smooth { steps } else { 1 })?;
            skin(
                data.into_iter()
                    .map(|s| rounded(s, (n / 8).max(2)))
                    .collect::<Result<_>>()?,
                false,
            )?
        }
        Form::Extrude {
            polygon,
            height,
            plane,
            reverse,
        } => {
            crease = 0.5;
            let sign = Vec2::new(1., plane.v(*reverse));
            extrude(
                &polygon.iter().map(|p| *p * sign).collect::<Vec<_>>(),
                *height,
            )?
        }
        Form::Sweep { path, radius, bend } => sweep(path, *radius, *bend, (n / 2).max(8))?,
        Form::Pipe { radius, bend, .. } => sweep(route, *radius, *bend, (n / 2).max(8))?,
    };
    let mut mesh = mesh;
    crate::adaptive::simplify(&mut mesh, form, lod)?;
    Ok((mesh, crease))
}
