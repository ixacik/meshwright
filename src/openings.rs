//! Trim a convex, rounded aperture in parameter space before thickening.
//! Each cut has its own contour sampling, independent of the host grid.
use crate::{Result, geometry::require};
use glam::Vec2;
use serde::Deserialize;

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Opening {
    center: Vec2,
    size: Vec2,
    #[serde(default)]
    depth: f32,
    #[serde(default)]
    transition: f32,
    #[serde(default)]
    radius: f32,
    #[serde(default)]
    pub(crate) lip_radius: f32,
    #[serde(default)]
    taper: f32,
    #[serde(default)]
    mirror: bool,
}

#[derive(Default)]
pub(crate) struct Surface {
    pub nodes: Vec<(Vec2, f32)>,
    pub faces: Vec<[usize; 3]>,
    pub walls: Vec<Vec<usize>>,
    pub lip_radii: Vec<f32>,
}

impl Surface {
    fn insert(&mut self, p: Vec2, offset: f32) -> usize {
        self.nodes.push((p, offset));
        self.nodes.len() - 1
    }
}

impl Opening {
    fn span(&self) -> Vec2 {
        self.size * 0.5 + self.transition
    }

    fn validate(&self) -> Result<()> {
        require(
            self.lip_radius.is_finite() && self.lip_radius >= 0.,
            "opening lip_radius must be nonnegative",
        )?;
        require(
            self.center.is_finite()
                && self.size.is_finite()
                && self.size.min_element() >= 1e-5
                && self.depth.is_finite()
                && self.depth >= 0.
                && self.transition >= 0.
                && (self.depth == 0. || self.transition > 0.)
                && self.radius.is_finite()
                && self.radius >= 0.
                && self.taper.abs() <= 0.8,
            "opening requires size >= 0.00001, nonnegative radius, |taper| <= 0.8 and positive transition for a recessed lip",
        )?;
        require(
            (self.center - self.span()).min_element() > 0.
                && (self.center + self.span()).max_element() < 1.,
            "opening and transition must be strictly inside the panel",
        )
    }
}

