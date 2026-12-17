//! Orthographic and perspective software rasterizer. All views share the same directional
//! shadow map and use the exact triangulation sent to the exporter.
use crate::{
    Result, Scene,
    camera::{Projection, View},
    export::{dust, png},
    spec::{Asset, Material},
    texture::{linear, srgb},
};
use glam::{Vec2, Vec3};
use rayon::prelude::*;

pub mod feedback;
pub mod review;
pub mod risks;
pub mod studio;
pub mod survey;
pub mod visual;

#[derive(Default, Clone, Copy)]
struct Surface {
    ao: f32,
    emission: Vec3,
    uv: Vec2,
    id: usize,
    triangle: usize,
    n: Vec3,
    coat_n: Vec3,
    coat: Vec2,
    tangent: Vec3,
    color: Vec3,
    rough: f32,
    metal: f32,
}
#[derive(Clone, Copy)]
struct Camera {
    principal: Vec2,
    focal: Option<f32>,
    eye_depth: f32,
    right: Vec3,
    up: Vec3,
    eye: Vec3,
    center: Vec3,
    scale: f32,
    size: usize,
    studio_radius: f32,
}
impl Camera {
    fn new(scene: &Scene, eye: Vec3, size: usize) -> Self {
        let eye = eye.normalize();
        let right = if eye.y.abs() > 0.999 {
            Vec3::X
        } else {
            Vec3::Y.cross(eye).normalize()
        };
        let up = eye.cross(right);
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = -min;
        for p in scene.parts.values() {
            for &v in &p.mesh.points {
                let w = p.frame.point(v);
                let pt = Vec3::new(right.dot(w), up.dot(w), eye.dot(w));
                min = min.min(pt);
                max = max.max(pt)
            }
        }
        let center = (max + min) * 0.5;
        let scale = 0.84 * size as f32 / (max - min).truncate().max_element();
        Self {
            right,
            up,
            eye,
            center,
            scale,
            size,
            principal: Vec2::splat(0.5 * size as f32),
            focal: None,
            eye_depth: f32::INFINITY,
            studio_radius: (max - min).length() * scale * 0.9,
        }
    }
    fn saved(scene: &Scene, view: &View) -> Result<Self> {
        view.validate()?;
        let (right, up, eye) = view.axes();
        let size = view.width;
        let focal = (view.projection == Projection::Perspective).then(|| view.focal());
        let scale = focal.map_or(size as f32 / view.span, |f| {
            f / view.position.distance(view.target)
        });
        let center = Vec3::new(
            right.dot(view.target),
            up.dot(view.target),
            eye.dot(view.target),
        );
        let cam = Self {
            right,
            up,
            eye,
            center,
            scale,
            size,
            focal,
            eye_depth: if view.clip_at_eye {
                view.position.distance(view.target) * scale
            } else {
                f32::INFINITY
            },
            principal: Vec2::splat(0.5 * size as f32),
            studio_radius: view.studio_radius.map_or(size as f32 * 2., |r| r * scale),
        };
        for (name, part) in &scene.parts {
            for &p in &part.mesh.points {
                let v = cam.project(part.frame.point(p));
                if !v.is_finite() || focal.is_some_and(|f| f - v.z < f * 1e-5) {
                    return Err(format!(
                        "E504 '{name}' intersects or lies behind camera plane. Move the camera back"
                    ));
                }
            }
        }
        Ok(cam)
    }
    fn supersample(mut self) -> Self {
        self.size *= 2;
        self.principal *= 2.;
        self.scale *= 2.;
        self.eye_depth *= 2.;
        self.studio_radius *= 2.;
        self.focal = self.focal.map(|f| f * 2.);
        self
    }
    fn project(&self, w: Vec3) -> Vec3 {
        let p = (Vec3::new(self.right.dot(w), self.up.dot(w), self.eye.dot(w)) - self.center)
            * self.scale;
        let factor = self.focal.map_or(1., |f| f / (f - p.z));
        (self.principal + Vec2::new(p.x, -p.y) * factor).extend(p.z)
    }
    fn world(&self, x: f32, y: f32, z: f32) -> Vec3 {
        let factor = self.focal.map_or(1., |f| (f - z) / f);
        let offset = Vec2::new(x - self.principal.x, self.principal.y - y) * factor;
        let p = self.center + offset.extend(z) / self.scale;
        self.right * p.x + self.up * p.y + self.eye * p.z
    }
    fn view_dir(&self, pos: Vec3) -> Vec3 {
        let Some(f) = self.focal else { return self.eye };
        (self.world(self.principal.x, self.principal.y, f) - pos).normalize_or_zero()
    }
    fn raster(
        &self,
        asset: &Asset,
        scene: &Scene,
        surfaces: Option<&mut [Surface]>,
        mode: Mode,
    ) -> Vec<f32> {
        self.raster_layer(asset, scene, surfaces, mode, None, false)
    }

