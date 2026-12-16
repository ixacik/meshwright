# Paint, glass and recessed lighting

Approve the silhouette, cross-sections and moving reflections first. Cut
the pocket and verify its clearances before assigning glass. A bright line
in front of a lens still sits in front when the lens becomes transparent.
Put the emissive mask on the recessed interior and use a separate cover.
Give windows a cabin or dark backing. Otherwise the studio background or
the opposite side of the assembly will show through.

```python
    paint = material("#3A5179", 0.32, 0.64, clearcoat=1, clearcoat_roughness=0.1)
    lens = material("#F7FCFF", 0.08, transmission=1, ior=1.5,
                    thickness=3mm, tint="#B7E3FF", attenuation_distance=50mm)
    thin = material("#D8F3FF", 0.1, transmission=0.96)
```

All parameters are also JSON material keys. Lengths are metres in JSON.

```json
{
  "color":"#F7FCFF", "roughness":0.08, "transmission":1, "ior":1.5,
  "thickness":0.003, "tint":"#B7E3FF", "attenuation_distance":0.05
}
```

| Material key | Meaning |
| --- | --- |
| `clearcoat`, `clearcoat_roughness` | Strength and perceptual roughness of a second dielectric specular layer. Both default to zero and range from zero to one. By default the coat follows the smooth surface above the base normal map. Give it its own tangent normal via `clearcoat_normal_map` (+Y PNG) or generate it with `orange_peel` (0–1). Adjust strength with `clearcoat_normal_scale` (0–32). |
| `transmission` | Fraction of the dielectric base that transmits light, from zero (default) to one. Use zero metallic. Base color and textures filter transmitted light. |
| `roughness` | Controls the base highlight and blurring of transmitted light. Start near 0.08 for polished glass. |
| `ior` | Index of refraction for the base dielectric, at least one, default 1.5. |
| `thickness` | Optical thickness. Match the physical cover thickness separately. Zero (default) models a thin sheet without volume absorption or refraction offset. For a thin sheet use base color for tinting. |
| `tint`, `attenuation_distance` | For positive thickness, the sRGB color of white light after travelling the given distance inside the medium. Defaults to white at one metre. A shorter distance strengthens the absorption. |

For a closed lens keep `double_sided=false`. When back faces are explicitly
enabled they form another optical layer in the native preview. Alpha cutoffs
still remove pixels completely and are useful for perforations.

## Verification

```sh
./mw render examples/corner.mesh out/on.png 15 8 768 beauty
./mw render examples/corner.mesh out/off.png 15 8 768 beauty-off
./mw render examples/corner.mesh out/oblique.png 45 8 768 beauty
./mw render examples/corner.mesh out/fallback.png 15 8 768 beauty-opaque
./mw textures examples/corner.mesh out/optics
```

`beauty-off` disables emission at every depth for this view, leaving the
export unchanged. Use it to judge unlit reflectors. Watch the highlight
slide over the interior as the camera moves. Picking and material passes
return the first visible surface. Isolate the interior for `emissive`,
`roughness`, `albedo` and `normals` or inspect the extracted maps.

The GLB declares optional `KHR_materials_clearcoat`, `KHR_materials_ior`,
`KHR_materials_transmission` and `KHR_materials_volume` extensions as needed.
Brushed surfaces and fabric can add `KHR_materials_anisotropy` and
`KHR_materials_sheen`. The extracted materials.json stores the same optical
factors. Its `clearcoat_normal` filename and `clearcoat_normal_scale` replace
the GLB texture index and scale. A viewer
that ignores all extensions sees the ordinary opaque metallic-roughness
material with any authored cutouts. Preview this case with
`beauty-opaque`. A target that needs a lit signature without glass support
can use a dedicated material with the signature baked into its base and
emission maps.

The native renderer depth-sorts transmissive surfaces per sample and
composites in linear light. It uses a screen-space parallel slab for the
refraction offset, distance-dependent absorption and an approximate
roughness filter. It cannot reveal hidden or off-camera geometry through
refraction. Transmissive surfaces do not cast shadows in optical previews.
Caustics, internal reflections, colored shadows and light cast by emissive
materials are absent. Check the GLB with the intended runtime lighting and
extension support before delivery.
