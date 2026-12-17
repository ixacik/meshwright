//! Compact, strictly bounded register programs shared by implicit geometry,
//! surface attributes and grooming. Register i may only read registers < i.
use crate::Result;
use glam::DVec3;
use serde::{Deserialize, Serialize};
mod volume;
pub use volume::Implicit;
mod trace;

pub(crate) const LIMIT: usize = 2048;

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Op {
    X,
    Y,
    Z,
    Constant,
    Label,
    Add,
    Sub,
    Mul,
    Div,
    Neg,
    Abs,
    Sqrt,
    Pow,
    Exp,
    Log,
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Atan2,
    Tanh,
    Min,
    Max,
    Clamp,
    Floor,
    Ceil,
    Round,
    Sign,
    Fract,
    Mix,
    Smoothstep,
    Gauss,
    Smin,
    Smax,
    Length,
    Egg,
    Box,
    Tube,
    Noise,
}
impl Op {
    pub(crate) fn arity(self) -> usize {
        use Op::*;
        match self {
            X | Y | Z | Constant => 0,
            Label | Neg | Abs | Sqrt | Exp | Log | Sin | Cos | Tan | Asin | Acos | Atan | Tanh
            | Floor | Ceil | Round | Sign | Fract => 1,
            Add | Sub | Mul | Div | Pow | Atan2 | Min | Max => 2,
            Clamp | Mix | Smoothstep | Gauss | Smin | Smax | Length | Tube | Noise => 3,
            Egg | Box => 6,
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Instruction {
    pub op: Op,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<Vec<[f64; 4]>>,
}
impl Instruction {
    pub(crate) fn new(op: Op, args: Vec<usize>) -> Self {
        Self {
            op,
            args,
            value: None,
            name: None,
            path: None,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    code: Vec<Instruction>,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(try_from = "Source")]
pub struct Program {
    code: Vec<Instruction>,
    #[serde(skip)]
    steps: Vec<Step>,
    #[serde(skip)]
    segments: Vec<Segment>,
}

#[derive(Clone, PartialEq, Debug)]
struct Step {
    op: Op,
    args: [u16; 6],
    value: f64,
}

#[derive(Clone, PartialEq, Debug)]
struct Segment {
    origin: DVec3,
    delta: DVec3,
    axis: DVec3,
    inverse: f64,
    tangent: f64,
    radius: f64,
    change: f64,
}
impl Segment {
    fn new([x, y, z, r]: [f64; 4], [a, b, c, s]: [f64; 4]) -> Result<Self> {
        let origin = DVec3::new(x, y, z);
        let delta = DVec3::new(a, b, c) - origin;
        let length = delta.length();
        let change = s - r;
        if !(length.is_finite() && length > change.abs() && r > 0. && s > 0.) {
            return Err(
                "tube needs positive radii and segment lengths exceeding the radius change".into(),
            );
        }
        Ok(Self {
            origin,
            delta,
            axis: delta / length,
            inverse: length.recip(),
            tangent: change / ((length - change) * (length + change)).sqrt(),
            radius: r,
            change,
        })
    }
    // Project onto the tangent cone, as for the envelope primitive.
    fn sample(&self, p: DVec3) -> f64 {
        let q = p - self.origin;
        let axial = q.dot(self.axis);
        let along = if self.change == 0. {
            axial
        } else {
            axial + (q - self.axis * axial).length() * self.tangent
        };
        let t = (along * self.inverse).clamp(0., 1.);
        (q - self.delta * t).length() - (self.radius + self.change * t)
    }
}

impl TryFrom<Source> for Program {
    type Error = String;
    fn try_from(raw: Source) -> Result<Self> {
        Self::compile(raw.code)
    }
}
impl Program {
    pub(crate) fn compile(code: Vec<Instruction>) -> Result<Self> {
        let mut result = Self {
            code,
            steps: vec![],
            segments: vec![],
        };
        result.validate()?;
        for instruction in &result.code {
            let mut args = [0; 6];
            for (dst, &reg) in args.iter_mut().zip(&instruction.args) {
                *dst = reg as u16;
            }
            if let Some(path) = &instruction.path {
                args[3] = result.segments.len() as u16;
                for pair in path.windows(2) {
                    result.segments.push(Segment::new(pair[0], pair[1])?);
                }
                args[4] = result.segments.len() as u16;
            }
            result.steps.push(Step {
                op: instruction.op,
                args,
                value: instruction.value.unwrap_or_default(),
            });
        }
        Ok(result)
    }

    pub fn validate(&self) -> Result<()> {
        if !(1..=LIMIT).contains(&self.code.len()) {
            return Err(format!("field expects 1..{LIMIT} instructions"));
        }
        let mut segments = 0;
        for (i, node) in self.code.iter().enumerate() {
            if node.args.len() != node.op.arity()
                || node.args.iter().any(|&v| v >= i)
                || (node.op == Op::Constant) != node.value.is_some()
                || node.value.is_some_and(|v| !v.is_finite())
                || (node.op == Op::Tube) != node.path.is_some()
                || node
                    .name
                    .as_ref()
                    .is_some_and(|s| s.is_empty() || s.len() > 256)
            {
                return Err(format!(
                    "invalid field register {i} ({:?}). Expected {} preceding operands and matching payload",
                    node.op,
                    node.op.arity()
                ));
            }
            if let Some(path) = &node.path {
                if !(2..=256).contains(&path.len()) {
                    return Err("tube needs 2..256 stations [x,y,z,r]".into());
                }
                segments += path.len() - 1;
                if segments > 4096 {
                    return Err("field exceeds 4096 tube segments".into());
                }
            }
        }
        Ok(())
    }
    pub fn cost(&self) -> usize {
        self.steps.len()
            + self.segments.len() * 4
            + self.steps.iter().filter(|s| s.op == Op::Noise).count() * 15
    }
    pub fn eval(&self, x: f64, y: f64, z: f64) -> f64 {
        thread_local! {
            static REGS: std::cell::RefCell<[f64; LIMIT]> = const { std::cell::RefCell::new([0.; LIMIT]) };
        }
        REGS.with_borrow_mut(|reg| self.run([x, y, z], reg))
    }
    fn run(&self, point: [f64; 3], reg: &mut [f64; LIMIT]) -> f64 {
        for (i, step) in self.steps.iter().enumerate() {
            let v = step.eval(point, reg, &self.segments);
            if !v.is_finite() {
                return f64::NAN;
            }
            reg[i] = v;
        }
        reg[self.steps.len() - 1]
    }
}
impl Step {
    #[inline]
    fn eval(&self, [x, y, z]: [f64; 3], reg: &[f64; LIMIT], segments: &[Segment]) -> f64 {
        use Op::*;
        let [i, j, k, l, m, n] = self.args.map(usize::from);
        let a = reg[i];
        let b = reg[j];
        let c = reg[k];
        match self.op {
            X => x,
            Y => y,
            Z => z,
            Constant => self.value,
            Label => a,
            Add => a + b,
            Sub => a - b,
            Mul => a * b,
            Div => a / b,
            Neg => -a,
            Abs => a.abs(),
            Sqrt => a.sqrt(),
            Pow => a.powf(b),
            Exp => a.exp(),
            Log => a.ln(),
            Sin => a.to_radians().sin(),
            Cos => a.to_radians().cos(),
            Tan => a.to_radians().tan(),
            Asin => a.asin().to_degrees(),
            Acos => a.acos().to_degrees(),
            Atan => a.atan().to_degrees(),
            Atan2 => a.atan2(b).to_degrees(),
            Tanh => a.tanh(),
            Min => a.min(b),
            Max => a.max(b),
            Clamp => {
                if b <= c {
                    a.clamp(b, c)
                } else {
                    f64::NAN
                }
            }
            Floor => a.floor(),
            Ceil => a.ceil(),
            Round => a.round(),
            Sign => {
                if a == 0. {
                    0.
                } else {
                    a.signum()
                }
            }
            Fract => a - a.floor(),
            Mix => a + (b - a) * c,
            Smoothstep => {
                if a == b {
                    f64::NAN
                } else {
                    smooth(((c - a) / (b - a)).clamp(0., 1.))
                }
            }
            Gauss => {
                if c > 0. {
                    (-((a - b) / c).powi(2)).exp()
                } else {
                    f64::NAN
                }
            }
            Smin | Smax => {
                if c < 0. {
                    return f64::NAN;
                }
                let h = c - (a - b).abs();
                let delta = if h > 0. { 0.25 * h * (h / c) } else { 0. };
                if self.op == Smin {
                    a.min(b) - delta
                } else {
                    a.max(b) + delta
                }
            }
            Length => DVec3::new(a, b, c).length(),
            Egg | Box => {
                let p = DVec3::new(a, b, c);
                let r = DVec3::new(reg[l], reg[m], reg[n]);
                if r.min_element() <= 0. {
                    return f64::NAN;
                }
                if self.op == Egg {
                    let unit = p / r;
                    let len = unit.length();
                    if len == 0. {
                        -r.min_element()
                    } else {
                        (len - 1.) * (len / (unit / r).length())
                    }
                } else {
                    let d = p.abs() - r;
                    d.max(DVec3::ZERO).length() + d.max_element().min(0.)
                }
            }
            Tube => segments[l..m]
                .iter()
                .map(|s| s.sample(DVec3::new(a, b, c)))
                .fold(f64::INFINITY, f64::min),
            Noise => noise(a, b, c),
        }
    }
}
fn smooth(t: f64) -> f64 {
    t * t * (3. - 2. * t)
}
// Continuous deterministic value noise in [-1,1] with integer lattice sites.
fn noise(x: f64, y: f64, z: f64) -> f64 {
    let [a, b, c] = [x, y, z].map(|v| v.floor() as i64 as u64);
    let [u, v, w] = [x, y, z].map(|v| smooth(v - v.floor()));
    let corner = |i: u64, j: u64, k: u64| {
        let mut t = a.wrapping_add(i).wrapping_mul(0x9E3779B97F4A7C15)
            ^ b.wrapping_add(j).wrapping_mul(0xBF58476D1CE4E5B9)
            ^ c.wrapping_add(k).wrapping_mul(0x94D049BB133111EB);
        t = (t ^ (t >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        t = (t ^ (t >> 27)).wrapping_mul(0x94D049BB133111EB);
        (t ^ (t >> 31)) as f64 * (2. / u64::MAX as f64) - 1.
    };
    let row = |j, k| corner(0, j, k) * (1. - u) + corner(1, j, k) * u;
    let layer = |k| row(0, k) * (1. - v) + row(1, k) * v;
    layer(0) * (1. - w) + layer(1) * w
}

#[cfg(test)]
mod fold;
