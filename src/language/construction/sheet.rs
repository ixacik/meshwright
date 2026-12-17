//! Weld only explicitly periodic edges and their collapsed boundary rings.
//! An open grid receives a parallel skin on each side and a rim on every
//! boundary edge. Closed grids are already solids and have one skin.
use super::*;
use std::collections::BTreeMap;

pub(in crate::language) fn build(mut a: Args, budget: &curves::Budget) -> Result<Args> {
    let grid = Grid::new(&mut a, budget)?;
    let wrap = option(&mut a, "wrap", String::new())?;
    if !matches!(wrap.as_str(), "" | "u" | "v" | "uv") {
        return Err("wrap must be u, v or uv".into());
    }
    let (wu, wv) = (wrap.contains('u'), wrap.contains('v'));
    let (w, h) = (grid.width, grid.height);
    let at = |u: usize, v: usize| grid.points[u + w * v];
    let span = grid
        .points
        .iter()
        .map(|p| p.distance(at(0, 0)))
        .fold(0., f64::max);
    let eq = |x: DVec3, y: DVec3| x.distance(y) <= 1e-8 * span.max(0.001);
    if wu && (w < 4 || (0..h).any(|j| !eq(at(0, j), at(w - 1, j)))) {
        return Err(
            "wrap u requires at least three intervals with matching column endpoints".into(),
        );
    }
    if wv && (h < 4 || (0..w).any(|i| !eq(at(i, 0), at(i, h - 1)))) {
        return Err("wrap v requires at least three intervals with matching row endpoints".into());
    }
    let mut ids = vec![0; w * h];
    let mut points = vec![];
    let mut poles = vec![false; w];
    if wv && !wu {
        for i in [0, w - 1] {
            poles[i] = (1..h).all(|j| eq(at(i, 0), at(i, j)));
        }
    }
    for j in 0..h {
        let collapsed =
            wu && !wv && (j == 0 || j == h - 1) && (1..w).all(|i| eq(at(i, j), at(0, j)));
        for i in 0..w {
            ids[i + w * j] = if (wu && i == w - 1) || (collapsed && i > 0) {
                ids[w * j]
            } else if (wv && j == h - 1) || (poles[i] && j > 0) {
                ids[i]
            } else {
                points.push(at(i, j));
                points.len() - 1
            };
        }
    }
    let trim: Option<Vec<Vec<bool>>> = a
        .remove("keep")
        .map(|m| {
            let mask: Vec<Vec<f64>> = decode(m)?;
            if mask.len() != h - 1 || mask.iter().any(|r| r.len() != w - 1) {
                return Err(format!(
                    "keep needs {} rows by {} columns, one value per cell",
                    h - 1,
                    w - 1
                ));
            }
            Ok(mask
                .into_iter()
                .map(|r| r.into_iter().map(|v| v > 0.).collect())
                .collect())
        })
        .transpose()?;
    let mut triangles = vec![];
    let mut boundary = BTreeMap::new();
    for j in 0..h - 1 {
        for i in 0..w - 1 {
            if trim.as_ref().is_some_and(|mask| !mask[j][i]) {
                continue;
            }
            let k = i + j * w;
            let [p, q, r, s] = [k, k + 1, k + 1 + w, k + w].map(|idx| ids[idx]);
            for [x, y, z] in [[p, q, r], [p, r, s]] {
                if x == y || y == z || z == x {
                    continue;
                }
                triangles.push([x, y, z]);
                for (u, v) in [(x, y), (y, z), (z, x)] {
                    if boundary.remove(&(v, u)).is_none() {
                        boundary.insert((u, v), ());
                    }
                }
            }
        }
    }
    if triangles.is_empty() {
        return Err("no surface remains after trimming or welding".into());
    }
    let mut used = vec![false; points.len()];
    let mut normals = vec![DVec3::ZERO; points.len()];
    let mut area = 0.;
    let mut volume = 0.;
    let origin = points[0];
    for &[i, j, k] in &triangles {
        let n = (points[j] - points[i]).cross(points[k] - points[i]);
        if n.length() <= 1e-14 {
            return Err("degenerate surface cell, check knots, poles and seams".into());
        }
        area += n.length();
        volume += (points[i] - origin).dot(n);
        for id in [i, j, k] {
            normals[id] += n;
            used[id] = true;
        }
    }
    let thickness = option(&mut a, "thickness", 0.)?;
    if boundary.is_empty() {
        if thickness != 0. {
            return Err("a closed surface already encloses a solid, omit thickness".into());
        }
        if volume.abs() < area * span * 1e-12 {
            return Err("zero-volume closed grid".into());
        }
        if volume < 0. {
            for t in &mut triangles {
                t.swap(1, 2)
            }
        }
    } else {
        if thickness <= 0. {
            return Err("open boundaries require positive thickness".into());
        }
        let n = points.len();
        for i in 0..n {
            if used[i] {
                let v = normals[i]
                    .try_normalize()
                    .ok_or("folded or singular surface normal")?
                    * (thickness * 0.5);
                points.push(points[i] - v);
                points[i] += v;
            } else {
                points.push(points[i]);
            }
        }
        used.extend_from_within(..);
        for f in 0..triangles.len() {
            let [i, j, k] = triangles[f];
            let normal =
                |d: usize| (points[j + d] - points[i + d]).cross(points[k + d] - points[i + d]);
            if normal(0).dot(normal(n)) <= 0. {
                return Err(format!(
                    "offset inverts near triangle {f}, reduce thickness or ease curvature"
                ));
            }
            triangles.push([k + n, j + n, i + n]);
        }
        for (u, v) in boundary.into_keys() {
            triangles.extend([[v, u, u + n], [v, u + n, v + n]]);
        }
        a.entry("crease").or_insert(json!(60));
    }
    if trim.is_some() {
        let mut remap = vec![0; points.len()];
        let mut dense = vec![];
        for (i, p) in points.into_iter().enumerate() {
            if used[i] {
                remap[i] = dense.len();
                dense.push(p);
            }
        }
        points = dense;
        for t in &mut triangles {
            *t = t.map(|i| remap[i]);
        }
    }
    if points.len() > 100000 || triangles.len() > 400000 {
        return Err(
            "reduce sheet resolution to 100000 vertices and 400000 triangles or fewer".into(),
        );
    }
    let p = json!(points);
    let t = json!(triangles);
    budget.charge(&p, "sheet")?;
    budget.charge(&t, "sheet")?;
    a.insert("points".into(), p);
    a.insert("triangles".into(), t);
    Ok(a)
}
