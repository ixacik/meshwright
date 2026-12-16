//! Reduce a sampled panel without introducing T junctions. Test every source
//! point against the same diagonal used in panel::build_openings, including boundaries.
use crate::{Mesh, Result, geometry::require};
use glam::Vec3;
use std::collections::BTreeSet;

pub(crate) fn build(rows: &[Vec<Vec3>], back: Vec3, tolerance: f32) -> Result<Mesh> {
    let w = rows.first().map_or(0, Vec::len);
    let h = rows.len();
    require(
        w >= 2 && h >= 2 && h <= 150_000 / w && rows.iter().all(|r| r.len() == w),
        "adaptive panel needs a rectangular grid of 2x2 to 150000 points",
    )?;
    require(
        tolerance > 0. && tolerance.is_finite(),
        "adaptive tolerance must be positive",
    )?;
    let mut xs = BTreeSet::from([0, w - 1]);
    let mut ys = BTreeSet::from([0, h - 1]);
    // Bound worst-case work on pathological grids. Falling back to all
    // samples always satisfies the requested tolerance.
    for pass in 0..96 {
        // A single new row can fix many cells. Start with the worst sample
        // globally to avoid inserting redundant lines, then batch refinements.
        let mut largest = 0.;
        let mut global = None;
        let cols: Vec<_> = xs.iter().copied().collect();
        let lines: Vec<_> = ys.iter().copied().collect();
        for y in lines.windows(2) {
            let (j, l) = (y[0], y[1]);
            for x in cols.windows(2) {
                let (i, k) = (x[0], x[1]);
                if k == i + 1 && l == j + 1 {
                    continue;
                }
                let (a, b, c, d) = (rows[j][i], rows[j][k], rows[l][k], rows[l][i]);
                let mut worst = tolerance * tolerance;
                let mut pick = None;
                for (v, row) in rows[j..=l].iter().enumerate() {
                    let t = v as f32 / (l - j) as f32;
                    for (u, p) in row[i..=k].iter().enumerate() {
                        let s = u as f32 / (k - i) as f32;
                        let q = a * (1. - s.max(t))
                            + b * (s - t).max(0.)
                            + c * s.min(t)
                            + d * (t - s).max(0.);
                        let error = p.distance_squared(q);
                        if error > worst {
                            worst = error;
                            pick = Some((i + u, j + v));
                        }
                    }
                }
                if let Some((x, y)) = pick {
                    if pass < 64 {
                        if worst > largest {
                            largest = worst;
                            global = Some((x, y));
                        }
                    } else {
                        xs.insert(x);
                        ys.insert(y);
                    }
                }
            }
        }
        if let Some((x, y)) = global {
            xs.insert(x);
            ys.insert(y);
        }
        if xs.len() == cols.len() && ys.len() == lines.len() {
            let reduced = lines
                .iter()
                .map(|&j| cols.iter().map(|&i| rows[j][i]).collect())
                .collect::<Vec<_>>();
            let Ok(mut mesh) = crate::panel::build_openings(&reduced, back, &[]) else {
                break;
            };
            // Preserve the authored wrap parameterization, including walls.
            for (uv, &chart) in mesh.wrapped.iter_mut().zip(&mesh.charts) {
                for point in uv {
                    let remap = |v: f32, indices: &[usize], n: usize| {
                        indices[(v * (indices.len() - 1) as f32).round() as usize] as f32
                            / (n - 1) as f32
                    };
                    point.x = if chart == 3 || chart == 5 {
                        remap(point.x, &lines, h)
                    } else {
                        remap(point.x, &cols, w)
                    };
                    if chart < 2 {
                        point.y = remap(point.y, &lines, h);
                    }
                }
            }
            mesh.grid_size = Some([w, h]);
            return Ok(mesh);
        }
    }
    crate::panel::build_openings(rows, back, &[])
}

// Unlike the whole-row reducer, operate on *complete cells* after trimming.
// Replace only an interior square at a time, retaining every boundary edge.
// Front/back are paired, hence even a thin panel keeps its exact extrusion.
use crate::spec::Form;
use glam::Vec2;