    // Opaque visibility first. For each additional pass take the *farthest*
    // glass fragment in front of the previous result at this pixel. This
    // handles intersecting layers independently of declaration order.
    fn raster_layer(
        &self,
        asset: &Asset,
        scene: &Scene,
        surfaces: Option<&mut [Surface]>,
        mode: Mode,
        previous: Option<&[f32]>,
        geometry_only: bool,
    ) -> Vec<f32> {
        let init = if previous.is_some() {
            f32::INFINITY
        } else {
            f32::NEG_INFINITY
        };
        let mut depth = vec![init; self.size * self.size];
        // A band owns its depth and material pixels. Bin faces in source order so
        // tie breaking at a shared edge stays identical at any thread count.
        // Cap bin memory even if a large mesh has screen-spanning triangles.
        let bands = (self.size.div_ceil(48)).min((12_000_000 / scene.triangles.max(1)).max(1));
        let height = self.size.div_ceil(bands);
        let mut bins = vec![vec![]; bands];
        let mut projected = Vec::new();
        let rain = (matches!(mode, Mode::Weather)
            && scene
                .parts
                .values()
                .any(|p| asset.materials[&p.material].rain_effects()))
        .then(|| crate::texture::spatial::Rain::new(scene));
        for (id, (name, part)) in scene.parts.iter().enumerate() {
            let mat = &asset.materials[&part.material];
            if mode.optical() && (mat.transmission > 0.) != previous.is_some() {
                continue;
            }
            let maps = &scene.textures[&part.material];
            let mesh = &part.mesh;
            let curvatures = if matches!(mode, Mode::Curvature(_)) {
                crate::diagnostics::curvature(mesh)
            } else {
                Vec::new()
            };
            let points = mesh
                .points
                .iter()
                .map(|&v| self.project(part.frame.point(v)))
                .collect::<Vec<_>>();
            for (i, t) in mesh.triangles.iter().enumerate() {
                let [a, b, c] = t.map(|j| points[j]);
                let lo = a.y.min(b.y).min(c.y) as usize;
                let hi = (a.y.max(b.y).max(c.y).ceil() as usize).min(self.size);
                if lo >= hi {
                    continue;
                }
                for bin in &mut bins[lo / height..hi.div_ceil(height)] {
                    bin.push((projected.len() as u32, i as u32));
                }
            }
            let field = matches!(mode, Mode::Weather | Mode::Repeat)
                .then(|| crate::texture::spatial::Surface::new(mat, name, part, rain.as_ref()));
            let brush = crate::texture::brush_frequency(mat);
            projected.push((id, part, mat, maps, points, curvatures, field, brush));
        }
        let draw = |band: usize, depth: &mut [f32], mut surfaces: Option<&mut [Surface]>| {
            let first = band * height;
            let last = first + depth.len() / self.size;
            for &(index, tri) in &bins[band] {
                let (id, part, mat, maps, ref points, ref curvatures, ref field, brush) =
                    projected[index as usize];
                let i = tri as usize;
                let mesh = &part.mesh;
                let t = mesh.triangles[i];
                let [a, b, c] = t.map(|j| points[j]);
                let u = b - a;
                let v = c - a;
                let det = u.truncate().perp_dot(v.truncate());
                if det.abs() < 1e-7 || (det > 0. && !mat.double_sided && !geometry_only) {
                    continue;
                }
                // Filter the cross-grain frequency in screen space. A micron-scale
                // groove should converge to the mean finish below pixel resolution.
                let visible = if let Some(cycles) = brush.filter(|_| !geometry_only) {
                    let [p, q, r] = mesh.uv[i];
                    let dy = ((q.y - p.y) * v.truncate() - (r.y - p.y) * u.truncate()).length()
                        / det.abs();
                    let t = ((0.5 - cycles * dy) / 0.3).clamp(0., 1.);
                    t * t * (3. - 2. * t)
                } else {
                    1.
                };
                let lo = a.min(b).min(c).max(Vec3::ZERO);
                let hi = a.max(b).max(c).ceil().min(Vec3::splat(self.size as f32));
                for y in (lo.y as usize).max(first)..(hi.y as usize).min(last) {
                    for x in lo.x as usize..hi.x as usize {
                        let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - a.truncate();
                        let j = p.perp_dot(v.truncate()) / det;
                        let k = u.truncate().perp_dot(p) / det;
                        let h = 1. - j - k;
                        if h.min(j).min(k) < -1e-5 {
                            continue;
                        }
                        // Perspective correction applies to depth, UVs and shading.
                        // Keep depth linear for world reconstruction and sections.
                        let [h, j, k] = if let Some(f) = self.focal {
                            let w = Vec3::new(h / (f - a.z), j / (f - b.z), k / (f - c.z));
                            (w / w.element_sum()).to_array()
                        } else {
                            [h, j, k]
                        };
                        let z = a.z + u.z * j + v.z * k;
                        // In an interior view a triangle may straddle the eye
                        // plane. Clip each sample after depth interpolation.
                        if z >= self.eye_depth {
                            continue;
                        }
                        let idx = (y - first) * self.size + x;
                        if let Some(last) = previous {
                            // Adjacent triangles can both include a shared edge.
                            if z <= last[first * self.size + idx] + 1e-4 || z >= depth[idx] {
                                continue;
                            }
                        } else if z <= depth[idx] {
                            continue;
                        }
                        // A physical section cannot be cleared by a texture cutout.
                        // Retain the same coverage and tie breaking as picking.
                        if geometry_only {
                            depth[idx] = z;
                            if let Some(s) = surfaces.as_deref_mut() {
                                s[idx].id = id;
                                s[idx].triangle = i;
                            }
                            continue;
                        }
                        let [ta, tb, tc] = mesh.uv[i];
                        let uv = ta * h + tb * j + tc * k;
                        if surfaces.is_none() && mat.alpha_cutoff.is_none() {
                            depth[idx] = z;
                            continue;
                        }
                        let base = maps.base(uv);
                        if mat.alpha_cutoff.is_some_and(|cut| base.w < cut) {
                            continue;
                        }
                        depth[idx] = z;
                        if let Some(s) = surfaces.as_deref_mut() {
                            if let Some(field) = field {
                                s[idx].color = field.debug(
                                    mesh,
                                    i,
                                    Vec3::new(h, j, k),
                                    matches!(mode, Mode::Repeat),
                                );
                                continue;
                            }
                            let [na, nb, nc] = mesh.normals[i];
                            let n = (h * na + j * nb + k * nc).normalize_or_zero();
                            if matches!(
                                mode,
                                Mode::Zebra(_)
                                    | Mode::Reflections(_)
                                    | Mode::GlossyBlack
                                    | Mode::Curvature(_)
                                    | Mode::Silhouette
                            ) {
                                s[idx] = Surface {
                                    n: part.frame.q * n,
                                    color: curvatures
                                        .get(i)
                                        .map_or(Vec3::ZERO, |&k| Vec3::splat(k)),
                                    ..Surface::default()
                                };
                                continue;
                            }
                            let [a, b, c] = mesh.tangents[i];
                            let tangent = a * h + b * j + c * k;
                            let normal = maps.perturb(uv, n, tangent, mat.normal_scale * visible);
                            let coat = crate::texture::Textures::perturb_map(
                                &maps.coat_normal,
                                uv,
                                n,
                                tangent,
                                mat.clearcoat_normal_scale,
                            );
                            let t = tangent.truncate();
                            let axis = if mat.anisotropy > 0. {
                                let (sin, cos) = mat.anisotropy_rotation.to_radians().sin_cos();
                                let t = (t - normal * normal.dot(t)).normalize_or_zero();
                                t * cos + normal.cross(t) * sin * tangent.w.signum()
                            } else {
                                Vec3::ZERO
                            };
                            let data = maps.data(uv);
                            let rough = mat.roughness + (data.y - mat.roughness) * visible;
                            let field = mesh.finish_at(
                                i,
                                Vec3::new(h, j, k),
                                if visible == 1. { data.y } else { rough },
                            );
                            let q = part.frame.q;
                            let tint = dust(q * na, mat.dust) * h
                                + dust(q * nb, mat.dust) * j
                                + dust(q * nc, mat.dust) * k;
                            s[idx] = Surface {
                                n: q * normal * if det > 0. { -1. } else { 1. },
                                tangent: q * axis,
                                coat: maps.coat_at(uv, mat),
                                coat_n: q * coat * if det > 0. { -1. } else { 1. },
                                color: base.truncate()
                                    * field.truncate()
                                    * tint
                                    * mesh.instance_tint.unwrap_or(Vec3::ONE),
                                rough: field.w,
                                metal: data.z,
                                ao: 1. + mat.ao_strength * (data.x - 1.),
                                emission: if matches!(mode, Mode::PaintOff) {
                                    Vec3::ZERO
                                } else {
                                    maps.glow(uv)
                                },
                                uv: if mat.weathered() && matches!(mode, Mode::Ids) {
                                    let [a, b, c] = mesh.wrapped[i];
                                    a * h + b * j + c * k
                                } else {
                                    uv
                                },
                                id,
                                triangle: i,
                            };
                        }
                    }
                }
            }
        };
        let chunk = height * self.size;
        if let Some(s) = surfaces {
            depth
                .par_chunks_mut(chunk)
                .zip(s.par_chunks_mut(chunk))
                .enumerate()
                .for_each(|(i, (d, s))| draw(i, d, Some(s)));
        } else {
            depth
                .par_chunks_mut(chunk)
                .enumerate()
                .for_each(|(i, d)| draw(i, d, None));
        }
        depth
    }
}

