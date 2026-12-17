//! Pick-only provenance. Follow actual expanded instance IDs to their
//! declarations, then follow lexical dependencies back to editable controls.
//! No trace data is retained during ordinary builds or live compilation.
use super::{Asset, Line, Module, Part, Path, Result, identifier};
use crate::Scene;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub fn parse_for_pick(input: &str, path: Option<&Path>) -> Result<(Asset, Trace)> {
    traced(input, path, None, None)
}

/// Retain pure numerical results and their original function samples between agent reloads.
pub fn parse_for_pick_cached(
    input: &str,
    path: Option<&Path>,
    cache: &mut super::EvaluationCache,
) -> Result<(Asset, Trace)> {
    traced(input, path, Some(cache), None)
}

/// Substitute exactly one included module in memory while keeping the original
/// path for nested includes, source labels and mask resolution.
pub(crate) fn preview_include(
    input: &str,
    path: &Path,
    file: &Path,
    replacement: String,
) -> Result<(Asset, Trace)> {
    traced(
        input,
        Some(path),
        None,
        Some((file.to_owned(), replacement)),
    )
}

/// The ordinary lexer skips comments and quoted contents, preserves CRLF byte
/// offsets and rejects malformed tokens before exposing editable ranges.
pub(crate) fn tokens(text: &str, visit: impl FnMut(usize, usize, &str)) -> Result<()> {
    super::lex_with_tokens(text, visit).map(|_| ())
}

fn traced(
    input: &str,
    path: Option<&Path>,
    cache: Option<&mut super::EvaluationCache>,
    include_preview: Option<(std::path::PathBuf, String)>,
) -> Result<(Asset, Trace)> {
    if input.trim_start().starts_with('{') {
        return Ok((super::parse(input, path)?, Trace::default()));
    }
    let mut m = Module {
        trace: Some(Trace::default()),
        include_preview,
        ..Module::default()
    };
    m.functions.surface = Some(Default::default());
    if let Some(c) = cache.as_deref() {
        m.functions.live = Some(super::eval_cache::Pass {
            previous: c.snapshot(),
            ..Default::default()
        });
    }
    let name = m.read(input, path, 0).map_err(|e| format!("E010 {e}"))?;
    if m.include_preview.is_some() {
        return Err("target is no longer included".into());
    }
    if let (Some(c), Some(pass)) = (cache, m.functions.live.take()) {
        *c = pass.next.into_inner();
    }
    let trace = m.trace.take().unwrap();
    Ok((m.into_asset(name)?, trace))
}

