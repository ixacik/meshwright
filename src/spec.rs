//! Strict wire format for agent-authored scenes. All lengths are metres.
use glam::{Vec2, Vec3};
use serde::Deserialize;
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Asset {
    pub name: String,
    #[serde(default = "resolution")]
    pub segments: usize,
    pub materials: BTreeMap<String, Material>,
    #[serde(default)]
    pub shots: BTreeMap<String, crate::appearance::Shot>,
    #[serde(deserialize_with = "assembly_parts")]
    pub parts: Vec<Part>,
    #[serde(default)]
    pub checks: Vec<Check>,
    #[serde(default)]
    pub topology: Vec<Topology>,
    #[serde(default)]
    pub sectors: Vec<crate::world::Sector>,
    #[serde(default)]
    pub review: serde_json::Map<String, serde_json::Value>,
    pub triangle_budget: Option<usize>,
    pub silhouette: Option<crate::assembly::Silhouette>,
    pub visibility_lod: Option<usize>,
    pub lightmap: Option<usize>,
}
fn assembly_parts<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Vec<Part>, D::Error> {
    let mut parts = Vec::<Part>::deserialize(input)?;
    for part in &mut parts {
        part.lower_follow()
            .map_err(|e| serde::de::Error::custom(format!("{}: {e}", part.id)))?;
    }
    crate::assembly::expand(parts).map_err(serde::de::Error::custom)
}

#[derive(Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Topology {
    pub part: String,
    #[serde(default = "one_component")]
    pub components: usize,
    #[serde(default)]
    pub genus: usize,
}
fn one_component() -> usize {
    1
}

fn resolution() -> usize {
    48
}

#[derive(Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Check {
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub distance: f32,
    #[serde(default = "tolerance")]
    pub tolerance: f32,
}
fn tolerance() -> f32 {
    0.0001
}

#[derive(Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Brushing {
    pub spacing: f32,
    pub depth: f32,
    #[serde(default)]
    pub direction: f32,
    #[serde(default)]
    pub variation: f32,
}

#[derive(Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Material {
    pub brushing: Option<Brushing>,
    pub paint: Option<crate::appearance::Paint>,
    pub strands: Option<crate::appearance::Strands>,
    pub color: String,
    pub roughness: f32,
    #[serde(default)]
    pub metallic: f32,
    #[serde(default)]
    pub grain: f32,
    #[serde(default)]
    pub dust: f32,
    /// Dimensions in metres covered by one UV tile.
    pub size: Option<Vec2>,
    pub density: Option<f32>,
    pub padding: Option<usize>,
    #[serde(default)]
    pub masks: Vec<crate::masks::Mask>,
    pub albedo_map: Option<PathBuf>,
    pub normal_map: Option<PathBuf>,
    pub height_map: Option<PathBuf>,
    pub orm_map: Option<PathBuf>,
    pub roughness_map: Option<PathBuf>,
    pub metallic_map: Option<PathBuf>,
    pub ao_map: Option<PathBuf>,
    pub emissive_map: Option<PathBuf>,
    pub emissive: Option<String>,
    #[serde(default = "one")]
    pub normal_scale: f32,
    #[serde(default = "one")]
    pub ao_strength: f32,
    #[serde(default)]
    pub flip_green: bool,
    #[serde(default)]
    pub double_sided: bool,
    pub alpha_cutoff: Option<f32>,
    #[serde(default)]
    pub finish: Finish,
    #[serde(default)]
    pub wear: f32,
    #[serde(default)]
    pub seed: u32,
    #[serde(default = "texels")]
    pub resolution: usize,
    #[serde(default)]
    pub clearcoat: f32,
    #[serde(default)]
    pub clearcoat_roughness: f32,
    #[serde(default)]
    pub transmission: f32,
    #[serde(default = "default_ior")]
    pub ior: f32,
    #[serde(default)]
    pub thickness: f32,
    pub tint: Option<String>,
    pub attenuation_distance: Option<f32>,
    pub source: Option<String>,
    pub author: Option<String>,
    pub license: Option<String>,
    pub version: Option<String>,
    /// Physical repeat of the material in metres on metric UV charts.
    pub tile: Option<Vec2>,
    #[serde(default)]
    pub orientation: f32,
    #[serde(default)]
    pub anisotropy: f32,
    #[serde(default)]
    pub anisotropy_rotation: f32,
    pub sheen_color: Option<String>,
    #[serde(default = "one")]
    pub sheen_roughness: f32,
    pub clearcoat_normal_map: Option<PathBuf>,
    pub clearcoat_map: Option<PathBuf>,
    #[serde(default = "one")]
    pub clearcoat_normal_scale: f32,
    #[serde(default)]
    pub orange_peel: f32,
    /// Count, length, width and depth per metric tile.
    pub scratches: Option<(usize, f32, f32, f32)>,
    pub scratch_angle: Option<f32>,
    pub scratch_spread: Option<f32>,
    pub scratch_roughness: Option<f32>,
    #[serde(default)]
    pub variation: f32,
    #[serde(default)]
    pub coat_variation: f32,
    #[serde(default)]
    pub oxidation: f32,
    #[serde(default)]
    pub edge_wear: f32,
    #[serde(default)]
    pub cavity_dirt: f32,
    pub wear_width: Option<f32>,
    pub exposed_color: Option<String>,
    pub exposed_roughness: Option<f32>,
    pub exposed_metallic: Option<f32>,
    #[serde(default)]
    pub macro_noise: f32,
    pub macro_scale: Option<f32>,
    #[serde(default)]
    pub instance_hue: f32,
    #[serde(default)]
    pub instance_value: f32,
    #[serde(default)]
    pub instance_phase: f32,
    #[serde(default)]
    pub oxidation_exposure: bool,
    pub oxidation_tint: Option<String>,
    pub runoff_direction: Option<Vec3>,
    #[serde(default)]
    pub stochastic_tile: bool,
    #[serde(default)]
    pub exposure: f32,
    #[serde(default)]
    pub runoff: f32,
    pub runoff_from: Option<String>,
    pub runoff_tint: Option<String>,
    pub runoff_length: Option<f32>,
}
fn default_ior() -> f32 {
    1.5
}
fn one() -> f32 {
    1.
}
fn texels() -> usize {
    512
}

