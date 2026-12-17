//! Named trims and independently closed inserts. All layers are evaluated
//! against the same uncut design grid, before placement or UV packing.
use crate::{Mesh, Result, geometry::require, openings::Surface};
use glam::{Vec2, Vec3};
use serde::Deserialize;
use std::collections::BTreeMap;

mod louvers;
mod pane;
pub use pane::Pane;
pub(crate) use pane::fit_panes;
mod returns;
mod trim;
pub use louvers::Louvers;
pub use returns::EdgeReturn;
pub(crate) use trim::{crosses, orient, triangulate_planar};

#[derive(Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Region {
    pub name: String,
    pub outline: Vec<Vec2>,
    pub depth: f32,
    /// A positive gap requests a removable panel with two facing returns.
    pub gap: Option<f32>,
    pub tolerance: Option<f32>,
    #[serde(default)]
    pub smooth: bool,
    #[serde(default)]
    pub lip: f32,
    #[serde(default)]
    pub edge_radius: f32,
    #[serde(default)]
    pub gasket: f32,
    #[serde(default)]
    pub clearance: f32,
    #[serde(default)]
    pub thickness: f32,
    #[serde(default)]
    pub flush: f32,
    pub rim: Option<String>,
    pub wall: Option<String>,
    pub seal: Option<String>,
    pub floor: Option<String>,
    pub cover: Option<String>,
    pub baked: Option<String>,
    pub louvers: Option<Louvers>,
    pub pane: Option<Pane>,
}

impl Region {
    /// Fixed design samples (eight per span for a closed centripetal
    /// Catmull-Rom spline). Winding never changes the offset direction.
    pub fn path(&self) -> Vec<Vec2> {
        let mut path = self.authored_path();
        let area = path
            .iter()
            .zip(path.iter().cycle().skip(1))
            .map(|(a, b)| a.as_dvec2().perp_dot(b.as_dvec2()))
            .sum::<f64>();
        if area < 0. {
            path[1..].reverse()
        }
        path
    }

    /// Keep authored winding for reporting the original segment under a pick.
    pub(crate) fn authored_path(&self) -> Vec<Vec2> {
        let mut path = self.outline.clone();
        let n = path.len();
        if n < 3 {
            return path;
        }
        if self.smooth {
            let knots = path;
            path = Vec::with_capacity(n * 8);
            for i in 0..n {
                let [a, b, c, d] = [n - 1, 0, 1, 2].map(|j| knots[(j + i) % n]);
                let step = |p: Vec2, q: Vec2| p.distance(q).sqrt().max(1e-6);
                let (l, m, r) = (step(a, b), step(b, c), step(c, d));
                let tangent = |a: Vec2, b: Vec2, c: Vec2, u: f32, v: f32| {
                    m * ((b - a) / u + (c - b) / v - (c - a) / (u + v))
                };
                let p = tangent(a, b, c, l, m);
                let q = tangent(b, c, d, m, r);
                for k in 0..8 {
                    let t = k as f32 / 8.;
                    path.push(
                        b.lerp(c, t * t * (3. - 2. * t)) + t * (1. - t) * ((1. - t) * p - t * q),
                    );
                }
            }
        }
        path
    }

    pub fn domain(&self) -> [Vec2; 2] {
        bounds(&self.path())
    }

    pub(crate) fn inset(&self, thickness: f32) -> f32 {
        self.gap
            .map_or(self.lip + self.gasket + self.clearance, |gap| {
                gap + 2. * (thickness + self.edge_radius)
            })
    }
}

pub struct Assembly {
    pub host: Mesh,
    pub right: Option<Mesh>,
    pub parts: BTreeMap<String, Mesh>,
}

fn bounds(points: &[Vec2]) -> [Vec2; 2] {
    points
        .iter()
        .fold([Vec2::ONE, Vec2::ZERO], |[a, b], &p| [a.min(p), b.max(p)])
}

