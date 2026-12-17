//! Surface nets establish connectivity. Recover sub-cell location and
//! shading from the generating solids, independently of grid orientation.
use super::{Facet, Mesh, Node, Operation, Shape, Vec3};
use rayon::prelude::*;

#[derive(Clone, Copy)]
struct Sample {
    distance: f32,
    gradient: Vec3,
    normal: Vec3,
}

impl Sample {
    fn invert(self) -> Self {
        Self {
            distance: -self.distance,
            gradient: -self.gradient,
            normal: -self.normal,
        }
    }

    fn minimum(self, other: Self, k: f32) -> Self {
        let (a, b) = if self.distance <= other.distance {
            (self, other)
        } else {
            (other, self)
        };
        let delta = b.distance - a.distance;
        if delta >= k {
            return a;
        }
        let t = 0.5 * (1. - delta / k);
        Self {
            distance: a.distance - k * t * t,
            gradient: a.gradient.lerp(b.gradient, t),
            normal: a.normal.lerp(b.normal, t),
        }
    }
}

fn nearest(node: &Node, facets: &[Facet], p: Vec3, best: &mut (f32, usize)) {
    if let Some(children) = &node.split {
        let mut order = children
            .each_ref()
            .map(|n| (p.distance_squared(p.clamp(n.lo, n.hi)), n));
        if order[0].0 > order[1].0 {
            order.swap(0, 1)
        }
        for (bound, child) in order {
            if bound < best.0 {
                nearest(child, facets, p, best);
            }
        }
    } else {
        for i in node.range.clone() {
            let d = crate::contact::distance2(p, facets[i].points);
            if d < best.0 {
                *best = (d, i);
            }
        }
    }
}

impl Facet {
    fn sample(&self, p: Vec3, inside: impl FnOnce() -> bool) -> Sample {
        // Evaluate barycentrics in double precision for long, narrow caps.
        let [a, b, c] = self.points.map(|v| v.as_dvec3());
        let e = b - a;
        let f = c - a;
        let cross = e.cross(f);
        let norm = cross.normalize().as_vec3();
        let delta = p.as_dvec3() - a;
        let u = delta.cross(f).dot(cross) / cross.length_squared();
        let v = e.cross(delta).dot(cross) / cross.length_squared();
        let mut weights = [1. - u - v, u, v];
        let mut point = a + u * e + v * f;
        let on_edge = weights.iter().any(|&w| w < 0.);
        if on_edge {
            let mut best = f64::INFINITY;
            let vs = [a, b, c];
            for i in 0..3 {
                let j = (i + 1) % 3;
                let edge = vs[j] - vs[i];
                let t = ((p.as_dvec3() - vs[i]).dot(edge) / edge.length_squared()).clamp(0., 1.);
                let q = vs[i] + t * edge;
                let d = q.distance_squared(p.as_dvec3());
                if d < best {
                    best = d;
                    point = q;
                    weights = [0.; 3];
                    weights[i] = 1. - t;
                    weights[j] = t;
                }
            }
        }
        let smooth = (self.normals[0] * weights[0] as f32
            + self.normals[1] * weights[1] as f32
            + self.normals[2] * weights[2] as f32)
            .try_normalize()
            .unwrap_or(norm);
        let d = (p.as_dvec3() - point).as_vec3();
        // An edge's nearest triangle can be tangent to the displacement.
        // Its face normal alone cannot determine inside/outside.
        let sign = if !on_edge {
            d.dot(norm).signum()
        } else if inside() {
            -1.
        } else {
            1.
        };
        let gradient = if on_edge {
            d.try_normalize().map_or(norm, |n| n * sign)
        } else {
            norm
        };
        Sample {
            distance: d.length() * sign,
            gradient,
            normal: smooth,
        }
    }
}

impl Shape {
    fn probe(&self, p: Vec3, limit: f32) -> Option<Sample> {
        match self {
            Self::Taper(t) => {
                let (distance, offset) = t.sample(p);
                let gradient = offset.normalize_or_zero();
                Some(Sample {
                    distance,
                    gradient,
                    normal: gradient,
                })
            }
            Self::Capsule(a, b, r) => {
                let ab = *b - *a;
                let t =
                    ((p - *a).dot(ab) / ab.length_squared().max(f32::MIN_POSITIVE)).clamp(0., 1.);
                let d = p - *a - t * ab;
                let n = d.normalize_or_zero();
                Some(Sample {
                    distance: d.length() - *r,
                    gradient: n,
                    normal: n,
                })
            }
            Self::Solid(tree, facets) => {
                if p.distance_squared(p.clamp(tree.lo, tree.hi)) >= limit * limit {
                    return None;
                }
                let mut best = (limit * limit, usize::MAX);
                nearest(tree, facets, p, &mut best);
                facets.get(best.1).map(|f| {
                    f.sample(p, || {
                        if !p.cmpge(tree.lo).all() || !p.cmple(tree.hi).all() {
                            return false;
                        }
                        let mut hits = Vec::new();
                        tree.crossings(facets, p, &mut hits);
                        hits.iter().filter(|&&x| x > p.x).count() % 2 == 1
                    })
                })
            }
        }
    }
}

