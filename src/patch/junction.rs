use crate::bridge::Continuity;
use serde::Deserialize;

#[derive(Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Join {
    pub edge: String,
    pub target: String,
    #[serde(default)]
    pub continuity: Continuity,
    #[serde(default)]
    pub gap: f32,
    #[serde(default = "whole")]
    pub span: [f32; 2],
    #[serde(default)]
    pub sharp: bool,
    enforce: Option<bool>,
    angle: Option<f32>,
    curvature: Option<f32>,
    width: Option<super::Track>,
}

fn whole() -> [f32; 2] {
    [0., 1.]
}

use super::{Grid, Patch, fade, fraction};
use crate::{
    Mesh, Result, Scene,
    bridge::{Sample, edge},
    geometry::require,
};
use glam::{Vec2, Vec3};

#[derive(Clone, Copy)]
struct Side {
    axis: usize,
    high: bool,
}
impl Side {
    fn new(name: &str) -> Result<Self> {
        let (axis, high) = match name {
            "left" => (0, false),
            "right" => (0, true),
            "front" => (1, false),
            "rear" => (1, true),
            _ => {
                return Err(format!(
                    "E205 join edge '{name}' must be front, rear, left or right"
                ));
            }
        };
        Ok(Self { axis, high })
    }
    fn t(self, uv: Vec2) -> Option<f32> {
        (uv[self.axis] == if self.high { 1. } else { 0. }).then_some(uv[1 - self.axis])
    }
    fn indices(self, n: usize, k: usize, i: usize) -> [usize; 2] {
        let x = if self.high { n - i } else { i };
        if self.axis == 0 { [x, k] } else { [k, x] }
    }
}

struct Link<'a> {
    side: Side,
    rule: &'a Join,
    samples: Vec<Sample>,
    enforce: bool,
}

