//! Constrained fairing on a connected net, before interpolation or trimming.
//! Weld *named* rail pairs only, then build one undirected adjacency graph.
//! A corner present in three sheets has one unknown and one update per pass.
use super::Grid;
use crate::{Result, geometry::require};
use glam::DVec3;
use serde::Deserialize;

#[derive(Clone, Copy, Deserialize, Debug)]
#[serde(rename_all = "snake_case")]
enum Edge {
    Front,
    Rear,
    Left,
    Right,
}

impl Edge {
    fn rail(self, grid: &[Vec<usize>], offset: usize) -> Vec<usize> {
        let w = grid[0].len();
        let h = grid.len();
        match self {
            Self::Front => grid[offset].clone(),
            Self::Rear => grid[h - 1 - offset].clone(),
            Self::Left => grid.iter().map(|r| r[offset]).collect(),
            Self::Right => grid.iter().map(|r| r[w - 1 - offset]).collect(),
        }
    }
}

#[derive(Deserialize)]
struct Link(usize, Edge, usize, Edge, #[serde(default)] bool);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Fair {
    grids: Vec<Grid>,
    #[serde(default)]
    links: Vec<Link>,
    passes: Option<usize>,
    strength: Option<f64>,
    #[serde(default)]
    pins: Vec<[usize; 3]>,
    #[serde(default)]
    weights: Vec<Vec<Vec<f64>>>,
    #[serde(default)]
    mirror: bool,
    #[serde(default)]
    bending: f64,
    #[serde(default)]
    tolerance: f64,
    tangency: Option<super::Track>,
    #[serde(default)]
    align: bool,
}

// Compress paths as the links are read. The lowest original grid index drives
// conflicting samples, independently of traversal or declaration order.
fn root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

fn refined<T: Copy>(
    g: &[Vec<T>],
    sx: usize,
    sy: usize,
    lerp: impl Fn(T, T, f64) -> T,
) -> Vec<Vec<T>> {
    let (w, h) = (g[0].len() - 1, g.len() - 1);
    (0..=h * sy)
        .map(|j| {
            (0..=w * sx)
                .map(|i| {
                    let x = i / sx;
                    let y = j / sy;
                    let row =
                        |k: usize| lerp(g[k][x], g[k][(x + 1).min(w)], (i % sx) as f64 / sx as f64);
                    lerp(row(y), row((y + 1).min(h)), (j % sy) as f64 / sy as f64)
                })
                .collect()
        })
        .collect()
}

impl Fair {
    // Uniformly subdivide only axes that participate in a link. The least
    // common span count preserves every original landmark and pin exactly.
    fn align_samples(&mut self) -> Result<()> {
        let n = self.grids.len();
        let mut axes = (0..2 * n).collect::<Vec<_>>();
        let axis = |i: usize, edge| i * 2 + usize::from(matches!(edge, Edge::Left | Edge::Right));
        for &Link(a, ae, b, be, _) in &self.links {
            require(a < n && b < n, "fair_network link references unknown grid")?;
            let (i, j) = (root(&mut axes, axis(a, ae)), root(&mut axes, axis(b, be)));
            axes[i.max(j)] = i.min(j);
        }
        let mut spans = vec![1usize; 2 * n];
        for (i, g) in self.grids.iter().enumerate() {
            let w = g.first().map_or(0, Vec::len);
            let h = g.len();
            require(
                w >= 2 && h >= 2 && g.iter().all(|r| r.len() == w),
                "fair_network needs rectangular grids before alignment",
            )?;
            if let Some(q) = self.weights.get(i) {
                require(
                    q.len() == h && q.iter().all(|r| r.len() == w),
                    "fair_network weights must match the grids before alignment",
                )?;
            }
            for (dim, count) in [w - 1, h - 1].into_iter().enumerate() {
                let j = root(&mut axes, 2 * i + dim);
                let (mut a, mut b) = (spans[j], count);
                while b != 0 {
                    (a, b) = (b, a % b);
                }
                spans[j] = spans[j] / a * count;
                require(
                    spans[j] <= 1024,
                    "fair_network common rail exceeds 1024 spans. Use compatible guide counts",
                )?;
            }
        }
        let mut total = 0;
        for (i, g) in self.grids.iter_mut().enumerate() {
            let nx = spans[axes[2 * i]];
            let ny = spans[axes[2 * i + 1]];
            let count = (nx + 1) * (ny + 1);
            total += count;
            require(
                count <= 150000 && total <= 300000,
                "fair_network rail alignment exceeds the point limit",
            )?;
            let sx = nx / (g[0].len() - 1);
            let sy = ny / (g.len() - 1);
            if sx == 1 && sy == 1 {
                continue;
            }
            for [sheet, y, x] in &mut self.pins {
                if *sheet == i {
                    require(
                        *y < g.len() && *x < g[0].len(),
                        "fair_network pin outside source grid",
                    )?;
                    *x *= sx;
                    *y *= sy;
                }
            }
            *g = refined(g, sx, sy, |a, b, t| a.lerp(b, t as f32));
            if let Some(q) = self.weights.get_mut(i) {
                *q = refined(q, sx, sy, |a, b, t| a * (1. - t) + b * t);
            }
        }
        Ok(())
    }

