//! Optional after-tessellation check in the common local frame of the bank.
//! Stop on the first violating triangle pair. Foot contacts are intentional.
use super::{Louvers, Region};
use crate::{
    Mesh, Result, Scene,
    contact::{Node, distance2, overlaps},
};
use glam::Vec3;
use serde_json::{Value, json};

type Tri = [Vec3; 3];

fn too_close(a: Tri, b: Tri, limit2: f32) -> bool {
    if overlaps(a, b, 0.)
        || a.iter().any(|&p| distance2(p, b) < limit2)
        || b.iter().any(|&p| distance2(p, a) < limit2)
    {
        return true;
    }
    // For disjoint triangles the remaining case is two interior edge points.
    // Parallel edges are covered by the endpoint/triangle tests above.
    for i in 0..3 {
        let start = a[i].as_dvec3();
        let u = a[(i + 1) % 3].as_dvec3() - start;
        for j in 0..3 {
            let v = b[(j + 1) % 3].as_dvec3() - b[j].as_dvec3();
            let delta = b[j].as_dvec3() - start;
            let n = u.cross(v);
            let d = n.length_squared();
            if d == 0. {
                continue;
            }
            let s = delta.cross(v).dot(n) / d;
            let t = delta.cross(u).dot(n) / d;
            if (0.0..1.0).contains(&s)
                && (0.0..1.0).contains(&t)
                && (s * u - t * v - delta).length_squared() < f64::from(limit2)
            {
                return true;
            }
        }
    }
    false
}

struct Shell {
    name: String,
    tris: Vec<Tri>,
    tree: Node,
}

impl Shell {
    fn new(name: String, mesh: &Mesh) -> Self {
        let mut tris = mesh
            .triangles
            .iter()
            .map(|t| t.map(|i| mesh.points[i]))
            .collect::<Vec<_>>();
        let tree = Node::new(&mut tris, 0, |t| *t);
        Self { name, tris, tree }
    }
    fn violation(&self, other: &Self, a: &Node, b: &Node, limit2: f32) -> Option<Tri> {
        let gap = (a.lo - b.hi).max(b.lo - a.hi).max(Vec3::ZERO);
        if gap.length_squared() >= limit2 {
            return None;
        }
        if let Some(children) = &a.split
            && a.range.len() >= b.range.len()
        {
            return children
                .iter()
                .find_map(|c| self.violation(other, c, b, limit2));
        }
        if let Some(children) = &b.split {
            return children
                .iter()
                .find_map(|c| self.violation(other, a, c, limit2));
        }
        self.tris[a.range.clone()].iter().copied().find(|&x| {
            other.tris[b.range.clone()]
                .iter()
                .any(|&y| too_close(x, y, limit2))
        })
    }
}

impl Louvers {
    pub(crate) fn verify(&self, r: &Region, scene: &Scene, record: &mut Value) -> Result<()> {
        if self.clearance <= 0. {
            return Ok(());
        }
        let mut checked = 0;
        let mut shells = Vec::new();
        for (kind, enabled) in [
            ("floor", &r.floor),
            ("rim", &r.rim),
            ("seal", &r.seal),
            ("wall", &r.wall),
        ] {
            if enabled.is_some() {
                let name = format!("{}_{kind}", r.name);
                let part = &scene.parts[&name];
                shells.push(Shell::new(name, &part.mesh));
            }
        }
        for i in 0..self.count {
            let name = format!("{}_blade_{i}", r.name);
            let part = &scene.parts[&name];
            let blade = Shell::new(name, &part.mesh);
            for s in &shells {
                if let Some([a, b, c]) =
                    blade.violation(s, &blade.tree, &s.tree, self.clearance.powi(2))
                {
                    let p = part.frame.point((a + b + c) / 3.);
                    return Err(format!(
                        "E426 {} misses {:.3} mm clearance to {} near world {:?}. Increase margin, shorten span or adjust the blade profile",
                        blade.name,
                        self.clearance * 1000.,
                        s.name,
                        p.to_array()
                    ));
                }
                checked += 1;
            }
            shells.push(blade);
        }
        record["verified_mesh_pairs"] = json!(checked);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn closest_pair_can_fall_inside_two_edges() {
        let a = [Vec3::NEG_X, Vec3::X, Vec3::NEG_Z];
        let b = [Vec3::NEG_Y + Vec3::Z, Vec3::Y + Vec3::Z, Vec3::Z * 2.];
        assert!(!too_close(a, b, 0.99));
        assert!(too_close(a, b, 1.01));
        assert!(too_close(a, b.map(|p| p - Vec3::Z * 1.1), 1e-10));
    }
}
