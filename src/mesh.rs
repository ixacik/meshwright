use crate::{Result, spec::Shading};
use glam::{Vec2, Vec3, Vec4};

struct Edge {
    second: usize,
    face: Option<(usize, bool)>,
    next: usize,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct ThinTriangles {
    pub count: usize,
    pub planar: usize,
    pub slim_part: bool,
    pub worst: usize,
    pub ratio: f32,
}

pub(crate) const THIN_LIMIT: f32 = 150.;

// Area belongs to the whole connected planar face. Weighting individual
// triangles would let the choice of diagonal change the bevel highlights.
#[derive(Default)]
struct Planes {
    parent: Vec<usize>,
    area: Vec<f32>,
}

impl Planes {
    fn root(&mut self, mut i: usize) -> usize {
        while self.parent[i] != i {
            self.parent[i] = self.parent[self.parent[i]];
            i = self.parent[i];
        }
        i
    }

    fn join(&mut self, a: usize, b: usize) {
        let (mut a, mut b) = (self.root(a), self.root(b));
        if a != b {
            if self.area[a] < self.area[b] {
                std::mem::swap(&mut a, &mut b);
            }
            self.parent[b] = a;
            self.area[a] += self.area[b];
        }
    }

    fn finish(mut self) -> Vec<f32> {
        for i in 0..self.parent.len() {
            let root = self.root(i);
            self.area[i] = self.area[root];
        }
        self.area
    }
}

#[derive(Clone)]
pub(crate) struct PocketFrame {
    pub normal: Vec3,
    pub mouth: Vec3,
    pub floor: Option<Vec3>,
    pub inset: Vec<Vec3>,
}

/// Topological vertices are shared even where UVs or shading normals split.
#[derive(Default, Clone)]
pub struct Mesh {
    // Constant vertex colour. Remains unset on the shared validation mesh.
    pub(crate) instance_tint: Option<Vec3>,
    /// Sparse by material. Indexed by welded vertex before UV or normal splits.
    pub(crate) fields: crate::appearance::Samples,
    pub(crate) modifier_resolution: Option<(usize, usize)>,
    pub(crate) slope_issues: Vec<(Vec3, String)>,
    pub deformation: Vec<serde_json::Value>,
    pub(crate) pockets: std::collections::BTreeMap<String, PocketFrame>,
    pub points: Vec<Vec3>,
    pub triangles: Vec<[usize; 3]>,
    pub uv: Vec<[Vec2; 3]>,
    pub(crate) skin: Vec<(usize, [Vec2; 3])>,
    // A region keeps its original coordinate system even after texture packing.
    pub(crate) perimeter: Vec<(Vec3, Vec3)>,
    pub(crate) open_perimeter: bool,
    pub(crate) inner: Vec<[usize; 3]>,
    pub(crate) grid_size: Option<[usize; 2]>,
    pub(crate) charts: Vec<u32>,
    pub lightmap: Vec<[Vec2; 3]>,
    pub(crate) wrapped: Vec<[Vec2; 3]>,
    pub tangents: Vec<[Vec4; 3]>,
    pub normals: Vec<[Vec3; 3]>,
    pub(crate) thin: ThinTriangles,
    pub(crate) bevel_adjustments: Vec<String>,
    pub(crate) sculpts: Vec<crate::modifiers::Stroke>,
    // Optional source gradients retained through manifold validation.
    pub(crate) implicit_normals: Vec<Vec3>,
}

impl Mesh {
    /// Compiled meshes already have paired, oppositely wound edges. Count
    /// welded vertices before UV splits. E = 3F/2 for closed triangle meshes.
    pub(crate) fn topology(&self, rule: &crate::spec::Topology) -> Result<serde_json::Value> {
        if self.open_perimeter {
            return Err(format!("E401 {} has an open perimeter", rule.part));
        }
        let mut sets = Planes {
            parent: (0..self.points.len()).collect(),
            area: vec![1.; self.points.len()],
        };
        let mut used = vec![false; self.points.len()];
        for &[a, b, c] in &self.triangles {
            sets.join(a, b);
            sets.join(b, c);
            used[a] = true;
            used[b] = true;
            used[c] = true;
        }
        let components = sets
            .parent
            .iter()
            .enumerate()
            .filter(|&(i, p)| used[i] && *p == i)
            .count();
        let vertices = used.iter().filter(|&&b| b).count();
        let faces = self.triangles.len();
        let chi = vertices as i64 - (faces / 2) as i64;
        let twice = 2 * components as i64 - chi;
        if !faces.is_multiple_of(2) || twice < 0 || twice % 2 != 0 {
            return Err(format!(
                "E401 {} invalid closed surface Euler characteristic {chi}",
                rule.part
            ));
        }
        let genus = twice as usize / 2;
        if components != rule.components || genus != rule.genus || components == 0 {
            return Err(format!(
                "E401 {} measured {components} components, genus {genus}, expected {} components, genus {}. Check gaps, blend widths and sampling near joins",
                rule.part, rule.components, rule.genus
            ));
        }
        Ok(
            serde_json::json!({"topology":rule.part,"components":components,"genus":genus,"euler":chi,"vertices":vertices,"faces":faces}),
        )
    }

