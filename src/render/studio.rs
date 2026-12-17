//! Optional offline product photography. The light rig and receiving floor
//! live only in this renderer. Geometry and maps are borrowed from the scene.
use super::{Camera, Projection, View, direction, dust, fresnel};
use crate::{
    Instance, Result, Scene,
    spec::{Asset, Finish, Material, hex_linear},
    texture::{Textures, byte, srgb},
};
use glam::{Vec2, Vec3};
use rayon::prelude::*;
use std::f32::consts::TAU;

pub(crate) mod bvh;
mod transport;
use transport::Path;
pub(crate) use transport::refract;
mod hdr;
use bvh::{Bvh, Hit, Triangle};

#[derive(Clone, Copy, PartialEq)]
enum Rig {
    Product,
    Automotive,
    Softbox,
    Outdoor,
}

#[derive(Clone, Copy)]
struct Light {
    toward: Vec3,
    radius: f32,
    power: f32,
}

impl Light {
    fn sample(self, disk: Vec2) -> Vec3 {
        (self.toward + along(self.toward, disk) * self.radius).normalize()
    }

    fn validate(self) -> Result<()> {
        if !(0. ..=4.).contains(&self.radius) || !(0. ..=64.).contains(&self.power) {
            return Err("E506 studio light radius 0..4 and power 0..64".into());
        }
        Ok(())
    }
}

// Invert the display curve at EV 0 so an unshadowed sweep matches the
// requested sRGB swatch, while keeping shadows and antialiasing linear.
fn backdrop(hex: &str) -> Result<Vec3> {
    if hex.len() != 7
        || !hex.starts_with('#')
        || !hex.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
    {
        return Err("E506 --backdrop expects #RRGGBB".into());
    }
    Ok(Vec3::from_array(hex_linear(hex).to_array().map(|y| {
        let a = 2.1 - 1.98 * y;
        let b = 0.27 - 0.78 * y;
        ((b * b + 0.96 * a * y).sqrt() - b) / (2. * a * 0.85)
    })))
}

struct Shot {
    rig: Rig,
    panorama: Option<hdr::Panorama>,
    width: usize,
    height: usize,
    samples: usize,
    bounces: u8,
    indirect: f32,
    transparent: bool,
    lights: Vec<Light>,
    background: Option<Vec3>,
    grain: f32,
    focus: Option<f32>,
    exposure: f32,
    eye: Vec3,
    upper_left: Vec3,
    dx: Vec3,
    dy: Vec3,
    forward: Vec3,
    perspective: bool,
    aperture: f32,
}

