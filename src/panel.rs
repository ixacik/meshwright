//! A rectangular net of sampled surface points, thickened along a fixed vector.
//! A consistent projection along that vector prevents local foldovers.
use crate::{
    Mesh, Result,
    geometry::require,
    openings::{self, Opening},
};
use glam::{Vec2, Vec3};
mod fillet;
pub(crate) use fillet::{build as build_fillets, shade as shade_fillets};

/// Cumulative untrimmed distances, independent of the aperture topology.
pub(crate) fn metric(rows: &[Vec<Vec3>]) -> Vec<Vec2> {
    let (w, h) = (rows[0].len(), rows.len());
    let mut metric = vec![Vec2::ZERO; w * h];
    for (j, row) in rows.iter().enumerate() {
        for (i, p) in row.iter().enumerate() {
            let k = j * w + i;
            if i > 0 {
                metric[k].x = metric[k - 1].x + p.distance(row[i - 1]);
            }
            if j > 0 {
                metric[k].y = metric[k - w].y + p.distance(rows[j - 1][i]);
            }
        }
    }
    metric
}

pub(crate) fn build_openings(rows: &[Vec<Vec3>], back: Vec3, cuts: &[Opening]) -> Result<Mesh> {
    let h = rows.len();
    let w = rows.first().map_or(0, Vec::len);
    require(
        h >= 2 && w >= 2 && h <= 150_000 / w && rows.iter().all(|r| r.len() == w),
        "panel needs a rectangular grid of 2x2 to 150000 points",
    )?;
    let depth = back.length();
    require(
        depth > 0. && depth.is_finite(),
        "panel needs a nonzero back vector",
    )?;
    let reverse = (rows[0][1] - rows[0][0])
        .cross(rows[1][0] - rows[0][0])
        .dot(back)
        > 0.;
    let metric = metric(rows);
    let surface = openings::trim(w, h, cuts)?;
    let n = surface.nodes.len();
    let mut m = Mesh {
        grid_size: Some([w, h]),
        ..Mesh::default()
    };
    let mut uv = Vec::with_capacity(n);
    let grid = |k: usize| surface.nodes[k].0;
    for (k, &(p, offset)) in surface.nodes.iter().enumerate() {
        if cuts.is_empty() {
            m.points.push(rows[k / w][k % w]);
            uv.push(metric[k]);
            continue;
        }
        let q = p * Vec2::new((w - 1) as f32, (h - 1) as f32);
        let i = (q.x as usize).min(w - 2);
        let j = (q.y as usize).min(h - 2);
        let u = q.x - i as f32;
        let v = q.y - j as f32;
        let row = |r: usize| rows[r][i].lerp(rows[r][i + 1], u);
        let tex = |r: usize| metric[r * w + i].lerp(metric[r * w + i + 1], u);
        m.points
            .push(row(j).lerp(row(j + 1), v) + back * (offset / depth));
        uv.push(tex(j).lerp(tex(j + 1), v));
    }
    m.points.extend_from_within(..);
    for p in &mut m.points[n..] {
        *p += back;
    }

    for mut t in surface.faces {
        if reverse {
            t.swap(1, 2);
        }
        let [p, q, r] = t.map(|k| m.points[k]);
        let facing = (q - p).cross(r - p).dot(back);
        if !facing.is_finite() || facing >= 0. {
            let operation = if cuts.is_empty() {
                "panel folds along the back vector"
            } else {
                "trimmed panel folds along the back vector"
            };
            return Err(crate::diagnostics::grid_error(
                operation,
                (grid(t[0]) + grid(t[1]) + grid(t[2])) / 3.,
                [w, h],
                (p + q + r) / 3.,
                "Check the neighboring control points, reduce local displacement or change the back direction",
            ));
        }
        m.charts.push(0);
        m.wrapped.push(t.map(grid));
        m.face(t, t.map(|k| uv[k]));
        t.swap(1, 2);
        m.charts.push(1);
        m.wrapped.push(t.map(grid));
        m.face(t.map(|k| k + n), t.map(|k| uv[k]));
    }
    for (side, path) in surface.walls.iter().enumerate() {
        if side >= 4 && surface.lip_radii[side - 4] > 0. {
            rolled_wall(
                &mut m,
                path,
                n,
                back,
                reverse,
                surface.lip_radii[side - 4],
                side as u32 + 2,
            )?;
            continue;
        }
        let length = path
            .windows(2)
            .map(|e| m.points[e[0]].distance(m.points[e[1]]))
            .sum::<f32>();
        let mut s = 0.;
        for e in path.windows(2) {
            let (mut p, mut q) = (e[0], e[1]);
            let end = s + m.points[p].distance(m.points[q]);
            let (mut a, mut b) = (Vec2::X * s, Vec2::X * end);
            if reverse {
                std::mem::swap(&mut p, &mut q);
                std::mem::swap(&mut a, &mut b);
            }
            let v = Vec2::Y * depth;
            for (tri, tex) in [
                ([p, p + n, q + n], [a, a + v, b + v]),
                ([p, q + n, q], [a, b + v, b]),
            ] {
                m.charts.push(side as u32 + 2);
                let wrap = if side < 4 {
                    let x = |k: usize| grid(k % n)[side % 2];
                    tri.map(|k| Vec2::new(x(k), if k >= n { 1. } else { 0. }))
                } else {
                    tex.map(|t| t / Vec2::new(length, depth))
                };
                m.wrapped.push(wrap);
                m.face(tri, tex);
            }
            s = end;
        }
    }
    Ok(m)
}

