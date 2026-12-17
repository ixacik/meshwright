//! Revision-local observation and composable spatial selections.
use crate::{agent::Model, doctor};
use meshwright::{Result, Scene, render, spec::Asset};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Options {
    pub out: PathBuf,
    part: Option<String>,
    plan: Option<PathBuf>,
    limit: Option<usize>,
    width: Option<usize>,
    closeups: Option<bool>,
    surface_pixels: Option<usize>,
    #[serde(default)]
    changed: bool,
}
impl Options {
    pub fn parse(args: &[String], base: &Path) -> Result<Self> {
        let mut opts = json!({"out":base.join("observe")});
        let mut it = args.iter();
        while let Some(k) = it.next() {
            let next = || format!("missing value for {k}");
            match k.as_str() {
                "--out" | "--part" | "--plan" => opts[&k[2..]] = json!(it.next().ok_or_else(next)?),
                "--limit" | "--width" | "--surface-pixels" => {
                    opts[k[2..].replace('-', "_")] = json!(
                        it.next()
                            .ok_or_else(next)?
                            .parse::<usize>()
                            .map_err(|_| format!("expected number after {k}"))?
                    )
                }
                "--no-closeups" => opts["closeups"] = json!(false),
                _ => return Err(format!("unknown observe option {k}")),
            }
        }
        serde_json::from_value(opts).map_err(|e| e.to_string())
    }
    pub fn run(
        self,
        model: &Model<'_>,
        file: &Path,
        lod: u8,
        prior: Option<(&render::feedback::Revision, &Asset, &Scene)>,
        proposal: Option<Value>,
    ) -> Result<Value> {
        let width = self.width.unwrap_or(320);
        if !(128..=768).contains(&width) {
            return Err("observation width must be 128..768".into());
        }
        if self
            .surface_pixels
            .is_some_and(|n| n == 0 || n > width * width)
        {
            return Err("surface_pixels must be 1..width²".into());
        }
        if self.changed && self.part.is_some() {
            return Err("choose changed or part".into());
        }
        let rev = render::feedback::Revision::capture(model.asset, model.scene);
        let (delta, changes) = rev.compare(prior.map(|p| p.0), lod);
        let focus = self.part.or_else(|| {
            if self.changed {
                changes
                    .iter()
                    .max_by_key(|id| model.scene.parts[*id].mesh.triangles.len())
                    .cloned()
            } else {
                None
            }
        });
        let mut args = vec![
            "--out".into(),
            self.out.to_str().ok_or("invalid path")?.into(),
            "--limit".into(),
            self.limit.unwrap_or(2).to_string(),
        ];
        if let Some(id) = &focus {
            args.extend(["--part".into(), id.clone()]);
        }
        let custom_plan = self.plan.is_some();
        if let Some(plan) = self.plan {
            args.extend(["--plan".into(), plan.to_str().ok_or("invalid plan")?.into()]);
        }
        if self.closeups == Some(false) {
            args.push("--no-closeups".into())
        }
        let mut brief = doctor::critique(
            model.asset,
            model.scene,
            file,
            &self.out,
            &args,
            lod,
            Some(model.trace),
        )?;
        let dir = self.out.join(format!("lod{lod}"));
        brief["survey"] = render::survey::survey_with_surfaces(
            model.asset,
            model.scene,
            prior.map(|p| (p.1, p.2)),
            focus.as_deref(),
            &dir,
            width,
            self.surface_pixels
                .or_else(|| (focus.is_some() && self.closeups != Some(false)).then_some(128)),
        )?;
        brief["changes"] = delta;
        brief["fingerprint"] = json!(format!("{:016x}", rev.digest()));
        if let Some(mut proposal) = proposal {
            if let Some(revision) = proposal["source_revision"].as_str() {
                if meshwright::matching::history::revision(file)? != revision {
                    return Err("source changed during proposal".into());
                }
                if lod == 0
                    && !custom_plan
                    && brief["ok"] == true
                    && proposal["sections_review"]["ok"] != false
                {
                    let protect: Vec<String> =
                        serde_json::from_value(proposal["protected"].clone())
                            .map_err(|e| e.to_string())?;
                    proposal["prepare_args"] = json!(meshwright::matching::history::prepare_args(
                        file,
                        &dir.join("receipt.json"),
                        revision,
                        &proposal["edits"],
                        &protect
                    )?);
                }
            }
            brief["proposal"] = proposal;
        }
        let manifest = dir.join("observation.json");
        brief["observation"] = json!(manifest);
        fs::write(
            manifest,
            serde_json::to_vec_pretty(&brief).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        Ok(brief)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Find {
    group: Option<String>,
    material: Option<String>,
    near: Option<String>,
    within_mm: Option<f32>,
    view: Option<String>,
    visible: Option<bool>,
    width: Option<usize>,
    limit: Option<usize>,
    offset: Option<usize>,
    #[serde(default)]
    changed: bool,
}
impl Find {
    pub fn run(self, model: &Model<'_>, changed: &[String]) -> Result<Value> {
        let limit = self.limit.unwrap_or(12);
        if !(1..=100).contains(&limit) {
            return Err("use limit 1..100".into());
        }
        if self
            .within_mm
            .is_some_and(|v| v < 0. || !v.is_finite() || self.near.is_none())
        {
            return Err("within_mm needs near and a nonnegative range".into());
        }
        if (self.visible.is_some() || self.width.is_some()) && self.view.is_none() {
            return Err("provide a view for visibility".into());
        }
        let origin = self
            .near
            .as_deref()
            .map(|anchor| model.scene.anchor(anchor))
            .transpose()?;
        let vis = self
            .view
            .map(|name| {
                let v = crate::agent::view(model.scene, &name, self.width.unwrap_or(320))?;
                render::survey::samples(model.asset, model.scene, &v)
            })
            .transpose()?;
        let mut matches = Vec::new();
        for (id, p) in &model.scene.parts {
            if self.group.as_ref().is_some_and(|g| !id.starts_with(g))
                || self.material.as_ref().is_some_and(|m| m != &p.material)
                || (self.changed && changed.binary_search(id).is_err())
            {
                continue;
            }
            let hit = vis.as_ref().and_then(|v| v.get(id));
            if self.visible.is_some_and(|b| b != hit.is_some()) {
                continue;
            }
            let d = origin.map(|f| {
                let [a, b] = p.bounds();
                1000. * f.p.distance(f.p.clamp(a, b))
            });
            if d.zip(self.within_mm).is_some_and(|(x, r)| x > r) {
                continue;
            }
            matches.push((d.unwrap_or(0.), id, p, hit));
        }
        matches.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(b.1)));
        let offset = self.offset.unwrap_or(0);
        let parts=matches.iter().skip(offset).take(limit).map(|(d,id,p,hit)|json!({"id":id,"material":p.material,"source":p.source,"bounds_gap_mm":origin.map(|_|d),"first_hit_pixels":vis.as_ref().map(|_|hit.map_or(0,|h|h.0)),"pixel":hit.map(|h|h.1)})).collect::<Vec<_>>();
        let next = offset.saturating_add(parts.len());
        Ok(
            json!({"ok":true,"matched":matches.len(),"parts":parts,"next_offset":(next<matches.len()).then_some(next)}),
        )
    }
}

pub fn point(x: &str, y: &str, z: &str) -> Result<glam::Vec3> {
    let coord = |s: &str| {
        s.parse::<f32>()
            .ok()
            .filter(|v| v.is_finite())
            .ok_or("expected finite XYZ in metres")
    };
    Ok(glam::Vec3::new(coord(x)?, coord(y)?, coord(z)?))
}

/// Bounded preview for the live inspector. Restrict changes to traced
/// controls of the selected part. The caller owns the output directory.
pub fn trial(model: &Model<'_>, file: &Path, lod: u8, args: &[String]) -> Result<Value> {
    let [part, edit, rest @ ..] = args else {
        return Err("use trial FILE PART NAME=VALUE --out NEW_DIR [--protect ID]".into());
    };
    let (name, value) = edit.split_once('=').ok_or("expected NAME=VALUE")?;
    let value = value
        .parse::<f64>()
        .map_err(|_| "expected a numeric value")?;
    let mut protect = Vec::new();
    let mut output = None;
    let mut at = None;
    let mut sections = None;
    let mut rest = rest;
    while !rest.is_empty() {
        rest = match rest {
            [flag, id, next @ ..] if flag == "--protect" && protect.len() < 16 => {
                protect.push(id.clone());
                next
            }
            [flag, path, next @ ..] if flag == "--out" && output.is_none() => {
                output = Some(PathBuf::from(path));
                next
            }
            [flag, path, next @ ..] if flag == "--sections" && sections.is_none() => {
                sections = Some(PathBuf::from(path));
                next
            }
            [flag, x, y, z, next @ ..] if flag == "--point" && at.is_none() => {
                at = Some(point(x, y, z)?);
                next
            }
            _ => {
                return Err(
                    "use --out NEW_DIR once, optional --sections PLAN, --point X Y Z and up to 16 --protect ID"
                        .into(),
                );
            }
        };
    }
    let out = output.ok_or("trial requires --out NEW_DIR")?;
    let study = meshwright::matching::experiments::Study {
        asset: model.asset,
        scene: model.scene,
        file,
        lod,
    };
    let revision = meshwright::matching::history::revision(file)?;
    let controls = study.handles_at(model.trace, part, at)?;
    let control = controls["controls"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == name)
        .ok_or("control was not traced to the selected part")?;
    let from = control["value"].as_f64().unwrap();
    if !(control["min"].as_f64().unwrap()..=control["max"].as_f64().unwrap()).contains(&value)
        || value == from
    {
        return Err("choose a different finite value inside the suggested range".into());
    }
    let edits = std::collections::BTreeMap::from([(name.to_owned(), value)]);
    let (asset, scene, trace) = study.proposal(&edits, &protect)?;
    let candidate = Model {
        asset: &asset,
        scene: &scene,
        trace: &trace,
    };
    let unit = control["unit"].as_str().unwrap();
    let label = control["label"].as_str().unwrap_or(name);
    let diff = format!(
        "- {label} = {}\n+ {label} = {value}{unit}",
        control["literal"].as_str().unwrap()
    );
    let before = render::feedback::Revision::capture(model.asset, model.scene);
    fs::create_dir(&out).map_err(|e| format!("provide a new trial directory: {e}"))?;
    // Evaluate the reference on the actual candidate, never by installing a
    // guessed file on disk. Keep sibling review and fit guards active too.
    let sections_review = if let Some(plan) = sections {
        let summary = meshwright::review::run_for_source(
            &asset,
            &scene,
            lod,
            Some(&plan),
            &out.join("sections"),
            Some(file),
        )?;
        json!({"ok":summary["ok"]==true,"report":summary["report"],"plan":plan,"failures":summary["failures"],"unchecked":summary["unchecked"]})
    } else {
        Value::Null
    };
    let opts = Options {
        out,
        part: Some(part.clone()),
        plan: None,
        limit: Some(3),
        width: Some(256),
        closeups: Some(false),
        surface_pixels: None,
        changed: false,
    };
    let report=opts.run(&candidate,file,lod,Some((&before,model.asset,model.scene)),Some(json!({
        "edits":edits,"protected":protect,"committed":false,"source_revision":revision,"diff":diff,"sections_review":sections_review
    })))?;
    Ok(
        json!({"ok":true,"part":part,"control":name,"from":from,"to":value,"unit":unit,
        "changed":meshwright::matching::experiments::delta(model.scene,&scene),
        "diff":diff,"sheet":report["survey"]["sheet"],"observation":report["observation"],
        "status":report["status"],"review_failures":report["review_failures"],"failed_fits":report["failed_fits"],
        "prepare_args":report["proposal"]["prepare_args"],"sections_review":sections_review,"blocked":report["ok"]!=true || sections_review["ok"]==false,"priorities":report["priorities"],"committed":false,"source_revision":revision}),
    )
}