impl Shot {
    fn new(scene: &Scene, args: &[String]) -> Result<Self> {
        let mut it = args.iter().map(String::as_str);
        let rig = match it.next() {
            Some("product") => Rig::Product,
            Some("automotive") => Rig::Automotive,
            Some("softbox") => Rig::Softbox,
            Some("outdoor") => Rig::Outdoor,
            _ => return Err("E506 select --studio product, automotive, softbox or outdoor".into()),
        };
        let mut width: Option<usize> = None;
        let mut samples = 8;
        let mut bounces = 2;
        let mut indirect = 0.3;
        let mut angle = None;
        let mut view = None;
        let mut transparent = false;
        let mut panorama = None;
        let mut aperture = 0f32;
        let mut focus = None;
        let mut background = None;
        let mut grain = 1.;
        let mut exposure = None;
        let mut key_direction = None;
        let mut lights = vec![Light {
            toward: Vec3::ZERO,
            radius: match rig {
                Rig::Softbox => 0.84,
                Rig::Outdoor => 0.065,
                _ => 0.5,
            },
            power: 1.,
        }];
        while let Some(flag) = it.next() {
            let mut value = || {
                it.next()
                    .ok_or_else(|| format!("E506 missing argument for {flag}"))
            };
            let invalid = || format!("E506 invalid value for {flag}");
            let mut number = || value()?.parse::<f32>().map_err(|_| invalid());
            match flag {
                "--focus" => focus = Some(number()?),
                "--backdrop" => background = Some(backdrop(value()?)?),
                "--grain" => grain = number()?,
                "--exposure" => exposure = Some(number()?),
                "--light-size" => lights[0].radius = number()?,
                "--light-power" => lights[0].power = number()?,
                "--light" | "--softbox" => {
                    let toward = Vec3::new(number()?, number()?, number()?)
                        .try_normalize()
                        .ok_or_else(invalid)?;
                    if flag == "--light" {
                        key_direction = Some(toward);
                    } else {
                        if lights.len() > 8 {
                            return Err("E506 at most eight additional softboxes".into());
                        }
                        lights.push(Light {
                            toward,
                            radius: number()?,
                            power: number()?,
                        });
                    }
                }
                "--bounces" => bounces = value()?.parse().map_err(|_| invalid())?,
                "--indirect" => indirect = value()?.parse().map_err(|_| invalid())?,
                "--width" => width = Some(value()?.parse().map_err(|_| invalid())?),
                "--samples" => samples = value()?.parse().map_err(|_| invalid())?,
                "--angle" => {
                    angle = Some([
                        value()?.parse().map_err(|_| invalid())?,
                        value()?.parse().map_err(|_| invalid())?,
                    ])
                }
                "--view" => view = Some(View::read(value()?)?),
                "--aperture" => aperture = value()?.parse().map_err(|_| invalid())?,
                "--hdr" => panorama = Some(hdr::Panorama::read(value()?)?),
                "--transparent" => transparent = true,
                _ => return Err(format!("E506 unknown studio option '{flag}'")),
            }
        }
        for light in &lights {
            light.validate()?;
        }
        if focus.is_some_and(|d| !(1e-6..=1e6).contains(&d) || aperture == 0.) {
            return Err(
                "E506 --focus needs a positive aperture and distance 0.000001..1000000 m".into(),
            );
        }
        if background.is_some() && transparent {
            return Err("E506 choose --backdrop or --transparent".into());
        }
        if !(0. ..=4.).contains(&grain) || exposure.is_some_and(|v| !(-16. ..=16.).contains(&v)) {
            return Err("E506 studio grain 0..4 and exposure -16..16 EV".into());
        }
        if bounces > 6 || !(0.0..=1.0).contains(&indirect) {
            return Err("E506 studio bounces 0..6 and indirect 0..1".into());
        }
        if !(1..=512).contains(&samples)
            || width.is_some_and(|v| !(64..=4096).contains(&v))
            || !(0. ..=0.1).contains(&aperture)
        {
            return Err("E506 studio width 64..4096, samples 1..512 and aperture 0..0.1".into());
        }
        if let Some(view) = view {
            if angle.is_some() || (aperture > 0. && view.projection == Projection::Orthographic) {
                return Err(
                    "E506 --view supplies the angle and aperture requires perspective".into(),
                );
            }
            let cam = Camera::saved(scene, &view)?;
            let [x, y, w, h] = view.region();
            let scale = width.map_or(1., |v| v as f32 / view.width as f32);
            let width = (scale * w as f32).round().max(1.) as usize;
            let height = (scale * h as f32).round().max(1.) as usize;
            let perspective = view.projection == Projection::Perspective;
            lights[0].toward = key_direction.unwrap_or_else(|| view.light.normalize());
            return Ok(Self {
                rig,
                panorama,
                width,
                height,
                samples,
                bounces,
                indirect,
                transparent,
                lights,
                background,
                grain,
                focus,
                exposure: exposure.unwrap_or(view.exposure).exp2(),
                eye: view.position,
                forward: -cam.eye,
                upper_left: cam.world(x as f32, y as f32, 0.),
                dx: cam.right * (w as f32 / width as f32 / cam.scale),
                dy: -cam.up * (h as f32 / height as f32 / cam.scale),
                perspective,
                aperture,
            });
        }
        let width = width.unwrap_or(800);
        let height = if rig == Rig::Automotive {
            width * 2 / 3
        } else {
            width * 4 / 5
        };
        let [az, el] = angle.unwrap_or(if rig == Rig::Automotive {
            [39., 12.]
        } else {
            [-31., 23.]
        });
        let dir = direction(900, az, el)?;
        let cam = Camera::new(scene, dir, width);
        let target = cam.world(cam.principal.x, cam.principal.y, 0.);
        let aspect = width as f32 / height as f32;
        let spread = 0.64;
        // Solve for the minimum camera distance that leaves a 7% border on
        // all four sides, including details closer to the lens than the pivot.
        // A vertex enforces cx >= x - k*(distance-z), and the reverse
        // inequality for its opposite edge. The first distance with an
        // admissible center is half the sum of those two supporting planes.
        let k = Vec2::new(1., 1. / aspect) * (spread * 0.43);
        let mut pos = Vec2::splat(f32::NEG_INFINITY);
        let mut neg = pos;
        for part in scene.parts.values() {
            for &p in &part.mesh.points {
                let v = part.frame.point(p) - target;
                let xy = Vec2::new(v.dot(cam.right), v.dot(cam.up)) / k;
                let z = Vec2::splat(v.dot(dir));
                pos = pos.max(z + xy);
                neg = neg.max(z - xy);
            }
        }
        let distance = (pos + neg).max_element() * 0.5;
        let shift = (pos - neg) * k * 0.5;
        let target = target + cam.right * shift.x + cam.up * shift.y;
        let dx = cam.right * (spread * distance / width as f32);
        let dy = -cam.up * (spread * distance / width as f32);
        let eye = target + dir * distance;
        let key = match rig {
            Rig::Outdoor => Vec3::new(-0.88, 1., -0.27),
            Rig::Automotive => Vec3::new(0.65, 1.3, 0.43),
            _ => Vec3::new(-0.74, 1.3, 0.45),
        }
        .normalize();
        lights[0].toward = key_direction.unwrap_or(key);
        Ok(Self {
            rig,
            panorama,
            width,
            height,
            samples,
            bounces,
            indirect,
            transparent,
            lights,
            background,
            grain,
            focus,
            exposure: exposure.unwrap_or(0.).exp2(),
            eye,
            forward: -dir,
            upper_left: target - (dx * width as f32 + dy * height as f32) * 0.5,
            dx,
            dy,
            perspective: true,
            aperture,
        })
    }
}

