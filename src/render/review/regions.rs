//! Local requirements independent of a global contact elsewhere on the host.
use super::{Plan, geometry::Audit, motion};
use crate::{Instance, Result, Scene};
use glam::Vec3;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Contact {
    part: String,
    host: String,
    anchor: String,
    #[serde(default)]
    radius_mm: f32,
    max_gap_mm: f32,
    max_embed_mm: f32,
    min_fraction: Option<f32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Silhouette {
    part: String,
    axis: String,
    // height in part coordinates, lower and upper signed silhouette limits
    stations_mm: Vec<[f32; 3]>,
    tolerance_mm: f32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Finish {
    part: String,
    max_ratio: f64,
    max_fraction: f64,
    max_roughness_span: Option<f64>,
    max_repeat_mm: Option<f64>,
    max_peak_slope: Option<f64>,
}

fn part<'a>(s: &'a Scene, id: &str) -> Result<&'a Instance> {
    s.parts
        .get(id)
        .ok_or_else(|| format!("unknown review part '{id}'"))
}

pub(crate) fn clearance(point: Vec3, host: &Instance) -> f32 {
    let p = host.frame.q.inverse() * (point - host.frame.p);
    let mesh = &host.mesh;
    let d = mesh
        .triangles
        .iter()
        .map(|t| crate::contact::distance2(p, t.map(|i| mesh.points[i])))
        .fold(f32::INFINITY, f32::min)
        .sqrt()
        * 1000.;
    if d > 0.00001 && motion::inside(point, host) {
        -d
    } else {
        d
    }
}

impl Contact {
    fn measure(&self, s: &Scene) -> Result<Value> {
        let host = part(s, &self.host)?;
        let focus = part(s, &self.part)?;
        let min = self.min_fraction.unwrap_or(1.);
        if self.part == self.host
            || self.radius_mm < 0.
            || self.max_gap_mm < 0.
            || self.max_embed_mm < 0.
            || !(min > 0. && min <= 1.)
        {
            return Err(
                "region contact needs two parts, nonnegative distances and 0 < min_fraction <= 1"
                    .into(),
            );
        }
        let anchor = s.anchor(&format!("{}.{}", self.part, self.anchor))?;
        let mut points = vec![anchor.p];
        if self.radius_mm > 0. {
            for (count, scale) in [(8, 0.5), (16, 1.)] {
                for i in 0..count {
                    let a = std::f32::consts::TAU * i as f32 / count as f32;
                    points.push(
                        anchor.point(
                            Vec3::new(a.cos(), 0., a.sin()) * (self.radius_mm * 0.001 * scale),
                        ),
                    );
                }
            }
        }
        let mut worst = (-f32::INFINITY, anchor.p);
        let mut gap = 0f32;
        let mut embed = 0f32;
        let mut supported = 0;
        let mut absent = 0;
        for &p in &points {
            let d = clearance(p, host);
            let miss = clearance(p, focus);
            let excess = (d - self.max_gap_mm)
                .max(-d - self.max_embed_mm)
                .max(miss - 0.01);
            if miss > 0.01 {
                absent += 1;
            }
            if excess <= 0.0001 {
                supported += 1;
            }
            if excess > worst.0 {
                worst = (excess, p);
            }
            gap = gap.max(d);
            embed = embed.max(-d);
        }
        let fraction = supported as f32 / points.len() as f32;
        Ok(
            json!({"ok":fraction>=min,"part":self.part,"host":self.host,"anchor":self.anchor,
            "position":worst.1,"gap_mm":gap,"penetration_mm":embed,"samples":points.len(),"supported":supported,
            "outside_part":absent,"fraction_supported":fraction,"min_fraction":min,"max_gap_mm":self.max_gap_mm,
            "max_embed_mm":self.max_embed_mm,"radius_mm":self.radius_mm}),
        )
    }
}

