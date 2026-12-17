//! Low-frequency shape screening on retained skin geometry. Sign changes in
//! section turns are leads, never failures without an authored constraint.
use super::{Risk, fixed_closeup, framing, grid, render_view};
use crate::{Instance, Result, Scene, diagnostics::inspect_section, spec::Asset};
use glam::Vec3;
use serde_json::{Value, json};
use std::{fs, path::Path};

pub fn skin_edges(scene: &Scene) -> usize {
    4 * scene
        .parts
        .values()
        .filter(|p| !p.mesh.skin.is_empty())
        .count()
}

// Prefer the outer skin over the return and the back of a thick panel.
fn front(p: &Instance) -> Option<Vec3> {
    let normal = p
        .mesh
        .skin
        .iter()
        .map(|(i, _)| {
            let [a, b, c] = p.mesh.triangles[*i].map(|idx| p.mesh.points[idx]);
            (b - a).cross(c - a)
        })
        .sum::<Vec3>();
    normal.try_normalize().map(|n| p.frame.q * n)
}

const STATIONS: [f64; 5] = [0., 0.25, 0.5, 0.75, 1.];
fn sections<'a>(
    asset: &'a Asset,
    scene: &'a Scene,
    id: &'a str,
) -> impl Iterator<Item = Value> + 'a {
    ["u", "v"].into_iter().flat_map(move |axis| {
        STATIONS
            .into_iter()
            .filter_map(move |s| inspect_section(asset, scene, id, axis, s, [0., 1.]).ok())
    })
}

// Compare adjacent tangents in the normal section plane. Ignore interrupted
// profiles instead of inferring an S-bend across a cutout or a missing sample.
fn reversals(line: &Value, n: Vec3) -> Option<(usize, f32, f64)> {
    if line["status"] != "complete" {
        return None;
    }
    let pts = line["samples"]
        .as_array()?
        .iter()
        .map(|s| serde_json::from_value::<Vec3>(s["world_mm"].clone()).ok())
        .collect::<Option<Vec<_>>>()?;
    let tangent = (*pts.last()? - pts[0]).try_normalize()?;
    let up = (n - tangent * n.dot(tangent)).try_normalize()?;
    let mut previous = 0f32;
    let mut flips = 0;
    let mut strength = 0f32;
    let mut t = 0.;
    let mut run = 0f32;
    for (i, p) in pts.windows(3).enumerate() {
        let a = p[1] - p[0];
        let b = p[2] - p[1];
        let angle = |v: Vec3| v.dot(up).atan2(v.dot(tangent));
        let turn = angle(b) - angle(a);
        let turn = turn.sin().atan2(turn.cos()).to_degrees();
        if turn.abs() < 0.2 {
            continue;
        }
        if run * turn < 0. {
            if run.abs() >= 2. {
                previous = run
            }
            run = 0.;
        }
        let count = run.abs() < 2.;
        run += turn;
        if previous * run < 0. && run.abs() >= 2. {
            if count {
                flips += 1
            }
            let magnitude = run.abs().min(previous.abs());
            if magnitude > strength {
                strength = magnitude;
                t = line["samples"][i + 1]["t"].as_f64()?
            }
        }
    }
    (flips > 0).then_some((flips, strength, t))
}

pub fn surface_risk(asset: &Asset, scene: &Scene, id: &str) -> Option<Risk> {
    let part = scene.parts.get(id)?;
    let eye = front(part)?;
    let glass = asset.materials[&part.material].transmission > 0.;
    let mut best = 0.;
    let mut measurement = json!({});
    let mut count = 0;
    let mut complete = 0;
    for line in sections(asset, scene, id) {
        complete += usize::from(line["status"] == "complete");
        if let Some((flips, angle, t)) = reversals(&line, eye) {
            count += 1;
            if angle > best {
                best = angle;
                measurement = json!({"axis":line["axis"],"station":line["station"],"t":t,"reversals":flips,"opposing_turn_deg":(f64::from(angle)*10.).round()/10.});
            }
        }
    }
    if count == 0 && !glass {
        return None;
    }
    measurement["complete_sections"] = json!(complete);
    measurement["with_reversals"] = json!(count);
    Some(Risk {
        id: id.into(),
        score: if glass { 95. } else { 58. } + best.min(20.) + count as f32,
        reason: if count > 0 {
            "section_reversal"
        } else {
            "inspect_transmission"
        },
        measurement,
        eye: Some(eye),
        focus: None,
        copies: 1,
    })
}

// Same orthographic camera for context, isolation and all diagnostic passes.
pub fn diagnostic_views(asset: &Asset, scene: &Scene, id: &str, out: &Path) -> Result<Value> {
    let p = scene
        .parts
        .get(id)
        .ok_or_else(|| format!("unknown instance '{id}'"))?;
    let eye = front(p).unwrap_or_else(|| Vec3::new(0.55, 0.44, 1.).normalize());
    let r = Risk {
        id: id.into(),
        score: 0.,
        reason: "inspection",
        measurement: Value::Null,
        eye: Some(eye),
        focus: None,
        copies: 1,
    };
    let mut view = framing(scene, id, None, Some(&r))?;
    view.width = 384;
    let mut result = fixed_closeup(asset, scene, id, &view, Some(out))?;
    let mut isolated = scene.inspection_copy();
    isolated.parts.retain(|name, _| name == id);
    isolated.triangles = p.mesh.triangles.len();
    let mut passes = vec!["zebra", "curvature", "silhouette"];
    for pass in &passes {
        fs::write(
            out.join(format!("{pass}.png")),
            render_view(asset, &isolated, &view, pass)?,
        )
        .map_err(|e| e.to_string())?;
    }
    let mut profiles = vec![];
    if !p.mesh.skin.is_empty() {
        let path = out.join("sections.json");
        profiles = sections(asset, scene, id).collect::<Vec<_>>();
        fs::write(
            &path,
            serde_json::to_vec(&profiles).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        result["sections"] = json!(path);
    }
    if asset.materials[&p.material].transmission > 0. {
        result["grid"] = grid::render(asset, &isolated, &view, &out.join("transmission.png"))?;
        passes.push("transmission");
    }
    if result.get("depth_range_mm").is_some() {
        passes.push("depth")
    }
    result["passes"] = json!(passes);
    result["sheet"] = json!(super::sheet::write(out, &result, &profiles, eye)?);
    Ok(result)
}
