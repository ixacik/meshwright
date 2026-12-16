//! Optional section contracts. A focused compile skips unrelated include
//! files before reading them, so even a half-written file cannot block it.
use crate::{Result, geometry::require, spec::Part};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap as Map, BTreeSet as Set};
use std::path::{Component, Path, PathBuf};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    #[serde(default)]
    shared: Vec<PathBuf>,
    sections: Vec<Section>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Section {
    name: String,
    files: Vec<PathBuf>,
    #[serde(default)]
    needs: Vec<String>,
    #[serde(default)]
    exports: Vec<String>,
    triangles: usize,
    bounds: Option<[[f32; 3]; 2]>,
}
#[derive(Default)]
pub(crate) struct Partition {
    owners: Map<PathBuf, String>,
    active: Set<String>,
    loaded: Set<PathBuf>,
    ids: Map<String, String>,
}
impl Partition {
    pub fn enter(&mut self, path: &Path) -> Result<bool> {
        let owner = self
            .owners
            .get(path)
            .ok_or_else(|| format!("unassigned include {}", path.display()))?;
        if owner.is_empty() || self.active.contains(owner) {
            self.loaded.insert(path.to_owned());
            return Ok(true);
        }
        Ok(false)
    }
    pub fn label(&mut self, path: &Path, parts: &[Part]) {
        let owner = &self.owners[path];
        for p in parts {
            self.ids
                .entry(p.id.clone())
                .or_insert_with(|| owner.clone());
        }
    }
}

pub fn check(path: &Path, focus: Option<&str>, output: Option<&Path>) -> Result<Value> {
    let file = path.with_extension("team.json");
    let plan: Plan = serde_json::from_slice(
        &std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?,
    )
    .map_err(|e| format!("{}: {e}", file.display()))?;
    let mut partition = Partition::default();
    let mut closure = Map::<String, Set<String>>::new();
    let dir = path.parent().unwrap_or(Path::new("."));
    let mut assign = |paths: &[PathBuf], name: &str| -> Result<()> {
        for f in paths {
            require(
                !f.as_os_str().is_empty()
                    && f.components().all(|c| matches!(c, Component::Normal(_))),
                "team paths must be relative to the entry file",
            )?;
            if partition
                .owners
                .insert(dir.join(f), name.to_owned())
                .is_some()
            {
                return Err(format!("multiple owners for {}", f.display()));
            }
        }
        Ok(())
    };
    assign(&plan.shared, "")?;
    require(
        (1..=128).contains(&plan.sections.len()),
        "expected 1..128 team sections",
    )?;
    for s in &plan.sections {
        require(
            !s.name.is_empty()
                && !closure.contains_key(&s.name)
                && !s.files.is_empty()
                && s.triangles > 0,
            "expected distinct section names, files and a positive triangle budget",
        )?;
        assign(&s.files, &s.name)?;
        let mut deps = Set::from([s.name.clone()]);
        for n in &s.needs {
            deps.extend(
                closure
                    .get(n)
                    .ok_or_else(|| format!("{} needs {n}, declare dependencies first", s.name))?
                    .iter()
                    .cloned(),
            );
        }
        closure.insert(s.name.clone(), deps);
    }
    partition.active = match focus {
        Some(target) => closure
            .get(target)
            .ok_or_else(|| format!("unknown section {target}"))?
            .clone(),
        None => closure.keys().cloned().collect(),
    };
    let (asset, team) = crate::language::parse_section(path, partition)?;
    for (f, n) in &team.owners {
        if (n.is_empty() || team.active.contains(n)) && !team.loaded.contains(f) {
            return Err(format!(
                "{} missing from selected includes, check needs and spelling",
                f.display()
            ));
        }
    }
    let scene = crate::compile(&asset, 0)?;
    let mut owners = Map::new();
    for p in &asset.parts {
        let owner = team
            .ids
            .get(&p.id)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("{} must be created by an owned include", p.id))?;
        owners.insert(p.id.clone(), owner);
        for id in p.generated_ids()? {
            owners.insert(id, owner);
        }
        if let Some(r) = &p.radial {
            for i in 0..r.count {
                owners.insert(format!("{}[{i}]", p.id), owner);
            }
        }
    }
    for id in scene.parts.keys() {
        if !owners.contains_key(id) {
            return Err(format!("unclaimed instance {id}"));
        }
    }
    let mut reports = Vec::new();
    for s in plan
        .sections
        .iter()
        .filter(|s| team.active.contains(&s.name))
    {
        let mut count = 0usize;
        let mut triangles = 0usize;
        let mut lo = glam::Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        for (id, part) in &scene.parts {
            if owners[id] != &s.name {
                continue;
            }
            let [a, b] = part.bounds();
            lo = lo.min(a);
            hi = hi.max(b);
            if let Some([l, h]) = s.bounds
                && (!a.cmpge(glam::Vec3::from_array(l)).all()
                    || !b.cmple(glam::Vec3::from_array(h)).all())
            {
                return Err(format!(
                    "{}: {id} exceeds world bounds, actual [{a}, {b}]",
                    s.name
                ));
            }
            triangles += part.mesh.triangles.len();
            count += 1;
        }
        if count == 0 || triangles > s.triangles {
            return Err(format!(
                "{} has {count} parts, used {triangles}/{} triangles",
                s.name, s.triangles
            ));
        }
        let mut frames = Map::new();
        for key in &s.exports {
            let frame = scene.anchor(key)?;
            let id = key.split_once('.').unwrap().0;
            if owners[id] != &s.name {
                return Err(format!(
                    "{} cannot export {key} owned by {}",
                    s.name, owners[id]
                ));
            }
            frames.insert(key, json!({"origin":frame.p,"rotation":frame.q}));
        }
        reports.push(json!({"section":s.name,"files":s.files,"needs":s.needs,"parts":count,"triangles":triangles,"budget":s.triangles,"bounds":[lo,hi],"frames":frames}));
    }
    if let Some(out) = output {
        require(
            out.extension().is_some_and(|s| s == "glb"),
            "expected .glb output",
        )?;
        std::fs::write(out, crate::export::glb(&asset, &scene)?).map_err(|e| e.to_string())?;
    }
    Ok(
        json!({"ok":true,"asset":asset.name,"focus":focus,"shared":plan.shared,"sections":reports,"triangles":scene.triangles,"warnings":scene.warnings}),
    )
}