struct Part<'a> {
    instance: &'a Instance,
    mat: &'a Material,
    maps: &'a Textures,
    attenuation: Vec3,
    sheen: Vec3,
    normal_scale: f32,
}

struct Studio<'a> {
    parts: Vec<Part<'a>>,
    tree: Bvh,
    size: f32,
    shot: Shot,
    transmissive: bool,
}

const COOL: Vec3 = Vec3::new(0.86, 0.925, 1.);
const WARM: Vec3 = Vec3::new(1., 0.972, 0.94);

fn disk(v: Vec2) -> Vec2 {
    let (a, b) = (v.x * TAU).sin_cos();
    Vec2::new(a, b) * v.y.sqrt()
}
fn along(n: Vec3, xy: Vec2) -> Vec3 {
    let u = n.any_orthonormal_vector();
    u * xy.x + n.cross(u) * xy.y
}
fn uv(part: &Part<'_>, hit: &Hit<'_>) -> Vec2 {
    let [a, b, c] = part.instance.mesh.uv[hit.triangle.face];
    let w = hit.weights;
    a * w.x + b * w.y + c * w.z
}

impl<'a> Studio<'a> {
    fn new(asset: &'a Asset, scene: &'a Scene, shot: Shot) -> Self {
        let mut triangles = Vec::with_capacity(scene.triangles);
        let mut parts = Vec::new();
        for (part, inst) in scene.parts.values().enumerate() {
            let mat = &asset.materials[&inst.material];
            // Scale generated relief only. An imported normal or height map
            // can encode structural details and must keep its authored scale.
            let relief = if mat.finish != Finish::Plain || mat.grain > 0. {
                shot.grain
            } else {
                1.
            };
            parts.push(Part {
                instance: inst,
                mat,
                maps: &scene.textures[&inst.material],
                attenuation: mat.attenuation_color(),
                sheen: mat.sheen_color.as_deref().map_or(Vec3::ZERO, hex_linear),
                normal_scale: mat.normal_scale * relief,
            });
            let mesh = &inst.mesh;
            for (face, tri) in mesh.triangles.iter().enumerate() {
                let [a, b, c] = tri.map(|k| inst.frame.point(mesh.points[k]));
                triangles.push(Triangle {
                    a,
                    e: b - a,
                    f: c - a,
                    part,
                    face,
                });
            }
        }
        let tree = Bvh::new(triangles);
        let b = tree.bounds();
        Self {
            transmissive: parts.iter().any(|p| p.mat.transmission > 0.),
            parts,
            tree,
            size: (b.hi - b.lo).length(),
            shot,
        }
    }

