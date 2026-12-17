//! Binary glTF export. Keep the validation mesh welded, splitting only those
//! render vertices which differ in position, normal, or texture coordinates.
use crate::{
    Result, Scene,
    spec::Asset,
    texture::{Image, Textures},
};
use glam::Vec3;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

pub fn png(width: u32, height: u32, data: &[u8]) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut bytes, width, height);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .map_err(|e| e.to_string())?
            .write_image_data(data)
            .map_err(|e| e.to_string())?;
    }
    Ok(bytes)
}
pub(crate) fn dust(n: Vec3, amount: f32) -> Vec3 {
    Vec3::ONE - Vec3::new(0.19, 0.25, 0.33) * amount * n.y.max(0.)
}
fn align(data: &mut Vec<u8>, pad: u8) {
    while !data.len().is_multiple_of(4) {
        data.push(pad)
    }
}
#[derive(Default)]
struct Buffer {
    bytes: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}
impl Buffer {
    fn view(&mut self, bytes: &[u8]) -> usize {
        align(&mut self.bytes, 0);
        self.views
            .push(json!({"buffer":0,"byteOffset":self.bytes.len(),"byteLength":bytes.len()}));
        self.bytes.extend_from_slice(bytes);
        self.views.len() - 1
    }
    fn accessor(&mut self, bytes: &[u8], kind: &str, size: usize) -> usize {
        let view = self.view(bytes);
        self.accessors.push(json!({"bufferView":view,"componentType":if kind=="SCALAR"{5125}else{5126},"count":bytes.len()/4/size,"type":kind}));
        self.accessors.len() - 1
    }
}
fn append(bytes: &mut Vec<u8>, values: impl IntoIterator<Item = f32>) {
    for v in values {
        bytes.extend(v.to_le_bytes())
    }
}

/// Dust is baked into world-up-dependent vertex colors. Two rotated instances
/// may therefore need different stored meshes despite a shared validation mesh.
pub(crate) fn mesh_key(p: &crate::Instance, dust: f32) -> (*const crate::Mesh, &str, glam::IVec3) {
    let up = p.frame.q.conjugate() * Vec3::Y;
    (
        Arc::as_ptr(&p.mesh),
        &p.material,
        (up * 100000. * dust).round().as_ivec3(),
    )
}

pub(crate) fn vertex_key(m: &crate::Mesh, i: usize, j: usize) -> impl Eq + std::hash::Hash + use<> {
    (
        m.triangles[i][j],
        m.lightmap
            .get(i)
            .map(|uv| uv[j].to_array().map(f32::to_bits)),
        m.normals[i][j].to_array().map(f32::to_bits),
        m.uv[i][j].to_array().map(f32::to_bits),
        m.tangents[i][j].to_array().map(f32::to_bits),
    )
}