#[derive(Clone, Copy, Default)]
struct Cell {
    faces: [usize; 2],
    count: usize,
}

struct Reduction<'a> {
    mesh: &'a Mesh,
    ids: Vec<usize>,
    cells: Vec<Cell>,
    stride: usize,
    distance2: f32,
    cos: f32,
    axis: Vec3,
    attributes: &'a [(Vec2, Vec2)],
}

impl Reduction<'_> {
    fn fan(&self, start: usize, side: usize, out: &mut Vec<[usize; 3]>) -> bool {
        let w = self.stride;
        let mut normal = Vec3::ZERO;
        // An incomplete cell contains a trim, a cut or a split. The first
        // ring of unmodified cells also preserves derivatives at the edges.
        for j in 0..side {
            for i in 0..side {
                let cell = self.cells[start + j * w + i];
                if cell.count != 2 {
                    return false;
                }
                for face in cell.faces {
                    let [a, b, c] = self.mesh.triangles[face].map(|id| self.mesh.points[id]);
                    normal += (b - a).cross(c - a);
                }
            }
        }
        let normal = normal.normalize_or_zero();
        let same_cone = |[a, b, c]: [usize; 3]| {
            let [a, b, c] = [a, b, c].map(|id| self.mesh.points[id]);
            let n = (b - a).cross(c - a);
            n.dot(normal) >= self.cos * n.length() && n.dot(self.axis) < 0.
        };
        let idx = |i, j| self.ids[start + j * w + i];
        let half = side / 2;
        let center = idx(half, half);
        let sample = self.mesh.points[center];
        for j in 0..side {
            for i in 0..side {
                for face in self.cells[start + j * w + i].faces {
                    if !same_cone(self.mesh.triangles[face]) {
                        return false;
                    }
                }
                // Follow a radial line from the center to interpolate the
                // perimeter chord, then test this original grid landmark.
                if i == 0 || j == 0 || (i == half && j == half) {
                    continue;
                }
                let (x, y) = (i as isize - half as isize, j as isize - half as isize);
                let d = x.unsigned_abs().max(y.unsigned_abs());
                let chord = |k: isize, at: &dyn Fn(usize) -> usize| {
                    let n = (k * half as isize + (d * half) as isize) as usize;
                    let a = self.mesh.points[at(n / d)];
                    let b = self.mesh.points[at((n / d + 1).min(side))];
                    a.lerp(b, (n % d) as f32 / d as f32)
                };
                let edge = if y.unsigned_abs() == d {
                    chord(x, &|k| idx(k, if y < 0 { 0 } else { side }))
                } else {
                    chord(y, &|k| idx(if x < 0 { 0 } else { side }, k))
                };
                if sample
                    .lerp(edge, d as f32 / half as f32)
                    .distance_squared(self.mesh.points[idx(i, j)])
                    > self.distance2
                {
                    return false;
                }
            }
        }
        let [a, b, c] = self.mesh.wrapped[self.cells[start].faces[0]];
        let reverse = (b - a).perp_dot(c - a) < 0.;
        for k in 0..side {
            for (p, q) in [
                (idx(k, 0), idx(k + 1, 0)),
                (idx(side, k), idx(side, k + 1)),
                (idx(k + 1, side), idx(k, side)),
                (idx(0, k + 1), idx(0, k)),
            ] {
                let face = if reverse {
                    [center, q, p]
                } else {
                    [center, p, q]
                };
                let [a, b, c] = face.map(|id| self.mesh.points[id]);
                let e = b - a;
                let f = c - a;
                let area = e.cross(f).length();
                let [a, b, c] = face.map(|id| self.attributes[id].1);
                // Reject a fold or collapse of the physical texture chart.
                let signed = (b - a).perp_dot(c - a);
                if (if reverse { -signed } else { signed }) <= 1e-16
                    || !same_cone(face)
                    || area <= 1e-14
                    || e.length_squared()
                        .max(f.length_squared())
                        .max((c - b).length_squared())
                        > area * 120.
                {
                    return false;
                }
                out.push(face);
            }
        }
        true
    }
}

