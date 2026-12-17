//! Material-space effects. All inputs are sampled before replacing a channel
//! so imported maps, procedural finishes and plain colours use the same path.
use super::*;

pub(super) fn apply(t: &mut Textures, m: &Material, grooves: Option<Image>) {
    let n = m.resolution;
    let scratch = |uv| grooves.as_ref().map_or(0., |map| map.sample(uv, false).x);
    let scuff = |rough, uv| {
        let target = m.scratch_roughness.unwrap_or(rough);
        rough + (target - rough) * scratch(uv)
    };
    let point = |i| (Vec2::new((i % n) as f32, (i / n) as f32) + 0.5) / n as f32;
    if m.coat_variation > 0. || (m.clearcoat > 0. && grooves.is_some()) {
        let data = (0..n * n)
            .into_par_iter()
            .map(|i| {
                let p = point(i);
                let f = |k| periodic(p, k, k, m.seed ^ 0xbb295);
                let patch = f(6) * 0.63 + f(24) * 0.29 + f(173) * 0.08;
                let abrasion = m.coat_variation * (patch * 1.8 - 0.46).clamp(0., 1.);
                let layer = t.coat_at(p, m);
                let roughness = (layer.y + (patch - 0.42) * m.coat_variation * 0.68).clamp(0., 1.);
                [
                    byte(layer.x / m.clearcoat * (1. - 0.74 * abrasion)),
                    byte(scuff(roughness, p)),
                    0,
                    255,
                ]
            })
            .collect();
        t.coat = Some(Image::new(n, n, data));
    }
    let oxidation = if m.oxidation_exposure {
        0.
    } else {
        m.oxidation
    };
    let oxide = m
        .oxidation_tint
        .as_deref()
        .map(crate::spec::hex_linear)
        .unwrap_or(Vec3::new(0.145, 0.038, 0.009));
    let alter_base = m.variation > 0. || oxidation > 0.;
    let score_base = m.clearcoat == 0. && grooves.is_some();
    if !alter_base && !score_base {
        return;
    }
    let mut albedo = vec![[255; 4]; n * n];
    let mut orm = albedo.clone();
    albedo
        .par_iter_mut()
        .zip(&mut orm)
        .enumerate()
        .for_each(|(i, (a, o))| {
            let p = point(i);
            let mut data = t.data(p);
            if alter_base {
                let rgba = t.base(p);
                let noise = |k| periodic(p, k, k, m.seed ^ 0xadfb8451) - 0.5;
                let mottling =
                    noise(4) * 0.48 + noise(13) * 0.31 + noise(51) * 0.13 + noise(217) * 0.08;
                let tone = m.variation * mottling;
                let colour = rgba.truncate() * (1. + tone * 0.94);
                data.y += tone * 0.84;
                // Independent, sharp-edged oxide islands. The rim becomes porous
                // and diffuse before the dark orange core obscures the substrate.
                let bloom = if oxidation > 0. {
                    let pattern = mottling + noise(31) * 0.16 + noise(174) * 0.21;
                    ((pattern + oxidation * 0.58 - 0.4) * 18.).clamp(0., 1.)
                        * (oxidation * 5.).min(1.)
                } else {
                    0.
                };
                let rust = oxide * (1.08 + noise(117) + noise(9) * 0.84);
                data = data.lerp(
                    Vec3::new(data.x * 0.83, 0.77 + noise(69) * 0.17, 0.035),
                    bloom,
                );
                let [r, g, b] = colour.lerp(rust, bloom).to_array().map(|x| byte(srgb(x)));
                *a = [r, g, b, byte(rgba.w)];
            }
            if score_base {
                data.y = scuff(data.y, p);
            }
            *o = data.extend(1.).to_array().map(byte);
        });
    if alter_base {
        t.albedo = Some(Image::new(n, n, albedo));
        t.color = Vec3::ONE;
        t.occlusion |= oxidation > 0.;
    }
    t.orm = Some(Image::new(n, n, orm));
    t.rough = 1.;
    t.metal = 1.;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{compile, parse};
    #[test]
    fn chained_finishes_lower_to_flat_options() {
        let a = parse(
            r##"asset Test:
    walnut = material("#89401F",0.48,resolution=128)
        .wood(species="walnut", grain=0.8, variation=0.35)
        .varnish(roughness=0.28)
        .edge_wear(amount=0.16)
        .scratches(density=0.08, direction=12)
    steel = material("#333538",0.38,0.85,resolution=128)
        .brushed(scale=0.15)
        .edge_wear(amount=0.35, exposed="#999A98")
        .cavity_dirt(amount=0.24)
        .micro_scratches(amount=0.12)
    a = box(0.1,0.1,0.1).material(walnut)
    b = box(0.1,0.1,0.1).material(steel).offset(x=0.2)
"##,
        )
        .unwrap();
        assert_eq!(a.materials["walnut"].clearcoat_roughness, 0.28);
        assert_eq!(
            a.materials["steel"].exposed_color.as_deref(),
            Some("#999A98")
        );
        let scene = compile(&a, 0).unwrap();
        assert!(scene.textures["steel"].coat.is_none());
        assert!(scene.textures["walnut"].coat.is_some());
    }

    #[test]
    fn aged_wood_and_leather_remain_dielectric() {
        for finish in ["oak", "walnut", "maple", "wood", "leather"] {
            let material: Material = serde_json::from_value(serde_json::json!({
                "color":"#925636","roughness":0.54,"finish":finish,
                "wear":1.0,"resolution":128,"seed":45,
            }))
            .unwrap();
            let t = Textures::prepare(&material).unwrap();
            let pixels = &t.orm.as_ref().unwrap().pixels;
            assert!(pixels.iter().all(|p| p[2] == 0));
            assert!(pixels.iter().any(|p| p[1] > 166));
        }
    }

    #[test]
    fn oxidized_metal_changes_more_than_colour() {
        let a = parse(
            r##"asset Test:
    metal=material("#ACACAC",0.19,1,oxidation=0.57,resolution=128)
    panel=box(0.15,0.1,0.1).material(metal)
"##,
        )
        .unwrap();
        let scene = compile(&a, 0).unwrap();
        let t = &scene.textures["metal"];
        let maps = t.orm.as_ref().unwrap();
        let pigment = t.albedo.as_ref().unwrap();
        assert!(
            maps.pixels
                .iter()
                .zip(&pigment.pixels)
                .any(|(m, c)| m[0] < 230 && m[1] > 160 && m[2] < 30 && c[0] > c[2])
        );
        assert!(maps.pixels.iter().any(|m| m[1] < 70 && m[2] > 240));
    }

    #[test]
    fn painted_coat_replaces_roughness_and_multiplies_strength() {
        let mut m: Material = serde_json::from_str(
            r##"{"color":"#fefefe","clearcoat":0.8,"clearcoat_roughness":0.1,"roughness":0.71}"##,
        )
        .unwrap();
        let path = std::env::temp_dir().join(format!("mw-coat-{}.png", std::process::id()));
        let img = Image::new(1, 1, vec![[128, 199, 0, 255]]);
        std::fs::write(&path, img.png().unwrap()).unwrap();
        m.clearcoat_map = Some(path.clone());
        let t = Textures::prepare(&m).unwrap();
        std::fs::remove_file(path).unwrap();
        assert!(
            t.coat_at(Vec2::ZERO, &m)
                .distance(Vec2::new(0.40157, 0.78039))
                < 0.0001
        );
        assert_eq!(t.rough, 0.71);
    }

    #[test]
    fn layer_validation_is_actionable() {
        for (field, expected) in [
            ("edge_wear=-1", "edge_wear"),
            ("wear_width=0", "wear_width"),
            ("cavity_dirt=2", "cavity_dirt"),
            ("oxidation=1.5", "oxidation"),
            ("scratch_spread=21", "require scratches"),
            ("coat_variation=0.5", "clearcoat"),
            ("exposed_color=\"invalid\"", "exposed_color"),
            ("clearcoat_map=\"coat.png\"", "clearcoat"),
        ] {
            let s = format!("asset Test:\n    a=material({field})\n    b=box(1,1,1).material(a)");
            let a = parse(&s).unwrap();
            assert!(compile(&a, 0).err().unwrap().contains(expected));
        }
    }
}
