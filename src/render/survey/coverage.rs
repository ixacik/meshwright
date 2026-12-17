//! First-hit resolution and blind spots by dominant world-space face normal.
//! Triangle samples are evidence of visibility, never certificates of completeness.
use super::{Result, Scene, Value, View, json, write};
use crate::{render::pick_view, spec::Asset};
use glam::Vec3;
use std::path::Path;

pub(super) struct Coverage {
    hits: Vec<Vec<[u32; 3]>>,
    threshold: usize,
}

#[derive(Default)]
struct Region {
    pixels: [u32; 3],
    triangles: usize,
    unseen: usize,
    area: f32,
    missed_area: f32,
    // Prefer a blind spot, then the largest triangle.
    witness: Option<(bool, f32, usize, [Vec3; 3])>,
}

impl Coverage {
    pub fn new(scene: &Scene, threshold: usize) -> Self {
        Self {
            hits: scene
                .parts
                .values()
                .map(|p| vec![[0; 3]; p.mesh.triangles.len()])
                .collect(),
            threshold,
        }
    }

    pub fn hit(&mut self, part: usize, triangle: usize, view: usize) {
        self.hits[part][triangle][view] += 1;
    }

    pub fn report(
        self,
        asset: &Asset,
        scene: &Scene,
        focus: Option<&str>,
        out: &Path,
        views: &[View],
    ) -> Result<Value> {
        let mut rows = vec![];
        let mut candidates = vec![];
        let (mut unseen, mut small, mut gaps) = (0, 0, 0);
        for ((id, p), hits) in scene.parts.iter().zip(self.hits) {
            if focus.is_some_and(|f| f != id) {
                continue;
            }
            let mut bins: [Region; 6] = std::array::from_fn(|_| Region::default());
            for (i, (face, counts)) in p.mesh.triangles.iter().zip(hits).enumerate() {
                let pts = face.map(|j| p.frame.point(p.mesh.points[j]));
                let [a, b, c] = pts;
                let n = (b - a).cross(c - a);
                let area = 0.5 * n.length();
                if area == 0. {
                    continue;
                }
                let axis = n.abs().max_position();
                let bin = &mut bins[axis * 2 + usize::from(n[axis] < 0.)];
                bin.triangles += 1;
                bin.area += area;
                let missed = counts == [0; 3];
                if missed {
                    bin.unseen += 1;
                    bin.missed_area += area;
                }
                for (sum, count) in bin.pixels.iter_mut().zip(counts) {
                    *sum += count;
                }
                if bin
                    .witness
                    .is_none_or(|(m, a, _, _)| (missed, area) > (m, a))
                {
                    bin.witness = Some((missed, area, i, pts));
                }
            }
            for (direction, r) in ["+x", "-x", "+y", "-y", "+z", "-z"].into_iter().zip(bins) {
                let Some((_, _, triangle, [a, b, c])) = r.witness else {
                    continue;
                };
                let (view, &best) = r.pixels.iter().enumerate().max_by_key(|(_, n)| *n).unwrap();
                let status = if best == 0 {
                    unseen += 1;
                    "unseen"
                } else if (best as usize) < self.threshold {
                    small += 1;
                    "undersampled"
                } else if r.unseen > 0 {
                    gaps += 1;
                    "partial"
                } else {
                    "sampled"
                };
                if status != "sampled" {
                    candidates.push((r.missed_area, r.area, rows.len(), [a, b, c]));
                }
                rows.push(json!({"id":id,"normal":direction,"status":status,
                    "pixels":r.pixels,"best_view":(best>0).then_some(view+1),
                    "triangles":r.triangles,"unseen_triangles":r.unseen,
                    "unseen_triangle_area_fraction":r.missed_area/r.area,"witness_triangle":triangle,
                    "target_m":(a+b+c)/3.}));
            }
        }
        // Verify the centre ray. For an obstruction, try a section just above the target.
        candidates.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| b.1.total_cmp(&a.1)));
        let mut next = vec![];
        for (i, (_, _, row, [a, b, c])) in candidates.into_iter().take(3).enumerate() {
            let normal = (b - a).cross(c - a).normalize();
            let mut view = views[0].clone();
            view.target = (a + b + c) / 3.;
            view.position = view.target + normal * view.span.max(0.01);
            view.span = 1.6 * a.distance(b).max(a.distance(c)).max(b.distance(c));
            view.up = if normal.y.abs() > 0.95 {
                Vec3::Z
            } else {
                Vec3::Y
            };
            let r = &rows[row];
            let pixel = [view.width / 2; 2];
            let matches =
                |hit: &Value| hit["id"] == r["id"] && hit["triangle"] == r["witness_triangle"];
            let first = pick_view(asset, scene, pixel, &view)?;
            let mut verified = matches(&first);
            if !verified && first["hit"] == true {
                let mut cut = view.clone();
                cut.position = cut.target + normal * (cut.span * 0.0001).clamp(0.000005, 0.00005);
                cut.clip_at_eye = true;
                if let Ok(hit) = pick_view(asset, scene, pixel, &cut)
                    && matches(&hit)
                {
                    view = cut;
                    verified = true;
                }
            }
            let path = out.join(format!("inspect-{}.json", i + 1));
            view.save(path.to_str().ok_or("invalid path")?)?;
            next.push(json!({"camera":path,"id":r["id"],"normal":r["normal"],
                "triangle":r["witness_triangle"],"status":r["status"],
                "pixel":pixel,"verified_hit":verified,"section":view.clip_at_eye,
                "original_first_id":first["id"]}));
        }
        let path = out.join("surfaces.json");
        let summary = json!({"manifest":path,"min_pixels":self.threshold,"regions":rows.len(),
            "unseen":unseen,"undersampled":small,"partial":gaps,"suggested_views":next});
        write(
            &path,
            serde_json::to_vec_pretty(&json!({"summary":summary,"regions":rows}))
                .map_err(|e| e.to_string())?,
        )?;
        Ok(summary)
    }
}
