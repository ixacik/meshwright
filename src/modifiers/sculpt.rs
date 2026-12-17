//! Sculpt in the welded mesh's local frame. Split edges shared by both incident
//! faces while interpolating UVs within each chart, including across seams.
use super::key;
use crate::{Mesh, Result, Scene, geometry::require};
use glam::{DVec2, DVec3, Vec2, Vec3};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Clone, Serialize)]
pub(super) struct Brush {
    pub center: Vec3,
    pub radii: Vec3,
    pub delta: Vec3,
    pub hardness: f32,
    pub samples: Option<u8>,
}

#[derive(Clone, Serialize)]
struct Witness {
    vertex: usize,
    before: Vec3,
    after: Vec3,
}

#[derive(Clone, Serialize)]
pub(crate) struct Stroke {
    #[serde(flatten)]
    brush: Brush,
    vertices_before: usize,
    vertices_after: usize,
    added_vertices: usize,
    moved_vertices: usize,
    affected_faces: usize,
    max_displacement_mm: f64,
    moved_bounds: Option<[Vec3; 2]>,
    witnesses: Vec<Witness>,
    sections: [Section; 2],
    final_shape: bool,
}

#[derive(Clone, Serialize)]
struct Section {
    axis: &'static str,
    height: &'static str,
    before: Vec<Option<f64>>,
    after: Vec<Option<f64>>,
}

impl Scene {
    /// Brush-local measurements at the instant of each stroke. A radial pattern
    /// shares one authored mesh, so report its first instance only.
    pub fn sculpts(&self) -> Vec<Value> {
        self.parts
            .iter()
            .filter(|(id, _)| !id.contains('[') || id.ends_with("[0]"))
            .flat_map(|(id, part)| part.stroke_reports(id))
            .collect()
    }
}

impl crate::Instance {
    pub(crate) fn stroke_reports<'a>(&'a self, id: &'a str) -> impl Iterator<Item = Value> + 'a {
        self.mesh
            .sculpts
            .iter()
            .enumerate()
            .map(move |(i, stroke)| {
                let mut row = json!(stroke);
                row["part"] = json!(id);
                row["source"] = json!(self.source);
                row["stroke"] = json!(i + 1);
                row["world_origin"] = json!(self.frame.p);
                row["world_rotation_xyzw"] = json!(self.frame.q);
                row
            })
    }
}

impl Mesh {
    pub(crate) fn report_sculpts(&self, id: &str, warnings: &mut Vec<String>) {
        for (i, stroke) in self.sculpts.iter().enumerate() {
            if stroke.moved_vertices == 0 {
                let tip = if stroke.brush.delta == Vec3::ZERO {
                    "Delta is zero"
                } else if stroke.brush.samples.is_none() {
                    "Check local center and radii or add samples=4 for a sparse surface"
                } else {
                    "Check local center, radii and delta"
                };
                warnings.push(format!(
                    "W303 {id} sculpt {} moved no vertices. {tip}",
                    i + 1
                ));
            }
        }
    }
}

impl Brush {
    fn displace(&self, p: Vec3) -> Vec3 {
        let distance = ((p - self.center) / self.radii).length();
        let t = ((1. - distance) / (1. - self.hardness)).clamp(0., 1.);
        p + self.delta * (t * t * (3. - 2. * t))
    }

    pub(super) fn apply(
        self,
        m: &mut Mesh,
        path: &mut [Vec3],
        final_shape: bool,
    ) -> Result<Stroke> {
        require(
            self.radii.is_finite()
                && self.radii.min_element() > 0.
                && self.center.is_finite()
                && self.delta.is_finite()
                && (0.0..1.).contains(&self.hardness),
            "sculpt requires finite coordinates, positive radii and 0 <= hardness < 1",
        )?;
        let vertices_before = m.points.len();
        if let Some(samples) = self.samples {
            require((1..=16).contains(&samples), "sculpt samples must be 1..16")?;
            if self.delta != Vec3::ZERO {
                self.refine(m, f64::from(samples))?;
            }
        }
        let moved: Vec<_> = m.points.iter().map(|&p| self.displace(p)).collect();
        let mut affected_faces = 0;
        for tri in &m.triangles {
            let [a, b, c] = tri.map(|i| m.points[i]);
            let [d, e, f] = tri.map(|i| moved[i]);
            if a != d || b != e || c != f {
                affected_faces += 1;
                require(
                    (b - a).cross(c - a).dot((e - d).cross(f - d)) > 0.,
                    "sculpt folds a face. Reduce delta or hardness, or use a wider brush",
                )?;
            }
        }
        let mut lo = Vec3::INFINITY;
        let mut hi = Vec3::NEG_INFINITY;
        let mut peak = 0.;
        let mut strongest = 0;
        let mut vertices = vec![];
        for (vertex, (&before, &after)) in m.points.iter().zip(&moved).enumerate() {
            if before != after {
                let distance = before.as_dvec3().distance(after.as_dvec3());
                if distance > peak {
                    strongest = vertex;
                    peak = distance;
                }
                lo = lo.min(before).min(after);
                hi = hi.max(before).max(after);
                vertices.push(vertex);
            }
        }
        // Keep the peak displacement, plus evenly spaced samples in index order.
        let moved_vertices = vertices.len();
        if moved_vertices > 64 {
            let mut selected: Vec<_> = (0..63).map(|i| vertices[i * moved_vertices / 63]).collect();
            if let Err(index) = selected.binary_search(&strongest) {
                selected.insert(index, strongest);
            }
            vertices = selected;
        }
        let witnesses = vertices
            .into_iter()
            .map(|vertex| Witness {
                vertex,
                before: m.points[vertex],
                after: moved[vertex],
            })
            .collect();
        let height = self.delta.abs().max_position();
        let axes = [[1, 2], [0, 2], [0, 1]][height];
        let sections =
            axes.map(|axis| self.section(m, (moved_vertices > 0).then_some(&moved), axis, height));
        m.points = moved;
        for p in path {
            *p = self.displace(*p);
        }
        Ok(Stroke {
            brush: self,
            vertices_before,
            vertices_after: m.points.len(),
            added_vertices: m.points.len() - vertices_before,
            moved_vertices,
            affected_faces,
            max_displacement_mm: peak * 1000.,
            moved_bounds: (moved_vertices > 0).then_some([lo, hi]),
            witnesses,
            sections,
            final_shape,
        })
    }

