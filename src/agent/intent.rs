//! Durable, project-local rationale and explicitly scoped evidence.
//! Read-only recall never runs instructions or follows paths from a record.
use super::{Path, PathBuf, Result, Snapshot, Value, fs, json};
use meshwright::{render::feedback::Revision, review::physical::bearing_contact};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, io::Write};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Note {
    id: String,
    part: String,
    why: String,
    #[serde(default)]
    related: Vec<String>,
    #[serde(default)]
    evidence: Vec<String>,
    #[serde(default)]
    unresolved: Vec<String>,
    #[serde(default)]
    require_bearing: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Record {
    version: u8,
    note: Note,
    signatures: BTreeMap<String, String>,
    baseline: Option<Value>,
}

fn directory(file: &Path) -> Result<PathBuf> {
    let mut name = file.file_name().ok_or("missing source name")?.to_owned();
    name.push(".intent");
    let dir = file.with_file_name(name);
    if dir.is_symlink() {
        return Err("intent directory cannot be a symbolic link".into());
    }
    Ok(dir)
}

impl Note {
    fn validate(&self) -> Result<()> {
        if self.id.is_empty()
            || self.id.len() > 64
            || !self
                .id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
        {
            return Err("use a 1..64 character intent ID with letters, digits, '-' or '_'".into());
        }
        if self.related.len() > 32
            || self.evidence.len() > 32
            || self.unresolved.len() > 32
            || self
                .related
                .iter()
                .chain(&self.evidence)
                .chain(&self.unresolved)
                .chain([&self.why, &self.part])
                .any(|s| s.trim().is_empty() || s.len() > 2048)
        {
            return Err(
                "provide a part, rationale and up to 32 entries per list, 2048 bytes each".into(),
            );
        }
        Ok(())
    }
}

fn check(model: &Snapshot, part: &str) -> Value {
    bearing_contact(&model.scene, part).unwrap_or_else(|e| json!({"ok":false,"error":e}))
}

pub(super) fn remember(model: &Snapshot, file: &Path, note: Note) -> Result<Value> {
    note.validate()?;
    let dir = directory(file)?;
    let path = dir.join(format!("{}.json", note.id));
    if model.lod != 0 || meshwright::parse_file(file)? != model.asset {
        return Err("reload current dependencies at full detail before recording intent".into());
    }
    let baseline = note.require_bearing.then(|| check(model, &note.part));
    if baseline.as_ref().is_some_and(|b| b["ok"] != true) {
        return Err("sampled bearing must pass before it can be recorded".into());
    }
    let revision = Revision::capture(&model.asset, &model.scene);
    let mut signatures = BTreeMap::new();
    for id in std::iter::once(note.part.as_str())
        .chain(note.related.iter().map(String::as_str))
        .chain(baseline.as_ref().and_then(|b| b["host"].as_str()))
    {
        let sig = revision
            .signature(id)
            .ok_or_else(|| format!("unknown part '{id}'"))?;
        signatures.insert(id.to_owned(), sig);
    }
    let record = Record {
        version: 1,
        note,
        signatures,
        baseline,
    };
    let bytes = serde_json::to_vec_pretty(&record).map_err(|e| e.to_string())?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut out = fs::File::create_new(&path)
        .map_err(|e| format!("cannot create {}: {e}", path.display()))?;
    if let Err(e) = out.write_all(&bytes).and_then(|()| out.sync_all()) {
        let _ = fs::remove_file(&path);
        return Err(e.to_string());
    }
    Ok(json!({"ok":true,"saved":path,"record":record}))
}

pub(super) fn recall(model: &Snapshot, file: &Path, part: Option<String>) -> Result<Value> {
    if model.lod != 0 {
        return Err("recall needs a full-detail reload".into());
    }
    let dir = directory(file)?;
    let mut paths = Vec::new();
    if dir.try_exists().map_err(|e| e.to_string())? {
        for entry in fs::read_dir(&dir).map_err(|e| e.to_string())? {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.extension().is_some_and(|s| s == "json") {
                paths.push(path);
            }
        }
    }
    paths.sort();
    let revision = Revision::capture(&model.asset, &model.scene);
    let mut records = Vec::new();
    let mut failed = 0;
    for path in paths {
        let meta = path.symlink_metadata().map_err(|e| e.to_string())?;
        if !meta.is_file() || meta.len() > 2_000_000 {
            return Err(format!("invalid intent record {}", path.display()));
        }
        let record: Record = serde_json::from_slice(&fs::read(&path).map_err(|e| e.to_string())?)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        record.note.validate()?;
        if record.version != 1
            || !record.signatures.contains_key(&record.note.part)
            || record.note.require_bearing != record.baseline.is_some()
        {
            return Err(format!("invalid intent record {}", path.display()));
        }
        if part
            .as_ref()
            .is_some_and(|id| !record.signatures.contains_key(id))
        {
            continue;
        }
        let mut changed = Vec::new();
        let mut removed = Vec::new();
        for (id, sig) in &record.signatures {
            match revision.signature(id) {
                None => removed.push(id),
                Some(now) if &now != sig => changed.push(id),
                _ => {}
            }
        }
        let check = record.baseline.as_ref().map(|old| {
            let mut now = check(model, &record.note.part);
            if now["host"] != old["host"] {
                now["ok"] = json!(false);
                now["expected_host"] = old["host"].clone();
            }
            if now["ok"] != true {
                failed += 1;
            }
            now
        });
        let focus = &record.note.part;
        let instance = model.scene.parts.get(focus);
        let children: Vec<_> = model
            .scene
            .parts
            .iter()
            .filter(|(_, p)| p.parent.as_ref() == Some(focus))
            .map(|(id, _)| id)
            .collect();
        records.push(json!({"note":record.note,"scope_unchanged":changed.is_empty() && removed.is_empty(),
            "changed":changed,"removed":removed,"baseline":record.baseline,"check":check,
            "source":instance.and_then(|p|p.source.as_ref()),"parent":instance.and_then(|p|p.parent.as_ref()),"children":children}));
    }
    Ok(json!({"ok":failed==0,"failed_checks":failed,"records":records}))
}
