//! Surface contact graph. AABB trees prune triangle pairs, then a separating
//! axis test handles both coplanar contact and edges piercing a face.
use crate::solve::Instance;
use glam::Vec3;
use std::collections::BTreeMap;

const EPS: f32 = 0.00005;
type Tri = [Vec3; 3];

fn contact(a: Tri, b: Tri) -> bool {
    overlaps(a, b, EPS)
}

pub(crate) fn overlaps(a: Tri, b: Tri, tolerance: f32) -> bool {
    let edges = |t: Tri| [t[1] - t[0], t[2] - t[1], t[0] - t[2]];
    let ea = edges(a);
    let eb = edges(b);
    let na = ea[0].cross(ea[1]);
    let nb = eb[0].cross(eb[1]);
    let separates = |axis: Vec3| {
        let project = |t: Tri| {
            let x = t.map(|p| axis.dot(p - a[0]));
            (x[0].min(x[1]).min(x[2]), x[0].max(x[1]).max(x[2]))
        };
        let (lo, hi) = project(a);
        let (l, h) = project(b);
        (lo - h).max(l - hi) > tolerance * axis.length()
    };
    if separates(na) || separates(nb) {
        return false;
    }
    for i in ea {
        if separates(na.cross(i)) {
            return false;
        }
        for j in eb {
            if separates(i.cross(j)) {
                return false;
            }
        }
    }
    !eb.iter().any(|e| separates(nb.cross(*e)))
}

