//! Prepare a single set of images and factors for both glTF and CPU shading.
mod finish;
pub(crate) fn brush_frequency(m: &crate::spec::Material) -> Option<f32> {
    finish::brush(m).map(|_| finish::cycles(m))
}
pub use finish::finish_report;
mod layers;
pub(crate) mod spatial;
pub(crate) mod weather;
use crate::{
    Result,
    spec::{Finish, Material},
};
use glam::{Vec2, Vec3, Vec4};
use rayon::prelude::*;
use std::{fs::File, io::BufReader, path::Path, sync::OnceLock};

pub fn linear(x: f32) -> f32 {
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}
pub fn srgb(x: f32) -> f32 {
    if x <= 0.0031308 {
        x * 12.92
    } else {
        1.055 * x.powf(1. / 2.4) - 0.055
    }
}
pub(crate) fn byte(x: f32) -> u8 {
    (x * 255.).round() as u8
}
pub struct Image {
    pub width: usize,
    pub height: usize,
    pixels: Vec<[u8; 4]>,
    encoded: OnceLock<Vec<u8>>,
}
impl Image {
    pub(crate) fn rgba(&self) -> &[u8] {
        self.pixels.as_flattened()
    }
    pub(crate) fn new(width: usize, height: usize, pixels: Vec<[u8; 4]>) -> Self {
        Self {
            width,
            height,
            pixels,
            encoded: OnceLock::new(),
        }
    }
    pub(crate) fn read(path: &Path) -> Result<Self> {
        File::open(path)
            .map_err(|e| e.to_string())
            .and_then(|f| Self::decode_png(BufReader::new(f)))
            .map_err(|e| format!("{}: {e}", path.display()))
    }
    pub(crate) fn decode_png(input: impl std::io::Read) -> Result<Self> {
        let mut decoder = png::Decoder::new(input);
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        decoder.set_limits(png::Limits {
            bytes: 256 * 1024 * 1024,
        });
        let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
        let (w, h) = reader.info().size();
        if w > 8192 || h > 8192 || w * h > 4096 * 4096 {
            return Err("PNG exceeds 16 megapixels or 8192 per side".into());
        }
        let mut data = vec![0; reader.output_buffer_size()];
        let frame = reader.next_frame(&mut data).map_err(|e| e.to_string())?;
        let pixels = data[..frame.buffer_size()]
            .chunks_exact(frame.color_type.samples())
            .map(|p| match *p {
                [g] => [g, g, g, 255],
                [g, a] => [g, g, g, a],
                [r, g, b] => [r, g, b, 255],
                [r, g, b, a] => [r, g, b, a],
                _ => unreachable!(),
            })
            .collect();
        Ok(Self::new(w as usize, h as usize, pixels))
    }
    pub(crate) fn is_encoded(&self) -> bool {
        self.encoded.get().is_some()
    }
    pub fn png(&self) -> Result<&[u8]> {
        if let Some(data) = self.encoded.get() {
            return Ok(data);
        }
        let mut bytes = vec![];
        {
            let mut enc = png::Encoder::new(&mut bytes, self.width as u32, self.height as u32);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header()
                .map_err(|e| e.to_string())?
                .write_image_data(self.pixels.as_flattened())
                .map_err(|e| e.to_string())?;
        }
        Ok(self.encoded.get_or_init(|| bytes))
    }
    pub(crate) fn sample(&self, uv: Vec2, color: bool) -> Vec4 {
        let p = uv.fract_gl() * Vec2::new(self.width as f32, self.height as f32) - 0.5;
        let base = p.floor().as_ivec2();
        let f = p.fract_gl();
        let at = |dx: i32, dy: i32| {
            let x = (base.x + dx).rem_euclid(self.width as i32) as usize;
            let y = (base.y + dy).rem_euclid(self.height as i32) as usize;
            let pixel = self.pixels[y * self.width + x];
            if color {
                static LUT: OnceLock<[f32; 256]> = OnceLock::new();
                let lut = LUT.get_or_init(|| std::array::from_fn(|i| linear(i as f32 / 255.)));
                let [r, g, b, a] = pixel;
                Vec4::new(
                    lut[r as usize],
                    lut[g as usize],
                    lut[b as usize],
                    a as f32 / 255.,
                )
            } else {
                Vec4::from_array(pixel.map(|v| v as f32 / 255.))
            }
        };
        at(0, 0)
            .lerp(at(1, 0), f.x)
            .lerp(at(0, 1).lerp(at(1, 1), f.x), f.y)
    }
    fn normal(w: usize, h: usize, height: &[f32]) -> Self {
        // Central differences wrap at the tile boundaries. Positive green is +V.
        let pixels = (0..h * w)
            .into_par_iter()
            .map(|i| {
                let x = i % w;
                let y = i / w;
                let dx = height[y * w + (x + w - 1) % w] - height[y * w + (x + 1) % w];
                let dy = height[((y + h - 1) % h) * w + x] - height[((y + 1) % h) * w + x];
                let n = Vec3::new(dx, dy, 2.).normalize() * 0.5 + 0.5;
                n.extend(1.).to_array().map(byte)
            })
            .collect();
        Self::new(w, h, pixels)
    }
}

