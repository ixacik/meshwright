//! Bake geometry-dependent weathering into ordinary texture maps. Keep the
//! original tangent frame, so source normal maps and anisotropy still follow
//! the authored grain after the coordinates are packed.
use super::spatial::{Climate, Surface, Tiles};
use super::*;
use crate::{Mesh, Scene, contact::Node, spec::Asset};
use std::{collections::HashMap, sync::Arc};

struct Edge {
    a: Vec3,
    direction: Vec3,
    length: f32,
    turn: Vec2,
}

struct Creases {
    tree: Node,
    edges: Vec<Edge>,
}

impl Creases {
    fn new(mesh: &Mesh) -> Self {
        let mut pending = HashMap::new();
        let mut edges = Vec::new();
        for tri in &mesh.triangles {
            let [a, b, c] = tri.map(|i| mesh.points[i]);
            let normal = (b - a).cross(c - a).normalize();
            for i in 0..3 {
                let (u, v) = (tri[i], tri[(i + 1) % 3]);
                let Some(other) = pending.remove(&(v, u)) else {
                    pending.insert((u, v), normal);
                    continue;
                };
                let delta = mesh.points[v] - mesh.points[u];
                let length = delta.length();
                let direction = delta / length;
                // Winding, independent of the shading split, distinguishes
                // convex ridges from concave valleys. Ignore flat diagonals.
                let angle = normal.cross(other).dot(direction).atan2(normal.dot(other));
                if angle.abs() > 0.0005 {
                    edges.push(Edge {
                        a: mesh.points[u],
                        direction,
                        length,
                        turn: Vec2::new(angle.max(0.), (-angle).max(0.)),
                    });
                }
            }
        }
        let tree = Node::new(&mut edges, 0, |e| {
            [
                e.a,
                e.a + e.direction * e.length,
                e.a + e.direction * e.length * 0.5,
            ]
        });
        Self { tree, edges }
    }

    // Integrate signed turn over a spherical footprint. Dividing by the
    // diameter makes subdivision of the same straight edge immaterial.
    fn sample(&self, node: &Node, p: Vec3, r: f32) -> Vec2 {
        let r2 = r * r;
        if self.edges.is_empty() || p.distance_squared(p.clamp(node.lo, node.hi)) >= r2 {
            return Vec2::ZERO;
        }
        if let Some(children) = &node.split {
            return self.sample(&children[0], p, r) + self.sample(&children[1], p, r);
        }
        let mut total = Vec2::ZERO;
        for e in &self.edges[node.range.clone()] {
            let along = (p - e.a).dot(e.direction);
            let d2 = p.distance_squared(e.a + along * e.direction);
            if d2 >= r2 {
                continue;
            }
            let dx = (r2 - d2).sqrt();
            let overlap = ((along + dx).min(e.length) - (along - dx).max(0.)).max(0.);
            total += e.turn * (overlap * (1. - d2 / r2));
        }
        total
    }

    fn coverage(&self, p: Vec3, r: f32, seed: u32) -> Vec2 {
        let turn = self.sample(&self.tree, p, r) / (std::f32::consts::PI * r);
        if turn == Vec2::ZERO {
            return turn;
        }
        let q = Vec2::new(p.x + p.z * 0.61, p.y - p.z * 0.79) / (r * 31.);
        let noise = |k| periodic(q.fract_gl(), k, k, seed);
        let fade = noise(9) * 0.43 + noise(47) * 0.35 + noise(99) * 0.22;
        (turn * (0.25 + 1.53 * fade)).min(Vec2::ONE)
    }
}

#[derive(Clone, Copy, Default)]
struct Sample {
    uv: Vec2,
    effects: Vec2,
    climate: Climate,
}