    // Place the first free rows on the same secant through each shared
    // vertex. Keep the two original chord lengths independent. Reserve the
    // first sample at an extraordinary corner and fade through the next few
    // stations, preventing one link from overriding another at a triple point.
    fn align_tangents(
        &self,
        ids: &[Vec<Vec<usize>>],
        points: &mut [DVec3],
        weights: &[f64],
        reaches: &[f32],
    ) -> Result<()> {
        let mut moves = Vec::new();
        let mut reserved = vec![false; points.len()];
        for &Link(a, ae, _, _, _) in &self.links {
            for j in ae.rail(&ids[a], 0) {
                reserved[j] = true;
            }
        }
        for (&Link(a, ae, b, be, reverse), &fraction) in self.links.iter().zip(reaches) {
            if fraction == 0. {
                continue;
            }
            let center = ae.rail(&ids[a], 0);
            let left = ae.rail(&ids[a], 1);
            let mut right = be.rail(&ids[b], 1);
            if reverse {
                right.reverse();
            }
            let end = center.len() - 1;
            let ramp = (end as f32 * 0.15).clamp(1., 8.);
            for k in 1..end {
                let (l, c, r) = (left[k], center[k], right[k]);
                if reserved[l] || reserved[r] || weights[l] == 0. || weights[r] == 0. {
                    continue;
                }
                let edge = (k.min(end - k) as f32 - 1.) / ramp;
                let gain = (1. - super::fade(edge)) as f64 * weights[l].min(weights[r]);
                if gain <= 0. {
                    continue;
                }
                let (p, q, s) = (points[l], points[c], points[r]);
                let tangent = (s - p).normalize_or_zero();
                let (u, v) = (q - p, s - q);
                if tangent.dot(u) <= 0. || tangent.dot(v) <= 0. {
                    return Err(format!(
                        "E205 fair_network inward chord at {a}.{ae:?} sample {k}. Check the paired direction or soften this transition"
                    ));
                }
                let length = fraction as f64;
                moves.push((l, p.lerp(q - tangent * (u.length() * length), gain)));
                moves.push((r, s.lerp(q + tangent * (v.length() * length), gain)));
            }
        }
        for (i, p) in moves {
            require(
                !reserved[i],
                "fair_network overlapping tangent constraints. Add a free row between the linked rails",
            )?;
            reserved[i] = true;
            points[i] = p;
        }
        Ok(())
    }

