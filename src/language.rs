//! Bounded declarative expression language. No host eval or implicit code execution.
//! Statements lower into the same strict types as the JSON front end.
use crate::{
    Result,
    spec::{Asset, Check, Material, Part},
};
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

mod appearance;
mod composition;
mod construction;
mod curves;
mod dimensions;
mod eval_cache;
mod fields;
mod finishes;
mod graphics;
mod legends;
pub mod signatures;
pub use eval_cache::EvaluationCache;
mod functions;
mod grids;
mod math;
pub(crate) mod provenance;

type Args = Map<String, Value>;
type Vars = BTreeMap<String, Value>;
struct Template {
    value: bool,
    params: Vec<String>,
    defaults: Args,
    body: Vec<String>,
    locals: Vec<functions::Local>,
}
#[derive(Default)]
struct Module {
    units: Option<dimensions::Checker>,
    partition: Option<crate::team::Partition>,
    trace: Option<provenance::Trace>,
    functions: curves::Budget,
    graphic_map: BTreeMap<u64, String>,
    vars: Vars,
    value_locations: BTreeMap<String, String>,
    components: BTreeMap<String, Template>,
    assemblies: BTreeMap<String, std::rc::Rc<composition::Assembly>>,
    expanded: usize,
    materials: BTreeMap<String, Material>,
    shots: BTreeMap<String, crate::appearance::Shot>,
    studios: BTreeMap<String, Args>,
    parts: Vec<Part>,
    checks: Vec<Check>,
    topology: Vec<crate::spec::Topology>,
    sectors: Vec<crate::world::Sector>,
    review: Args,
    names: BTreeSet<String>,
    dependencies: Vec<std::path::PathBuf>,
    imports: BTreeSet<std::path::PathBuf>,
    include_preview: Option<(std::path::PathBuf, String)>,
    segments: Option<usize>,
    budget: Option<usize>,
    silhouette: Option<crate::assembly::Silhouette>,
    visibility_lod: Option<usize>,
    lightmap: Option<usize>,
}

#[derive(Clone)]
struct Line {
    indent: usize,
    number: usize,
    end_line: usize,
    louver_lines: Vec<usize>,
    tokens: Vec<String>,
}

fn lex(text: &str) -> Result<Vec<Line>> {
    lex_with_tokens(text, |_, _, _| {})
}

fn lex_with_tokens(text: &str, mut visit: impl FnMut(usize, usize, &str)) -> Result<Vec<Line>> {
    let mut lines: Vec<Line> = vec![];
    let mut stack = vec![];
    for (i, s) in text.lines().enumerate() {
        let n = i + 1;
        let s = s.trim_end();
        let indent = s.len() - s.trim_start().len();
        let mut rest = s.trim_start();
        if rest.is_empty() || rest.starts_with('#') {
            continue;
        }
        if s[..indent].contains('\t') {
            return Err(format!("line {n}: indent with spaces"));
        }
        if stack.is_empty() && !rest.starts_with('.') {
            lines.push(Line {
                indent,
                number: n,
                end_line: n,
                louver_lines: vec![],
                tokens: vec![],
            });
        }
        let line = lines
            .last_mut()
            .ok_or_else(|| format!("line {n}: unexpected continuation"))?;
        line.end_line = n;
        while !rest.is_empty() && !rest.starts_with('#') {
            let b = rest.as_bytes();
            let mut end = 1;
            match b[0] {
                b'"' => {
                    while end < b.len() && b[end] != b'"' {
                        if b[end] == b'\\' {
                            end += 1
                        }
                        end += 1;
                    }
                    if end >= b.len() {
                        return Err(format!("line {n}: unterminated string"));
                    }
                    end += 1
                }
                b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                    while end < b.len() && (b[end].is_ascii_alphanumeric() || b[end] == b'_') {
                        end += 1
                    }
                }
                c if c.is_ascii_digit()
                    || (c == b'.' && b.get(1).is_some_and(u8::is_ascii_digit)) =>
                {
                    while end < b.len() && (b[end].is_ascii_digit() || b[end] == b'.') {
                        end += 1
                    }
                    while end < b.len() && b[end].is_ascii_alphabetic() {
                        end += 1
                    }
                }
                b'(' => stack.push(b')'),
                b'[' => stack.push(b']'),
                b')' | b']' => {
                    if stack.pop() != Some(b[0]) {
                        return Err(format!("line {n}: mismatched bracket"));
                    }
                }
                b'=' | b':' | b',' | b'.' | b'+' | b'-' | b'*' | b'/' => (),
                _ => return Err(format!("line {n}: unexpected input near {rest}")),
            }
            if stack.len() > 64 {
                return Err(format!("line {n}: nesting limit exceeded"));
            }
            if &rest[..end] == "louvers" && line.tokens.last().is_some_and(|s| s == ".") {
                line.louver_lines.push(n);
            }
            visit(
                n,
                rest.as_ptr() as usize - text.as_ptr() as usize,
                &rest[..end],
            );
            line.tokens.push(rest[..end].to_owned());
            rest = rest[end..].trim_start();
        }
    }
    if !stack.is_empty() {
        return Err("unclosed ( or [".into());
    }
    Ok(lines)
}

// The inner loop of grid evaluation can call a short function millions of
// times. Keep small call frames on the stack, preserving named argument order.
#[derive(Clone, Copy)]
enum Bindings<'a> {
    Named(&'a Args),
    Locals(&'a Args, &'a Bindings<'a>),
    Positional(&'a [String], &'a [Value]),
}
impl<'a> Bindings<'a> {
    fn get(self, key: &str) -> Option<&'a Value> {
        match self {
            Self::Named(m) => m.get(key),
            Self::Locals(locals, params) => locals.get(key).or_else(|| params.get(key)),
            Self::Positional(names, values) => {
                names.iter().position(|k| k == key).map(|i| &values[i])
            }
        }
    }
    fn owned(self) -> Args {
        match self {
            Self::Named(m) => m.clone(),
            Self::Locals(locals, params) => {
                let mut m = params.owned();
                m.extend(locals.clone());
                m
            }
            Self::Positional(names, values) => {
                names.iter().cloned().zip(values.iter().cloned()).collect()
            }
        }
    }
}

