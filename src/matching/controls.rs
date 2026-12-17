//! Preserve the .mesh source (comments, units and templates included) while
//! changing just the selected literals. JSON controls use RFC 6901 pointers.
use crate::Result;
use serde::Deserialize;
use serde_json::Value;
use std::ops::Range;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Control {
    pub name: String,
    pub min: f64,
    pub max: f64,
}

pub(super) struct Source<'a> {
    text: &'a str,
    json: Option<Value>,
    spans: Vec<Range<usize>>,
    pub units: Vec<&'a str>,
    pub initial: Vec<f64>,
    pub controls: Vec<Control>,
}

impl<'a> Source<'a> {
    pub fn new(text: &'a str, controls: Vec<Control>) -> Result<Self> {
        let json = text
            .trim_start()
            .starts_with('{')
            .then(|| serde_json::from_str::<Value>(text))
            .transpose()
            .map_err(|e| e.to_string())?;
        let mut spans = vec![];
        let mut initial = vec![];
        let mut units = vec![];
        if controls.len() > 32 {
            return Err("E507 select up to 32 controls".into());
        }
        for (i, c) in controls.iter().enumerate() {
            if controls[..i].iter().any(|o| o.name == c.name) {
                return Err(format!("E507 duplicate control '{}'", c.name));
            }
            let (start, unit) = if let Some(value) = &json {
                let initial = value
                    .pointer(&c.name)
                    .and_then(Value::as_f64)
                    .ok_or_else(|| {
                        format!("E507 '{}' must point to a number in the JSON asset", c.name)
                    })?;
                (initial, "")
            } else {
                let err = format!(
                    "E507 '{}' must be a literal assignment like crown = 30mm in the root file",
                    c.name
                );
                let mut offset = 0;
                let mut lines = text.split_inclusive('\n').filter_map(|line| {
                    let start = offset;
                    offset += line.len();
                    let (key, value) = line.split('#').next()?.split_once('=')?;
                    let index = start + key.len() + 1 + value.len() - value.trim_start().len();
                    (key.trim() == c.name).then(|| (index, value.trim()))
                });
                let (index, rhs) = lines.next().ok_or(&err)?;
                if lines.next().is_some()
                    || c.name.is_empty()
                    || !c
                        .name
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    return Err(err);
                }
                let literal = rhs.trim_end_matches(|c: char| c.is_ascii_alphabetic());
                let unit = &rhs[literal.len()..];
                if !matches!(unit, "" | "m" | "cm" | "mm" | "um" | "deg") {
                    return Err(err);
                }
                let start = literal.parse::<f64>().map_err(|_| err)?;
                spans.push(index..index + literal.len());
                (start, unit)
            };
            if !(c.min < c.max && (c.min..=c.max).contains(&start) && (c.max - c.min).is_finite()) {
                return Err(format!(
                    "E507 bounds must bracket {} = {start}{unit} in its original units",
                    c.name
                ));
            }
            initial.push(start);
            units.push(unit);
        }
        Ok(Self {
            text,
            json,
            spans,
            initial,
            units,
            controls,
        })
    }

    pub fn edit(&self, values: &[f64]) -> String {
        if let Some(mut doc) = self.json.clone() {
            for (i, c) in self.controls.iter().enumerate() {
                if values[i] != self.initial[i] {
                    // Exact integer proposals must remain valid for integer fields.
                    *doc.pointer_mut(&c.name).unwrap() =
                        serde_json::from_str(&values[i].to_string()).unwrap();
                }
            }
            return serde_json::to_string_pretty(&doc).unwrap();
        }
        let mut text = self.text.to_string();
        let mut order: Vec<_> = self.spans.iter().enumerate().collect();
        order.sort_by_key(|(_, span)| std::cmp::Reverse(span.start));
        for (i, span) in order {
            if values[i] != self.initial[i] {
                text.replace_range(span.clone(), &values[i].to_string());
            }
        }
        text
    }
}