#[derive(Default)]
pub struct Trace {
    pub(super) surfaces: BTreeMap<String, Samples>,
    fields: BTreeMap<String, crate::field::Program>,
    field_locals: BTreeMap<String, Value>,
    stack: Vec<usize>,
    scopes: Vec<Value>,
    bindings: BTreeMap<String, Vec<Value>>,
    statements: Vec<Statement>,
    locations: BTreeMap<String, usize>,
    names: BTreeMap<String, usize>,
    materials: BTreeMap<String, usize>,
    owners: BTreeMap<String, Vec<usize>>,
    locals: BTreeMap<usize, BTreeMap<String, usize>>,
}
struct Statement {
    source: String,
    span: [usize; 2],
    name: String,
    deps: Vec<String>,
    operations: Vec<String>,
    features: BTreeMap<String, Vec<String>>,
    table: bool,
    stations: Vec<Vec<String>>,
    literal: Option<String>,
    function: bool,
    ignore: bool,
    parameters: Vec<String>,
}
// Literal XYZ-radius tables can retain a short dependency list per station.
// Skip generated paths and large sampled buffers, which have no row mapping.
fn station_dependencies(body: &[String]) -> Vec<Vec<String>> {
    if body.len() > 8192 || !matches!(body,[a,b,..] if a=="[" && b=="[") {
        return Vec::new();
    }
    let mut rows = vec![];
    let mut row = vec![];
    let mut depth = 0usize;
    for token in body {
        match token.as_str() {
            "[" => depth += 1,
            "]" => {
                if depth == 2 {
                    if rows.len() == 256 {
                        return Vec::new();
                    }
                    rows.push(std::mem::take(&mut row));
                }
                depth = depth.saturating_sub(1);
            }
            _ if depth >= 2 && identifier(token) => row.push(token.clone()),
            _ => (),
        }
    }
    rows
}
impl Statement {
    fn new(line: &Line, source: String) -> Self {
        let t = &line.tokens;
        let function =
            matches!(t[0].as_str(), "fn" | "component") && t.get(1).is_some_and(|s| s != "=");
        let mut start = 2;
        let mut parameters = Vec::new();
        if function {
            let end = t.iter().position(|v| v == ")").unwrap_or(t.len());
            parameters = t[3.min(end)..end]
                .iter()
                .filter(|v| identifier(v))
                .cloned()
                .collect();
            start = end + 2;
        } else if t[0] == "for" {
            start = t.iter().position(|v| v == "in").unwrap_or(t.len()) + 1;
            parameters = t[1..start - 1]
                .iter()
                .filter(|v| identifier(v))
                .cloned()
                .collect();
        }
        let name = t.get(usize::from(function)).cloned().unwrap_or_default();
        let body = t.get(start..).unwrap_or_default();
        let ignore = name == "include" || body.first().is_some_and(|s| s == "material");
        let mut set = BTreeSet::new();
        let mut deps = Vec::new();
        let mut features = BTreeMap::<String, Vec<String>>::new();
        let mut feature = None;
        for (i, key) in body.iter().enumerate() {
            if key == "." {
                feature = None;
                if let Some([method, open, id]) = body.get(i + 1..i + 4)
                    && matches!(
                        method.as_str(),
                        "pane" | "region" | "extract_region" | "return_edge" | "louvers"
                    )
                    && open == "("
                    && id.starts_with('"')
                {
                    feature = Some(id.trim_matches('"'));
                }
            }
            if identifier(key)
                && !parameters.contains(key)
                && !(i > 0 && body[i - 1] == ".")
                && !body.get(i + 1).is_some_and(|s| s == "=")
            {
                if let Some(name) = feature {
                    features
                        .entry(name.to_string())
                        .or_default()
                        .push(key.clone());
                } else if set.insert(key) {
                    deps.push(key.clone());
                }
            }
        }
        let literal = match body {
            [s] | [_, s]
                if (body.len() == 1 || body[0] == "-")
                    && s.starts_with(|c: char| c.is_ascii_digit() || c == '.') =>
            {
                Some(body.concat())
            }
            _ => None,
        };
        Self {
            source,
            span: [line.number, line.end_line],
            name,
            deps,
            operations: body
                .windows(2)
                .filter(|w| identifier(&w[0]) && w[1] == "(")
                .map(|w| w[0].clone())
                .take(32)
                .collect(),
            features,
            table: !function && body.first().is_some_and(|s| s == "["),
            stations: station_dependencies(body),
            literal,
            function,
            ignore,
            parameters,
        }
    }
    fn label(&self) -> Value {
        json!({"name":self.name,"source":self.source,"lines":self.span})
    }
}
impl Trace {
    pub(super) fn push_scope(&mut self, vars: &super::Vars) {
        let values = vars
            .iter()
            .take(32)
            .map(|(key, value)| {
                let item = match value {
                    Value::Array(a)
                        if a.len() > 12 || a.iter().any(|v| v.is_array() || v.is_object()) =>
                    {
                        json!({"items":a.len()})
                    }
                    Value::String(s) if s.len() > 256 => json!({"bytes":s.len()}),
                    Value::Object(m) => json!({"fields":m.len()}),
                    _ => value.clone(),
                };
                (key.clone(), item)
            })
            .collect::<serde_json::Map<_, _>>();
        self.scopes.push(Value::Object(values));
    }
    pub(super) fn pop_scope(&mut self) {
        self.scopes.pop();
    }
    // A block is one lexical dependency node. Keep only the right-hand
    // expressions and skip reads of previously assigned locals, even if a
    // global with that name also exists.
    pub(super) fn enter_function(&mut self, line: &Line, body: &[Line], file: Option<&Path>) {
        let mut span = line.clone();
        let mut locals = BTreeSet::new();
        let mut occurrences = BTreeMap::new();
        for stmt in body {
            let tokens = &stmt.tokens;
            let returning = tokens[0] == "return";
            let begin = if returning {
                1
            } else {
                tokens.iter().position(|t| t == "=").map_or(0, |i| i + 1)
            };
            for (i, t) in tokens.iter().enumerate().skip(begin) {
                if !locals.contains(t) || tokens.get(i + 1).is_some_and(|s| s == "(") {
                    span.tokens.push(t.clone());
                }
            }
            if !returning {
                locals.insert(tokens[0].clone());
                if let Some(name) = line.tokens.get(1) {
                    let key = super::fields::local_label(&mut occurrences, name, &tokens[0]);
                    let source = format!(
                        "{}:{}",
                        file.unwrap_or(Path::new("input")).display(),
                        stmt.number
                    );
                    self.field_locals.insert(
                        key,
                        json!({"source":source,"lines":[stmt.number,stmt.end_line]}),
                    );
                }
            }
            span.end_line = stmt.end_line;
        }
        self.enter(&span, file);
    }

