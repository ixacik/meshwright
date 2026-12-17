//! Orthographic transfer of rigid inserts to their curved receiver at LOD 2.
//! Sample in the actual floor UV chart and cast toward the cover along the
//! original mounting axis. This also handles differently tessellated shells.
use crate::{
    Frame, Instance, Result, Scene,
    contact::Node,
    export::dust,
    spec::{Asset, Material, Mount},
    texture::{Image, Textures, byte, srgb},
};
use glam::{Vec2, Vec3, Vec3Swizzles, Vec4};
use rayon::prelude::*;
use serde_json::json;
mod occlusion;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

type Triangle = (usize, [Vec3; 3]);

fn bary([a, b, c]: [Vec2; 3], p: Vec2) -> Option<Vec3> {
    let area = (b - a).perp_dot(c - a);
    if area.abs() < 1e-18 {
        return None;
    }
    let u = (p - a).perp_dot(c - a) / area;
    let v = (b - a).perp_dot(p - a) / area;
    let w = Vec3::new(1. - u - v, u, v);
    (w.min_element() >= -1e-5).then_some(w)
}

fn interpolate<T>([a, b, c]: [T; 3], w: Vec3) -> T
where
    T: std::ops::Mul<f32, Output = T> + std::ops::Add<Output = T>,
{
    a * w.x + b * w.y + c * w.z
}

fn encode(color: Vec4) -> [u8; 4] {
    let [r, g, b] = color.truncate().to_array().map(|v| byte(srgb(v)));
    [r, g, b, byte(color.w)]
}

struct Texel {
    depth: f32,
    color: [u8; 4],
    orm: [u8; 4],
    emission: [u8; 4],
    normal: [u8; 4],
}

#[derive(Clone, Copy, Default)]
struct Subpixel {
    depth: f32,
    color: Vec4,
    orm: Vec3,
    emission: Vec3,
    normal: Vec3,
    position: Vec3,
    geometric_normal: Vec3,
}

impl Subpixel {
    fn background(t: &Textures, uv: Vec2) -> Self {
        Self {
            color: t.base(uv),
            orm: t.data(uv),
            emission: t.glow(uv),
            normal: t.normal.as_ref().map_or(Vec3::Z, |image| {
                image.sample(uv, false).truncate() * 2. - 1.
            }),
            ..Self::default()
        }
    }
}

fn resolve(samples: &[Subpixel]) -> Texel {
    let mut total = Subpixel::default();
    for s in samples {
        total.depth = total.depth.max(s.depth);
        total.color += s.color;
        total.orm += s.orm;
        total.emission += s.emission;
        total.normal += s.normal;
    }
    let scale = 1. / samples.len() as f32;
    let n = if samples.len() == 1 {
        total.normal
    } else {
        total.normal.try_normalize().unwrap_or(Vec3::Z)
    };
    Texel {
        depth: total.depth,
        color: encode(total.color * scale),
        orm: (total.orm * scale).extend(1.).to_array().map(byte),
        emission: encode((total.emission * scale).extend(1.)),
        normal: (n * 0.5 + 0.5).extend(1.).to_array().map(byte),
    }
}

struct Projection<'a> {
    source: &'a Instance,
    material: &'a Material,
    maps: &'a Textures,
    base: Frame,
    tree: Node,
    triangles: Vec<Triangle>,
}

struct Hit {
    y: f32,
    face: usize,
    uv: Vec2,
    weights: Vec3,
}

impl<'a> Projection<'a> {
    fn new(asset: &'a Asset, scene: &'a Scene, id: &str, mount: &Mount) -> Result<Self> {
        let source = scene
            .parts
            .get(id)
            .ok_or_else(|| format!("E423 {id}: missing rigid detail for bake"))?;
        let base = scene.anchor(&format!(
            "{}.surface({},{})",
            mount.cover, mount.at.x, mount.at.y
        ))?;
        let material = &asset.materials[&source.material];
        if material.transmission > 0. {
            return Err(format!(
                "E423 {id}: cannot bake a transmissive insert into an opaque floor"
            ));
        }
        let points: Vec<_> = source
            .mesh
            .points
            .iter()
            .map(|&p| base.q.conjugate() * (source.frame.point(p) - base.p))
            .collect();
        let mut triangles: Vec<_> = source
            .mesh
            .triangles
            .iter()
            .enumerate()
            .map(|(i, t)| (i, t.map(|k| points[k])))
            .collect();
        let tree = Node::new(&mut triangles, 0, |t| t.1);
        Ok(Self {
            source,
            material,
            maps: &scene.textures[&source.material],
            base,
            tree,
            triangles,
        })
    }

