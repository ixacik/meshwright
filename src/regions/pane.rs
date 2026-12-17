//! A pane owns its shape. Reconcile the host lattice to its mating face
//! before taking metric offsets, cutting the aperture or placing internals.
use super::{Deserialize, Grid, Region, Result, Vec2, Vec3, require};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pane {
    center: Vec3,
    half_u: Vec3,
    half_v: Vec3,
    #[serde(default)]
    crown: Vec2,
    transition: Vec2,
}

pub(crate) struct Fitted {
    pub rows: Vec<Vec<Vec3>>,
    pub reports: BTreeMap<String, Value>,
}

pub(crate) fn fit_panes(
    regions: &[Region],
    rows: &[Vec<Vec3>],
    back: Vec3,
) -> Result<Option<Fitted>> {
    if regions.iter().all(|r| r.pane.is_none()) {
        return Ok(None);
    }
    let w = rows.first().map_or(0, Vec::len);
    require(
        regions.len() <= 64
            && w >= 2
            && rows.len() >= 2
            && rows.len() <= 150000 / w
            && rows.iter().all(|row| row.len() == w)
            && back.is_finite()
            && back.length() > 0.,
        "E430 pane needs a rectangular grid and nonzero back with at most 64 regions",
    )?;
    let original = Grid::new(rows, back);
    let mut fitted = Fitted {
        rows: rows.to_vec(),
        reports: BTreeMap::new(),
    };
    let mut boxes = Vec::<[Vec2; 2]>::new();
    for r in regions {
        let Some(p) = &r.pane else { continue };
        let fail = |msg: &str| format!("E430 pane '{}': {msg}", r.name);
        if r.cover.is_none() || r.gap.is_some() || !(3..=256).contains(&r.outline.len()) {
            return Err(fail("use a covered region with 3..256 knots"));
        }
        let [lo, hi] = r.domain();
        let mid = (lo + hi) * 0.5;
        let half = (hi - lo) * 0.5;
        let axis = p.half_u.cross(p.half_v).normalize_or_zero();
        let normal = if original.reverse { -axis } else { axis };
        if !p.center.is_finite()
            || !p.crown.is_finite()
            || !normal.is_finite()
            || normal.dot(back) >= 0.
            || half.min_element() <= 0.
        {
            return Err(fail(
                "align non-collinear half_u and half_v with the host's increasing u and v directions",
            ));
        }
        // Every bicubic span touching the aperture must have *all* four
        // controls on the prescribed quadratic, including tangent supports.
        let cell = original.density.recip();
        let guard = cell * 2.;
        let pad = p.transition;
        if !pad.is_finite()
            || (pad - guard - cell * 2.).min_element() < -1e-6
            || (lo - pad - cell).min_element() < -1e-6
            || (hi + pad + cell).max_element() > 1.000001
        {
            return Err(fail(
                "allow at least four cells of UV transition on each side and one untouched cell at the boundary. Increase patch resolution or move the outline inward",
            ));
        }
        let outer = [lo - pad, hi + pad];
        if boxes
            .iter()
            .any(|[a, b]| outer[0].cmplt(*b).all() && outer[1].cmpgt(*a).all())
        {
            return Err(fail(
                "independent pane transition rectangles overlap. Reduce transition or separate apertures",
            ));
        }
        boxes.push(outer);
        let point = |uv: Vec2| {
            let q = (uv - mid) / half;
            p.center + p.half_u * q.x + p.half_v * q.y - normal * p.crown.dot(q * q)
        };
        let mut delta = 0f32;
        let mut changed = 0usize;
        for (j, row) in fitted.rows.iter_mut().enumerate() {
            for (i, pnt) in row.iter_mut().enumerate() {
                let uv = Vec2::new(i as f32, j as f32) / original.density;
                let t = ((uv - mid).abs() - half - guard) / (pad - guard);
                if t.max_element() >= 1. {
                    continue;
                }
                let target = point(uv);
                let blend = |s: f32| {
                    let a = 1. - s.clamp(0., 1.);
                    a * a * a * (10. + a * (-15. + 6. * a))
                };
                let old = *pnt;
                *pnt = if t.max_element() <= 0. {
                    target
                } else {
                    old.lerp(target, blend(t.x) * blend(t.y))
                };
                delta = delta.max(old.distance(*pnt));
                changed += 1;
            }
        }
        let grid = Grid::new(&fitted.rows, back);
        let residual = r
            .path()
            .into_iter()
            .map(|q| grid.sample(q).0.distance(point(q)))
            .fold(0., f32::max);
        // A centered second difference is exact for each quadratic section.
        let curvature = [Vec2::X, Vec2::Y].map(|axis| {
            let d = axis * half * 0.5;
            let (a, b, c) = (
                grid.sample(mid - d).0,
                grid.sample(mid).0,
                grid.sample(mid + d).0,
            );
            let tangent = (c - a) * 0.5;
            (2. * b - a - c).dot(normal) / tangent.length_squared()
        });
        fitted.reports.insert(
            r.name.clone(),
            json!({"method":"quadratic mating face, quintic host transition",
            "center_section_curvature_per_m":curvature,
            "crown_mm":p.crown*1000.,"transition_uv":pad,"controls":changed,
            "max_host_change_mm":delta*1000.,"max_outline_knot_error_mm":residual*1000.}),
        );
    }
    // A bad frame or excessive shift can fold a transition even when
    // the insert itself is well formed. Check both local triangles.
    for (j, pair) in fitted.rows.windows(2).enumerate() {
        for i in 0..w - 1 {
            let (a, b, c, d) = (pair[0][i], pair[0][i + 1], pair[1][i], pair[1][i + 1]);
            for cross in [(b - a).cross(c - a), (c - d).cross(b - d)] {
                let s = cross.dot(back);
                if !s.is_finite() || s == 0. || (s > 0.) != original.reverse {
                    return Err(format!(
                        "E430 fitted host folds at cell [{i},{j}]. Match pane axes and center to the opening or widen transition"
                    ));
                }
            }
        }
    }
    Ok(Some(fitted))
}
