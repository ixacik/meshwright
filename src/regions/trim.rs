//! Constrained triangulation in design space. The regular lattice is kept
//! outside each collar, including the original patch boundary stations.
use super::{Grid, Region};
use crate::{
    Result,
    geometry::require,
    openings::{Surface, refine},
};
use glam::Vec2;
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BinaryHeap, HashMap},
};

pub(crate) fn orient(a: Vec2, b: Vec2, c: Vec2) -> f64 {
    let a = a.as_dvec2();
    (b.as_dvec2() - a).perp_dot(c.as_dvec2() - a)
}

pub(crate) fn crosses(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> bool {
    a.min(b).cmple(c.max(d)).all()
        && c.min(d).cmple(a.max(b)).all()
        && orient(a, b, c) * orient(a, b, d) <= 0.
        && orient(c, d, a) * orient(c, d, b) <= 0.
}

pub(super) fn check(p: &[Vec2]) -> Result<()> {
    for (i, &a) in p.iter().enumerate() {
        let b = p[(i + 1) % p.len()];
        require(
            a.is_finite()
                && a.min_element() > 0.
                && a.max_element() < 1.
                && a.distance_squared(b) > 1e-12,
            "outline needs distinct vertices strictly inside the patch",
        )?;
        for j in i + 2..p.len() {
            if i == 0 && j + 1 == p.len() {
                continue;
            }
            if crosses(a, b, p[j], p[(j + 1) % p.len()]) {
                return Err(format!(
                    "E200 self-intersection at outline segments {i} and {j}. Separate knots or reduce the inset"
                ));
            }
        }
    }
    Ok(())
}

// Ear clipping on a simple polygon, allowing a repeated bridge edge.
// Prefer short diagonals to avoid peeling a fan from one edge. Delaunay flips
// and edge bisection follow once the constrained edges have been fixed.
fn triangulate(out: &mut Surface, ids: &[usize], density: Vec2) -> Result<()> {
    triangulate_planar(out, ids, density, 1e-6)
}

pub(crate) fn triangulate_planar(
    out: &mut Surface,
    ids: &[usize],
    density: Vec2,
    tolerance: f64,
) -> Result<()> {
    let n = ids.len();
    let mut prev: Vec<usize> = (0..n).map(|i| (i + n - 1) % n).collect();
    let mut next: Vec<usize> = (0..n).map(|i| (i + 1) % n).collect();
    let mut candidates = BinaryHeap::new();
    let mut active = vec![true; n];
    let start = out.faces.len();
    let mut remaining = n;
    let mut refresh = (0..n).collect::<Vec<_>>();
    while remaining > 2 {
        for i in refresh.drain(..) {
            let (l, r) = (prev[i], next[i]);
            let [a, b, c] = [l, i, r].map(|j| out.nodes[ids[j]].0);
            let area = orient(a, b, c);
            if area > tolerance * (a - c).length() as f64 {
                let score = ((a - c) * density).length_squared();
                candidates.push(Reverse((score.to_bits(), l, i, r)));
            }
        }
        let Reverse((_, l, i, r)) = candidates
            .pop()
            .ok_or("E200 cannot triangulate region. Remove coincident edges or reduce the inset")?;
        if !active[i] || prev[i] != l || next[i] != r {
            continue;
        }
        let tri = [ids[l], ids[i], ids[r]];
        let [a, b, c] = tri.map(|k| out.nodes[k].0);
        let mut j = next[r];
        let lo = a.min(b).min(c);
        let hi = a.max(b).max(c);
        while j != l {
            let v = out.nodes[ids[j]].0;
            if !tri.contains(&ids[j])
                && v.cmpge(lo).all()
                && v.cmple(hi).all()
                && orient(a, b, v) >= 0.
                && orient(b, c, v) >= 0.
                && orient(c, a, v) >= -tolerance * (a - c).length() as f64
            {
                break;
            }
            j = next[j];
        }
        if j == l {
            out.faces.push(tri);
            active[i] = false;
            next[l] = r;
            prev[r] = l;
            remaining -= 1;
            refresh.extend([l, r]);
        }
    }
    refine(out, start, density)
}

pub(super) fn cap(p: &[Vec2], density: Vec2) -> Result<Surface> {
    let mut s = Surface {
        nodes: p.iter().map(|&v| (v, 0.)).collect(),
        ..Default::default()
    };
    triangulate(&mut s, &(0..p.len()).collect::<Vec<_>>(), density)?;
    Ok(s)
}

pub(super) fn host(w: usize, h: usize, regions: &[Region], loops: &[Vec<Vec2>]) -> Result<Surface> {
    let density = Vec2::new((w - 1) as f32, (h - 1) as f32);
    let at = |i, j| j * w + i;
    let mut skipped = vec![false; w * h];
    let mut interior = vec![false; w * h];
    let mut collars = vec![];
    for region in regions {
        let [lo, hi] = region.domain();
        let [a, c] = (lo * density - 0.1).floor().as_usizevec2().to_array();
        let [b, d] = (hi * density + 0.1)
            .ceil()
            .min(density)
            .as_usizevec2()
            .to_array();
        for j in c..d {
            let row = &mut skipped[at(a, j)..at(b, j)];
            if row.iter().any(|&v| v) {
                return Err(format!(
                    "E200 region '{}': overlapping trim collars. Separate the outlines or raise the patch resolution",
                    region.name
                ));
            }
            row.fill(true);
        }
        for j in c + 1..d {
            interior[at(a + 1, j)..at(b, j)].fill(true);
        }
        collars.push((a, b, c, d));
    }
    let mut s = Surface::default();
    let mut index = vec![usize::MAX; w * h];
    for j in 0..h {
        for i in 0..w {
            if interior[at(i, j)] {
                continue;
            }
            index[at(i, j)] = s.nodes.len();
            s.nodes.push((Vec2::new(i as f32, j as f32) / density, 0.));
        }
    }
    let id = |i, j| index[at(i, j)];
    for j in 0..h - 1 {
        for i in 0..w - 1 {
            if !skipped[at(i, j)] {
                let (a, b, c, d) = (id(i, j), id(i + 1, j), id(i + 1, j + 1), id(i, j + 1));
                s.faces.extend([[a, b, c], [a, c, d]]);
            }
        }
    }
    for ((a, b, c, d), ring) in collars.into_iter().zip(loops) {
        // Connect the leftmost point to the left edge. No other point
        // of the loop can lie on the open segment.
        let k = (0..ring.len())
            .min_by(|&i, &j| ring[i].x.total_cmp(&ring[j].x))
            .unwrap();
        let y = (ring[k].y * density.y).round() as usize;
        let mut polygon = Vec::new();
        polygon.extend((c..=y).rev().map(|j| id(a, j)));
        polygon.extend((a + 1..=b).map(|i| id(i, c)));
        polygon.extend((c + 1..=d).map(|j| id(b, j)));
        polygon.extend((a..b).rev().map(|i| id(i, d)));
        polygon.extend((y..d).rev().map(|j| id(a, j)));
        let base = s.nodes.len();
        s.nodes.extend(ring.iter().map(|&p| (p, 0.)));
        polygon.extend((0..=ring.len()).rev().map(|i| base + (i + k) % ring.len()));
        triangulate(&mut s, &polygon, density)?;
        require(
            s.nodes.len() <= 150000,
            "oversized trim. Reduce patch resolution",
        )?;
    }
    Ok(s)
}

// Project the signed half-width across the seam tangent at each station.
// In a skewed grid, the length of du alone would underestimate the U offset.
fn edge_u(g: &Grid, center: f32, v: f32, offset: f32) -> Result<f32> {
    if offset == 0. {
        return Ok(center);
    }
    let (origin, du, dv) = g.eval(Vec2::new(center, v));
    let side = dv.cross(du.cross(dv)).normalize_or_zero();
    let err = "E200 panel split cannot keep the specified width. Narrow the gap or move the split away from a fold or boundary";
    let mut u = center;
    for _ in 0..8 {
        let (p, tangent, _) = g.eval(Vec2::new(u, v));
        let scale = tangent.dot(side);
        require(scale > 0., err)?;
        let error = offset - (p - origin).dot(side);
        if error.abs() < 1e-7 {
            return Ok(u);
        }
        u += error / scale;
        require(u > 0. && u < 1., err)?;
    }
    Err(err.into())
}

// Clip in parameter space before the offset shells are closed. Intersections
// on a shared edge must use one vertex even when traversed in reverse.
pub(super) fn clip(
    s: &Surface,
    g: &Grid,
    u: f32,
    right: bool,
    width: Option<f32>,
) -> Result<Surface> {
    let mut out = Surface::default();
    let mut ids = HashMap::new();
    let mut cache = HashMap::new();
    let offset = width.unwrap_or(0.) * if right { 0.5 } else { -0.5 };
    let mut signs = Vec::with_capacity(s.nodes.len());
    for &(p, _) in &s.nodes {
        let target = cache
            .entry(p.y.to_bits())
            .or_insert_with(|| edge_u(g, u, p.y, offset))
            .clone()?;
        signs.push(if (p.x - target).abs() < 1e-6 {
            (Vec2::new(target, p.y), 0.)
        } else {
            (p, p.x - target)
        });
    }
    let inside = |k: usize| {
        if right {
            signs[k].1 >= 0.
        } else {
            signs[k].1 <= 0.
        }
    };
    let mut vertex = |a: usize, b: usize| {
        let (a, b) = (a.min(b), a.max(b));
        *ids.entry((a, b)).or_insert_with(|| {
            let ((p, da), (q, db)) = (signs[a], signs[b]);
            let hit = if a == b {
                p
            } else {
                let mut hit = p.lerp(q, da / (da - db));
                if offset == 0. {
                    hit.x = u;
                }
                hit
            };
            out.nodes.push((hit, 0.));
            out.nodes.len() - 1
        })
    };
    for t in &s.faces {
        let mut polygon = Vec::with_capacity(4);
        for i in 0..3 {
            let (a, b) = (t[i], t[(i + 1) % 3]);
            if inside(a) {
                polygon.push(vertex(a, a))
            }
            if inside(a) != inside(b) && signs[a].1 != 0. && signs[b].1 != 0. {
                polygon.push(vertex(a, b));
            }
        }
        for i in 2..polygon.len() {
            out.faces.push([polygon[0], polygon[i - 1], polygon[i]]);
        }
    }
    require(!out.faces.is_empty(), "panel split removed the entire host")?;
    Ok(out)
}

pub(super) fn walls(s: &Surface) -> Result<Vec<Vec<usize>>> {
    let mut edges = std::collections::BTreeSet::new();
    for t in &s.faces {
        for i in 0..3 {
            let (a, b) = (t[i], t[(i + 1) % 3]);
            if !edges.remove(&(b, a)) {
                edges.insert((a, b));
            }
        }
    }
    let count = edges.len();
    let mut next = edges.into_iter().collect::<BTreeMap<_, _>>();
    let err = "E200 ambiguous region boundary. Move the panel split away from a tangent or corner";
    if next.len() != count {
        return Err(err.into());
    }
    let mut paths = Vec::new();
    while let Some((&start, _)) = next.first_key_value() {
        let mut path = vec![start];
        let mut i = start;
        loop {
            i = next.remove(&i).ok_or(err)?;
            path.push(i);
            if i == start {
                break;
            }
        }
        paths.push(path);
    }
    Ok(paths)
}

// Bound cover error on the actual curved host at chord midpoints and
// triangle centroids. A split is keyed by the undirected topological edge,
// so adjacent triangles always use the same new vertex.
pub(super) fn fit(s: &mut Surface, g: &Grid, r: &Region) -> Result<()> {
    let point = |uv: Vec2| {
        let (p, out) = g.sample(uv);
        p + out * r.flush
    };
    let tolerance = r.tolerance.unwrap_or(0.0005);
    let mut points = s.nodes.iter().map(|n| point(n.0)).collect::<Vec<_>>();
    let key = |a: usize, b: usize| (a.min(b), a.max(b));
    let err = "E200 cannot meet cover tolerance. Relax tolerance or reduce host curvature";
    let mut fixed = std::collections::BTreeSet::new();
    if r.gap.is_some() {
        for path in walls(s)? {
            fixed.extend(path.windows(2).map(|p| key(p[0], p[1])));
        }
    }
    for _ in 0..16 {
        let mut cuts = BTreeMap::new();
        let mut checked = std::collections::BTreeSet::new();
        for &t in &s.faces {
            let [a, b, c] = t.map(|i| s.nodes[i].0);
            let [p, q, w] = t.map(|i| points[i]);
            let mut split = false;
            let mut longest = (0., (0, 0));
            for i in 0..3 {
                let edge = key(t[i], t[(i + 1) % 3]);
                let (u, v) = edge;
                let length = points[u].distance_squared(points[v]);
                if length > longest.0 && !fixed.contains(&edge) {
                    longest = (length, edge)
                }
                if checked.insert(edge) {
                    let mid = (s.nodes[u].0 + s.nodes[v].0) * 0.5;
                    if point(mid).distance((points[u] + points[v]) * 0.5) > tolerance {
                        require(!fixed.contains(&edge), err)?;
                        cuts.insert(edge, 0);
                    }
                }
                split |= cuts.contains_key(&edge);
            }
            if !split && point((a + b + c) / 3.).distance((p + q + w) / 3.) > tolerance {
                require(longest.0 > 0., err)?;
                cuts.insert(longest.1, 0);
            }
        }
        if cuts.is_empty() {
            return Ok(());
        }
        require(cuts.len() + s.nodes.len() <= 150000, err)?;
        for (&(a, b), i) in &mut cuts {
            *i = s.nodes.len();
            let uv = (s.nodes[a].0 + s.nodes[b].0) * 0.5;
            s.nodes.push((uv, 0.));
            points.push(point(uv));
        }
        for t in std::mem::take(&mut s.faces) {
            let mids = [0, 1, 2].map(|i| cuts.get(&key(t[i], t[(i + 1) % 3])).copied());
            let mut shift = 0;
            while mids[shift].is_none() && shift < 2 {
                shift += 1
            }
            if mids[(shift + 2) % 3].is_some() && mids[(shift + 1) % 3].is_none() {
                shift = (shift + 2) % 3;
            }
            let [a, b, c] = [0, 1, 2].map(|i| t[(shift + i) % 3]);
            match [0, 1, 2].map(|i| mids[(shift + i) % 3]) {
                [Some(u), Some(v), Some(w)] => {
                    s.faces.extend([[a, u, w], [b, v, u], [c, w, v], [u, v, w]])
                }
                [Some(u), Some(v), None] => {
                    s.faces.push([u, b, v]);
                    if points[a].distance_squared(points[v]) < points[c].distance_squared(points[u])
                    {
                        s.faces.extend([[a, u, v], [a, v, c]]);
                    } else {
                        s.faces.extend([[a, u, c], [u, v, c]]);
                    }
                }
                [Some(u), None, None] => s.faces.extend([[a, u, c], [u, b, c]]),
                _ => s.faces.push(t),
            }
        }
    }
    Err(err.into())
}
