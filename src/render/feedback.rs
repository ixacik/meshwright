//! Compact, content-based edit tracking for independent CLI invocations.
use glam::Vec3;
mod grid;
mod risk;
mod sheet;
mod surface;
use super::{Camera, Mode, Surface, capture_view, render_view};
use crate::{Mesh, Result, Scene, spec::Asset};
pub use risk::{Risk, rank};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap, hash_map::DefaultHasher},
    fs,
    hash::{Hash, Hasher},
    path::Path,
    sync::Arc,
};
pub use surface::{diagnostic_views, skin_edges, surface_risk};

fn floats(h: &mut DefaultHasher, values: impl IntoIterator<Item = f32>) {
    for v in values {
        h.write_u32(v.to_bits());
    }
}

fn fingerprints(m: &Mesh) -> (u64, u64) {
    let mut h = DefaultHasher::new();
    for v in m.uv.iter().flatten() {
        floats(&mut h, v.to_array());
    }
    let uv = h.finish();
    if let Some(tint) = m.instance_tint {
        floats(&mut h, tint.to_array());
    }
    m.triangles.hash(&mut h);
    for v in m.points.iter().chain(m.normals.iter().flatten()) {
        floats(&mut h, v.to_array());
    }
    for v in m.tangents.iter().flatten() {
        floats(&mut h, v.to_array());
    }
    for v in m.lightmap.iter().flatten() {
        floats(&mut h, v.to_array());
    }
    (h.finish(), uv)
}

#[derive(Serialize, Deserialize, PartialEq)]
struct Entry {
    triangles: usize,
    signature: u64,
}

#[derive(Serialize, Deserialize)]
pub struct Revision {
    parts: BTreeMap<String, Entry>,
    warnings: Vec<String>,
    tiles: Vec<(String, usize, String)>,
}

impl Revision {
    /// A change detector for a single compiled instance, not a security digest.
    pub fn signature(&self, id: &str) -> Option<String> {
        self.parts.get(id).map(|p| format!("{:016x}", p.signature))
    }

    pub fn digest(&self) -> u64 {
        let mut h = DefaultHasher::new();
        for (id, e) in &self.parts {
            id.hash(&mut h);
            e.signature.hash(&mut h);
        }
        h.finish()
    }
    pub fn capture(asset: &Asset, scene: &Scene) -> Self {
        let mut materials = BTreeMap::new();
        for (name, t) in &scene.textures {
            let m = &asset.materials[name];
            let mut h = DefaultHasher::new();
            name.hash(&mut h);
            if m.paint.is_some() || m.strands.is_some() {
                serde_json::to_vec(&(&m.paint, &m.strands))
                    .unwrap()
                    .hash(&mut h);
            }
            floats(&mut h, t.color.to_array());
            floats(&mut h, t.emission.to_array());
            floats(
                &mut h,
                [
                    t.rough,
                    t.metal,
                    t.dust,
                    m.clearcoat,
                    m.clearcoat_roughness,
                    m.transmission,
                    m.ior,
                    m.thickness,
                    m.attenuation_distance.unwrap_or_default(),
                    m.anisotropy,
                    m.anisotropy_rotation,
                    m.sheen_roughness,
                    m.normal_scale,
                    m.ao_strength,
                    m.clearcoat_normal_scale,
                    m.alpha_cutoff.unwrap_or(-1.),
                ],
            );
            (&m.tint, &m.sheen_color, m.double_sided, t.occlusion).hash(&mut h);
            for image in [
                &t.albedo,
                &t.normal,
                &t.orm,
                &t.emissive,
                &t.coat,
                &t.coat_normal,
            ] {
                image.is_some().hash(&mut h);
                if let Some(img) = image {
                    (img.width, img.height).hash(&mut h);
                    h.write(img.rgba());
                }
            }
            materials.insert(name, h.finish());
        }
        let mut meshes = HashMap::new();
        let mut tiles = BTreeMap::new();
        let mut parts = BTreeMap::new();
        for (id, p) in &scene.parts {
            let (geometry, uv) = *meshes
                .entry(Arc::as_ptr(&p.mesh))
                .or_insert_with(|| fingerprints(&p.mesh));
            let mut h = DefaultHasher::new();
            h.write_u64(geometry);
            h.write_u64(materials[&p.material]);
            floats(&mut h, p.frame.p.to_array());
            floats(&mut h, p.frame.q.to_array());
            parts.insert(
                id.clone(),
                Entry {
                    triangles: p.mesh.triangles.len(),
                    signature: h.finish(),
                },
            );
            let t = &scene.textures[&p.material];
            if t.albedo.is_some() || t.normal.is_some() {
                let entry = tiles.entry((&p.material, uv)).or_insert((0usize, id));
                entry.0 += 1;
            }
        }
        let mut tiles = tiles
            .into_iter()
            .filter(|(_, (n, _))| *n >= 4)
            .map(|((name, _), (n, id))| (name.clone(), n, id.clone()))
            .collect::<Vec<_>>();
        tiles.sort_by_key(|(_, n, _)| std::cmp::Reverse(*n));
        Self {
            parts,
            warnings: scene.warnings.clone(),
            tiles,
        }
    }