// Closest point on a triangle, considering each Voronoi region in turn.
pub(crate) fn distance2(p: Vec3, [a, b, c]: Tri) -> f32 {
    let (ab, ac, ap, bp, cp) = (b - a, c - a, p - a, p - b, p - c);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0. && d2 <= 0. {
        return ap.length_squared();
    }
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0. && d4 <= d3 {
        return bp.length_squared();
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0. && d1 >= 0. && d3 <= 0. {
        return (ap - ab * (d1 / (d1 - d3))).length_squared();
    }
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0. && d5 <= d6 {
        return cp.length_squared();
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0. && d2 >= 0. && d6 <= 0. {
        return (ap - ac * (d2 / (d2 - d6))).length_squared();
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0. && d4 >= d3 && d5 >= d6 {
        return (bp - (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)))).length_squared();
    }
    let normal = ab.cross(ac);
    ap.dot(normal).powi(2) / normal.length_squared()
}

pub(crate) struct Node {
    pub(crate) lo: Vec3,
    pub(crate) hi: Vec3,
    pub(crate) split: Option<Box<[Node; 2]>>,
    pub(crate) range: std::ops::Range<usize>,
}
impl Node {
    pub(crate) fn new<T>(ts: &mut [T], offset: usize, points: impl Fn(&T) -> Tri + Copy) -> Self {
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        for p in ts.iter().flat_map(points) {
            lo = lo.min(p);
            hi = hi.max(p)
        }
        let range = offset..offset + ts.len();
        let split = if ts.len() <= 6 {
            None
        } else {
            let d = hi - lo;
            let k = if d.x >= d.y.max(d.z) {
                0
            } else if d.y >= d.z {
                1
            } else {
                2
            };
            let mid = ts.len() / 2;
            let axis = |t: &T| {
                let t = points(t);
                t[0][k] + t[1][k] + t[2][k]
            };
            ts.select_nth_unstable_by(mid, |a, b| axis(a).total_cmp(&axis(b)));
            let (left, right) = ts.split_at_mut(mid);
            Some(Box::new([
                Node::new(left, offset, points),
                Node::new(right, offset + mid, points),
            ]))
        };
        Self {
            lo,
            hi,
            split,
            range,
        }
    }
    pub(crate) fn nearest2<T>(
        &self,
        ts: &[T],
        p: Vec3,
        mut best: f32,
        points: impl Fn(&T) -> Tri + Copy,
    ) -> f32 {
        if let Some(children) = &self.split {
            let mut order = children
                .each_ref()
                .map(|n| (p.distance_squared(p.clamp(n.lo, n.hi)), n));
            if order[0].0 > order[1].0 {
                order.swap(0, 1);
            }
            for (bound, child) in order {
                if bound < best {
                    best = child.nearest2(ts, p, best, points);
                }
            }
        } else {
            for i in &ts[self.range.clone()] {
                best = best.min(distance2(p, points(i)));
            }
        }
        best
    }
    fn touches(&self, a: &[Tri], other: &Node, b: &[Tri]) -> bool {
        self.witness(a, other, b).is_some()
    }

    fn witness(&self, a: &[Tri], other: &Node, b: &[Tri]) -> Option<[Tri; 2]> {
        if (self.lo - other.hi).max(other.lo - self.hi).max_element() > EPS {
            return None;
        }
        if let Some(children) = &self.split
            && self.range.len() >= other.range.len()
        {
            return children.iter().find_map(|c| c.witness(a, other, b));
        }
        if let Some(children) = &other.split {
            return children
                .iter()
                .find_map(|c| c.witness(b, self, a))
                .map(|[v, u]| [u, v]);
        }
        a[self.range.clone()].iter().find_map(|&u| {
            b[other.range.clone()]
                .iter()
                .find(|&&v| contact(u, v))
                .map(|&v| [u, v])
        })
    }
}

/// Representative touching triangles for an explicit assembly-level check.
/// A contact group alone cannot say if these particular members meet.
pub(crate) fn witness(a: &Instance, b: &Instance) -> Option<[Tri; 2]> {
    let build = |p: &Instance| {
        let mut t = p
            .mesh
            .triangles
            .iter()
            .map(|t| t.map(|i| p.frame.point(p.mesh.points[i])))
            .collect::<Vec<_>>();
        let tree = Node::new(&mut t, 0, |t| *t);
        (tree, t)
    };
    let (x, u) = build(a);
    let (y, v) = build(b);
    x.witness(&u, &y, &v)
}

/// Keep the expensive per-instance BVHs only for as long as a live compiler
/// needs them. Always re-test contact pairs, including previously separate ones.
#[derive(Default)]
pub(crate) struct Trees(BTreeMap<String, Tree>);

struct Tree {
    mesh: std::sync::Weak<crate::Mesh>,
    frame: crate::Frame,
    tree: Node,
    triangles: Vec<Tri>,
}

pub fn groups(parts: &BTreeMap<String, Instance>, cache: &mut Trees) -> Vec<Vec<String>> {
    cache.0.retain(|name, _| parts.contains_key(name));
    if parts.len() == 1 {
        return vec![parts.keys().cloned().collect()];
    }
    for (name, p) in parts {
        let handle = std::sync::Arc::downgrade(&p.mesh);
        if cache.0.get(name).is_some_and(|c| {
            c.mesh.ptr_eq(&handle) && c.frame.p == p.frame.p && c.frame.q == p.frame.q
        }) {
            continue;
        }
        let mut triangles: Vec<_> = p
            .mesh
            .triangles
            .iter()
            .map(|t| t.map(|i| p.frame.point(p.mesh.points[i])))
            .collect();
        let tree = Node::new(&mut triangles, 0, |t| *t);
        cache.0.insert(
            name.clone(),
            Tree {
                mesh: handle,
                frame: p.frame,
                tree,
                triangles,
            },
        );
    }
    let mut trees = cache
        .0
        .iter()
        .map(|(name, entry)| (name, &entry.tree, &entry.triangles))
        .collect::<Vec<_>>();
    trees.sort_by(|a, b| a.1.lo.x.total_cmp(&b.1.lo.x));
    let mut labels = (0..trees.len()).collect::<Vec<_>>();
    for (i, (_, a, ta)) in trees.iter().enumerate() {
        for (j, (_, b, tb)) in trees.iter().enumerate().skip(i + 1) {
            if b.lo.x > a.hi.x + EPS {
                break;
            }
            if labels[i] != labels[j] && a.touches(ta, b, tb) {
                let (old, new) = (labels[j], labels[i]);
                for l in &mut labels {
                    if *l == old {
                        *l = new
                    }
                }
            }
        }
    }
    let mut groups = BTreeMap::<usize, Vec<String>>::new();
    for ((id, _, _), l) in trees.into_iter().zip(labels) {
        groups.entry(l).or_default().push(id.clone())
    }
    let mut result = groups.into_values().collect::<Vec<_>>();
    result.sort_by_key(|g| std::cmp::Reverse(g.len()));
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn coplanar_and_crossing() {
        let a = [Vec3::ZERO, Vec3::X, Vec3::Y];
        assert!(!contact(a, a.map(|p| p + Vec3::splat(0.7).with_z(0.))));
        assert!(contact(a, a.map(|p| p + Vec3::X)));
        assert!(contact(
            a,
            [Vec3::new(0.3, 0.2, -1.), Vec3::Z, Vec3::Z + Vec3::Y]
        ))
    }
}