pub(crate) fn simplify(mesh: &mut Mesh, form: &Form, lod: usize) -> Result<()> {
    let Form::Panel {
        tolerance,
        lod_error,
        screen,
        max_angle,
        back,
        ..
    } = form
    else {
        return Ok(());
    };
    let errors = match (lod_error, screen, tolerance) {
        (None, None, _) => {
            return require(
                max_angle.is_none(),
                "panel max_angle requires lod_error or screen",
            );
        }
        (Some(errors), None, None) => *errors,
        (None, Some(view), None) => [view.tolerance(0)?, view.tolerance(1)?, view.tolerance(2)?],
        _ => return Err("E200 choose one of panel tolerance, lod_error or screen".into()),
    };
    let angle = max_angle.unwrap_or(8.);
    require(
        angle > 0. && angle <= 60. && errors.iter().all(|e| e.is_finite() && *e >= 0.),
        "panel lod_error needs three nonnegative lengths and max_angle in (0,60] degrees",
    )?;
    let error = errors[lod.min(2)];
    let Some([w, h]) = mesh.grid_size else {
        return Ok(());
    };
    if error == 0. || w < 7 || h < 7 {
        return Ok(());
    }
    let density = Vec2::new((w - 1) as f32, (h - 1) as f32);
    let mut ids = vec![usize::MAX; w * h];
    let mut cells = vec![Cell::default(); w * h];
    let mut attrs = vec![(Vec2::ZERO, Vec2::ZERO); mesh.points.len()];
    let mut offset = None;
    // Both shell constructors interleave the two skin triangles then
    // append walls. Never modify a layer that doesn't have a matching mate.
    for (f, &ch) in mesh.charts.iter().enumerate() {
        if ch != 0 {
            continue;
        }
        let tri = mesh.triangles[f];
        if mesh.charts.get(f + 1) != Some(&1) {
            return Ok(());
        }
        let Some(n) = mesh.triangles[f + 1][0].checked_sub(tri[0]) else {
            return Ok(());
        };
        if offset.replace(n).is_some_and(|x| x != n)
            || mesh.triangles[f + 1] != [tri[0] + n, tri[2] + n, tri[1] + n]
        {
            return Ok(());
        }
        let q = mesh.wrapped[f].map(|p| p * density);
        let uv = q.map(Vec2::round);
        if (0..3).any(|k| (q[k] - uv[k]).abs().max_element() > 0.0001) {
            continue;
        }
        let [a, b, c] = uv;
        let lo = a.min(b).min(c);
        let hi = a.max(b).max(c);
        if hi - lo != Vec2::ONE || (b - a).perp_dot(c - a).abs() != 1. {
            continue;
        }
        for k in 0..3 {
            let i = uv[k].x as usize + uv[k].y as usize * w;
            if ids[i] != usize::MAX && ids[i] != tri[k] {
                return Ok(());
            }
            ids[i] = tri[k];
            attrs[tri[k]] = (mesh.wrapped[f][k], mesh.uv[f][k]);
        }
        let cell = &mut cells[lo.x as usize + lo.y as usize * w];
        if cell.count < 2 {
            cell.faces[cell.count] = f
        }
        cell.count += 1;
    }
    let Some(offset) = offset else { return Ok(()) };
    let mut killed = vec![false; mesh.triangles.len()];
    let mut faces = Vec::new();
    let mut reducer = Reduction {
        mesh,
        ids,
        cells,
        stride: w,
        distance2: error * error,
        cos: (0.5 * angle.to_radians()).cos(),
        axis: *back,
        attributes: &attrs,
    };
    // Convert cells adjacent to a hole into a fixed one-sample collar.
    let locked: Vec<_> = reducer.cells.iter().map(|c| c.count != 2).collect();
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let k = y * w + x;
            if [k - w, k + w, k - 1, k + 1].iter().any(|&a| locked[a]) {
                reducer.cells[k].count = 0;
            }
        }
    }
    for side in [16, 8, 4] {
        if w < side + 3 || h < side + 3 {
            continue;
        }
        for j in (1..h - side - 1).step_by(side) {
            for i in (1..w - side - 1).step_by(side) {
                let start = i + j * w;
                let count = faces.len();
                if !reducer.fan(start, side, &mut faces) {
                    faces.truncate(count);
                    continue;
                }
                for y in 0..side {
                    for x in 0..side {
                        let cell = &mut reducer.cells[start + y * w + x];
                        cell.count = 0;
                        for f in cell.faces {
                            killed[f] = true;
                            killed[f + 1] = true;
                        }
                    }
                }
            }
        }
    }
    if faces.is_empty() {
        return Ok(());
    }
    // Keep the original angle-weighted normal fan at every vertex touched
    // by a replacement, including unchanged triangles bordering a new fan.
    // Avoid smoothing a crease if the full fan cannot be shared.
    let mut normals = vec![Vec3::ZERO; mesh.points.len()];
    let mut first = vec![Vec3::ZERO; mesh.points.len()];
    for &v in faces.iter().flatten() {
        first[v] = Vec3::ONE;
    }
    let half_crease = 27.5_f32.to_radians().cos();
    for (t, &chart) in mesh.triangles.iter().zip(&mesh.charts) {
        if chart != 0 || t.iter().all(|&id| first[id] == Vec3::ZERO) {
            continue;
        }
        let [a, b, c] = t.map(|id| mesh.points[id]);
        let face = (b - a).cross(c - a).normalize_or_zero();
        for k in 0..3 {
            let id = t[k];
            if first[id] == Vec3::ZERO {
                continue;
            }
            if first[id] == Vec3::ONE {
                first[id] = face;
            }
            if face.dot(first[id]) < half_crease {
                first[id] = Vec3::ZERO;
                normals[id] = Vec3::ZERO;
                continue;
            }
            let p = mesh.points[id];
            let u = mesh.points[t[(k + 1) % 3]] - p;
            let v = mesh.points[t[(k + 2) % 3]] - p;
            normals[id] += face * u.cross(v).length().atan2(u.dot(v));
        }
    }
    let mut next = 0;
    for (f, &kill) in killed.iter().enumerate() {
        if !kill {
            mesh.triangles[next] = mesh.triangles[f];
            mesh.wrapped[next] = mesh.wrapped[f];
            mesh.uv[next] = mesh.uv[f];
            mesh.charts[next] = mesh.charts[f];
            next += 1;
        }
    }
    mesh.triangles.truncate(next);
    mesh.wrapped.truncate(next);
    mesh.uv.truncate(next);
    mesh.charts.truncate(next);
    for [a, b, c] in faces {
        for (tri, chart) in [([a, b, c], 0), ([a, c, b], 1)] {
            mesh.face(tri.map(|v| v + chart * offset), tri.map(|v| attrs[v].1));
            mesh.wrapped.push(tri.map(|v| attrs[v].0));
            mesh.charts.push(chart as u32);
        }
    }
    let mut map = vec![usize::MAX; mesh.points.len()];
    for &v in mesh.triangles.iter().flatten() {
        map[v] = 0;
    }
    let mut next = 0;
    for (i, id) in map.iter_mut().enumerate() {
        if *id == 0 {
            mesh.points[next] = mesh.points[i];
            let normal = if i < offset {
                normals[i]
            } else if i < offset * 2 {
                -normals[i - offset]
            } else {
                Vec3::ZERO
            };
            mesh.implicit_normals.push(normal.normalize_or_zero());
            *id = next;
            next += 1;
        }
    }
    mesh.points.truncate(next);
    for id in mesh.triangles.iter_mut().flatten() {
        *id = map[*id];
    }
    Ok(())
}

/// Restore the retained source derivatives only in automatic smooth mode.
/// Walls and hard fans keep their own per-corner shading.
pub(crate) fn shade(mesh: &mut Mesh) {
    let source = std::mem::take(&mut mesh.implicit_normals);
    if source.is_empty() {
        return;
    }
    for ((tri, ns), &chart) in mesh
        .triangles
        .iter()
        .zip(&mut mesh.normals)
        .zip(&mesh.charts)
    {
        if chart >= 2 {
            continue;
        }
        for (&id, n) in tri.iter().zip(ns) {
            if let Some(&v) = source.get(id)
                && v.dot(*n) > 0.9
            {
                *n = v;
            }
        }
    }
}
