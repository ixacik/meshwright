//! Corresponding planar loops along a straight axis or a transported spline.
//! Keep the 2D contours until the end so concave caps can be triangulated in
//! their own planes, even on a twisted 3D path.
mod landmarks;
mod reduce;
use crate::{Mesh, Result, geometry::require};
use glam::{Quat, Vec2, Vec3};
use serde::Deserialize;
use std::f32::consts::{FRAC_PI_2, TAU};

#[derive(Deserialize, Clone, PartialEq)]
#[serde(untagged)]
pub(crate) enum Profile {
    Ellipse([f32; 2]),
    Rounded([f32; 3]),
    Polygon(Vec<Vec2>),
}

fn smooth_default() -> bool {
    true
}

#[derive(Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ProfileLoft {
    lod_error: Option<Vec<f32>>,
    #[serde(default)]
    slope_limits: Vec<(String, String, f32, f32, f32)>,
    sections: Vec<(f32, Profile)>,
    #[serde(default = "smooth_default")]
    smooth: bool,
    #[serde(default)]
    landmarks: landmarks::Marks,
    #[serde(default)]
    tangents: landmarks::Slopes,
    #[serde(default)]
    grain: bool,
}

#[derive(Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ProfileSweep {
    pub path: Vec<Vec3>,
    steps: Option<usize>,
    sections: Vec<(f32, Profile)>,
    #[serde(default)]
    twist: f32,
    up: Option<Vec3>,
    #[serde(default = "smooth_default")]
    smooth: bool,
    #[serde(default)]
    landmarks: landmarks::Marks,
    #[serde(default)]
    tangents: landmarks::Slopes,
    #[serde(default)]
    grain: bool,
}

fn turn(a: Vec2, b: Vec2, c: Vec2) -> f64 {
    (b.as_dvec2() - a.as_dvec2()).perp_dot(c.as_dvec2() - a.as_dvec2())
}

// Reject non-neighbouring edge contacts as well as proper crossings.
// Adjacent collinear edges are needed when matching dissimilar profiles.
pub(crate) fn simple(p: &[Vec2]) -> bool {
    loop_fault(p).is_none()
}

// Edges are indexed by their starting vertex. Report a degenerate edge twice.
fn loop_fault(p: &[Vec2]) -> Option<(usize, usize)> {
    let n = p.len();
    for i in 0..n {
        let (a, b) = (p[i], p[(i + 1) % n]);
        let prev = p[(i + n - 1) % n];
        if !a.is_finite() || a == b {
            return Some((i, i));
        }
        if turn(prev, a, b) == 0. && (prev - a).dot(b - a) > 0. {
            return Some(((i + n - 1) % n, i));
        }
        let (lo, hi) = (a.min(b), a.max(b));
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            let (c, d) = (p[j], p[(j + 1) % n]);
            if lo.cmpgt(c.max(d)).any() || hi.cmplt(c.min(d)).any() {
                continue;
            }
            if turn(a, b, c) * turn(a, b, d) <= 0. && turn(c, d, a) * turn(c, d, b) <= 0. {
                return Some((i, j));
            }
        }
    }
    None
}

fn area(p: &[Vec2]) -> f64 {
    p[1..].windows(2).map(|w| turn(p[0], w[0], w[1])).sum()
}

// A rounded section has four face midpoints and four quarter circles.
// Include both tangent points of each fillet, even on coarse LODs.
fn rounded_normal(i: usize, k: usize) -> Vec2 {
    let q = i / k;
    let j = i % k;
    let sx = if matches!(q, 1 | 2) { -1. } else { 1. };
    let sz = if q < 2 { -1. } else { 1. };
    let t = j.saturating_sub(1);
    let t = if q.is_multiple_of(2) { t } else { k - 2 - t };
    let (s, c) = match t {
        0 => (0., 1.),
        v if v == k - 2 => (1., 0.),
        _ => (FRAC_PI_2 * t as f32 / (k - 2) as f32).sin_cos(),
    };
    Vec2::new(sx * c, sz * s)
}

fn rounded(size: Vec3, k: usize) -> Vec<Vec2> {
    let half = size.truncate() * 0.5;
    (0..4 * k)
        .map(|i| {
            let n = rounded_normal(i, k);
            if i.is_multiple_of(k) {
                return half * n;
            }
            // Preserve the sign of a zero component at the arc/flat junction.
            n.signum() * (half - size.z) + size.z * n
        })
        .collect()
}

