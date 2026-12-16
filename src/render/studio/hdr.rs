//! Equirectangular Radiance RGBE in the same orientation as the web viewer.
use crate::Result;
use glam::Vec3;
use std::{
    f32::consts::{PI, TAU},
    fs::File,
    io::{BufRead, BufReader, Read},
};

pub(super) struct Panorama {
    width: usize,
    height: usize,
    pixels: Vec<Vec3>,
    // Three bands of irradiance, preconvolved with the cosine kernel.
    diffuse: [Vec3; 9],
    rotation: f32,
}
impl Panorama {
    pub fn read(path: &str) -> Result<Self> {
        let builtin: Option<&[u8]> = match path {
            "@studio" => Some(include_bytes!(
                "../../../viewer/web/light/studio_small_03.hdr"
            )),
            "@loft" => Some(include_bytes!(
                "../../../viewer/web/light/peppermint_powerplant.hdr"
            )),
            _ => None,
        };
        if let Some(bytes) = builtin {
            let mut env = Self::decode(bytes)?;
            let studio = path == "@studio";
            if studio {
                env.rotation = 0.86;
            }
            // Same calibration and highlight roll-off as the browser.
            for (i, p) in env.pixels.iter_mut().enumerate() {
                let v = (i / env.width) as f32 / env.height as f32;
                let u = (i % env.width) as f32 / env.width as f32;
                let bounce = if studio {
                    0.065
                        + 0.28
                            * (-(((u - 0.87) / 0.074).powi(2) + ((v - 0.41) / 0.24).powi(2))).exp()
                } else {
                    0.
                };
                *p *= if studio { 0.62 } else { 1.08 };
                *p = *p / (1. + p.max_element() / 48.) + Vec3::splat(bounce);
            }
            env.integrate();
            return Ok(env);
        }
        let file = File::open(path).map_err(|e| format!("{path}: {e}"))?;
        let mut env =
            Self::decode(BufReader::new(file)).map_err(|e| format!("E506 {path}: {e}"))?;
        env.integrate();
        Ok(env)
    }

    fn decode(mut input: impl BufRead) -> Result<Self> {
        let mut header = (&mut input).take(4096);
        let mut line = String::new();
        let err = "expected a Radiance RGBE image (-Y height +X width)";
        header.read_line(&mut line).map_err(|_| err)?;
        if !matches!(line.trim_end(), "#?RADIANCE" | "#?RGBE") {
            return Err(err.into());
        }
        loop {
            line.clear();
            if header.read_line(&mut line).map_err(|_| err)? == 0
                || line.starts_with("FORMAT=") && line.trim_end() != "FORMAT=32-bit_rle_rgbe"
            {
                return Err(err.into());
            }
            if line.starts_with("-Y ") {
                break;
            }
        }
        let fields: Vec<_> = line.split_whitespace().collect();
        let ["-Y", height, "+X", width] = fields[..] else {
            return Err(err.into());
        };
        let height: usize = height.parse().map_err(|_| err)?;
        let width: usize = width.parse().map_err(|_| err)?;
        if width == 0 || height == 0 || width > 32767 || width.saturating_mul(height) > 16777216 {
            return Err("use a nonempty HDR panorama up to 16 megapixels and width 32767".into());
        }
        let mut pixels = Vec::new();
        let mut data = vec![0u8; width * 4];
        let mut read = |dst: &mut [u8]| input.read_exact(dst).map_err(|_| "truncated HDR image");
        for _ in 0..height {
            let mut first = [0u8; 4];
            read(&mut first)?;
            let rle = width >= 8 && first == [2, 2, (width >> 8) as u8, width as u8];
            if rle {
                for channel in data.chunks_exact_mut(width) {
                    let mut row = channel;
                    while !row.is_empty() {
                        let mut byte = [0];
                        read(&mut byte)?;
                        let code = byte[0] as usize;
                        let n = if code > 128 { code - 128 } else { code };
                        if n == 0 || n > row.len() {
                            return Err("invalid HDR scanline length".into());
                        }
                        let (run, remaining) = row.split_at_mut(n);
                        if code > 128 {
                            read(&mut byte)?;
                            run.fill(byte[0]);
                        } else {
                            read(run)?;
                        }
                        row = remaining;
                    }
                }
            } else {
                data[..4].copy_from_slice(&first);
                read(&mut data[4..])?;
            }
            for x in 0..width {
                let get = |j: usize| data[if rle { j * width + x } else { x * 4 + j }];
                let rgb = Vec3::new(get(0) as f32, get(1) as f32, get(2) as f32);
                let scale = if get(3) == 0 {
                    0.
                } else {
                    2f32.powi(get(3) as i32 - 136)
                };
                pixels.push((rgb * scale).min(Vec3::splat(1e6)));
            }
        }
        Ok(Self {
            width,
            height,
            pixels,
            rotation: 0.,
            diffuse: [Vec3::ZERO; 9],
        })
    }