pub struct Textures {
    pub(crate) ink: Option<std::sync::Arc<crate::masks::Ink>>,
    pub(crate) weathered: bool,
    pub(crate) margin: Vec2,
    pub(crate) tile: Option<Vec2>,
    pub(crate) orientation: f32,
    pub coat_normal: Option<Image>,
    /// Clearcoat strength multiplier and absolute roughness in R and G.
    pub coat: Option<Image>,
    pub(crate) dust: f32,
    pub color: Vec3,
    pub rough: f32,
    pub metal: f32,
    pub emission: Vec3,
    pub albedo: Option<Image>,
    pub normal: Option<Image>,
    pub orm: Option<Image>,
    pub occlusion: bool,
    pub emissive: Option<Image>,
}
impl Textures {
    /// Map the authored unit square onto the unpadded part of every map.
    /// Independent, positive U/V scales preserve the tangent frame.
    pub(crate) fn map_mesh(
        &self,
        mesh: &mut crate::Mesh,
        uv: &crate::spec::Uv,
        lightmap: Option<usize>,
    ) -> Result<()> {
        let charts = self
            .weathered
            .then(|| (mesh.charts.clone(), mesh.wrapped.clone()));
        mesh.map(uv, lightmap, self.tile, self.orientation)?;
        if let Some((labels, wrapped)) = charts {
            mesh.charts = labels;
            mesh.wrapped = wrapped;
        }
        if self.margin != Vec2::ZERO {
            for uv in mesh.uv.iter_mut().flatten() {
                *uv = self.margin + *uv * (1. - 2. * self.margin);
            }
        }
        Ok(())
    }

