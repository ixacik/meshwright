//! Lower a scalar subset of ordinary fn blocks once, before sampling.
//! Keep function, local and control names as stable tracing points.
use super::{BTreeMap, Parser, Result, identifier, scalar};
use crate::field::{Instruction, LIMIT, Op, Program};

type Locals = BTreeMap<String, usize>;

// Keep repeated assignments distinguishable in picks without storing source
// line numbers inside the program, where they would invalidate mesh caches.
pub(super) fn local_label(occurrences: &mut Locals, function: &str, key: &str) -> String {
    let n = occurrences.entry(key.into()).or_default();
    *n += 1;
    if *n == 1 {
        format!("{function}.{key}")
    } else {
        format!("{function}.{key}#{n}")
    }
}
#[derive(Default)]
struct Compiler {
    code: Vec<Instruction>,
    globals: Locals,
    calls: usize,
}

impl Parser<'_> {
    pub(crate) fn field_program(&self, name: &str) -> Result<Program> {
        let mut compiler = Compiler::default();
        for op in [Op::X, Op::Y, Op::Z] {
            compiler.emit(Instruction::new(op, vec![]))?;
        }
        compiler
            .function(self, name, &[Some(0), Some(1), Some(2)], 0)
            .map_err(|e| format!("field {name}: {e}"))?;
        Program::compile(compiler.code)
    }
}
impl Compiler {
    fn emit(&mut self, node: Instruction) -> Result<usize> {
        let index = self.code.len();
        if index >= LIMIT {
            return Err(format!(
                "field exceeds {LIMIT} registers after expanding functions"
            ));
        }
        self.code.push(node);
        Ok(index)
    }
    fn constant(&mut self, value: f64, name: Option<String>) -> Result<usize> {
        let mut node = Instruction::new(Op::Constant, vec![]);
        node.value = Some(value);
        node.name = name;
        self.emit(node)
    }
    fn label(&mut self, name: String, index: usize) -> Result<usize> {
        let mut node = Instruction::new(Op::Label, vec![index]);
        node.name = Some(name);
        self.emit(node)
    }
    fn function(
        &mut self,
        p: &Parser<'_>,
        name: &str,
        args: &[Option<usize>],
        depth: usize,
    ) -> Result<usize> {
        self.calls += 1;
        if depth > 48 || self.calls > 512 {
            return Err("recursive or excessively nested field function".into());
        }
        let f = p
            .components
            .get(name)
            .filter(|v| v.value)
            .ok_or_else(|| format!("expected a scalar function, got '{name}'"))?;
        if args.len() > f.params.len() {
            return Err(format!("too many arguments to {name}"));
        }
        let mut vars = Locals::new();
        for (i, key) in f.params.iter().enumerate() {
            let v = if let Some(&Some(v)) = args.get(i) {
                v
            } else {
                let value = f
                    .defaults
                    .get(key)
                    .ok_or_else(|| format!("missing argument {key} to {name}"))?;
                self.constant(scalar(value)?, None)?
            };
            vars.insert(key.clone(), v);
        }
        let mut sub = Parser {
            tokens: &f.body,
            vars: p.vars,
            bindings: p.bindings,
            functions: p.functions,
            components: p.components,
            calls: 0,
        };
        let mut occurrences = Locals::new();
        for local in &f.locals {
            sub.tokens = &local.tokens;
            let mut v = self
                .expression(&mut sub, &vars, 0, depth + 1)
                .and_then(|v| sub.end().map(|_| v))
                .map_err(|e| format!("{name} line {}: {e}", local.line))?;
            if let Some(op) = &local.op {
                let previous = vars
                    .get(&local.key)
                    .ok_or_else(|| format!("unknown local {}", local.key))?;
                v = self.binary(op, *previous, v)?;
            }
            let reg = self.label(local_label(&mut occurrences, name, &local.key), v)?;
            vars.insert(local.key.clone(), reg);
        }
        sub.tokens = &f.body;
        let result = self.expression(&mut sub, &vars, 0, depth + 1)?;
        sub.end()?;
        self.label(name.to_string(), result)
    }
    fn binary(&mut self, op: &str, l: usize, r: usize) -> Result<usize> {
        let op = match op {
            "+" => Op::Add,
            "-" => Op::Sub,
            "*" => Op::Mul,
            "/" => Op::Div,
            _ => return Err(format!("unknown field operator {op}")),
        };
        self.emit(Instruction::new(op, vec![l, r]))
    }
    fn expression(
        &mut self,
        p: &mut Parser<'_>,
        vars: &Locals,
        min: u8,
        depth: usize,
    ) -> Result<usize> {
        if depth > 48 {
            return Err("field expression nesting exceeds 48".into());
        }
        let mut lhs = if p.eat("(") {
            let v = self.expression(p, vars, 0, depth + 1)?;
            p.expect(")")?;
            v
        } else if p.eat("-") {
            let v = self.expression(p, vars, 3, depth + 1)?;
            self.emit(Instruction::new(Op::Neg, vec![v]))?
        } else if identifier(p.peek()) {
            let key = p.name()?;
            if p.eat("(") {
                self.call(p, vars, key, depth + 1)?
            } else if let Some(&v) = vars.get(key).or_else(|| self.globals.get(key)) {
                v
            } else {
                let v = p
                    .bindings
                    .and_then(|m| m.get(key))
                    .or_else(|| p.vars.get(key))
                    .ok_or_else(|| format!("unknown scalar {key}"))?;
                let index = self.constant(scalar(v)?, Some(key.to_string()))?;
                self.globals.insert(key.to_string(), index);
                index
            }
        } else if p
            .peek()
            .starts_with(|c: char| c.is_ascii_digit() || c == '.')
        {
            self.constant(scalar(&p.expr(3, depth)?)?, None)?
        } else {
            return Err(format!("expected a scalar in field, found '{}'", p.peek()));
        };
        loop {
            let precedence = match p.peek() {
                "+" | "-" => 1,
                "*" | "/" => 2,
                _ => break,
            };
            if precedence < min {
                break;
            }
            let op = p.next()?;
            let rhs = self.expression(p, vars, precedence + 1, depth + 1)?;
            lhs = self.binary(op, lhs, rhs)?;
        }
        Ok(lhs)
    }
    fn call(
        &mut self,
        p: &mut Parser<'_>,
        vars: &Locals,
        key: &str,
        depth: usize,
    ) -> Result<usize> {
        if let Some(f) = p.components.get(key) {
            let mut args = vec![None; f.params.len()];
            let mut positional = 0;
            let mut named = false;
            while !p.eat(")") {
                let i = if p.tokens.get(1).is_some_and(|s| s == "=") {
                    named = true;
                    let name = p.name()?;
                    p.expect("=")?;
                    f.params
                        .iter()
                        .position(|k| k == name)
                        .ok_or_else(|| format!("unknown argument {name} to {key}"))?
                } else {
                    if named {
                        return Err("positional argument after keyword".into());
                    }
                    positional += 1;
                    positional - 1
                };
                let arg = args
                    .get_mut(i)
                    .ok_or_else(|| format!("too many arguments to {key}"))?;
                if arg.is_some() {
                    return Err(format!("duplicate argument {} to {key}", f.params[i]));
                }
                *arg = Some(self.expression(p, vars, 0, depth + 1)?);
                if !p.eat(",") {
                    p.expect(")")?;
                    break;
                }
            }
            return self.function(p, key, &args, depth);
        }
        let mut args = vec![];
        while !p.eat(")") {
            if key == "tube" && args.len() == 3 {
                let table = p.peek().to_string();
                let path = p.expr(0, depth)?;
                p.expect(")")?;
                let mut node = Instruction::new(Op::Tube, args);
                node.path = Some(
                    serde_json::from_value(path)
                        .map_err(|e| format!("tube needs [x,y,z,r] rows: {e}"))?,
                );
                node.name = identifier(&table).then_some(table);
                return self.emit(node);
            }
            args.push(self.expression(p, vars, 0, depth + 1)?);
            if args.len() > 256 {
                return Err("field call exceeds 256 arguments".into());
            }
            if !p.eat(",") {
                p.expect(")")?;
                break;
            }
        }
        let op = serde_json::from_value::<Op>(serde_json::Value::String(key.to_string()))
            .map_err(|_| format!("unknown scalar field operation '{key}'"))?;
        if matches!(op, Op::Min | Op::Max) && args.len() > 2 {
            return args[1..]
                .iter()
                .try_fold(args[0], |s, &v| self.emit(Instruction::new(op, vec![s, v])));
        }
        if matches!(
            op,
            Op::X | Op::Y | Op::Z | Op::Constant | Op::Label | Op::Tube
        ) || args.len() != op.arity()
        {
            return Err(format!(
                "invalid {key} field call. Expected {} arguments",
                op.arity() + usize::from(op == Op::Tube)
            ));
        }
        self.emit(Instruction::new(op, args))
    }
}
