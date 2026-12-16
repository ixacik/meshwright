//! A sampled helix about the transported spline used by profile_sweep.
//! Keep the result as ordinary XYZ waypoints so JSON needs no new form.
use super::{Args, LIMIT, Result, Value, scalar};
use crate::profiles::Route;
use glam::{DVec3, Vec3};
use std::f64::consts::{FRAC_PI_4, TAU};

const TOO_DENSE: &str =
    "coil exceeds 4096 points. Increase tolerance or pitch, or shorten the guide";

pub(super) fn build(args: &Args) -> Result<Value> {
    let arg = |key| args.get(key).ok_or_else(|| format!("missing '{key}'"));
    let path: Vec<Vec3> = serde_json::from_value(arg("path")?.clone())
        .map_err(|_| "path needs an array of XYZ points")?;
    let up: Option<Vec3> = args
        .get("up")
        .map(|v| serde_json::from_value(v.clone()))
        .transpose()
        .map_err(|_| "up needs an XYZ vector")?;
    let leads: [f64; 2] = args
        .get("leads")
        .map(|v| serde_json::from_value(v.clone()))
        .transpose()
        .map_err(|_| "leads needs two straight lengths")?
        .unwrap_or_default();
    let radius = scalar(arg("radius")?)?;
    let pitch = scalar(arg("pitch")?)?;
    let tolerance = args
        .get("tolerance")
        .map(scalar)
        .transpose()?
        .unwrap_or(0.00005);
    let phase = args
        .get("phase")
        .map(scalar)
        .transpose()?
        .unwrap_or_default()
        .to_radians();
    if radius <= 0. || pitch == 0. || tolerance <= 0. || leads.iter().any(|&v| v < 0.) {
        return Err(
            "positive radius and tolerance, nonzero pitch and nonnegative leads required".into(),
        );
    }
    let route = Route::new(&path, up)?;
    let angle = TAU * f64::from(route.length) / pitch;
    let sample = |t: f64| -> Result<DVec3> {
        let (p, d, a) = route.sample(t as f32)?;
        let (sin, cos) = (angle * t + phase).sin_cos();
        Ok(p.as_dvec3() + radius * (cos * a.as_dvec3() + sin * d.cross(a).as_dvec3()))
    };
    // A circular chord has sag r*(1-cos(angle/2)). Also test curved
    // stretches of the guide at quarter points before accepting each chord.
    let max_angle = (2. * (1. - tolerance / radius).clamp(0., 1.).acos()).min(FRAC_PI_4);
    let steps = (angle.abs() / max_angle).ceil().max(1.);
    if steps >= LIMIT as f64 || max_angle == 0. {
        return Err(TOO_DENSE.into());
    }
    let mut t = 0.;
    let mut points = vec![sample(0.)?];
    for end in route.knots().skip(1).map(f64::from) {
        let count = ((end - t) * steps).ceil().max(1.);
        let max_step = (end - t) / count;
        let mut step = max_step;
        while t < end {
            if points.len() >= LIMIT {
                return Err(TOO_DENSE.into());
            }
            let next = if t + step * 1.000001 >= end {
                end
            } else {
                t + step
            };
            if next as f32 <= t as f32 {
                return Err("tolerance too small for this guide".into());
            }
            let a = *points.last().unwrap();
            let b = sample(next)?;
            let mut err = 0_f64;
            for k in [0.25, 0.5, 0.75] {
                err = err.max(sample(t + k * (next - t))?.distance(a.lerp(b, k)));
            }
            if err > tolerance {
                step *= 0.5;
                continue;
            }
            points.push(b);
            t = next;
            step = (step * 2.).min(max_step);
        }
    }

    // Add collinear support points at the transition to keep the cubic
    // interpolator from bowing a long straight tail into its first turn.
    for (i, len) in leads.into_iter().enumerate() {
        points.reverse();
        if len == 0. {
            continue;
        }
        let p = *points.last().unwrap();
        let delta = 0.02 / steps;
        let other = sample(if i == 0 { delta } else { 1. - delta })?;
        let dir = (p - other).try_normalize().ok_or("undefined end tangent")?;
        let span = p.distance(points[points.len() - 2]).min(len / 3.);
        points.extend([span, span * 2., len].map(|s| p + dir * s));
    }
    if points.len() > LIMIT {
        return Err(TOO_DENSE.into());
    }
    if points.iter().any(|p| !p.as_vec3().is_finite())
        || points.windows(2).any(|p| p[0].as_vec3() == p[1].as_vec3())
    {
        return Err("coil points coincide or exceed coordinate precision".into());
    }
    Ok(serde_json::json!(points))
}