struct Light {
    exposure: f32,
    cam: Camera,
    depth: Vec<f32>,
}
impl Light {
    fn visibility(&self, pos: Vec3) -> f32 {
        let p = self.cam.project(pos);
        let size = self.cam.size as i32;
        let mut sum = 0.;
        for y in -2..=2 {
            for x in -2..=2 {
                let a = (p.x as i32 + x).clamp(0, size - 1);
                let b = (p.y as i32 + y).clamp(0, size - 1);
                if self.depth[(b * size + a) as usize] < p.z + 1.6 {
                    sum += 0.04
                }
            }
        }
        sum
    }
}

struct Lighting {
    eye: Vec3,
    direction: Vec3,
    visibility: f32,
    ao: f32,
}

fn studio(s: Surface, light: &Lighting, ior: f32, transmission: f32, anisotropy: f32) -> Vec3 {
    let n = s.n;
    let eye = light.eye;
    let l = light.direction;
    let nv = n.dot(eye).clamp(0.001, 1.);
    let nl = n.dot(l).max(0.);
    let half = (eye + l).normalize_or_zero();
    let nh = n.dot(half).max(0.);
    let rough = s.rough.clamp(0.08, 1.);
    let f0 = Vec3::splat(((ior - 1.) / (ior + 1.)).powi(2)).lerp(s.color, s.metal);
    let fresnel = |x: f32| f0 + (Vec3::ONE - f0) * (1. - x.clamp(0., 1.)).powi(5);
    // GGX NDF, height-correlated Smith visibility and Schlick Fresnel.
    let a2 = rough.powi(4);
    let (d, vis) = if anisotropy > 0. && s.tangent.length_squared() > 0. {
        let t = s.tangent;
        let b = n.cross(t);
        let ay = rough * rough;
        let ax = ay + (1. - ay) * anisotropy.powi(2);
        let den = (t.dot(half) / ax).powi(2) + (b.dot(half) / ay).powi(2) + nh * nh;
        let d = 1. / (std::f32::consts::PI * ax * ay * den.powi(2)).max(1e-8);
        let g = |v: Vec3, x: f32| Vec3::new(t.dot(v) * ax, b.dot(v) * ay, x).length();
        (d, 0.5 / (nl * g(eye, nv) + nv * g(l, nl)).max(1e-5))
    } else {
        let d = a2 / (std::f32::consts::PI * (nh * nh * (a2 - 1.) + 1.).powi(2));
        let g = |x: f32| ((1. - a2) * x * x + a2).sqrt();
        (d, 0.5 / (nl * g(nv) + nv * g(nl)).max(1e-5))
    };
    let f = fresnel(eye.dot(half));
    let diffuse = s.color * ((1. - s.metal) * (1. - transmission));
    let brdf = (Vec3::ONE - f) * diffuse / std::f32::consts::PI + f * d * vis;
    let warm = Vec3::new(1., 0.94, 0.84);
    let direct = brdf * warm * (3.25 * nl * light.visibility);
    let sky = Vec3::new(0.43, 0.51, 0.62) * (0.72 + 0.46 * n.y);
    let fill = Vec3::new(0.16, 0.21, 0.25) * n.dot(Vec3::new(0.8, 0.3, -0.5)).max(0.);
    let r = 2. * n.dot(eye) * n - eye;
    let strip = |d: Vec3| {
        let axis = Vec3::new(r.x, 0., r.z).normalize_or_zero();
        axis.dot(d.normalize()).max(0.).powf(3. / (rough * rough)) * (1. - r.y.abs().powi(4))
    };
    let spec = warm * (strip(Vec3::new(-1., 0., 0.4)) * 1.65)
        + Vec3::new(0.75, 0.86, 1.) * strip(Vec3::new(0.65, 0., -1.)) * 1.6;
    let reflection =
        Vec3::splat(0.10 + 0.24 * (r.y + 1.) + 0.17 * (r.y * 5.).tanh()) + spec * (1.15 - rough);
    let ambient = (sky + fill) * diffuse + reflection * fresnel(nv);
    direct + ambient * light.ao * s.ao + s.emission
}

