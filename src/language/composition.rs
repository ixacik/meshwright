//! Expand finite authoring blocks into ordinary Part/Check records before solving.
//! Generated identifiers use declaration names and ordinal indices, never float values.
use super::*;
use glam::{EulerRot, Quat, Vec3};
use std::path::PathBuf;
use std::rc::Rc;

const MAX_STEPS: usize = 65536;
const MAX_DEPTH: usize = 16;

pub(super) struct Assembly {
    params: Vec<String>,
    defaults: Args,
    lines: Vec<Line>,
    file: Option<PathBuf>,
}

pub(super) fn fill_defaults(args: &mut Args, defaults: &Args) {
    for (name, value) in defaults {
        args.entry(name.clone()).or_insert_with(|| value.clone());
    }
}

#[derive(Default)]
pub(super) struct Scope {
    prefix: String,
    suffix: String,
    depth: usize,
}

impl Scope {
    fn index(&self, n: usize) -> Scope {
        Scope {
            prefix: self.prefix.clone(),
            suffix: format!("{}_{n}", self.suffix),
            depth: self.depth + 1,
        }
    }
    fn qualify(&self, id: &str) -> String {
        format!("{}{id}{}", self.prefix, self.suffix)
    }
}

use crate::{
    articulation::{Axis, Hinge, Reflect},
    spec::Form,
};

fn rotation(r: Vec3) -> Quat {
    Quat::from_euler(
        EulerRot::XYZ,
        r.x.to_radians(),
        r.y.to_radians(),
        r.z.to_radians(),
    )
}
pub(super) fn lower_pivot(a: &mut Args) -> Result<()> {
    let Some(value) = a.remove("_pivot") else {
        return Ok(());
    };
    let pivot: Vec3 = decode(value)?;
    let field = |key: &str| -> Result<Vec3> {
        Ok(a.get(key)
            .cloned()
            .map(decode)
            .transpose()?
            .unwrap_or_default())
    };
    let offset = field("offset")? - rotation(field("rotate")?) * pivot;
    a.insert("offset".into(), json!(offset));
    if let Some(h) = a.get_mut("hinge") {
        h["pivot"] = json!(pivot)
    }
    Ok(())
}

fn reflected(source: &Part, copy: &mut Part, axis: Axis) -> Result<()> {
    if !source.regions.is_empty()
        || source.split.is_some()
        || !source.returns.is_empty()
        || source.behind.is_some()
        || source.distribute.is_some()
        || source.band.is_some()
        || source.joint.is_some()
        || source.access.is_some()
        || source.reach.is_some()
        || source.fit_in.is_some()
        || source.nest.is_some()
        || source.seat.is_some()
        || source
            .pockets
            .iter()
            .any(|q| q.cover.is_some() || q.liner.is_some())
        || matches!(source.form, Form::Blend(_) | Form::Bridge(_))
        || !crate::solve::dependencies(source)
            .iter()
            .all(|s| Some(*s) == source.on.as_deref())
    {
        return Err(format!(
            "mirror requires independent solid or panel geometry in {}. Keep bridges, fitted regions, blends and world-space dependencies outside the block",
            source.id
        ));
    }
    let sign = Vec3::ONE - 2. * axis.unit();
    if let Some(hinge) = &mut copy.hinge {
        hinge.axis *= -sign;
        hinge.pivot *= sign;
    }
    if let Some(s) = &mut copy.slide {
        s.axis *= sign;
    }
    if axis != Axis::Y {
        copy.spin = copy.spin.map(|v| -v)
    }
    copy.offset = Vec3::ZERO;
    copy.rotate = Vec3::ZERO;
    copy.modifiers.clear();
    copy.pockets.clear();
    copy.edge_fillet = None;
    copy.form = Form::Reflect(Reflect {
        source: if copy.radial.is_some() {
            format!("{}[0]", source.id)
        } else {
            source.id.clone()
        },
        axis,
        origin: Vec3::ZERO,
        normal: None,
        anchor: None,
    });
    Ok(())
}

