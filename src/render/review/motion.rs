//! Continuous translation collision. The separating axes of two triangles
//! don't rotate during a slide. Intersect their overlap times on every axis.
use super::{
    Plan,
    clearance::{Tree, select},
    geometry::Audit,
};
use crate::{Instance, Result, Scene, contact::Node, spec::Asset};
use glam::{DVec3, Vec3};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

type Tri = [Vec3; 3];

fn interval(a: Tri, b: Tri, velocity: Vec3, gap: f32) -> Option<f32> {
    let a = a.map(DVec3::from);
    let b = b.map(DVec3::from);
    let edges = |[x, y, z]: [DVec3; 3]| [y - x, z - y, x - z];
    let (u, v) = (edges(a), edges(b));
    let (m, n) = (u[0].cross(u[1]), v[0].cross(v[1]));
    let (mut enter, mut exit) = (0f64, 1f64);
    let mut overlap = |axis: DVec3| {
        let Some(k) = axis.try_normalize() else {
            return true;
        };
        let project = |t: [DVec3; 3]| {
            let [x, y, z] = t.map(|p| k.dot(p - a[0]));
            (x.min(y).min(z), x.max(y).max(z))
        };
        let ((al, ah), (bl, bh)) = (project(a), project(b));
        let speed = k.dot(velocity.as_dvec3());
        let (lo, hi) = (bl - ah - gap as f64, bh - al + gap as f64);
        if speed.abs() < 1e-15 {
            return lo <= 0. && hi >= 0.;
        }
        let (s, t) = (lo / speed, hi / speed);
        enter = enter.max(s.min(t));
        exit = exit.min(s.max(t));
        enter <= exit + 1e-12
    };
    if !overlap(m) || !overlap(n) {
        return None;
    }
    for i in u {
        if !overlap(m.cross(i)) {
            return None;
        }
        for j in v {
            if !overlap(i.cross(j)) {
                return None;
            }
        }
    }
    for j in v {
        if !overlap(n.cross(j)) {
            return None;
        }
    }
    Some(enter as f32)
}
fn triangles(p: &Instance) -> impl Iterator<Item = Tri> + '_ {
    p.mesh
        .triangles
        .iter()
        .map(|t| t.map(|i| p.frame.point(p.mesh.points[i])))
}
pub(super) fn inside(point: Vec3, p: &Instance) -> bool {
    let inv = p.frame.q.inverse();
    let x = inv * (point - p.frame.p);
    let [lo, hi] = p.mesh.bounds();
    if (lo - x).max(x - hi).max_element() >= 0. {
        return false;
    }
    let mut sum = 0.;
    for t in &p.mesh.triangles {
        let [a, b, c] = t.map(|i| (p.mesh.points[i] - x).as_dvec3().normalize_or_zero());
        sum += 2. * a.dot(b.cross(c)).atan2(1. + a.dot(b) + b.dot(c) + c.dot(a));
    }
    sum.abs() > std::f64::consts::TAU
}

struct Sweep {
    velocity: Vec3,
    gap: f32,
    first: Option<(f32, Vec3)>,
}
impl Sweep {
    fn overlaps(&self, [l, h]: [Vec3; 2], [a, b]: [Vec3; 2]) -> bool {
        let d = self.velocity * self.first.map_or(1., |x| x.0);
        ((l + d.min(Vec3::ZERO) - b).max(a - h - d.max(Vec3::ZERO))).max_element()
            <= self.gap + 1e-7
    }
    fn visit(&mut self, tri: Tri, bounds: [Vec3; 2], node: &Node, other: &[Tri]) {
        if !self.overlaps(bounds, [node.lo, node.hi]) {
            return;
        }
        if let Some(children) = &node.split {
            for c in children.iter() {
                self.visit(tri, bounds, c, other)
            }
            return;
        }
        for &face in &other[node.range.clone()] {
            if let Some(t) = interval(tri, face, self.velocity, self.gap)
                && self.first.is_none_or(|x| t < x.0)
            {
                let [a, b, c] = face;
                self.first = Some((t, (a + b + c) / 3.));
            }
        }
    }
}

pub(super) fn evaluate(asset: &Asset, scene: &Scene, plan: &Plan, out: &mut Audit) -> Result<()> {
    run(asset, scene, plan, out, false)
}

