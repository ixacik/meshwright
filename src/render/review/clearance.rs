//! Group-to-group crossing tests. Broad phase per part followed by a cached,
//! lazily built triangle hierarchy for parts with overlapping bounds.
use super::{Plan, geometry::Audit};
use crate::{Instance, Result, Scene, contact::Node};
use glam::{DVec3, Vec3};
use serde::Deserialize;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Group {
    name: String,
    parts: Vec<String>,
    against: Vec<String>,
    #[serde(default)]
    exclude: Vec<[String; 2]>,
    #[serde(default = "epsilon")]
    tolerance: f64,
}
fn epsilon() -> f64 {
    0.00005
}

fn glob(p: &str, name: &str) -> bool {
    let Some((head, tail)) = p.split_once('*') else {
        return name == p;
    };
    let Some((middle, end)) = tail.rsplit_once('*') else {
        return name.strip_prefix(head).is_some_and(|s| s.ends_with(tail));
    };
    let Some(mut text) = name.strip_prefix(head).and_then(|s| s.strip_suffix(end)) else {
        return false;
    };
    for term in middle.split('*') {
        let Some((_, rest)) = text.split_once(term) else {
            return false;
        };
        text = rest;
    }
    true
}

pub(super) fn select<'a>(scene: &'a Scene, patterns: &[String]) -> Result<BTreeSet<&'a str>> {
    if patterns.is_empty() {
        return Err("review needs nonempty selector lists".into());
    }
    let mut ids = BTreeSet::new();
    for p in patterns {
        let mut matches = scene.parts.keys().filter(|name| glob(p, name)).peekable();
        if matches.peek().is_none() {
            return Err(format!(
                "unmatched clearance group selector '{p}' at this LOD"
            ));
        }
        ids.extend(matches.map(String::as_str));
    }
    Ok(ids)
}

pub(super) struct Tree {
    node: Node,
    tris: Vec<(usize, [Vec3; 3])>,
}

impl Tree {
    pub(super) fn hit(&self, b: &Self) -> Option<DVec3> {
        self.cross(&self.node, b, &b.node, epsilon()).map(|x| x.2)
    }
    pub(super) fn new(part: &Instance) -> Self {
        let mut tris: Vec<_> = part
            .mesh
            .triangles
            .iter()
            .enumerate()
            .map(|(i, t)| (i, t.map(|v| part.frame.point(part.mesh.points[v]))))
            .collect();
        Self {
            node: Node::new(&mut tris, 0, |t| t.1),
            tris,
        }
    }
    fn cross(&self, a: &Node, other: &Self, b: &Node, eps: f64) -> Option<(usize, usize, DVec3)> {
        if (a.lo - b.hi).max(b.lo - a.hi).max_element() > 0. {
            return None;
        }
        if let Some(children) = &a.split
            && a.range.len() >= b.range.len()
        {
            return children
                .iter()
                .find_map(|child| self.cross(child, other, b, eps));
        }
        if let Some(children) = &b.split {
            return children
                .iter()
                .find_map(|child| self.cross(a, other, child, eps));
        }
        for &(i, u) in &self.tris[a.range.clone()] {
            for &(j, v) in &other.tris[b.range.clone()] {
                if let Some(point) = crossing(u.map(DVec3::from), v.map(DVec3::from), eps) {
                    return Some((i, j, point));
                }
            }
        }
        None
    }
}

// Both triangles must straddle the other plane beyond tolerance. Clip the
// resulting line intervals against each other, keeping a real witness point.
fn crossing(a: [DVec3; 3], b: [DVec3; 3], eps: f64) -> Option<DVec3> {
    let normal = |[x, y, z]: [DVec3; 3]| (y - x).cross(z - x).try_normalize();
    let (na, nb) = (normal(a)?, normal(b)?);
    let direction = na.cross(nb).try_normalize()?;
    let cut = |t: [DVec3; 3], n: DVec3, p: DVec3| {
        let d = t.map(|q| n.dot(q - p));
        if !d.iter().any(|&v| v > eps) || !d.iter().any(|&v| v < -eps) {
            return None;
        }
        let mut ends = [DVec3::ZERO; 2];
        let mut k = 0;
        for i in 0..3 {
            let j = (i + 1) % 3;
            if (d[i] < 0.) != (d[j] < 0.) {
                ends[k] = t[i].lerp(t[j], d[i] / (d[i] - d[j]));
                k += 1;
            }
        }
        ends.sort_by(|x, y| x.dot(direction).total_cmp(&y.dot(direction)));
        Some(ends)
    };
    let [u, v] = cut(a, nb, b[0])?;
    let [s, t] = cut(b, na, a[0])?;
    let low = (s - u).dot(direction).max(0.);
    let high = (t - u).dot(direction).min((v - u).dot(direction));
    (high - low > eps).then(|| u + direction * ((low + high) * 0.5))
}

