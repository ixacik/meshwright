//! Centre complete holes on the tile, including a half-step hexagonal lattice.
//! Only the nearest even and odd rows can contribute at any point.
use crate::{Result, geometry::require};
use glam::Vec2;

pub(crate) struct Perforation {
    start: Vec2,
    pitch: Vec2,
    last: Vec2,
    stagger: f32,
    radius: f32,
}

impl Perforation {
    pub(crate) fn new(
        tile: Vec2,
        diameter: f32,
        pitch: f32,
        stagger: f32,
        inset: f32,
    ) -> Result<Self> {
        require(
            (0.0..1.0).contains(&stagger) && inset.is_finite() && inset >= 0.,
            "invalid perforation stagger or inset",
        )?;
        let tile = tile - 2. * inset;
        require(
            diameter > 0.
                && diameter <= pitch
                && pitch.is_finite()
                && diameter <= tile.min_element(),
            "perforation diameter must be positive, fit the tile and be no greater than pitch",
        )?;
        let shift = stagger.min(1. - stagger);
        let pitch = Vec2::new(pitch, pitch * (1. - shift * shift).sqrt());
        let last = ((tile - diameter) / pitch + Vec2::splat(1e-5)).floor();
        require(
            last.max_element() < 4096.,
            "perforation exceeds 4096 holes on one axis. Increase pitch",
        )?;
        Ok(Self {
            start: (tile - last * pitch) * 0.5 + inset,
            pitch,
            last,
            stagger: if last.x > 0. { stagger } else { 0. },
            radius: diameter * 0.5,
        })
    }

    pub(crate) fn centers(&self) -> impl Iterator<Item = Vec2> + '_ {
        (0..=self.last.y as usize).flat_map(move |j| {
            let shift = if j % 2 == 1 { self.stagger } else { 0. };
            (0..=(self.last.x - shift).floor() as usize)
                .map(move |i| self.start + self.pitch * Vec2::new(i as f32 + shift, j as f32))
        })
    }

    pub(crate) fn distance(&self, p: Vec2) -> f32 {
        let q = (p - self.start) / self.pitch;
        let dist = |x: f32, y: f32| ((q - Vec2::new(x, y)) * self.pitch).length_squared();
        let col = q.x.round().clamp(0., self.last.x);
        if self.stagger == 0. || self.last.y == 0. {
            return dist(col, q.y.round().clamp(0., self.last.y)).sqrt() - self.radius;
        }
        let row = |offset: f32| {
            ((q.y - offset) * 0.5)
                .round()
                .clamp(0., ((self.last.y - offset) * 0.5).floor())
                * 2.
                + offset
        };
        let odd_col = (q.x - self.stagger).round().clamp(0., self.last.x - 1.) + self.stagger;
        dist(col, row(0.)).min(dist(odd_col, row(1.))).sqrt() - self.radius
    }
}
