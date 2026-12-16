//! Clip a chamfer locally. Each moved corner travels along its original
//! bisector. Its rise scales by the same amount, so the adjacent triangles
//! stay on their original 45 degree planes.
use super::*;

impl Wall {
    fn mark_folds(&self, marks: &mut [bool]) {
        if self.bevel == 0. {
            return;
        }
        let n = self.bottom.len();
        for (i, (a, b)) in edges(&self.mouth).enumerate() {
            let j = (i + 1) % n;
            let source = self.bottom[j] - self.bottom[i];
            // Leave a margin for the triangulator and for rounding when
            // computing tangent frames far from the origin.
            let base = self.bottom[i];
            if (b - a).dot(source) < 0.01 * source.length_squared()
                || orient(base, self.bottom[j], b) * orient(base, b, a) <= 0.
            {
                marks[i] = true;
                marks[j] = true;
            }
        }
        // A reversed short edge makes its two neighbors cross. Fix that
        // first so we do not also shrink the opposite ends of both neighbors.
        if marks.iter().any(|&v| v) {
            return;
        }
        for (i, (a, b)) in edges(&self.mouth).enumerate() {
            let j = (i + 1) % n;
            for (k, (c, d)) in edges(&self.mouth).enumerate().skip(i + 2) {
                if (k + 1) % n != i && crosses(a, b, c, d) {
                    marks[i] = true;
                    marks[j] = true;
                    marks[k] = true;
                    marks[(k + 1) % n] = true;
                }
            }
            for (c, d) in edges(&self.bottom) {
                if crosses(a, b, c, d) {
                    marks[i] = true;
                    marks[j] = true;
                }
            }
        }
    }

    fn mark_contact(&self, other: &Self, left: &mut [bool], right: &mut [bool]) {
        let bounds = |w: &Wall| {
            let (a, b) = bounds_2d(&w.bottom);
            let (c, d) = bounds_2d(&w.mouth);
            (a.min(c), b.max(d))
        };
        let (lo, hi) = bounds(self);
        let (min, max) = bounds(other);
        if hi.cmplt(min).any() || max.cmplt(lo).any() {
            return;
        }
        for (i, (a, b)) in edges(&self.mouth).enumerate() {
            for (j, (c, d)) in edges(&other.mouth).enumerate() {
                let x = (i + 1) % left.len();
                let y = (j + 1) % right.len();
                if crosses(a, b, c, d)
                    || crosses(a, b, other.bottom[j], other.bottom[y])
                    || crosses(c, d, self.bottom[i], self.bottom[x])
                    || crosses(a, b, other.bottom[j], c)
                    || crosses(c, d, self.bottom[i], a)
                {
                    left[i] = true;
                    left[x] = true;
                    right[j] = true;
                    right[y] = true;
                }
            }
        }
    }
}

pub(super) fn adapt(outer: &mut Wall, cuts: &mut [Wall]) -> Result<()> {
    for (i, cut) in cuts.iter().enumerate() {
        require(
            inside(cut.bottom[0], &outer.bottom) && !intersects(&outer.bottom, &cut.bottom),
            "plate cut reaches the edge before beveling. Move it inward",
        )?;
        for prior in &cuts[..i] {
            require(
                !inside(cut.bottom[0], &prior.bottom)
                    && !inside(prior.bottom[0], &cut.bottom)
                    && !intersects(&prior.bottom, &cut.bottom),
                "plate cuts touch or overlap before beveling. Separate their rims",
            )?;
        }
    }
    let mut walls = std::iter::once(outer).chain(cuts).collect::<Vec<_>>();
    for _ in 0..18 {
        let mut marks: Vec<_> = walls.iter().map(|w| vec![false; w.bottom.len()]).collect();
        for (i, w) in walls.iter().enumerate() {
            let (left, right) = marks.split_at_mut(i);
            w.mark_folds(&mut right[0]);
            for (other, mark) in walls[..i].iter().zip(left) {
                w.mark_contact(other, &mut right[0], mark);
            }
        }
        let mut changed = false;
        for (w, marks) in walls.iter_mut().zip(marks) {
            for (i, marked) in marks.into_iter().enumerate() {
                if marked && w.bevel > 0. {
                    w.widths[i] *= 0.5;
                    w.mouth[i] = w.mouth[i].lerp(w.bottom[i], 0.5);
                    changed = true;
                }
            }
        }
        if !changed {
            for wall in &walls {
                require(
                    simple(&wall.mouth),
                    "plate bevel leaves a degenerate outline",
                )?;
            }
            return Ok(());
        }
    }
    Err("E200 cannot fit a stable bevel. Increase clearance or remove tiny outline edges".into())
}
