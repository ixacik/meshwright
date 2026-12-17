//! Reversible, file-local scalar edits. The receipt is immutable: the exact
//! source on disk identifies which side of a transition is currently active.
use super::{
    Control, Source,
    experiments::{delta, guard},
};
use crate::{Result, Scene, spec::Asset};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::Write,
    path::{Path, PathBuf},
};

fn read(path: &Path) -> Result<Vec<u8>> {
    fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn canonical(file: &Path) -> Result<PathBuf> {
    let kind = fs::symlink_metadata(file).map_err(|e| format!("{}: {e}", file.display()))?;
    if !kind.is_file() {
        return Err("history requires a regular source file, not a symlink".into());
    }
    file.canonicalize().map_err(|e| e.to_string())
}

fn review_inputs(file: &Path, deps: &mut BTreeSet<PathBuf>) -> Result<()> {
    let review = file.with_extension("review.json");
    let mut matching = file.with_extension("match.json");
    deps.insert(review.clone());
    if review.try_exists().map_err(|e| e.to_string())? {
        let plan: Value = serde_json::from_slice(&read(&review)?).map_err(|e| e.to_string())?;
        if let Some(path) = plan["reference_plan"].as_str() {
            matching = review.parent().unwrap().join(path);
        }
    }
    deps.insert(matching.clone());
    if matching.try_exists().map_err(|e| e.to_string())? {
        let plan: super::Plan =
            serde_json::from_slice(&read(&matching)?).map_err(|e| e.to_string())?;
        let root = matching.parent().ok_or("missing match plan directory")?;
        for input in plan.views {
            if let super::Camera::File(path) = input.camera {
                deps.insert(root.join(path));
            }
            for path in input.mask.into_iter().chain(input.photo) {
                deps.insert(root.join(path));
            }
        }
    }
    Ok(())
}

// Change detection, not a signature. Hash paths, content and absence, including
// the creation of a review or match plan where one did not previously exist.
fn fingerprint(file: &Path, text: &str, deps: &BTreeSet<PathBuf>) -> Result<String> {
    fingerprint_with(file, text, deps, None)
}

fn fingerprint_with(
    file: &Path,
    text: &str,
    deps: &BTreeSet<PathBuf>,
    overlay: Option<(&Path, &str)>,
) -> Result<String> {
    let mut hash = DefaultHasher::new();
    file.hash(&mut hash);
    text.hash(&mut hash);
    for path in deps {
        path.hash(&mut hash);
        if let Some((_, replacement)) = overlay.filter(|(target, _)| target == path) {
            Some(replacement.as_bytes()).hash(&mut hash);
        } else if path.try_exists().map_err(|e| e.to_string())? {
            Some(read(path)?).hash(&mut hash);
        } else {
            None::<Vec<u8>>.hash(&mut hash);
        }
    }
    Ok(format!("{:016x}", hash.finish()))
}

fn inputs(file: &Path) -> Result<BTreeSet<PathBuf>> {
    let mut paths = Vec::new();
    crate::parse_tracked(file, &mut paths)?;
    let mut deps = paths.into_iter().skip(1).collect();
    review_inputs(file, &mut deps)?;
    Ok(deps)
}

/// Digest the actual editable source and dependencies for a later --expect.
pub fn revision(file: &Path) -> Result<String> {
    let file = canonical(file)?;
    let text = fs::read_to_string(&file).map_err(|e| e.to_string())?;
    fingerprint(&file, &text, &inputs(&file)?)
}

/// Structured CLI handoff. No command-string parsing is needed and the
/// receiver must explicitly prepare and apply before any source is changed.
pub fn prepare_args(
    file: &Path,
    receipt: &Path,
    revision: &str,
    edits: &Value,
    protect: &[String],
) -> Result<Vec<String>> {
    let path = |p: &Path| p.to_str().map(str::to_owned).ok_or("invalid path");
    let mut argv = vec![
        "history".to_owned(),
        path(file)?,
        "prepare".into(),
        path(receipt)?,
        "--expect".into(),
        revision.to_owned(),
    ];
    for (name, value) in edits.as_object().ok_or("missing edit map")? {
        argv.push(format!("{name}={value}"));
    }
    for id in protect {
        argv.extend(["--protect".into(), id.clone()]);
    }
    Ok(argv)
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    version: u32,
    file: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    include: Option<PathBuf>,
    from: String,
    to: String,
    // Preserve the formatting, comments and original units for exact undo.
    original: String,
    // Keep decimal values as supplied to avoid rounding them twice.
    edits: Vec<String>,
    protected: Vec<String>,
}

impl Receipt {
    fn prepare(file: &Path, current: &str, args: &[String]) -> Result<Self> {
        let mut edits = Vec::new();
        let mut protected = Vec::new();
        let mut expect = None;
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--protect" => protected.push(args.next().ok_or("missing protected ID")?.clone()),
                "--expect" if expect.is_none() => {
                    expect = Some(args.next().ok_or("missing revision")?)
                }
                _ => edits.push(arg.clone()),
            }
        }
        let deps = inputs(file)?;
        let from = fingerprint(file, current, &deps)?;
        if expect.is_some_and(|e| e != &from) {
            return Err("stale revision: source or dependencies changed since preview".into());
        }
        let include = if edits.iter().any(|e| e.starts_with('@')) {
            let [edit] = edits.as_slice() else {
                return Err("use a single included literal per receipt".into());
            };
            let (name, _) = edit.rsplit_once('=').ok_or("expected name=value")?;
            Some(super::literals::target(file, current, name, &from)?)
        } else {
            None
        };
        let original = match &include {
            Some(path) => fs::read_to_string(path).map_err(|e| e.to_string())?,
            None => current.into(),
        };
        let mut receipt = Self {
            version: if include.is_some() { 2 } else { 1 },
            include,
            file: file.into(),
            original,
            from,
            to: String::new(),
            edits,
            protected,
        };
        let (candidate, _) = receipt.candidate()?;
        receipt.to = receipt.digest(&candidate, &deps)?;
        Ok(receipt)
    }

    fn digest(&self, side: &str, deps: &BTreeSet<PathBuf>) -> Result<String> {
        if let Some(path) = &self.include {
            let root = fs::read_to_string(&self.file).map_err(|e| e.to_string())?;
            fingerprint_with(&self.file, &root, deps, Some((path, side)))
        } else {
            fingerprint(&self.file, side, deps)
        }
    }

    fn candidate(&self) -> Result<(String, Value)> {
        if !(1..=32).contains(&self.edits.len()) {
            return Err("use 1..32 literal edits".into());
        }
        let mut controls = vec![];
        let mut values = vec![];
        for edit in &self.edits {
            let (name, v) = edit.rsplit_once('=').ok_or("expected name=value")?;
            let number: f64 = v
                .parse()
                .map_err(|_| format!("expected finite value for {name}"))?;
            if !number.is_finite() {
                return Err("expected finite values".into());
            }
            controls.push(Control {
                name: name.into(),
                min: -1e100,
                max: 1e100,
            });
            values.push(number);
        }
        if let Some(path) = &self.include {
            let [control] = controls.as_slice() else {
                return Err("expected one included literal".into());
            };
            let (text, change) =
                super::literals::edit(path, &self.original, &control.name, &self.from, values[0])?;
            return Ok((text, json!([change])));
        }
        let source = Source::new(&self.original, controls)?;
        if values == source.initial {
            return Err("edit would not change a value".into());
        }
        let changes = source.controls.iter().enumerate().map(|(i,c)|
            json!({"name":c.name,"before":source.initial[i],"after":values[i],"unit":source.units[i]}))
            .collect::<Vec<_>>();
        Ok((source.edit(&values), Value::Array(changes)))
    }

    fn verify(
        &self,
        current: &str,
        candidate: &str,
        undo: bool,
        deps: &BTreeSet<PathBuf>,
    ) -> Result<()> {
        if current != if undo { candidate } else { &self.original } {
            return Err("stale revision: source differs from the expected receipt side".into());
        }
        if self.digest(&self.original, deps)? != self.from
            || self.digest(candidate, deps)? != self.to
        {
            return Err("stale revision: dependencies or receipt changed".into());
        }
        Ok(())
    }
}