    fn trace(&self, node: &Node, p: Vec2, hit: &mut Hit) {
        if node.hi.y <= hit.y || p.cmplt(node.lo.xz()).any() || p.cmpgt(node.hi.xz()).any() {
            return;
        }
        if let Some(children) = node.split.as_ref() {
            for child in children.iter() {
                self.trace(child, p, hit);
            }
            return;
        }
        for &(i, tri) in &self.triangles[node.range.clone()] {
            let Some(weights) = bary(tri.map(|q| q.xz()), p) else {
                continue;
            };
            let y = interpolate(tri.map(|q| q.y), weights);
            if y <= hit.y {
                continue;
            }
            let uv = interpolate(self.source.mesh.uv[i], weights);
            if self
                .material
                .alpha_cutoff
                .is_some_and(|cut| self.maps.base(uv).w < cut)
            {
                continue;
            }
            *hit = Hit {
                y,
                face: i,
                uv,
                weights,
            };
        }
    }

    fn sample(&self, pos: Vec3, n: Vec3, tangent: Vec4, texel: &mut Subpixel) -> bool {
        let local = self.base.q.conjugate() * (pos - self.base.p);
        let alignment = self.base.normal().dot(n);
        if alignment <= 0. {
            return false;
        }
        let mut hit = Hit {
            y: local.y,
            face: usize::MAX,
            uv: Vec2::ZERO,
            weights: Vec3::ZERO,
        };
        self.trace(&self.tree, local.xz(), &mut hit);
        if hit.face == usize::MAX {
            return false;
        }
        let depth = (hit.y - local.y) * alignment;
        if depth <= texel.depth {
            return true;
        }
        let mesh = &self.source.mesh;
        let q = self.source.frame.q;
        let mat = self.material;
        let ns = mesh.normals[hit.face];
        let normal = interpolate(ns, hit.weights).normalize_or_zero();
        let tint = interpolate(ns.map(|v| dust(q * v, mat.dust)), hit.weights);
        let detail = q * self.maps.perturb(
            hit.uv,
            normal,
            interpolate(mesh.tangents[hit.face], hit.weights),
            mat.normal_scale,
        );
        let axis = tangent.truncate();
        let t = (axis - n * n.dot(axis)).normalize_or_zero();
        let b = n.cross(t) * tangent.w.signum();
        let mapped = Vec3::new(t.dot(detail), b.dot(detail), n.dot(detail).max(0.001)).normalize();
        let mut data = self.maps.data(hit.uv);
        data.x = 1. + mat.ao_strength * (data.x - 1.);
        let [a, b, c] = mesh.triangles[hit.face].map(|i| mesh.points[i]);
        *texel = Subpixel {
            depth,
            color: (self.maps.base(hit.uv).truncate() * tint).extend(1.),
            orm: data,
            emission: self.maps.glow(hit.uv),
            normal: mapped,
            position: pos + self.base.normal() * (hit.y - local.y),
            geometric_normal: q * (b - a).cross(c - a).normalize_or_zero(),
        };
        true
    }
}

// Tiled or rotated materials may use UVs well outside [0,1]. Project onto
// one unique chart for the bake and invert it to sample the original maps.
// Positive remapping along each UV axis leaves the tangent basis intact.
#[derive(Clone, Copy)]
struct Transform {
    scale: Vec2,
    offset: Vec2,
}
impl Transform {
    fn map(self, uv: Vec2) -> Vec2 {
        uv * self.scale + self.offset
    }
    fn source(self, uv: Vec2) -> Vec2 {
        (uv - self.offset) / self.scale
    }
}

#[derive(Clone, Copy)]
struct Chart {
    skin: Transform,
    rest: Option<(f32, Transform)>,
}

