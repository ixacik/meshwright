//! LOD for linear polygon lofts. Keep whole columns and rings for a welded
//! closed solid. Start on the seam and never remove the top or bottom row.
//! Test source points against the actual diagonal selected by skin().
use super::{Sections, Vec3};
use crate::contact::distance2;
use std::collections::BTreeSet;

fn edge_distance(p: Vec3, a: Vec3, b: Vec3) -> f32 {
    let v = b - a;
    let t = (p - a).dot(v) / v.length_squared();
    p.distance_squared(a + t.clamp(0., 1.) * v)
}

impl Sections {
    pub(super) fn reduced(&self, error: f32) -> Option<Self> {
        let w = self.rows[0].len();
        let h = self.keys.len();
        let at = |i: usize, j: usize| {
            let p = self.rows[j][i % w];
            Vec3::new(p.x, self.keys[j], p.y)
        };
        let mut cols: BTreeSet<_> = (0..=4).map(|i| i * w / 4).collect();
        let mut rows = BTreeSet::from([0, h - 1]);
        // If a pathological grid still fails after 32 rounds retain the
        // complete input. No partial approximation can escape this loop.
        for _ in 0..32 {
            if cols.len() == w + 1 && rows.len() == h {
                return None;
            }
            let us: Vec<_> = cols.iter().copied().collect();
            let vs: Vec<_> = rows.iter().copied().collect();
            for y in vs.windows(2) {
                let (j, l) = (y[0], y[1]);
                for x in us.windows(2) {
                    let (i, k) = (x[0], x[1]);
                    if k == i + 1 && l == j + 1 {
                        continue;
                    }
                    let (a, b, c, d) = (at(i, j), at(k, j), at(k, l), at(i, l));
                    let faces = if a.distance_squared(c) > b.distance_squared(d) {
                        [[a, b, d], [b, c, d]]
                    } else {
                        [[a, b, c], [a, c, d]]
                    };
                    // A tiny taper may be nearly straight yet create a very
                    // long triangle above the last detailed ring. Leave
                    // headroom for later normal smoothing or subdivision.
                    if faces.iter().any(|&[a, b, c]| {
                        let longest = a
                            .distance_squared(b)
                            .max(b.distance_squared(c))
                            .max(c.distance_squared(a));
                        longest > crate::mesh::THIN_LIMIT * 0.5 * (b - a).cross(c - a).length()
                    }) {
                        cols.insert((i + k) / 2);
                        rows.insert((j + l) / 2);
                        continue;
                    }
                    let mut worst = error * error;
                    let mut mark = None;
                    for v in j..=l {
                        for u in i..=k {
                            if (u == i || u == k) && (v == j || v == l) {
                                continue;
                            }
                            let p = at(u, v);
                            // Test boundary points against the boundary itself.
                            // This also keeps end-cap outlines within tolerance.
                            let e = if v == j {
                                edge_distance(p, a, b)
                            } else if v == l {
                                edge_distance(p, d, c)
                            } else if u == i {
                                edge_distance(p, a, d)
                            } else if u == k {
                                edge_distance(p, b, c)
                            } else {
                                distance2(p, faces[0]).min(distance2(p, faces[1]))
                            };
                            if !e.is_finite() {
                                return None;
                            }
                            if e > worst {
                                worst = e;
                                mark = Some((u, v));
                            }
                        }
                    }
                    if let Some((u, v)) = mark {
                        cols.insert(u);
                        rows.insert(v);
                    }
                }
            }
            if cols.len() == us.len() && rows.len() == vs.len() {
                return Some(Self {
                    keys: vs.iter().map(|&j| self.keys[j]).collect(),
                    rows: vs
                        .iter()
                        .map(|&j| {
                            us[..us.len() - 1]
                                .iter()
                                .map(|&i| self.rows[j][i])
                                .collect()
                        })
                        .collect(),
                    rounded: None,
                    columns: Default::default(),
                    weights: vec![],
                    grain: self.grain,
                });
            }
        }
        None
    }
}