pub(super) struct Network<'a> {
    fixed: [Option<usize>; 2],
    links: Vec<Link<'a>>,
}
impl<'a> Network<'a> {
    pub(super) fn new(p: &'a Patch, scene: &Scene) -> Result<Self> {
        let mut fixed = [None, None];
        let mut links = vec![];
        require(p.joins.len() <= 16, "at most 16 joins on a patch")?;
        for (i, j) in p.joins.iter().enumerate() {
            let side = Side::new(&j.edge)?;
            let [a, b] = j.span;
            require(
                j.width.as_ref().is_none_or(|w| {
                    w.valid(|v| v.is_finite() && v > 0.) && j.smooth() && j.gap == 0.
                }),
                "flow needs a positive width and a smooth G1 or G2 join without a gap",
            )?;
            require(
                j.angle.is_none_or(|x| (0.0..=180.).contains(&x))
                    && j.curvature.is_none_or(|x| x.is_finite() && x >= 0.),
                "join angle must be 0..180 degrees and curvature must be nonnegative",
            )?;
            require(
                a >= 0. && a < b && b <= 1. && j.gap >= 0. && j.gap.is_finite(),
                "join requires an increasing span in [0,1] and a nonnegative gap",
            )?;
            require(
                !p.joins[..i]
                    .iter()
                    .any(|other| other.edge == j.edge && a <= other.span[1] && other.span[0] <= b),
                "join constraints overlap on one edge. Separate the spans",
            )?;
            let samples = edge(scene, &j.target, false)?;
            let n = samples.len() - 1;
            if !(2..=1024).contains(&n)
                || samples
                    .iter()
                    .enumerate()
                    .any(|(i, s)| (s.t - fraction(i, n)).abs() > 1e-6)
            {
                return Err(format!(
                    "E205 join to {} requires a uniformly sampled edge of 2..1024 spans. Split a common patch before trimming",
                    j.target
                ));
            }
            let axis = 1 - side.axis;
            if fixed[axis].is_some_and(|x| x != n) {
                return Err(format!(
                    "E205 incompatible opposing edge sample counts at {}. Use matching resolutions",
                    j.target
                ));
            }
            fixed[axis] = Some(n);
            if samples.iter().filter(|s| j.covers(s.t)).count() < 2 {
                return Err(format!(
                    "E205 join to {} has no complete edge in requested span. Increase resolution or widen span",
                    j.target
                ));
            }
            links.push(Link {
                side,
                rule: j,
                enforce: j.enforced(p),
                samples,
            });
        }
        Ok(Self { fixed, links })
    }
    pub(super) fn enforced(&self) -> bool {
        self.links.iter().any(|link| link.enforce)
    }
    pub(super) fn dimensions(&self, mut dims: [usize; 2]) -> [usize; 2] {
        for (x, fixed) in dims.iter_mut().zip(self.fixed) {
            if let Some(n) = fixed {
                *x = n;
            }
        }
        dims
    }
    pub(super) fn apply(&self, grid: &mut Grid) -> Result<()> {
        let dims = [grid[0].len() - 1, grid.len() - 1];
        let mut constraints = Vec::new();
        for link in &self.links {
            let side = link.side;
            let j = link.rule;
            let n = dims[side.axis];
            let match_tangent = j.smooth();
            let match_curvature = match_tangent && j.continuity == Continuity::G2;
            if match_tangent && n < if match_curvature { 3 } else { 2 } {
                return Err(format!(
                    "E205 too few cross samples for {:?} join to {}. Increase patch resolution",
                    if match_curvature { "G2" } else { "G1" },
                    j.target
                ));
            }
            for (k, s) in link.samples.iter().enumerate() {
                if !j.covers(s.t) {
                    continue;
                }
                let at = |i| {
                    let [x, y] = side.indices(n, k, i);
                    grid[y][x]
                };
                let delta = at(1) - at(0);
                if (match_tangent || j.gap > 0.) && delta.dot(s.dir) <= 0. {
                    return Err(format!(
                        "E205 {} join to {} at t={:.5} faces back into target. Reverse the cage or choose the opposite edge",
                        j.edge, j.target, s.t
                    ));
                }
                let base = s.p + j.gap * s.dir;
                // Match measured derivatives in arc-length units, applying
                // only the difference to preserve the cage's higher orders.
                // A quintic fade releases the correction into the interior.
                let shift = base - at(0);
                let (tangent, curvature) = if match_tangent {
                    let (dir, acc) = crate::bridge::derivatives(-delta, at(1) - at(2));
                    let bend = if match_curvature {
                        s.curvature - acc
                    } else {
                        Vec3::ZERO
                    };
                    (s.dir + dir, bend)
                } else {
                    (Vec3::ZERO, Vec3::ZERO)
                };
                // A fixed physical transition follows each section individually.
                // Keep the far edge and everything beyond the shoulder fixed.
                let mut reach = (n / 2).max(3).min(n);
                let mut length = 0.;
                if let Some(track) = &j.width {
                    let width = track.at(s.t);
                    require(n >= 3, "flow needs at least three transverse spans")?;
                    for i in 1..=n {
                        length += at(i).distance(at(i - 1));
                        reach = i;
                        if i >= 3 && length >= width {
                            break;
                        }
                    }
                    // If the whole available strip is narrower, use all of it.
                    length = length.min(width.max(at(0).distance(at(3))));
                    require(length > 0., "flow needs a noncollapsed cross-section")?;
                }
                let mut d = 0.;
                for i in 0..reach {
                    let [x, y] = side.indices(n, k, i);
                    let a = grid[y][x];
                    let [px, py] = side.indices(n, k, (i + 1).min(n));
                    let step = a.distance(grid[py][px]);
                    let correction = shift + d * tangent + 0.5 * d * d * curvature;
                    // Hermite basis functions release the position, tangent
                    // and curvature independently with zero residual at W.
                    grid[y][x] += if j.width.is_some() {
                        let t = (d / length).min(1.);
                        let release = (1. - t).powi(3);
                        shift * fade(t)
                            + d * tangent * (1. + 3. * t) * release
                            + 0.5 * d * d * curvature * release
                    } else {
                        correction * fade(fraction(i, reach))
                    };
                    if i == 0 {
                        grid[y][x] = base;
                        constraints.push((x, y, base, j));
                    }
                    d += step;
                }
                if link.enforce && match_tangent && j.gap == 0. {
                    link.constrain_chords(grid, n, k, reach)?;
                }
            }
        }
        for (x, y, base, j) in constraints {
            if grid[y][x].distance(base) > 1e-6 {
                return Err(format!(
                    "E205 conflicting join at {} to {} near sample ({x},{y}). Match the corner or shorten the span",
                    j.edge, j.target
                ));
            }
        }
        Ok(())
    }
}

