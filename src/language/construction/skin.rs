//! Skinning in rest coordinates. Poses are evaluated on the
//! original samples so the same transforms can drive paths, grids and pins.
use super::*;
use glam::{DQuat, EulerRot};

// Align signs to the dominant rotation before blending. The dual term here
// stores twice the usual dual coefficient. Its product with the conjugated
// real coefficient recovers the translation after normalizing both.
fn dual_point(point: DVec3, pose: &[(DQuat, DVec3)], weights: &[f64], rest: f64) -> DVec3 {
    let mut reference = DQuat::IDENTITY;
    let mut max_weight = rest;
    for (&(r, _), &weight) in pose.iter().zip(weights) {
        if weight > max_weight {
            reference = r;
            max_weight = weight;
        }
    }
    let aligned = |r: DQuat, w: f64| if reference.dot(r) < 0. { -w } else { w };
    let mut real = DQuat::IDENTITY * aligned(DQuat::IDENTITY, rest);
    let mut dual = DQuat::IDENTITY * 0.;
    for (&(r, t), &weight) in pose.iter().zip(weights) {
        if weight == 0. {
            continue;
        }
        let w = aligned(r, weight);
        real += r * w;
        dual += DQuat::from_xyzw(t.x, t.y, t.z, 0.) * r * w;
    }
    let offset = (dual * real.conjugate()) / real.length_squared();
    real.normalize() * point + DVec3::new(offset.x, offset.y, offset.z)
}

pub(super) fn deform(mut a: Args, budget: &curves::Budget) -> Result<Value> {
    let dual = match option(&mut a, "method", String::from("linear"))?.as_str() {
        "dual" => true,
        "linear" => false,
        _ => return Err("method must be linear or dual".into()),
    };
    let mut rows: Vec<Vec<DVec3>> = take(&mut a, "rows")?;
    let count: usize = rows.iter().map(Vec::len).sum();
    let joints: Vec<Vec<Value>> = take(&mut a, "joints")?;
    if !(1..=150000).contains(&count)
        || rows.iter().any(Vec::is_empty)
        || !(1..=128).contains(&joints.len())
    {
        return Err("expected 1..150000 XYZ samples in nonempty rows and 1..128 joints".into());
    }
    budget.query(count * joints.len())?;
    let mut pose: Vec<(DQuat, DVec3)> = vec![];
    for (i, joint) in joints.iter().enumerate() {
        if !(3..=4).contains(&joint.len()) {
            return Err(format!(
                "joint {i} needs [parent,pivot,angles] with optional XYZ translation"
            ));
        }
        let parent: i64 = decode(joint[0].clone())?;
        let pivot: DVec3 = decode(joint[1].clone())?;
        let [x, y, z]: [f64; 3] = decode(joint[2].clone())?;
        let shift: DVec3 = if joint.len() == 4 {
            decode(joint[3].clone())?
        } else {
            DVec3::ZERO
        };
        let (r, t) = if parent == -1 {
            (DQuat::IDENTITY, DVec3::ZERO)
        } else {
            *pose
                .get(parent as usize)
                .ok_or_else(|| format!("joint {i} parent must be -1 or an earlier joint"))?
        };
        let local = DQuat::from_euler(
            EulerRot::XYZ,
            x.to_radians(),
            y.to_radians(),
            z.to_radians(),
        );
        pose.push((r * local, r * (pivot - local * pivot + shift) + t));
    }
    let weights: Vec<Value> = take(&mut a, "weights")?;
    let uniform = weights.first().is_some_and(Value::is_number);
    if !uniform && weights.len() != rows.len() {
        return Err("weight rows must match sample rows".into());
    }
    let mut values = vec![0.; pose.len()];
    for (j, row) in rows.iter_mut().enumerate() {
        let cells = if uniform {
            None
        } else {
            Some(
                weights[j]
                    .as_array()
                    .filter(|c| c.len() == row.len())
                    .ok_or("weight columns must match sample columns")?,
            )
        };
        for (i, p) in row.iter_mut().enumerate() {
            let v = if let Some(cells) = cells {
                cells[i]
                    .as_array()
                    .ok_or("expected a vector of weights per sample")?
            } else {
                &weights
            };
            if v.len() != pose.len() {
                return Err("expected one weight per joint".into());
            }
            let mut total = 0.;
            for (w, slot) in v.iter().zip(&mut values) {
                let w = scalar(w)?;
                if w < 0. {
                    return Err("negative joint weight".into());
                }
                total += w;
                *slot = w;
            }
            if total > 1. + 1e-9 {
                return Err(format!("sample [{i},{j}] joint weights exceed one"));
            }
            if dual {
                *p = dual_point(*p, &pose, &values, (1. - total).max(0.));
            } else {
                let mut delta = DVec3::ZERO;
                for (&w, &(r, t)) in values.iter().zip(&pose) {
                    delta += (r * *p + t - *p) * w;
                }
                *p += delta;
            }
            if !p.is_finite() {
                return Err("non-finite posed point".into());
            }
        }
    }
    Ok(json!(rows))
}
