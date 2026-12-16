use crate::{Mesh, Scene};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::Arc,
};

#[derive(Default, serde::Serialize)]
struct Cost {
    instances: usize,
    unique_meshes: usize,
    triangles: usize,
    vertices: usize,
    stored_triangles: usize,
    stored_vertices: usize,
    texture_bytes: usize,
    projected_area_px2: f64,
}

fn vertices(mesh: &Mesh) -> usize {
    let mut keys = HashSet::new();
    for i in 0..mesh.triangles.len() {
        for j in 0..3 {
            keys.insert(crate::export::vertex_key(mesh, i, j));
        }
    }
    keys.len()
}

/// Count vertices with the exporter’s actual split key. Repeated instances
/// contribute to draw counts but share their stored geometry and textures.
pub fn costs(scene: &Scene) -> Value {
    let (eye, scale) = crate::render::preview_projection(scene);
    let mut total = Cost::default();
    let mut features = BTreeMap::<&str, Cost>::new();
    let mut materials = BTreeMap::<&str, Cost>::new();
    let mut meshes = HashMap::new();
    let mut storage = HashSet::new();
    let mut images = HashSet::new();
    let mut review = Vec::new();
    for (id, p) in &scene.parts {
        let name = id.split('[').next().unwrap();
        let m = &p.mesh;
        let key = Arc::as_ptr(m);
        let t = &scene.textures[&p.material];
        let fresh = storage.insert(crate::export::mesh_key(p, t.dust));
        let n = *meshes.entry(key).or_insert_with(|| vertices(m));
        let triangles = m.triangles.len();
        let dir = p.frame.q.conjugate() * eye;
        let area = m
            .triangles
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| m.points[i]);
                (b - a).cross(c - a).dot(dir).max(0.) as f64
            })
            .sum::<f64>()
            * 0.5
            * f64::from(scale).powi(2);
        let material = materials.entry(&p.material).or_default();
        let feature = features.entry(name).or_default();
        if material.instances == 0 {
            for (label, img) in crate::export::channels(t) {
                material.texture_bytes += img.rgba().len();
                if images.insert(crate::export::image_key(label, img)) {
                    total.texture_bytes += img.rgba().len();
                }
            }
        }
        feature.texture_bytes = material.texture_bytes;
        for c in [&mut total, material, feature] {
            c.instances += 1;
            c.triangles += triangles;
            c.vertices += n;
            c.projected_area_px2 += area;
            if fresh {
                c.unique_meshes += 1;
                c.stored_triangles += triangles;
                c.stored_vertices += n;
            }
        }
    }
    for (name, c) in &features {
        let area = c.projected_area_px2 / c.instances as f64;
        if c.triangles >= 512 && area < 2025. && c.triangles as f64 > c.projected_area_px2 {
            review.push(json!({"feature":name,"mean_area_px2":area,"triangles":c.triangles,
                "suggestion":"Inspect at the target distance. Consider a mask or a coarser LOD if this detail does not affect the silhouette."}));
        }
    }
    json!({"total":total,"features":features,"materials":materials,"review":review,
        "projection":"900px preview, summed front-facing triangle area before occlusion",
        "unique_images":images.len(),
        "texture_format":"RGBA8 base level, per-channel costs with deduplicated total"})
}
