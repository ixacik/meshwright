//! Per-corner UVs and tangent frames. Preserve welds for geometry checks.
use crate::{
    Mesh, Result,
    spec::{Mapping, Uv},
};
use glam::{Mat2, Vec2, Vec3};
use std::collections::HashMap;

fn project(p: Vec3, n: Vec3) -> Vec2 {
    let a = n.abs();
    if a.y >= a.x.max(a.z) {
        Vec2::new(p.x, p.z * n.y.signum())
    } else if a.x >= a.z {
        Vec2::new(-p.z * n.x.signum(), -p.y)
    } else {
        Vec2::new(p.x * n.z.signum(), -p.y)
    }
}

impl Mesh {
    /// Recover metric repeats on normalized sweep charts from their world
    /// derivatives. One area-weighted scale per chart preserves shared UVs.
    pub(crate) fn metric_sweep(&mut self, start: u32) {
        let mut totals = HashMap::<u32, (Vec2, f32)>::new();
        for ((&chart, &[a, b, c]), &tri) in self.charts.iter().zip(&self.uv).zip(&self.triangles) {
            if chart < start {
                continue;
            }
            let [p, q, r] = tri.map(|k| self.points[k]);
            let (x, y) = (q - p, r - p);
            let (u, v) = (b - a, c - a);
            let jac = u.perp_dot(v).abs();
            let area = x.cross(y).length();
            if jac <= 0. || area <= 0. {
                continue;
            }
            let scale = Vec2::new((x * v.y - y * u.y).length(), (y * u.x - x * v.x).length()) / jac;
            let (sum, weight) = totals.entry(chart).or_default();
            *sum += area * scale;
            *weight += area;
        }
        for (&chart, uv) in self.charts.iter().zip(&mut self.uv) {
            if let Some((sum, weight)) = totals.get(&chart) {
                *uv = uv.map(|p| p * (*sum / *weight));
            }
        }
    }

    /// Interpolate the same metric grid on the master and all trimmed
    /// inserts. Keep wrapped design coordinates intact for picks and masks.
    pub(crate) fn metric_skin(
        &mut self,
        grid: &[Vec2],
        width: usize,
        [lo, hi]: [Vec2; 2],
        charts: u32,
    ) {
        let height = grid.len() / width;
        let density = Vec2::new((width - 1) as f32, (height - 1) as f32);
        for (tri, &chart) in self.uv.iter_mut().zip(&self.charts) {
            if chart < charts {
                *tri = tri.map(|p| {
                    let q = (lo + (hi - lo) * p) * density;
                    let i = (q.x as usize).min(width - 2);
                    let j = (q.y as usize).min(height - 2);
                    let tex = |k: usize| {
                        grid[k * width + i].lerp(grid[k * width + i + 1], q.x - i as f32)
                    };
                    tex(j).lerp(tex(j + 1), q.y - j as f32)
                });
            }
        }
    }

    // Each generator supplies disjoint, normalized charts (body, caps, etc).
    // Recursively split along the longer axis in proportion to surface area.
    pub(crate) fn atlas(&self, resolution: usize) -> Result<Vec<[Vec2; 3]>> {
        let mut area = std::collections::BTreeMap::<u32, f32>::new();
        for (&chart, tri) in self.charts.iter().zip(&self.triangles) {
            let [a, b, c] = tri.map(|k| self.points[k]);
            *area.entry(chart).or_default() += (b - a).cross(c - a).length();
        }
        let mut charts: Vec<_> = area.into_iter().collect();
        charts.sort_by(|a, b| b.1.total_cmp(&a.1));
        let pad = 2. / resolution as f32;
        let mut rects = HashMap::new();
        let mut todo = vec![(charts.as_slice(), Vec2::ZERO, Vec2::ONE)];
        while let Some((group, lo, size)) = todo.pop() {
            if group.len() == 1 {
                rects.insert(group[0].0, (lo + pad, size - 2. * pad));
                continue;
            }
            let axis = usize::from(size.y > size.x);
            let sum = group.iter().map(|(_, a)| *a).sum::<f32>();
            let mut weight = 0.;
            let mut count = 0;
            while count < group.len() - 1 && weight < sum * 0.5 {
                weight += group[count].1;
                count += 1;
            }
            let mut a = size;
            let mut b = size;
            // Keep at least four interior texels for the smallest chart.
            let min = 4. * pad;
            if size[axis] < 2. * min || !sum.is_finite() || sum <= 0. {
                return Err("E312 invalid chart area or insufficient lightmap resolution".into());
            }
            a[axis] = (size[axis] * weight / sum).clamp(min, size[axis] - min);
            b[axis] -= a[axis];
            todo.push((&group[..count], lo, a));
            todo.push((&group[count..], lo + (size - b), b));
        }
        Ok(self
            .charts
            .iter()
            .zip(&self.wrapped)
            .map(|(chart, t)| {
                let (lo, size) = rects[chart];
                t.map(|uv| lo + uv * size)
            })
            .collect())
    }

