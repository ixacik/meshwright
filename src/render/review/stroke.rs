//! Optional explicit gates for sparse shapes. Measure the actual brush stroke
//! instead of inferring movement from the requested brush displacement.
use super::{Result, Scene};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Stroke {
    part: String,
    stroke: usize,
    #[serde(default)]
    min_displacement: f64,
    min_vertices: Option<usize>,
}

pub(super) fn evaluate(scene: &Scene, rules: &[Stroke]) -> Result<Vec<Value>> {
    let mut keys = BTreeSet::new();
    rules.iter().map(|rule|{
        let count=rule.min_vertices.unwrap_or(1);
        if rule.stroke==0 || rule.part.is_empty() || count==0 || rule.min_displacement<0. ||
           !keys.insert((&rule.part,rule.stroke)) {
            return Err("sculpts require a unique part and 1-based stroke, positive min_vertices and nonnegative min_displacement".into());
        }
        let name=format!("{} · stroke {}",rule.part,rule.stroke);
        let Some(row)=scene.parts.get(&rule.part).and_then(|part|part.stroke_reports(&rule.part).nth(rule.stroke-1)) else{
            return Ok(json!({"name":name,"part":rule.part,"stroke":rule.stroke,"state":"unchecked","ok":null,"reason":"Stroke missing at this detail level"}));
        };
        let moved=row["moved_vertices"].as_u64().unwrap();
        let displacement=row["max_displacement_mm"].as_f64().unwrap();
        let threshold=rule.min_displacement*1000.;
        let ok=moved>=count as u64 && displacement+1e-6>=threshold;
        let mut result=json!({"name":name,"part":rule.part,"stroke":rule.stroke,"source":row["source"],"state":if ok{"passed"}else{"failed"},"ok":ok,"moved_vertices":moved,"min_vertices":count,"max_displacement_mm":displacement,"min_displacement_mm":threshold});
        if !ok {result["reason"]=json!(format!("Moved {moved} vertices, peak {displacement:.3} mm. Requires {count} vertices and {threshold:.3} mm."));}
        Ok(result)
    }).collect()
}
