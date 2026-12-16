//! An open sweep whose start rail is the actual sampled border of the
//! uncut grid. Reuse the last rail of the rolled lip as the first rail
//! of the liner, including partial spans and coarse levels of detail.
use super::{Grid, face};
use crate::{Mesh, Result, geometry::require};
use glam::{Vec2, Vec3};
use serde::Deserialize;

#[derive(Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EdgeReturn {
    pub name: String,
    pub edge: String,
    pub depth: f32,
    #[serde(default)]
    pub radius: f32,
    pub material: Option<String>,
    pub liner: Option<String>,
    #[serde(default)]
    pub length: f32,
    #[serde(default)]
    pub clearance: f32,
    #[serde(default = "whole")]
    pub span: [f32; 2],
    pub floor_height: Option<f32>,
    pub tyre: Option<(Vec3, f32, f32, f32)>,
}
fn whole() -> [f32; 2] {
    [0., 1.]
}

struct Station {
    u: f32,
    origin: Vec3,
    across: Vec3,
    rear: Vec3,
}
impl EdgeReturn {
    /// Clip to the padded axial range before measuring the radial margin.
    /// A corner-only test misses contact through the middle of a long face.
    pub(crate) fn check_tyre(
        &self,
        axis: Vec3,
        lip: &Mesh,
        liner: Option<&Mesh>,
        backing: Option<&Mesh>,
    ) -> Result<Option<f32>> {
        let Some((center, radius, width, margin)) = self.tyre else {
            return Ok(None);
        };
        require(
            center.is_finite()
                && radius > 0.
                && width > 0.
                && margin >= 0.
                && (radius + width + margin).is_finite(),
            "tyre needs [local center, positive radius, positive width, nonnegative margin]",
        )?;
        let u = axis.any_orthonormal_vector();
        let v = axis.cross(u);
        let mut nearest = f32::INFINITY;
        let mut source = "";
        for (name, part) in [("return", Some(lip)), ("liner", liner), ("back", backing)] {
            let Some(mesh) = part else { continue };
            for t in &mesh.triangles {
                let triangle = t.map(|k| {
                    let p = mesh.points[k] - center;
                    Vec3::new(p.dot(u), p.dot(v), p.dot(axis))
                });
                let d = radial_distance(triangle, width * 0.5 + margin);
                if d < nearest {
                    nearest = d;
                    source = name;
                }
            }
        }
        if nearest < radius + margin - 1e-6 {
            return Err(format!(
                "E425 {}_{source} intersects the padded tyre envelope. Radial margin {:.2} mm, required {:.2} mm. Raise the arch or move the liner and backing clear of the tyre",
                self.name,
                (nearest - radius) * 1000.,
                margin * 1000.
            ));
        }
        Ok(nearest.is_finite().then_some(nearest - radius))
    }

    pub(crate) fn host_uv(&self, u: f32) -> Vec2 {
        let [a, b] = self.span;
        let t = a + u * (b - a);
        match self.edge.as_str() {
            "front" => Vec2::new(t, 0.),
            "rear" => Vec2::new(t, 1.),
            "left" => Vec2::new(0., t),
            _ => Vec2::new(1., t),
        }
    }

