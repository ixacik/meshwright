//! Transverse sections anchored by an editable guide in design UV. Distance
//! is accumulated across the projected row, independent of elevation edits.
use super::{Grid, Track, fraction, inside};
use crate::{Result, geometry::require};
use glam::{Vec2, Vec3};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Clone, Copy, PartialEq, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
enum Axis {
    U,
    #[default]
    V,
}

#[derive(Clone, Copy, PartialEq, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
enum Side {
    Left,
    #[default]
    Right,
}

#[derive(Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Shoulder {
    path: Vec<Vec2>,
    height: Track,
    width: Track,
    #[serde(default)]
    side: Side,
    #[serde(default)]
    axis: Axis,
    #[serde(default = "rounding")]
    round: f32,
    inner_slope: Option<Track>,
    outer_slope: Option<Track>,
}

fn rounding() -> f32 {
    0.25
}

#[derive(Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Profile {
    path: Vec<Vec2>,
    profile: Vec<Vec2>,
    scale: Option<Track>,
    #[serde(default)]
    side: Side,
    #[serde(default)]
    axis: Axis,
}

// Shape-preserving Hermite interpolation for nonuniform stations. Harmonic
// interior slopes vanish at turning points. Constant profile extensions
// require flat end slopes, while the path may enter at an angle.
struct Curve {
    points: Vec<Vec2>,
    slopes: Vec<f32>,
}

impl Curve {
    fn new(points: Vec<Vec2>, flat_ends: bool) -> Self {
        let n = points.len();
        let secant = |i: usize| {
            let d = points[i + 1] - points[i];
            (d.x, d.y / d.x)
        };
        let mut slopes = vec![0.; n];
        if !flat_ends {
            slopes[0] = secant(0).1;
            slopes[n - 1] = secant(n - 2).1;
        }
        for (i, slope) in slopes.iter_mut().enumerate().take(n - 1).skip(1) {
            let (h0, a) = secant(i - 1);
            let (h1, b) = secant(i);
            if a * b > 0. {
                let w0 = 2. * h1 + h0;
                let w1 = 2. * h0 + h1;
                *slope = (w0 + w1) / (w0 / a + w1 / b);
            }
        }
        Self { points, slopes }
    }

    fn at(&self, x: f32) -> f32 {
        let hi = self.points.partition_point(|p| p.x < x);
        if hi == 0 {
            return self.points[0].y;
        }
        let lo = hi - 1;
        let a = self.points[lo];
        if hi == self.points.len() {
            return a.y;
        }
        let b = self.points[hi];
        let h = b.x - a.x;
        let t = (x - a.x) / h;
        let s = 1. - t;
        let y = a.y
            + (b.y - a.y) * t * t * (3. - 2. * t)
            + h * s * t * (s * self.slopes[lo] - t * self.slopes[hi]);
        y.clamp(a.y.min(b.y), a.y.max(b.y))
    }
}

impl Axis {
    fn cross(self) -> usize {
        usize::from(self == Self::U)
    }

    fn validate(self, path: &[Vec2]) -> Result<()> {
        let station = 1 - self.cross();
        require(
            (2..=128).contains(&path.len())
                && path.iter().copied().all(inside)
                && path[0][station] == 0.
                && path[path.len() - 1][station] == 1.
                && path.windows(2).all(|p| p[0][station] < p[1][station]),
            "section path needs 2..128 UV points in [0,1] with strictly increasing stations from 0 to 1 along its axis",
        )
    }

    fn guide(self, path: &[Vec2]) -> Curve {
        let c = self.cross();
        Curve::new(
            path.iter().map(|p| Vec2::new(p[1 - c], p[c])).collect(),
            false,
        )
    }

    fn info(self, path: &[Vec2], side: Side, q: Vec2) -> Value {
        let c = self.cross();
        let station = q[1 - c].clamp(0., 1.);
        let mut guide = q;
        guide[c] = self.guide(path).at(station);
        let segment = path
            .partition_point(|p| p[1 - c] < station)
            .saturating_sub(1);
        json!({"station":station,"guide_uv":guide,"path_segment":segment,
               "axis":if self==Self::V {"v"} else {"u"},
               "side":if side==Side::Right {"right"} else {"left"},
               "signed_uv":(q[c]-guide[c])*side.sign()})
    }
}

