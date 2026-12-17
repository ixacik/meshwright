//! Bounded, read-only repair proposals. A disappearing measurement is never a pass.
use meshwright::{
    Result, Scene, Trace, compile,
    matching::experiments::{self, Study},
    parse_for_pick,
    render::{self, feedback::Revision},
    review::{self, physical},
    spec::Asset,
    warnings,
};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

type Edits = BTreeMap<String, f64>;
const MAX_CONTROLS: usize = 8;
const MAX_TRIALS: usize = 96;

struct Options {
    id: String,
    ranges: Vec<(String, f64, f64)>,
    protect: Vec<String>,
    width: usize,
    out: Option<PathBuf>,
}

impl Options {
    fn parse(args: &[String]) -> Result<Self> {
        let mut it = args.iter();
        let id = it
            .next()
            .filter(|s| !s.starts_with("--"))
            .ok_or("repair needs a target part")?
            .clone();
        let mut spec = Self {
            id,
            ranges: vec![],
            protect: vec![],
            width: 256,
            out: None,
        };
        while let Some(k) = it.next() {
            let missing = || format!("missing value after {k}");
            match k.as_str() {
                "--out" if spec.out.is_none() => {
                    spec.out = Some(it.next().ok_or_else(missing)?.into())
                }
                "--protect" => spec.protect.push(it.next().ok_or_else(missing)?.clone()),
                "--width" => {
                    spec.width = it
                        .next()
                        .ok_or_else(missing)?
                        .parse()
                        .ok()
                        .filter(|n| (128..=768).contains(n))
                        .ok_or("width must be 128..768")?
                }
                _ => {
                    let err = || format!("expected NAME=MIN,MAX, got '{k}'");
                    let (name, bounds) = k.split_once('=').ok_or_else(err)?;
                    let (a, b) = bounds.split_once(',').ok_or_else(err)?;
                    let lo = a.parse::<f64>().map_err(|_| err())?;
                    let hi = b.parse::<f64>().map_err(|_| err())?;
                    if name.is_empty()
                        || name.starts_with("--")
                        || lo >= hi
                        || !(hi - lo).is_finite()
                    {
                        return Err(err());
                    }
                    if spec.ranges.len() >= MAX_CONTROLS {
                        return Err("select at most 8 scalar controls".into());
                    }
                    spec.ranges.push((name.to_owned(), lo, hi));
                }
            }
        }
        Ok(spec)
    }
}

#[derive(Serialize)]
struct Axis {
    name: String,
    value: f64,
    unit: String,
    min: f64,
    max: f64,
}
fn axes(opts: &Options, s: &Study<'_>, trace: &Trace) -> Result<Vec<Axis>> {
    if !opts.ranges.is_empty() {
        let initial = s.literal_values(opts.ranges.iter().map(|(key, _, _)| key.clone()))?;
        return Ok(opts
            .ranges
            .iter()
            .zip(initial)
            .map(|((key, min, max), (value, unit))| Axis {
                name: key.clone(),
                value,
                unit,
                min: *min,
                max: *max,
            })
            .collect());
    }
    let mut result = vec![];
    let parent = s.scene.parts[&opts.id].parent.as_deref();
    for part in std::iter::once(opts.id.as_str()).chain(parent) {
        let handles = s.handles(trace, part)?;
        for row in handles["controls"].as_array().into_iter().flatten() {
            // The bounded repair search still perturbs root scalars only.
            if row["included"] == true {
                continue;
            }
            let name = row["name"].as_str().ok_or("missing control name")?;
            if !result.iter().any(|a: &Axis| a.name == name) && result.len() < MAX_CONTROLS {
                result.push(Axis {
                    name: name.into(),
                    value: row["value"].as_f64().ok_or("missing initial value")?,
                    unit: row["unit"].as_str().unwrap_or("").into(),
                    min: row["min"].as_f64().ok_or("missing min")?,
                    max: row["max"].as_f64().ok_or("missing max")?,
                });
            }
        }
    }
    Ok(result)
}

// Sweep the individual controls first, ordered by movement as a fraction of
// each allowed range. Try paired moves for two-axis misses and corners.
fn samples(axes: &[Axis]) -> Vec<Edits> {
    let mut trials = vec![];
    for (i, a) in axes.iter().enumerate() {
        let range = a.max - a.min;
        let local = match a.unit.as_str() {
            "mm" | "deg" => 1.,
            "cm" => 0.1,
            "m" => 0.001,
            _ => range / 32.,
        };
        let mut values = (0..=8)
            .map(|k| (a.min + range * (k as f64 / 8.)).clamp(a.min, a.max))
            .collect::<Vec<_>>();
        values.extend([
            a.min,
            a.max,
            0.,
            a.value - local,
            a.value + local,
            a.value - 2. * local,
            a.value + 2. * local,
        ]);
        values.sort_by(f64::total_cmp);
        values.dedup();
        for v in values {
            if v != a.value && (a.min..=a.max).contains(&v) {
                trials.push((
                    (v - a.value).abs() / range,
                    Edits::from([(a.name.clone(), v)]),
                ));
            }
        }
        for b in &axes[..i] {
            for u in [a.min, (a.min + a.max) / 2., a.max] {
                for v in [b.min, (b.min + b.max) / 2., b.max] {
                    if u != a.value && v != b.value && u.is_finite() && v.is_finite() {
                        let cost =
                            (u - a.value).abs() / range + (v - b.value).abs() / (b.max - b.min);
                        trials.push((
                            cost,
                            Edits::from([(a.name.clone(), u), (b.name.clone(), v)]),
                        ));
                    }
                }
            }
        }
    }
    trials.sort_by(|(x, a), (y, b)| a.len().cmp(&b.len()).then_with(|| x.total_cmp(y)));
    trials.into_iter().map(|(_, e)| e).collect()
}