    pub(crate) fn build(
        &self,
        rows: &[Vec<Vec3>],
        back: Vec3,
        normal: bool,
    ) -> Result<(Mesh, Option<Mesh>, Option<Mesh>)> {
        let g = Grid::new(rows, back);
        let (count, reverse) = match self.edge.as_str() {
            "front" => (rows[0].len(), false),
            "rear" => (rows[0].len(), true),
            "left" => (rows.len(), true),
            "right" => (rows.len(), false),
            _ => return Err("E200 return_edge needs front, rear, left or right".into()),
        };
        let reverse = reverse ^ g.reverse;
        let [a, b] = self.span;
        let wall = back.length();
        require(
            a >= 0. && a < b && b <= 1.,
            "return_edge span needs 0 <= start < end <= 1",
        )?;
        require(
            self.radius >= 0. && self.depth.is_finite() && self.depth > wall.max(self.radius),
            "return_edge depth must exceed the shell thickness and the nonnegative radius",
        )?;
        require(
            self.clearance >= 0.
                && self.length.is_finite()
                && self.clearance.is_finite()
                && if self.liner.is_some() {
                    self.length > 0.
                } else {
                    self.length == 0. && self.clearance == 0.
                },
            "supply liner material with positive length and nonnegative clearance",
        )?;
        let axis = back.normalize();
        let mut path = vec![];
        let n = (count - 1) as f32;
        // Interpolate a partial station on the actual chord, never a point
        // evaluated on a more detailed limit surface.
        let at = |i: usize| {
            let uv = match self.edge.as_str() {
                "front" => Vec2::new(i as f32 / n, 0.),
                "rear" => Vec2::new(i as f32 / n, 1.),
                "left" => Vec2::new(0., i as f32 / n),
                _ => Vec2::new(1., i as f32 / n),
            };
            let (p, u, v) = g.eval(uv);
            let dir = if matches!(self.edge.as_str(), "front" | "rear") {
                u
            } else {
                v
            };
            let across = axis.cross(dir).normalize_or_zero() * if reverse { -1. } else { 1. };
            let rear = if normal {
                p - g.sample(uv).1 * wall
            } else {
                p + back
            };
            (p, across, rear)
        };
        let inside = (1..count - 1)
            .map(|i| i as f32 / n)
            .filter(|&t| t > a + 1e-6 && t < b - 1e-6);
        for t in std::iter::once(a).chain(inside).chain([b]) {
            let i = ((t * n).round() as usize).min(count - 1);
            let (origin, across, rear) = if (t - i as f32 / n).abs() < 1e-6 {
                at(i)
            } else {
                let lo = ((t * n) as usize).min(count - 2);
                let f = t * n - lo as f32;
                let (x, d, y) = at(lo);
                let (p, e, q) = at(lo + 1);
                (x.lerp(p, f), d.lerp(e, f).normalize_or_zero(), y.lerp(q, f))
            };
            require(
                across.length_squared() > 0.9,
                "return_edge ambiguous edge tangent",
            )?;
            path.push(Station {
                u: (t - a) / (b - a),
                origin,
                across,
                rear,
            });
        }
        let r = self.radius;
        let mut lip = vec![Vec2::ZERO, Vec2::new(wall, 0.)];
        if r > 0. {
            for i in 1..=4 {
                let (sin, cos) = (std::f32::consts::FRAC_PI_2 * i as f32 / 4.).sin_cos();
                lip.push(Vec2::new(wall + r * sin, r * (1. - cos)));
            }
        }
        lip.push(Vec2::new(wall + r, self.depth));
        let outside = lip.len();
        lip.extend([Vec2::new(r, self.depth), Vec2::new(0., wall)]);
        let lip = sweep(&path, axis, &lip, outside, false, reverse)?;
        let mut backing = None;
        if self.floor_height.is_some() {
            require(
                self.liner.is_some() && axis.y.abs() < 1e-5,
                "floor_height requires a liner and horizontal back vector",
            )?;
        }
        let liner = if self.liner.is_some() {
            let steps = if self.clearance > 0. { 8 } else { 1 };
            let offset = |i, x| {
                let t = i as f32 / steps as f32;
                let f = (2. * t).min(1.);
                Vec2::new(
                    x - self.clearance * f * f * (3. - 2. * f),
                    self.depth + self.length * t,
                )
            };
            let profile = (0..=steps)
                .map(|i| offset(i, wall + r))
                .chain((0..=steps).rev().map(|i| offset(i, r)))
                .collect::<Vec<_>>();
            let mesh = sweep(&path, axis, &profile, steps + 1, true, reverse)?;
            if let Some(y) = self.floor_height {
                let rail = mesh
                    .points
                    .chunks_exact(profile.len())
                    .map(|station| station[steps])
                    .collect::<Vec<_>>();
                require(
                    rail.iter().all(|p| p.y > y),
                    "floor_height needs to be below the whole liner edge",
                )?;
                let levels = (rail.len() / 10).clamp(2, 32);
                let grid = (0..=levels)
                    .map(|j| {
                        let t = j as f32 / levels as f32;
                        rail.iter()
                            .map(|&p| p.with_y(p.y + (y - p.y) * t))
                            .collect::<Vec<_>>()
                    })
                    .collect::<Vec<_>>();
                let mut m = crate::panel::build_openings(&grid, back, &[])
                    .map_err(|e| format!("floor_height: {e}"))?;
                m.open_perimeter = true;
                m.perimeter = rail.into_iter().map(|p| (p, -axis)).collect();
                for (i, &chart) in m.charts.iter().enumerate() {
                    if chart == 0 {
                        for (uv, &id) in m.wrapped[i].iter_mut().zip(&m.triangles[i]) {
                            uv.x = path[id % path.len()].u;
                        }
                    }
                }
                backing = Some(m);
            }
            Some(mesh)
        } else {
            None
        };
        Ok((lip, liner, backing))
    }
}

