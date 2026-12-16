//! Pure value constructors. The compiler sees ordinary point arrays in metres,
//! including when the same curve is used for a mask, hole and loft section.
use super::{Args, Bindings, Parser, Result, Value, number, scalar};
use glam::DVec2 as Point;

// This is a front-end bound. A consumer such as profile_loft may require fewer.
const LIMIT: usize = 4096;

fn params(name: &str) -> Option<&'static [&'static str]> {
    Some(match name {
        "sin" | "cos" | "tan" | "sqrt" | "abs" => &["value"],
        "min" | "max" | "intersect2" | "subtract2" | "union2" => &["a", "b"],
        "atan2" => &["y", "x"],
        "clamp" => &["value", "lo", "hi"],
        "path" => &[], // variadic
        "line" => &["start", "end"],
        "coil" => &[
            "path",
            "radius",
            "pitch",
            "leads",
            "tolerance",
            "up",
            "phase",
        ],
        "arc" => &["center", "radius", "start", "end", "steps", "tolerance"],
        "rounded_rect" => &["width", "depth", "radius", "steps", "center", "tolerance"],
        "bezier" => &["points", "steps", "tolerance"],
        "spline2" => &["points", "steps", "closed", "tangents", "tolerance"],
        "svg_path" => &["data", "scale", "steps", "tolerance"],
        "transform2" => &["points", "scale", "rotate", "offset"],
        "mirror2" => &["points", "axis", "join"],
        "reverse2" => &["points"],
        "offset2" => &["points", "distance"],
        _ => return None,
    })
}

pub(super) fn known(name: &str) -> bool {
    params(name).is_some() || super::math::known(name)
}

pub(super) fn parse(p: &mut Parser<'_>, name: &str, depth: usize) -> Result<Value> {
    evaluate(p, name, depth).map_err(|e| format!("{name}: {e}"))
}