// Cubic interpolation with centered tangents. Use one-sided derivatives
// at the ends. Evaluating the derivative analytically keeps offset strips
// smooth across lattice lines even with many samples across a narrow lip.
fn cubic(n: usize, x: f32, get: impl Fn(usize) -> Vec3) -> (Vec3, Vec3) {
    let v = x.clamp(0., 1.) * (n - 1) as f32;
    let i = (v as usize).min(n - 2);
    let t = v - i as f32;
    let (a, b) = (get(i), get(i + 1));
    let p = if i == 0 {
        b - a
    } else {
        (b - get(i - 1)) * 0.5
    };
    let q = if i + 2 == n {
        b - a
    } else {
        (get(i + 2) - a) * 0.5
    };
    let u = (b - a) * 3. - 2. * p - q;
    let w = (a - b) * 2. + p + q;
    (
        a + t * (p + t * (u + t * w)),
        (p + t * (2. * u + 3. * t * w)) * (n - 1) as f32,
    )
}

struct Grid<'a> {
    rows: &'a [Vec<Vec3>],
    back: Vec3,
    density: Vec2,
    reverse: bool,
}
impl<'a> Grid<'a> {
    fn new(rows: &'a [Vec<Vec3>], back: Vec3) -> Self {
        let reverse = (rows[0][1] - rows[0][0])
            .cross(rows[1][0] - rows[0][0])
            .dot(back)
            > 0.;
        let density = Vec2::new((rows[0].len() - 1) as f32, (rows.len() - 1) as f32);
        Self {
            rows,
            back,
            density,
            reverse,
        }
    }
    fn eval(&self, uv: Vec2) -> (Vec3, Vec3, Vec3) {
        let row = |j: usize| cubic(self.rows[j].len(), uv.x, |i| self.rows[j][i]);
        let (p, v) = cubic(self.rows.len(), uv.y, |j| row(j).0);
        let u = cubic(self.rows.len(), uv.y, |j| row(j).1).0;
        (p, u, v)
    }
    fn sample(&self, uv: Vec2) -> (Vec3, Vec3) {
        let (p, u, v) = self.eval(uv);
        let n = u.cross(v).normalize_or_zero();
        (p, if self.reverse { -n } else { n })
    }
    fn error(&self, op: &str, uv: Vec2, pos: Vec3) -> String {
        crate::diagnostics::grid_error(
            op,
            uv,
            [self.rows[0].len(), self.rows.len()],
            pos,
            "Reduce the offset depth or smooth the local control grid",
        )
    }
}

/// Return an untrimmed point and outward unit normal, before placement.
pub fn sample(rows: &[Vec<Vec3>], back: Vec3, uv: Vec2) -> (Vec3, Vec3) {
    Grid::new(rows, back).sample(uv)
}