    pub fn prepare(m: &Material) -> Result<Self> {
        let load = |path: &Option<std::path::PathBuf>| path.as_deref().map(Image::read).transpose();
        let mut out = Self {
            ink: None,
            weathered: m.weathered(),
            margin: Vec2::ZERO,
            tile: finish::tile(m),
            orientation: m.brushing.as_ref().map_or(m.orientation, |b| -b.direction),
            coat: load(&m.clearcoat_map)?,
            coat_normal: load(&m.clearcoat_normal_map)?,
            dust: m.dust,
            color: m.rgb(),
            rough: m.roughness,
            metal: m.metallic,
            emission: m.emission(),
            albedo: None,
            normal: None,
            orm: None,
            occlusion: false,
            emissive: load(&m.emissive_map)?,
        };
        let channels = [&m.ao_map, &m.roughness_map, &m.metallic_map];
        let separate = channels.iter().any(|v| v.is_some());
        if m.flip_green && m.normal_map.is_none() {
            return Err("flip_green requires normal_map".into());
        }
        if m.normal_map.is_some() && m.height_map.is_some() {
            return Err("choose normal_map or height_map".into());
        }
        if separate && m.orm_map.is_some() {
            return Err("use orm_map or separate AO, roughness and metallic maps".into());
        }
        if m.finish != Finish::Plain || m.grain > 0. || m.wear > 0. || m.brushing.is_some() {
            if separate
                || m.orm_map.is_some()
                || m.albedo_map.is_some()
                || m.normal_map.is_some()
                || m.height_map.is_some()
            {
                return Err("procedural finish, grain and wear generate a complete texture set. Remove them to use PNG maps".into());
            }
            if let Some(b) = finish::brush(m) {
                finish::bake(&mut out, m, &b);
            } else {
                out.generate(m);
            }
        } else {
            out.albedo = load(&m.albedo_map)?;
            out.normal = load(&m.normal_map)?;
            if let Some(height) = load(&m.height_map)? {
                out.normal = Some(Image::normal(
                    height.width,
                    height.height,
                    &height
                        .pixels
                        .iter()
                        .map(|p| p[0] as f32 / 255.)
                        .collect::<Vec<_>>(),
                ));
            }
            if m.flip_green {
                let normal = out
                    .normal
                    .as_mut()
                    .ok_or("flip_green requires a normal map")?;
                for px in &mut normal.pixels {
                    px[1] = 255 - px[1]
                }
            }
            out.orm = load(&m.orm_map)?;
            out.occlusion = m.ao_map.is_some() || m.orm_map.is_some();
            for (channel, path) in channels.into_iter().enumerate() {
                if let Some(img) = load(path)? {
                    let (w, h) = (img.width, img.height);
                    let packed = out
                        .orm
                        .get_or_insert_with(|| Image::new(w, h, vec![[255; 4]; w * h]));
                    if (packed.width, packed.height) != (w, h) {
                        return Err(
                            "separate AO, roughness and metallic maps must have equal dimensions"
                                .into(),
                        );
                    }
                    for (dst, src) in packed.pixels.iter_mut().zip(img.pixels) {
                        dst[channel] = src[0]
                    }
                }
            }
        }
        if m.orange_peel > 0. {
            let size = m.resolution;
            let height = (0..size * size)
                .into_par_iter()
                .map(|i| {
                    let p = Vec2::new((i % size) as f32, (i / size) as f32) / size as f32;
                    let noise = |n| periodic(p, n, n, m.seed ^ 0x87912);
                    (noise(28) + 0.25 * noise(61)) * m.orange_peel * size as f32 * 0.0025
                })
                .collect::<Vec<_>>();
            out.coat_normal = Some(Image::normal(size, size, &height));
        }
        let mut grooves = None;
        if let (Some(spec), Some(tile)) = (m.scratches, m.tile) {
            let target = if m.clearcoat > 0. {
                &mut out.coat_normal
            } else {
                &mut out.normal
            };
            let n = m.resolution;
            let map =
                target.get_or_insert_with(|| Image::new(n, n, vec![[128, 128, 255, 255]; n * n]));
            grooves = scratches(map, tile, m, spec)?;
        }
        layers::apply(&mut out, m, grooves);
        crate::masks::bake(m, &mut out)?;
        Ok(out)
    }
    pub fn base(&self, uv: Vec2) -> Vec4 {
        self.albedo
            .as_ref()
            .map_or(Vec4::ONE, |i| i.sample(uv, true))
            * self.color.extend(1.)
    }
    pub fn data(&self, uv: Vec2) -> Vec3 {
        self.orm
            .as_ref()
            .map_or(Vec3::ONE, |i| i.sample(uv, false).truncate())
            * Vec3::new(1., self.rough, self.metal)
    }
    pub(crate) fn coat_at(&self, uv: Vec2, m: &Material) -> Vec2 {
        self.coat
            .as_ref()
            .map_or(Vec2::new(m.clearcoat, m.clearcoat_roughness), |map| {
                let rg = map.sample(uv, false);
                Vec2::new(m.clearcoat * rg.x, rg.y)
            })
    }
    pub fn glow(&self, uv: Vec2) -> Vec3 {
        self.emissive
            .as_ref()
            .map_or(Vec3::ONE, |i| i.sample(uv, true).truncate())
            * self.emission
    }
    pub fn perturb(&self, uv: Vec2, n: Vec3, tangent: Vec4, scale: f32) -> Vec3 {
        Self::perturb_map(&self.normal, uv, n, tangent, scale)
    }
    pub fn perturb_map(map: &Option<Image>, uv: Vec2, n: Vec3, tangent: Vec4, scale: f32) -> Vec3 {
        let Some(map) = map else { return n };
        let d = map.sample(uv, false).truncate() * 2. - 1.;
        let t = tangent.truncate();
        let t = (t - n * n.dot(t)).normalize_or_zero();
        (n * d.z + scale * (t * d.x + n.cross(t) * tangent.w.signum() * d.y))
            .try_normalize()
            .unwrap_or(n)
    }
    fn generate(&mut self, m: &Material) {
        let size = m.resolution;
        let mut albedo = vec![[255; 4]; size * size];
        let mut orm = albedo.clone();
        let mut height = vec![0.; size * size];
        let base = self.color;
        let smooth = m.tile.is_none() && self.tile.is_some();
        albedo
            .par_iter_mut()
            .zip(&mut orm)
            .zip(&mut height)
            .enumerate()
            .for_each(|(i, ((c, o), h))| {
                let p = Vec2::new((i % size) as f32, (i / size) as f32) / size as f32;
                let noise = |x, y| periodic(p, x, y, m.seed);
                let grit = noise(256, 256) * 0.6 + noise(107, 107) * 0.4;
                let mut surface = match m.finish {
                    Finish::Wood | Finish::Walnut | Finish::Oak | Finish::Maple => wood(m, p),
                    Finish::Leather => {
                        let shift = Vec2::new(noise(13, 12), noise(10, 14)) * 0.015;
                        let ridge = cellular((p + shift) * 52., m.seed).sqrt();
                        let mut sample = FinishSample::grain(m, 0.54 * grit + 0.46 * ridge, 0.32);
                        sample.height += ridge * size as f32 * 0.00069;
                        sample.tint *= 0.66 + ridge * 0.44;
                        sample.rough += 0.16 * (0.6 - ridge);
                        sample
                    }
                    Finish::CarbonFiber => twill(m, p),
                    Finish::Fabric => fabric(m, p),
                    Finish::Suede => {
                        let nap = noise(10, 8);
                        let fiber = noise(228, 47);
                        FinishSample::grain(m, 0.49 * grit + 0.24 * nap + 0.27 * fiber, 0.65)
                    }
                    Finish::Molded => {
                        let grain = cellular(p * 52., m.seed);
                        FinishSample::grain(m, 0.6 * grain + 0.4 * grit, 0.59)
                    }
                    Finish::Tread => tread(m, p, grit),
                    Finish::FlutedLens => {
                        let flute = (p.x * 8.).fract() - 0.5;
                        let mut lens = FinishSample::grain(m, grit, 0.);
                        lens.height = (0.25 - flute * flute) * m.resolution as f32 * 0.021;
                        lens
                    }
                    Finish::MetallicFlake => flake(m, p),
                    Finish::Brushed => {
                        FinishSample::grain(m, 0.75 * noise(4, 384) + 0.25 * noise(19, 166), 0.32)
                    }
                    Finish::Cast => {
                        FinishSample::grain(m, 0.65 * grit + 0.35 * noise(48, 48), 0.84)
                    }
                    Finish::Paint => FinishSample::grain(m, noise(125, 125), 0.14),
                    Finish::Plain => FinishSample::grain(m, grit, 0.),
                };
                if smooth && matches!(m.finish, Finish::Paint | Finish::Plain) {
                    // Powder coat and fine grain perturb a polish, not the silhouette.
                    surface.height *= 0.25;
                    surface.rough = m.roughness + 0.5 * (surface.rough - m.roughness);
                }
                let (clusters, chip, oxide) = if m.wear > 0. {
                    let clusters = noise(7, 7) * 0.44
                        + noise(19, 19) * 0.27
                        + noise(52, 52) * 0.18
                        + grit * 0.11;
                    let scratch = (noise(4, 260) - 0.82).max(0.) * noise(12, 9);
                    let chip = ((clusters + scratch - 1. + m.wear * 0.52) * 38.).clamp(0., 1.);
                    let oxide = ((noise(11, 11) - 0.48) * 6.).clamp(0., 1.);
                    (clusters, chip, oxide)
                } else {
                    (0., 0., 0.)
                };
                let tint = (base * surface.tint + surface.silver) * (1. - m.wear * clusters * 0.32);
                // Abrasion exposes lighter fibres on wood and leather, never
                // the bare metal that the original paint recipe uncovers.
                let (bare, worn_rough, worn_metal) = if m.finish.organic() {
                    (tint * 1.6 + Vec3::new(0.09, 0.046, 0.022), 0.73, 0.)
                } else {
                    (
                        Vec3::new(0.39, 0.41, 0.43).lerp(Vec3::new(0.24, 0.061, 0.015), oxide),
                        0.38 + 0.44 * oxide,
                        0.96 - 0.91 * oxide,
                    )
                };
                let [r, g, b] = tint
                    .lerp(bare * (0.55 + grit * 0.45), chip)
                    .to_array()
                    .map(|v| byte(srgb(v)));
                *c = [r, g, b, 255];
                let rough = surface.rough + m.wear * clusters * 0.12;
                let ao = surface.ao - 0.24 * chip * oxide;
                *o = [
                    byte(ao),
                    byte(rough + (worn_rough - rough) * chip),
                    byte(surface.metal + (worn_metal - surface.metal) * chip),
                    255,
                ];
                *h = surface.height - chip * 0.64;
            });
        self.color = Vec3::ONE;
        self.rough = 1.;
        self.metal = 1.;
        self.albedo = Some(Image::new(size, size, albedo));
        self.orm = Some(Image::new(size, size, orm));
        self.occlusion = true;
        self.normal = Some(Image::normal(size, size, &height));
    }
}

