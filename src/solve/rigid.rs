//! Test the actual modifier output while the original vertex indices survive.
//! Subdivision and refinement append edge points after the original indices.
use crate::{Result, geometry::require, spec::Rigid};
use glam::Vec3;
use serde_json::{Value, json};

fn anchors(points: &[Vec3]) -> Vec<usize> {
    // Span as much of the affine hull as possible, including thin parts.
    let far = |distance: &dyn Fn(Vec3) -> f32| {
        (0..points.len())
            .max_by(|&a, &b| distance(points[a]).total_cmp(&distance(points[b])))
            .unwrap()
    };
    let a = far(&|p| p.distance_squared(points[0]));
    let delta = |p| p - points[a];
    let b = far(&|p| p.distance_squared(points[a]));
    let line = delta(points[b]).normalize_or_zero();
    let c = far(&|p| line.cross(delta(p)).length_squared());
    let normal = line.cross(delta(points[c])).normalize_or_zero();
    let d = far(&|p| normal.dot(delta(p)).abs());
    let mut ids = vec![a, b, c, d];
    ids.sort_unstable();
    ids.dedup();
    ids
}

impl Rigid {
    pub(super) fn check(&self, id: &str, before: &[Vec3], after: &[Vec3]) -> Result<Value> {
        let tol = self.tolerance.unwrap_or(0.00005);
        require(
            tol.is_finite() && tol >= 0. && before.len() >= 2 && before.len() == after.len(),
            "E429 rigid requires nonnegative tolerance and a mesh with stable original vertices",
        )?;
        let ids = if let Some(points) = &self.landmarks {
            require(
                (2..=32).contains(&points.len()),
                "E429 use 2..32 local landmark coordinates",
            )?;
            let mut ids: Vec<usize> = vec![];
            for &q in points {
                let i = (0..before.len())
                    .min_by(|&a, &b| {
                        q.distance_squared(before[a])
                            .total_cmp(&q.distance_squared(before[b]))
                    })
                    .unwrap();
                require(
                    q.is_finite() && ids.iter().all(|&j| before[j] != before[i]),
                    "E429 rigid landmarks must snap to distinct vertices. Use local coordinates or increase resolution",
                )?;
                ids.push(i);
            }
            ids
        } else {
            anchors(before)
        };
        let mut worst = (0., ids[0], ids[0], 0., 0.);
        let mut count = 0usize;
        let mut test = |i: usize, j: usize| {
            let a = before[i].distance(before[j]);
            let b = after[i].distance(after[j]);
            let change = (b - a).abs();
            if count == 0 || change > worst.0 || !change.is_finite() {
                worst = (change, i, j, a, b);
            }
            count += 1;
        };
        for (k, &i) in ids.iter().enumerate() {
            if self.landmarks.is_some() {
                for &j in &ids[..k] {
                    test(i, j);
                }
            } else {
                for j in 0..before.len() {
                    if i != j {
                        test(i, j);
                    }
                }
            }
        }
        let (error, i, j, a, b) = worst;
        let mut check = json!({"rigid":id,"method":if self.landmarks.is_some() {"pairwise nearest rest vertices"} else {"affine span anchors to every rest vertex"},
            "samples":count,
            "max_change_mm":error*1000.,"tolerance_mm":tol*1000.});
        if self.landmarks.is_some() {
            check["landmarks_local_m"] = json!(ids.iter().map(|&i| before[i]).collect::<Vec<_>>());
        }
        if !error.is_finite() || error > 0. {
            check["worst_pair_local_m"] = json!([before[i], before[j]]);
            check["rest_mm"] = json!(a * 1000.);
            check["final_mm"] = json!(b * 1000.);
        }
        if !error.is_finite() || error > tol {
            return Err(format!(
                "E429 {id}: rigid spacing changed {:.4} mm (limit {:.4} mm). Mount with .attach or .behind and conform a separate seal instead.\nFit: {check}",
                error * 1000.,
                tol * 1000.
            ));
        }
        Ok(check)
    }
}
