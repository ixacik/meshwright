//! Single-contour SVG path data, operating on the in-memory string only.
use super::{Path, Point, Result, Sampling, rotation};

struct Reader<'a> {
    text: &'a str,
    scale: f64,
}

impl Reader<'_> {
    fn sep(&mut self) {
        self.text = self.text.trim_start();
        if let Some(s) = self.text.strip_prefix(',') {
            self.text = s.trim_start();
        }
    }

    fn scalar(&mut self) -> Result<f64> {
        self.sep();
        let data = self.text.as_bytes();
        let mut i = usize::from(matches!(data.first(), Some(b'+' | b'-')));
        while data.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        if data.get(i) == Some(&b'.') {
            i += 1;
            while data.get(i).is_some_and(u8::is_ascii_digit) {
                i += 1;
            }
        }
        if matches!(data.get(i), Some(b'e' | b'E')) {
            i += 1;
            if matches!(data.get(i), Some(b'+' | b'-')) {
                i += 1;
            }
            while data.get(i).is_some_and(u8::is_ascii_digit) {
                i += 1;
            }
        }
        let number = self.text[..i]
            .parse::<f64>()
            .ok()
            .filter(|x| x.is_finite())
            .ok_or("expected SVG number")?;
        self.text = &self.text[i..];
        Ok(number)
    }

    fn length(&mut self) -> Result<f64> {
        Ok(self.scalar()? * self.scale)
    }

    fn point(&mut self, base: Point) -> Result<Point> {
        Ok(base + Point::new(self.length()?, self.length()?))
    }

    fn flag(&mut self) -> Result<bool> {
        self.sep();
        let Some(b @ (b'0' | b'1')) = self.text.as_bytes().first() else {
            return Err("expected SVG flag 0 or 1".into());
        };
        self.text = &self.text[1..];
        Ok(*b == b'1')
    }

    fn arc(&mut self, out: &mut Path, from: Point, base: Point, sample: Sampling) -> Result<Point> {
        let mut radii = self.point(Point::ZERO)?.abs();
        let rot = rotation(self.scalar()?);
        let large = self.flag()?;
        let sweep = self.flag()?;
        let to = self.point(base)?;
        if radii.min_element() == 0. || from == to {
            out.push(to)?;
            return Ok(to);
        }
        // Map the endpoints into a unit circle. The SVG flags select the
        // centre on one side of the chord, then the travel direction.
        let chord = Point::new(rot.x, -rot.y).rotate((from - to) / 2.);
        let scale = (chord / radii).length().max(1.);
        radii *= scale;
        let half = chord / radii;
        let sign = if large == sweep { 1. } else { -1. };
        let center = sign * half.perp().normalize() * (1. - half.length_squared()).max(0.).sqrt();
        let first = half - center;
        let last = -half - center;
        let mut delta = first.perp_dot(last).atan2(first.dot(last));
        if sweep && delta < 0. {
            delta += std::f64::consts::TAU;
        }
        if !sweep && delta > 0. {
            delta -= std::f64::consts::TAU;
        }
        if !center.is_finite() || !delta.is_finite() {
            return Err("invalid elliptical arc".into());
        }
        let n = sample.count(radii.max_element() * delta.powi(2))?;
        for i in 1..n {
            let unit = center + first.rotate(Point::from_angle(delta * i as f64 / n as f64));
            out.push((from + to) / 2. + rot.rotate(radii * unit))?;
        }
        out.push(to)?;
        Ok(to)
    }
}

pub(super) fn draw(text: &str, scale: f64, sample: Sampling, out: &mut Path) -> Result<()> {
    let mut r = Reader { text, scale };
    let mut cmd = ' ';
    let mut p = Point::ZERO;
    let mut handle = None;
    while !r.text.trim_start().is_empty() {
        r.text = r.text.trim_start();
        if let Some(c) = r.text.chars().next().filter(char::is_ascii_alphabetic) {
            cmd = c;
            r.text = &r.text[1..];
        }
        let op = cmd.to_ascii_uppercase();
        if out.0.is_empty() && op != 'M' {
            return Err("start with M or m".into());
        }
        let base = if cmd.is_ascii_lowercase() {
            p
        } else {
            Point::ZERO
        };
        let previous = handle.take();
        match op {
            'M' => {
                if !out.0.is_empty() {
                    return Err("use one svg_path per contour".into());
                }
                p = r.point(base)?;
                cmd = if cmd == 'M' { 'L' } else { 'l' };
            }
            'L' => p = r.point(base)?,
            'H' => p.x = base.x + r.length()?,
            'V' => p.y = base.y + r.length()?,
            'C' | 'Q' | 'S' | 'T' => {
                let cubic = matches!(op, 'C' | 'S');
                let first = if matches!(op, 'S' | 'T') {
                    previous
                        .filter(|(was_cubic, _)| *was_cubic == cubic)
                        .map_or(p, |(_, h)| 2. * p - h)
                } else {
                    r.point(base)?
                };
                let second = if cubic { r.point(base)? } else { first };
                let end = r.point(base)?;
                if cubic {
                    out.bezier(&[p, first, second, end], sample)?;
                } else {
                    out.bezier(&[p, first, end], sample)?;
                }
                handle = Some((cubic, second));
                p = end;
            }
            'A' => p = r.arc(out, p, base, sample)?,
            'Z' => {
                if !r.text.trim().is_empty() {
                    return Err("use one svg_path per contour".into());
                }
                break;
            }
            _ => return Err(format!("unsupported SVG command '{cmd}'")),
        }
        out.push(p)?;
    }
    Ok(())
}