// Tapered quadratic grooves. Evaluate the metric height derivative directly
// so normal strength is stable under a change in resolution or tile aspect.
// A stamp may run across either texture boundary. Wrap writes individually.
fn scratches(
    image: &mut Image,
    tile: Vec2,
    m: &Material,
    spec: (usize, f32, f32, f32),
) -> Result<Option<Image>> {
    let seed = m.seed;
    let angle = m.scratch_angle.unwrap_or_default().to_radians();
    let spread = m.scratch_spread.map_or(0.82, f32::to_radians);
    let mut grooves = m.scratch_roughness.map(|_| {
        Image::new(
            image.width,
            image.height,
            vec![[0; 4]; image.width * image.height],
        )
    });
    let (count, length, width, depth) = spec;
    let size = Vec2::new(image.width as f32, image.height as f32);
    let pitch = tile / size;
    let mut budget = 32_000_000usize;
    for k in 0..count {
        let rand = |i| hash(k as u32, i, seed ^ 0xad2214);
        let center = Vec2::new(rand(1), rand(2)) * tile;
        let axis = Vec2::from_angle(angle + (rand(3) - 0.5) * spread);
        let across = axis.perp();
        let half = 0.5 * length * (0.6 + 0.4 * rand(4));
        // A subpixel groove has a wider, shallower footprint.
        let radius = (0.5 * width)
            .max((pitch * across).length())
            .min(0.25 * tile.min_element());
        let amplitude = depth * (0.6 + 0.4 * rand(5)) * width * 0.5 / radius;
        let bound = axis.abs() * half + across.abs() * radius;
        let lo = ((center - bound) / pitch).floor().as_ivec2();
        let hi = ((center + bound) / pitch).ceil().as_ivec2();
        let cost = (hi.x - lo.x) as usize * (hi.y - lo.y) as usize;
        budget = budget
            .checked_sub(cost)
            .ok_or("scratch pattern exceeds work limit. Reduce count, length or resolution")?;
        for y in lo.y..hi.y {
            for x in lo.x..hi.x {
                let p = (Vec2::new(x as f32, y as f32) + 0.5) * pitch - center;
                let u = p.dot(axis) / half;
                let v = p.dot(across) / radius;
                if u.abs() >= 1. || v.abs() >= 1. {
                    continue;
                }
                let (a, b) = (1. - u * u, 1. - v * v);
                let grad =
                    4. * amplitude * a * b * (axis * (u * b / half) + across * (v * a / radius));
                let i = x.rem_euclid(image.width as i32) as usize;
                let j = y.rem_euclid(image.height as i32) as usize;
                if let Some(map) = &mut grooves {
                    let px = &mut map.pixels[j * image.width + i];
                    px[0] = px[0].max(byte(a * b * width * 0.5 / radius));
                }
                let px = &mut image.pixels[j * image.width + i];
                let normal = Vec3::new(px[0] as f32, px[1] as f32, px[2] as f32) / 127.5 - 1.;
                let n = (normal - grad.extend(0.) * normal.z).normalize();
                *px = (n * 0.5 + 0.5).extend(1.).to_array().map(byte);
            }
        }
    }
    Ok(grooves)
}