// Interpolating each fillet vertex independently warps the arc as a spoke
// narrows. Instead, interpolate the two spans and the common radius once.
// Weighted monotone tangents account for unevenly spaced section keys.
fn rounded_keys(input: &[(f32, Profile)]) -> Option<Vec<(Vec3, Vec3)>> {
    let size = input
        .iter()
        .map(|(_, p)| match *p {
            Profile::Rounded(dim) => Some(Vec3::from_array(dim)),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    let span = |i: usize| input[i + 1].0 - input[i].0;
    let slope = |i: usize| (size[i + 1] - size[i]) / span(i);
    Some(
        size.iter()
            .enumerate()
            .map(|(i, &point)| {
                let tangent = if i == 0 {
                    slope(0)
                } else if i + 1 == size.len() {
                    slope(i - 1)
                } else {
                    let (a, b) = (slope(i - 1), slope(i));
                    let (u, v) = (2. * span(i) + span(i - 1), span(i) + 2. * span(i - 1));
                    Vec3::from_array(std::array::from_fn(|c| {
                        if a[c] * b[c] > 0. {
                            (u + v) / (u / a[c] + v / b[c])
                        } else {
                            0.
                        }
                    }))
                };
                // Limit both handles at a knot together so the cubic's control
                // hull stays inside 2r < min(w,d) and first derivatives agree.
                let mut scale = 1_f32;
                for j in [i.checked_sub(1), (i + 1 < size.len()).then_some(i + 1)]
                    .into_iter()
                    .flatten()
                {
                    let handle = tangent * ((input[j].0 - input[i].0) / 3.);
                    for c in 0..2 {
                        let room = point[c] - 2. * point.z;
                        let decrease = 2. * handle.z - handle[c];
                        if decrease >= room {
                            scale = scale.min(0.99 * room / decrease);
                        }
                    }
                }
                (point, tangent * scale)
            })
            .collect(),
    )
}

impl Profile {
    pub(crate) fn contour(&self, n: usize) -> Result<Vec<Vec2>> {
        // Start on +width, moving toward -depth. Align the axes across
        // analytic profiles so an ellipse can transition to a rounded box.
        let k = n.div_ceil(4).max(3);
        let mut p: Vec<Vec2> = match *self {
            Self::Ellipse([w, d]) => {
                require(
                    w > 0. && d > 0.,
                    "profile ellipse needs positive width and depth",
                )?;
                (0..4 * k)
                    .map(|i| {
                        let (s, c) = (TAU * i as f32 / (4 * k) as f32).sin_cos();
                        Vec2::new(w * c, -d * s) * 0.5
                    })
                    .collect()
            }
            Self::Rounded([w, d, r]) => {
                require(
                    r > 0. && 2. * r < w.min(d),
                    "profile corner radius must be positive and below both half-spans",
                )?;
                rounded(Vec3::new(w, d, r), k)
            }
            Self::Polygon(ref points) => {
                require(
                    (3..=256).contains(&points.len()),
                    "profile polygon needs 3..256 vertices",
                )?;
                points.clone()
            }
        };
        if let Some((i, j)) = loop_fault(&p) {
            let issue = if i == j {
                format!("invalid or zero-length edge {i}")
            } else {
                format!("edges {i} and {j} intersect or overlap")
            };
            return Err(format!(
                "E200 profile must be a simple loop ({issue}). Omit the closing point"
            ));
        }
        let signed_area = area(&p);
        require(
            signed_area != 0.,
            "profile must be a simple loop with nonzero area",
        )?;
        if signed_area > 0. {
            p[1..].reverse();
        }
        Ok(p)
    }
}

fn lengths(p: &[Vec2]) -> Vec<f32> {
    let mut out = vec![0.];
    for i in 0..p.len() {
        out.push(out[i] + p[i].distance(p[(i + 1) % p.len()]));
    }
    out
}

struct Sections {
    grain: bool,
    columns: std::collections::BTreeMap<String, usize>,
    weights: Vec<Vec<f32>>,
    keys: Vec<f32>,
    rows: Vec<Vec<Vec2>>,
    rounded: Option<Vec<(Vec3, Vec3)>>,
}

impl Sections {
    fn new(input: &[(f32, Profile)], n: usize, guided: bool) -> Result<Self> {
        require(
            (2..=128).contains(&input.len())
                && input.iter().all(|(s, _)| s.is_finite())
                && input.windows(2).all(|s| s[0].0 < s[1].0),
            "provide 2..128 profile stations in strictly increasing order",
        )?;
        let keys = input.iter().map(|s| s.0).collect();
        let mut rows = input
            .iter()
            .enumerate()
            .map(|(i, (at, profile))| {
                profile
                    .contour(n)
                    .map_err(|e| format!("{e} (section {i}, station {at})"))
            })
            .collect::<Result<Vec<_>>>()?;
        if !guided && rows.iter().any(|r| r.len() != rows[0].len()) {
            // Different vertex counts have no implicit correspondence. Split
            // at every authored perimeter fraction, retaining corner vertices.
            let mut breaks = vec![];
            let mut spans = vec![];
            for row in &rows {
                let mut u = lengths(row);
                let total = u[row.len()];
                for t in &mut u {
                    *t /= total;
                }
                require(
                    u.windows(2).all(|w| w[0] < w[1]),
                    "profile edges too short for perimeter matching",
                )?;
                breaks.extend_from_slice(&u[..row.len()]);
                spans.push(u);
            }
            breaks.sort_by(f32::total_cmp);
            breaks.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
            require(
                breaks.len() <= 512,
                "too many perimeter splits. Use matching profile vertex counts",
            )?;
            for (row, u) in rows.iter_mut().zip(spans) {
                let m = row.len();
                *row = breaks
                    .iter()
                    .map(|&s| {
                        let j = u.partition_point(|&v| v <= s) - 1;
                        if u[j + 1] - s < 1e-6 {
                            row[(j + 1) % m]
                        } else {
                            row[j].lerp(row[(j + 1) % m], (s - u[j]) / (u[j + 1] - u[j]))
                        }
                    })
                    .collect();
            }
        }
        Ok(Self {
            keys,
            rows,
            rounded: rounded_keys(input),
            columns: Default::default(),
            weights: vec![],
            grain: false,
        })
    }

    fn sample(&self, s: f32, smooth: bool) -> Vec<Vec2> {
        let k = &self.keys;
        let j = k.partition_point(|&t| t < s);
        if k[j] == s {
            return self.rows[j].clone();
        }
        let i = j - 1;
        let h = k[j] - k[i];
        let t = (s - k[i]) / h;
        if smooth && let Some(keys) = &self.rounded {
            let ((a, da), (b, db)) = (keys[i], keys[j]);
            let size =
                a + (b - a) * t * t * (3. - 2. * t) + h * t * (1. - t) * ((1. - t) * da - t * db);
            return rounded(size, self.rows[0].len() / 4);
        }
        (0..self.rows[0].len())
            .map(|v| {
                let at = |i: usize| self.rows[i][v];
                if !smooth {
                    return at(i).lerp(at(j), t);
                }
                // Scalar monotone cubic tangents avoid overshooting a narrow waist.
                let slope = |i: usize| (at(i + 1) - at(i)) / (k[i + 1] - k[i]);
                let slope_at = |i: usize| {
                    if i == 0 {
                        return slope(0);
                    }
                    if i == k.len() - 1 {
                        return slope(i - 1);
                    }
                    let (a, b) = (slope(i - 1), slope(i));
                    let harmonic =
                        |a: f32, b: f32| if a * b > 0. { 2. * a * b / (a + b) } else { 0. };
                    Vec2::new(harmonic(a.x, b.x), harmonic(a.y, b.y))
                };
                let tangent = |r: usize| slope_at(r) * self.weights.get(r).map_or(1., |row| row[v]);
                at(i)
                    + (at(j) - at(i)) * t * t * (3. - 2. * t)
                    + h * t * (1. - t) * ((1. - t) * tangent(i) - t * tangent(j))
            })
            .collect()
    }
}

// Use an ear with good aspect ratio before a narrow one. Interior and edge
// points both block an ear so no boundary edge is lost to a T junction.
fn cap(p: &[Vec2]) -> Result<Vec<[usize; 3]>> {
    let mut ring: Vec<_> = (0..p.len()).collect();
    let mut faces = Vec::with_capacity(p.len() - 2);
    while ring.len() > 2 {
        let n = ring.len();
        let mut best = None;
        let mut score = 0.;
        for i in 0..n {
            let tri = [ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]];
            let [a, b, c] = tri.map(|k| p[k]);
            let quality = -turn(a, b, c)
                / f64::from(a.distance_squared(b) + b.distance_squared(c) + c.distance_squared(a));
            if quality <= score {
                continue;
            }
            if ring.iter().any(|&v| {
                !tri.contains(&v)
                    && turn(a, b, p[v]) <= 0.
                    && turn(b, c, p[v]) <= 0.
                    && turn(c, a, p[v]) <= 0.
            }) {
                continue;
            }
            score = quality;
            best = Some((i, tri));
        }
        let (i, tri) =
            best.ok_or("E200 cannot triangulate profile cap. Check loop order and spacing")?;
        faces.push(tri);
        ring.remove(i);
    }
    // Greedy clipping can leave the final few triangles on one nearly
    // straight edge. Flip a diagonal only if both new ears have better
    // aspect ratios and their orientations still match the contour.
    let quality = |t: [usize; 3]| {
        let [a, b, c] = t.map(|i| p[i]);
        let longest = a
            .distance_squared(b)
            .max(a.distance_squared(c))
            .max(b.distance_squared(c));
        -turn(a, b, c) / f64::from(longest)
    };
    for _ in 0..4 {
        let mut changed = false;
        for i in 0..faces.len() {
            let score = quality(faces[i]);
            if score >= 1. / 100. {
                continue;
            }
            for k in 0..3 {
                let [a, b, c] = [k, (k + 1) % 3, (k + 2) % 3].map(|j| faces[i][j]);
                let Some(j) = faces
                    .iter()
                    .enumerate()
                    .position(|(j, t)| i != j && t.contains(&a) && t.contains(&b))
                else {
                    continue;
                };
                let d = *faces[j].iter().find(|&&v| v != a && v != b).unwrap();
                let (u, v) = ([a, d, c], [d, b, c]);
                if quality(u).min(quality(v)) > score {
                    faces[i] = u;
                    faces[j] = v;
                    changed = true;
                    break;
                }
            }
        }
        if !changed {
            break;
        }
    }
    Ok(faces)
}

struct Station {
    at: f32,
    center: Vec3,
    tangent: Vec3,
    width: Vec3,
}

fn skin(sections: &Sections, stations: &[Station], smooth: bool) -> Result<Mesh> {
    let n = sections.rows[0].len();
    require(
        stations.len() * n <= 300_000,
        "oversized profile surface. Reduce segments or profile vertices",
    )?;
    let mut mesh = Mesh::default();
    let grain = sections.grain.then(|| {
        sections
            .rows
            .iter()
            .map(|p| lengths(p))
            .max_by(|a, b| a[n].total_cmp(&b[n]))
            .unwrap()
    });
    let mut last_u = vec![];
    let mut v = 0.;
    let start = stations[0].at;
    let span = stations.last().unwrap().at - start;
    for (j, st) in stations.iter().enumerate() {
        let row = sections.sample(st.at, smooth);
        if !simple(&row) || area(&row) >= 0. {
            return Err(format!(
                "E200 profile folds between stations at sample {j} (station {}). Align first vertices and loop correspondence or disable smoothing",
                st.at
            ));
        }
        let depth = st.width.cross(st.tangent);
        let base = mesh.points.len();
        mesh.points
            .extend(row.iter().map(|q| st.center + q.x * st.width + q.y * depth));
        if j == 0 || j + 1 == stations.len() {
            let lo = row.iter().copied().reduce(Vec2::min).unwrap();
            let hi = row.iter().copied().reduce(Vec2::max).unwrap();
            for mut t in cap(&row)? {
                if j == 0 {
                    t.swap(1, 2);
                }
                let uv = t.map(|i| row[i]);
                mesh.charts.push(if j == 0 { 1 } else { 2 });
                mesh.wrapped.push(uv.map(|q| (q - lo) / (hi - lo)));
                mesh.face(t.map(|i| base + i), uv);
            }
        }
        let u = grain.clone().unwrap_or_else(|| lengths(&row));
        if j > 0 {
            let prev = &stations[j - 1];
            let axis = st.tangent + prev.tangent;
            let dv = st.center.distance(prev.center);
            let va = 1. - (prev.at - start) / span;
            let vb = 1. - (st.at - start) / span;
            for i in 0..n {
                let next = base + (i + 1) % n;
                let here = base + i;
                let advance = axis.dot(mesh.points[here] - mesh.points[here - n]);
                if advance <= 0. {
                    let step = axis.dot(st.center - prev.center);
                    let fix = if step > 0. {
                        let scale = step / (step - advance);
                        format!(
                            "Scale both profile axes by less than {scale:.5} at this pair, or soften the path"
                        )
                    } else {
                        "Remove the cusp or soften the path".to_owned()
                    };
                    return Err(format!(
                        "E200 profile sweep folds inside a bend between samples {} and {j} (stations {} to {}, profile vertex {i}). {fix}",
                        j - 1,
                        prev.at,
                        st.at
                    ));
                }
                let ids = [here - n, next - n, next, here];
                let [a, b, c, d] = ids.map(|k| mesh.points[k]);
                let alignment = (b - a).normalize().dot((c - d).normalize());
                if !alignment.is_finite() || alignment <= -0.99999 {
                    return Err(format!(
                        "E200 profile edge {i} reverses between samples {} and {j} (stations {} to {}). Align the first vertices or add intermediate sections",
                        j - 1,
                        prev.at,
                        st.at
                    ));
                }
                let uv = [
                    Vec2::new(last_u[i], v),
                    Vec2::new(last_u[i + 1], v),
                    Vec2::new(u[i + 1], v + dv),
                    Vec2::new(u[i], v + dv),
                ];
                let wrap = [
                    Vec2::new(last_u[i] / last_u[n], va),
                    Vec2::new(last_u[i + 1] / last_u[n], va),
                    Vec2::new(u[i + 1] / u[n], vb),
                    Vec2::new(u[i] / u[n], vb),
                ];
                // Use the short diagonal when the section rotates. The long
                // one can pass through the axis of a coarse twisted shape.
                let triangles = if a.distance_squared(c) > b.distance_squared(d) {
                    [[0, 1, 3], [1, 2, 3]]
                } else {
                    [[0, 1, 2], [0, 2, 3]]
                };
                for order in triangles {
                    mesh.charts.push(0);
                    mesh.wrapped.push(order.map(|k| wrap[k]));
                    mesh.face(order.map(|k| ids[k]), order.map(|k| uv[k]));
                }
            }
            v += dv;
        }
        last_u = u;
    }
    Ok(mesh)
}

impl ProfileLoft {
    pub fn build(&self, n: usize) -> Result<Mesh> {
        self.build_lod(n, 0)
    }
    fn error(&self, lod: usize) -> f32 {
        self.lod_error
            .as_ref()
            .and_then(|errors| errors.iter().rev().nth(2 - lod.min(2)))
            .copied()
            .unwrap_or(0.)
    }
    pub(crate) fn finer_level(&self, lod: usize) -> Option<usize> {
        (0..lod)
            .rev()
            .find(|&level| self.error(level) < self.error(lod))
    }
    pub(crate) fn build_lod(&self, n: usize, lod: usize) -> Result<Mesh> {
        let mut shapes = Sections::new(&self.sections, n, !self.landmarks.is_empty())?;
        shapes.guided(
            &self.sections,
            &self.landmarks,
            &self.tangents,
            self.grain,
            self.smooth,
        )?;
        if let Some(errors) = &self.lod_error {
            require(
                self.landmarks.is_empty(),
                "landmark lofts retain their named spans. Remove lod_error",
            )?;
            require(
                !self.smooth
                    && self
                        .sections
                        .iter()
                        .all(|(_, p)| matches!(p, Profile::Polygon(_))),
                "profile_loft lod_error requires polygon rows and smooth=false",
            )?;
            require(
                (2..=3).contains(&errors.len()) && errors.iter().all(|e| e.is_finite() && *e >= 0.),
                "profile_loft lod_error requires two or three nonnegative lengths",
            )?;
            let error = self.error(lod);
            if error > 0.
                && let Some(reduced) = shapes.reduced(error)
                && let Ok(mesh) = self.skin(&reduced, n)
            {
                return Ok(mesh);
            }
        }
        self.skin(&shapes, n)
    }

    fn skin(&self, shapes: &Sections, n: usize) -> Result<Mesh> {
        let steps = if self.smooth && (shapes.keys.len() > 2 || !shapes.weights.is_empty()) {
            (n / 8).clamp(2, 16)
        } else {
            1
        };
        let station = |at| Station {
            at,
            center: Vec3::Y * at,
            tangent: Vec3::Y,
            width: Vec3::X,
        };
        let mut stations = vec![];
        for w in shapes.keys.windows(2) {
            for j in 0..steps {
                stations.push(station(w[0] + (w[1] - w[0]) * (j as f32 / steps as f32)));
            }
        }
        stations.push(station(*shapes.keys.last().unwrap()));
        let mut mesh = skin(shapes, &stations, self.smooth)?;
        let width = shapes.rows[0].len();
        require(
            self.slope_limits.len() <= 128,
            "maximum 128 landmark slope limits",
        )?;
        for (name, axis, from, to, limit) in &self.slope_limits {
            let col = *shapes
                .columns
                .get(name)
                .ok_or_else(|| format!("unknown slope landmark {name}"))?;
            let component = match axis.as_str() {
                "x" => 0,
                "z" => 2,
                _ => return Err("slope axis must be x or z".into()),
            };
            require(
                from < to
                    && *from >= stations[0].at
                    && *to <= stations.last().unwrap().at
                    && (0.0..=90.).contains(limit),
                "slope limits require an increasing interval inside the loft and 0..90 degrees",
            )?;
            let mut peak = (0., Vec3::ZERO);
            for i in 1..stations.len() {
                if stations[i].at <= *from || stations[i - 1].at >= *to {
                    continue;
                }
                let a = mesh.points[(i - 1) * width + col];
                let b = mesh.points[i * width + col];
                let turn = (b[component] - a[component])
                    .abs()
                    .atan2(b.y - a.y)
                    .to_degrees();
                if turn > peak.0 {
                    peak = (turn, (a + b) * 0.5);
                }
            }
            if peak.0 > *limit {
                mesh.slope_issues.push((peak.1,format!("{name} {axis} slope {:.2}° exceeds {limit}° at {:.3}mm. Lengthen the transition or adjust its tangents",peak.0,peak.1.y*1000.)));
            }
        }
        Ok(mesh)
    }
}

// A clamped cubic spline in chord-length parameter. End directions agree
// with start/end anchors. The interior first derivatives solve a tridiagonal
// system that also matches second derivatives at the waypoints.
struct Spline<'a> {
    path: &'a [Vec3],
    deriv: Vec<Vec3>,
    chords: Vec<f32>,
}