fn fresnel(ior: f32, cosine: f32) -> f32 {
    let f0 = ((ior - 1.) / (ior + 1.)).powi(2);
    f0 + (1. - f0) * (1. - cosine.clamp(0., 1.)).powi(5)
}

// Long, soft studio cards make the upper dielectric's reflection legible
// over a dark interior. They are fixed in the world as the camera moves.
fn cards(n: Vec3, eye: Vec3, roughness: f32) -> Vec3 {
    let r = 2. * n.dot(eye) * n - eye;
    let spread = roughness.powi(2);
    let strip = |d: f32, width: f32| {
        let w = width + spread;
        (width / w) * (1. - ((d.abs() - w) / (0.012 + spread)).tanh()) * 0.5
    };
    let upright = strip(r.x - 0.4 * r.z + 0.18 * r.y, 0.052);
    let overhead = strip(r.y - 0.22 + 0.075 * r.x, 0.035);
    Vec3::new(0.83, 0.92, 1.) * (2.1 * upright + 1.6 * overhead) * r.z.max(0.)
}

fn shade(s: Surface, lighting: &Lighting, optics: Option<&Material>, through: Vec3) -> Vec3 {
    let Some(m) = optics else {
        return studio(s, lighting, 1.5, 0., 0.);
    };
    let mut color = studio(s, lighting, m.ior, m.transmission, m.anisotropy);
    if let Some(sheen) = &m.sheen_color {
        // Approximate the grazing textile lobe under the studio fill.
        let grazing = 1. - s.n.dot(lighting.eye).clamp(0., 1.);
        let weight = grazing.powf(5. - 3.5 * m.sheen_roughness) * lighting.ao * s.ao;
        color += crate::spec::hex_linear(sheen) * weight;
    }
    if m.transmission > 0. {
        let reflectance = fresnel(m.ior, s.n.dot(lighting.eye));
        color += cards(s.n, lighting.eye, s.rough) * reflectance;
        color += through * s.color * ((1. - reflectance) * m.transmission * (1. - s.metal));
    }
    if m.clearcoat > 0. {
        // A second smooth dielectric lobe above the perturbed base.
        let coat = Surface {
            n: s.coat_n,
            rough: s.coat.y,
            ao: 1.,
            ..Surface::default()
        };
        let f = fresnel(1.5, coat.n.dot(lighting.eye));
        let reflection =
            studio(coat, lighting, 1.5, 0., 0.) + cards(coat.n, lighting.eye, coat.rough) * f;
        color = color * (1. - s.coat.x * f) + s.coat.x * reflection;
    }
    color
}

fn tonemap(radiance: Vec3) -> Vec3 {
    Vec3::from_array(
        (radiance / (Vec3::ONE + 0.55 * radiance))
            .to_array()
            .map(srgb),
    )
}

#[derive(Clone, Copy)]
pub enum Mode {
    Albedo,
    Roughness,
    Metallic,
    Occlusion,
    Checker,
    Weather,
    Repeat,
    Emission,
    Ids,
    Paint,
    PaintOff,
    Opaque,
    Clay,
    Normals,
    Zebra(f32),
    Reflections(f32),
    GlossyBlack,
    Silhouette,
    Curvature(f32),
}
impl Mode {
    fn optical(self) -> bool {
        matches!(self, Self::Paint | Self::PaintOff)
    }
}
// A projected parallel slab, with Beer attenuation through the stated
// thickness. Samples outside the frame or in front of this layer fall back
// to the same pixel, so foreground objects cannot leak through the lens.
struct Backdrop<'a> {
    cam: Camera,
    colors: &'a [Vec3],
    depth: &'a [f32],
    attenuation: &'a [Vec3],
}
impl Backdrop<'_> {
    fn transmit(
        &self,
        index: usize,
        z: f32,
        s: Surface,
        pos: Vec3,
        eye: Vec3,
        m: &Material,
    ) -> Vec3 {
        let cam = self.cam;
        let cos = eye.dot(s.n).clamp(0., 1.);
        let eta = 1. / m.ior;
        let refracted_cos = (1. - eta * eta * (1. - cos * cos)).sqrt().max(1e-4);
        let ray = (eta * cos - refracted_cos) * s.n - eta * eye;
        let distance = m.thickness / refracted_cos;
        let mut color = self.colors[index];
        let radius = s.rough.powi(2) * cam.size as f32 * 0.02;
        if distance > 0. || radius >= 0.5 {
            let center = cam.project(pos + ray * distance).truncate();
            let sample = |p: Vec2| {
                if !p.is_finite() || p.min_element() < 0. || p.max_element() >= cam.size as f32 {
                    return self.colors[index];
                }
                let i = p.y as usize * cam.size + p.x as usize;
                if self.depth[i] >= z {
                    self.colors[index]
                } else {
                    self.colors[i]
                }
            };
            color = sample(center);
            if radius >= 0.5 {
                // Compact disk filter for frosted transmission.
                for i in 0..12 {
                    let r = ((i as f32 + 1.) / 12.).sqrt() * radius;
                    color += sample(center + Vec2::from_angle(i as f32 * 2.39996) * r);
                }
                color /= 13.;
            }
        }
        if m.tint.is_some() {
            color *= self.attenuation[s.id].powf(distance / m.attenuation_distance.unwrap_or(1.));
        }
        color
    }
}

