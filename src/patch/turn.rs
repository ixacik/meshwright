//! Roll a boundary into the requested outgoing tangent. All distances are
//! measured on the projected cross-section *before* this edit.
use super::{Grid, Track, fraction};
use crate::{Result, geometry::require};
use glam::{DVec3, Vec2, Vec3};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Turn {
    edge: String,
    toward: Vec3,
    width: Track,
    setback: Option<Track>,
}

pub(super) fn side(edge: &str) -> Result<(usize, bool)> {
    match edge {
        "left" => Ok((0, false)),
        "right" => Ok((0, true)),
        "front" => Ok((1, false)),
        "rear" => Ok((1, true)),
        _ => Err("E200 turn_edge or roll_edge requires left, right, front or rear".into()),
    }
}

impl Turn {
    pub(super) fn detail(&self) -> Result<(usize, f32)> {
        let (axis, _) = side(&self.edge)?;
        require(
            self.toward.is_finite() && self.toward != Vec3::ZERO,
            "turn_edge needs a finite nonzero toward vector pointing out of the selected edge",
        )?;
        require(
            self.width.valid(|x| x.is_finite() && x > 0.)
                && self
                    .setback
                    .as_ref()
                    .is_none_or(|s| s.valid(|x| x.is_finite() && x >= 0.)),
            "turn_edge needs positive width and nonnegative setback in metres. Use a scalar or 2..128 keys",
        )?;
        Ok((
            axis,
            match &self.width {
                Track::Constant(v) => *v,
                Track::Keys(values) => values.iter().copied().fold(f32::INFINITY, f32::min),
            },
        ))
    }

    pub(super) fn info(&self, q: Vec2) -> Value {
        let Ok((axis, high)) = side(&self.edge) else {
            return Value::Null;
        };
        let t = q[1 - axis].clamp(0., 1.);
        json!({"kind":"turn_edge","edge":self.edge,"toward":self.toward,"station":t,
            "width_mm":self.width.at(t)*1000.,"setback_mm":self.setback.as_ref().map_or(0.,|s|s.at(t)*1000.),
            "uv_distance":if high {1.-q[axis]} else {q[axis]}})
    }

