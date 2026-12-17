//! Fall back to the exact typed literals inside an included declaration.
//! IDs bind a token to the entire source revision. The ID never supplies a
//! filesystem path. Resolve it only against actual, project-local includes.
use super::history;
use crate::{Result, language::provenance};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
};

fn tag(file: &Path) -> String {
    let mut hash = DefaultHasher::new();
    file.hash(&mut hash);
    format!("{:016x}", hash.finish())
}

fn allowed(root: &Path, file: &Path) -> bool {
    root != file
        && file.starts_with(root.parent().unwrap())
        && file.extension().is_some_and(|s| s == "mesh")
        && file.canonicalize().is_ok_and(|p| p == file)
}

fn parse(name: &str, revision: &str) -> Result<(String, usize)> {
    let fields = name.split(':').collect::<Vec<_>>();
    let [label, rev, path, byte] = fields.as_slice() else {
        return Err("invalid include control".into());
    };
    if !label.starts_with('@') || *rev != revision {
        return Err("stale revision: rediscover included controls".into());
    }
    Ok((
        path.to_string(),
        byte.parse().map_err(|_| "invalid token position")?,
    ))
}

pub(super) fn target(root: &Path, text: &str, name: &str, revision: &str) -> Result<PathBuf> {
    let (path, _) = parse(name, revision)?;
    let mut deps = vec![];
    crate::language::parse_with_deps(text, Some(root), &mut deps)?;
    deps.into_iter()
        .find(|f| allowed(root, f) && tag(f) == path)
        .ok_or_else(|| "control must target a regular included .mesh inside the project".into())
}

fn number(t: &str) -> Option<(f64, &str)> {
    let literal = t.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let unit = &t[literal.len()..];
    if !matches!(unit, "um" | "mm" | "deg" | "m" | "cm" | "") {
        return None;
    }
    literal
        .parse()
        .ok()
        .filter(|v: &f64| v.is_finite())
        .map(|x| (x, unit))
}

// Keep the sign with the value for unary minus, but never consume a binary
// operator. A leading '-' in a new value remains a valid unary operation.
fn scan(text: &str, mut visit: impl FnMut(usize, usize, &str, f64, &str)) -> Result<()> {
    let mut previous = String::new();
    let mut minus = None;
    provenance::tokens(text, |line, byte, t| {
        if let Some((x, unit)) = number(t) {
            let start = minus.filter(|&b| b + 1 == byte).unwrap_or(byte);
            visit(
                line,
                start,
                &text[start..byte + t.len()],
                if start == byte { x } else { -x },
                unit,
            );
        }
        minus = (t == "-"
            && matches!(
                previous.as_str(),
                "=" | "," | "(" | "[" | "+" | "-" | "*" | "/" | "return"
            ))
        .then_some(byte);
        previous.clear();
        previous.push_str(t);
    })
}

pub(super) fn edit(
    file: &Path,
    text: &str,
    name: &str,
    revision: &str,
    value: f64,
) -> Result<(String, Value)> {
    let (path, pos) = parse(name, revision)?;
    if tag(file) != path || !value.is_finite() {
        return Err("invalid include control or value".into());
    }
    let mut change = None;
    scan(text, |line, b, t, x, unit| {
        if b == pos && value != x {
            let mut out = text.to_owned();
            out.replace_range(b..b + t.len(), &format!("{value}{unit}"));
            change = Some((
                out,
                json!({"name":name,"source":file,"line":line,"before":x,"after":value,"unit":unit}),
            ));
        }
    })?;
    change.ok_or_else(|| "include edit must change a numeric token".into())
}

fn label(name: &str, op: &str, axes: &[usize], index: usize) -> String {
    let axis = |cols: &[&str], i: usize| cols.get(i).copied().unwrap_or("value").to_string();
    let field = match (op, axes) {
        ("loft", [0, row, col]) => format!(
            "station[{row}].{}",
            axis(&["height", "width", "depth", "radius"], *col)
        ),
        ("profile_sweep" | "sweep", [0, row, col]) => {
            format!("path[{row}].{}", axis(&["x", "y", "z"], *col))
        }
        ("profile_sweep", [1, row, 1, col]) => format!(
            "section[{row}].{}",
            axis(&["width", "height", "radius"], *col)
        ),
        ("box", [col]) => axis(&["width", "height", "depth", "bevel"], *col),
        ("cylinder", [col]) => axis(&["radius", "height", "bevel", "sides"], *col),
        ("offset" | "rotate", [col]) => format!("{op}.{}", axis(&["x", "y", "z"], *col)),
        _ => format!("literal[{index}]"),
    };
    format!("{name}.{field}")
}