fn view(asset: &Asset, scene: &Scene, light: &Light, camera: Camera, mode: Mode) -> Vec<u8> {
    let width = camera.size;
    let cam = camera.supersample();
    let size = cam.size;
    let mut surfaces = vec![Surface::default(); size * size];
    let mut depth = cam.raster(asset, scene, Some(&mut surfaces), mode);
    let materials = scene
        .parts
        .values()
        .map(|p| &asset.materials[&p.material])
        .collect::<Vec<_>>();
    let layered = mode.optical() && materials.iter().any(|m| m.transmission > 0.);
    let lighting = |pos, ao| Lighting {
        eye: cam.view_dir(pos),
        direction: light.cam.eye,
        visibility: light.visibility(pos),
        ao,
    };
    let taps = (0..28)
        .map(|i| {
            let r = (2. + (i as f32 / 27.).powi(2) * size as f32 * 0.055).max(2.);
            let (s, c) = (i as f32 * 2.39996).sin_cos();
            ((r * c).round() as i32, (r * s).round() as i32)
        })
        .collect::<Vec<_>>();
    let pixel = |x: usize, y: usize| {
        let idx = y * size + x;
        let z = depth[idx];
        if !z.is_finite() {
            if matches!(mode, Mode::Silhouette) {
                return Vec3::ONE;
            }
            let uv = Vec2::new(x as f32, y as f32) / size as f32;
            let background = Vec3::new(0.92, 0.933, 0.94)
                - 0.115 * (uv - Vec2::new(0.44, 0.29)).length_squared();
            if layered {
                let b = Vec3::from_array(background.to_array().map(linear));
                return b / (Vec3::ONE - 0.55 * b) / light.exposure;
            }
            return background;
        }
        let mut s = surfaces[idx];
        // Intersect a reflected ray with the enclosing studio sphere. Its
        // finite distance makes bands visible on shallow curves and flats.
        let reflection = || {
            let pos = cam.world(x as f32 + 0.5, y as f32 + 0.5, z);
            let origin = cam.world(cam.principal.x, cam.principal.y, 0.);
            let position = (pos - origin) * (cam.scale / cam.studio_radius);
            let eye = cam.view_dir(pos);
            let ray = 2. * s.n.dot(eye) * s.n - eye;
            let b = position.dot(ray);
            let discriminant = b * b + 1. - position.length_squared();
            if discriminant <= 0. {
                ray
            } else {
                position + ray * (discriminant.sqrt() - b)
            }
        };
        match mode {
            Mode::Silhouette => return Vec3::ZERO,
            Mode::Curvature(limit) => return heatmap(s.color.x, limit),
            Mode::Zebra(phase) => {
                let r = reflection();
                let axis = 0.96 * cam.right + 0.28 * cam.up;
                let band = (r.dot(axis) * 60. + phase).sin();
                return Vec3::splat(0.5 + 0.47 * (band * 8.).clamp(-1., 1.));
            }
            Mode::Reflections(phase) => {
                let r = reflection();
                let (sin, cos) = phase.sin_cos();
                let light = cam.right * cos + cam.up * sin;
                let d = r.dot(light);
                let mut color = Vec3::new(0.09, 0.12, 0.18) + 0.1 * (1. + r.dot(cam.up));
                // Five softbox strips sweep across the reflection vector.
                for (center, width) in [
                    (-0.88, 0.055),
                    (-0.48, 0.11),
                    (-0.21, 0.025),
                    (0.24, 0.085),
                    (0.72, 0.12),
                ] {
                    color += Vec3::new(0.73, 0.7, 0.67)
                        * (0.5 + 0.5 * ((width - (d - center).abs()) * 55.).tanh());
                }
                return color;
            }
            Mode::GlossyBlack => {
                s.color = Vec3::splat(0.008);
                s.rough = 0.13;
                s.ao = 1.;
            }
            Mode::Weather | Mode::Repeat => return s.color,
            Mode::Albedo => return Vec3::from_array(s.color.to_array().map(srgb)),
            Mode::Roughness => return Vec3::splat(s.rough),
            Mode::Metallic => return Vec3::splat(s.metal),
            Mode::Occlusion => return Vec3::splat(s.ao),
            Mode::Emission => return Vec3::from_array(s.emission.to_array().map(srgb)),
            Mode::Ids => return id_color(s.id),
            Mode::Checker => {
                let cell = (s.uv.fract_gl() * 8.).floor().as_ivec2();
                return if (cell.x + cell.y) % 2 == 0 {
                    Vec3::splat(0.9)
                } else {
                    Vec3::new(0.12, 0.28, 0.36)
                };
            }
            Mode::Normals => return s.n * 0.5 + 0.5,
            Mode::Clay => {
                s.emission = Vec3::ZERO;
                s.ao = 1.;
                s.color = Vec3::splat(0.52);
                s.metal = 0.;
                s.rough = 0.72
            }
            Mode::Paint | Mode::PaintOff | Mode::Opaque => (),
        }
        let screen_n = Vec3::new(cam.right.dot(s.n), -cam.up.dot(s.n), cam.eye.dot(s.n));
        let mut occlusion = 0.;
        for &(dx, dy) in &taps {
            let a = x as i32 + dx;
            let b = y as i32 + dy;
            if a < 0 || b < 0 || a >= size as i32 || b >= size as i32 {
                continue;
            }
            let dz = depth[b as usize * size + a as usize] - z;
            if !dz.is_finite() {
                continue;
            }
            let delta = Vec3::new(dx as f32, dy as f32, dz);
            let len = delta.length();
            occlusion += (screen_n.dot(delta) / len - 0.045).max(0.)
                * (1. - len / (0.12 * size as f32)).max(0.);
        }
        let pos = cam.world(x as f32 + 0.5, y as f32 + 0.5, z);
        let illumination = lighting(pos, (1. - occlusion * 0.084).max(0.26));
        let color = shade(
            s,
            &illumination,
            mode.optical().then(|| materials[s.id]),
            Vec3::ZERO,
        );
        if layered {
            color
        } else {
            tonemap(color * light.exposure)
        }
    };
    if !layered {
        return downsample(width, pixel);
    }
    // Keep transmitted colors linear until all optical layers are resolved.
    // Reuse the surface storage so memory does not grow with layer count.
    let attenuation = materials
        .iter()
        .map(|m| m.attenuation_color())
        .collect::<Vec<_>>();
    let mut colors: Vec<_> = (0..size * size)
        .into_par_iter()
        .map(|i| pixel(i % size, i / size))
        .collect();
    loop {
        let next = cam.raster_layer(asset, scene, Some(&mut surfaces), mode, Some(&depth), false);
        if !next.iter().any(|v| v.is_finite()) {
            break;
        }
        let behind = Backdrop {
            cam,
            colors: &colors,
            depth: &depth,
            attenuation: &attenuation,
        };
        colors = next
            .par_iter()
            .enumerate()
            .map(|(i, &z)| {
                if !z.is_finite() {
                    return colors[i];
                }
                let s = surfaces[i];
                let m = materials[s.id];
                let pos = cam.world((i % size) as f32 + 0.5, (i / size) as f32 + 0.5, z);
                let lit = lighting(pos, 1.);
                let transmitted = behind.transmit(i, z, s, pos, lit.eye, m);
                shade(s, &lit, Some(m), transmitted)
            })
            .collect();
        for (z, new) in depth.iter_mut().zip(next) {
            if new.is_finite() {
                *z = new;
            }
        }
    }
    downsample(width, |x, y| tonemap(colors[y * size + x] * light.exposure))
}

