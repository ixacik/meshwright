//! Pickable views selected by first-hit coverage. Keep the two revisions in
//! the same frame even when an edited part moved outside the former bounds.
use super::{Camera, Mode, Surface, capture_view, png, render_pixels};
use crate::{Result, Scene, camera::View, spec::Asset};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};

mod coverage;
mod inspection;

const ANGLES: [(&str, f32, f32); 9] = [
    ("Perspective", 33., 19.),
    ("Rear", 180., 0.),
    ("Left", -90., 0.),
    ("Right", 90., 0.),
    ("Front", 0., 0.),
    ("Top", 0., 90.),
    ("Bottom", 0., -90.),
    ("Underside", -135., -32.),
    ("Oblique", -42., 34.),
];

/// Number of first-hit pixels and a replayable sample near the centroid.
/// Cropped camera coordinates refer to the crop, as in pick_view.
pub fn samples(
    asset: &Asset,
    scene: &Scene,
    v: &View,
) -> Result<BTreeMap<String, (usize, [usize; 2])>> {
    sample_with(asset, scene, v, |_, _| {})
}

fn sample_with(
    asset: &Asset,
    scene: &Scene,
    v: &View,
    mut hit: impl FnMut(usize, usize),
) -> Result<BTreeMap<String, (usize, [usize; 2])>> {
    let cam = Camera::saved(scene, v)?;
    let mut surfaces = vec![Surface::default(); cam.size * cam.size];
    let depth = cam.raster(asset, scene, Some(&mut surfaces), Mode::Ids);
    let [l, t, w, h] = v.region();
    let hits = || {
        (0..h)
            .flat_map(|y| (0..w).map(move |x| (x, y)))
            .filter_map(|(x, y)| {
                let j = (y + t) * cam.size + x + l;
                depth[j].is_finite().then(|| (surfaces[j].id, x, y))
            })
    };
    let mut sums = vec![[0usize; 3]; scene.parts.len()];
    for (i, x, y) in hits() {
        hit(i, surfaces[(y + t) * cam.size + x + l].triangle);
        sums[i][0] += 1;
        sums[i][1] += x;
        sums[i][2] += y;
    }
    let mut best = vec![(usize::MAX, [0, 0]); sums.len()];
    for (i, x, y) in hits() {
        let [n, u, v] = sums[i];
        let d = x.abs_diff(u / n).pow(2) + y.abs_diff(v / n).pow(2);
        if d < best[i].0 {
            best[i] = (d, [x, y]);
        }
    }
    Ok(scene
        .parts
        .keys()
        .enumerate()
        .filter(|(i, _)| sums[*i][0] > 0)
        .map(|(i, id)| (id.clone(), (sums[i][0], best[i].1)))
        .collect())
}

fn write(path: &Path, bytes: Vec<u8>) -> Result<()> {
    fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))
}

struct Sheet {
    size: usize,
    rgb: Vec<u8>,
}
impl Sheet {
    fn add(&mut self, row: usize, col: usize, title: &str, pixels: &[u8]) -> Result<()> {
        let w = self.size;
        let stride = 3 * w + 8;
        let start = (w + 28) * row * stride + col * (w + 4);
        for (y, r) in pixels.chunks_exact(3 * w).enumerate() {
            let a = 3 * (start + y * stride);
            self.rgb[a..a + r.len()].copy_from_slice(r);
        }
        for (i, c) in crate::masks::caption(title, w, 28)?.into_iter().enumerate() {
            let a = 3 * (start + (w + i / w) * stride + i % w);
            self.rgb[a..a + 3].copy_from_slice(&[21 + (c as u16 * 219 / 255) as u8; 3]);
        }
        Ok(())
    }
}

pub fn survey(
    asset: &Asset,
    scene: &Scene,
    prior: Option<(&Asset, &Scene)>,
    focus: Option<&str>,
    out: &Path,
    width: usize,
) -> Result<Value> {
    survey_with_surfaces(asset, scene, prior, focus, out, width, None)
}