struct Field<'a> {
    shapes: &'a [Shape],
    op: Operation,
    radius: f32,
    pitch: f32,
}

impl Field<'_> {
    fn evaluate(&self, p: Vec3) -> Option<Sample> {
        let mut combined = None::<Sample>;
        let mut closest = None::<Sample>;
        let k = self.radius;
        for (i, s) in self.shapes.iter().enumerate() {
            let Some(b) = s.probe(p, 2. * self.pitch + k) else {
                continue;
            };
            if closest.is_none_or(|a| b.distance < a.distance) {
                closest = Some(b);
            }
            let b = if i > 0 && matches!(self.op, Operation::Subtract) {
                b.invert()
            } else {
                b
            };
            combined = Some(match (combined, self.op) {
                (None, _) => b,
                (Some(a), Operation::Union) => a.minimum(b, k),
                (Some(a), _) => a.invert().minimum(b.invert(), k).invert(),
            });
        }
        let mut field = combined?;
        let hard = closest?;
        // A tangent sphere outside both solids must stay empty. The usual
        // polynomial smooth minimum alone adds k/4 even to coincident planes.
        // Probe the available clearance along the supporting face normal.
        if matches!(self.op, Operation::Union)
            && matches!(self.shapes.first(), Some(Shape::Solid(..)))
            && field.distance < hard.distance
            && k + field.distance > 0.
        {
            let center = p + k * hard.gradient;
            let mut r2 = (hard.distance + k).powi(2);
            for shape in self.shapes {
                if let Shape::Solid(node, t) = shape
                    && center.distance_squared(center.clamp(node.lo, node.hi)) < r2
                {
                    r2 = node.nearest2(t, center, r2, |f| f.points);
                }
            }
            let bound = r2.sqrt() - k;
            if bound > field.distance {
                let strength =
                    ((bound - field.distance) / (hard.distance - field.distance)).clamp(0., 1.);
                field.distance = bound;
                field.gradient = field.gradient.lerp(hard.gradient, strength);
                field.normal = field.normal.lerp(hard.normal, strength);
            }
        }
        Some(field)
    }
}

pub(super) fn refine(mesh: &mut Mesh, shapes: &[Shape], op: Operation, radius: f32, pitch: f32) {
    let field = Field {
        shapes,
        op,
        radius,
        pitch,
    };
    let targets: Vec<_> = mesh
        .points
        .par_iter()
        .map(|&p| {
            let Some(s) = field.evaluate(p) else {
                return (p, Vec3::ZERO);
            };
            if !s.distance.is_finite()
                || s.distance.abs() > 0.8 * pitch + radius * 0.25
                || s.gradient.length_squared() < 0.20
            {
                return (p, Vec3::ZERO);
            }
            let step = -s.distance * s.gradient / s.gradient.length_squared();
            let q = p + step.clamp_length_max(0.45 * pitch + radius * 0.25);
            (q, s.normal.normalize_or_zero())
        })
        .collect();
    apply_targets(mesh, targets);
}

pub(crate) fn apply_targets(mesh: &mut Mesh, mut targets: Vec<(Vec3, Vec3)>) {
    // Avoid snapping the crest of a poorly resolved fillet to one of two
    // competing faces. Keep the low-pass contour across sharp turns.
    let mut turns = vec![0.0f32; targets.len()];
    for &[a, b, c] in &mesh.triangles {
        for (i, j) in [(a, b), (b, c), (c, a)] {
            let d = targets[i].1.distance_squared(targets[j].1);
            turns[i] = turns[i].max(d);
            turns[j] = turns[j].max(d);
        }
    }
    for ((t, &p), turn) in targets.iter_mut().zip(&mesh.points).zip(turns) {
        let w = ((turn.sqrt() - 0.40) / 0.55).clamp(0., 1.);
        t.0 = t.0.lerp(p, w * w * (3. - 2. * w));
    }
    // Reject displacements where the old triangle would fold or collapse.
    for pass in 0..4 {
        let mut safe = true;
        for &tri in &mesh.triangles {
            let [a, b, c] = tri.map(|i| mesh.points[i]);
            let [x, y, z] = tri.map(|i| targets[i].0);
            let before = (b - a).cross(c - a);
            if before.dot((y - x).cross(z - x)) < 0.22 * before.length_squared() {
                safe = false;
                for i in tri {
                    targets[i] = (mesh.points[i], Vec3::ZERO);
                }
            }
        }
        if safe {
            break;
        }
        if pass == 3 {
            return;
        }
    }
    mesh.implicit_normals = Vec::with_capacity(targets.len());
    for (p, (q, n)) in mesh.points.iter_mut().zip(targets) {
        *p = q;
        mesh.implicit_normals.push(n);
    }
}