fn downsample(width: usize, pixel: impl Fn(usize, usize) -> Vec3 + Sync) -> Vec<u8> {
    let mut data = vec![0; width * width * 3];
    data.par_chunks_mut(width * 3)
        .enumerate()
        .for_each(|(row, bytes)| {
            for (col, rgb) in bytes.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                let (x, y) = (col * 2, row * 2);
                let v =
                    (pixel(x, y) + pixel(x + 1, y) + pixel(x, y + 1) + pixel(x + 1, y + 1)) * 63.75;
                rgb.copy_from_slice(&v.to_array().map(|c| c.round() as u8))
            }
        });
    data
}

pub(crate) fn preview_projection(scene: &Scene) -> (Vec3, f32) {
    let cam = Camera::new(scene, direction(900, 33., 19.).unwrap(), 900);
    (cam.eye, cam.scale)
}

pub fn preview(asset: &Asset, scene: &Scene, width: usize, sheet: bool) -> Result<Vec<u8>> {
    if !(64..=1536).contains(&width) {
        return Err("E501 view width must be 64..1536".into());
    }
    let cam = Camera::new(scene, Vec3::new(-0.65, 1.3, 0.8), 1536);
    let depth = cam.raster(asset, scene, None, Mode::Paint);
    let light = Light {
        cam,
        depth,
        exposure: 1.,
    };
    preview_lit(asset, scene, width, sheet, &light)
}

/// A full build shares one shadow map between the cover shot and contact sheet.
pub fn previews(asset: &Asset, scene: &Scene) -> Result<(Vec<u8>, Vec<u8>)> {
    let cam = Camera::new(scene, Vec3::new(-0.65, 1.3, 0.8), 1536);
    let light = Light {
        cam,
        depth: cam.raster(asset, scene, None, Mode::Paint),
        exposure: 1.,
    };
    let (a, b) = rayon::join(
        || preview_lit(asset, scene, 900, false, &light),
        || preview_lit(asset, scene, 480, true, &light),
    );
    Ok((a?, b?))
}
fn preview_lit(
    asset: &Asset,
    scene: &Scene,
    width: usize,
    sheet: bool,
    light: &Light,
) -> Result<Vec<u8>> {
    let iso = direction(width, 33., 19.)?;
    if !sheet {
        return png(
            width as u32,
            width as u32,
            &view(
                asset,
                scene,
                light,
                Camera::new(scene, iso, width),
                Mode::Paint,
            ),
        );
    }
    let views = [
        (iso, Mode::Paint),
        (Vec3::Z, Mode::Paint),
        (Vec3::X, Mode::Paint),
        (Vec3::Y, Mode::Paint),
        (Vec3::new(-0.7, 0.38, -1.), Mode::Clay),
        (iso, Mode::Normals),
    ];
    let w = 3 * width + 4;
    let h = 2 * width + 2;
    let mut pixels = vec![255; w * h * 3];
    for (i, (dir, mode)) in views.into_iter().enumerate() {
        let tile = view(asset, scene, light, Camera::new(scene, dir, width), mode);
        for (j, row) in tile.chunks_exact(3 * width).enumerate() {
            let start = 3 * ((i / 3 * (width + 2) + j) * w + i % 3 * (width + 2));
            pixels[start..start + row.len()].copy_from_slice(row)
        }
    }
    png(w as u32, h as u32, &pixels)
}

fn id_color(index: usize) -> Vec3 {
    let code = (index as u32 + 1).wrapping_mul(0x9e3779b9);
    Vec3::new(
        (code & 255) as f32,
        ((code >> 8) & 255) as f32,
        ((code >> 16) & 255) as f32,
    ) / 255.
}
pub fn render(
    asset: &Asset,
    scene: &Scene,
    width: usize,
    azimuth: f32,
    elevation: f32,
    pass: &str,
) -> Result<Vec<u8>> {
    let dir = direction(width, azimuth, elevation)?;
    render_from(asset, scene, Camera::new(scene, dir, width), None, pass)
}

