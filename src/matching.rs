//! Multi-view inverse modelling. Freeze calibrated cameras first, then
//! minimize image-space discrepancies by rebuilding bounded source edits.
mod controls;
mod curves;
pub mod experiments;
pub mod history;
mod literals;
mod outline;
mod overlay;
pub mod relations;
use base64::{Engine as _, engine::general_purpose::STANDARD};
pub use outline::trace;
pub(crate) use overlay::line;

use crate::{Result, Scene, camera::View, spec::Asset};
use controls::{Control, Source};
use curves::Curve;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

fn one() -> f64 {
    1.
}
fn rounds() -> usize {
    18
}
fn target() -> f64 {
    0.25
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    #[serde(default)]
    controls: Vec<Control>,
    #[serde(default)]
    protect: Vec<String>,
    #[serde(default)]
    require_fits: bool,
    #[serde(default)]
    contracts: Vec<relations::Contract>,
    views: Vec<Input>,
    #[serde(default = "rounds")]
    iterations: usize,
    #[serde(default = "target")]
    target_px: f64,
    max_landmark_px: Option<f64>,
    #[serde(default)]
    require_holdout: bool,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Camera {
    File(PathBuf),
    Inline(View),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    name: String,
    camera: Camera,
    #[serde(default)]
    fit_camera: bool,
    #[serde(default)]
    holdout: bool,
    #[serde(default = "one")]
    weight: f64,
    #[serde(default)]
    curves: Vec<Curve>,
    mask: Option<PathBuf>,
    photo: Option<PathBuf>,
    photo_png: Option<String>,
}

struct Reference {
    name: String,
    view: View,
    calibration: Value,
    foreground: Option<Vec<bool>>,
    embedded: Option<crate::texture::Image>,
    holdout: bool,
    weight: f64,
    curves: Vec<Curve>,
    mask: Option<PathBuf>,
    photo: Option<PathBuf>,
}

impl Input {
    fn prepare(self, dir: &Path, scene: &Scene) -> Result<Reference> {
        let view = match self.camera {
            Camera::File(path) => View::read(path_str(&dir.join(path))?)?,
            Camera::Inline(view) => view,
        };
        view.validate()?;
        if self.curves.is_empty() && self.mask.is_none() && view.landmarks.is_empty() {
            return Err(format!(
                "E507 '{}' needs landmarks, curves or a mask",
                self.name
            ));
        }
        if !(0.0..=1e6).contains(&self.weight) || self.weight == 0. || self.curves.len() > 128 {
            return Err("E507 weight must be in (0,1000000] with up to 128 curves per view".into());
        }
        let (view, calibration) = if self.fit_camera {
            let (fitted, report) = view.fit(scene)?;
            (fitted, report["fit"].clone())
        } else {
            (view, Value::Null)
        };
        let mask = self.mask.map(|m| dir.join(m));
        let foreground = mask.as_ref().map(|p| view.load_mask(p)).transpose()?;
        if self.photo.is_some() && self.photo_png.is_some() {
            return Err("E507 choose photo or photo_png".into());
        }
        let embedded = self
            .photo_png
            .map(|png| -> Result<_> {
                if png.len() > 32 * 1024 * 1024 {
                    return Err("E507 embedded image exceeds 32 MiB encoded".into());
                }
                let raw = STANDARD
                    .decode(png)
                    .map_err(|_| "E507 invalid photo_png base64")?;
                let img = crate::texture::Image::decode_png(&raw[..])?;
                if img.width != view.width || img.height != view.width {
                    return Err("E507 embedded photo must match the full camera square".into());
                }
                Ok(img)
            })
            .transpose()?;
        Ok(Reference {
            embedded,
            name: self.name,
            view,
            calibration,
            holdout: self.holdout,
            weight: self.weight,
            curves: self.curves,
            mask,
            foreground,
            photo: self.photo.map(|p| dir.join(p)),
        })
    }
}

fn path_str(path: &Path) -> Result<&str> {
    path.to_str()
        .ok_or_else(|| "E507 expected UTF-8 path".into())
}

impl Reference {
    fn measure(&self, asset: &Asset, scene: &Scene) -> Result<(f64, Value)> {
        let mut report = self.view.measure(scene)?;
        let mut sum = 0.;
        let mut count = 0;
        let mut worst = Value::Null;
        // World-only landmarks calibrate the camera but do not constrain
        // geometry. Including them would artificially lower the fit error.
        for (m, point) in self
            .view
            .landmarks
            .iter()
            .zip(report["landmarks"].as_array().unwrap())
        {
            if m.anchor.is_some() {
                if worst.is_null() || point["error_px"].as_f64() > worst["error_px"].as_f64() {
                    worst = point.clone();
                    worst["anchor"] = json!(m.anchor);
                }
                sum += point["error_px"]
                    .as_f64()
                    .ok_or("E507 invalid point")?
                    .powi(2);
                count += 1;
            }
        }
        report["worst"] = worst;
        report["landmark_rms_px"] = report["rms_px"].take();
        report["name"] = json!(self.name);
        report["holdout"] = json!(self.holdout);
        report["calibration"] = self.calibration.clone();
        let mut curves = vec![];
        for curve in &self.curves {
            let (error, detail) = curve
                .compare(scene, &self.view)
                .map_err(|e| format!("{}: {e}", curve.name))?;
            sum += error;
            count += 1;
            curves.push(detail);
        }
        report["curves"] = json!(curves);
        if let Some(reference) = &self.foreground {
            let mask = self.view.compare_loaded(asset, scene, reference)?;
            sum += mask["rms_px"]
                .as_f64()
                .ok_or("E507 invalid silhouette")?
                .powi(2);
            count += 1;
            report["silhouette"] = mask;
        }
        if count == 0 || !sum.is_finite() {
            return Err(
                "E507 supply an anchor landmark, traced curve or mask with finite projections"
                    .into(),
            );
        }
        let mse = sum / count as f64;
        report["rms_px"] = json!(mse.sqrt());
        Ok((mse, report))
    }
}

struct Evaluation {
    rms: f64,
    views: Vec<Value>,
}
impl Evaluation {
    fn record_effects(&self, previous: &[Value], changed: &mut BTreeSet<String>) {
        for (base, next) in previous.iter().zip(&self.views) {
            let name = base["name"].as_str().unwrap();
            for (group, key) in [("curves", "rms_px"), ("landmarks", "error_px")] {
                for (a, b) in base[group]
                    .as_array()
                    .unwrap()
                    .iter()
                    .zip(next[group].as_array().unwrap())
                {
                    if a[key] != b[key] {
                        changed.insert(format!("{name}/{}", a["name"].as_str().unwrap()));
                    }
                }
            }
            if base["silhouette"] != next["silhouette"] {
                changed.insert(format!("{name}/silhouette"));
            }
        }
    }
}

fn measure(
    refs: &[Reference],
    asset: &Asset,
    scene: &Scene,
    include_holdout: bool,
) -> Result<Evaluation> {
    let (mut error, mut weight) = (0., 0.);
    let mut views = vec![];
    for r in refs {
        if r.holdout && !include_holdout {
            continue;
        }
        let (cost, report) = r
            .measure(asset, scene)
            .map_err(|e| format!("{}: {e}", r.name))?;
        if !r.holdout {
            error += cost * r.weight;
            weight += r.weight;
        }
        views.push(report);
    }
    if weight == 0. || !error.is_finite() {
        return Err("E507 supply at least one usable non-holdout view".into());
    }
    Ok(Evaluation {
        rms: (error / weight).sqrt(),
        views,
    })
}

fn inspect(
    dir: &Path,
    refs: &[Reference],
    asset: &Asset,
    scene: &Scene,
    stage: &str,
) -> Result<()> {
    for r in refs {
        let path = dir.join(format!("{}-{stage}.png", r.name));
        fs::write(&path, overlay::draw(r, asset, scene)?)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if stage == "after" {
            r.view
                .save(path_str(&dir.join(format!("{}.json", r.name)))?)?;
        }
    }
    Ok(())
}

/// Fit scalar .mesh declarations or JSON pointers to fixed camera observations.
pub fn fit(
    file: &Path,
    plan: &Path,
    output: Option<&Path>,
    inspection: Option<&Path>,
    lod: u8,
) -> Result<Value> {
    let read =
        |path: &Path| fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()));
    let input =
        serde_json::from_str(&read(plan)?).map_err(|e| format!("{}: {e}", plan.display()))?;
    fit_plan(
        file,
        plan.parent().unwrap_or(Path::new(".")),
        input,
        output,
        inspection,
        lod,
    )
}
fn fit_plan(
    file: &Path,
    dir: &Path,
    input: Plan,
    output: Option<&Path>,
    inspection: Option<&Path>,
    lod: u8,
) -> Result<Value> {
    let Plan {
        controls,
        protect,
        require_fits,
        contracts,
        views,
        iterations,
        target_px,
        max_landmark_px,
        require_holdout,
    } = input;
    if require_holdout && !views.iter().any(|v| v.holdout) {
        return Err("E507 require_holdout needs an independent validation view".into());
    }
    if max_landmark_px.is_some_and(|x| x < 0.) {
        return Err("E507 max_landmark_px must be nonnegative".into());
    }
    if !(1..=64).contains(&views.len()) || iterations > 64 || target_px < 0. {
        return Err("E507 use 1..64 views, 0..64 iterations and a nonnegative target_px".into());
    }
    if let Some(out) = output {
        let parent = |p: &Path| {
            p.parent()
                .filter(|d| !d.as_os_str().is_empty())
                .unwrap_or(Path::new("."))
                .canonicalize()
                .map_err(|e| e.to_string())
        };
        if parent(out)? != parent(file)? || out.exists() {
            return Err(
                "E507 use a new sibling output file to preserve includes and image paths".into(),
            );
        }
    }
    let text = fs::read_to_string(file).map_err(|e| e.to_string())?;
    let source = Source::new(&text, controls)?;
    let asset = crate::language::parse(&text, Some(file))?;
    let mut cache = crate::CompileCache::default();
    let scene = cache.compile(&asset, lod)?;
    let mut names = BTreeSet::new();
    let mut refs = vec![];
    for input in views {
        if !crate::solve::valid_name(&input.name) || !names.insert(input.name.to_ascii_lowercase())
        {
            return Err("E507 supply unique alphanumeric view names with optional - or _".into());
        }
        refs.push(input.prepare(dir, &scene)?);
    }
    let initial = measure(&refs, &asset, &scene, true)?;
    if let Some(dir) = inspection {
        fs::create_dir(dir)
            .map_err(|e| format!("E507 use a new inspection directory {}: {e}", dir.display()))?;
        inspect(dir, &refs, &asset, &scene, "before")?;
    }
    let original = scene;
    experiments::guard(&original, &original, &protect)?;
    let mut compile = |values: &[f64]| -> Result<(Asset, Scene)> {
        let asset = crate::language::parse(&source.edit(values), Some(file))?;
        let scene = cache.compile(&asset, lod)?;
        experiments::guard(&original, &scene, &protect)?;
        relations::require(&contracts, &scene)?;
        if require_fits {
            experiments::check_fits(&asset, &scene, lod)?;
        }
        Ok((asset, scene))
    };
    let mut values = source.initial.clone();
    let mut best = initial.rms;
    let mut scale = 0.25;
    let mut accepted = 0;
    let mut trials = 0;
    let mut rejected = 0;
    let mut last_error = None;
    let mut effects = vec![BTreeSet::new(); values.len()];
    let mut previous = initial
        .views
        .iter()
        .filter(|v| v["holdout"] == false)
        .cloned()
        .collect::<Vec<_>>();
    let mut steps = 0;
    // Pattern search stays well-defined even at pixel quantization and
    // tessellation changes where finite differences become unreliable.
    for _ in 0..iterations {
        if best <= target_px || scale < 1e-6 || values.is_empty() {
            break;
        }
        steps += 1;
        let mut improved = false;
        for (i, c) in source.controls.iter().enumerate() {
            let start = values[i];
            let mut selected = start;
            let mut cost = best;
            let mut selected_views = None;
            for sign in [-1., 1.] {
                values[i] = (start + sign * scale * (c.max - c.min)).clamp(c.min, c.max);
                if values[i] == start {
                    continue;
                }
                trials += 1;
                match compile(&values).and_then(|(a, s)| measure(&refs, &a, &s, false)) {
                    Ok(trial) => {
                        trial.record_effects(&previous, &mut effects[i]);
                        if trial.rms < cost {
                            cost = trial.rms;
                            selected = values[i];
                            selected_views = Some(trial.views);
                        }
                    }
                    Err(e) => {
                        rejected += 1;
                        last_error = Some(e);
                    }
                }
            }
            values[i] = selected;
            if let Some(current) = selected_views {
                previous = current;
                best = cost;
                improved = true;
                accepted += 1;
            }
        }
        if !improved {
            scale *= 0.5;
        }
    }
    let (asset, scene) = compile(&values)?;
    let mut result = measure(&refs, &asset, &scene, true)?;
    let mut all_views_pass = true;
    for v in &mut result.views {
        let pass = matched(v, target_px, max_landmark_px);
        v["target_met"] = json!(pass);
        all_views_pass &= pass;
    }
    if let Some(dir) = inspection {
        inspect(dir, &refs, &asset, &scene, "after")?;
    }
    if let Some(out) = output {
        fs::File::create_new(out)
            .and_then(|mut f| f.write_all(source.edit(&values).as_bytes()))
            .map_err(|e| format!("{}: {e}", out.display()))?;
    }
    let edits = source
        .controls
        .iter()
        .enumerate()
        .map(|(i, c)| {
            json!({
                "name":c.name,"unit":source.units[i],"initial":source.initial[i],"value":values[i],
                "at_limit":values[i]==c.min || values[i]==c.max,"affected":effects[i]
            })
        })
        .collect::<Vec<_>>();
    Ok(
        json!({"ok":true,"lod":lod,"protected":protect,"initial_rms_px":initial.rms,"rms_px":result.rms,
        "target_px":target_px,"target_met":result.rms<=target_px,"all_views_pass":all_views_pass,"controls":edits,
        "iterations":steps,"trials":trials,"accepted":accepted,"invalid_trials":rejected,"last_invalid":last_error,
        "initial_views":initial.views,"views":result.views,"output":output,"inspection":inspection}),
    )
}

