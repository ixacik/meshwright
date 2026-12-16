//! Gordon interpolation. Loft the longitudinal family across U, add the
//! transverse loft across V and subtract the tensor spline through their
//! intersections. Linearity reproduces every guide, even if a single curve
//! carries extra controls between intersections.
use super::{Continuity, Grid, Patch, Spline, fraction};
use crate::{Result, geometry::require};
use glam::{Vec2, Vec3};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Clone, Deserialize, Default, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Reconcile {
    #[default]
    Strict,
    Longitudinal,
    Transverse,
}

#[derive(Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Guides {
    longitudinal: Grid,
    transverse: Grid,
    #[serde(default)]
    reconcile: Reconcile,
}

pub(super) struct Gordon {
    columns: Vec<Spline>,
    // Each transverse section is paired with its intersection interpolant.
    sections: Vec<(Spline, Spline)>,
    continuity: Continuity,
}

impl Guides {
    pub(super) fn solve(&self, patch: &Patch) -> Result<Gordon> {
        require(
            patch.rows.is_none() && patch.edges.is_none(),
            "patch requires exactly one of rows, edges or network",
        )?;
        require(
            patch.relax == 0. && patch.fairness == 0.,
            "network guides are interpolated exactly. Edit the curves instead of relaxing or fairing the cage",
        )?;
        let continuity = patch.continuity;
        let curves = |grid: &Grid| -> Result<Vec<Spline>> {
            require(
                (2..=128).contains(&grid.len())
                    && grid
                        .iter()
                        .all(|c| (2..=128).contains(&c.len()) && c.iter().all(|p| p.is_finite())),
                "network needs 2..128 curves per family, each with 2..128 finite landmarks",
            )?;
            Ok(grid
                .iter()
                .map(|c| Spline::new(c.clone(), continuity))
                .collect())
        };
        let columns = curves(&self.longitudinal)?;
        let mut sections = Vec::new();
        for (j, section) in curves(&self.transverse)?.into_iter().enumerate() {
            let v = fraction(j, self.transverse.len() - 1);
            let mut row = Vec::with_capacity(columns.len());
            for (i, column) in columns.iter().enumerate() {
                let u = fraction(i, columns.len() - 1);
                let a = column.at(v);
                let b = section.at(u);
                let gap = a.distance(b);
                if self.reconcile == Reconcile::Strict && gap > 1e-6 {
                    let label = |family: &str, index: usize| {
                        let origin = &patch.guide_origins[family][index];
                        let mut text = format!("{family}[{index}]");
                        if let Some(name) = origin["name"].as_str() {
                            text.push_str(&format!(" '{name}'"));
                        }
                        if let Some(source) = origin["source"].as_str() {
                            text.push_str(&format!(" ({source})"));
                        }
                        text
                    };
                    return Err(format!(
                        "E205 network {} and {} miss by {:.4} mm at UV ({u:.5},{v:.5}). Share the control point or set reconcile to the driving family",
                        label("longitudinal", i),
                        label("transverse", j),
                        gap * 1000.
                    ));
                }
                // Subtract the *other* family's crossings to preserve the
                // driving curves and smoothly carry their edits across.
                row.push(if self.reconcile == Reconcile::Transverse {
                    a
                } else {
                    b
                });
            }
            sections.push((section, Spline::new(row, continuity)));
        }
        Ok(Gordon {
            columns,
            sections,
            continuity,
        })
    }

    pub(super) fn nearest(&self, q: Vec2) -> Value {
        let q = q.clamp(Vec2::ZERO, Vec2::ONE);
        let find = |grid: &Grid, across: f32, along: f32| {
            let index = (across * (grid.len() - 1) as f32).round() as usize;
            let curve = &grid[index];
            let knot = (along * (curve.len() - 1) as f32).round() as usize;
            json!({"index":index, "knot":knot, "control":curve[knot]})
        };
        json!({"longitudinal":find(&self.longitudinal,q.x,q.y),
               "transverse":find(&self.transverse,q.y,q.x)})
    }
}

// Order zero is the position. Scale knot derivatives to the full 0..1
// domain before adding terms, since knot counts need not agree.
fn eval(s: &Spline, t: f32, order: usize) -> Vec3 {
    if order == 0 {
        return s.at(t);
    }
    let count = (s.values.len() - 1) as f32;
    s.derivatives_at(t)[order - 1] * if order == 1 { count } else { count * count }
}

impl Gordon {
    fn loft(&self, v: f32, order: usize) -> Spline {
        Spline::new(
            self.columns.iter().map(|c| eval(c, v, order)).collect(),
            self.continuity,
        )
    }

    fn correction(&self, u: f32, order: usize) -> Spline {
        Spline::new(
            self.sections
                .iter()
                .map(|(s, c)| eval(s, u, order) - eval(c, u, order))
                .collect(),
            self.continuity,
        )
    }

    pub(super) fn sample(&self, u: usize, v: usize) -> Grid {
        let corrections: Vec<_> = (0..=u)
            .map(|i| self.correction(fraction(i, u), 0))
            .collect();
        (0..=v)
            .map(|j| {
                let y = fraction(j, v);
                let across = self.loft(y, 0);
                corrections
                    .iter()
                    .enumerate()
                    .map(|(i, c)| across.at(fraction(i, u)) + c.at(y))
                    .collect()
            })
            .collect()
    }

    pub(super) fn curvature(&self, q: Vec2, axis: usize, patch: &Patch) -> Option<f32> {
        let derivative = |du, dv| {
            let loft = self.loft(q.y, dv);
            let at = |u| eval(&loft, u, du) + eval(&self.correction(u, du), q.y, dv);
            if patch.symmetry {
                let reflected = Vec3::new(-1., 1., 1.) * at(1. - q.x);
                (at(q.x) + if du == 1 { -reflected } else { reflected }) * 0.5
            } else {
                at(q.x)
            }
        };
        let first = [derivative(1, 0), derivative(0, 1)];
        let mut normal = first[0].cross(first[1]).try_normalize()?;
        if normal.dot(patch.back) > 0. {
            normal = -normal;
        }
        let second = if axis == 0 {
            derivative(2, 0)
        } else {
            derivative(0, 2)
        };
        let k = normal.dot(second) / first[axis].length_squared();
        k.is_finite().then_some(k)
    }
}