pub(crate) fn trim(w: usize, h: usize, cuts: &[Opening]) -> Result<Surface> {
    let mut holes = vec![];
    require(cuts.len() <= 64, "at most 64 openings per panel")?;
    for &cut in cuts {
        cut.validate()?;
        holes.push(cut);
        if cut.mirror {
            let mut other = cut;
            other.center.x = 1. - cut.center.x;
            holes.push(other);
        }
    }

    // Give each cut an independent, rectangular collar. Preserve all grid
    // stations outside the collars except near-coincident insertion lines.
    let mut boxes = Vec::new();
    let density = Vec2::new((w - 1) as f32, (h - 1) as f32);
    for (i, cut) in holes.iter().enumerate() {
        let c = cut.center;
        let s = cut.span();
        let mut gap = (c.min(Vec2::ONE - c) - s).min_element();
        for (j, other) in holes.iter().enumerate() {
            if i != j {
                gap = gap.min(((c - other.center).abs() - s - other.span()).max_element());
            }
        }
        require(
            gap > 1e-5,
            "opening transition boxes overlap or touch. Separate openings or reduce transition",
        )?;
        let pad = (0.35 * gap)
            .min(1. / density.max_element())
            .min(cut.size.min_element() * 0.25);
        boxes.push([c - s - pad, c + s + pad]);
    }
    let axis = |k: usize, n: usize| {
        let mut stops = boxes.iter().flatten().map(|p| p[k]).collect::<Vec<_>>();
        stops.sort_by(f32::total_cmp);
        // Mirroring a cut near a side can produce nominally coincident
        // stations differing by a single floating-point roundoff.
        stops.dedup_by(|a, b| (*a - *b).abs() <= 1e-6);
        let step = 1. / (n - 1) as f32;
        let mut values = vec![0., 1.];
        for i in 1..n - 1 {
            let v = i as f32 / (n - 1) as f32;
            if stops.iter().all(|&u| (u - v).abs() > step * 0.1) {
                values.push(v);
            }
        }
        values.extend(stops);
        values.sort_by(f32::total_cmp);
        values
    };
    let x = axis(0, w);
    let y = axis(1, h);
    require(
        x.len() * y.len() <= 200_000,
        "oversized opening grid. Reduce panel resolution or number of openings",
    )?;
    let at = |i: usize, j: usize| j * x.len() + i;
    let mut skip = vec![false; x.len() * y.len()];
    let mut collars = vec![];
    for [lo, hi] in boxes {
        let [a, b] = [lo, hi].map(|p| x.partition_point(|&v| v < p.x - 1e-6));
        let [c, d] = [lo, hi].map(|p| y.partition_point(|&v| v < p.y - 1e-6));
        for j in c..d {
            skip[at(a, j)..at(b, j)].fill(true);
        }
        collars.push((a, b, c, d));
    }
    let mut out = Surface::default();
    // Keep row-major indexing when no cuts are present. Discard nodes
    // surrounded entirely by skipped grid cells so they do not affect bounds.
    let mut idx = vec![usize::MAX; skip.len()];
    for (j, &v) in y.iter().enumerate() {
        for (i, &u) in x.iter().enumerate() {
            if i > 0
                && j > 0
                && skip[at(i, j)]
                && skip[at(i - 1, j)]
                && skip[at(i, j - 1)]
                && skip[at(i - 1, j - 1)]
            {
                continue;
            }
            idx[at(i, j)] = out.insert(Vec2::new(u, v), 0.);
        }
    }
    for j in 0..y.len() - 1 {
        for i in 0..x.len() - 1 {
            if !skip[at(i, j)] {
                let (a, b, c, d) = (
                    idx[at(i, j)],
                    idx[at(i + 1, j)],
                    idx[at(i + 1, j + 1)],
                    idx[at(i, j + 1)],
                );
                out.faces.extend([[a, b, c], [a, c, d]]);
            }
        }
    }
    let perimeter = |a, b, c, d| {
        [
            (a..=b).map(|i| idx[at(i, c)]).collect::<Vec<_>>(),
            (c..=d).map(|j| idx[at(b, j)]).collect(),
            (a..=b).rev().map(|i| idx[at(i, d)]).collect(),
            (c..=d).rev().map(|j| idx[at(a, j)]).collect(),
        ]
    };
    out.walls.extend(perimeter(0, x.len() - 1, 0, y.len() - 1));
    for (cut, (a, b, c, d)) in holes.iter().zip(collars) {
        let mut outer = vec![];
        for side in perimeter(a, b, c, d) {
            outer.extend_from_slice(&side[..side.len() - 1]);
        }
        cut.carve(&mut out, &outer, density)?;
        require(
            out.nodes.len() <= 150_000,
            "oversized panel with openings. Reduce segments",
        )?;
    }
    Ok(out)
}

impl Opening {
    // Every sample stores position and offset direction. Moving the circular
    // arcs and the straight sections together keeps the lip rings concentric.
    fn contour(&self, density: Vec2) -> Result<Vec<(Vec2, Vec2)>> {
        let half = self.size * 0.5;
        let a = half.x * (1. - self.taper.max(0.));
        let b = half.x * (1. + self.taper.min(0.));
        let corners = [
            Vec2::new(-a, -half.y),
            Vec2::new(a, -half.y),
            Vec2::new(b, half.y),
            Vec2::new(-b, half.y),
        ];
        let mut arcs = vec![];
        for i in 0..4 {
            let p = corners[i];
            let u = (p - corners[(i + 3) % 4]).normalize();
            let v = (corners[(i + 1) % 4] - p).normalize();
            let n = -u.perp();
            let m = -v.perp();
            let bisector = (n + m).normalize();
            if self.radius == 0. {
                arcs.push(vec![(p, bisector)]);
                continue;
            }
            let center = p - bisector * (self.radius / n.dot(bisector));
            let angle = n.angle_to(m);
            let steps = (((self.radius + self.transition) * angle * density.max_element()).ceil()
                as usize)
                .clamp(4, 32);
            arcs.push(
                (0..=steps)
                    .map(|k| {
                        let d = n.rotate(Vec2::from_angle(angle * k as f32 / steps as f32));
                        (center + d * self.radius, d)
                    })
                    .collect(),
            );
        }
        let mut points = vec![];
        for i in 0..4 {
            let arc = &arcs[i];
            let (p, n) = *arc.last().unwrap();
            let (q, m) = arcs[(i + 1) % 4][0];
            require(
                (q - p).dot((corners[(i + 1) % 4] - corners[i]).normalize()) >= -1e-6,
                "opening radius is too large for this shape. Reduce radius or taper",
            )?;
            points.extend_from_slice(&arc[..arc.len() - 1]);
            if (q - p).length() < 1e-6 {
                continue;
            }
            let steps = (((q - p) * density).length().ceil() as usize).clamp(1, 1024);
            for k in 0..steps {
                let t = k as f32 / steps as f32;
                points.push((p.lerp(q, t), n.lerp(m, t)));
            }
        }
        Ok(points)
    }

