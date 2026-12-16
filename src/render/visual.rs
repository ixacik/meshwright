//! Contact sheet with repeatable cameras. Score only the first visible surface
//! of the assembled model, then keep the surrounding parts in each close-up.
use super::{Camera, Light, Mode, Surface, capture_view, png, section, view};
use crate::{
    Result, Scene,
    camera::View,
    spec::{Asset, Quality},
};
use glam::{Vec2, Vec3};
use serde_json::{Value, json};
use std::{collections::BTreeSet, fs, path::Path};

const N: usize = 192;
const TILE: usize = 384;
const BAR: usize = 30;
const GAP: usize = 6;

struct Candidate {
    az: f32,
    el: f32,
    score: f32,
    point: Vec3,
    span: f32,
    center: usize,
    ids: BTreeSet<usize>,
    materials: BTreeSet<String>,
    pixels: usize,
}

fn candidates(asset: &Asset, scene: &Scene, az: f32, el: f32) -> Result<Vec<Candidate>> {
    let camera = capture_view(scene, N, az, el)?;
    let cam = Camera::saved(scene, &camera)?;
    let mut buffer = vec![Surface::default(); N * N];
    let depth = cam.raster(asset, scene, Some(&mut buffer), Mode::Ids);
    let parts = scene.parts.values().collect::<Vec<_>>();
    let mut energy = vec![0f32; N * N];
    for i in 0..N * N {
        if !depth[i].is_finite() {
            continue;
        }
        let s = buffer[i];
        let flagged = matches!(parts[s.id].quality, Quality::Blockout | Quality::Hidden);
        energy[i] = if flagged { 1. } else { 0.005 };
        for j in [i + 1, i + N] {
            if j >= N * N || !depth[j].is_finite() || (j == i + 1 && j.is_multiple_of(N)) {
                continue;
            }
            let t = buffer[j];
            let seam = if s.id != t.id { 0.85 } else { 0. };
            let turn = (1. - s.n.dot(t.n)).clamp(0., 1.);
            let step = ((depth[i] - depth[j]).abs() * 0.1).min(1.);
            let tint = (s.color - t.color).length().min(1.);
            energy[i] += seam + turn + step + tint;
        }
    }

    let mut out = vec![];
    const R: usize = 18;
    for y in (R..=N - R).step_by(12) {
        for x in (R..=N - R).step_by(12) {
            let mut ids = BTreeSet::new();
            let mut pixels = 0usize;
            let mut score = 0.;
            let mut centroid = Vec2::ZERO;
            for row in y - R..y + R {
                for col in x - R..x + R {
                    let i = col + row * N;
                    if !depth[i].is_finite() {
                        continue;
                    }
                    let d = x.abs_diff(col).pow(2) + y.abs_diff(row).pow(2);
                    ids.insert(buffer[i].id);
                    let weight = energy[i]
                        * (1. - 0.45 * d as f32 / (R * R) as f32)
                        * (0.25 + 0.75 * buffer[i].n.dot(cam.eye).abs());
                    score += weight;
                    centroid += weight * Vec2::new(col as f32, row as f32);
                    pixels += 1;
                }
            }
            if pixels == 0 || score <= 0. {
                continue;
            }
            // Recenter on the nearest visible sample to the feature
            // centroid. A hole in the middle must not select the background.
            let aim = centroid / score;
            let mut closest = f32::INFINITY;
            let mut center = 0;
            for row in y - R..y + R {
                for col in x - R..x + R {
                    let i = col + row * N;
                    let d = aim.distance_squared(Vec2::new(col as f32, row as f32));
                    if d < closest && depth[i].is_finite() {
                        center = i;
                        closest = d;
                    }
                }
            }
            let materials: BTreeSet<String> =
                ids.iter().map(|&i| parts[i].material.clone()).collect();
            // Count distinct finishes more heavily than identical repeats.
            let feature =
                1. + 0.48 * (materials.len() as f32).ln() + 0.09 * (ids.len() as f32).ln();
            let point = cam.world(
                (center % N) as f32 + 0.5,
                (center / N) as f32 + 0.5,
                depth[center],
            );
            out.push(Candidate {
                az,
                el,
                score: score * feature / (pixels as f32).sqrt(),
                point,
                span: (R * 2) as f32 / cam.scale,
                center: buffer[center].id,
                ids,
                materials,
                pixels,
            });
        }
    }
    Ok(out)
}

struct Tile {
    label: String,
    pass: &'static str,
    mode: Mode,
    camera: View,
    detail: Option<Value>,
}

