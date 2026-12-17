//! Continuous functions are evaluated in part-local metres, independent of UV
//! charts and triangle order. Hold samples on welded points through export.
use crate::{Mesh, Result, Scene, field::Program, spec::Asset};
use glam::{Vec2, Vec3, Vec4};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
mod groom;
pub use groom::write_grooms;

#[derive(Clone, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum Channel {
    Constant(f32),
    Field(Program),
}
fn one() -> Channel {
    Channel::Constant(1.)
}
fn flow() -> [Channel; 3] {
    [
        Channel::Constant(0.),
        Channel::Constant(0.),
        Channel::Constant(0.),
    ]
}
fn radius() -> f32 {
    0.000035
}
fn lift() -> Channel {
    Channel::Constant(0.45)
}
fn jitter() -> f32 {
    0.2
}
fn taper() -> f32 {
    0.07
}

impl Channel {
    fn cost(&self) -> Result<usize> {
        match self {
            Self::Constant(v) if v.is_finite() => Ok(0),
            Self::Constant(_) => Err("expected finite scalar".into()),
            Self::Field(program) => {
                program.validate()?;
                Ok(program.cost())
            }
        }
    }
    fn at(&self, p: Vec3) -> Result<f32> {
        let v = match self {
            Self::Constant(v) => *v,
            Self::Field(f) => f.eval(p.x as f64, p.y as f64, p.z as f64) as f32,
        };
        if !v.is_finite() {
            return Err(format!("nonfinite appearance field at {p}"));
        }
        Ok(v)
    }
}

#[derive(Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Paint {
    #[serde(default = "one")]
    pub r: Channel,
    #[serde(default = "one")]
    pub g: Channel,
    #[serde(default = "one")]
    pub b: Channel,
    pub rough: Option<Channel>,
}

impl Paint {
    // Grayscale markings often reuse a large program in all three channels.
    // Compare once per material, outside the per-vertex sampling loop.
    fn gray(&self) -> bool {
        self.r == self.g && self.r == self.b
    }
    fn sample(&self, points: &[Vec3]) -> Result<Vec<Vec4>> {
        let gray = self.gray();
        points
            .par_iter()
            .map(|&pos| {
                let r = self.r.at(pos)?;
                let color = if gray {
                    Vec3::splat(r)
                } else {
                    Vec3::new(r, self.g.at(pos)?, self.b.at(pos)?)
                };
                let rough = self.rough.as_ref().map_or(Ok(0.), |f| f.at(pos))?;
                Ok(color.extend(rough).clamp(Vec4::ZERO, Vec4::ONE))
            })
            .collect()
    }
}

#[derive(Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Strands {
    pub count: Option<u32>,
    pub density: Option<f32>,
    pub length: Channel,
    #[serde(default = "one")]
    pub mask: Channel,
    pub avoid: Option<Channel>,
    #[serde(default = "flow")]
    pub flow: [Channel; 3],
    #[serde(default = "lift")]
    pub lift: Channel,
    #[serde(default = "radius")]
    pub radius: f32,
    #[serde(default)]
    pub seed: u32,
    #[serde(default)]
    pub curl: f32,
    #[serde(default)]
    pub clump: f32,
    #[serde(default = "jitter")]
    pub jitter: f32,
    #[serde(default = "taper")]
    pub taper: f32,
}

#[derive(Clone, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum Ground {
    Enabled(bool),
    Color(Vec3),
}

#[derive(Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Shot {
    pub position: Vec3,
    pub target: Vec3,
    pub up: Option<Vec3>,
    pub lens: Option<f32>,
    pub sensor: Option<f32>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub f_stop: Option<f32>,
    pub focus: Option<String>,
    pub blades: Option<u8>,
    pub exposure: Option<f32>,
    pub ambient: Option<f32>,
    pub ground: Option<Ground>,
    pub roughness: Option<f32>,
    pub backdrop: Option<bool>,
    pub floor_y: Option<f32>,
    #[serde(default)]
    pub lights: Vec<Light>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub materials: std::collections::BTreeMap<String, std::collections::BTreeMap<String, f32>>,
    #[serde(default)]
    pub volumes: Vec<Fog>,
}

#[derive(Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Fog {
    pub center: Vec3,
    pub size: Vec3,
    pub density: f32,
    pub color: Option<Vec3>,
    pub glow: Option<f32>,
    pub emission: Option<Vec3>,
    pub anisotropy: Option<f32>,
}

#[derive(Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Light {
    pub offset: Vec3,
    pub size: Vec2,
    pub power: f32,
    pub color: Option<Vec3>,
    pub roll: Option<f32>,
}

