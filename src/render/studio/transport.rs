//! Secondary rays use the compiled scene's texture coordinates, tangent
//! frames, materials and light rig, just like camera rays.
use super::{Hit, Studio, Vec2, Vec3, WARM, uv};

#[derive(Clone, Copy)]
pub(super) struct Path {
    pub s: Vec2,
    pub remaining: u8,
    pub layers: u8,
    pub weight: f32,
}

impl Path {
    pub fn camera(s: Vec2, remaining: u8) -> Self {
        Self {
            s,
            remaining,
            layers: 6,
            weight: 1.,
        }
    }

    pub fn through(self, gain: f32) -> Self {
        Self {
            s: (self.s + Vec2::new(0.39153, 0.81973)).fract(),
            layers: self.layers - 1,
            weight: self.weight * gain,
            ..self
        }
    }
}

// Snell's law, with n facing the incident medium. Return the refracted
// direction and the unpolarised Fresnel transmission power at this interface.
pub(crate) fn refract(dir: Vec3, n: Vec3, ratio: f32) -> Option<(Vec3, f32)> {
    let ci = (-dir.dot(n)).clamp(0., 1.);
    let ct2 = 1. - ratio * ratio * (1. - ci * ci);
    if ct2 <= 0. {
        return None;
    }
    let ct = ct2.sqrt();
    let rs = (ratio * ci - ct) / (ratio * ci + ct);
    let rp = (ci - ratio * ct) / (ci + ratio * ct);
    let t = 1. - 0.5 * (rs * rs + rp * rp);
    let ray = (ratio * dir + (ratio * ci - ct) * n).try_normalize()?;
    Some((ray, t.clamp(0., 1.)))
}