impl Link<'_> {
    // Impose the sampled derivative conditions on the first two chords.
    // In the outward tangent/bend plane, derivatives() gives
    //     bend = 2 * (sin(a) - sin(b)) / (h0 + h1)
    //     0 = sin(a) + h0 * bend / 2.
    // Solve those equations for the chord directions. Fade any remaining
    // positional correction out beyond the constrained samples.
    fn constrain_chords(&self, grid: &mut Grid, n: usize, k: usize, reach: usize) -> Result<()> {
        let index = |i| self.side.indices(n, k, i);
        let point = |i| {
            let [x, y] = index(i);
            grid[y][x]
        };
        let s = self.samples[k];
        let first = point(0) - point(1);
        let second = point(1) - point(2);
        let (a, b) = (first.length(), second.length());
        let g2 = self.rule.continuity == Continuity::G2;
        let bend = if g2 {
            s.curvature
        } else {
            let (_, acc) = crate::bridge::derivatives(first, second);
            acc - s.dir * s.dir.dot(acc)
        };
        let chord = |scale: f32| -> Result<Vec3> {
            let transverse = -scale * bend;
            let cos2 = 1. - transverse.length_squared();
            if cos2 <= 0. || !cos2.is_finite() {
                return Err(format!(
                    "E205 join to {} at t={:.5} cannot reproduce the bend. Increase cross resolution",
                    self.rule.target, s.t
                ));
            }
            Ok(-s.dir * cos2.sqrt() + transverse)
        };
        // At the minimum G1 resolution the second endpoint belongs to the
        // opposite boundary. Leave it fixed and let final verification decide.
        if n == 2 {
            return Ok(());
        }
        let p1 = point(0) - a * chord(0.5 * a)?;
        let p2 = p1 - b * chord(a + 0.5 * b)?;
        let shift = p2 - point(2);
        let [x, y] = index(1);
        grid[y][x] = p1;
        for i in 2..reach {
            let [x, y] = index(i);
            grid[y][x] += shift * fade(fraction(i - 2, reach - 2));
        }
        Ok(())
    }
}

impl Join {
    fn enforced(&self, patch: &Patch) -> bool {
        self.enforce
            .unwrap_or(patch.network.is_some() || self.width.is_some())
    }
    pub(crate) fn limits(&self, patch: &Patch) -> (bool, f32, f32) {
        (
            self.enforced(patch),
            self.angle.unwrap_or(1.),
            self.curvature.unwrap_or(0.5),
        )
    }
    fn covers(&self, t: f32) -> bool {
        t >= self.span[0] && t <= self.span[1]
    }
    fn smooth(&self) -> bool {
        !self.sharp && self.continuity != Continuity::G0
    }
}

// A triangle fan at a cut edge sees only one side of the curvature.
// Estimate the tangent at the edge itself, instead of half a cell in.
fn boundary_normals(mesh: &mut Mesh, back: Vec3) {
    // Untrimmed rectangular patch. First triangle references 0, 1, w+1.
    let width = *mesh.triangles[0].iter().max().unwrap() - 1;
    let height = mesh.points.len() / 2 / width;
    for (t, &chart) in mesh.charts.iter().enumerate() {
        if chart != 0 {
            continue;
        }
        for (&idx, n) in mesh.triangles[t].iter().zip(&mut mesh.normals[t]) {
            let (i, j) = (idx % width, idx / width);
            if i > 0 && j > 0 && i + 1 < width && j + 1 < height {
                continue;
            }
            let diff = |k: usize, count: usize, stride: usize| {
                let p = mesh.points[idx];
                if k == 0 {
                    4. * (mesh.points[idx + stride] - p) - (mesh.points[idx + 2 * stride] - p)
                } else if k + 1 == count {
                    4. * (p - mesh.points[idx - stride]) - (p - mesh.points[idx - 2 * stride])
                } else {
                    mesh.points[idx + stride] - mesh.points[idx - stride]
                }
            };
            let mut out = diff(i, width, 1)
                .cross(diff(j, height, width))
                .normalize_or_zero();
            if out.dot(back) > 0. {
                out = -out;
            }
            if out.dot(*n) > 0.90 {
                *n = out;
            }
        }
    }
}