    fn section(&self, m: &Mesh, moved: Option<&[Vec3]>, axis: usize, height: usize) -> Section {
        let fixed = 3 - axis - height;
        let point = |i: usize| {
            let mut p = self.center.as_dvec3();
            p[axis] += f64::from(self.radii[axis]) * (i as f64 / 16. - 1.);
            p
        };
        // At each station select the nearest height to the brush, then the
        // nearest to its expected displaced position. Sample actual triangles
        // twice so off-axis strokes and low-density faces remain visible.
        let sample = |positions: &[Vec3], reach: f64, target: &[f64; 33]| {
            let mut heights: Vec<Option<f64>> = vec![None; 33];
            let fixed_at = self.center[fixed];
            let center = f64::from(self.center[height]);
            for t in &m.triangles {
                let [a, b, c] = t.map(|i| positions[i]);
                if a[fixed].min(b[fixed]).min(c[fixed]) > fixed_at
                    || a[fixed].max(b[fixed]).max(c[fixed]) < fixed_at
                {
                    continue;
                }
                let [a, b, c] = [a, b, c].map(Vec3::as_dvec3);
                let min = a[axis].min(b[axis]).min(c[axis]);
                let max = a[axis].max(b[axis]).max(c[axis]);
                if min > point(32)[axis] || max < point(0)[axis] {
                    continue;
                }
                let plane = |p: DVec3| DVec2::new(p[axis], p[fixed]);
                let (u, v) = (plane(b - a), plane(c - a));
                let det = u.perp_dot(v);
                if det == 0. {
                    continue;
                }
                for (i, hit) in heights.iter_mut().enumerate() {
                    let p = point(i);
                    if p[axis] < min || p[axis] > max {
                        continue;
                    }
                    let q = plane(p - a);
                    let x = q.perp_dot(v) / det;
                    let y = u.perp_dot(q) / det;
                    if x < -1e-10 || y < -1e-10 || x + y > 1. + 1e-10 {
                        continue;
                    }
                    let h = a[height] + (b[height] - a[height]) * x + (c[height] - a[height]) * y;
                    if (h - center).abs() <= reach
                        && hit.is_none_or(|old| (h - target[i]).abs() < (old - target[i]).abs())
                    {
                        *hit = Some(h);
                    }
                }
            }
            heights
        };
        let reach = f64::from(self.radii[height]);
        let before = sample(&m.points, reach, &[f64::from(self.center[height]); 33]);
        let after = if let Some(positions) = moved {
            let expected = std::array::from_fn(|i| {
                let Some(h) = before[i] else {
                    return f64::from(self.center[height]);
                };
                let mut p = point(i).as_vec3();
                p[height] = h as f32;
                f64::from(self.displace(p)[height])
            });
            let mut hits = sample(
                positions,
                reach + f64::from(self.delta[height]).abs(),
                &expected,
            );
            // Never fill a gap with an unrelated surface just because the
            // allowed reach expanded in the direction of displacement.
            for (hit, old) in hits.iter_mut().zip(&before) {
                if old.is_none() {
                    *hit = None;
                }
            }
            hits
        } else {
            before.clone()
        };
        const AXES: [&str; 3] = ["x", "y", "z"];
        Section {
            axis: AXES[axis],
            height: AXES[height],
            before,
            after,
        }
    }