#[derive(Default, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Finish {
    #[default]
    Plain,
    Cast,
    Brushed,
    Paint,
    CarbonFiber,
    MetallicFlake,
    Fabric,
    Suede,
    Molded,
    Tread,
    FlutedLens,
    Wood,
    Walnut,
    Oak,
    Maple,
    Leather,
}

impl Finish {
    pub(crate) fn organic(self) -> bool {
        matches!(
            self,
            Self::Wood | Self::Walnut | Self::Maple | Self::Oak | Self::Leather
        )
    }
}

impl Material {
    pub fn attenuation_color(&self) -> Vec3 {
        self.tint.as_deref().map(hex_linear).unwrap_or(Vec3::ONE)
    }

    pub(crate) fn rain_effects(&self) -> bool {
        self.runoff > 0. || self.exposure > 0. || (self.oxidation_exposure && self.oxidation > 0.)
    }
    pub(crate) fn spatial(&self) -> bool {
        self.macro_noise > 0.
            || self.rain_effects()
            || self.stochastic_tile
            || (self.instance_phase > 0. && self.weather_edges())
    }
    pub(crate) fn weather_edges(&self) -> bool {
        self.edge_wear > 0. || self.cavity_dirt > 0.
    }
    pub(crate) fn weathered(&self) -> bool {
        self.weather_edges() || self.spatial()
    }
    pub(crate) fn validate_optics(&self) -> crate::Result<()> {
        if let Some(b) = &self.brushing {
            if !(1e-6..=0.01).contains(&b.spacing)
                || !(0.0..=b.spacing * 0.25).contains(&b.depth)
                || !b.direction.is_finite()
                || !(0.0..=1.0).contains(&b.variation)
            {
                return Err("brushing needs 1..10000 um spacing, 0..spacing/4 peak-to-valley depth, a finite direction and 0..1 variation".into());
            }
            if self.finish != Finish::Plain
                || self.tile.is_some()
                || self.orientation != 0.
                || self.grain != 0.
                || self.wear != 0.
                || self.scratches.is_some()
                || !self.masks.is_empty()
                || self.size.is_some()
            {
                return Err("brushing defines its own finish, grain, metric tile and orientation. Place masks, scratches and wear on separate layers".into());
            }
        }
        for (name, factor) in [
            ("macro_noise", self.macro_noise),
            ("instance_phase", self.instance_phase),
            ("instance_hue", self.instance_hue),
            ("instance_value", self.instance_value),
            ("exposure", self.exposure),
            ("runoff", self.runoff),
            ("edge_wear", self.edge_wear),
            ("cavity_dirt", self.cavity_dirt),
            ("variation", self.variation),
            ("oxidation", self.oxidation),
            ("coat_variation", self.coat_variation),
            (
                "scratch_roughness",
                self.scratch_roughness.unwrap_or_default(),
            ),
            (
                "exposed_roughness",
                self.exposed_roughness.unwrap_or_default(),
            ),
            (
                "exposed_metallic",
                self.exposed_metallic.unwrap_or_default(),
            ),
        ] {
            if !(0.0..=1.0).contains(&factor) {
                return Err(format!("{name} must be within 0..1"));
            }
        }
        if (self.coat_variation > 0. || self.clearcoat_map.is_some()) && self.clearcoat == 0. {
            return Err("coat_variation and clearcoat_map require clearcoat > 0".into());
        }
        if self.wear_width.is_some_and(|x| !(1e-6..=1e5).contains(&x)) {
            return Err("wear_width must be within 1e-6..1e5 metres".into());
        }
        for (name, value) in [
            ("macro_scale", self.macro_scale),
            ("runoff_length", self.runoff_length),
        ] {
            if value.is_some_and(|x| !(1e-6..=1e5).contains(&x)) {
                return Err(format!("{name} must be within 1e-6..1e5 metres"));
            }
        }
        if self
            .runoff_direction
            .is_some_and(|v| v.try_normalize().is_none())
        {
            return Err("runoff_direction requires a finite nonzero vector".into());
        }
        for (name, tint) in [
            ("runoff_tint", &self.runoff_tint),
            ("oxidation_tint", &self.oxidation_tint),
            ("exposed_color", &self.exposed_color),
        ] {
            if tint.as_deref().is_some_and(|s| {
                s.len() != 7
                    || !s.starts_with('#')
                    || !s[1..].bytes().all(|c| c.is_ascii_hexdigit())
            }) {
                return Err(format!("{name} must be #RRGGBB"));
            }
        }
        if (self.stochastic_tile || self.instance_phase > 0.) && !self.masks.is_empty() {
            return Err("stochastic_tile or instance_phase would scramble mask graphics. Apply graphics to a separate material".into());
        }
        if self.scratches.is_none()
            && (self.scratch_angle.is_some()
                || self.scratch_spread.is_some()
                || self.scratch_roughness.is_some())
        {
            return Err("scratch options require scratches".into());
        }
        if self.scratch_angle.is_some_and(|x| !x.is_finite())
            || self
                .scratch_spread
                .is_some_and(|x| !(0.0..=180.).contains(&x))
        {
            return Err(
                "scratch_angle must be finite and scratch_spread within 0..180 degrees".into(),
            );
        }
        if ![self.clearcoat, self.clearcoat_roughness, self.transmission]
            .into_iter()
            .all(|v| (0.0..=1.0).contains(&v))
        {
            return Err(
                "clearcoat, clearcoat_roughness and transmission must be within 0..1".into(),
            );
        }
        if ![self.anisotropy, self.sheen_roughness, self.orange_peel]
            .into_iter()
            .all(|v| (0.0..=1.0).contains(&v))
        {
            return Err("anisotropy, sheen_roughness and orange_peel must be within 0..1".into());
        }
        if !(0.0..=32.).contains(&self.clearcoat_normal_scale) {
            return Err("clearcoat_normal_scale must be within 0..32".into());
        }
        if self.clearcoat_normal_map.is_some() && self.orange_peel > 0. {
            return Err("choose clearcoat_normal_map or orange_peel".into());
        }
        if self.clearcoat == 0. && (self.clearcoat_normal_map.is_some() || self.orange_peel > 0.) {
            return Err("coat normals require clearcoat > 0".into());
        }
        if self
            .tile
            .is_some_and(|s| !s.is_finite() || s.min_element() < 1e-6 || s.max_element() > 1e5)
            || !self.orientation.is_finite()
            || !self.anisotropy_rotation.is_finite()
        {
            return Err("tile lengths must be within 1e-6..1e5 metres and angles finite".into());
        }
        if [&self.source, &self.author, &self.license, &self.version]
            .into_iter()
            .flatten()
            .any(|s| s.trim().is_empty())
        {
            return Err("material provenance fields cannot be blank".into());
        }
        if let Some((count, length, width, depth)) = self.scratches {
            let tile = self.tile.ok_or("scratches require a physical tile")?;
            if !(1..=4096).contains(&count)
                || !(depth >= 1e-10
                    && depth <= width * 0.5
                    && width <= length
                    && length <= tile.min_element() * 0.5)
            {
                return Err("scratches require [count, length, width, depth] with count 1..4096, depth > 0, depth ≤ width/2, width ≤ length ≤ half the shortest tile side".into());
            }
        }
        if !self.ior.is_finite() || self.ior < 1. {
            return Err("ior must be finite and at least 1".into());
        }
        if !self.thickness.is_finite()
            || self.thickness < 0.
            || self
                .attenuation_distance
                .is_some_and(|v| !v.is_finite() || v <= 0.)
        {
            return Err("use nonnegative thickness and positive attenuation_distance".into());
        }
        if self.transmission == 0. && self.thickness > 0. {
            return Err("volume thickness requires transmission > 0".into());
        }
        if self.thickness == 0. && (self.tint.is_some() || self.attenuation_distance.is_some()) {
            return Err("tint and attenuation_distance require positive thickness. For a thin sheet set color instead".into());
        }
        if self.transmission > 0. && self.metallic > 0. {
            return Err("transmission requires a dielectric (metallic=0)".into());
        }
        Ok(())
    }

