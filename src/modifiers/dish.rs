//! Cylindrical sag on a crown. Split the support plane and the two
//! shoulders first so that the dish cannot move the protected skirt.
use super::*;

#[derive(Deserialize, serde::Serialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Dish {
    depth: f32,
    axis: Option<String>,
    skirt: Option<f32>,
    tolerance: Option<f32>,
}

impl Dish {
    pub(super) fn apply(
        &self,
        m: &mut Mesh,
        path: &[Vec3],
        lod: usize,
    ) -> Result<serde_json::Value> {
        let axis = match self.axis.as_deref().unwrap_or("x") {
            "x" => 0,
            "z" => 2,
            _ => return Err("E200 use x or z for a dish on the local +Y face".into()),
        };
        require(
            path.is_empty() && m.grid_size.is_none() && m.skin.is_empty(),
            "dish needs a flat-topped solid. Use depress on a patch",
        )?;
        let [lo, hi] = m.bounds();
        let height = hi.y - lo.y;
        let skirt = self.skirt.unwrap_or(0.75 * height);
        let tol = self.tolerance.unwrap_or(0.000015);
        require(
            self.depth.is_finite()
                && tol.is_finite()
                && tol > 0.
                && (0. ..height).contains(&skirt)
                && self.depth < height - skirt,
            "dish needs a positive tolerance, a skirt within the height and a depth smaller than the unprotected height",
        )?;
        if self.depth == 0. {
            return Ok(serde_json::json!({"max_displacement_mm":0.}));
        }
        let floor = lo.y + skirt;
        let mut left = hi[axis];
        let mut right = lo[axis];
        for t in &m.triangles {
            if t.iter().all(|&i| m.points[i].y == hi.y) {
                for &i in t {
                    left = left.min(m.points[i][axis]);
                    right = right.max(m.points[i][axis]);
                }
            }
        }
        let width = right - left;
        require(width > 0. && hi.y > floor, "dish needs a flat local +Y cap")?;
        // A parabola of depth D over width W deviates from an edge chord
        // of horizontal span s by |D|*(s/W)^2 at its midpoint.
        let max_span = width * ((tol * (1 << lod) as f32 / self.depth.abs()).sqrt()).min(0.5);
        require(
            max_span >= width / 128.,
            "dish tolerance needs over 128 intervals. Increase tolerance",
        )?;
        for (dim, cut) in [(1, floor), (axis, left), (axis, right)] {
            split(m, |a, b| {
                if dim != 1 && a.y.min(b.y) < floor {
                    return None;
                }
                let near = (hi[dim] - lo[dim]) * 1e-6;
                if a[dim].min(b[dim]) + near >= cut || a[dim].max(b[dim]) - near <= cut {
                    return None;
                }
                let t = (cut - a[dim]) / (b[dim] - a[dim]);
                let mut p = a.lerp(b, t);
                p[dim] = cut;
                Some((p, t))
            })?;
        }
        loop {
            let changed = split(m, |a, b| {
                (a.y.min(b.y) >= floor
                    && a[axis].max(b[axis]) > left
                    && a[axis].min(b[axis]) < right
                    && (a[axis] - b[axis]).abs() > max_span * 1.00001)
                    .then(|| ((a + b) * 0.5, 0.5))
            })?;
            if !changed {
                break;
            }
        }
        let center = (left + right) * 0.5;
        let mut peak = 0f32;
        let mut origin = Vec3::ZERO;
        for p in &mut m.points {
            if p.y > floor {
                let x = 2. * (p[axis] - center) / width;
                let weight = (p.y - floor) / (hi.y - floor);
                let dy = -self.depth * weight * (1. - x * x).max(0.);
                if dy.abs() > peak.abs() {
                    peak = dy;
                    origin = *p;
                }
                p.y += dy;
            }
        }
        Ok(
            serde_json::json!({"interval_m":[left,right],"axis":self.axis.as_deref().unwrap_or("x"),
          "max_displacement_mm":peak.abs()*1000.,"delta_mm":[0.,peak*1000.,0.],"from_mm":origin*1000.}),
        )
    }
}

#[derive(Clone, Copy)]
struct Vertex {
    id: usize,
    uv: Vec2,
    wrap: Vec2,
}

// One welded vertex per shared edge. Both UV sets stay per-corner so
// crossing a chart seam never merges its two texture coordinates.
fn split(m: &mut Mesh, cut: impl Fn(Vec3, Vec3) -> Option<(Vec3, f32)>) -> Result<bool> {
    let mut edges = BTreeMap::new();
    let mut out = Mesh {
        points: std::mem::take(&mut m.points),
        bevel_adjustments: std::mem::take(&mut m.bevel_adjustments),
        ..Mesh::default()
    };
    for (i, t) in m.triangles.iter().enumerate() {
        let v = [0, 1, 2].map(|j| Vertex {
            id: t[j],
            uv: m.uv[i][j],
            wrap: m.wrapped[i][j],
        });
        let mid = [0, 1, 2].map(|j| {
            let (a, b) = (v[j], v[(j + 1) % 3]);
            let (start, end) = key(a.id, b.id);
            let (point, u) = cut(out.points[start], out.points[end])?;
            let id = *edges.entry((start, end)).or_insert_with(|| {
                out.points.push(point);
                out.points.len() - 1
            });
            let u = if a.id == start { u } else { 1. - u };
            Some(Vertex {
                id,
                uv: a.uv.lerp(b.uv, u),
                wrap: a.wrap.lerp(b.wrap, u),
            })
        });
        let mut face = |abc: [Vertex; 3]| {
            out.charts.push(m.charts[i]);
            out.wrapped.push(abc.map(|p| p.wrap));
            out.face(abc.map(|p| p.id), abc.map(|p| p.uv));
        };
        if let [Some(a), Some(b), Some(c)] = mid {
            face([v[0], a, c]);
            face([v[1], b, a]);
            face([v[2], c, b]);
            face([a, b, c]);
        } else if let Some(j) = (0..3).find(|j| mid[*j].is_some() && mid[(*j + 2) % 3].is_none()) {
            let [a, b, c] = [v[j], v[(j + 1) % 3], v[(j + 2) % 3]];
            let ab = mid[j].unwrap();
            face([a, ab, c]);
            if let Some(bc) = mid[(j + 1) % 3] {
                face([ab, b, bc]);
                face([ab, bc, c]);
            } else {
                face([ab, b, c]);
            }
        } else {
            face(v);
        }
        require(
            out.triangles.len() <= 600_000,
            "dish exceeds 600000 triangles. Increase tolerance",
        )?;
    }
    *m = out;
    Ok(!edges.is_empty())
}