    /// The caller can persist this snapshot only after validation and I/O succeed.
    pub fn compare(&self, before: Option<&Self>, lod: u8) -> (Value, Vec<String>) {
        let mut out = json!({"ok":true,"lod":lod,"instances":self.parts.len(),
            "triangles":self.parts.values().map(|p|p.triangles).sum::<usize>(),
            "warnings":self.warnings.len(),"review_run":false});
        let mut changed = Vec::new();
        if let Some(old) = before {
            let mut edits = vec![];
            for (id, e) in &self.parts {
                let prev = old.parts.get(id);
                if prev != Some(e) {
                    changed.push(id.clone());
                    if edits.len() < 6 {
                        edits.push(json!({"id":id,"delta":e.triangles as i64-prev.map_or(0,|p|p.triangles) as i64,"new":prev.is_none()}));
                    }
                }
            }
            let removed = old
                .parts
                .keys()
                .filter(|id| !self.parts.contains_key(*id))
                .collect::<Vec<_>>();
            out["changed"] = json!(changed.len());
            out["edits"] = json!(edits);
            out["removed"] = json!(removed.len());
            if !removed.is_empty() {
                out["removed_ids"] = json!(&removed[..removed.len().min(6)]);
            }
        }
        let prev = before
            .into_iter()
            .flat_map(|b| &b.warnings)
            .collect::<std::collections::BTreeSet<_>>();
        let w = self
            .warnings
            .iter()
            .filter(|w| !prev.contains(w))
            .take(2)
            .map(|w| w.chars().take(180).collect::<String>())
            .collect::<Vec<_>>();
        if !w.is_empty() {
            out["new_warnings"] = json!(w);
        }
        let risks = self
            .tiles
            .iter()
            .filter(|t| before.is_none_or(|b| !b.tiles.contains(t)))
            .take(2)
            .map(|(name, n, id)| json!({"material":name,"instances":n,"example":id}))
            .collect::<Vec<_>>();
        if !risks.is_empty() {
            out["repeated_uv"] = json!(risks);
        }
        (out, changed)
    }
}