fn geometry(
    buf: &mut Buffer,
    p: &crate::solve::Instance,
    dust_amount: f32,
    material: usize,
) -> Value {
    let m = &p.mesh;
    let mut verts = HashMap::new();
    let mut baked = vec![];
    let mut rough = vec![];
    let (mut pts, mut ns, mut tex, mut colors, mut idx, mut tangents) =
        (vec![], vec![], vec![], vec![], vec![], vec![]);
    for (i, t) in m.triangles.iter().enumerate() {
        for (j, &k) in t.iter().enumerate() {
            let n = m.normals[i][j];
            let uv = m.uv[i][j];
            let tangent = m.tangents[i][j];
            let light = m.lightmap.get(i).map(|uv| uv[j].to_array());
            let key = vertex_key(m, i, j);
            let index = *verts.entry(key).or_insert_with(|| {
                let index = (pts.len() / 12) as u32;
                append(&mut pts, m.points[k].to_array());
                append(&mut ns, n.to_array());
                append(&mut tex, uv.to_array());
                if let Some(v) = light {
                    append(&mut baked, v)
                }
                append(&mut tangents, tangent.to_array());
                let mut tint = m.instance_tint.unwrap_or(Vec3::ONE);
                if let Some(sample) = m.fields.paint.get(k) {
                    tint *= sample.truncate();
                    if m.fields.rough {
                        append(&mut rough, [sample.w]);
                    }
                }
                append(
                    &mut colors,
                    (tint * dust(p.frame.q * n, dust_amount)).to_array(),
                );
                index
            });
            idx.extend(index.to_le_bytes())
        }
    }
    let pos = buf.accessor(&pts, "VEC3", 3);
    let [lo, hi] = m.bounds();
    buf.accessors[pos]["min"] = json!(lo);
    buf.accessors[pos]["max"] = json!(hi);
    let norm = buf.accessor(&ns, "VEC3", 3);
    let uv = buf.accessor(&tex, "VEC2", 2);
    let tangent = buf.accessor(&tangents, "VEC4", 4);
    let col = buf.accessor(&colors, "VEC3", 3);
    let indices = buf.accessor(&idx, "SCALAR", 1);
    let mut attributes =
        json!({"POSITION":pos,"NORMAL":norm,"TANGENT":tangent,"TEXCOORD_0":uv,"COLOR_0":col});
    if !baked.is_empty() {
        attributes["TEXCOORD_1"] = json!(buf.accessor(&baked, "VEC2", 2))
    }
    if !rough.is_empty() {
        let id = buf.accessor(&rough, "SCALAR", 1);
        buf.accessors[id]["componentType"] = json!(5126);
        attributes["_MW_ROUGH"] = json!(id);
    }

    json!({"attributes":attributes,"indices":indices,"material":material})
}

// Optional extensions keep the opaque metallic-roughness material usable on
// importers without transmission. Share the exact values with materials.json.
fn optics(m: &crate::spec::Material) -> serde_json::Map<String, Value> {
    let mut extensions = serde_json::Map::new();
    if m.clearcoat > 0. {
        extensions.insert(
            "KHR_materials_clearcoat".into(),
            json!({
                "clearcoatFactor":m.clearcoat, "clearcoatRoughnessFactor":m.clearcoat_roughness
            }),
        );
    }
    if m.anisotropy > 0. {
        extensions.insert("KHR_materials_anisotropy".into(),json!({
            "anisotropyStrength":m.anisotropy, "anisotropyRotation":m.anisotropy_rotation.to_radians()
        }));
    }
    if let Some(color) = &m.sheen_color {
        extensions.insert("KHR_materials_sheen".into(),json!({
            "sheenColorFactor":crate::spec::hex_linear(color), "sheenRoughnessFactor":m.sheen_roughness
        }));
    }
    if m.ior != 1.5 || m.transmission > 0. {
        extensions.insert("KHR_materials_ior".into(), json!({"ior":m.ior}));
    }
    if m.transmission > 0. {
        extensions.insert(
            "KHR_materials_transmission".into(),
            json!({"transmissionFactor":m.transmission}),
        );
    }
    if m.thickness > 0. {
        extensions.insert(
            "KHR_materials_volume".into(),
            json!({
                "thicknessFactor":m.thickness,
                "attenuationDistance":m.attenuation_distance.unwrap_or(1.),
                "attenuationColor":m.attenuation_color()
            }),
        );
    }
    extensions
}

// Compare the bytes, not just a digest or a path. Keep sRGB and linear images
// distinct, since a KTX2 encoder must know the transfer function for each.
pub(crate) fn image_key<'a>(label: &str, img: &'a Image) -> (bool, usize, usize, &'a [u8]) {
    (
        matches!(label, "basecolor" | "emissive"),
        img.width,
        img.height,
        img.rgba(),
    )
}

pub(crate) fn channels(t: &Textures) -> impl Iterator<Item = (&'static str, &Image)> {
    [
        ("basecolor", &t.albedo),
        ("normal", &t.normal),
        ("clearcoat_normal", &t.coat_normal),
        ("clearcoat", &t.coat),
        ("orm", &t.orm),
        ("emissive", &t.emissive),
    ]
    .into_iter()
    .filter_map(|(label, image)| Some((label, image.as_ref()?)))
}

