//! Freeform panels. Author a sparse interpolation cage or four boundary
//! curves, fair the cage, then evaluate sculpting in the same UV domain at
//! each LOD. Displace against back to preserve the shell's projection.
//!
//! The unsculpted tensor product is C0, C1 or C2 across its interior knot
//! lines. Those bounds imply the corresponding geometric continuity only
//! where the parameterization is regular. They do not constrain adjacent
//! parts, sampled triangles, walls, or later edits.
use crate::{Mesh, Result, geometry::require};
use glam::{Vec2, Vec3};
use serde::Deserialize;

pub(crate) mod fair;
mod junction;
mod network;
mod polish;
mod roll;
mod shoulder;
mod turn;
pub(crate) use junction::{Join, shade};
type Grid = Vec<Vec<Vec3>>;

#[derive(Deserialize, Clone, PartialEq)]
#[serde(untagged)]
enum Boundary {
    Points(Vec<Vec3>),
    Reference(String),
}

impl Patch {
    pub(crate) fn dependencies(&self) -> impl Iterator<Item = &str> {
        self.boundary_references()
            .map(|(_, r)| r)
            .chain(self.joins.iter().map(|j| j.target.as_str()))
    }

    pub(crate) fn boundary_references(&self) -> impl Iterator<Item = (&'static str, &str)> {
        ["front", "rear", "left", "right"]
            .into_iter()
            .zip(self.edges.iter().flatten())
            .filter_map(|(name, edge)| match edge {
                Boundary::Reference(r) => Some((name, r.as_str())),
                Boundary::Points(_) => None,
            })
    }

    fn boundary_grid(
        &self,
        edges: &[Boundary; 4],
        scene: &crate::Scene,
        u: usize,
        v: usize,
    ) -> Result<Grid> {
        let referenced = self.boundary_references().next().is_some();
        let curve = |i: usize, steps: usize| match &edges[i] {
            Boundary::Points(points) => {
                require(
                    (2..=128).contains(&points.len()),
                    "patch boundary needs 2..128 landmarks",
                )?;
                if !referenced {
                    return Ok(points.clone());
                }
                let spline = Spline::new(points.clone(), self.continuity);
                Ok((0..=steps).map(|k| spline.at(fraction(k, steps))).collect())
            }
            Boundary::Reference(r) => crate::bridge::boundary(scene, r, steps),
        };
        coons(&[curve(0, u)?, curve(1, u)?, curve(2, v)?, curve(3, v)?])
    }
}

#[derive(Clone, Copy, Default, Deserialize, PartialEq)]
enum Continuity {
    #[serde(alias = "g0")]
    G0,
    #[serde(alias = "g1")]
    G1,
    #[default]
    #[serde(alias = "g2")]
    G2,
}

#[derive(Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Patch {
    #[serde(default, deserialize_with = "fair::optional_rows")]
    rows: Option<Grid>,
    network: Option<network::Guides>,
    #[serde(skip)]
    pub(crate) guide_origins: serde_json::Value,
    edges: Option<[Boundary; 4]>,
    pub(crate) back: Vec3,
    #[serde(default)]
    pub(crate) normal_offset: bool,
    #[serde(default)]
    pub(crate) joins: Vec<Join>,
    span: Option<[Vec2; 2]>,
    tolerance: Option<f32>,
    screen: Option<Screen>,
    #[serde(default)]
    locks: Vec<Lock>,
    #[serde(default)]
    symmetry: bool,
    #[serde(default)]
    fairness: f32,
    #[serde(default)]
    relax: f32,
    resolution: Option<[usize; 2]>,
    #[serde(default)]
    continuity: Continuity,
    #[serde(default)]
    features: Vec<Feature>,
    #[serde(default)]
    pub(crate) openings: Vec<crate::openings::Opening>,
}

#[derive(Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Screen {
    error: f32,
    distances: [f32; 3],
    height: usize,
    fov: f32,
}

#[derive(Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
struct Lock {
    path: Vec<Vec2>,
    width: f32,
    #[serde(default)]
    metric: bool,
}

#[derive(Deserialize, Clone, PartialEq)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Feature {
    Polish(polish::Polish),
    Crown { height: f32 },
    Inflate(Region),
    Bulge(Region),
    Emboss(Region),
    Depress(Region),
    Inset(Region),
    TurnEdge(turn::Turn),
    RollEdge(roll::Roll),
    Shoulder(shoulder::Shoulder),
    SectionProfile(shoulder::Profile),
    Ridge(Stroke),
    Groove(Stroke),
    Crease(Stroke),
    Pinch(Stroke),
}

#[derive(Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
struct Region {
    center: Vec2,
    radii: Vec2,
    height: Option<f32>,
    depth: Option<f32>,
    falloff: Option<f32>,
    #[serde(default)]
    mirror: bool,
}

#[derive(Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
struct Stroke {
    path: Vec<Vec2>,
    height: Option<Track>,
    depth: Option<Track>,
    amount: Option<Track>,
    width: Track,
    until_lod: Option<usize>,
    #[serde(default)]
    metric: bool,
    sharpness: Option<f32>,
    #[serde(default)]
    mirror: bool,
}

#[derive(Deserialize, Clone, PartialEq)]
#[serde(untagged)]
enum Track {
    Constant(f32),
    Keys(Vec<f32>),
}

fn fraction(i: usize, n: usize) -> f32 {
    i as f32 / n as f32
}

fn unit(x: f32) -> bool {
    (0.0..=1.0).contains(&x)
}