fn cost(m: &crate::spec::Material) -> Result<usize> {
    let mut work = 0;
    if let Some(p) = &m.paint {
        work += p.r.cost()?;
        if !p.gray() {
            work += p.g.cost()? + p.b.cost()?;
        }
        if let Some(c) = &p.rough {
            work += c.cost()?;
        }
    }
    if let Some(s) = &m.strands {
        for c in [&s.length, &s.mask, &s.lift]
            .into_iter()
            .chain(&s.flow)
            .chain(&s.avoid)
        {
            work += c.cost()?;
        }
        if !matches!((s.count, s.density), (Some(1..=4_000_000), None))
            && !matches!((s.count,s.density),(None,Some(d)) if d>0. && d.is_finite())
        {
            return Err(
                "strands needs either count (1..4000000) or positive density per square metre"
                    .into(),
            );
        }
        if !(s.radius > 0. && s.radius <= 1.)
            || !(-2.0..=2.).contains(&s.curl)
            || [s.clump, s.jitter, s.taper]
                .iter()
                .any(|v| !(0.0..=1.).contains(v))
        {
            return Err("strands needs radius (0,1] m, curl -2..2, clump/jitter/taper 0..1".into());
        }
    }
    Ok(work)
}

pub(crate) fn validate(asset: &Asset) -> Result<()> {
    for (name, m) in &asset.materials {
        cost(m).map_err(|e| format!("E002 material '{name}': {e}"))?;
    }
    for (name, s) in &asset.shots {
        for (material, layer) in &s.materials {
            if !asset.materials.contains_key(material) || layer.is_empty() {
                return Err(format!(
                    "shot '{name}' needs a known material and a nonempty finish on '{material}'"
                ));
            }
            for (field, &value) in layer {
                let allowed = match field.as_str() {
                    "coat"
                    | "coat_roughness"
                    | "sheen"
                    | "sheen_roughness"
                    | "subsurface"
                    | "anisotropy"
                    | "roughness_variation" => 0.0..=1.0,
                    "coat_ior" | "film_ior" => 1.0..=4.0,
                    "film_nm" => 0.0..=100000.0,
                    "grain" => 1e-6..=10.0,
                    "relief" => 0.0..=0.01,
                    _ => return Err(format!("shot '{name}' unknown finish field '{field}'")),
                };
                if !allowed.contains(&value) {
                    return Err(format!(
                        "shot '{name}' finish {material}.{field} out of range {allowed:?}"
                    ));
                }
            }
            if layer.contains_key("grain")
                && !["relief", "roughness_variation"]
                    .iter()
                    .any(|k| layer.get(*k).is_some_and(|x| *x > 0.))
            {
                return Err(format!(
                    "shot '{name}' finish '{material}' needs relief or roughness_variation with grain"
                ));
            }
        }
        if !(0.0..=1.).contains(&s.roughness.unwrap_or(0.65))
            || s.floor_y.is_some_and(|v| !v.is_finite())
            || matches!(s.ground,Some(Ground::Color(c)) if !c.is_finite() || c.min_element()<0. || c.max_element()>1.)
        {
            return Err(format!(
                "shot '{name}': ground needs linear RGB and roughness in 0..1 and a finite floor_y"
            ));
        }
        let dir = s.target - s.position;
        if !crate::solve::valid_name(name)
            || !dir.is_finite()
            || dir.cross(s.up.unwrap_or(Vec3::Y)).normalize_or_zero() == Vec3::ZERO
        {
            return Err(format!(
                "shot '{name}' needs a valid name, distinct position and target, and nonparallel up"
            ));
        }
        if !(1.0..=2000.).contains(&s.lens.unwrap_or(60.))
            || !(1.0..=100.).contains(&s.sensor.unwrap_or(36.))
            || !(0.1..=256.).contains(&s.f_stop.unwrap_or(8.))
            || !(-20.0..=20.).contains(&s.exposure.unwrap_or(0.))
            || !(0.0..=1000.).contains(&s.ambient.unwrap_or(1.))
            || !matches!(s.blades.unwrap_or(0), 0 | 3..=16)
            || (s.f_stop.is_none() && (s.focus.is_some() || s.blades.is_some()))
            || [s.width, s.height]
                .into_iter()
                .flatten()
                .any(|v| !(64..=16384).contains(&v))
        {
            return Err(format!(
                "shot '{name}': invalid optics or resolution (64..16384). focus and blades require f_stop"
            ));
        }
        if s.volumes.len() > 16
            || s.volumes.iter().any(|v| {
                !v.center.is_finite()
                    || !v.size.is_finite()
                    || v.size.min_element() <= 0.
                    || !(0.0..=1e6).contains(&v.density)
                    || !(0.0..=1e6).contains(&v.glow.unwrap_or(0.))
                    || !(-1.0..=1.).contains(&v.anisotropy.unwrap_or(0.))
                    || [v.color, v.emission]
                        .into_iter()
                        .flatten()
                        .any(|c| !c.is_finite() || c.min_element() < 0. || c.max_element() > 1.)
            })
        {
            return Err(format!(
                "shot '{name}' needs up to 16 fog boxes with positive size, density and glow in 0..1000000, anisotropy in -1..1 and linear RGB in 0..1"
            ));
        }
        if s.lights.len() > 64
            || s.lights.iter().any(|l| {
                let c = l.color.unwrap_or(Vec3::ONE);
                !l.offset.is_finite()
                    || l.offset == Vec3::ZERO
                    || l.offset.abs().max_element() > 1000.
                    || !l.size.is_finite()
                    || l.size.min_element() < 0.0001
                    || l.size.max_element() > 1000.
                    || !(0.0..=1e8).contains(&l.power)
                    || !(-360.0..=360.).contains(&l.roll.unwrap_or(0.))
                    || !c.is_finite()
                    || c.min_element() < 0.
                    || c.max_element() > 1.
            })
        {
            return Err(format!(
                "shot '{name}' needs up to 64 lights with a nonzero offset, positive size, nonnegative power and linear RGB in 0..1"
            ));
        }
    }
    Ok(())
}

