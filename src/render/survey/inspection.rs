//! Construction-specific evidence and a bounded cost summary for an observation.
use super::{
    Asset, Camera, Mode, Path, Result, Scene, Sheet, Value, View, capture_view, json, png,
    render_pixels, write,
};
use crate::{
    render::{review::regions, section_at},
    spec::Form,
};
use glam::Vec3;
use std::collections::BTreeMap;

#[derive(Default)]
struct Cost {
    count: usize,
    triangles: usize,
    pixels: u64,
    example: String,
    extent: f32,
    hidden: usize,
}

pub(super) fn costs(scene: &Scene, seen: &BTreeMap<String, Value>, views: &[View]) -> Value {
    let mut groups = BTreeMap::<&str, Cost>::new();
    let mut cameras = Vec::new();
    for v in views {
        let (right, up, _) = v.axes();
        cameras.push((right, up, v.width as f32 / v.span));
    }
    for (id, p) in &scene.parts {
        let e = groups.entry(p.source.as_deref().unwrap_or(id)).or_default();
        let pixels = seen
            .get(id)
            .and_then(|v| v["pixels"].as_u64())
            .unwrap_or_default();
        e.count += 1;
        e.triangles += p.mesh.triangles.len();
        e.hidden += usize::from(pixels == 0);
        if e.example.is_empty() || pixels > e.pixels {
            e.example = id.clone();
        }
        e.pixels = e.pixels.max(pixels);
        let [lo, hi] = p.mesh.bounds();
        for &(right, up, k) in &cameras {
            for axis in [right, up] {
                let local = (p.frame.q.inverse() * axis).abs();
                e.extent = e.extent.max(local.dot(hi - lo) * k);
            }
        }
    }
    let mut rows: Vec<_> = groups
        .into_iter()
        .filter(|(_, r)| r.triangles >= 512 && r.count > 1)
        .collect();
    rows.sort_by_key(|(_, r)| std::cmp::Reverse(r.triangles));
    let total = rows.len();
    let items=rows.into_iter().take(12).map(|(src,r)|json!({
        "source":src,"instances":r.count,"part":r.example,"triangles":r.triangles,"hidden":r.hidden,
        "max_extent_px":r.extent,"peak_visible_pixels":r.pixels,
        "share":r.triangles as f64/scene.triangles.max(1) as f64,
        "action":if r.extent<12. && r.triangles/r.count>=256 {"Test silhouette-guided sampling at the closest delivery view or use a material mask."}else{"Inspect coverage at delivery scale."}
    })).collect::<Vec<_>>();
    json!({"groups":total,"largest":items,"scope":"Selected orthographic views. Extent bounds include occluded parts."})
}

fn closest(scene: &Scene, id: &str, point: Vec3, limit: f32) -> Option<(String, f32)> {
    let mut near: Vec<_> = scene
        .parts
        .iter()
        .filter(|(k, _)| *k != id)
        .filter_map(|(k, p)| {
            let [lo, hi] = p.bounds();
            let distance = point.distance(point.clamp(lo, hi));
            (distance <= limit).then_some((distance, k, p))
        })
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    near.into_iter()
        .take(16)
        .map(|(_, k, p)| (k.clone(), regions::clearance(point, p)))
        .min_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
}

