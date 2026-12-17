//! Optional file-backed deltas. One last successful check per canonical source and LOD.
use meshwright::{
    Result, Scene,
    camera::View,
    render::{
        feedback::{Revision, fixed_closeup, framing, rank},
        render_view,
    },
    spec::Asset,
    warnings,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
};

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Options {
    pub part: Option<String>,
    pub angle: Option<[f32; 2]>,
    pub min_visible: Option<f64>,
    pub out: Option<PathBuf>,
    #[serde(default)]
    pub strict: bool,
    #[serde(default)]
    pub brief: bool,
    #[serde(default)]
    pub physical: bool,
}

#[derive(Deserialize, Serialize, Clone)]
struct Pin {
    view: View,
    minimum: f64,
}

#[derive(Deserialize, Serialize)]
struct Record {
    id: String,
    view: View,
    digest: u64,
    reason: String,
}
fn write(path: &Path, data: &[u8]) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&tmp, data)
        .and_then(|_| fs::rename(tmp, path))
        .map_err(|e| e.to_string())
}
fn frames(root: &Path, prev: Option<&Revision>) -> BTreeMap<String, (View, Vec<u8>, String)> {
    let Some(prev) = prev else {
        return BTreeMap::new();
    };
    (1..=4)
        .filter_map(|i| {
            let p = root.join(format!("crop-{i}"));
            let r: Record = serde_json::from_slice(&fs::read(p.join("frame.json")).ok()?).ok()?;
            if r.digest != prev.digest() || r.view.width != 288 {
                return None;
            }
            Some((
                r.id,
                (r.view, fs::read(p.join("assembly.png")).ok()?, r.reason),
            ))
        })
        .collect()
}
impl Options {
    pub fn report(
        &self,
        asset: &Asset,
        scene: &Scene,
        lod: u8,
        now: &Revision,
        prev: Option<&Revision>,
        prior_scene: Option<(&Asset, &Scene)>,
    ) -> Result<Value> {
        if self.min_visible.is_some() && self.part.is_none() {
            return Err("--min-visible requires --part".into());
        }
        let (mut result, changed) = now.compare(prev, lod);
        let audit = warnings::audit(asset, scene, lod, false);
        let edges = meshwright::review::source_edges(scene)?;
        result["review_scope"] =
            json!({"source_only":edges,"fits_tested":audit["fit_count"],"next":"critique"});
        result["failed_fits"] = audit["failed_fits"].clone();
        result["shading_advisories"] = audit["shading"]["advisories"].clone();
        if audit["ok"] == false {
            result["ok"] = json!(!self.strict);
            result["first_fit"] = audit["fits"]
                .as_array()
                .and_then(|v| v.iter().find(|f| f["ok"] == false))
                .cloned()
                .unwrap_or_default();
        }
        if self.physical {
            let mut r = meshwright::review::physical::discover(asset, scene, &changed);
            meshwright::review::physical::prioritize(
                scene,
                &mut r,
                audit["fits"].as_array().unwrap(),
            );
            if let Some(dir) = &self.out {
                meshwright::render::risks::assembly_sheets(asset, scene, &mut r, dir)?;
            }
            result["physical"] =
                meshwright::review::physical::brief(&r, if self.brief { 1 } else { 6 });
        }
        if self.brief && self.part.is_none() && self.out.is_none() && edges["skin_edges"] != 0 {
            let mut candidates = scene
                .parts
                .keys()
                .filter(|id| prev.is_none() || changed.binary_search(id).is_ok())
                .filter_map(|id| meshwright::render::feedback::surface_risk(asset, scene, id))
                .collect::<Vec<_>>();
            candidates.sort_by(|a, b| b.score.total_cmp(&a.score));
            let mut seen = std::collections::BTreeSet::new();
            let leads=candidates.iter().filter(|r|seen.insert(crate::doctor::family(&r.id))).take(2)
                .map(|r|json!({"part":r.id,"source":scene.parts[&r.id].source,"reason":r.reason,"measurement":r.measurement}))
                .collect::<Vec<_>>();
            if !leads.is_empty() {
                result["surface_candidates"] = json!(leads);
            }
        }
        if self.part.is_some() || self.out.is_some() {
            let baseline = prev.is_none();
            let ids = if let Some(part) = &self.part {
                if !scene.parts.contains_key(part) {
                    return Err(format!("unknown instance '{part}'"));
                }
                vec![part.clone()]
            } else if baseline {
                scene.parts.keys().cloned().collect()
            } else {
                changed
            };
            let risks = rank(asset, scene, &ids, &audit);
            let old = self
                .out
                .as_deref()
                .map(|p| frames(p, prev))
                .unwrap_or_default();
            let mut views = vec![];
            let mut seen = std::collections::BTreeSet::new();
            for (i, r) in risks
                .iter()
                .filter(|r| {
                    !self.brief
                        || r.score >= 140.
                        || seen.insert((crate::doctor::family(&r.id), r.reason))
                })
                .take(if baseline { 4 } else { 2 })
                .enumerate()
            {
                let id = &r.id;
                let dir = self
                    .out
                    .as_ref()
                    .map(|root| root.join(format!("crop-{}", i + 1)));
                let saved = old.get(id).filter(|(_, _, reason)| {
                    self.angle.is_none() && (self.part.is_some() || reason == r.reason)
                });
                let view = if let Some((v, _, _)) = saved {
                    v.clone()
                } else {
                    framing(scene, id, self.angle, self.part.is_none().then_some(r))?
                };
                let mut v = fixed_closeup(asset, scene, id, &view, dir.as_deref())?;
                v["reason"] = json!(r.reason);
                v["measurement"] = r.measurement.clone();
                v["instances"] = json!(r.copies);
                v["source"] = json!(scene.parts[id].source);
                if let Some(path) = dir {
                    let before = path.join("before.png");
                    if let Some((a, s)) = prior_scene {
                        write(&before, &render_view(a, s, &view, "beauty")?)?;
                        v["before"] = json!(before);
                    } else if let Some((_, bytes, _)) = saved {
                        write(&before, bytes)?;
                        v["before"] = json!(before);
                    } else if before.is_file() {
                        fs::remove_file(before).map_err(|e| e.to_string())?;
                    }
                    let meta = Record {
                        id: id.clone(),
                        view,
                        digest: now.digest(),
                        reason: r.reason.into(),
                    };
                    write(
                        &path.join("frame.json"),
                        &serde_json::to_vec(&meta).map_err(|e| e.to_string())?,
                    )?;
                }
                if let Some(min) = self.min_visible {
                    if !(0.0..=1.0).contains(&min) {
                        return Err("minimum visibility must be in [0,1]".into());
                    }
                    v["min_visible"] = json!(min);
                    let ok = v["visible"].as_f64().is_some_and(|x| x >= min);
                    v["ok"] = json!(ok);
                    if !ok {
                        result["ok"] = json!(false);
                    }
                }
                views.push(v);
            }
            result["closeups"] = json!(views);
        }
        if self.brief {
            summarize(&mut result, scene);
        }
        Ok(result)
    }
}

