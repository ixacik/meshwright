//! Named seam measurements. Compare the union of both edges' breakpoints
//! in authored skin coordinates. Never infer full coverage from a few hits.
use super::{Side, angle};
use crate::{Instance, Result, Scene, bridge::Continuity};
use glam::{Vec2, Vec3};
use serde_json::{Value, json};

const EPS: f32 = 0.00005;

#[derive(Clone)]
pub(crate) struct Joint {
    pub a: String,
    pub b: String,
    pub target: Continuity,
    pub reverse: bool,
    pub gap: f32,
    tolerance: f32,
    pub span: [f32; 2],
    pub sharp: bool,
    base: Option<Value>,
    pub limits: Option<(bool, f32, f32)>,
}

impl Joint {
    pub fn new(a: String, b: String, target: Continuity) -> Self {
        Self {
            a,
            b,
            target,
            reverse: false,
            gap: 0.,
            tolerance: EPS,
            span: [0., 1.],
            sharp: false,
            base: None,
            limits: None,
        }
    }
    pub(crate) fn sample_base(&mut self, asset: &crate::spec::Asset) {
        let at = |reference: &str, t: f32| {
            let (id, side) = reference.split_once('.')?;
            let part = asset
                .parts
                .iter()
                .find(|p| p.id == id.split('[').next().unwrap())?;
            let crate::spec::Form::Patch(patch) = &part.form else {
                return None;
            };
            let (uv, axis) = match side {
                "left" => (Vec2::new(0., t), 0),
                "right" => (Vec2::new(1., t), 0),
                "front" => (Vec2::new(t, 0.), 1),
                "rear" => (Vec2::new(t, 1.), 1),
                _ => return None,
            };
            crate::patch::base_curvature(patch, uv, axis)
        };
        let [lo, hi] = self.span;
        let mut count = 0;
        let mut worst = None;
        let mut delta = 0.;
        for i in 0..=16 {
            let t = lo + (hi - lo) * i as f32 / 16.;
            if let (Some(a), Some(b)) = (
                at(&self.a, t),
                at(&self.b, if self.reverse { 1. - t } else { t }),
            ) {
                count += 1;
                if worst.is_none() || (a - b).abs() > delta {
                    delta = (a - b).abs();
                    worst = Some(t);
                }
            }
        }
        if count > 0 {
            self.base = Some(
                json!({"method":"analytic derivatives before sculpt and join","samples":count,
                "max_cross_curvature_delta_per_m":delta,"worst_t":worst}),
            );
        }
    }
    pub(crate) fn verify(&self, seam: &Value) -> Result<Option<String>> {
        let Some((enforce, angle, curvature)) = self.limits else {
            return Ok(None);
        };
        if seam["status"] != "complete" {
            if enforce {
                require_seam(seam)?;
            }
            return Ok(None);
        }
        let check = &seam["continuity_check"];
        if check["passed"] == true {
            return Ok(None);
        }
        let residual = if let Some(note) = check["note"].as_str() {
            note.to_owned()
        } else if check["max_tangent_angle_deg"].as_f64().unwrap_or(0.) > f64::from(angle) {
            format!(
                "tangent mismatch {:.4}° at t={} exceeds {angle}°",
                check["max_tangent_angle_deg"].as_f64().unwrap_or_default(),
                check["worst_tangent_t"]
            )
        } else if check["max_normal_angle_deg"].as_f64().unwrap_or(0.) > f64::from(angle) {
            format!(
                "normal mismatch {:.4}° exceeds {angle}°",
                check["max_normal_angle_deg"].as_f64().unwrap_or_default()
            )
        } else {
            format!(
                "curvature mismatch {:.4}/m at t={} exceeds {curvature}/m",
                check["max_bend_delta_per_m"].as_f64().unwrap_or_default(),
                check["worst_bend_t"]
            )
        };
        let msg = format!(
            "{} to {} misses {} after tessellation. {residual}. Increase cross resolution or adjust the guides near the seam",
            self.a,
            self.b,
            seam["target"].as_str().unwrap_or("continuity")
        );
        if enforce {
            return Err(format!("E405 {msg}"));
        }
        Ok(Some(format!("W405 {msg}")))
    }

