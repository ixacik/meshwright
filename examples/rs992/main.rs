//! Optional studio views of the compiled GT3 RS. Geometry, normals and material
//! parameters come directly from Meshwright. The ground exists only in this shot.
use glam::{Vec2, Vec3, Vec4};
use std::collections::BTreeMap;
struct Tile {
    size: Vec2,
    pixels: Vec<u8>,
}
impl Tile {
    fn load(name: &str, channel: &str) -> Option<Self> {
        let file = std::fs::File::open(format!("out/GT3RS/textures/{name}_{channel}.png")).ok()?;
        let mut reader = png::Decoder::new(file).read_info().ok()?;
        let mut pixels = vec![0; reader.output_buffer_size()];
        let frame = reader.next_frame(&mut pixels).ok()?;
        Some(Self {
            size: Vec2::new(frame.width as f32, frame.height as f32),
            pixels,
        })
    }
    fn sample(tile: &Option<Tile>, uv: Vec2, default: Vec3) -> Vec3 {
        if let Some(t) = tile {
            let p = uv.fract_gl() * t.size;
            // A tiny negative UV can round up to exactly 1.0 after fract.
            let (w, h) = (t.size.x as usize, t.size.y as usize);
            let i = ((p.y as usize % h) * w + p.x as usize % w) * 4;
            return Vec3::new(
                t.pixels[i] as f32,
                t.pixels[i + 1] as f32,
                t.pixels[i + 2] as f32,
            ) / 255.;
        }
        default
    }
}
struct Maps {
    base: Option<Tile>,
    orm: Option<Tile>,
    normal: Option<Tile>,
    tint: Vec3,
    rough: f32,
    metal: f32,
}

use meshwright::{Result, Scene, export, spec::Asset};
use rayon::prelude::*;
use std::path::Path;

struct Triangle {
    a: Vec3,
    e: Vec3,
    f: Vec3,
    n: [Vec3; 3],
    uv: [Vec2; 3],
    tangents: [Vec4; 3],
    material: usize,
}

struct Node {
    lo: Vec3,
    hi: Vec3,
    skip: usize,
    range: std::ops::Range<usize>,
}

fn subdivide(tris: &mut [Triangle], offset: usize, tree: &mut Vec<Node>) {
    let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for t in tris.iter() {
        lo = lo.min(t.a + t.e.min(t.f).min(Vec3::ZERO));
        hi = hi.max(t.a + t.e.max(t.f).max(Vec3::ZERO));
    }
    let id = tree.len();
    let count = tris.len();
    let leaf = count <= 6;
    tree.push(Node {
        lo,
        hi,
        skip: 0,
        range: offset..offset + if leaf { count } else { 0 },
    });
    if !leaf {
        let dim = hi - lo;
        let axis = if dim.x >= dim.y.max(dim.z) {
            0
        } else if dim.y >= dim.z {
            1
        } else {
            2
        };
        let key = |t: &Triangle| 3. * t.a[axis] + t.e[axis] + t.f[axis];
        tris.select_nth_unstable_by(count / 2, |a, b| key(a).total_cmp(&key(b)));
        let (a, b) = tris.split_at_mut(count / 2);
        subdivide(a, offset, tree);
        subdivide(b, offset + count / 2, tree);
    }
    tree[id].skip = tree.len();
}

struct Studio<'a> {
    triangles: Vec<Triangle>,
    tree: Vec<Node>,
    maps: BTreeMap<String, Maps>,
    names: Vec<String>,
    materials: Vec<&'a meshwright::spec::Material>,
}

impl<'a> Studio<'a> {
    fn new(asset: &'a Asset, scene: &Scene) -> Self {
        let mut triangles = Vec::new();
        let mut materials = Vec::new();
        let mut maps = BTreeMap::new();
        let mut names = vec![];
        let params: serde_json::Value =
            serde_json::from_slice(&std::fs::read("out/GT3RS/textures/materials.json").unwrap())
                .unwrap();
        for part in scene.parts.values() {
            let name = &part.material;

            names.push(name.clone());
            maps.entry(name.clone()).or_insert_with(|| {
                let desc = &params[name];
                Maps {
                    base: Tile::load(name, "basecolor"),
                    orm: Tile::load(name, "orm"),
                    normal: Tile::load(name, "normal"),
                    tint: serde_json::from_value(desc["base_color_linear"].clone()).unwrap(),
                    rough: desc["roughness"].as_f64().unwrap() as f32,
                    metal: desc["metallic"].as_f64().unwrap() as f32,
                }
            });
            let material = materials.len();
            materials.push(&asset.materials[&part.material]);
            let mesh = &part.mesh;
            for (i, (tri, n)) in mesh.triangles.iter().zip(&mesh.normals).enumerate() {
                let [a, b, c] = tri.map(|k| part.frame.point(mesh.points[k]));
                triangles.push(Triangle {
                    a,
                    e: b - a,
                    f: c - a,
                    uv: mesh.uv[i],
                    tangents: mesh.tangents[i].map(|v| (part.frame.q * v.truncate()).extend(v.w)),
                    n: n.map(|v| part.frame.q * v),
                    material,
                });
            }
        }
        let mut tree = Vec::new();
        subdivide(&mut triangles, 0, &mut tree);
        Self {
            maps,
            names,
            triangles,
            tree,
            materials,
        }
    }

