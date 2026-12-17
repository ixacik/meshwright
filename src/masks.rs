//! Bake named masks in one local UV tile. Distances and height gradients
//! use the authored physical dimensions, independent of texture density.
pub(crate) mod perforation;
mod text;
use crate::{
    Result,
    geometry::require,
    spec::{Material, hex_linear},
    texture::{Image, Textures, byte, srgb},
};
use glam::{UVec2, Vec2, Vec3};
use rayon::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeSet, path::PathBuf};

#[derive(Deserialize, Default, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Blend {
    #[default]
    Over,
    Add,
    Multiply,
}

#[derive(Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Mask {
    pub id: String,
    path: Option<Vec<Vec2>>,
    polygon: Option<Vec<Vec2>>,
    circle: Option<Vec2>,
    radius: Option<f32>,
    rect: Option<[Vec2; 2]>,
    gradient: Option<[Vec2; 2]>,
    pub(crate) image: Option<PathBuf>,
    text: Option<text::Content>,
    pub(crate) font: Option<PathBuf>,
    inset: Option<f32>,
    font_size: Option<f32>,
    at: Option<Vec2>,
    offset: Option<Vec2>,
    align: Option<text::Align>,
    tracking: Option<f32>,
    ink: Option<f32>,
    rotate: Option<f32>,
    perforation: Option<f32>,
    pitch: Option<f32>,
    stagger: Option<f32>,
    width: Option<f32>,
    feather: Option<f32>,
    repeat: Option<UVec2>,
    #[serde(default)]
    mirror: bool,
    opacity: Option<f32>,
    #[serde(default)]
    blend: Blend,
    color: Option<String>,
    height: Option<f32>,
    roughness: Option<f32>,
    metallic: Option<f32>,
    ao: Option<f32>,
    emissive: Option<String>,
    alpha: Option<f32>,
}

struct Canvas {
    size: Vec2,
    width: usize,
    height: usize,
    margin: Vec2,
    pitch: Vec2,
}

impl Canvas {
    fn new(m: &Material) -> Result<Self> {
        let size = m.size.unwrap_or(Vec2::ONE);
        let density = m
            .density
            .unwrap_or(m.resolution as f32 / size.max_element());
        let pad = m.padding.unwrap_or(2);
        require(
            size.is_finite()
                && size.min_element() >= 1e-6
                && size.max_element() <= 1e5
                && density.is_finite()
                && density > 0.
                && pad <= 64,
            "mask size must be positive, density in texels/m positive, padding 0..64",
        )?;
        let interior = (size * density).round().max(Vec2::splat(2.));
        let total = interior + 2. * pad as f32;
        require(
            total.max_element() <= 4096. && total.x * total.y <= 2048. * 2048.,
            "mask tile exceeds 4096 px per side or 4 megapixels including padding. Lower density",
        )?;
        Ok(Self {
            size,
            width: total.x as usize,
            height: total.y as usize,
            margin: pad as f32 / total,
            pitch: size / interior,
        })
    }

    fn local(&self, uv: Vec2) -> Vec2 {
        let edge = 0.5 * self.pitch / self.size;
        ((uv - self.margin) / (1. - 2. * self.margin)).clamp(edge, 1. - edge)
    }

    fn uv(&self, i: usize) -> Vec2 {
        let index = Vec2::new((i % self.width) as f32, (i / self.width) as f32);
        self.local((index + 0.5) / Vec2::new(self.width as f32, self.height as f32))
    }
}

enum Shape {
    Circle(Vec2, f32),
    Rect(Vec2, Vec2, f32),
    Text(text::Labels),
    Perforation(perforation::Perforation),
    Path(Vec<Vec2>, bool),
    Gradient(Vec2, Vec2),
    Image(Image),
}

struct Layer<'a> {
    mask: &'a Mask,
    shape: Shape,
    repeat: Vec2,
    stagger: f32,
    cell: Vec2,
    color: Option<Vec3>,
    emission: Option<Vec3>,
    feather: f32,
}

fn layers<'a>(m: &'a Material, canvas: &Canvas) -> Result<Vec<Layer<'a>>> {
    require(m.masks.len() <= 64, "maximum 64 masks per material")?;
    let mut ids = BTreeSet::new();
    m.masks
        .iter()
        .map(|mask| {
            require(
                !mask.id.is_empty()
                    && mask
                        .id
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
                    && ids.insert(&mask.id),
                "mask needs a unique alphanumeric id (hyphens and underscores allowed)",
            )?;
            Layer::new(mask, canvas).map_err(|e| format!("mask '{}': {e}", mask.id))
        })
        .collect()
}

