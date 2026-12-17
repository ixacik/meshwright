//! Live-only memoization of expensive pure numerical expressions. Scope is
//! one worker and one previous successful revision. Includes are still read,
//! and part construction, fit, provenance and validation always run again.
use super::{Parser, Result, Value, identifier};
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

#[derive(Default)]
pub struct EvaluationCache {
    entries: HashMap<u64, Rc<Entry>>,
    hits: usize,
    retained: usize,
}
struct Entry {
    samples: Option<super::provenance::Samples>,
    result: Value,
    calls: usize,
    values: usize,
    units: usize,
    query_points: usize,
}
impl EvaluationCache {
    pub(super) fn snapshot(&self) -> Self {
        Self {
            entries: self.entries.clone(),
            ..Default::default()
        }
    }
    pub fn hits(&self) -> usize {
        self.hits
    }
    fn remember(&mut self, key: u64, entry: Rc<Entry>) {
        if self.retained + entry.units <= 2_000_000
            && self.entries.len() < 2048
            && !self.entries.contains_key(&key)
        {
            self.retained += entry.units;
            self.entries.insert(key, entry);
        }
    }
}
#[derive(Default)]
pub(super) struct Pass {
    pub previous: EvaluationCache,
    pub next: RefCell<EvaluationCache>,
}

// Walk functions as well as direct identifiers. This deliberately includes
// possibly shadowed globals: extra misses are safe, stale geometry is not.
fn key(p: &Parser<'_>, name: &str, depth: usize) -> Option<(u64, usize)> {
    let mut level = 0usize;
    let last = p.tokens.iter().position(|t| {
        if t == "(" {
            level += 1
        }
        if t == ")" {
            level = level.saturating_sub(1)
        }
        level == 0
    })? + 1;
    let mut hash = DefaultHasher::new();
    (
        name,
        depth,
        p.functions.surface.is_some(),
        &p.tokens[..last],
    )
        .hash(&mut hash);
    let mut seen = BTreeSet::new();
    let mut pending = vec![&p.tokens[..last]];
    if let Some(f) = p.components.get(name) {
        (f.value, &f.params, &f.body, &f.locals).hash(&mut hash);
        for pair in &f.defaults {
            pair.hash(&mut hash);
        }
        pending.push(&f.body);
        pending.extend(f.locals.iter().map(|l| l.tokens.as_slice()));
    }
    while let Some(body) = pending.pop() {
        for t in body {
            if !identifier(t) || !seen.insert(t.as_str()) {
                continue;
            }
            t.hash(&mut hash);
            p.vars.get(t).hash(&mut hash);
            if let Some(f) = p.components.get(t) {
                (f.value, &f.params, &f.body, &f.locals).hash(&mut hash);
                for pair in &f.defaults {
                    pair.hash(&mut hash);
                }
                pending.push(&f.body);
                pending.extend(f.locals.iter().map(|l| l.tokens.as_slice()));
            } else {
                false.hash(&mut hash);
            }
        }
    }
    Some((hash.finish(), last))
}
fn cost(v: &Value) -> usize {
    match v {
        Value::Array(a) => 1 + a.iter().map(cost).sum::<usize>(),
        Value::Object(a) => 1 + a.values().map(cost).sum::<usize>(),
        Value::String(s) => 1 + s.len() / 16,
        _ => 1,
    }
}
impl Parser<'_> {
    pub(super) fn cached_call(&mut self, name: &str, depth: usize) -> Result<Value> {
        let budget = self.functions;
        let Some(pass) = &budget.live else {
            return self.eval_call(name, depth);
        };
        let Some((key, n)) = key(self, name, depth) else {
            return self.eval_call(name, depth);
        };
        let queries = budget.query_points.get();
        let (calls, values) = (budget.calls.get(), budget.values.get());
        if let Some(entry) = pass.previous.entries.get(&key)
            && calls + entry.calls <= 2_097_152
            && values + entry.values <= 8_388_608
        {
            budget.query(entry.query_points)?;
            budget.calls.set(calls + entry.calls);
            budget.values.set(values + entry.values);
            self.tokens = &self.tokens[n..];
            let mut next = pass.next.borrow_mut();
            next.hits += 1;
            next.remember(key, entry.clone());
            if let (Some(slot), Some(samples)) = (&budget.surface, &entry.samples) {
                slot.replace(Some(samples.clone()));
            }
            return Ok(entry.result.clone());
        }
        let result = self.eval_call(name, depth)?;
        let units = cost(&result);
        if units <= 2_000_000 {
            pass.next.borrow_mut().remember(
                key,
                Rc::new(Entry {
                    samples: budget
                        .surface
                        .as_ref()
                        .filter(|_| name == "parametric")
                        .and_then(|slot| slot.borrow().clone()),
                    result: result.clone(),
                    query_points: budget.query_points.get() - queries,
                    calls: budget.calls.get() - calls,
                    values: budget.values.get() - values,
                    units,
                }),
            );
        }
        Ok(result)
    }
}