    pub(super) fn enter(&mut self, line: &Line, file: Option<&Path>) {
        let key = format!(
            "{}:{}",
            file.unwrap_or(Path::new("input")).display(),
            line.number
        );
        let index = *self.locations.entry(key.clone()).or_insert_with(|| {
            let i = self.statements.len();
            let stmt = Statement::new(line, key);
            if !stmt.ignore
                && (stmt.function || line.tokens.get(1).is_some_and(|k| k == "="))
                && self
                    .stack
                    .iter()
                    .all(|&outer| self.statements[outer].ignore)
            {
                self.names.insert(stmt.name.clone(), i);
            }
            if line.tokens.get(2).is_some_and(|s| s == "material") {
                self.materials.insert(stmt.name.clone(), i);
            }
            self.statements.push(stmt);
            i
        });
        if let Some(&outer) = self.stack.last()
            && !self.statements[outer].ignore
            && line.tokens.get(1).is_some_and(|s| s == "=")
        {
            self.locals
                .entry(outer)
                .or_default()
                .insert(line.tokens[0].clone(), index);
        }
        self.stack.push(index);
    }
    pub(super) fn leave(&mut self, parts: &[Part]) {
        for part in parts {
            if !self.owners.contains_key(&part.id) {
                if let crate::spec::Form::Implicit(field) = &part.form
                    && part.modifiers.is_empty()
                    && part.follow.is_none()
                {
                    self.fields.insert(part.id.clone(), field.program.clone());
                }
                let chain = self
                    .stack
                    .iter()
                    .copied()
                    .filter(|&i| !self.statements[i].ignore)
                    .collect();
                let chain: Vec<_> = chain;
                if let Some(d) = &part.distribute
                    && d.count > 1
                {
                    for i in 0..d.count {
                        let name = format!("{}_{i}", part.id);
                        self.owners.insert(name.clone(), chain.clone());
                        if !self.scopes.is_empty() {
                            self.bindings.insert(name, self.scopes.clone());
                        }
                    }
                }
                self.owners.insert(part.id.clone(), chain);
                if !self.scopes.is_empty() {
                    self.bindings.insert(part.id.clone(), self.scopes.clone());
                }
            }
        }
        self.stack.pop();
    }