pub(super) fn sheet(asset: &Asset, scene: &Scene, id: &str, out: &Path, w: usize) -> Result<Value> {
    let p = &scene.parts[id];
    let mut single = scene.inspection_copy();
    single.parts.retain(|name, _| name == id);
    let form = asset
        .parts
        .iter()
        .find(|q| q.id == id.split('[').next().unwrap())
        .map(|q| &q.form);
    let route = p.route.len() >= 2;
    let kind = if route {
        "path"
    } else {
        match form {
            Some(
                Form::ProfileLoft(_)
                | Form::Loft { .. }
                | Form::Revolve { .. }
                | Form::Ring { .. }
                | Form::Indexed(_),
            ) => "sections",
            _ => "surface",
        }
    };
    let [a, b] = p.mesh.bounds();
    let target = p.frame.point((a + b) * 0.5);
    let dimension = (b - a).max_element().max(0.0001);
    let mut view = capture_view(&single, w, 0., 0.)?;
    view.target = target;
    view.span = dimension * 1.22;
    let q = p.frame.q;
    let mut axis = Vec3::Z;
    if kind == "surface" {
        axis = if (b - a).x <= (b - a).min_element() {
            Vec3::X
        } else if (b - a).y <= (b - a).min_element() {
            Vec3::Y
        } else {
            Vec3::Z
        };
    }
    if route {
        let delta = p.route[p.route.len() - 1] - p.route[0];
        let normal = delta.cross(p.route[p.route.len() / 2] - p.route[0]);
        axis = normal.try_normalize().unwrap_or_else(|| {
            delta
                .try_normalize()
                .unwrap_or(Vec3::Y)
                .any_orthonormal_vector()
        });
    }
    let camera = |local: Vec3| {
        let mut v = view.clone();
        let eye = q * local;
        v.position = v.target + eye * (dimension * 2.);
        let up = if local.y.abs() > 0.95 {
            -Vec3::Z
        } else {
            Vec3::Y
        };
        v.up = q * (up - local * up.dot(local)).normalize();
        v.light = (eye * 0.16 + v.up * 0.35 + v.up.cross(eye)).normalize();
        v
    };
    let front = camera(axis);
    let mut photos = vec![];
    let mut findings = Vec::new();
    let mut sheet = Sheet {
        size: w,
        rgb: vec![21; 3 * (3 * w + 8) * 2 * (w + 28)],
    };
    let mut add = |title: &str, selected: &Scene, v: &View, mode: Option<Mode>| -> Result<()> {
        let cam = Camera::saved(selected, v)?;
        let pixels = if let Some(m) = mode {
            render_pixels(asset, selected, cam, m, Some(v))
        } else {
            section_at(selected, cam, 0.)
        };
        let index = photos.len();
        let path = out.join(format!("diagnostic-{}.json", index + 1));
        v.save(path.to_str().ok_or("invalid camera path")?)?;
        sheet.add(index / 3, index % 3, title, &pixels)?;
        photos.push(json!({"label":title,"camera":path,"mm_per_pixel":v.span*1000./w as f32}));
        Ok(())
    };
    if route {
        add("Path", &single, &front, Some(Mode::Clay))?;
        for key in ["start", "end"] {
            let at = p.anchor(key)?.p;
            let mut v = front.clone();
            v.position += at - v.target;
            v.target = at;
            v.span = dimension * 0.58;
            let mut local = single.inspection_copy();
            let nearest = closest(scene, id, at, dimension * 0.5);
            if let Some((host, _)) = &nearest {
                local.parts.insert(host.clone(), scene.parts[host].clone());
            }
            findings.push(json!({"anchor":key,"position":at,"nearest":nearest.as_ref().map(|x|&x.0),
                "signed_gap_mm":nearest.as_ref().map(|x|x.1),"scope":"Nearest shortlisted surface at anchor only. Declare region_contacts for support."}));
            add(
                if key == "start" {
                    "Start section"
                } else {
                    "End section"
                },
                &local,
                &v,
                None,
            )?;
        }
    } else if kind == "sections" {
        add("Front outline", &single, &front, Some(Mode::Silhouette))?;
        add(
            "Side outline",
            &single,
            &camera(Vec3::X),
            Some(Mode::Silhouette),
        )?;
        add("Center section", &single, &front, None)?;
    } else {
        add("Grazing clay", &single, &front, Some(Mode::Clay))?;
        add("Base color", &single, &front, Some(Mode::Albedo))?;
        add("Roughness", &single, &front, Some(Mode::Roughness))?;
    }
    add("Normals", &single, &front, Some(Mode::Normals))?;
    add(
        "Studio reflections",
        &single,
        &front,
        Some(Mode::Reflections(0.4)),
    )?;
    add(
        if kind == "surface" {
            "UV checks"
        } else {
            "Zebra"
        },
        &single,
        &front,
        Some(if kind == "surface" {
            Mode::Checker
        } else {
            Mode::Zebra(0.25)
        }),
    )?;
    let image = out.join("diagnostics.png");
    write(
        &image,
        png((3 * w + 8) as u32, (2 * (w + 28)) as u32, &sheet.rgb)?,
    )?;
    Ok(
        json!({"part":id,"kind":kind,"sheet":image,"views":photos,"endpoints":findings,
        "uv":regions::stretch(asset,scene,id,2.),"material":p.material,
        "finish":crate::export::inspect_finish(asset,scene,&p.material)?}),
    )
}