// Staging stays on the destination filesystem. A private, exclusive directory
// also isolates transient review evidence from the user's saved reports.
struct Stage(PathBuf);

impl Stage {
    fn new(parent: &Path) -> Result<Self> {
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        for i in 0..128 {
            let p = parent.join(format!(".mw-history-{}-{i}", std::process::id()));
            match builder.create(&p) {
                Ok(()) => return Ok(Self(p)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.to_string()),
            }
        }
        Err("unable to stage history".into())
    }
    fn write(&self, data: &[u8], permissions: Option<fs::Permissions>) -> Result<PathBuf> {
        let path = self.0.join("pending");
        let mut opts = fs::OpenOptions::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts
            .create_new(true)
            .write(true)
            .open(&path)
            .map_err(|e| e.to_string())?;
        file.write_all(data).map_err(|e| e.to_string())?;
        if let Some(p) = permissions {
            file.set_permissions(p).map_err(|e| e.to_string())?;
        }
        file.sync_all().map_err(|e| e.to_string())?;
        Ok(path)
    }
}
impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn checks(file: &Path, asset: &Asset, scene: &Scene, output: &Path) -> Result<Value> {
    let fits = crate::warnings::audit(asset, scene, 0, true);
    let sibling = file.with_extension("review.json");
    let plan = sibling.exists().then_some(sibling.as_path());
    let review = if plan.is_some() || file.with_extension("match.json").exists() {
        let result = crate::review::run_for_source(asset, scene, 0, plan, output, Some(file))?;
        json!({"ok":result["ok"],"failures":result["failures"],"unchecked":result["unchecked"],"coverage":result["coverage"]})
    } else {
        Value::Null
    };
    Ok(
        json!({"ok":fits["ok"]==true && (review.is_null() || review["ok"]==true),
        "fits":fits["fit_count"],"failed_fits":fits["failed_fits"],"review":review,
        "shape":format!("{:016x}",crate::render::feedback::Revision::capture(asset,scene).digest())}),
    )
}