    /// Keep a short breadth-first list. The original source field can carry
    /// custom generator provenance and is never interpreted as a file path.
    pub fn annotate(&self, scene: &Scene, pick: &mut Value) {
        let Some(id) = pick["id"].as_str() else {
            return;
        };
        let Some(p) = scene.parts.get(id) else { return };
        let Some((owner, chain)) = [
            Some(id),
            pick["design"]["host"].as_str(),
            p.parent.as_deref(),
        ]
        .into_iter()
        .flatten()
        .find_map(|s| self.owners.get_key_value(s.split('[').next().unwrap())) else {
            return;
        };
        if let Some(&index) = self.materials.get(&p.material) {
            let mut material = self.statements[index].label();
            material["operations"] = json!(self.statements[index].operations);
            material["parameters"] = Value::Array(
                self.statements[index]
                    .deps
                    .iter()
                    .filter_map(|name| self.names.get(name))
                    .map(|&i| {
                        let stmt = &self.statements[i];
                        let mut entry = stmt.label();
                        entry["literal"] = json!(stmt.literal);
                        entry
                    })
                    .take(24)
                    .collect(),
            );
            pick["design"]["material_source"] = material;
        }
        if let Some(surface) = self.surfaces.get(owner)
            && let Some(info) = surface.locate(p, pick)
        {
            pick["design"]["parametric"] = info;
        }
        if let Some(program) = self.fields.get(owner)
            && pick["design"]["field"].is_null()
            && let Ok(position) = serde_json::from_value::<glam::Vec3>(pick["position"].clone())
        {
            pick["design"]["field"] = program.trace(p.frame.q.conjugate() * (position - p.frame.p));
        }
        let region = pick["design"]["region"]
            .as_str()
            .or_else(|| pick["design"]["return_edge"].as_str());
        let mut scope = BTreeSet::new();
        let mut queue = VecDeque::new();
        let mut visited = BTreeSet::new();
        let mut controls = vec![];
        let mut functions = vec![];
        let mut tables = vec![];
        let mut locals = BTreeMap::new();
        for &i in chain {
            let stmt = &self.statements[i];
            visited.insert(i);
            if let Some(name) = region.and_then(|k| stmt.features.get(k)) {
                queue.extend(name.iter().cloned());
            } else if region.is_none() {
                queue.extend(stmt.features.values().flatten().cloned());
            }
            if let Some(names) = self.locals.get(&i) {
                locals.extend(names.iter().map(|(k, &v)| (k.clone(), v)));
            }
            queue.extend(
                stmt.deps
                    .iter()
                    .filter(|key| !scope.contains(*key))
                    .cloned(),
            );
            scope.extend(stmt.parameters.iter().cloned());
            if let Some(&j) = stmt.deps.first().and_then(|n| self.names.get(n))
                && self.statements[j].function
            {
                scope.extend(self.statements[j].parameters.iter().cloned());
            }
        }
        let mut queue = queue
            .into_iter()
            .map(|name| (name, None::<usize>))
            .collect::<VecDeque<_>>();
        let mut parents = BTreeMap::new();
        while let Some((key, parent)) = queue.pop_front() {
            let Some(&i) = locals.get(&key).or_else(|| self.names.get(&key)) else {
                continue;
            };
            if !visited.insert(i) {
                continue;
            }
            let stmt = &self.statements[i];
            parents.insert(i, parent);
            if let Some(literal) = &stmt.literal {
                let mut control = stmt.label();
                control["expression"] = json!(literal);
                let mut via = vec![];
                let mut cursor = parent;
                while let Some(index) = cursor {
                    if via.len() == 12 {
                        control["via_truncated"] = json!(true);
                        break;
                    }
                    via.push(self.statements[index].label());
                    cursor = parents[&index];
                }
                via.reverse();
                control["via"] = json!(via);
                controls.push(control);
            } else if stmt.function {
                functions.push(stmt.label());
            } else if stmt.table {
                tables.push(stmt.label());
            }
            let local = locals.get(&key) == Some(&i);
            queue.extend(
                stmt.deps
                    .iter()
                    .filter(|v| !local || !scope.contains(*v))
                    .map(|name| (name.clone(), Some(i))),
            );
        }
        if chain.is_empty() {
            return;
        }
        // Prefer controls active at this point, while retaining other lexical
        // dependencies for edits large enough to move a blend boundary.
        if let Some(field) = pick["design"].get_mut("field") {
            let mut station_controls = BTreeSet::new();
            if let Some(items) = field["contributors"].as_array_mut() {
                for item in items {
                    if let Some(loc) = item["name"]
                        .as_str()
                        .and_then(|name| self.field_locals.get(name))
                    {
                        item["source"] = loc["source"].clone();
                        item["lines"] = loc["lines"].clone();
                    }
                    if let Some(idx) = item["name"].as_str().and_then(|key| self.names.get(key))
                        && let Some(stations) = item["stations"].as_array()
                    {
                        let refs = stations
                            .iter()
                            .filter_map(|s| s.as_u64())
                            .filter_map(|s| self.statements[*idx].stations.get(s as usize))
                            .flatten()
                            .collect::<BTreeSet<_>>();
                        if !refs.is_empty() {
                            item["station_inputs"] = json!(refs);
                            station_controls.extend(refs.into_iter().map(String::as_str));
                        }
                    }
                }
            }
            if let Some(active) = field["controls"].as_array() {
                let rank = |control: &Value| {
                    active
                        .iter()
                        .position(|v| {
                            v["name"] == control["name"]
                                || control["via"]
                                    .as_array()
                                    .is_some_and(|path| path.iter().any(|k| k["name"] == v["name"]))
                        })
                        .unwrap_or_else(|| {
                            if control["name"]
                                .as_str()
                                .is_some_and(|n| station_controls.contains(n))
                                || control["via"].as_array().is_some_and(|path| {
                                    path.iter().any(|k| {
                                        k["name"]
                                            .as_str()
                                            .is_some_and(|n| station_controls.contains(n))
                                    })
                                })
                            {
                                active.len()
                            } else {
                                usize::MAX
                            }
                        })
                };
                controls.sort_by_key(rank);
                field["active_controls"] = json!(
                    controls
                        .iter()
                        .take(8)
                        .take_while(|c| rank(c) != usize::MAX)
                        .map(|c| &c["name"])
                        .collect::<Vec<_>>()
                );
            }
        }
        let truncated = functions.len() > 6 || controls.len() > 8 || tables.len() > 3;
        tables.truncate(3);
        functions.truncate(6);
        controls.truncate(8);
        let owners = chain
            .iter()
            .map(|&i| {
                let mut label = self.statements[i].label();
                label["operations"] = json!(self.statements[i].operations);
                label
            })
            .collect::<Vec<_>>();
        if let Some(scopes) = self.bindings.get(owner) {
            pick["design"]["bindings"] = json!(scopes);
        }
        pick["design"]["authored"] = json!({"path":owners,"functions":functions,"controls":controls,"tables":tables,"truncated":truncated});
    }
}

