//! Perturb scalar declarations in memory. All proposals use the ordinary
//! compiler, unchanged includes and a camera frozen at the original design.
use super::{Control, Source};
use crate::{CompileCache, Result, Scene, camera::View, spec::Asset};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{fs, io::Write, path::Path};

pub(super) fn check_fits(asset: &Asset, scene: &Scene, lod: u8) -> Result<()> {
    let audit = crate::warnings::audit(asset, scene, lod, true);
    if audit["ok"] == false {
        let fit = &audit["fits"][0];
        let name = fit["part"].as_str().unwrap_or("unnamed");
        let kind = fit["kind"].as_str().unwrap_or("fit");
        let detail = if let Some(n) = fit["missing"].as_u64().filter(|n| *n > 0) {
            format!("{n} of {} samples missed the seat", fit["samples"])
        } else {
            fit["error"]
                .as_str()
                .unwrap_or("outside authored tolerance")
                .into()
        };
        return Err(format!("{name} {kind} failed ({detail})"));
    }
    Ok(())
}
pub(super) fn save_sibling(file: &Path, path: &Path, text: &str) -> Result<()> {
    let parent = |p: &Path| {
        p.parent()
            .filter(|x| !x.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
            .canonicalize()
            .map_err(|e| e.to_string())
    };
    if parent(path)? != parent(file)? {
        return Err("output must be a new sibling to preserve relative includes".into());
    }
    fs::File::create_new(path)
        .and_then(|mut f| f.write_all(text.as_bytes()))
        .map_err(|e| e.to_string())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub name: String,
    pub step: f64,
}

fn same(a: &crate::Instance, b: &crate::Instance) -> bool {
    a.frame.p == b.frame.p
        && a.frame.q == b.frame.q
        && a.material == b.material
        && (std::sync::Arc::ptr_eq(&a.mesh, &b.mesh)
            || (a.mesh.points == b.mesh.points
                && a.mesh.triangles == b.mesh.triangles
                && a.mesh.uv == b.mesh.uv
                && a.mesh.normals == b.mesh.normals))
}
pub(super) fn guard(before: &Scene, after: &Scene, protect: &[String]) -> Result<()> {
    for name in protect {
        let a = before
            .parts
            .get(name)
            .ok_or_else(|| format!("unknown protected part '{name}'"))?;
        if after.parts.get(name).is_none_or(|b| !same(a, b)) {
            return Err(format!(
                "protected part '{name}' moved, changed or disappeared"
            ));
        }
    }
    Ok(())
}
pub fn delta(before: &Scene, after: &Scene) -> Value {
    let mut ids = Vec::new();
    for (name, p) in &before.parts {
        if after.parts.get(name).is_none_or(|q| !same(p, q)) {
            ids.push(name)
        }
    }
    ids.extend(
        after
            .parts
            .keys()
            .filter(|s| !before.parts.contains_key(*s)),
    );
    json!({"count":ids.len(),"parts":&ids[..ids.len().min(24)]})
}

pub struct Study<'a> {
    pub file: &'a Path,
    pub asset: &'a Asset,
    pub scene: &'a Scene,
    pub lod: u8,
}
impl Study<'_> {
    pub(super) fn text(&self) -> Result<String> {
        let text = fs::read_to_string(self.file).map_err(|e| e.to_string())?;
        if crate::language::parse(&text, Some(self.file))? != *self.asset {
            return Err("source changed since reload".into());
        }
        Ok(text)
    }
    pub(super) fn trial(
        &self,
        cache: &mut CompileCache,
        source: &Source,
        values: &[f64],
        protect: &[String],
    ) -> Result<(Asset, Scene)> {
        if values.iter().any(|v| !v.is_finite()) {
            return Err("non-finite proposal".into());
        }
        let asset = crate::language::parse(&source.edit(values), Some(self.file))?;
        let scene = cache.compile(&asset, self.lod)?;
        guard(self.scene, &scene, protect)?;
        Ok((asset, scene))
    }
    /// Compile edits entirely in memory. Keep the existing source path so includes
    /// and masks resolve exactly as they do on reload. Return failed fits to
    /// the observer for inspection rather than hiding their witnesses.
    pub fn proposal(
        &self,
        edits: &std::collections::BTreeMap<String, f64>,
        protect: &[String],
    ) -> Result<(Asset, Scene, crate::Trace)> {
        if edits.is_empty() || edits.values().any(|e| !e.is_finite()) {
            return Err("select 1..32 finite root literals".into());
        }
        let text = self.text()?;
        if let Some((name, &value)) = edits.first_key_value()
            && name.starts_with('@')
        {
            if edits.len() != 1 {
                return Err("use one included control per trial".into());
            }
            let root = self.file.canonicalize().map_err(|e| e.to_string())?;
            let revision = super::history::revision(&root)?;
            let target = super::literals::target(&root, &text, name, &revision)?;
            let module = fs::read_to_string(&target).map_err(|e| e.to_string())?;
            let (proposal, _) = super::literals::edit(&target, &module, name, &revision, value)?;
            let (asset, trace) =
                crate::language::provenance::preview_include(&text, self.file, &target, proposal)?;
            let scene = crate::compile(&asset, self.lod)?;
            guard(self.scene, &scene, protect)?;
            if super::history::revision(&root)? != revision {
                return Err("source changed during trial".into());
            }
            return Ok((asset, scene, trace));
        }
        let source = Source::new(&text, controls(edits.keys().cloned()))?;
        let replacement = source.edit(&edits.values().copied().collect::<Vec<_>>());
        let (asset, trace) = crate::parse_for_pick(&replacement, Some(self.file))?;
        let scene = crate::compile(&asset, self.lod)?;
        guard(self.scene, &scene, protect)?;
        Ok((asset, scene, trace))
    }
    pub fn apply(
        &self,
        axes: &[(String, Vec<f64>)],
        protect: &[String],
        path: &Path,
    ) -> Result<Value> {
        if axes.is_empty() || axes.iter().any(|a| a.1.len() != 1) {
            return Err("use one value per control".into());
        }
        let text = self.text()?;
        let source = Source::new(&text, controls(axes.iter().map(|s| s.0.clone())))?;
        let values = axes.iter().map(|s| s.1[0]).collect::<Vec<_>>();
        let (asset, scene) = self.trial(&mut CompileCache::default(), &source, &values, protect)?;
        check_fits(&asset, &scene, self.lod)?;
        save_sibling(self.file, path, &source.edit(&values))?;
        Ok(
            json!({"ok":true,"output":path,"changed":delta(self.scene,&scene),"warnings":scene.warnings}),
        )
    }
    fn json_field(&self, id: &str, point: Option<glam::Vec3>) -> Option<Value> {
        let part = self.scene.parts.get(id)?;
        let (index, source) = self
            .asset
            .parts
            .iter()
            .enumerate()
            .find(|(_, p)| p.id == id.split('[').next().unwrap())?;
        let crate::spec::Form::Implicit(field) = &source.form else {
            return None;
        };
        if !source.modifiers.is_empty() || source.follow.is_some() {
            return None;
        }
        let local = part.frame.q.conjugate() * (point? - part.frame.p);
        let mut info = field.program.trace(local);
        if let Some(active) = info["controls"].as_array() {
            info["active_controls"] = json!(
                active
                    .iter()
                    .map(|c| format!(
                        "/parts/{index}/form/implicit/program/code/{}/value",
                        c["register"]
                    ))
                    .collect::<Vec<_>>()
            );
        }
        Some(info)
    }

    fn discover(
        &self,
        trace: &crate::Trace,
        id: &str,
        text: &str,
        point: Option<glam::Vec3>,
    ) -> Result<Vec<Step>> {
        let mut names = vec![];
        if text.trim_start().starts_with('{') {
            let root: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
            if let Some((i, p)) = root["parts"]
                .as_array()
                .into_iter()
                .flatten()
                .enumerate()
                .find(|(_, p)| p["id"] == id.split('[').next().unwrap())
            {
                for (kind, form) in p["form"].as_object().into_iter().flatten() {
                    if kind == "implicit" {
                        let info = self.json_field(id, point);
                        let active = info.as_ref().and_then(|v| v["active_controls"].as_array());
                        for (j, node) in form["program"]["code"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .enumerate()
                        {
                            if node["op"] == "constant" && node["name"].is_string() {
                                names.push(format!(
                                    "/parts/{i}/form/implicit/program/code/{j}/value"
                                ));
                            }
                        }
                        if let Some(active) = active {
                            names.sort_by_key(|name| {
                                active
                                    .iter()
                                    .position(|key| key == name)
                                    .unwrap_or(usize::MAX)
                            });
                        }
                        continue;
                    }
                    for (key, value) in form.as_object().into_iter().flatten() {
                        if value.is_number()
                            && !matches!(key.as_str(), "segments" | "sides" | "steps" | "count")
                        {
                            names.push(format!("/parts/{i}/form/{kind}/{key}"));
                        }
                    }
                }
                for j in 0..3 {
                    if p["offset"][j].is_number() {
                        names.push(format!("/parts/{i}/offset/{j}"))
                    }
                }
            }
        } else {
            let mut row = json!({"id":id,"position":point});
            trace.annotate(self.scene, &mut row);
            for c in row["design"]["authored"]["controls"]
                .as_array()
                .into_iter()
                .flatten()
            {
                if let Some((file, _)) = c["source"].as_str().and_then(|s| s.rsplit_once(':'))
                    && Path::new(file) == self.file
                    && let Some(name) = c["name"].as_str()
                {
                    names.push(name.to_owned());
                }
            }
        }
        let mut steps = vec![];
        for name in names.into_iter().take(8) {
            let Ok(source) = Source::new(text, controls(std::iter::once(name.clone()))) else {
                continue;
            };
            let magnitude = source.initial[0].abs();
            let step = match source.units[0] {
                "mm" | "um" => 1.,
                "cm" => 0.1,
                "m" => 0.001,
                "deg" => 1.,
                _ if magnitude == 0. => 0.001,
                _ => magnitude * 0.01,
            };
            steps.push(Step { name, step });
        }
        if steps.is_empty() {
            return Err("no editable root controls discovered. Specify name=step or a JSON pointer explicitly".into());
        }
        Ok(steps)
    }
    pub fn influence(
        &self,
        at: &str,
        trace: &crate::Trace,
        steps: &[Step],
        view: &View,
        protect: &[String],
    ) -> Result<Value> {
        let text = self.text()?;
        let id = at.split('.').next().unwrap();
        let automatic = steps.is_empty();
        let discovered;
        let steps = if automatic {
            discovered = self.discover(trace, id, &text, None)?;
            &discovered[..]
        } else {
            steps
        };
        if steps.iter().any(|s| !s.step.is_finite() || s.step == 0.) {
            return Err("specify nonzero control steps".into());
        }
        let source = Source::new(&text, controls(steps.iter().map(|s| s.name.clone())))?;
        let mut cache = CompileCache::default();
        guard(self.scene, self.scene, protect)?;
        let p = self.scene.anchor(at)?.p;
        let [lo, hi] = self.scene.parts[id].bounds();
        let xy = view.project(p)?;
        let mut rows = Vec::new();
        for (i, s) in steps.iter().enumerate() {
            let mut values = source.initial.clone();
            values[i] += s.step;
            let mut row = json!({"name":s.name,"step":s.step,"unit":source.units[i],"from":source.initial[i],"to":values[i]});
            let effect = (|| -> Result<Value> {
                let (asset, scene) = self.trial(&mut cache, &source, &values, protect)?;
                check_fits(&asset, &scene, self.lod)?;
                let q = scene.anchor(at)?.p;
                let [a, b] = scene.parts[id].bounds();
                Ok(
                    json!({"world_mm":(q-p)*1000.,"screen_px":view.project(q)?-xy,"bounds_delta_mm":[(a-lo)*1000.,(b-hi)*1000.],"changed":delta(self.scene,&scene),"warning_count":scene.warnings.len()}),
                )
            })();
            match effect {
                Ok(v) => row["effect"] = v,
                Err(e) => row["rejected"] = json!(e),
            }
            rows.push(row);
        }
        Ok(
            json!({"automatic":automatic,"ok":rows.iter().any(|r|r["effect"].is_object()),"anchor":at,"world_m":p,"pixel":xy,"width":view.width,"effects":rows}),
        )
    }
    pub fn explore(
        &self,
        axes: &[(String, Vec<f64>)],
        view: &View,
        out: &Path,
        pass: &str,
        protect: &[String],
    ) -> Result<Value> {
        let text = self.text()?;
        let source = Source::new(&text, controls(axes.iter().map(|s| s.0.clone())))?;
        guard(self.scene, self.scene, protect)?;
        if axes.is_empty() {
            return Err("supply at least one control".into());
        }
        let mut sets = vec![vec![]];
        for (_, axis) in axes {
            if axis.is_empty()
                || axis.len() > 32 / sets.len()
                || axis.iter().any(|v| !v.is_finite())
            {
                return Err("supply 1..32 finite combinations".into());
            }
            sets = sets
                .into_iter()
                .flat_map(|s| {
                    axis.iter().map(move |x| {
                        let mut p = s.clone();
                        p.push(*x);
                        p
                    })
                })
                .collect();
        }
        let baseline = crate::render::render_view(self.asset, self.scene, view, pass)?;
        fs::create_dir(out).map_err(|e| format!("use a new output directory: {e}"))?;
        let write =
            |name: &str, data: &[u8]| fs::write(out.join(name), data).map_err(|e| e.to_string());
        write("original.png", &baseline)?;
        write("view.json", json!(view).to_string().as_bytes())?;
        let mut cache = CompileCache::default();
        let mut rows = vec![];
        for (i, values) in sets.iter().enumerate() {
            let label = axes
                .iter()
                .enumerate()
                .map(|(j, (name, _))| format!("{name}={}{}", values[j], source.units[j]))
                .collect::<Vec<_>>()
                .join(", ");
            let file = format!("variant-{:02}.png", i + 1);
            let mut row = json!({"controls":label,"values":values});
            match self.trial(&mut cache, &source, values, protect) {
                Ok((asset, scene)) => {
                    write(
                        &file,
                        &crate::render::render_view(&asset, &scene, view, pass)?,
                    )?;
                    row["changed"] = delta(self.scene, &scene);
                    row["warnings"] = json!(scene.warnings.len());
                    row["image"] = json!(file);
                    if let Err(e) = check_fits(&asset, &scene, self.lod) {
                        row["rejected"] = json!(e);
                    }
                }
                Err(e) => {
                    row["rejected"] = json!(e);
                }
            }
            rows.push(row);
        }
        let report = json!({"model":self.asset.name,"pass":pass,"ok":rows.iter().any(|r|r["rejected"].is_null()),"sheet":out.join("index.html"),"original":source.initial,"names":axes.iter().map(|s|&s.0).collect::<Vec<_>>(),"variants":rows});
        let html = include_str!("variants.html")
            .replace("__REPORT__", &report.to_string().replace('<', r"\u003c"));
        write("index.html", html.as_bytes())?;
        write("report.json", report.to_string().as_bytes())?;
        Ok(report)
    }
}
fn controls(names: impl Iterator<Item = String>) -> Vec<Control> {
    names
        .map(|name| Control {
            name,
            min: -1e100,
            max: 1e100,
        })
        .collect()
}