    fn trace(&self, o: Vec3, d: Vec3, mut limit: f32) -> Option<(f32, Vec3, usize, Vec2, Vec4)> {
        let inv = d.recip();
        let mut j = 0;
        let mut hit = None;
        while j < self.tree.len() {
            let node = &self.tree[j];
            let u = (node.lo - o) * inv;
            let v = (node.hi - o) * inv;
            if u.min(v).max_element().max(0.) > u.max(v).min_element().min(limit) {
                j = node.skip;
                continue;
            }
            for t in &self.triangles[node.range.clone()] {
                let h = d.cross(t.f);
                let det = t.e.dot(h);
                if det <= 1e-13 {
                    continue;
                }
                let delta = o - t.a;
                let x = delta.dot(h);
                if x < 0. || x > det {
                    continue;
                }
                let k = delta.cross(t.e);
                let y = d.dot(k);
                if y < 0. || x + y > det {
                    continue;
                }
                let z = t.f.dot(k) / det;
                if z > 0.00005 && z < limit {
                    let [a, b, c] = t.n;
                    let n = (a + (b - a) * (x / det) + (c - a) * (y / det)).normalize_or_zero();
                    let [a, b, c] = t.uv;
                    let uv = a + (b - a) * (x / det) + (c - a) * (y / det);
                    let [a, b, c] = t.tangents;
                    let tangent = a + (b - a) * (x / det) + (c - a) * (y / det);
                    hit = Some((z, n, t.material, uv, tangent));
                    limit = z;
                }
            }
            j += 1;
        }
        hit
    }
    fn pixel(&self, eye: Vec3, d: Vec3, rand: &mut impl FnMut() -> f32) -> Vec3 {
        let Some((mut dist, mut n, mut id, mut uv, mut tangent)) = self.trace(eye, d, 30.) else {
            let horizon = Vec3::new(0.18, 0.21, 0.26);
            if d.y >= 0. {
                return horizon * (1. - d.y * 2.).max(0.4);
            }
            let p = eye - d * (eye.y / d.y);
            let mut ao = 1.;
            if p.x.abs() < 3. && p.z.abs() < 4. {
                let falloff = |x: f32, z: f32| (-(p.x / x).powi(4) - (p.z / z).powi(4)).exp();
                ao *= 1. - 0.73 * falloff(1., 2.26) - 0.25 * falloff(1.35, 2.7);
                for x in [-0.805, 0.805] {
                    for z in [1.304, -1.153] {
                        ao *= 1.
                            - 0.93
                                * (-((p.x - x) / 0.17).powi(4) - ((p.z - z) / 0.22).powi(2)).exp();
                    }
                }
            }
            if p.x.abs() < 3.1 && p.z.abs() < 4.4 {
                let a = rand() * std::f32::consts::TAU;
                let b = rand().sqrt();
                let light = Vec3::new(b * a.sin(), (1. - b * b).sqrt(), b * a.cos());
                if let Some((dist, ..)) = self.trace(p, light, 2.0) {
                    ao *= 0.64 + dist * 0.18
                }
            }
            let floor = Vec3::new(0.36, 0.38, 0.42);
            return horizon.lerp(floor, (-6. * d.y).min(1.)) * ao;
        };
        let mut coat = 0.;
        if matches!(self.names[id].as_str(), "headlight_lens" | "fluted_lens") {
            let rr = d - 2. * n.dot(d) * n;
            coat = 0.026
                + 0.29 * (-((rr.y - 0.58 + rr.x * 0.19) / 0.087).powi(2)).exp()
                + 0.16 * (1. + d.dot(n)).powi(3);
            if let Some((t, nn, m, v, tg)) = self.trace(eye + d * (dist + 0.00015), d, 0.25) {
                dist += t;
                n = nn;
                id = m;
                uv = v;
                tangent = tg;
            }
        }
        let p = eye + d * dist;
        let mat = self.materials[id];
        let map = &self.maps[&self.names[id]];
        let base = Tile::sample(&map.base, uv, Vec3::ONE).powf(2.2) * map.tint;
        let orm = Tile::sample(&map.orm, uv, Vec3::ONE);
        let rough = orm.y * map.rough;
        let metal = orm.z * map.metal;
        let delta = Tile::sample(&map.normal, uv, Vec3::new(0.5, 0.5, 1.)) * 2. - 1.;
        let t = tangent.truncate().normalize_or_zero();
        let n = (n * delta.z
            + (delta.x * t + delta.y * n.cross(t) * tangent.w.signum()) * mat.normal_scale * 0.52)
            .normalize_or_zero();
        let r = d - 2. * n.dot(d) * n;
        let grazing = (1. + n.dot(d)).clamp(0., 1.).powi(5);
        let fresnel = Vec3::splat(0.04).lerp(base, metal).lerp(Vec3::ONE, grazing);
        let lobe = |x: f32, w: f32| (-(x / (w + rough * rough * 0.55)).powi(2)).exp();
        let sky = Vec3::new(0.72, 0.85, 1.);
        let warm = Vec3::new(1., 0.96, 0.91);
        let mut env =
            sky * (0.08 + 0.38 * (1. + (r.y * 8.).tanh())) + warm * 0.36 * lobe(r.y + 0.54, 0.29);
        // Long overhead diffusers and two vertical strips in the studio.
        env += warm
            * (lobe(r.y - 0.44 + 0.14 * r.x, 0.091) * 5.65
                + lobe(r.y - 0.78 + 0.19 * r.z, 0.046) * 3.6)
            * (0.25 + 0.75 * (0.5 + 0.5 * r.x).powi(2));
        env += sky * lobe(r.x - 0.52, 0.065) * 2.7 * lobe(r.y - 0.05, 0.37);
        env += warm * lobe(r.z - 0.84, 0.043) * 1.7 * lobe(r.y - 0.19, 0.31);
        if rough < 0.4
            && let Some((_, _, m, _, _)) = self.trace(p + n * 0.0003, r, 2.5)
        {
            env = env.lerp(self.materials[m].rgb() * 0.5, 0.8);
        }
        let axis = n.any_orthonormal_vector();
        let angle = rand() * std::f32::consts::TAU;
        let u = rand();
        let bounce =
            n * (1. - u).sqrt() + (axis * angle.cos() + n.cross(axis) * angle.sin()) * u.sqrt();
        let occlusion = self
            .trace(p + n * 0.0002, bounce, 0.44)
            .map_or(1., |(z, ..)| 0.08 + 0.92 * (z / 0.44).sqrt());
        let light = warm * (0.17 + 0.57 * n.dot(Vec3::new(0.55, 0.7, 0.45)).max(0.))
            + sky * (0.18 + 0.23 * n.y);
        let diffuse = base * (1. - metal) * light;
        let specular = env * fresnel * (1. - 1.1 * rough.min(0.9));
        (diffuse + specular) * occlusion + mat.emission() * 1.7 + Vec3::splat(coat)
    }
    fn shoot(&self, path: &Path, azimuth: f32, width: usize, samples: usize) -> Result<()> {
        let height = width * 9 / 16;
        let target = Vec3::new(0., 0.638, 0.);
        let (s, c) = azimuth.to_radians().sin_cos();
        let eye = target + Vec3::new(7.7 * s, 1.03, 7.7 * c);
        let forward = (target - eye).normalize();
        let right = forward.cross(Vec3::Y).normalize();
        let up = right.cross(forward);
        let mut rgb = vec![0; 3 * width * height];
        rgb.par_chunks_exact_mut(3).enumerate().for_each(|(i, px)| {
            let (x, y) = (i % width, i / width);
            let mut seed = i as u32 + 4567;
            let mut rand = || {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                (seed >> 8) as f32 / 16777216.
            };
            let mut color = Vec3::ZERO;
            for _ in 0..samples {
                let u = (x as f32 + rand()) / width as f32 - 0.534;
                let v = (height as f32 * 0.5 - y as f32 - rand()) / width as f32;
                let d = (forward + 0.646 * (right * u + up * v)).normalize();
                color += self.pixel(eye, d, &mut rand);
            }
            let l = color / samples as f32 * 0.96;
            let mapped = (l * (2.51 * l + 0.03)) / (l * (2.43 * l + 0.59) + 0.14);
            px.copy_from_slice(
                &mapped
                    .to_array()
                    .map(|x| (255. * x.powf(1. / 2.2)).round() as u8),
            );
        });
        let bytes = export::png(width as u32, height as u32, &rgb)?;
        std::fs::write(path, bytes).map_err(|e| e.to_string())
    }
}
fn main() -> Result<()> {
    let dir = Path::new("out/GT3RS");
    let asset = meshwright::parse_file("examples/gt3rs.mesh")?;
    let scene = meshwright::compile(&asset, 0)?;
    export::write_textures(&asset, &scene, &dir.join("textures"))?;
    let studio = Studio::new(&asset, &scene);
    let quick = std::env::args().any(|a| a == "--quick");
    let (size, samples) = if quick { (1056, 6) } else { (1920, 48) };
    for (name, angle) in [("Front", 44.), ("Rear", -137.)] {
        studio.shoot(&dir.join(format!("{name}.png")), angle, size, samples)?;
    }
    Ok(())
}