    pub(crate) fn solve(mut self) -> Result<Vec<Grid>> {
        let passes = self.passes.unwrap_or(30);
        let strength = self.strength.unwrap_or(0.56);
        require(
            (1..=64).contains(&self.grids.len()) && self.links.len() <= 128,
            "fair_network needs 1..64 grids and up to 128 rail links",
        )?;
        require(
            (1..=256).contains(&passes)
                && strength > 0.
                && strength <= 1.
                && (0.0..=1.0).contains(&self.bending)
                && self.tolerance.is_finite()
                && self.tolerance >= 0.,
            "fair_network needs passes 1..256, strength in (0,1], bending in [0,1] and tolerance >= 0",
        )?;
        require(
            self.weights.is_empty() || self.weights.len() == self.grids.len(),
            "fair_network weights must match the grids",
        )?;
        if self.align {
            self.align_samples()?;
        }
        let mut points = Vec::new();
        let mut ids = Vec::new();
        let mut weights = Vec::new();
        for (i, g) in self.grids.iter().enumerate() {
            let w = g.first().map_or(0, Vec::len);
            let h = g.len();
            if h < 2
                || w < 2
                || w > 150_000 / h
                || g.iter().any(|row| row.len() != w)
                || g.iter().flatten().any(|p| !p.is_finite())
            {
                return Err(format!(
                    "E205 fair_network grid {i} needs a finite rectangular 2x2..150000 point net"
                ));
            }
            if let Some(a) = self.weights.get(i) {
                if a.len() != h
                    || a.iter().any(|r| r.len() != w)
                    || !a.iter().flatten().all(|v| (0.0..=1.0).contains(v))
                {
                    return Err(format!(
                        "E205 fair_network weights[{i}] must be {h} rows of {w} values in [0,1]"
                    ));
                }
                weights.extend(a.iter().flatten().copied());
            } else {
                weights.resize(weights.len() + w * h, 1.);
            }
            ids.push(
                (0..h)
                    .map(|k| {
                        let start = points.len() + k * w;
                        (start..start + w).collect::<Vec<_>>()
                    })
                    .collect::<Vec<_>>(),
            );
            points.extend(g.iter().flatten().map(|p| p.as_dvec3()));
            require(
                points.len() <= 300_000 && points.len() * passes <= 32_000_000,
                "fair_network exceeds 300000 points or 32M point passes",
            )?;
        }
        let n = points.len();
        let mut parent = (0..n).collect::<Vec<_>>();
        let mut linked = vec![[false; 4]; ids.len()];
        for &Link(a, ae, b, be, reverse) in &self.links {
            for (i, side) in [(a, ae), (b, be)] {
                let edge = &mut linked
                    .get_mut(i)
                    .ok_or("E205 fair_network link references unknown grid")?[side as usize];
                if *edge {
                    return Err(format!(
                        "E205 fair_network grid {i} edge {side:?} already linked"
                    ));
                }
                *edge = true;
            }
            let left = ae.rail(&ids[a], 0);
            let mut right = be.rail(&ids[b], 0);
            if reverse {
                right.reverse();
            }
            if left.len() != right.len() {
                return Err(format!(
                    "E205 fair_network {a}.{ae:?} has {} points and {b}.{be:?} has {}. Use align=true or sample both rails at the same stations",
                    left.len(),
                    right.len()
                ));
            }
            for (u, v) in left.into_iter().zip(right) {
                let (i, j) = (root(&mut parent, u), root(&mut parent, v));
                parent[i.max(j)] = i.min(j);
            }
        }
        for g in &mut ids {
            for i in g.iter_mut().flatten() {
                *i = root(&mut parent, *i);
            }
        }
        for (i, w) in weights.clone().into_iter().enumerate() {
            let j = parent[i];
            weights[j] = weights[j].min(w);
        }
        let mut adjacent = vec![Vec::<usize>::new(); n];
        let mut mirror = vec![None; n];
        for (g, linked) in ids.iter().zip(linked) {
            for side in [Edge::Front, Edge::Rear, Edge::Left, Edge::Right] {
                if linked[side as usize] {
                    continue;
                }
                let boundary = side.rail(g, 0);
                if self.mirror && boundary.iter().all(|&i| points[i].x.abs() <= 1e-8) {
                    for (i, j) in boundary.into_iter().zip(side.rail(g, 1)) {
                        mirror[i] = Some(j);
                    }
                } else {
                    for i in boundary {
                        weights[i] = 0.;
                    }
                }
            }
            let mut connect = |a: usize, b: usize| -> Result<()> {
                require(
                    a != b,
                    "fair_network link collapses a cell. Check rail direction",
                )?;
                adjacent[a].push(b);
                adjacent[b].push(a);
                Ok(())
            };
            for (y, r) in g.iter().enumerate() {
                for (x, &k) in r.iter().enumerate() {
                    if x > 0 {
                        connect(k, r[x - 1])?;
                    }
                    if y > 0 {
                        connect(k, g[y - 1][x])?;
                    }
                }
            }
        }
        for &[i, y, x] in &self.pins {
            let &j = ids
                .get(i)
                .and_then(|g| g.get(y))
                .and_then(|r| r.get(x))
                .ok_or("E205 fair_network pin expects an in-bounds [grid,row,column]")?;
            weights[j] = 0.;
        }
        for row in &mut adjacent {
            row.sort_unstable();
            row.dedup();
        }
        let active = (0..n).filter(|&i| parent[i] == i).collect::<Vec<_>>();
        // L = I - D^-1 A. A mirrored neighbour contributes the missing
        // cross-boundary chord. The optional fourth-order term L^2 descends
        // the degree-weighted bending energy and preserves linear ramps.
        let laplacian = |i: usize, field: &[DVec3]| {
            let row = &adjacent[i];
            let mut sum = row.iter().map(|&j| field[j]).sum::<DVec3>();
            let mut degree = row.len();
            if let Some(j) = mirror[i] {
                sum += field[j] * DVec3::new(-1., 1., 1.);
                degree += 1;
            }
            field[i] - sum / degree as f64
        };
        let mut lap = vec![DVec3::ZERO; n];
        for _ in 0..passes {
            for &i in &active {
                lap[i] = laplacian(i, &points);
            }
            let mut peak = 0f64;
            for &i in &active {
                if weights[i] == 0. {
                    continue;
                }
                let mut direction = lap[i];
                if self.bending > 0. {
                    direction = direction.lerp(laplacian(i, &lap) * 0.5, self.bending);
                }
                if mirror[i].is_some() {
                    direction.x = 0.;
                }
                let delta = direction * (strength * weights[i]);
                peak = peak.max(delta.length_squared());
                points[i] -= delta;
            }
            if peak <= self.tolerance * self.tolerance {
                break;
            }
        }
        if let Some(t) = &self.tangency {
            let reaches = match t {
                super::Track::Constant(v) => vec![*v; self.links.len()],
                super::Track::Keys(v) => v.clone(),
            };
            require(
                !self.links.is_empty()
                    && reaches.len() == self.links.len()
                    && reaches.iter().all(|v| (0.0..=1.0).contains(v)),
                "fair_network tangency expects one [0,1] fraction or one per link",
            )?;
            self.align_tangents(&ids, &mut points, &weights, &reaches)?;
        }
        for (grid, indices) in self.grids.iter_mut().zip(ids) {
            for (point, i) in grid.iter_mut().flatten().zip(indices.into_iter().flatten()) {
                *point = points[i].as_vec3();
                require(
                    point.is_finite(),
                    "fair_network overflow. Check cage coordinates",
                )?;
            }
        }
        Ok(self.grids)
    }
}

