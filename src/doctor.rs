//! Delivery gate. Keep evidence in the review directory and return one example
//! per cause, so large repeat groups don't crowd out independent problems.
use meshwright::{Compiler, Result, Scene, render, spec::Asset, warnings};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

mod critique;
pub use critique::run as critique;

// A presentation heuristic for discovery only. Keep explicit failures
// separate even when instances have similar names.
pub(super) fn family(id: &str) -> &str {
    let base = id.split('[').next().unwrap();
    let stem = base.trim_end_matches(|c: char| c.is_ascii_digit() || c == '_');
    let stem = if stem.is_empty() { base } else { stem };
    if stem.starts_with(['L', 'R']) && stem.as_bytes().get(1).is_some_and(u8::is_ascii_uppercase) {
        &stem[1..]
    } else {
        stem
    }
}

pub fn read(path: &Path) -> Result<Value> {
    let data = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_slice(&data).map_err(|e| format!("{}: {e}", path.display()))
}
pub fn explain(path: &Path, n: &str) -> Result<Value> {
    let report = read(path)?;
    let index = n
        .parse::<usize>()
        .ok()
        .and_then(|i| i.checked_sub(1))
        .ok_or("issues are numbered from 1")?;
    let issue = report["issues"]
        .get(index)
        .ok_or("no such issue in this review report")?;
    Ok(json!({"ok":true,"report":path,"lod":report["lod"],"number":index+1,"issue":issue}))
}
pub fn plan(file: &Path) -> Option<PathBuf> {
    let p = file.with_extension("review.json");
    p.exists().then_some(p)
}

pub fn coverage(audit: &Value, review: &Value) -> Value {
    let mut c = review["coverage"].as_object().cloned().unwrap_or_else(|| {
        meshwright::review::empty_coverage()
            .as_object()
            .unwrap()
            .clone()
    });
    c.insert(
        "fits".into(),
        json!({"tested":audit["fit_count"],"failed":audit["failed_fits"]}),
    );
    for v in c.values_mut() {
        v["state"] = json!(if v["failed"].as_u64().unwrap_or(0) > 0 {
            "failed"
        } else if v["unchecked"].as_u64().unwrap_or(0) > 0 {
            "unchecked"
        } else if v["tested"].as_u64().unwrap_or(0) == 0 {
            "untested"
        } else {
            "passed"
        });
    }
    Value::Object(c)
}

fn causes(report: &Value) -> Vec<Value> {
    let mut groups = BTreeMap::new();
    for (i, item) in report["issues"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        let key = (
            item["state"].as_str(),
            item["kind"].as_str(),
            item["measurement"]["group"]
                .as_str()
                .or_else(|| {
                    item["part"]
                        .as_str()
                        .filter(|_| item["state"] == "candidate")
                        .map(family)
                })
                .or_else(|| item["source"].as_str())
                .or_else(|| item["part"].as_str()),
            item["measurement"]["name"].as_str(),
        );
        let group = groups.entry(key).or_insert((0usize, i, item));
        group.0 += item["measurement"]["affected"].as_u64().unwrap_or(1) as usize;
    }
    let mut groups = groups.into_values().collect::<Vec<_>>();
    groups
        .sort_by_key(|(count, i, item)| (item["state"] != "failed", std::cmp::Reverse(*count), *i));
    let mut seen = std::collections::BTreeSet::new();
    let mut prioritized = groups
        .into_iter()
        .map(|(count, i, item)| {
            let repeated = !seen.insert(item["kind"].as_str());
            let candidate =
                if item["kind"] == "possible_roll" || item["kind"] == "possible_inflection" {
                    1
                } else if item["state"] == "candidate" || item["kind"] == "possible_gap" {
                    2
                } else {
                    0
                };
            (candidate, repeated, count, i, item)
        })
        .collect::<Vec<_>>();
    prioritized.sort_by_key(|(candidate, repeated, ..)| (*candidate, *repeated));
    prioritized
        .iter()
        .take(6)
        .map(|(_, _, count, i, item)| {
            let mut v = json!({"count":count,"issue":i+1});
            for key in [
                "kind", "state", "part", "source", "related", "hint", "advice", "crop", "view",
                "repair",
            ] {
                if !item[key].is_null() && (key != "view" || item[key].is_string()) {
                    v[key] = item[key].clone();
                }
            }
            for k in [
                "edge",
                "axes",
                "first_excess_t",
                "section_plot",
                "overlay",
                "camera",
                "blocker",
                "roll_deg",
                "center_slope_deg",
                "sag_mm",
                "error_mm",
            ] {
                if let Some(value) = item["measurement"].get(k) {
                    v[k] = value.clone();
                }
            }
            v
        })
        .collect()
}