    fn refine(&self, m: &mut Mesh, samples: f64) -> Result<()> {
        let pitch2 = 1. / (samples * samples);
        for round in 0..=16 {
            let points: Vec<_> = m
                .points
                .iter()
                .map(|&p| (p.as_dvec3() - self.center.as_dvec3()) / self.radii.as_dvec3())
                .collect();
            let mut edges = BTreeMap::new();
            for t in &m.triangles {
                let tri = t.map(|i| points[i]);
                if !intersects(tri) {
                    continue;
                }
                for j in 0..3 {
                    let k = (j + 1) % 3;
                    if tri[j].distance_squared(tri[k]) > pitch2 {
                        edges.entry(key(t[j], t[k])).or_insert(0);
                    }
                }
                // Each split of a welded edge adds two triangles on a closed mesh.
                require(
                    edges.is_empty() || m.triangles.len() + 2 * edges.len() <= 600_000,
                    "sculpt refinement exceeds 600000 triangles. Lower samples or segments",
                )?;
            }
            if edges.is_empty() {
                return Ok(());
            }
            require(
                round < 16,
                "sculpt refinement exceeded 16 passes. Increase brush radius or lower samples",
            )?;
            for (&(a, b), index) in &mut edges {
                *index = m.points.len();
                let mid = m.points[a].midpoint(m.points[b]);
                require(
                    mid != m.points[a] && mid != m.points[b],
                    "sculpt pitch below vertex precision",
                )?;
                m.points.push(mid);
            }
            split(m, &edges);
        }
        unreachable!()
    }
}

// In scaled brush coordinates, the ellipsoid is a unit sphere. Check the
// nearest point on the triangle, even when no original vertex is in range.
fn intersects([a, b, c]: [DVec3; 3]) -> bool {
    if a.min(b).min(c).max_element() >= 1. || a.max(b).max(c).min_element() <= -1. {
        return false;
    }
    let n = (b - a).cross(c - a);
    if n.dot(a).powi(2) >= n.length_squared() {
        return false;
    }
    let mut interior = true;
    for (p, q) in [(a, b), (b, c), (c, a)] {
        let side = q - p;
        if p.cross(q).dot(n) < 0. {
            interior = false;
        }
        let t = (-p.dot(side) / side.length_squared()).clamp(0., 1.);
        if (p + t * side).length_squared() < 1. {
            return true;
        }
    }
    interior
}

pub(super) fn split(m: &mut Mesh, edges: &BTreeMap<(usize, usize), usize>) {
    let triangles = std::mem::take(&mut m.triangles);
    let uv = std::mem::take(&mut m.uv);
    let wrapped = std::mem::take(&mut m.wrapped);
    let charts = std::mem::take(&mut m.charts);
    let count = triangles.len() + 2 * edges.len();
    m.triangles.reserve(count);
    m.uv.reserve(count);
    m.wrapped.reserve(count);
    m.charts.reserve(count);
    for (i, &[a, b, c]) in triangles.iter().enumerate() {
        let mid = [(a, b), (b, c), (c, a)].map(|(a, b)| edges.get(&key(a, b)).copied());
        let mut idx = [a, b, c, 0, 0, 0];
        for j in 0..3 {
            idx[j + 3] = mid[j].unwrap_or_default();
        }
        let with_mid =
            |[a, b, c]: [Vec2; 3]| [a, b, c, a.midpoint(b), b.midpoint(c), c.midpoint(a)];
        let uv = with_mid(uv[i]);
        let wrap = with_mid(wrapped[i]);
        let mut emit = |t: [usize; 3]| {
            m.charts.push(charts[i]);
            m.wrapped.push(t.map(|j| wrap[j]));
            m.triangles.push(t.map(|j| idx[j]));
            m.uv.push(t.map(|j| uv[j]));
        };
        match mid.iter().flatten().count() {
            0 => emit([0, 1, 2]),
            1 => {
                let j = mid.iter().position(Option::is_some).unwrap();
                let end = (j + 2) % 3;
                emit([j, j + 3, end]);
                emit([j + 3, (j + 1) % 3, end]);
            }
            2 => {
                // Rotate so the unsplit side runs p->q. Choose the shorter of
                // the two diagonals of the remaining trapezoid.
                let p = mid.iter().position(Option::is_none).unwrap();
                let (q, r) = ((p + 1) % 3, (p + 2) % 3);
                let (u, v) = (q + 3, r + 3);
                let distance =
                    |j: usize, k: usize| m.points[idx[j]].distance_squared(m.points[idx[k]]);
                if distance(p, u) < distance(q, v) {
                    emit([p, q, u]);
                    emit([p, u, v]);
                } else {
                    emit([p, q, v]);
                    emit([q, u, v]);
                }
                emit([v, u, r]);
            }
            _ => {
                for t in [[0, 3, 5], [3, 1, 4], [5, 4, 2], [3, 4, 5]] {
                    emit(t);
                }
            }
        }
    }
}