pub use crate::texture::finish_report;
pub fn inspect_finish(asset: &Asset, scene: &Scene, material: &str) -> Result<Value> {
    let m = asset.materials.get(material).ok_or("unknown material")?;
    let t = scene
        .textures
        .get(material)
        .ok_or("missing prepared finish")?;
    Ok(finish_report(m, t))
}

fn provenance(m: &crate::spec::Material, t: &crate::texture::Textures) -> Value {
    // Report the dimensions of the maps actually delivered, after packing
    // and mask padding. Avoid embedding local paths in a portable GLB.
    let mut channels = serde_json::Map::new();
    for (name, image, space) in [
        ("basecolor", &t.albedo, "sRGB"),
        ("normal", &t.normal, "linear +Y"),
        ("clearcoat_normal", &t.coat_normal, "linear +Y"),
        ("clearcoat", &t.coat, "linear clearcoat strength/roughness"),
        ("orm", &t.orm, "linear AO/roughness/metallic"),
        ("emissive", &t.emissive, "sRGB"),
    ] {
        if let Some(img) = image {
            channels.insert(
                name.into(),
                json!({"pixels":[img.width,img.height],"encoding":space}),
            );
        }
    }
    let mut defaults = Vec::new();
    if t.albedo.is_none() {
        defaults.push("uniform base colour");
    }
    if t.normal.is_none() {
        defaults.push("geometry normals");
    }
    if t.orm.is_none() {
        defaults.push("uniform roughness and metallic");
    }
    if !t.occlusion {
        defaults.push("no texture occlusion");
    }
    if m.clearcoat > 0. && t.coat_normal.is_none() {
        defaults.push("smooth coat");
    }
    json!({"source":m.source,"author":m.author,"license":m.license,"version":m.version,
        "tile_m":t.tile,"orientation_deg":t.orientation,"finish":finish_report(m,t),"channels":channels,
        "normal_input":m.normal_map.as_ref().map(|_|if m.flip_green {"-Y"}else{"+Y"}),
        "channel_defaults":defaults})
}