struct Contour {
    points: Vec<Vec2>,
    offsets: Vec<Vec2>,
    corners: Vec<usize>,
    metric: bool,
}
impl Contour {
    fn new(r: &Region, g: &Grid) -> Result<Self> {
        require(
            (3..=256).contains(&r.outline.len()),
            "outline needs 3..256 knots",
        )?;
        let path = r.path();
        trim::check(&path)?;
        let n = path.len();
        // Solve in the surface metric. A unit miter has unit projection
        // onto each incident edge normal, even on a skewed UV grid.
        let mut miters = Vec::new();
        for (i, &uv) in path.iter().enumerate() {
            let (_, u, v) = g.eval(uv);
            let normal = u.cross(v).normalize_or_zero();
            let tangent = |d: Vec2| (u * d.x + v * d.y).normalize_or_zero();
            let a = normal.cross(tangent(uv - path[(i + n - 1) % n]));
            let b = normal.cross(tangent(path[(i + 1) % n] - uv));
            let m = (a + b) / (1. + a.dot(b));
            let d = Vec2::new(m.cross(v).dot(normal), u.cross(m).dot(normal)) / u.cross(v).length();
            require(
                d.is_finite() && a.dot(b) > -0.99999,
                "ambiguous outline tangent. Remove a reversal or smooth the corner",
            )?;
            miters.push(d);
        }
        let mut points = vec![];
        let mut offsets = vec![];
        let mut corners = vec![];
        for i in 0..n {
            corners.push(points.len());
            let j = (i + 1) % n;
            let mut steps = ((path[j] - path[i]) * g.density).length().ceil().max(1.) as usize;
            // All layers inherit the same perimeter subdivision. Refine
            // long chords before triangulation to avoid cracks at the trim.
            if r.cover.is_some() || r.gap.is_some() {
                let start = path[i] + miters[i] * r.inset(g.back.length());
                let end = path[j] + miters[j] * r.inset(g.back.length());
                let at = |t: f32| {
                    let (p, n) = g.sample(start.lerp(end, t));
                    p + n * r.flush
                };
                let limit = r.tolerance.unwrap_or(0.0005);
                while steps <= 4096
                    && (0..steps).any(|k| {
                        let d = steps as f32;
                        (0.5 * (at(k as f32 / d) + at((k + 1) as f32 / d)))
                            .distance(at((k as f32 + 0.5) / d))
                            > limit
                    })
                {
                    steps *= 2
                }
            }
            require(
                points.len() + steps <= 4096,
                "outline sampling exceeds 4096 points. Simplify the path",
            )?;
            for k in 0..steps {
                let t = k as f32 / steps as f32;
                let uv = path[i].lerp(path[j], t);
                let mut m = miters[i].lerp(miters[j], t);
                if r.gap.is_some() && k > 0 {
                    // Retain tangential spacing between mitered corners,
                    // but solve the perpendicular offset at every station.
                    // Interpolating the corner offsets alone widens the
                    // opening where the design grid stretches.
                    let (_, u, v) = g.eval(uv);
                    let edge = path[j] - path[i];
                    let along = (u * edge.x + v * edge.y).normalize_or_zero();
                    let normal = u.cross(v).normalize_or_zero();
                    let across = normal.cross(along);
                    let step = Vec2::new(across.cross(v).dot(normal), u.cross(across).dot(normal))
                        / u.cross(v).length();
                    m += step * (1. - across.dot(u * m.x + v * m.y));
                    require(m.is_finite(), "panel outline crosses a singularity")?;
                }
                points.push(uv);
                offsets.push(m);
            }
        }
        let mut contour = Self {
            points,
            offsets,
            corners,
            metric: r.gap.is_some(),
        };
        // A metric offset is nonlinear, so the final rail can need extra
        // samples even after the initial chord estimate. Split the whole
        // stack before triangulation to avoid T-junctions at the return.
        if contour.metric {
            let tolerance = r.tolerance.unwrap_or(0.0005);
            let mut passes = 0;
            loop {
                let rail = contour.inset(g, r.inset(g.back.length()))?;
                let mut cuts = Vec::new();
                for (i, &a) in rail.iter().enumerate() {
                    let b = rail[(i + 1) % rail.len()];
                    let chord = (g.sample(a).0 + g.sample(b).0) * 0.5;
                    if chord.distance(g.sample((a + b) * 0.5).0) > tolerance {
                        cuts.push(i);
                    }
                }
                if cuts.is_empty() {
                    break;
                }
                require(
                    passes < 14 && rail.len() + cuts.len() <= 4096,
                    "panel outline exceeds 4096 samples. Relax the cover tolerance",
                )?;
                passes += 1;
                for i in cuts.into_iter().rev() {
                    let j = (i + 1) % rail.len();
                    contour
                        .points
                        .insert(i + 1, (contour.points[i] + contour.points[j]) * 0.5);
                    contour
                        .offsets
                        .insert(i + 1, (contour.offsets[i] + contour.offsets[j]) * 0.5);
                    for c in &mut contour.corners {
                        if *c > i {
                            *c += 1;
                        }
                    }
                }
            }
        }
        Ok(contour)
    }
    fn inset(&self, g: &Grid, d: f32) -> Result<Vec<Vec2>> {
        let p = self
            .points
            .iter()
            .zip(&self.offsets)
            .map(|(&uv, &m)| {
                let mut q = uv + d * m;
                if !self.metric || d == 0. {
                    return Ok(q);
                }
                // Invert the finite tangent-plane displacement. A single
                // linear step can miss by millimetres on tapered patches.
                let (p, u, v) = g.eval(uv);
                let n = u.cross(v).normalize_or_zero();
                let target = p + d * (u * m.x + v * m.y);
                let error =
                    "E200 panel offset exits or folds the outline. Reduce the gap or edge radius";
                for _ in 0..8 {
                    require(q.min_element() > 0. && q.max_element() < 1., error)?;
                    let (at, du, dv) = g.eval(q);
                    let det = du.cross(dv).dot(n);
                    require(det > 0., error)?;
                    let e = target - at;
                    if e.cross(n).length() < 5e-7 {
                        return Ok(q);
                    }
                    q += Vec2::new(e.cross(dv).dot(n), du.cross(e).dot(n)) / det;
                }
                Err(error.into())
            })
            .collect::<Result<Vec<_>>>()?;
        let mut corners = vec![];
        for (k, &i) in self.corners.iter().enumerate() {
            let j = self.corners[(k + 1) % self.corners.len()];
            if (self.points[j] - self.points[i]).dot(p[j] - p[i]) <= 0. {
                return Err(format!(
                    "E200 inset collapses outline segment {k}. Reduce lip, gasket or clearance"
                ));
            }
            corners.push(p[i]);
        }
        trim::check(&corners)?;
        Ok(p)
    }
}