impl Parser<'_> {
    pub(super) fn follow_args(&mut self) -> Result<Value> {
        Ok(Value::Object(
            self.args(&["path", "at", "up", "orient", "z"])?,
        ))
    }
    pub(super) fn slide_args(&mut self) -> Result<Args> {
        self.args(&[
            "axis",
            "distance",
            "duration",
            "clip",
            "against",
            "clearance",
        ])
    }
    pub(super) fn hinge_args(&mut self) -> Result<Args> {
        self.args(&[
            "axis", "from", "to", "duration", "samples", "clip", "against",
        ])
    }
    pub(super) fn xyz(&mut self) -> Result<Value> {
        let mut a = self.args(&["x", "y", "z"])?;
        if a.len() == 1 && a.get("x").is_some_and(Value::is_array) {
            return Ok(a.remove("x").unwrap());
        }
        Ok(Value::Array(
            ["x", "y", "z"]
                .map(|k| a.remove(k).unwrap_or(json!(0)))
                .into(),
        ))
    }
    pub(super) fn params(&mut self) -> Result<(Vec<String>, Args)> {
        let mut params = vec![];
        let mut defaults = Args::new();
        while !self.eat(")") {
            let param = self.name()?.to_string();
            if params.contains(&param) {
                return Err(format!("duplicate parameter {param}"));
            }
            if self.eat("=") {
                let v = self.expr(0, 0)?;
                self.functions.charge(&v, "parameter default")?;
                defaults.insert(param.clone(), v);
            } else if !defaults.is_empty() {
                return Err(format!(
                    "required parameter {param} follows an optional parameter"
                ));
            }
            params.push(param);
            if !self.eat(",") {
                self.expect(")")?;
                break;
            }
        }
        Ok((params, defaults))
    }
    pub(super) fn sequence(&mut self, name: &str, depth: usize) -> Result<Value> {
        self.expect("(")?;
        let first = self.expr(0, depth + 1)?;
        if name == "range" {
            let integer = |v: &Value| v.as_i64().ok_or("range expects integer bounds and step");
            let (mut n, end) = if self.eat(",") {
                (integer(&first)?, integer(&self.expr(0, depth + 1)?)?)
            } else {
                (0, integer(&first)?)
            };
            let step = if self.eat(",") {
                integer(&self.expr(0, depth + 1)?)?
            } else {
                1
            };
            self.expect(")")?;
            if step == 0 {
                return Err("range step cannot be zero".into());
            }
            let mut rows = Vec::new();
            while if step > 0 { n < end } else { n > end } {
                if rows.len() == MAX_STEPS {
                    return Err("expansion budget exceeded (65536 steps)".into());
                }
                rows.push(json!(n));
                n = n.checked_add(step).ok_or("range overflow")?;
            }
            return Ok(Value::Array(rows));
        }
        self.expect(")")?;
        let rows = match first {
            Value::Array(a) => a,
            Value::String(s) => s.chars().map(|ch| Value::String(ch.to_string())).collect(),
            _ => return Err(format!("{name} expects a list or string")),
        };
        if name == "len" {
            return Ok(json!(rows.len()));
        }
        if rows.len() > MAX_STEPS {
            return Err("expansion budget exceeded (65536 steps)".into());
        }
        Ok(Value::Array(
            rows.into_iter()
                .enumerate()
                .map(|(i, r)| Value::Array(vec![json!(i), r]))
                .collect(),
        ))
    }
    fn pattern(&mut self) -> Result<Vec<Vec3>> {
        self.expect(".")?;
        let kind = self.name()?;
        let grid = kind == "grid";
        let a = if grid {
            self.args(&["columns", "rows", "step", "stagger"])?
        } else {
            self.args(&["count", "step"])?
        };
        self.end()?;
        let count = |key: &str| {
            a.get(key)
                .and_then(Value::as_u64)
                .filter(|n| (1..=MAX_STEPS as u64).contains(n))
                .ok_or_else(|| format!("{kind} needs a positive {key} within the expansion budget ({MAX_STEPS} steps)"))
        };
        let (cols, rows) = if grid {
            (count("columns")?, count("rows")?)
        } else {
            (count("count")?, 1)
        };
        if cols * rows > MAX_STEPS as u64 {
            return Err("expansion budget exceeded (65536 steps)".into());
        }
        let step: Vec3 = decode(a.get("step").ok_or("missing pattern step vector")?.clone())?;
        let stagger = a.get("stagger").map(scalar).transpose()?.unwrap_or(0.) as f32;
        let (u, v) = if grid {
            let mut axes = [Vec3::X * step.x, Vec3::Y * step.y, Vec3::Z * step.z]
                .into_iter()
                .filter(|v| *v != Vec3::ZERO);
            let error = "grid step must have two nonzero components, e.g. [1mm,0,2mm]";
            let pair = (axes.next().ok_or(error)?, axes.next().ok_or(error)?);
            if axes.next().is_some() {
                return Err(error.into());
            }
            pair
        } else {
            (step, Vec3::ZERO)
        };
        if !step.is_finite() || step == Vec3::ZERO || !stagger.is_finite() {
            return Err("use a finite nonzero pattern step and finite stagger".into());
        }
        Ok((0..cols * rows)
            .map(|i| {
                let j = i / cols;
                u * ((i % cols) as f32 + stagger * (j % 2) as f32) + v * j as f32
            })
            .collect())
    }
}