impl<'a> Spline<'a> {
    fn new(path: &'a [Vec3]) -> Result<Self> {
        require(
            (2..=4096).contains(&path.len()),
            "profile sweep path needs 2..4096 waypoints",
        )?;
        let chords = path
            .windows(2)
            .map(|p| p[1].distance(p[0]))
            .collect::<Vec<_>>();
        require(
            chords.iter().all(|&d| d > 0. && d.is_finite()),
            "profile sweep path has coincident or non-finite points",
        )?;
        let dir = |i: usize| (path[i + 1] - path[i]) / chords[i];
        let last = chords.len();
        let mut deriv = vec![Vec3::ZERO; last + 1];
        deriv[0] = dir(0);
        deriv[last] = dir(last - 1);
        let mut upper = vec![0.; last];
        for i in 1..last {
            require(
                dir(i - 1).dot(dir(i)) > -0.99999,
                "profile sweep path reverses direction",
            )?;
            let a = chords[i] / (chords[i] + chords[i - 1]);
            let b = 1. - a;
            let diag = 2. - a * upper[i - 1];
            upper[i] = b / diag;
            deriv[i] = (3. * (a * dir(i - 1) + b * dir(i)) - a * deriv[i - 1]) / diag;
        }
        for i in (1..last).rev() {
            deriv[i] = deriv[i] - upper[i] * deriv[i + 1];
        }
        Ok(Self {
            path,
            deriv,
            chords,
        })
    }