impl<'a> Layer<'a> {
    fn new(mask: &'a Mask, canvas: &Canvas) -> Result<Self> {
        let repeats = mask.repeat.unwrap_or(UVec2::ONE);
        require(
            repeats.min_element() >= 1 && repeats.max_element() <= 4096,
            "repeat needs two counts in 1..4096",
        )?;
        let repeat = repeats.as_vec2();
        let cell = canvas.size / repeat;
        let point = |p: Vec2| -> Result<Vec2> {
            require(
                p.is_finite() && p.min_element() >= 0. && p.max_element() <= 1.,
                "point outside normalized mask coordinates 0..1",
            )?;
            Ok(p * cell)
        };
        let feather = mask.feather.unwrap_or_default();
        require(
            mask.width.is_none_or(|x| x.is_finite() && x > 0.)
                && feather.is_finite()
                && feather >= 0.
                && mask.height.is_none_or(|x| x.is_finite() && x.abs() <= 1e5),
            "width must be positive, feather nonnegative and height finite within ±100 km",
        )?;
        let shapes = [
            mask.circle.is_some(),
            mask.rect.is_some(),
            mask.path.is_some(),
            mask.polygon.is_some(),
            mask.gradient.is_some(),
            mask.image.is_some(),
            mask.text.is_some(),
            mask.perforation.is_some(),
        ];
        require(
            shapes.into_iter().filter(|x| *x).count() == 1,
            "choose one of circle, rect, path, polygon, gradient, image, text or perforation",
        )?;
        require(
            mask.text.is_some()
                || (mask.at.is_none()
                    && mask.offset.is_none()
                    && mask.font.is_none()
                    && mask.font_size.is_none()
                    && mask.align.is_none()
                    && mask.rotate.is_none()
                    && mask.ink.is_none()
                    && mask.tracking.is_none()),
            "at, offset, align, font, font_size, rotate, ink and tracking require text",
        )?;
        require(
            mask.perforation.is_some() || (mask.pitch.is_none() && mask.inset.is_none()),
            "pitch and inset require perforation",
        )?;
        let stagger = mask.stagger.unwrap_or_default();
        require(
            (0.0..1.0).contains(&stagger)
                && (mask.stagger.is_none() || repeats.y > 1 || mask.perforation.is_some()),
            "stagger must be a fraction in [0,1) and requires perforation or multiple repeated rows",
        )?;
        let shape = if let Some(p) = mask.circle {
            let r = mask.radius.ok_or("circle needs radius")?;
            require(r.is_finite() && r > 0., "circle radius must be positive")?;
            Shape::Circle(point(p)?, r)
        } else if let Some([a, b]) = mask.rect {
            let (a, b) = (point(a)?, point(b)?);
            require(b.cmpgt(a).all(), "rect needs increasing corners")?;
            let corner = mask.radius.unwrap_or_default();
            let half = (b - a) * 0.5;
            require(
                mask.radius.is_none() || (corner > 0. && corner <= half.min_element()),
                "rect radius must be positive and fit inside both half-spans",
            )?;
            Shape::Rect((a + b) * 0.5, half - corner, corner)
        } else if let Some(points) = mask.path.as_ref().or(mask.polygon.as_ref()) {
            let filled = mask.polygon.is_some();
            require(
                (if filled { 3 } else { 2 }..=256).contains(&points.len()),
                "path needs 2..256 points and polygon needs 3..256",
            )?;
            require(
                filled || mask.width.is_some(),
                "open path requires stroke width",
            )?;
            let mut pts = points
                .iter()
                .copied()
                .map(point)
                .collect::<Result<Vec<_>>>()?;
            if filled && pts.last() != pts.first() {
                pts.push(pts[0]);
            }
            require(
                pts.windows(2).all(|p| p[0] != p[1]),
                "remove duplicate adjacent points",
            )?;
            Shape::Path(pts, filled)
        } else if let Some([a, b]) = mask.gradient {
            let start = point(a)?;
            let d = point(b)? - start;
            require(
                d.length_squared() > 0.,
                "gradient needs two distinct points",
            )?;
            Shape::Gradient(start, d / d.length_squared())
        } else if let Some(path) = &mask.image {
            Shape::Image(Image::read(path)?)
        } else if let Some(label) = &mask.text {
            Shape::Text(text::Labels::new(
                label,
                mask,
                canvas,
                point(mask.at.unwrap_or(Vec2::splat(0.5)))?,
                cell,
            )?)
        } else {
            require(
                mask.repeat.is_none() && !mask.mirror,
                "perforation uses pitch instead of repeat and mirror",
            )?;
            Shape::Perforation(perforation::Perforation::new(
                cell,
                mask.perforation.ok_or("missing perforation")?,
                mask.pitch.ok_or("perforation needs pitch")?,
                mask.stagger.unwrap_or(0.5),
                mask.inset.unwrap_or_default(),
            )?)
        };
        require(
            mask.circle.is_some() || mask.rect.is_some() || mask.radius.is_none(),
            "radius is for circles or rectangles",
        )?;
        require(
            !matches!(shape, Shape::Gradient(..) | Shape::Image(_))
                || mask.width.is_none() && mask.feather.is_none(),
            "width and feather require a distance shape",
        )?;
        let factors = [mask.roughness, mask.metallic, mask.ao, mask.alpha];
        require(
            factors.into_iter().any(|f| f.is_some())
                || mask.color.is_some()
                || mask.emissive.is_some()
                || mask.height.is_some(),
            "supply at least one output channel",
        )?;
        require(
            factors
                .into_iter()
                .chain([mask.opacity])
                .flatten()
                .all(|x| (0.0..=1.).contains(&x)),
            "opacity, roughness, metallic, ao and alpha must be between 0 and 1",
        )?;
        let rgb = |s: &str| -> Result<Vec3> {
            require(
                s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|c| c.is_ascii_hexdigit()),
                "color and emissive must be #RRGGBB",
            )?;
            Ok(hex_linear(s))
        };
        Ok(Self {
            mask,
            shape,
            repeat,
            stagger: if mask.perforation.is_some() {
                0.
            } else {
                stagger
            },
            cell,
            color: mask.color.as_deref().map(rgb).transpose()?,
            emission: mask.emissive.as_deref().map(rgb).transpose()?,
            feather: feather.max(canvas.pitch.max_element()),
        })
    }

    // Coverage and nearest source segment for picking. Distance is signed
    // inside closed outlines. An optional width strokes either side.
    fn sample(&self, uv: Vec2) -> (f32, Option<usize>) {
        let mut q = uv * self.repeat;
        if self.stagger != 0. && q.y as u32 % 2 == 1 {
            q.x -= self.stagger;
        }
        let mut tile = q.fract_gl();
        if self.mask.mirror {
            for axis in 0..2 {
                if q[axis].floor() as i32 & 1 == 1 {
                    tile[axis] = 1. - tile[axis];
                }
            }
        }
        let p = tile * self.cell;
        let opacity = self.mask.opacity.unwrap_or(1.);
        let mut segment = None;
        let mut d = match &self.shape {
            Shape::Circle(c, r) => p.distance(*c) - r,
            Shape::Rect(c, h, r) => {
                let q = (p - *c).abs() - *h;
                q.max(Vec2::ZERO).length() + q.max_element().min(0.) - r
            }
            Shape::Text(label) => label.distance(p),
            Shape::Perforation(field) => field.distance(p),
            Shape::Path(pts, closed) => {
                let mut best = f32::INFINITY;
                let mut inside = false;
                for (i, pair) in pts.windows(2).enumerate() {
                    let a = pair[0];
                    let b = pair[1];
                    let ab = b - a;
                    let t = ((p - a).dot(ab) / ab.length_squared()).clamp(0., 1.);
                    let sq = p.distance_squared(a + ab * t);
                    if sq < best {
                        best = sq;
                        segment = Some(i);
                    }
                    if *closed
                        && (a.y > p.y) != (b.y > p.y)
                        && p.x < a.x + ab.x * (p.y - a.y) / ab.y
                    {
                        inside = !inside;
                    }
                }
                if inside { -best.sqrt() } else { best.sqrt() }
            }
            Shape::Gradient(a, axis) => return (opacity * (p - *a).dot(*axis).clamp(0., 1.), None),
            Shape::Image(img) => {
                let half = 0.5 / Vec2::new(img.width as f32, img.height as f32);
                let px = img.sample(tile.clamp(half, 1. - half), false);
                return (opacity * px.x * px.w, None);
            }
        };
        if let Some(width) = self.mask.width {
            d = d.abs() - 0.5 * width;
        }
        let t = (0.5 - d / self.feather).clamp(0., 1.);
        (opacity * t * t * (3. - 2. * t), segment)
    }
}

