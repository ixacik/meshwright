//! Measurements are in the mounting frame. Use the actual host triangles,
//! including all modifiers, rather than a bounding box or a source sketch.
use crate::{
    Instance, Result, Scene,
    geometry::require,
    spec::{Form, Part},
};
use glam::{Vec2, Vec3};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Seat {
    pub(crate) host: Option<String>,
    radius: Option<f32>,
    outline: Option<Vec<Vec2>>,
    origin: Option<Vec3>,
    normal: Option<Vec3>,
    right: Option<Vec3>,
    samples: Option<usize>,
    gap: Option<f32>,
    compression: Option<f32>,
    angle: Option<f32>,
}

pub(crate) fn axes(normal: Vec3, right: Vec3) -> Result<[Vec3; 3]> {
    let n = normal.try_normalize().ok_or("zero mounting normal")?;
    let z = right
        .cross(n)
        .try_normalize()
        .ok_or("right axis parallel to normal")?;
    Ok([n.cross(z), n, z])
}

impl Seat {
    pub(crate) fn measure(&self, scene: &Scene, insert: &Instance) -> Result<Value> {
        let id = self
            .host
            .as_deref()
            .or(insert.parent.as_deref())
            .ok_or("seat needs a host or an attachment")?;
        let host = scene
            .parts
            .get(id)
            .ok_or_else(|| format!("missing seat host {id}"))?;
        require(!std::ptr::eq(host, insert), "cannot seat a part on itself")?;
        let [x, n, z] = axes(
            self.normal.unwrap_or(Vec3::Y),
            self.right.unwrap_or(Vec3::X),
        )?;
        let origin = self.origin.unwrap_or(Vec3::ZERO);
        let count = self.samples.unwrap_or(24);
        let gap = self.gap.unwrap_or(0.0001);
        let compression = self.compression.unwrap_or(0.0001);
        let angle = self.angle.unwrap_or(3.);
        require(
            (4..=256).contains(&count)
                && gap >= 0.
                && compression >= 0.
                && (0.0..=90.).contains(&angle),
            "seat needs 4..256 samples, nonnegative gap/compression and angle 0..90",
        )?;
        let mut probes = vec![Vec2::ZERO];
        match (&self.outline, self.radius) {
            (Some(p), None) => {
                require(
                    (3..=128).contains(&p.len()) && crate::profiles::simple(p),
                    "seat outline needs 3..128 simple vertices",
                )?;
                let steps = count.div_ceil(p.len());
                for (a, b) in p.iter().zip(p.iter().cycle().skip(1)) {
                    for j in 0..steps {
                        probes.push(a.lerp(*b, j as f32 / steps as f32));
                    }
                }
            }
            (None, Some(r)) if r > 0. => probes
                .extend((0..count).map(|i| {
                    Vec2::from_angle(std::f32::consts::TAU * i as f32 / count as f32) * r
                })),
            _ => return Err("seat requires a positive radius or a polygon outline".into()),
        }
        let world = |p: Vec2| insert.frame.point(origin + x * p.x + z * p.y);
        let radius = probes.iter().map(|p| p.length()).fold(0., f32::max);
        let sample = |host: &Instance, sign: f32| {
            let inv = host.frame.q.conjugate();
            let axis = inv * (insert.frame.q * n);
            let centre = inv * (world(Vec2::ZERO) - host.frame.p);
            let local = |v: Vec3| {
                Vec2::new(
                    v.dot(inv * (insert.frame.q * x)),
                    v.dot(inv * (insert.frame.q * z)),
                )
            };

            let mut hits = vec![None::<(f32, Vec3)>; probes.len()];
            for tri in &host.mesh.triangles {
                let [a, b, c] = tri.map(|k| host.mesh.points[k] - centre);
                let face = (b - a).cross(c - a);
                if sign * face.dot(axis) <= 0. {
                    continue;
                }
                let [u, v, w] = [a, b, c].map(local);
                let lo = u.min(v).min(w);
                let hi = u.max(v).max(w);
                if lo.max_element() > radius || hi.min_element() < -radius {
                    continue;
                }
                let det = (v - u).perp_dot(w - u);
                if det.abs() < 1e-18 {
                    continue;
                }
                for (p, hit) in probes.iter().zip(&mut hits) {
                    let s = (*p - u).perp_dot(w - u) / det;
                    let t = (v - u).perp_dot(*p - u) / det;
                    if s.min(t).min(1. - s - t) < -1e-5 {
                        continue;
                    }
                    let depth = axis.dot(a + s * (b - a) + t * (c - a));
                    if hit.is_none_or(|(d, _)| depth.abs() < d.abs()) {
                        *hit = Some((depth, host.frame.q * face.normalize() * sign));
                    }
                }
            }
            hits
        };
        let hits = sample(host, 1.);
        let bearing = sample(insert, -1.);
        let mut worst_gap = (0., 0);
        let mut worst_press = (0., 0);
        let mut tilt = (0.0_f32, 0);
        let mut missing = vec![];
        let mut slope = Vec3::ZERO;
        let mut base_slope = Vec3::ZERO;
        // The mean perimeter slope measures fit without penalising symmetric curvature.
        for (i, hit) in hits.iter().enumerate() {
            let (Some((a, face)), Some((b, base))) = (hit, bearing[i]) else {
                missing.push(world(probes[i]));
                continue;
            };
            let depth = *a - b;
            if -depth > worst_gap.0 {
                worst_gap = (-depth, i);
            }
            if depth > worst_press.0 {
                worst_press = (depth, i);
            }
            if i > 0 {
                slope += *face;
                base_slope += base;
            }
            let error = base.angle_between(*face).to_degrees();
            if error > tilt.0 {
                tilt = (error, i);
            }
        }
        let error = slope
            .try_normalize()
            .zip(base_slope.try_normalize())
            .map_or(180., |(s, t)| t.angle_between(s).to_degrees());
        let ok = missing.is_empty()
            && worst_gap.0 <= gap + 1e-7
            && worst_press.0 <= compression + 1e-7
            && error <= angle + 1e-4;
        Ok(
            json!({"kind":"seat","host":id,"ok":ok,"samples":hits.len(),"missing":missing.len(),"first_miss":missing.first(),
            "gap_mm":worst_gap.0*1000.,"gap_at":world(probes[worst_gap.1]),"penetration_mm":worst_press.0*1000.,"penetration_at":world(probes[worst_press.1]),
            "angle_deg":error,"centre":world(Vec2::ZERO),"axis":insert.frame.q*n,"radius":radius,"peak_angle_deg":tilt.0,"peak_angle_at":world(probes[tilt.1]),
            "limits":{"gap_mm":gap*1000.,"compression_mm":compression*1000.,"angle_deg":angle}}),
        )
    }
}