    pub fn maps(&mut self) -> [&mut Option<PathBuf>; 10] {
        [
            &mut self.albedo_map,
            &mut self.normal_map,
            &mut self.height_map,
            &mut self.orm_map,
            &mut self.roughness_map,
            &mut self.metallic_map,
            &mut self.ao_map,
            &mut self.emissive_map,
            &mut self.clearcoat_normal_map,
            &mut self.clearcoat_map,
        ]
    }
    pub fn emission(&self) -> Vec3 {
        self.emissive
            .as_deref()
            .map(hex_linear)
            .unwrap_or(if self.emissive_map.is_some() {
                Vec3::ONE
            } else {
                Vec3::ZERO
            })
    }
    pub fn rgb(&self) -> Vec3 {
        hex_linear(&self.color)
    }
}
pub fn hex_linear(color: &str) -> Vec3 {
    let hex = u32::from_str_radix(&color[1..], 16).unwrap();
    let srgb = Vec3::new(
        (hex >> 16) as f32,
        ((hex >> 8) & 255) as f32,
        (hex & 255) as f32,
    ) / 255.;
    Vec3::from_array(srgb.to_array().map(crate::texture::linear))
}

#[derive(Deserialize, Default, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Mapping {
    #[default]
    Surface,
    Wrap,
    Atlas,
    Box,
    Fit,
    Top,
}
#[derive(Deserialize, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Uv {
    pub mapping: Mapping,
    pub scale: Vec2,
    pub offset: Vec2,
    pub rotate: f32,
}
impl Default for Uv {
    fn default() -> Self {
        Self {
            mapping: Mapping::Surface,
            scale: Vec2::ONE,
            offset: Vec2::ZERO,
            rotate: 0.,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, serde::Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Quality {
    #[default]
    Finished,
    Blockout,
    Hidden,
    Bake,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shading {
    #[default]
    Auto,
    Machined,
    Weighted,
    Flat,
}

#[derive(Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Rigid {
    pub tolerance: Option<f32>,
    pub landmarks: Option<Vec<Vec3>>,
}

#[derive(Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub rigid: Option<Rigid>,
    #[serde(default)]
    pub quality: Quality,
    #[serde(default)]
    pub shading: Shading,
    pub seat: Option<crate::seating::Seat>,
    pub nest: Option<crate::seating::Nest>,
    pub fit_in: Option<crate::warnings::Fit>,
    pub id: String,
    pub material: String,
    pub lod_material: Option<LodMaterial>,
    pub form: Form,
    pub sampling: Option<[f32; 2]>,
    #[serde(default)]
    pub modifiers: Vec<crate::modifiers::Modifier>,
    pub on: Option<String>,
    pub follow: Option<crate::modifiers::Follow>,
    #[serde(default)]
    pub offset: Vec3,
    #[serde(default)]
    pub rotate: Vec3,
    pub radial: Option<Radial>,
    #[serde(default)]
    pub detail: bool,
    #[serde(default)]
    pub uv: Uv,
    pub source: Option<String>,
    #[serde(default)]
    pub regions: Vec<crate::regions::Region>,
    #[serde(default)]
    pub pockets: Vec<crate::plate::Pocket>,
    pub edge_fillet: Option<crate::plate::EdgeFillet>,
    #[serde(default)]
    pub returns: Vec<crate::regions::EdgeReturn>,
    pub split: Option<Split>,
    pub behind: Option<Mount>,
    pub spin: Option<f32>,
    pub slide: Option<crate::articulation::Slide>,
    pub distribute: Option<crate::assembly::Distribution>,
    pub between: Option<crate::assembly::Span>,
    pub band: Option<crate::assembly::Band>,
    pub reach: Option<crate::assembly::Reach>,
    pub joint: Option<crate::assembly::Joint>,
    pub access: Option<crate::assembly::Access>,
    pub hinge: Option<crate::articulation::Hinge>,
    pub collision: Option<Collision>,
}

#[derive(Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct LodMaterial {
    pub material: String,
    #[serde(default = "first_lod")]
    pub from_lod: u8,
}

fn first_lod() -> u8 {
    1
}

#[derive(Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Radial {
    pub count: usize,
    pub radius: f32,
    #[serde(default)]
    pub phase: f32,
}

