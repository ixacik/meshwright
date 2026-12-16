//! Fit a bank of blades to an open region. The four physical wall rails
//! define a transfinite chart, independent of host UV density and winding.
mod clearance;
use super::{Contour, Grid, Region, face};
use crate::{Mesh, Result, geometry::require, openings};
use glam::{Vec2, Vec3};
use serde::Deserialize;
use serde_json::{Value, json};
use std::f32::consts::PI;

#[derive(Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Louvers {
    /// Source-level traces are attached by the text frontend after decoding.
    #[serde(skip)]
    pub(crate) origin: Value,
    pub count: usize,
    pub material: String,
    pub mounts: Option<String>,
    corners: Option<[usize; 4]>,
    span: Option<[f32; 2]>,
    #[serde(default)]
    overlap: f32,
    thickness: f32,
    drop: f32,
    rise: f32,
    #[serde(default)]
    camber: f32,
    #[serde(default)]
    crown: f32,
    #[serde(default)]
    step: f32,
    #[serde(default)]
    sweep: f32,
    #[serde(default)]
    margin: f32,
    #[serde(default)]
    clearance: f32,
}

// Store cumulative metric stations even though the chart itself is in host UV.
struct Rail {
    samples: Vec<(f32, Vec2)>,
    length: f32,
}
impl Rail {
    fn new(g: &Grid, points: impl Iterator<Item = Vec2>) -> Result<Self> {
        let mut length = 0.;
        let mut last: Option<Vec3> = None;
        let mut samples = Vec::new();
        for uv in points {
            let at = g.sample(uv).0;
            if let Some(p) = last {
                length += p.distance(at);
            }
            last = Some(at);
            samples.push((length, uv));
        }
        require(length.is_finite() && length > 1e-6, "collapsed fit rail")?;
        Ok(Self { samples, length })
    }
    fn at(&self, t: f32) -> Vec2 {
        let d = t.clamp(0., 1.) * self.length;
        let i = self
            .samples
            .partition_point(|(s, _)| *s < d)
            .clamp(1, self.samples.len() - 1);
        let (a, p) = self.samples[i - 1];
        let (b, q) = self.samples[i];
        p.lerp(q, ((d - a) / (b - a).max(1e-10)).clamp(0., 1.))
    }
}

struct Chart {
    rails: [Rail; 4],
    reverse: bool,
}
impl Chart {
    fn new(g: &Grid, r: &Region, corners: [usize; 4]) -> Result<Self> {
        let n = r.outline.len();
        let [a, b, c, d] = corners;
        require(
            corners.iter().all(|&k| k < n)
                && b != a
                && (b + n - a) % n < (c + n - a) % n
                && (c + n - a) % n < (d + n - a) % n,
            "corners must be four distinct outline indices in cyclic authored order",
        )?;
        let contour = Contour::new(r, g)?;
        let mut path = contour.inset(g, r.lip + r.gasket)?;
        let authored = r.authored_path();
        let reversed = authored[1] != r.path()[1];
        let idx = |i: usize| {
            contour.corners[if reversed { (n - i) % n } else { i } * if r.smooth { 8 } else { 1 }]
        };
        let indices = corners.map(idx);
        if reversed {
            path[1..].reverse();
        }
        let m = path.len();
        let [a, b, c, d] = indices.map(|i| if reversed { (m - i) % m } else { i });
        let rail = |i: usize, j: usize, flip: bool| {
            let count = (j + m - i) % m;
            Rail::new(
                g,
                (0..=count).map(|k| path[(i + if flip { count - k } else { k }) % m]),
            )
        };
        Ok(Self {
            rails: [
                rail(a, b, false)?,
                rail(c, d, true)?,
                rail(d, a, true)?,
                rail(b, c, false)?,
            ],
            reverse: g.reverse ^ reversed,
        })
    }

    fn at(&self, u: f32, v: f32) -> Vec2 {
        let [front, rear, left, right] = &self.rails;
        let chord = |r: &Rail| r.at(0.).lerp(r.at(1.), u);
        front.at(u).lerp(rear.at(u), v) + left.at(v).lerp(right.at(v), u)
            - chord(front).lerp(chord(rear), v)
    }
}