#[derive(Default, Clone)]
pub(crate) struct Samples {
    pub paint: Vec<Vec4>,
    pub rough: bool,
    pub population: f64,
    guides: Vec<Guide>,
}
#[derive(Clone, Copy)]
struct Guide {
    flow: Vec3,
    length: f32,
    mask: f32,
    lift: f32,
}

impl Mesh {
    pub(crate) fn finish_at(&self, face: usize, w: Vec3, rough: f32) -> Vec4 {
        if self.fields.paint.is_empty() {
            return Vec3::ONE.extend(rough);
        }
        let [a, b, c] = self.triangles[face].map(|i| self.fields.paint[i]);
        let mut sample = a * w.x + b * w.y + c * w.z;
        if !self.fields.rough {
            sample.w = rough;
        }
        sample
    }
}

fn guide(s: &Strands, pos: Vec3) -> Result<Guide> {
    let [x, y, z] = &s.flow;
    let length = s.length.at(pos)?;
    let lift = s.lift.at(pos)?;
    if !(0.0..=100.).contains(&length) || !(0.0..=100.).contains(&lift) {
        return Err(format!(
            "strands length and lift must lie in 0..100 at {pos}"
        ));
    }
    Ok(Guide {
        flow: Vec3::new(x.at(pos)?, y.at(pos)?, z.at(pos)?),
        mask: s.mask.at(pos)?.clamp(0., 1.),
        length,
        lift,
    })
}

pub(crate) fn apply(scene: &mut Scene, asset: &Asset) -> Result<()> {
    for (name, s) in &asset.shots {
        if let Some(focus) = &s.focus
            && !scene
                .parts
                .keys()
                .any(|k| k == focus || k.starts_with(&format!("{focus}[")))
        {
            return Err(format!("shot '{name}': unknown focus '{focus}'"));
        }
    }
    let mut budget = 2_000_000_000usize;
    let mut strands = 0.;
    let mut cache = std::collections::HashMap::new();
    for (id, part) in &mut scene.parts {
        let m = &asset.materials[&part.material];
        if m.paint.is_none() && m.strands.is_none() {
            continue;
        }
        let key = (Arc::as_ptr(&part.mesh), part.material.clone());
        let population = match (&m.strands, cache.get(&key)) {
            (None, _) => 0.,
            (_, Some(mesh)) => {
                let mesh: &Arc<Mesh> = mesh;
                mesh.fields.population
            }
            (Some(s), None) => s.population(&part.mesh)?.1,
        };
        strands += population;
        if strands > 4_000_000.5 {
            return Err(format!(
                "'{id}': scene exceeds four million requested strands"
            ));
        }
        if let Some(mesh) = cache.get(&key) {
            part.mesh = Arc::clone(mesh);
            continue;
        }
        let mesh = Arc::make_mut(&mut part.mesh);
        budget = budget
            .checked_sub(cost(m)?.saturating_mul(mesh.points.len()))
            .ok_or("appearance exceeds two billion field operations")?;
        if let Some(p) = &m.paint {
            mesh.fields.paint = p
                .sample(&mesh.points)
                .map_err(|e| format!("{id}.paint: {e}"))?;
            mesh.fields.rough = p.rough.is_some();
        }
        if let Some(s) = &m.strands {
            mesh.fields.population = population;
            mesh.fields.guides = mesh
                .points
                .par_iter()
                .map(|&v| guide(s, v))
                .collect::<Result<_>>()
                .map_err(|e| format!("{id}.strands: {e}"))?;
        }
        cache.insert(key, part.mesh.clone());
    }
    Ok(())
}