    pub(super) fn sculpt(&self, grid: &mut Grid, out: Vec3) -> Result<()> {
        self.detail()?;
        let (axis, high) = side(&self.edge)?;
        let dims = [grid[0].len() - 1, grid.len() - 1];
        let (n, m) = (dims[axis], dims[1 - axis]);
        require(
            n >= 2 && m >= 1,
            "turn_edge needs at least two spans across the roll",
        )?;
        let index = |k: usize, i: usize| {
            let x = if high { n - i } else { i };
            if axis == 0 { [x, k] } else { [k, x] }
        };
        let dir = self.toward.as_dvec3().normalize();
        let normal = out.as_dvec3().normalize();
        let mut section = vec![DVec3::ZERO; n + 1];
        let mut distances = vec![0.; n + 1];
        let mut edited = grid.clone();
        let mut reach = 0;
        for k in 0..=m {
            let at = |k, i| {
                let [x, y] = index(k, i);
                grid[y][x].as_dvec3()
            };
            let t = fraction(k, m);
            let error = |reason: &str| {
                format!("E200 turn_edge '{}' at station {t:.5}: {reason}", self.edge)
            };
            let width = f64::from(self.width.at(t));
            let setback = f64::from(self.setback.as_ref().map_or(0., |s| s.at(t)));
            section[0] = at(k, 0);
            let mut last = 0;
            for i in 1..=n {
                section[i] = at(k, i);
                let d = (section[i] - section[i - 1])
                    .reject_from_normalized(normal)
                    .length();
                if !d.is_finite() || d <= 0. {
                    return Err(error(
                        "collapsed cross-section. Check the grid and back direction",
                    ));
                }
                distances[i] = distances[i - 1] + d;
                last = i;
                if i >= 2 && distances[i] >= width {
                    break;
                }
            }
            if width > distances[last] * (1. + 1e-6) {
                return Err(error(
                    "width exceeds the projected cross-section. Shorten the turn",
                ));
            }
            let edge = (at((k + 1).min(m), 0) - at(k.saturating_sub(1), 0)).normalize_or_zero();
            let transverse = edge.cross(normal).normalize_or_zero();
            let sign = (section[0] - section[1]).dot(transverse).signum();
            if dir.dot(transverse) * sign < -1e-7 || edge.cross(dir).length_squared() < 1e-12 {
                return Err(error(
                    "toward points inward or along the boundary. Aim across the edge or along the back vector",
                ));
            }
            // Even a very coarse grid must retain a second chord. Its
            // endpoint stays fixed whenever the requested reach is shorter.
            let width = width.max(distances[2]);
            let (a, b) = (distances[1], distances[2] - distances[1]);
            let first = (section[0] - section[1]) / a;
            let second = (section[1] - section[2]) / b;
            let original = first + (first - second) * (a / (a + b));
            let speed = original.length().hypot(setback / width);
            let change = original - dir * speed;
            for i in 0..last {
                let u = distances[i] / width;
                let v = 1. - u;
                // Position and tangent basis functions. Both have a triple
                // zero at u=1, preserving the underlying slope and curvature.
                // The quadratic term at u=0 gives a vertical turn a finite
                // projected last chord without tilting the endpoint tangent.
                let shift = v * v * v * (1. + 3. * u + 6. * u * u);
                let tangent = u * v * v * v * (1. + 2. * u);
                section[i] += dir * setback * shift + change * (width * tangent);
            }
            section[1] = fit_chord(section[0], section[1], section[2], dir);
            for (i, p) in section[..last].iter().enumerate() {
                let [x, y] = index(k, i);
                edited[y][x] = p.as_vec3();
            }
            reach = reach.max(last);
        }
        // Check both triangles of each affected cell, including skewed
        // guides and changing setbacks. Preserve the input on failure.
        for k in 0..m {
            for i in 0..reach {
                let [x0, y0] = index(k, i);
                let [x1, y1] = index(k + 1, i + 1);
                let (x, y) = (x0.min(x1), y0.min(y1));
                let corners = |g: &Grid| [g[y][x], g[y][x + 1], g[y + 1][x + 1], g[y + 1][x]];
                let [a, b, _, d] = corners(grid);
                let sign = (b - a).cross(d - a).dot(out).signum();
                let [p, q, r, s] = corners(&edited);
                if [(q - p).cross(r - p), (r - p).cross(s - p)]
                    .iter()
                    .any(|v| !v.is_finite() || v.dot(out) * sign <= 0.)
                {
                    return Err(crate::diagnostics::grid_error(
                        &format!("turn_edge '{}' folds the projected skin", self.edge),
                        Vec2::new(fraction(x, dims[0]), fraction(y, dims[1])),
                        [dims[0] + 1, dims[1] + 1],
                        p,
                        "Aim farther outward, increase the width or smooth the setback keys",
                    ));
                }
            }
        }
        *grid = edited;
        Ok(())
    }
}