fn inside(p: Vec2) -> bool {
    unit(p.x) && unit(p.y)
}

// Equally spaced knots. G0 is a linear interpolant, G1 stores first
// derivatives at the knots, G2 stores the second derivatives.
struct Spline {
    values: Vec<Vec3>,
    derivatives: Vec<Vec3>,
    continuity: Continuity,
}

impl Spline {
    fn new(values: Vec<Vec3>, continuity: Continuity) -> Self {
        let n = values.len();
        let derivatives = match continuity {
            Continuity::G0 => vec![],
            Continuity::G1 => (0..n)
                .map(|i| {
                    let left = i.saturating_sub(1);
                    let right = (i + 1).min(n - 1);
                    (values[right] - values[left]) / (right - left) as f32
                })
                .collect(),
            Continuity::G2 => Self::natural(&values),
        };
        Self {
            values,
            derivatives,
            continuity,
        }
    }

    // Thomas solve for the natural cubic, with zero endpoint curvature.
    fn natural(values: &[Vec3]) -> Vec<Vec3> {
        let n = values.len();
        let mut second = vec![Vec3::ZERO; n];
        let mut inv = vec![0.; n];
        for i in 1..n - 1 {
            inv[i] = 1. / (4. - inv[i - 1]);
            let delta = (values[i + 1] - values[i]) - (values[i] - values[i - 1]);
            second[i] = (6. * delta - second[i - 1]) * inv[i];
        }
        for i in (1..n - 1).rev() {
            second[i] = second[i] - inv[i] * second[i + 1];
        }
        second
    }

    // First and second derivatives in knot units. The scale cancels in
    // normal curvature and the tangent-plane normal.
    fn derivatives_at(&self, t: f32) -> [Vec3; 2] {
        let n = self.values.len() - 1;
        let x = t * n as f32;
        let i = (x as usize).min(n - 1);
        let b = x - i as f32;
        let a = 1. - b;
        let delta = self.values[i + 1] - self.values[i];
        let d = &self.derivatives;
        match self.continuity {
            Continuity::G0 => [delta, Vec3::ZERO],
            Continuity::G1 => [
                6. * a * b * delta + a * (1. - 3. * b) * d[i] + b * (3. * b - 2.) * d[i + 1],
                (6. - 12. * b) * delta + (6. * b - 4.) * d[i] + (6. * b - 2.) * d[i + 1],
            ],
            Continuity::G2 => [
                delta + ((1. - 3. * a * a) * d[i] + (3. * b * b - 1.) * d[i + 1]) / 6.,
                d[i].lerp(d[i + 1], b),
            ],
        }
    }

    fn at(&self, t: f32) -> Vec3 {
        let n = self.values.len() - 1;
        let x = t * n as f32;
        let i = (x as usize).min(n - 1);
        let b = x - i as f32;
        let a = 1. - b;
        let (p, q) = (self.values[i], self.values[i + 1]);
        let d = &self.derivatives;
        match self.continuity {
            Continuity::G0 => p.lerp(q, b),
            Continuity::G1 => p.lerp(q, b * b * (3. - 2. * b)) + a * b * (a * d[i] - b * d[i + 1]),
            Continuity::G2 => {
                p.lerp(q, b) + ((a * a * a - a) * d[i] + (b * b * b - b) * d[i + 1]) / 6.
            }
        }
    }
}

// Transfinite interpolation. Matching numbers of opposing landmarks ensure
// that the tensor spline reproduces each input boundary exactly.
fn coons([front, rear, left, right]: &[Vec<Vec3>; 4]) -> Result<Grid> {
    let (w, h) = (front.len(), left.len());
    require(
        rear.len() == w && right.len() == h,
        "patch edges need 2..128 landmarks per edge and matching opposite counts",
    )?;
    require(
        [
            (front[0], left[0]),
            (front[w - 1], right[0]),
            (rear[0], left[h - 1]),
            (rear[w - 1], right[h - 1]),
        ]
        .into_iter()
        .all(|(a, b)| a.distance(b) <= 1e-6),
        "patch corners must coincide. Order front and rear left to right, sides front to rear",
    )?;
    let mut net = vec![vec![Vec3::ZERO; w]; h];
    for j in 0..h {
        let v = fraction(j, h - 1);
        let dl = left[j] - front[0].lerp(rear[0], v);
        let dr = right[j] - front[w - 1].lerp(rear[w - 1], v);
        for i in 0..w {
            net[j][i] = front[i].lerp(rear[i], v) + dl.lerp(dr, fraction(i, w - 1));
        }
    }
    Ok(net)
}

fn laplace(grid: &Grid, i: usize, j: usize) -> Vec3 {
    (grid[j][i - 1] + grid[j][i + 1] + grid[j - 1][i] + grid[j + 1][i]) * 0.25 - grid[j][i]
}

// Minimize squared discrete Laplacian energy on the cage interior. The
// normalized operator has spectral radius <= 2, so a 0.2 step is stable.
// Boundary landmarks remain pinned and sculpted details are applied later.
fn smooth(net: &mut Grid, relax: f32, fairness: f32) {
    if relax == 0. && fairness == 0. {
        return;
    }
    let (w, h) = (net[0].len(), net.len());
    let mut delta = vec![vec![Vec3::ZERO; w]; h];
    for (weight, fair) in [(relax, false), (fairness, true)] {
        if weight == 0. {
            continue;
        }
        for _ in 0..8 {
            for (j, row) in delta.iter_mut().enumerate().take(h - 1).skip(1) {
                for (i, p) in row.iter_mut().enumerate().take(w - 1).skip(1) {
                    *p = laplace(net, i, j);
                }
            }
            for j in 1..h - 1 {
                for i in 1..w - 1 {
                    net[j][i] += weight
                        * if fair {
                            -0.2 * laplace(&delta, i, j)
                        } else {
                            0.45 * delta[j][i]
                        };
                }
            }
        }
    }
}

