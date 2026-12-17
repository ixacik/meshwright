//! Optional file-backed deltas. One last successful check per canonical source and LOD.
use meshwright::{
    Result, Scene,
    render::feedback::{Revision, closeup},
    spec::Asset,
    warnings,
};
use serde::Deserialize;
use serde_json::{Value, json};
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
}

impl Options {
    pub fn report(
        &self,
        asset: &Asset,
        scene: &Scene,
        lod: u8,
        now: &Revision,
        prev: Option<&Revision>,
    ) -> Result<Value> {
        if self.min_visible.is_some() && self.part.is_none() {
            return Err("--min-visible requires --part".into());
        }
        let (mut result, changed) = now.compare(prev, lod);
        let audit = warnings::audit(asset, scene, lod, true);
        result["failed_fits"] = audit["failed_fits"].clone();
        result["shading_advisories"] = audit["shading"]["advisories"].clone();
        if audit["ok"] == false {
            result["ok"] = json!(!self.strict);
            result["first_fit"] = audit["fits"][0].clone();
        }
        if self.part.is_some() || self.out.is_some() {
            let ids = if let Some(part) = &self.part {
                std::slice::from_ref(part)
            } else {
                &changed[..changed.len().min(2)]
            };
            let mut views = vec![];
            for (i, id) in ids.iter().enumerate() {
                let dir = self
                    .out
                    .as_ref()
                    .map(|root| root.join(format!("crop-{}", i + 1)));
                let mut v = closeup(
                    asset,
                    scene,
                    id,
                    self.angle.unwrap_or([0., 0.]),
                    dir.as_deref(),
                )?;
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
        Ok(result)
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
    if opt.out.is_some() && opt.part.is_none() && !since {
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
    let mut result = opt.report(asset, scene, lod, &now, prev.as_ref())?;
    if let Some(dest) = path {
        result["baseline"] = json!(prev.is_none());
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
