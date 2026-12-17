//! Optional static scalar analysis. Run once per declaration, never per mesh
//! sample. The main parser owns syntax, name resolution and all evaluation.
//! Unknown array/opaque built-in results stay unknown, never guessed unitless.
use super::{BTreeMap, Line, Path, Result, composition::children, location};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Dim {
    Unknown,
    Bare,
    Known(i32, i32),
}
use Dim::*;
const LENGTH: Dim = Known(1, 0);
const ANGLE: Dim = Known(0, 1);
const RATIO: Dim = Known(0, 0);

impl Dim {
    fn label(self) -> String {
        match self {
            LENGTH => "length".into(),
            ANGLE => "angle".into(),
            RATIO => "unitless ratio".into(),
            Known(l, a) => format!("length^{l} angle^{a}"),
            Bare => "bare number".into(),
            Unknown => "unknown".into(),
        }
    }
    fn same(self, other: Self, op: &str) -> Result<Self> {
        match (self, other) {
            (Unknown, _) | (_, Unknown) => Ok(Unknown),
            (Bare, d) | (d, Bare) => Ok(d),
            (l, r) if l == r => Ok(l),
            _ => Err(format!(
                "unit mismatch in {op} ({} vs {})",
                self.label(),
                other.label()
            )),
        }
    }
    fn calc(self, op: &str, rhs: Self) -> Result<Self> {
        if matches!(op, "+" | "-") {
            return self.same(rhs, op);
        }
        let sign = if op == "*" { 1 } else { -1 };
        let exponent = |l: i32, r: i32| {
            (if sign == 1 {
                l.checked_add(r)
            } else {
                l.checked_sub(r)
            })
            .ok_or("unit exponent overflow")
        };
        match (self, rhs) {
            (Unknown, _) | (_, Unknown) => Ok(Unknown),
            (d, Bare) => Ok(d),
            (Bare, d) => RATIO.calc(op, d),
            (Known(l, a), Known(r, b)) => Ok(Known(exponent(l, r)?, exponent(a, b)?)),
        }
    }
}
type Env = BTreeMap<String, Dim>;
struct Def {
    params: Vec<(String, Dim)>,
    location: String,
    expr: Vec<String>,
    body: Vec<Line>,
}
#[derive(Default)]
pub(super) struct Checker {
    defs: BTreeMap<String, Def>,
    globals: Env,
}
type Args<'a> = Vec<(Option<&'a str>, Dim)>;
impl Checker {
    pub(super) fn statement(
        &mut self,
        line: &Line,
        body: &[Line],
        file: Option<&Path>,
    ) -> Result<()> {
        let t = &line.tokens;
        let mut budget = 100_000;
        if matches!(t[0].as_str(), "component" | "fn") && t.get(2).is_some_and(|s| s == "(") {
            let mut cursor = Cursor {
                tokens: &t[3..],
                checker: self,
                env: &self.globals,
                budget: &mut budget,
            };
            let mut params = vec![];
            while !cursor.eat(")") && !cursor.tokens.is_empty() {
                let key = cursor.take().to_owned();
                let default = if cursor.eat("=") {
                    cursor.expr(0, 0)?
                } else {
                    Unknown
                };
                params.push((key, default));
                cursor.eat(",");
            }
            cursor.take(); // = or :
            let expr = cursor.tokens.to_vec();
            self.defs.insert(
                t[1].clone(),
                Def {
                    params,
                    location: location(file, line.number),
                    expr,
                    body: body.to_vec(),
                },
            );
        } else {
            let mut locals = Env::new();
            self.line(line, body, &mut locals, &mut budget, 0)?;
            self.globals.extend(locals);
        }
        Ok(())
    }
    fn line(
        &self,
        line: &Line,
        body: &[Line],
        env: &mut Env,
        budget: &mut usize,
        depth: usize,
    ) -> Result<Dim> {
        let t = &line.tokens;
        if depth > 64 {
            return Err("unit check depth exceeded".into());
        }
        if !body.is_empty() {
            let mut child = env.clone();
            if t[0] == "for" {
                for k in t[1..].iter().take_while(|k| k.as_str() != "in") {
                    child.insert(k.clone(), Unknown);
                }
            }
            self.block(body, &mut child, budget, depth + 1)?;
            return Ok(Unknown);
        }
        let eq = t.iter().take(3).position(|k| k == "=");
        let start = eq.map_or(usize::from(t[0] == "return"), |i| i + 1);
        let mut dim = Cursor {
            tokens: &t[start..],
            checker: self,
            env,
            budget,
        }
        .expr(0, depth)?;
        if let Some(i) = eq {
            if i == 2 {
                dim = env
                    .get(&t[0])
                    .copied()
                    .unwrap_or(Unknown)
                    .calc(&t[1], dim)?;
            }
            env.insert(t[0].clone(), dim);
        }
        Ok(dim)
    }
    fn block(
        &self,
        lines: &[Line],
        env: &mut Env,
        budget: &mut usize,
        depth: usize,
    ) -> Result<Dim> {
        let mut result = Unknown;
        for (line, body) in children(lines) {
            result = self
                .line(line, body, env, budget, depth)
                .map_err(|e| format!("line {}: {e}", line.number))?;
        }
        Ok(result)
    }
}
struct Cursor<'a, 'b> {
    tokens: &'a [String],
    checker: &'b Checker,
    env: &'b Env,
    budget: &'b mut usize,
}
impl<'a> Cursor<'a, '_> {
    fn peek(&self) -> &'a str {
        self.tokens.first().map_or("", String::as_str)
    }
    fn take(&mut self) -> &'a str {
        let token = self.peek();
        if !self.tokens.is_empty() {
            self.tokens = &self.tokens[1..];
        }
        token
    }
    fn eat(&mut self, expected: &str) -> bool {
        if self.peek() != expected {
            return false;
        }
        self.take();
        true
    }
    fn list(&mut self, end: &str, d: usize) -> Result<Args<'a>> {
        let mut out = vec![];
        while !self.eat(end) && !self.tokens.is_empty() {
            let key = if self.tokens.get(1).is_some_and(|s| s == "=") {
                let k = self.take();
                self.take();
                Some(k)
            } else {
                None
            };
            out.push((key, self.expr(0, d + 1)?));
            self.eat(",");
        }
        Ok(out)
    }
    fn expr(&mut self, min: u8, d: usize) -> Result<Dim> {
        if d > 64 || *self.budget == 0 {
            return Err("unit check expression budget exceeded".into());
        }
        *self.budget -= 1;
        let key = self.take();
        let mut lhs = match key {
            "-" => self.expr(3, d + 1)?,
            "(" => {
                let dim = self.expr(0, d + 1)?;
                self.eat(")");
                dim
            }
            "[" => {
                self.list("]", d)?;
                Unknown
            }
            s if self.eat("(") => self.call(s, d + 1, false)?,
            s if s.starts_with(|c: char| c == '.' || c.is_ascii_digit()) => {
                if s.ends_with("deg") {
                    ANGLE
                } else if s.ends_with('m') {
                    LENGTH
                } else {
                    Bare
                }
            }
            s => self
                .env
                .get(s)
                .or_else(|| self.checker.globals.get(s))
                .copied()
                .unwrap_or(Unknown),
        };
        loop {
            if self.eat("[") {
                self.list("]", d)?;
                lhs = Unknown;
                continue;
            }
            if self.eat(".") {
                let name = self.take();
                if self.eat("(") {
                    self.call(name, d + 1, true)?;
                }
                lhs = Unknown;
                continue;
            }
            let p = match self.peek() {
                "+" | "-" => 1,
                "*" | "/" => 2,
                _ => break,
            };
            if p < min {
                break;
            }
            let op = self.take();
            let rhs = self.expr(p + 1, d + 1)?;
            lhs = lhs.calc(op, rhs)?;
        }
        Ok(lhs)
    }
    fn call(&mut self, name: &str, d: usize, method: bool) -> Result<Dim> {
        let values = self.list(")", d)?;
        if !method && let Some(f) = self.checker.defs.get(name) {
            let mut env: Env = f.params.iter().cloned().collect();
            for (i, (k, v)) in values.into_iter().enumerate() {
                if let Some(key) = k.or_else(|| f.params.get(i).map(|p| p.0.as_str())) {
                    env.insert(key.to_owned(), v);
                }
            }
            let r = if f.body.is_empty() {
                Cursor {
                    tokens: &f.expr,
                    checker: self.checker,
                    env: &env,
                    budget: self.budget,
                }
                .expr(0, d)
            } else {
                self.checker.block(&f.body, &mut env, self.budget, d)
            };
            return r.map_err(|e| format!("{name} at {}: {e}", f.location));
        }
        let x = values.first().map_or(Unknown, |v| v.1);
        match (method, name) {
            (true, "rotate" | "offset") | (false, "box" | "ring" | "cylinder") => {
                let expected = if name == "rotate" { ANGLE } else { LENGTH };
                for (i, (k, v)) in values.into_iter().enumerate() {
                    if name == "cylinder" && (k == Some("sides") || k.is_none() && i == 3) {
                        continue;
                    }
                    expected.same(v, name)?;
                }
                Ok(Unknown)
            }
            (false, "sin" | "cos" | "tan") => {
                ANGLE.same(x, name)?;
                Ok(RATIO)
            }
            (false, "min" | "max" | "clamp" | "atan2") => {
                let dim = values
                    .into_iter()
                    .try_fold(Bare, |a, (_, b)| a.same(b, name))?;
                Ok(if name == "atan2" { ANGLE } else { dim })
            }
            (false, "abs" | "floor" | "round" | "ceil") => Ok(x),
            (false, "sqrt") => match x {
                Known(l, a) if l % 2 == 0 && a % 2 == 0 => Ok(Known(l / 2, a / 2)),
                Known(..) => Err(format!(
                    "sqrt requires even unit powers, found {}",
                    x.label()
                )),
                _ => Ok(x),
            },
            _ => Ok(Unknown),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{parse, spec::Form};

    #[test]
    fn powers_ratios_defaults_and_degrees() {
        let scene = parse(
            "asset Check:
    check_units()
    fn hyp(a,b=40mm):
        aa = a*a
        aa += b*b
        return sqrt(aa)
    component block(w) = box(w,2cm,40mm).material(paint)
    w = hyp(30mm) + 1m
    ratio = 60mm / 0.03m
    result = block(w * ratio).rotate(y=atan2(3mm,4mm))
",
        )
        .unwrap();
        let Form::Box { width, .. } = scene.parts[0].form else {
            panic!()
        };
        assert!((width - 2.1).abs() < 1e-6);
    }
    #[test]
    fn conflicts_and_legacy_mode() {
        for expr in [
            "2deg + 2mm",
            "sin(3mm)",
            "2cm + (3mm / 2m)",
            "max(1deg,2m)",
            "box(1deg,2mm,4mm).material(paint)",
            "box(2cm,1cm,2cm).rotate(y=4cm).material(paint)",
        ] {
            let error = parse(&format!(
                "asset Test:\n    check_units()\n    result = {expr}"
            ))
            .err()
            .unwrap();
            assert!(
                error.contains("input:3") && error.contains("unit mismatch"),
                "{error}"
            );
        }
        parse("asset Old:\n    piece = box(10deg+1mm,1,1).material(paint)").unwrap();
    }
    #[test]
    fn source_in_included_block() {
        let path = std::env::temp_dir().join(format!("mw-units-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("lib.mesh"),"fn bad(x):\n    t = x+2deg\n    return t\ncomponent piece(w):\n    part = box(bad(w),2mm,3mm).material(paint)").unwrap();
        let error = super::super::parse(
            "asset Test:\n    check_units()\n    include \"lib.mesh\"\n    result = piece(w=1cm)",
            Some(&path.join("main.mesh")),
        )
        .err()
        .unwrap();
        std::fs::remove_file(path.join("lib.mesh")).unwrap();
        std::fs::remove_dir(path).unwrap();
        for token in [
            "main.mesh:4",
            "piece at lib.mesh:4",
            "line 5",
            "bad at lib.mesh:1",
            "line 2",
            "unit mismatch",
        ] {
            assert!(error.contains(token), "{error}");
        }
    }
}
