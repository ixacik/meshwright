//! Measurements on the actual triangulation. We use geometric shading normals
//! before texture perturbation, and keep intentional normal splits separate.
use crate::{
    Mesh, Result, Scene,
    contact::{Node, overlaps},
    solve::Instance,
};
use glam::Vec3;
use rayon::prelude::*;
use serde_json::{Value, json};
use std::collections::HashMap;

mod cost;
mod grid;
pub use cost::costs;
pub use grid::error_report;
pub(crate) use grid::{grid_error, locate};

type Tri = [Vec3; 3];

fn points(mesh: &Mesh, i: usize) -> Tri {
    mesh.triangles[i].map(|j| mesh.points[j])
}

// The derivative of the piecewise-linear normal field in an orthonormal
// triangle basis. Its largest singular value equals 1/r on a radius-r sphere.
fn gradient([a, b, c]: Tri, [u, v, w]: Tri) -> [Vec3; 2] {
    let edge = b - a;
    let x = edge.normalize();
    let delta = c - a;
    let dx = (v - u) / edge.length();
    let dy = (w - u - dx * x.dot(delta)) / x.cross(delta).length();
    [dx, dy]
}

pub(crate) fn curvature(mesh: &Mesh) -> Vec<f32> {
    mesh.normals
        .iter()
        .enumerate()
        .map(|(i, &normals)| {
            let [dx, dy] = gradient(points(mesh, i), normals);
            let (a, b, c) = (dx.length_squared(), dx.dot(dy), dy.length_squared());
            ((a + c + (a - c).hypot(2. * b)) * 0.5).sqrt()
        })
        .collect()
}

struct Index<'a> {
    mesh: &'a Mesh,
    ids: Vec<usize>,
    tree: Node,
}

impl<'a> Index<'a> {
    fn new(mesh: &'a Mesh) -> Self {
        let mut ids = (0..mesh.triangles.len()).collect::<Vec<_>>();
        let tree = Node::new(&mut ids, 0, |&i| points(mesh, i));
        Self { mesh, ids, tree }
    }
    fn symmetry(&self) -> Value {
        let positions = &self.mesh.points;
        let deviations = positions
            .par_iter()
            .map(|&p| {
                let mirror = p.with_x(-p.x);
                self.tree
                    .nearest2(&self.ids, mirror, mirror.distance_squared(p), |&i| {
                        points(self.mesh, i)
                    })
            })
            .collect::<Vec<_>>();
        let worst = (0..positions.len())
            .max_by(|&a, &b| deviations[a].total_cmp(&deviations[b]))
            .unwrap();
        let rms =
            (deviations.iter().map(|x| *x as f64).sum::<f64>() / positions.len() as f64).sqrt();
        json!({"plane":"local x=0","max_mm":1000.*deviations[worst].sqrt(),"rms_mm":1000.*rms,"worst_vertex":worst,"local_position":positions[worst]})
    }
    fn intersections(&self, node: &Node, i: usize, lo: Vec3, hi: Vec3, out: &mut Hits) {
        if (lo - node.hi).max(node.lo - hi).max_element() > 0. {
            return;
        }
        if let Some(children) = &node.split {
            for child in children.iter() {
                self.intersections(child, i, lo, hi, out);
            }
            return;
        }
        let t = self.mesh.triangles[i];
        for &j in &self.ids[node.range.clone()] {
            if j <= i || self.mesh.triangles[j].iter().any(|k| t.contains(k)) {
                continue;
            }
            let tri = points(self.mesh, j);
            if (0..3).any(|axis| {
                tri.iter().all(|p| p[axis] < lo[axis]) || tri.iter().all(|p| p[axis] > hi[axis])
            }) {
                continue;
            }
            if overlaps(points(self.mesh, i), tri, 0.) {
                out.count += 1;
                if out.pairs.len() < 8 {
                    out.pairs.push([i, j]);
                }
            }
        }
    }
    fn self_hits(&self, first_only: bool) -> Hits {
        let mut hits = Hits::default();
        for i in 0..self.mesh.triangles.len() {
            let [a, b, c] = points(self.mesh, i);
            self.intersections(&self.tree, i, a.min(b).min(c), a.max(b).max(c), &mut hits);
            if first_only && hits.count > 0 {
                break;
            }
        }
        hits
    }
    fn self_contacts(&self) -> Value {
        let hits = self.self_hits(false);
        json!({"triangle_pairs":hits.count,"examples":hits.pairs})
    }
}

/// First contact between triangles with disjoint vertex sets.
pub(crate) fn first_self_contact(mesh: &Mesh) -> Option<[usize; 2]> {
    Index::new(mesh).self_hits(true).pairs.first().copied()
}