#[derive(Deserialize, Clone, PartialEq)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Form {
    Reflect(crate::articulation::Reflect),
    Plate(crate::plate::Plate),
    PrintOn(crate::printing::Print),
    ProfileLoft(crate::profiles::ProfileLoft),
    ProfileSweep(crate::profiles::ProfileSweep),
    Blend(crate::blend::Blend),
    Bridge(crate::bridge::Bridge),
    Sdf(crate::blend::Sdf),
    Implicit(Box<crate::field::Implicit>),
    Envelope(crate::blend::Envelope),
    Indexed(crate::indexed::Indexed),
    Patch(Box<crate::patch::Patch>),
    Panel {
        #[serde(default)]
        openings: Vec<crate::openings::Opening>,
        tolerance: Option<f32>,
        lod_error: Option<[f32; 3]>,
        edge_radius: Option<f32>,
        edge_steps: Option<usize>,
        screen: Option<crate::patch::Screen>,
        max_angle: Option<f32>,
        #[serde(deserialize_with = "crate::patch::fair::rows")]
        rows: Vec<Vec<Vec3>>,
        back: Vec3,
    },
    Box {
        width: f32,
        height: f32,
        depth: f32,
        #[serde(default)]
        bevel: f32,
    },
    Ellipsoid {
        radii: Vec3,
    },
    Cylinder {
        radius: f32,
        height: f32,
        #[serde(default)]
        bevel: f32,
        sides: Option<usize>,
    },
    Ring {
        inner: f32,
        outer: f32,
        height: f32,
        #[serde(default)]
        bevel: f32,
    },
    Revolve {
        profile: Vec<Vec2>,
        #[serde(default)]
        smooth: bool,
    },
    Loft {
        sections: Vec<[f32; 4]>,
        #[serde(default)]
        smooth: bool,
    },
    Extrude {
        polygon: Vec<Vec2>,
        height: f32,
        #[serde(default)]
        plane: crate::plate::Plane,
        #[serde(default)]
        reverse: bool,
    },
    Sweep {
        path: Vec<Vec3>,
        radius: f32,
        #[serde(default)]
        bend: f32,
    },
    Pipe {
        from: String,
        to: String,
        radius: f32,
        bend: f32,
        lead: Option<f32>,
    },
}

#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Collision {
    Box,
    Cylinder,
    Sphere,
}

#[derive(Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Split {
    pub width: Option<f32>,
    pub gap: [f32; 2],
    pub name: String,
    pub material: Option<String>,
}

#[derive(Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Mount {
    #[serde(default)]
    pub bake: bool,
    pub samples: Option<usize>,
    pub ao_radius: Option<f32>,
    pub aim: Option<Vec3>,
    pub cover: String,
    pub at: Vec2,
    pub clearance: f32,
}