    fn carve(&self, out: &mut Surface, outer: &[usize], density: Vec2) -> Result<()> {
        let contour = self.contour(density)?;
        require(contour.len() >= 3, "opening too small")?;
        let steps = if self.transition == 0. {
            0
        } else {
            ((self.transition * density.max_element()).ceil() as usize).clamp(6, 64)
        };
        require(
            contour.len() * (steps + 1) + out.nodes.len() <= 150_000,
            "opening too dense. Reduce segments, size or transition",
        )?;
        let mut prev = Vec::new();
        for s in 0..=steps {
            let t = s as f32 / steps.max(1) as f32;
            let smooth = t * t * t * (10. + t * (-15. + 6. * t));
            let ring = contour
                .iter()
                .map(|&(p, n)| {
                    out.insert(
                        self.center + p + n * (self.transition * (1. - t)),
                        self.depth * smooth,
                    )
                })
                .collect::<Vec<_>>();
            if s == 0 {
                let start = out.faces.len();
                stitch(out, outer, &ring)?;
                refine(out, start, density)?;
            } else {
                for i in 0..ring.len() {
                    let j = (i + 1) % ring.len();
                    out.faces
                        .extend([[prev[i], prev[j], ring[j]], [prev[i], ring[j], ring[i]]]);
                }
            }
            prev = ring;
        }
        prev.reverse();
        prev.push(prev[0]);
        out.walls.push(prev);
        out.lip_radii.push(self.lip_radius);
        Ok(())
    }
}

// Project the midpoint normal of each convex edge onto the surrounding
// rectangle. The rays are ordered, so the intervening edges form triangle fans.
fn stitch(out: &mut Surface, outer: &[usize], inner: &[usize]) -> Result<()> {
    let pos = |k: usize| out.nodes[k].0;
    let lo = pos(outer[0]);
    let hi = pos(outer[outer.len() / 2]);
    let count = outer.len();
    let mut support = vec![];
    let mut j = 0;
    let err = "cannot triangulate opening collar. Reduce taper or increase resolution";
    for i in 0..inner.len() {
        let a = pos(inner[i]);
        let b = pos(inner[(i + 1) % inner.len()]);
        let n = -(b - a).perp();
        let mid = (a + b) * 0.5;
        let distance = |v: f32, p: f32, l: f32, h: f32| {
            if v == 0. {
                f32::INFINITY
            } else if v > 0. {
                (h - p) / v
            } else {
                (l - p) / v
            }
        };
        let ray = distance(n.x, mid.x, lo.x, hi.x).min(distance(n.y, mid.y, lo.y, hi.y));
        let hit = mid + n * ray;
        // The contour starts on the lower-left arc. Scan cyclically, using
        // the nearest visible corner of the edge intersected by the ray.
        let mut best = None;
        for k in j..j + count {
            let p = pos(outer[k % count]);
            let q = pos(outer[(k + 1) % count]);
            let d = q - p;
            if d.perp_dot(hit - p).abs() > 1e-6 * d.length() || (hit - p).dot(hit - q) > 1e-8 {
                continue;
            }
            for (id, v) in [(k, p), (k + 1, q)] {
                let dist = hit.distance_squared(v);
                if n.dot(v - a) > 0. && best.is_none_or(|(_, old)| dist < old) {
                    best = Some((id, dist));
                }
            }
            if best.is_some() {
                break;
            }
        }
        let (id, _) = best.ok_or(err)?;
        j = id.saturating_sub(1);
        support.push(id % count);
    }
    let mut total = 0;
    for i in 0..inner.len() {
        let k = (i + 1) % inner.len();
        let a = support[i];
        let len = (support[k] + count - a) % count;
        total += len;
        require(total <= count, err)?;
        out.faces.push([outer[a], inner[k], inner[i]]);
        for j in a..a + len {
            out.faces
                .push([outer[j % count], outer[(j + 1) % count], inner[k]]);
        }
    }
    require(total == count, err)
}

