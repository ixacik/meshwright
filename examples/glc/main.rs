//! Optional studio views of the compiled GLC. Geometry, normals and material
//! parameters come directly from Meshwright. The ground exists only in this shot.
use glam::Vec3;
use meshwright::{Result, Scene, export, spec::Asset};
use rayon::prelude::*;
use std::path::Path;

struct Triangle {
    a: Vec3,
    e: Vec3,
    f: Vec3,
    n: [Vec3; 3],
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
    materials: Vec<&'a meshwright::spec::Material>,
}

impl<'a> Studio<'a> {
    fn new(asset: &'a Asset, scene: &Scene) -> Self {
        let mut triangles = Vec::new();
        let mut materials = Vec::new();
        for part in scene.parts.values() {
            let material = materials.len();
            materials.push(&asset.materials[&part.material]);
            let mesh = &part.mesh;
            for (tri, n) in mesh.triangles.iter().zip(&mesh.normals) {
                let [a, b, c] = tri.map(|k| part.frame.point(mesh.points[k]));
                triangles.push(Triangle {
                    a,
                    e: b - a,
                    f: c - a,
                    n: n.map(|v| part.frame.q * v),
                    material,
                });
            }
        }
        let mut tree = Vec::new();
        subdivide(&mut triangles, 0, &mut tree);
        Self {
            triangles,
            tree,
            materials,
        }
    }

    fn trace(&self, o: Vec3, d: Vec3, mut limit: f32) -> Option<(f32, Vec3, usize)> {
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
                    hit = Some((z, n, t.material));
                    limit = z;
                }
            }
            j += 1;
        }
        hit
    }
    fn pixel(&self, eye: Vec3, d: Vec3, rand: &mut impl FnMut() -> f32) -> Vec3 {
        let Some((dist, n, id)) = self.trace(eye, d, 30.) else {
            let horizon = Vec3::new(0.52, 0.59, 0.67);
            if d.y >= 0. {
                return horizon * (1. - d.y * 2.).max(0.4);
            }
            let p = eye - d * (eye.y / d.y);
            let mut ao = 1.;
            if p.x.abs() < 3. && p.z.abs() < 4. {
                let falloff = |x: f32, z: f32| (-(p.x / x).powi(4) - (p.z / z).powi(4)).exp();
                ao *= 1. - 0.68 * falloff(1., 2.26) - 0.25 * falloff(1.35, 2.7);
                for x in [-0.805, 0.805] {
                    for z in [1.4985, -1.3745] {
                        ao *= 1.
                            - 0.93
                                * (-((p.x - x) / 0.17).powi(4) - ((p.z - z) / 0.22).powi(2)).exp();
                    }
                }
            }
            let floor = Vec3::new(0.74, 0.76, 0.79);
            return horizon.lerp(floor, (-6. * d.y).min(1.)) * ao;
        };
        let p = eye + d * dist;
        let mat = self.materials[id];
        let base = mat.rgb();
        let metal = mat.metallic;
        let rough = mat.roughness;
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
            * (lobe(r.y - 0.44 + 0.14 * r.x, 0.091) * 2.65
                + lobe(r.y - 0.78 + 0.19 * r.z, 0.058) * 1.6)
            * (0.25 + 0.75 * (0.5 + 0.5 * r.x).powi(2));
        env += sky * lobe(r.x - 0.52, 0.065) * 2.7 * lobe(r.y - 0.05, 0.37);
        env += warm * lobe(r.z - 0.84, 0.043) * 1.7 * lobe(r.y - 0.19, 0.31);
        if rough < 0.4
            && let Some((_, _, m)) = self.trace(p + n * 0.0003, r, 2.5)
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
            .map_or(1., |(z, _, _)| 0.28 + 0.72 * (z / 0.44).sqrt());
        let light = warm * (0.52 + 0.7 * n.dot(Vec3::new(0.55, 0.7, 0.45)).max(0.))
            + sky * (0.37 + 0.28 * n.y);
        let diffuse = base * (1. - metal) * light;
        let specular = env * fresnel * (1. - 0.89 * rough);
        (diffuse + specular) * occlusion + mat.emission() * 2.
    }
    fn shoot(&self, path: &Path, azimuth: f32, width: usize, samples: usize) -> Result<()> {
        let height = width * 9 / 16;
        let target = Vec3::new(0., 0.727, 0.);
        let (s, c) = azimuth.to_radians().sin_cos();
        let eye = target + Vec3::new(8.6 * s, 1.32, 8.6 * c);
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
                let u = (x as f32 + rand()) / width as f32 - 0.555;
                let v = (height as f32 * 0.5 - y as f32 - rand()) / width as f32;
                let d = (forward + 0.60 * (right * u + up * v)).normalize();
                color += self.pixel(eye, d, &mut rand);
            }
            let l = color / samples as f32;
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
    let dir = Path::new("out/GLC_2020");
    let asset = meshwright::parse_file(dir.join("glc.json"))?;
    let scene = meshwright::compile(&asset, 0)?;
    let studio = Studio::new(&asset, &scene);
    let quick = std::env::args().any(|a| a == "--quick");
    let (size, samples) = if quick { (960, 4) } else { (1920, 32) };
    for (name, angle) in [("front", 39.), ("rear", -139.)] {
        studio.shoot(&dir.join(format!("{name}.png")), angle, size, samples)?;
    }
    Ok(())
}
