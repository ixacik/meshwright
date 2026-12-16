//! Memoize small pure functions and deserialized station columns only during
//! one sample run. No entry may outlive that run's immutable lexical environment.
use super::{Result, Value};
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Default)]
pub(in crate::language) struct Cache {
    active: RefCell<Option<Run>>,
}
type Points = Vec<(f64, f64)>;
#[derive(Default)]
struct Run {
    columns: HashMap<(usize, usize), Points>,
    calls: HashMap<Key, Value>,
}

// A template and its ordered parameter values fully identify a call during a
// run. Referenced objects live in immutable maps for this scope. Keys use object
// addresses solely for identity and are never converted back to pointers.
#[derive(Copy, Clone, PartialEq, Eq, Hash)]
pub(in crate::language) struct Key {
    template: usize,
    floats: u8,
    bits: [u64; 4],
}
impl Key {
    pub(in crate::language) fn new(
        function: &super::super::Template,
        args: super::super::Bindings<'_>,
    ) -> Option<Self> {
        if function.params.len() > 4 || function.body.len() < 8 {
            return None;
        }
        let mut key = Key {
            template: std::ptr::from_ref(function).addr(),
            floats: 0,
            bits: [0; 4],
        };
        for (i, name) in function.params.iter().enumerate() {
            let x = args.get(name)?;
            key.bits[i] = x.as_f64()?.to_bits();
            if x.is_f64() {
                key.floats |= 1 << i
            }
        }
        Some(key)
    }
}
impl Cache {
    pub(super) fn sampling<F: FnOnce() -> Result<Value>>(&self, run: F) -> Result<Value> {
        if self.active.borrow().is_some() {
            return run();
        }
        self.active.replace(Some(Run::default()));
        let result = run();
        self.active.take();
        result
    }
    pub(in crate::language) fn lookup(&self, key: Key) -> Option<Value> {
        self.active.borrow().as_ref()?.calls.get(&key).cloned()
    }
    pub(in crate::language) fn remember(&self, key: Key, v: &Value) {
        if v.is_number()
            && let Some(cache) = self.active.borrow_mut().as_mut()
            && cache.calls.len() < 8192
        {
            cache.calls.insert(key, v.clone());
        }
    }
    pub(super) fn station(
        &self,
        rows: &Value,
        column: usize,
        x: f64,
        cubic: bool,
    ) -> Result<Value> {
        if let Some(cache) = self.active.borrow_mut().as_mut() {
            let key = (std::ptr::from_ref(rows).addr(), column);
            if let Some(points) = cache.columns.get(&key) {
                return super::interpolate(points, x, cubic);
            }
            if cache.columns.len() < 64 {
                let points = super::stations(rows, column)?;
                let result = super::interpolate(&points, x, cubic);
                cache.columns.insert(key, points);
                return result;
            }
        }
        super::interpolate(&super::stations(rows, column)?, x, cubic)
    }
}