impl Louvers {
    pub(crate) fn ids(&self, region: &str) -> Result<Vec<String>> {
        require(
            (1..=64).contains(&self.count),
            "louvers count must be 1..64",
        )?;
        let mut ids = Vec::new();
        for i in 0..self.count {
            let id = format!("{region}_blade_{i}");
            if self.mounts.is_some() {
                ids.push(format!("{id}_left"));
                ids.push(format!("{id}_right"));
            }
            ids.push(id);
        }
        Ok(ids)
    }
    fn section(&self, index: usize, u: f32, t: f32) -> (f32, f32) {
        let s = (PI * u).sin().max(0.);
        let h = self.step * index as f32 - self.drop
            + self.rise * t
            + self.crown * s * t
            + self.camber * (PI * t).sin() * (0.25 + 0.75 * s);
        // Keep both ends finite for a closed asymmetric section.
        let thick = self.thickness * (0.34 + 0.66 * (4. * t * (1. - t)));
        (h, h - thick)
    }
    fn validate(&self, r: &Region) -> Result<()> {
        require(
            r.wall.is_some() && r.gap.is_none() && r.cover.is_none(),
            "louvers need an open pocket with a wall",
        )?;
        require(
            self.mounts.is_none() || r.floor.is_some(),
            "louver mounts require a floor",
        )?;
        require(
            self.thickness > 0.
                && self.drop >= 0.
                && self.margin >= 0.
                && self.clearance >= 0.
                && self.overlap > -1.
                && self.overlap < 1.,
            "louvers require positive thickness, nonnegative drop/margin/clearance and -1 < overlap < 1",
        )?;
        let [lo, hi] = self.span.unwrap_or([0., 1.]);
        require(
            lo >= 0. && lo < hi && hi <= 1.,
            "louver span needs 0 <= start < end <= 1",
        )?;
        if self.overlap >= 0. && self.count > 1 {
            let offset = 1. / (1. + self.overlap);
            // At a given t both section heights are affine in sin(pi*u).
            // Checking both extrema bounds every span station.
            let mut min_above = f32::INFINITY;
            let mut min_below = f32::INFINITY;
            for k in 0..=64 {
                let t = (1. - offset) * k as f32 / 64.;
                for u in [0., 0.5] {
                    let a = self.section(0, u, (t + offset).min(1.));
                    let b = self.section(1, u, t);
                    min_above = min_above.min(a.1 - b.0);
                    min_below = min_below.min(b.1 - a.0);
                }
            }
            require(
                min_above.max(min_below) > self.clearance,
                "overlapping blades cross or miss clearance. Increase rise, reduce overlap or use negative overlap for open slots",
            )?;
            require(
                self.mounts.is_none() || self.overlap <= 0.1,
                "overlap > 0.1 may obstruct mounts. Use less overlap or omit mounts",
            )?;
        }
        Ok(())
    }