const USAGE: &str = "history FILE revision | prepare RECEIPT.json name=value... [--expect REVISION] [--protect ID] | apply|undo|redo RECEIPT.json";

pub fn run(file: &Path, args: &[String]) -> Result<Value> {
    if args == ["revision"] {
        return Ok(json!({"ok":true,"revision":revision(file)?}));
    }
    let [action, path, rest @ ..] = args else {
        return Err(USAGE.into());
    };
    let prepare = action == "prepare";
    let undo = action == "undo";
    if !(prepare || (matches!(action.as_str(), "apply" | "undo" | "redo") && rest.is_empty())) {
        return Err(USAGE.into());
    }
    let file = canonical(file)?;
    let path = Path::new(path);
    let lock = fs::File::open(&file).map_err(|e| e.to_string())?;
    lock.try_lock()
        .map_err(|e| format!("cannot lock source: {e}"))?;
    let root = fs::read_to_string(&file).map_err(|e| e.to_string())?;
    let receipt: Receipt = if prepare {
        Receipt::prepare(&file, &root, rest)?
    } else {
        serde_json::from_slice(&read(path)?).map_err(|e| format!("invalid receipt: {e}"))?
    };
    if receipt.version != 1 + u32::from(receipt.include.is_some()) || receipt.file != file {
        return Err("receipt version or source path does not match".into());
    }
    let target = receipt.include.as_deref().unwrap_or(&file);
    let include_lock = if receipt.include.is_some() {
        let name = receipt
            .edits
            .first()
            .and_then(|e| e.rsplit_once('='))
            .ok_or("invalid include receipt")?
            .0;
        if super::literals::target(&file, &root, name, &receipt.from)? != target {
            return Err("source is no longer the same include".into());
        }
        let module = fs::File::open(target).map_err(|e| e.to_string())?;
        module
            .try_lock()
            .map_err(|e| format!("cannot lock include: {e}"))?;
        Some(module)
    } else {
        None
    };
    let permissions = include_lock
        .as_ref()
        .unwrap_or(&lock)
        .metadata()
        .map_err(|e| e.to_string())?
        .permissions();
    if !prepare && permissions.readonly() {
        return Err("source is read-only".into());
    }
    let current = fs::read_to_string(target).map_err(|e| e.to_string())?;
    let (candidate, edits) = receipt.candidate()?;
    let deps = inputs(&file)?;
    receipt.verify(&current, &candidate, undo, &deps)?;
    let stage = Stage::new(target.parent().unwrap())?;
    let parse = |text: &str| {
        if receipt.include.is_some() {
            crate::language::provenance::preview_include(&root, &file, target, text.into())
                .map(|r| r.0)
        } else {
            crate::language::parse(text, Some(&file))
        }
    };
    let original = parse(&receipt.original)?;
    let proposed = parse(&candidate)?;
    let before = crate::compile(&original, 0)?;
    let after = crate::compile(&proposed, 0)?;
    guard(&before, &after, &receipt.protected)?;
    let baseline = checks(&file, &original, &before, &stage.0.join("baseline"))?;
    let checked = checks(&file, &proposed, &after, &stage.0.join("candidate"))?;
    if checked["ok"] != true {
        return Err(format!(
            "proposal blocked by {} failed fits or sibling review ({} failures, {} unchecked)",
            checked["failed_fits"],
            checked["review"]["failures"].as_u64().unwrap_or(0),
            checked["review"]["unchecked"].as_u64().unwrap_or(0)
        ));
    }
    let next = if undo { &receipt.original } else { &candidate };
    let pending = if prepare {
        None
    } else {
        Some(stage.write(next.as_bytes(), Some(permissions))?)
    };
    // A concurrent editor need not honour advisory locks. Recheck all inputs
    // after expensive compilation and review, immediately before publication.
    receipt.verify(&current, &candidate, undo, &deps)?;
    if canonical(&file)? != file
        || canonical(target)? != target
        || read(target)? != current.as_bytes()
    {
        return Err("source changed during review".into());
    }
    if let Some(pending) = pending {
        fs::rename(pending, target).map_err(|e| e.to_string())?;
    } else {
        let dir = path
            .parent()
            .filter(|d| !d.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let dest = dir
            .canonicalize()
            .map_err(|e| e.to_string())?
            .join(path.file_name().ok_or("missing receipt filename")?);
        if deps.contains(&dest) {
            return Err("receipt would overwrite a dependency".into());
        }
        let saving = Stage::new(dir)?;
        let pending = saving.write(
            &serde_json::to_vec_pretty(&receipt).map_err(|e| e.to_string())?,
            None,
        )?;
        // Atomic create-if-absent. Never replace an unrelated file or receipt.
        fs::hard_link(pending, path).map_err(|e| format!("cannot publish receipt: {e}"))?;
    }
    Ok(
        json!({"ok":true,"action":action,"receipt":path,"source":target,"edits":edits,"protected":receipt.protected,
        "changed":delta(&before,&after),"before":baseline,"after":checked,
        "revision":if prepare || undo {&receipt.from} else {&receipt.to},
        "from":receipt.from,"to":receipt.to}),
    )
}
