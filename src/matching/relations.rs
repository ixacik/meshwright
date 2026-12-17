//! Bounded inverse edits in the moving reference frame of an assembly.
//! Every sample is a complete compiler result. No edits to the live source.
use super::{
    Control, Source,
    experiments::{Study, check_fits, delta, guard, save_sibling},
};
use crate::{CompileCache, Result, Scene};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    controls: Vec<Control>,
    #[serde(default)]
    goals: Vec<Goal>,
    #[serde(default)]
    contracts: Vec<Contract>,
    #[serde(default)]
    protect: Vec<String>,
    iterations: Option<usize>,
}
/// A named conjunction. A trailing * selects a family. Only the leading
/// "$." placeholder in an anchor is substituted, never arbitrary source.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Contract {
    name: String,
    each: Option<String>,
    goals: Vec<Goal>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Relation {
    #[default]
    Equal,
    AtLeast,
    AtMost,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Goal {
    from: String,
    to: String,
    measure: String,
    #[serde(default)]
    relation: Relation,
    target: f64,
    tolerance: f64,
}

impl Contract {
    fn expand(&self, scene: &Scene, remaining: usize) -> Result<Vec<Goal>> {
        let mut out = vec![];
        if self.name.trim().is_empty() || self.goals.is_empty() || self.goals.len() > 64 {
            return Err("give a contract a name and 1..64 goals".into());
        }
        let mut bind = |id: Option<&str>| -> Result<()> {
            for rule in &self.goals {
                if out.len() >= remaining {
                    return Err("too many expanded contract goals".into());
                }
                let mut g = rule.clone();
                let mut bound = false;
                for a in [&mut g.from, &mut g.to] {
                    if let Some(key) = a.strip_prefix("$.") {
                        *a = format!("{}.{}", id.ok_or("$.anchor requires each")?, key);
                        bound = true;
                    }
                }
                if bound != id.is_some() {
                    return Err(format!(
                        "{} needs $.anchor in each repeated goal",
                        self.name
                    ));
                }
                g.validate()?;
                out.push(g);
            }
            Ok(())
        };
        if let Some(selector) = &self.each {
            for id in scene.parts.keys().filter(|id| {
                selector
                    .strip_suffix('*')
                    .map_or(*id == selector, |p| id.starts_with(p))
            }) {
                bind(Some(id))?;
            }
        } else {
            bind(None)?
        }
        if out.is_empty() {
            return Err(format!("no matching parts for contract '{}'", self.name));
        }
        Ok(out)
    }
    pub(crate) fn evaluate(&self, scene: &Scene, remaining: usize) -> Result<Vec<Value>> {
        self.expand(scene,remaining)?.iter().map(|g|{
            let value=g.read(scene)?;
            let ok=g.error(value).abs()<=g.tolerance;
            let position=scene.anchor(&g.to)?.p;
            Ok(json!({"ok":ok,"name":self.name,"from":g.from,"to":g.to,"measure":g.measure,"value":value,
                "target":g.target,"tolerance":g.tolerance,"relation":g.relation,"unit":g.unit(),"error":g.error(value),"position":position}))
        }).collect()
    }
}
pub(super) fn require(contracts: &[Contract], scene: &Scene) -> Result<()> {
    let mut budget = 4096;
    for contract in contracts {
        let goals = contract.expand(scene, budget)?;
        budget -= goals.len();
        for goal in goals {
            let value = goal.read(scene)?;
            if goal.error(value).abs() > goal.tolerance {
                return Err(format!(
                    "contract '{}' failed on {} to {}: {} = {:.5} {}, expected {:?} {} within {}",
                    contract.name,
                    goal.from,
                    goal.to,
                    goal.measure,
                    value,
                    goal.unit(),
                    goal.relation,
                    goal.target,
                    goal.tolerance
                ));
            }
        }
    }
    Ok(())
}

impl Goal {
    fn validate(&self) -> Result<()> {
        if self.tolerance <= 0. || !self.tolerance.is_finite() || !self.target.is_finite() {
            return Err("expected finite target and positive tolerance".into());
        }
        Ok(())
    }
    fn error(&self, value: f64) -> f64 {
        let d = value - self.target;
        match self.relation {
            Relation::Equal => d,
            Relation::AtLeast => d.min(0.),
            Relation::AtMost => d.max(0.),
        }
    }
    fn unit(&self) -> &'static str {
        if self.measure == "angle" { "deg" } else { "mm" }
    }
    fn interval(&self) -> [f64; 2] {
        let lo = self.target - self.tolerance;
        let hi = self.target + self.tolerance;
        match self.relation {
            Relation::Equal => [lo, hi],
            Relation::AtLeast => [lo, f64::INFINITY],
            Relation::AtMost => [f64::NEG_INFINITY, hi],
        }
    }
    fn read(&self, scene: &Scene) -> Result<f64> {
        let a = scene.anchor(&self.from)?;
        let b = scene.anchor(&self.to)?;
        let d = a.q.inverse() * (b.p - a.p) * 1000.;
        let value = match self.measure.as_str() {
            "distance" => d.length(),
            "radial" => d.x.hypot(d.z),
            "x" => d.x,
            "y" => d.y,
            "z" => d.z,
            "angle" => a
                .normal()
                .cross(b.normal())
                .length()
                .atan2(a.normal().dot(b.normal()))
                .to_degrees(),
            _ => {
                return Err(
                    "measure must be distance, radial, x, y, z (mm) or angle (degrees)".into(),
                );
            }
        };
        if !value.is_finite() {
            return Err("invalid measurement".into());
        }
        Ok(value as f64)
    }
}
fn residuals(scene: &Scene, goals: &[Goal]) -> Result<Vec<f64>> {
    goals
        .iter()
        .map(|g| {
            let r = g.error(g.read(scene)?) / g.tolerance;
            if !r.is_finite() || r.abs() > 1e30 {
                return Err("goal out of numeric range".into());
            }
            Ok(r)
        })
        .collect()
}
fn cost(r: &[f64]) -> f64 {
    r.iter().map(|x| x * x).sum()
}
fn passes(r: &[f64]) -> bool {
    r.iter().all(|x| x.abs() <= 1.)
}
impl Study<'_> {
    pub fn solve(&self, plan: Plan, out: Option<&Path>) -> Result<Value> {
        let Plan {
            controls,
            mut goals,
            contracts,
            protect,
            iterations,
        } = plan;
        for contract in &contracts {
            goals.extend(contract.expand(self.scene, 64usize.saturating_sub(goals.len()))?);
        }
        for g in &goals {
            g.validate()?;
        }
        let rounds = iterations.unwrap_or(12);
        if !(1..=16).contains(&controls.len())
            || !(1..=64).contains(&goals.len())
            || !(1..=32).contains(&rounds)
            || goals.iter().any(|g| g.tolerance <= 0.)
        {
            return Err(
                "use 1..16 controls, 1..64 goals with positive tolerance and 1..32 iterations"
                    .into(),
            );
        }
        let mut conflicts = vec![];
        for (i, a) in goals.iter().enumerate() {
            for (j, b) in goals[..i].iter().enumerate() {
                if a.measure != b.measure
                    || !(a.from == b.from && a.to == b.to
                        || matches!(a.measure.as_str(), "distance" | "angle")
                            && a.from == b.to
                            && a.to == b.from)
                {
                    continue;
                }
                let [l, h] = a.interval();
                let [u, v] = b.interval();
                let shortfall = l.max(u) - h.min(v);
                if shortfall > 0. {
                    conflicts.push(json!({"goals":[j,i],"from":a.from,"to":a.to,"measure":a.measure,"shortfall":shortfall,"unit":a.unit()}));
                }
            }
        }
        let text = self.text()?;
        let source = Source::new(&text, controls)?;
        guard(self.scene, self.scene, &protect)?;
        let mut cache = CompileCache::default();
        let mut values = source.initial.clone();
        let mut best = residuals(self.scene, &goals)?;
        let mut attempts = 0;
        let mut invalid = 0;
        let mut last_rejection = None;
        let mut scale = 0.125;
        let mut evaluate = |values: &[f64]| {
            attempts += 1;
            match self
                .trial(&mut cache, &source, values, &protect)
                .and_then(|(a, s)| {
                    check_fits(&a, &s, self.lod)?;
                    residuals(&s, &goals)
                }) {
                Ok(r) => Some(r),
                Err(e) => {
                    invalid += 1;
                    last_rejection = Some(e);
                    None
                }
            }
        };
        // A secant step along each coordinate minimizes the linearized
        // weighted residual. Keep both exploratory probes for discontinuities.
        let steps = if conflicts.is_empty() { rounds } else { 0 };
        'search: for _ in 0..steps {
            let mut improved = false;
            for (i, c) in source.controls.iter().enumerate() {
                if passes(&best) {
                    break 'search;
                }
                let start = values[i];
                let mut choice = start;
                let mut winner = best.clone();
                let mut estimate = None;
                for sign in [1., -1.] {
                    values[i] = (start + sign * scale * (c.max - c.min)).clamp(c.min, c.max);
                    if values[i] == start {
                        continue;
                    }
                    if let Some(r) = evaluate(&values) {
                        let diff = r.iter().zip(&best).map(|(x, y)| x - y).collect::<Vec<_>>();
                        let slope = cost(&diff);
                        if slope > 1e-18 && estimate.is_none() {
                            let dot = best.iter().zip(&diff).map(|(a, b)| a * b).sum::<f64>();
                            estimate = Some(
                                (start - (values[i] - start) * (dot / slope)).clamp(c.min, c.max),
                            );
                        }
                        if cost(&r) < cost(&winner) || passes(&r) {
                            choice = values[i];
                            winner = r;
                        }
                        if passes(&winner) {
                            break;
                        }
                    }
                }
                if !passes(&winner)
                    && let Some(v) = estimate
                    && v.is_finite()
                    && v != start
                    && v != choice
                {
                    values[i] = v;
                    if let Some(r) = evaluate(&values)
                        && (cost(&r) < cost(&winner) || passes(&r))
                    {
                        choice = v;
                        winner = r;
                    }
                }
                improved |= choice != start;
                values[i] = choice;
                best = winner;
            }
            scale *= if improved { 0.75 } else { 0.5 };
        }
        let (asset, scene) = self.trial(&mut cache, &source, &values, &protect)?;
        let fits = check_fits(&asset, &scene, self.lod);
        let contract_error = require(&contracts, &scene).err();
        let solved = conflicts.is_empty()
            && passes(&residuals(&scene, &goals)?)
            && fits.is_ok()
            && contract_error.is_none();
        let results=goals.iter().map(|g|{
            let after=g.read(&scene)?;
            Ok(json!({"from":g.from,"to":g.to,"measure":g.measure,"relation":g.relation,"unit":g.unit(),"target":g.target,"initial":g.read(self.scene)?,"value":after,"error":g.error(after),"tolerance":g.tolerance,"met":g.error(after).abs()<=g.tolerance}))
        }).collect::<Result<Vec<_>>>()?;
        let edits=source.controls.iter().enumerate().map(|(i,c)|json!({"name":c.name,"unit":source.units[i],"initial":source.initial[i],"value":values[i],"at_limit":values[i]==c.min ||values[i]==c.max})).collect::<Vec<_>>();
        let output = out.filter(|_| solved);
        if let Some(path) = output {
            save_sibling(self.file, path, &source.edit(&values))?;
        }
        Ok(
            json!({"ok":solved,"contract_error":contract_error,"conflict_count":conflicts.len(),"conflicts":&conflicts[..conflicts.len().min(8)],"fit_error":fits.err(),"goals":results,"controls":edits,"protected":protect,"changed":delta(self.scene,&scene),"trials":attempts,"invalid_trials":invalid,"last_invalid":last_rejection,"warnings":scene.warnings,"output":output}),
        )
    }
}