/// Host UV of a derived perimeter, counterclockwise from the first knot.
pub fn perimeter(region: &Region, rows: &[Vec<Vec3>], back: Vec3, inset: f32) -> Result<Vec<Vec2>> {
    let g = Grid::new(rows, back);
    Contour::new(region, &g)?.inset(&g, inset)
}

fn face(mesh: &mut Mesh, mut tri: [usize; 3], mut uv: [Vec2; 3], chart: u32, reverse: bool) {
    if reverse {
        tri.swap(1, 2);
        uv.swap(1, 2);
    }
    mesh.charts.push(chart);
    mesh.wrapped.push(uv);
    mesh.face(tri, uv);
}

// A closed offset sheet. Front and back vertex IDs differ by exactly n.
// Front chart 0 carries normalized region coordinates, independent of atlas UVs.
fn shell(
    g: &Grid,
    s: &Surface,
    [lo, hi]: [Vec2; 2],
    depth: f32,
    thickness: f32,
    normal: bool,
) -> Result<Mesh> {
    let mut m = Mesh::default();
    let n = s.nodes.len();
    let mut rear = Vec::with_capacity(n);
    let mut normals = Vec::with_capacity(n);
    for &(uv, _) in &s.nodes {
        let (p, out) = g.sample(uv);
        if out.dot(g.back) >= 0. {
            return Err(g.error("region surface fold", uv, p));
        }
        let front = p - depth * out;
        m.points.push(front);
        normals.push(out);
        rear.push(if normal {
            front - thickness * out
        } else {
            front + g.back
        });
    }
    m.points.extend(rear);
    for &t in &s.faces {
        let uv = t.map(|k| (s.nodes[k].0 - lo) / (hi - lo));
        for layer in 0..2 {
            let tri = t.map(|k| k + layer * n);
            let [a, b, c] = tri.map(|k| m.points[k]);
            let cross = (b - a).cross(c - a);
            let out = normals[t[0]] + normals[t[1]] + normals[t[2]];
            if !cross.is_finite() || (if g.reverse { -cross } else { cross }).dot(out) <= 0. {
                return Err(g.error("region offset folds", s.nodes[t[0]].0, a));
            }
            face(&mut m, tri, uv, layer as u32, g.reverse ^ (layer != 0));
        }
    }
    for (i, path) in trim::walls(s)?.iter().enumerate() {
        for (j, pair) in path.windows(2).enumerate() {
            let (a, b) = (pair[0], pair[1]);
            let u = j as f32 / (path.len() - 1) as f32;
            let v = (j + 1) as f32 / (path.len() - 1) as f32;
            let tex = [
                Vec2::new(u, 0.),
                Vec2::new(u, 1.),
                Vec2::new(v, 1.),
                Vec2::new(v, 0.),
            ];
            for t in [[0, 1, 2], [0, 2, 3]] {
                face(
                    &mut m,
                    t.map(|k| [a, a + n, b + n, b][k]),
                    t.map(|k| tex[k]),
                    i as u32 + 2,
                    g.reverse,
                );
            }
        }
    }
    Ok(m)
}