fn prepare(p: &Patch, net: &mut Grid) -> Result<()> {
    require(
        unit(p.relax) && unit(p.fairness),
        "patch relax and fairness must be 0..1",
    )?;
    if p.symmetry {
        require(p.back.x == 0., "symmetric patch needs back.x = 0")?;
        let reflect = Vec3::new(-1., 1., 1.);
        for row in &mut *net {
            for i in 0..row.len().div_ceil(2) {
                let j = row.len() - 1 - i;
                row[i] = (row[i] + reflect * row[j]) * 0.5;
                row[j] = reflect * row[i];
            }
        }
    }
    smooth(net, p.relax, p.fairness);
    Ok(())
}

/// Analytic normal curvature of the fair, unsculpted tensor patch. A named
/// boundary sampled from another mesh is deliberately left unmeasured.
pub(crate) fn base_curvature(p: &Patch, uv: Vec2, axis: usize) -> Option<f32> {
    if axis > 1 || !inside(uv) {
        return None;
    }
    let [lo, hi] = p.span.unwrap_or([Vec2::ZERO, Vec2::ONE]);
    let q = lo + (hi - lo) * uv;
    if let Some(guides) = &p.network {
        return guides.solve(p).ok()?.curvature(q, axis, p);
    }
    let mut net = match (&p.rows, &p.edges) {
        (Some(rows), None) => rows.clone(),
        (None, Some(edges)) => {
            let mut curves = [const { Vec::new() }; 4];
            for (dst, src) in curves.iter_mut().zip(edges) {
                let Boundary::Points(points) = src else {
                    return None;
                };
                if points.len() < 2 {
                    return None;
                }
                *dst = points.clone();
            }
            coons(&curves).ok()?
        }
        _ => return None,
    };
    let w = net.first()?.len();
    if w < 2 || net.len() < 2 || net.iter().any(|r| r.len() != w) {
        return None;
    }
    prepare(p, &mut net).ok()?;
    let rows = net
        .into_iter()
        .map(|r| Spline::new(r, p.continuity))
        .collect::<Vec<_>>();
    let v = Spline::new(rows.iter().map(|r| r.at(q.x)).collect(), p.continuity);
    let [dv, dvv] = v.derivatives_at(q.y);
    let u = |order: usize| {
        Spline::new(
            rows.iter().map(|r| r.derivatives_at(q.x)[order]).collect(),
            p.continuity,
        )
        .at(q.y)
    };
    let du = u(0);
    let mut normal = du.cross(dv).try_normalize()?;
    if normal.dot(p.back) > 0. {
        normal = -normal;
    }
    let value = if axis == 0 {
        normal.dot(u(1)) / du.length_squared()
    } else {
        normal.dot(dvv) / dv.length_squared()
    };
    value.is_finite().then_some(value)
}

fn base(p: &Patch, u: usize, v: usize, scene: &crate::Scene) -> Result<Grid> {
    if let Some(guides) = &p.network {
        let mut grid = guides.solve(p)?.sample(u, v);
        prepare(p, &mut grid)?;
        return Ok(grid);
    }
    let mut net = match (&p.rows, &p.edges) {
        (Some(rows), None) => {
            let w = rows.first().map_or(0, Vec::len);
            require(
                (2..=128).contains(&rows.len())
                    && (2..=128).contains(&w)
                    && rows.iter().all(|row| row.len() == w),
                "patch rows need a rectangular 2x2..128x128 control grid",
            )?;
            rows.clone()
        }
        (None, Some(edges)) => p.boundary_grid(edges, scene, u, v)?,
        _ => return Err("E200 patch requires exactly one of rows, edges or network".into()),
    };
    prepare(p, &mut net)?;
    let rows = net
        .into_iter()
        .map(|row| Spline::new(row, p.continuity))
        .collect::<Vec<_>>();
    let mut grid = vec![vec![Vec3::ZERO; u + 1]; v + 1];
    for i in 0..=u {
        let col = Spline::new(
            rows.iter().map(|row| row.at(fraction(i, u))).collect(),
            p.continuity,
        );
        for (j, row) in grid.iter_mut().enumerate() {
            row[i] = col.at(fraction(j, v));
        }
    }
    Ok(grid)
}

impl Track {
    fn valid(&self, check: impl Fn(f32) -> bool) -> bool {
        match self {
            Self::Constant(x) => check(*x),
            Self::Keys(k) => (2..=128).contains(&k.len()) && k.iter().copied().all(check),
        }
    }

    // Shape-preserving Hermite avoids overshooting a requested width or
    // introducing a sign flip where a ridge fades into the surface.
    fn at(&self, t: f32) -> f32 {
        match self {
            Self::Constant(x) => *x,
            Self::Keys(k) => {
                let x = t * (k.len() - 1) as f32;
                let i = (x as usize).min(k.len() - 2);
                let tangent = |j| {
                    if j == 0 || j == k.len() - 1 {
                        return 0.;
                    }
                    let a: f32 = k[j] - k[j - 1];
                    let b = k[j + 1] - k[j];
                    if a * b > 0. { 2. * a * b / (a + b) } else { 0. }
                };
                let b = x - i as f32;
                let a = 1. - b;
                k[i] + (k[i + 1] - k[i]) * b * b * (3. - 2. * b)
                    + a * b * (a * tangent(i) - b * tangent(i + 1))
            }
        }
    }
}