impl Silhouette {
    fn measure(&self, s: &Scene) -> Result<Value> {
        let p = part(s, &self.part)?;
        let axis = match self.axis.as_str() {
            "x" => 0,
            "z" => 2,
            _ => return Err("silhouette axis must be x or z".into()),
        };
        if self.stations_mm.is_empty() || self.stations_mm.len() > 128 || self.tolerance_mm < 0. {
            return Err("give 1..128 silhouette stations and a nonnegative tolerance".into());
        }
        let mut rows = Vec::new();
        let mut worst = (-1f32, p.frame.p);
        let mut missing = 0;
        for &[height, left, right] in &self.stations_mm {
            if left >= right {
                return Err("silhouette limits must increase".into());
            }
            let y = height * 0.001;
            let mut lo = Vec3::splat(f32::INFINITY);
            let mut hi = -lo;
            for t in &p.mesh.triangles {
                let [a, b, c] = t.map(|i| p.mesh.points[i]);
                for (u, v) in [(a, b), (b, c), (c, a)] {
                    if y < u.y.min(v.y) - 1e-7 || y > u.y.max(v.y) + 1e-7 {
                        continue;
                    }
                    let q = if u.y == v.y {
                        u
                    } else {
                        u.lerp(v, ((y - u.y) / (v.y - u.y)).clamp(0., 1.))
                    };
                    if q[axis] < lo[axis] {
                        lo = q;
                    }
                    if q[axis] > hi[axis] {
                        hi = q;
                    }
                }
            }
            if !lo.is_finite() {
                rows.push(json!({"height_mm":height,"missing":true}));
                missing += 1;
                continue;
            }
            let a = lo[axis] * 1000.;
            let b = hi[axis] * 1000.;
            let errors = [a - left, b - right];
            for (e, v) in errors.into_iter().zip([lo, hi]) {
                if e.abs() > worst.0 {
                    worst = (e.abs(), p.frame.point(v));
                }
            }
            rows.push(json!({"height_mm":height,"expected_mm":[left,right],"actual_mm":[a,b],
                "error_mm":errors,"center_correction_mm":-(errors[0]+errors[1])*0.5,"width_correction_mm":errors[0]-errors[1]}));
        }
        Ok(
            json!({"ok":missing==0 && worst.0<=self.tolerance_mm+0.0001,"part":self.part,"axis":self.axis,
            "position":worst.1,"missing":missing,"error_mm":(worst.0>=0.).then_some(worst.0),
            "tolerance_mm":self.tolerance_mm,"stations":rows}),
        )
    }
}

// Singular values of the UV-to-local-space Jacobian, weighted by real area.
pub(crate) fn stretch(asset: &crate::spec::Asset, s: &Scene, id: &str, limit: f64) -> Value {
    let p = &s.parts[id];
    let tile = asset
        .parts
        .iter()
        .find(|q| q.id == id.split('[').next().unwrap())
        .filter(|q| {
            matches!(
                q.uv.mapping,
                crate::spec::Mapping::Box | crate::spec::Mapping::Surface
            )
        })
        .and_then(|_| s.textures[&p.material].tile);
    let scale = tile.unwrap_or(glam::Vec2::ONE).as_dvec2();
    let (mut measured, mut over, mut missing) = (0., 0., 0.);
    let mut peak = 0f64;
    let mut worst = p.frame.p;
    let mut smallest = f64::INFINITY;
    let mut repeat_mm = 0f64;
    let mut repeat_position = None;
    let mut largest = 0f64;
    for (i, t) in p.mesh.triangles.iter().enumerate() {
        let [a, b, c] = t.map(|i| p.mesh.points[i].as_dvec3());
        let (e, f) = (b - a, c - a);
        let area = e.cross(f).length() * 0.5;
        if area <= 0. {
            continue;
        }
        let Some(uv) = p.mesh.uv.get(i) else {
            missing += area;
            continue;
        };
        let [u, v, w] = uv.map(|x| x.as_dvec2() * scale);
        let (r, s) = (v - u, w - u);
        let det = r.perp_dot(s);
        if det.abs() < 1e-18 {
            missing += area;
            continue;
        }
        let x = (e * s.y - f * r.y) / det;
        let y = (f * r.x - e * s.x) / det;
        let aa = x.length_squared();
        let bb = y.length_squared();
        let hi = ((aa + bb + (aa - bb).hypot(2. * x.dot(y))) * 0.5).sqrt();
        let lo = x.cross(y).length() / hi;
        if lo <= 0. || !lo.is_finite() {
            missing += area;
            continue;
        }
        let ratio = hi / lo;
        if ratio > peak {
            peak = ratio;
            worst = p.frame.point(((a + b + c) / 3.).as_vec3());
        }
        // Recover the length of one complete UV repeat on this triangle.
        // Uniformly scaled UVs can pass the anisotropy test at any scale.
        let repeat = 1000. * (x.length() * scale.x).max(y.length() * scale.y);
        if repeat > repeat_mm {
            repeat_mm = repeat;
            repeat_position = Some(p.frame.point(((a + b + c) / 3.).as_vec3()));
        }
        measured += area;
        if ratio > limit {
            over += area;
        }
        largest = largest.max(hi);
        smallest = smallest.min(lo);
    }
    json!({"position":worst,"measured_m2":measured,"missing_m2":missing,"max_ratio":limit,
        "fraction_over":(measured>0.).then(||over/measured),"peak_ratio":peak,
        "peak_repeat_mm":repeat_position.map(|_| repeat_mm),"repeat_position":repeat_position,
        "metric_tile_m":tile,"world_per_mapping_unit_range":(measured>0.).then_some([smallest,largest])})
}