/// Freeze the automatic orthographic framing before editing a model.
pub fn capture_view(scene: &Scene, width: usize, azimuth: f32, elevation: f32) -> Result<View> {
    let cam = Camera::new(scene, direction(width, azimuth, elevation)?, width);
    let target = cam.world(cam.principal.x, cam.principal.y, 0.);
    let span = width as f32 / cam.scale;
    Ok(View {
        position: target + cam.eye * span,
        target,
        up: cam.up,
        projection: Projection::Orthographic,
        clip_at_eye: false,
        width,
        span,
        fov: 45.,
        light: Vec3::new(-0.65, 1.3, 0.8),
        exposure: 0.,
        studio_radius: Some(cam.studio_radius / cam.scale),
        crop: None,
        landmarks: Vec::new(),
        fit_fov: false,
    })
}
pub fn render_view(asset: &Asset, scene: &Scene, view: &View, pass: &str) -> Result<Vec<u8>> {
    render_from(asset, scene, Camera::saved(scene, view)?, Some(view), pass)
}
fn render_from(
    asset: &Asset,
    scene: &Scene,
    camera: Camera,
    saved: Option<&View>,
    pass: &str,
) -> Result<Vec<u8>> {
    let width = camera.size;
    let encode = |pixels: &[u8]| {
        let Some([x, y, w, h]) = saved.and_then(|v| v.crop) else {
            return png(width as u32, width as u32, pixels);
        };
        let mut crop = Vec::with_capacity(w * h * 3);
        for row in pixels.chunks_exact(width * 3).skip(y).take(h) {
            crop.extend_from_slice(&row[x * 3..(x + w) * 3]);
        }
        png(w as u32, h as u32, &crop)
    };
    let (name, value) = pass
        .split_once(':')
        .map_or((pass, None), |(a, b)| (a, Some(b)));
    let number = |default: f32| -> Result<f32> {
        value.map_or(Ok(default), |v| {
            v.parse::<f32>()
                .ok()
                .filter(|x| x.is_finite())
                .ok_or_else(|| format!("E502 expected a finite number in '{pass}'"))
        })
    };
    let mode = match name {
        "zebra" => Mode::Zebra(number(0.)?.to_radians()),
        "studio-reflections" => Mode::Reflections(number(23.)?.to_radians()),
        "curvature" => {
            let limit = number(100.)?;
            if limit <= 0. {
                return Err("E502 curvature scale must be positive".into());
            }
            Mode::Curvature(limit)
        }
        "section" => return encode(&section(scene, camera, number(0.5)?)?),
        "overlay" => {
            let path = value
                .filter(|s| !s.is_empty())
                .ok_or("E502 provide overlay:REFERENCE.png")?;
            let reference = crate::texture::Image::read(std::path::Path::new(path))?;
            let mask = render_pixels(asset, scene, camera, Mode::Silhouette, saved);
            let pixels = overlay(&reference, &mask, width);
            return encode(&pixels);
        }
        _ if value.is_some() => return Err(format!("E502 unknown pass '{pass}'")),
        "glossy-black" => Mode::GlossyBlack,
        "silhouette" => Mode::Silhouette,
        "beauty" => Mode::Paint,
        "beauty-off" => Mode::PaintOff,
        "beauty-opaque" => Mode::Opaque,
        "clay" => Mode::Clay,
        "normals" => Mode::Normals,
        "albedo" => Mode::Albedo,
        "roughness" => Mode::Roughness,
        "metallic" => Mode::Metallic,
        "ao" => Mode::Occlusion,
        "uv" => Mode::Checker,
        "weather" => Mode::Weather,
        "repeat" => Mode::Repeat,
        "emissive" => Mode::Emission,
        "ids" => Mode::Ids,
        _ => return Err(format!("E502 unknown pass '{pass}'")),
    };
    encode(&render_pixels(asset, scene, camera, mode, saved))
}

pub(crate) fn match_background(asset: &Asset, scene: &Scene, view: &View) -> Result<Vec<u8>> {
    Ok(render_pixels(
        asset,
        scene,
        Camera::saved(scene, view)?,
        Mode::Clay,
        Some(view),
    ))
}
pub(crate) fn silhouette(asset: &Asset, scene: &Scene, view: &View) -> Result<Vec<u8>> {
    Ok(render_pixels(
        asset,
        scene,
        Camera::saved(scene, view)?,
        Mode::Silhouette,
        Some(view),
    ))
}
fn render_pixels(
    asset: &Asset,
    scene: &Scene,
    camera: Camera,
    mode: Mode,
    saved: Option<&View>,
) -> Vec<u8> {
    let cam = Camera::new(
        scene,
        saved.map_or(Vec3::new(-0.65, 1.3, 0.8), |v| v.light),
        1536,
    );
    let depth = if mode.optical() || matches!(mode, Mode::Opaque | Mode::Clay | Mode::GlossyBlack) {
        cam.raster(asset, scene, None, mode)
    } else {
        Vec::new()
    };
    let light = Light {
        cam,
        depth,
        exposure: saved.map_or(1., |v| v.exposure.exp2()),
    };
    view(asset, scene, &light, camera, mode)
}
pub fn id_hex(index: usize) -> String {
    let [r, g, b] = id_color(index).to_array().map(|x| (255. * x).round() as u8);
    format!("#{r:02X}{g:02X}{b:02X}")
}

fn direction(width: usize, azimuth: f32, elevation: f32) -> Result<Vec3> {
    if !(64..=1536).contains(&width) || !azimuth.is_finite() || !(-90.0..=90.0).contains(&elevation)
    {
        return Err("E501 use width 64..1536 and finite degrees with elevation -90..90".into());
    }
    let (a, b) = azimuth.to_radians().sin_cos();
    let (c, d) = elevation.to_radians().sin_cos();
    let dir = Vec3::new(a * d, c, b * d);
    Ok(dir)
}

// Retain the framing of the full render but rasterize just one pixel.
pub fn pick(
    asset: &Asset,
    scene: &Scene,
    pixel: [usize; 2],
    width: usize,
    azimuth: f32,
    elevation: f32,
) -> Result<serde_json::Value> {
    let dir = direction(width, azimuth, elevation)?;
    pick_at(asset, scene, pixel, Camera::new(scene, dir, width))
}

pub fn pick_view(
    asset: &Asset,
    scene: &Scene,
    [x, y]: [usize; 2],
    view: &View,
) -> Result<serde_json::Value> {
    let cam = Camera::saved(scene, view)?;
    let [left, top, w, h] = view.region();
    if x >= w || y >= h {
        return Err("E503 pixel outside crop".into());
    }
    pick_at(asset, scene, [left + x, top + y], cam)
}

