//! Align each interval between matching features independently. Retain every
//! original corner even when a corresponding span has fewer edges.
use super::{Profile, Result, Sections, area, lengths, require};
use glam::Vec2;
use serde::Deserialize;

#[derive(Clone, Deserialize, PartialEq)]
#[serde(untagged)]
pub(super) enum Index {
    All(usize),
    Each(Vec<usize>),
}

pub(super) type Marks = Vec<(String, Index)>;
pub(super) type Slopes = Vec<(String, Vec<f32>)>;

impl Sections {
    pub(super) fn guided(
        &mut self,
        input: &[(f32, Profile)],
        marks: &Marks,
        slopes: &Slopes,
        grain: bool,
        smooth: bool,
    ) -> Result<()> {
        self.grain = grain;
        require(
            slopes.is_empty() || (smooth && !marks.is_empty()),
            "tangents require landmarks and smooth=true",
        )?;
        if marks.is_empty() {
            return Ok(());
        }
        let n = self.rows.len();
        let k = marks.len();
        require(
            (2..=128).contains(&k),
            "use 2..128 unique profile landmarks",
        )?;
        let mut scales = vec![vec![1.; n]; k];
        for (i, (name, v)) in slopes.iter().enumerate() {
            let at = marks
                .iter()
                .position(|(id, _)| id == name)
                .ok_or_else(|| format!("unknown tangent landmark {name}"))?;
            require(
                !slopes[..i].iter().any(|(id, _)| id == name)
                    && v.len() == n
                    && v.iter().all(|w| (0.0..=4.0).contains(w)),
                "use one tangent scale in 0..4 per station for each named landmark",
            )?;
            scales[at].clone_from(v);
        }
        let mut indices = vec![vec![]; n];
        for (i, (name, list)) in marks.iter().enumerate() {
            require(
                !name.is_empty() && !marks[..i].iter().any(|(id, _)| id == name),
                "landmarks need unique nonempty names",
            )?;
            for (j, p) in indices.iter_mut().enumerate() {
                let idx = match list {
                    Index::All(i) => *i,
                    Index::Each(v) if v.len() == n => v[j],
                    _ => return Err(format!("landmark {name} needs {n} indices")),
                };
                let len = self.rows[j].len();
                if idx >= len {
                    return Err(format!("landmark {name} outside section {j}"));
                }
                let reversed = matches!(&input[j].1,Profile::Polygon(v) if area(v)>0.);
                p.push(if reversed { (len - idx) % len } else { idx });
            }
        }
        // Sort by the first contour's winding, with the first named feature as seam.
        let mut order = (0..k).collect::<Vec<_>>();
        let len = self.rows[0].len();
        order.sort_by_key(|&i| (indices[0][i] + len - indices[0][0]) % len);
        for (j, p) in indices.iter_mut().enumerate() {
            let len = self.rows[j].len();
            let start = p[0];
            self.rows[j].rotate_left(start);
            *p = order.iter().map(|&i| (p[i] + len - start) % len).collect();
            p.push(len);
            if p.windows(2).any(|w| w[0] >= w[1]) {
                return Err(format!(
                    "landmarks out of order or coincident in section {j}"
                ));
            }
        }
        let mut rows = vec![Vec::<Vec2>::new(); n];
        let mut weights = vec![vec![]; n];
        for i in 0..k {
            self.columns
                .insert(marks[order[i]].0.clone(), rows[0].len());
            let mut spans = vec![];
            let mut cuts = vec![];
            let steps = indices[0][i + 1] - indices[0][i];
            let matched = indices.iter().all(|r| r[i + 1] - r[i] == steps);
            for (p, ids) in self.rows.iter().zip(&indices) {
                let points = (ids[i]..=ids[i + 1])
                    .map(|v| p[v % p.len()])
                    .collect::<Vec<_>>();
                let mut d = lengths(&points);
                d.pop();
                let total = *d.last().unwrap();
                for (j, v) in d.iter_mut().enumerate() {
                    *v = if matched {
                        j as f32 / steps as f32
                    } else {
                        *v / total
                    };
                    if j + 1 < points.len() {
                        cuts.push(*v);
                    }
                }
                spans.push((points, d));
            }
            cuts.sort_by(f32::total_cmp);
            cuts.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
            require(
                rows[0].len() + cuts.len() <= 512,
                "landmark matching exceeds 512 vertices",
            )?;
            for (j, (points, d)) in spans.iter().enumerate() {
                for &t in &cuts {
                    let a = d
                        .partition_point(|&v| v <= t)
                        .saturating_sub(1)
                        .min(d.len() - 2);
                    let frac = (t - d[a]) / (d[a + 1] - d[a]);
                    rows[j].push(if matched {
                        points[(t * steps as f32).round() as usize]
                    } else {
                        points[a].lerp(points[a + 1], frac)
                    });
                    weights[j]
                        .push((1. - t) * scales[order[i]][j] + t * scales[order[(i + 1) % k]][j]);
                }
            }
        }
        self.rows = rows;
        if !slopes.is_empty() {
            self.weights = weights;
        }
        self.rounded = None;
        Ok(())
    }
}