    fn trace<const ANY: bool>(
        &self,
        origin: Vec3,
        dir: Vec3,
        limit: f32,
        shadow: bool,
    ) -> Option<Hit<'_>> {
        self.tree.trace::<ANY>(origin, dir, limit, |hit| {
            let part = &self.parts[hit.triangle.part];
            let m = part.mat;
            (!hit.back || m.double_sided)
                && (!shadow || m.transmission < 0.5)
                && m.alpha_cutoff
                    .is_none_or(|cut| part.maps.base(uv(part, hit)).w >= cut)
        })
    }

    fn floor(&self, eye: Vec3, dir: Vec3, s: Vec2) -> Vec3 {
        let b = self.tree.bounds();
        let gray = self.shot.background.unwrap_or(match self.shot.rig {
            Rig::Outdoor => Vec3::new(0.31, 0.29, 0.265),
            Rig::Automotive => COOL * 0.16,
            Rig::Softbox => Vec3::splat(1.46),
            Rig::Product => COOL * 0.67,
        });
        let horizon = self
            .shot
            .background
            .unwrap_or(if self.shot.rig == Rig::Outdoor {
                Vec3::new(0.5, 0.72, 1.1)
            } else {
                gray * 0.52
            });
        if dir.y >= -1e-5 || eye.y < b.lo.y {
            return horizon;
        }
        let p = eye + dir * ((b.lo.y - eye.y) / dir.y);
        let rel = (p - (b.lo + b.hi) * 0.5) / self.size;
        let mut light = if self.shot.background.is_some() {
            1.
        } else {
            1. - 0.5 * (rel.x * 1.6).tanh()
        };
        if rel.abs().max_element() < 2. {
            let v = disk(s);
            let hemi = Vec3::new(v.x, (1. - s.y).sqrt(), v.y);
            if let Some(hit) = self.trace::<false>(p, hemi, self.size, true) {
                light *= 0.025 + 0.975 * (hit.distance / self.size).sqrt();
            }
            let mut blocked = 0.;
            let mut power: f32 = 0.;
            for lamp in &self.shot.lights {
                let l = lamp.sample(v);
                if l.y > 0. && lamp.power > 0. {
                    power += lamp.power;
                    if self.trace::<true>(p, l, 3. * self.size, true).is_some() {
                        blocked += lamp.power;
                    }
                }
            }
            light *= 1. - 0.47 * (blocked / power.max(1.));
        }
        horizon.lerp(gray * light, (-dir.y * 8.).min(1.))
    }

    fn environment(&self, r: Vec3, rough: f32) -> Vec3 {
        let lobe = |x: f32, w: f32| (-(x / (w + rough * rough * 0.55)).powi(2)).exp();
        let sky = (1. + (r.y * 8.).tanh()) * 0.5;
        let base = COOL * (0.055 + 0.43 * sky) + WARM * 0.48 * lobe(r.y + 0.52, 0.32);
        let panel = WARM
            * (lobe(r.y - 0.44 + 0.14 * r.x, 0.087) * 3.25
                + lobe(r.y - 0.78 + 0.19 * r.z, 0.046) * 2.6)
            * (0.12 + 0.88 * (0.5 + 0.5 * r.x).powi(2))
            + COOL * lobe(r.x - 0.52, 0.065) * 2.1 * lobe(r.y - 0.05, 0.37)
            + WARM * lobe(r.z - 0.84, 0.043) * 1.3 * lobe(r.y - 0.19, 0.31);
        match self.shot.rig {
            Rig::Product => {
                // Flag the space in front of glossy panels to prevent a
                // frontal softbox from washing out screens or dial markings.
                let flag = (r.z.max(0.) * 1.3).min(1.).powi(4);
                (base + panel).lerp(COOL * 0.14, 0.93 * flag)
            }
            Rig::Automotive => base * 0.42 + panel * 1.65 + COOL * 2.7 * lobe(r.y - 0.065, 0.025),
            Rig::Softbox => base + Vec3::splat(0.34) + panel * 0.72,
            Rig::Outdoor => {
                let key = self.shot.lights[0];
                Vec3::new(0.28, 0.26, 0.24).lerp(Vec3::new(0.56, 0.73, 1.04), sky)
                    + WARM * (6. * key.power) * lobe((r - key.toward).length(), key.radius + 0.005)
            }
        }
    }

    fn shade(&self, eye: Vec3, dir: Vec3, h: Hit<'_>, path: Path) -> Vec3 {
        let s = path.s;
        let tri = h.triangle;
        let part = &self.parts[tri.part];
        let mat = part.mat;
        let maps = part.maps;
        let mesh = &part.instance.mesh;
        let tex = uv(part, &h);
        let w = h.weights;
        let [a, b, c] = mesh.normals[tri.face];
        let n = (a * w.x + b * w.y + c * w.z).normalize_or_zero();
        let [a, b, c] = mesh.tangents[tri.face];
        let tangent = a * w.x + b * w.y + c * w.z;
        let q = part.instance.frame.q;
        let oriented = |v: Vec3| q * (if h.back { -v } else { v });
        let normal = oriented(maps.perturb(tex, n, tangent, part.normal_scale));
        let data = maps.data(tex);
        let field = mesh.finish_at(tri.face, w, data.y);
        let base = maps.base(tex).truncate()
            * field.truncate()
            * dust(oriented(n), mat.dust)
            * mesh.instance_tint.unwrap_or(Vec3::ONE);
        let rough = field.w;
        let metal = data.z;
        let p = eye + dir * h.distance;
        let face = tri.e.cross(tri.f).normalize_or_zero();
        let offset = face * (self.size * if h.back { -2e-6 } else { 2e-6 });
        let origin = p + offset;
        let v = disk(s);
        let spread = along(normal, v);
        let hemisphere = normal * (1. - s.y).sqrt() + spread;
        let range = self.size * 0.135;
        let probe = self.trace::<false>(origin, hemisphere, range, true);
        let occlusion = probe
            .as_ref()
            .map_or(1., |h| 0.1 + 0.9 * (h.distance / range).sqrt());
        let ao_map = 1. + mat.ao_strength * (data.x - 1.);
        let ao = occlusion * ao_map;
        let mut direct = Vec3::ZERO;
        for lamp in &self.shot.lights {
            let light = lamp.sample(v);
            let nl = normal.dot(light) * lamp.power;
            if nl > 0. {
                direct += self.visibility(origin, light) * nl;
            }
        }
        let bounce = if path.remaining == self.shot.bounces && self.shot.indirect > 0. {
            probe
                .as_ref()
                .map_or(Vec3::ZERO, |h| self.indirect(origin, hemisphere, h, v))
                * self.shot.indirect
                * (1. - occlusion)
        } else {
            Vec3::ZERO
        };
        let ambient = self.shot.panorama.as_ref().map_or_else(
            || WARM * 0.13 + COOL * (0.24 + 0.145 * normal.y + 0.085 * normal.x),
            |hdr| hdr.irradiance(normal),
        );
        let diffuse = WARM * (0.78 * direct) + ambient;
        let nv = (-dir.dot(normal)).clamp(0., 1.);
        let interface = if mat.transmission > 0. {
            transport::refract(dir, normal, mat.ior.recip()).map_or(1., |(_, t)| 1. - t)
        } else {
            fresnel(mat.ior, nv)
        };
        let reflectance =
            Vec3::splat(interface).lerp(base.lerp(Vec3::ONE, (1. - nv).powi(5)), metal);
        let r = dir.reflect(normal);
        let mut blur = spread;
        if mat.anisotropy > 0. {
            let (sin, cos) = mat.anisotropy_rotation.to_radians().sin_cos();
            let t = q * tangent.truncate();
            let axis = (t * cos + normal.cross(t) * sin * tangent.w.signum()).normalize_or_zero();
            blur += axis * axis.dot(spread) * mat.anisotropy * 3.;
        }
        let spec = self.reflection(origin, r, rough, blur, path, reflectance.max_element())
            * reflectance
            * (1. - 0.93 * rough);
        let mut color =
            base * (1. - metal) * (1. - mat.transmission) * ((diffuse * ao) + bounce * ao_map)
                + spec * ao
                + maps.glow(tex) * 1.22;
        color += part.sheen * (1. - nv).powf(5. - 3.5 * mat.sheen_roughness) * ao;
        if mat.transmission > 0. && path.layers > 0 {
            let gain = base * (Vec3::ONE - reflectance) * (1. - metal) * mat.transmission;
            if gain.max_element() > 0. {
                let ray_normal = if normal.dot(dir) < 0. {
                    normal
                } else {
                    oriented(n)
                };
                color += gain
                    * self.transmit(
                        p - offset,
                        dir,
                        ray_normal,
                        tri.part,
                        path.through(gain.max_element()),
                    );
            }
        }
        if mat.clearcoat > 0. {
            let coat = oriented(Textures::perturb_map(
                &maps.coat_normal,
                tex,
                n,
                tangent,
                mat.clearcoat_normal_scale,
            ));
            let layer = maps.coat_at(tex, mat);
            let gain = fresnel(1.5, -dir.dot(coat)) * layer.x;
            let reflection =
                self.reflection(origin, dir.reflect(coat), layer.y, spread, path, gain);
            color = color.lerp(reflection * ao, gain);
        }
        color
    }

    fn pixel(&self, index: usize, px: &mut [u8]) {
        let shot = &self.shot;
        let x = (index % shot.width) as f32;
        let y = (index / shot.width) as f32;
        // A per-pixel scrambled low discrepancy sequence avoids dependence on
        // Rayon scheduling, image tile order or mutable global RNG state.
        let mut seed = (index as u32 + 4567).wrapping_mul(0x9e3779b9);
        let offsets: [f32; 6] = std::array::from_fn(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            (seed >> 8) as f32 / 16777216.
        });
        let mut sum = Vec3::ZERO;
        let mut count = 0;
        for i in 0..shot.samples {
            let at = |k: usize| {
                (offsets[k]
                    + i as f32 * [0.8986537, 0.807578, 0.725732, 0.65218, 0.58608, 0.52669][k])
                    .fract()
            };
            let mut focus = shot.upper_left + shot.dx * (x + at(0)) + shot.dy * (y + at(1));
            let (origin, dir) = if shot.perspective {
                let mut eye = shot.eye;
                if shot.aperture > 0. {
                    // Move the focal plane along the optical axis. Keep the
                    // pinhole ray and physical aperture independent of focus.
                    if let Some(distance) = shot.focus {
                        let ray = focus - eye;
                        focus = eye + ray * (distance / ray.dot(shot.forward));
                    }
                    let lens = disk(Vec2::new(at(4), at(5)));
                    eye +=
                        (shot.dx * lens.x + shot.dy * lens.y) * shot.width as f32 * shot.aperture;
                }
                (eye, (focus - eye).normalize())
            } else {
                let bounds = self.tree.bounds();
                let depth = ((focus - (bounds.lo + bounds.hi) * 0.5).dot(shot.forward) + self.size)
                    .max(self.size);
                (focus - shot.forward * depth, shot.forward)
            };
            let s = Vec2::new(at(2), at(3));
            if let Some(hit) = self.trace::<false>(origin, dir, f32::INFINITY, false) {
                sum += self.shade(origin, dir, hit, Path::camera(s, shot.bounces));
            } else if shot.transparent {
                continue;
            } else {
                sum += self.floor(origin, dir, s);
            }
            count += 1;
        }
        let l = sum * (0.85 * shot.exposure / count.max(1) as f32);
        let mapped = (l * (2.1 * l + 0.27)) / (l * (1.98 * l + 0.78) + 0.24);
        px[..3].copy_from_slice(&mapped.to_array().map(|x| byte(srgb(x))));
        if shot.transparent {
            px[3] = byte(count as f32 / shot.samples as f32);
        }
    }
}

/// Render a studio preset from the arguments following `--studio`.
pub fn render(asset: &Asset, scene: &Scene, args: &[String]) -> Result<Vec<u8>> {
    if scene.parts.is_empty() {
        return Err("E506 empty scene".into());
    }
    let shot = Shot::new(scene, args)?;
    let (width, height, alpha) = (shot.width, shot.height, shot.transparent);
    let channels = if alpha { 4 } else { 3 };
    let studio = Studio::new(asset, scene, shot);
    let mut image = vec![0; channels * width * height];
    image
        .par_chunks_exact_mut(channels)
        .enumerate()
        .for_each(|(i, px)| studio.pixel(i, px));
    if !alpha {
        return super::png(width as u32, height as u32, &image);
    }
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, width as u32, height as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .map_err(|e| e.to_string())?
            .write_image_data(&image)
            .map_err(|e| e.to_string())?;
    }
    Ok(bytes)
}