/// Keep evidence and counts. Suppress repeated examples and unchanged boilerplate.
fn summarize(result: &mut Value, scene: &Scene) {
    for k in [
        "lod",
        "edits",
        "new_warnings",
        "repeated_uv",
        "removed_ids",
        "shading_advisories",
    ] {
        if k != "lod" || result[k] == 0 {
            result.as_object_mut().unwrap().remove(k);
        }
    }
    let mut groups = BTreeMap::new();
    for w in &scene.warnings {
        let code = w.split_ascii_whitespace().next().unwrap_or("other");
        let (count, first) = groups.entry(code).or_insert((0usize, w));
        *count += 1;
        if code.starts_with("W31") && *count == 1 {
            result["issues"][code] = json!(first);
        }
    }
    result["warnings"] = json!(
        groups
            .into_iter()
            .map(|(code, (n, _))| (code, n))
            .collect::<BTreeMap<_, _>>()
    );
    if let Some(first) = result.get_mut("first_fit").and_then(Value::as_object_mut) {
        first.retain(|k, _| {
            matches!(
                k.as_str(),
                "part"
                    | "host"
                    | "source"
                    | "error"
                    | "kind"
                    | "blocker"
                    | "moving"
                    | "travel_mm"
                    | "height_mm"
                    | "depth_mm"
                    | "clear_depth_mm"
                    | "angle_deg"
                    | "penetration_mm"
                    | "gap_mm"
                    | "missing"
                    | "limits"
                    | "fixes"
                    | "clearance_mm"
            )
        });
    }
    if let Some(views) = result.get_mut("closeups").and_then(Value::as_array_mut) {
        for view in views {
            view.as_object_mut().unwrap().remove("pixels");
            view.as_object_mut().unwrap().remove("depth_range_mm");
            if let Some(blocker) = view["blocker"]["id"].as_str() {
                view["blocker"] = json!(blocker);
            }
        }
    }
}