#[derive(Default)]
struct Placement {
    on: Option<String>,
    offset: Vec3,
    rotate: Vec3,
    pivot: Vec3,
    detail: bool,
    material: Option<String>,
    hinge: Option<Hinge>,
    slide: Option<crate::articulation::Slide>,
}
impl Placement {
    fn parse(p: &mut Parser<'_>) -> Result<Self> {
        let mut transform = Self::default();
        let mut follow = None;
        while p.eat(".") {
            let name = p.name()?;
            match name {
                "offset" => transform.offset = decode(p.xyz()?)?,
                "rotate" => transform.rotate = decode(p.xyz()?)?,
                "follow" => follow = Some(decode::<crate::modifiers::Follow>(p.follow_args()?)?),
                "pivot" => transform.pivot = decode(p.xyz()?)?,
                "slide" => transform.slide = Some(decode(Value::Object(p.slide_args()?))?),
                "hinge" => transform.hinge = Some(decode(Value::Object(p.hinge_args()?))?),
                "detail" => {
                    p.expect("(")?;
                    p.expect(")")?;
                    transform.detail = true
                }
                "attach" | "material" => {
                    p.expect("(")?;
                    let value = decode(p.expr(0, 0)?)?;
                    p.expect(")")?;
                    if name == "attach" {
                        transform.on = Some(value)
                    } else {
                        transform.material = Some(value)
                    }
                }
                _ => {
                    return Err(format!(
                        "assembly does not support .{name} use .offset, .pivot, .rotate, .follow, .hinge, .slide, .attach, .material or .detail"
                    ));
                }
            }
        }
        p.end()?;
        if let Some(f) = follow {
            f.apply(&mut transform.offset, &mut transform.rotate)?;
        }
        Ok(transform)
    }
    fn apply(&self, parts: &mut [Part]) -> Result<()> {
        let q = rotation(self.rotate);
        let mut applied_hinge = false;
        for p in parts {
            p.detail |= self.detail;
            if let Some(m) = &self.material {
                p.material.clone_from(m)
            }
            if let Form::Reflect(ref mut plane) = p.form {
                if plane.anchor.is_none() {
                    plane.normal = Some(q * plane.normal.unwrap_or_else(|| plane.axis.unit()));
                    plane.origin = self.offset + q * (plane.origin - self.pivot);
                    plane.anchor = self.on.clone();
                }
                if p.on.is_none() {
                    if self.hinge.is_some() || self.slide.is_some() {
                        return Err(
                            "attach mirrored parts to the rigid root before hinging an assembly"
                                .into(),
                        );
                    }
                    p.on.clone_from(&self.on);
                }
                continue;
            }
            // Relative members inherit this placement through their anchor.
            // Derived geometry is already built from placed world-space inputs.
            if p.on.is_some()
                || p.distribute.is_some()
                || p.between.is_some()
                || p.band.is_some()
                || p.behind.is_some()
                || matches!(
                    &p.form,
                    crate::spec::Form::Pipe { .. }
                        | crate::spec::Form::Bridge(_)
                        | crate::spec::Form::Blend(_)
                )
            {
                continue;
            }
            if p.radial.is_some() && (self.rotate != Vec3::ZERO || self.hinge.is_some()) {
                return Err(
                    "attach radial parts to a local root before rotating or hinging an assembly"
                        .into(),
                );
            }
            if let Some(s) = &self.slide {
                if p.slide.is_some() || p.radial.is_some() {
                    return Err("attach a moving child to a separate rigid root".into());
                }
                let mut local = s.clone();
                local.axis = rotation(p.rotate).conjugate() * s.axis;
                p.slide = Some(local);
                applied_hinge = true;
            }
            if let Some(h) = &self.hinge {
                if p.hinge.is_some() {
                    return Err("nested hinges require separate parent and child parts".into());
                }
                let inverse = rotation(p.rotate).conjugate();
                let mut local = h.clone();
                local.pivot = inverse * (self.pivot - p.offset);
                local.axis = inverse * h.axis;
                p.hinge = Some(local);
                applied_hinge = true;
            }
            p.on.clone_from(&self.on);
            p.offset = self.offset + q * (p.offset - self.pivot);
            if self.rotate != Vec3::ZERO {
                p.rotate = if p.rotate == Vec3::ZERO {
                    self.rotate
                } else {
                    let (x, y, z) = (q * rotation(p.rotate)).to_euler(EulerRot::XYZ);
                    Vec3::new(x.to_degrees(), y.to_degrees(), z.to_degrees())
                };
            }
            if !p.offset.is_finite() || !p.rotate.is_finite() {
                return Err("assembly transform must be finite".into());
            }
        }
        if (self.hinge.is_some() || self.slide.is_some()) && !applied_hinge {
            return Err("hinge requires an unattached rigid root inside the assembly".into());
        }
        Ok(())
    }
}

