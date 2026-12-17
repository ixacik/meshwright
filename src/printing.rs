//! Conformal transfer. Clip in the projector frame, carrying the original
//! positions and split normals. Only this patch pays for the dense ink tile.
use crate::{Mesh, Result, geometry::require};
use glam::{Vec2, Vec3};
use serde::Deserialize;

#[derive(Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Print {
    pub(crate) host: String,
    at: Vec3,
    pub(crate) normal: Vec3,
    span: Vec2,
    right: Option<Vec3>,
    reach: Option<f32>,
    lift: Option<f32>,
}

#[derive(Clone, Copy)]
struct Vertex {
    local: Vec3,
    normal: Vec3,
}
fn clip(poly: &[Vertex], axis: usize, sign: f32, bound: f32) -> Vec<Vertex> {
    let mut out = Vec::new();
    for (&a, &b) in poly.iter().zip(poly.iter().cycle().skip(1)) {
        let da = bound - sign * a.local[axis];
        let db = bound - sign * b.local[axis];
        if da >= 0. {
            out.push(a);
        }
        if (da > 0. && db < 0.) || (da < 0. && db > 0.) {
            let t = da / (da - db);
            out.push(Vertex {
                local: a.local.lerp(b.local, t),
                normal: a.normal.lerp(b.normal, t),
            });
        }
    }
    out
}

impl Print {
    pub(crate) fn build(&self, host: &Mesh) -> Result<Mesh> {
        let default_right = if self.normal.normalize_or_zero().x.abs() > 0.999 {
            Vec3::Z
        } else {
            Vec3::X
        };
        let [x, y, z] = crate::seating::axes(self.normal, self.right.unwrap_or(default_right))?;
        let reach = self.reach.unwrap_or(self.span.min_element() * 0.5);
        let lift = self.lift.unwrap_or(0.000025);
        require(
            self.span.min_element() > 0. && reach > 0. && lift > 0. && lift <= 0.001,
            "print_on requires positive span, reach and lift up to 1mm",
        )?;
        let extent = Vec3::new(self.span.x * 0.5, reach, self.span.y * 0.5);
        let mut mesh = Mesh::default();
        for (tri, n) in host.triangles.iter().zip(&host.normals) {
            let p = tri.map(|k| host.points[k] - self.at);
            if (p[1] - p[0]).cross(p[2] - p[0]).dot(y) <= 0. {
                continue;
            }
            let q = p.map(|v| Vec3::new(v.dot(x), v.dot(y), v.dot(z)));
            if q[0].min(q[1]).min(q[2]).cmpgt(extent).any()
                || q[0].max(q[1]).max(q[2]).cmplt(-extent).any()
            {
                continue;
            }
            let mut poly: Vec<_> = (0..3)
                .map(|i| Vertex {
                    local: q[i],
                    normal: n[i],
                })
                .collect();
            for a in 0..3 {
                for sign in [-1., 1.] {
                    poly = clip(&poly, a, sign, extent[a]);
                }
            }
            for i in 2..poly.len() {
                let verts = [poly[0], poly[i - 1], poly[i]];
                let uv = verts.map(|v| Vec2::new(v.local.x, v.local.z) / self.span + 0.5);
                if (uv[1] - uv[0]).perp_dot(uv[2] - uv[0]).abs() < 1e-10 {
                    continue;
                }
                let start = mesh.points.len();
                mesh.points.extend(
                    verts.map(|v| self.at + x * v.local.x + y * (v.local.y + lift) + z * v.local.z),
                );
                mesh.face([start, start + 1, start + 2], uv);
                mesh.normals
                    .push(verts.map(|v| v.normal.try_normalize().unwrap_or(y)));
                mesh.charts.push(0);
                mesh.wrapped.push(uv);
                require(
                    mesh.triangles.len() <= 250000,
                    "print_on exceeds 250k triangles. Reduce span or reach",
                )?;
            }
        }
        require(
            !mesh.triangles.is_empty(),
            "print_on missed host. Check local at, normal and reach",
        )?;
        Ok(mesh)
    }
}