// Retain coordinates only for picks. Match surviving source points directly
// so row reduction and winding normalization preserve the exact function
// arguments. Cap triangles and displaced points have no unique source map.
#[derive(Clone)]
pub(super) struct Samples {
    pub function: String,
    pub u: Vec<f64>,
    pub v: Vec<f64>,
    pub points: Vec<glam::Vec3>,
}

impl Samples {
    fn locate(&self, part: &crate::Instance, pick: &Value) -> Option<Value> {
        let triangle = pick["triangle"].as_u64()? as usize;
        let xyz = part
            .mesh
            .triangles
            .get(triangle)?
            .map(|i| part.mesh.points[i]);
        if xyz[0].y == xyz[1].y && xyz[0].y == xyz[2].y {
            return None;
        }
        let width = self.u.len() - 1;
        let mut corners = [[0.; 2]; 3];
        let mut columns = [0; 3];
        for (i, p) in xyz.iter().enumerate() {
            let j = self.points.iter().position(|q| q == p)?;
            columns[i] = j % width;
            corners[i] = [self.u[j % width], self.v[j / width]];
        }
        if columns.contains(&0) && columns.iter().any(|&i| i > width / 2) {
            for (p, col) in corners.iter_mut().zip(columns) {
                if col == 0 {
                    p[0] = self.u[width];
                }
            }
        }
        let mut info = json!({"function":self.function,"vertices":corners});
        if let Ok(position) = serde_json::from_value::<glam::Vec3>(pick["position"].clone()) {
            let [a, b, c] = xyz.map(|p| part.frame.point(p).as_dvec3());
            let n = (b - a).cross(c - a);
            let d = position.as_dvec3() - a;
            let x = n.dot(d.cross(c - a)) / n.length_squared();
            let y = n.dot((b - a).cross(d)) / n.length_squared();
            if x.is_finite() && y.is_finite() {
                let [a, b, c] = corners.map(glam::DVec2::from_array);
                info["interpolated"] = json!(a + (b - a) * x + (c - a) * y);
            }
        }
        Some(info)
    }
}