/// Report all contributing named layers in authoring order, using the
/// actual padded UV returned by picking or stored in the GLB.
pub fn pick(m: &Material, uv: Vec2) -> Result<Value> {
    if m.masks.is_empty() {
        return Ok(json!([]));
    }
    let canvas = Canvas::new(m)?;
    let local = canvas.local(uv.fract_gl());
    let mut hits = vec![];
    for layer in layers(m, &canvas)? {
        let (weight, segment) = layer.sample(local);
        if weight > 0. {
            hits.push(json!({"id":layer.mask.id, "uv":local, "segment":segment, "weight":weight}));
        }
    }
    Ok(Value::Array(hits))
}

struct Pixel {
    ink: bool,
    color: [u8; 4],
    orm: [u8; 4],
    emission: [u8; 4],
    height: f32,
}

fn encode(c: Vec3, alpha: f32) -> [u8; 4] {
    let [r, g, b] = c.to_array().map(|x| byte(srgb(x)));
    [r, g, b, byte(alpha)]
}

fn pixel(t: &Textures, layers: &[Layer], uv: Vec2) -> Pixel {
    let mut ink = false;
    let base = t.base(uv);
    let mut color = base.truncate();
    let mut alpha = base.w;
    let mut data = t.data(uv);
    let mut emission = t.glow(uv);
    let mut height = 0.;
    for layer in layers {
        let (weight, _) = layer.sample(uv);
        if weight == 0. {
            continue;
        }
        let m = layer.mask;
        ink |= m.text.is_some() && weight >= 0.5;
        let blend = |a: f32, b: f32| match m.blend {
            Blend::Over => a + weight * (b - a),
            Blend::Add => a + weight * b,
            Blend::Multiply => a * (1. + weight * (b - 1.)),
        };
        let rgb = |a: Vec3, b: Vec3| Vec3::from_array(std::array::from_fn(|i| blend(a[i], b[i])));
        if let Some(c) = layer.color {
            color = rgb(color, c);
        }
        if let Some(c) = layer.emission {
            emission = rgb(emission, c);
        }
        if let Some(h) = m.height {
            height = blend(height, h);
        }
        if let Some(a) = m.alpha {
            alpha = blend(alpha, a);
        }
        for (i, value) in [m.ao, m.roughness, m.metallic].into_iter().enumerate() {
            if let Some(v) = value {
                data[i] = blend(data[i], v);
            }
        }
    }
    Pixel {
        ink,
        color: encode(color, alpha),
        orm: data.extend(1.).to_array().map(byte),
        emission: encode(emission, 1.),
        height,
    }
}