// Roll both cut rims into the aperture. The rim contour remains on the
// authored skin. In the plane normal to back, offset each wall segment by
// the same radius and miter adjacent offsets at their common vertex.
fn rolled_wall(
    mesh: &mut Mesh,
    path: &[usize],
    base: usize,
    back: Vec3,
    reverse: bool,
    radius: f32,
    chart: u32,
) -> Result<()> {
    use std::f32::consts::FRAC_PI_2;
    const STEPS: usize = 5;
    let depth = back.length();
    let axis = back / depth;
    let count = path.len() - 1;
    require(
        radius * 2. < depth,
        "opening lip_radius must be less than half the shell thickness",
    )?;
    require(
        mesh.points.len() + 2 * STEPS * count <= 300_000,
        "oversized opening bevel. Reduce resolution",
    )?;
    let normals = path
        .windows(2)
        .map(|p| {
            let edge = mesh.points[p[1]] - mesh.points[p[0]];
            axis.cross(edge).normalize_or_zero() * if reverse { -1. } else { 1. }
        })
        .collect::<Vec<_>>();
    let mut inset = Vec::with_capacity(count);
    let mut lengths = vec![0.];
    for i in 0..count {
        let (u, v) = (normals[(i + count - 1) % count], normals[i]);
        let denom = 1. + u.dot(v);
        require(
            denom > 1e-5,
            "opening lip_radius cannot follow a folded rim",
        )?;
        inset.push((u + v) * (radius / denom));
        lengths.push(lengths[i] + mesh.points[path[i]].distance(mesh.points[path[i + 1]]));
    }
    for i in 0..count {
        let e = mesh.points[path[i + 1]] - mesh.points[path[i]];
        let projected = e - axis * axis.dot(e);
        require(
            (e + inset[(i + 1) % count] - inset[i]).dot(projected) > 0.,
            "opening lip_radius collapses the inner contour. Reduce lip_radius or enlarge the corner radius",
        )?;
    }
    let arc = FRAC_PI_2 * radius;
    let span = Vec2::new(lengths[count], depth - 2. * radius + 2. * arc);
    let mut previous = path[..count].to_vec();
    let mut v0 = 0.;
    for layer in 1..=2 * STEPS + 1 {
        let underside = layer > STEPS;
        let step = layer.min(2 * STEPS + 1 - layer);
        let angle = FRAC_PI_2 * step as f32 / STEPS as f32;
        let (sin, cos) = angle.sin_cos();
        let v1 = if underside {
            span.y - angle * radius
        } else {
            angle * radius
        };
        let ring = (0..count)
            .map(|i| {
                if step == 0 {
                    return path[i] + base;
                }
                let drop = radius * (1. - cos);
                let z = if underside { depth - drop } else { drop };
                let p = mesh.points[path[i]] + inset[i] * sin + axis * z;
                mesh.points.push(p);
                mesh.points.len() - 1
            })
            .collect::<Vec<_>>();
        for i in 0..count {
            let j = (i + 1) % count;
            let (a, b) = (lengths[i], lengths[i + 1]);
            let ids = [previous[i], ring[i], ring[j], previous[j]];
            let coords = [
                Vec2::new(a, v0),
                Vec2::new(a, v1),
                Vec2::new(b, v1),
                Vec2::new(b, v0),
            ];
            for mut t in [[0, 1, 2], [0, 2, 3]] {
                if reverse {
                    t.swap(1, 2);
                }
                let tex = t.map(|k| coords[k]);
                mesh.charts.push(chart);
                mesh.wrapped.push(tex.map(|p| p / span));
                mesh.face(t.map(|k| ids[k]), tex);
            }
        }
        previous = ring;
        v0 = v1;
    }
    Ok(())
}

#[test]
fn mirrored_panels_are_closed_and_folds_fail() {
    let mut net = vec![vec![Vec3::ZERO, Vec3::X], vec![Vec3::Y, Vec3::ONE]];
    for offset in [Vec3::Z, -Vec3::Z] {
        let mut mesh = build_openings(&net, offset, &[]).unwrap();
        mesh.finish(45.).unwrap();
        assert_eq!(mesh.triangles.len(), 12);
    }
    net[1][1] = -Vec3::X;
    assert!(build_openings(&net, Vec3::Z, &[]).is_err());
    net[1].pop();
    assert!(build_openings(&net, Vec3::Z, &[]).is_err());
}
