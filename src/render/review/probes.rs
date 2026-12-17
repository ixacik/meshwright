//! Measurements in part coordinates, independent of global pose and camera.
use super::{Plan, clearance::select, geometry::Audit};
use crate::{Instance, Result, Scene, modifiers::Modifier, spec::Asset};
use glam::{DVec3, Vec3};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub(super) mod access;
pub(super) use access::Access;

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Axis {
    #[default]
    X,
    Z,
}
impl Axis {
    fn index(self) -> usize {
        match self {
            Self::X => 0,
            Self::Z => 2,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::X => "x",
            Self::Z => "z",
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Profile {
    name: String,
    parts: Vec<String>,
    #[serde(default)]
    exclude: Vec<String>,
    #[serde(default)]
    axis: Axis,
    half_span: Option<f64>,
    fraction: Option<f64>,
    max_roll_deg: Option<f64>,
    sag: Option<[f64; 2]>,
    max_asymmetry: Option<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Row {
    name: String,
    frame: String,
    parts: Vec<String>,
    axis: Axis,
    sag: [f64; 2],
    max_tangent_deg: Option<f64>,
}

fn valid_sag([a, b]: [f64; 2]) -> bool {
    a.is_finite() && b.is_finite() && a <= b
}
fn valid_angle(v: f64) -> bool {
    (0.0..=90.0).contains(&v)
}

fn targets<'a>(
    scene: &'a Scene,
    parts: &[String],
    exclude: &[String],
) -> Result<BTreeSet<&'a str>> {
    let mut ids = select(scene, parts)?;
    for skip in exclude {
        if !ids.remove(skip.as_str()) {
            return Err(format!(
                "exclude needs a unique exact selected part, got '{skip}'"
            ));
        }
    }
    if ids.is_empty() {
        return Err("no parts left to review after exclusions".into());
    }
    Ok(ids)
}

// Intersect the retained triangles once per section. The review criterion
// uses five stations. Selected plots sample the same cut at higher density.
pub(super) fn section<const N: usize>(p: &Instance, axis: Axis, span: f64) -> [DVec3; N] {
    let i = axis.index();
    let stations: [DVec3; N] =
        std::array::from_fn(|k| DVec3::AXES[i] * (span * (2. * k as f64 / (N - 1) as f64 - 1.)));
    let mut y = [f64::NEG_INFINITY; N];
    for t in &p.mesh.triangles {
        let [a, b, c] = t.map(|j| p.mesh.points[j].as_dvec3());
        let e = b - a;
        let f = c - a;
        let det = e.x * f.z - e.z * f.x;
        if det == 0. {
            continue;
        }
        let j = 2 - i;
        let tolerance = 2e-7 * (e[j].abs() + f[j].abs());
        if a[j].min(b[j]).min(c[j]) > tolerance || a[j].max(b[j]).max(c[j]) < -tolerance {
            continue;
        }
        for (k, point) in stations.iter().enumerate() {
            let q = *point - a;
            let u = (q.x * f.z - q.z * f.x) / det;
            let v = (e.x * q.z - e.z * q.x) / det;
            if u.min(v).min(1. - u - v) >= -1e-7 {
                y[k] = y[k].max(a.y + u * e.y + v * f.y);
            }
        }
    }
    std::array::from_fn(|k| stations[k].with_y(y[k]))
}

fn sample(p: &Instance, axis: Axis, half: f64) -> Option<(Value, f64, f64, f64)> {
    let samples = section::<5>(p, axis, half);
    if samples.iter().any(|q| !q.is_finite()) {
        return None;
    }
    let rise = samples[4].y - samples[0].y;
    let roll = rise.atan2(2. * half).to_degrees();
    let sag = (samples[0].y + samples[4].y) * 0.5 - samples[2].y;
    let asymmetry = rise.abs().max((samples[3].y - samples[1].y).abs());
    let points = samples.map(|q| p.frame.point(q.as_vec3()));
    let tangent = (samples[3].y - samples[1].y).atan2(half).to_degrees();
    let data = json!({"center_slope_deg":tangent,"axis":axis.label(),"points":points,"heights_mm":samples.map(|p|p.y*1000.),"half_span_mm":half*1000.,
        "roll_deg":roll,"sag_mm":sag*1000.,"asymmetry_mm":asymmetry*1000.,"position":points[2]});
    Some((data, roll, sag, asymmetry))
}

impl Profile {
    fn evaluate(
        &self,
        scene: &Scene,
        plan: &Plan,
        out: &mut Audit,
        verified: &mut BTreeSet<String>,
    ) -> Result<()> {
        if self.max_roll_deg.is_none() && self.sag.is_none() && self.max_asymmetry.is_none()
            || self.max_roll_deg.is_some_and(|v| !valid_angle(v))
            || self.max_asymmetry.is_some_and(|v| v < 0. || !v.is_finite())
            || self.sag.is_some_and(|v| !valid_sag(v))
        {
            return Err(format!(
                "profile '{}' needs a valid max_roll_deg, max_asymmetry or increasing sag range",
                self.name
            ));
        }
        for id in targets(scene, &self.parts, &self.exclude)? {
            let p = &scene.parts[id];
            let half = match (self.half_span, self.fraction) {
                (Some(d), None) if d > 0. && d.is_finite() => d,
                (None, Some(f)) if f > 0. && f <= 1. => {
                    let [lo, hi] = p.mesh.bounds();
                    (hi - lo)[self.axis.index()] as f64 * 0.5 * f
                }
                _ => {
                    return Err(format!(
                        "profile '{}' needs either positive half_span or fraction in (0,1]",
                        self.name
                    ));
                }
            };
            verified.insert(id.to_owned());
            let mut check = if let Some((mut data, roll, sag, diff)) = sample(p, self.axis, half) {
                data["ok"] = json!(
                    self.max_roll_deg.is_none_or(|a| roll.abs() <= a)
                        && self.sag.is_none_or(|[lo, hi]| (lo..=hi).contains(&sag))
                        && self.max_asymmetry.is_none_or(|a| diff <= a)
                );
                data["measured"] = json!(true);
                data
            } else {
                json!({"ok":false,"measured":false,"axis":self.axis.label(),"half_span_mm":half*1000.,"position":p.frame.p})
            };
            check["name"] = json!(self.name);
            check["part"] = json!(id);
            check["limits"] = json!({"max_roll_deg":self.max_roll_deg,"sag_mm":self.sag.map(|v|v.map(|d|d*1000.)),
                "max_asymmetry_mm":self.max_asymmetry.map(|a|a*1000.)});
            if check["ok"] == false {
                let advice = if check["measured"] == false {
                    "A sample missed the surface. Check the local origin, opening and span."
                } else {
                    "Inspect the marked cross-section. Centre the bend tangent or dish the upper surface independently of the mount."
                };
                out.push((scene, plan), "profile", id, None, check.clone(), advice);
            }
            out.check("profile", check);
        }
        Ok(())
    }
}

impl Row {
    fn evaluate(&self, scene: &Scene, plan: &Plan, out: &mut Audit) -> Result<()> {
        let frame = scene
            .parts
            .get(&self.frame)
            .ok_or_else(|| format!("unknown row frame '{}'", self.frame))?
            .frame;
        let axis = self.axis.index();
        let mut row = select(scene, &self.parts)?
            .iter()
            .map(|&id| {
                let part = scene.parts[id].frame;
                let local = frame.q.inverse() * (part.p - frame.p);
                let dir = frame.q.inverse() * (part.q * Vec3::AXES[axis]);
                (id, local[axis] as f64, local.y as f64, dir)
            })
            .collect::<Vec<_>>();
        row.sort_by(|a, b| a.1.total_cmp(&b.1));
        if row.len() < 3
            || row.windows(2).any(|p| p[1].1 - p[0].1 <= 1e-7)
            || !valid_sag(self.sag)
            || self.max_tangent_deg.is_some_and(|v| !valid_angle(v))
        {
            return Err(format!(
                "row profile '{}' requires at least three distinct stations along its axis, an ordered sag range and optional tangent limit in 0..90",
                self.name
            ));
        }
        let (_, x0, y0, _) = row[0];
        let (_, x1, y1, _) = row[row.len() - 1];
        let mid = (x0 + x1) * 0.5;
        let right = row.partition_point(|p| p.1 < mid);
        let interpolate = |i: usize, x: f64| {
            let (_, a, b, _) = row[i];
            let (_, c, d, _) = row[i + 1];
            b + (d - b) * (x - a) / (c - a)
        };
        let sag = (y0 + y1) * 0.5 - interpolate(right - 1, mid);
        // Three-point quadratic derivative supports uneven row pitch, including end stations.
        let mut worst = (0., right);
        let mut stations = Vec::with_capacity(row.len());
        for (i, &(_, x, _, dir)) in row.iter().enumerate() {
            let j = i.saturating_sub(1).min(row.len() - 3);
            let [(_, a, b, _), (_, c, d, _), (_, e, f, _)] = [row[j], row[j + 1], row[j + 2]];
            let slope = (d - b) / (c - a);
            let dy = slope + ((f - d) / (e - c) - slope) * (2. * x - a - c) / (e - a);
            let tangent = DVec3::AXES[axis] + DVec3::Y * dy;
            let residual = dir.as_dvec3().angle_between(tangent).to_degrees();
            stations.push(json!({"at_mm":x*1000., "height_mm":row[i].2*1000.,
                "tilt_deg":(dir.y as f64).atan2(dir[axis] as f64).to_degrees(),
                "target_deg":dy.atan().to_degrees(), "residual_deg":residual}));
            if residual > worst.0 {
                worst = (residual, i);
            }
        }
        let [lo, hi] = self.sag;
        let tangent_ok = self.max_tangent_deg.is_none_or(|m| worst.0 <= m);
        let ok = (lo..=hi).contains(&sag) && tangent_ok;
        let witness = row[if tangent_ok { right } else { worst.1 }].0;
        let points = row
            .iter()
            .map(|p| scene.parts[p.0].frame.p)
            .collect::<Vec<_>>();
        let check = json!({"ok":ok,"name":self.name,"frame":self.frame,"stations":stations,"axis":self.axis.label(),"points":points,
            "parts":row.iter().map(|p|p.0).collect::<Vec<_>>(),"sag_mm":sag*1000.,"sag_range_mm":[lo*1000.,hi*1000.],
            "worst_tangent_deg":worst.0,"worst_tangent_part":row[worst.1].0,"max_tangent_deg":self.max_tangent_deg,"position":scene.parts[witness].frame.p});
        if !ok {
            out.push((scene,plan),"row_profile",witness,Some(&self.frame),check.clone(),"Inspect the row stations in the named frame. Derive their heights and inclines from a common curve.");
        }
        out.check("row_profile", check);
        Ok(())
    }
}

// One lead per repeated bent source. A source may intentionally be sloped.
// Never promote a heuristic to a failing measurement.
fn discover(
    asset: &Asset,
    scene: &Scene,
    plan: &Plan,
    out: &mut Audit,
    verified: &BTreeSet<String>,
) {
    let mut groups = BTreeMap::new();
    for part in &asset.parts {
        if !part
            .modifiers
            .iter()
            .any(|op| matches!(op, Modifier::Bend(_)))
        {
            continue;
        }
        let Some(p) = scene.parts.get(&part.id) else {
            continue;
        };
        if verified.contains(&part.id) {
            continue;
        }
        let group = p.source.as_deref().unwrap_or(&p.material);
        groups
            .entry(group)
            .or_insert_with(Vec::new)
            .push((part.id.as_str(), p));
    }
    for parts in groups.values().filter(|v| v.len() >= 3) {
        let mut samples = Vec::new();
        for &(id, p) in parts {
            let [lo, hi] = p.mesh.bounds();
            for axis in [Axis::X, Axis::Z] {
                let half = (hi - lo)[axis.index()] as f64 * 0.28;
                if let Some((data, roll, sag, _)) = sample(p, axis, half)
                    && roll.abs() > 1.
                    && sag.abs() > 0.00002
                {
                    samples.push((id, data, roll.abs()));
                }
            }
        }
        let count = samples.iter().map(|s| s.0).collect::<BTreeSet<_>>().len();
        if count >= 3
            && let Some((id, mut evidence, _)) =
                samples.into_iter().max_by(|a, b| a.2.total_cmp(&b.2))
        {
            evidence["affected"] = json!(count);
            out.push((scene,plan),"possible_roll",id,None,evidence,"Repeated curved parts have unequal edge heights. Inspect a frontal section and declare profiles if symmetry is intended.");
        }
    }
}

pub(super) fn evaluate(asset: &Asset, scene: &Scene, plan: &Plan, out: &mut Audit) -> Result<()> {
    let mut names = BTreeSet::new();
    for name in plan
        .profiles
        .iter()
        .map(|r| &r.name)
        .chain(plan.row_profiles.iter().map(|r| &r.name))
        .chain(plan.access.iter().map(|r| &r.name))
    {
        if name.trim().is_empty() || !names.insert(name) {
            return Err("profiles, row_profiles and access need distinct nonempty names".into());
        }
    }
    let mut verified = BTreeSet::new();
    for rule in &plan.profiles {
        rule.evaluate(scene, plan, out, &mut verified)?;
    }
    for rule in &plan.row_profiles {
        rule.evaluate(scene, plan, out)?;
    }
    for rule in &plan.access {
        rule.evaluate(scene, plan, out)?;
    }
    if plan.scan_geometry.unwrap_or(true) {
        discover(asset, scene, plan, out, &verified);
    }
    Ok(())
}