    // Work on assembled positions, independently of copied shading normals.
    // The join solver explicitly pairs transverse sections, so this tests
    // the same directions it constrains, including any downstream changes.
    fn continuity_check(&self, scene: &Scene, closed: bool, shading_angle: f32) -> Result<Value> {
        let Some((enforce, max_angle, max_bend)) = self.limits else {
            return Ok(Value::Null);
        };
        if self.sharp || self.gap > 0. || self.target == Continuity::G0 {
            return Ok(json!({"enforced":enforce,"passed":closed,"order":"G0"}));
        }
        let sections = |name| -> Result<Vec<_>> {
            Ok(crate::bridge::edge(scene, name, false)?
                .into_iter()
                .filter(|s| s.t >= self.span[0] && s.t <= self.span[1])
                .collect())
        };
        let a = sections(&self.a)?;
        let b = sections(&self.b)?;
        if a.len() < 2 || a.len() != b.len() {
            return Err("unmatched final edge stations".into());
        }
        let mut turn = 0f32;
        let mut bend = 0f32;
        let mut worst_turn = None;
        let mut worst_bend = None;
        for (x, y) in a.iter().zip(&b) {
            if x.t != y.t
                || !x.second_chord
                || !y.second_chord
                || !x.dir.is_normalized()
                || !y.dir.is_normalized()
                || !x.curvature.is_finite()
                || !y.curvature.is_finite()
            {
                return Err(format!(
                    "need two valid cross chords on both sides at t={:.5}",
                    x.t
                ));
            }
            let theta = angle(x.dir, -y.dir);
            let delta = x.curvature.distance(y.curvature);
            if theta > turn {
                turn = theta;
                worst_turn = Some(x.t);
            }
            if delta > bend {
                bend = delta;
                worst_bend = Some(x.t);
            }
        }
        let passed = closed
            && turn.max(shading_angle) <= max_angle
            && (self.target != Continuity::G2 || bend <= max_bend);
        Ok(
            json!({"enforced":enforce,"passed":passed,"order":self.target,
            "samples":a.len(),"max_tangent_angle_deg":turn,"max_normal_angle_deg":shading_angle,
            "angle_limit_deg":max_angle,"worst_tangent_t":worst_turn,
            "max_bend_delta_per_m":bend,"bend_limit_per_m":max_bend,"worst_bend_t":worst_bend}),
        )
    }

    fn between(&self, a: &str, b: &str) -> bool {
        let id = |s: &String, name: &str| s.split_once('.').is_some_and(|(x, _)| x == name);
        (id(&self.a, a) && id(&self.b, b)) || (id(&self.a, b) && id(&self.b, a))
    }
}

struct Edge {
    t: [f32; 2],
    p: [Vec3; 2],
    n: [Vec3; 2],
    curvature: f32,
    facet: Vec3,
}
impl Edge {
    fn at(&self, t: f32) -> (Vec3, Vec3) {
        let s = ((t - self.t[0]) / (self.t[1] - self.t[0])).clamp(0., 1.);
        (
            self.p[0].lerp(self.p[1], s),
            self.n[0].lerp(self.n[1], s).normalize_or_zero(),
        )
    }
}

fn edges(part: &Instance, side: &str, reverse: bool) -> Result<Vec<Edge>> {
    let (axis, bound) = match side {
        "left" => (0, 0.),
        "right" => (0, 1.),
        "front" => (1, 0.),
        "rear" => (1, 1.),
        _ => {
            return Err(format!(
                "E402 unknown edge '{side}'. Select front, rear, left or right"
            ));
        }
    };
    let mut list = vec![];
    for &(i, uv) in &part.mesh.skin {
        for k in 0..3 {
            let j = (k + 1) % 3;
            if uv[k][axis] != bound || uv[j][axis] != bound {
                continue;
            }
            let [u, v] = [k, j].map(|idx| {
                let t = uv[idx][1 - axis];
                if reverse { 1. - t } else { t }
            });
            if u == v {
                continue;
            }
            let mut s = Side::new(part, i, k);
            let mut n = [k, j].map(|idx| part.frame.q * part.mesh.normals[i][idx]);
            if u > v {
                s.edge.reverse();
                n.reverse();
            }
            let [a, b, c] = super::points(&part.mesh, i);
            list.push(Edge {
                facet: part.frame.q * (b - a).cross(c - a).normalize(),
                t: [u.min(v), u.max(v)],
                p: s.edge,
                n,
                curvature: s.curvature,
            });
        }
    }
    list.sort_unstable_by(|a, b| a.t[0].total_cmp(&b.t[0]));
    Ok(list)
}

fn find(list: &[Edge], t: f32) -> Option<&Edge> {
    let i = list.partition_point(|e| e.t[1] <= t);
    list.get(i).filter(|e| e.t[0] <= t)
}

