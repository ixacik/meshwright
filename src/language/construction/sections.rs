//! Translate dimensioned section controls into one welded, capped indexed
//! solid per call. The JSON path and native syntax share topology checks.
use super::*;
use std::f64::consts::{FRAC_PI_2, TAU};

pub(in crate::language) fn build(name: &str, mut a: Args, budget: &curves::Budget) -> Result<Args> {
    let n = sides(&mut a, if name == "fitted_handle" { 32 } else { 64 })?;
    let mut solid = Solid {
        n,
        points: vec![],
        route: vec![],
    };
    let host = if name == "guided_loft" {
        guided(&mut a, &mut solid)?;
        None
    } else {
        let wall = Wall::parse(&mut a)?;
        if name == "fitted_handle" {
            wall.handle(&mut a, &mut solid)?;
            Some(wall)
        } else {
            wall.revolve(&mut a, &mut solid, name == "fill_section")?;
            None
        }
    };
    let args = solid.close(host)?;
    for v in args.values() {
        budget.charge(v, name)?;
    }
    Ok(args)
}

fn sides(a: &mut Args, default: usize) -> Result<usize> {
    let n = option(a, "sides", default)?;
    if !(12..=256).contains(&n) || !n.is_multiple_of(4) {
        return Err("sides must be a multiple of four from 12 to 256".into());
    }
    Ok(n)
}

