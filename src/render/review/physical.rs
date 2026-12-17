//! Discovery is advisory. Explicit requirements are evaluated independently,
//! even if a related crossing is suppressed or discovery reaches its limits.
use super::{Asset, Scene, Value, clearance::Tree, json};
use crate::spec::Form;
use glam::Vec3;
use std::collections::{BTreeMap, BTreeSet};

mod balance;
mod bearing;
pub use bearing::bearing_contact;

#[derive(Default)]
struct Group<'a> {
    hits: Vec<(&'a str, &'a str, Vec3, Vec3)>,
    changed: bool,
}
fn source<'a>(scene: &'a Scene, id: &'a str) -> &'a str {
    scene.parts[id].source.as_deref().unwrap_or(id)
}
fn middle([a, b]: [Vec3; 2]) -> Vec3 {
    (a + b) * 0.5
}
fn issue(
    scene: &Scene,
    kind: &str,
    a: &str,
    b: Option<&str>,
    point: Vec3,
    priority: usize,
    hint: &str,
) -> Value {
    json!({"kind":kind,"state":"candidate","part":a,"source":scene.parts[a].source,
        "other":b,"other_source":b.and_then(|id|scene.parts[id].source.as_ref()),"position":point,
        "priority":priority,"repair":hint})
}

/// Sweep X bounds before building any triangle trees. Group by the authoring
/// lines (not the generated node IDs) so two mirrored rows form one finding.
pub fn discover(asset: &Asset, scene: &Scene, changed: &[String]) -> Value {
    let changed: BTreeSet<_> = changed.iter().map(String::as_str).collect();
    let mut rows = vec![];
    let mut resolved_gaps = BTreeSet::new();
    let bearings = bearing::analyze(asset, scene, &changed, &mut rows, &mut resolved_gaps);
    let mut families: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut groups = BTreeMap::new();
    let mut bounds = BTreeMap::new();
    let mut by_x = Vec::new();
    let mut ignored = BTreeSet::new();
    for p in &asset.parts {
        if let Some(j) = &p.joint {
            ignored.insert((p.id.as_str(), j.host.as_str()));
        }
    }
    for (id, p) in &scene.parts {
        let id = id.as_str();
        let bx = p.bounds();
        bounds.insert(id, bx);
        by_x.push((id, bx));
        families.entry(source(scene, id)).or_default().push(id);
    }
    by_x.sort_by(|a, b| a.1[0].x.total_cmp(&b.1[0].x));
    let mut tree = BTreeMap::new();
    let mut seen = 0usize;
    let mut nearby = 0usize;
    let mut suppressed = 0;
    let mut enclosures = 0;
    let mut truncated = false;
    let mut connected = BTreeMap::new();
    for (i, g) in scene.groups.iter().enumerate() {
        for id in g {
            connected.insert(id.as_str(), i);
        }
    }
    'scan: for (i, &(x, [lo, hi])) in by_x.iter().enumerate() {
        for &(y, [min, max]) in &by_x[i + 1..] {
            if min.x > hi.x + 0.001 {
                break;
            }
            seen += 1;
            if seen > 2_000_000 || nearby >= 50_000 {
                truncated = true;
                break 'scan;
            }
            let overlap = hi.min(max) - lo.max(min);
            let sx = source(scene, x);
            let sy = source(scene, y);
            let (a, b, sa, sb) = if sx <= sy {
                (x, y, sx, sy)
            } else {
                (y, x, sy, sx)
            };
            if overlap.min_element() < 0. {
                let gap = (-overlap).max(Vec3::ZERO).length();
                if (0.00005..0.001).contains(&gap)
                    && connected[a] != connected[b]
                    && !resolved_gaps.contains(&(a, b))
                    && !resolved_gaps.contains(&(b, a))
                    && overlap.cmpgt(Vec3::ZERO).bitmask().count_ones() == 2
                {
                    let group: &mut Group = groups.entry(("near_gap", sa, sb)).or_default();
                    group
                        .hits
                        .push((a, b, (hi.min(max) + lo.max(min)) * 0.5, overlap));
                    group.changed |= changed.contains(a) || changed.contains(b);
                }
                continue;
            }
            if ignored.contains(&(a, b)) || ignored.contains(&(b, a)) {
                suppressed += 1;
                continue;
            }
            if overlap.min_element() <= 0. {
                continue;
            }
            nearby += 1;
            for id in [a, b] {
                tree.entry(id)
                    .or_insert_with(|| Tree::new(&scene.parts[id]));
            }
            let (kind, point) = if let Some(pt) = tree[a].hit(&tree[b]) {
                ("crossing", pt.as_vec3())
            } else {
                // A closed part can be entirely inside another without any
                // transverse crossings. Only test strict bounds containment.
                let (inner, outer) = if lo.cmpgt(min).all() && hi.cmplt(max).all() {
                    (x, y)
                } else if min.cmpgt(lo).all() && max.cmplt(hi).all() {
                    (y, x)
                } else {
                    continue;
                };
                let item = &scene.parts[inner];
                let sample = item.frame.point(item.mesh.points[0]);
                if !super::motion::inside(sample, &scene.parts[outer]) {
                    continue;
                }
                enclosures += 1;
                ("possible_enclosure", sample)
            };
            let group = groups.entry((kind, sa, sb)).or_default();
            group.hits.push((a, b, point, overlap));
            group.changed |= changed.contains(a) || changed.contains(b);
        }
    }
    let mut crossings = 0;
    for ((kind, sa, sb), group) in groups {
        if kind == "crossing" {
            crossings += group.hits.len();
        }
        let mut a_set = BTreeSet::new();
        let mut b_set = BTreeSet::new();
        for &(a, b, ..) in &group.hits {
            a_set.insert(a);
            b_set.insert(b);
            if sa == sb {
                a_set.insert(b);
                b_set.insert(a);
            }
        }
        let (a, b, pt, extent) = *group
            .hits
            .iter()
            .find(|(a, b, ..)| changed.contains(a) || changed.contains(b))
            .unwrap_or(&group.hits[0]);
        let class = |key, used: &BTreeSet<&str>| {
            let peers = &families[key];
            (peers.len() >= 3 && used.len() * 2 <= peers.len()).then_some(peers.len() / used.len())
        };
        let ra = class(sa, &a_set).unwrap_or(0);
        let rb = class(sb, &b_set).unwrap_or(0);
        let (a, b, family, used) = if rb > ra {
            (b, a, sb, b_set)
        } else {
            (a, b, sa, a_set)
        };
        let outlier = ra.max(rb) > 0;
        let priority = if outlier {
            100 + ra.max(rb).min(60)
                + if ra > 0 && rb > 0 && group.hits.len() > 1 {
                    35
                } else {
                    0
                }
        } else if kind == "near_gap" {
            55
        } else if group.hits.len() == 1 {
            35
        } else {
            15
        };
        let hint = if kind == "possible_enclosure" {
            "Check that this part belongs inside the surrounding solid. Inspect a section or provide a cavity."
        } else if kind == "near_gap" {
            "Check the nearest disconnected bounds for a missed seat or intended air gap."
        } else if outlier {
            "Compare the exceptional copy with its peers. Check the pivot, pitch and end margins."
        } else {
            "Inspect both surfaces. Bound an intended insertion with a joint."
        };
        let mut row = issue(
            scene,
            kind,
            a,
            Some(b),
            pt,
            priority + usize::from(group.changed) * 50,
            hint,
        );
        row["dimensions_mm"] = json!((bounds[a][1] - bounds[a][0]) * 1000.);
        row["affected"] = json!(used.len());
        row["instances"] = json!(families[family].len());
        row["outlier"] = json!(outlier);
        row["pairs"] = json!(group.hits.len());
        row["examples"] = json!(
            group
                .hits
                .iter()
                .take(4)
                .map(|p| [p.0, p.1])
                .collect::<Vec<_>>()
        );
        row["bounds_overlap_mm"] = json!(extent * 1000.);
        row["typical"] = json!(families[family].iter().find(|id| !used.contains(**id)));
        rows.push(row);
    }
    if scene.groups.len() > 1 {
        let main = scene.groups.iter().max_by_key(|g| g.len()).unwrap();
        for g in scene.groups.iter().filter(|g| *g != main).take(64) {
            let id = &g[0];
            let mut r = issue(
                scene,
                "isolated_group",
                id,
                None,
                middle(bounds[id.as_str()]),
                60,
                "Check load-bearing contact or declare the intended separation.",
            );
            r["members"] = json!(g.len());
            rows.push(r);
        }
    }
    for peers in families.values().filter(|v| v.len() >= 4) {
        // Axis-aligned rows and grids have a shared datum on one or two axes.
        for axis in 0..3 {
            let mut positions = peers
                .iter()
                .map(|&id| (middle(bounds[id])[axis], id))
                .collect::<Vec<_>>();
            positions.sort_by(|a, b| a.0.total_cmp(&b.0));
            let (mid, typical) = positions[positions.len() / 2];
            let bad = positions
                .iter()
                .filter(|(p, _)| (p - mid).abs() > 0.0001)
                .collect::<Vec<_>>();
            if bad.len() != 1 {
                continue;
            }
            let &(v, id) = bad[0];
            let mut r = issue(
                scene,
                "row_alignment",
                id,
                Some(typical),
                middle(bounds[id]),
                92,
                "Compare this centre with the common datum of the repeated parts.",
            );
            r["axis"] = json!(["x", "y", "z"][axis]);
            r["offset_mm"] = json!((v - mid) * 1000.);
            r["instances"] = json!(peers.len());
            rows.push(r);
        }
    }
    let mut ends = BTreeMap::new();
    for p in &asset.parts {
        if let Form::Pipe { from, to, .. } = &p.form
            && let Some(part) = scene.parts.get(&p.id)
        {
            for (end, anchor) in [("start", from), ("end", to)] {
                let Some((id, _)) = anchor.split_once('.') else {
                    continue;
                };
                let Some(host) = scene.parts.get(id) else {
                    continue;
                };
                let Ok(point) = part.anchor(end).map(|v| v.p) else {
                    continue;
                };
                let gap = host
                    .mesh
                    .triangles
                    .iter()
                    .map(|t| {
                        crate::contact::distance2(
                            point,
                            t.map(|i| host.frame.point(host.mesh.points[i])),
                        )
                    })
                    .fold(f32::INFINITY, f32::min)
                    .sqrt();
                if gap > 0.0001 {
                    let r=ends.entry((source(scene,&p.id),end)).or_insert_with(||issue(scene,"pipe_endpoint",&p.id,Some(id),point,105,"Endpoint centre misses the host surface. Check open sockets or an offset anchor."));
                    r["gap_mm"] = json!(gap * 1000.);
                    r["end"] = json!(end);
                    r["affected"] = json!(r["affected"].as_u64().unwrap_or(0) + 1);
                }
            }
        }
    }
    rows.extend(ends.into_values());
    let mut inferred = super::geometry::Audit::default();
    if super::motion::run(asset, scene, &super::Plan::default(), &mut inferred, true).is_err() {
        truncated = true;
    }
    for check in &inferred.checks {
        if let Some(mut item) = failure(scene, check) {
            item["state"] = json!("candidate");
            item["priority"] = json!(95);
            rows.push(item);
        }
    }
    let mut approaches = BTreeMap::new();
    let mut inspected = 0;
    for p in &asset.parts {
        if p.access.is_some()
            || !p.id.split('_').any(|s| {
                matches!(
                    s,
                    "button" | "knob" | "switch" | "lever" | "door" | "ladder" | "control" | "key"
                )
            })
        {
            continue;
        }
        let Some(part) = scene.parts.get(&p.id) else {
            continue;
        };
        if inspected >= 64 {
            truncated = true;
            break;
        }
        inspected += 1;
        let Ok(frame) = part.anchor("top") else {
            continue;
        };
        let [lo, hi] = part.mesh.bounds();
        let size = [(hi.x - lo.x) * 0.6, (hi.z - lo.z) * 0.6];
        let depth = size[0].max(size[1]).clamp(0.005, 0.5);
        let radius = depth + size[0] + size[1];
        let hit = bounds
            .iter()
            .filter(|(id, _)| **id != p.id)
            .filter(|(_, b)| frame.p.distance(frame.p.clamp(b[0], b[1])) < radius)
            .filter_map(|(&id, _)| {
                super::probes::access::candidate(frame, size, depth, &scene.parts[id])
                    .map(|(d, q)| (id, d, q))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((id, d, q)) = hit {
            let r = approaches
                .entry((source(scene, &p.id), source(scene, id)))
                .or_insert_with(|| {
                    issue(
                        scene,
                        "possible_obstruction",
                        &p.id,
                        Some(id),
                        q,
                        86,
                        "Local top appears obstructed. Specify a working envelope with access.",
                    )
                });
            r["clear_depth_mm"] = json!(d * 1000.);
        }
    }
    rows.extend(approaches.into_values());
    let balance = balance::screen(scene, &mut rows);
    truncated |= bearings["omitted"] != 0;
    rows.sort_by_key(|r| std::cmp::Reverse(r["priority"].as_u64()));
    let count = rows.len();
    rows.truncate(128);
    json!({"state":"advisory","balance":balance,"bearings":bearings,"crossings":crossings,"possible_enclosures":enclosures,"groups":count,"nearby_pairs":nearby,"declared_joints":suppressed,
        "scan_truncated":truncated,"omitted_groups":count-rows.len(),"findings":rows})
}
pub fn brief(report: &Value, n: usize) -> Value {
    let mut out = report.clone();
    if let Some(v) = out["findings"].as_array_mut() {
        v.truncate(n);
    }
    out["omitted_groups"] = json!(out["groups"].as_u64().unwrap_or(0).saturating_sub(n as u64));
    out
}

fn failure(scene: &Scene, c: &Value) -> Option<Value> {
    if c["ok"] != false {
        return None;
    }
    let id = c["moving"].as_str().or_else(|| c["part"].as_str())?;
    let kind = c["kind"].as_str()?;
    let hint = match kind {
        "travel" => "Inspect the moving part and blocker at the reported fraction.",
        "joint" => "Restore contact within the insertion limit.",
        "reach" => "Adjust the working height relative to the datum.",
        "access" => "Clear the required approach volume.",
        _ => return None,
    };
    let other = c["blocker"].as_str().or_else(|| c["host"].as_str());
    let point = serde_json::from_value(c["position"].clone()).ok()?;
    let mut r = issue(scene, kind, id, other, point, 500, hint);
    r["state"] = json!("failed");
    r["measurement"] = c.clone();
    Some(r)
}

pub fn prioritize(scene: &Scene, report: &mut Value, checks: &[Value]) {
    let mut rows = Vec::new();
    let mut seen = BTreeSet::new();
    for c in checks {
        if let Some(item) = failure(scene, c)
            && seen.insert((
                item["kind"].to_string(),
                source(scene, item["part"].as_str().unwrap()).to_owned(),
                item["other_source"].to_string(),
            ))
        {
            rows.push(item);
        }
    }
    let total = report["groups"].as_u64().unwrap_or_default() + rows.len() as u64;
    if let Some(v) = report["findings"].as_array_mut() {
        rows.append(v);
        rows.truncate(128);
        *v = rows;
    }
    report["groups"] = json!(total);
    report["omitted_groups"] = json!(total.saturating_sub(128));
}
