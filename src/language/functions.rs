//! Pure function blocks. Each invocation sees an isolated parameter frame.
//! The return expression shares the same ordinary expression parser as a
//! one-line function. Local values count against the same expansion budget.
use super::*;

#[derive(Hash)]
pub(super) struct Local {
    pub tokens: Vec<String>,
    pub(super) key: String,
    pub(super) op: Option<String>,
    pub(super) line: usize,
}

impl Module {
    pub(super) fn function(&mut self, line: &Line, body: &[Line]) -> Result<()> {
        let mut p = self.parser(&line.tokens);
        p.expect("fn")?;
        let name = p.name()?.to_owned();
        p.expect("(")?;
        let (params, defaults) = p.params()?;
        p.expect(":")?;
        p.end()?;
        if body.len() > 257 {
            return Err("function block allows at most 256 local assignments".into());
        }
        let mut locals = vec![];
        for (i, stmt) in body.iter().enumerate() {
            if stmt.indent != body[0].indent {
                return Err(format!(
                    "line {}: inconsistent function indentation",
                    stmt.number
                ));
            }
            let mut p = self.parser(&stmt.tokens);
            if i + 1 == body.len() {
                if !p.eat("return") || p.tokens.is_empty() {
                    return Err(format!(
                        "line {}: end the function with return and an expression",
                        stmt.number
                    ));
                }
                let expr = p.tokens.to_vec();
                if !self.names.insert(name.clone()) {
                    return Err(format!("duplicate name {name}"));
                }
                self.components.insert(
                    name,
                    Template {
                        value: true,
                        params,
                        defaults,
                        body: expr,
                        locals,
                    },
                );
                return Ok(());
            }
            let key = p.name()?;
            let op = if matches!(p.peek(), "+" | "-" | "*" | "/") {
                Some(p.next()?.to_owned())
            } else {
                None
            };
            if key == "return"
                || !p.eat("=")
                || p.tokens.is_empty()
                || matches!(key, "true" | "false")
            {
                return Err(format!(
                    "line {}: expected a local assignment before the final return",
                    stmt.number
                ));
            }
            locals.push(Local {
                key: key.to_owned(),
                op,
                tokens: p.tokens.to_vec(),
                line: stmt.number,
            });
        }
        Err("empty function block".into())
    }
}

pub(super) fn evaluate(
    caller: &Parser<'_>,
    name: &str,
    function: &Template,
    args: Bindings<'_>,
    depth: usize,
) -> Result<Value> {
    let run = |bindings: Bindings<'_>, tokens: &[String]| {
        let mut body = Parser {
            vars: caller.vars,
            components: caller.components,
            functions: caller.functions,
            bindings: Some(bindings),
            calls: caller.calls + 1,
            tokens,
        };
        let value = body.expr(0, depth + 1)?;
        body.end()?;
        Ok::<_, String>(value)
    };
    if function.locals.is_empty() {
        return run(args, &function.body);
    }
    let mut frame = Args::new();
    for local in &function.locals {
        let value = run(Bindings::Locals(&frame, &args), &local.tokens)
            .and_then(|v| {
                if let Some(op) = &local.op {
                    let old = Bindings::Locals(&frame, &args)
                        .get(&local.key)
                        .ok_or("compound assignment requires a parameter or previous local")?;
                    math::binary(old, op, &v)
                } else {
                    Ok(v)
                }
            })
            .map_err(|e| format!("line {} ({}): {e}", local.line, local.key))?;
        caller.functions.charge(&value, name)?;
        frame.insert(local.key.clone(), value);
    }
    run(Bindings::Locals(&frame, &args), &function.body)
}
