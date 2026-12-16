//! Conjugate the rigid frame by a world reflection and a local reflection.
//! This keeps GLB nodes proper rotations even for rotated asymmetric geometry.
use super::*;
use crate::articulation::Reflect;

fn reflected_mesh(input: &Mesh, sign: Vec3) -> Mesh {
    let mut m = input.clone();
    // Strokes are recorded on the source in its original local frame.
    m.sculpts.clear();
    m.deformation.clear();
    m.modifier_resolution = None;
    for pocket in m.pockets.values_mut() {
        pocket.normal *= sign;
        pocket.mouth *= sign;
        for p in pocket.floor.iter_mut().chain(&mut pocket.inset) {
            *p *= sign;
        }
    }
    for x in m.points.iter_mut().chain(&mut m.implicit_normals) {
        *x *= sign
    }
    for (p, n) in &mut m.perimeter {
        *p *= sign;
        *n *= sign
    }
    for t in m.triangles.iter_mut().chain(&mut m.inner) {
        t.swap(1, 2)
    }
    for t in m.uv.iter_mut().chain(&mut m.wrapped).chain(&mut m.lightmap) {
        t.swap(1, 2)
    }
    for (_, t) in &mut m.skin {
        t.swap(1, 2)
    }
    for ns in &mut m.normals {
        ns.swap(1, 2);
        for n in ns {
            *n *= sign
        }
    }
    for ts in &mut m.tangents {
        ts.swap(1, 2);
        for t in ts {
            *t *= sign.extend(-1.)
        }
    }
    m
}

pub(super) fn insert(
    scene: &mut Scene,
    p: &Part,
    plane: &Reflect,
    lod: usize,
    mut shared: Option<Arc<Mesh>>,
) -> Result<()> {
    require(
        p.offset == Vec3::ZERO
            && p.rotate == Vec3::ZERO
            && p.modifiers.is_empty()
            && p.behind.is_none()
            && p.fit_in.is_none()
            && p.regions.is_empty()
            && p.pockets.is_empty()
            && p.edge_fillet.is_none()
            && p.split.is_none()
            && p.returns.is_empty(),
        "reflect inherits placement and shape from the source. Set origin and normal on the reflection plane",
    )?;
    let basis = match &plane.anchor {
        Some(a) => scene.anchor(a)?,
        None => Frame {
            p: Vec3::ZERO,
            q: Quat::IDENTITY,
        },
    };
    let normal = basis.q
        * plane
            .normal
            .unwrap_or_else(|| plane.axis.unit())
            .try_normalize()
            .ok_or("reflect requires a finite nonzero normal")?;
    let origin = basis.point(plane.origin);
    let reflect = |p: Vec3| p - 2. * normal.dot(p) * normal;
    let sign = Vec3::ONE - 2. * plane.axis.unit();
    let count = p.radial.as_ref().map_or(1, |r| r.count);
    require(
        (1..=256).contains(&count) && scene.parts.len() + count <= 4096,
        "invalid reflected pattern count or instance limit",
    )?;
    let material = p
        .lod_material
        .as_ref()
        .filter(|alt| lod >= usize::from(alt.from_lod))
        .map_or(&p.material, |m| &m.material);
    for i in 0..count {
        let (source, id) = if p.radial.is_some() {
            let name = plane
                .source
                .strip_suffix("[0]")
                .ok_or("reflect radial pattern needs [0] on source")?;
            (format!("{name}[{i}]"), format!("{}[{i}]", p.id))
        } else {
            (plane.source.clone(), p.id.clone())
        };
        let original = scene
            .parts
            .get(&source)
            .ok_or_else(|| format!("unknown reflected source {source}"))?;
        let mesh = shared
            .get_or_insert_with(|| Arc::new(reflected_mesh(&original.mesh, sign)))
            .clone();
        let q = original.frame.q;
        let axes = [Vec3::X, Vec3::Y, Vec3::Z].map(|v| reflect(q * (sign * v)));
        let frame = Frame {
            p: origin + reflect(original.frame.p - origin),
            q: Quat::from_mat3(&glam::Mat3::from_cols_array_2d(&axes.map(|v| v.to_array())))
                .normalize(),
        };
        require(
            frame.p.is_finite() && frame.q.is_finite(),
            "non-finite reflection",
        )?;
        let route = original.route.iter().map(|v| *v * sign).collect();
        scene.triangles += mesh.triangles.len();
        require(scene.triangles <= 3_000_000, "scene exceeds 3M triangles")?;
        scene.parts.insert(
            id,
            Instance {
                frame,
                mesh,
                material: material.clone(),
                route,
                source: p.source.clone(),
                quality: p.quality,
                parent: p
                    .on
                    .as_deref()
                    .map(split)
                    .transpose()?
                    .map(|(name, _)| name.to_owned()),
                spin: p.spin,
                collision: p.collision,
            },
        );
    }
    Ok(())
}
