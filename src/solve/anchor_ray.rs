use super::{Frame, Instance, Result};
use glam::Vec3;

/// Nearest forward hit on the actual local triangles. Test both sides so a
/// branch centre picks its own skin even when more branches lie beyond it.
pub(super) fn cast(host: &Instance, args: &str) -> Result<Frame> {
    let err = "E105 ray(x,y,z,dx,dy,dz) needs a finite local origin and nonzero direction";
    let mut args = args.split(',');
    let mut vector = || {
        let mut next = || {
            args.next()?
                .trim()
                .parse::<f32>()
                .ok()
                .filter(|x| x.is_finite())
        };
        Some(Vec3::new(next()?, next()?, next()?).as_dvec3())
    };
    let origin = vector().ok_or(err)?;
    let dir = vector().and_then(|d| d.try_normalize()).ok_or(err)?;
    if args.next().is_some() {
        return Err(err.into());
    }
    let mut nearest = f64::INFINITY;
    let mut hit = None;
    for (i, face) in host.mesh.triangles.iter().enumerate() {
        let [a, b, c] = face.map(|j| host.mesh.points[j].as_dvec3());
        let (u, v) = (b - a, c - a);
        let h = dir.cross(v);
        let det = u.dot(h);
        if det.abs() <= 1e-12 * u.cross(v).length() {
            continue;
        }
        let w = origin - a;
        let x = w.dot(h) / det;
        let y = dir.dot(w.cross(u)) / det;
        let depth = v.dot(w.cross(u)) / det;
        if x >= -1e-8 && y >= -1e-8 && x + y <= 1.00000001 && depth > 0. && depth < nearest {
            nearest = depth;
            let [p, q, r] = host.mesh.normals[i];
            let geometric = u.cross(v).normalize().as_vec3();
            let normal = (p * (1. - x - y) as f32 + q * x as f32 + r * y as f32)
                .try_normalize()
                .filter(|n| n.dot(geometric) > 0.)
                .unwrap_or(geometric);
            hit = Some(host.frame.surface((a + x * u + y * v).as_vec3(), normal));
        }
    }
    hit.ok_or_else(|| format!("E106 ray from {origin} along {dir} missed the surface. Aim from inside the host or toward its exterior"))
}
