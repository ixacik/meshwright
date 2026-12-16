//! A circular roundover cut into the incoming skin. The original boundary
//! is the virtual corner. Work in a different section plane at each station.
use super::{Grid, Track, fraction};
use crate::{Result, geometry::require};
use glam::{DVec3, Vec2, Vec3};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Roll {
    edge: String,
    toward: Vec3,
    radius: Track,
}

impl Roll {
    pub(super) fn detail(&self) -> Result<(usize, f32)> {
        let (axis, _) = super::turn::side(&self.edge)?;
        require(
            self.toward.is_finite()
                && self.toward != Vec3::ZERO
                && self.radius.valid(|r| r > 0. && r.is_finite()),
            "roll_edge needs nonzero toward and a positive radius or 2..128 positive radius keys",
        )?;
        let r = match &self.radius {
            Track::Constant(v) => *v,
            Track::Keys(values) => values.iter().copied().fold(f32::INFINITY, f32::min),
        };
        Ok((axis, r))
    }
    pub(super) fn info(&self, q: Vec2) -> Value {
        let Ok((axis, _)) = super::turn::side(&self.edge) else {
            return Value::Null;
        };
        let station = q[1 - axis].clamp(0., 1.);
        json!({"kind":"roll_edge","edge":self.edge,"toward":self.toward,"station":station,
            "radius_mm":1000.*self.radius.at(station)})
    }
    pub(super) fn sculpt(&self, grid: &mut Grid, out: Vec3) -> Result<()> {
        self.detail()?;
        let (axis, high) = super::turn::side(&self.edge)?;
        let dims = [grid[0].len() - 1, grid.len() - 1];
        let (n, m) = (dims[axis], dims[1 - axis]);
        let dir = self.toward.as_dvec3().normalize();
        let mut edited = grid.clone();
        let index = |k: usize, i: usize| {
            let x = if high { n - i } else { i };
            if axis == 0 { [x, k] } else { [k, x] }
        };
        let mut reach = 0;
        for k in 0..=m {
            let at = |i| {
                let [x, y] = index(k, i);
                grid[y][x].as_dvec3()
            };
            let station = fraction(k, m);
            let error = |reason: &str| {
                format!(
                    "E200 roll_edge '{}' at station {station:.5}: {reason}",
                    self.edge
                )
            };
            let radius = self.radius.at(station) as f64;
            let corner = at(0);
            // Along a straight rail the tangency lies R*tan(theta/2)
            // away from the corner. For an incoming polyline solve that
            // equation against the incoming chord by bracketed bisection.
            let residual = |d: DVec3| {
                let t = d.normalize_or_zero();
                let angle = t.cross(dir).length().atan2(t.dot(dir));
                d.length() - radius * (0.5 * angle).tan()
            };
            let last = (1..=n)
                .find(|&i| residual(corner - at(i)) >= 0.)
                .ok_or_else(|| {
                    error("radius exceeds available return. Decrease radius or turn angle")
                })?;
            let a = corner - at(last - 1);
            let b = corner - at(last);
            let (mut lo, mut hi) = (0., 1.);
            for _ in 0..32 {
                let mid = 0.5 * (lo + hi);
                if residual(a.lerp(b, mid)) < 0. {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            let d = a.lerp(b, hi);
            let incoming = d.normalize_or_zero();
            let angle = incoming.cross(dir).length().atan2(incoming.dot(dir));
            if !(1e-4..std::f64::consts::PI - 1e-4).contains(&angle) {
                return Err(error(
                    "toward is parallel to the entering section. Change the tangent",
                ));
            }
            let delta = d.length();
            let start = corner - d;
            let normal = dir.reject_from_normalized(incoming).normalize();
            let mut previous = 0.;
            for i in 0..last {
                let distance = (corner - at(i)).length();
                if (i > 0 && distance <= previous) || distance >= delta {
                    return Err(error(
                        "section doubles back. Shorten the radius or fair the input cage",
                    ));
                }
                previous = distance;
                let theta = angle * (1. - distance / delta);
                let p = start + radius * (incoming * theta.sin() + normal * (1. - theta.cos()));
                let [x, y] = index(k, i);
                edited[y][x] = p.as_vec3();
            }
            reach = reach.max(last);
        }
        let low = if high { n - reach } else { 0 };
        for k in 0..m {
            for i in low..low + reach {
                let (x, y) = if axis == 0 { (i, k) } else { (k, i) };
                let cells = |g: &Grid| [g[y][x], g[y][x + 1], g[y + 1][x + 1], g[y + 1][x]];
                let [p, q, _, s] = cells(grid);
                let sign = (q - p).cross(s - p).dot(out).signum();
                let [p, q, r, s] = cells(&edited);
                if [(q - p).cross(r - p), (r - p).cross(s - p)]
                    .iter()
                    .any(|v| !v.is_finite() || v.dot(out) * sign <= 0.)
                {
                    return Err(crate::diagnostics::grid_error(
                        &format!("roll_edge '{}' folds the projected skin", self.edge),
                        Vec2::new(fraction(x, dims[0]), fraction(y, dims[1])),
                        [dims[0] + 1, dims[1] + 1],
                        p,
                        "Aim farther outward or smooth the radius keys",
                    ));
                }
            }
        }
        *grid = edited;
        Ok(())
    }
}