// Find source coordinates at texel centres. Rasterize one cell at a time
// to bound working memory even when a material appears on many small parts.
fn raster(
    mesh: &Mesh,
    atlas: &[[Vec2; 3]],
    size: usize,
    surface: &Surface<'_>,
) -> Result<Vec<Sample>> {
    let m = surface.material;
    let mut hits = vec![None; size * size];
    let mut budget = 32_000_000 + size * size * 20;
    for (i, t) in atlas.iter().enumerate() {
        let [a, b, c] = t.map(|p| p * size as f32 - 0.5);
        let (u, v) = (b - a, c - a);
        let det = u.perp_dot(v);
        if det == 0. || !det.is_finite() {
            return Err(format!(
                "collapsed atlas triangle {i}. Increase resolution or split the weathered material"
            ));
        }
        let lo = a.min(b).min(c).ceil().max(Vec2::ZERO).as_uvec2();
        let hi = a
            .max(b)
            .max(c)
            .floor()
            .min(Vec2::splat((size - 1) as f32))
            .as_uvec2();
        let work =
            (hi.x + 1).saturating_sub(lo.x) as usize * (hi.y + 1).saturating_sub(lo.y) as usize;
        budget = budget.checked_sub(work).ok_or(
            "weather atlas exceeds raster budget. Reduce resolution or simplify the shape",
        )?;
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let d = Vec2::new(x as f32, y as f32) - a;
                let b = d.perp_dot(v) / det;
                let c = u.perp_dot(d) / det;
                if b.min(c).min(1. - b - c) >= -1e-5 {
                    hits[y as usize * size + x as usize] = Some((i, b, c));
                }
            }
        }
    }
    let creases = m.weather_edges().then(|| Creases::new(mesh));
    let [lo, hi] = mesh.bounds();
    let radius = m.wear_width.unwrap_or((hi - lo).max_element() * 0.023);
    let mut pixels: Vec<_> = hits
        .par_iter()
        .map(|hit| {
            let Some((i, b, c)) = *hit else {
                return Sample::default();
            };
            let [p, q, r] = mesh.triangles[i].map(|j| mesh.points[j]);
            let [x, y, z] = mesh.uv[i];
            let a = 1. - b - c;
            let pos = a * p + b * q + c * r;
            Sample {
                uv: a * x + b * y + c * z + surface.offset,
                effects: creases
                    .as_ref()
                    .map_or(Vec2::ZERO, |creases| creases.coverage(pos, radius, m.seed)),
                climate: surface.evaluate(pos, (q - p).cross(r - p).normalize_or_zero()),
            }
        })
        .collect();
    // Extend neighbouring texels over empty gutters for bilinear sampling.
    // Flooding also avoids black fringes when charts shrink through mip levels.
    let mut queue = std::collections::VecDeque::new();
    for (i, h) in hits.iter().enumerate() {
        if h.is_some() {
            queue.push_back(i);
        }
    }
    if queue.is_empty() {
        return Err("no covered weather texels. Increase resolution".into());
    }
    while let Some(i) = queue.pop_front() {
        let mut fill = |j: usize| {
            if hits[j].is_none() {
                hits[j] = hits[i];
                pixels[j] = pixels[i];
                queue.push_back(j);
            }
        };
        if i % size != 0 {
            fill(i - 1);
        }
        if i % size != size - 1 {
            fill(i + 1);
        }
        if i >= size {
            fill(i - size);
        }
        if i + size < size * size {
            fill(i + size);
        }
    }
    Ok(pixels)
}