impl Side {
    fn sign(self) -> f32 {
        if self == Self::Right { 1. } else { -1. }
    }
}

fn sections(
    grid: &mut Grid,
    out: Vec3,
    axis: Axis,
    side: Side,
    path: &[Vec2],
    offset: impl Fn(f32, f32, f32) -> f32,
) -> Result<()> {
    let guide = axis.guide(path);
    let spans = [grid[0].len() - 1, grid.len() - 1];
    let cross = spans[axis.cross()];
    let stations = spans[1 - axis.cross()];
    let mut distance = vec![0f64; cross + 1];
    for j in 0..=stations {
        let station = fraction(j, stations);
        let xy = |i| if axis == Axis::V { [i, j] } else { [j, i] };
        let point = |i| {
            let [x, y] = xy(i);
            grid[y][x]
        };
        for i in 1..=cross {
            let chord = point(i) - point(i - 1);
            let step = (chord - out * chord.dot(out)).length();
            require(
                step.is_finite() && step > 0.,
                "section found a collapsed projected chord. Check the patch and back direction",
            )?;
            distance[i] = distance[i - 1] + f64::from(step);
        }
        let k = guide.at(station) * cross as f32;
        let i = (k as usize).min(cross - 1);
        let t = k - i as f32;
        let center = point(i).lerp(point(i + 1), t);
        let origin = distance[i] + f64::from(t) * (distance[i + 1] - distance[i]);
        for (i, &s) in distance.iter().enumerate() {
            let [x, y] = xy(i);
            let p = &mut grid[y][x];
            let d = side.sign() * (s - origin) as f32;
            *p += out * offset(station, d, (*p - center).dot(out));
            require(
                p.is_finite(),
                "section produced a non-finite point. Reduce height or slope",
            )?;
        }
    }
    Ok(())
}

// The derivative of the ramp eases from zero to a constant slope using
// cubic smoothstep. Integrating gives C2 joins and an exactly linear core.
fn ramp(x: f32, round: f32) -> f32 {
    if x <= 0. {
        return 0.;
    }
    if x >= 1. {
        return 1.;
    }
    let u = x.min(1. - x);
    let rise = if u < round {
        let t = u / round;
        round * t * t * t * (1. - 0.5 * t)
    } else {
        u - 0.5 * round
    } / (1. - round);
    if x > 0.5 { 1. - rise } else { rise }
}

impl Shoulder {
    pub(super) fn detail(&self) -> Result<(usize, f32)> {
        self.axis.validate(&self.path)?;
        require(
            self.height.valid(f32::is_finite)
                && self.width.valid(|x| x.is_finite() && x > 0.)
                && [&self.inner_slope, &self.outer_slope]
                    .into_iter()
                    .flatten()
                    .all(|s| s.valid(f32::is_finite))
                && (0.0..=0.5).contains(&self.round),
            "shoulder needs finite height and slopes, positive width and round in 0..0.5. Tracks take a scalar or 2..128 keys",
        )?;
        let width = match &self.width {
            Track::Constant(x) => *x,
            Track::Keys(values) => values.iter().copied().fold(f32::INFINITY, f32::min),
        };
        Ok((self.axis.cross(), width))
    }