impl Studio<'_> {
    pub(super) fn reflection(
        &self,
        p: Vec3,
        r: Vec3,
        rough: f32,
        spread: Vec3,
        path: Path,
        gain: f32,
    ) -> Vec3 {
        let dir = (r + spread * rough.powi(2)).normalize_or_zero();
        let mut env = self
            .shot
            .panorama
            .as_ref()
            .map_or_else(|| self.environment(r, rough), |hdr| hdr.sample(dir));
        // The preset contains its own reflection cards. Added softboxes are
        // visible in glossy paths with either a procedural or HDR backdrop.
        for lamp in &self.shot.lights[1..] {
            if dir.dot(lamp.toward) >= (1. + lamp.radius * lamp.radius).sqrt().recip() {
                env += WARM * (lamp.power / lamp.radius.powi(2).max(0.01));
            }
        }
        let weight = path.weight * gain;
        if path.remaining > 0
            && weight >= 0.001
            && rough < 0.92
            && let Some(hit) = self.trace::<false>(p, dir, self.size * 1.01, false)
        {
            let next = Path {
                remaining: path.remaining - 1,
                weight,
                s: (path.s + Vec2::new(0.75488, 0.56984)).fract(),
                ..path
            };
            // Only high-roughness reflections need the fallback fill.
            let surface = self.shade(p, dir, hit, next);
            return surface.lerp(env, rough.powi(3));
        }
        env
    }

    // One cosine-weighted probe gathers local reflected diffuse and emissive
    // energy. Evaluate every emitter at the secondary point too.
    pub(super) fn indirect(&self, origin: Vec3, dir: Vec3, h: &Hit<'_>, disk: Vec2) -> Vec3 {
        let tri = h.triangle;
        let part = &self.parts[tri.part];
        let normal = tri.e.cross(tri.f).normalize_or_zero() * if h.back { -1. } else { 1. };
        let p = origin + h.distance * dir + normal * self.size * 2e-6;
        let mut fill = Vec3::splat(0.14);
        for lamp in &self.shot.lights {
            let light = lamp.sample(disk);
            let direct = normal.dot(light) * lamp.power;
            if direct > 0. && self.trace::<true>(p, light, self.size, true).is_none() {
                fill += WARM * (0.78 * direct);
            }
        }
        let tex = uv(part, h);
        let diffuse = part.maps.base(tex).truncate()
            * (1. - part.maps.data(tex).z)
            * (1. - part.mat.transmission);
        (fill * diffuse + part.maps.glow(tex) * 1.22).min(Vec3::splat(12.))
    }

    // Straight visibility ray to the area light with absorption. Bending a
    // shadow ray would require solving a specular connection to the light.
    pub(super) fn visibility(&self, mut p: Vec3, light: Vec3) -> Vec3 {
        if !self.transmissive {
            return if self.trace::<true>(p, light, self.size, true).is_some() {
                Vec3::ZERO
            } else {
                Vec3::ONE
            };
        }
        let mut energy = Vec3::ONE;
        for _ in 0..6 {
            let Some(hit) = self.trace::<false>(p, light, self.size, false) else {
                return energy;
            };
            let t = hit.triangle;
            let part = &self.parts[t.part];
            let mat = part.mat;
            if mat.transmission == 0. {
                return Vec3::ZERO;
            }
            // Backface of a thin double-sided surface represents the same sheet.
            if !hit.back {
                let base = part.maps.base(uv(part, &hit)).truncate();
                let n = t.e.cross(t.f).normalize_or_zero();
                let Some((d, power)) = refract(light, n, mat.ior.recip()) else {
                    return Vec3::ZERO;
                };
                energy *= base * mat.transmission * power;
                if mat.thickness > 0. {
                    let dist = mat.thickness / (-d.dot(n)).max(1e-4);
                    energy *= part
                        .attenuation
                        .powf(dist / mat.attenuation_distance.unwrap_or(1.))
                        * power;
                }
            }
            p += light * (hit.distance + self.size * 2e-6);
        }
        Vec3::ZERO
    }

    // Follow the physical back wall of a closed volume. The material's
    // optical thickness sets absorption; the modeled shell sets parallax.
    // In a wedge the ray can strike another wall before leaving the object.
    pub(super) fn transmit(
        &self,
        mut p: Vec3,
        dir: Vec3,
        n: Vec3,
        part_id: usize,
        path: Path,
    ) -> Vec3 {
        let part = &self.parts[part_id];
        let mat = part.mat;
        let mut ray = dir;
        let mut gain = Vec3::ONE;
        if mat.thickness > 0. {
            let Some((inside, _)) = refract(dir, n, mat.ior.recip()) else {
                return Vec3::ZERO;
            };
            ray = inside;
            let epsilon = self.size * 2e-6;
            let mut distance = mat.thickness / (-n.dot(inside)).max(1e-4);
            let mut escaped = false;
            for step in 0..6 {
                let Some(exit) = self.tree.trace::<false>(p, ray, self.size * 1.01, |h| {
                    h.triangle.part == part_id && h.back
                }) else {
                    break;
                };
                let t = exit.triangle;
                if step > 0 {
                    distance += exit.distance;
                }
                p += ray * exit.distance;
                let face = t.e.cross(t.f).normalize_or_zero();
                let [a, b, c] = part.instance.mesh.normals[t.face];
                let w = exit.weights;
                let smooth =
                    part.instance.frame.q * (a * w.x + b * w.y + c * w.z).normalize_or_zero();
                let inward = if smooth.dot(ray) > 0. { -smooth } else { -face };
                if let Some((out, power)) =
                    refract(ray, inward, mat.ior).filter(|(out, _)| out.dot(face) > 0.)
                {
                    ray = out;
                    gain *= power;
                    p += face * epsilon;
                    escaped = true;
                    break;
                }
                // Total internal reflection. Stay on the inside of the
                // physical boundary even at a strongly smoothed edge.
                ray = ray.reflect(inward);
                if ray.dot(face) >= 0. {
                    ray = ray.reflect(face);
                }
                p -= face * epsilon;
            }
            if !escaped {
                return Vec3::ZERO;
            }
            gain *= part
                .attenuation
                .powf(distance / mat.attenuation_distance.unwrap_or(1.));
        }
        let color = self
            .trace::<false>(p, ray, f32::INFINITY, false)
            .map_or_else(
                || self.floor(p, ray, path.s),
                |hit| self.shade(p, ray, hit, path),
            );
        gain * color
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn slab_bends_and_returns_the_incident_direction() {
        let ray = Vec3::new(0.6, 0., -0.8);
        let (inside, t) = refract(ray, Vec3::Z, 1. / 1.5).unwrap();
        assert!((inside.x - 0.4).abs() < 1e-6);
        assert!(t > 0.95 && t < 0.97);
        let (out, t2) = refract(inside, Vec3::Z, 1.5).unwrap();
        assert!(out.distance(ray) < 1e-6 && (t - t2).abs() < 1e-6);
        assert!(refract(Vec3::new(0.8, 0., -0.6), Vec3::Z, 1.5).is_none());
    }
}
