//! Orthographic, isolated two-interface transmission test. Rays that cannot
//! reach the grid are marked separately and excluded from displacement stats.
use crate::{
    Result, Scene,
    camera::View,
    export::png,
    render::{
        Camera,
        studio::{
            bvh::{Bvh, Hit, Triangle},
            refract,
        },
    },
    spec::Asset,
};
use glam::{Vec2, Vec3};
use serde_json::{Value, json};
use std::{fs, path::Path};

pub(super) fn render(asset: &Asset, isolated: &Scene, view: &View, path: &Path) -> Result<Value> {
    let p = isolated.parts.values().next().ok_or("missing glass")?;
    let mat = &asset.materials[&p.material];
    let camera = Camera::saved(isolated, view)?;
    let tree = Bvh::new(
        p.mesh
            .triangles
            .iter()
            .enumerate()
            .map(|(face, tri)| {
                let [a, b, c] = tri.map(|k| p.frame.point(p.mesh.points[k]));
                Triangle {
                    a,
                    e: b - a,
                    f: c - a,
                    part: 0,
                    face,
                }
            })
            .collect(),
    );
    let normal = |h: &Hit<'_>| {
        let [a, b, c] = p.mesh.normals[h.triangle.face];
        let w = h.weights;
        p.frame.q * (a * w.x + b * w.y + c * w.z).normalize_or_zero()
    };
    let dir = -camera.eye;
    let trace = |origin: Vec3, entry: Hit<'_>| -> Option<Vec2> {
        if entry.back {
            return None;
        }
        let pos = origin + dir * entry.distance;
        let (ray, _) = refract(dir, normal(&entry), mat.ior.recip())?;
        let exit = tree.trace::<false>(pos, ray, view.span * 2., |h| h.back)?;
        let (out, _) = refract(ray, -normal(&exit), mat.ior)?;
        let pos = pos + ray * exit.distance;
        // A fixed screen one frame width behind the target plane.
        let z = out.dot(dir);
        if z < 1e-4 {
            return None;
        }
        let hit = pos + out * ((view.span - (pos - view.target).dot(dir)) / z);
        Some(camera.project(hit).truncate())
    };
    let w = camera.size;
    let mut image = Vec::with_capacity(w * w * 3);
    let mut shifts = vec![];
    let mut missed = 0;
    for y in 0..w {
        for x in 0..w {
            let uv = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
            let origin = camera.world(uv.x, uv.y, w as f32);
            let (q, inside) =
                if let Some(h) = tree.trace::<false>(origin, dir, view.span * 2., |_| true) {
                    if let Some(q) = trace(origin, h) {
                        shifts.push(q.distance(uv));
                        (q, true)
                    } else {
                        missed += 1;
                        image.extend([190, 57, 38]);
                        continue;
                    }
                } else {
                    (uv, false)
                };
            let pitch = w as f32 / 16.;
            let d = ((q / pitch).round() * pitch - q).abs().min_element();
            image.extend(if d < 1. {
                [27, 45, 56]
            } else if inside {
                [182, 230, 226]
            } else {
                [244, 244, 238]
            });
        }
    }
    fs::write(path, png(w as u32, w as u32, &image)?).map_err(|e| e.to_string())?;
    shifts.sort_unstable_by(f32::total_cmp);
    Ok(
        json!({"image":path,"ior":mat.ior,"traced":shifts.len(),"unresolved":missed,
        "p95_shift_px":shifts.get(shifts.len()*95/100),"plane_distance_m":view.span}),
    )
}