#[derive(Default)]
pub struct Options {
    pub plan: Option<PathBuf>,
    pub require: Vec<String>,
    pub out: PathBuf,
    pub risks: bool,
    pub physical: bool,
}
impl Options {
    pub fn level(
        &self,
        asset: &Asset,
        scene: &Scene,
        file: &Path,
        lod: u8,
        mut cache: Option<&mut meshwright::review::ClearanceCache>,
    ) -> Result<Value> {
        let dir = self.out.join(format!("lod{lod}"));
        let plan = self.plan.clone().or_else(|| plan(file));
        let result = meshwright::review::run_cached(
            asset,
            scene,
            lod,
            plan.as_deref(),
            &dir,
            (file != Path::new("-")).then_some(file),
            cache.as_deref_mut(),
        )?;
        let report = read(&dir.join("review.json"))?;
        let audit = warnings::audit(asset, scene, lod, true);
        let counts = coverage(&audit, &result);
        let mut missing = Vec::new();
        for key in &self.require {
            let category = counts
                .get(key)
                .ok_or_else(|| format!("unknown coverage category '{key}'"))?;
            if category["state"] == "untested" {
                missing.push(key);
            }
        }
        let ok = missing.is_empty() && audit["ok"] == true && result["ok"] == true;
        let untested = counts
            .as_object()
            .unwrap()
            .iter()
            .filter_map(|(name, v)| (v["state"] == "untested").then_some(name))
            .collect::<Vec<_>>();
        let scope = if plan.is_none()
            && asset.review.is_empty()
            && asset.topology.is_empty()
            && counts["fits"]["tested"] == 0
            && counts["references"]["state"] == "untested"
        {
            "discovery_only"
        } else {
            "declared_checks"
        };
        let mut out = json!({"edge_coverage":report["edge_coverage"],"scope":scope,"untested":untested,"lod":lod,"ok":ok,"coverage":counts,"missing":missing,"plan":plan,"causes":causes(&report),
            "report":result["report"],"failures":result["failures"],"unchecked":result["unchecked"],"candidates":result["candidates"],
            "shading_advisories":audit["shading"]["advisories"],"fit_examples":audit["fits"]});
        if let Some(cache) = cache {
            out["reused_crossing_tests"] = json!(cache.reused);
        }
        let mut physical = meshwright::review::physical::discover(asset, scene, &[]);
        if let Some(checks) = report["geometry_checks"].as_array() {
            meshwright::review::physical::prioritize(scene, &mut physical, checks);
        }
        if self.physical && self.risks {
            render::risks::assembly_sheets(asset, scene, &mut physical, &dir)?;
        }
        let path = dir.join("physical.json");
        fs::write(
            &path,
            serde_json::to_vec_pretty(&physical).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        out["physical"] =
            meshwright::review::physical::brief(&physical, if self.physical { 6 } else { 1 });
        out["physical"]["report"] = json!(path);
        if self.risks {
            let view = render::capture_view(scene, 640, 33., 19.)?;
            let camera = dir.join("overview.json");
            let image = dir.join("overview.png");
            view.save(camera.to_str().ok_or("invalid review output path")?)?;
            fs::write(&image, render::render_view(asset, scene, &view, "beauty")?)
                .map_err(|e| e.to_string())?;
            out["overview"] = json!({"view":camera,"image":image});
            out["closeups"] = render::risks::run(asset, scene, &dir.join("closeups"))?;
        }
        Ok(out)
    }
}
pub fn run(
    asset: &Asset,
    scene: &Scene,
    file: &Path,
    base: &Path,
    args: &[String],
    lod: u8,
) -> Result<Value> {
    let mut options = Options {
        out: base.join("doctor"),
        risks: true,
        ..Default::default()
    };
    let mut all = false;
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        match flag.as_str() {
            "--plan" => options.plan = Some(it.next().ok_or("expected plan path")?.into()),
            "--out" => options.out = it.next().ok_or("expected output directory")?.into(),
            "--require" => options.require.extend(
                it.next()
                    .ok_or("expected coverage categories")?
                    .split(',')
                    .map(String::from),
            ),
            "--all-lods" => all = true,
            "--physical" => options.physical = true,
            "--no-closeups" => options.risks = false,
            _ => return Err(format!("unknown doctor option {flag}")),
        }
    }
    if lod != 0 && all {
        return Err("select one LOD or --all-lods".into());
    }
    let mut levels = vec![options.level(asset, scene, file, lod, None)?];
    if all {
        let compiler = Compiler::new(asset)?;
        options.risks = false;
        for level in 1..=2 {
            levels.push(options.level(asset, &compiler.lod(level)?, file, level, None)?);
        }
    }
    let summary = options.out.join("doctor.json");
    let ok = levels.iter().all(|l| l["ok"] == true);
    let status = if !ok {
        "blocked"
    } else if levels.iter().any(|l| l["scope"] == "discovery_only") {
        "discovery_only"
    } else {
        "declared_checks_passed"
    };
    let result =
        json!({"ok":ok,"status":status,"name":asset.name,"levels":levels,"summary":summary});
    fs::write(
        &summary,
        serde_json::to_vec_pretty(&result).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(result)
}
pub fn build_coverage(report: &Value) -> Value {
    let review = report["checks"]
        .as_array()
        .into_iter()
        .flatten()
        .find_map(|c| c.get("review"))
        .unwrap_or(&Value::Null);
    coverage(&report["audit"], review)
}
