//! Orthographic depth at a declared mouth plane. Test the triangles themselves
//! and record what the visible (material-aware) camera would have picked too.
use super::{Asset, Camera, Mode, Result, Scan, Scene, Surface, View, capture_view, png};
use crate::render::{render_view, section_at};
use glam::Vec3;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeSet, fs, path::Path};

const N: usize = 257;
const MID: usize = N / 2;
const CENTER: usize = MID * (N + 1);
const RIM: usize = 64;
// Compiled vertices, projection and reconstruction all use f32 metres.
// Match the review section's sub-micron slack at inclusive limits.
const EPS: f32 = 1e-7;
const RIMS: [usize; 4] = [
    CENTER - RIM,
    CENTER + RIM,
    CENTER - N * RIM,
    CENTER + N * RIM,
];

#[derive(Deserialize, PartialEq, Copy, Clone, serde::Serialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Open,
    Recess,
    Flush,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DepthCheck {
    name: String,
    center: Vec3,
    direction: Vec3,
    up: Option<Vec3>,
    rim_radius: f32,
    #[serde(default)]
    radius: f32,
    expect: Kind,
    #[serde(default = "tolerance")]
    tolerance: f32,
    min_depth: Option<f32>,
    max_depth: Option<f32>,
    part: Option<String>,
}

fn tolerance() -> f32 {
    0.00005
}

pub(super) fn evaluate(
    asset: &Asset,
    scene: &Scene,
    checks: &[DepthCheck],
    output: &Path,
) -> Result<Vec<Value>> {
    if checks.len() > 64 {
        return Err("at most 64 depth checks".into());
    }
    let mut names = BTreeSet::new();
    checks
        .iter()
        .enumerate()
        .map(|(i, c)| {
            if c.name.trim().is_empty() || !names.insert(&c.name) {
                return Err("depth checks need unique nonempty names".into());
            }
            c.measure(asset, scene, output, i + 1)
                .map_err(|e| format!("depth '{}': {e}", c.name))
        })
        .collect()
}

impl DepthCheck {
    fn camera(&self, scene: &Scene) -> Result<View> {
        let direction = self
            .direction
            .try_normalize()
            .ok_or("expected a nonzero direction")?;
        let up = self.up.unwrap_or(if direction.y.abs() > 0.99 {
            Vec3::Z
        } else {
            Vec3::Y
        });
        if !self.center.is_finite()
            || !up.is_finite()
            || up.cross(direction).try_normalize().is_none()
        {
            return Err("expected a finite center and up nonparallel to direction".into());
        }
        let pitch = self.rim_radius / RIM as f32;
        if !(pitch > 0.
            && pitch.is_finite()
            && self.radius >= 0.
            && self.radius < self.rim_radius
            && (self.radius == 0. || self.radius >= pitch))
        {
            return Err("use a positive rim_radius and a radius of zero or between rim_radius/64 and rim_radius (exclusive at the top)".into());
        }
        if !(self.tolerance >= 0. && self.tolerance.is_finite())
            || self.min_depth.is_some_and(|d| !d.is_finite() || d < 0.)
            || self.max_depth.is_some_and(|d| {
                !d.is_finite() || d <= self.tolerance || d < self.min_depth.unwrap_or_default()
            })
            || (self.expect != Kind::Recess
                && (self.min_depth.is_some() || self.max_depth.is_some()))
        {
            return Err("use nonnegative tolerance and ordered depth bounds only for a recess, with max_depth above tolerance".into());
        }
        if let Some(part) = &self.part
            && (self.expect == Kind::Open || !scene.parts.contains_key(part))
        {
            return Err(format!(
                "expected a known first-hit part for flush or recess, got '{part}'"
            ));
        }
        let mut view = capture_view(scene, N, 0., 0.)?;
        let distance = scene
            .parts
            .values()
            .flat_map(|p| {
                p.mesh
                    .points
                    .iter()
                    .map(|&v| p.frame.point(v).distance(self.center))
            })
            .fold(1_f32, f32::max);
        view.target = self.center;
        view.position = self.center - direction * (2. * distance);
        view.up = up;
        view.span = N as f32 * pitch;
        view.validate()?;
        Ok(view)
    }

    fn accepts(&self, depth: Option<f32>, part: &str) -> bool {
        if self.part.as_ref().is_some_and(|id| id != part) {
            return false;
        }
        match (self.expect, depth) {
            (Kind::Open, None) => true,
            (Kind::Flush, Some(d)) => d.abs() <= self.tolerance + EPS,
            (Kind::Recess, Some(d)) => {
                d > self.tolerance + EPS
                    && self.min_depth.is_none_or(|m| d >= m - EPS)
                    && self.max_depth.is_none_or(|m| d <= m + EPS)
            }
            _ => false,
        }
    }

