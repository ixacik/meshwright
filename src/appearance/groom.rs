//! Stratify the dominant projection of each face in a fixed local lattice.
//! A density per square metre keeps an unchanged region stable across edits.
//! No RNG stream or prefix sums depend on how many earlier triangles survived.
use super::{Asset, Mesh, Result, Scene, Strands, Vec2, Vec3};
use serde_json::{Value, json};
use std::io::{BufWriter, Write};
use std::path::Path;

fn hash(mut h: u32) -> u32 {
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846ca68b);
    h ^ (h >> 16)
}
fn rand(seed: u32, channel: u32) -> f32 {
    ((hash(seed.wrapping_add(channel)) >> 8) as f32 + 0.5) * (1. / 16777216.)
}
struct Strand {
    points: [Vec3; 4],
    radius: f32,
    color: Vec3,
    normal: Vec3,
}

impl Strands {
    pub(super) fn population(&self, mesh: &Mesh) -> Result<(f64, f64)> {
        let area: f64 = mesh
            .triangles
            .iter()
            .map(|tri| {
                let [a, b, c] = tri.map(|i| mesh.points[i].as_dvec3());
                0.5 * (b - a).cross(c - a).length()
            })
            .sum();
        let density = self
            .density
            .map_or_else(|| self.count.unwrap_or(0) as f64 / area, f64::from);
        if !(density > 0. && density.is_finite() && area > 0. && area.is_finite()) {
            return Err("strands needs a nonempty finite host".into());
        }
        Ok((density, density * area))
    }

    fn generate(
        &self,
        mesh: &Mesh,
        scale: f64,
        mut emit: impl FnMut(Strand) -> Result<()>,
    ) -> Result<usize> {
        // Every dominant projection covers at least 1/sqrt(3) of the real area.
        // Over-sample by sqrt(3), then thin the lattice by the true area ratio.
        let (density, _) = self.population(mesh)?;
        let freq = (density * scale * 3f64.sqrt()).sqrt() as f32;
        let mut budget = 120_000_000usize;
        let mut count = 0;
        for (face, &tri) in mesh.triangles.iter().enumerate() {
            let [a, b, c] = tri.map(|i| mesh.points[i]);
            let normal = (b - a).cross(c - a).normalize_or_zero().abs();
            let axis = normal.max_position();
            let project = |p: Vec3| Vec2::new(p[(axis + 1) % 3], p[(axis + 2) % 3]) * freq;
            let [u, v, w] = [a, b, c].map(project);
            let low = u.min(v).min(w).floor();
            let high = u.max(v).max(w).floor();
            if !low.is_finite()
                || !high.is_finite()
                || low.abs().max(high.abs()).max_element() > 4_000_000.
            {
                return Err(
                    "strand lattice too fine at this local origin. Recenter or lower density"
                        .into(),
                );
            }
            let low = low.as_ivec2();
            let high = high.as_ivec2();
            let span = high - low;
            let cells = (span.x as usize + 1) * (span.y as usize + 1);
            budget=budget.checked_sub(cells).ok_or(
                "strand lattice exceeds 120M candidate cells. Reduce density or split long sliver faces"
            )?;
            let det = (v - u).perp_dot(w - u);
            if det == 0. {
                continue;
            }
            let [i, j, k] = tri.map(|q| mesh.fields.guides[q]);
            let [na, nb, nc] = mesh.normals[face];
            let base = self.seed ^ hash(axis as u32);
            for y in low.y..=high.y {
                let row = base ^ hash(y as u32);
                for x in low.x..=high.x {
                    let seed = hash(row ^ hash((x as u32).wrapping_add(0x9e3779b9)));
                    let sample = Vec2::new(x as f32 + rand(seed, 0), y as f32 + rand(seed, 1));
                    let t = (sample - u).perp_dot(w - u) / det;
                    let r = (v - u).perp_dot(sample - u) / det;
                    let s = 1. - t - r;
                    if t < 0. || r < 0. || s < 0. {
                        continue;
                    }
                    let lerp = |a: f32, b: f32, c: f32| a * s + b * t + c * r;
                    let mask = lerp(i.mask, j.mask, k.mask);
                    if rand(seed, 2) * normal[axis] * 3f32.sqrt() >= mask {
                        continue;
                    }
                    let length = lerp(i.length, j.length, k.length)
                        * (1. + self.jitter * (2. * rand(seed, 3) - 1.));
                    if length <= 0. {
                        continue;
                    }
                    let p = a * s + b * t + c * r;
                    let n = (na * s + nb * t + nc * r).normalize_or_zero();
                    let f = i.flow * s + j.flow * t + k.flow * r;
                    let tangent = (f - n * f.dot(n)).normalize_or_zero();
                    let random =
                        Vec3::new(rand(seed, 4), rand(seed, 5), rand(seed, 6)) * 2. - Vec3::ONE;
                    let tuft = (p / length).round() * length - p;
                    let bend = tuft * (self.clump / length) + random * self.jitter;
                    let bend = bend - n * bend.dot(n);
                    let lift = lerp(i.lift, j.lift, k.lift);
                    let axis = if tangent == Vec3::ZERO {
                        n
                    } else {
                        (tangent + n * lift).normalize_or_zero()
                    };
                    let side = n.cross(axis + bend).normalize_or_zero();
                    let points = [0., 0.33, 0.67, 1.].map(|t: f32| {
                        p + length
                            * (axis * t
                                + bend * (t * t)
                                + side * (self.curl * t * (1. - t) * 2.)
                                + n * (0.2 * t * (1. - t)))
                    });
                    if let Some(avoid) = &self.avoid {
                        let mut excluded = false;
                        for control in points {
                            if avoid.at(control)? > 0. {
                                excluded = true;
                                break;
                            }
                        }
                        if excluded {
                            continue;
                        }
                    }
                    let color = mesh.finish_at(face, Vec3::new(s, t, r), 0.).truncate()
                        * mesh.instance_tint.unwrap_or(Vec3::ONE)
                        * (1. + (rand(seed, 7) - 0.5) * self.jitter * 1.6);
                    let radius = self.radius * (1. + self.jitter * (rand(seed, 8) - 0.5));
                    if points.iter().any(|q| !q.is_finite()) {
                        return Err("strand shape overflow".into());
                    }
                    count += 1;
                    if count > 4_200_000 {
                        return Err("strand output exceeds 4.2M curves".into());
                    }
                    emit(Strand {
                        points,
                        radius,
                        color,
                        normal: n,
                    })?;
                }
            }
        }
        Ok(count)
    }