pub(crate) fn bake(m: &Material, t: &mut Textures) -> Result<()> {
    if m.masks.is_empty() {
        return require(
            m.size.is_none() && m.density.is_none() && m.padding.is_none(),
            "material size, density and padding require at least one mask",
        );
    }
    let canvas = Canvas::new(m)?;
    let layers = layers(m, &canvas)?;
    let (w, h) = (canvas.width, canvas.height);
    let pixels = (0..w * h)
        .into_par_iter()
        .map(|i| pixel(t, &layers, canvas.uv(i)))
        .collect::<Vec<_>>();
    if m.masks.iter().any(|mask| mask.text.is_some()) {
        let grid = Vec2::new(w.min(256) as f32, h.min(256) as f32);
        let mut points = vec![];
        for j in 0..grid.y as usize {
            for i in 0..grid.x as usize {
                let uv = (Vec2::new(i as f32, j as f32) + 0.5) / grid;
                if pixels[(uv.x * w as f32) as usize + w * (uv.y * h as f32) as usize].ink
                    && uv.cmpge(canvas.margin).all()
                    && uv.cmple(1. - canvas.margin).all()
                {
                    points.push(uv);
                }
            }
        }
        let mut clipped = vec![];
        let mut cells = vec![];
        let mut grids = vec![];
        for l in &layers {
            if let Shape::Text(t) = &l.shape {
                grids.push(t.cell / canvas.size);
                for cell in t.metrics() {
                    let [lo, hi]: [Vec2; 2] =
                        serde_json::from_value(cell["ink_outline_mm"].clone())
                            .map_err(|e| e.to_string())?;
                    let index: Vec2 =
                        serde_json::from_value(cell["cell"].clone()).map_err(|e| e.to_string())?;
                    let start = index * t.cell;
                    let end = start + t.cell;
                    let rect = [start / canvas.size, end / canvas.size];
                    if lo.cmplt(start * 1000. - 1e-5).any() || hi.cmpgt(end * 1000. + 1e-5).any() {
                        clipped.push(rect);
                    }
                    cells.push(rect);
                }
            }
        }
        let em = m
            .masks
            .iter()
            .filter_map(|m| m.font_size)
            .fold(f32::INFINITY, f32::min)
            / canvas.pitch.max_element();
        t.ink = Some(std::sync::Arc::new(Ink {
            points,
            clipped,
            cells,
            grids,
            margin: canvas.margin,
            em,
        }));
    }
    let image = |f: fn(&Pixel) -> [u8; 4]| Image::new(w, h, pixels.iter().map(f).collect());
    for coat in [&mut t.coat_normal, &mut t.coat].into_iter().flatten() {
        let pixels = (0..w * h)
            .into_par_iter()
            .map(|i| {
                coat.sample(canvas.uv(i), false)
                    .to_array()
                    .map(crate::texture::byte)
            })
            .collect();
        *coat = Image::new(w, h, pixels);
    }
    // Repack every pre-existing map onto the same padded domain. Keep
    // channels with constant factors untextured when no mask writes them.
    if t.albedo.is_some()
        || m.masks
            .iter()
            .any(|x| x.color.is_some() || x.alpha.is_some())
    {
        t.albedo = Some(image(|p| p.color));
        t.color = Vec3::ONE;
    }
    if t.orm.is_some()
        || m.masks
            .iter()
            .any(|x| x.ao.is_some() || x.roughness.is_some() || x.metallic.is_some())
    {
        t.orm = Some(image(|p| p.orm));
        t.rough = 1.;
        t.metal = 1.;
        t.occlusion |= m.masks.iter().any(|x| x.ao.is_some());
    }
    if t.emissive.is_some() || m.masks.iter().any(|x| x.emissive.is_some()) {
        t.emissive = Some(image(|p| p.emission));
        t.emission = Vec3::ONE;
    }
    if t.normal.is_some() || m.masks.iter().any(|x| x.height.is_some()) {
        let normals = (0..w * h)
            .into_par_iter()
            .map(|i| {
                let x = i % w;
                let y = i / w;
                let dx = pixels[y * w + x.saturating_sub(1)].height
                    - pixels[y * w + (x + 1).min(w - 1)].height;
                let dy = pixels[y.saturating_sub(1) * w + x].height
                    - pixels[(y + 1).min(h - 1) * w + x].height;
                let slope = Vec2::new(dx, dy) / (2. * canvas.pitch);
                let base = t.normal.as_ref().map_or(Vec3::Z, |img| {
                    img.sample(canvas.uv(i), false).truncate() * 2. - 1.
                });
                let n = (base + slope.extend(0.) * base.z)
                    .try_normalize()
                    .unwrap_or(Vec3::Z);
                (n * 0.5 + 0.5).extend(1.).to_array().map(byte)
            })
            .collect();
        t.normal = Some(Image::new(w, h, normals));
    }
    t.margin = canvas.margin;
    Ok(())
}