    pub(super) fn sculpt(&self, grid: &mut Grid, out: Vec3) -> Result<()> {
        self.detail()?;
        sections(
            grid,
            out,
            self.axis,
            self.side,
            &self.path,
            |station, d, base| {
                let x = d / self.width.at(station);
                let rise = self.height.at(station) * ramp(x + 0.5, self.round);
                // Leave the unprescribed half untouched. Where planes are
                // specified on both sides, use their common signed slope
                // through the guide (zero for opposing slopes). Quintic
                // easing of signed distance prevents overshoot and kinks.
                let (slope, other) = if d < 0. {
                    (&self.inner_slope, &self.outer_slope)
                } else {
                    (&self.outer_slope, &self.inner_slope)
                };
                let Some(slope) = slope else { return rise };
                let slope = slope.at(station);
                let center = other.as_ref().map_or(base, |s| {
                    let b = s.at(station);
                    if slope.signum() == b.signum() {
                        d * slope.signum() * slope.abs().min(b.abs())
                    } else {
                        0.
                    }
                });
                let t = if self.round > 0. {
                    (x.abs() / self.round).min(1.)
                } else {
                    1.
                };
                let weight = t * t * (6. - 8. * t + 3. * t * t);
                rise + (center + (slope * d - center) * weight - base)
            },
        )
    }

    pub(super) fn info(&self, q: Vec2) -> Value {
        let mut info = self.axis.info(&self.path, self.side, q);
        let t = q[1 - self.axis.cross()].clamp(0., 1.);
        info["kind"] = json!("shoulder");
        info["height_mm"] = json!(1000. * self.height.at(t));
        info["width_mm"] = json!(1000. * self.width.at(t));
        info["round"] = json!(self.round);
        info["inner_slope"] = json!(self.inner_slope.as_ref().map(|s| s.at(t)));
        info["outer_slope"] = json!(self.outer_slope.as_ref().map(|s| s.at(t)));
        info
    }
}

impl Profile {
    pub(super) fn detail(&self) -> Result<(usize, f32)> {
        self.axis.validate(&self.path)?;
        require(
            (2..=128).contains(&self.profile.len())
                && self.profile.iter().all(|p| p.is_finite())
                && self.profile.windows(2).all(|p| p[0].x < p[1].x)
                && self.scale.as_ref().is_none_or(|s| s.valid(f32::is_finite)),
            "section_profile needs 2..128 finite [distance,offset] pairs with strictly increasing distances, and finite scale (scalar or 2..128 keys)",
        )?;
        let width = self
            .profile
            .windows(2)
            .filter(|p| p[0].y != p[1].y)
            .map(|p| p[1].x - p[0].x)
            .fold(f32::INFINITY, f32::min);
        require(
            width.is_finite(),
            "section_profile needs at least one change of offset",
        )?;
        Ok((self.axis.cross(), width))
    }

    fn scale(&self, t: f32) -> f32 {
        self.scale.as_ref().map_or(1., |s| s.at(t))
    }

    pub(super) fn sculpt(&self, grid: &mut Grid, out: Vec3) -> Result<()> {
        self.detail()?;
        let curve = Curve::new(self.profile.clone(), true);
        sections(
            grid,
            out,
            self.axis,
            self.side,
            &self.path,
            |station, d, _| curve.at(d) * self.scale(station),
        )
    }