    fn eval(&self, i: usize, t: f32) -> (Vec3, Vec3) {
        let p = self.path[i];
        let q = self.path[i + 1];
        let a = self.chords[i] * self.deriv[i];
        let b = self.chords[i] * self.deriv[i + 1];
        let pos = p.lerp(q, t * t * (3. - 2. * t)) + t * (1. - t) * ((1. - t) * a - t * b);
        let tangent = (q - p) * (6. * t * (1. - t))
            + a * ((1. - t) * (1. - 3. * t))
            + b * (t * (3. * t - 2.));
        (pos, tangent)
    }
}

// The coil constructor and swept profiles share one interpolation and
// transport law, so that a coil stays concentric with its guide sweep.
const LUT: usize = 96;
pub(crate) struct Route<'a> {
    curve: Spline<'a>,
    arc: Vec<f32>,
    frames: Vec<(Vec3, Vec3)>,
    pub length: f32,
}

fn transport(old: Vec3, new: Vec3, axis: Vec3) -> Result<Vec3> {
    require(
        old.dot(new) > -0.9999,
        "profile sweep spline reverses between samples",
    )?;
    let a = Quat::from_rotation_arc(old, new) * axis;
    a.reject_from_normalized(new)
        .try_normalize()
        .ok_or_else(|| "E200 singular profile frame".into())
}