/// Left-aligned grayscale label in texel space for contact sheets.
pub fn caption(text: &str, width: usize, height: usize) -> Result<Vec<u8>> {
    require(
        width > 0 && height > 0 && width.saturating_mul(height) <= 16_777_216,
        "invalid caption dimensions",
    )?;
    let size = Vec2::new(width as f32, height as f32);
    let canvas = Canvas {
        size,
        width,
        height,
        margin: Vec2::ZERO,
        pitch: Vec2::ONE,
    };
    let mask: Mask = serde_json::from_value(
        json!({"id":"caption","text":text,"font_size":14.0,"align":"left","color":"#ffffff"}),
    )
    .map_err(|e| e.to_string())?;
    let label = text::Labels::new(
        mask.text.as_ref().ok_or("missing caption")?,
        &mask,
        &canvas,
        Vec2::new(12., size.y * 0.5),
        size,
    )?;
    Ok((0..width * height)
        .map(|i| {
            let p = Vec2::new((i % width) as f32, (i / width) as f32) + 0.5;
            byte((0.5 - label.distance(p)).clamp(0., 1.))
        })
        .collect())
}

/// Vector metrics in the first physical tile, before stroke and antialiasing.
pub fn text_metrics(m: &Material) -> Result<Vec<serde_json::Value>> {
    let mut result = Vec::new();
    if m.masks.iter().any(|mask| mask.text.is_some()) {
        let canvas = Canvas::new(m)?;
        for mask in m.masks.iter().filter(|mask| mask.text.is_some()) {
            let layer = Layer::new(mask, &canvas)?;
            if let Shape::Text(labels) = layer.shape {
                result.push(json!({"id":mask.id,"tile_mm":layer.cell*1000.,"repeat":layer.repeat,"labels":labels.metrics()}));
            }
        }
    }
    Ok(result)
}