pub(super) fn run(
    asset: &Asset,
    scene: &Scene,
    plan: &Plan,
    out: &mut Audit,
    infer: bool,
) -> Result<()> {
    let mut trees = BTreeMap::new();
    let mut fixed = BTreeMap::new();
    let all = ["*".to_owned()];
    for p in &asset.parts {
        let Some(root) = scene.parts.get(&p.id) else {
            continue;
        };
        if !infer && let Some(j) = &p.joint {
            let host = scene
                .parts
                .get(&j.host)
                .ok_or_else(|| format!("{} missing joint host {}", p.id, j.host))?;
            if j.host == p.id || !j.depth.is_finite() || j.depth < 0. {
                return Err("joint needs a different host and a nonnegative depth".into());
            }
            let axis = host.frame.q * j.axis.unit();
            let project = |part: &Instance| {
                part.mesh
                    .points
                    .iter()
                    .fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), &v| {
                        let h = axis.dot(part.frame.point(v) - host.frame.p);
                        (a.min(h), b.max(h))
                    })
            };
            let ((a, b), (c, d)) = (project(root), project(host));
            let depth = (b - c).min(d - a).max(0.);
            let touch = crate::contact::witness(root, host).is_some();
            let ok = touch && depth <= j.depth + 1e-7;
            let row = json!({"ok":ok,"part":p.id,"host":j.host,"contact":touch,"depth_mm":depth*1000.,"max_depth_mm":j.depth*1000.,"position":root.frame.p});
            if !ok {
                out.push(
                    (scene, plan),
                    "joint",
                    &p.id,
                    Some(&j.host),
                    row.clone(),
                    "Check contact and insertion depth on the host axis.",
                )
            }
            out.check("joint", row);
        }
        let declared = if let Some(s) = &p.slide {
            &s.against
        } else if let Some(h) = &p.hinge {
            &h.against
        } else {
            continue;
        };
        if declared.is_some() == infer {
            continue;
        }
        let patterns = declared.as_deref().unwrap_or(&all);
        let mut moving = BTreeSet::from([p.id.as_str()]);
        loop {
            let n = moving.len();
            for (id, part) in &scene.parts {
                if part
                    .parent
                    .as_ref()
                    .is_some_and(|parent| moving.contains(parent.as_str()))
                {
                    moving.insert(id);
                }
            }
            if moving.len() == n {
                break;
            }
        }
        let targets = select(scene, patterns)?;
        if targets.is_subset(&moving) {
            if infer {
                continue;
            }
            return Err(format!("{} needs an independent obstacle", p.id));
        }
        if let Some(h) = &p.hinge {
            let samples = if infer { h.samples.min(9) } else { h.samples };
            let mut row =
                json!({"ok":true,"part":p.id,"method":"sampled_rotation","samples":samples});
            'pose: for i in 0..samples {
                let t = i as f32 / (samples - 1) as f32;
                let (pos, rot) = h.pose(root.frame.p, root.frame.q, t);
                let delta = rot * root.frame.q.inverse();
                for &id in &moving {
                    let mut part = scene.parts[id].clone();
                    part.frame.p = pos + delta * (part.frame.p - root.frame.p);
                    part.frame.q = delta * part.frame.q;
                    let [lo, hi] = part.bounds();
                    let mut tree = None;
                    for &other in targets.difference(&moving) {
                        let obstacle = &scene.parts[other];
                        let [a, b] = obstacle.bounds();
                        if (lo - b).max(a - hi).max_element() >= 0. {
                            continue;
                        }
                        let test = tree.get_or_insert_with(|| Tree::new(&part));
                        let target = fixed.entry(other).or_insert_with(|| Tree::new(obstacle));
                        let point = test.hit(target).map(|p| p.as_vec3()).or_else(|| {
                            let x = part.frame.point(part.mesh.points[0]);
                            let y = obstacle.frame.point(obstacle.mesh.points[0]);
                            if inside(x, obstacle) {
                                Some(x)
                            } else if inside(y, &part) {
                                Some(y)
                            } else {
                                None
                            }
                        });
                        if let Some(point) = point {
                            row["ok"] = json!(false);
                            row["moving"] = json!(id);
                            row["position"] = json!(point);
                            row["blocker"] = json!(other);
                            row["fraction"] = json!(t);
                            row["pose"] = json!([part.frame.p, part.frame.q]);
                            row["angle_deg"] = json!(h.from + (h.to - h.from) * t);
                            out.push(
                                (scene, plan),
                                "travel",
                                id,
                                Some(other),
                                row.clone(),
                                "Inspect the blocked hinge sample and its attached children.",
                            );
                            break 'pose;
                        }
                    }
                }
            }
            out.check("travel", row);
            continue;
        }
        let Some(s) = &p.slide else { continue };
        let mut swept = Sweep {
            velocity: root.frame.q * s.axis * s.distance,
            gap: s.clearance,
            first: None,
        };
        let mut blocked = None;
        let mut pairs = 0;
        for id in &moving {
            let part = &scene.parts[*id];
            let bounds = part.bounds();
            for &other in targets.difference(&moving) {
                pairs += 1;
                let obstacle = &scene.parts[other];
                if !swept.overlaps(bounds, obstacle.bounds()) {
                    continue;
                }
                let (node, tris) = trees.entry(other).or_insert_with(|| {
                    let mut ts: Vec<_> = triangles(obstacle).collect();
                    (Node::new(&mut ts, 0, |t| *t), ts)
                });
                let before = swept.first;
                if inside(part.frame.point(part.mesh.points[0]), obstacle)
                    || inside(obstacle.frame.point(obstacle.mesh.points[0]), part)
                {
                    swept.first = Some((0., part.frame.p));
                } else {
                    for tri in triangles(part) {
                        let [a, b, c] = tri;
                        swept.visit(tri, [a.min(b).min(c), a.max(b).max(c)], node, tris);
                    }
                }
                if swept.first != before {
                    blocked = Some((*id, other))
                }
            }
        }
        if pairs == 0 {
            return Err(format!("{} slide needs an independent obstacle", p.id));
        }
        let mut row = json!({"ok":blocked.is_none(),"part":p.id,"method":"continuous_translation","pairs":pairs,"stroke_mm":s.distance*1000.,"clearance_mm":s.clearance*1000.});
        if let (Some((id, other)), Some((t, point))) = (blocked, swept.first) {
            row["moving"] = json!(id);
            row["blocker"] = json!(other);
            row["fraction"] = json!(t);
            let at = scene.parts[id].frame;
            row["pose"] = json!([at.p + swept.velocity * t, at.q]);
            row["travel_mm"] = json!(t * s.distance * 1000.);
            row["position"] = json!(point);
            out.push((scene,plan),"travel",id,Some(other),row.clone(),"Clear the full swept stroke including attached children. Position marks the blocking face.");
        }
        out.check("travel", row);
    }
    Ok(())
}
