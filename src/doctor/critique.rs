//! Merge measured failures, unmeasured requirements and visual leads. Only
//! declared checks gate the result. The brief links back to the full records.
use super::{Options, read};
use meshwright::{
    Result, Scene, Trace,
    render::feedback::{diagnostic_views, surface_risk},
    spec::Asset,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

fn rows<'a>(v: &'a Value, k: &str) -> impl Iterator<Item = &'a Value> {
    v[k].as_array().into_iter().flatten()
}

fn subject<'a>(scene: &Scene, v: &'a Value) -> Option<&'a str> {
    [
        "part", "surface", "target", "host", "from", "edge", "moving",
    ]
    .into_iter()
    .filter_map(|k| v[k].as_str())
    .chain(v["edges"][0].as_str())
    .map(|s| s.split('.').next().unwrap())
    .find(|id| scene.parts.contains_key(*id))
}

struct Finding {
    priority: u32,
    body: Value,
}

fn collect(
    asset: &Asset,
    scene: &Scene,
    level: &Value,
    review: &Value,
    physical: &Value,
) -> Vec<Finding> {
    let mut list = vec![];
    let mut add = |priority: u32,
                   kind: &str,
                   state: &str,
                   item: &Value,
                   property: &str,
                   repair: &str| {
        let part = subject(scene, item);
        let source = part.and_then(|id| scene.parts[id].source.as_ref());
        let mut v = json!({"part":part,"source":source,"kind":kind,"state":state,"property":property,"repair":item["repair"].as_str().unwrap_or(repair)});
        if let Some(name) = item["name"].as_str() {
            v["name"] = json!(name)
        }
        if level["coverage"][property]["state"] == "untested" {
            v["untested"] = json!(property)
        }
        for k in [
            "other",
            "from",
            "to",
            "position",
            "number",
            "related",
            "crop",
            "overlay",
            "reason",
            "error",
            "blocker",
            "host",
            "section_plot",
        ] {
            if !item[k].is_null() && item[k] != json!([]) {
                v[k] = item[k].clone()
            }
        }
        let m = item.get("measurement").unwrap_or(item);
        for k in [
            "name",
            "relation",
            "measure",
            "value",
            "target",
            "tolerance",
            "unit",
            "error",
            "from",
            "to",
            "axis",
            "axes",
            "station",
            "t",
            "edge",
            "first_excess_t",
            "inflections",
            "max_inflections",
            "turn_deg",
            "section_plot",
            "limit_deg",
            "angle_deg",
            "with_reversals",
            "complete_sections",
            "reversals",
            "opposing_turn_deg",
            "gap_mm",
            "penetration_mm",
            "normal_deg",
            "clearance_mm",
            "max_gap_mm",
            "max_normal_angle_deg",
            "depth_mm",
            "clear_depth_mm",
            "min_face_width_mm",
            "sag_mm",
            "error_mm",
            "roll_deg",
            "affected",
        ] {
            if !m[k].is_null() {
                v["measurement"][k] = m[k].clone()
            }
        }
        list.push(Finding { priority, body: v });
    };
    for fit in rows(level, "fit_examples").filter(|f| f["ok"] == false) {
        add(
            1000,
            fit["kind"].as_str().unwrap_or("fit"),
            "failed",
            fit,
            "fits",
            "Check the fitted part, support and footprint limits.",
        );
    }
    for (field, property) in [
        ("reference_views", "references"),
        ("depths", "depths"),
        ("sections", "sections"),
        ("bends", "bends"),
        ("sculpts", "sculpts"),
        ("seams", "seams"),
    ] {
        for v in rows(review, field) {
            let failed = if field == "seams" {
                v["status"] != "complete"
            } else {
                v["ok"] == false
            };
            if failed || field != "seams" && v["ok"].is_null() {
                add(
                    if failed { 990 } else { 950 },
                    property,
                    if failed { "failed" } else { "unchecked" },
                    v,
                    property,
                    "Read the named check in review.json and inspect its measured span.",
                );
            }
        }
    }
    for v in rows(review, "issues") {
        let kind = v["kind"].as_str().unwrap_or("review");
        let glass = subject(scene, v)
            .is_some_and(|id| asset.materials[&scene.parts[id].material].transmission > 0.);
        let (score, property) = match kind {
            "contract" => (980, "contracts"),
            "possible_inflection" => (if glass { 880 } else { 680 }, "rails"),
            "possible_gap" => (605, "visibility"),
            "possible_roll" => (670, "profiles"),
            "possible_faceting" => (460, "quality"),
            "normal_jump" => (660, "smooth"),
            _ => (500, kind),
        };
        let state = v["state"].as_str().unwrap_or("candidate");
        add(
            if state == "failed" { 980 } else { score },
            kind,
            state,
            v,
            property,
            "Inspect this location in the saved review view.",
        );
    }
    for id in scene.parts.keys() {
        if let Some(risk) = surface_risk(asset, scene, id) {
            let glass = asset.materials[&scene.parts[id].material].transmission > 0.;
            let score = if risk.reason == "inspect_transmission" {
                520
            } else if glass {
                765
            } else {
                540
            };
            add(
                score + risk.score as u32 / 2,
                risk.reason,
                "candidate",
                &json!({"part":id,"measurement":risk.measurement}),
                "sections",
                if glass {
                    "Compare reflected stripes with the transmitted grid and constrain the pane independently."
                } else {
                    "Inspect the signed turns in the section. Adjust adjacent controls if the reversal is unintended."
                },
            );
        }
    }
    for v in rows(physical, "findings").filter(|v| v["state"] == "candidate") {
        let kind = v["kind"].as_str().unwrap_or("physical");
        add(
            490 + v["priority"].as_u64().unwrap_or_default().min(140) as u32,
            kind,
            "candidate",
            v,
            if kind == "near_gap" {
                "contact"
            } else {
                "clearance"
            },
            "Check the assembly fit at the marked position.",
        );
    }
    for pair in rows(review, "inferred_seams") {
        let priority = pair["max_normal_angle_deg"].as_f64().unwrap_or(0.).min(90.) as u32;
        add(
            440 + priority,
            "unverified_join",
            "candidate",
            pair,
            "seams",
            "Inspect the inferred pair. Declare the intended join or mark a genuinely free edge.",
        );
    }
    list.sort_by_key(|r| std::cmp::Reverse(r.priority));
    list
}