// Solve the same one-sided derivative used by bridge::derivatives. Keep
// both endpoints and the first chord length a. If x is the transverse
// component of the first unit chord and b the new second chord length,
// derivative alignment implies x*(a+b)^2 = a*transverse_distance.
// Bisection avoids unstable angle inversions at exactly vertical edges.
fn fit_chord(end: DVec3, near: DVec3, far: DVec3, dir: DVec3) -> DVec3 {
    let v = end - far;
    let perp = v.reject_from_normalized(dir);
    let distance = perp.length();
    let across = perp.normalize_or_zero();
    let a = end.distance(near).min(v.length() * 0.9);
    let point = |x: f64| end - a * (dir * (1. - x * x).sqrt() + across * x);
    let (mut lo, mut hi) = (0., 0.5);
    for _ in 0..32 {
        let x = (lo + hi) * 0.5;
        let b = point(x).distance(far);
        if x * (a + b).powi(2) < a * distance {
            lo = x;
        } else {
            hi = x;
        }
    }
    point(lo)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::derivatives;

    fn sheet(n: usize) -> Grid {
        (0..=n)
            .map(|j| {
                (0..=n)
                    .map(|i| Vec3::new(fraction(i, n), 0., -fraction(j, n)))
                    .collect()
            })
            .collect()
    }

    #[test]
    fn exact_vertical_exit_on_all_four_sides_including_coarse_endpoints() {
        for edge in ["left", "right", "front", "rear"] {
            let turn: Turn = serde_json::from_value(
                json!({"edge":edge,"toward":[0,-4,0],"width":0.25,"setback":0.25}),
            )
            .unwrap();
            for n in [8, 12, 32, 96] {
                let mut grid = sheet(n);
                let before = grid.clone();
                turn.sculpt(&mut grid, Vec3::Y).unwrap();
                for k in 0..=n {
                    let ix = |i: usize| match edge {
                        "left" => [k, i],
                        "right" => [k, n - i],
                        "front" => [i, k],
                        _ => [n - i, k],
                    };
                    let at = |g: &Grid, i| {
                        let [y, x] = ix(i);
                        g[y][x]
                    };
                    assert_eq!(at(&grid, 0), at(&before, 0) - Vec3::Y * 0.25);
                    let [a, b, c] = [0, 1, 2].map(|i| at(&grid, i));
                    let (t, _) = derivatives(a - b, b - c);
                    assert!(t.distance(-Vec3::Y) < 1e-5, "{edge} {n} {k} {t:?}");
                    for i in 1..=n {
                        assert!(at(&grid, i).y >= at(&grid, i - 1).y);
                        if i >= n / 4 {
                            assert_eq!(at(&grid, i), at(&before, i));
                        }
                    }
                }
                let mut mesh = crate::panel::build_openings(&grid, -Vec3::Y * 0.003, &[]).unwrap();
                mesh.finish(55.).unwrap();
            }
        }
    }

    #[test]
    fn skewed_curved_grid_with_variable_width_preserves_unedited_stations() {
        let turn: Turn = serde_json::from_value(json!({"edge":"right","toward":[0.35,-1,0],
            "width":[0.09,0.12,0.075],"setback":[0.,0.035,0.]}))
        .unwrap();
        assert_eq!(turn.detail().unwrap(), (0, 0.075));
        assert_eq!(turn.info(Vec2::new(1., 0.5))["setback_mm"], 35.);
        let dir = Vec3::new(0.35, -1., 0.).normalize();
        for n in [32, 64, 128] {
            let mut rows: Grid = (0..=8)
                .map(|j| {
                    (0..=n)
                        .map(|i| {
                            let u = fraction(i, n);
                            let v = fraction(j, 8);
                            Vec3::new(
                                u + 0.025 * v,
                                0.5 + 0.1 * v - 0.09 * u * u,
                                2. - v - 0.35 * u,
                            )
                        })
                        .collect()
                })
                .collect();
            let original = rows.clone();
            turn.sculpt(&mut rows, Vec3::Y).unwrap();
            for (j, row) in rows.iter().enumerate() {
                let (t, _) = derivatives(row[n] - row[n - 1], row[n - 1] - row[n - 2]);
                assert!(t.distance(dir) < 3e-5, "{t:?}");
                assert_eq!(&row[..n * 3 / 4], &original[j][..n * 3 / 4]);
            }
            assert_eq!(rows[0][n], original[0][n]);
            assert_eq!(rows[8][n], original[8][n]);
            assert!(rows[4][n].distance(original[4][n] + dir * 0.035) < 2e-7);
        }
    }

    #[test]
    fn failures_are_local_and_do_not_commit_partial_sections() {
        for (dir, width, setback) in [
            (Vec3::ZERO, 0.1, 0.),
            (-Vec3::X, 0.2, 0.),
            (Vec3::Z, 0.2, 0.),
            (-Vec3::Y, 1.1, 0.),
            (-Vec3::Y, 0., 0.),
            (-Vec3::Y, 0.1, -0.01),
        ] {
            let turn = Turn {
                edge: "right".into(),
                toward: dir,
                width: Track::Keys(vec![0.1, width]),
                setback: Some(Track::Constant(setback)),
            };
            let mut original = sheet(32);
            assert!(
                turn.sculpt(&mut original, Vec3::Y)
                    .unwrap_err()
                    .contains("turn_edge")
            );
            assert_eq!(original, sheet(32));
        }
    }
}