struct Parser<'a> {
    functions: &'a curves::Budget,
    bindings: Option<Bindings<'a>>,
    calls: usize,
    tokens: &'a [String],
    vars: &'a Vars,
    components: &'a BTreeMap<String, Template>,
}
fn number(x: f64) -> Result<Value> {
    if !x.is_finite() {
        return Err("non-finite expression or division by zero".into());
    }
    Ok(if x.fract() == 0. && x.abs() < 9e15 {
        Value::from(x as i64)
    } else {
        Value::from(x)
    })
}
fn scalar(v: &Value) -> Result<f64> {
    v.as_f64()
        .ok_or_else(|| format!("expected number, got {v}"))
}
fn identifier(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
}
impl<'a> Parser<'a> {
    fn expression_fn(&self, s: &str) -> bool {
        if let Some(t) = self.components.get(s) {
            t.value
        } else {
            grids::known(s)
                || construction::known(s)
                || curves::known(s)
                || matches!(
                    s,
                    "range"
                        | "enumerate"
                        | "len"
                        | "fair_network"
                        | "legend_grid"
                        | "legend_uv"
                        | "record"
                )
        }
    }
    fn starts_part(&self) -> bool {
        identifier(self.peek())
            && self.tokens.get(1).is_some_and(|s| s == "(")
            && !self.expression_fn(self.peek())
    }
    fn peek(&self) -> &str {
        self.tokens.first().map_or("", String::as_str)
    }
    fn next(&mut self) -> Result<&'a str> {
        let (t, rest) = self
            .tokens
            .split_first()
            .ok_or("unexpected end of statement")?;
        self.tokens = rest;
        Ok(t)
    }
    fn eat(&mut self, t: &str) -> bool {
        if self.peek() != t {
            return false;
        }
        self.tokens = &self.tokens[1..];
        true
    }
    fn expect(&mut self, t: &str) -> Result<()> {
        if self.eat(t) {
            Ok(())
        } else {
            Err(format!("expected '{t}', found '{}'", self.peek()))
        }
    }
    fn end(&self) -> Result<()> {
        if self.tokens.is_empty() {
            Ok(())
        } else {
            Err(format!("unexpected '{}'", self.peek()))
        }
    }
    fn name(&mut self) -> Result<&'a str> {
        let s = self.next()?;
        if identifier(s) {
            Ok(s)
        } else {
            Err(format!("expected identifier, got '{s}'"))
        }
    }
    fn eval_call(&mut self, s: &str, depth: usize) -> Result<Value> {
        Ok(if let Some(function) = self.components.get(s) {
            curves::call(self, s, function, depth)?
        } else if s == "parametric" {
            math::parametric(self)?
        } else if matches!(s, "legend_grid" | "legend_uv") {
            legends::parse(self, s, depth)?
        } else if s == "fair_network" {
            let args = self.args_at_depth(
                &[
                    "grids",
                    "links",
                    "passes",
                    "strength",
                    "pins",
                    "weights",
                    "mirror",
                    "bending",
                    "tolerance",
                    "tangency",
                    "align",
                ],
                depth,
            )?;
            let net: crate::patch::fair::Fair =
                decode(Value::Object(args)).map_err(|e| format!("fair_network: {e}"))?;
            serde_json::to_value(net.solve()?).map_err(|e| e.to_string())?
        } else if construction::known(s) {
            construction::parse(self, s, depth)?
        } else if grids::known(s) {
            grids::parse(self, s, depth)?
        } else if curves::known(s) {
            curves::parse(self, s, depth)?
        } else {
            self.sequence(s, depth)?
        })
    }
    fn expr(&mut self, min: u8, depth: usize) -> Result<Value> {
        if depth > 64 {
            return Err("expression nesting limit exceeded".into());
        }
        let t = self.next()?;
        let mut lhs = match t {
            "record" if self.peek() == "(" && !self.components.contains_key("record") => {
                self.expect("(")?;
                let mut fields = Args::new();
                while !self.eat(")") {
                    let name = self.name()?;
                    self.expect("=")?;
                    if fields
                        .insert(name.into(), self.expr(0, depth + 1)?)
                        .is_some()
                    {
                        return Err(format!("duplicate record key '{name}'"));
                    }
                    if !self.eat(",") {
                        self.expect(")")?;
                        break;
                    }
                }
                Value::Object(fields)
            }
            "[" => {
                let mut a = vec![];
                while !self.eat("]") {
                    a.push(self.expr(0, depth + 1)?);
                    if !self.eat(",") {
                        self.expect("]")?;
                        break;
                    }
                }
                Value::Array(a)
            }
            "(" => {
                let v = self.expr(0, depth + 1)?;
                self.expect(")")?;
                v
            }
            "-" => math::binary(&number(0.)?, "-", &self.expr(3, depth + 1)?)?,
            "true" => json!(true),
            "false" => json!(false),
            s if s.starts_with('"') => serde_json::from_str(s).map_err(|e| e.to_string())?,
            s if self.peek() == "(" && self.expression_fn(s) => {
                if self.calls == 0
                    && self.bindings.is_none()
                    && self.functions.live.is_some()
                    && (self.components.contains_key(s)
                        || matches!(
                            s,
                            "grid_sample"
                                | "settle"
                                | "scatter"
                                | "scatter_box"
                                | "fair_knots"
                                | "fair_grid_knots"
                                | "fair_sample"
                                | "fair_grid"
                                | "path_sample"
                                | "sample"
                                | "fair_network"
                                | "min_value"
                                | "max_value"
                        ))
                {
                    self.cached_call(s, depth)?
                } else {
                    self.eval_call(s, depth)?
                }
            }
            s if identifier(s) => {
                // Variables can hold rows of values as well as local part names.
                let mut value = self
                    .bindings
                    .and_then(|a| a.get(s))
                    .or_else(|| self.vars.get(s));
                let mut indexed = None;
                while self.eat("[") {
                    let idx = self
                        .expr(0, depth + 1)?
                        .as_u64()
                        .ok_or("expected nonnegative integer index")?;
                    self.expect("]")?;
                    if let Some(Value::Array(rows)) = value {
                        value = Some(
                            rows.get(usize::try_from(idx).map_err(|_| "index too large")?)
                                .ok_or_else(|| {
                                    format!("{s}[{idx}] out of range (length {})", rows.len())
                                })?,
                        );
                    } else {
                        if indexed.is_some() {
                            return Err("only arrays support multiple indices".into());
                        }
                        indexed = Some(idx);
                    }
                }
                if let Some(value) = value
                    && indexed.is_none()
                    && self.peek() != "."
                {
                    value.clone()
                } else {
                    let mut r = value.and_then(Value::as_str).unwrap_or(s).to_owned();
                    if let Some(idx) = indexed {
                        r = format!("{r}[{idx}]");
                    }
                    if self.eat(".") {
                        let key = self.name()?;
                        r = format!("{r}.{key}");
                        if matches!(key, "mouth" | "floor" | "inset") {
                            self.expect("(")?;
                            let name = self.expr(0, depth + 1)?;
                            let name = name
                                .as_str()
                                .filter(|v| identifier(v))
                                .ok_or("expected a pocket name")?;
                            let arg = if key == "inset" {
                                self.expect(",")?;
                                format!(",{}", scalar(&self.expr(0, depth + 1)?)?)
                            } else {
                                String::new()
                            };
                            self.expect(")")?;
                            r = format!("{r}({name}{arg})");
                        } else if matches!(key, "ink" | "ray") {
                            let keys: &[&str] = if key == "ink" {
                                &["u0", "v0", "u1", "v1", "threshold"]
                            } else {
                                &["x", "y", "z", "dx", "dy", "dz"]
                            };
                            let a = self.args(keys)?;
                            let nums = keys
                                .iter()
                                .map(|&k| {
                                    scalar(a.get(k).unwrap_or(&Value::Null)).map(|n| n.to_string())
                                })
                                .collect::<Result<Vec<_>>>()?;
                            r = format!("{r}({})", nums.join(","));
                        } else if key == "edge" {
                            self.expect("(")?;
                            let t = scalar(&self.expr(0, depth + 1)?)?;
                            self.expect(")")?;
                            r = format!("{r}({t})");
                        } else if matches!(key, "side" | "surface") {
                            self.expect("(")?;
                            let a = scalar(&self.expr(0, depth + 1)?)?;
                            self.expect(",")?;
                            let f = scalar(&self.expr(0, depth + 1)?)?;
                            self.expect(")")?;
                            r = format!("{r}({a},{f})")
                        }
                    }
                    Value::String(r)
                }
            }
            s => {
                let end = s.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(s.len());
                let scale = match &s[end..] {
                    "" | "m" | "deg" => 1.,
                    "mm" => 0.001,
                    "um" => 0.000001,
                    "cm" => 0.01,
                    unit => return Err(format!("unknown unit '{unit}'")),
                };
                number(
                    s[..end]
                        .parse::<f64>()
                        .map_err(|_| format!("expected value, got '{s}'"))?
                        * scale,
                )?
            }
        };
        while self.eat("[") {
            let index = self
                .expr(0, depth + 1)?
                .as_u64()
                .ok_or("expected nonnegative integer index")?;
            self.expect("]")?;
            lhs = lhs
                .get(usize::try_from(index).map_err(|_| "index too large")?)
                .ok_or("expression index out of range")?
                .clone();
        }
        loop {
            let p = match self.peek() {
                "+" | "-" => 1,
                "*" | "/" => 2,
                _ => break,
            };
            if p < min {
                break;
            }
            let op = self.next()?;
            lhs = math::binary(&lhs, op, &self.expr(p + 1, depth + 1)?)?;
        }
        Ok(lhs)
    }
    fn args(&mut self, params: &[&str]) -> Result<Args> {
        self.args_with_source(params, 0, |_, _| {})
    }
    fn args_at_depth(&mut self, params: &[&str], depth: usize) -> Result<Args> {
        self.args_with_source(params, depth + 1, |_, _| {})
    }
    fn args_with_source(
        &mut self,
        params: &[&str],
        depth: usize,
        mut record: impl FnMut(&str, &[String]),
    ) -> Result<Args> {
        self.expect("(")?;
        let mut args = Args::new();
        let mut named = false;
        while !self.eat(")") {
            let name = if self.tokens.get(1).is_some_and(|s| s == "=") {
                named = true;
                let key = self.name()?;
                self.expect("=")?;
                if !params.contains(&key) {
                    return Err(format!(
                        "unknown argument '{key}'. Expected {}",
                        params.join(", ")
                    ));
                }
                key
            } else {
                if named {
                    return Err("positional argument after keyword".into());
                }
                params.get(args.len()).ok_or("too many arguments")?
            };
            let before = self.tokens;
            let v = self.expr(0, depth)?;
            record(name, &before[..before.len() - self.tokens.len()]);
            if args.insert(name.to_string(), v).is_some() {
                return Err(format!("duplicate argument '{name}'"));
            }
            if !self.eat(",") {
                self.expect(")")?;
                break;
            }
        }
        Ok(args)
    }
    fn part(&mut self, depth: usize) -> Result<Args> {
        if depth > 16 {
            return Err("recursive component or too many nested components".into());
        }
        let kind = self.name()?;
        let mut part = if let Some(component) = self.components.get(kind) {
            if component.value {
                return Err(format!("{kind} returns a value, expected a shape"));
            }
            let keys = component
                .params
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>();
            let mut args = self.args(&keys)?;
            composition::fill_defaults(&mut args, &component.defaults);
            if args.len() != keys.len() {
                return Err(format!("{kind} expects {}", keys.join(", ")));
            }
            // Keep the large global point arrays borrowed for every template call.
            let mut local = self.bindings.map(Bindings::owned).unwrap_or_default();
            local.extend(args);
            let mut sub = Parser {
                tokens: &component.body,
                functions: self.functions,
                bindings: Some(Bindings::Named(&local)),
                calls: 0,
                vars: self.vars,
                components: self.components,
            };
            sub.part(depth + 1)?
        } else if kind == "parametric" {
            let args = if self.bindings.is_none() && self.functions.live.is_some() {
                self.cached_call(kind, 0)?
            } else {
                math::parametric(self)?
            };
            let mut obj = Args::new();
            obj.insert(
                "form".into(),
                Value::Object(Map::from_iter([("profile_loft".into(), args)])),
            );
            obj
        } else {
            let keys = signatures::shape(kind)
                .ok_or_else(|| format!("unknown shape or component '{kind}'. Run mw ops shape"))?;
            let mut obj = Args::new();
            let mut guides = Args::new();
            let mut args = self.args_with_source(keys, 0, |key, tokens| {
                // Capture actual variable references, even if two curves
                // happen to have identical coordinates in this revision.
                if kind == "network_surface"
                    && matches!(key, "longitudinal" | "transverse")
                    && let [open, inner @ .., close] = tokens
                    && open == "["
                    && close == "]"
                    && inner.iter().all(|t| identifier(t) || t == ",")
                {
                    guides.insert(
                        key.into(),
                        json!(inner.iter().filter(|t| *t != ",").collect::<Vec<_>>()),
                    );
                }
            })?;
            let shape = if kind == "implicit" {
                let name = args
                    .get("program")
                    .and_then(Value::as_str)
                    .ok_or("implicit requires a scalar function name as its first argument")?;
                let program = self.field_program(name)?;
                args.insert("program".into(), json!(program));
                kind
            } else if matches!(
                kind,
                "revolve_section" | "fill_section" | "fitted_handle" | "guided_loft"
            ) {
                args = construction::sections::build(kind, args, self.functions)
                    .map_err(|e| format!("{kind}: {e}"))?;
                "indexed"
            } else if kind == "sheet" {
                args =
                    construction::sheet(args, self.functions).map_err(|e| format!("sheet: {e}"))?;
                "indexed"
            } else if kind == "network_surface" {
                obj.insert("_guide_names".into(), Value::Object(guides));
                let mut network = Args::new();
                for name in ["longitudinal", "transverse", "reconcile"] {
                    if let Some(value) = args.remove(name) {
                        network.insert(name.to_owned(), value);
                    } else if name != "reconcile" {
                        return Err(format!("network_surface needs {name}"));
                    }
                }
                args.insert("network".into(), Value::Object(network));
                if args.get("symmetry").is_some_and(|s| s == "x") {
                    args.insert("symmetry".into(), Value::Bool(true));
                }
                "patch"
            } else if kind == "surface" {
                let edges = ["front", "rear", "left", "right"]
                    .into_iter()
                    .map(|name| {
                        args.remove(name)
                            .ok_or_else(|| format!("surface needs {name}"))
                    })
                    .collect::<Result<Vec<_>>>()?;
                args.insert("edges".into(), Value::Array(edges));
                "patch"
            } else {
                kind
            };
            obj.insert("form".into(), json!({(shape):args}));
            obj
        };
        while self.eat(".") {
            let method = self.name()?;
            let (field, value) = match method {
                "material" | "attach" => {
                    self.expect("(")?;
                    let v = self.expr(0, 0)?;
                    self.expect(")")?;
                    (if method == "attach" { "on" } else { "material" }, v)
                }
                "label" | "engrave" | "decal" | "perforate" => {
                    graphics::collect(self, &mut part, method)?;
                    continue;
                }
                "pivot" => ("_pivot", self.xyz()?),
                "follow" => {
                    let mut args = self.args(&[
                        "path", "at", "up", "orient", "z", "offset", "reverse", "region",
                    ])?;
                    if args.get("path").is_some_and(Value::is_string) {
                        let edge = args.remove("path").unwrap();
                        args.insert("edge".into(), edge);
                        part.entry("modifiers")
                            .or_insert(json!([]))
                            .as_array_mut()
                            .unwrap()
                            .push(json!({"follow_edge":args}));
                        continue;
                    }
                    (method, Value::Object(args))
                }
                "slide" => (method, Value::Object(self.slide_args()?)),
                "distribute" => (
                    method,
                    Value::Object(self.args(&[
                        "count",
                        "across",
                        "axis",
                        "margin",
                        "gap",
                        "interleave",
                    ])?),
                ),
                "mount" => {
                    let mut a = self.args(&["across", "gap", "margin"])?;
                    a.insert("count".into(), json!(1));
                    ("distribute", Value::Object(a))
                }
                "between" => (
                    method,
                    Value::Object(self.args(&[
                        "from",
                        "to",
                        "gap",
                        "start_offset",
                        "end_offset",
                    ])?),
                ),
                "band" => (method, Value::Object(self.args(&["host", "gap"])?)),
                "reach" => (method, Value::Object(self.args(&["datum", "min", "max"])?)),
                "joint" => (
                    method,
                    Value::Object(self.args(&["host", "depth", "axis"])?),
                ),
                "access" => (
                    method,
                    Value::Object(self.args(&["size", "depth", "offset", "against", "exclude"])?),
                ),
                "hinge" => (method, Value::Object(self.hinge_args()?)),
                "rotate" | "offset" => (method, self.xyz()?),
                "radial" => (
                    method,
                    Value::Object(self.args(&["count", "radius", "phase"])?),
                ),
                "uv" => (
                    method,
                    Value::Object(self.args(&["mapping", "scale", "offset", "rotate"])?),
                ),
                "return_edge" => {
                    let args = self.args(&[
                        "name",
                        "edge",
                        "depth",
                        "radius",
                        "liner",
                        "length",
                        "clearance",
                        "material",
                        "span",
                        "floor_height",
                        "tyre",
                    ])?;
                    part.entry("returns")
                        .or_insert(json!([]))
                        .as_array_mut()
                        .unwrap()
                        .push(Value::Object(args));
                    continue;
                }
                "extract_region" => {
                    let mut args = self.args(&[
                        "name",
                        "outline",
                        "gap",
                        "return_edge",
                        "edge_radius",
                        "seal",
                        "cover",
                        "smooth",
                        "tolerance",
                    ])?;
                    if !args.contains_key("gap") {
                        return Err("extract_region needs a positive gap".into());
                    }
                    let depth = args
                        .remove("return_edge")
                        .ok_or("extract_region needs return_edge")?;
                    args.insert("depth".into(), depth);
                    part.entry("regions")
                        .or_insert(json!([]))
                        .as_array_mut()
                        .unwrap()
                        .push(Value::Object(args));
                    continue;
                }
                "pane" => {
                    let mut design = self.args(&[
                        "region",
                        "center",
                        "half_u",
                        "half_v",
                        "crown",
                        "transition",
                    ])?;
                    let target = design.remove("region").ok_or("pane needs a region name")?;
                    let region = part
                        .get_mut("regions")
                        .and_then(Value::as_array_mut)
                        .and_then(|list| list.iter_mut().find(|r| r["name"] == target))
                        .ok_or("pane must follow a named .region on the same host")?;
                    if region.get("pane").is_some() {
                        return Err("only one pane per region".into());
                    }
                    region["pane"] = Value::Object(design);
                    continue;
                }
                "louvers" => {
                    let mut count_expr = String::new();
                    let mut pattern = self.args_with_source(
                        &[
                            "region",
                            "count",
                            "material",
                            "thickness",
                            "drop",
                            "rise",
                            "overlap",
                            "span",
                            "corners",
                            "margin",
                            "camber",
                            "crown",
                            "sweep",
                            "step",
                            "mounts",
                            "clearance",
                        ],
                        0,
                        |key, tokens| {
                            if key == "count" && tokens.len() <= 32 {
                                count_expr = tokens.join("");
                            }
                        },
                    )?;
                    let target = pattern
                        .remove("region")
                        .ok_or("louvers need a region name")?;
                    let region = part
                        .get_mut("regions")
                        .and_then(Value::as_array_mut)
                        .and_then(|list| list.iter_mut().find(|r| r["name"] == target))
                        .ok_or("louvers must follow a named .region on the same host")?;
                    if region.get("louvers").is_some() {
                        return Err("only one louver bank per region".into());
                    }
                    region["louvers"] = Value::Object(pattern);
                    part.entry("_louver_names")
                        .or_insert(json!([]))
                        .as_array_mut()
                        .unwrap()
                        .push(json!([target, count_expr]));
                    continue;
                }
                "region" => {
                    let args = self.args(&[
                        "name",
                        "outline",
                        "depth",
                        "lip",
                        "edge_radius",
                        "gasket",
                        "clearance",
                        "thickness",
                        "flush",
                        "rim",
                        "wall",
                        "floor",
                        "seal",
                        "cover",
                        "smooth",
                        "tolerance",
                        "baked",
                    ])?;
                    part.entry("regions")
                        .or_insert(json!([]))
                        .as_array_mut()
                        .unwrap()
                        .push(Value::Object(args));
                    continue;
                }
                "split" => (
                    method,
                    Value::Object(self.args(&["gap", "name", "material", "width"])?),
                ),
                "behind" => (
                    method,
                    Value::Object(self.args(&[
                        "cover",
                        "at",
                        "clearance",
                        "bake",
                        "samples",
                        "ao_radius",
                        "aim",
                    ])?),
                ),
                "spin" | "collision" | "source" | "quality" | "shading" => {
                    self.expect("(")?;
                    let rpm = self.expr(0, 0)?;
                    self.expect(")")?;
                    (method, rpm)
                }
                "lod_material" => (method, Value::Object(self.args(&["material", "from_lod"])?)),
                "rigid" => (
                    method,
                    Value::Object(self.args(&["tolerance", "landmarks"])?),
                ),
                "seat" => (
                    method,
                    Value::Object(self.args(&[
                        "host",
                        "radius",
                        "gap",
                        "compression",
                        "angle",
                        "samples",
                        "outline",
                        "origin",
                        "normal",
                        "right",
                    ])?),
                ),
                "nest" => (
                    method,
                    Value::Object(self.args(&[
                        "host",
                        "depth",
                        "gap",
                        "at",
                        "name",
                        "clearance",
                        "bevel",
                    ])?),
                ),
                "fit_in" => (
                    method,
                    Value::Object(self.args(&["host", "pocket", "gap", "clearance"])?),
                ),
                "sampling" => {
                    let mut a = self.args(&["error_px", "px_per_m"])?;
                    let error = a.remove("error_px").ok_or("sampling needs error_px")?;
                    let scale = a.remove("px_per_m").ok_or("sampling needs px_per_m")?;
                    (method, json!([error, scale]))
                }
                "detail" => {
                    self.expect("(")?;
                    self.expect(")")?;
                    (method, json!(true))
                }
                "blend_into" | "remesh" => {
                    let mut a = if method == "remesh" {
                        self.args(&["resolution"])?
                    } else {
                        self.args(&["parts", "radius", "resolution"])?
                    };
                    if let Some(Value::String(id)) = a.get("parts") {
                        a.insert("parts".into(), json!([id]));
                    }
                    if method == "blend_into"
                        && !matches!(a.get("parts"),Some(Value::Array(ids)) if !ids.is_empty())
                    {
                        return Err("blend_into expects a part or a nonempty array of parts".into());
                    }
                    part.entry("_blend")
                        .or_insert(json!([]))
                        .as_array_mut()
                        .unwrap()
                        .push(Value::Object(a));
                    continue;
                }
                "join" | "flow" | "span" | "lock" | "screen" => {
                    let form = part.get_mut("form").unwrap();
                    let key = if method == "screen" && form.get("panel").is_some() {
                        "panel"
                    } else {
                        "patch"
                    };
                    let Some(shape) = form[key].as_object_mut() else {
                        return Err(format!(".{method} requires a patch"));
                    };
                    let mut values = self.args(match method {
                        "flow" => &["edge", "target", "width"],
                        "join" => &[
                            "edge",
                            "target",
                            "continuity",
                            "gap",
                            "span",
                            "sharp",
                            "enforce",
                            "angle",
                            "curvature",
                            "width",
                        ],
                        "lock" => &["path", "width", "metric"],
                        "screen" => &["error", "distances", "height", "fov"],
                        _ => &["start", "end"],
                    })?;
                    let method = if method == "flow" {
                        if !values.contains_key("width") {
                            return Err(".flow requires a physical transition width".into());
                        }
                        values.insert("continuity".into(), json!("G1"));
                        "join"
                    } else {
                        method
                    };
                    match method {
                        "span" => {
                            if values.len() != 2 {
                                return Err(".span requires start and end UV".into());
                            }
                            shape.insert("span".into(), json!([values["start"], values["end"]]));
                        }
                        "screen" => {
                            shape.insert("screen".into(), Value::Object(values));
                        }
                        _ => shape
                            .entry(format!("{method}s"))
                            .or_insert(json!([]))
                            .as_array_mut()
                            .unwrap()
                            .push(Value::Object(values)),
                    }
                    continue;
                }
                "polish" | "crown" | "roll_edge" | "turn_edge" | "shoulder" | "section_profile"
                | "ridge" | "groove" | "crease" | "pinch" | "inflate" | "depress" | "emboss"
                | "bulge" | "inset" | "opening" | "intake" | "fair" | "relax" => {
                    let form = part.get_mut("form").unwrap();
                    let opening = matches!(method, "opening" | "intake");
                    let key = if opening && !form["panel"].is_null() {
                        "panel"
                    } else {
                        "patch"
                    };
                    let Some(shape) = form[key].as_object_mut() else {
                        return Err(format!(
                            ".{method} requires a patch{}",
                            if opening { " or panel" } else { "" }
                        ));
                    };
                    if matches!(method, "fair" | "relax") {
                        let args = self.args(&["amount"])?;
                        shape.insert(
                            if method == "fair" {
                                "fairness"
                            } else {
                                "relax"
                            }
                            .into(),
                            args.get("amount").cloned().unwrap_or(json!(0.5)),
                        );
                        continue;
                    }
                    let fields: &[&str] = match method {
                        "polish" => &["center", "radii", "strength", "iterations", "protect"],
                        "crown" => &["height"],
                        "roll_edge" => &["edge", "toward", "radius"],
                        "turn_edge" => &["edge", "toward", "width", "setback"],
                        "shoulder" => &[
                            "path",
                            "height",
                            "width",
                            "side",
                            "round",
                            "inner_slope",
                            "outer_slope",
                            "axis",
                        ],
                        "section_profile" => &["path", "profile", "scale", "side", "axis"],
                        "ridge" => &[
                            "path",
                            "height",
                            "width",
                            "sharpness",
                            "mirror",
                            "metric",
                            "until_lod",
                        ],
                        "groove" | "crease" => &[
                            "path",
                            "depth",
                            "width",
                            "sharpness",
                            "mirror",
                            "metric",
                            "until_lod",
                        ],
                        "pinch" => &[
                            "path",
                            "amount",
                            "width",
                            "sharpness",
                            "mirror",
                            "metric",
                            "until_lod",
                        ],
                        "inflate" | "bulge" | "emboss" => {
                            &["center", "radii", "height", "falloff", "mirror"]
                        }
                        "inset" | "depress" => &["center", "radii", "depth", "falloff", "mirror"],
                        _ => &[
                            "center",
                            "size",
                            "depth",
                            "transition",
                            "radius",
                            "taper",
                            "mirror",
                            "lip_radius",
                        ],
                    };
                    let values = self.args(fields)?;
                    let (field, feature) = if opening {
                        ("openings", Value::Object(values))
                    } else {
                        ("features", json!({(method):values}))
                    };
                    shape
                        .entry(field)
                        .or_insert(json!([]))
                        .as_array_mut()
                        .unwrap()
                        .push(feature);
                    continue;
                }
                "dish" | "sculpt" | "subdivide" | "refine" | "bend" | "twist" | "flare"
                | "taper" | "conform" | "drape" | "wrap" | "follow_edge" => {
                    let fields: &[&str] = match method {
                        "subdivide" => &["levels", "crease"],
                        "refine" => &["levels"],
                        "sculpt" => &["center", "radius", "delta", "hardness", "samples"],
                        "dish" => &["depth", "axis", "skirt", "tolerance"],
                        "bend" => &["angle", "axis", "region", "falloff", "pivot"],
                        "twist" => &["angle", "axis", "region", "falloff"],
                        "taper" | "flare" => &["amount", "axis", "region", "falloff"],
                        "wrap" => &["target", "angle", "offset", "phase", "height"],
                        "follow_edge" => &["edge", "offset", "up", "reverse", "region"],
                        "drape" => &[
                            "target",
                            "span",
                            "sag",
                            "offset",
                            "direction",
                            "strength",
                            "smooth",
                            "clearance",
                        ],
                        _ => &[
                            "target",
                            "offset",
                            "direction",
                            "strength",
                            "smooth",
                            "clearance",
                        ],
                    };
                    let args = self.args(fields)?;
                    part.entry("modifiers")
                        .or_insert(json!([]))
                        .as_array_mut()
                        .unwrap()
                        .push(json!({(method):args}));
                    continue;
                }
                "pocket" | "cut" | "inlay" | "extract" => {
                    let keys: &[&str] = if method == "cut" {
                        &[
                            "name", "outline", "at", "face", "bevel", "liner", "lining", "lip",
                        ]
                    } else {
                        &[
                            "name",
                            "outline",
                            "depth",
                            "at",
                            "face",
                            "bevel",
                            "gap",
                            "cover",
                            "liner",
                            "clearance",
                            "thickness",
                            "lining",
                            "lip",
                        ]
                    };
                    let mut a = self.args(keys)?;
                    if let Some(lip) = a.remove("lip")
                        && a.insert("bevel".into(), lip).is_some()
                    {
                        return Err("choose lip or bevel".into());
                    }
                    if matches!(method, "inlay" | "extract") {
                        if !a.contains_key("cover") {
                            if method == "inlay" {
                                return Err(".inlay needs a cover material".into());
                            }
                            a.insert("cover".into(), json!(""));
                        }
                        if !a.contains_key("gap") {
                            return Err("give the fitted cover a positive gap".into());
                        }
                    }
                    if method != "cut" && !a.contains_key("depth") {
                        return Err(
                            "give the pocket a depth, or use .cut for a through opening".into()
                        );
                    }
                    part.entry("pockets")
                        .or_insert(json!([]))
                        .as_array_mut()
                        .unwrap()
                        .push(Value::Object(a));
                    continue;
                }
                "fillet" => {
                    let mut args = self.args(&["radius", "top", "bottom", "plan"])?;
                    let Some(r) = args.remove("radius") else {
                        if args.is_empty() {
                            return Err("provide a radius or top, bottom, plan radii".into());
                        }
                        part.insert("edge_fillet".into(), Value::Object(args));
                        continue;
                    };
                    if !args.is_empty() {
                        return Err(
                            "use a uniform radius or independent top, bottom, plan radii".into(),
                        );
                    }
                    let shape = part["form"]
                        .as_object()
                        .unwrap()
                        .keys()
                        .next()
                        .unwrap()
                        .clone();
                    part.get_mut("form").unwrap()[shape]["bevel"] = r;
                    continue;
                }
                _ => return Err(format!("unknown modifier '.{method}'")),
            };
            part.insert(field.into(), value);
        }
        self.end()?;
        Ok(part)
    }
}