// Conservative circular cavity inside the faceted wall. Distances in this
// meridian include sloped faces and changes in slope at every station.
pub(super) struct Cavity {
    rows: Vec<glam::DVec2>,
    pub bottom: f64,
    pub top: f64,
    pub radius: f64,
}
impl Cavity {
    pub fn parse(a: &mut Args) -> Result<Self> {
        let wall = Wall::parse(a)?;
        let bottom = wall.floor(a)?;
        let level = option(a, "level", 1.)?;
        let top = wall.fill_height(bottom, level)?;
        let factor = (std::f64::consts::PI / sides(a, 64)? as f64).cos();
        let boundary = |r: f64, y: f64| glam::DVec2::new((r - wall.t) * factor, y);
        let mut rows = vec![boundary(wall.radius(bottom), bottom)];
        for &[r, y] in &wall.rows {
            if y > bottom && y < top {
                rows.push(boundary(r, y));
            }
        }
        rows.push(boundary(wall.radius(top), top));
        let radius = rows.iter().map(|p| p.x).fold(0., f64::max);
        Ok(Self {
            rows,
            bottom,
            top,
            radius,
        })
    }
    pub fn contains(&self, p: DVec3, r: f64, budget: &curves::Budget) -> Result<bool> {
        let pos = glam::DVec2::new(p.x.hypot(p.z), p.y);
        let i = self
            .rows
            .partition_point(|q| q.y < p.y)
            .clamp(1, self.rows.len() - 1);
        let a = self.rows[i - 1];
        let d = self.rows[i] - a;
        if pos.x >= a.x + d.x * ((p.y - a.y) / d.y) {
            return Ok(false);
        }
        let start = self
            .rows
            .partition_point(|q| q.y < p.y - r)
            .saturating_sub(1);
        for pair in self.rows[start..].windows(2) {
            if pair[0].y > p.y + r {
                break;
            }
            budget.query(1)?;
            let dir = pair[1] - pair[0];
            let t = ((pos - pair[0]).dot(dir) / dir.length_squared()).clamp(0., 1.);
            if (pair[0] + t * dir).distance(pos) < r {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

// Rings are clockwise looking back along the positive path tangent. Share
// vertex zero at the turn instead of duplicating a near-360-degree seam.
struct Solid {
    n: usize,
    points: Vec<DVec3>,
    route: Vec<DVec3>,
}

impl Solid {
    fn ring(&mut self, f: impl Fn(f64) -> DVec3) {
        self.points
            .extend((0..self.n).map(|i| f(TAU * i as f64 / self.n as f64)));
    }
    fn close(mut self, host: Option<Wall>) -> Result<Args> {
        let n = self.n;
        let points = &mut self.points;
        let count = points.len();
        if count < 2 * n || count > 99998 || points.iter().any(|p| !p.is_finite()) {
            return Err("invalid section coordinates or more than 100000 vertices".into());
        }
        let mut triangles = Vec::with_capacity(2 * count);
        for at in (0..count - n).step_by(n) {
            for i in 0..n {
                let (u, v) = (at + i, at + (i + 1) % n);
                triangles.extend([[u, u + n, v + n], [u, v + n, v]]);
            }
        }
        for at in [0, count - n] {
            let center = points.len();
            points.push(points[at..at + n].iter().sum::<DVec3>() / n as f64);
            for i in 0..n {
                let (u, v) = (at + i, at + (i + 1) % n);
                triangles.push(if at == 0 {
                    [center, u, v]
                } else {
                    [center, v, u]
                });
            }
        }
        if let Some(wall) = host {
            wall.guard(points, &triangles)?;
        }
        let mut a = Args::new();
        a.insert("points".into(), json!(points));
        a.insert("triangles".into(), json!(triangles));
        a.insert("crease".into(), json!(50));
        if !self.route.is_empty() {
            a.insert("route".into(), json!(self.route));
        }
        Ok(a)
    }
}

struct Wall {
    rows: Vec<[f64; 2]>,
    t: f64,
    rim: f64,
    lip: f64,
}

impl Wall {
    fn parse(a: &mut Args) -> Result<Self> {
        let rows: Vec<[f64; 2]> = take(a, "exterior")?;
        let t: f64 = take(a, "thickness")?;
        let rim: f64 = option(a, "rim", t / 2.)?;
        if !(2..=160).contains(&rows.len())
            || t <= 0.
            || rows.iter().any(|r| r[0] <= t)
            || rows.windows(2).any(|p| p[0][1] >= p[1][1])
        {
            return Err("exterior needs 2..160 [radius,y] pairs with increasing y and radii above positive thickness".into());
        }
        let lip = rows.last().unwrap()[1] - rim;
        if rim < 0. || 2. * rim > t || lip <= rows[0][1] {
            return Err("rim needs 0..thickness/2 and must fit below the top".into());
        }
        Ok(Self { rows, t, rim, lip })
    }
    fn radius(&self, y: f64) -> f64 {
        let i = self
            .rows
            .partition_point(|r| r[1] < y)
            .clamp(1, self.rows.len() - 1);
        let [x0, y0] = self.rows[i - 1];
        let [x1, y1] = self.rows[i];
        x0 + (x1 - x0) * (y - y0) / (y1 - y0)
    }
    fn floor(&self, a: &mut Args) -> Result<f64> {
        let bottom = self.rows[0][1];
        let base: f64 = option(a, "base", self.t)?;
        let floor = bottom + base;
        if base <= 0. || floor >= self.lip {
            return Err("base must leave an open cavity below the rim".into());
        }
        Ok(floor)
    }
    fn fill_height(&self, floor: f64, level: f64) -> Result<f64> {
        if !(0. < level && level <= 1.) {
            return Err("level must be in (0,1]".into());
        }
        Ok(floor + (self.lip - floor) * level)
    }
    fn revolve(&self, a: &mut Args, solid: &mut Solid, fill: bool) -> Result<()> {
        let floor = self.floor(a)?;
        let mut ring = |r: f64, y: f64| {
            solid.ring(|u| DVec3::new(r * u.cos(), y, r * u.sin()));
        };
        let interior = |lo: f64, hi: f64| {
            self.rows
                .iter()
                .copied()
                .filter(move |r| r[1] > lo && r[1] < hi)
        };
        if fill {
            let level: f64 = take(a, "level")?;
            let gap: f64 = option(a, "clearance", 0.00005)?;
            let y = self.fill_height(floor, level)?;
            if !(gap > 0. && gap < y - floor) || self.rows.iter().any(|r| r[0] <= self.t + gap) {
                return Err(
                    "level in (0,1] and positive clearance must leave room for the fill".into(),
                );
            }
            ring(self.radius(floor + gap) - self.t - gap, floor + gap);
            for [r, h] in interior(floor + gap, y) {
                ring(r - self.t - gap, h);
            }
            ring(self.radius(y) - self.t - gap, y);
            return Ok(());
        }
        let outer = self.radius(self.lip);
        let inner = outer - self.t;
        for &[r, h] in &self.rows {
            if h < self.lip {
                ring(r, h);
            }
        }
        ring(outer, self.lip);
        if self.rim > 0. {
            for i in 1..=8 {
                let a = FRAC_PI_2 * i as f64 / 8.;
                ring(
                    outer - self.rim + self.rim * a.cos(),
                    self.lip + self.rim * a.sin(),
                );
            }
            let start = usize::from(self.t - 2. * self.rim < 1e-9);
            for i in start..=8 {
                let a = FRAC_PI_2 * i as f64 / 8.;
                ring(
                    inner + self.rim - self.rim * a.sin(),
                    self.lip + self.rim * a.cos(),
                );
            }
        } else {
            ring(inner, self.lip);
        }
        for [r, h] in interior(floor, self.lip).rev() {
            ring(r - self.t, h);
        }
        ring(self.radius(floor) - self.t, floor);
        Ok(())
    }

    // A conservative support plane for the entire cavity at each height.
    // On each triangle, x - inner_radius(y) is piecewise linear. Its minimum
    // occurs at a vertex or where an edge crosses a profile knot, including
    // those inside a closure fan. This catches caps that cut through a bend.
    fn guard(&self, points: &[DVec3], triangles: &[[usize; 3]]) -> Result<()> {
        let check = |x: f64, y: f64, r: f64| {
            if x <= r - self.t {
                return Err(format!(
                    "cannot protect the inner wall at y={y:.6} m. Reduce embed, footprint or flare"
                ));
            }
            Ok(())
        };
        for p in points {
            check(p.x, p.y, self.radius(p.y))?;
        }
        for &[i, j, k] in triangles {
            for (p, q) in [(i, j), (j, k), (k, i)] {
                let (u, v) = (points[p], points[q]);
                if u.y >= v.y {
                    continue;
                }
                let begin = self.rows.partition_point(|r| r[1] <= u.y);
                for &[r, y] in &self.rows[begin..] {
                    if y >= v.y {
                        break;
                    }
                    check(u.x + (v.x - u.x) * (y - u.y) / (v.y - u.y), y, r)?;
                }
            }
        }
        Ok(())
    }

    fn handle(&self, a: &mut Args, solid: &mut Solid) -> Result<()> {
        let start: f64 = take(a, "start")?;
        let end: f64 = take(a, "end")?;
        let reach: f64 = take(a, "reach")?;
        let [width, height]: [f64; 2] = take(a, "section")?;
        let flare: f64 = option(a, "flare", height / 5.)?;
        let embed: f64 = option(a, "embed", self.t / 4.)?;
        let (w, h) = (width / 2., height / 2.);
        let half = (start - end) / 2.;
        let root = h + flare;
        if w <= 0.
            || h <= 0.
            || flare < 0.
            || embed <= 0.
            || embed >= self.t
            || half <= root
            || start + root >= self.lip
            || end - root <= self.rows[0][1]
        {
            return Err("start must be above end. Separate root footprints, clear rim and base, use positive section, flare >= 0 and 0 < embed < thickness".into());
        }
        let bend = half.min(reach * 0.6);
        if bend <= h || reach - bend <= flare {
            return Err(
                "increase reach to clear the flare and fit the bend around the section".into(),
            );
        }
        let far = self.rows.iter().map(|p| p[0]).fold(0., f64::max) + reach;
        let x = far - bend;
        let mount = |solid: &mut Solid, y: f64, side: f64| -> Result<()> {
            // The broad contact skirt follows the host at *each* angular
            // sample. A quarter-round fillet brings it into the straight arm.
            // The buried skirt and the flush section have equal footprints,
            // so changing embed never changes the fillet's visible radius.
            for j in 0usize..=9 {
                let i = if side > 0. { j } else { 9 - j };
                if flare == 0. && i > 1 {
                    continue;
                }
                let a = FRAC_PI_2 * i.saturating_sub(1) as f64 / 8.;
                let grow = flare * (1. - a.sin());
                let outset = flare * (1. - a.cos());
                let first = solid.points.len();
                solid.ring(|u| {
                    let py = y + side * (h + grow) * u.cos();
                    let pz = -(w + grow) * u.sin();
                    let r = self.radius(py) - if i == 0 { embed } else { 0. };
                    DVec3::new((r * r - pz * pz).sqrt() + outset, py, pz)
                });
                if solid.points[first..]
                    .iter()
                    .any(|p| !p.is_finite() || p.x <= outset)
                {
                    return Err(
                        "handle footprint too wide for wall, reduce section, flare or embed".into(),
                    );
                }
            }
            Ok(())
        };
        mount(solid, start, 1.)?;
        // Anchor at the nominal wall contacts, independent of skirt depth.
        solid.route.push(DVec3::new(self.radius(start), start, 0.));
        for i in 0..=32 {
            let u = FRAC_PI_2 * i as f64 / 16.;
            let cy = if i <= 16 { start - bend } else { end + bend };
            if i == 17 && half - bend > 1e-9 {
                solid.route.push(DVec3::new(far, cy, 0.));
                solid.ring(|v| DVec3::new(far + h * v.cos(), cy, -w * v.sin()));
            }
            solid
                .route
                .push(DVec3::new(x + bend * u.sin(), cy + bend * u.cos(), 0.));
            solid.ring(|v| {
                let r = bend + h * v.cos();
                DVec3::new(x + r * u.sin(), cy + r * u.cos(), -w * v.sin())
            });
        }
        solid.route.push(DVec3::new(self.radius(end), end, 0.));
        mount(solid, end, -1.)
    }
}

// Natural cubic interpolation in physical Y. Each guide keeps its own
// knots, and the final cage includes their union so no authored station slips.
struct Guide {
    data: Vec<[f64; 2]>,
    second: Vec<f64>,
}

impl Guide {
    fn new(a: &mut Args, key: &str, smooth: bool) -> Result<Self> {
        let data: Vec<[f64; 2]> = take(a, key)?;
        let n = data.len();
        if !(2..=128).contains(&n) || data.windows(2).any(|p| p[1][0] <= p[0][0]) {
            return Err(format!(
                "{key} needs 2..128 [y,coordinate] pairs in increasing y order"
            ));
        }
        let mut second = vec![0.; n];
        if smooth {
            let mut upper = vec![0.; n];
            for i in 1..n - 1 {
                let [y0, p0] = data[i - 1];
                let [y, p] = data[i];
                let [y1, p1] = data[i + 1];
                let (l, r) = (y - y0, y1 - y);
                let d = 2. * (l + r) - l * upper[i - 1];
                upper[i] = r / d;
                second[i] = (6. * ((p1 - p) / r - (p - p0) / l) - l * second[i - 1]) / d;
            }
            for i in (1..n - 1).rev() {
                second[i] -= upper[i] * second[i + 1];
            }
        }
        Ok(Self { data, second })
    }
    fn at(&self, y: f64) -> f64 {
        let i = self
            .data
            .partition_point(|p| p[0] < y)
            .clamp(1, self.data.len() - 1);
        let [a, x] = self.data[i - 1];
        let [b, z] = self.data[i];
        let v = (y - a) / (b - a);
        let u = 1. - v;
        x * u
            + z * v
            + ((u * u * u - u) * self.second[i - 1] + (v * v * v - v) * self.second[i])
                * (b - a).powi(2)
                / 6.
    }
}

fn guided(a: &mut Args, solid: &mut Solid) -> Result<()> {
    let smooth = match option(a, "continuity", "G2".to_owned())?.as_str() {
        "G0" => false,
        "G2" => true,
        _ => return Err("continuity must be G0 or G2".into()),
    };
    let steps: usize = option(a, "steps", if smooth { 6 } else { 1 })?;
    if !(1..=64).contains(&steps) {
        return Err("steps must be 1..64".into());
    }
    let mut guides = vec![];
    for key in ["front", "rear", "left", "right"] {
        guides.push(Guide::new(a, key, smooth)?);
    }
    let radius = if a.get("corner").is_some_and(Value::is_array) {
        guides.push(Guide::new(a, "corner", smooth)?);
        0.
    } else {
        take(a, "corner")?
    };
    let first = guides[0].data[0][0];
    let last = guides[0].data.last().unwrap()[0];
    let mut ys = vec![];
    for g in &guides {
        if (g.data[0][0] - first).abs() > 1e-10 || (g.data.last().unwrap()[0] - last).abs() > 1e-10
        {
            return Err("all guides need matching first and last heights".into());
        }
        ys.extend(g.data.iter().map(|p| p[0]));
    }
    ys.sort_by(f64::total_cmp);
    ys.dedup_by(|a, b| (*a - *b).abs() < 1e-10);
    if ys.len() < 2 || ((ys.len() - 1) * steps + 1) * solid.n > 99998 {
        return Err("check guide height span or reduce sides, steps or stations".into());
    }
    for k in 0..=(ys.len() - 1) * steps {
        let j = k / steps;
        let y = if k.is_multiple_of(steps) {
            ys[j]
        } else {
            ys[j] + (ys[j + 1] - ys[j]) * (k % steps) as f64 / steps as f64
        };
        let [front, rear, left, right] = std::array::from_fn(|i| guides[i].at(y));
        let r = guides.get(4).map_or(radius, |g| g.at(y));
        if r <= 0. || 2. * r >= (front - rear).min(right - left) {
            return Err(format!(
                "guides cross or corner exceeds half-span at y={y:.6} m. Check front>rear, right>left and corner radius"
            ));
        }
        let q = solid.n / 4;
        for (i, (x, z)) in [
            (right - r, front - r),
            (left + r, front - r),
            (left + r, rear + r),
            (right - r, rear + r),
        ]
        .into_iter()
        .enumerate()
        {
            for j in 0..q {
                let u = FRAC_PI_2 * (i as f64 + j as f64 / (q - 1) as f64);
                solid
                    .points
                    .push(DVec3::new(x + r * u.cos(), y, z + r * u.sin()));
            }
        }
    }
    Ok(())
}