// Keep the microscopic profile and all PBR channels registered to the same
// strands or flakes. Height is in texels for the wrapped central differences.
struct FinishSample {
    tint: f32,
    silver: f32,
    rough: f32,
    metal: f32,
    ao: f32,
    height: f32,
}

impl FinishSample {
    fn grain(m: &Material, value: f32, relief: f32) -> Self {
        let amount = m.grain + relief * 0.28;
        Self {
            tint: 1. - amount * value,
            silver: 0.,
            rough: m.roughness + (value - 0.5) * amount * 0.66,
            metal: m.metallic,
            ao: 1. - 0.16 * relief * (1. - value),
            height: (value - 0.5) * (relief + m.grain * 0.34),
        }
    }
}

// Distances to two nearest seed points yield shallow seams in an
// injection-molded grain. Wrap the jitter, not the sample location.
fn cellular(p: Vec2, seed: u32) -> f32 {
    let ij = p.floor().as_ivec2();
    let mut near = 8.;
    let mut far = 8.;
    for i in ij.x - 1..=ij.x + 1 {
        for j in ij.y - 1..=ij.y + 1 {
            let rand = |salt| {
                hash(
                    i.rem_euclid(52) as u32,
                    j.rem_euclid(52) as u32,
                    seed ^ salt,
                )
            };
            let d = p.distance(Vec2::new(i as f32 + rand(0), j as f32 + rand(7)));
            if d < near {
                far = near;
                near = d;
            } else if d < far {
                far = d;
            }
        }
    }
    ((far - near) * 4.).clamp(0., 1.)
}

