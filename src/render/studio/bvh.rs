//! Flat stackless BVH. Split by the surface area of the two child boxes so a
//! thousand small keys beside a single wide panel stay cheap to intersect.
use glam::Vec3;

pub(super) struct Triangle {
    pub a: Vec3,
    pub e: Vec3,
    pub f: Vec3,
    pub part: usize,
    pub face: usize,
}

#[derive(Copy, Clone)]
pub(super) struct Bounds {
    pub lo: Vec3,
    pub hi: Vec3,
}

impl Bounds {
    const EMPTY: Self = Self {
        lo: Vec3::splat(f32::INFINITY),
        hi: Vec3::splat(f32::NEG_INFINITY),
    };

    fn merge(self, b: Self) -> Self {
        Self {
            lo: self.lo.min(b.lo),
            hi: self.hi.max(b.hi),
        }
    }

    fn area(self) -> f32 {
        let d = self.hi - self.lo;
        d.x * d.y + d.y * d.z + d.z * d.x
    }

    fn intersects(self, p: Vec3, inv: Vec3, limit: f32) -> bool {
        let a = (self.lo - p) * inv;
        let b = (self.hi - p) * inv;
        a.min(b).max_element().max(0.) <= a.max(b).min_element().min(limit)
    }
}

impl Triangle {
    fn bounds(&self) -> Bounds {
        Bounds {
            lo: self.a + self.e.min(self.f).min(Vec3::ZERO),
            hi: self.a + self.e.max(self.f).max(Vec3::ZERO),
        }
    }
}

struct Node {
    bounds: Bounds,
    skip: usize,
    faces: std::ops::Range<usize>,
}

pub(super) struct Bvh {
    triangles: Vec<Triangle>,
    nodes: Vec<Node>,
}

pub(super) struct Hit<'a> {
    pub triangle: &'a Triangle,
    pub distance: f32,
    pub weights: Vec3,
    pub back: bool,
}

impl Bvh {
    pub fn new(mut triangles: Vec<Triangle>) -> Self {
        let mut nodes = Vec::new();
        split(&mut triangles, &mut nodes, 0, 0);
        Self { triangles, nodes }
    }

    pub fn bounds(&self) -> Bounds {
        self.nodes[0].bounds
    }

    /// The callback decides sidedness, alpha masks and glass visibility.
    /// Shadow rays can stop at the first accepted surface.
    #[inline]
    pub fn trace<const ANY: bool>(
        &self,
        origin: Vec3,
        dir: Vec3,
        mut limit: f32,
        accepts: impl Fn(&Hit<'_>) -> bool,
    ) -> Option<Hit<'_>> {
        let inv = dir.recip().clamp(Vec3::splat(-1e30), Vec3::splat(1e30));
        let mut j = 0;
        let mut closest = None;
        while j < self.nodes.len() {
            let node = &self.nodes[j];
            if !node.bounds.intersects(origin, inv, limit) {
                j = node.skip;
                continue;
            }
            j += 1;
            for t in &self.triangles[node.faces.clone()] {
                let h = dir.cross(t.f);
                let det = t.e.dot(h);
                if det == 0. {
                    continue;
                }
                let delta = origin - t.a;
                let x = delta.dot(h) / det;
                if !(0. ..=1.).contains(&x) {
                    continue;
                }
                let k = delta.cross(t.e);
                let y = dir.dot(k) / det;
                if y < 0. || x + y > 1. {
                    continue;
                }
                let z = t.f.dot(k) / det;
                if z > 0. && z < limit {
                    let hit = Hit {
                        triangle: t,
                        distance: z,
                        weights: Vec3::new(1. - x - y, x, y),
                        back: det < 0.,
                    };
                    if accepts(&hit) {
                        if ANY {
                            return Some(hit);
                        }
                        closest = Some(hit);
                        limit = z;
                    }
                }
            }
        }
        closest
    }
}

fn split(tris: &mut [Triangle], nodes: &mut Vec<Node>, start: usize, depth: usize) {
    let bounds = tris
        .iter()
        .map(Triangle::bounds)
        .fold(Bounds::EMPTY, Bounds::merge);
    let id = nodes.len();
    let n = tris.len();
    nodes.push(Node {
        bounds,
        faces: start..start + n,
        skip: id + 1,
    });
    if n <= 5 {
        return;
    }
    let extent = bounds.hi - bounds.lo;
    let axis = if extent.x >= extent.y.max(extent.z) {
        0
    } else if extent.y >= extent.z {
        1
    } else {
        2
    };
    let center = |t: &Triangle| t.a[axis] + (t.e[axis] + t.f[axis]) / 3.;
    let bin =
        |t: &Triangle| (((center(t) - bounds.lo[axis]) * 12. / extent[axis]) as usize).min(11);
    let mut bins = [(Bounds::EMPTY, 0); 12];
    for t in tris.iter() {
        let (b, count) = &mut bins[bin(t)];
        *b = b.merge(t.bounds());
        *count += 1;
    }
    let mut right = [Bounds::EMPTY; 12];
    for i in (0..11).rev() {
        right[i] = right[i + 1].merge(bins[i + 1].0);
    }
    let (mut best, mut cut) = (f32::INFINITY, 0);
    let (mut left, mut count) = (Bounds::EMPTY, 0);
    for (i, (b, m)) in bins.into_iter().enumerate() {
        left = left.merge(b);
        count += m;
        if count > 0 && count < n {
            let cost = left.area() * count as f32 + right[i].area() * (n - count) as f32;
            if cost < best {
                best = cost;
                cut = i;
            }
        }
    }
    let mut mid = 0;
    if best.is_finite() && depth < 32 {
        for i in 0..n {
            if bin(&tris[i]) <= cut {
                tris.swap(i, mid);
                mid += 1;
            }
        }
    }
    if mid == 0 || mid == n {
        mid = n / 2;
        tris.select_nth_unstable_by(mid, |a, b| center(a).total_cmp(&center(b)));
    }
    let (left, right) = tris.split_at_mut(mid);
    split(left, nodes, start, depth + 1);
    split(right, nodes, start + mid, depth + 1);
    nodes[id].faces.end = start;
    nodes[id].skip = nodes.len();
}