/// Export exactly the same images and scalar multipliers as the GLB for
/// engines that build their own materials or use separate texture imports.
pub fn write_textures(asset: &Asset, scene: &Scene, dir: &std::path::Path) -> Result<Value> {
    use std::fs;
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut manifest = serde_json::Map::new();
    let mut images = HashMap::new();
    let mut filenames = BTreeSet::new();
    for (name, t) in &scene.textures {
        if !scene.parts.values().any(|p| p.material == *name) {
            continue;
        }
        let m = &asset.materials[name];
        let mut description = json!({
            "provenance":provenance(m,t),
            "base_color_linear":t.color, "metallic":t.metal,"roughness":t.rough,
            "emissive_linear":t.emission,"normal_scale":m.normal_scale,
            "occlusion_strength":if t.occlusion{m.ao_strength}else{0.},
            "alpha_cutoff":m.alpha_cutoff,"double_sided":m.double_sided,
        });
        let mut extensions = optics(m);
        if t.coat.is_some() {
            extensions
                .get_mut("KHR_materials_clearcoat")
                .ok_or("clearcoat map requires clearcoat")?["clearcoatRoughnessFactor"] = json!(1.);
        }
        if !extensions.is_empty() {
            description["extensions"] = Value::Object(extensions);
            description["fallback"] =
                json!("base metallic-roughness material without optical layers");
        }
        for (label, img) in channels(t) {
            let file = match images.entry(image_key(label, img)) {
                std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::hash_map::Entry::Vacant(e) => {
                    // "red_clearcoat" + "normal" and "red" + "clearcoat_normal"
                    // would overwrite one another in a flat export directory.
                    let mut file = format!("{name}_{label}.png");
                    if !filenames.insert(file.to_ascii_lowercase()) {
                        file = format!("{name}_{label}.{}.png", filenames.len());
                        filenames.insert(file.to_ascii_lowercase());
                    }
                    fs::write(dir.join(&file), img.png()?).map_err(|e| format!("{file}: {e}"))?;
                    e.insert(file)
                }
            };
            description[label] = json!(file);
        }
        if t.coat_normal.is_some() {
            description["clearcoat_normal_scale"] = json!(m.clearcoat_normal_scale);
        }
        manifest.insert(name.clone(), description);
    }
    let file = dir.join("materials.json");
    fs::write(
        &file,
        serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(json!({"ok":true,"manifest":file,"materials":manifest.len(),"images":images.len()}))
}

#[derive(Default)]
struct Clip {
    samplers: Vec<Value>,
    channels: Vec<Value>,
}

impl Clip {
    fn hinge(
        &mut self,
        buf: &mut Buffer,
        h: &crate::articulation::Hinge,
        node: usize,
        translation: Vec3,
        rotation: glam::Quat,
    ) {
        let (mut times, mut translations, mut rotations) = (Vec::new(), Vec::new(), Vec::new());
        for i in 0..h.samples {
            let fraction = i as f32 / (h.samples - 1) as f32;
            let (t, q) = h.pose(translation, rotation, fraction);
            append(&mut times, [fraction * h.duration]);
            append(&mut translations, t.to_array());
            append(&mut rotations, q.to_array());
        }
        let view = buf.view(&times);
        let input = buf.accessors.len();
        buf.accessors.push(json!({"bufferView":view,"componentType":5126,"type":"SCALAR","count":h.samples,"min":[0],"max":[h.duration]}));
        for (path, values, kind, n) in [
            ("rotation", rotations, "VEC4", 4),
            ("translation", translations, "VEC3", 3),
        ] {
            let output = buf.accessor(&values, kind, n);
            let sampler = self.samplers.len();
            self.samplers
                .push(json!({"input":input,"output":output,"interpolation":"LINEAR"}));
            self.channels
                .push(json!({"sampler":sampler,"target":{"node":node,"path":path}}));
        }
    }
}

pub fn glb(asset: &Asset, scene: &Scene) -> Result<Vec<u8>> {
    encode(asset, scene, None)
}

/// Internal live stream only. A weak handle keeps each allocation identity
/// unique without retaining obsolete meshes or maps. References are relative
/// to the preceding successful compiler frame, independent of browser state.
#[derive(Default)]
pub struct LiveEncoder {
    meshes: BTreeMap<String, (std::sync::Weak<crate::Mesh>, glam::IVec3, usize)>,
    images: BTreeMap<String, LiveImages>,
}
struct LiveImages {
    owner: std::sync::Weak<Textures>,
    slots: BTreeMap<&'static str, usize>,
}

impl LiveEncoder {
    fn slots(&self, name: &str, maps: &Arc<Textures>) -> Option<&BTreeMap<&'static str, usize>> {
        let prior = self.images.get(name)?;
        prior
            .owner
            .ptr_eq(&Arc::downgrade(maps))
            .then_some(&prior.slots)
    }

    pub fn frame(&mut self, asset: &Asset, scene: &Scene) -> Result<Vec<u8>> {
        let mut next = Self::default();
        let data = encode(asset, scene, Some((self, &mut next)))?;
        *self = next;
        Ok(data)
    }
}
fn encode(
    asset: &Asset,
    scene: &Scene,
    mut live: Option<(&LiveEncoder, &mut LiveEncoder)>,
) -> Result<Vec<u8>> {
    use rayon::prelude::*;
    let active: BTreeSet<_> = scene.parts.values().map(|p| &p.material).collect();
    // On a geometry-only edit the previous slots already identify all shared
    // images. If a material changed, compare its pixels against unchanged ones too.
    let warm = live.as_ref().is_some_and(|(old, _)| {
        active
            .iter()
            .all(|name| old.slots(name, &scene.textures[*name]).is_some())
    });
    let mut unique = HashMap::new();
    let mut reused = HashMap::new();
    let mut pending = Vec::new();
    let mut buf = Buffer::default();
    let mut mats = Vec::new();
    let mut mat_ids = BTreeMap::new();
    let mut images = Vec::new();
    let mut used = BTreeSet::new();
    for (name, m) in &asset.materials {
        if !active.contains(name) {
            continue;
        }
        mat_ids.insert(name, mats.len());
        let maps = &scene.textures[name];
        let mut mat =
            json!({"name":name,"doubleSided":m.double_sided,"emissiveFactor":maps.emission});
        let mut pbr = json!({"baseColorFactor":maps.color.extend(1.),"metallicFactor":maps.metal,"roughnessFactor":maps.rough});
        let mut ids = BTreeMap::new();
        let old_slots = live.as_ref().and_then(|(old, _)| old.slots(name, maps));
        for (label, img) in channels(maps) {
            let prior = old_slots.map(|slots| slots[label]);
            let id = if let Some(slot) = prior.filter(|_| warm) {
                *reused.entry(slot).or_insert(images.len())
            } else {
                *unique.entry(image_key(label, img)).or_insert(images.len())
            };
            if id == images.len() {
                images.push(json!({"name":format!("{name}_{label}"),"mimeType":"image/png"}));
                pending.push((id, img));
            }
            if let Some(slot) = prior {
                images[id] = json!({"reuse":slot});
            }
            ids.insert(label, id);
        }
        if let Some((_, next)) = live.as_mut() {
            next.images.insert(
                name.clone(),
                LiveImages {
                    owner: Arc::downgrade(maps),
                    slots: ids.clone(),
                },
            );
        }
        if let Some(&id) = ids.get("basecolor") {
            pbr["baseColorTexture"] = json!({"index":id});
        }
        if let Some(&index) = ids.get("orm") {
            pbr["metallicRoughnessTexture"] = json!({"index":index});
            if maps.occlusion {
                mat["occlusionTexture"] = json!({"index":index,"strength":m.ao_strength})
            }
        }
        if let Some(&id) = ids.get("normal") {
            mat["normalTexture"] = json!({"index":id,"scale":m.normal_scale});
        }
        if let Some(&id) = ids.get("emissive") {
            mat["emissiveTexture"] = json!({"index":id});
        }
        if let Some(cutoff) = m.alpha_cutoff {
            mat["alphaMode"] = json!("MASK");
            mat["alphaCutoff"] = json!(cutoff);
        }
        let mut extensions = optics(m);
        if let Some(&id) = ids.get("clearcoat_normal") {
            extensions
                .get_mut("KHR_materials_clearcoat")
                .ok_or("clearcoat map requires clearcoat")?["clearcoatNormalTexture"] =
                json!({"index":id,"scale":m.clearcoat_normal_scale});
        }
        if let Some(&id) = ids.get("clearcoat") {
            let coat = extensions
                .get_mut("KHR_materials_clearcoat")
                .ok_or("clearcoat map requires clearcoat")?;
            coat["clearcoatTexture"] = json!({"index":id});
            coat["clearcoatRoughnessTexture"] = json!({"index":id});
            coat["clearcoatRoughnessFactor"] = json!(1.);
        }
        if maps.tile.is_some()
            || m.orientation != 0.
            || m.source.is_some()
            || m.license.is_some()
            || m.author.is_some()
            || m.version.is_some()
        {
            mat["extras"] = json!({"meshwright":provenance(m,maps)});
        }
        if !extensions.is_empty() {
            used.extend(extensions.keys().cloned());
            mat["extensions"] = Value::Object(extensions);
        }
        mat["pbrMetallicRoughness"] = pbr;
        if m.paint.as_ref().is_some_and(|p| p.rough.is_some()) {
            mat["extras"]["mw_rough"] = json!(true);
        }
        mats.push(mat);
    }
    // Encode only the first occurrence of each active image, in parallel.
    // Append in material and channel order so the GLB remains deterministic.
    pending.retain(|(id, _)| images[*id]["reuse"].is_null());
    pending
        .par_iter()
        .filter(|(_, img)| img.width * img.height >= 65536 && !img.is_encoded())
        .try_for_each(|(_, img)| img.png().map(|_| ()))?;
    for (id, img) in pending {
        let view = buf.view(img.png()?);
        images[id]["bufferView"] = json!(view);
    }
    let textures: Vec<_> = (0..images.len())
        .map(|source| json!({"source":source,"sampler":0}))
        .collect();
    let indices: BTreeMap<_, _> = scene
        .parts
        .keys()
        .enumerate()
        .map(|(i, id)| (id, i))
        .collect();
    let mut roots = vec![];
    let mut children = vec![Vec::<usize>::new(); scene.parts.len()];
    let mut animations = vec![];
    let slides: BTreeMap<_, _> = asset
        .parts
        .iter()
        .filter_map(|p| p.slide.as_ref().map(|s| (p.id.as_str(), s)))
        .collect();
    let hinges: BTreeMap<_, _> = asset
        .parts
        .iter()
        .filter_map(|p| p.hinge.as_ref().map(|h| (p.id.as_str(), h)))
        .collect();
    let mut clips = BTreeMap::<String, Clip>::new();
    let mut nodes = Vec::new();
    let mut meshes = Vec::new();
    let mut cache = HashMap::new();
    // Share preview density across all hosts, including instances. Quantize
    // the step to avoid moving distant guides on each small local edit.
    let population: f64 = scene.parts.values().map(|p| p.mesh.fields.population).sum();
    let preview_scale = (20_000. / population.max(20_000.)).log2().floor().exp2();
    for (id, p) in &scene.parts {
        let material = &asset.materials[&p.material];
        let key = mesh_key(p, material.dust);
        let mesh = if let Some(&known) = cache.get(&key) {
            known
        } else {
            let mut reuse = None;
            if let Some((old, next)) = live.as_mut() {
                let handle = Arc::downgrade(&p.mesh);
                next.meshes
                    .insert(id.clone(), (handle.clone(), key.2, meshes.len()));
                if let Some((prior, up, slot)) = old.meshes.get(id)
                    && prior.ptr_eq(&handle)
                    && *up == key.2
                {
                    reuse = Some(*slot);
                }
            }
            let primitive = if let Some(slot) = reuse {
                json!({"reuse":slot,"material":mat_ids[&p.material]})
            } else {
                let mut prim = geometry(&mut buf, p, material.dust, mat_ids[&p.material]);
                if let Some(s) = &material.strands {
                    let lines = s.preview(&p.mesh, preview_scale)?;
                    if !lines.is_empty() {
                        prim["extras"]["mw_strands"] = json!(buf.view(&lines));
                    }
                }
                prim
            };
            cache.insert(key, meshes.len());
            meshes.push(json!({"primitives":[primitive]}));
            meshes.len() - 1
        };
        let node = nodes.len();
        let (translation, rotation) = if let Some(parent) = &p.parent {
            children[indices[parent]].push(node);
            let base = scene.parts[parent].frame;
            let inverse = base.q.conjugate();
            (
                inverse * (p.frame.p - base.p),
                (inverse * p.frame.q).normalize(),
            )
        } else {
            roots.push(node);
            (p.frame.p, p.frame.q)
        };
        if let Some(rpm) = p.spin {
            // Four quarter turns avoid shortest-arc ambiguity in quaternion interpolation.
            let (mut times, mut rotations) = (vec![], vec![]);
            let duration = 60. / rpm.abs();
            for i in 0..=4 {
                append(&mut times, [i as f32 * duration / 4.]);
                let angle = std::f32::consts::FRAC_PI_2 * i as f32 * rpm.signum();
                append(
                    &mut rotations,
                    (rotation * glam::Quat::from_rotation_y(angle))
                        .normalize()
                        .to_array(),
                );
            }
            let input = buf.view(&times);
            let accessor = buf.accessors.len();
            buf.accessors.push(json!({"bufferView":input,"componentType":5126,"type":"SCALAR","count":5,"min":[0],"max":[duration]}));
            let output = buf.accessor(&rotations, "VEC4", 4);
            animations.push(json!({"name":format!("{id}_spin"),"samplers":[{"input":accessor,"output":output,"interpolation":"LINEAR"}],"channels":[{"sampler":0,"target":{"node":node,"path":"rotation"}}]}));
        }
        nodes.push(json!({"name":id,"translation":translation,"rotation":rotation,"mesh":mesh,"extras":{"source":p.source,"spinRpm":p.spin,"quality":p.quality}}));
        let owner = id.split('[').next().unwrap();
        if let Some(s) = slides.get(owner) {
            let name = s.clip.clone().unwrap_or_else(|| format!("{owner}_slide"));
            let clip = clips.entry(name).or_default();
            let mut times = Vec::new();
            append(&mut times, [0., s.duration]);
            let view = buf.view(&times);
            let input = buf.accessors.len();
            buf.accessors.push(json!({"bufferView":view,"componentType":5126,"type":"SCALAR","count":2,"min":[0],"max":[s.duration]}));
            let mut values = Vec::new();
            append(&mut values, translation.to_array());
            append(
                &mut values,
                (translation + rotation * s.axis * s.distance).to_array(),
            );
            let output = buf.accessor(&values, "VEC3", 3);
            let sampler = clip.samplers.len();
            clip.samplers
                .push(json!({"input":input,"output":output,"interpolation":"LINEAR"}));
            clip.channels
                .push(json!({"sampler":sampler,"target":{"node":node,"path":"translation"}}));
            nodes[node]["extras"]["slide"] = json!(s);
        }
        if let Some(h) = hinges.get(owner) {
            let name = h.clip.clone().unwrap_or_else(|| format!("{owner}_hinge"));
            clips
                .entry(name)
                .or_default()
                .hinge(&mut buf, h, node, translation, rotation);
            nodes[node]["extras"]["hinge"] = json!(h);
        }
    }
    for (name, clip) in clips {
        animations.push(json!({"name":name,"samplers":clip.samplers,"channels":clip.channels}));
    }
    for (node, kids) in nodes.iter_mut().zip(children) {
        if !kids.is_empty() {
            node["children"] = json!(kids)
        }
    }
    let mut root = json!({"asset":{"version":"2.0","generator":"Meshwright"},"scene":0,
        "scenes":[{"name":asset.name,"nodes":roots}],"nodes":nodes,"meshes":meshes,
        "materials":mats,"buffers":[{"byteLength":buf.bytes.len()}],"bufferViews":buf.views,"accessors":buf.accessors});
    if !asset.shots.is_empty() {
        root["extras"]["mw_shots"] = json!(asset.shots);
    }
    if !used.is_empty() {
        root["extensionsUsed"] = json!(used);
    }
    if !animations.is_empty() {
        root["animations"] = json!(animations)
    }
    if !images.is_empty() {
        root["samplers"] = json!([{"wrapS":10497,"wrapT":10497,"magFilter":9729,"minFilter":9987}]);
        root["images"] = json!(images);
        root["textures"] = json!(textures)
    }
    let mut data = serde_json::to_vec(&root).map_err(|e| e.to_string())?;
    align(&mut data, b' ');
    align(&mut buf.bytes, 0);
    let len = 28 + data.len() + buf.bytes.len();
    let mut glb = Vec::with_capacity(len);
    glb.extend_from_slice(b"glTF");
    glb.extend(2u32.to_le_bytes());
    glb.extend((len as u32).to_le_bytes());
    for (tag, bytes) in [(b"JSON", data), (b"BIN\0", buf.bytes)] {
        glb.extend((bytes.len() as u32).to_le_bytes());
        glb.extend(tag);
        glb.extend(bytes)
    }
    Ok(glb)
}

/// A one-tile template for external painting. Out-of-tile repeats are clipped.
pub fn uv_svg(uv: &[[glam::Vec2; 3]]) -> String {
    use std::fmt::Write;
    let mut svg=r##"<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1 1"><path fill="none" stroke="#226487" stroke-width=".0006" d=""##.to_owned();
    for &[a, b, c] in uv {
        write!(svg, "M{} {}L{} {}L{} {}Z", a.x, a.y, b.x, b.y, c.x, c.y).unwrap();
    }
    svg.push_str("\"/></svg>");
    svg
}