// A tapered cut can leave wide wedges of untouched panel between the outer
// lip and its rectangular collar. Bisect long shared edges, then improve
// the angles with local Delaunay flips. Keep both boundary loops fixed.
pub(crate) fn refine(out: &mut Surface, start: usize, density: Vec2) -> Result<()> {
    for _ in 0..48 {
        let mut edges = std::collections::BTreeMap::new();
        let mut shared = vec![];
        for (i, t) in out.faces.iter().enumerate().skip(start) {
            for j in 0..3 {
                let (a, b, c) = (t[j], t[(j + 1) % 3], t[(j + 2) % 3]);
                if let Some((k, d)) = edges.remove(&(b, a)) {
                    shared.push((i, k, a, b, c, d));
                } else {
                    edges.insert((a, b), (i, c));
                }
            }
        }
        let mut changed = false;
        let mut busy = vec![false; out.faces.len() - start];
        for (i, j, a, b, c, d) in shared {
            if busy[i - start] || busy[j - start] {
                continue;
            }
            let [p, q, r, s] = [a, b, c, d].map(|id| out.nodes[id].0 * density);
            let d2 = p.distance_squared(q);
            let angle = |v: Vec2| {
                let (a, b) = (p - v, q - v);
                a.dot(b) / a.perp_dot(b).abs()
            };
            if angle(r) + angle(s) < -1e-4
                && (s - r).perp_dot(q - r) > 0.
                && (r - s).perp_dot(p - s) > 0.
            {
                out.faces[i] = [c, d, b];
                out.faces[j] = [d, c, a];
            } else if d2 > 2.65
                && [p, q]
                    .iter()
                    .all(|v| v.distance_squared(r).max(v.distance_squared(s)) <= d2)
            {
                require(
                    out.nodes.len() < 150_000,
                    "opening collar too dense. Reduce resolution",
                )?;
                let mid = out.insert((out.nodes[a].0 + out.nodes[b].0) * 0.5, 0.);
                out.faces[i] = [a, mid, c];
                out.faces[j] = [b, mid, d];
                out.faces.extend([[mid, b, c], [mid, a, d]]);
            } else {
                continue;
            }
            changed = true;
            busy[i - start] = true;
            busy[j - start] = true;
        }
        if !changed {
            break;
        }
    }
    Ok(())
}

#[test]
fn tapered_collars_preserve_winding_on_nonuniform_grids() {
    for k in 0..24 {
        let w = 2 + (k * 37) % 109;
        let h = 2 + (k * 43) % 109;
        let cut = Opening {
            center: Vec2::new(0.5, 0.5),
            size: Vec2::new(
                0.12 + 0.006 * ((k * 17) % 90) as f32,
                0.12 + 0.006 * ((k * 23) % 90) as f32,
            ),
            depth: 0.03,
            transition: 0.04,
            taper: ((k * 7) % 17) as f32 * 0.1 - 0.8,
            radius: if k % 2 == 0 { 0. } else { 0.01 },
            lip_radius: 0.,
            mirror: false,
        };
        let result = trim(w, h, &[cut]).unwrap_or_else(|e| panic!("{w} {h} {k} {e}"));
        for tri in &result.faces {
            let [a, b, c] = tri.map(|k| result.nodes[k].0);
            assert!(
                (b - a).perp_dot(c - a) > 0.,
                "{w} {h} {k} {a:?} {b:?} {c:?}"
            );
        }
    }
}
