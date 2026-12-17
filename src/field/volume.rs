use super::Program;
use crate::{Mesh, Result, blend, geometry::require};
use glam::{DVec3, Vec3};
use rayon::prelude::*;
use serde::Deserialize;

#[derive(Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Implicit {
    pub program: Program,
    pub lo: Option<Vec3>,
    pub hi: Option<Vec3>,
    pub resolution: Option<usize>,
    pub axes: Option<[Vec<f32>; 3]>,
    #[serde(default)]
    pub refine: Vec<[f32; 7]>,
}

impl Implicit {
    fn lattice(&self, n: usize, lod: usize) -> Result<[Vec<f32>; 3]> {
        require(lod <= 2, "use LOD 0..2")?;
        if let Some(axes) = &self.axes {
            require(
                self.lo.is_none()
                    && self.hi.is_none()
                    && self.resolution.is_none()
                    && self.refine.is_empty(),
                "implicit accepts explicit axes or lo, hi, resolution, refine",
            )?;
            require(
                axes.iter().all(|v| (4..=1025).contains(&v.len())),
                "implicit axes need 4..1025 samples each",
            )?;
            return Ok(axes.clone());
        }
        let (Some(lo), Some(hi)) = (self.lo, self.hi) else {
            return Err("E200 implicit needs lo and hi bounds or explicit axes".into());
        };
        let size = hi - lo;
        require(
            size.is_finite() && size.min_element() > 0.,
            "implicit requires finite increasing bounds",
        )?;
        let res = self.resolution.unwrap_or_else(|| (2 * n).clamp(40, 160));
        require(
            (8..=768).contains(&res),
            "implicit resolution must be 8..768",
        )?;
        let scale = [1., 0.75, 0.5][lod];
        let pitch = size.max_element() / (scale * res as f32).max(8.);
        require(
            self.refine.len() <= 32
                && self.refine.iter().all(|row| {
                    row.iter().all(|v| v.is_finite())
                        && row[6] > 0.
                        && (0..3).all(|axis| row[axis + 3] > row[axis])
                }),
            "implicit refine expects at most 32 increasing [x0,y0,z0,x1,y1,z1,pitch] boxes with positive pitch",
        )?;
        let mut axes = [vec![], vec![], vec![]];
        for i in 0..3 {
            let cells = (size[i] / pitch).ceil().max(4.) as usize;
            require(cells <= 1024, "implicit axis exceeds 1024 cells")?;
            let step = size[i] / cells as f32;
            let mut divisions = vec![1usize; cells];
            for (j, m) in divisions.iter_mut().enumerate() {
                let start = lo[i] + step * j as f32;
                for row in &self.refine {
                    if start < row[i + 3] && start + step > row[i] {
                        *m = (*m).max((step * scale / row[6]).ceil().min(1025.) as usize);
                    }
                }
            }
            // Grade the transition to the base pitch, keeping each shared
            // lattice plane identical on either side of a refined interval.
            for j in 1..cells {
                divisions[j] = divisions[j].max(divisions[j - 1].div_ceil(2));
            }
            for j in (0..cells - 1).rev() {
                divisions[j] = divisions[j].max(divisions[j + 1].div_ceil(2));
            }
            require(
                divisions.iter().sum::<usize>() <= 1024,
                "implicit axis exceeds 1024 cells after refinement",
            )?;
            for (j, m) in divisions.into_iter().enumerate() {
                for k in 0..m {
                    axes[i].push(lo[i] + step * (j as f32 + k as f32 / m as f32));
                }
            }
            axes[i].push(hi[i]);
        }
        Ok(axes)
    }

    pub(crate) fn build(&self, n: usize, lod: usize) -> Result<Mesh> {
        let axes = self.lattice(n, lod)?;
        for axis in &axes {
            require(
                axis.windows(2).all(|w| {
                    let d = w[1] - w[0];
                    d.is_finite() && d > w[0].abs().max(w[1].abs()) * 8. * f32::EPSILON
                }),
                "implicit axes must be finite, increasing and well separated at f32 precision",
            )?;
        }
        let [nx, ny, nz] = axes.each_ref().map(Vec::len);
        let samples = nx * ny * nz;
        require(
            samples <= 32_000_000,
            "implicit exceeds 32M samples. Increase refine pitch or lower resolution",
        )?;
        let cost = self.program.cost() as u64;
        require(
            cost * samples as u64 <= 16_000_000_000,
            "implicit exceeds 16 billion work units. Reduce resolution or simplify the field",
        )?;
        let mut data = vec![0f32; samples];
        data.par_chunks_mut(nx)
            .enumerate()
            .try_for_each(|(i, row)| -> Result<()> {
                let y = axes[1][i % ny] as f64;
                let z = axes[2][i / ny] as f64;
                for (d, &x) in row.iter_mut().zip(&axes[0]) {
                    *d = self.program.eval(x as f64, y, z) as f32;
                    if !d.is_finite() {
                        return Err(format!(
                            "E200 non-finite implicit field at [{x},{y},{z}]. Check radii, widths and expression domains"
                        ));
                    }
                }
                Ok(())
            })?;
        let mut mesh = blend::extract_field(&axes, &data).map_err(|e| {
            e.replace(
                "SDF reaches volume boundary. Check input solids",
                "implicit surface reaches bounds. Leave two exterior samples on every side",
            )
            .replace("empty SDF result", "empty implicit result")
        })?;
        drop(data);
        // A central difference also handles arbitrary non-distance fields.
        // Project along the gradient, limiting steps at narrow or sharp features.
        require(
            cost * (samples as u64 + 7 * mesh.points.len() as u64) <= 24_000_000_000,
            "implicit projection exceeds work budget. Reduce resolution or simplify the field",
        )?;
        let targets = mesh
            .points
            .par_iter()
            .map(|&p| {
                let pitch = (0..3)
                    .map(|i| {
                        let axis = &axes[i];
                        let j = axis
                            .partition_point(|&x| x <= p[i])
                            .clamp(1, axis.len() - 1);
                        axis[j] - axis[j - 1]
                    })
                    .fold(f32::INFINITY, f32::min) as f64;
                let v = p.as_dvec3();
                let h = pitch * 0.1;
                let sample = |q: DVec3| self.program.eval(q.x, q.y, q.z);
                let grad = DVec3::from_array(
                    DVec3::AXES.map(|axis| sample(v + axis * h) - sample(v - axis * h)),
                ) / (2. * h);
                let step = -sample(v) * grad / grad.length_squared();
                if !step.is_finite() || !grad.is_finite() {
                    return (p, Vec3::ZERO);
                }
                (
                    (v + step.clamp_length_max(0.45 * pitch)).as_vec3(),
                    grad.normalize_or_zero().as_vec3(),
                )
            })
            .collect();
        blend::apply_targets(&mut mesh, targets);
        blend::map_surface(&mut mesh);
        Ok(mesh)
    }
}