fn measure(scene: &Scene, j: &Joint) -> Result<Value> {
    let lookup = |key: &str, reverse| {
        let (part, edge) = key.split_once('.').ok_or("E402 use part.edge for a seam")?;
        let p = scene
            .parts
            .get(part)
            .ok_or_else(|| format!("E402 unknown seam part '{part}'"))?;
        Ok::<_, String>((part.to_owned(), edges(p, edge, reverse)?))
    };
    let (part, a) = lookup(&j.a, false)?;
    let (other, b) = lookup(&j.b, j.reverse)?;
    let [start, end] = j.span;
    let mut knots = vec![start, end];
    knots.extend(
        a.iter()
            .chain(&b)
            .flat_map(|e| e.t)
            .filter(|&t| t > start && t < end),
    );
    knots.sort_unstable_by(f32::total_cmp);
    knots.dedup_by(|a, b| (*a - *b).abs() < 1e-7);
    let mut unmatched = Vec::<[f32; 2]>::new();
    let mut length = 0f64;
    let mut expected = 0f64;
    let mut matched = 0;
    let mut sampled = 0;
    let (mut gap, mut turn, mut delta, mut residual) = (0f32, 0f32, 0f32, 0f32);
    let mut min_gap = f32::INFINITY;
    let mut facet = 0f32;
    let mut worst_gap = None;
    let mut worst_turn = None;
    let mut worst_normal_t = None;
    let mut worst_residual = None;
    for pair in knots.windows(2) {
        let (u, v) = (pair[0], pair[1]);
        let mid = (u + v) * 0.5;
        let (x, y) = (find(&a, mid), find(&b, mid));
        let distance = |e: &Edge| f64::from(e.at(u).0.distance(e.at(v).0));
        let len = x.or(y).map_or(0., distance);
        expected += len;
        if let (Some(x), Some(y)) = (x, y) {
            sampled += 1;
            facet = facet.max(angle(x.facet, y.facet));
            let mut good = true;
            // The difference between paired points varies linearly over this
            // interval. Check its minimum norm too: the two edges may cross
            // between an endpoint and the midpoint while each sample passes.
            let offset = x.at(u).0 - y.at(u).0;
            let slope = x.at(v).0 - y.at(v).0 - offset;
            let closest = if slope.length_squared() > 0. {
                u + (v - u) * (-offset.dot(slope) / slope.length_squared()).clamp(0., 1.)
            } else {
                u
            };
            for t in [u, mid, v, closest] {
                let (p, n) = x.at(t);
                let (q, m) = y.at(t);
                let d = p.distance(q);
                min_gap = min_gap.min(d);
                let diff = (d - j.gap).abs();
                let theta = angle(n, m);
                if worst_gap.is_none() || d > gap {
                    gap = d;
                    worst_gap = Some(p);
                }
                if worst_residual.is_none() || diff > residual {
                    residual = diff;
                    worst_residual = Some(p);
                }
                if worst_turn.is_none() || theta > turn {
                    turn = theta;
                    worst_turn = Some(p);
                    worst_normal_t = Some(t);
                }
                good &= diff <= j.tolerance;
            }
            delta = delta.max((x.curvature - y.curvature).abs());
            if good {
                matched += 1;
                length += len;
                continue;
            }
        }
        if let Some(last) = unmatched.last_mut()
            && last[1] == u
        {
            last[1] = v;
        } else {
            unmatched.push([u, v]);
        }
    }
    let status = if sampled == 0 {
        "unmeasured"
    } else if matched == 0 {
        "detached"
    } else if !unmatched.is_empty() {
        "partial"
    } else {
        "complete"
    };
    let measured = sampled > 0;
    Ok(json!({
        "method":"sampled skin edges","part":part,"other":other,"from":j.a,"to":j.b,
        "target":j.target,"sharp":j.sharp,"design_gap_mm":1000.*j.gap,"tolerance_mm":1000.*j.tolerance,
        "continuity_exempt":j.sharp||j.gap>0.,
        "span":j.span,"status":status,"matched_edges":matched,"sampled_intervals":sampled,
        "expected_length_mm":(expected>0.).then_some(expected*1000.),
        "measured_length_mm":length*1000.,
        "coverage":(expected>0.).then_some(length/expected),
        "unmatched_spans":unmatched,
        "min_gap_mm":measured.then_some(min_gap*1000.),
        "max_gap_mm":measured.then_some(gap*1000.),"worst_gap_position":worst_gap,
        "max_gap_error_mm":measured.then_some(residual*1000.),"worst_gap_error_position":worst_residual,
        "base_curvature":j.base,
        "continuity_check":j.continuity_check(scene,status=="complete",turn)
            .unwrap_or_else(|note| json!({"passed":false,"note":note})),
        "max_facet_angle_deg":measured.then_some(facet),
        "max_normal_angle_deg":measured.then_some(turn),"worst_normal_position":worst_turn, "worst_normal_t":worst_normal_t,
        "max_cross_curvature_delta_per_m":measured.then_some(delta)
    }))
}

