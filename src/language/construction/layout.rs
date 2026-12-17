//! Small coupled layouts in metres. Sparse residuals, dense damped normal
//! equations. Independent of part ordering, evaluated before geometry.
use super::*;

struct Equation {
    label: String,
    axis: Option<usize>,
    i: usize,
    j: Option<usize>,
    target: f64,
    weight: f64,
}

struct Row {
    residual: f64,
    gradient: Vec<(usize, f64)>,
}

impl Equation {
    fn evaluate(&self, x: &[f64], dim: usize) -> Row {
        let i = self.i;
        if let Some(axis) = self.axis {
            let (value, gradient) = if let Some(j) = self.j {
                (
                    x[j + axis] - x[i + axis],
                    vec![(j + axis, 1.), (i + axis, -1.)],
                )
            } else {
                (x[i + axis], vec![(i + axis, 1.)])
            };
            Row {
                residual: value - self.target,
                gradient,
            }
        } else {
            let j = self.j.unwrap();
            let d = |k| x[j + k] - x[i + k];
            let length = (0..dim).map(|k| d(k) * d(k)).sum::<f64>().sqrt();
            let mut gradient = vec![];
            for k in 0..dim {
                let v = if length > 0. {
                    d(k) / length
                } else {
                    f64::from(k == 0)
                };
                gradient.extend([(j + k, v), (i + k, -v)]);
            }
            Row {
                residual: length - self.target,
                gradient,
            }
        }
    }
}

fn equations(a: &mut Args, dim: usize, n: usize) -> Result<Vec<Equation>> {
    let mut out = vec![];
    let mut count = 0;
    for kind in ["pins", "offsets", "distances"] {
        let rules: Vec<Vec<Value>> = option(a, kind, vec![])?;
        count += rules.len();
        if count > 64 {
            return Err("at most 64 pin, offset and distance constraints".into());
        }
        let m = if kind == "pins" { 2 } else { 3 };
        for (index, r) in rules.iter().enumerate() {
            let label = format!("{kind}[{index}]");
            if r.len() != m && r.len() != m + 1 {
                return Err(format!("{label} needs {m} entries and optional weight"));
            }
            let point = |k: usize| {
                r[k].as_u64()
                    .filter(|i| *i < n as u64)
                    .map(|i| i as usize * dim)
                    .ok_or_else(|| format!("{label} needs point indices in 0..{n}"))
            };
            let i = point(0)?;
            let j = if m == 3 { Some(point(1)?) } else { None };
            if Some(i) == j {
                return Err(format!("{label} needs distinct indices"));
            }
            let weight = if r.len() == m + 1 { scalar(&r[m])? } else { 1. };
            if !(1e-6..=1e6).contains(&weight) {
                return Err("layout weight outside [1e-6,1e6]".into());
            }
            let make = |axis, target| Equation {
                label: label.clone(),
                axis,
                i,
                j,
                target,
                weight,
            };
            if kind == "distances" {
                let d = scalar(&r[2])?;
                if d < 0. {
                    return Err(format!("{label} distance cannot be negative"));
                }
                if d == 0. {
                    out.extend((0..dim).map(|axis| make(Some(axis), 0.)));
                } else {
                    out.push(make(None, d));
                }
            } else {
                let target = r[m - 1]
                    .as_array()
                    .filter(|v| v.len() == dim)
                    .ok_or_else(|| format!("{label} needs a {dim}D vector"))?;
                let before = out.len();
                for (axis, x) in target.iter().enumerate() {
                    if x != "*" {
                        out.push(make(Some(axis), scalar(x)?));
                    }
                }
                if before == out.len() {
                    return Err(format!("{label} needs at least one constrained axis"));
                }
            }
        }
    }
    if out.is_empty() {
        return Err("supply pins, offsets or distances".into());
    }
    Ok(out)
}

fn reduce(matrix: &mut [Vec<f64>], n: usize, tol: f64) -> usize {
    let mut rank = 0;
    for col in 0..n {
        let pivot = (rank..matrix.len())
            .max_by(|&a, &b| matrix[a][col].abs().total_cmp(&matrix[b][col].abs()));
        let Some(k) = pivot else { break };
        if matrix[k][col].abs() <= tol {
            continue;
        }
        matrix.swap(k, rank);
        let scale = matrix[rank][col];
        for v in &mut matrix[rank][col..] {
            *v /= scale;
        }
        let (before, tail) = matrix.split_at_mut(rank);
        let (p, after) = tail.split_first_mut().unwrap();
        for row in before.iter_mut().chain(after) {
            let m = row[col];
            if m != 0. {
                for (v, u) in row[col..].iter_mut().zip(&p[col..]) {
                    *v -= m * u;
                }
            }
        }
        rank += 1;
    }
    rank
}