    fn measure(&self, asset: &Asset, scene: &Scene, output: &Path, index: usize) -> Result<Value> {
        let view = self.camera(scene)?;
        let visible = Scan::new(asset, scene, &view, false)?;
        let cam = visible.cam;
        let mut surface = vec![Surface::default(); N * N];
        let depth = cam.raster_layer(asset, scene, Some(&mut surface), Mode::Ids, None, true);
        let geometry = Scan {
            cam,
            surface,
            depth,
        };
        let parts = scene.parts.iter().collect::<Vec<_>>();
        let first = |scan: &Scan, i| scan.id(i).map_or("background", |id| parts[id].0.as_str());
        let signed = |scan: &Scan, i: usize| scan.id(i).map(|_| -scan.depth[i] / cam.scale);
        let hit = |i| {
            let part = geometry.id(i).map(|id| parts[id].1);
            json!({"pixel":[i%N,i/N],"first_hit":first(&geometry,i),
                "triangle":part.map(|_|geometry.surface[i].triangle),
                "source":part.and_then(|p|p.source.as_deref()),"position":geometry.ray(i,&view).2,
                "depth_mm":signed(&geometry,i).map(|d|d*1000.),
                "visible_hit":first(&visible,i),"visible_depth_mm":signed(&visible,i).map(|d|d*1000.)})
        };
        // An empty scene or badly aimed camera must never certify a hole.
        let anchored = RIMS
            .iter()
            .all(|&i| signed(&geometry, i).is_some_and(|d| d.abs() <= self.tolerance + EPS));
        let mut bad = Vec::new();
        let mut count = 0usize;
        let mut limits = None::<[f32; 2]>;
        let mut clear = 0usize;
        let radius = self.radius / (self.rim_radius / RIM as f32);
        for y in MID - RIM..=MID + RIM {
            for x in MID - RIM..=MID + RIM {
                if (x.abs_diff(MID).pow(2) + y.abs_diff(MID).pow(2)) as f32 > radius * radius {
                    continue;
                }
                count += 1;
                let i = y * N + x;
                let depth = signed(&geometry, i);
                if let Some(d) = depth {
                    let [lo, hi] = limits.unwrap_or([d, d]);
                    limits = Some([lo.min(d), hi.max(d)]);
                } else {
                    clear += 1;
                }
                if !self.accepts(depth, first(&geometry, i)) {
                    bad.push(i)
                }
            }
        }
        let state = if !anchored {
            "unchecked"
        } else if bad.is_empty() {
            "passed"
        } else {
            "failed"
        };
        let reason = match state {
            "unchecked" => Some("One or more rim samples missed the specified entrance plane"),
            "failed" => Some("A sample disagrees with the expected depth or first hit"),
            _ => None,
        };
        let path = |suffix: &str| output.join(format!("depth-{index:03}{suffix}"));
        let save = |suffix: &str, bytes: Vec<u8>| {
            fs::write(path(suffix), bytes).map_err(|e| format!("{}: {e}", path(suffix).display()))
        };
        view.save(path(".json").to_str().ok_or("non-UTF8 output path")?)?;
        save(
            ".png",
            visible.crop(view.region(), if anchored { &bad } else { &RIMS }, CENTER)?,
        )?;
        let mut oblique = view.clone();
        let distance = view.position.distance(view.target);
        oblique.up = cam.up;
        oblique.position = view.target + (cam.eye + cam.right * 0.65).normalize() * distance;
        oblique.save(
            path("-oblique.json")
                .to_str()
                .ok_or("non-UTF8 output path")?,
        )?;
        save(
            "-oblique.png",
            render_view(asset, scene, &oblique, "beauty")?,
        )?;
        let center_depth = signed(&geometry, CENTER);
        save("-section.png", section(scene, &view, cam, center_depth)?)?;
        let mut result = json!({
            "name":self.name, "state":state, "ok":anchored.then_some(bad.is_empty()), "reason":reason,
            "expect":self.expect, "expected_part":self.part, "tolerance_mm":self.tolerance*1000.,
            "min_depth_mm":self.min_depth.map(|d|d*1000.), "max_depth_mm":self.max_depth.map(|d|d*1000.),
            "center":view.target, "direction":-cam.eye, "radius_mm":self.radius*1000.,
            "rim_radius_mm":self.rim_radius*1000., "rim":RIMS.map(hit),
            "samples":count, "clear_samples":clear, "rejected_samples":bad.len(),
            "observed_range_mm":limits.map(|pair|pair.map(|d|d*1000.)),
            "witness":bad.first().copied().map(hit),
            "view":path(".json"), "crop":path(".png"), "section":path("-section.png"),
            "oblique":path("-oblique.png"),"oblique_view":path("-oblique.json")
        });
        if let Value::Object(center) = hit(CENTER) {
            result.as_object_mut().unwrap().extend(center);
        }
        Ok(result)
    }
}

/// A section through the exact centre in the camera-right/depth plane.
/// Keep the ray and its stop visible even for deep recesses.
fn section(scene: &Scene, view: &View, cam: Camera, depth: Option<f32>) -> Result<Vec<u8>> {
    let mut side = view.clone();
    side.up = cam.eye;
    side.position = view.target - cam.up * view.position.distance(view.target);
    side.span = view.span.max(2.3 * depth.unwrap_or_default().abs());
    let cross = Camera::saved(scene, &side)?;
    let mut pixels = section_at(scene, cross, 0.);
    let end = depth.map_or(N - 1, |d| {
        (MID as f32 + d * cross.scale)
            .round()
            .clamp(0., (N - 1) as f32) as usize
    });
    for y in 0..=end {
        if y % 6 < 4 {
            let i = 3 * (y * N + MID);
            pixels[i..i + 3].copy_from_slice(&[0, 148, 128]);
        }
    }
    if depth.is_some() {
        for y in end.saturating_sub(2)..=(end + 2).min(N - 1) {
            let i = 3 * (y * N + MID - 2);
            pixels[i..i + 15].as_chunks_mut::<3>().0.fill([234, 80, 40]);
        }
    }
    png(N as u32, N as u32, &pixels)
}