// JSON can select a solved sheet in a rows slot. Deserialize ordinary array
// rows directly to preserve the existing fast path for dense sampled panels.
pub(crate) fn rows<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Grid, D::Error> {
    use serde::de::{Error, MapAccess, SeqAccess, Visitor, value::MapAccessDeserializer};
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Selection {
        fair_network: Fair,
        sheet: usize,
    }
    struct Rows;
    impl<'de> Visitor<'de> for Rows {
        type Value = Grid;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a rectangular control grid or fair_network and sheet")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> std::result::Result<Grid, A::Error> {
            let mut rows = Vec::with_capacity(seq.size_hint().unwrap_or_default().min(150_000));
            while let Some(row) = seq.next_element()? {
                rows.push(row);
            }
            Ok(rows)
        }
        fn visit_map<A: MapAccess<'de>>(self, map: A) -> std::result::Result<Grid, A::Error> {
            let request = Selection::deserialize(MapAccessDeserializer::new(map))?;
            let mut grids = request.fair_network.solve().map_err(A::Error::custom)?;
            if request.sheet >= grids.len() {
                return Err(A::Error::custom(
                    "fair_network sheet index outside grid list",
                ));
            }
            Ok(grids.swap_remove(request.sheet))
        }
    }
    d.deserialize_any(Rows)
}

pub(super) fn optional_rows<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<Grid>, D::Error> {
    #[derive(Deserialize)]
    struct Rows(#[serde(deserialize_with = "rows")] Grid);
    Ok(Option::<Rows>::deserialize(d)?.map(|v| v.0))
}