fn decode<T: serde::de::DeserializeOwned>(v: Value) -> Result<T> {
    serde_json::from_value(v).map_err(|e| e.to_string())
}
impl Module {
    fn statement(&mut self, line: &Line, file: Option<&Path>, level: usize) -> Result<()> {
        let mut p = Parser {
            tokens: &line.tokens,
            functions: &self.functions,
            bindings: None,
            calls: 0,
            vars: &self.vars,
            components: &self.components,
        };
        let key = p.name()?;
        match key {
            "include" => {
                let path: String = decode(p.expr(0, 0)?)?;
                p.end()?;
                let parent = file
                    .ok_or("includes require a file input")?
                    .parent()
                    .unwrap_or(Path::new("."));
                let path = parent.join(path);
                if let Some(team) = &mut self.partition
                    && !team.enter(&path)?
                {
                    return Ok(());
                }
                self.dependencies.push(path.clone());
                let full = path
                    .canonicalize()
                    .map_err(|e| format!("{}: {e}", path.display()))?;
                if !self.imports.insert(full.clone()) {
                    return Err(format!("duplicate or cyclic include {}", path.display()));
                }
                if level >= 16 {
                    return Err("maximum include depth is 16".into());
                }
                let content = if self
                    .include_preview
                    .as_ref()
                    .is_some_and(|(key, _)| key == &full)
                {
                    self.include_preview.take().unwrap().1
                } else {
                    std::fs::read_to_string(&path).map_err(|e| e.to_string())?
                };
                let start = self.parts.len();
                self.read(&content, Some(&path), level + 1)?;
                if let Some(team) = &mut self.partition {
                    team.label(&path, &self.parts[start..]);
                }
            }
            "studio" if p.peek() != "=" => {
                let id = p.name()?;
                if !self.names.insert(id.to_owned()) {
                    return Err(format!("duplicate name {id}"));
                }
                self.studios
                    .insert(id.to_owned(), appearance::studio(&mut p)?);
            }
            "shot" if p.peek() != "=" => {
                let id = p.name()?;
                if self
                    .shots
                    .insert(id.into(), appearance::shot(&mut p, &self.studios)?)
                    .is_some()
                {
                    return Err(format!("duplicate shot '{id}'"));
                }
            }
            "sector" if p.peek() == "(" => {
                self.sectors.push(decode(Value::Object(p.args(&[
                    "name",
                    "lo",
                    "hi",
                    "parts",
                    "triangles",
                ])?))?);
                p.end()?;
            }
            "topology" if p.peek() == "(" => {
                self.topology.push(decode(Value::Object(p.args(&[
                    "part",
                    "components",
                    "genus",
                ])?))?);
                p.end()?;
            }
            "visible" if p.peek() == "(" => {
                let mut a = p.args(&[
                    "name",
                    "part",
                    "position",
                    "target",
                    "span",
                    "width",
                    "min_pixels",
                ])?;
                p.end()?;
                let name = a.remove("name").ok_or("visible needs a name")?;
                let part = a.remove("part").ok_or("visible needs a part")?;
                let min_pixels = a.remove("min_pixels").unwrap_or(json!(1));
                a.entry("width").or_insert(json!(65));
                a.insert("projection".into(), json!("orthographic"));
                let zone = json!({"name":name,"allow":[part],"view":a,"min_pixels":min_pixels});
                self.review
                    .entry("zones")
                    .or_insert(json!([]))
                    .as_array_mut()
                    .ok_or("review zones must be an array")?
                    .push(zone);
            }
            "review" if p.peek() == "(" => {
                let rules = p.args(&[
                    "contact",
                    "separate",
                    "no_self_intersections",
                    "free_edges",
                    "seams",
                    "scan_geometry",
                    "zones",
                    "sections",
                    "smooth",
                    "profiles",
                    "row_profiles",
                    "access",
                    "alignments",
                    "rails",
                    "sculpts",
                    "bends",
                    "depths",
                    "clearance_groups",
                    "contracts",
                    "guides",
                    "reference_plan",
                    "region_contacts",
                    "silhouettes",
                    "finish_limits",
                ])?;
                p.end()?;
                crate::review::merge(&mut self.review, rules)?;
            }
            "check" => {
                self.checks.push(decode(Value::Object(p.args(&[
                    "from",
                    "to",
                    "distance",
                    "tolerance",
                ])?))?);
                p.end()?;
            }
            "component" | "fn" if p.peek() != "=" => {
                let id = p.name()?;
                if !self.names.insert(id.to_owned()) {
                    return Err(format!("duplicate name {id}"));
                }
                p.expect("(")?;
                let (params, defaults) = p.params()?;
                p.expect("=")?;
                if p.tokens.is_empty() {
                    return Err("expected component or function body".into());
                }
                self.components.insert(
                    id.into(),
                    Template {
                        value: key == "fn",
                        params,
                        defaults,
                        body: p.tokens.to_vec(),
                        locals: vec![],
                    },
                );
            }
            id => {
                if !self.names.insert(id.to_owned()) {
                    return Err(format!("duplicate name {id}"));
                }
                p.expect("=")?;
                if p.eat("material") {
                    let mut a = p.args(&[
                        "color",
                        "roughness",
                        "metallic",
                        "grain",
                        "dust",
                        "albedo_map",
                        "normal_map",
                        "height_map",
                        "orm_map",
                        "roughness_map",
                        "metallic_map",
                        "ao_map",
                        "emissive_map",
                        "emissive",
                        "normal_scale",
                        "ao_strength",
                        "flip_green",
                        "double_sided",
                        "alpha_cutoff",
                        "finish",
                        "wear",
                        "seed",
                        "resolution",
                        "size",
                        "density",
                        "padding",
                        "clearcoat",
                        "clearcoat_roughness",
                        "transmission",
                        "ior",
                        "thickness",
                        "tint",
                        "attenuation_distance",
                        "source",
                        "author",
                        "license",
                        "version",
                        "tile",
                        "orientation",
                        "anisotropy",
                        "anisotropy_rotation",
                        "sheen_color",
                        "sheen_roughness",
                        "clearcoat_normal_map",
                        "clearcoat_normal_scale",
                        "orange_peel",
                        "scratches",
                        "scratch_angle",
                        "scratch_spread",
                        "scratch_roughness",
                        "variation",
                        "coat_variation",
                        "clearcoat_map",
                        "oxidation",
                        "edge_wear",
                        "cavity_dirt",
                        "wear_width",
                        "exposed_color",
                        "exposed_roughness",
                        "exposed_metallic",
                        "macro_noise",
                        "macro_scale",
                        "instance_hue",
                        "instance_value",
                        "instance_phase",
                        "oxidation_exposure",
                        "oxidation_tint",
                        "runoff_direction",
                        "stochastic_tile",
                        "exposure",
                        "runoff",
                        "runoff_from",
                        "runoff_tint",
                        "runoff_length",
                    ])?;
                    let mut masks = Vec::new();
                    while p.eat(".") {
                        if matches!(p.peek(), "paint" | "strands") {
                            appearance::lower(&mut p, &mut a)?;
                            continue;
                        }
                        if !matches!(p.peek(), "polygons" | "mask") {
                            finishes::lower(&mut p, &mut a)?;
                            continue;
                        }
                        let group = p.eat("polygons");
                        if !group {
                            p.expect("mask")?;
                        }
                        let mut layer = p.args(&[
                            "id",
                            "path",
                            "polygon",
                            "circle",
                            "radius",
                            "rect",
                            "gradient",
                            "image",
                            "width",
                            "feather",
                            "repeat",
                            "mirror",
                            "opacity",
                            "blend",
                            "color",
                            "height",
                            "roughness",
                            "metallic",
                            "ao",
                            "emissive",
                            "alpha",
                            "text",
                            "font_size",
                            "at",
                            "align",
                            "tracking",
                            "stagger",
                            "perforation",
                            "pitch",
                            "rotate",
                            "ink",
                            "font",
                            "inset",
                            "offset",
                        ])?;
                        if group {
                            let name: String =
                                decode(layer.remove("id").ok_or("polygons needs a group id")?)?;
                            let Some(Value::Array(shapes)) = layer.remove("polygon") else {
                                return Err("polygons needs an array of contours".into());
                            };
                            if shapes.is_empty() || shapes.len() + masks.len() > 256 {
                                return Err("use 1..256 masks per material".into());
                            }
                            for (i, shape) in shapes.into_iter().enumerate() {
                                let mut m = layer.clone();
                                m.insert("id".into(), json!(format!("{name}{i}")));
                                m.insert("polygon".into(), shape);
                                masks.push(Value::Object(m));
                            }
                        } else {
                            masks.push(Value::Object(layer))
                        }
                    }
                    a.insert("masks".into(), Value::Array(masks));
                    p.end()?;
                    a.entry("color").or_insert(json!("#ffffff"));
                    let packed = a.contains_key("orm_map");
                    let rough = if packed || a.contains_key("roughness_map") {
                        1.
                    } else {
                        0.5
                    };
                    a.entry("roughness").or_insert(json!(rough));
                    if packed || a.contains_key("metallic_map") {
                        a.entry("metallic").or_insert(json!(1));
                    }
                    let mut mat: Material = decode(Value::Object(a))?;
                    if let Some(dir) = file.and_then(Path::parent) {
                        resolve(&mut mat, dir)
                    }
                    self.materials.insert(id.into(), mat);
                } else if p.starts_part() {
                    let mut a = p.part(0)?;
                    if let Some(trace) = &mut self.trace
                        && let Some(data) = self
                            .functions
                            .surface
                            .as_ref()
                            .and_then(std::cell::RefCell::take)
                    {
                        trace.surfaces.insert(id.to_owned(), data);
                    }
                    composition::lower_pivot(&mut a)?;
                    let base = a.get("material").cloned().unwrap_or(Value::Null);
                    if let Some(rows) = a.get_mut("pockets").and_then(Value::as_array_mut) {
                        for item in rows {
                            if item.get("cover").and_then(Value::as_str) == Some("") {
                                item["cover"] = base.clone();
                            }
                        }
                    }
                    graphics::lower(
                        &mut self.materials,
                        &mut self.names,
                        &mut self.graphic_map,
                        id,
                        &mut a,
                        file,
                    )?;
                    let banks = a.remove("_louver_names").unwrap_or(Value::Null);
                    let mut origins = a.remove("_guide_names").unwrap_or(Value::Null);
                    if let Some(families) = origins.as_object_mut() {
                        for (family, refs) in families {
                            for (i, label) in refs.as_array_mut().unwrap().iter_mut().enumerate() {
                                let name = label.as_str().unwrap();
                                // A component parameter may shadow a global curve.
                                let source = self.value_locations.get(name).filter(|_| {
                                    self.vars.get(name)
                                        == Some(&a["form"]["patch"]["network"][family][i])
                                });
                                *label = json!({"name":name,"source":source});
                            }
                        }
                    }
                    if let Some(Value::Array(stages)) = a.remove("_blend") {
                        if a.contains_key("hinge")
                            || a.contains_key("slide")
                            || a.contains_key("distribute")
                            || a.contains_key("between")
                        {
                            return Err("attach a hinge to a rigid part outside a blend".into());
                        }
                        for (index, stage) in stages.into_iter().enumerate() {
                            let Value::Object(mut blend) = stage else {
                                unreachable!()
                            };
                            let input = format!("{id}__input{index}");
                            let mut inputs = match blend.remove("parts") {
                                Some(Value::Array(parts)) => parts,
                                None => vec![],
                                _ => {
                                    return Err(
                                        "blend_into expects a part or array of parts".into()
                                    );
                                }
                            };
                            inputs.insert(0, json!(input));
                            blend.insert("parts".into(), json!(inputs));
                            let mut source = a.clone();
                            source.insert("id".into(), json!(input));
                            source.remove("spin");
                            source.remove("collision");
                            let mut part: Part = decode(Value::Object(source))?;
                            part.lower_follow()?;
                            if let crate::spec::Form::Patch(patch) = &mut part.form {
                                patch.guide_origins = origins.take();
                            }
                            part.source
                                .get_or_insert_with(|| location(file, line.number));
                            self.parts.push(part);
                            a.retain(|k, _| {
                                matches!(
                                    k.as_str(),
                                    "detail"
                                        | "material"
                                        | "lod_material"
                                        | "uv"
                                        | "spin"
                                        | "collision"
                                )
                            });
                            a.insert("form".into(), json!({"blend":blend}));
                        }
                    }
                    a.insert("id".into(), json!(id));
                    let mut part: Part = decode(Value::Object(a))?;
                    part.lower_follow()?;
                    if let Some(banks) = banks.as_array() {
                        for (i, pair) in banks.iter().enumerate() {
                            let Some(bank) = part
                                .regions
                                .iter_mut()
                                .find(|r| r.name == pair[0])
                                .and_then(|r| r.louvers.as_mut())
                            else {
                                continue;
                            };
                            let expr = pair[1].as_str().unwrap_or_default();
                            let source = self.value_locations.get(expr).filter(|_| {
                                self.vars.get(expr).and_then(Value::as_u64)
                                    == Some(bank.count as u64)
                            });
                            let n = if banks.len() == line.louver_lines.len() {
                                line.louver_lines[i]
                            } else {
                                line.number
                            };
                            bank.origin = json!({"source":location(file,n),"count_expression":expr,"count_source":source});
                        }
                    }
                    if let crate::spec::Form::Patch(patch) = &mut part.form {
                        patch.guide_origins = origins;
                    }
                    part.source
                        .get_or_insert_with(|| location(file, line.number));
                    self.parts.push(part);
                } else {
                    let val = p.expr(0, 0)?;
                    p.end()?;
                    match id {
                        "silhouette" => self.silhouette = Some(decode(val)?),
                        "segments" => self.segments = Some(decode(val)?),
                        "lightmap" => self.lightmap = Some(decode(val)?),
                        "triangle_budget" => self.budget = Some(decode(val)?),
                        "visibility_lod" => self.visibility_lod = Some(decode(val)?),
                        _ => {
                            if val.is_array() || val.is_number() {
                                self.value_locations
                                    .insert(id.into(), location(file, line.number));
                            }
                            self.vars.insert(id.into(), val);
                        }
                    }
                }
            }
        }
        Ok(())
    }
    fn read(&mut self, s: &str, file: Option<&Path>, level: usize) -> Result<String> {
        let lines = lex(s)?;
        let mut iter = lines.iter();
        let name = if level == 0 {
            let header = iter.next().ok_or("expected asset Name:")?;
            match &header.tokens[..] {
                [kw, id, colon]
                    if kw == "asset" && identifier(id) && colon == ":" && header.indent == 0 =>
                {
                    id.clone()
                }
                _ => return Err("expected asset Name:".into()),
            }
        } else {
            String::new()
        };
        let body = iter.as_slice();
        if level == 0 && body.first().is_some_and(|l| l.indent == 0) {
            return Err(format!(
                "{}: inconsistent block indentation",
                location(file, body[0].number)
            ));
        }
        let body = if level == 0
            && body
                .first()
                .is_some_and(|l| l.tokens == ["check_units", "(", ")"])
        {
            self.units = Some(dimensions::Checker::default());
            if body.get(1).is_some_and(|l| l.indent != body[0].indent) {
                return Err(
                    "check_units() must be at the same indentation as the asset body".into(),
                );
            }
            &body[1..]
        } else {
            body
        };
        self.block(body, file, level, &composition::Scope::default())?;
        Ok(name)
    }
}
fn location(file: Option<&Path>, n: usize) -> String {
    format!(
        "{}:{n}",
        file.and_then(Path::file_name)
            .and_then(|s| s.to_str())
            .unwrap_or("input")
    )
}
fn resolve(mat: &mut Material, dir: &Path) {
    for path in mat
        .masks
        .iter_mut()
        .flat_map(|m| [m.image.as_mut(), m.font.as_mut()])
        .flatten()
    {
        *path = dir.join(&*path);
    }
    for map in mat.maps().into_iter().flatten() {
        *map = dir.join(&*map)
    }
}
pub fn parse(input: &str, path: Option<&Path>) -> Result<Asset> {
    parse_with_deps(input, path, &mut Vec::new())
}

