//! Local rigid-body motion shared by the generated source and glTF exporter.
use crate::Result;
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Axis {
    X,
    Y,
    Z,
}
impl Axis {
    pub fn unit(self) -> Vec3 {
        match self {
            Self::X => Vec3::X,
            Self::Y => Vec3::Y,
            Self::Z => Vec3::Z,
        }
    }
}

#[derive(Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Reflect {
    pub source: String,
    pub axis: Axis,
    #[serde(default)]
    pub origin: Vec3,
    pub normal: Option<Vec3>,
    pub anchor: Option<String>,
}

fn axis<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Vec3, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Direction {
        Named(Axis),
        Vector(Vec3),
    }
    match Direction::deserialize(d)? {
        Direction::Named(a) => Ok(a.unit()),
        Direction::Vector(v) => v
            .try_normalize()
            .ok_or_else(|| serde::de::Error::custom("motion expects a finite nonzero axis")),
    }
}
fn duration() -> f32 {
    1.
}
fn samples() -> usize {
    33
}

#[derive(Deserialize, Serialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Hinge {
    #[serde(deserialize_with = "axis")]
    pub axis: Vec3,
    #[serde(default)]
    pub pivot: Vec3,
    pub from: f32,
    pub to: f32,
    #[serde(default = "duration")]
    pub duration: f32,
    #[serde(default = "samples")]
    pub samples: usize,
    pub clip: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub against: Option<Vec<String>>,
}
impl Hinge {
    pub(crate) fn validate(&self) -> Result<()> {
        if !self.axis.is_normalized()
            || !self.pivot.is_finite()
            || !(0.001..=86400.).contains(&self.duration)
            || !(2..=256).contains(&self.samples)
            || self
                .clip
                .as_deref()
                .is_some_and(|s| !crate::solve::valid_name(s))
            || self.against.as_ref().is_some_and(Vec::is_empty)
            || self.from == self.to
            || self.from.abs().max(self.to.abs()) > 3600.
            || (self.to - self.from).abs() >= 180. * (self.samples - 1) as f32
        {
            return Err("hinge needs finite pivot and axis, distinct angles within ±3600°, duration 0.001..86400 seconds, a valid clip name and 2..256 samples with <180° per step".into());
        }
        Ok(())
    }
    pub fn pose(&self, translation: Vec3, rotation: Quat, fraction: f32) -> (Vec3, Quat) {
        let angle = self.from + (self.to - self.from) * fraction;
        let q = (rotation * Quat::from_axis_angle(self.axis, angle.to_radians())).normalize();
        (translation + rotation * self.pivot - q * self.pivot, q)
    }
}

/// Rigid translation along a normalized, part-local direction.
#[derive(Deserialize, Serialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Slide {
    #[serde(deserialize_with = "axis")]
    pub axis: Vec3,
    pub distance: f32,
    #[serde(default = "duration")]
    pub duration: f32,
    pub clip: Option<String>,
    pub against: Option<Vec<String>>,
    #[serde(default)]
    pub clearance: f32,
}
impl Slide {
    pub fn validate(&self) -> Result<()> {
        if !self.axis.is_normalized()
            || !self.distance.is_finite()
            || self.distance == 0.
            || !(0.001..=86400.).contains(&self.duration)
            || !self.clearance.is_finite()
            || self.clearance < 0.
            || (self.clearance > 0. && self.against.is_none())
            || self.against.as_ref().is_some_and(Vec::is_empty)
            || self
                .clip
                .as_deref()
                .is_some_and(|s| !crate::solve::valid_name(s))
        {
            return Err("slide needs a direction, nonzero stroke, valid duration and clip, and targets for clearance".into());
        }
        Ok(())
    }
}
