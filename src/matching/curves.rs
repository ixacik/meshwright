use crate::{Result, Scene, camera::View};
use glam::DVec2;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Curve {
    pub name: String,
    pub anchors: Vec<String>,
    pub pixels: Vec<DVec2>,
}

fn closest(p: DVec2, segment: &[DVec2]) -> DVec2 {
    let a = segment[0];
    let d = segment[1] - a;
    a + d * ((p - a).dot(d) / d.length_squared().max(1e-20)).clamp(0., 1.)
}

// Uniform arc length sampling prevents tightly traced regions from
// dominating the score. Symmetric distance detects missing line segments.
fn distances(a: &[DVec2], b: &[DVec2]) -> Result<Vec<(DVec2, DVec2)>> {
    let mut lengths = vec![0.];
    for s in a.windows(2) {
        lengths.push(lengths.last().unwrap() + s[0].distance(s[1]));
    }
    let total = *lengths.last().unwrap();
    if total < 1e-6 || !total.is_finite() {
        return Err("E507 curve collapsed. Trace at least two distinct points".into());
    }
    let n = (total.ceil() as usize).clamp(32, 512);
    let mut out = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let t = total * (i as f64 / n as f64);
        let k = lengths.partition_point(|&v| v <= t).clamp(1, a.len() - 1);
        let l = lengths[k - 1];
        let p = a[k - 1].lerp(a[k], (t - l) / (lengths[k] - l).max(1e-12));
        let q = b
            .windows(2)
            .map(|s| closest(p, s))
            .min_by(|x, y| x.distance_squared(p).total_cmp(&y.distance_squared(p)))
            .unwrap();
        out.push((p, q));
    }
    Ok(out)
}

impl Curve {
    pub fn project(&self, scene: &Scene, view: &View) -> Result<Vec<DVec2>> {
        self.anchors
            .iter()
            .map(|anchor| view.project(scene.anchor(anchor)?.p))
            .collect()
    }
    pub fn compare(&self, scene: &Scene, view: &View) -> Result<(f64, Value)> {
        if self.name.is_empty()
            || !(2..=1024).contains(&self.anchors.len())
            || !(2..=1024).contains(&self.pixels.len())
            || self.pixels.iter().any(|p| !p.is_finite())
        {
            return Err(
                "E507 name each curve and supply 2..1024 anchors and 2..1024 traced pixels".into(),
            );
        }
        let projected = self.project(scene, view)?;
        let forward = distances(&projected, &self.pixels)?;
        let reverse = distances(&self.pixels, &projected)?;
        let mut worst = 0.;
        let mut pair = (projected[0], self.pixels[0]);
        let mut error = 0.;
        for (samples, swap) in [(&forward, false), (&reverse, true)] {
            let mut sum = 0.;
            for &(a, b) in samples {
                let d = a.distance_squared(b);
                sum += d;
                if d > worst {
                    worst = d;
                    pair = if swap { (b, a) } else { (a, b) };
                }
            }
            error += sum / (2. * samples.len() as f64);
        }
        let (p, q) = pair;
        let k = projected
            .iter()
            .enumerate()
            .min_by(|(_, x), (_, y)| x.distance_squared(p).total_cmp(&y.distance_squared(p)))
            .unwrap()
            .0;
        let id = self.anchors[k].split('.').next().unwrap();
        Ok((
            error,
            json!({"name":self.name,"rms_px":error.sqrt(),"max_px":worst.sqrt(),
            "projected_px":p,"reference_px":q,"delta_px":p-q,"nearest_anchor":self.anchors[k],
            "source":scene.parts[id].source}),
        ))
    }
}