pub fn parse_with_deps(
    input: &str,
    path: Option<&Path>,
    deps: &mut Vec<std::path::PathBuf>,
) -> Result<Asset> {
    parse_incremental(input, path, deps, None)
}

pub(crate) fn parse_incremental(
    input: &str,
    path: Option<&Path>,
    deps: &mut Vec<std::path::PathBuf>,
    cache: Option<&mut EvaluationCache>,
) -> Result<Asset> {
    if input.trim_start().starts_with('{') {
        let mut a: Asset =
            serde_json::from_str(input).map_err(|e| format!("E001 definition: {e}"))?;
        if let Some(dir) = path.and_then(Path::parent) {
            for m in a.materials.values_mut() {
                resolve(m, dir)
            }
        }
        crate::seating::nests(&mut a.parts, a.segments.clamp(12, 240))?;
        return Ok(a);
    }
    let mut m = Module::default();
    if let Some(c) = cache.as_deref() {
        m.functions.live = Some(eval_cache::Pass {
            previous: EvaluationCache::snapshot(c),
            ..Default::default()
        });
    }
    let result = m.read(input, path, 0);
    deps.append(&mut m.dependencies);
    let name = result.map_err(|e| format!("E010 {e}"))?;
    if let (Some(c), Some(pass)) = (cache, m.functions.live.take()) {
        *c = pass.next.into_inner();
    }
    m.into_asset(name)
}

impl Module {
    fn into_asset(mut self, name: String) -> Result<Asset> {
        crate::seating::nests(&mut self.parts, self.segments.unwrap_or(48).clamp(12, 240))?;
        Ok(Asset {
            name,
            materials: self.materials,
            shots: self.shots,
            parts: crate::assembly::expand(self.parts)?,
            silhouette: self.silhouette,
            checks: self.checks,
            topology: self.topology,
            sectors: self.sectors,
            review: self.review,
            segments: self.segments.unwrap_or(48),
            triangle_budget: self.budget,
            visibility_lod: self.visibility_lod,
            lightmap: self.lightmap,
        })
    }
}

pub(crate) fn parse_section(
    path: &Path,
    partition: crate::team::Partition,
) -> Result<(Asset, crate::team::Partition)> {
    let source = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut m = Module {
        partition: Some(partition),
        ..Default::default()
    };
    let name = m.read(&source, Some(path), 0)?;
    let partition = m.partition.take().unwrap();
    Ok((m.into_asset(name)?, partition))
}
