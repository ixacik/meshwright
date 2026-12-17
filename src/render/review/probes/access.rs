//! Translate a rectangular plug along the port normal. Clipping triangles
//! detects obstructions smaller than a visibility pixel or a sample grid.
use super::{Audit, Plan, targets};
use crate::{Frame, Instance, Result, Scene};
use glam::{DVec3, Vec3};
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in super::super) struct Access {
    pub(super) name: String,
    parts: Vec<String>,
    #[serde(default)]
    exclude: Vec<String>,
    #[serde(default)]
    offset: Vec3,
    size: [f32; 2],
    depth: f32,
    #[serde(default)]
    visible: bool,
    against: Option<Vec<String>>,
}

struct Hit {
    distance: f64,
    triangle: Option<usize>,
    point: DVec3,
}

// Clip against four side walls and two end planes. A triangle cut by six
// planes has at most nine vertices. Return the nearest point to the mouth.
fn clip(tri: [DVec3; 3], lo: DVec3, hi: DVec3) -> Option<DVec3> {
    let mut a = [DVec3::ZERO; 9];
    let mut b = a;
    a[..3].copy_from_slice(&tri);
    let mut n = 3;
    for axis in [0, 2, 1] {
        for (limit, sign) in [(lo[axis], 1.), (hi[axis], -1.)] {
            let mut k = 0;
            let mut from = a[n - 1];
            for &to in &a[..n] {
                let d = (from[axis] - limit) * sign;
                let e = (to[axis] - limit) * sign;
                if (d < 0. && e > 0.) || (e < 0. && d > 0.) {
                    b[k] = from.lerp(to, d / (d - e));
                    k += 1;
                }
                if e >= 0. {
                    b[k] = to;
                    k += 1;
                }
                from = to;
            }
            if k == 0 {
                return None;
            }
            std::mem::swap(&mut a, &mut b);
            n = k;
        }
    }
    a[..n].iter().copied().min_by(|a, b| a.y.total_cmp(&b.y))
}

fn obstruction(frame: Frame, size: [f32; 2], limit: f64, p: &Instance) -> Option<Hit> {
    let [w, d] = size.map(|v| v as f64 * 0.5);
    // Ignore boundary tangency and float transform noise within 0.1 micron.
    let eps = 1e-7_f64.min(w * 0.01).min(d * 0.01).min(limit * 0.01);
    let lo = DVec3::new(-w, 0., -d) + eps;
    let hi = DVec3::new(w, limit, d) - eps;
    let inv = frame.q.inverse();
    let delta = (inv * (p.frame.p - frame.p)).as_dvec3();
    let rotation = (inv * p.frame.q).as_dquat();
    let local = |v: Vec3| delta + rotation * v.as_dvec3();
    let [min, max] = p.mesh.bounds();
    let mut lower = DVec3::INFINITY;
    let mut upper = DVec3::NEG_INFINITY;
    for x in [min.x, max.x] {
        for y in [min.y, max.y] {
            for z in [min.z, max.z] {
                let q = local(Vec3::new(x, y, z));
                lower = lower.min(q);
                upper = upper.max(q);
            }
        }
    }
    if (lower - hi).max(lo - upper).max_element() > 0. {
        return None;
    }
    let mut first: Option<Hit> = None;
    let mut angle = 0.;
    let start = DVec3::Y * eps;
    let possible_inside = (lower - start).max(start - upper).max_element() <= 0.;
    for (i, t) in p.mesh.triangles.iter().enumerate() {
        let tri = t.map(|j| local(p.mesh.points[j]));
        if possible_inside {
            // Sum oriented solid angles so a wholly buried plug also fails.
            let [a, b, c] = tri.map(|q| (q - start).normalize_or_zero());
            angle += 2. * a.dot(b.cross(c)).atan2(1. + a.dot(b) + b.dot(c) + c.dot(a));
        }
        let [a, b, c] = tri;
        if (a.min(b).min(c) - hi)
            .max(lo - a.max(b).max(c))
            .max_element()
            > 0.
        {
            continue;
        }
        if let Some(point) = clip(tri, lo, hi)
            && first.as_ref().is_none_or(|hit| point.y < hit.distance)
        {
            first = Some(Hit {
                point,
                distance: point.y,
                triangle: Some(i),
            });
        }
    }
    if angle.abs() > std::f64::consts::TAU {
        Some(Hit {
            point: start,
            distance: 0.,
            triangle: None,
        })
    } else {
        first
    }
}

pub(in super::super) fn candidate(
    frame: Frame,
    size: [f32; 2],
    limit: f32,
    part: &Instance,
) -> Option<(f64, Vec3)> {
    obstruction(frame, size, limit as f64, part)
        .map(|hit| (hit.distance, frame.point(hit.point.as_vec3())))
}
impl Access {
    pub(in super::super) fn inline(id: &str, a: &crate::assembly::Access) -> Self {
        Self {
            name: format!("{id} approach"),
            parts: vec![id.to_owned()],
            size: a.size,
            depth: a.depth,
            offset: a.offset,
            against: a.against.clone(),
            exclude: a.exclude.clone(),
            visible: false,
        }
    }
    pub(in super::super) fn evaluate(
        &self,
        scene: &Scene,
        plan: &Plan,
        out: &mut Audit,
    ) -> Result<()> {
        if self
            .size
            .iter()
            .chain([&self.depth])
            .any(|&v| !v.is_finite() || v <= 0.)
            || !self.offset.is_finite()
        {
            return Err(format!(
                "access '{}' needs positive size and depth and a finite offset",
                self.name
            ));
        }
        let against = match &self.against {
            Some(parts) => targets(scene, parts, &self.exclude)?,
            None => targets(scene, &["*".into()], &self.exclude)?,
        };
        let limit = if self.visible {
            f64::INFINITY
        } else {
            self.depth as f64
        };
        for id in targets(scene, &self.parts, &[])? {
            let top = scene.parts[id].anchor("top")?;
            let frame = Frame {
                p: top.point(self.offset),
                q: top.q,
            };
            let mut tested = 0;
            let nearest = against
                .iter()
                .copied()
                .filter(|&other| other != id)
                .filter_map(|other| {
                    tested += 1;
                    obstruction(frame, self.size, limit, &scene.parts[other])
                        .map(|hit| (other, hit))
                })
                .min_by(|a, b| a.1.distance.total_cmp(&b.1.distance));
            if tested == 0 {
                return Err(format!(
                    "access '{}' has no other parts to test against '{id}'",
                    self.name
                ));
            }
            let mut check = json!({"ok":nearest.is_none(),"name":self.name,"part":id,"mouth":frame.p,
                "normal":frame.normal(),"size_mm":self.size.map(|v|v*1000.),"depth_mm":1000.*self.depth,"visible":self.visible,"tested_against":tested});
            if let Some((obstacle, hit)) = nearest {
                check["blocker"] = json!(obstacle);
                check["triangle"] = json!(hit.triangle);
                check["position"] = json!(frame.point(hit.point.as_vec3()));
                check["clear_depth_mm"] = json!(hit.distance * 1000.);
                check["inside_depth"] = json!(hit.distance < self.depth as f64);
                out.push((scene,plan),"access",obstacle,Some(id),check.clone(),"The marked obstacle blocks the connector approach. Trim its opening, move the mating frame or exclude intended contacts.");
            }
            out.check("access", check);
        }
        Ok(())
    }
}
