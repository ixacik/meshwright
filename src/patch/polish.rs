use super::{Deserialize, Grid, Result, Vec2, Vec3, fade, inside, require, unit};

#[derive(Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Polish {
    center: Vec2,
    radii: Vec2,
    strength: Option<f32>,
    iterations: Option<usize>,
    #[serde(default)]
    protect: Vec<[Vec2; 2]>,
}

impl Polish {
    fn weight(&self, q: Vec2) -> f32 {
        if self
            .protect
            .iter()
            .any(|[lo, hi]| lo.cmple(q).all() && hi.cmpge(q).all())
        {
            return 0.;
        }
        fade(((q - self.center) / self.radii).length())
    }

    pub(super) fn affects(&self, q: Vec2) -> bool {
        self.weight(q) > 0.
    }

    pub(super) fn sculpt(&self, grid: &mut Grid, out: Vec3) -> Result<()> {
        let strength = self.strength.unwrap_or(0.75);
        let iterations = self.iterations.unwrap_or(8);
        require(
            inside(self.center)
                && self.radii.is_finite()
                && self.radii.min_element() > 0.
                && unit(strength)
                && strength > 0.
                && (1..=64).contains(&iterations)
                && self.protect.len() <= 32
                && self
                    .protect
                    .iter()
                    .all(|[lo, hi]| inside(*lo) && inside(*hi) && lo.cmplt(*hi).all()),
            "polish needs a UV center, positive radii, strength in (0,1], 1..64 iterations and up to 32 ordered UV protection rectangles",
        )?;
        let (w, h) = (grid[0].len(), grid.len());
        let mut edits = vec![];
        // Preserve the boundary and adjacent tangent controls. Moving only
        // along out keeps every projected grid line and vertex in place.
        for j in 2..h - 2 {
            for i in 2..w - 2 {
                let q = Vec2::new(i as f32 / (w - 1) as f32, j as f32 / (h - 1) as f32);
                let scale = strength * self.weight(q) / 64.;
                if scale > 0. {
                    edits.push((i, j, scale));
                }
            }
        }
        let mut step = Vec::with_capacity(edits.len());
        for _ in 0..iterations {
            // A Jacobi step on squared Laplacian energy. The five-point
            // operator has spectral radius <=8, so its square is <=64.
            let delta = |i: usize, j: usize| {
                (grid[j][i - 1] + grid[j][i + 1] + grid[j - 1][i] + grid[j + 1][i]
                    - 4. * grid[j][i])
                    .dot(out)
            };
            for &(i, j, scale) in &edits {
                let d = delta(i - 1, j) + delta(i + 1, j) + delta(i, j - 1) + delta(i, j + 1)
                    - 4. * delta(i, j);
                step.push(d * scale);
            }
            for (&(i, j, _), d) in edits.iter().zip(step.drain(..)) {
                grid[j][i] -= out * d;
            }
        }
        Ok(())
    }
}