    pub(crate) fn map(
        &mut self,
        options: &Uv,
        lightmap: Option<usize>,
        tile: Option<Vec2>,
        orientation: f32,
    ) -> Result<()> {
        if let Some(size) = lightmap {
            self.lightmap = self.atlas(size)?;
        }
        if matches!(options.mapping, Mapping::Atlas) {
            self.uv = if lightmap.is_some() {
                self.lightmap.clone()
            } else {
                self.atlas(1024)?
            };
        }
        self.charts = vec![];
        if options.scale.abs().min_element() < 1e-7 {
            return Err("E310 UV scale cannot be zero".into());
        }
        let [lo, hi] = self.bounds();
        // Apply material orientation in metric space before converting to
        // repeats. A 90° turn of a rectangular tile swaps its physical axes.
        let metric = matches!(options.mapping, Mapping::Box | Mapping::Surface);
        let tile = if metric {
            tile.unwrap_or(Vec2::ONE)
        } else {
            Vec2::ONE
        };
        let rot = Mat2::from_angle((options.rotate + orientation).to_radians());
        if matches!(options.mapping, Mapping::Wrap) {
            self.uv = std::mem::take(&mut self.wrapped)
        }
        self.wrapped = vec![];
        let mut frames = HashMap::<_, (Vec3, Vec3)>::new();
        // Keep mirrored triangles separate, even at otherwise identical seams.
        let key = |i: usize, n: Vec3, t: Vec2, mirror: bool| {
            (
                i,
                n.to_array().map(f32::to_bits),
                t.to_array().map(f32::to_bits),
                mirror,
            )
        };
        let mut mirrors = Vec::with_capacity(self.triangles.len());
        for (i, &tri) in self.triangles.iter().enumerate() {
            let points = tri.map(|k| self.points[k]);
            let [a, b, c] = points;
            let e = b - a;
            let f = c - a;
            let normal = e.cross(f);
            let uv = match options.mapping {
                Mapping::Surface | Mapping::Wrap | Mapping::Atlas => self.uv[i],
                Mapping::Box => points.map(|p| project(p, normal)),
                Mapping::Fit | Mapping::Top => {
                    points.map(|p| project((p - lo) / (hi - lo) - 0.5, normal) + 0.5)
                }
            }
            .map(|v| rot * (v * options.scale) / tile + options.offset);
            let [o, u, v] = uv;
            let (u, v) = (u - o, v - o);
            let det = u.perp_dot(v);
            if !det.is_finite() || det == 0. {
                return Err(format!(
                    "E311 collapsed UV triangle {i}. Reduce UV offset or change mapping"
                ));
            }
            let tangent = ((e * v.y - f * u.y) / det).normalize_or_zero();
            let bitangent = ((f * u.x - e * v.x) / det).normalize_or_zero();
            // Labels belong on the local +Y cap. Park sides and underside on
            // the blank corner after tangent calculation, retaining handedness.
            self.uv[i] = if matches!(options.mapping, Mapping::Top)
                && normal.y <= normal.x.abs().max(normal.z.abs())
            {
                points.map(|p| (project((p - lo) / (hi - lo) - 0.5, normal) + 0.5) * 0.0001)
            } else {
                uv
            };
            mirrors.push(det < 0.);
            for j in 0..3 {
                let x = points[(j + 1) % 3] - points[j];
                let y = points[(j + 2) % 3] - points[j];
                let weight = x.cross(y).length().atan2(x.dot(y));
                let frame = frames
                    .entry(key(tri[j], self.normals[i][j], self.uv[i][j], det < 0.))
                    .or_default();
                frame.0 += tangent * weight;
                frame.1 += bitangent * weight;
            }
        }
        self.tangents = self
            .triangles
            .iter()
            .enumerate()
            .map(|(i, tri)| {
                std::array::from_fn(|j| {
                    let n = self.normals[i][j];
                    let (t, b) = frames[&key(tri[j], n, self.uv[i][j], mirrors[i])];
                    let t = (t - n * n.dot(t))
                        .try_normalize()
                        .unwrap_or_else(|| n.any_orthonormal_vector());
                    t.extend(if n.cross(t).dot(b) < 0. { -1. } else { 1. })
                })
            })
            .collect();
        Ok(())
    }
}
