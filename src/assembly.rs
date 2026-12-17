//! Declarative placement. Work in the attachment frame and use the final
//! tessellated footprint so bevels, rotations and modifiers count toward fit.
use crate::{
    Frame, Mesh, Result, Scene,
    articulation::Axis,
    geometry::require,
    spec::{Form, Part},
};
use glam::{Quat, Vec3};
use serde::Deserialize;

#[derive(Clone, Copy, PartialEq, Deserialize)]
pub struct Silhouette(pub f32, pub f32, #[serde(default)] pub Option<Vec3>);

#[derive(Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Distribution {
    pub count: usize,
    pub across: String,
    #[serde(default = "along")]
    pub axis: Axis,
    #[serde(default)]
    pub margin: f32,
    #[serde(default)]
    pub gap: f32,
    #[serde(default)]
    pub interleave: bool,
    #[serde(skip)]
    pub index: usize,
}
fn along() -> Axis {
    Axis::X
}

#[derive(Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Span {
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub start_offset: Vec3,
    #[serde(default)]
    pub end_offset: Vec3,
    #[serde(default)]
    pub gap: f32,
}

#[derive(Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Band {
    pub host: String,
    #[serde(default)]
    pub gap: f32,
}
#[derive(Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reach {
    pub datum: String,
    pub min: f32,
    pub max: f32,
}
#[derive(Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Joint {
    pub host: String,
    pub depth: f32,
    pub axis: Axis,
}

#[derive(Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Access {
    pub size: [f32; 2],
    pub depth: f32,
    #[serde(default)]
    pub offset: Vec3,
    pub against: Option<Vec<String>>,
    #[serde(default)]
    pub exclude: Vec<String>,
}

pub(crate) fn expand(parts: Vec<Part>) -> Result<Vec<Part>> {
    let mut result = Vec::with_capacity(parts.len());
    for mut p in parts {
        if let Some(b) = &p.band {
            require(
                matches!(p.form, Form::Ring { .. })
                    && p.on.is_none()
                    && p.behind.is_none()
                    && p.radial.is_none()
                    && p.offset.x == 0.
                    && p.offset.z == 0.
                    && p.rotate == Vec3::ZERO
                    && b.gap >= 0.,
                "band requires a ring, nonnegative gap and optional axial Y offset",
            )?;
            p.on = Some(format!("{}.center", b.host));
        }
        let Some(d) = &p.distribute else {
            result.push(p);
            continue;
        };
        let count = d.count;
        if !(1..=256).contains(&count)
            || d.axis == Axis::Y
            || !d.margin.is_finite()
            || d.margin < 0.
            || !d.gap.is_finite()
            || p.on.is_some()
            || p.radial.is_some()
            || p.behind.is_some()
            || p.between.is_some()
            || p.split.is_some()
            || !p.regions.is_empty()
            || !p.pockets.is_empty()
            || p.edge_fillet.is_some()
            || matches!(
                p.form,
                Form::Pipe { .. }
                    | Form::Bridge(_)
                    | Form::Blend(_)
                    | Form::Reflect(_)
                    | Form::PrintOn(_)
            )
            || p.modifiers.iter().any(|op| !op.inputs().is_empty())
            || result.len().saturating_add(count) > 65536
        {
            return Err(format!(
                "{}: distribute needs an independent solid, 1..256 copies, x or z axis and nonnegative margin",
                p.id
            ));
        }
        p.on = Some(d.across.clone());
        if count == 1 {
            result.push(p);
            continue;
        }
        for i in 0..count {
            let mut item = p.clone();
            item.id = format!("{}_{i}", p.id);
            item.source.get_or_insert_with(|| p.id.clone());
            item.distribute.as_mut().unwrap().index = i;
            result.push(item);
        }
    }
    Ok(result)
}