struct Curve {
    spline: Spline,
    samples: Vec<Vec2>,
}

impl Curve {
    fn new(path: &[Vec2]) -> Result<Self> {
        require(
            (2..=64).contains(&path.len())
                && path.iter().copied().all(inside)
                && path.windows(2).all(|p| p[0].distance_squared(p[1]) > 1e-12),
            "patch path needs 2..64 distinct consecutive points in [0,1] UV",
        )?;
        let spline = Spline::new(path.iter().map(|p| p.extend(0.)).collect(), Continuity::G2);
        let n = if path.len() == 2 {
            1
        } else {
            4 * (path.len() - 1)
        };
        let samples = (0..=n)
            .map(|i| spline.at(fraction(i, n)).truncate())
            .collect();
        Ok(Self { spline, samples })
    }

    // Get a seed from the closest chord, then project onto the actual cubic
    // by minimizing squared distance. Clamp Newton steps to the local span.
    fn nearest(&self, p: Vec2) -> (f32, Vec2) {
        let n = (self.samples.len() - 1) as f32;
        let mut t = 0.;
        let mut best = f32::INFINITY;
        for (i, pair) in self.samples.windows(2).enumerate() {
            let d = pair[1] - pair[0];
            let u = ((p - pair[0]).dot(d) / d.length_squared().max(1e-20)).clamp(0., 1.);
            let dsq = p.distance_squared(pair[0] + u * d);
            if dsq < best {
                best = dsq;
                t = (i as f32 + u) / n;
            }
        }
        let s = &self.spline;
        let spans = (s.values.len() - 1) as f32;
        if spans > 1. {
            for _ in 0..4 {
                let x = t * spans;
                let i = (x as usize).min(s.values.len() - 2);
                let b = x - i as f32;
                let a = 1. - b;
                let curve = s.at(t).truncate();
                let velocity = (s.values[i + 1] - s.values[i]
                    + ((1. - 3. * a * a) * s.derivatives[i]
                        + (3. * b * b - 1.) * s.derivatives[i + 1])
                        / 6.)
                    .truncate();
                let accel = s.derivatives[i].lerp(s.derivatives[i + 1], b).truncate();
                let divisor = velocity.length_squared() + (curve - p).dot(accel);
                if divisor < 1e-12 {
                    break;
                }
                let step = ((curve - p).dot(velocity) / divisor).clamp(-0.25, 0.25);
                t = (t - step / spans).clamp(0., 1.);
                if step.abs() < 1e-6 {
                    break;
                }
            }
        }
        (t, s.at(t).truncate())
    }
}

// A metric stroke is evaluated on the *current* sampled skin. Project in
// 3D so a skewed UV grid does not inflate the width on diagonal segments.
struct MetricPath<'a> {
    curve: &'a Curve,
    grid: &'a Grid,
    mirrored: bool,
    samples: Vec<Vec3>,
}
impl<'a> MetricPath<'a> {
    fn new(curve: &'a Curve, grid: &'a Grid, mirrored: bool) -> Self {
        let n = (curve.samples.len() * 2).max(32);
        let mut path = Self {
            curve,
            grid,
            mirrored,
            samples: vec![],
        };
        path.samples = (0..=n).map(|i| path.point(fraction(i, n))).collect();
        path
    }
    fn point(&self, t: f32) -> Vec3 {
        lookup(
            self.grid,
            reflect(self.curve.spline.at(t).truncate(), self.mirrored),
        )
    }
    fn nearest(&self, uv: Vec2) -> (f32, Vec2, f32) {
        let p = lookup(self.grid, reflect(uv, self.mirrored));
        let n = (self.samples.len() - 1) as f32;
        let mut t = 0.;
        let mut best = f32::INFINITY;
        for (i, pair) in self.samples.windows(2).enumerate() {
            let d = pair[1] - pair[0];
            let u = ((p - pair[0]).dot(d) / d.length_squared().max(1e-20)).clamp(0., 1.);
            let dsq = p.distance_squared(pair[0] + u * d);
            if dsq < best {
                best = dsq;
                t = (i as f32 + u) / n;
            }
        }
        // Reproject on shorter chords near curved areas and grid crossings.
        for h in [0.2 / n, 0.04 / n, 0.008 / n] {
            let (lo, hi) = ((t - h).max(0.), (t + h).min(1.));
            let x = self.point(lo);
            let d = self.point(hi) - x;
            let u = ((p - x).dot(d) / d.length_squared().max(1e-20)).clamp(0., 1.);
            t = lo + (hi - lo) * u;
        }
        (
            t,
            self.curve.spline.at(t).truncate(),
            p.distance(self.point(t)),
        )
    }
}

// Quintic smootherstep, C2 at both ends of the transition.
fn fade(x: f32) -> f32 {
    let a = (1. - x).clamp(0., 1.);
    a * a * a * (10. + a * (-15. + 6. * a))
}

fn apply(grid: &mut Grid, mirror: bool, mut edit: impl FnMut(Vec2, bool, &mut Vec3)) {
    let (u, v) = (grid[0].len() - 1, grid.len() - 1);
    for (j, row) in grid.iter_mut().enumerate() {
        for (i, p) in row.iter_mut().enumerate() {
            edit(Vec2::new(fraction(i, u), fraction(j, v)), false, p);
            if mirror {
                edit(Vec2::new(fraction(u - i, u), fraction(j, v)), true, p);
            }
        }
    }
}

