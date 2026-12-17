//! Compact CLI diagnostics. The original warning strings remain in the report.
use crate::{Instance, Result, Scene, mesh::THIN_LIMIT};
use serde_json::{Value, json};
use std::collections::BTreeMap;

mod audit;
pub(crate) use audit::hull;
pub use audit::{Fit, audit};

const ADVICE: &str = "Check the longest edge against the altitude. Split very long spans or remove redundant closely spaced stations. A deliberate thin bevel can be kept if the highlight is clean.";

fn entries(scene: &Scene) -> impl Iterator<Item = (&str, &Instance)> {
    // Radial copies share their source and welded mesh. Count this declaration
    // once to match the compiler warning count, even for hundreds of copies.
    scene.parts.iter().filter_map(|(id, part)| {
        (part.mesh.thin.count > 0 && (!id.ends_with(']') || id.ends_with("[0]")))
            .then_some((id.as_str(), part))
    })
}

fn sample(id: &str, part: &Instance) -> Value {
    let thin = part.mesh.thin;
    json!({
        "part": id, "source": part.source, "triangle": thin.worst,
        "max_ratio": thin.ratio, "thin": thin.count,
        "reason": if thin.slim_part {"thin_part"} else if thin.ratio>=100_000. {"extreme_aspect"} else {"varying_normals"},
        "planar_skipped": thin.planar,
    })
}

fn worst<'a>(
    items: impl Iterator<Item = (&'a str, &'a Instance)>,
) -> Option<(&'a str, &'a Instance)> {
    items.max_by(|a, b| a.1.mesh.thin.ratio.total_cmp(&b.1.mesh.thin.ratio))
}

/// Group warnings by code and report one representative for each category.
pub fn summary(scene: &Scene) -> Value {
    let mut groups = BTreeMap::new();
    for message in &scene.warnings {
        let code = message.split_whitespace().next().unwrap_or("other");
        let entry = groups.entry(code).or_insert((0usize, message));
        entry.0 += 1;
    }
    let warnings = groups.into_iter().map(|(code, (count, example))| {
        if code == "W301" && let Some((id, part)) = worst(entries(scene)) {
            return json!({
                "code": code, "count": count, "limit": THIN_LIMIT,
                "retained_thin_triangles":entries(scene).map(|(_, p)|p.mesh.thin.count).sum::<usize>(),
                "worst": sample(id,part), "hint": "Use check FILE --explain W301 --part ID"
            });
        }
        json!({"code":code, "count":count, "example":example})
    }).collect::<Vec<_>>();
    let planar_skipped = scene
        .parts
        .iter()
        .filter(|(id, _)| !id.ends_with(']') || id.ends_with("[0]"))
        .map(|(_, p)| p.mesh.thin.planar)
        .sum::<usize>();
    json!({"count":scene.warnings.len(), "groups":warnings, "planar_thin_skipped":planar_skipped})
}

/// Report coordinates for a specific instance or the worst retained triangle.
/// Consumed blend inputs and baked detail have no final world-space geometry.
pub fn explain(scene: &Scene, code: &str, part: Option<&str>) -> Result<Value> {
    if code == "W303" {
        let sculpts = if let Some(id) = part {
            let (id, p) = scene
                .parts
                .get_key_value(id)
                .or_else(|| scene.parts.get_key_value(&format!("{id}[0]")))
                .ok_or_else(|| format!("Unknown part '{id}'. Use a part retained in this LOD"))?;
            p.stroke_reports(id).collect()
        } else {
            scene.sculpts()
        };
        let missed = sculpts.iter().filter(|s| s["moved_vertices"] == 0).count();
        return Ok(json!({
            "ok":true,"code":code,"flagged":missed>0,"missed":missed,"checked":sculpts.len(),
            "definition":"Stroke moved no welded vertices at this level of detail",
            "sculpts":sculpts,
        }));
    }
    if code != "W301" {
        return Err(format!(
            "Unknown explanation '{code}'. Use --explain W301 or W303"
        ));
    }
    let mut result = json!({
        "ok":true, "code":code, "definition":"Longest edge divided by its perpendicular altitude",
        "limit":THIN_LIMIT, "advice":ADVICE
    });
    let selected = match part {
        Some(id) => {
            let (id, p) = scene
                .parts
                .get_key_value(id)
                .or_else(|| scene.parts.get_key_value(&format!("{id}[0]")))
                .ok_or_else(|| format!("Unknown part '{id}'. Use a part retained in this LOD"))?;
            result["part"] = json!(id);
            result["source"] = json!(p.source);
            result["planar_skipped"] = json!(p.mesh.thin.planar);
            (p.mesh.thin.count > 0).then_some((id.as_str(), p))
        }
        None => {
            let mut by_material: BTreeMap<&str, Vec<_>> = BTreeMap::new();
            for (id, p) in entries(scene) {
                by_material.entry(&p.material).or_default().push((id, p));
            }
            result["by_material"] = Value::Array(
                by_material
                    .into_iter()
                    .map(|(material, parts)| {
                        let (id, p) = worst(parts.iter().copied()).unwrap();
                        json!({"material":material, "parts":parts.len(), "worst":sample(id,p)})
                    })
                    .collect(),
            );
            worst(entries(scene))
        }
    };
    result["flagged"] = json!(selected.is_some());
    if let Some((id, p)) = selected {
        let m = &p.mesh;
        let vertices = m.triangles[m.thin.worst].map(|i| m.points[i]);
        let [a, b, c] = vertices;
        let length_mm = a.distance(b).max(b.distance(c)).max(c.distance(a)) * 1000.;
        let mut detail = sample(id, p);
        detail["longest_edge_mm"] = json!(length_mm);
        detail["altitude_mm"] = json!(length_mm / m.thin.ratio);
        detail["world_vertices_mm"] = json!(vertices.map(|v| p.frame.point(v) * 1000.));
        result["worst"] = detail;
    }
    Ok(result)
}