fn matched(v: &Value, rms: f64, peak: Option<f64>) -> bool {
    v["rms_px"].as_f64().is_some_and(|e| e <= rms)
        && peak
            .zip(v["worst"]["error_px"].as_f64())
            .is_none_or(|(limit, e)| e <= limit)
}

/// Test every fixed view, including holdouts, without fitting the asset or
/// readjusting the camera. One bad angle cannot be averaged away.
pub(crate) fn review(
    asset: &Asset,
    scene: &Scene,
    file: &Path,
    output: &Path,
) -> Result<Vec<Value>> {
    let raw = match fs::read(file) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(vec![
                json!({"state":"unchecked","ok":null,"name":"reference_plan","reason":format!("Missing reference plan {}",file.display())}),
            ]);
        }
        Err(e) => return Err(format!("{}: {e}", file.display())),
    };
    let plan: Plan =
        serde_json::from_slice(&raw).map_err(|e| format!("{}: {e}", file.display()))?;
    if !(1..=64).contains(&plan.views.len())
        || plan.target_px < 0.
        || plan.max_landmark_px.is_some_and(|x| x < 0.)
    {
        return Err("E507 reference_plan requires 1..64 views and nonnegative target_px".into());
    }
    let mut names = BTreeSet::new();
    let mut reports = Vec::new();
    if let Err(reason) = relations::require(&plan.contracts, scene) {
        reports.push(
            json!({"name":"reference_contracts","state":"failed","ok":false,"reason":reason}),
        );
    }
    if plan.require_holdout && !plan.views.iter().any(|i| i.holdout) {
        reports.push(json!({"name":"holdout","state":"unchecked","ok":null,"reason":"Independent validation view required"}));
    }
    for input in plan.views {
        if input.fit_camera
            || !crate::solve::valid_name(&input.name)
            || !names.insert(input.name.to_ascii_lowercase())
        {
            return Err("E507 use fixed cameras and distinct alphanumeric view names for review. Fit the camera once before validation.".into());
        }
        let name = input.name.clone();
        let held = input.holdout;
        let measured = (|| -> Result<_> {
            let reference = input.prepare(file.parent().unwrap_or(Path::new(".")), scene)?;
            let (_, mut report) = reference.measure(asset, scene)?;
            let ok = matched(&report, plan.target_px, plan.max_landmark_px);
            report["ok"] = json!(ok);
            report["state"] = json!(if ok { "passed" } else { "failed" });
            report["target_px"] = json!(plan.target_px);
            report["max_landmark_px"] = json!(plan.max_landmark_px);
            report["camera"] = json!(reference.view);
            let pixels = overlay::draw(&reference, asset, scene)?;
            Ok((report, pixels))
        })();
        match measured {
            Ok((mut report, pixels)) => {
                let path = output.join(format!("reference-{name}.png"));
                fs::write(&path, pixels).map_err(|e| format!("{}: {e}", path.display()))?;
                report["overlay"] = json!(path);
                reports.push(report);
            }
            Err(reason) => reports.push(
                json!({"name":name,"holdout":held,"state":"unchecked","ok":null,"reason":reason}),
            ),
        }
    }
    Ok(reports)
}