fn group(list: Vec<Finding>) -> Vec<Value> {
    let mut groups = BTreeMap::new();
    let mut out: Vec<Value> = vec![];
    let mut kinds = BTreeSet::new();
    for row in list {
        let mut v = row.body;
        if v["state"] == "candidate"
            && let Some(part) = v["part"].as_str()
        {
            let key = super::family(part).to_owned();
            if let Some(&i) = groups.get(&key) {
                let first: &mut Value = &mut out[i];
                let members = first["members"].as_array_mut().unwrap();
                if !members.contains(&v["part"]) {
                    members.push(v["part"].clone());
                }
                first["observations"] = json!(first["observations"].as_u64().unwrap() + 1);
                first["additional"].as_array_mut().unwrap().push(v);
                continue;
            }
            groups.insert(key, out.len());
            v["members"] = json!([part]);
            v["observations"] = json!(1);
            v["additional"] = json!([]);
        }
        let kind = v["kind"].as_str().unwrap().to_string();
        let repeated = !kinds.insert(kind);
        v["priority"] = json!(if repeated && v["state"] == "candidate" {
            row.priority.saturating_sub(140)
        } else {
            row.priority
        });
        out.push(v);
    }
    out.sort_by_key(|r| std::cmp::Reverse(r["priority"].as_u64()));
    out
}