fn lookup(grid: &Grid, uv: Vec2) -> Vec3 {
    let (u, v) = (grid[0].len() - 1, grid.len() - 1);
    let xy = uv.clamp(Vec2::ZERO, Vec2::ONE) * Vec2::new(u as f32, v as f32);
    let (i, j) = ((xy.x as usize).min(u - 1), (xy.y as usize).min(v - 1));
    let a = xy.x - i as f32;
    grid[j][i]
        .lerp(grid[j][i + 1], a)
        .lerp(grid[j + 1][i].lerp(grid[j + 1][i + 1], a), xy.y - j as f32)
}

impl Feature {
    fn sculpt(&self, grid: &mut Grid, out: Vec3) -> Result<()> {
        match self {
            Self::Polish(s) => s.sculpt(grid, out)?,
            Self::TurnEdge(s) => s.sculpt(grid, out)?,
            Self::RollEdge(s) => s.sculpt(grid, out)?,
            Self::Shoulder(s) => s.sculpt(grid, out)?,
            Self::SectionProfile(s) => s.sculpt(grid, out)?,
            Self::Crown { height } => {
                require(
                    height.is_finite() && *height > 0.,
                    "crown needs a positive height",
                )?;
                apply(grid, false, |uv, _, p| {
                    // Vanishing displacement and slope on all four boundaries.
                    let b = 16. * uv.x * (1. - uv.x) * uv.y * (1. - uv.y);
                    *p += out * (*height * b * b);
                })
            }
            Self::Inflate(r)
            | Self::Bulge(r)
            | Self::Emboss(r)
            | Self::Depress(r)
            | Self::Inset(r) => {
                let raised = matches!(self, Self::Inflate(_) | Self::Bulge(_) | Self::Emboss(_));
                let amount = match (raised, r.height, r.depth) {
                    (true, Some(x), None) if x > 0. => x,
                    (false, None, Some(x)) if x > 0. => -x,
                    _ => {
                        return Err(if raised {
                            "E200 specify a positive height"
                        } else {
                            "E200 specify a positive depth"
                        }
                        .into());
                    }
                };
                let flat = matches!(self, Self::Emboss(_) | Self::Inset(_));
                let falloff = r.falloff.unwrap_or(if flat { 0.25 } else { 1. });
                require(
                    inside(r.center) && r.radii.min_element() > 0. && unit(falloff) && falloff > 0.,
                    "patch region needs center in [0,1] UV, positive radii and 0 < falloff <= 1",
                )?;
                apply(grid, r.mirror, |uv, _, p| {
                    let d = ((uv - r.center) / r.radii).length();
                    *p += out * (amount * fade((d - 1.) / falloff + 1.));
                });
            }
            Self::Ridge(s) | Self::Groove(s) | Self::Crease(s) | Self::Pinch(s) => {
                let pinch = matches!(self, Self::Pinch(_));
                let ridge = matches!(self, Self::Ridge(_));
                let size = match (&s.height, &s.depth, &s.amount) {
                    (Some(h), None, None) if ridge => h,
                    (None, Some(d), None) if !ridge && !pinch => d,
                    (None, None, Some(x)) if pinch => x,
                    _ => return Err(
                        "E200 use height for ridge, depth for groove or crease, amount for pinch"
                            .into(),
                    ),
                };
                let sharpness = s.sharpness.unwrap_or(if matches!(self, Self::Crease(_)) {
                    0.85
                } else {
                    0.
                });
                require(
                    unit(sharpness)
                        && s.width.valid(|x| x > 0.)
                        && size.valid(|x| x >= 0. && (!pinch || x < 1.)),
                    "patch stroke needs 0..1 sharpness, positive width, nonnegative height/depth or 0 <= amount < 1. Use a scalar or 2..128 keys",
                )?;
                let curve = Curve::new(&s.path)?;
                let saved = (pinch || s.metric).then(|| grid.clone());
                let paths = s.metric.then(|| {
                    [false, true].map(|m| MetricPath::new(&curve, saved.as_ref().unwrap(), m))
                });
                apply(grid, s.mirror, |uv, mirrored, p| {
                    let (t, q, dist) = if let Some(paths) = &paths {
                        paths[mirrored as usize].nearest(uv)
                    } else {
                        let (t, q) = curve.nearest(uv);
                        (t, q, uv.distance(q))
                    };
                    let width = s.width.at(t);
                    let d = dist / width;
                    if d >= 1. {
                        return;
                    }
                    let weight = size.at(t) * fade(d) / (1. + sharpness * sharpness * 36. * d * d);
                    if pinch {
                        let source = saved.as_ref().unwrap();
                        let map = |a: Vec2| reflect(a, mirrored);
                        let edge = if s.metric {
                            let q = map(uv);
                            [
                                Vec2::new(0., q.y),
                                Vec2::new(1., q.y),
                                Vec2::new(q.x, 0.),
                                Vec2::new(q.x, 1.),
                            ]
                            .map(|x| lookup(source, x).distance(lookup(source, q)))
                            .into_iter()
                            .fold(f32::INFINITY, f32::min)
                        } else {
                            uv.min(Vec2::ONE - uv).min_element()
                        };
                        let target = uv.lerp(q, weight * (1. - fade(edge / width)));
                        // Hold sculpted heights fixed as samples contract
                        // laterally, so pinching after a ridge narrows it.
                        let delta = lookup(source, map(target)) - lookup(source, map(uv));
                        *p += delta - out * out.dot(delta);
                    } else {
                        *p += out * if ridge { weight } else { -weight };
                    }
                });
            }
        }
        Ok(())
    }
}

