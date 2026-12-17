//! An explicit triangle cage with optional Loop refinement. Topology is
//! audited before passing any user indices to modifiers or texture mapping.
use crate::{Mesh, Result, geometry::require};
use glam::Vec3;
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Indexed {
    pub points: Vec<Vec3>,
    pub triangles: Vec<[usize; 3]>,
    pub crease: Option<f32>,
    /// Optional construction centreline for endpoint anchors and tracked warps.
    pub route: Option<Vec<Vec3>>,
    #[serde(default)]
    pub subdivisions: usize,
}

type Links = BTreeMap<(usize, usize), usize>;

fn links(points: &[Vec3], faces: &[[usize; 3]]) -> Result<Links> {
    let mut links = Links::new();
    let mut degree = vec![0usize; points.len()];
    let mut volume = 0.;
    let origin = points[0].as_dvec3();
    for (i, &tri) in faces.iter().enumerate() {
        if let Some(bad) = tri.iter().find(|&&j| j >= points.len()) {
            return Err(format!(
                "E302 indexed triangle {i} references vertex {bad} outside 0..{}",
                points.len()
            ));
        }
        let [a, b, c] = tri.map(|j| points[j].as_dvec3() - origin);
        let cross = (b - a).cross(c - a);
        if cross.length() <= 1e-14 {
            return Err(format!("E301 degenerate indexed triangle {i}"));
        }
        volume += a.dot(cross);
        let [a, b, c] = tri;
        for (u, v, w) in [(a, b, c), (b, c, a), (c, a, b)] {
            if links.insert((u, v), w).is_some() {
                return Err(format!(
                    "E302 indexed triangle {i} repeats directed edge {u} -> {v}. Check winding and manifoldness"
                ));
            }
            degree[u] += 1;
        }
    }
    // A vertex whose incident edges form two disjoint cycles is pinched,
    // even if every edge appears exactly twice in opposing directions.
    for (u, &n) in degree.iter().enumerate() {
        if n < 3 {
            return Err(format!(
                "E302 indexed vertex {u} is unused or has an open fan"
            ));
        }
        let (&(_, start), _) = links.range((u, 0)..).next().unwrap();
        let mut v = start;
        for i in 1..=n {
            v = *links
                .get(&(u, v))
                .ok_or_else(|| format!("E302 missing reverse of indexed edge {v} -> {u}"))?;
            if (v == start) != (i == n) {
                return Err(format!("E302 indexed vertex {u} has a split or open fan"));
            }
        }
    }
    let mut seen = vec![false; points.len()];
    let mut stack = vec![0];
    while let Some(u) = stack.pop() {
        if !std::mem::replace(&mut seen[u], true) {
            stack.extend(links.range((u, 0)..=(u, usize::MAX)).map(|(&(_, v), _)| v));
        }
    }
    require(
        seen.into_iter().all(|v| v),
        "indexed needs one connected shell per part",
    )?;
    require(
        volume > 0.,
        "indexed cage has inverted winding or zero volume",
    )?;
    Ok(links)
}

fn refine(points: &[Vec3], faces: &[[usize; 3]], links: &Links) -> (Vec<Vec3>, Vec<[usize; 3]>) {
    let mut next = Vec::with_capacity(points.len() + links.len() / 2);
    for (u, &p) in points.iter().enumerate() {
        let mut n = 0.;
        let mut delta = Vec3::ZERO;
        for (&(_, v), _) in links.range((u, 0)..=(u, usize::MAX)) {
            delta += points[v] - p;
            n += 1.;
        }
        let beta = (0.625 - (0.375 + 0.25 * (std::f32::consts::TAU / n).cos()).powi(2)) / n;
        next.push(p + beta * delta);
    }
    let mut mid = BTreeMap::new();
    for (&(u, v), &a) in links {
        if u < v {
            let b = links[&(v, u)];
            mid.insert((u, v), next.len());
            next.push((points[u] + points[v]) * 0.375 + (points[a] + points[b]) * 0.125);
        }
    }
    let split = |u: usize, v: usize| mid[&(u.min(v), u.max(v))];
    let mut tris = Vec::with_capacity(faces.len() * 4);
    for &[a, b, c] in faces {
        let (x, y, z) = (split(a, b), split(b, c), split(c, a));
        tris.extend([[a, x, z], [x, b, y], [z, y, c], [x, y, z]]);
    }
    (next, tris)
}

impl Indexed {
    pub(crate) fn build(&self, lod: usize) -> Result<Mesh> {
        require(
            (4..=100_000).contains(&self.points.len()) && self.points.iter().all(|v| v.is_finite()),
            "indexed requires 4..100000 finite points",
        )?;
        require(
            self.subdivisions <= 6
                && self.triangles.len() >= 4
                && self.triangles.len() <= 400_000 / (1 << (self.subdivisions * 2)),
            "indexed needs at least four triangles, at most six subdivisions and at most 400000 refined triangles",
        )?;
        require(
            self.crease.is_none_or(|a| (0.0..=180.).contains(&a)),
            "indexed crease needs 0..180 degrees",
        )?;
        if let Some(path) = &self.route {
            require(
                (2..=65536).contains(&path.len())
                    && path.windows(2).all(|p| {
                        let d = p[0].distance_squared(p[1]);
                        d.is_finite() && d > 1e-18
                    }),
                "indexed route needs 2..65536 finite points with distinct consecutive positions",
            )?;
        }
        let mut points = self.points.clone();
        let mut triangles = self.triangles.clone();
        for _ in 0..self.subdivisions.saturating_sub(lod) {
            let topology = links(&points, &triangles)?;
            (points, triangles) = refine(&points, &triangles, &topology);
        }
        if self.subdivisions <= lod {
            links(&points, &triangles)?;
        }
        let mut mesh = Mesh {
            points,
            triangles,
            ..Mesh::default()
        };
        crate::blend::map_surface(&mut mesh);
        Ok(mesh)
    }
}