// Sweep a closed cross-section along the outline. Its first span is the
// front chart. A circular quarter arc optionally rolls into the inner wall.
fn band(
    g: &Grid,
    contour: &Contour,
    [lo, hi]: [Vec2; 2],
    widths: [f32; 2],
    depths: [f32; 2],
    radius: f32,
) -> Result<Mesh> {
    let [a, b] = widths;
    let [z, w] = depths;
    let mirror = radius < 0.;
    let radius = radius.abs();
    let mut profile = vec![(a, z), (b - radius, z)];
    if radius > 0. {
        for k in 1..=4 {
            let (sin, cos) = (std::f32::consts::FRAC_PI_2 * k as f32 / 4.).sin_cos();
            profile.push((b - radius + radius * sin, z + radius * (1. - cos)));
        }
    }
    profile.extend([(b, w), (a, w)]);
    if mirror {
        for (x, _) in &mut profile {
            *x = a + b - *x;
        }
        // Keep the outside rail bit-identical to the cover.
        profile[0].0 = b;
        profile.last_mut().unwrap().0 = b;
    }
    let n = contour.points.len();
    let mut m = Mesh::default();
    let mut params = vec![];
    for &(d, drop) in &profile {
        for uv in contour.inset(g, d)? {
            let (p, out) = g.sample(uv);
            m.points.push(p - out * drop);
            params.push((uv - lo) / (hi - lo));
        }
    }
    for j in 0..profile.len() {
        let next = (j + 1) % profile.len();
        for i in 0..n {
            let k = (i + 1) % n;
            let ids = [j * n + i, j * n + k, next * n + k, next * n + i];
            let u = i as f32 / n as f32;
            let v = (i + 1) as f32 / n as f32;
            let mut uv = [
                Vec2::new(u, 0.),
                Vec2::new(v, 0.),
                Vec2::new(v, 1.),
                Vec2::new(u, 1.),
            ];
            if j == 0 {
                uv = ids.map(|k| params[k]);
            }
            for t in [[0, 1, 2], [0, 2, 3]] {
                let tex = t.map(|k| uv[k]);
                let area = (tex[1] - tex[0]).perp_dot(tex[2] - tex[0]);
                if j == 0 && if mirror { area >= 0. } else { area <= 0. } {
                    return Err(format!(
                        "E200 folded rim at perimeter sample {i}. Reduce lip or gasket"
                    ));
                }
                face(&mut m, t.map(|k| ids[k]), tex, j as u32, g.reverse ^ mirror);
            }
        }
    }
    Ok(m)
}