pub(super) fn discover(root: &Path, authored: &Value, result: &mut Value) -> Result<()> {
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let list = |k: &str| authored[k].as_array().into_iter().flatten();
    let mut seen = BTreeSet::new();
    let mut rows = vec![];
    let mut revision = None;
    for stmt in list("controls")
        .chain(list("path").rev())
        .chain(list("tables"))
        .chain(list("functions"))
    {
        let Some((source, _)) = stmt["source"].as_str().and_then(|s| s.rsplit_once(':')) else {
            continue;
        };
        let file = Path::new(source);
        if file.is_symlink() {
            continue;
        }
        let file = file.canonicalize().map_err(|e| e.to_string())?;
        if !allowed(&root, &file) {
            continue;
        }
        let first = stmt["lines"][0].as_u64().unwrap() as usize;
        let last = stmt["lines"][1].as_u64().unwrap() as usize;
        if last - first > 128 || !seen.insert((file.clone(), first)) {
            continue;
        }
        let name = stmt["name"].as_str().unwrap_or("part");
        if name == "for" {
            continue;
        }
        let text = fs::read_to_string(&file).map_err(|e| e.to_string())?;
        if revision.is_none() {
            revision = Some(history::revision(&root)?);
        }
        let rev = revision.as_ref().unwrap();
        let file_tag = tag(&file);
        let mut positions = vec![];
        let mut op = String::new();
        let mut prev = String::new();
        let mut keyword = None;
        let mut count = 0;
        let mut positions_map = vec![];
        // Coordinates in a station or profile table are identified by their
        // actual array positions, including any intervening zeroes or names.
        provenance::tokens(&text, |n, _, tok| {
            if !(first..=last).contains(&n) {
                return;
            }
            match tok {
                "(" | "[" => {
                    if positions.is_empty() {
                        op = prev.clone();
                    }
                    positions.push(0usize);
                }
                ")" | "]" => {
                    positions.pop();
                    keyword = None;
                }
                "," => {
                    if let Some(i) = positions.last_mut() {
                        *i += 1;
                    }
                    keyword = None;
                }
                "=" if positions.len() == 1 => keyword = Some(prev.clone()),
                _ if number(tok).is_some() => {
                    let path = if stmt["expression"].is_string() {
                        name.to_owned()
                    } else if let Some(k) = &keyword {
                        format!("{name}.{op}.{k}")
                    } else {
                        label(name, &op, &positions, count)
                    };
                    count += 1;
                    // Store only the prefix that can be returned.
                    if positions.len() < 65 && count <= 256 {
                        positions_map.push(path);
                    }
                }
                _ => {}
            }
            prev.clear();
            prev.push_str(tok);
        })?;
        let mut labels = positions_map.into_iter();
        scan(&text, |line, byte, t, value, unit| {
            if !(first..=last).contains(&line) {
                return;
            }
            let Some(label) = labels.next() else { return };
            if unit.is_empty() && !stmt["expression"].is_string() {
                return;
            }
            if rows.len() >= 32 {
                result["truncated"] = json!(true);
                return;
            }
            let step: f64 = match unit {
                "um" | "deg" | "mm" => 1.,
                "cm" => 0.1,
                "m" => 0.001,
                _ => (value.abs() * 0.01).max(0.001),
            };
            let step = if value == 0. {
                step
            } else {
                step.min(value.abs() / 10.)
            };
            let span = (step * 20.).max(value.abs() * 2.);
            rows.push(json!({"name":format!("@{label}:{rev}:{file_tag}:{byte}"),
             "label":label,"source":format!("{}:{line}",file.display()),"byte":byte,
             "literal":t,"value":value,"unit":unit,"step":step,"min":value-span,"max":value+span,
             "via":stmt["via"],"included":true}));
        })?;
        if count > 256 {
            result["truncated"] = json!(true);
        }
    }
    if !rows.is_empty() {
        result["controls"] = Value::Array(rows);
        result["source_revision"] = json!(revision);
        result["note"] = json!(
            "Included source. A shared declaration changes every use. Check affected parts before applying."
        );
    }
    Ok(())
}