fn bake(t: &Textures, m: &Material, samples: &[Sample]) -> Textures {
    let size = m.resolution;
    let wood = m.finish.organic();
    let substrate = m.exposed_color.as_deref().map(crate::spec::hex_linear);
    let oxide_tint = m
        .oxidation_tint
        .as_deref()
        .map(crate::spec::hex_linear)
        .unwrap_or(Vec3::new(0.145, 0.038, 0.009));
    let sediment = crate::spec::hex_linear(m.runoff_tint.as_deref().unwrap_or("#433427"));
    let metal = m.exposed_metallic.unwrap_or(if wood { 0. } else { 0.95 });
    let rough = m
        .exposed_roughness
        .unwrap_or(if wood { 0.66 } else { 0.23 });
    let mut albedo = vec![[255; 4]; size * size];
    let mut orm = albedo.clone();
    let mut coat = albedo.clone();
    albedo
        .par_iter_mut()
        .zip(&mut orm)
        .zip(&mut coat)
        .zip(samples)
        .for_each(|(((a, o), c), sample)| {
            let Sample {
                uv,
                effects,
                climate,
            } = *sample;
            let Climate {
                tone,
                exposure,
                stain,
                oxide,
            } = climate;
            let tiles = Tiles::new(uv, m);
            let wear = m.edge_wear * effects.x;
            let grime = m.cavity_dirt * effects.y;
            let rgba = tiles.mix(|p| t.base(p));
            let mut data = tiles.mix(|p| t.data(p));
            let base = rgba.truncate().lerp(oxide_tint, oxide);
            data = data.lerp(Vec3::new(data.x * 0.83, 0.81, 0.035), oxide);
            let bare = substrate.unwrap_or_else(|| {
                if wood {
                    base * 1.35 + Vec3::new(0.093, 0.041, 0.02)
                } else {
                    Vec3::new(0.49, 0.51, 0.53)
                }
            });
            let colour = base
                .lerp(bare, wear)
                .lerp(Vec3::new(0.021, 0.013, 0.008), grime)
                * (1. + tone)
                * (1. - 0.45 * exposure);
            let colour = colour.lerp(sediment, stain);
            data.y += 0.24 * (exposure - tone);
            let [r, g, b] = colour.to_array().map(|x| byte(srgb(x)));
            *a = [r, g, b, byte(rgba.w)];
            *o = data
                .lerp(Vec3::new(data.x, rough, metal), wear)
                .lerp(Vec3::new(data.x * 0.36, 0.91, 0.), grime)
                .lerp(Vec3::new(data.x, 0.82, 0.), stain)
                .extend(1.)
                .to_array()
                .map(byte);
            let layer = tiles.mix(|p| t.coat_at(p, m));
            *c = [
                byte(layer.x / m.clearcoat.max(f32::MIN_POSITIVE) * (1. - wear) * (1. - grime)),
                byte(layer.y),
                0,
                255,
            ];
        });
    let image = |px| Image::new(size, size, px);
    let repack = |map: &Image, normal: bool| {
        image(
            samples
                .par_iter()
                .map(|s| {
                    let tiles = Tiles::new(s.uv, m);
                    let mut pixel = tiles.mix(|p| map.sample(p, !normal && m.stochastic_tile));
                    if m.stochastic_tile {
                        let v = pixel.truncate();
                        let rgb = if normal {
                            (v * 2. - 1.).try_normalize().unwrap_or(Vec3::Z) * 0.5 + 0.5
                        } else {
                            Vec3::from_array(v.to_array().map(srgb))
                        };
                        pixel = rgb.extend(pixel.w);
                    }
                    pixel.to_array().map(byte)
                })
                .collect(),
        )
    };
    Textures {
        color: Vec3::ONE,
        rough: 1.,
        metal: 1.,
        occlusion: true,
        albedo: Some(image(albedo)),
        orm: Some(image(orm)),
        normal: t.normal.as_ref().map(|map| repack(map, true)),
        coat_normal: t.coat_normal.as_ref().map(|map| repack(map, true)),
        coat: (m.clearcoat > 0.).then(|| image(coat)),
        emissive: t.emissive.as_ref().map(|map| repack(map, false)),
        ink: None,
        ..*t
    }
}