    pub(crate) fn report_bevels(&self, id: &str, warnings: &mut Vec<String>) {
        warnings.extend(
            self.bevel_adjustments
                .iter()
                .map(|adjustment| format!("W302 {id} {adjustment}")),
        );
    }
    // Called after the last normal override. Most long triangles on broad
    // caps are merely an artifact of triangulation. Keep whole thin parts
    // visible (clearance, thickness and LOD risk), and retain ill-conditioned
    // triangles regardless of the shading mode.
    pub(crate) fn classify_thin(&mut self) {
        if self.thin.count == 0 {
            return;
        }
        let [lo, hi] = self.bounds();
        let size = hi - lo;
        if size.max_element() > THIN_LIMIT * size.min_element() {
            self.thin.slim_part = true;
            return;
        }
        let mut thin = ThinTriangles::default();
        for (i, tri) in self.triangles.iter().enumerate() {
            let [a, b, c] = tri.map(|j| self.points[j]);
            let cross = (b - a).cross(c - a);
            let area = cross.length();
            let longest = a
                .distance_squared(b)
                .max(b.distance_squared(c))
                .max(c.distance_squared(a));
            if longest <= area * THIN_LIMIT {
                continue;
            }
            let ratio = longest / area;
            let face = cross / area;
            if ratio < 100_000. && self.normals[i].iter().all(|n| n.dot(face) >= 0.999999) {
                thin.planar += 1;
            } else {
                thin.count += 1;
                if ratio > thin.ratio {
                    thin.ratio = ratio;
                    thin.worst = i;
                }
            }
        }
        self.thin = thin;
    }

    pub(crate) fn report_thin(&self, id: &str, warnings: &mut Vec<String>) {
        let t = self.thin;
        if t.count > 0 {
            let reason = if t.slim_part {
                "thin part"
            } else {
                "varying normals or extreme aspect"
            };
            warnings.push(format!(
                "W301 {id} has {} triangles with aspect ratio above 150 ({reason})",
                t.count
            ));
        }
    }

    pub fn bounds(&self) -> [Vec3; 2] {
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = -min;
        for &p in &self.points {
            min = min.min(p);
            max = max.max(p)
        }
        [min, max]
    }
    pub fn face(&mut self, idx: [usize; 3], uv: [Vec2; 3]) {
        self.triangles.push(idx);
        self.uv.push(uv);
    }
    /// Validate oriented, closed edges before splitting render vertices. Angle
    /// weights make the shading independent of the diagonal chosen for a quad.
    pub fn finish(&mut self, crease: f32) -> Result<usize> {
        self.finish_shaded(crease, Shading::Auto)
    }

