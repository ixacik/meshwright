//! Bridge two sampled skin edges in world space with a quintic strip.
//! Keep the skin parameterization separate from material UVs and the back face.
use crate::{Frame, Instance, Mesh, Result, Scene, geometry::require};
use glam::{Vec2, Vec3};
use serde::Deserialize;

#[derive(Deserialize, serde::Serialize, Default, PartialEq, Clone, Copy)]
pub enum Continuity {
    #[serde(alias = "g0")]
    G0,
    #[default]
    #[serde(alias = "g1")]
    G1,
    #[serde(alias = "g2")]
    G2,
}

#[derive(Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Bridge {
    pub from: String,
    pub to: String,
    back: Vec3,
    #[serde(default)]
    pub(crate) continuity: Continuity,
    tension: Option<f32>,
    #[serde(default)]
    pub(crate) reverse: bool,
}

impl Mesh {
    pub(crate) fn retain_surface(&mut self) {
        self.skin = self
            .charts
            .iter()
            .enumerate()
            .filter(|(_, c)| **c == 0)
            .map(|(i, _)| (i, self.wrapped[i]))
            .collect();
    }
}

pub(crate) fn anchor(p: &Instance, key: &str) -> Result<Frame> {
    let error = "E107 use surface(u,v) on a panel, patch or bridge with u,v in 0..1";
    let (u, v) = key[8..key.len() - 1].split_once(',').ok_or(error)?;
    let q = Vec2::new(
        u.trim().parse().map_err(|_| error)?,
        v.trim().parse().map_err(|_| error)?,
    );
    let m = &p.mesh;
    require(
        !m.skin.is_empty() && q.is_finite() && q.min_element() >= 0. && q.max_element() <= 1.,
        error,
    )?;
    for &(i, [a, b, c]) in &m.skin {
        let d = (b - a).perp_dot(c - a);
        let x = (q - a).perp_dot(c - a) / d;
        let y = (b - a).perp_dot(q - a) / d;
        if x >= -1e-5 && y >= -1e-5 && x + y <= 1.00001 {
            let at = |[a, b, c]: [Vec3; 3]| a + (b - a) * x + (c - a) * y;
            return Ok(p.frame.surface(
                at(m.triangles[i].map(|j| m.points[j])),
                at(m.normals[i]).normalize(),
            ));
        }
    }
    Err("E108 surface coordinate falls inside an opening".into())
}

