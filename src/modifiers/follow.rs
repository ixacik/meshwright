//! Sample a rigid local frame along a design polyline before assembly expansion.
use super::*;
use glam::{EulerRot, Mat3};

#[derive(Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Follow {
    path: Vec<Vec3>,
    at: Option<f32>,
    z: Option<f32>,
    up: Option<Vec3>,
    orient: Option<bool>,
}

impl Follow {
    pub(crate) fn apply(&self, offset: &mut Vec3, rotate: &mut Vec3) -> Result<()> {
        let path = &self.path;
        require(
            (2..=65536).contains(&path.len()) && path.iter().all(|p| p.is_finite()),
            "follow needs 2..65536 finite XYZ points",
        )?;
        let (start, station) = match (self.at, self.z) {
            (Some(d), None) => (0., d),
            (None, Some(z)) => (path[0].z, z),
            _ => {
                return Err(
                    "follow expects exactly one station, at=distance or z=coordinate".into(),
                );
            }
        };
        let (start, station) = (f64::from(start), f64::from(station));
        let mut length = start;
        let mut located = None;
        for (i, pair) in path.windows(2).enumerate() {
            let end = if self.z.is_some() {
                f64::from(pair[1].z)
            } else {
                length + pair[0].as_dvec3().distance(pair[1].as_dvec3())
            };
            require(
                end.is_finite() && end > length,
                "follow requires distinct points and strictly increasing Z for z= stations",
            )?;
            if located.is_none() && station <= end {
                located = Some((i, (station - length) / (end - length)));
            }
            length = end;
        }
        let eps = 8. * f64::from(f32::EPSILON) * length.abs().max(start.abs());
        require(
            station.is_finite() && station >= start - eps && station <= length + eps,
            "follow station outside the path. Use arc_length(path) for the last distance",
        )?;
        let (i, t) = located.unwrap_or((path.len() - 2, 1.));
        let t = t.clamp(0., 1.) as f32;
        let p = path[i].lerp(path[i + 1], t);
        if !self.orient.unwrap_or(true) {
            *offset += p;
            return Ok(());
        }
        // A three-point quadratic gives the true slope of a parabolic
        // guide even at its ends, matching row_profiles at the stations.
        let tangent = |j: usize| {
            if path.len() == 2 {
                return Ok((path[1].as_dvec3() - path[0].as_dvec3()).normalize());
            }
            let k = j.saturating_sub(1).min(path.len() - 3);
            let [a, b, c] = [path[k], path[k + 1], path[k + 2]].map(|p| p.as_dvec3());
            let (h0, h1) = if self.z.is_some() {
                (b.z - a.z, c.z - b.z)
            } else {
                (a.distance(b), b.distance(c))
            };
            let u = (b - a) / h0;
            let v = (c - b) / h1;
            if u.normalize().dot(v.normalize()) <= -0.999999 {
                return Err("follow tangent undefined at reversal");
            }
            let s = [0., h0, h0 + h1][j - k];
            Ok(u + (v - u) * ((2. * s - h0) / (h0 + h1)))
        };
        let z = tangent(i)?
            .lerp(tangent(i + 1)?, f64::from(t))
            .try_normalize()
            .ok_or("follow tangent undefined at reversal")?
            .as_vec3();
        let x = self
            .up
            .unwrap_or(Vec3::Y)
            .cross(z)
            .try_normalize()
            .ok_or("follow up must not be parallel to the path tangent")?;
        let q = Quat::from_mat3(&Mat3::from_cols(x, z.cross(x), z));
        *offset = p + q * *offset;
        let local = Quat::from_euler(
            EulerRot::XYZ,
            rotate.x.to_radians(),
            rotate.y.to_radians(),
            rotate.z.to_radians(),
        );
        let (x, y, z) = (q * local).normalize().to_euler(EulerRot::XYZ);
        *rotate = Vec3::new(x.to_degrees(), y.to_degrees(), z.to_degrees());
        Ok(())
    }
}

impl crate::spec::Part {
    pub(crate) fn lower_follow(&mut self) -> Result<()> {
        self.prepare_seat()?;
        if let Some(f) = self.follow.take() {
            use crate::spec::Form;
            require(
                self.radial.is_none()
                    && self.behind.is_none()
                    && !matches!(
                        &self.form,
                        Form::Pipe { .. } | Form::Blend(_) | Form::Bridge(_) | Form::Reflect(_)
                    ),
                "follow requires a rigid part or assembly root",
            )?;
            f.apply(&mut self.offset, &mut self.rotate)?;
        }
        Ok(())
    }
}