impl<'a> Route<'a> {
    pub fn new(path: &'a [Vec3], up: Option<Vec3>) -> Result<Self> {
        let curve = Spline::new(path)?;
        // Fixed arc-length lookup independent of LOD so that intermediate
        // profile keys land at the same physical location on every build.
        let mut arc = vec![0.];
        let mut prev = path[0];
        let mut length = 0.;
        let mut sum = 0_f64;
        for i in 0..curve.chords.len() {
            for j in 1..=LUT {
                let (p, _) = curve.eval(i, j as f32 / LUT as f32);
                if path.len() > 128 {
                    sum += f64::from(p.distance(prev));
                    length = sum as f32;
                } else {
                    length += p.distance(prev);
                }
                arc.push(length);
                prev = p;
            }
        }
        require(
            length.is_finite() && arc.windows(2).all(|w| w[1] > w[0]),
            "profile sweep path is too small or has a cusp",
        )?;
        for s in &mut arc {
            *s /= length;
        }
        let mut last = curve.deriv[0];
        let up = up.unwrap_or(if last.x.abs() < 0.95 {
            Vec3::X
        } else {
            Vec3::Z
        });
        let mut axis = last
            .cross(up)
            .cross(last)
            .try_normalize()
            .ok_or("E200 profile sweep up needs a width vector nonparallel to the path")?;
        // Integrate roll on the same fixed grid as arc length. Transporting
        // between tessellated stations changes the frame at a design key
        // whenever an edit inserts a station or changes the review LOD.
        let mut frames = Vec::with_capacity(arc.len());
        frames.push((last, axis));
        for j in 1..arc.len() - 1 {
            let d = curve.eval(j / LUT, (j % LUT) as f32 / LUT as f32).1;
            let tangent = d
                .try_normalize()
                .ok_or("E200 profile sweep spline has a cusp")?;
            axis = transport(last, tangent, axis)?;
            frames.push((tangent, axis));
            last = tangent;
        }

        Ok(Self {
            curve,
            arc,
            frames,
            length,
        })
    }