pub(super) fn solve(mut a: Args, budget: &curves::Budget) -> Result<Value> {
    let points: Vec<Vec<f64>> = take(&mut a, "points")?;
    let dim = points.first().map_or(0, Vec::len);
    if !(2..=3).contains(&dim) || points.len() > 24 || points.iter().any(|p| p.len() != dim) {
        return Err("supply 1..24 points of equal dimension (2 or 3)".into());
    }
    let rules = equations(&mut a, dim, points.len())?;
    let tolerance = option(&mut a, "tolerance", 1e-7)?;
    let iterations = option(&mut a, "iterations", 80_usize)?;
    if tolerance <= 0. || !(1..=256).contains(&iterations) {
        return Err("positive tolerance and 1..256 iterations required".into());
    }
    let mut x = points.into_iter().flatten().collect::<Vec<_>>();
    let n = x.len();
    let evaluate = |x: &[f64]| rules.iter().map(|r| r.evaluate(x, dim)).collect::<Vec<_>>();
    let cost = |rows: &[Row]| {
        rows.iter()
            .zip(&rules)
            .map(|(r, e)| r.residual.powi(2) * e.weight)
            .sum::<f64>()
    };
    let mut rows = evaluate(&x);
    let mut damping = 1e-4_f64;
    for _ in 0..iterations {
        if rows.iter().all(|r| r.residual.abs() <= tolerance) {
            break;
        }
        budget.query(n * n * n / 8 + rules.len())?;
        let mut h = vec![vec![0.; n + 1]; n];
        for (r, eq) in rows.iter().zip(&rules) {
            for &(i, u) in &r.gradient {
                h[i][n] -= eq.weight * r.residual * u;
                for &(j, v) in &r.gradient {
                    h[i][j] += eq.weight * u * v;
                }
            }
        }
        for (i, row) in h.iter_mut().enumerate() {
            row[i] += damping;
        }
        if reduce(&mut h, n, 0.) != n {
            break;
        }
        let trial = x
            .iter()
            .zip(&h)
            .map(|(v, row)| v + row[n])
            .collect::<Vec<_>>();
        let proposed = evaluate(&trial);
        if cost(&proposed) < cost(&rows) {
            rows = proposed;
            x = trial;
            damping = (damping * 0.2).max(1e-12);
        } else {
            damping *= 10.;
            if damping > 1e8 {
                break;
            }
        }
    }
    let mut failed = rows
        .iter()
        .zip(&rules)
        .filter(|(r, _)| !r.residual.is_finite() || r.residual.abs() > tolerance)
        .collect::<Vec<_>>();
    if !failed.is_empty() {
        failed.sort_by(|(a, _), (b, _)| b.residual.abs().total_cmp(&a.residual.abs()));
        let errors = failed
            .iter()
            .take(6)
            .map(|(r, q)| format!("{} {:?} m", q.label, r.residual))
            .collect::<Vec<_>>();
        return Err(format!(
            "missed tolerance on {}. Check conflicting constraints or change the initial pose",
            errors.join(", ")
        ));
    }
    if a.contains_key("dof") {
        let expected: usize = take(&mut a, "dof")?;
        budget.query(n * n * rules.len() / 8)?;
        let mut jac = vec![vec![0.; n]; rows.len()];
        for (row, r) in jac.iter_mut().zip(&rows) {
            for &(i, g) in &r.gradient {
                row[i] = g;
            }
        }
        let actual = n - reduce(&mut jac, n, 1e-9);
        if actual != expected {
            return Err(format!(
                "expected {expected} local degrees of freedom, found {actual}"
            ));
        }
    }
    let bounds: Vec<(usize, Vec<f64>, Vec<f64>)> = option(&mut a, "bounds", vec![])?;
    if bounds.len() > 64 {
        return Err("at most 64 bounds".into());
    }
    for (k, (i, lo, hi)) in bounds.into_iter().enumerate() {
        if i >= n / dim || lo.len() != dim || hi.len() != dim {
            return Err(format!(
                "bounds[{k}] needs [point,low,high] with {dim}D limits"
            ));
        }
        for d in 0..dim {
            let v = x[i * dim + d];
            if lo[d] > hi[d] || v < lo[d] - tolerance || v > hi[d] + tolerance {
                return Err(format!(
                    "bounds[{k}] point {i} axis {d} at {v} m outside [{},{}]",
                    lo[d], hi[d]
                ));
            }
        }
    }
    Ok(Value::Array(
        x.chunks_exact(dim).map(|v| json!(v)).collect(),
    ))
}