pub fn check(
    asset: &Asset,
    scene: &Scene,
    file: &str,
    lod: u8,
    mut args: &[String],
) -> Result<Value> {
    let mut opt = Options::default();
    let mut since = false;
    let mut pin = false;
    let mut unpin = false;
    while let Some((flag, rest)) = args.split_first() {
        args = rest;
        let mut next = || {
            let (value, tail) = args
                .split_first()
                .filter(|(s, _)| !s.starts_with("--"))
                .ok_or_else(|| format!("expected value for {flag}"))?;
            args = tail;
            Ok::<_, String>(value)
        };
        match flag.as_str() {
            "--pin" => {
                pin = true;
                since = true;
            }
            "--unpin" => {
                unpin = true;
                since = true;
            }
            "--physical" => opt.physical = true,
            "--brief" => opt.brief = true,
            "--strict" => opt.strict = true,
            "--since-last" => since = true,
            "--part" => opt.part = Some(next()?.clone()),
            "--angle" => {
                opt.angle = Some([
                    next()?.parse().map_err(|_| "invalid azimuth")?,
                    next()?.parse().map_err(|_| "invalid elevation")?,
                ])
            }
            "--min-visible" => {
                opt.min_visible = Some(next()?.parse().map_err(|_| "invalid visibility")?)
            }
            "--out" => opt.out = Some(next()?.into()),
            _ => return Err(format!("unknown --agent option {flag}")),
        }
    }
    if opt.out.is_some() && opt.part.is_none() && !since && !opt.physical {
        return Err("use --part or --since-last with --out".into());
    }
    let now = Revision::capture(asset, scene);
    let mut path = None;
    let mut prev = None;
    if since {
        if file == "-" {
            return Err("--since-last requires a file".into());
        }
        let mut h = DefaultHasher::new();
        fs::canonicalize(file)
            .map_err(|e| e.to_string())?
            .hash(&mut h);
        let dest = Path::new("out/.agent").join(format!("v1-{:016x}-{lod}.json", h.finish()));
        match fs::read(&dest) {
            Ok(bytes) => prev = serde_json::from_slice::<Revision>(&bytes).ok(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(format!("{}: {e}", dest.display())),
        }
        path = Some(dest);
    }
    if (pin || unpin) && (opt.part.is_none() || pin && unpin) {
        return Err("use --part ID with either --pin or --unpin".into());
    }
    let mut result = if unpin {
        now.compare(prev.as_ref(), lod).0
    } else {
        opt.report(asset, scene, lod, &now, prev.as_ref(), None)?
    };
    if let Some(dest) = path {
        result["baseline"] = json!(prev.is_none());
        let index = dest.with_extension("pins.json");
        let mut pins: BTreeMap<String, Pin> = if index.exists() {
            serde_json::from_slice(&fs::read(&index).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?
        } else {
            BTreeMap::new()
        };
        if pin && result["ok"] == true {
            let id = opt.part.as_ref().unwrap();
            let visibility = result["closeups"][0]["visible"]
                .as_f64()
                .unwrap_or_default();
            if visibility == 0. {
                return Err("cannot pin an invisible part. Choose --angle AZ EL".into());
            }
            let minimum = opt.min_visible.unwrap_or(visibility * 0.9);
            let view = if let Some(root) = &opt.out {
                View::read(
                    root.join("crop-1/view.json")
                        .to_str()
                        .ok_or("invalid path")?,
                )?
            } else {
                framing(scene, id, opt.angle, None)?
            };
            pins.insert(id.clone(), Pin { view, minimum });
        }
        if unpin {
            pins.remove(opt.part.as_ref().unwrap());
        }
        if pin || unpin {
            write(
                &index,
                &serde_json::to_vec_pretty(&pins).map_err(|e| e.to_string())?,
            )?;
        }
        if !pins.is_empty() {
            let mut failures = vec![];
            for (id, p) in &pins {
                let v = if scene.parts.contains_key(id) {
                    fixed_closeup(asset, scene, id, &p.view, None)?["visible"].as_f64()
                } else {
                    None
                };
                if !v.is_some_and(|x| x >= p.minimum) {
                    failures.push(json!({"part":id,"minimum":p.minimum,"visible":v}));
                }
            }
            if !failures.is_empty() {
                result["ok"] = json!(false);
            }
            result["pins"] = json!({"tested":pins.len(),"failed":failures,"file":index});
        }
        if result["ok"] == true {
            fs::create_dir_all(dest.parent().unwrap()).map_err(|e| e.to_string())?;
            let tmp = dest.with_extension(format!("{}.tmp", std::process::id()));
            fs::write(&tmp, serde_json::to_vec(&now).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
            fs::rename(&tmp, &dest).map_err(|e| e.to_string())?;
        }
    }
    Ok(result)
}