    pub fn knots(&self) -> impl Iterator<Item = f32> + '_ {
        self.arc.iter().step_by(LUT).copied()
    }

    pub fn sample(&self, at: f32) -> Result<(Vec3, Vec3, Vec3)> {
        let arc = &self.arc;
        let j = arc.partition_point(|&v| v < at).max(1) - 1;
        let i = j / LUT;
        let u = (at - arc[j]) / (arc[j + 1] - arc[j]);
        let (center, d) = self.curve.eval(i, ((j % LUT) as f32 + u) / LUT as f32);
        let tangent = d
            .try_normalize()
            .ok_or("E200 profile sweep spline has a cusp")?;
        let (previous, axis) = self.frames[j];
        let axis = transport(previous, tangent, axis)?;

        Ok((center, tangent, axis))
    }
}

impl ProfileSweep {
    pub fn build(&self, n: usize) -> Result<Mesh> {
        let mut shapes = Sections::new(&self.sections, n, !self.landmarks.is_empty())?;
        shapes.guided(
            &self.sections,
            &self.landmarks,
            &self.tangents,
            self.grain,
            self.smooth,
        )?;
        require(
            shapes.keys[0] == 0. && shapes.keys.last() == Some(&1.),
            "profile sweep stations are arc fractions. Start at 0 and end at 1",
        )?;
        require(
            self.twist.abs() <= 1440.,
            "profile sweep twist must be within ±1440 degrees",
        )?;
        let route = Route::new(&self.path, self.up)?;
        let curve = &route.curve;
        let mut keys = shapes.keys.clone();
        for i in 1..curve.chords.len() {
            let at = route.arc[i * LUT];
            if !shapes.keys.iter().any(|&v| (at - v).abs() < 1e-5) {
                keys.push(at);
            }
        }
        keys.sort_by(f32::total_cmp);

        let mut stations = vec![];
        let mut sample = |at: f32| -> Result<()> {
            let (center, tangent, axis) = route.sample(at)?;
            let width = Quat::from_axis_angle(tangent, at * self.twist.to_radians()) * axis;
            stations.push(Station {
                at,
                center,
                tangent,
                width,
            });
            Ok(())
        };
        let angular_steps = self.twist.abs() / 15.;
        // Dense inputs already carry sampled stations (e.g. a helix).
        // Keep the 300k vertex limit in skin and avoid multiplying samples.
        let subdivisions = if let Some(steps) = self.steps {
            require(
                (1..=16).contains(&steps),
                "profile_sweep steps must be 1..16",
            )?;
            steps
        } else if self.path.len() > 128 {
            1
        } else if curve.chords.len() > 1 || (self.smooth && shapes.keys.len() > 2) {
            (n / 8).clamp(3, 16)
        } else {
            1
        };
        for w in keys.windows(2) {
            let steps = subdivisions.max(((w[1] - w[0]) * angular_steps).ceil() as usize);
            for j in 0..steps {
                sample(w[0] + (w[1] - w[0]) * (j as f32 / steps as f32))?;
            }
        }
        sample(1.)?;
        skin(&shapes, &stations, self.smooth)
    }
}

