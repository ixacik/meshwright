//! Material fields evaluated in assembly metres or in a named instance's frame.
//! The compiled asset only needs vertex colours and ordinary glTF maps.
use super::*;
use crate::{
    Frame, Scene,
    render::studio::bvh::{Bvh, Triangle},
};

fn key(id: &str, seed: u32) -> u32 {
    id.bytes().fold(seed ^ 2166136261, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(16777619)
    })
}

// Use the existing COLOR_0 stream so a long row of blocks can share a single
// full-resolution tile even when each block has a different mineral tint.
pub(super) fn tint(id: &str, m: &Material) -> Vec3 {
    let seed = key(id, m.seed);
    let channels = Vec3::new(hash(1, 0, seed), hash(2, 0, seed), hash(3, 0, seed));
    let hue = (channels - channels.min_element()) * m.instance_hue;
    (Vec3::ONE - hue) * (1. - m.instance_value * hash(4, 0, seed))
}

// Smooth, non-tiled value noise in assembly space. Signed lattice coordinates
// matter at the origin and near seams between reflected copies.
fn field(p: Vec3, seed: u32) -> f32 {
    let base = p.floor().as_ivec3().as_uvec3();
    let f = p.fract_gl();
    let t = f * f * (3. - 2. * f);
    let layer = |z| {
        let k = seed ^ base.z.wrapping_add(z).wrapping_mul(0x27d4eb2d);
        let row = |y| {
            let y = base.y.wrapping_add(y);
            hash(base.x, y, k) * (1. - t.x) + hash(base.x.wrapping_add(1), y, k) * t.x
        };
        row(0) * (1. - t.y) + row(1) * t.y
    };
    layer(0) * (1. - t.z) + layer(1) * t.z
}

pub(super) fn phase(id: &str, m: &Material) -> Vec2 {
    let seed = key(id, m.seed);
    let extent = if m.stochastic_tile {
        1.
    } else {
        m.instance_phase
    };
    Vec2::new(hash(0, 1, seed), hash(1, 1, seed)) * extent
}

pub(crate) struct Rain {
    tree: Bvh,
    materials: Vec<String>,
}

impl Rain {
    pub(crate) fn new(scene: &Scene) -> Self {
        let mut materials = Vec::new();
        let mut triangles = Vec::with_capacity(scene.triangles);
        for (part, p) in scene.parts.values().enumerate() {
            materials.push(p.material.clone());
            for (face, t) in p.mesh.triangles.iter().enumerate() {
                let [a, b, c] = t.map(|i| p.frame.point(p.mesh.points[i]));
                triangles.push(Triangle {
                    a,
                    e: b - a,
                    f: c - a,
                    part,
                    face,
                });
            }
        }
        Self {
            tree: Bvh::new(triangles),
            materials,
        }
    }
}

pub(crate) struct Surface<'a> {
    pub material: &'a Material,
    pub frame: Frame,
    pub top: f32,
    pub sky: Vec3,
    pub vertical: glam::Quat,
    pub rain: Option<&'a Rain>,
    pub offset: Vec2,
}

impl<'a> Surface<'a> {
    pub(crate) fn new(
        m: &'a Material,
        id: &str,
        part: &crate::Instance,
        rain: Option<&'a Rain>,
    ) -> Self {
        let sky = -m.runoff_direction.unwrap_or(Vec3::NEG_Y).normalize();
        Self {
            material: m,
            frame: part.frame,
            top: if m.runoff > 0. && m.runoff_from.is_none() {
                part.mesh
                    .points
                    .iter()
                    .map(|&v| part.frame.point(v).dot(sky))
                    .fold(f32::NEG_INFINITY, f32::max)
            } else {
                0.
            },
            sky,
            vertical: glam::Quat::from_rotation_arc(sky, Vec3::Y),
            rain,
            offset: phase(id, m),
        }
    }

