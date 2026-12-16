//! Local geometric ambient occlusion for a group of rigid details. Trace
//! against the original insert triangles and respect alpha-cutout maps.
use super::{Node, Projection, Vec3, interpolate};

pub(super) const RAYS: usize = 16;

struct Ray {
    origin: Vec3,
    direction: Vec3,
    range: f32,
}

impl Ray {
    fn intersects(&self, node: &Node) -> bool {
        let mut near = 0f32;
        let mut far = self.range;
        for i in 0..3 {
            let d = self.direction[i];
            let a = node.lo[i] - self.origin[i];
            let b = node.hi[i] - self.origin[i];
            if d.abs() < 1e-12 {
                if a > 0. || b < 0. {
                    return false;
                }
                continue;
            }
            near = near.max((a / d).min(b / d));
            far = far.min((a / d).max(b / d));
            if far < near {
                return false;
            }
        }
        true
    }

    fn blocked(&self, projection: &Projection<'_>, node: &Node) -> bool {
        if !self.intersects(node) {
            return false;
        }
        if let Some(children) = &node.split {
            return children.iter().any(|child| self.blocked(projection, child));
        }
        for &(i, [a, b, c]) in &projection.triangles[node.range.clone()] {
            let ab = b - a;
            let ac = c - a;
            let p = self.direction.cross(ac);
            let det = ab.dot(p);
            if det.abs() < 1e-16 {
                continue;
            }
            let delta = self.origin - a;
            let u = delta.dot(p) / det;
            let q = delta.cross(ab);
            let v = self.direction.dot(q) / det;
            let distance = ac.dot(q) / det;
            if u < 0. || v < 0. || u + v > 1. || distance <= 0. || distance > self.range {
                continue;
            }
            if let Some(cutoff) = projection.material.alpha_cutoff {
                let uv = interpolate(projection.source.mesh.uv[i], Vec3::new(1. - u - v, u, v));
                if projection.maps.base(uv).w < cutoff {
                    continue;
                }
            }
            return true;
        }
        false
    }
}

pub(super) fn visibility(
    projections: &[Projection<'_>],
    point: Vec3,
    normal: Vec3,
    radius: f32,
    index: usize,
) -> f32 {
    if radius == 0. || !normal.is_normalized() {
        return 1.;
    }
    let origin = point + normal * (radius * 1e-4).min(1e-5);
    let tangent = normal.any_orthonormal_vector();
    let bitangent = normal.cross(tangent);
    // Stratify the cosine-weighted hemisphere, rotate deterministically to
    // decorrelate neighboring texels. One bit records each shadowed direction.
    let phase =
        (index as u32).wrapping_mul(2654435769) as f32 * (std::f32::consts::TAU / 4294967296.);
    let mut blocked = 0u32;
    for projection in projections {
        let q = projection.base.q.conjugate();
        let local = q * (origin - projection.base.p);
        if local.distance_squared(local.clamp(projection.tree.lo, projection.tree.hi))
            > radius * radius
        {
            continue;
        }
        for k in 0..RAYS {
            if blocked & (1 << k) != 0 {
                continue;
            }
            let (s, c) = (phase + k as f32 * 2.3999631).sin_cos();
            let r2 = (k as f32 + 0.5) / RAYS as f32;
            let dir = (tangent * c + bitangent * s) * r2.sqrt() + normal * (1. - r2).sqrt();
            let ray = Ray {
                origin: local,
                direction: q * dir,
                range: radius,
            };
            if ray.blocked(projection, &projection.tree) {
                blocked |= 1 << k;
            }
        }
    }
    1. - blocked.count_ones() as f32 / RAYS as f32
}