impl Screen {
    pub(crate) fn tolerance(&self, lod: usize) -> Result<f32> {
        require(
            self.error > 0.
                && self.distances.iter().all(|d| *d > 0.)
                && self.height > 0
                && self.fov > 0.
                && self.fov < 180.,
            "screen needs positive error, three positive distances, viewport height and 0 < vertical fov < 180",
        )?;
        Ok(
            self.error * 2. * self.distances[lod] * (0.5 * self.fov.to_radians()).tan()
                / self.height as f32,
        )
    }
}

fn crop(grid: &Grid, [a, b]: [Vec2; 2], [u, v]: [usize; 2]) -> Grid {
    (0..=v)
        .map(|j| {
            (0..=u)
                .map(|i| {
                    lookup(
                        grid,
                        a + (b - a) * Vec2::new(fraction(i, u), fraction(j, v)),
                    )
                })
                .collect()
        })
        .collect()
}

// Bound error against every full grid vertex and the *actual* emitted
// triangle diagonal, not a smoothed bilinear approximation.
fn within(source: &Grid, candidate: &Grid, tolerance: f32) -> bool {
    let (u, v) = (candidate[0].len() - 1, candidate.len() - 1);
    source.iter().enumerate().all(|(j, row)| {
        let y = fraction(j, source.len() - 1) * v as f32;
        let k = (y as usize).min(v - 1);
        let b = y - k as f32;
        row.iter().enumerate().all(|(i, p)| {
            let x = fraction(i, row.len() - 1) * u as f32;
            let l = (x as usize).min(u - 1);
            let a = x - l as f32;
            let q = (1. - a.max(b)) * candidate[k][l]
                + (a - b).max(0.) * candidate[k][l + 1]
                + a.min(b) * candidate[k + 1][l + 1]
                + (b - a).max(0.) * candidate[k + 1][l];
            p.distance_squared(q) <= tolerance * tolerance
        })
    })
}

// A persistent level change needs samples on the wall as well as both flats.
// Measure the worst projected pitch of the *unsculpted* skin. Refining only
// across a section preserves the existing station grid and authored UVs.
fn section_resolution(p: &Patch, grid: &Grid, out: Vec3, lod: usize) -> Result<[usize; 2]> {
    let source = [grid[0].len() - 1, grid.len() - 1];
    let mut resolution = source;
    let mut widths = [f32::INFINITY; 2];
    for (i, feature) in p.features.iter().enumerate() {
        let (axis, width) = match feature {
            Feature::TurnEdge(s) => s.detail(),
            Feature::RollEdge(s) => s.detail(),
            Feature::Shoulder(s) => s.detail(),
            Feature::SectionProfile(s) => s.detail(),
            _ => continue,
        }
        .map_err(|e| format!("{e} (patch feature {i})"))?;
        widths[axis] = widths[axis].min(width);
    }
    for (axis, width) in widths.into_iter().enumerate() {
        if width.is_infinite() {
            continue;
        }
        let mut pitch = 0_f32;
        for (j, row) in grid.iter().enumerate() {
            for (i, &point) in row.iter().enumerate() {
                let delta = match axis {
                    0 if i > 0 => point - row[i - 1],
                    1 if j > 0 => point - grid[j - 1][i],
                    _ => continue,
                };
                pitch = pitch.max(delta.reject_from_normalized(out).length_squared());
            }
        }
        let samples = [7., 3.5, 1.75][lod];
        let needed = (source[axis] as f32 * pitch.sqrt() * samples / width).ceil() as usize;
        if needed > source[axis] {
            // Stable batches avoid changing the topology with every tiny edit.
            resolution[axis] = needed.min(1024).next_multiple_of(8 >> lod);
        }
        require(
            needed <= 1024,
            "section detail exceeds 1024 samples per axis. Split the panel or widen the narrowest transition",
        )?;
    }
    Ok(resolution)
}

