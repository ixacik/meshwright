//! Portable vector labels. The outlines and the baked maps share one coverage
//! calculation, so a pick at a letter counter never selects the surrounding ink.
use super::{Canvas, Mask};
use crate::{Result, geometry::require};
use glam::Vec2;
use serde::Deserialize;
use ttf_parser::{Face, OutlineBuilder};

#[derive(Deserialize, Clone, Copy, PartialEq, Default)]
#[serde(rename_all = "snake_case")]
pub(super) enum Align {
    Left,
    #[default]
    Center,
    Right,
}

struct Outline {
    pen: Vec2,
    origin: Vec2,
    start: Vec2,
    scale: f32,
    tolerance: f32,
    edges: Vec<[Vec2; 2]>,
}

impl Outline {
    fn point(&self, x: f32, y: f32) -> Vec2 {
        self.origin + self.scale * Vec2::new(x, -y)
    }

    fn line(&mut self, p: Vec2) {
        if self.pen != p {
            self.edges.push([self.pen, p]);
            self.pen = p;
        }
    }

    // A second difference bounds the deviation of a Bezier from its chord.
    fn steps(&self, bend: f32) -> usize {
        (bend / self.tolerance).sqrt().ceil().clamp(1., 32.) as usize
    }
}

impl OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.pen = self.point(x, y);
        self.start = self.pen;
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.line(self.point(x, y))
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (a, b, c) = (self.pen, self.point(x1, y1), self.point(x, y));
        let n = self.steps((a - 2. * b + c).length() * 0.25);
        for i in 1..n {
            let t = i as f32 / n as f32;
            self.line(a.lerp(b, t).lerp(b.lerp(c, t), t));
        }
        self.line(c);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, c, d) = (
            self.pen,
            self.point(x1, y1),
            self.point(x2, y2),
            self.point(x, y),
        );
        let n = self.steps((a - 2. * b + c).length().max((b - 2. * c + d).length()) * 0.75);
        for i in 1..n {
            let t = i as f32 / n as f32;
            let mid = b.lerp(c, t);
            self.line(a.lerp(b, t).lerp(mid, t).lerp(mid.lerp(c.lerp(d, t), t), t));
        }
        self.line(d);
    }
    fn close(&mut self) {
        self.line(self.start);
    }
}

#[derive(Deserialize, Clone, PartialEq)]
#[serde(untagged)]
pub(super) enum Content {
    Single(String),
    Row(Vec<String>),
    Grid(Vec<Vec<String>>),
}

/// One material can carry a grid of distinct key legends. Lookup and edge
/// sampling operate only on the current cell, independent of atlas size.
pub(super) struct Labels {
    pub(super) cell: Vec2,
    columns: usize,
    labels: Vec<Option<Label>>,
}

impl Labels {
    pub(super) fn new(
        content: &Content,
        m: &Mask,
        canvas: &Canvas,
        anchor: Vec2,
        tile: Vec2,
    ) -> Result<Self> {
        let (columns, rows, strings): (usize, usize, Vec<&str>) = match content {
            Content::Single(s) => (1, 1, vec![s]),
            Content::Row(row) => (row.len(), 1, row.iter().map(String::as_str).collect()),
            Content::Grid(grid) => {
                let columns = grid.first().map_or(0, Vec::len);
                require(
                    grid.iter().all(|row| row.len() == columns),
                    "text grid needs equal row lengths",
                )?;
                (
                    columns,
                    grid.len(),
                    grid.iter().flatten().map(String::as_str).collect(),
                )
            }
        };
        require(
            (1..=256).contains(&strings.len()),
            "text atlas needs 1..256 cells",
        )?;
        let shape = Vec2::new(columns as f32, rows as f32);
        // Apply physical offsets after atlas subdivision so they retain their size.
        let anchor = anchor / shape + m.offset.unwrap_or_default();
        require(
            anchor.is_finite()
                && anchor.cmpge(Vec2::ZERO).all()
                && anchor.cmple(tile / shape).all(),
            "text offset places the anchor outside its cell",
        )?;
        let custom;
        let bytes: &[u8] = if let Some(path) = &m.font {
            custom = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
            &custom
        } else {
            include_bytes!("DejaVuSans-subset.ttf")
        };
        let face = Face::parse(bytes, 0)
            .map_err(|_| "invalid font. Supply an outline-based TTF or OTF")?;

        let mut labels = Vec::with_capacity(strings.len());
        let mut segments = 0;
        for text in strings {
            if text.is_empty() {
                labels.push(None);
                continue;
            }
            let label = Label::new(&face, text, m, canvas, anchor)?;
            segments += label.edges.len();
            require(
                segments <= 65536,
                "text atlas exceeds 65536 segments. Reduce font_size or density",
            )?;
            labels.push(Some(label));
        }
        require(segments > 0, "text needs at least one visible character")?;
        Ok(Self {
            cell: tile / shape,
            columns,
            labels,
        })
    }
    pub(super) fn distance(&self, p: Vec2) -> f32 {
        let pos = p / self.cell;
        let x = (pos.x as usize).min(self.columns - 1);
        let y = (pos.y as usize).min(self.labels.len() / self.columns - 1);
        self.labels[x + y * self.columns]
            .as_ref()
            .map_or(f32::INFINITY, |label| {
                label.distance(p - self.cell * Vec2::new(x as f32, y as f32))
            })
    }
}

struct Label {
    cap_height: Option<f32>,
    anchor: Vec2,
    inverse: Vec2,
    pivot: Vec2,
    ink: f32,
    min: Vec2,
    max: Vec2,
    bin_scale: f32,
    bins: Vec<Vec<usize>>,
    edges: Vec<[Vec2; 2]>,
}