pub(super) fn children(lines: &[Line]) -> impl Iterator<Item = (&Line, &[Line])> {
    let mut remaining = lines;
    std::iter::from_fn(move || {
        let (head, rest) = remaining.split_first()?;
        let n = rest
            .iter()
            .take_while(|line| line.indent > head.indent)
            .count();
        let body = &rest[..n];
        remaining = &rest[n..];
        Some((head, body))
    })
}

impl Module {
    pub(super) fn parser<'a>(&'a self, tokens: &'a [String]) -> Parser<'a> {
        Parser {
            tokens,
            vars: &self.vars,
            components: &self.components,
            functions: &self.functions,
            bindings: None,
            calls: 0,
        }
    }
    fn spend(&mut self, n: usize) -> Result<()> {
        self.expanded += n;
        if self.expanded > MAX_STEPS {
            return Err("expansion budget exceeded (65536 steps)".into());
        }
        Ok(())
    }
    pub(super) fn block(
        &mut self,
        lines: &[Line],
        file: Option<&Path>,
        level: usize,
        scope: &Scope,
    ) -> Result<()> {
        let Some(first) = lines.first() else {
            return Ok(());
        };
        if scope.depth > MAX_DEPTH {
            return Err("nested block or recursive assembly limit exceeded (16)".into());
        }
        for (line, body) in children(lines) {
            let loc = location(file, line.number);
            if line.indent != first.indent {
                return Err(format!("{loc}: inconsistent block indentation"));
            }
            self.spend(1)?;
            let start = self.parts.len();
            if let Some(trace) = &mut self.trace {
                if line.tokens[0] == "fn" && !body.is_empty() {
                    trace.enter_function(line, body, file);
                } else {
                    trace.enter(line, file);
                }
            }
            self.expand(line, body, file, level, scope)
                .map_err(|e| format!("{loc}: {e}"))?;
            if scope.depth == 0
                && let Some(units) = &mut self.units
            {
                units
                    .statement(line, body, file)
                    .map_err(|e| format!("{loc}: {e}"))?;
            }
            if let Some(trace) = &mut self.trace {
                trace.leave(&self.parts[start..]);
            }
        }
        Ok(())
    }
    fn scoped(
        &mut self,
        lines: &[Line],
        file: Option<&Path>,
        level: usize,
        scope: &Scope,
        mut vars: Vars,
    ) -> Result<()> {
        if let Some(trace) = &mut self.trace {
            trace.push_scope(&vars);
        }
        // Predeclare local IDs so forward attachments resolve in the same instance.
        for (line, _) in children(lines) {
            if line.tokens.get(1).is_some_and(|s| s == "=") {
                let id = &line.tokens[0];
                if vars
                    .insert(id.clone(), Value::String(scope.qualify(id)))
                    .is_some()
                {
                    return Err(format!(
                        "{}: duplicate local name {id}",
                        location(file, line.number)
                    ));
                }
            }
        }
        let saved = vars
            .into_iter()
            .map(|(k, v)| {
                let old = self.vars.insert(k.clone(), v);
                let source = self.value_locations.get(&k).cloned();
                (k, old, source)
            })
            .collect::<Vec<_>>();
        self.block(lines, file, level, scope)?;
        if let Some(trace) = &mut self.trace {
            trace.pop_scope();
        }
        for (k, v, source) in saved {
            if let Some(loc) = source {
                self.value_locations.insert(k.clone(), loc);
            } else {
                self.value_locations.remove(&k);
            }
            if let Some(v) = v {
                self.vars.insert(k, v);
            } else {
                self.vars.remove(&k);
            }
        }
        Ok(())
    }
    fn expand(
        &mut self,
        line: &Line,
        body: &[Line],
        file: Option<&Path>,
        level: usize,
        scope: &Scope,
    ) -> Result<()> {
        let mut p = self.parser(&line.tokens);
        let key = p.name()?;
        let colon = line.tokens.last().is_some_and(|s| s == ":");
        if colon && body.is_empty() {
            return Err("expected indented block".into());
        }
        if !colon && !body.is_empty() {
            return Err("inconsistent block indentation".into());
        }
        if scope.depth > 0
            && (matches!(key, "component" | "include") || (key == "fn" && p.peek() != "="))
        {
            return Err("include, component and fn definitions belong at module scope".into());
        }
        if colon {
            match key {
                "fn" => self.function(line, body)?,
                "component" => {
                    let id = p.name()?.to_owned();
                    p.expect("(")?;
                    let (params, defaults) = p.params()?;
                    p.expect(":")?;
                    p.end()?;
                    if !self.names.insert(id.to_owned()) {
                        return Err(format!("duplicate name {id}"));
                    }
                    self.assemblies.insert(
                        id,
                        Rc::new(Assembly {
                            params,
                            defaults,
                            lines: body.to_vec(),
                            file: file.map(Path::to_owned),
                        }),
                    );
                }
                "for" => {
                    let mut names = vec![p.name()?.to_owned()];
                    while p.eat(",") {
                        let name = p.name()?.to_owned();
                        if names.contains(&name) {
                            return Err(format!("duplicate loop variable {name}"));
                        }
                        names.push(name)
                    }
                    p.expect("in")?;
                    let string_input =
                        p.peek().starts_with('"') || self.vars.contains_key(p.peek());
                    let values = p.expr(0, 0)?;
                    p.expect(":")?;
                    p.end()?;
                    let rows = match values {
                        Value::Array(a) => a,
                        Value::String(s) if string_input => {
                            s.chars().map(|ch| Value::String(ch.to_string())).collect()
                        }
                        _ => return Err("expected list, string or range after 'in'".into()),
                    };
                    if rows.len() > MAX_STEPS {
                        return Err("expansion budget exceeded (65536 steps)".into());
                    }
                    self.spend(rows.len())?;
                    for (i, row) in rows.into_iter().enumerate() {
                        let values = if names.len() == 1 {
                            vec![row]
                        } else if let Value::Array(items) = row
                            && items.len() == names.len()
                        {
                            items
                        } else {
                            return Err(format!("row {i} must have {} values", names.len()));
                        };
                        let vars = names.iter().cloned().zip(values).collect();
                        self.scoped(body, file, level, &scope.index(i), vars)
                            .map_err(|e| format!("iteration {i}: {e}"))?;
                    }
                }
                "mirror" => {
                    p.expect("(")?;
                    let axis = match p.name()? {
                        "x" => Axis::X,
                        "y" => Axis::Y,
                        "z" => Axis::Z,
                        _ => return Err("mirror axis must be x, y or z".into()),
                    };
                    p.expect(")")?;
                    p.expect(":")?;
                    p.end()?;
                    let start = self.parts.len();
                    self.scoped(body, file, level, &scope.index(0), Vars::new())?;
                    let first = self.parts.len();
                    self.scoped(body, file, level, &scope.index(1), Vars::new())?;
                    let (base, copies) = self.parts.split_at_mut(first);
                    if base.len() - start != copies.len() {
                        return Err("mirror block produced mismatched part counts".into());
                    }
                    for (source, copy) in base[start..].iter().zip(copies) {
                        reflected(source, copy, axis)?;
                    }
                }
                _ => return Err("expected for, mirror or component block".into()),
            }
            return Ok(());
        }
        if !p.eat("=") {
            return self.statement(line, file, level);
        }
        // The block predeclared this binding and checked its local uniqueness.
        // Expression temporaries have no emitted instance, so assigning one
        // must never reserve or overwrite a public name such as t_0.
        if scope.depth > 0 && p.peek() != "material" && !p.starts_part() {
            let value = p.expr(0, 0)?;
            p.end()?;
            let local = &line.tokens[0];
            if value.is_array() || value.is_number() {
                self.value_locations
                    .insert(local.clone(), location(file, line.number));
            }
            self.vars.insert(local.clone(), value);
            return Ok(());
        }
        let id = scope.qualify(key);
        if let Some(i) = line
            .tokens
            .windows(3)
            .position(|w| w[0] == "." && matches!(w[1].as_str(), "array" | "grid") && w[2] == "(")
        {
            let steps = self.parser(&line.tokens[i..]).pattern()?;
            if !self.names.insert(id.clone()) {
                return Err(format!("duplicate name {id}"));
            }
            self.spend(steps.len())?;
            let base = Line {
                tokens: line.tokens[..i].to_vec(),
                indent: line.indent,
                number: line.number,
                end_line: line.end_line,
                louver_lines: line.louver_lines.clone(),
            };
            let assembly = self.assembly(&base).is_some();
            let first = self.parts.len();
            let mut ids = Vec::with_capacity(steps.len());
            for (j, delta) in steps.into_iter().enumerate() {
                let name = format!("{id}_{j}");
                if j == 0 || assembly {
                    let before = self.parts.len();
                    self.emit(&base, file, level, scope, &name, delta)?;
                    if self.parts.len() == before {
                        return Err("pattern requires a part or assembly".into());
                    }
                    if !assembly
                        && (self.parts.len() != first + 1
                            || matches!(
                                self.parts[first].form,
                                Form::Pipe { .. }
                                    | Form::Bridge(_)
                                    | Form::Blend(_)
                                    | Form::Reflect(_)
                            ))
                    {
                        return Err("repeat a rigid part or put its inputs in a component".into());
                    }
                } else {
                    // A fixed pattern changes placement and ID only. Decode complex
                    // templates, support curves and local graphics just once.
                    if !self.names.insert(name.clone()) {
                        return Err(format!("duplicate name {name}"));
                    }
                    let mut member = self.parts[first].clone();
                    member.id = name.clone();
                    member.offset += delta;
                    if !member.offset.is_finite() {
                        return Err("non-finite pattern offset".into());
                    }
                    self.parts.push(member);
                }
                ids.push(Value::String(name));
            }
            if !assembly {
                self.vars.insert(line.tokens[0].clone(), Value::Array(ids));
            }
            return Ok(());
        }
        self.emit(line, file, level, scope, &id, Vec3::ZERO)
    }
    // A one-line component can specialize an assembly without introducing
    // an extra node or changing any member names. Resolve at the call site
    // so aliases defined before their target also work.
    fn assembly(&self, line: &Line) -> Option<Rc<Assembly>> {
        let mut name = line.tokens.get(2)?;
        for _ in 0..=MAX_DEPTH {
            if let Some(assembly) = self.assemblies.get(name) {
                return Some(assembly.clone());
            }
            let alias = self.components.get(name).filter(|t| !t.value)?;
            name = alias.body.first()?;
        }
        None
    }