// Intersection of the triangle with -half <= z <= half is a convex
// polygon. Project it onto the axle-normal plane and find the nearest
// point, including cases where the axle pierces the polygon interior.
fn radial_distance(triangle: [Vec3; 3], half: f32) -> f32 {
    let mut ring = [Vec2::ZERO; 6];
    let mut n = 0;
    for i in 0..3 {
        let (p, q) = (triangle[i], triangle[(i + 1) % 3]);
        if p.z.abs() <= half {
            ring[n] = p.truncate();
            n += 1;
        }
        let first = if p.z < q.z { -half } else { half };
        for z in [first, -first] {
            if p.z.min(q.z) < z && z < p.z.max(q.z) {
                ring[n] = p.lerp(q, (z - p.z) / (q.z - p.z)).truncate();
                n += 1;
            }
        }
    }
    let (mut lo, mut hi, mut d) = (f32::INFINITY, f32::NEG_INFINITY, f32::INFINITY);
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        let side = a.perp_dot(b);
        lo = lo.min(side);
        hi = hi.max(side);
        let v = b - a;
        let t = (-a.dot(v) / v.length_squared().max(f32::MIN_POSITIVE)).clamp(0., 1.);
        d = d.min((a + t * v).length_squared());
    }
    if n >= 3 && (lo > 0. || hi < 0.) {
        0.
    } else {
        d.sqrt()
    }
}

// Cross section in (distance into aperture, depth along the back vector).
// Chart zero runs along the entire visible face so it can also serve as a
// new surface boundary. The end caps are independent UV charts.
fn sweep(
    path: &[Station],
    axis: Vec3,
    profile: &[Vec2],
    outside: usize,
    liner: bool,
    reverse: bool,
) -> Result<Mesh> {
    let n = profile.len();
    require(
        path.len() <= 1_500_000 / n,
        "return_edge exceeds geometry budget",
    )?;
    let mut m = Mesh {
        open_perimeter: true,
        ..Default::default()
    };
    let mut lengths = vec![0.];
    for pair in profile[..outside].windows(2) {
        lengths.push(lengths.last().unwrap() + pair[0].distance(pair[1]));
    }
    let full = lengths[outside - 1];
    let last = path.len() - 1;
    for (i, s) in path.iter().enumerate() {
        for (j, p) in profile.iter().enumerate() {
            let pos = if !liner && j == n - 1 {
                s.rear
            } else {
                s.origin + s.across * p.x + axis * p.y
            };
            if i > 0 {
                let d = s.origin - path[i - 1].origin;
                let chord = d - d.dot(axis) * axis;
                if (pos - m.points[(i - 1) * n + j]).dot(chord) <= 0. {
                    return Err(format!(
                        "E200 return_edge folds near station {i}. Reduce radius or clearance or smooth the boundary"
                    ));
                }
            }
            m.points.push(pos);
        }
        m.perimeter
            .push((m.points[i * n], if liner { s.across } else { -axis }));
        if i == last {
            break;
        }
        for j in 0..n {
            let k = (j + 1) % n;
            let ids = [i * n + j, i * n + k, (i + 1) * n + k, (i + 1) * n + j];
            let (chart, a, b) = if j + 1 < outside {
                (0, lengths[j] / full, lengths[j + 1] / full)
            } else if liner && j >= outside && k > 0 {
                (2, lengths[n - j - 1] / full, lengths[n - k - 1] / full)
            } else {
                (
                    if j == outside - 1 {
                        1
                    } else if k == 0 {
                        3
                    } else {
                        2
                    },
                    0.,
                    1.,
                )
            };
            let uv = [
                Vec2::new(s.u, a),
                Vec2::new(s.u, b),
                Vec2::new(path[i + 1].u, b),
                Vec2::new(path[i + 1].u, a),
            ];
            for t in [[0, 1, 2], [0, 2, 3]] {
                face(&mut m, t.map(|k| ids[k]), t.map(|k| uv[k]), chart, reverse);
            }
        }
    }
    let lo = profile.iter().copied().reduce(Vec2::min).unwrap();
    let size = profile.iter().copied().reduce(Vec2::max).unwrap() - lo;
    for i in [0, last] {
        let mut cap = |tri: [usize; 3]| {
            face(
                &mut m,
                tri.map(|k| i * n + k),
                tri.map(|k| (profile[k] - lo) / size),
                if i == 0 { 4 } else { 5 },
                reverse ^ (i == 0),
            );
        };
        if liner {
            for j in 0..outside - 1 {
                cap([j, j + 1, n - j - 2]);
                cap([j, n - j - 2, n - j - 1]);
            }
        } else {
            for j in 0..n - 2 {
                cap([n - 1, j, j + 1]);
            }
        }
    }
    Ok(m)
}