    pub(crate) fn finish_shaded(&mut self, crease: f32, shading: Shading) -> Result<usize> {
        let size = self.triangles.len();
        // Compressed vertex fans use two flat allocations, even for large grids.
        // Shift end offsets by one while counting, then advance them in place
        // as each incidence is written in original triangle order.
        let mut offsets = vec![0usize; self.points.len() + 1];
        for &j in self.triangles.iter().flatten() {
            if j >= self.points.len() {
                return Err("E302 invalid triangle index".into());
            }
            offsets[j + 1] += 1;
        }
        // Bucket an edge under its lower-valence endpoint so even cap
        // centers with hundreds of neighbors have short lookup chains.
        let mut edges: Vec<Edge> = Vec::with_capacity(size * 3 / 2);
        let mut heads: Vec<_> = offsets[1..].iter().map(|&n| (n, usize::MAX)).collect();
        let mut end = 0;
        for slot in &mut offsets[1..] {
            std::mem::swap(&mut end, slot);
            end += *slot;
        }
        let mut adjacent = vec![(0usize, 0f32); size * 3];
        let mut faces = Vec::with_capacity(size);
        let mut planes = Planes::default();
        let weighted = matches!(shading, Shading::Weighted | Shading::Machined);
        let mut thin = ThinTriangles::default();
        let mut volume = 0.;
        let origin = self.points.first().ok_or("E303 empty solid")?.as_dvec3();
        const BAD_EDGE: &str = "E302 open, non-manifold or inconsistently wound edge";
        if self.points.iter().any(|v| !v.is_finite()) {
            return Err("E300 non-finite vertex".into());
        }
        for (i, t) in self.triangles.iter().enumerate() {
            let [a, b, c] = t.map(|j| self.points[j]);
            let cross = (b - a).cross(c - a);
            let area = cross.length();
            if area <= 1e-14 || !area.is_finite() {
                if let Some(size) = self.grid_size
                    && self.charts.get(i).is_some_and(|&ch| ch < 2)
                {
                    let [u, v, w] = self.wrapped[i];
                    let error = crate::diagnostics::grid_error(
                        &format!("mesh validation found a degenerate triangle {i}"),
                        (u + v + w) / 3.,
                        size,
                        (a + b + c) / 3.,
                        "Separate neighboring stations or reduce local deformation",
                    );
                    return Err(error.replacen("E200", "E301", 1));
                }
                return Err(format!(
                    "E301 degenerate triangle {i}. Separate adjacent stations or reduce tessellation"
                ));
            }
            let n = cross / area;
            faces.push(n);
            if weighted {
                planes.parent.push(i);
                planes.area.push(area);
            }
            volume += (a.as_dvec3() - origin).dot((b - a).as_dvec3().cross((c - a).as_dvec3()));
            let mut longest = 0f32;
            for k in 0..3 {
                let (u, v, w) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
                let forward = (heads[u].0, u) < (heads[v].0, v);
                let (a, b) = if forward { (u, v) } else { (v, u) };
                let head = &mut heads[a].1;
                let mut e = *head;
                while e != usize::MAX && edges[e].second != b {
                    e = edges[e].next;
                }
                if e == usize::MAX {
                    edges.push(Edge {
                        second: b,
                        face: Some((i, forward)),
                        next: *head,
                    });
                    *head = edges.len() - 1;
                } else {
                    let (j, previous) = edges[e].face.take().ok_or(BAD_EDGE)?;
                    if forward == previous {
                        return Err(BAD_EDGE.into());
                    }
                    if weighted && n.dot(faces[j]) >= 0.999999 {
                        planes.join(i, j);
                    }
                }
                let d = self.points[v] - self.points[u];
                let other = self.points[w] - self.points[u];
                longest = longest.max(d.length_squared());
                if shading != Shading::Flat {
                    adjacent[offsets[u + 1]] = (i, d.cross(other).length().atan2(d.dot(other)));
                    offsets[u + 1] += 1;
                }
            }
            if longest > area * THIN_LIMIT {
                thin.count += 1;
                let ratio = longest / area;
                if ratio > thin.ratio {
                    thin.ratio = ratio;
                    thin.worst = i;
                }
            }
        }
        if edges.iter().any(|e| e.face.is_some()) {
            return Err(BAD_EDGE.into());
        }
        drop(edges);
        if volume <= 0. {
            return Err("E303 inverted or empty solid".into());
        }
        self.thin = thin;
        let areas = planes.finish();
        let limit = crease.to_radians().cos();
        // Cap centers can have hundreds of identical incident fans. Where
        // every normal lies in a cone narrower than the crease, all corners
        // use the same sum. Compute it once, in the same order as below.
        let mut common = Vec::new();
        if shading == Shading::Auto
            && (0.0..=180.).contains(&crease)
            && heads.iter().any(|&(n, _)| n >= 16)
        {
            common.resize(self.points.len(), Vec3::ZERO);
            let half = (0.5 * crease.to_radians()).cos() + 1e-6;
            for (j, out) in common.iter_mut().enumerate() {
                let fan = &adjacent[offsets[j]..offsets[j + 1]];
                if fan.len() < 16 {
                    continue;
                }
                let normal = faces[fan[0].0];
                if fan.iter().all(|&(i, _)| faces[i].dot(normal) >= half) {
                    *out = fan
                        .iter()
                        .map(|&(i, a)| faces[i] * a)
                        .sum::<Vec3>()
                        .normalize_or_zero();
                }
            }
        }
        drop(heads);
        self.normals = self
            .triangles
            .iter()
            .zip(&faces)
            .map(|(t, &n)| {
                if shading == Shading::Flat {
                    return [n; 3];
                }
                t.map(|j| {
                    if !common.is_empty() && common[j] != Vec3::ZERO {
                        return common[j];
                    }
                    let fan = adjacent[offsets[j]..offsets[j + 1]]
                        .iter()
                        .copied()
                        .filter(|&(i, _)| faces[i].dot(n) >= limit);
                    // A broad flat land dominates the adjacent bevel at their
                    // shared edge. Keep angle smoothing on comparable facets.
                    let cutoff = if shading == Shading::Machined {
                        0.25 * fan.clone().map(|(i, _)| areas[i]).fold(0., f32::max)
                    } else {
                        0.
                    };
                    let sum = fan
                        .filter(|&(i, _)| !weighted || areas[i] >= cutoff)
                        .map(|(i, a)| match shading {
                            Shading::Weighted => faces[i] * (a * areas[i]),
                            _ => faces[i] * a,
                        })
                        .sum::<Vec3>();
                    sum.try_normalize().unwrap_or(n)
                })
            })
            .collect();
        Ok(thin.count)
    }
}