pub(super) fn evaluate(
    asset: &crate::spec::Asset,
    s: &Scene,
    plan: &Plan,
    out: &mut Audit,
) -> Result<()> {
    let mut add = |kind: &str, id: &str, other: Option<&str>, row: Value, hint: &str| {
        if row["ok"] == false {
            out.push((s, plan), kind, id, other, row.clone(), hint);
        }
        out.check(kind, row);
    };
    for c in &plan.region_contacts {
        add(
            "region_contact",
            &c.part,
            Some(&c.host),
            c.measure(s)?,
            "Inspect this specific attachment. Adjust its local path, footprint or embed depth.",
        );
    }
    for c in &plan.silhouettes {
        add(
            "silhouette",
            &c.part,
            None,
            c.measure(s)?,
            "Inspect the two section limits at each height. Match the reference in both axes.",
        );
    }
    for c in &plan.finish_limits {
        if c.max_ratio < 1.
            || !(0. ..=1.).contains(&c.max_fraction)
            || c.max_roughness_span
                .is_some_and(|x| !(0. ..=1.).contains(&x))
        {
            return Err("finish limits need ratio >= 1 and fractions in [0,1]".into());
        }
        if c.max_repeat_mm.is_some_and(|x| x <= 0.) || c.max_peak_slope.is_some_and(|x| x < 0.) {
            return Err(
                "finish limits need a positive repeat length and a nonnegative peak slope".into(),
            );
        }
        let p = part(s, &c.part)?;
        let mut row = stretch(asset, s, &c.part, c.max_ratio);
        let finish = crate::export::inspect_finish(asset, s, &p.material)?;
        row["part"] = json!(c.part);
        row["material"] = json!(p.material);
        row["max_fraction"] = json!(c.max_fraction);
        row["max_roughness_span"] = json!(c.max_roughness_span);
        row["roughness_span"] = finish["roughness_span"].clone();
        row["max_repeat_mm"] = json!(c.max_repeat_mm);
        row["max_peak_slope"] = json!(c.max_peak_slope);
        row["peak_slope"] = finish["peak_slope"].clone();
        let repeat_ok = c.max_repeat_mm.is_none_or(|limit| {
            row["peak_repeat_mm"]
                .as_f64()
                .is_some_and(|v| v <= limit * (1. + 1e-6))
        });
        if !repeat_ok {
            row["position"] = row["repeat_position"].clone();
        }
        row["ok"] = json!(
            repeat_ok
                && c.max_peak_slope
                    .is_none_or(|limit| row["peak_slope"].as_f64().is_some_and(|v| v <= limit))
                && row["fraction_over"]
                    .as_f64()
                    .is_some_and(|x| x <= c.max_fraction)
                && c.max_roughness_span
                    .is_none_or(|limit| row["roughness_span"].as_f64().is_some_and(|v| v <= limit))
        );
        add(
            "finish_limit",
            &c.part,
            None,
            row,
            "Compare UV stretching, physical repeats, roughness variation and normal relief. Inspect the material passes.",
        );
    }
    Ok(())
}
