//! Revision-scoped requests. The live browser owns an independent worker, so
//! a background inspection cannot change the viewer's selected file or LOD.
use crate::doctor;
use meshwright::{
    CompileCache, Result, Scene, Trace, camera::View, parse_for_pick_cached, render, spec::Asset,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, BufRead, Write},
    path::{Path, PathBuf},
    time::Instant,
};

pub struct Model<'a> {
    pub asset: &'a Asset,
    pub scene: &'a Scene,
    pub trace: &'a Trace,
}
impl Model<'_> {
    fn annotate(&self, hit: &mut Value) {
        self.trace.annotate(self.scene, hit);
        let Some(id) = hit["id"].as_str() else { return };
        let p = &self.scene.parts[id];
        let base = id.split('[').next().unwrap();
        if let Some(part) = self.asset.parts.iter().find(|part| part.id == base) {
            hit["design"]["placement"] = json!({"on":part.on,"offset_m":part.offset,"rotate_deg":part.rotate,
                "position_m":p.frame.p,"quaternion_xyzw":p.frame.q,"modifiers":part.modifiers});
        }
        if !p.mesh.deformation.is_empty() {
            hit["design"]["deformation"] = json!(p.mesh.deformation);
        }
    }
    pub fn inspect(
        &self,
        part: Option<&str>,
        group: Option<&str>,
        geometry: bool,
        changed: Option<&[String]>,
    ) -> Result<Value> {
        if part.is_some() && group.is_some() {
            return Err("select either a part or a group".into());
        }
        let mut parts = Vec::new();
        let mut text = serde_json::Map::new();
        for (id, p) in &self.scene.parts {
            if part.is_some_and(|s| s != id)
                || group.is_some_and(|s| !id.starts_with(s))
                || changed.is_some_and(|names| names.binary_search(id).is_err())
            {
                continue;
            }
            let mut item = json!({"id":id,"material":p.material,"source":p.source,"bounds":p.bounds(),"triangles":p.mesh.triangles.len()});
            if geometry {
                self.annotate(&mut item);
                item["local_bounds"] = json!(p.mesh.bounds());
                if !p.route.is_empty() {
                    item["route"] = json!(p.route);
                }
                if !text.contains_key(&p.material) {
                    let metrics =
                        meshwright::masks::text_metrics(&self.asset.materials[&p.material])?;
                    text.insert(p.material.clone(), json!(metrics));
                }
            }
            parts.push(item);
        }
        if parts.is_empty() && changed.is_none() {
            return Err("selection matches no instances".into());
        }
        text.retain(|_, v| v != &json!([]));
        Ok(json!({"ok":true,"instances":parts.len(),"parts":parts,"text_metrics":text}))
    }
    pub fn pick(&self, xy: [usize; 2], view: &View, stack: bool) -> Result<Value> {
        let mut hit = render::pick_view(self.asset, self.scene, xy, view)?;
        self.annotate(&mut hit);
        if stack && hit["hit"] == true {
            let mut isolated = self.scene.inspection_copy();
            let mut id = hit["id"].as_str().unwrap().to_string();
            let mut behind = Vec::new();
            for _ in 0..7 {
                isolated.parts.remove(&id);
                if isolated.parts.is_empty() {
                    break;
                }
                let mut next = render::pick_view(self.asset, &isolated, xy, view)?;
                let Some(name) = next["id"].as_str() else {
                    break;
                };
                id = name.to_string();
                self.annotate(&mut next);
                behind.push(next);
            }
            hit["behind"] = json!(behind);
        }
        Ok(hit)
    }
}
pub fn view(scene: &Scene, name: &str, width: usize) -> Result<View> {
    let (a, e) = match name {
        "front" => (0., 0.),
        "back" | "rear" => (180., 0.),
        "left" => (-90., 0.),
        "right" => (90., 0.),
        "top" => (0., 90.),
        "bottom" => (0., -90.),
        "hero" => (33., 19.),
        "low" => (0., 5.),
        path => return View::read(path),
    };
    render::capture_view(scene, width, a, e)
}
pub fn renders(
    asset: &Asset,
    scene: &Scene,
    names: &[String],
    dir: &Path,
    width: usize,
    pass: &str,
) -> Result<Value> {
    if names.is_empty() || names.len() > 32 {
        return Err("use 1..32 views".into());
    }
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut files = Vec::new();
    for (i, name) in names.iter().enumerate() {
        let v = view(scene, name, width)?;
        let img = render::render_view(asset, scene, &v, pass)?;
        let path = dir.join(format!("view-{:02}.png", i + 1));
        let camera = path.with_extension("json");
        v.save(camera.to_str().ok_or("invalid camera path")?)?;
        fs::write(&path, img).map_err(|e| e.to_string())?;
        files.push(json!({"name":name,"image":path,"view":camera}));
    }
    Ok(json!({"ok":true,"views":files}))
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Op {
    Reload {
        lod: Option<u8>,
        #[serde(default)]
        compact: bool,
    },
    Feedback(crate::feedback::Options),
    Inspect {
        part: Option<String>,
        group: Option<String>,
        #[serde(default)]
        geometry: bool,
        #[serde(default)]
        changed: bool,
    },
    Render {
        views: Vec<String>,
        out: PathBuf,
        width: Option<usize>,
        pass: Option<String>,
    },
    Pick {
        x: usize,
        y: usize,
        view: Option<String>,
        width: Option<usize>,
        #[serde(default)]
        stack: bool,
    },
    Review {
        plan: Option<PathBuf>,
        out: PathBuf,
        #[serde(default)]
        require: Vec<String>,
        #[serde(default)]
        closeups: bool,
    },
    Batch {
        requests: Vec<Op>,
    },
}
struct Snapshot {
    asset: Asset,
    scene: Scene,
    trace: Trace,
    lod: u8,
    changed: Vec<String>,
    prior: Option<render::feedback::Revision>,
}
impl Snapshot {
    fn query(
        &self,
        file: &Path,
        op: Op,
        cache: &mut meshwright::review::ClearanceCache,
    ) -> Result<Value> {
        let model = Model {
            asset: &self.asset,
            scene: &self.scene,
            trace: &self.trace,
        };
        match op {
            Op::Feedback(opt) => opt.report(
                &self.asset,
                &self.scene,
                self.lod,
                &render::feedback::Revision::capture(&self.asset, &self.scene),
                self.prior.as_ref(),
            ),
            Op::Inspect {
                part,
                group,
                geometry,
                changed,
            } => model.inspect(
                part.as_deref(),
                group.as_deref(),
                geometry,
                changed.then_some(&self.changed),
            ),
            Op::Render {
                views,
                out,
                width,
                pass,
            } => renders(
                &self.asset,
                &self.scene,
                &views,
                &out,
                width.unwrap_or(900),
                pass.as_deref().unwrap_or("beauty"),
            ),
            Op::Pick {
                x,
                y,
                view: name,
                width,
                stack,
            } => model.pick(
                [x, y],
                &view(
                    &self.scene,
                    name.as_deref().unwrap_or("hero"),
                    width.unwrap_or(900),
                )?,
                stack,
            ),
            Op::Review {
                plan,
                out,
                require,
                closeups,
            } => doctor::Options {
                plan,
                out,
                require,
                risks: closeups,
            }
            .level(&self.asset, &self.scene, file, self.lod, Some(cache)),
            Op::Batch { requests } => {
                if requests.is_empty()
                    || requests.len() > 32
                    || requests
                        .iter()
                        .any(|r| matches!(r, Op::Batch { .. } | Op::Reload { .. }))
                {
                    return Err("batch accepts 1..32 read operations".into());
                }
                let results = requests
                    .into_iter()
                    .map(|r| self.query(file, r, cache))
                    .collect::<Result<Vec<_>>>()?;
                Ok(json!({"ok":results.iter().all(|v|v["ok"]==true),"results":results}))
            }
            Op::Reload { .. } => Err("reload must be a standalone operation".into()),
        }
    }
}
#[derive(Default)]
struct Session {
    revision: u64,
    current: Option<Snapshot>,
    evaluations: meshwright::EvaluationCache,
    cache: CompileCache,
    crossings: meshwright::review::ClearanceCache,
}
impl Session {
    fn handle(&mut self, file: &Path, line: &str) -> Result<Value> {
        let mut input: Value = serde_json::from_str(line).map_err(|e| e.to_string())?;
        if let Some(rev) = input.as_object_mut().and_then(|v| v.remove("revision"))
            && rev.as_u64() != Some(self.revision)
        {
            return Err(format!(
                "stale revision, current revision is {}",
                self.revision
            ));
        }
        let op: Op = serde_json::from_value(input).map_err(|e| e.to_string())?;
        let Op::Reload { lod, compact } = op else {
            return self.current.as_ref().ok_or("reload first")?.query(
                file,
                op,
                &mut self.crossings,
            );
        };
        let lod = lod.unwrap_or_else(|| self.current.as_ref().map_or(0, |s| s.lod));
        if lod > 2 {
            return Err("expected LOD 0..2".into());
        }
        let source = fs::read_to_string(file).map_err(|e| e.to_string())?;
        let (asset, trace) = parse_for_pick_cached(&source, Some(file), &mut self.evaluations)?;
        let scene = self.cache.compile(&asset, lod)?;
        let (changed, removed) = if let Some(prev) = &self.current {
            (
                scene.changed_since(&prev.scene),
                prev.scene
                    .parts
                    .keys()
                    .filter(|k| !scene.parts.contains_key(*k))
                    .cloned()
                    .collect::<Vec<_>>(),
            )
        } else {
            (scene.parts.keys().cloned().collect(), vec![])
        };
        let mut report = json!({"ok":true,"lod":lod,"instances":scene.parts.len(),"triangles":scene.triangles,"reused":self.cache.reused()});
        if compact {
            report["cached_expressions"] = json!(self.evaluations.hits());
            report["changed_count"] = json!(changed.len());
            report["removed_count"] = json!(removed.len());
        } else {
            report["changed"] = json!(changed);
            report["removed"] = json!(removed);
        }
        self.revision += 1;
        self.current = Some(Snapshot {
            asset,
            scene,
            trace,
            lod,
            changed,
            prior: self
                .current
                .as_ref()
                .filter(|s| s.lod == lod)
                .map(|s| render::feedback::Revision::capture(&s.asset, &s.scene)),
        });
        Ok(report)
    }
}
pub fn run(file: &Path) -> io::Result<()> {
    let mut session = Session::default();
    let mut stdout = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let line = line?;
        let start = Instant::now();
        let mut response = session
            .handle(file, &line)
            .unwrap_or_else(|e| json!({"ok":false,"error":e}));
        response["revision"] = json!(session.revision);
        response["elapsed_ms"] = json!(start.elapsed().as_secs_f64() * 1000.);
        writeln!(stdout, "{response}")?;
        stdout.flush()?;
    }
    Ok(())
}