fn choose(scene: &Scene, tiles: &mut Vec<Tile>, mut candidates: Vec<Candidate>) -> Result<()> {
    let parts: Vec<_> = scene.parts.values().collect();
    for number in 1..=3 {
        if let Some((index, _)) = candidates
            .iter()
            .enumerate()
            .max_by(|(_, a), (_, b)| a.score.total_cmp(&b.score))
        {
            let selected = candidates.swap_remove(index);
            for c in &mut candidates {
                let distance = c.point.distance(selected.point) / selected.span.max(c.span);
                let overlap = c.ids.intersection(&selected.ids).count() as f32 / c.ids.len() as f32;
                let shared = c.materials.intersection(&selected.materials).count() as f32
                    / c.materials.len() as f32;
                if (c.az == selected.az || c.az == -selected.az) && c.el == selected.el {
                    c.score *= 0.14;
                }
                // Distinct repeated instances (e.g. keyboard caps) may cover
                // the entire view. Prefer an unseen finish or another assembly.
                let finish = &parts[selected.center].material;
                if parts[c.center].material == *finish {
                    c.score *= 0.05;
                } else if c.materials.contains(finish) && selected.ids.len() >= 8 {
                    c.score *= 0.16;
                }
                c.score *= (distance * distance).clamp(0.01, 1.)
                    * (1. - 0.83 * overlap)
                    * (1. - 0.5 * shared);
            }
            let mut camera = capture_view(scene, TILE, selected.az, selected.el)?;
            let (right, up, _) = camera.axes();
            let shift = (up - right) * (0.5 * selected.span / TILE as f32);
            camera.position += selected.point - camera.target + shift;
            camera.target = selected.point + shift;
            camera.span = selected.span;
            let (name, part) = scene.parts.iter().nth(selected.center).unwrap();
            let detail = json!({
                "part":name,"source":part.source,"material":part.material,
                "position":selected.point,"span":selected.span,
                "scanned_parts":selected.ids.len(),"scanned_materials":selected.materials,
                "foreground_pixels":selected.pixels,
            });
            let short: String = name
                .chars()
                .take(30)
                .map(|c| if c.is_ascii_graphic() { c } else { '_' })
                .collect();
            tiles.push(Tile {
                label: format!("Detail {number}   /   {short}"),
                pass: "beauty",
                mode: Mode::Paint,
                camera,
                detail: Some(detail),
            });
        } else {
            // A subpixel model can have no hits in the scout render.
            tiles.push(Tile {
                label: format!("Overview {number}"),
                pass: "beauty",
                mode: Mode::Paint,
                camera: capture_view(scene, TILE, number as f32 * 90., 20.)?,
                detail: None,
            });
        }
    }
    Ok(())
}

pub fn run(asset: &Asset, scene: &Scene, output: &Path) -> Result<Value> {
    if scene.parts.is_empty() {
        return Err("E506 empty scene".into());
    }
    let mut tiles = Vec::new();
    for (label, pass, mode, az, el) in [
        ("Front three-quarter", "beauty", Mode::Paint, 33., 22.),
        ("Rear three-quarter", "beauty", Mode::Paint, -143., 18.),
        ("Front", "beauty", Mode::Paint, 0., 0.),
        ("Right", "beauty", Mode::Paint, 90., 0.),
        ("Top", "beauty", Mode::Paint, 0., 90.),
        (
            "Grazing reflections",
            "studio-reflections:26",
            Mode::Reflections(26f32.to_radians()),
            -60.,
            9.,
        ),
        (
            "Section   /   X midpoint",
            "section:0.5",
            Mode::Clay,
            90.,
            0.,
        ),
        ("Base color", "albedo", Mode::Albedo, 33., 22.),
        ("Roughness", "roughness", Mode::Roughness, 33., 22.),
    ] {
        tiles.push(Tile {
            label: label.into(),
            pass,
            mode,
            camera: capture_view(scene, TILE, az, el)?,
            detail: None,
        });
    }
    let mut all = vec![];
    for (az, el) in [
        (33., 22.),
        (-143., 18.),
        (0., 0.),
        (0., 90.),
        (-80., 6.),
        (80., 6.),
        (-28., 54.),
        (24., -32.),
    ] {
        all.extend(candidates(asset, scene, az, el)?);
    }
    choose(scene, &mut tiles, all)?;
    let shadow = Camera::new(scene, tiles[0].camera.light, 1536);
    let light = Light {
        cam: shadow,
        depth: shadow.raster(asset, scene, None, Mode::Paint),
        exposure: 1.,
    };
    let width = (TILE + GAP) * 4 + GAP;
    let height = (TILE + GAP + BAR) * 3 + GAP;
    let mut rgb = vec![24; 3 * width * height];
    let mut views = Vec::new();
    fs::create_dir_all(output).map_err(|e| format!("{}: {e}", output.display()))?;
    let write = |name: &str, data: &[u8]| {
        fs::write(output.join(name), data)
            .map_err(|e| format!("{}: {e}", output.join(name).display()))
    };
    for (index, tile) in tiles.into_iter().enumerate() {
        let x = GAP + (index % 4) * (TILE + GAP);
        let y = GAP + (index / 4) * (TILE + GAP + BAR);
        let cam = Camera::saved(scene, &tile.camera)?;
        let pixels = if tile.pass == "section:0.5" {
            section(scene, cam, 0.5)?
        } else {
            view(asset, scene, &light, cam, tile.mode)
        };
        for (row, data) in pixels.as_chunks::<{ 3 * TILE }>().0.iter().enumerate() {
            let start = 3 * ((y + row) * width + x);
            rgb[start..start + data.len()].copy_from_slice(data);
        }
        let text = crate::masks::caption(&tile.label, TILE, BAR)?;
        for (i, &c) in text.iter().enumerate() {
            let start = 3 * ((y + TILE + i / TILE) * width + x + i % TILE);
            rgb[start..start + 3].copy_from_slice(
                &[33, 40, 52].map(|b| b + ((241 - b) as u16 * c as u16 / 255) as u8),
            );
        }
        let file = format!("tile-{:02}.json", index + 1);
        write(
            &file,
            &serde_json::to_vec_pretty(&tile.camera).map_err(|e| e.to_string())?,
        )?;
        views.push(json!({"label":tile.label,"pass":tile.pass,"camera":file,
            "rect":[x,y,TILE,TILE],"detail":tile.detail}));
    }
    let sheet = "visual.png";
    let report = "visual.json";
    write(sheet, &png(width as u32, height as u32, &rgb)?)?;
    let details: Vec<_> = views
        .iter()
        .filter_map(|v| v["detail"]["part"].as_str())
        .collect();
    let data = json!({"name":asset.name,"sheet":sheet,"width":width,"height":height,"tiles":views});
    write(
        report,
        &serde_json::to_vec_pretty(&data).map_err(|e| e.to_string())?,
    )?;
    Ok(json!({"ok":true,"sheet":output.join(sheet),"report":output.join(report),"details":details}))
}