fn insert(g: &Grid, r: &Region, parts: &mut BTreeMap<String, Mesh>) -> Result<Vec<Vec2>> {
    let shell_depth = g.back.length();
    require(
        r.tolerance
            .is_none_or(|v| v > 0. && v.is_finite() && (r.cover.is_some() || r.gap.is_some())),
        "tolerance needs a cover and a positive length",
    )?;
    require(
        [
            r.lip,
            r.edge_radius,
            r.gasket,
            r.clearance,
            r.thickness,
            r.depth,
        ]
        .into_iter()
        .all(|d| d >= 0. && d.is_finite())
            && r.flush.is_finite(),
        "nonnegative physical dimensions required",
    )?;
    if let Some(gap) = r.gap {
        require(
            gap.is_finite() && gap > 0. && r.depth > shell_depth.max(r.edge_radius),
            "panel needs a positive gap and a return deeper than the shell thickness and edge radius",
        )?;
        require(
            r.rim.is_none()
                && r.wall.is_none()
                && r.floor.is_none()
                && r.lip == 0.
                && r.gasket == 0.
                && r.clearance == 0.
                && r.thickness == 0.
                && r.flush == 0.
                && r.baked.is_none(),
            "a panel gap sets both returns. Use only depth, edge_radius, seal, cover, smooth and tolerance",
        )?;
        let c = Contour::new(r, g)?;
        let domain = r.domain();
        let width = shell_depth + r.edge_radius;
        let inset = r.inset(shell_depth);
        let mut add = |suffix: &str, mesh| {
            parts.insert(format!("{}_{suffix}", r.name), mesh);
        };
        add(
            "rim",
            band(g, &c, domain, [0., width], [0., r.depth], r.edge_radius)?,
        );
        add(
            "return",
            band(
                g,
                &c,
                domain,
                [width + gap, inset],
                [0., r.depth],
                -r.edge_radius,
            )?,
        );
        if r.seal.is_some() {
            add(
                "seal",
                band(
                    g,
                    &c,
                    domain,
                    [0., inset],
                    [r.depth, r.depth + shell_depth],
                    0.,
                )?,
            );
        }
        let mut cap = trim::cap(&c.inset(g, inset)?, g.density)?;
        trim::fit(&mut cap, g, r)?;
        add("cover", shell(g, &cap, domain, 0., shell_depth, true)?);
        return Ok(c.points);
    }
    require(
        (r.rim.is_none() && r.wall.is_none()) || r.lip > 0.,
        "rim and wall need a positive lip",
    )?;
    require(
        r.edge_radius == 0. || (r.rim.is_some() && r.edge_radius < r.lip.min(shell_depth)),
        "edge_radius needs a rim and must be smaller than lip and host thickness",
    )?;
    require(
        r.wall.is_none() || r.depth > shell_depth,
        "wall must extend beyond the host thickness",
    )?;
    require(
        r.seal.is_some() == (r.gasket > 0.),
        "supply seal material and positive gasket together",
    )?;
    require(
        r.cover.is_none() || r.thickness > 0.,
        "cover needs positive thickness",
    )?;
    require(
        r.cover.is_none() || r.floor.is_none() || r.thickness - r.flush < r.depth,
        "cover penetrates the floor. Deepen the pocket or reduce thickness",
    )?;
    let c = Contour::new(r, g)?;
    let domain = r.domain();
    let mut add = |suffix: &str, mesh: Mesh| {
        parts.insert(format!("{}_{suffix}", r.name), mesh);
    };
    if r.rim.is_some() {
        add(
            "rim",
            band(g, &c, domain, [0., r.lip], [0., shell_depth], r.edge_radius)?,
        );
    }
    if r.wall.is_some() {
        let start = if r.rim.is_some() { shell_depth } else { 0. };
        add(
            "wall",
            band(g, &c, domain, [0., r.lip], [start, r.depth], 0.)?,
        );
    }
    if r.seal.is_some() {
        add(
            "seal",
            band(
                g,
                &c,
                domain,
                [r.lip, r.lip + r.gasket],
                [0.0001_f32.min(shell_depth * 0.1), shell_depth],
                0.,
            )?,
        );
    }
    if r.floor.is_some() {
        add(
            "floor",
            shell(
                g,
                &trim::cap(&c.points, g.density)?,
                domain,
                r.depth,
                shell_depth,
                true,
            )?,
        );
    }
    if r.cover.is_some() {
        let inset = c.inset(g, r.inset(shell_depth))?;
        let mut cap = trim::cap(&inset, g.density)?;
        trim::fit(&mut cap, g, r)?;
        add(
            "cover",
            shell(g, &cap, domain, -r.flush, r.thickness, true)?,
        );
    }
    Ok(c.points)
}

pub fn build(
    rows: &[Vec<Vec3>],
    back: Vec3,
    normal_thickness: bool,
    regions: &[Region],
    split: Option<[f32; 2]>,
) -> Result<Assembly> {
    let fitted = fit_panes(regions, rows, back)?;
    let rows = fitted.as_ref().map_or(rows, |f| &f.rows);
    build_with_width(rows, back, normal_thickness, regions, split, None)
}