type Crossing = Option<(usize, usize, DVec3)>;
type Pair = (String, String, u64);

/// Retain exact narrow-phase results only. Weak mesh handles ensure a reused
/// address after a rebuild can never masquerade as an unchanged part.
#[derive(Default)]
pub struct ClearanceCache {
    members: BTreeMap<String, (std::sync::Weak<crate::Mesh>, crate::Frame)>,
    pairs: BTreeMap<Pair, Crossing>,
    pub reused: usize,
}
impl ClearanceCache {
    fn begin(&mut self, scene: &Scene) {
        self.reused = 0;
        self.members.retain(|id, (mesh, f)| {
            scene.parts.get(id).is_some_and(|p| {
                f.p == p.frame.p
                    && f.q == p.frame.q
                    && mesh.ptr_eq(&std::sync::Arc::downgrade(&p.mesh))
            })
        });
        self.pairs
            .retain(|(a, b, _), _| self.members.contains_key(a) && self.members.contains_key(b));
        for (id, p) in &scene.parts {
            self.members
                .insert(id.clone(), (std::sync::Arc::downgrade(&p.mesh), p.frame));
        }
    }
}

pub(super) fn evaluate(
    scene: &Scene,
    plan: &Plan,
    result: &mut Audit,
    mut cache: Option<&mut ClearanceCache>,
) -> Result<()> {
    if let Some(c) = cache.as_deref_mut() {
        c.begin(scene);
    }
    if plan.clearance_groups.is_empty() {
        return Ok(());
    }
    let mut trees = BTreeMap::new();
    let mut bounds = BTreeMap::new();
    let mut names = BTreeSet::new();
    for group in &plan.clearance_groups {
        if group.name.is_empty()
            || !names.insert(&group.name)
            || !group.tolerance.is_finite()
            || group.tolerance < 0.
        {
            return Err(
                "give clearance groups unique names and finite nonnegative tolerances".into(),
            );
        }
        let left = select(scene, &group.parts)?;
        let right = select(scene, &group.against)?;
        let mut excluded = BTreeSet::new();
        for [a, b] in &group.exclude {
            let (a, b) = (a.as_str(), b.as_str());
            if a == b
                || !(left.contains(a) && right.contains(b) || left.contains(b) && right.contains(a))
                || !excluded.insert((a.min(b), a.max(b)))
            {
                return Err(format!(
                    "{} exclusion needs a unique exact pair across the selected groups: {a}, {b}",
                    group.name
                ));
            }
        }
        let (mut tested, mut nearby, mut failed) = (0, 0, 0);
        for &a in &left {
            let [lo, hi] = *bounds.entry(a).or_insert_with(|| scene.parts[a].bounds());
            for &b in &right {
                if a == b
                    || (a > b && left.contains(b) && right.contains(a))
                    || excluded.contains(&(a.min(b), a.max(b)))
                {
                    continue;
                }
                tested += 1;
                let [min, max] = *bounds.entry(b).or_insert_with(|| scene.parts[b].bounds());
                if (lo - max).max(min - hi).max_element() > 0. {
                    continue;
                }
                nearby += 1;
                let mut measure = || {
                    trees.entry(a).or_insert_with(|| Tree::new(&scene.parts[a]));
                    trees.entry(b).or_insert_with(|| Tree::new(&scene.parts[b]));
                    let (x, y) = (&trees[a], &trees[b]);
                    x.cross(&x.node, y, &y.node, group.tolerance)
                };
                let hit = if let Some(c) = cache.as_deref_mut() {
                    let key = (a.to_owned(), b.to_owned(), group.tolerance.to_bits());
                    if let Some(previous) = c.pairs.get(&key) {
                        c.reused += 1;
                        *previous
                    } else {
                        let found = measure();
                        if c.pairs.len() < 65536 {
                            c.pairs.insert(key, found);
                        }
                        found
                    }
                } else {
                    measure()
                };
                if let Some((i, j, point)) = hit {
                    failed += 1;
                    let check = json!({"ok":false,"group":group.name,"parts":[a,b],"triangles":[i,j],"position":point,"tolerance_mm":group.tolerance*1000.});
                    result.push((scene,plan),"surface_crossing",a,Some(b),check.clone(),
                        "The surfaces cross transversely. Inspect the marked triangles and trim the feature against its host.");
                    result.check("surface_crossing", check);
                }
            }
        }
        if tested == 0 {
            return Err(format!("{} has no remaining pairs to test", group.name));
        }
        result.checks.push(json!({"kind":"clearance_group","name":group.name,"ok":failed==0,"tested":tested,"overlapping_bounds":nearby,"excluded":excluded.len(),"failed":failed}));
    }
    Ok(())
}