    // Addition theorem for the first three Legendre polynomials. The
    // normalized irradiance kernel is 1 + 2 P1(t) + 1.25 P2(t).
    fn basis(d: Vec3) -> [f32; 9] {
        let [x, y, z] = d.to_array();
        [
            1.,
            x,
            y,
            z,
            x * y,
            y * z,
            z * x,
            x * x - y * y,
            3. * z * z - 1.,
        ]
    }
    fn integrate(&mut self) {
        use glam::DVec3;
        let mut coeff = [DVec3::ZERO; 9];
        let mut weight = 0.;
        let azimuth: Vec<_> = (0..self.width)
            .map(|i| (((i as f32 + 0.5) / self.width as f32 - 0.5) * TAU - self.rotation).sin_cos())
            .collect();
        for (j, row) in self.pixels.chunks_exact(self.width).enumerate() {
            let (r, y) = ((j as f32 + 0.5) / self.height as f32 * PI).sin_cos();
            for (&rgb, &(sin, cos)) in row.iter().zip(&azimuth) {
                let v = rgb.as_dvec3() * r as f64;
                for (sum, b) in coeff
                    .iter_mut()
                    .zip(Self::basis(Vec3::new(r * cos, y, r * sin)))
                {
                    *sum += v * b as f64;
                }
                weight += r as f64;
            }
        }
        let factors = [1., 2., 2., 2., 3.75, 3.75, 3.75, 0.9375, 0.3125];
        self.diffuse = std::array::from_fn(|i| (coeff[i] * (factors[i] / weight)).as_vec3());
    }
    pub fn irradiance(&self, n: Vec3) -> Vec3 {
        self.diffuse
            .iter()
            .zip(Self::basis(n))
            .map(|(&v, b)| v * b)
            .sum::<Vec3>()
            .max(Vec3::ZERO)
    }

    pub fn sample(&self, dir: Vec3) -> Vec3 {
        let w = self.width as f32;
        let x = ((dir.z.atan2(dir.x) + self.rotation) / TAU + 0.5) * w - 0.5;
        let y = dir.y.clamp(-1., 1.).acos() / PI * self.height as f32 - 0.5;
        let row = |i: isize| {
            let offset = i.clamp(0, self.height as isize - 1) as usize * self.width;
            let col = (x.floor() as isize).rem_euclid(self.width as isize) as usize;
            self.pixels[offset + col]
                .lerp(self.pixels[offset + (col + 1) % self.width], x - x.floor())
        };
        let i = y.floor() as isize;
        row(i).lerp(row(i + 1), y - y.floor())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cosine_convolution_preserves_uniform_light_and_direction() {
        let mut env = Panorama {
            width: 128,
            height: 64,
            pixels: vec![Vec3::ONE; 128 * 64],
            rotation: 0.,
            diffuse: [Vec3::ZERO; 9],
        };
        env.integrate();
        for n in [Vec3::X, Vec3::Y, Vec3::Z] {
            assert!(env.irradiance(n).abs_diff_eq(Vec3::ONE, 0.001));
        }
        for name in ["@studio", "@loft"] {
            let p = Panorama::read(name).unwrap();
            assert!(p.irradiance(Vec3::Y).is_finite());
            assert!(p.irradiance(Vec3::Y).distance(p.irradiance(-Vec3::Y)) > 0.01);
        }
    }

    #[test]
    fn read_both_scanline_types_and_reject_bad_runs() {
        let mut data = b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 2 +X 8\n".to_vec();
        data.extend([2, 2, 0, 8, 136, 128, 136, 64, 136, 32, 136, 130]);
        data.extend([0, 0, 0, 0].repeat(8));
        let env = Panorama::decode(data.as_slice()).unwrap();
        assert_eq!(env.sample(Vec3::Y), Vec3::new(2., 1., 0.5));
        assert_eq!(env.sample(-Vec3::Y), Vec3::ZERO);
        assert!(Panorama::decode(&data[..data.len() - 1]).is_err());
        assert!(Panorama::decode(&b"#?RGBE\n-Y 1 +X 8\n\x02\x02\x00\x08\x89"[..]).is_err());
    }
}