// Don't "solve" an unsupported seat by shrinking the required bearing area,
// dropping a part, increasing tolerances or changing a declared movement.
fn constraints(before: &Asset, after: &Asset) -> Result<()> {
    if before.checks != after.checks
        || before.parts.len() != after.parts.len()
        || before.parts.iter().zip(&after.parts).any(|(a, b)| {
            a.id != b.id
                || a.seat != b.seat
                || a.fit_in != b.fit_in
                || a.access != b.access
                || a.reach != b.reach
                || a.joint != b.joint
                || a.rigid != b.rigid
                || a.hinge != b.hinge
                || a.slide != b.slide
                || a.on != b.on
        })
    {
        return Err("authored relationships or test limits changed".into());
    }
    Ok(())
}

fn matches_part(row: &Value, id: &str) -> bool {
    row["part"] == id
        || row["moving"] == id
        || row["related"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|r| r["part"] == id)
}
fn target_fits(audit: &Value, id: &str) -> Vec<Value> {
    audit["fits"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| matches_part(r, id))
        .cloned()
        .collect()
}
fn run_review(file: &Path, asset: &Asset, scene: &Scene, path: &Path) -> Result<Value> {
    let plan = file.with_extension("review.json");
    let plan = plan
        .try_exists()
        .map_err(|e| e.to_string())?
        .then_some(plan);
    if plan.is_none()
        && !file
            .with_extension("match.json")
            .try_exists()
            .map_err(|e| e.to_string())?
    {
        return Ok(Value::Null);
    }
    let report = review::run_for_source(asset, scene, 0, plan.as_deref(), path, Some(file))?;
    Ok(
        json!({"ok":report["ok"],"failures":report["failures"],"unchecked":report["unchecked"],"report":report["report"],"issues":report["issues"]}),
    )
}
fn fingerprint(a: &Asset, s: &Scene) -> String {
    format!("{:016x}", Revision::capture(a, s).digest())
}
struct Trial {
    asset: Asset,
    scene: Scene,
    details: Value,
}
struct Search<'a> {
    study: Study<'a>,
    options: &'a Options,
    inferred: bool,
    fit_count: Value,
}
impl Search<'_> {
    fn trial(&self, edits: &Edits, scratch: &Path) -> Result<Trial> {
        let id = &self.options.id;
        let (asset, scene, _) = self.study.proposal(edits, &self.options.protect)?;
        constraints(self.study.asset, &asset)?;
        if !self.study.scene.parts.keys().eq(scene.parts.keys()) {
            return Err("part inventory changed".into());
        }
        let changed = experiments::delta(self.study.scene, &scene);
        if changed["count"] == 0 {
            return Err("geometry unchanged".into());
        }
        let bearing = if self.inferred {
            let b = physical::bearing_contact(&scene, id)?;
            if b["ok"] != true {
                return Err("incomplete sampled bearing".into());
            }
            b
        } else {
            Value::Null
        };
        let audit = warnings::audit(&asset, &scene, 0, false);
        if audit["fit_count"] != self.fit_count {
            return Err("fit count changed".into());
        }
        if let Some(f) = audit["fits"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|f| f["ok"] != true)
        {
            return Err(format!(
                "{} {} failed",
                f["part"].as_str().unwrap_or("assembly"),
                f["kind"].as_str().unwrap_or("fit")
            ));
        }
        let review = run_review(self.study.file, &asset, &scene, scratch)?;
        if review["ok"] == false {
            let kind = review["issues"][0]["kind"].as_str().unwrap_or("plan");
            return Err(format!("review blocked by {kind}"));
        }
        let details = json!({"edits":edits,"changed":changed,"fingerprint":fingerprint(&asset,&scene),
            "fit_count":audit["fit_count"],"failed_fits":audit["failed_fits"],"fits":target_fits(&audit,id),
            "bearing":bearing,"warnings":scene.warnings.iter().take(6).collect::<Vec<_>>()});
        Ok(Trial {
            asset,
            scene,
            details,
        })
    }
}

fn output_dir(options: &Options) -> Result<PathBuf> {
    let out = options.out.clone().unwrap_or_else(|| {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        PathBuf::from("out").join(format!("repair-{}-{}", std::process::id(), now.as_nanos()))
    });
    if let Some(parent) = out.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::create_dir(&out).map_err(|e| format!("use a new repair output directory: {e}"))?;
    Ok(out)
}