pub fn nudge(
    file: &Path,
    mut view: View,
    at: &str,
    pixel: glam::DVec2,
    ranges: Vec<(String, [f64; 2])>,
    protect: Vec<String>,
    output: Option<&Path>,
) -> Result<Value> {
    if ranges.is_empty() || !pixel.is_finite() {
        return Err("use a finite target and one or more bounded controls".into());
    }
    view.landmarks = vec![crate::camera::Landmark {
        name: "move".into(),
        anchor: Some(at.into()),
        world: None,
        pixel: pixel.as_vec2(),
    }];
    let plan = super::Plan {
        controls: ranges
            .into_iter()
            .map(|(name, [min, max])| Control { name, min, max })
            .collect(),
        protect,
        require_fits: true,
        contracts: vec![],
        views: vec![super::Input {
            name: "fixed".into(),
            camera: super::Camera::Inline(view),
            fit_camera: false,
            holdout: false,
            weight: 1.,
            curves: vec![],
            mask: None,
            photo: None,
            photo_png: None,
        }],
        iterations: 24,
        target_px: 0.25,
        max_landmark_px: None,
        require_holdout: false,
    };
    super::fit_plan(file, Path::new("."), plan, output, None, 0)
}

impl Study<'_> {
    /// Lexical candidates in the root file. Bounds are a suggested search
    /// window in source units, not a claim that every value will compile.
    pub fn handles(&self, trace: &crate::Trace, part: &str) -> Result<Value> {
        self.handles_at(trace, part, None)
    }

    pub fn handles_at(
        &self,
        trace: &crate::Trace,
        part: &str,
        point: Option<glam::Vec3>,
    ) -> Result<Value> {
        let p = self
            .scene
            .parts
            .get(part)
            .ok_or_else(|| format!("unknown part '{part}'"))?;
        let text = self.text()?;
        let mut pick = json!({"id":part,"position":point});
        trace.annotate(self.scene, &mut pick);
        if text.trim_start().starts_with('{')
            && let Some(field) = self.json_field(part, point)
        {
            pick["design"]["field"] = field;
        }
        let authored = &pick["design"]["authored"];
        let mut result = json!({"ok":true,"part":part,"source":p.source,"controls":[],
            "truncated":authored["truncated"] == true});
        if let Some(material) = pick["design"].get("material_source") {
            result["material_source"] = material.clone();
        }
        if let Some(field) = pick["design"].get("field") {
            result["field"] = field.clone();
        }
        let steps = match self.discover(trace, part, &text, point) {
            Ok(steps) => steps,
            Err(e) if e.starts_with("no editable") => {
                result["note"] = json!(
                    "No editable root scalar was traced. Check included files or the original generator. Sampled geometry alone cannot recover a formula."
                );
                if !text.trim_start().starts_with('{') {
                    super::literals::discover(self.file, authored, &mut result)?;
                    if result["source_revision"].is_string() {
                        result["path"] = authored["path"].clone();
                        result["bindings"] = pick["design"]["bindings"].clone();
                    }
                }
                return Ok(result);
            }
            Err(e) => return Err(e),
        };
        let src = Source::new(&text, controls(steps.iter().map(|s| s.name.clone())))?;
        for (i, s) in steps.iter().enumerate() {
            let item = authored["controls"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|c| c["name"] == s.name);
            let via: Vec<_> = item
                .into_iter()
                .flat_map(|c| c["via"].as_array())
                .flatten()
                .map(|v| &v["name"])
                .collect();
            let value = src.initial[i];
            let unit = src.units[i];
            let step = if unit.is_empty() || value == 0. {
                s.step
            } else {
                s.step.min(value.abs() / 10.)
            };
            let span = (value.abs() * 2.).max(step * 20.);
            let literal = item
                .and_then(|c| c["expression"].as_str())
                .map(str::to_owned)
                .unwrap_or_else(|| format!("{value}{unit}"));
            result["controls"].as_array_mut().unwrap().push(json!({
                "name":s.name,"value":value,"unit":unit,"step":step,"min":value-span,"max":value+span,
                "via":via,"literal":literal,"source":item.map(|c|&c["source"])}));
        }
        Ok(result)
    }

    /// Retain the source chain even when a perturbation is invalid. A stable
    /// index buffer permits displacement comparisons at the original indices.
    pub fn probe_handles(
        &self,
        trace: &crate::Trace,
        part: &str,
        triangle: Option<usize>,
    ) -> Result<Value> {
        self.probe_at(trace, part, triangle, None)
    }

    /// Probe the world-space point a pick returned. Compare distance to
    /// the new surface even if meshing assigned different vertex indices.
    pub fn probe_at(
        &self,
        trace: &crate::Trace,
        part: &str,
        triangle: Option<usize>,
        point: Option<glam::Vec3>,
    ) -> Result<Value> {
        self.probe(trace, part, triangle, point, false)
    }

    /// For an interactive point request, only recompile for controls active
    /// at this sample. Fall back to the full lexical trace on other forms.
    pub fn probe_point(
        &self,
        trace: &crate::Trace,
        part: &str,
        point: glam::Vec3,
    ) -> Result<Value> {
        self.probe(trace, part, None, Some(point), true)
    }

    fn probe(
        &self,
        trace: &crate::Trace,
        part: &str,
        triangle: Option<usize>,
        point: Option<glam::Vec3>,
        focus: bool,
    ) -> Result<Value> {
        let p = self
            .scene
            .parts
            .get(part)
            .ok_or_else(|| format!("unknown part '{part}'"))?;
        if triangle.is_some_and(|t| t >= p.mesh.triangles.len()) {
            return Err("triangle out of range".into());
        }
        let witness = point.or_else(|| {
            triangle.map(|t| {
                let [a, b, c] = p.mesh.triangles[t].map(|i| p.mesh.points[i]);
                p.frame.point((a + b + c) / 3.)
            })
        });
        let mut result = self.handles_at(trace, part, witness)?;
        if focus && let Some(names) = result["field"]["active_controls"].as_array().cloned() {
            let rows = result["controls"].as_array_mut().unwrap();
            if rows.iter().any(|r| names.contains(&r["name"])) {
                rows.retain(|r| names.contains(&r["name"]));
            }
        }
        result["triangle"] = json!(triangle);
        result["witness_m"] = json!(witness);
        let revision = result["source_revision"].as_str().map(str::to_owned);
        let rows = result["controls"].as_array_mut().unwrap();
        if rows.is_empty() {
            return Ok(result);
        }
        let text = self.text()?;
        let src = if revision.is_none() {
            Some(Source::new(
                &text,
                controls(rows.iter().map(|r| r["name"].as_str().unwrap().to_owned())),
            )?)
        } else {
            None
        };
        let mut cache = CompileCache::default();
        for (i, row) in rows.iter_mut().enumerate() {
            let step = row["step"].as_f64().unwrap();
            let proposal = if let Some(source) = &src {
                let mut values = source.initial.clone();
                values[i] += step;
                self.trial(&mut cache, source, &values, &[])
            } else {
                let target = Path::new(row["source"].as_str().unwrap().rsplit_once(':').unwrap().0);
                let name = row["name"].as_str().unwrap();
                let module = fs::read_to_string(target).map_err(|e| e.to_string())?;
                let (replacement, _) = super::literals::edit(
                    target,
                    &module,
                    name,
                    revision.as_ref().unwrap(),
                    row["value"].as_f64().unwrap() + step,
                )?;
                crate::language::provenance::preview_include(&text, self.file, target, replacement)
                    .and_then(|(asset, _)| {
                        cache.compile(&asset, self.lod).map(|scene| (asset, scene))
                    })
            };
            let scene = match proposal {
                Ok((_, s)) => s,
                Err(e) => {
                    row["rejected"] = json!(e);
                    continue;
                }
            };
            let changes = delta(self.scene, &scene);
            row["changed"] = changes["count"].clone();
            if revision.is_some() {
                row["affected"] = changes["parts"].clone();
            }
            let Some(q) = scene.parts.get(part) else {
                row["rejected"] = json!("part disappears at this step");
                continue;
            };
            let [lo, hi] = p.bounds();
            let [a, b] = q.bounds();
            let center = |p: &crate::Instance| {
                let [min, max] = p.mesh.bounds();
                p.frame.point((min + max) * 0.5)
            };
            row["center_shift_mm"] = json!((center(q) - center(p)) * 1000.);
            row["bounds_motion_mm"] = json!(1000. * lo.distance(a).max(hi.distance(b)));
            if let Some(w) = witness {
                let local = q.frame.q.inverse() * (w - q.frame.p);
                let nearest = q
                    .mesh
                    .triangles
                    .iter()
                    .map(|t| crate::contact::distance2(local, t.map(|i| q.mesh.points[i])))
                    .fold(f32::INFINITY, f32::min);
                row["surface_gap_mm"] = json!(nearest.sqrt() * 1000.);
            }
            if p.mesh.triangles != q.mesh.triangles || p.mesh.points.len() != q.mesh.points.len() {
                row["topology_changed"] = json!(true);
                continue;
            }
            let displacement = |j: usize| {
                (q.frame.point(q.mesh.points[j]) - p.frame.point(p.mesh.points[j])) * 1000.
            };
            let peak = (0..p.mesh.points.len())
                .map(|j| displacement(j).length())
                .fold(0., f32::max);
            row["motion_mm"] = json!(peak);
            if let Some(t) = triangle {
                let [a, b, c] = p.mesh.triangles[t].map(displacement);
                let d = (a + b + c) / 3.;
                row["centroid_shift_mm"] = json!(d);
                row["local_motion_mm"] = json!(d.length());
            }
        }
        if let Some(rev) = revision
            && super::history::revision(self.file)? != rev
        {
            return Err("source changed during probes".into());
        }
        let rank = |r: &Value| {
            if witness.is_some() {
                r["surface_gap_mm"].as_f64().unwrap_or(-1.)
            } else {
                r["motion_mm"]
                    .as_f64()
                    .or_else(|| r["bounds_motion_mm"].as_f64())
                    .unwrap_or(-1.)
            }
        };
        rows.sort_by(|a, b| rank(b).total_cmp(&rank(a)));
        Ok(result)
    }
}

impl Study<'_> {
    /// Original values and units for explicit root controls without running
    /// any out-of-bounds perturbation on an already failing model.
    pub fn literal_values(
        &self,
        names: impl Iterator<Item = String>,
    ) -> Result<Vec<(f64, String)>> {
        let text = self.text()?;
        let source = Source::new(&text, controls(names))?;
        Ok(source
            .initial
            .into_iter()
            .zip(source.units.into_iter().map(str::to_owned))
            .collect())
    }
}
