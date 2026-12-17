use crate::{
    Instance, Scene,
    contact::Node,
    spec::{Asset, Form, Mapping},
};
use glam::Vec3;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub struct Risk {
    pub id: String,
    pub score: f32,
    pub reason: &'static str,
    pub measurement: Value,
    pub eye: Option<Vec3>,
    pub focus: Option<(Vec3, f32)>,
    pub copies: usize,
}

fn turn(p: &Instance) -> (f32, usize) {
    p.mesh
        .normals
        .iter()
        .enumerate()
        .map(|(i, &[a, b, c])| (a.dot(b).min(b.dot(c)).min(c.dot(a)), i))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or((0., 0), |(d, i)| (d.clamp(-1., 1.).acos().to_degrees(), i))
}

type Tree = (Node, Vec<[Vec3; 3]>);
fn tree(p: &Instance) -> Tree {
    let mut tris = p
        .mesh
        .triangles
        .iter()
        .map(|t| t.map(|i| p.frame.point(p.mesh.points[i])))
        .collect::<Vec<_>>();
    (Node::new(&mut tris, 0, |t| *t), tris)
}

/// A bounded vertex-to-triangle search ranks likely contact and clearance
/// regions. This is deliberately separate from the exhaustive review tests.
pub fn rank(asset: &Asset, scene: &Scene, ids: &[String], audit: &Value) -> Vec<Risk> {
    let mut groups = BTreeMap::new();
    let mut trees = BTreeMap::new();
    let parts = asset
        .parts
        .iter()
        .map(|p| (&p.id, p))
        .collect::<BTreeMap<_, _>>();
    let bounds = scene
        .parts
        .iter()
        .map(|(id, p)| (id, p.bounds()))
        .collect::<BTreeMap<_, _>>();
    let fits = audit["fits"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| Some((f["part"].as_str()?, f)))
        .collect::<BTreeMap<_, _>>();
    let bad = scene
        .warnings
        .iter()
        .filter(|w| w.starts_with("W31"))
        .filter_map(|w| w.split_whitespace().nth(1))
        .collect::<BTreeSet<_>>();
    let mut budget = 120_000usize;
    for id in ids {
        let p = &scene.parts[id];
        let [lo, hi] = bounds[id];
        let size = (hi - lo).max_element();
        let (bend, idx) = turn(p);
        let mut r = Risk {
            id: id.clone(),
            score: bend.min(90.) / 4.,
            reason: "normal_turn",
            measurement: json!({"degrees":bend}),
            eye: None,
            focus: None,
            copies: 1,
        };
        if bend > 24. {
            let points = p.mesh.triangles[idx].map(|i| p.frame.point(p.mesh.points[i]));
            r.focus = Some((
                (points[0] + points[1] + points[2]) / 3.,
                (size * 0.32).max(0.001),
            ));
            r.eye = Some(p.frame.q * p.mesh.normals[idx][0]);
            r.score += 22.;
        }
        let decl = parts.get(id);
        if let Some((point, issue)) = p.mesh.slope_issues.first() {
            r.score = 160.;
            r.reason = "landmark_slope";
            r.measurement = json!({"issue":issue});
            r.focus = Some((p.frame.point(*point), size * 0.2));
            r.eye = Some(p.frame.q * Vec3::X);
        } else if let Some(f) = fits.get(id.as_str()) {
            r.score = if f["ok"] == false {
                150.
            } else {
                79. + f["angle_deg"].as_f64().unwrap_or_default() as f32
            };
            r.reason = "seat";
            r.measurement = json!({"gap_mm":f["gap_mm"],"penetration_mm":f["penetration_mm"],"angle_deg":f["angle_deg"],"host":f["host"]});
            if let (Ok(c), Ok(n), Some(radius)) = (
                serde_json::from_value::<Vec3>(f["centre"].clone()),
                serde_json::from_value::<Vec3>(f["axis"].clone()),
                f["radius"].as_f64(),
            ) {
                r.focus = Some((c, radius as f32 * 4.5));
                let side = if n.z.abs() < 0.8 {
                    Vec3::Z
                } else {
                    Vec3::new(0.8, 0.65, 0.)
                };
                let tangent = (side - n * side.dot(n)).normalize();
                r.eye = Some((n * 0.32 + tangent).normalize());
            }
        } else if let Some(d) = decl
            && (matches!(d.form, Form::PrintOn(_))
                || matches!(d.uv.mapping, Mapping::Top)
                    && !asset.materials[&p.material].masks.is_empty())
        {
            r.reason = "lettering";
            r.score = if bad.contains(id.as_str()) { 140. } else { 70. };
            r.measurement = json!({"span_mm":size*1000.,"warning":bad.contains(id.as_str())});
            r.focus = None;
            r.eye = Some(
                p.frame.q
                    * match &d.form {
                        Form::PrintOn(q) => q.normal.normalize(),
                        _ => Vec3::Y,
                    },
            );
        } else if let Some(surface) = super::surface_risk(asset, scene, id) {
            r = surface;
        } else if budget > 0 {
            let mut candidates = bounds
                .iter()
                .filter(|(other, _)| other.as_str() != id.as_str())
                .filter_map(|(other, [a, b])| {
                    let dist = (*a - hi).max(lo - *b).max(Vec3::ZERO).length();
                    (dist <= 0.002).then_some((dist, *other))
                })
                .collect::<Vec<_>>();
            candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut best = 0.002_f32.powi(2);
            for (_, other) in candidates.into_iter().take(6) {
                if budget == 0 {
                    break;
                }
                let (node, t) = trees
                    .entry(other)
                    .or_insert_with(|| tree(&scene.parts[other]));
                for &v in p
                    .mesh
                    .points
                    .iter()
                    .step_by(p.mesh.points.len().div_ceil(48))
                {
                    if budget == 0 {
                        break;
                    }
                    budget -= 1;
                    let world = p.frame.point(v);
                    let d = node.nearest2(t, world, best, |tri| *tri);
                    if d < best {
                        best = d;
                        let mm = d.sqrt() * 1000.;
                        let score = if mm < 0.05 { 35. } else { 55. - mm * 8. };
                        if score >= r.score {
                            r.score = score;
                            r.reason = if mm < 0.05 {
                                "contact"
                            } else {
                                "tight_clearance"
                            };
                            r.measurement = json!({"sample_mm":mm,"other":other});
                            r.focus = Some((world, (size * 0.85).max(0.003)));
                        }
                    }
                }
            }
        }
        let key = (std::sync::Arc::as_ptr(&p.mesh), &p.material);
        let entry = groups.entry(key).or_insert_with(|| None::<Risk>);
        if let Some(old) = entry {
            old.copies += 1;
            if old.score >= r.score {
                continue;
            }
            r.copies = old.copies;
        }
        *entry = Some(r);
    }
    let mut ranked = groups.into_values().flatten().collect::<Vec<_>>();
    ranked.sort_by(|a, b| b.score.total_cmp(&a.score).then(a.id.cmp(&b.id)));
    ranked
}