fn evaluate(p: &mut Parser<'_>, name: &str, depth: usize) -> Result<Value> {
    if super::math::known(name) {
        return super::math::evaluate(p, name, depth);
    }
    let mut out = Path::default();
    if name == "path" {
        p.expect("(")?;
        while !p.eat(")") {
            let item = p.expr(0, depth + 1)?;
            if item.get(0).is_some_and(Value::is_number) {
                out.push(point(&item)?)?;
            } else {
                for q in points(&item)? {
                    out.push(q)?;
                }
            }
            if !p.eat(",") {
                p.expect(")")?;
                break;
            }
        }
        return out.finish();
    }
    let keys = params(name).unwrap();
    if matches!(
        name,
        "sin" | "cos" | "tan" | "sqrt" | "abs" | "min" | "max" | "atan2" | "clamp"
    ) {
        let mut values = [const { Value::Null }; 3];
        fixed_args(p, name, keys, &mut values, depth)?;
        let x = scalar(&values[0])?;
        let y = || scalar(&values[1]);
        return number(match name {
            "sin" => rotation(x).y,
            "cos" => rotation(x).x,
            "tan" => x.to_radians().tan(),
            "sqrt" => x.sqrt(),
            "abs" => x.abs(),
            "min" => x.min(y()?),
            "max" => x.max(y()?),
            "atan2" => x.atan2(y()?).to_degrees(),
            _ => {
                let (lo, hi) = (y()?, scalar(&values[2])?);
                if lo > hi {
                    return Err("lo exceeds hi".into());
                }
                x.clamp(lo, hi)
            }
        });
    }
    let args = p.args_at_depth(keys, depth)?;
    let arg = |key: &str| args.get(key).ok_or_else(|| format!("missing '{key}'"));
    let num = |key: &str| scalar(arg(key)?);
    let xy = |key: &str| point(arg(key)?);
    let sample = |i| Sampling::new(&args, i);
    match name {
        "intersect2" | "subtract2" | "union2" => return clip::apply(name, arg("a")?, arg("b")?),
        "coil" => return coil::build(&args),
        "line" => {
            out.push(xy("start")?)?;
            out.push(xy("end")?)?;
        }
        "arc" => {
            let r = num("radius")?;
            if r <= 0. {
                return Err("positive radius required".into());
            }
            out.arc(xy("center")?, r, num("start")?, num("end")?, sample(None)?)?;
        }
        "rounded_rect" => {
            let (w, d) = (num("width")?, num("depth")?);
            let shape = arg("radius")?;
            let center = args
                .get("center")
                .map(point)
                .transpose()?
                .unwrap_or_default();
            let mut r = [0.; 4];
            for (i, v) in r.iter_mut().enumerate() {
                *v = component(shape, Some(i))?;
            }
            if r.iter().any(|&v| v < 0.)
                || w <= 0.
                || d <= 0.
                || (0..4).any(|i| r[i] + r[(i + 1) % 4] > if i % 2 == 0 { d } else { w })
            {
                return Err(
                    "positive spans and nonnegative, non-overlapping corner radii required".into(),
                );
            }
            for (i, (&r, signs)) in r
                .iter()
                .zip([(1., -1.), (1., 1.), (-1., 1.), (-1., -1.)])
                .enumerate()
            {
                let c = center + Point::new(signs.0 * (w / 2. - r), signs.1 * (d / 2. - r));
                let a = 90. * i as f64;
                let sampling = sample(Some(i))?;
                if r == 0. {
                    out.push(c)?;
                } else {
                    out.arc(c, r, a - 90., a, sampling)?;
                }
            }
        }
        "bezier" => out.bezier(&points(arg("points")?)?, sample(None)?)?,
        "spline2" => {
            let closed = match args.get("closed") {
                Some(v) => v.as_bool().ok_or("closed expects a boolean")?,
                None => false,
            };
            let knots = points(arg("points")?)?;
            let tangents = args.get("tangents").map(points).transpose()?;
            out.spline(&knots, closed, tangents.as_deref(), sample(None)?)?;
        }
        "svg_path" => {
            let data = arg("data")?
                .as_str()
                .ok_or("expected SVG path data string")?;
            let scale = args.get("scale").map(scalar).transpose()?.unwrap_or(1.);
            if scale <= 0. {
                return Err("positive scale required".into());
            }
            svg::draw(data, scale, sample(None)?, &mut out)?;
        }
        "transform2" => {
            let scale = match args.get("scale") {
                Some(v) if v.is_number() => Point::splat(scalar(v)?),
                Some(v) => point(v)?,
                None => Point::ONE,
            };
            let angle = args.get("rotate").map(scalar).transpose()?.unwrap_or(0.);
            let offset = args
                .get("offset")
                .map(point)
                .transpose()?
                .unwrap_or_default();
            let rot = rotation(angle);
            for q in points(arg("points")?)? {
                out.push(rot.rotate(q * scale) + offset)?;
            }
        }
        "mirror2" => {
            let axis = match arg("axis")?.as_str() {
                Some("x") => Point::new(-1., 1.),
                Some("z" | "y") => Point::new(1., -1.),
                _ => return Err("expected axis x, y or z".into()),
            };
            let mut points = points(arg("points")?)?;
            if let Some(join) = args.get("join")
                && join.as_bool().ok_or("expected boolean for join")?
            {
                for &q in &points {
                    out.push(q)?;
                }
                points.reverse();
            }
            for q in points {
                out.push(q * axis)?;
            }
        }
        "reverse2" => {
            for q in points(arg("points")?)?.into_iter().rev() {
                out.push(q)?;
            }
        }
        "offset2" => return clip::offset(arg("points")?, num("distance")?),
        _ => unreachable!(),
    }
    out.finish()
}

fn point(v: &Value) -> Result<Point> {
    let [x, y] = v.as_array().map(Vec::as_slice).unwrap_or_default() else {
        return Err("expected a 2D point".into());
    };
    Ok(Point::new(scalar(x)?, scalar(y)?))
}

fn points(v: &Value) -> Result<Vec<Point>> {
    let list = v.as_array().ok_or("expected a list of 2D points")?;
    if !(1..=LIMIT).contains(&list.len()) {
        return Err(format!("expected 1..{LIMIT} points"));
    }
    list.iter().map(point).collect()
}

fn component(v: &Value, corner: Option<usize>) -> Result<f64> {
    if let Some(i) = corner
        && let Some(a) = v.as_array()
    {
        if a.len() != 4 {
            return Err("expected one value or four corner values".into());
        }
        return scalar(&a[i]);
    }
    scalar(v)
}

#[derive(Clone, Copy)]
enum Sampling {
    Fixed(usize),
    Tolerance(f64),
}

impl Sampling {
    fn new(args: &Args, corner: Option<usize>) -> Result<Self> {
        if let Some(t) = args.get("tolerance") {
            if args.contains_key("steps") || scalar(t)? <= 0. {
                return Err("supply either steps or a positive tolerance".into());
            }
            return Ok(Self::Tolerance(scalar(t)?));
        }
        let n = args
            .get("steps")
            .map(|v| component(v, corner))
            .transpose()?
            .unwrap_or(8.);
        if n.fract() != 0. || n < 1. || n >= LIMIT as f64 {
            return Err(format!("steps must be a positive integer below {LIMIT}"));
        }
        Ok(Self::Fixed(n as usize))
    }