    fn emit(
        &mut self,
        line: &Line,
        file: Option<&Path>,
        level: usize,
        scope: &Scope,
        id: &str,
        delta: Vec3,
    ) -> Result<()> {
        if let Some(assembly) = self.assembly(line) {
            let mut tokens = &line.tokens[2..];
            let mut bindings = None;
            let mut placements = Vec::new();
            let args = loop {
                let mut p = self.parser(tokens);
                p.bindings = bindings.as_ref().map(super::Bindings::Named);
                let kind = p.name()?;
                let alias = self.components.get(kind);
                let params = alias.map_or(&assembly.params, |t| &t.params);
                let mut args = p.args(&params.iter().map(String::as_str).collect::<Vec<_>>())?;
                fill_defaults(&mut args, alias.map_or(&assembly.defaults, |t| &t.defaults));
                if args.len() != params.len() {
                    return Err(format!("{kind} expects {}", params.join(", ")));
                }
                let mut place = Placement::parse(&mut p)?;
                if placements.is_empty() {
                    place.offset += delta;
                }
                if let Some(s) = &mut place.slide {
                    s.clip.get_or_insert_with(|| format!("{id}_slide"));
                }
                if let Some(h) = &mut place.hinge {
                    h.clip.get_or_insert_with(|| format!("{id}_hinge"));
                }
                placements.push(place);
                let Some(alias) = alias else { break args };
                tokens = &alias.body;
                bindings = Some(args);
            };
            if !self.names.insert(id.to_owned()) {
                return Err(format!("duplicate name {id}"));
            }
            let first = self.parts.len();
            let inner = Scope {
                prefix: format!("{id}_"),
                suffix: String::new(),
                depth: scope.depth + 1,
            };
            self.scoped(
                &assembly.lines,
                assembly.file.as_deref(),
                level,
                &inner,
                args.into_iter().collect(),
            )?;
            for place in placements.into_iter().rev() {
                place.apply(&mut self.parts[first..])?;
            }
        } else if line.tokens[0] == id {
            self.statement(line, file, level)?;
        } else {
            let mut renamed = line.clone();
            renamed.tokens[0] = id.to_owned();
            self.statement(&renamed, file, level)?;
        }
        Ok(())
    }
}