    pub(super) fn info(&self, q: Vec2) -> Value {
        let mut info = self.axis.info(&self.path, self.side, q);
        info["kind"] = json!("section_profile");
        info["scale"] = json!(self.scale(q[1 - self.axis.cross()].clamp(0., 1.)));
        info["profile_mm"] = json!(self.profile.iter().map(|p| *p * 1000.).collect::<Vec<_>>());
        info
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::from_value;

    #[test]
    fn rounded_ramp_has_linear_core_and_no_overshoot() {
        for round in [0., 0.125, 0.25, 0.5] {
            assert_eq!(ramp(-0.2, round), 0.);
            assert_eq!(ramp(0.5, round), 0.5);
            assert_eq!(ramp(1.2, round), 1.);
            let mut last = 0.;
            for i in 0..=1024 {
                let x = fraction(i, 1024);
                let y = ramp(x, round);
                assert!(last <= y && y <= 1.);
                assert!((y + ramp(1. - x, round) - 1.).abs() < 1e-6);
                if x >= round && x <= 1. - round {
                    assert!((y - (x - 0.5 * round) / (1. - round)).abs() < 1e-6);
                }
                last = y;
            }
        }
        // Both first and second derivatives vanish at the rounded edge.
        assert!(ramp(0.001, 0.25) < 3e-8);
    }

    #[test]
    fn signed_offsets_use_projected_chords_and_interpolate_the_guide() {
        let s: Shoulder = from_value(json!({
            "path":[[0.375,0],[0.375,1]],"height":[0.05,0.1],"width":0.4,"side":"left","round":0.
        }))
        .unwrap();
        let mut rows = vec![
            vec![
                Vec3::new(0., 2., 0.),
                Vec3::new(0.1, 3., 0.),
                Vec3::new(0.1, -1., 0.2),
                Vec3::new(0.3, 1., 0.2),
                Vec3::new(0.8, 4., 0.2)
            ];
            2
        ];
        s.sculpt(&mut rows, Vec3::Y).unwrap();
        // Path sits half-way between samples 1 and 2. A tall surface undulation
        // does not change the usable cross-sectional width.
        for (i, y) in [2.1, 3.075, -0.975, 1., 4.].into_iter().enumerate() {
            assert!((rows[1][i].y - y).abs() < 1e-6);
        }
        assert!((rows[0][0].y - 2.05).abs() < 1e-6);
        assert_eq!(s.detail().unwrap(), (0, 0.4));
    }

    #[test]
    fn slopes_remove_crown_and_share_a_smooth_center() {
        let mut section: Shoulder = from_value(json!({
            "path":[[0.,0.5],[1.,0.5]],"height":0.1,"width":0.4,"axis":"u",
            "inner_slope":0.4,"outer_slope":0.2
        }))
        .unwrap();
        let grid: Grid = (0..=128)
            .map(|k| {
                let d = fraction(k, 128) - 0.5;
                vec![Vec3::new(2. + d * d, d, 1.); 2]
            })
            .collect();
        let mut sampled = grid.clone();
        section.sculpt(&mut sampled, Vec3::X).unwrap();
        for (i, height) in [(0, 1.8), (32, 1.9), (64, 2.05), (96, 2.15), (128, 2.2)] {
            assert!((sampled[i][0].x - height).abs() < 1e-6);
        }
        assert!(sampled.windows(2).all(|pair| pair[0][0].x <= pair[1][0].x));
        section.inner_slope = None;
        section.height = Track::Constant(0.);
        sampled.clone_from(&grid);
        section.sculpt(&mut sampled, Vec3::X).unwrap();
        assert_eq!(sampled[..65], grid[..65]);
    }

    #[test]
    fn asymmetric_profile_preserves_extrema_and_holds_beyond_the_ends() {
        let profile: Profile = from_value(json!({
            "path":[[0.9,0.],[0.32,0.13],[0.32,0.45],[0.78,1.]],
            "profile":[[-0.2,0.],[-0.199,0.],[-0.1,0.1],[0.,0.12],[0.125,-0.01],[0.25,-0.01]],
            "scale":[1.,0.5,0.]
        }))
        .unwrap();
        let detail = profile.detail().unwrap();
        assert!((detail.1 - 0.099).abs() < 1e-6);
        let guide = profile.axis.guide(&profile.path);
        assert!((guide.at(0.3) - 0.32).abs() < 1e-6);
        let curve = Curve::new(profile.profile, true);
        for i in 0..=2048 {
            let val = curve.at(fraction(i, 2048) - 0.5);
            assert!((-0.01..=0.12).contains(&val));
        }
        assert_eq!(curve.at(-100.), 0.);
        assert_eq!(curve.at(100.), -0.01);
        assert_eq!(curve.at(0.), 0.12);
    }

    #[test]
    fn malformed_sections_fail_before_resampling() {
        let mut s: Shoulder = from_value(json!({
            "path":[[0.5,0],[0.5,1]],"width":0.1,"height":-0.1
        }))
        .unwrap();
        assert!(s.detail().is_ok());
        s.round = 0.51;
        assert!(s.detail().is_err());
        s.round = 0.25;
        s.path.insert(1, Vec2::new(0.6, 1.));
        assert!(s.detail().is_err());
        s.path.remove(1);
        s.width = Track::Keys(vec![0.1, 0., 0.2]);
        assert!(s.detail().is_err());
    }
}