#[derive(Clone, Copy)]
pub(crate) struct Sample {
    pub(crate) t: f32,
    pub(crate) p: Vec3,
    pub(crate) dir: Vec3,
    pub(crate) curvature: Vec3,
    pub(crate) second_chord: bool,
}
pub(crate) fn edge(scene: &Scene, reference: &str, reverse: bool) -> Result<Vec<Sample>> {
    let (name, side) = reference
        .split_once('.')
        .ok_or("E200 use part.front, rear, left or right")?;
    let instance = scene.parts.get(name).ok_or("missing bridge input")?;
    let m = &instance.mesh;
    let (axis, high) = match side {
        "front" => (1, false),
        "rear" => (1, true),
        "left" => (0, false),
        "right" => (0, true),
        _ => return Err("E200 select front, rear, left or right for bridge".into()),
    };
    let mut seen = vec![false; m.points.len()];
    let mut points = vec![];
    for &(i, uv) in &m.skin {
        for (k, q) in m.triangles[i].into_iter().zip(uv) {
            if std::mem::replace(&mut seen[k], true) {
                continue;
            }
            let t = q[1 - axis];
            points.push((
                if reverse { 1. - t } else { t },
                if high { 1. - q[axis] } else { q[axis] },
                instance.frame.point(m.points[k]),
            ));
        }
    }
    points.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let mut samples = vec![];
    for line in points.chunk_by(|a, b| a.0 == b.0) {
        if line[0].1 != 0. {
            continue;
        }
        require(
            line.len() >= 2,
            "bridge needs a cross section behind each boundary vertex",
        )?;
        let (t, _, p) = line[0];
        let first = p - line[1].2;
        let mut dir = first.normalize_or_zero();
        let mut curvature = Vec3::ZERO;
        // Chord lengths account for non-uniform adaptive sampling.
        if line.len() >= 3 {
            let second = line[1].2 - line[2].2;
            (dir, curvature) = derivatives(first, second);
        }
        samples.push(Sample {
            t,
            p,
            dir,
            curvature,
            second_chord: line.len() >= 3,
        });
    }
    require(
        samples.len() >= 2 && samples[0].t == 0. && samples.last().unwrap().t == 1.,
        "bridge needs a complete panel, patch or bridge edge",
    )?;
    Ok(samples)
}
pub(crate) fn derivatives(first: Vec3, second: Vec3) -> (Vec3, Vec3) {
    let dir = first.normalize_or_zero();
    let denom = first.length() + second.length();
    let acc = (dir - second.normalize_or_zero()) * (2. / denom);
    let tangent = (dir + 0.5 * first.length() * acc).normalize_or_zero();
    (tangent, acc - tangent * tangent.dot(acc))
}
fn at(samples: &[Sample], t: f32) -> Sample {
    let i = samples.partition_point(|s| s.t < t);
    let b = samples[i];
    if b.t == t {
        return b;
    }
    let a = samples[i - 1];
    let u = (t - a.t) / (b.t - a.t);
    Sample {
        t,
        p: a.p.lerp(b.p, u),
        dir: a.dir.lerp(b.dir, u).normalize_or_zero(),
        curvature: a.curvature.lerp(b.curvature, u),
        second_chord: a.second_chord && b.second_chord,
    }
}
pub(crate) fn boundary(scene: &Scene, reference: &str, count: usize) -> Result<Vec<Vec3>> {
    let samples = edge(scene, reference, false)?;
    Ok((0..=count)
        .map(|k| at(&samples, k as f32 / count as f32).p)
        .collect())
}
impl Bridge {
    pub fn build(&self, scene: &Scene, n: usize) -> Result<Mesh> {
        let a = edge(scene, &self.from, false)?;
        let b = edge(scene, &self.to, self.reverse)?;
        let tension = self.tension.unwrap_or(1.);
        require(
            tension > 0. && tension <= 4.,
            "bridge tension must be in (0,4]",
        )?;
        let mut knots = a.iter().chain(&b).map(|s| s.t).collect::<Vec<_>>();
        knots.sort_unstable_by(f32::total_cmp);
        knots.dedup_by(|a, b| (*a - *b).abs() < 1e-7);
        let steps = (n / 2).max(4);
        require(
            knots.len() <= 150000 / (steps + 1),
            "oversized bridge. Reduce segments",
        )?;
        let mut rows = vec![Vec::with_capacity(knots.len()); steps + 1];
        for &t in &knots {
            let (a, b) = (at(&a, t), at(&b, t));
            let len = a.p.distance(b.p) * tension;
            require(len > 1e-7, "bridge endpoints coincide")?;
            // Quintic Bezier end handles encode first and second derivatives.
            let handle = |s: Sample| {
                let d = s.dir * (len / 5.);
                [s.p, s.p + d, s.p + 2. * d + s.curvature * (len * len / 20.)]
            };
            let [p, q, r] = handle(a);
            let [u, v, w] = handle(b);
            for (i, row) in rows.iter_mut().enumerate() {
                let x = i as f32 / steps as f32;
                let mut control = match self.continuity {
                    Continuity::G0 => {
                        row.push(a.p.lerp(b.p, x));
                        continue;
                    }
                    Continuity::G1 => [p, p + a.dir * (len / 3.), u + b.dir * (len / 3.), u, u, u],
                    Continuity::G2 => [p, q, r, w, v, u],
                };
                let degree = if self.continuity == Continuity::G2 {
                    5
                } else {
                    3
                };
                for k in (1..=degree).rev() {
                    for j in 0..k {
                        control[j] = control[j].lerp(control[j + 1], x);
                    }
                }
                row.push(control[0]);
            }
        }
        let mut mesh = crate::panel::build_openings(&rows, self.back, &[])?;
        // A union of two knot sequences can have nonuniform spacing.
        // Retain the authored U parameter at every bridge vertex.
        for (tri, &chart) in mesh.wrapped.iter_mut().zip(&mesh.charts) {
            if chart <= 2 || chart == 4 {
                for uv in tri {
                    uv.x = knots[(uv.x * (knots.len() - 1) as f32).round() as usize];
                }
            }
        }
        Ok(mesh)
    }
}