// Copy source shading normals after hard-wall splits, before generating
// tangents. Only front skin corners participate; never smooth the return wall.
pub(crate) fn shade(part: &crate::spec::Part, mesh: &mut Mesh, scene: &Scene) -> Result<()> {
    // A fitted panel and its untrimmed neighbour must both use the same
    // boundary derivative. A shallow closing wall can lie within the angle
    // threshold for automatic smoothing and pollute one side of the joint.
    // Exclude post-modified grids and deliberate creases. Use only perimeter
    // skin corners, never the closing wall or any opening lip.
    if let crate::spec::Form::Panel {
        rows,
        back,
        tolerance: None,
        ..
    } = &part.form
        && part.shading == crate::spec::Shading::Auto
        && part.modifiers.is_empty()
        && part.regions.is_empty()
        && part.split.is_none()
        && part.returns.is_empty()
    {
        for (i, &chart) in mesh.charts.iter().enumerate() {
            if chart != 0 {
                continue;
            }
            let [a, b, c] = mesh.triangles[i].map(|idx| mesh.points[idx]);
            let face = (b - a).cross(c - a).normalize_or_zero();
            for (q, n) in mesh.wrapped[i].into_iter().zip(&mut mesh.normals[i]) {
                if q.min_element() == 0. || q.max_element() == 1. {
                    let skin = crate::regions::sample(rows, *back, q).1;
                    if skin.dot(face) > 0.9 {
                        *n = skin;
                    }
                }
            }
        }
    }
    let crate::spec::Form::Patch(p) = &part.form else {
        return Ok(());
    };
    if part.shading == crate::spec::Shading::Auto
        && p.span.is_some()
        && p.openings.is_empty()
        && part.regions.is_empty()
        && part.split.is_none()
        && part.modifiers.is_empty()
        && !matches!(p.continuity, super::Continuity::G0)
    {
        boundary_normals(mesh, p.back);
    }
    if p.joins.is_empty() {
        return Ok(());
    }
    require(
        part.on.is_none()
            && part.offset == Vec3::ZERO
            && part.rotate == Vec3::ZERO
            && part.radial.is_none()
            && part.modifiers.is_empty()
            && part.spin.is_none()
            && part.behind.is_none(),
        "joined patches use world coordinates. Remove transforms and post-surface modifiers from the receiving patch",
    )?;
    for j in &p.joins {
        let side = Side::new(&j.edge)?;
        let (name, src) = j
            .target
            .split_once('.')
            .ok_or("E205 join target requires part.edge")?;
        let source = Side::new(src)?;
        let host = scene.parts.get(name).ok_or("E205 missing join target")?;
        let mut normals = std::collections::BTreeMap::new();
        for &(i, uv) in &host.mesh.skin {
            for (q, n) in uv.into_iter().zip(host.mesh.normals[i]) {
                if let Some(t) = source.t(q) {
                    normals.insert(t.to_bits(), host.frame.q * n);
                }
            }
        }
        for (i, &chart) in mesh.charts.iter().enumerate() {
            if chart != 0 {
                continue;
            }
            for (q, n) in mesh.wrapped[i].into_iter().zip(&mut mesh.normals[i]) {
                let Some(t) = side.t(q).filter(|&t| j.covers(t)) else {
                    continue;
                };
                let Some(&target) = normals.get(&t.to_bits()) else {
                    return Err(format!(
                        "E205 join to {} unmatched at t={t:.5}. Move cuts off the joined patch or split a common footprint",
                        j.target
                    ));
                };
                if j.smooth() {
                    require(
                        target.dot(*n) > 0.,
                        "join surface normals oppose one another. Correct the back vector",
                    )?;
                    *n = target;
                }
            }
        }
    }
    Ok(())
}