impl Chart {
    fn new(floor: &Instance, original: &Textures, width: usize) -> Self {
        if original.tile.is_none() && original.orientation == 0. {
            return Self {
                skin: Transform {
                    scale: Vec2::ONE,
                    offset: Vec2::ZERO,
                },
                rest: None,
            };
        }
        // Keep long sweep coordinates from shrinking the receiver footprint.
        // Reserve a strip for the hidden back and walls, separated by a gutter.
        let margin = original.margin;
        let extent = Vec2::ONE - 2. * margin;
        let split = margin.x + 0.8 * extent.x;
        let pad = (1. / width as f32).min(extent.x * 0.05);
        let mut front = vec![false; floor.mesh.uv.len()];
        for &(i, _) in &floor.mesh.skin {
            front[i] = true;
        }
        let fit = |skin, left, right| {
            let mut lo = Vec2::splat(f32::INFINITY);
            let mut hi = -lo;
            for (i, tri) in floor.mesh.uv.iter().enumerate() {
                if front[i] == skin {
                    for &uv in tri {
                        lo = lo.min(uv);
                        hi = hi.max(uv);
                    }
                }
            }
            let scale = Vec2::new(right - left, extent.y) / (hi - lo);
            Transform {
                scale,
                offset: Vec2::new(left, margin.y) - lo * scale,
            }
        };
        Self {
            skin: fit(true, margin.x, split - pad),
            rest: Some((split, fit(false, split + pad, 1. - margin.x))),
        }
    }

    fn source(self, uv: Vec2) -> Vec2 {
        if let Some((split, transform)) = self.rest
            && uv.x >= split
        {
            return transform.source(uv);
        }
        self.skin.source(uv)
    }

    fn apply(self, mesh: &mut Arc<crate::Mesh>) {
        if let Some((_, other)) = self.rest {
            let mesh = Arc::make_mut(mesh);
            let mut charts = vec![other; mesh.uv.len()];
            for &(i, _) in &mesh.skin {
                charts[i] = self.skin;
            }
            for (tri, transform) in mesh.uv.iter_mut().zip(charts) {
                *tri = tri.map(|uv| transform.map(uv));
            }
        }
    }
}

struct Receiver<'a> {
    chart: Chart,
    floor: &'a Instance,
    original: &'a Textures,
    width: usize,
    height: usize,
    grid: usize,
    radius: f32,
}

impl Receiver<'_> {
    // Use row bands so a 4x4 grid never needs a 16x larger map in memory.
    // Composite all mounts before resolving each sample. A foreground detail
    // can occlude another detail over just a fraction of a texel.
    fn raster(&self, projections: &[Projection<'_>]) -> (Vec<Texel>, Vec<usize>) {
        let samples = self.grid * self.grid;
        let width = self.width * self.grid;
        let size = Vec2::new(width as f32, (self.height * self.grid) as f32);
        let rows = (131072 / (samples * self.width)).max(1);
        let mut pixels = Vec::with_capacity(self.width * self.height);
        let mut hits = vec![0; projections.len()];
        let m = &self.floor.mesh;
        for start in (0..self.height).step_by(rows) {
            let end = (start + rows).min(self.height);
            let mut band = vec![Subpixel::default(); (end - start) * self.width * samples];
            for (i, chunk) in band.chunks_exact_mut(samples).enumerate() {
                let uv = (Vec2::new((i % self.width) as f32, (start + i / self.width) as f32)
                    + 0.5)
                    * self.grid as f32
                    / size;
                // Keep original receiver texels sharp outside the projected footprint.
                chunk.fill(Subpixel::background(self.original, self.chart.source(uv)));
            }
            for &(i, _) in &m.skin {
                let tri = m.uv[i].map(|uv| self.chart.skin.map(uv) * size - 0.5);
                let [a, b, c] = tri;
                let lo = a
                    .min(b)
                    .min(c)
                    .ceil()
                    .max(Vec2::new(0., (start * self.grid) as f32))
                    .as_uvec2();
                let hi = a
                    .max(b)
                    .max(c)
                    .floor()
                    .min(Vec2::new(width as f32, (end * self.grid) as f32) - 1.)
                    .as_uvec2();
                if lo.cmpgt(hi).any() {
                    continue;
                }
                let pos = m.triangles[i].map(|k| self.floor.frame.point(m.points[k]));
                let active: Vec<_> = projections
                    .iter()
                    .enumerate()
                    .filter(|(_, projection)| {
                        let [a, b, c] = pos.map(|p| {
                            (projection.base.q.conjugate() * (p - projection.base.p)).xz()
                        });
                        !a.min(b)
                            .min(c)
                            .cmpgt(projection.tree.hi.xz() + self.radius)
                            .any()
                            && !a
                                .max(b)
                                .max(c)
                                .cmplt(projection.tree.lo.xz() - self.radius)
                                .any()
                    })
                    .collect();
                if active.is_empty() {
                    continue;
                }
                for y in lo.y as usize..=hi.y as usize {
                    for x in lo.x as usize..=hi.x as usize {
                        let Some(w) = bary(tri, Vec2::new(x as f32, y as f32)) else {
                            continue;
                        };
                        let pixel = (y / self.grid - start) * self.width + x / self.grid;
                        let sub = (y % self.grid) * self.grid + x % self.grid;
                        let sample = &mut band[pixel * samples + sub];
                        if sample.geometric_normal != Vec3::ZERO {
                            continue;
                        }
                        let n =
                            self.floor.frame.q * interpolate(m.normals[i], w).normalize_or_zero();
                        let t = interpolate(m.tangents[i], w);
                        let tangent = (self.floor.frame.q * t.truncate()).extend(t.w);
                        let p = interpolate(pos, w);
                        sample.position = p;
                        sample.geometric_normal = n;
                        for &(j, projection) in &active {
                            hits[j] += usize::from(projection.sample(p, n, tangent, sample));
                        }
                    }
                }
            }
            if self.radius > 0. {
                band.par_iter_mut().enumerate().for_each(|(i, s)| {
                    s.orm.x *= occlusion::visibility(
                        projections,
                        s.position,
                        s.geometric_normal,
                        self.radius,
                        start * self.width * samples + i,
                    );
                });
            }
            pixels.extend(band.chunks_exact(samples).map(resolve));
        }
        (pixels, hits)
    }
}

