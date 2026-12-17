//! A connected graph swept by balls with linearly varying radius.
use super::{Operation, Shape, build};
use crate::{Mesh, Result, geometry::require};
use glam::Vec3;
use serde::Deserialize;
use std::collections::BTreeSet;

#[derive(Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Envelope {
    pub nodes: Vec<[f32; 4]>,
    pub edges: Vec<[usize; 2]>,
    #[serde(default)]
    pub radius: f32,
    pub resolution: Option<usize>,
}

impl Envelope {
    pub fn build(&self, n: usize, lod: usize) -> Result<Mesh> {
        require(
            (2..=257).contains(&self.nodes.len()) && (1..=256).contains(&self.edges.len()),
            "envelope needs 2..257 [x,y,z,r] nodes and 1..256 edges",
        )?;
        let mut neighbors = vec![vec![]; self.nodes.len()];
        let mut edges = BTreeSet::new();
        for (i, [x, y, z, r]) in self.nodes.iter().copied().enumerate() {
            if !Vec3::new(x, y, z).is_finite() || !r.is_finite() || r <= 0. {
                return Err(format!(
                    "E200 envelope node {i} needs finite coordinates and a positive radius"
                ));
            }
        }
        // The soft minimum depends on fold order. Canonicalizing undirected
        // edges keeps a reordered edge list from changing a branch joint.
        for (i, &[a, b]) in self.edges.iter().enumerate() {
            if a >= self.nodes.len() || b >= self.nodes.len() || a == b {
                return Err(format!(
                    "E200 envelope edge {i} [{a},{b}] needs distinct node indices in 0..{}",
                    self.nodes.len()
                ));
            }
            if !edges.insert([a.min(b), a.max(b)]) {
                return Err(format!("E200 duplicate envelope edge {i} [{a},{b}]"));
            }
            neighbors[a].push(b);
            neighbors[b].push(a);
        }
        let mut seen = vec![false; self.nodes.len()];
        let mut stack = vec![0];
        while let Some(i) = stack.pop() {
            if !std::mem::replace(&mut seen[i], true) {
                stack.extend(&neighbors[i]);
            }
        }
        if let Some(i) = seen.iter().position(|v| !v) {
            return Err(format!(
                "E200 envelope node {i} disconnected from node 0. Link it or use a separate envelope"
            ));
        }
        let mut shapes = Vec::with_capacity(edges.len());
        for [a, b] in edges {
            let [x, y, z, r0] = self.nodes[a];
            let [u, v, w, r1] = self.nodes[b];
            let start = Vec3::new(x, y, z);
            let end = Vec3::new(u, v, w);
            let length = end.distance(start);
            if !length.is_finite() || length <= (r1 - r0).abs() {
                return Err(format!(
                    "E200 envelope edge [{a},{b}] requires a finite length greater than its radius change. Move the nodes apart or reduce the taper"
                ));
            }
            shapes.push(Shape::taper(start, end, r0, r1));
        }
        build(
            &shapes,
            Operation::Union,
            self.radius,
            self.resolution,
            n,
            lod,
        )
    }
}

#[derive(Clone, Copy)]
pub(super) struct Taper {
    start: Vec3,
    end: Vec3,
    r0: f32,
    r1: f32,
    axis: Vec3,
    length: f32,
    tangent: f32,
}

impl Shape {
    pub(super) fn taper(start: Vec3, end: Vec3, r0: f32, r1: f32) -> Self {
        if r0 == r1 {
            return Self::Capsule(start, end, r0);
        }
        let length = end.distance(start);
        let change = r1 - r0;
        // A contained end ball contributes nothing to the hull.
        if length <= change.abs() {
            return if r0 > r1 {
                Self::Capsule(start, start, r0)
            } else {
                Self::Capsule(end, end, r1)
            };
        }
        Self::Taper(Taper {
            start,
            end,
            r0,
            r1,
            length,
            axis: (end - start) / length,
            tangent: change / ((length - change) * (length + change)).sqrt(),
        })
    }
}

impl Taper {
    pub(super) fn bounds(self) -> (Vec3, Vec3) {
        (
            (self.start - self.r0).min(self.end - self.r1),
            (self.start + self.r0).max(self.end + self.r1),
        )
    }

    /// Minimize |p - center(t)| - radius(t). Projecting onto the axis
    /// alone would give an undersized cone and a crease at each cap.
    pub(super) fn sample(self, p: Vec3) -> (f32, Vec3) {
        let q = p - self.start;
        let x = q.dot(self.axis);
        let y = (q - self.axis * x).length();
        let t = ((x + y * self.tangent) / self.length).clamp(0., 1.);
        let offset = p - self.start.lerp(self.end, t);
        let radius = self.r0 + (self.r1 - self.r0) * t;
        (offset.length() - radius, offset)
    }
}