// A tangential cut through warped growth rings. Use a periodic domain even
// after displacement so adjoining tiles share grain, pores and varnish.
fn wood(m: &Material, p: Vec2) -> FinishSample {
    let (rings, pore_size, contrast) = match m.finish {
        Finish::Oak => (18., 0.93, 0.86),
        Finish::Walnut => (26., 0.51, 1.),
        Finish::Maple => (39., 0.12, 0.52),
        _ => (29., 0.34, 0.8),
    };
    let noise = |x, y| periodic(p, x, y, m.seed ^ 0xb35e) - 0.5;
    let warp = noise(3, 3) * 0.084 + noise(7, 9) * 0.014 + noise(21, 27) * 0.003;
    let q = Vec2::new(p.x, (p.y + warp).rem_euclid(1.));
    let along = |x, y| periodic(q, x, y, m.seed);
    let wave = (rings * q.y + along(5, 16) * 0.51).fract();
    let late = (1. - ((wave - 0.28) * 7.5).abs()).max(0.);
    let band = (wave * std::f32::consts::TAU).cos();
    let fibre = along(24, 277) - 0.5;
    let pore = ((along(94, 362) - 0.62) * 3.).clamp(0., 1.) * pore_size * (0.55 + late);
    let figure = along(4, 17) - 0.5;
    let tone = contrast
        * (0.68 + m.grain)
        * (figure * 0.93 + fibre * 0.54 + band * 0.081 - late * 0.24 - pore * 0.6
            + noise(170, 195) * 0.15);
    FinishSample {
        tint: (1. + tone).max(0.06),
        silver: 0.,
        rough: m.roughness + 0.15 * pore - tone * 0.096,
        ao: 1. - 0.22 * pore,
        metal: m.metallic,
        height: fibre * 0.12 - 0.29 * pore - 0.054 * late,
    }
}

// Plain weave. Warp and weft alternate at every crossing. Occlusion,
// gloss and relief follow the same over/under structure and filament noise.
fn fabric(m: &Material, p: Vec2) -> FinishSample {
    let cell = p * 32.;
    let warp = (cell.x.floor() as u32 + cell.y.floor() as u32).is_multiple_of(2);
    let uv = if warp { p } else { Vec2::new(p.y, p.x) };
    let arch = |v: f32| (v.fract() * std::f32::consts::PI).sin().max(0.).sqrt();
    let filaments = periodic(uv, 16, 256, m.seed);
    let bulge = arch(uv.y * 32.) * arch(uv.x * 32.);
    let mut yarn = FinishSample::grain(m, filaments, 0.12);
    yarn.height += bulge * m.resolution as f32 * 0.003;
    yarn.tint *= (0.48 + 0.52 * bulge) * if warp { 1. } else { 0.86 };
    yarn.ao = 0.72 + 0.28 * bulge;
    yarn
}

// Generic grooves repeat along V, with staggered sipes between the ribs.
// This relief belongs on a tread band, never on a sidewall.
fn tread(m: &Material, p: Vec2, grit: f32) -> FinishSample {
    let stripe = p.x * 5.;
    let lane = (stripe + 0.5).floor();
    let middle = ((stripe + 0.5).fract() - 0.5).abs();
    let cut = (p.y * 4. + middle * 0.4 + lane * 0.2).fract();
    let groove = ((middle - 0.39) * 25.).clamp(0., 1.);
    let sipe = ((0.062 - (cut - 0.5).abs()) * 32.).clamp(0., 1.);
    let depth = groove.max(0.7 * sipe);
    let mut rubber = FinishSample::grain(m, grit, 0.37);
    rubber.height -= depth * m.resolution as f32 * 0.019;
    rubber.ao *= 1. - 0.64 * depth;
    rubber.tint *= 1. - 0.3 * depth;
    rubber
}

// Two over, two under. Each successive tow shifts the crossing by one
// cell. The full tile contains a multiple of four crossings along each axis.
fn twill(m: &Material, p: Vec2) -> FinishSample {
    const TOWS: f32 = 16.;
    let st = p * TOWS;
    let phase = (st.x.floor() as u32 + st.y.floor() as u32) % 4;
    let warp = phase < 2;
    let uv = if warp { p } else { Vec2::new(p.y, p.x) };
    let cell = (uv * TOWS).fract();
    let across = cell.y;
    let along = (cell.x + (phase % 2) as f32) * 0.5;
    let arch = |t: f32| (t * std::f32::consts::PI).sin().max(0.).sqrt();
    let yarn = arch(across) * arch(along);
    let fiber = periodic(uv, 6, 224, m.seed) - 0.5;
    let luster = if warp { 1. } else { 0.54 };
    let strand = yarn * (1. + fiber * (0.45 + m.grain));
    FinishSample {
        tint: 0.19 + luster * strand,
        silver: 0.,
        rough: m.roughness + 0.12 - 0.19 * luster * strand,
        metal: m.metallic * (0.55 + 0.45 * yarn),
        ao: 0.78 + 0.22 * yarn,
        height: yarn * (0.019 * m.resolution as f32 / TOWS + (0.12 + 0.3 * m.grain) * fiber),
    }
}