    // Visualize fields at display resolution, independently from atlas quality.
    pub(crate) fn debug(&self, mesh: &crate::Mesh, i: usize, w: Vec3, repeat: bool) -> Vec3 {
        if repeat {
            let [a, b, c] = if self.material.weathered() {
                mesh.wrapped[i]
            } else {
                mesh.uv[i]
            };
            let uv = a * w.x
                + b * w.y
                + c * w.z
                + if self.material.weathered() {
                    self.offset
                } else {
                    Vec2::ZERO
                };
            return Tiles::new(uv, self.material).mix(|t| {
                let p = t.fract_gl();
                let edge = p.min(Vec2::ONE - p).min_element();
                Vec3::new(p.x, p.y, if edge < 0.03 { 1. } else { 0.15 })
            });
        }
        let [a, b, c] = mesh.triangles[i].map(|j| mesh.points[j]);
        let d = self.evaluate(
            a * w.x + b * w.y + c * w.z,
            (b - a).cross(c - a).normalize_or_zero(),
        );
        let background = 0.28 + 0.27 * d.tone;
        Vec3::splat(background) + Vec3::new(d.oxide, d.exposure, d.stain) * 0.7
    }

    pub(super) fn evaluate(&self, pos: Vec3, normal: Vec3) -> Climate {
        let m = self.material;
        let p = self.frame.point(pos);
        let mut out = Climate::default();
        if m.macro_noise > 0. {
            let q = p / m.macro_scale.unwrap_or(1.);
            let coarse = field(q, m.seed);
            let mid = field(q * 3.13, m.seed ^ 0x56b5);
            let fine = field(q * 11.37, m.seed ^ 0x7143);
            out.tone = m.macro_noise * (coarse * 1.22 + mid * 0.52 + fine * 0.26 - 1.);
        }
        if !m.rain_effects() {
            return out;
        }
        let n = self.frame.q * normal;
        let up = n.dot(self.sky);
        if up <= -0.5 {
            return out;
        }
        let bias = p.abs().max_element().max(1.) * 2e-6;
        let overhead = self.rain.and_then(|rain| {
            rain.tree
                .trace::<false>(p + (n + self.sky) * bias, self.sky, f32::INFINITY, |_| true)
                .map(|hit| (rain.materials[hit.triangle.part].as_str(), hit.distance))
        });
        // Vertical walls receive less wind-driven rain than an exposed roof.
        if overhead.is_none() {
            let wet = (0.35 + 0.65 * up).clamp(0., 1.);
            out.exposure = m.exposure * wet;
            if m.oxidation_exposure && m.oxidation > 0. {
                let v = p / m.macro_scale.unwrap_or(1.);
                let islands =
                    field(v * 5.7, m.seed ^ 0x7d51) * 0.63 + field(v * 19., m.seed ^ 0xb291) * 0.37;
                out.oxide = wet
                    * ((islands + m.oxidation * 0.68 - 0.8) * 7.).clamp(0., 1.)
                    * (m.oxidation * 5.).min(1.);
            }
        }
        if m.runoff == 0. {
            return out;
        }
        let distance = match (&m.runoff_from, overhead) {
            (Some(source), Some((hit, d))) if source == hit => d,
            (None, None) => (self.top - p.dot(self.sky)).max(0.),
            _ => return out,
        };
        let length = m.runoff_length.unwrap_or(1.);
        if distance >= length {
            return out;
        }
        let q = self.vertical * p / length;
        let streak = |k: f32, seed| field(q * Vec3::new(k, 1.8, k), m.seed ^ seed);
        let streaks = streak(21., 0xaf7) * 0.63 + streak(83., 0xff02) * 0.37;
        let drip = ((streaks - 0.31) * 2.6).clamp(0., 1.);
        let fade = (1. - distance / length) * (1. - up.abs() * 0.72);
        out.stain = m.runoff * fade * drip;
        out
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Climate {
    pub tone: f32,
    pub exposure: f32,
    pub stain: f32,
    pub oxide: f32,
}

// Three translated tiles at the corners of a triangular lattice. Use identical
// weights and offsets on all channels. Translation preserves the tangent basis.
pub(super) struct Tiles {
    uv: [Vec2; 3],
    weights: Vec3,
}

impl Tiles {
    pub(super) fn new(uv: Vec2, m: &Material) -> Self {
        if !m.stochastic_tile {
            return Self {
                uv: [uv; 3],
                weights: Vec3::X,
            };
        }
        let p = Vec2::new(uv.x - uv.y * 0.57735026, uv.y * 1.1547005) * 1.6;
        let f = p.fract_gl();
        let (origin, d, t) = if f.x + f.y <= 1. {
            (p.floor(), 1., f)
        } else {
            (p.floor() + 1., -1., Vec2::ONE - f)
        };
        let weights = Vec3::new((1. - t.x - t.y).max(0.), t.x, t.y);
        let weights = weights * weights;
        let shifted = [origin, origin + Vec2::X * d, origin + Vec2::Y * d].map(|p| {
            let ij = p.as_ivec2().as_uvec2();
            uv + Vec2::new(
                hash(ij.x, ij.y, m.seed ^ 0xa2f9),
                hash(ij.x, ij.y, m.seed ^ 0x70c2),
            )
        });
        Self {
            uv: shifted,
            weights: weights / weights.element_sum(),
        }
    }
    pub(super) fn mix<T>(&self, f: impl Fn(Vec2) -> T) -> T
    where
        T: std::ops::Mul<f32, Output = T> + std::ops::Add<Output = T>,
    {
        let a = f(self.uv[0]);
        if self.weights.x == 1. {
            return a;
        }
        a * self.weights.x + f(self.uv[1]) * self.weights.y + f(self.uv[2]) * self.weights.z
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CompileCache, compile, export, parse};
    use serde_json::json;

    #[test]
    fn seeded_variation_preserves_author_uvs_and_exports_without_an_atlas() {
        let src = r##"asset Blocks:
    a=material("#A39377",0.7,seed=15).instance_variation(hue=0.1,value=0.4)
    slab=box(0.7,1,1).material(a).radial(4,2)
"##;
        let a = parse(src).unwrap();
        let mut cache = CompileCache::default();
        let first = cache.compile(&a, 0).unwrap();
        let tint = |s: &Scene, i| s.parts[&format!("slab[{i}]")].mesh.instance_tint.unwrap();
        assert_ne!(tint(&first, 0), tint(&first, 1));
        assert!(first.textures["a"].albedo.is_none());
        let bytes = export::glb(&a, &first).unwrap();
        let warm = cache.compile(&a, 0).unwrap();
        assert!(bytes == export::glb(&a, &warm).unwrap());
        let changed = parse(&src.replace("seed=15", "seed=19")).unwrap();
        let newer = cache.compile(&changed, 0).unwrap();
        assert_ne!(tint(&first, 0), tint(&newer, 0));
        assert!(bytes != export::glb(&changed, &newer).unwrap());
        let plain = parse(&src.replace(".instance_variation(hue=0.1,value=0.4)", "")).unwrap();
        let plain = cache.compile(&plain, 0).unwrap();
        assert_eq!(
            first.parts["slab[0]"].mesh.uv,
            plain.parts["slab[0]"].mesh.uv
        );
        for lod in 1..=2 {
            let scene = cache.compile(&a, lod).unwrap();
            assert_eq!(tint(&first, 1), tint(&scene, 1));
        }
    }

    #[test]
    fn rain_obeys_overhangs_material_and_distance() {
        let src = r##"asset Shelter:
    copper=material("#317458",0.7)
    roof=material("#465267",0.4)
    wall=material("#998877",0.5,resolution=128)
        .exposure(amount=1)
        .runoff(amount=1,length=1m,from="copper",tint="#00FF00")
    block=box(3,2,1).material(wall)
    left=box(1,0.2,1.4).material(copper).offset(x=-1,y=1.2)
    right=box(1,0.2,1.4).material(roof).offset(x=1,y=1.2)
"##;
        let asset = parse(src).unwrap();
        let scene = compile(&asset, 0).unwrap();
        let rain = Rain::new(&scene);
        let sample = Surface::new(
            &asset.materials["wall"],
            "block",
            &scene.parts["block"],
            Some(&rain),
        );
        let wall = |x, y| sample.evaluate(Vec3::new(x, y, 0.5), Vec3::Z);
        assert!(wall(0., 0.9).exposure > 0.);
        for i in 0..50 {
            let x = i as f32 * 0.01;
            assert_eq!(wall(-1. + x, 0.9).exposure, 0.);
            assert_eq!(wall(1. + x, 0.9).stain, 0.);
            assert_eq!(wall(-1. + x, -0.5).stain, 0.);
        }
        assert!((0..50).any(|i| wall(-1. + i as f32 * 0.01, 0.85).stain > 0.15));
        let green = |scene: &Scene| {
            scene.textures["wall"]
                .albedo
                .as_ref()
                .unwrap()
                .pixels
                .iter()
                .any(|c| c[1] > c[0] + 10)
        };
        assert!(green(&scene));
        let moved = parse(&src.replace("y=1.2", "y=3.0")).unwrap();
        assert!(!green(&compile(&moved, 0).unwrap()));
    }

    #[test]
    fn assembly_field_is_continuous_across_parts() {
        let src = r##"asset Join:
    plaster=material("#DADADA",0.6,resolution=128,seed=13)
        .macro_noise(scale=50cm,strength=0.8)
    l=box(1,1,1).material(plaster).offset(x=-0.5)
    r=box(1,1,1).material(plaster).offset(x=0.5)
"##;
        let asset = parse(src).unwrap();
        let scene = compile(&asset, 0).unwrap();
        let surface =
            |name: &str| Surface::new(&asset.materials["plaster"], name, &scene.parts[name], None);
        let left = surface("l");
        let right = surface("r");
        let at = |s: &Surface<'_>, x| s.evaluate(Vec3::new(x, 0., 0.5), Vec3::Z).tone;
        assert_eq!(at(&left, 0.5), at(&right, -0.5));
        assert!((at(&left, 0.499999) - at(&right, -0.499999)).abs() < 0.0001);
        assert!((at(&left, 0.) - at(&right, 0.)).abs() > 0.01);
    }

    #[test]
    fn spatial_json_and_chains_match_and_repetition_breaks() {
        let src = r##"asset Samples:
    m=material("#AA9772",0.5,finish="oak",resolution=128,tile=[0.25,0.25])
        .macro_noise(scale=2m,strength=0.25)
        .instance_variation(hue=0.02,value=0.3)
        .exposure(0.5)
        .runoff(0.4,length=1m)
        .stochastic_tile()
    panel=box(2,1,1).material(m).uv("box")
"##;
        let doc = json!({"name":"Samples","materials":{"m":{"color":"#AA9772","roughness":0.5,"finish":"oak","resolution":128,"tile":[0.25,0.25],
          "macro_noise":0.25,"macro_scale":2,"instance_hue":0.02,"instance_value":0.3,"exposure":0.5,"runoff":0.4,"runoff_length":1,"stochastic_tile":true}},
        "parts":[{"id":"panel","material":"m","form":{"box":{"width":2,"height":1,"depth":1}},"uv":{"mapping":"box"}}]});
        let a = parse(src).unwrap();
        let b = parse(&doc.to_string()).unwrap();
        assert!(a.materials == b.materials);
        let maps = |a| compile(a, 0).unwrap().textures.remove("m").unwrap();
        let ma = maps(&a);
        let mb = maps(&b);
        let rgba = |maps: &Textures| {
            [&maps.albedo, &maps.normal, &maps.orm].map(|i| i.as_ref().unwrap().rgba().to_vec())
        };
        assert!(rgba(&ma) == rgba(&mb));
        let m = &a.materials["m"];
        let sample = |p| Tiles::new(p, m).mix(|t| (t.x * std::f32::consts::TAU).cos());
        let uv = Vec2::new(0.321, 0.379);
        assert!((sample(uv) - sample(uv + Vec2::X)).abs() > 0.01);
        let normal = ma.normal.as_ref().unwrap();
        for px in &normal.pixels {
            let v = Vec3::new(px[0] as f32, px[1] as f32, px[2] as f32) / 127.5 - 1.;
            assert!((v.length() - 1.).abs() < 0.009);
        }
    }

    #[test]
    fn steep_noise_on_curved_shell_preserves_geometry_and_fills_gutters() {
        let src = r##"asset Test:
    t=material("#78BEB0",0.42,finish="cast",seed=3,resolution=128)
        .macro_noise(scale=0.1mm,strength=1)
        .exposure(0.65)
        .stochastic_tile()
    bowl=ellipsoid([0.75,0.5,0.9]).material(t)
"##;
        let a = parse(src).unwrap();
        let plain = parse(
            &src.lines()
                .filter(|l| !l.trim().starts_with('.'))
                .collect::<Vec<_>>()
                .join("\n"),
        )
        .unwrap();
        for lod in 0..=2 {
            let scene = compile(&a, lod).unwrap();
            let original = compile(&plain, lod).unwrap();
            let mesh = &scene.parts["bowl"].mesh;
            assert_eq!(mesh.points, original.parts["bowl"].mesh.points);
            assert_eq!(mesh.triangles, original.parts["bowl"].mesh.triangles);
            assert!(mesh.uv.iter().all(|&[a, b, c]| {
                let area = (a - b).perp_dot(a - c);
                area.is_finite() && area != 0.
            }));
            let maps = &scene.textures["t"];
            for i in [&maps.albedo, &maps.normal, &maps.orm] {
                let map = i.as_ref().unwrap();
                assert!(
                    map.pixels
                        .iter()
                        .all(|v| v[3] == 255 && v[..3] != [0, 0, 0])
                );
            }
            let diagnostic = |mode| crate::render::render(&a, &scene, 128, 30., 22., mode).unwrap();
            let weather = diagnostic("weather");
            assert!(weather != diagnostic("repeat"));
            assert!(weather != diagnostic("albedo"));
        }
    }

    #[test]
    fn directional_rain_and_exposure_masked_oxide() {
        let src = r##"asset Test:
    t=material("#C37331",0.25,0.85,resolution=128)
        .oxidation(1,exposure=true,tint="#4B9582")
        .runoff(length=1m,direction=[-1,0,0])
    block=box(1,1,1).material(t)
"##;
        let a = parse(src).unwrap();
        let scene = compile(&a, 0).unwrap();
        let rain = Rain::new(&scene);
        let sample = Surface::new(
            &a.materials["t"],
            "block",
            &scene.parts["block"],
            Some(&rain),
        );
        assert_eq!(sample.evaluate(-Vec3::X * 0.5, -Vec3::X).oxide, 0.);
        assert!((0..40).any(|i| {
            sample
                .evaluate(Vec3::new(0.5, i as f32 * 0.02 - 0.4, 0.), Vec3::X)
                .oxide
                > 0.5
        }));
        let down = parse(&src.replace("[-1,0,0]", "down")).unwrap();
        assert_eq!(down.materials["t"].runoff_direction, Some(-Vec3::Y));
    }

    #[test]
    fn phase_moves_the_tile_origin_without_reducing_resolution() {
        let src = r##"asset Blocks:
    stone=material("#988065",0.61,finish="cast",resolution=128).instance_variation(phase=1)
    block=box(1,1,1).material(stone).radial(4,2)
"##;
        let a = parse(src).unwrap();
        let scene = compile(&a, 0).unwrap();
        let tex = &scene.textures["stone"];
        assert!(!tex.weathered);
        assert_eq!(tex.albedo.as_ref().unwrap().width, 128);
        let left = &scene.parts["block[0]"].mesh;
        let right = &scene.parts["block[1]"].mesh;
        let delta = left.uv[0][0] - right.uv[0][0];
        assert!(delta.length() > 0.01);
        for (&a, &b) in left.uv.iter().flatten().zip(right.uv.iter().flatten()) {
            assert!((a - b - delta).length() < 0.00001);
        }
        assert_eq!(left.tangents, right.tangents);
    }

    #[test]
    fn reject_invalid_spatial_settings() {
        for (setting, key) in [
            ("macro_noise=2", "macro_noise"),
            ("macro_scale=-1", "macro_scale"),
            ("instance_hue=-1", "instance_hue"),
            ("instance_phase=1.1", "instance_phase"),
            ("runoff_direction=[0,0,0]", "runoff_direction"),
            ("oxidation_tint=\"bad\"", "oxidation_tint"),
            ("instance_value=7", "instance_value"),
            ("runoff_from=\"missing\"", "runoff_from"),
            ("runoff_tint=\"bad\"", "runoff_tint"),
            ("runoff_length=0", "runoff_length"),
            ("runoff=1.1", "runoff"),
            ("exposure=-1", "exposure"),
        ] {
            let a = parse(&format!(
                "asset Test:\n    a=material({setting})\n    part=box(1,1,1).material(a)"
            ))
            .unwrap();
            let e = compile(&a, 0).err().unwrap();
            assert!(e.contains(key), "{setting}: {e}");
        }
    }
}