pub(crate) fn build_with_width(
    rows: &[Vec<Vec3>],
    back: Vec3,
    normal_thickness: bool,
    regions: &[Region],
    split: Option<[f32; 2]>,
    width: Option<f32>,
) -> Result<Assembly> {
    require(
        width.is_none_or(|d| d.is_finite() && d > 0. && split.is_some_and(|[a, b]| a == b)),
        "metric split needs [u,u] and a positive width",
    )?;
    let h = rows.len();
    let w = rows.first().map_or(0, Vec::len);
    require(
        h >= 2
            && w >= 2
            && h <= 150000 / w
            && rows.iter().all(|r| r.len() == w)
            && back.is_finite()
            && back.length() > 0.,
        "region needs a rectangular grid and nonzero back vector",
    )?;
    require(regions.len() <= 64, "at most 64 regions per patch")?;
    let g = Grid::new(rows, back);
    let mut parts = BTreeMap::new();
    let mut loops = vec![];
    for (i, r) in regions.iter().enumerate() {
        require(
            !r.name.is_empty() && regions[..i].iter().all(|p| p.name != r.name),
            "region name must be unique and nonempty",
        )?;
        loops.push(insert(&g, r, &mut parts).map_err(|e| format!("region '{}': {e}", r.name))?);
        require(
            parts.values().map(|m| m.triangles.len()).sum::<usize>() <= 3_000_000,
            "region components exceed 3M triangles",
        )?;
    }
    let cut = trim::host(w, h, regions, &loops)?;
    let metric = crate::panel::metric(rows);
    let host = |s: &Surface| -> Result<Mesh> {
        let mut mesh = shell(
            &g,
            s,
            [Vec2::ZERO, Vec2::ONE],
            0.,
            back.length(),
            normal_thickness,
        )?;
        mesh.grid_size = Some([w, h]);
        mesh.metric_skin(&metric, w, [Vec2::ZERO, Vec2::ONE], 2);
        Ok(mesh)
    };
    let (host, right) = if let Some([a, b]) = split {
        require(
            a > 0. && a <= b && b < 1.,
            "split needs 0 < left <= right < 1",
        )?;
        (
            host(&trim::clip(&cut, &g, a, false, width)?)?,
            Some(host(&trim::clip(&cut, &g, b, true, width)?)?),
        )
    } else {
        (host(&cut)?, None)
    };
    Ok(Assembly { host, right, parts })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn region() -> Region {
        serde_json::from_value(json!({
            "name":"light","depth":0.085,"lip":0.006,"edge_radius":0.002,
            "gasket":0.004,"clearance":0.001,"thickness":0.003,
            "floor":"mask","rim":"paint","wall":"black","seal":"rubber","cover":"glass",
            "outline":[[0.1,0.34],[0.2,0.22],[0.46,0.3],[0.66,0.14],[0.86,0.27],[0.93,0.56],[0.8,0.7],[0.47,0.68],[0.25,0.86],[0.12,0.61]]
        })).unwrap()
    }

    fn curved(n: usize) -> Vec<Vec<Vec3>> {
        (0..=n)
            .map(|j| {
                (0..=n)
                    .map(|i| {
                        let x = i as f32 / n as f32;
                        let y = j as f32 / n as f32;
                        Vec3::new(x, 0.35 * y, 0.07 * y * y - 0.31 * x * x)
                    })
                    .collect()
            })
            .collect()
    }
    #[test]
    fn curved_concave_insert_survives_split_and_winding_changes() {
        for n in [8, 16, 24, 32, 48, 64, 96] {
            for sign in [-1., 1.] {
                let grid = curved(n);
                let mut r = region();
                if sign == 1. {
                    r.outline.reverse()
                }
                let gap = Some([0.497, 0.503]);
                let mut group = build(&grid, Vec3::Z * (sign * 0.006), true, &[r], gap)
                    .unwrap_or_else(|e| panic!("{n} {sign} {e}"));
                let cover = &group.parts["light_cover"];
                let half = cover.points.len() / 2;
                for (a, b) in cover.points[..half].iter().zip(&cover.points[half..]) {
                    assert!((a.distance(*b) - 0.003).abs() < 1e-6);
                }
                assert_eq!(group.parts.len(), 5);
                group.parts.insert("host".into(), group.host);
                group.parts.insert("right".into(), group.right.unwrap());
                for (key, mut m) in group.parts {
                    m.finish(55.)
                        .unwrap_or_else(|e| panic!("{key} {n} {sign} {e}"));
                    m.map(&crate::spec::Uv::default(), Some(1024), None, 0.)
                        .unwrap_or_else(|e| panic!("{key} {n} {sign} {e}"));
                }
            }
        }
    }

    #[test]
    fn adjacent_trims_are_watertight_and_keep_grid_stations() {
        let mut a = region();
        let mut b = region();
        a.outline = vec![
            Vec2::new(0.1, 0.1),
            Vec2::new(0.47, 0.1),
            Vec2::new(0.47, 0.9),
            Vec2::new(0.1, 0.9),
        ];
        b.name = "other".into();
        b.outline = a.outline.iter().map(|p| Vec2::new(1. - p.x, p.y)).collect();
        let mut assembly = build(&curved(8), -Vec3::Z * 0.006, true, &[a, b], None).unwrap();
        assembly.host.finish(55.).unwrap();
        let m = assembly.host;
        assert_eq!(m.points.len() + 2, m.triangles.len() / 2);
        assert_eq!(
            m.points
                .iter()
                .take(m.points.len() / 2)
                .filter(|p| p.y == 0.)
                .count(),
            9
        );
    }

    #[test]
    fn ambiguous_and_collapsed_trims_name_the_region() {
        let grid = curved(16);
        let mut crossed = region();
        crossed.outline.swap(1, 3);
        let mut folded = region();
        folded.lip = 0.25;
        for r in [crossed, folded] {
            let error = build(&grid, -Vec3::Z * 0.006, true, &[r], None)
                .err()
                .unwrap();
            assert!(
                error.contains("light") && error.contains("outline"),
                "{error}"
            )
        }
    }

    #[test]
    fn smooth_outline_uses_fixed_domain_and_adaptive_cover() {
        let grid = curved(8);
        let mut r = region();
        r.smooth = true;
        r.tolerance = Some(0.00025);
        let [a, b] = r.domain();
        let group = build(&grid, -Vec3::Z * 0.006, true, &[r], None).unwrap();
        let g = Grid::new(&grid, -Vec3::Z * 0.006);
        let cover = &group.parts["light_cover"];
        for (i, t) in cover.triangles.iter().enumerate() {
            if cover.charts[i] != 0 {
                continue;
            }
            let [x, y, z] = t.map(|k| cover.points[k]);
            let [u, v, w] = cover.wrapped[i];
            let uv = a + (b - a) * ((u + v + w) / 3.);
            let deviation = g.sample(uv).0.distance((x + y + z) / 3.);
            assert!(deviation <= 0.000251, "{deviation}");
        }
    }

    #[test]
    fn metric_split_preserves_width_on_skewed_stretching_skin() {
        let grid: Vec<Vec<Vec3>> = (0..=24)
            .map(|j| {
                let v = j as f32 / 24.;
                (0..=16)
                    .map(|i| {
                        let u = i as f32 / 16.;
                        Vec3::new((u - 0.5) * (0.5 + v) + v * 0.3, v, 0.)
                    })
                    .collect()
            })
            .collect();
        let split = |w| {
            build_with_width(
                &grid,
                -Vec3::Z * 0.006,
                true,
                &[],
                Some([0.5, 0.5]),
                Some(w),
            )
        };
        let group = split(0.003).unwrap();
        let axis = Vec3::new(1., -0.3, 0.).normalize();
        for (mut m, sign) in [(group.host, -1.), (group.right.unwrap(), 1.)] {
            m.finish(55.).unwrap();
            let mut count = 0;
            for &p in m.points.iter().take(m.points.len() / 2) {
                let d = sign * axis.dot(p);
                if d < 0.003 {
                    assert!((d - 0.0015).abs() < 0.000005, "{d} at {p:?}");
                    count += 1;
                }
            }
            assert!(count >= 25);
        }
        assert!(split(2.).is_err());
    }
}