pub fn run(
    asset: &Asset,
    scene: &Scene,
    file: &Path,
    base: &Path,
    args: &[String],
    lod: u8,
    trace: Option<&Trace>,
) -> Result<Value> {
    let mut options = Options {
        out: base.join("critique"),
        ..Default::default()
    };
    let mut focus = None;
    let mut limit = 6;
    let mut images = true;
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        match flag.as_str() {
            "--part" => {
                let id = it.next().ok_or("expected instance ID")?;
                if !scene.parts.contains_key(id) {
                    return Err(format!("unknown instance '{id}'"));
                }
                focus = Some(id);
            }
            "--plan" => options.plan = Some(it.next().ok_or("expected plan path")?.into()),
            "--out" => options.out = it.next().ok_or("expected output directory")?.into(),
            "--limit" => {
                limit = it
                    .next()
                    .and_then(|s| s.parse::<usize>().ok())
                    .filter(|n| (1..=32).contains(n))
                    .ok_or("critique --limit needs 1..32")?
            }
            "--no-closeups" => images = false,
            _ => return Err(format!("unknown critique option {flag}")),
        }
    }
    let dir = options.out.join(format!("lod{lod}"));
    let level = options.level(asset, scene, file, lod, None)?;
    let review = read(&dir.join("review.json"))?;
    let physical = read(&dir.join("physical.json"))?;
    let mut list = collect(asset, scene, &level, &review, &physical);
    if let Some(id) = focus {
        // Keep all declared checks and their status in the full report. Put
        // the selected part first even when its only issues are advisory.
        let mut matched = false;
        for row in &mut list {
            if row.body["part"] == id.as_str() {
                matched = true;
                row.priority += 2000;
            }
        }
        if !matched {
            list.push(Finding{priority:2000,body:json!({"state":"inspection","part":id,"source":scene.parts[id].source,"kind":"requested","repair":"Inspect the saved views. No ranked finding identified this instance."})});
        }
        list.sort_by_key(|r| std::cmp::Reverse(r.priority));
    }
    let mut findings = group(list);
    let mut brief = vec![];
    for (i, v) in findings.iter_mut().take(limit).enumerate() {
        let mut short = v.clone();
        let id = v["part"].as_str().map(String::from);
        if let Some(id) = id {
            if let Some(trace) = trace {
                let mut hit = json!({"id":id});
                trace.annotate(scene, &mut hit);
                if let Some(src) = hit["design"].get("authored") {
                    v["authored"] = src.clone();
                    // Do not imply that the first lexical dependency caused the problem.
                    if let Some(c) = rows(src, "functions")
                        .last()
                        .or_else(|| rows(src, "controls").next())
                    {
                        short["dependency"] = c.clone();
                    }
                }
            }
            if images {
                let path = dir.join(format!("feature-{:02}", i + 1));
                let evidence = diagnostic_views(asset, scene, &id, &path)?;
                short["sheet"] = evidence["sheet"].clone();
                if let Some(grid) = evidence.get("grid") {
                    if let Some(px) = grid["p95_shift_px"].as_f64() {
                        short["grid_p95_px"] = json!((px * 100.).round() / 100.);
                    }
                    if grid["unresolved"] != 0 {
                        short["grid_unresolved"] = grid["unresolved"].clone();
                    }
                }
                short["crop"] = json!(path);
                if !evidence["blocker"].is_null() {
                    short["occluded_by"] = evidence["blocker"]["id"].clone();
                }
                v["evidence"] = evidence;
            }
        }
        if let Some(obj) = short.as_object_mut() {
            obj.remove("priority");
            obj.remove("additional");
            obj.remove("position");
            if let Some(Value::Array(members)) = obj.remove("members")
                && members.len() > 1
            {
                obj.insert("variants".into(), json!(members.len()));
            }
            if obj.get("observations") == Some(&json!(1)) {
                obj.remove("observations");
            }
            if obj.get("untested").is_some() {
                obj.remove("property");
            }
            obj.retain(|_, val| !val.is_null());
        }
        brief.push(short);
    }
    let summary = dir.join("critique.json");
    let status = if level["ok"] == false {
        "blocked"
    } else if level["scope"] == "discovery_only" {
        "discovery_only"
    } else {
        "declared_checks_passed"
    };
    let result = json!({"ok":level["ok"],"status":status,"lod":lod,"name":asset.name,
        "edge_coverage":level["edge_coverage"],"untested":level["untested"],"review_failures":level["failures"],"failed_fits":level["coverage"]["fits"]["failed"],"unchecked":level["unchecked"],
        "physical_scan_truncated":physical["scan_truncated"],"physical_groups_omitted":physical["omitted_groups"],"omitted":findings.len()-brief.len(),"priorities":brief,"summary":summary});
    fs::write(
        &summary,
        serde_json::to_vec_pretty(&json!({"brief":result,"level":level,"findings":findings}))
            .map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(result)
}