fn pick_at(
    asset: &Asset,
    scene: &Scene,
    [x, y]: [usize; 2],
    mut cam: Camera,
) -> Result<serde_json::Value> {
    if x >= cam.size || y >= cam.size {
        return Err("E503 pixel outside render".into());
    }
    cam.principal -= Vec2::new(x as f32, y as f32);
    cam.size = 1;
    let mut surface = [Surface::default()];
    let depth = cam.raster(asset, scene, Some(&mut surface), Mode::Ids)[0];
    if !depth.is_finite() {
        return Ok(serde_json::json!({"ok":true,"hit":false}));
    }
    let s = surface[0];
    let (name, p) = scene.parts.iter().nth(s.id).unwrap();
    Ok(
        serde_json::json!({"ok":true,"hit":true,"id":name,"source":p.source,"triangle":s.triangle,
        "position":cam.world(0.5,0.5,depth),"normal":s.n,"material":p.material,"uv":s.uv,
        "design":crate::fitting::provenance(asset,name,p,s.triangle,cam.world(0.5,0.5,depth)),
        "finish":crate::export::inspect_finish(asset,scene,&p.material)?,
        "layers":crate::masks::pick(&asset.materials[&p.material],s.uv)?}),
    )
}

fn heatmap(curvature: f32, limit: f32) -> Vec3 {
    let palette = [
        Vec3::new(0.05, 0.12, 0.35),
        Vec3::new(0., 0.6, 0.9),
        Vec3::new(0.1, 0.85, 0.55),
        Vec3::new(1., 0.8, 0.1),
        Vec3::new(0.97, 0.13, 0.08),
    ];
    let t = 4. * (curvature.min(limit).ln_1p() / limit.ln_1p()).clamp(0., 1.);
    let i = (t as usize).min(3);
    palette[i].lerp(palette[i + 1], t - i as f32)
}

// Slice triangles by a camera-parallel plane. Draw the resulting segments,
// including internal cavities, instead of just clipping the visible pixels.
fn section(scene: &Scene, cam: Camera, fraction: f32) -> Result<Vec<u8>> {
    if !(0. ..=1.).contains(&fraction) {
        return Err("E502 section fraction must be in 0..1".into());
    }
    let mut lo = f32::INFINITY;
    let mut hi = -lo;
    for part in scene.parts.values() {
        for &v in &part.mesh.points {
            let z = cam.project(part.frame.point(v)).z;
            lo = lo.min(z);
            hi = hi.max(z);
        }
    }
    let plane = lo + (hi - lo) * fraction;
    Ok(section_at(scene, cam, plane))
}

fn section_at(scene: &Scene, cam: Camera, plane: f32) -> Vec<u8> {
    let width = cam.size;
    let mut pixels = vec![255; width * width * 3];
    for part in scene.parts.values() {
        let vertices = part
            .mesh
            .points
            .iter()
            .map(|&v| cam.project(part.frame.point(v)))
            .collect::<Vec<_>>();
        for t in &part.mesh.triangles {
            let mut first = None;
            for k in 0..3 {
                let (a, b) = (vertices[t[k]], vertices[t[(k + 1) % 3]]);
                // Half-open orientation avoids duplicates at vertices.
                if (a.z < plane) == (b.z < plane) {
                    continue;
                }
                let t = (plane - a.z) / (b.z - a.z);
                let projected = cam.focal.map_or(t, |f| t * (f - b.z) / (f - plane));
                let p = a.lerp(b, projected).truncate();
                if let Some(q) = first {
                    segment(&mut pixels, width, p, q);
                } else {
                    first = Some(p);
                }
            }
        }
    }
    pixels
}

fn segment(pixels: &mut [u8], width: usize, a: Vec2, b: Vec2) {
    // Clip first. With fixed framing a segment can extend far beyond the image.
    let d = b - a;
    let (mut start, mut end) = (0_f32, 1_f32);
    for axis in 0..2 {
        if d[axis] != 0. {
            let lo = (-2. - a[axis]) / d[axis];
            let hi = (width as f32 + 2. - a[axis]) / d[axis];
            start = start.max(lo.min(hi));
            end = end.min(lo.max(hi));
        }
    }
    if start > end {
        return;
    }
    let (a, b) = (a + d * start, a + d * end);
    // Stamp antialiased circular samples every quarter pixel.
    let count = (a.distance(b) * 4.).ceil().max(1.) as usize;
    for i in 0..=count {
        let p = a.lerp(b, i as f32 / count as f32) - 0.5;
        let lo = (p - 1.5).max(Vec2::ZERO).as_uvec2();
        let hi = (p + 1.5).min(Vec2::splat(width as f32 - 1.)).as_uvec2();
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let base = 3 * (y as usize * width + x as usize);
                let alpha = (1.35 - p.distance(Vec2::new(x as f32, y as f32))).clamp(0., 1.);
                for (channel, tint) in [230., 195., 165.].iter().enumerate() {
                    let v = &mut pixels[base + channel];
                    *v = (*v).min((255. - tint * alpha) as u8);
                }
            }
        }
    }
}

pub(crate) fn overlay(reference: &crate::texture::Image, mask: &[u8], width: usize) -> Vec<u8> {
    let mut pixels = vec![255; mask.len()];
    let size = Vec2::new(reference.width as f32, reference.height as f32);
    let fit = size.max_element() / size;
    for (i, pixel) in pixels.as_chunks_mut::<3>().0.iter_mut().enumerate() {
        let x = i % width;
        let y = i / width;
        let uv = ((Vec2::new(x as f32, y as f32) + 0.5) / width as f32 - 0.5) * fit + 0.5;
        let mut color = Vec3::ONE;
        if uv.min_element() >= 0. && uv.max_element() <= 1. {
            let uv = uv.clamp(0.5 / size, Vec2::ONE - 0.5 / size);
            let image = reference.sample(uv, false);
            color = color.lerp(image.truncate(), image.w);
        }
        if mask[i * 3] < 255 {
            let inside = 1. - mask[i * 3] as f32 / 255.;
            let edge = x == 0
                || y == 0
                || x + 1 == width
                || y + 1 == width
                || [i - 1, i + 1, i - width, i + width]
                    .iter()
                    .any(|j| mask[j * 3] > 128);
            let tint = if edge {
                Vec3::new(1., 0.1, 0.05)
            } else {
                Vec3::new(0., 0.8, 1.)
            };
            color = color.lerp(tint, inside * if edge { 1. } else { 0.25 });
        }
        *pixel = color.to_array().map(|c| (255. * c).round() as u8);
    }
    pixels
}
