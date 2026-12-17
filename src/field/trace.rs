//! Pick-only reverse sensitivity. The register graph stays small even for
//! millions of sampled cells. Re-evaluate only one point when a pick arrives.
use super::{LIMIT, Op, Program};
use glam::Vec3;
use serde_json::{Value, json};

impl Program {
    pub(crate) fn trace(&self, p: Vec3) -> Value {
        let point = p.as_dvec3().to_array();
        let mut reg = [0.; LIMIT];
        let value = self.run(point, &mut reg);
        if !value.is_finite() {
            return json!({"unavailable":"field undefined at picked location"});
        }
        let mut weight = [0.; LIMIT];
        weight[self.steps.len() - 1] = 1.;
        let mut contributors = vec![];
        let mut controls = vec![];
        let mut blends = vec![];
        for (i, node) in self.code.iter().enumerate().rev() {
            let w: f64 = weight[i];
            if w == 0. || !w.is_finite() {
                continue;
            }
            let step = &self.steps[i];
            if let Some(name) = &node.name {
                let mut item = json!({"name":name,"register":i,"value":reg[i],"sensitivity":w});
                if node.op == Op::Tube {
                    let q = glam::DVec3::from_array(std::array::from_fn(|j| reg[node.args[j]]));
                    let start = usize::from(step.args[3]);
                    let end = usize::from(step.args[4]);
                    if let Some((j, _)) = self.segments[start..end]
                        .iter()
                        .enumerate()
                        .min_by(|(_, a), (_, b)| a.sample(q).total_cmp(&b.sample(q)))
                    {
                        item["stations"] = json!([j, j + 1]);
                    }
                }
                if node.op == Op::Constant {
                    controls.push(item);
                } else {
                    contributors.push(item);
                }
            }
            if matches!(node.op, Op::Smin | Op::Smax) {
                let a = reg[node.args[0]];
                let b = reg[node.args[1]];
                let k = reg[node.args[2]];
                if (a - b).abs() < k || a == b {
                    blends.push(json!({"op":node.op,"width":k,"inputs":[a,b]}));
                }
            }
            // Numerically differentiate one instruction with respect to each
            // distinct input. At hard CSG ties this retains both branches.
            for (j, &idx) in node.args.iter().enumerate() {
                if node.args[..j].contains(&idx) {
                    continue;
                }
                let old = reg[idx];
                let h = old.abs().max(0.001) * 1e-6;
                reg[idx] = old + h;
                let plus = step.eval(point, &reg, &self.segments);
                reg[idx] = old - h;
                let minus = step.eval(point, &reg, &self.segments);
                reg[idx] = old;
                let slope = match (plus.is_finite(), minus.is_finite()) {
                    (true, true) => (plus - minus) / (2. * h),
                    (true, false) => (plus - reg[i]) / h,
                    (false, true) => (reg[i] - minus) / h,
                    _ => 0.,
                };
                weight[idx] += w * slope;
            }
        }
        let sort = |items: &mut Vec<Value>| {
            items.sort_by(|x, y| {
                let magnitude = |v: &Value| v["sensitivity"].as_f64().unwrap_or_default().abs();
                magnitude(y).total_cmp(&magnitude(x))
            })
        };
        sort(&mut controls);
        sort(&mut contributors);
        let truncated = controls.len() > 12 || contributors.len() > 24 || blends.len() > 8;
        controls.truncate(12);
        contributors.truncate(24);
        blends.truncate(8);
        json!({"position":p,"value":value,"contributors":contributors,"controls":controls,"blends":blends,"truncated":truncated})
    }
}