    pub(crate) fn fit(
        &self,
        r: &Region,
        rows: &[Vec<Vec3>],
        back: Vec3,
        lod: usize,
        mut put: impl FnMut(&str, Mesh, &str) -> Result<()>,
    ) -> Result<Value> {
        self.validate(r)?;
        let g = Grid::new(rows, back);
        let corners = self
            .corners
            .or_else(|| (r.outline.len() == 4).then_some([0, 1, 2, 3]))
            .ok_or("specify corners=[a,b,c,d] on a non-quadrilateral outline")?;
        let chart = Chart::new(&g, r, corners)?;
        let [lo, hi] = self.span.unwrap_or([0., 1.]);
        let pitch = (hi - lo) / (self.count as f32 + self.overlap);
        let chord = pitch * (1. + self.overlap);
        let [a, b, c, d] = &chart.rails;
        let margin = self.margin / a.length.min(b.length);
        require(
            margin < 0.5,
            "louver margins consume the blade. Reduce margin",
        )?;
        let run = c.length.min(d.length);
        let min_chord = run * chord;
        require(
            min_chord > 1e-5,
            "louver chord collapses. Reduce count or enlarge the span",
        )?;
        if self.overlap < 0. && self.count > 1 {
            require(
                (pitch - chord) * run >= self.clearance,
                "louver pitch misses clearance. Reduce blade count or increase slot width",
            )?;
        }
        let mut floor_gap = f32::INFINITY;
        let (width, height) = match lod {
            0 => (36, 16),
            1 => (24, 10),
            _ => (12, 6),
        };
        for i in 0..self.count {
            let id = format!("{}_blade_{i}", r.name);
            let mut create = |support: Option<usize>| -> Result<Mesh> {
                let (w, h) = if support.is_some() {
                    (2, height)
                } else {
                    (width, height)
                };
                // Use the blade's own normalized chart as the attachment domain.
                let s = openings::trim(w + 1, h + 1, &[])?;
                let mut mesh = Mesh::default();
                let mut under = Vec::with_capacity(s.nodes.len());
                let mut normals = Vec::with_capacity(s.nodes.len());
                for &(q, _) in &s.nodes {
                    let (u, t) = match support {
                        Some(side) => (0.04 + side as f32 * 0.89 + 0.03 * q.x, 0.12 + 0.76 * q.y),
                        None => (q.x, q.y),
                    };
                    let v = lo + i as f32 * pitch + t * chord + self.sweep * (PI * u).sin() / run;
                    require(
                        (-1e-6..=1.000001).contains(&v),
                        "louver sweep leaves pocket. Reduce sweep or shorten span",
                    )?;
                    let uv = chart.at(margin + u * (1. - 2. * margin), v);
                    let (p, n) = g.sample(uv);
                    let (mut top, mut bottom) = self.section(i, u, t);
                    let gap = r.depth + bottom;
                    floor_gap = floor_gap.min(gap);
                    if gap <= self.clearance {
                        return Err(format!(
                            "{id} misses floor allowance at span {u:.3}, chord {t:.3}. Increase depth above {:.3} mm or reduce drop",
                            1000. * (self.clearance - bottom)
                        ));
                    }
                    if support.is_some() {
                        top = bottom + 0.15 * self.thickness;
                        bottom = -r.depth - 0.1 * back.length();
                    }
                    normals.push(n);
                    mesh.points.push(p + top * n);
                    under.push(p + bottom * n);
                }
                let n = mesh.points.len();
                mesh.points.extend(under);
                for &t in &s.faces {
                    let uv = t.map(|k| s.nodes[k].0);
                    for layer in 0..2 {
                        let tri = t.map(|k| k + layer * n);
                        let [a, b, c] = tri.map(|k| mesh.points[k]);
                        let z = (b - a).cross(c - a).dot(normals[t[0]]);
                        if !z.is_finite() || (if chart.reverse { -z } else { z }) <= 0. {
                            return Err(format!(
                                "{id} folds at {:?}. Adjust corners, margin, sweep or depth",
                                uv[0]
                            ));
                        }
                        face(
                            &mut mesh,
                            tri,
                            uv,
                            layer as u32,
                            chart.reverse ^ (layer != 0),
                        );
                    }
                }
                for (j, path) in s.walls.iter().enumerate() {
                    for (k, pair) in path.windows(2).enumerate() {
                        let (a, b) = (pair[0], pair[1]);
                        let at = |k| k as f32 / (path.len() - 1) as f32;
                        let uv = [
                            Vec2::new(at(k), 0.),
                            Vec2::new(at(k), 1.),
                            Vec2::new(at(k + 1), 1.),
                            Vec2::new(at(k + 1), 0.),
                        ];
                        for t in [[0, 1, 2], [0, 2, 3]] {
                            face(
                                &mut mesh,
                                t.map(|k| [a, a + n, b + n, b][k]),
                                t.map(|k| uv[k]),
                                j as u32 + 2,
                                chart.reverse,
                            );
                        }
                    }
                }
                mesh.perimeter = (0..=w).map(|k| (mesh.points[k], normals[k])).collect();
                mesh.open_perimeter = true;
                Ok(mesh)
            };
            put(&id, create(None)?, &self.material)?;
            if let Some(material) = &self.mounts {
                for (j, side) in ["left", "right"].iter().enumerate() {
                    put(&format!("{id}_{side}"), create(Some(j))?, material)?;
                }
            }
        }
        Ok(json!({"count":self.count,"span":[lo,hi],"corners":corners,
            "pitch_mm":[1000.*pitch*c.length,1000.*pitch*d.length],
            "chord_mm":[1000.*chord*c.length,1000.*chord*d.length],
            "min_sampled_floor_allowance_mm":1000.*floor_gap,
            "required_mm":1000.*self.clearance,"mounts":self.mounts.is_some()}))
    }
}