pub(crate) fn sample(p: &Patch, n: usize, lod: usize, scene: &crate::Scene) -> Result<Grid> {
    let out = (-p.back)
        .try_normalize()
        .ok_or("E200 patch needs a nonzero back vector")?;
    require(lod <= 2, "patch lod must be 0..2")?;
    let network = junction::Network::new(p, scene)?;
    let tolerance = match (&p.screen, p.tolerance) {
        (Some(screen), None) => Some(screen.tolerance(lod)?),
        (None, t) => t,
        _ => return Err("E200 choose either screen or tolerance".into()),
    };
    require(
        tolerance.is_none_or(|t| t > 0. && t.is_finite()),
        "patch tolerance must be positive",
    )?;
    let [u, v] = if let Some(res) = p.resolution {
        require(
            res.into_iter().all(|x| (2..=1024).contains(&x)),
            "patch resolution needs 2..1024 segments per axis",
        )?;
        if tolerance.is_some() {
            res
        } else {
            res.map(|x| (x >> lod).max(2))
        }
    } else if tolerance.is_some() {
        [n << lod; 2]
    } else {
        [n, n]
    };
    let span = p.span.unwrap_or([Vec2::ZERO, Vec2::ONE]);
    let size = span[1] - span[0];
    require(
        span.into_iter().all(inside) && size.min_element() > 0.,
        "patch span needs increasing start and end UV in [0,1]",
    )?;
    require(
        (u + 1) * (v + 1) <= 150_000 && p.features.len() <= 64 && p.locks.len() <= 16,
        "patch exceeds 150000 points, 64 features or 16 locks",
    )?;
    let mut grid = base(p, u, v, scene)?;
    let [ru, rv] = section_resolution(p, &grid, out, lod)?;
    let dims = network.dimensions([
        (size.x * ru as f32).round().max(2.) as usize,
        (size.y * rv as f32).round().max(2.) as usize,
    ]);
    require(
        (ru + 1) * (rv + 1) <= 150_000 && (dims[0] + 1) * (dims[1] + 1) <= 150_000,
        "patch exceeds 150000 points. Split the panel or widen the narrowest transition",
    )?;
    if [ru, rv] != [u, v] {
        grid = base(p, ru, rv, scene)?;
    }
    let original = (!p.locks.is_empty()).then(|| grid.clone());
    for (i, feature) in p.features.iter().enumerate() {
        if let Feature::Ridge(s) | Feature::Groove(s) | Feature::Crease(s) | Feature::Pinch(s) =
            feature
            && let Some(last) = s.until_lod
        {
            require(last <= 2, "until_lod must be 0, 1 or 2")?;
            if lod > last {
                continue;
            }
        }
        feature
            .sculpt(&mut grid, out)
            .map_err(|e| format!("{e} (patch feature {i})"))?;
    }
    if let Some(source) = original {
        for lock in &p.locks {
            require(lock.width > 0., "lock needs positive width")?;
            let curve = Curve::new(&lock.path)?;
            let metric = lock.metric.then(|| MetricPath::new(&curve, &source, false));
            apply(&mut grid, false, |uv, _, pt| {
                let d = metric.as_ref().map_or_else(
                    || uv.distance(curve.nearest(uv).1),
                    |path| path.nearest(uv).2,
                );
                *pt = pt.lerp(lookup(&source, uv), fade(d / lock.width));
            });
        }
    }
    if p.span.is_some() || dims != [ru, rv] {
        grid = crop(&grid, span, dims);
    }
    network.apply(&mut grid)?;
    if let Some(limit) = tolerance {
        let mut current = dims;
        let mut best = None;
        loop {
            let next = network.dimensions(current.map(|x| (x / 2).max(4).min(x)));
            if current == next {
                break;
            }
            let mut candidate = crop(&grid, [Vec2::ZERO, Vec2::ONE], next);
            if network.enforced() && network.apply(&mut candidate).is_err() {
                break;
            }
            if !within(&grid, &candidate, limit) {
                break;
            }
            best = Some(candidate);
            current = next;
        }
        if let Some(reduced) = best {
            return Ok(reduced);
        }
    }
    Ok(grid)
}

// Shift each back vertex along the local angle-weighted normal. Paired front
// and back triangles retain their correspondence through unrolled openings.
fn offset_inner(mesh: &mut Mesh, depth: f32, dims: [usize; 2]) -> Result<()> {
    let n = mesh.points.len() / 2;
    let mut normals = vec![Vec3::ZERO; n];
    for (&tri, &chart) in mesh.triangles.iter().zip(&mesh.charts) {
        if chart != 0 {
            continue;
        }
        for k in 0..3 {
            let a = mesh.points[tri[k]];
            let b = mesh.points[tri[(k + 1) % 3]] - a;
            let c = mesh.points[tri[(k + 2) % 3]] - a;
            let cross = b.cross(c);
            normals[tri[k]] += cross.normalize_or_zero() * cross.length().atan2(b.dot(c));
        }
    }
    for (i, v) in normals.iter().enumerate() {
        let normal = v
            .try_normalize()
            .ok_or("E205 undefined normal in patch offset")?;
        mesh.points[i + n] = mesh.points[i] - normal * depth;
    }
    for (i, (&tri, &chart)) in mesh.triangles.iter().zip(&mesh.charts).enumerate() {
        if chart != 0 {
            continue;
        }
        let [a, b, c] = tri.map(|k| mesh.points[k]);
        let [x, y, z] = tri.map(|k| mesh.points[k + n]);
        let front = (b - a).cross(c - a);
        let back = (y - x).cross(z - x);
        if front.dot(back) <= 0.
            || (b - a).dot(y - x) <= 0.
            || (c - a).dot(z - x) <= 0.
            || (c - b).dot(z - y) <= 0.
            || (a - x).dot(front) <= 0.
            || (b - y).dot(front) <= 0.
            || (c - z).dot(front) <= 0.
        {
            return Err(crate::diagnostics::grid_error(
                "patch normal offset folds",
                mesh.wrapped[i].into_iter().sum::<Vec2>() / 3.,
                dims,
                (a + b + c) / 3.,
                "Reduce thickness or soften the curvature",
            ));
        }
    }
    // Individual cells can stay upright while distant walls cross. Include
    // the whole closed shell, including the returns around trimmed openings.
    if let Some([i, j]) = crate::diagnostics::first_self_contact(mesh) {
        // Wall UVs describe their perimeter and depth. Map each witness
        // through its front vertices to recover the original patch UV.
        let mut uv = vec![Vec2::ZERO; n];
        for (k, &t) in mesh.triangles.iter().enumerate() {
            if mesh.charts[k] == 0 {
                for (vertex, coord) in t.into_iter().zip(mesh.wrapped[k]) {
                    uv[vertex] = coord;
                }
            }
        }
        let center = |k: usize| mesh.triangles[k].iter().map(|v| uv[v % n]).sum::<Vec2>() / 3.;
        let other = center(j);
        return Err(crate::diagnostics::grid_error(
            "patch normal offset self-intersects",
            center(i),
            dims,
            mesh.triangles[i]
                .iter()
                .map(|&v| mesh.points[v])
                .sum::<Vec3>()
                / 3.,
            &format!(
                "Triangles {i} and {j} touch. Inspect the other region near UV ({:.5}, {:.5}) and reduce thickness or increase clearance",
                other.x, other.y
            ),
        ));
    }
    Ok(())
}