// On a regular analytic sweep the cap and the wall meet at a hard edge.
// The wall normal is perpendicular to both parameter lines, independent
// of the chosen triangle diagonals or taper angle. Polygon corners, mixed
// outlines, linear profiles and modified solids keep ordinary mesh normals.
pub(crate) fn shade(form: &crate::spec::Form, mesh: &mut Mesh) {
    use crate::spec::Form;
    let sections = match form {
        Form::ProfileSweep(s) if s.smooth && s.landmarks.is_empty() => &s.sections,
        Form::ProfileLoft(s) if s.smooth && s.landmarks.is_empty() => &s.sections,
        _ => return,
    };
    let rounded = sections
        .iter()
        .all(|(_, p)| matches!(p, Profile::Rounded(_)));
    if !rounded
        && !sections
            .iter()
            .all(|(_, p)| matches!(p, Profile::Ellipse(_)))
    {
        return;
    }
    // The first cap is triangulated without inserting a center vertex.
    let n = mesh.charts.iter().take_while(|&&id| id == 1).count() + 2;
    let k = n / 4;
    let rows = mesh.points.len() / n;
    let axes = mesh
        .points
        .chunks_exact(n)
        .map(|p| {
            let x = (p[0] - p[2 * k]) * 0.5;
            let y = (p[3 * k] - p[k]) * 0.5;
            let center = p[0] - x;
            (x, y, center)
        })
        .collect::<Vec<_>>();
    let mut normals = Vec::with_capacity(mesh.points.len());
    for (j, &(x, y, p)) in axes.iter().enumerate() {
        let (w, d) = (x.normalize_or_zero(), y.normalize_or_zero());
        let next = (j + 1).min(rows - 1);
        let prev = j.saturating_sub(1);
        let h0 = p.distance(axes[prev].2);
        let h1 = p.distance(axes[next].2);
        for i in 0..n {
            let around = if rounded {
                let v = rounded_normal(i, k);
                w * v.y - d * v.x
            } else {
                let (s, c) = (TAU * i as f32 / n as f32).sin_cos();
                -s * x - c * y
            };
            let at = |row| mesh.points[row * n + i];
            let along = if h0 == 0. || h1 == 0. {
                at(next) - at(prev)
            } else {
                // Three-point derivative with unequal station intervals.
                (at(j) - at(prev)) * (h1 / h0) + (at(next) - at(j)) * (h0 / h1)
            };
            normals.push(around.cross(along).normalize_or_zero());
        }
    }
    for ((&tri, &chart), ns) in mesh
        .triangles
        .iter()
        .zip(&mesh.charts)
        .zip(&mut mesh.normals)
    {
        if chart != 0 {
            let (x, y, _) = axes[if chart == 1 { 0 } else { rows - 1 }];
            *ns = [x.cross(y).normalize() * if chart == 1 { 1. } else { -1. }; 3];
        } else {
            let [a, b, c] = tri.map(|i| mesh.points[i]);
            let face = (b - a).cross(c - a);
            for (normal, id) in ns.iter_mut().zip(tri) {
                if normals[id].dot(face) > 0. {
                    *normal = normals[id];
                }
            }
        }
    }
}