pub(crate) fn apply(scene: &mut Scene, asset: &Asset) -> Result<()> {
    let rain = scene
        .textures
        .keys()
        .any(|key| asset.materials[key].rain_effects())
        .then(|| spatial::Rain::new(scene));
    for (key, t) in &mut scene.textures {
        let m = &asset.materials[key];
        if !m.weathered() {
            continue;
        }
        let mut slots = HashMap::new();
        let mut sources = vec![];
        let mut assignments = Vec::new();
        for (id, part) in scene.parts.iter().filter(|(_, p)| p.material == *key) {
            // Assembly-space shading cannot share an atlas cell between copies.
            let shared = (!m.spatial())
                .then(|| slots.get(&Arc::as_ptr(&part.mesh)).copied())
                .flatten();
            let slot = shared.unwrap_or_else(|| {
                let slot = sources.len();
                slots.insert(Arc::as_ptr(&part.mesh), slot);
                sources.push((
                    id.clone(),
                    part.mesh.clone(),
                    Surface::new(m, id, part, rain.as_ref()),
                ));
                slot
            });
            assignments.push(slot);
        }
        if sources.is_empty() {
            continue;
        }
        let error = |s: String| format!("E314 material '{key}': {s}");
        let grid = (sources.len() as f32).sqrt().ceil() as usize;
        let size = m.resolution / grid;
        if size < 16 {
            return Err(error(
                "too many meshes for this weather atlas. Raise resolution or split the material"
                    .into(),
            ));
        }
        // A single full-resolution cell can go straight into the baker.
        // Avoid a second 128 MiB sample buffer at 2048².
        let mut samples = if grid == 1 {
            Vec::new()
        } else {
            vec![Sample::default(); m.resolution * m.resolution]
        };
        let mut meshes = Vec::new();
        for (i, (id, source, surface)) in sources.iter().enumerate() {
            let error = |s: String| {
                error(format!(
                    "'{id}' ({size}px cell, {} cells in {}px): {s}",
                    sources.len(),
                    m.resolution
                ))
            };
            if source.charts.len() != source.triangles.len()
                || source.wrapped.len() != source.triangles.len()
            {
                return Err(error(
                    "weathering requires the same atlas settings on reflected originals".into(),
                ));
            }
            let atlas = source.atlas(size).map_err(error)?;
            let cell = raster(source, &atlas, size, surface).map_err(error)?;
            let (x, y) = (i % grid * size, i / grid * size);
            if grid == 1 {
                samples = cell;
            } else {
                for (j, row) in cell.chunks_exact(size).enumerate() {
                    let dst = (y + j) * m.resolution + x;
                    samples[dst..dst + size].copy_from_slice(row);
                }
            }
            let mut mesh = (**source).clone();
            mesh.charts.clear();
            mesh.wrapped = mesh.uv;
            let corner = Vec2::new(x as f32, y as f32);
            mesh.uv = atlas
                .into_iter()
                .map(|tri| tri.map(|p| (corner + p * size as f32) / m.resolution as f32))
                .collect();
            meshes.push(Arc::new(mesh));
        }
        for (part, slot) in scene
            .parts
            .values_mut()
            .filter(|p| p.material == *key)
            .zip(assignments)
        {
            part.mesh = meshes[slot].clone();
        }
        *t = Arc::new(bake(t, m, &samples));
    }
    for (id, p) in &mut scene.parts {
        let m = &asset.materials[&p.material];
        if m.instance_phase > 0. && !m.weathered() {
            let phase = spatial::phase(id, m);
            for p in Arc::make_mut(&mut p.mesh).uv.iter_mut().flatten() {
                *p += phase;
            }
        }
        if m.instance_hue > 0. || m.instance_value > 0. {
            Arc::make_mut(&mut p.mesh).instance_tint = Some(spatial::tint(id, m));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{compile, export, parse};
    use serde_json::json;
    #[test]
    fn convex_and_reentrant_edges_drive_distinct_layers() {
        let a=parse(r##"asset Test:
    a = material("#224466",0.48,edge_wear=1,cavity_dirt=1,clearcoat=0.8,wear_width=0.08,resolution=256)
    body = plate([1,1,0],0.3,[[[0,0],[0.4,0.4,0],0.15,0]]).material(a)
"##).unwrap();
        let scene = compile(&a, 0).unwrap();
        let mesh = &scene.parts["body"].mesh;
        let c = Creases::new(mesh);
        let edge = c.coverage(Vec3::new(0.5, 0.3, 0.), 0.05, 0);
        let cavity = c.coverage(Vec3::new(0.2, 0.15, 0.), 0.05, 0);
        assert!(edge.x > 0.15 && edge.y == 0., "{edge}");
        assert!(cavity.y > 0.15 && cavity.x == 0., "{cavity}");
        assert_eq!(c.coverage(Vec3::new(0., 0.15, 0.), 0.05, 0), Vec2::ZERO);
        let maps = &scene.textures["a"];
        let orm = &maps.orm.as_ref().unwrap().pixels;
        assert!(orm.iter().any(|o| o[2] > 100 && o[1] < 94));
        assert!(orm.iter().any(|o| o[0] < 155 && o[1] > 160));
        assert!(
            maps.coat
                .as_ref()
                .unwrap()
                .pixels
                .iter()
                .any(|o| o[0] < 150)
        );
    }
    #[test]
    fn wear_is_per_mesh_deterministic_and_lod_safe() {
        let a=parse(r##"asset Test:
    a = material("#89482C",0.58,finish="oak",edge_wear=0.94,cavity_dirt=0.8,clearcoat=0.78,coat_variation=0.62,variation=0.5,tile=[0.35,0.2],resolution=256)
    body = box(1,1,1,0.1).material(a).uv("box")
    pin = cylinder(0.12,0.48,0.012).material(a).radial(4,0.8)
    band = ring(0.2,0.25,0.09,0.01).material(a)
    globe = ellipsoid([0.25,0.2,0.18]).material(a)
"##).unwrap();
        let mut cache = crate::CompileCache::default();
        for level in 0..=2 {
            let mut scene = cache.compile(&a, level).unwrap();
            let warm = cache.compile(&a, level).unwrap();
            assert!(Arc::ptr_eq(
                &scene.parts["pin[0]"].mesh,
                &scene.parts["pin[1]"].mesh
            ));
            assert_eq!(
                scene.textures["a"].albedo.as_ref().unwrap().rgba(),
                warm.textures["a"].albedo.as_ref().unwrap().rgba()
            );
            scene.reduce_textures(level).unwrap();
            assert_eq!(
                scene.textures["a"].coat.as_ref().unwrap().width,
                256 >> level
            );
            let bytes = export::glb(&a, &scene).unwrap();
            let end = 20 + u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
            let doc: serde_json::Value = serde_json::from_slice(&bytes[20..end]).unwrap();
            let coat = &doc["materials"][0]["extensions"]["KHR_materials_clearcoat"];
            assert!(coat["clearcoatTexture"]["index"].is_number());
            assert_eq!(
                coat["clearcoatTexture"]["index"],
                coat["clearcoatRoughnessTexture"]["index"]
            );
            assert_eq!(coat["clearcoatRoughnessFactor"].as_f64(), Some(1.));
        }
    }
    #[test]
    fn json_and_mesh_match_for_layered_finishes() {
        let src = r##"asset Test:
    a = material("#844527",0.55,finish="walnut",tile=[1,1],resolution=128,
        variation=0.55,clearcoat=0.6,coat_variation=0.52,edge_wear=0.83,wear_width=0.15,
        scratches=[10,0.27,0.025,0.003],scratch_roughness=0.81,scratch_angle=91deg,scratch_spread=31deg)
    body = box(1,1,1).material(a)
"##;
        let doc = json!({"name":"Test","materials":{"a":{"color":"#844527","roughness":0.55,"finish":"walnut",
            "tile":[1,1],"resolution":128,"variation":0.55,"clearcoat":0.6,"coat_variation":0.52,"edge_wear":0.83,
            "wear_width":0.15,"scratches":[10,0.27,0.025,0.003],"scratch_roughness":0.81,"scratch_angle":91,"scratch_spread":31}},
            "parts":[{"id":"body","material":"a","form":{"box":{"width":1,"height":1,"depth":1}}}]});
        let maps = |text: &str| {
            let a = parse(text).unwrap();
            compile(&a, 0).unwrap().textures.remove("a").unwrap()
        };
        let (a, b) = (maps(src), maps(&doc.to_string()));
        let pixels = |t: &Textures| {
            [&t.coat, &t.coat_normal, &t.albedo, &t.normal, &t.orm]
                .map(|i| i.as_ref().unwrap().rgba().to_vec())
        };
        assert_eq!(pixels(&a), pixels(&b));
        assert!(a.coat.as_ref().unwrap().pixels.iter().any(|p| p[1] > 125));
        assert_ne!(
            a.coat_normal.as_ref().unwrap().rgba(),
            maps(&src.replace("91deg", "0deg"))
                .coat_normal
                .as_ref()
                .unwrap()
                .rgba()
        );
    }
}