fn bounds(points: &[Vec3], rotation: Quat) -> [Vec3; 2] {
    points
        .iter()
        .fold([Vec3::INFINITY, Vec3::NEG_INFINITY], |[a, b], v| {
            let p = rotation * *v;
            [a.min(p), b.max(p)]
        })
}
impl Distribution {
    pub(crate) fn position(
        &self,
        scene: &Scene,
        base: Frame,
        rot: Quat,
        mesh: &Mesh,
        offset: Vec3,
    ) -> Result<Vec3> {
        let (id, face) = self
            .across
            .split_once('.')
            .ok_or("expected a face anchor")?;
        require(
            matches!(
                face,
                "top" | "bottom" | "left" | "right" | "front" | "back" | "rear"
            ),
            "distribute needs a planar bounds face",
        )?;
        let host = &scene.parts[id];
        let [a, b] = bounds(&host.mesh.points, base.q.inverse() * host.frame.q);
        let [lo, hi] = bounds(&mesh.points, rot);
        let size = hi - lo;
        let width = b - a;
        let mut center = offset;
        for axis in [0, 2] {
            let along = axis == if self.axis == Axis::X { 0 } else { 2 };
            let n = if along { self.count } else { 1 };
            let span = width[axis] - 2. * self.margin;
            let mut pitch = size[axis];
            // Support tilted slats whose projections overlap. A separating
            // plane normal to a local box axis still separates adjacent copies.
            if self.interleave && n > 1 {
                let [l, h] = mesh.bounds();
                let direction = (rot.inverse() * self.axis.unit()).abs();
                for i in 0..3 {
                    if direction[i] > 1e-6 {
                        pitch = pitch.min((h[i] - l[i]) / direction[i]);
                    }
                }
            }
            let need = size[axis] + pitch * (n - 1) as f32 + 2. * offset[axis].abs();
            if need > span + 1e-7 {
                return Err(format!(
                    "E428 {}: {} copies need {:.3} mm more along local {} including margins. Reduce count, angle or margin",
                    self.across,
                    n,
                    (need - span) * 1000.,
                    if axis == 0 { "X" } else { "Z" }
                ));
            }
            if n > 1 {
                center[axis] += (self.index as f32 / (n - 1) as f32 - 0.5)
                    * (span - size[axis] - 2. * offset[axis].abs());
            }
        }
        Ok((center - (hi + lo) * 0.5).with_y(self.gap + offset.y - lo.y))
    }
}
impl Span {
    pub(crate) fn resolve(&self, p: &Part, scene: &Scene) -> Result<Part> {
        require(
            p.on.is_none()
                && p.behind.is_none()
                && p.radial.is_none()
                && p.offset == Vec3::ZERO
                && p.rotate == Vec3::ZERO
                && self.gap >= 0.,
            "between owns placement and needs a nonnegative end gap",
        )?;
        let a = scene.anchor(&self.from)?.p + self.start_offset;
        let b = scene.anchor(&self.to)?.p + self.end_offset;
        let length = a.distance(b) - 2. * self.gap;
        require(
            length > 1e-7 && length.is_finite(),
            "between endpoints leave no usable span",
        )?;
        let mut part = p.clone();
        match &mut part.form {
            Form::Box { height, .. }
            | Form::Cylinder { height, .. }
            | Form::Ring { height, .. } => *height = length,
            _ => return Err("between supports box, cylinder and ring".into()),
        }
        let y = (b - a).normalize();
        part.offset = a + y * self.gap;
        let (u, v, w) = Quat::from_rotation_arc(Vec3::Y, y).to_euler(glam::EulerRot::XYZ);
        part.rotate = Vec3::new(u, v, w) * (180. / std::f32::consts::PI);
        part.between = None;
        Ok(part)
    }
}
impl Silhouette {
    pub(crate) fn segments(self, p: &Part, reference: Option<&Scene>) -> Option<(usize, f32)> {
        let r = match &p.form {
            Form::Cylinder {
                radius,
                sides: None,
                ..
            }
            | Form::Sweep { radius, .. }
            | Form::Pipe { radius, .. } => *radius,
            Form::Ring { outer, .. } => *outer,
            Form::Ellipsoid { radii } => radii.max_element(),
            Form::Revolve { profile, .. } => profile.iter().map(|v| v.x).fold(0., f32::max),
            Form::Loft { sections, .. } => sections.iter().map(|v| v[3]).fold(0., f32::max),
            _ => return None,
        };
        let mut r = r;
        let mut scale = self.1;
        if let Some(scene) = reference {
            let bounds = |item: &crate::Instance| {
                let [lo, hi] = item.bounds();
                if let Some(eye) = self.2 {
                    self.1 / eye.distance(eye.clamp(lo, hi)).max(1e-5)
                } else {
                    self.1
                }
            };
            if let Some(item) = scene.parts.get(&p.id) {
                scale = bounds(item);
                if p.band.is_some() {
                    let [lo, hi] = item.mesh.bounds();
                    r = (hi - lo).x.max((hi - lo).z) * 0.5;
                }
            } else if let Some(pattern) = &p.radial {
                scale = (0..pattern.count)
                    .filter_map(|i| scene.parts.get(&format!("{}[{i}]", p.id)))
                    .map(bounds)
                    .fold(0., f32::max);
            }
        }
        let px = r * scale;
        let steps = (std::f64::consts::PI / (1. - self.0 as f64 / px as f64).clamp(-1., 1.).acos())
            .ceil() as usize;
        Some((steps.clamp(12, 192).next_multiple_of(4), px))
    }
}