// The ordinary mesh cache holds the unbaked floor. Keep the final chart,
// textures and report together so a hit never applies the UV transform twice.
struct Baked {
    contributors: Vec<String>,
    mesh: Arc<crate::Mesh>,
    maps: Arc<Textures>,
    check: serde_json::Value,
}

#[derive(Default)]
pub(crate) struct Cache {
    floors: BTreeMap<String, Baked>,
    pub(crate) reused: usize,
}

pub(crate) fn bake_mounts(
    asset: &Asset,
    scene: &mut Scene,
    mut cache: Option<(&BTreeSet<String>, &mut Cache)>,
) -> Result<()> {
    let mut previous = cache
        .as_mut()
        .map(|(_, c)| {
            c.reused = 0;
            std::mem::take(&mut c.floors)
        })
        .unwrap_or_default();
    let mut groups = BTreeMap::<String, Vec<(&str, &Mount)>>::new();
    for p in &asset.parts {
        if let Some(mount) = p.behind.as_ref().filter(|m| m.bake) {
            let name = mount
                .cover
                .strip_suffix("_cover")
                .ok_or("E423 bake needs a generated cover")?;
            groups
                .entry(format!("{name}_floor"))
                .or_default()
                .push((&p.id, mount));
        }
    }
    for (name, mounts) in groups {
        let floor = scene
            .parts
            .get(&name)
            .filter(|p| {
                p.parent == scene.parts[&mounts[0].1.cover].parent && !p.mesh.skin.is_empty()
            })
            .ok_or_else(|| {
                format!("E423 bake requires a generated floor '{name}' behind the cover")
            })?;
        let key = &floor.material;
        let mat = &asset.materials[key];
        if scene.parts.values().filter(|p| p.material == *key).count() != 1 {
            return Err(format!(
                "E423 '{name}': floor material '{key}' is shared. Assign a unique floor or baked material"
            ));
        }
        if mat.transmission > 0.
            || mat.normal_scale != 1.
            || mat.ao_strength != 1.
            || mat.dust != 0.
        {
            return Err(format!(
                "E423 '{name}': bake needs an opaque floor with normal_scale=1, ao_strength=1 and dust=0"
            ));
        }
        let original = &scene.textures[key];
        let (width, height) = [
            &original.albedo,
            &original.normal,
            &original.orm,
            &original.emissive,
        ]
        .into_iter()
        .flatten()
        .map(|img| (img.width, img.height))
        .max_by_key(|(w, h)| w * h)
        .unwrap_or((mat.resolution, mat.resolution));
        let samples = mounts
            .iter()
            .filter_map(|(_, m)| m.samples)
            .max()
            .unwrap_or(1);
        let radius = mounts
            .iter()
            .filter_map(|(_, m)| m.ao_radius)
            .fold(0., f32::max);
        if mounts.iter().any(|(_, m)| {
            m.samples.is_some_and(|s| s != samples) || m.ao_radius.is_some_and(|r| r != radius)
        }) {
            return Err(format!(
                "E423 '{name}': specify one samples and ao_radius setting per receiver"
            ));
        }
        let mut parts = vec![];
        let mut source_triangles = BTreeMap::new();
        for &(id, _) in &mounts {
            if let Some(check) = scene.checks.iter_mut().find(|c| c["part"] == id) {
                check["stage"] = json!("before_bake");
            }
            parts.push(id);
        }
        // Re-run group-level validation above even on a hit. Unrelated new
        // parts can invalidate a receiver by sharing its material. Compare the
        // ordered group too, since a removed detail has no dirty ID.
        if let Some((clean, cache)) = cache.as_mut()
            && clean.contains(&name)
            && mounts
                .iter()
                .all(|(id, m)| clean.contains(*id) && clean.contains(&m.cover))
            && let Some(entry) = previous.remove(&name)
            && entry.contributors == parts
        {
            scene.textures.insert(key.clone(), entry.maps.clone());
            scene.parts.get_mut(&name).unwrap().mesh = entry.mesh.clone();
            scene.checks.push(entry.check.clone());
            cache.reused += 1;
            cache.floors.insert(name, entry);
            continue;
        }
        let projections = mounts
            .iter()
            .map(|(id, mount)| Projection::new(asset, scene, id, mount))
            .collect::<Result<Vec<_>>>()?;
        let chart = Chart::new(floor, original, width);
        let receiver = Receiver {
            chart,
            floor,
            original,
            width,
            height,
            radius,
            grid: match samples {
                1 => 1,
                4 => 2,
                16 => 4,
                _ => return Err("E423 use 1, 4 or 16 samples".into()),
            },
        };
        let (pixels, hits) = receiver.raster(&projections);
        for ((&id, projection), count) in parts.iter().zip(&projections).zip(hits) {
            source_triangles.insert(id, projection.triangles.len());
            if count == 0 {
                return Err(format!(
                    "E423 {id}: no texels projected onto '{name}'. Increase floor resolution or samples, or move the mount in front of the floor"
                ));
            }
        }
        let image = |channel: fn(&Texel) -> [u8; 4]| {
            Some(Image::new(
                width,
                height,
                pixels.iter().map(channel).collect(),
            ))
        };
        let remap = |map: &Image| {
            let size = Vec2::new(map.width as f32, map.height as f32);
            Image::new(
                map.width,
                map.height,
                (0..map.width * map.height)
                    .map(|i| {
                        let uv = (Vec2::new((i % map.width) as f32, (i / map.width) as f32) + 0.5)
                            / size;
                        map.sample(chart.source(uv), false).to_array().map(byte)
                    })
                    .collect(),
            )
        };
        let baked = Textures {
            ink: None,
            weathered: original.weathered,
            dust: 0.,
            color: Vec3::ONE,
            rough: 1.,
            metal: 1.,
            emission: Vec3::ONE,
            occlusion: true,
            margin: original.margin,
            coat_normal: original.coat_normal.as_ref().map(remap),
            coat: original.coat.as_ref().map(remap),
            tile: None,
            orientation: 0.,
            albedo: image(|p| p.color),
            normal: image(|p| p.normal),
            orm: image(|p| p.orm),
            emissive: image(|p| p.emission),
        };
        let count = pixels.iter().filter(|p| p.depth > 0.).count();
        let check = json!({
            "baked_into":name, "parts":parts, "size":[width,height],
            "covered_texels":count, "source_triangles": source_triangles,
            "samples_per_texel":samples, "ao_radius_mm":1000.*radius,
            "ao_rays_per_sample":if radius > 0. { occlusion::RAYS } else { 0 },
            "method":"floor UV projection along cover mounting axes"
        });
        let maps = Arc::new(baked);
        scene.textures.insert(key.clone(), maps.clone());
        let mesh = &mut scene.parts.get_mut(&name).unwrap().mesh;
        chart.apply(mesh);
        if let Some((_, cache)) = cache.as_mut() {
            cache.floors.insert(
                name,
                Baked {
                    contributors: parts.into_iter().map(str::to_owned).collect(),
                    mesh: mesh.clone(),
                    maps,
                    check: check.clone(),
                },
            );
        }
        scene.checks.push(check);
    }
    Ok(())
}