#[derive(Default)]
struct Hits {
    count: usize,
    pairs: Vec<[usize; 2]>,
}

fn curvature_stats(part: &Instance) -> Value {
    let mesh = &part.mesh;
    let samples = curvature(mesh);
    let mut ids = (0..samples.len()).collect::<Vec<_>>();
    ids.sort_unstable_by(|&a, &b| samples[b].total_cmp(&samples[a]).then(a.cmp(&b)));
    let [lo, hi] = mesh.bounds();
    let radius2 = (hi - lo).length_squared() * 0.03f32.powi(2);
    let mut positions = Vec::<Vec3>::new();
    let mut peaks = Vec::new();
    for &i in &ids {
        if samples[i] <= 0. || peaks.len() >= 8 {
            break;
        }
        let [a, b, c] = points(mesh, i);
        let p = (a + b + c) / 3.;
        if positions.iter().all(|q| q.distance_squared(p) > radius2) {
            positions.push(p);
            peaks.push(json!({"triangle":i,"position":part.frame.point(p),"per_m":samples[i]}));
        }
    }
    json!({"max_per_m":samples[ids[0]],"p95_per_m":samples[ids[ids.len()/20]],"hotspots":peaks})
}

// For each side, measure the derivative along the inward conormal at the edge midpoint.
#[derive(Clone, Copy)]
struct Side {
    edge: [Vec3; 2],
    normal: Vec3,
    curvature: f32,
    altitude: f32,
}
impl Side {
    fn new(part: &Instance, i: usize, k: usize) -> Self {
        let positions = points(&part.mesh, i);
        let [a, b, c] = std::array::from_fn(|j| positions[(k + j) % 3]);
        let normals = part.mesh.normals[i];
        let [u, v, w] = std::array::from_fn(|j| normals[(k + j) % 3]);
        let [_, dy] = gradient([a, b, c], [u, v, w]);
        let inward = (b - a).cross(c - a).cross(b - a).normalize();
        Self {
            edge: [a, b].map(|p| part.frame.point(p)),
            normal: part.frame.q * (u + v).normalize_or_zero(),
            curvature: dy.dot(inward),
            altitude: (c - a).dot(inward),
        }
    }
    fn center(&self) -> Vec3 {
        (self.edge[0] + self.edge[1]) * 0.5
    }
}
struct Boundary {
    first: Side,
    second: Option<Side>,
}
impl Boundary {
    fn sides(&self) -> impl Iterator<Item = Side> {
        std::iter::once(self.first).chain(self.second)
    }
}

#[derive(Default)]
struct Edges {
    split_count: usize,
    max_angle: f32,
    boundary: Vec<Boundary>,
    reversals: usize,
    largest_reversal: f32,
    reversal_position: Option<Vec3>,
}

fn angle(a: Vec3, b: Vec3) -> f32 {
    a.cross(b).length().atan2(a.dot(b)).to_degrees()
}

fn edge_stats(part: &Instance, compare: bool, skin_only: bool) -> Edges {
    let mesh = &part.mesh;
    let mut skin = vec![false; mesh.triangles.len()];
    for &(id, _) in &mesh.skin {
        skin[id] = true;
    }
    let mut pending = HashMap::<(usize, usize), (usize, usize)>::new();
    let mut result = Edges::default();
    for (i, t) in mesh.triangles.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            if let Some((j, l)) = pending.remove(&(b, a)) {
                let x = mesh.normals[i];
                let y = mesh.normals[j];
                let gap = angle(x[k], y[(l + 1) % 3]).max(angle(x[(k + 1) % 3], y[l]));
                let (s, t) = (Side::new(part, i, k), Side::new(part, j, l));
                if gap > 0.01 {
                    result.split_count += 1;
                    result.max_angle = result.max_angle.max(gap);
                    if compare && !skin_only {
                        result.boundary.push(Boundary {
                            first: s,
                            second: Some(t),
                        });
                    }
                } else if s.curvature * t.curvature < 0. {
                    // Ignore noise below about a quarter degree of normal
                    // change across the altitude on either side of the edge.
                    let turn = (s.curvature * s.altitude)
                        .abs()
                        .min((t.curvature * t.altitude).abs());
                    if turn > 0.25f32.to_radians() {
                        result.reversals += 1;
                        let jump = (s.curvature - t.curvature).abs();
                        if jump > result.largest_reversal {
                            result.largest_reversal = jump;
                            result.reversal_position = Some(s.center());
                        }
                    }
                }
                if skin_only && skin[i] != skin[j] {
                    result.boundary.push(Boundary {
                        first: if skin[i] { s } else { t },
                        second: None,
                    });
                }
            } else {
                pending.insert((a, b), (i, k));
            }
        }
    }
    result
}