pub(crate) struct Ink {
    points: Vec<Vec2>,
    clipped: Vec<[Vec2; 2]>,
    cells: Vec<[Vec2; 2]>,
    grids: Vec<Vec2>,
    margin: Vec2,
    em: f32,
}
impl Ink {
    pub(crate) fn check(
        &self,
        mesh: &crate::Mesh,
        id: &str,
        warnings: &mut Vec<String>,
        uv: &crate::spec::Uv,
    ) {
        let start = uv.offset.min(uv.offset + uv.scale);
        let end = uv.offset.max(uv.offset + uv.scale);
        let selected = |[a, b]: &[Vec2; 2]| a.abs_diff_eq(start, 1e-5) && b.abs_diff_eq(end, 1e-5);
        let atlas = uv.rotate == 0. && self.cells.iter().any(selected);
        if !atlas
            && uv.rotate == 0.
            && start.min_element() >= 0.
            && end.max_element() <= 1.00001
            && self.grids.iter().all(|&size| {
                size.abs_diff_eq(end - start, 1e-5)
                    && (start / size).abs_diff_eq((start / size).round(), 1e-5)
            })
        {
            return; // Intentionally blank cell in every text layer.
        }
        let visible = |p: &&Vec2| {
            let v = (**p - self.margin) / (1. - 2. * self.margin);
            !atlas || v.cmpge(start).all() && v.cmplt(end).all()
        };
        let count = if atlas {
            self.points.iter().filter(visible).count()
        } else {
            self.points.len()
        };
        if self.clipped.iter().any(|rect| !atlas || selected(rect)) {
            warnings.push(format!(
                "W314 {id} glyph outlines exceed their tile. Increase span or move the anchor"
            ));
        }
        if self.em < 16. || count == 0 {
            warnings.push(format!(
                "W315 {id} small lettering ({:.1} px/em or no sampled ink). Increase density",
                self.em
            ));
        }
        if count == 0 {
            return;
        }
        let stride = count.div_ceil((8_000_000 / mesh.uv.len().max(1)).clamp(16, 2048));
        let mut missed = 0;
        let mut doubled = 0;
        for &p in self.points.iter().filter(visible).step_by(stride) {
            let mut inside = false;
            let mut strict = 0;
            for &[a, b, c] in &mesh.uv {
                if p.cmplt(a.min(b).min(c)).any() || p.cmpgt(a.max(b).max(c)).any() {
                    continue;
                }
                let det = (b - a).perp_dot(c - a);
                if det.abs() < 1e-14 {
                    continue;
                }
                let s = (p - a).perp_dot(c - a) / det;
                let t = (b - a).perp_dot(p - a) / det;
                let d = s.min(t).min(1. - s - t);
                inside |= d >= -1e-5;
                strict += usize::from(d > 1e-5);
                if strict > 1 {
                    break;
                }
            }
            missed += usize::from(!inside);
            doubled += usize::from(strict > 1);
        }
        let total = count.div_ceil(stride);
        if missed > 0 {
            warnings.push(format!("W314 {id} {missed}/{total} ink samples miss the surface. Check holes and projector reach"));
        }
        if doubled > 0 {
            warnings.push(format!("W316 {id} {doubled}/{total} ink samples cover multiple faces. Check overlapping UVs or reduce projector reach"));
        }
    }
}
