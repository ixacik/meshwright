//! Saved, fixed cameras and image-space reference measurements.
use crate::{Result, Scene};
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::fs;

#[derive(Clone, Copy, PartialEq, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Projection {
    #[default]
    Perspective,
    Orthographic,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct View {
    pub position: Vec3,
    pub target: Vec3,
    #[serde(default = "up")]
    pub up: Vec3,
    #[serde(default)]
    pub projection: Projection,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub clip_at_eye: bool,
    #[serde(default = "width")]
    pub width: usize,
    #[serde(default = "fov")]
    pub fov: f32,
    #[serde(default = "span")]
    pub span: f32,
    #[serde(default = "key")]
    pub light: Vec3,
    #[serde(default)]
    pub exposure: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crop: Option<[usize; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub studio_radius: Option<f32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub landmarks: Vec<Landmark>,
    #[serde(default)]
    pub fit_fov: bool,
}
fn up() -> Vec3 {
    Vec3::Y
}
fn key() -> Vec3 {
    Vec3::new(-0.65, 1.3, 0.8)
}
fn width() -> usize {
    900
}
fn fov() -> f32 {
    45.
}
fn span() -> f32 {
    1.
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Landmark {
    pub name: String,
    pub pixel: Vec2,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anchor: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub world: Option<Vec3>,
}
impl Landmark {
    fn point(&self, scene: &Scene) -> Result<Vec3> {
        match (&self.anchor, self.world) {
            (Some(a), None) => Ok(scene.anchor(a)?.p),
            (None, Some(p)) if p.is_finite() => Ok(p),
            _ => Err(format!(
                "E505 landmark '{}' needs exactly one anchor or world point",
                self.name
            )),
        }
    }
}

impl View {
    pub fn read(path: &str) -> Result<Self> {
        let data = fs::read(path).map_err(|e| format!("{path}: {e}"))?;
        let view: Self = serde_json::from_slice(&data).map_err(|e| format!("{path}: {e}"))?;
        view.validate()?;
        Ok(view)
    }
    pub fn save(&self, path: &str) -> Result<()> {
        self.validate()?;
        let data = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        fs::write(path, data).map_err(|e| format!("{path}: {e}"))
    }
    pub fn region(&self) -> [usize; 4] {
        self.crop.unwrap_or([0, 0, self.width, self.width])
    }
    pub(crate) fn axes(&self) -> (Vec3, Vec3, Vec3) {
        let eye = (self.position - self.target).normalize_or_zero();
        let right = self.up.cross(eye).normalize_or_zero();
        (right, eye.cross(right), eye)
    }
    pub(crate) fn focal(&self) -> f32 {
        0.5 * self.width as f32 / (0.5 * self.fov.to_radians()).tan()
    }
    pub fn validate(&self) -> Result<()> {
        let [x, y, w, h] = self.region();
        if !(64..=1536).contains(&self.width)
            || w == 0
            || h == 0
            || x.saturating_add(w) > self.width
            || y.saturating_add(h) > self.width
        {
            return Err(
                "E504 width must be 64..1536 and crop [x,y,width,height] inside the full frame"
                    .into(),
            );
        }
        if !(1.0..=170.).contains(&self.fov)
            || !self.span.is_finite()
            || self.span <= 0.
            || self
                .studio_radius
                .is_some_and(|r| r <= 0. || !r.is_finite())
            || !(-16.0..=16.).contains(&self.exposure)
        {
            return Err(
                "E504 use fov 1..170 degrees, positive span and studio radius, and exposure -16..16 EV".into(),
            );
        }
        if self.position.distance(self.target) < 1e-6
            || self.axes().0 == Vec3::ZERO
            || self.light.try_normalize().is_none()
        {
            return Err(
                "E504 use distinct position and target, nonparallel up, and nonzero light".into(),
            );
        }
        if self.landmarks.len() > 4096
            || self.landmarks.iter().any(|m| {
                !m.pixel.is_finite() || m.name.is_empty() || m.world.is_some() == m.anchor.is_some()
            })
        {
            return Err("E505 supply up to 4096 named landmarks with a pixel pair and exactly one world point or anchor".into());
        }
        Ok(())
    }
}

// A small local bundle adjustment with fixed 3D points. Translation is in
// metres in the current camera frame. Rotation is an incremental axis-angle.
// Optimizing log focal length keeps it positive.
use glam::{DMat3, DQuat, DVec2, DVec3};
use serde_json::{Value, json};

type Equation = [[f64; 8]; 7];

#[derive(Clone, Copy)]
struct Pose {
    position: DVec3,
    axes: DMat3,
    focal: f64,
    perspective: bool,
}
impl Pose {
    fn new(v: &View) -> Self {
        let (x, y, z) = v.axes();
        let perspective = v.projection == Projection::Perspective;
        Self {
            position: v.position.as_dvec3(),
            axes: DMat3::from_cols(x.as_dvec3(), y.as_dvec3(), z.as_dvec3()),
            perspective,
            focal: if perspective {
                v.focal() as f64
            } else {
                v.width as f64 / v.span as f64
            },
        }
    }
    fn step(self, delta: [f64; 7]) -> Self {
        let [x, y, z, a, b, c, k] = delta;
        let rotation = DQuat::from_scaled_axis(DVec3::new(a, b, c));
        Self {
            position: self.position + self.axes * DVec3::new(x, y, z),
            axes: self.axes * DMat3::from_quat(rotation),
            focal: self.focal * k.exp(),
            ..self
        }
    }
    fn project(&self, point: DVec3) -> Option<(DVec3, DVec2)> {
        let q = self.axes.transpose() * (point - self.position);
        if self.perspective && -q.z < 1e-7 {
            return None;
        }
        let scale = if self.perspective {
            self.focal / -q.z
        } else {
            self.focal
        };
        let screen = DVec2::new(q.x, -q.y) * scale;
        screen.is_finite().then_some((q, screen))
    }
    fn equations(&self, points: &[(DVec3, DVec2)], fit_fov: bool) -> Option<(Equation, f64)> {
        let mut eq = [[0.; 8]; 7];
        let mut cost = 0.;
        for &(point, reference) in points {
            let (q, screen) = self.project(point)?;
            let residual = reference - screen;
            cost += residual.length_squared();
            let derivatives = [
                DVec3::new(self.focal, 0., screen.x) / -q.z,
                DVec3::new(0., -self.focal, screen.y) / -q.z,
            ];
            for (i, d) in derivatives.into_iter().enumerate() {
                // d dot (q cross rotation) = rotation dot (d cross q)
                let r = d.cross(q);
                let j = [
                    -d.x,
                    -d.y,
                    -d.z,
                    r.x,
                    r.y,
                    r.z,
                    if fit_fov { screen[i] } else { 0. },
                    residual[i],
                ];
                for row in 0..7 {
                    for col in row..8 {
                        eq[row][col] += j[row] * j[col];
                    }
                }
            }
        }
        if !fit_fov {
            eq[6][6] = 1.
        }
        Some((eq, cost))
    }
}

// Eliminate the symmetric normal system in its upper triangle. Track the
// smallest relative pivot before damping to catch unconstrained fits.
fn solve(mut eq: Equation, damping: f64) -> Option<([f64; 7], f64)> {
    let mut quality = 1_f64;
    let scale: [f64; 7] = std::array::from_fn(|i| eq[i][i]);
    for i in 0..7 {
        eq[i][i] += damping * scale[i];
        if eq[i][i] <= 1e-12 * scale[i] || !eq[i][i].is_finite() {
            return None;
        }
        quality = quality.min(eq[i][i] / scale[i]);
        let pivot = eq[i];
        for (row, target) in eq.iter_mut().enumerate().skip(i + 1) {
            let ratio = pivot[row] / pivot[i];
            for (dest, &source) in target[row..].iter_mut().zip(&pivot[row..]) {
                *dest -= ratio * source;
            }
        }
    }
    let mut solution = [0.; 7];
    for i in (0..7).rev() {
        let sum: f64 = (i + 1..7).map(|k| eq[i][k] * solution[k]).sum();
        solution[i] = (eq[i][7] - sum) / eq[i][i];
    }
    Some((solution, quality))
}

impl View {
    /// Project to uncropped pixels using the same pose as landmark fitting.
    /// Full-frame pixel coordinates in this fixed camera.
    pub fn project(&self, point: Vec3) -> Result<DVec2> {
        Pose::new(self)
            .project(point.as_dvec3())
            .map(|(_, p)| p + self.width as f64 * 0.5)
            .ok_or_else(|| "E507 feature is behind the camera".into())
    }

    /// Compare against the original full-frame pixels. Keep crops out of
    /// calibration so a close-up and a full render share the same solution.
    pub fn measure(&self, scene: &Scene) -> Result<Value> {
        self.validate()?;
        let pose = Pose::new(self);
        let mut total = 0.;
        let mut pairs = Vec::new();
        for m in &self.landmarks {
            let point = m.point(scene)?;
            let (_, screen) = pose
                .project(point.as_dvec3())
                .ok_or_else(|| format!("E505 landmark '{}' is behind the camera", m.name))?;
            let projected = screen + self.width as f64 * 0.5;
            let delta = projected - m.pixel.as_dvec2();
            total += delta.length_squared();
            pairs.push(
                json!({"name":m.name,"world":point,"reference_px":m.pixel,"projected_px":projected,
                "delta_px":delta,"error_px":delta.length()}),
            );
        }
        let rms = (!pairs.is_empty()).then(|| (total / pairs.len() as f64).sqrt());
        Ok(json!({"ok":true,"landmarks":pairs,"rms_px":rms}))
    }

    pub fn fit(&self, scene: &Scene) -> Result<(View, Value)> {
        self.validate()?;
        let needed = if self.fit_fov { 6 } else { 4 };
        if self.projection != Projection::Perspective || self.landmarks.len() < needed {
            return Err(format!(
                "E505 fit requires a perspective view and at least {needed} landmark pairs"
            ));
        }
        let points = self
            .landmarks
            .iter()
            .map(|m| {
                Ok((
                    m.point(scene)?.as_dvec3(),
                    m.pixel.as_dvec2() - self.width as f64 * 0.5,
                ))
            })
            .collect::<Result<Vec<_>>>()?;
        let mut pose = Pose::new(self);
        let (mut eq, mut cost) = pose
            .equations(&points, self.fit_fov)
            .ok_or("E505 move the initial camera so all landmarks lie in front")?;
        let initial = (cost / points.len() as f64).sqrt();
        let mut damping = 1e-3;
        let mut accepted = 0;
        let singular = "E505 ambiguous camera fit. Spread landmarks across the image and in depth, or lock the FOV";
        for _ in 0..80 {
            let (delta, _) = solve(eq, damping).ok_or(singular)?;
            let trial = pose.step(delta);
            let fov = 2. * (0.5 * self.width as f64 / trial.focal).atan().to_degrees();
            if (1. - 1e-5..=170. + 1e-5).contains(&fov)
                && let Some((next, error)) = trial.equations(&points, self.fit_fov)
                && error < cost
            {
                let change = cost - error;
                eq = next;
                cost = error;
                pose = trial;
                accepted += 1;
                damping = (damping * 0.3).max(1e-12);
                if change < 1e-10 * (1. + cost) {
                    break;
                }
            } else {
                damping *= 10.;
                if damping > 1e10 {
                    break;
                }
            }
        }
        let (_, pivot) = solve(eq, 0.).ok_or(singular)?;
        let mut view = self.clone();
        view.position = pose.position.as_vec3();
        view.target =
            view.position - pose.axes.z_axis.as_vec3() * self.position.distance(self.target);
        view.up = pose.axes.y_axis.as_vec3();
        if self.fit_fov {
            view.fov = (2. * (0.5 * self.width as f64 / pose.focal).atan().to_degrees() as f32)
                .clamp(1., 170.);
        }
        let mut report = view.measure(scene)?;
        let rms = report["rms_px"]
            .as_f64()
            .ok_or("E505 non-finite reprojection error")?;
        let confidence = if pivot < 1e-5 || rms > 4. {
            "low"
        } else if pivot < 1e-3 || rms > 1. || points.len() < 8 {
            "medium"
        } else {
            "high"
        };
        report["fit"] = json!({"initial_rms_px":initial,"accepted_steps":accepted,"min_relative_pivot":pivot,
            "confidence":confidence,"fit_fov":self.fit_fov,"fov":view.fov});
        Ok((view, report))
    }
}

impl View {
    /// Compare a black-on-white full-frame reference to the rendered silhouette.
    pub fn compare_mask(
        &self,
        asset: &crate::spec::Asset,
        scene: &Scene,
        path: &str,
    ) -> Result<Value> {
        let mask = self.load_mask(std::path::Path::new(path))?;
        self.compare_loaded(asset, scene, &mask)
    }

    /// Keep observations fixed for a sequence of shape proposals.
    pub(crate) fn load_mask(&self, path: &std::path::Path) -> Result<Vec<bool>> {
        self.validate()?;
        let reference = crate::texture::Image::read(path)?;
        let n = self.width;
        if reference.width != n || reference.height != n {
            return Err(format!(
                "E506 expected {n} x {n} black-on-white silhouette, before crop"
            ));
        }
        let mask: Vec<_> = (0..n * n)
            .map(|i| {
                let uv = (Vec2::new((i % n) as f32, (i / n) as f32) + 0.5) / n as f32;
                let p = reference.sample(uv, false);
                (1. - p.x) * p.w > 0.5
            })
            .collect();
        Ok(mask)
    }

    pub(crate) fn compare_loaded(
        &self,
        asset: &crate::spec::Asset,
        scene: &Scene,
        mask: &[bool],
    ) -> Result<Value> {
        let n = self.width;
        let pixels = crate::render::silhouette(asset, scene, self)?;
        let model: Vec<_> = pixels
            .as_chunks::<3>()
            .0
            .iter()
            .map(|p| p[0] < 128)
            .collect();
        let mut union = 0;
        let mut intersection = 0;
        for (&a, &b) in model.iter().zip(mask) {
            union += usize::from(a || b);
            intersection += usize::from(a && b);
        }
        let edges = |data: &[bool]| -> Vec<bool> {
            (0..n * n)
                .map(|i| {
                    data[i]
                        && (i % n == 0
                            || i % n == n - 1
                            || i < n
                            || i >= n * (n - 1)
                            || !data[i - 1]
                            || !data[i + 1]
                            || !data[i - n]
                            || !data[i + n])
                })
                .collect()
        };
        let (a, b) = (edges(&model), edges(mask));
        if !a.contains(&true) || !b.contains(&true) {
            return Err(
                "E506 empty reference or model silhouette. Check framing and mask polarity".into(),
            );
        }
        let mut errors = contour_errors(n, &a, &b);
        errors.extend(contour_errors(n, &b, &a));
        let rms =
            (errors.iter().map(|&v| (v as f64).powi(2)).sum::<f64>() / errors.len() as f64).sqrt();
        let max = errors.iter().copied().fold(0., f32::max);
        Ok(
            json!({"iou":intersection as f64/union as f64,"rms_px":rms,"max_px":max,"method":"symmetric 8-neighbor contour distance"}),
        )
    }
}

// Two-pass chamfer transform to avoid a quadratic search over contour pairs.
fn contour_errors(n: usize, from: &[bool], to: &[bool]) -> Vec<f32> {
    let mut distance: Vec<_> = to
        .iter()
        .map(|&hit| if hit { 0. } else { f32::INFINITY })
        .collect();
    for pass in 0..2 {
        for i in 0..n * n {
            let mut d = distance[i];
            if i % n > 0 {
                d = d.min(distance[i - 1] + 1.);
            }
            if i >= n {
                d = d.min(distance[i - n] + 1.);
                if i % n > 0 {
                    d = d.min(distance[i - n - 1] + std::f32::consts::SQRT_2);
                }
                if i % n < n - 1 {
                    d = d.min(distance[i - n + 1] + std::f32::consts::SQRT_2);
                }
            }
            distance[i] = d;
        }
        distance.reverse();
        debug_assert!(pass == 0 || distance.iter().all(|d| d.is_finite()));
    }
    distance
        .into_iter()
        .zip(from)
        .filter_map(|(d, &hit)| hit.then_some(d))
        .collect()
}