fn seam(name: &str, first: &[Boundary], other: &[Boundary]) -> Value {
    // Match full edges in adjacent spatial bins, including those straddling
    // bin boundaries. Use the best aligned pair of oppositely wound sides.
    const EPS: f32 = 0.00005;
    let mut grid = HashMap::<_, Vec<_>>::new();
    let key = |p: Vec3| (p.as_dvec3() / EPS as f64).floor().as_i64vec3();
    for s in other {
        grid.entry(key(s.first.center())).or_default().push(s);
    }
    let mut matched = 0;
    let mut length = 0f64;
    let mut gap = 0f32;
    let mut turn = 0f32;
    let mut delta = 0f32;
    let mut worst = Vec3::ZERO;
    for split in first {
        let center = split.first.center();
        let bin = key(center);
        let mut best = (f32::INFINITY, 0., 0.);
        for x in -1..=1 {
            for y in -1..=1 {
                for z in -1..=1 {
                    let neighbor = glam::I64Vec3::new(
                        bin.x.saturating_add(x),
                        bin.y.saturating_add(y),
                        bin.z.saturating_add(z),
                    );
                    let Some(candidates) = grid.get(&neighbor) else {
                        continue;
                    };
                    for candidate in candidates {
                        for a in split.sides() {
                            for b in candidate.sides() {
                                let d = a.edge[0]
                                    .distance(b.edge[1])
                                    .max(a.edge[1].distance(b.edge[0]));
                                if d <= EPS {
                                    let t = angle(a.normal, b.normal);
                                    if t < best.0 {
                                        best = (t, d, (a.curvature - b.curvature).abs());
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        if best.0.is_finite() {
            if matched == 0 || best.0 > turn {
                worst = center
            }
            matched += 1;
            length += f64::from(split.first.edge[0].distance(split.first.edge[1]));
            turn = turn.max(best.0);
            gap = gap.max(best.1);
            delta = delta.max(best.2);
        }
    }
    if matched == 0 {
        return json!({"method":"coincident edges","status":"unmeasured","other":name,"matched_edges":0,"measured_length_mm":0., "expected_length_mm":null,"note":"No corresponding boundary edges within 0.05 mm"});
    }
    json!({"method":"coincident edges","status":"matched","other":name,"matched_edges":matched,"measured_length_mm":length*1000., "expected_length_mm":null,"max_gap_mm":gap*1000.,"max_normal_angle_deg":turn,"max_cross_curvature_delta_per_m":delta,"worst_normal_position":worst})
}

mod section;
pub use section::inspect_section;
pub(crate) use section::rail;

mod seams;
pub(crate) use seams::{Joint, joins};
pub(crate) use seams::{adjacent, edge_check};
pub use seams::{inspect_seam, require_seam};

/// Analyze a compiled instance in its rest pose and optionally compare its
/// skin boundary or split edges to those of a second instance.
pub fn inspect(scene: &Scene, id: &str, other: Option<&str>) -> Result<Value> {
    let lookup = |s: &str| {
        scene
            .parts
            .get(s)
            .ok_or_else(|| format!("unknown instance '{s}'"))
    };
    let part = lookup(id)?;
    if other == Some(id) {
        return Err("select two different parts for a seam comparison".into());
    }
    let target = other
        .map(|name| lookup(name).map(|p| (name, p)))
        .transpose()?;
    let skin_only =
        !part.mesh.skin.is_empty() && target.is_some_and(|(_, p)| !p.mesh.skin.is_empty());
    let edges = edge_stats(part, target.is_some(), skin_only);
    let comparison = target.map(|(name, p)| {
        if let Some(result) = seams::declared(scene, id, name) {
            return result;
        }
        seam(
            name,
            &edges.boundary,
            &edge_stats(p, true, skin_only).boundary,
        )
    });
    let index = Index::new(&part.mesh);
    Ok(json!({
        "ok":true, "surface":id, "triangles":part.mesh.triangles.len(),
        "curvature":curvature_stats(part),
        "curvature_reversals":{
            "edges":edges.reversals,
            "max_jump_per_m":edges.largest_reversal,
            "worst_position":edges.reversal_position
        },
        "symmetry":index.symmetry(),
        "self_intersections":index.self_contacts(),
        "normal_split_edges":edges.split_count,
        "max_normal_split_deg":edges.max_angle,
        "seam":comparison
    }))
}

pub(crate) fn self_intersections(p: &Instance) -> Value {
    Index::new(&p.mesh).self_contacts()
}