// A jittered periodic lattice of metal particles under paint. Centers
// can lie anywhere in the cell. Include neighboring cells across the tile
// seam so that neither projected elliptical flecks nor their ridges clip.
fn flake(m: &Material, p: Vec2) -> FinishSample {
    let count = (m.resolution / 4).min(96) as i32;
    let q = p * count as f32;
    let pixels = m.resolution as f32 / count as f32;
    let mut surface = FinishSample::grain(m, periodic(p, 125, 125, m.seed), 0.08);
    let mut coverage = 0.;
    let reach = 0.35 + 0.5 / pixels;
    let lo = (q - reach).floor().as_ivec2();
    let hi = (q + reach).floor().as_ivec2();
    for x in lo.x..=hi.x {
        for y in lo.y..=hi.y {
            let random = |seed| {
                hash(
                    x.rem_euclid(count) as u32,
                    y.rem_euclid(count) as u32,
                    m.seed ^ seed,
                )
            };
            let d = q - Vec2::new(x as f32, y as f32) - Vec2::new(random(1), random(2));
            if d.length_squared() > reach * reach {
                continue;
            }
            let axis = Vec2::from_angle(random(3) * std::f32::consts::TAU);
            let local = Vec2::new(d.dot(axis), d.perp_dot(axis) * 1.5);
            let radius = 0.14 + 0.21 * random(4);
            let mask = ((radius - local.length()) * pixels + 0.5).clamp(0., 1.) * (1. - coverage);
            coverage += mask;
            let glint = mask * (0.4 + random(5) * 0.6);
            surface.tint += 0.45 * glint;
            surface.silver += 0.055 * glint;
            surface.rough *= 1. - 0.46 * glint;
            surface.height += mask * pixels * (0.012 + 0.17 * local.x);
        }
    }
    surface.metal += (1. - surface.metal) * 0.88 * coverage;
    surface
}

fn hash(x: u32, y: u32, seed: u32) -> f32 {
    let mut n = x.wrapping_mul(0x9e3779b9) ^ y.wrapping_mul(0x85ebca6b) ^ seed;
    n = (n ^ (n >> 16)).wrapping_mul(0x7feb352d);
    n = (n ^ (n >> 15)).wrapping_mul(0x846ca68b);
    (n ^ (n >> 16)) as f32 / u32::MAX as f32
}

// Smooth value noise on a periodic lattice, including anisotropic tool marks.
fn periodic(p: Vec2, w: u32, h: u32, seed: u32) -> f32 {
    let p = p * Vec2::new(w as f32, h as f32);
    let b = p.as_uvec2();
    let f = p.fract();
    let t = f * f * (3. - 2. * f);
    let at = |x: u32, y: u32| hash((b.x + x) % w, (b.y + y) % h, seed);
    (at(0, 0) * (1. - t.x) + at(1, 0) * t.x) * (1. - t.y)
        + (at(0, 1) * (1. - t.x) + at(1, 1) * t.x) * t.y
}