pub(crate) fn joins(scene: &Scene, requests: &[Joint]) -> Vec<Value> {
    requests
        .iter()
        .map(|j| {
            measure(scene, j).unwrap_or_else(|note| {
                json!({
                    "from":j.a,"to":j.b,"status":"unmeasured","matched_edges":0,"note":note
                })
            })
        })
        .collect()
}

pub(crate) fn declared(scene: &Scene, a: &str, b: &str) -> Option<Value> {
    scene
        .joins
        .iter()
        .find(|j| j.between(a, b))
        .and_then(|j| measure(scene, j).ok())
}

pub fn inspect_seam(scene: &Scene, a: &str, b: &str) -> Result<Value> {
    if a == b {
        return Err("E402 select two different edges".into());
    }
    let free = Joint::new(a.to_owned(), b.to_owned(), Continuity::G0);
    let joint = scene
        .joins
        .iter()
        .find(|j| (j.a == a && j.b == b) || (j.a == b && j.b == a))
        .unwrap_or(&free);
    measure(scene, joint)
}

/// Fail an explicit check when any interval is missing or out of tolerance.
/// Preserve the full report on the CLI even though the scene cannot be built.
pub fn require_seam(seam: &Value) -> Result<()> {
    if seam["status"] == "complete" {
        return Ok(());
    }
    Err(format!(
        "E402 {} to {} seam {}. Unmatched spans {}, maximum gap error {} mm at {}. Check boundary references, transforms and sampling.\nSeam: {seam}",
        seam["from"],
        seam["to"],
        seam["status"],
        seam["unmatched_spans"],
        seam["max_gap_error_mm"],
        seam["worst_gap_error_position"]
    ))
}

pub(crate) fn edge_check(scene: &Scene, c: &crate::spec::Check) -> Result<Option<Value>> {
    let edge = |s: &str| {
        s.split_once('.').is_some_and(|(id, key)| {
            matches!(key, "left" | "right" | "front" | "rear")
                && scene.parts.get(id).is_some_and(|p| !p.mesh.skin.is_empty())
        })
    };
    match (edge(&c.from), edge(&c.to)) {
        (false, false) => return Ok(None),
        (true, true) if c.from != c.to => (),
        _ => {
            return Err(
                "E402 check expects two different skin edges or a pair of point anchors".into(),
            );
        }
    }
    let mut joint = Joint::new(c.from.clone(), c.to.clone(), Continuity::G0);
    joint.gap = c.distance;
    joint.tolerance = c.tolerance;
    joint.reverse = scene
        .joins
        .iter()
        .any(|j| j.reverse && ((j.a == c.from && j.b == c.to) || (j.a == c.to && j.b == c.from)));
    let seam = measure(scene, &joint)?;
    require_seam(&seam)?;
    Ok(Some(seam))
}

/// Discover complete, aligned skin pairs without promoting them to declared
/// joins. The endpoint sweep is only a broad phase. Check every interval of
/// both curves in their own design coordinates before accepting a candidate.
pub(crate) fn adjacent(scene: &Scene, unchecked: &[String]) -> (Vec<Value>, bool) {
    let mut ends = Vec::new();
    for key in unchecked {
        let Some((id, side)) = key.split_once('.') else {
            continue;
        };
        let Ok(line) = edges(&scene.parts[id], side, false) else {
            continue;
        };
        if let (Some(a), Some(b)) = (line.first(), line.last())
            && a.t[0] == 0.
            && b.t[1] == 1.
            && a.p[0].distance(b.p[1]) > EPS
        {
            ends.push(((a.p[0].x + b.p[1].x) * 0.5, a.p[0], b.p[1], key));
        }
    }
    ends.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out = Vec::new();
    let mut attempts = 0;
    let mut comparisons = 0;
    for (i, &(mid, a, b, left)) in ends.iter().enumerate() {
        for &(x, c, d, right) in &ends[i + 1..] {
            if x - mid > EPS * 1.01 {
                break;
            }
            comparisons += 1;
            if comparisons > 1_000_000 {
                return (out, true);
            }
            if left.split_once('.').unwrap().0 == right.split_once('.').unwrap().0 {
                continue;
            }
            let reverse = a.distance(d) <= EPS && b.distance(c) <= EPS;
            if !reverse && (a.distance(c) > EPS || b.distance(d) > EPS) {
                continue;
            }
            attempts += 1;
            if attempts > 512 {
                return (out, true);
            }
            let mut j = Joint::new(left.clone(), right.clone(), Continuity::G0);
            j.reverse = reverse;
            if let Ok(mut seam) = measure(scene, &j)
                && seam["status"] == "complete"
            {
                seam["reverse"] = json!(reverse);
                out.push(seam);
            }
        }
    }
    (out, false)
}