/// Frame one instance at a fixed scale. Count pixels using the same first-hit
/// rules as pick, then return a reproducible pixel on the main occluder.
pub fn closeup(
    asset: &Asset,
    scene: &Scene,
    id: &str,
    angle: [f32; 2],
    out: Option<&Path>,
) -> Result<Value> {
    let view = framing(scene, id, Some(angle), None)?;
    fixed_closeup(asset, scene, id, &view, out)
}
pub fn framing(
    scene: &Scene,
    id: &str,
    angle: Option<[f32; 2]>,
    risk: Option<&Risk>,
) -> Result<crate::camera::View> {
    let mut single = scene.inspection_copy();
    single.parts.retain(|name, _| name == id);
    if single.parts.is_empty() {
        return Err(format!("unknown instance '{id}'"));
    }
    let [a, b] = angle.unwrap_or([0., 0.]);
    let mut v = capture_view(&single, 288, a, b)?;
    if angle.is_none()
        && let Some(r) = risk
    {
        let eye = r.eye.unwrap_or(Vec3::Z);
        if let Some((c, s)) = r.focus {
            v.target = c;
            v.span = s;
        }
        if let Some(n) = r.eye {
            let up = if n.y.abs() > 0.97 { -Vec3::Z } else { Vec3::Y };
            v.up = (up - n * n.dot(up)).normalize();
            if r.focus.is_none() {
                let [lo, hi] = single.parts[id].bounds();
                v.target = (lo + hi) * 0.5;
                v.span = (hi - lo).length() * 1.14;
            }
        }
        v.position = v.target + eye * v.span;
    }
    Ok(v)
}
pub fn fixed_closeup(
    asset: &Asset,
    scene: &Scene,
    id: &str,
    view: &crate::camera::View,
    out: Option<&Path>,
) -> Result<Value> {
    let mut single = scene.inspection_copy();
    single.parts.retain(|name, _| name == id);
    let p = single
        .parts
        .get(id)
        .ok_or_else(|| format!("unknown instance '{id}'"))?;
    single.triangles = p.mesh.triangles.len();
    let width = view.width;
    let cam = Camera::saved(scene, view)?;
    let isolated = cam.raster(asset, &single, None, Mode::Ids);
    let mut pixels = vec![Surface::default(); width * width];
    let full = cam.raster(asset, scene, Some(&mut pixels), Mode::Ids);
    let names = scene.parts.keys().collect::<Vec<_>>();
    let mut blockers = BTreeMap::new();
    let mut total = 0usize;
    let mut visible = 0;
    for (i, &z) in isolated.iter().enumerate() {
        if !z.is_finite() {
            continue;
        }
        total += 1;
        if !full[i].is_finite() {
            continue;
        }
        let other = names[pixels[i].id];
        if other == id {
            visible += 1;
            continue;
        }
        let b = blockers.entry(other).or_insert((0, 0., i));
        b.0 += 1;
        let gap = (full[i] - z) / cam.scale;
        if gap > b.1 {
            b.1 = gap;
            b.2 = i;
        }
    }
    let mut r =
        json!({"id":id,"pixels":total,"visible":(total>0).then(||visible as f64/total as f64)});
    if let Some((name, (_, depth, i))) = blockers.into_iter().max_by_key(|(_, v)| v.0) {
        r["blocker"] = json!({"id":name,"max_depth_m":depth,"pixel":[i%width,i/width]});
    }
    if let Some(path) = out {
        fs::create_dir_all(path).map_err(|e| e.to_string())?;
        // Signed camera-space range of the isolated target. Mark nearer
        // assembly hits separately so an occluder cannot masquerade as relief.
        if total > 0 {
            let (lo, hi) = isolated
                .iter()
                .copied()
                .filter(|z| z.is_finite())
                .fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), z| {
                    (a.min(z), b.max(z))
                });
            let depth = isolated
                .iter()
                .enumerate()
                .flat_map(|(i, &z)| {
                    if !z.is_finite() {
                        return [23, 31, 42];
                    }
                    if full[i].is_finite() && names[pixels[i].id] != id {
                        return [227, 101, 63];
                    }
                    let t = (z - lo) / (hi - lo).max(1e-4);
                    [
                        (36. + 174. * t) as u8,
                        (95. + 152. * t) as u8,
                        (120. + 121. * t) as u8,
                    ]
                })
                .collect::<Vec<_>>();
            fs::write(
                path.join("depth.png"),
                crate::export::png(width as u32, width as u32, &depth)?,
            )
            .map_err(|e| e.to_string())?;
            r["depth_range_mm"] = json!([lo * 1000. / cam.scale, hi * 1000. / cam.scale]);
        }
        for (name, s) in [("assembly", scene), ("isolated", &single)] {
            fs::write(
                path.join(format!("{name}.png")),
                render_view(asset, s, view, "beauty")?,
            )
            .map_err(|e| e.to_string())?;
        }
        view.save(
            path.join("view.json")
                .to_str()
                .ok_or("invalid camera path")?,
        )?;
        r["out"] = json!(path);
    }
    Ok(r)
}