pub fn survey_with_surfaces(
    asset: &Asset,
    scene: &Scene,
    prior: Option<(&Asset, &Scene)>,
    focus: Option<&str>,
    out: &Path,
    width: usize,
    surface_pixels: Option<usize>,
) -> Result<Value> {
    if !(128..=768).contains(&width) {
        return Err("observation width must be 128..768".into());
    }
    if focus.is_some_and(|id| !scene.parts.contains_key(id)) {
        return Err("unknown focus part".into());
    }
    fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let mut framing = scene.inspection_copy();
    if let Some((_, old)) = prior {
        for (id, p) in &old.parts {
            if focus.is_none_or(|f| f == id) {
                framing.parts.insert(format!(":before:{id}"), p.clone());
            }
        }
    }
    if let Some(id) = focus {
        framing
            .parts
            .retain(|k, _| k == id || k.starts_with(":before:"));
    }
    let mut coverage = surface_pixels.map(|n| coverage::Coverage::new(scene, n));
    let mut probes = Vec::new();
    for (name, az, el) in ANGLES {
        let v = capture_view(&framing, width.min(176), az, el)?;
        probes.push((name, v.clone(), samples(asset, scene, &v)?));
    }
    let mut seen = BTreeMap::<String, Value>::new();
    let mut chosen: Vec<View> = vec![];
    let mut views = vec![];
    let rows = if prior.is_some() { 3 } else { 1 };
    let (w, h) = (width * 3 + 8, rows * (width + 28));
    let mut sheet = Sheet {
        size: width,
        rgb: vec![21; w * h * 3],
    };
    for index in 0..3 {
        // Prefer previously unseen parts and reward complementary directions.
        let mut winner = 0;
        let mut max = -1.;
        for (i, (_, v, counts)) in probes.iter().enumerate() {
            if index == 0 && focus.is_none() {
                break;
            }
            let eye = (v.position - v.target).normalize();
            let diversity = chosen
                .iter()
                .map(|p| 1. - eye.dot((p.position - p.target).normalize()))
                .fold(2f32, f32::min);
            let mut score = diversity * 3.;
            for (id, (n, _)) in counts {
                let weight = if Some(id.as_str()) == focus {
                    25.
                } else if seen.contains_key(id) {
                    0.03
                } else {
                    1.
                };
                score += weight * (*n as f32).ln_1p();
            }
            if score > max {
                max = score;
                winner = i;
            }
        }
        let (name, mut v, _) = probes.remove(winner);
        v.width = width;
        let cam = Camera::saved(scene, &v)?;
        let current = render_pixels(asset, scene, cam, Mode::Paint, Some(&v));
        let frame = out.join(format!("view-{}.json", index + 1));
        v.save(frame.to_str().ok_or("invalid path")?)?;
        let counts = sample_with(asset, scene, &v, |part, triangle| {
            if let Some(c) = coverage.as_mut() {
                c.hit(part, triangle, index);
            }
        })?;
        let before = seen.len();
        for (id, (n, px)) in &counts {
            if seen
                .get(id)
                .is_none_or(|old| old["pixels"].as_u64().unwrap() < *n as u64)
            {
                seen.insert(
                    id.clone(),
                    json!({"pixels":n,"pixel":px,"view":frame,"source":scene.parts[id].source}),
                );
            }
        }
        let mut view = json!({"name":name,"camera":frame,"instances":counts.len(),"new":seen.len()-before,"focus_pixels":focus.map(|id|counts.get(id).map_or(0,|p|p.0))});
        if coverage.is_some() {
            let image = out.join(format!("view-{}.png", index + 1));
            write(&image, png(width as u32, width as u32, &current)?)?;
            view["image"] = json!(image);
        }
        sheet.add(0, index, name, &current)?;
        if let Some((old_asset, old_scene)) = prior {
            let old = render_pixels(
                old_asset,
                old_scene,
                Camera::saved(old_scene, &v)?,
                Mode::Paint,
                Some(&v),
            );
            sheet.add(1, index, "Previous", &old)?;
            let mut delta = vec![];
            let mut count = 0;
            for (a, b) in current
                .as_chunks::<3>()
                .0
                .iter()
                .zip(old.as_chunks::<3>().0)
            {
                let d = (0..3).map(|k| a[k].abs_diff(b[k])).max().unwrap();
                if d >= 8 {
                    count += 1;
                }
                delta.extend([d.saturating_mul(4), d.saturating_mul(2), d / 2]);
            }
            sheet.add(2, index, "Difference", &delta)?;
            view["changed_pixels"] = json!(count);
        }
        chosen.push(v);
        views.push(view);
    }
    let image = out.join("survey.png");
    write(&image, png(w as u32, h as u32, &sheet.rgb)?)?;
    let missed = scene
        .parts
        .keys()
        .filter(|id| !seen.contains_key(*id))
        .collect::<Vec<_>>();
    let manifest = out.join("visibility.json");
    write(
        &manifest,
        serde_json::to_vec_pretty(
            &json!({"width":width,"views":views,"best_samples":seen,"unseen":missed}),
        )
        .map_err(|e| e.to_string())?,
    )?;
    let mut result = json!({"sheet":image,"manifest":manifest,"previous":prior.is_some(),"focus":focus,"views":views,"sampled_instances":seen.len(),"unseen_count":missed.len(),"unseen":missed.iter().take(6).collect::<Vec<_>>()});
    result["detail_cost"] = inspection::costs(scene, &seen, &chosen);
    if let Some(id) = focus
        && surface_pixels.is_some()
    {
        result["inspection"] = inspection::sheet(asset, scene, id, out, width.min(384))?;
    }
    if let Some(c) = coverage {
        result["surfaces"] = c.report(asset, scene, focus, out, &chosen)?;
    }
    Ok(result)
}
