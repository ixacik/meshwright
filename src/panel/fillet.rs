//! Two circumscribed, tangent circular rolls on the outer loop of a panel.
//! Original side planes act as supports so the outline stays in place.
use crate::{Mesh, Result, geometry::require};
use glam::{Vec2, Vec3};

struct Corner {
    p: Vec3,
    outward: Vec3,
    slope: f32,
}

impl Corner {
    /// Section coordinates are outward distance and distance along the
    /// extrusion. In this frame the face has slope -s. A circle tangent
    /// to the wall has center (-r,r*(s+sqrt(1+s*s))) in section space.
    fn point(&self, radius: f32, back: Vec3, underside: bool, fraction: f32) -> Vec3 {
        let sign = if underside { -1. } else { 1. };
        let s = sign * self.slope;
        let angle = (1. - fraction) * 1f32.atan2(-s);
        let (sn, cs) = angle.sin_cos();
        let depth = radius * (s + s.hypot(1.) - sn);
        let base = if underside { self.p + back } else { self.p };
        base + self.outward * (radius * (cs - 1.)) + back.normalize() * (sign * depth)
    }
}

pub(crate) fn build(rows: &[Vec<Vec3>], back: Vec3, radius: f32, steps: usize) -> Result<Mesh> {
    require(
        radius.is_finite() && radius > 0. && 2. * radius < back.length(),
        "panel edge_radius must be positive and less than half the extrusion thickness",
    )?;
    require((2..=24).contains(&steps), "panel edge_steps must be 2..24")?;
    let mut m = super::build_openings(rows, back, &[])?;
    let w = rows[0].len();
    let h = rows.len();
    let n = w * h;
    let count = 2 * (w + h - 2);
    require(
        m.points.len() + 2 * steps * count <= 300000,
        "rounded panel exceeds 300000 vertices. Reduce edge_steps or grid resolution",
    )?;
    let front = 4 * (w - 1) * (h - 1);
    m.triangles.truncate(front);
    m.wrapped.truncate(front);
    m.uv.truncate(front);
    m.charts.truncate(front);
    let loop_ids: Vec<_> = (0..w - 1)
        .chain((0..h - 1).map(|y| y * w + w - 1))
        .chain((1..w).rev().map(|x| (h - 1) * w + x))
        .chain((1..h).rev().map(|y| y * w))
        .collect();
    let reverse = (rows[0][1] - rows[0][0])
        .cross(rows[1][0] - rows[0][0])
        .dot(back)
        > 0.;
    let axis = back.normalize();
    let side = |i: usize| {
        let p = m.points[loop_ids[i]];
        let q = m.points[loop_ids[(i + 1) % count]];
        axis.cross(q - p).normalize_or_zero() * if reverse { -1. } else { 1. }
    };
    let mut corners = Vec::with_capacity(count);
    let mut lengths = vec![0.];
    for (i, &id) in loop_ids.iter().enumerate() {
        let a = side((i + count - 1) % count);
        let b = side(i);
        let den = 1. + a.dot(b);
        if den < 0.02 {
            return Err(format!(
                "E200 panel edge_radius reaches an acute corner at perimeter sample {i}. Round the plan outline or split the panel"
            ));
        }
        let outward = (a + b) / den;
        let (x, y) = (id % w, id / w);
        let u = rows[y][(x + 1).min(w - 1)] - rows[y][x.saturating_sub(1)];
        let v = rows[(y + 1).min(h - 1)][x] - rows[y.saturating_sub(1)][x];
        let normal = u.cross(v);
        let slope = normal.dot(outward) / normal.dot(axis);
        if !slope.is_finite() || 2. * radius * slope.hypot(1.) >= back.length() {
            return Err(format!(
                "E200 panel edge_radius exceeds available wall at grid [{x},{y}]. Reduce radius or increase thickness"
            ));
        }
        let p = m.points[id];
        lengths.push(lengths[i] + p.distance(m.points[loop_ids[(i + 1) % count]]));
        corners.push(Corner { p, outward, slope });
    }
    for (i, &id) in loop_ids.iter().enumerate() {
        m.points[id] = corners[i].point(radius, back, false, 0.);
        m.points[id + n] = corners[i].point(radius, back, true, 0.);
    }
    // A very small panel can invert both rails at once, leaving the cap
    // winding apparently unchanged. Test directed edges as well as faces.
    for (i, &id) in loop_ids.iter().enumerate() {
        let j = (i + 1) % count;
        let delta = corners[j].p - corners[i].p;
        let direction = delta - axis * delta.dot(axis);
        for offset in [0, n] {
            let edge = m.points[loop_ids[j] + offset] - m.points[id + offset];
            if edge.dot(direction) <= 0. {
                return Err(format!(
                    "E200 panel edge_radius reverses perimeter segment {i}. Reduce radius or increase station spacing"
                ));
            }
        }
    }
    // Both tangent rails must remain inside their adjacent cell. Reject
    // folded or reversed faces before constructing any side strips.
    for (f, t) in m.triangles.iter().enumerate() {
        let [a, b, c] = t.map(|id| m.points[id]);
        let sign = if m.charts[f] == 0 { 1. } else { -1. };
        if sign * (b - a).cross(c - a).dot(back) >= 0. {
            let [u, v, z] = m.wrapped[f];
            return Err(crate::diagnostics::grid_error(
                "panel edge_radius crosses an interior station",
                (u + v + z) / 3.,
                [w, h],
                (a + b + c) / 3.,
                "Reduce edge_radius or increase spacing at the perimeter",
            ));
        }
    }
    let mut last = loop_ids.clone();
    let mut span = vec![0.; count];
    let mut arcs = vec![0.; count];
    for (i, c) in corners.iter().enumerate() {
        arcs[i] = radius * 1f32.atan2(-c.slope);
        span[i] = std::f32::consts::PI * radius + back.length() - 2. * radius * c.slope.hypot(1.);
    }
    let mut previous = vec![0.; count];
    for layer in 1..=steps * 2 + 1 {
        let rear = layer > steps;
        let at = if rear { 2 * steps + 1 - layer } else { layer };
        let fraction = at as f32 / steps as f32;
        let mut current = Vec::with_capacity(count);
        let mut distance = Vec::with_capacity(count);
        for (i, c) in corners.iter().enumerate() {
            let depth = if rear {
                span[i] - (std::f32::consts::PI * radius - arcs[i]) * fraction
            } else {
                arcs[i] * fraction
            };
            distance.push(depth);
            if at == 0 {
                current.push(loop_ids[i] + n);
            } else {
                current.push(m.points.len());
                m.points.push(c.point(radius, back, rear, fraction));
            }
        }
        for i in 0..count {
            let j = (i + 1) % count;
            let ids = [last[i], current[i], current[j], last[j]];
            let coords = [
                (i, lengths[i], previous[i]),
                (i, lengths[i], distance[i]),
                (j, lengths[i + 1], distance[j]),
                (j, lengths[i + 1], previous[j]),
            ];
            for mut t in [[0, 1, 2], [0, 2, 3]] {
                if reverse {
                    t.swap(1, 2);
                }
                let tri = t.map(|k| ids[k]);
                let [a, b, c] = tri.map(|k| m.points[k]);
                let outer = corners[i].outward + corners[j].outward;
                let normal = (b - a).cross(c - a);
                if normal.length() <= 1e-14 || (layer == steps + 1 && normal.dot(outer) <= 0.) {
                    return Err(format!(
                        "E200 panel edge_radius collapses the strip at perimeter segment {i}. Decrease radius or simplify the contour"
                    ));
                }
                m.charts.push(2);
                m.wrapped.push(t.map(|k| {
                    let (idx, s, d) = coords[k];
                    Vec2::new(s / lengths[count], d / span[idx])
                }));
                m.face(tri, t.map(|k| Vec2::new(coords[k].1, coords[k].2)));
            }
        }
        last = current;
        previous = distance;
    }
    Ok(m)
}

/// A coarse first arc chord must not tilt the neighboring cap normal.
/// Restore the sampled skin derivative at each tangent rail, including the
/// corresponding strip corners. Keep explicit hard boundaries independent.
pub(crate) fn shade(rows: &[Vec<Vec3>], back: Vec3, mesh: &mut Mesh) {
    let mut rail = vec![Vec3::ZERO; mesh.points.len()];
    for (i, &chart) in mesh.charts.iter().enumerate() {
        if chart > 1 {
            continue;
        }
        for (&id, uv) in mesh.triangles[i].iter().zip(mesh.wrapped[i]) {
            if (uv.min_element() == 0. || uv.max_element() == 1.) && rail[id] == Vec3::ZERO {
                let n = crate::regions::sample(rows, back, uv).1;
                rail[id] = if chart == 0 { n } else { -n };
            }
        }
    }
    for (tri, normals) in mesh.triangles.iter().zip(&mut mesh.normals) {
        for (&id, n) in tri.iter().zip(normals) {
            if rail[id].dot(*n) > 0.8 {
                *n = rail[id];
            }
        }
    }
}