    /// Interleaved position, normal, tint. One line per approximate preview hair.
    pub(crate) fn preview(&self, mesh: &Mesh, scale: f64) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.generate(mesh, scale, |strand| {
            for p in [strand.points[0], strand.points[3]] {
                for v in [p, strand.normal, strand.color] {
                    bytes.extend(v.to_array().into_iter().flat_map(f32::to_le_bytes));
                }
            }
            Ok(())
        })?;
        Ok(bytes)
    }
}

/// Write one packed batch per host directly into a private Blender staging
/// directory. 20 little-endian floats per curve: 4 xyz, 4 radii, 1 linear RGBA.
pub fn write_grooms(asset: &Asset, scene: &Scene, dir: &Path, scale: f64) -> Result<Vec<Value>> {
    if !(0.0..=1.).contains(&scale) {
        return Err("groom scale must be 0..1".into());
    }
    let mut batches = vec![];
    if scale == 0. {
        return Ok(batches);
    }
    for (id, part) in &scene.parts {
        let m = &asset.materials[&part.material];
        let Some(s) = &m.strands else { continue };
        let file = format!("groom-{}.bin", batches.len());
        let target = std::fs::File::create_new(dir.join(&file)).map_err(|e| e.to_string())?;
        let mut stream = BufWriter::new(target);
        let tint = crate::spec::hex_linear(&m.color);
        let n = s
            .generate(&part.mesh, scale, |strand| {
                let mut values = [0f32; 20];
                for (dst, p) in values[..12]
                    .as_chunks_mut::<3>()
                    .0
                    .iter_mut()
                    .zip(strand.points)
                {
                    dst.copy_from_slice(&p.to_array());
                }
                values[12..16]
                    .copy_from_slice(&[0.8, 1., 0.72, s.taper].map(|v| v * strand.radius));
                values[16..20].copy_from_slice(&(tint * strand.color).extend(1.).to_array());
                for v in values {
                    stream
                        .write_all(&v.to_le_bytes())
                        .map_err(|e| e.to_string())?;
                }
                Ok(())
            })
            .map_err(|e| format!("{id}.strands: {e}"))?;
        stream.flush().map_err(|e| e.to_string())?;
        batches.push(json!({"host":id,"file":file,"count":n,"roughness":m.roughness}));
    }
    Ok(batches)
}