#[test]
fn procedural_finishes_repeat_on_both_axes() {
    let material: Material =
        serde_json::from_str(r##"{"color":"#3D4B5F","metallic":0.16,"roughness":0.27,"seed":44}"##)
            .unwrap();
    for sample in [twill, flake] {
        let channels = |p| {
            let s = sample(&material, p);
            [s.tint, s.silver, s.rough, s.metal, s.ao, s.height]
        };
        // Include tile boundaries and parts of flecks spanning the seam.
        for i in 0..128 {
            let t = i as f32 / 128.;
            for p in [
                Vec2::new(0., t),
                Vec2::new(t, 0.),
                Vec2::new(t, 1. / 1024.),
                Vec2::new(1. / 1024., t),
            ] {
                for axis in [Vec2::X, Vec2::Y] {
                    for (a, b) in channels(p).into_iter().zip(channels(p + axis)) {
                        assert!(
                            (a - b).abs() < 2e-5,
                            "{p} to {}: {a} differs from {b}",
                            p + axis
                        );
                    }
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Filter {
    Color,
    Data,
    Normal,
}
impl Image {
    // Each output cell covers a disjoint region. Nominally 2x2 or 4x4,
    // with an extra texel on edge cells when a dimension is odd.
    fn smaller(&self, level: u8, filter: Filter) -> Self {
        let width = (self.width >> level).max(1);
        let height = (self.height >> level).max(1);
        let color: [f32; 256] = std::array::from_fn(|i| linear(i as f32 / 255.));
        let pixels = (0..width * height)
            .into_par_iter()
            .map(|index| {
                let (x, y) = (index % width, index / width);
                let mut sum = Vec3::ZERO;
                let mut alpha = 0f32;
                let mut samples = 0.;
                for j in y * self.height / height..(y + 1) * self.height / height {
                    for i in x * self.width / width..(x + 1) * self.width / width {
                        let [r, g, b, a] = self.pixels[j * self.width + i];
                        let rgb = Vec3::new(r as f32, g as f32, b as f32) / 255.;
                        sum += match filter {
                            Filter::Data => rgb,
                            Filter::Color => {
                                Vec3::new(color[r as usize], color[g as usize], color[b as usize])
                                    * (a as f32)
                            }
                            Filter::Normal => 2. * rgb - 1.,
                        };
                        alpha += a as f32;
                        samples += 1.;
                    }
                }
                let rgb = match filter {
                    Filter::Color => Vec3::from_array((sum / alpha.max(1.)).to_array().map(srgb)),
                    Filter::Data => sum / samples,
                    Filter::Normal => sum.try_normalize().unwrap_or(Vec3::Z) * 0.5 + 0.5,
                };
                rgb.extend(alpha / (255. * samples)).to_array().map(byte)
            })
            .collect();
        Self::new(width, height, pixels)
    }
}
impl crate::Scene {
    /// Apply once, after tessellation and baking. The compiler's shared LOD 0
    /// textures stay intact. UVs, normalized mask gutters and tangents are fixed.
    pub fn reduce_textures(&mut self, level: u8) -> Result<()> {
        if level > 2 {
            return Err("texture level must be 0, 1 or 2".into());
        }
        if level == 0 {
            return Ok(());
        }
        let used: std::collections::BTreeSet<_> =
            self.parts.values().map(|p| &p.material).collect();
        self.textures.par_iter_mut().for_each(|(id, t)| {
            if !used.contains(id) {
                return;
            }
            let resize = |im: &Option<Image>, kind| im.as_ref().map(|i| i.smaller(level, kind));
            *t = std::sync::Arc::new(Textures {
                albedo: resize(&t.albedo, Filter::Color),
                emissive: resize(&t.emissive, Filter::Color),
                normal: resize(&t.normal, Filter::Normal),
                coat: resize(&t.coat, Filter::Data),
                coat_normal: resize(&t.coat_normal, Filter::Normal),
                orm: resize(&t.orm, Filter::Data),
                ink: t.ink.clone(),
                ..**t
            });
        });
        Ok(())
    }
}

#[cfg(test)]
mod texture_lod_tests {
    use super::*;
    use crate::{Compiler, parse_file, warnings};

    #[test]
    fn reduction_filters_in_channel_space_and_keeps_odd_edges() {
        let im = Image::new(
            3,
            1,
            vec![[255, 0, 0, 0], [0, 0, 0, 255], [255, 255, 255, 255]],
        );
        assert_eq!(im.smaller(1, Filter::Color).pixels, [[188, 188, 188, 170]]);
        assert_eq!(im.smaller(2, Filter::Data).pixels, [[170, 85, 85, 170]]);
        let normals = Image::new(2, 1, vec![[255, 128, 128, 255], [128, 128, 255, 255]]);
        assert_eq!(
            normals.smaller(1, Filter::Normal).pixels,
            [[218, 128, 218, 255]]
        );
    }
    #[test]
    fn compact_laptop_keeps_clearance_and_leaves_close_up_maps_intact() {
        let a = parse_file("examples/macbook-compact.mesh").unwrap();
        let compiler = Compiler::new(&a).unwrap();
        let full = compiler.lod(0).unwrap();
        let width = full.textures["keys"].albedo.as_ref().unwrap().width;
        for lod in 0..=2 {
            let mut scene = compiler.lod(lod).unwrap();
            let audit = warnings::audit(&a, &scene, lod, false);
            assert_eq!(audit["fit_count"], 1);
            assert_eq!(audit["ok"], true, "{audit}");
            let measured = audit["fits"][0]["gap_mm"].as_f64().unwrap();
            assert!((measured - 0.33).abs() < 0.001);
            assert!(scene.parts.contains_key("lid_display"));
            scene.reduce_textures(lod).unwrap();
            assert_eq!(
                scene.textures["keys"].albedo.as_ref().unwrap().width,
                width >> lod
            );
            assert_eq!(full.textures["keys"].albedo.as_ref().unwrap().width, width);
        }
    }
}