pub fn run(file: &Path, args: &[String]) -> Result<Value> {
    let opts = Options::parse(args)?;
    let id = opts.id.as_str();
    let revision = meshwright::matching::history::revision(file)?;
    let (a, t) = parse_for_pick(
        &fs::read_to_string(file).map_err(|e| e.to_string())?,
        Some(file),
    )?;
    let s = compile(&a, 0)?;
    for part in std::iter::once(id).chain(opts.protect.iter().map(String::as_str)) {
        if !s.parts.contains_key(part) {
            return Err(format!("unknown part '{part}'"));
        }
    }
    let study = Study {
        asset: &a,
        scene: &s,
        lod: 0,
        file,
    };
    let controls = axes(&opts, &study, &t)?;
    let out = output_dir(&opts)?;
    let review = run_review(file, &a, &s, &out.join("before"))?;
    let audit = warnings::audit(&a, &s, 0, false);
    let fits = target_fits(&audit, id);
    let failed = fits.iter().any(|f| f["ok"] == false);
    let blocked = if review["ok"] == false {
        let data = fs::read(out.join("before/review.json")).map_err(|e| e.to_string())?;
        let full: Value = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
        full["issues"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|r| r["state"] == "failed" && matches_part(r, id))
    } else {
        false
    };
    let suggestion = if !failed {
        let discovery = physical::discover(&a, &s, std::slice::from_ref(&opts.id));
        discovery["findings"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|f| {
                f["part"] == id
                    && matches!(
                        f["kind"].as_str(),
                        Some("mount_gap" | "partial_bearing" | "missed_bearing")
                    )
            })
            .cloned()
    } else {
        None
    };
    let inferred = suggestion.is_some();
    let search = Search {
        study,
        options: &opts,
        inferred,
        fit_count: audit["fit_count"].clone(),
    };
    let before = json!({"failed_fits":audit["failed_fits"],"fits":fits,"review":review,
        "bearing":suggestion,"fingerprint":fingerprint(&a,&s)});
    let queue = samples(&controls);
    let mut rejected = BTreeMap::<String, usize>::new();
    let mut tried = 0;
    let mut proposals = vec![];
    let mut seen = BTreeSet::new();
    let scratch = out.join("trial");
    let reason = if !failed && !inferred && !blocked {
        Some("No supported failing fit, sibling review issue or sampled bearing lead for this part")
    } else if controls.is_empty() {
        Some("No editable controls discovered. Supply NAME=MIN,MAX in source units")
    } else {
        for edits in queue.iter().take(MAX_TRIALS) {
            tried += 1;
            let trial = search.trial(edits, &scratch);
            if scratch.exists() {
                fs::remove_dir_all(&scratch).map_err(|e| e.to_string())?
            }
            match trial {
                Ok(trial) => {
                    if seen.insert(trial.details["fingerprint"].to_string()) {
                        proposals.push(trial);
                        if proposals.len() == 2 {
                            break;
                        }
                    } else {
                        *rejected
                            .entry("same resulting geometry".into())
                            .or_default() += 1
                    }
                }
                Err(e) => *rejected.entry(e).or_default() += 1,
            }
        }
        proposals.is_empty().then_some(
            "No passing edit in sampled bounds. Inspect rejections or try different controls",
        )
    };
    let mut alternatives = vec![];
    for (i, p) in proposals.into_iter().enumerate() {
        let dir = out.join(format!("option-{}", i + 1));
        let mut details = p.details;
        let result = run_review(file, &p.asset, &p.scene, &dir.join("review"))?;
        if result["ok"] == false {
            return Err("review changed during repair".into());
        }
        details["review"] = result;
        details["survey"] = render::survey::survey(
            &p.asset,
            &p.scene,
            Some((&a, &s)),
            Some(id),
            &dir,
            opts.width,
        )?;
        details["prepare_args"] = json!(meshwright::matching::history::prepare_args(
            file,
            &dir.join("receipt.json"),
            &revision,
            &details["edits"],
            &opts.protect
        )?);
        if inferred {
            details["remember_after_apply"] = json!({"op":"remember","note":{
                "id":"bearing_repair","part":id,"why":"Keep this attachment supported after the repair",
                "require_bearing":true}});
        }
        alternatives.push(details);
    }
    if meshwright::matching::history::revision(file)? != revision {
        return Err(
            "source or dependency changed during repair. Retry on the latest revision".into(),
        );
    }
    let manifest = out.join("repair.json");
    let summary = json!({"ok":!alternatives.is_empty(),"committed":false,"part":id,"source_revision":revision,
        "automatic":opts.ranges.is_empty(),"controls":controls,"protected":opts.protect,"before":before,
        "trials":tried,"budget_exhausted":tried==MAX_TRIALS && tried<queue.len(),"rejections":rejected,
        "alternatives":alternatives,"reason":reason,"manifest":manifest});
    fs::write(
        manifest,
        serde_json::to_vec_pretty(&summary).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(summary)
}