pub fn build(p: &Patch, n: usize, lod: usize, scene: &crate::Scene) -> Result<Mesh> {
    let grid = sample(p, n, lod, scene)?;
    let mut mesh = crate::panel::build_openings(&grid, p.back, &p.openings)?;
    if p.normal_offset {
        require(
            p.openings.iter().all(|o| o.lip_radius == 0.),
            "normal_offset needs unrolled cuts. Remove lip_radius or use a fixed back vector",
        )?;
        offset_inner(&mut mesh, p.back.length(), [grid[0].len(), grid.len()])?;
    }
    Ok(mesh)
}

/// Resolve a hit in the unwrapped patch domain, independent of UV packing.
pub(crate) fn provenance(p: &Patch, uv: Vec2) -> serde_json::Value {
    use serde_json::json;
    let [a, b] = p.span.unwrap_or([Vec2::ZERO, Vec2::ONE]);
    let q = a + uv * (b - a);
    let cage = p.rows.as_ref().map(|rows| {
        let j = (q.y * (rows.len() - 1) as f32).round() as usize;
        let i = (q.x * (rows[0].len() - 1) as f32).round() as usize;
        json!({"row":j,"column":i,"control":rows.get(j).and_then(|row|row.get(i))})
    });
    let mut features = Vec::new();
    for (i, f) in p.features.iter().enumerate() {
        match f {
            Feature::Ridge(s) | Feature::Groove(s) | Feature::Crease(s) | Feature::Pinch(s) => {
                let Ok(c) = Curve::new(&s.path) else { continue };
                for mirrored in [false, true] {
                    if mirrored && !s.mirror {
                        continue;
                    }
                    let local = reflect(q, mirrored);
                    let (t, nearest) = c.nearest(local);
                    if s.metric || local.distance(nearest) <= s.width.at(t) {
                        let segment =
                            ((t * (s.path.len() - 1) as f32) as usize).min(s.path.len() - 2);
                        features.push(json!({"index":i,"curve_segment":segment,"t":t,"mirrored":mirrored,"uv_distance":local.distance(nearest),"metric_candidate":s.metric}));
                    }
                }
            }
            Feature::Inflate(r)
            | Feature::Bulge(r)
            | Feature::Emboss(r)
            | Feature::Depress(r)
            | Feature::Inset(r) => {
                let covers = |v: Vec2| ((v - r.center) / r.radii).length_squared() <= 1.;
                if covers(q) || r.mirror && covers(reflect(q, true)) {
                    features.push(json!({"index":i}));
                }
            }
            Feature::Shoulder(s) => features.push(json!({"index":i,"section":s.info(q)})),
            Feature::TurnEdge(s) => features.push(json!({"index":i,"turn":s.info(q)})),
            Feature::RollEdge(s) => features.push(json!({"index":i,"turn":s.info(q)})),
            Feature::SectionProfile(s) => features.push(json!({"index":i,"section":s.info(q)})),
            Feature::Polish(s) => {
                if s.affects(q) {
                    features.push(json!({"index":i}));
                }
            }
            Feature::Crown { .. } => features.push(json!({"index":i})),
        }
    }
    let mut result = json!({"design_uv":q,"nearest_cage":cage,"features":features});
    if let Some(guides) = &p.network {
        let mut nearest = guides.nearest(q);
        for family in ["longitudinal", "transverse"] {
            if let Some(index) = nearest[family]["index"].as_u64()
                && let Some(origin) = p.guide_origins[family].get(index as usize)
            {
                nearest[family]["declaration"] = origin.clone();
            }
        }
        result["nearest_guides"] = nearest;
    }
    result
}

fn reflect(q: Vec2, mirrored: bool) -> Vec2 {
    if mirrored {
        Vec2::new(1. - q.x, q.y)
    } else {
        q
    }
}

#[test]
fn normal_offset_detects_distant_crossings_with_upright_faces() {
    // Two sloping patches flanking a slot. The trims approach each other
    // under offset while every local triangle stays congruent to its front.
    let mut points = vec![
        Vec3::new(-0.05, 0., 1.),
        Vec3::new(-0.05, 0., 0.),
        Vec3::new(-1.05, -1., 1.),
        Vec3::new(0.05, 0., 1.),
        Vec3::new(1.05, -1., 1.),
        Vec3::new(0.05, 0., 0.),
    ];
    points.extend_from_within(..);
    let mut mesh = Mesh {
        points,
        triangles: vec![[0, 1, 2], [3, 4, 5], [6, 8, 7], [9, 11, 10]],
        charts: vec![0, 0, 1, 1],
        wrapped: vec![[Vec2::ZERO, Vec2::X, Vec2::Y]; 4],
        ..Mesh::default()
    };
    offset_inner(&mut mesh, 0.02, [4, 2]).unwrap();
    let error = offset_inner(&mut mesh, 0.2, [4, 2]).unwrap_err();
    assert!(error.contains("normal offset self-intersects"), "{error}");
    assert!(error.contains("Triangles 2 and 3") && error.contains("other region near UV"));
}