    // Linear interpolation error is at most max |p''| / (8 * steps²).
    fn count(self, max_second_derivative: f64) -> Result<usize> {
        let n = match self {
            Self::Fixed(n) => n,
            Self::Tolerance(t) => {
                ((max_second_derivative / (8. * t)).sqrt().ceil() as usize).max(1)
            }
        };
        if n >= LIMIT {
            return Err("tolerance too small. Increase tolerance or specify steps".into());
        }
        Ok(n)
    }
}

fn rotation(deg: f64) -> Point {
    match deg.rem_euclid(360.) {
        0. => Point::X,
        90. => Point::Y,
        180. => -Point::X,
        270. => -Point::Y,
        angle => Point::from_angle(angle.to_radians()),
    }
}

#[derive(Default)]
struct Path(Vec<Point>);

impl Path {
    fn push(&mut self, q: Point) -> Result<()> {
        if !q.as_vec2().is_finite() {
            return Err("non-finite point or coordinate out of range".into());
        }
        if self.0.last().is_none_or(|p| p.as_vec2() != q.as_vec2()) {
            if self.0.len() >= LIMIT {
                return Err(format!("curve exceeds {LIMIT} points"));
            }
            self.0.push(q);
        }
        Ok(())
    }

    fn finish(mut self) -> Result<Value> {
        if self.0.len() > 1 && self.0[0].as_vec2() == self.0.last().unwrap().as_vec2() {
            self.0.pop();
        }
        if self.0.len() < 2 {
            return Err("expected at least two distinct points".into());
        }
        serde_json::to_value(self.0).map_err(|e| e.to_string())
    }

    fn arc(&mut self, center: Point, r: f64, start: f64, end: f64, sample: Sampling) -> Result<()> {
        let sweep = end - start;
        if sweep == 0. || sweep.abs() > 360. {
            return Err("arc sweep must be nonzero and at most 360 degrees".into());
        }
        let n = sample.count(r * sweep.to_radians().powi(2))?;
        let n = if sweep.abs() == 360. {
            if n < 3 && matches!(sample, Sampling::Fixed(_)) {
                return Err("a circle requires at least three steps".into());
            }
            n.max(3)
        } else {
            n
        };
        for i in 0..=n {
            let a = if i == n {
                if sweep.abs() == 360. { start } else { end }
            } else {
                start + sweep * i as f64 / n as f64
            };
            self.push(center + r * rotation(a))?;
        }
        Ok(())
    }

    fn bezier(&mut self, p: &[Point], sample: Sampling) -> Result<()> {
        if !(3..=4).contains(&p.len()) {
            return Err("provide three quadratic or four cubic control points".into());
        }
        let d = (p.len() - 1) as f64;
        let max_d2 = p
            .windows(3)
            .map(|w| (w[0] - 2. * w[1] + w[2]).length())
            .fold(0., f64::max)
            * d
            * (d - 1.);
        let steps = sample.count(max_d2)?;
        for i in 0..=steps {
            let t = i as f64 / steps as f64;
            let a = p[0].lerp(p[1], t);
            let b = p[1].lerp(p[2], t);
            let q = if p.len() == 3 {
                a.lerp(b, t)
            } else {
                a.lerp(b, t).lerp(b.lerp(p[2].lerp(p[3], t), t), t)
            };
            self.push(q)?;
        }
        Ok(())
    }

    // Uniform Catmull–Rom defaults. Use a single Hermite derivative at each
    // knot so both neighboring Bezier spans agree there, including the seam.
    fn spline(
        &mut self,
        p: &[Point],
        closed: bool,
        tangents: Option<&[Point]>,
        sample: Sampling,
    ) -> Result<()> {
        let n = p.len();
        if n < if closed { 3 } else { 2 }
            || p.windows(2).any(|w| w[0] == w[1])
            || (closed && p[0] == p[n - 1])
        {
            return Err(
                "supply distinct adjacent knots and omit the repeated closing point".into(),
            );
        }
        if let Some(t) = tangents
            && t.len() != n
            && (closed || t.len() != 2)
        {
            return Err(
                "use one tangent per knot or two endpoint tangents on an open spline".into(),
            );
        }
        let derivative = |i: usize| {
            if let Some(t) = tangents {
                if t.len() == n {
                    return t[i];
                }
                if i == 0 {
                    return t[0];
                }
                if i == n - 1 {
                    return t[1];
                }
            }
            let prev = p[(i + n - 1) % n];
            let next = p[(i + 1) % n];
            if !closed && i == 0 {
                next - p[i]
            } else if !closed && i == n - 1 {
                p[i] - prev
            } else {
                (next - prev) * 0.5
            }
        };
        let spans = if closed { n } else { n - 1 };
        for i in 0..spans {
            let j = (i + 1) % n;
            self.bezier(
                &[
                    p[i],
                    p[i] + derivative(i) / 3.,
                    p[j] - derivative(j) / 3.,
                    p[j],
                ],
                sample,
            )?;
        }
        Ok(())
    }
}