#[derive(Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Nest {
    host: String,
    depth: f32,
    gap: f32,
    #[serde(default)]
    at: Vec2,
    name: Option<String>,
    #[serde(default)]
    clearance: f32,
    #[serde(default)]
    bevel: f32,
}

impl Part {
    pub(crate) fn prepare_seat(&mut self) -> Result<()> {
        if let Form::PrintOn(mark) = &self.form {
            require(self.on.is_none(), "print_on follows its own host")?;
            self.on = Some(format!("{}.origin", mark.host));
        }
        if let Some(s) = &mut self.seat
            && let Some(target) = s.host.clone()
            && let Some((host, _)) = target.split_once('.')
        {
            require(self.on.is_none(), "seat anchor replaces attach")?;
            s.host = Some(host.into());
            self.on = Some(target);
        }
        if let Some(m) = &self.nest {
            require(
                self.on.is_none() && self.fit_in.is_none() && self.radial.is_none(),
                "nest supplies attachment and fit for one insert",
            )?;
            self.on = Some(format!(
                "{}.floor({})",
                m.host,
                m.name.as_ref().unwrap_or(&self.id)
            ));
        }
        Ok(())
    }
}

pub(crate) fn nests(parts: &mut [Part], n: usize) -> Result<()> {
    for i in 0..parts.len() {
        let p = &mut parts[i];
        let Some(m) = p.nest.take() else { continue };
        let name = m.name.unwrap_or_else(|| p.id.clone());
        require(
            m.depth > 0.
                && m.gap > 0.
                && m.clearance >= 0.
                && m.clearance < m.depth
                && m.host != p.id,
            "nest requires a different host, positive depth and gap and clearance below depth",
        )?;
        let contour = match &p.form {
            Form::Plate(a) if a.plane == crate::plate::Plane::Xz && !a.reverse => {
                crate::plate::contour(&a.outline, n)?
            }
            Form::Box { width, depth, .. } => {
                crate::plate::contour(&crate::profiles::Profile::Rounded([*width, *depth, 0.]), n)?
            }
            Form::Cylinder { radius, sides, .. } => {
                let count = sides.unwrap_or(n);
                require(
                    (3..=192).contains(&count),
                    "nest cylinder needs 3..192 sides",
                )?;
                (0..count)
                    .map(|k| {
                        Vec2::from_angle(-std::f32::consts::TAU * k as f32 / count as f32) * *radius
                    })
                    .collect()
            }
            _ => return Err("nest requires a box, cylinder or XZ plate".into()),
        };
        let outline = crate::profiles::Profile::Polygon(crate::plate::offset(&contour, m.gap)?);
        p.offset.y += m.clearance;
        p.fit_in = Some(crate::warnings::Fit::named(
            m.host.clone(),
            name.clone(),
            m.gap,
            m.clearance,
        ));
        let host = parts
            .iter_mut()
            .find(|h| h.id == m.host)
            .ok_or_else(|| format!("unknown nest host {}", m.host))?;
        host.pockets.push(crate::plate::Pocket {
            name,
            face: "top".into(),
            at: m.at,
            outline,
            depth: m.depth,
            bevel: m.bevel,
            gap: 0.,
            cover: None,
            liner: None,
            clearance: 0.,
            lining: None,
            thickness: None,
        });
    }
    Ok(())
}