impl Label {
    fn new(face: &Face, text: &str, m: &Mask, canvas: &Canvas, anchor: Vec2) -> Result<Self> {
        require(
            (1..=256).contains(&text.chars().count()),
            "text requires 1..256 characters",
        )?;
        let em = m.font_size.ok_or("text needs font_size")?;
        let tracking = m.tracking.unwrap_or_default();
        let ink = m.ink.unwrap_or_default();
        let rotate = m.rotate.unwrap_or_default();
        require(
            (1e-8..=1e5).contains(&em),
            "font_size must be in 1e-8..1e5 metres",
        )?;
        require(
            (0.0..=em).contains(&tracking),
            "tracking must be between zero and font_size",
        )?;
        require(
            ink.abs() <= em * 0.1,
            "absolute ink expansion must be at most 10% of font_size",
        )?;
        require(rotate.is_finite(), "rotate must be finite")?;
        let scale = em / face.units_per_em() as f32;
        let mut path = Outline {
            pen: Vec2::ZERO,
            origin: Vec2::ZERO,
            start: Vec2::ZERO,
            scale,
            tolerance: canvas.pitch.min_element() * 0.1,
            edges: Vec::new(),
        };
        for c in text.chars() {
            let glyph = face.glyph_index(c).ok_or_else(|| {
                format!("unsupported label character {c:?} (U+{:04X}). Supply a suitable font or image mask",c as u32)
            })?;
            face.outline_glyph(glyph, &mut path);
            path.origin.x +=
                face.glyph_hor_advance(glyph).unwrap_or_default() as f32 * scale + tracking;
            require(
                path.edges.len() <= 65536,
                "text exceeds 65536 segments. Shorten it or reduce font_size or density",
            )?;
        }
        let edges = path.edges;
        require(
            !edges.is_empty(),
            "text needs at least one visible character",
        )?;
        let mut min = Vec2::splat(f32::INFINITY);
        let mut max = -min;
        for &p in edges.iter().flatten() {
            min = min.min(p);
            max = max.max(p);
        }
        let mut pivot = 0.5 * (min + max);
        pivot.x = match m.align.unwrap_or_default() {
            Align::Left => min.x,
            Align::Center => pivot.x,
            Align::Right => max.x,
        };
        // Bucket along the text baseline. A vertical winding ray only needs the
        // bucket under the sample, plus the edge halo for antialiasing and strokes.
        let feather = m
            .feather
            .unwrap_or_default()
            .max(canvas.pitch.max_element());
        let halo = 0.5 * (feather + m.width.unwrap_or_default()) + ink.abs();
        require(halo.is_finite(), "text stroke or feather too large")?;
        min -= Vec2::splat(halo);
        max += Vec2::splat(halo);
        let count = ((max.x - min.x) / (0.25 * em + 2. * halo))
            .ceil()
            .clamp(1., 1024.) as usize;
        let bin_scale = count as f32 / (max.x - min.x);
        let bin = |x: f32| (((x - min.x) * bin_scale) as usize).min(count - 1);
        let mut bins = vec![vec![]; count];
        for (i, [a, b]) in edges.iter().enumerate() {
            for bucket in &mut bins[bin(a.x.min(b.x) - halo)..=bin(a.x.max(b.x) + halo)] {
                bucket.push(i);
            }
        }
        Ok(Self {
            anchor,
            cap_height: face.capital_height().map(|h| h as f32 * scale).or_else(|| {
                face.glyph_bounding_box(face.glyph_index('H')?)
                    .map(|b| b.y_max as f32 * scale)
            }),
            inverse: Vec2::from_angle(-rotate.to_radians()),
            pivot,
            ink,
            min,
            max,
            bin_scale,
            bins,
            edges,
        })
    }

    pub(super) fn distance(&self, p: Vec2) -> f32 {
        let p = self.inverse.rotate(p - self.anchor) + self.pivot;
        if p.cmplt(self.min).any() || p.cmpgt(self.max).any() {
            return f32::INFINITY;
        }
        let bin = (((p.x - self.min.x) * self.bin_scale) as usize).min(self.bins.len() - 1);
        let mut best = f32::INFINITY;
        let mut winding = 0;
        for &index in &self.bins[bin] {
            let [a, b] = self.edges[index];
            let ab = b - a;
            let t = ((p - a).dot(ab) / ab.length_squared()).clamp(0., 1.);
            best = best.min(p.distance_squared(a + ab * t));
            if (a.x > p.x) != (b.x > p.x) && p.y < a.y + ab.y * (p.x - a.x) / ab.x {
                winding += if a.x > b.x { 1 } else { -1 };
            }
        }
        let d = if winding == 0 {
            best.sqrt()
        } else {
            -best.sqrt()
        };
        d - self.ink
    }
}

impl Labels {
    pub(super) fn metrics(&self) -> Vec<serde_json::Value> {
        self.labels.iter().enumerate().filter_map(|(i,l)| {
            let label=l.as_ref()?;
            let cell=Vec2::new((i%self.columns) as f32,(i/self.columns) as f32);
            let origin=label.anchor + self.cell*cell;
            let rotation=Vec2::new(label.inverse.x,-label.inverse.y);
            let at=|p:Vec2| (origin + rotation.rotate(p-label.pivot))*1000.;
            let mut min=Vec2::splat(f32::INFINITY);
            let mut max=-min;
            for &p in label.edges.iter().flatten(){let v=at(p);min=min.min(v);max=max.max(v);}
            Some(serde_json::json!({"cell":cell,"ink_outline_mm":[min,max],"baseline_mm":at(Vec2::ZERO),
                "direction":rotation,"cap_height_mm":label.cap_height.map(|h|h*1000.)}))
        }).collect()
    }
}
