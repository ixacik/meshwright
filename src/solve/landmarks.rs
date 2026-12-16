//! Physical landmarks on stock faces. Reuse prepared textures so picks, checks
//! and attachments agree on the same ink, including the texture's padding.
use super::{Frame, Result, Scene};
use glam::{Vec2, Vec3};

impl Scene {
    pub fn ink_bounds(&self, id: &str, [lo, hi]: [Vec2; 2], threshold: f32) -> Result<[Vec2; 2]> {
        if !lo.cmpge(Vec2::ZERO).all()
            || !hi.cmple(Vec2::ONE).all()
            || !lo.cmplt(hi).all()
            || !(0. ..=1.).contains(&threshold)
        {
            return Err("ink needs increasing UV corners in 0..1 and a threshold in 0..1".into());
        }
        let part = self
            .parts
            .get(id)
            .ok_or_else(|| format!("unknown ink host {id}"))?;
        let maps = &self.textures[&part.material];
        let image = maps
            .albedo
            .as_ref()
            .ok_or("ink needs a printed albedo texture")?;
        let [a, b] = part.mesh.bounds();
        let size = Vec2::new(b.x - a.x, b.z - a.z);
        let uv = |p: Vec3| Vec2::new(p.x - a.x, p.z - a.z) / size;
        let interior = 1. - 2. * maps.margin;
        let mut found = false;
        for (tri, coords) in part.mesh.triangles.iter().zip(&part.mesh.uv) {
            if tri
                .iter()
                .all(|i| (part.mesh.points[*i].y - b.y).abs() < 1e-7)
            {
                for (i, t) in tri.iter().zip(coords) {
                    if (uv(part.mesh.points[*i]) * interior + maps.margin).distance(*t) > 0.0001 {
                        return Err(format!(
                            "{id} needs untransformed top UVs for ink alignment"
                        ));
                    }
                }
                found = true;
            }
        }
        if !found {
            return Err(format!("{id} has no planar top for ink alignment"));
        }
        let pixels = Vec2::new(image.width as f32, image.height as f32);
        let min = ((lo * interior + maps.margin) * pixels).floor().as_uvec2();
        let max = ((hi * interior + maps.margin) * pixels)
            .ceil()
            .min(pixels)
            .as_uvec2();
        let (mut left, mut right) = (max, min);
        let data = image.rgba();
        for y in min.y..max.y {
            for x in min.x..max.x {
                let index = (y as usize * image.width + x as usize) * 4;
                let rgba = &data[index..index + 4];
                let luma =
                    (0.2126 * rgba[0] as f32 + 0.7152 * rgba[1] as f32 + 0.0722 * rgba[2] as f32)
                        / 255.;
                if rgba[3] >= 128 && luma < threshold {
                    let p = glam::UVec2::new(x, y);
                    left = left.min(p);
                    right = right.max(p + 1);
                }
            }
        }
        if !left.cmplt(right).all() {
            return Err(format!("no dark ink in the selected region of {id}"));
        }
        Ok([left, right].map(|p| ((p.as_vec2() / pixels - maps.margin) / interior - 0.5) * size))
    }
    pub(super) fn landmark(&self, id: &str, key: &str) -> Result<Frame> {
        let host = &self.parts[id];
        let (what, args) = key
            .trim_end_matches(')')
            .split_once('(')
            .ok_or("expected landmark arguments")?;
        if what == "ink" {
            let v = args
                .split(',')
                .map(|s| s.trim().parse::<f32>().map_err(|_| "invalid ink argument"))
                .collect::<std::result::Result<Vec<_>, _>>()?;
            let [x, y, u, v, t] = v[..] else {
                return Err("ink(u0,v0,u1,v1,threshold) requires five numbers".into());
            };
            let [lo, hi] = self.ink_bounds(id, [Vec2::new(x, y), Vec2::new(u, v)], t)?;
            let p = (lo + hi) * 0.5;
            let mut f = host.anchor("top")?;
            f.p = f.point(Vec3::new(p.x, 0., p.y));
            return Ok(f);
        }
        let (name, index) = args
            .split_once(',')
            .map_or((args, None), |(n, k)| (n, Some(k)));
        let pocket = host
            .mesh
            .pockets
            .get(name.trim())
            .ok_or_else(|| format!("unknown pocket {name} on {id}"))?;
        let pos = match (what, index) {
            ("floor", None) => pocket.floor.ok_or("through cut has no floor")?,
            ("mouth", None) => pocket.mouth,
            ("inset", Some(i)) => {
                let k = i
                    .trim()
                    .parse::<usize>()
                    .map_err(|_| "invalid inset index")?;
                *pocket.inset.get(k).ok_or("inset index out of bounds")?
            }
            _ => return Err("expected mouth(name), floor(name) or inset(name,index)".into()),
        };
        Ok(host.frame.surface(pos, pocket.normal))
    }
}