mod clip;
mod coil;
mod svg;

// Share one budget across includes, loops and calls. Counting returned values
// also bounds nested helpers that repeatedly duplicate their input arrays.
#[derive(Default)]
pub(super) struct Budget {
    pub(super) cache: super::math::cache::Cache,
    pub(super) live: Option<super::eval_cache::Pass>,
    pub(super) calls: std::cell::Cell<usize>,
    pub(super) values: std::cell::Cell<usize>,
    pub(super) query_points: std::cell::Cell<usize>,
}
impl Budget {
    pub(super) fn query(&self, count: usize) -> Result<()> {
        let total = self.query_points.get().saturating_add(count);
        if total > 16_777_216 {
            return Err("path/grid query budget exceeded (16777216 points), reduce the grid or number of queries".into());
        }
        self.query_points.set(total);
        Ok(())
    }
    fn charge(&self, value: &Value, name: &str) -> Result<()> {
        let total = self.values.get().saturating_add(size(value));
        if total > 8_388_608 {
            return Err(format!("function output limit exceeded in {name}"));
        }
        self.values.set(total);
        Ok(())
    }
}

fn size(value: &Value) -> usize {
    1 + value.as_array().map_or(0, |a| a.iter().map(size).sum())
}

pub(super) fn call(
    p: &mut Parser<'_>,
    name: &str,
    function: &super::Template,
    depth: usize,
) -> Result<Value> {
    if function.params.len() <= 8 {
        let mut storage = [const { Value::Null }; 8];
        let values = &mut storage[..function.params.len()];
        fixed_args(p, name, &function.params, values, depth)?;
        return invoke(
            p,
            name,
            function,
            depth,
            Bindings::Positional(&function.params, values),
        );
    }
    let params = function
        .params
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>();
    let args = p.args_at_depth(&params, depth)?;
    if args.len() != params.len() {
        return Err(format!("{name} expects {}", params.join(", ")));
    }
    invoke(p, name, function, depth, Bindings::Named(&args))
}

// Every parameter here is mandatory. Store arguments in declaration order
// even when a caller uses the keyword spelling.
fn fixed_args(
    p: &mut Parser<'_>,
    name: &str,
    params: &[impl AsRef<str>],
    values: &mut [Value],
    depth: usize,
) -> Result<()> {
    p.expect("(")?;
    let mut count = 0;
    let mut named = false;
    let labels = || {
        params
            .iter()
            .map(AsRef::as_ref)
            .collect::<Vec<_>>()
            .join(", ")
    };
    while !p.eat(")") {
        let slot = if p.tokens.get(1).is_some_and(|s| s == "=") {
            named = true;
            let key = p.name()?;
            p.expect("=")?;
            let index = params
                .iter()
                .position(|s| s.as_ref() == key)
                .ok_or_else(|| format!("unknown argument '{key}'. Expected {}", labels()))?;
            if !values[index].is_null() {
                return Err(format!("duplicate argument '{key}'"));
            }
            index
        } else {
            if named {
                return Err("positional argument after keyword".into());
            }
            if count >= params.len() {
                return Err("too many arguments".into());
            }
            count
        };
        values[slot] = p.expr(0, depth + 1)?;
        count += 1;
        if !p.eat(",") {
            p.expect(")")?;
            break;
        }
    }
    if count != params.len() {
        return Err(format!("{name} expects {}", labels()));
    }
    Ok(())
}

pub(super) fn invoke(
    p: &Parser<'_>,
    name: &str,
    function: &super::Template,
    depth: usize,
    args: Bindings<'_>,
) -> Result<Value> {
    let budget = p.functions;
    if p.calls >= 16 || budget.calls.get() >= 2_097_152 {
        return Err(format!(
            "recursive function or function expansion limit exceeded in {name}"
        ));
    }
    budget.calls.set(budget.calls.get() + 1);
    let key = super::math::cache::Key::new(function, args);
    if let Some(key) = key
        && let Some(found) = budget.cache.lookup(key)
    {
        budget.charge(&found, name)?;
        return Ok(found);
    }
    let mut body = Parser {
        vars: p.vars,
        components: p.components,
        functions: budget,
        bindings: Some(args),
        calls: p.calls + 1,
        tokens: &function.body,
    };
    let value = body
        .expr(0, depth + 1)
        .and_then(|v| body.end().map(|_| v))
        .map_err(|e| format!("in {name}: {e}"))?;
    budget.charge(&value, name)?;
    if let Some(key) = key {
        budget.cache.remember(key, &value)
    }
    Ok(value)
}
