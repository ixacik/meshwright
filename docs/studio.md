# Studio renders and visual review

Use a studio render for a presentation image. Use the visual review for 12 inspection views in one PNG. Both read .mesh or JSON directly, using the compiled scene and its in-memory textures. They require no window, GPU or exported files.

## Studio

```sh
./mw render examples/motor.mesh --studio product
./mw render examples/motor.mesh out/hero.png --studio softbox --angle 32 22 --width 1800 --samples 48
./mw render examples/gt3rs.mesh out/side.png --studio automotive --angle 75 13 --transparent
./mw render examples/motor.mesh out/lens.png --studio outdoor --view examples/views/motor.json --width 1600 --aperture 0.008 --samples 48
./mw render examples/motor.mesh out/detail.png --studio product --view examples/views/motor.json \
  --aperture 0.012 --focus 0.93 --grain 0.65 --backdrop '#E4E1D9' --exposure 0 \
  --light -1 1 1 --light-size 0.45 --light-power 0.8 \
  --softbox 1 0.3 0.5 0.65 0.4 --softbox 0 1 -1 0.25 0.6 --samples 48
```

With no output path the image goes to `out/NAME/studio.png`. For an explicit path, create the destination directory first. Try the defaults for composition, then raise the sample count to smooth soft shadows and glossy reflections. Doubling both dimensions costs approximately four times as many rays at fixed samples.

| Setting | Behavior |
|---|---|
| `product` | Neutral light gray floor and controlled frontal reflections for screens and instruments. |
| `softbox` | Brighter fill, broad key and soft shadows. |
| `automotive` | Low three-quarter angle, long reflected strips and a darker floor. |
| `outdoor` | Blue sky illumination and a tighter key. |
| `--angle AZ EL` | Degrees, with the usual +Z front and elevation from -90 to 90. Perspective framing fits the projected vertices. |
| `--view FILE` | Reuse a saved orthographic or perspective camera, including target, crop, light direction and exposure. Mutually exclusive with `--angle`. |
| `--width N` | 64 to 4096 pixels across the full frame. Default 800, or the saved camera width. Crops scale proportionally. Automatic framing uses 5:4, or 3:2 for automotive. |
| `--samples N` | 1 to 512 samples per pixel. Default 8. Sampling is deterministic across thread counts. |
| `--bounces N` | Glossy surface bounces, 0 to 6. The default is 2. At 0, reflections sample only the environment. |
| `--indirect N` | Strength of local diffuse colour transfer, 0 to 1. The default is 0.3. Zero keeps contact occlusion and disables colour transfer. |
| `--aperture N` | Lens radius as a fraction of the focused image width, from 0 to 0.1. Zero is sharp throughout. In perspective, use a small positive value to focus on the target plane. |
| `--focus METRES` | Set the sharp plane by distance from the lens along the viewing axis, with a positive aperture and perspective projection. The camera, framing and aperture stay fixed. |
| `--backdrop '#RRGGBB'` | Use a seamless floor and horizon with this unshadowed sRGB colour at EV 0. Quote the hex value in a shell. Contact shading and shadows remain. Choose this or `--transparent`. |
| `--exposure EV` | Set the exposure from −16 to +16, overriding a saved view. Each stop doubles the light before tone mapping. |
| `--light X Y Z` | World direction from the subject toward the key. Overrides a saved light direction. Any finite nonzero vector is normalized. |
| `--light-size R` | Key radius on a plane one unit away, from 0 to 4. Defaults are 0.5 for product and automotive, 0.84 for softbox and 0.065 for outdoor. Zero gives hard shadows. |
| `--light-power P` | Key strength from 0 to 64, default 1. Zero leaves ambient fill, reflection cards and supplemental lights. |
| `--softbox X Y Z R P` | Add a distant circular emitter with its own direction, radius and power in those same units. Repeat up to eight times. Each casts a shadow and appears in glossy reflections, including with HDR. |
| `--grain SCALE` | Multiply procedural material relief from 0 to 4, default 1. Zero flattens generated normal detail. Imported normal and height maps, clearcoat, colour, roughness and exports retain their authored values. |
| `--hdr FILE` | Choose `@studio` or `@loft` for the calibrated browser panoramas, or supply a local equirectangular Radiance RGBE panorama, conventional -Y +X scanlines, up to 16 megapixels. Replaces analytic reflection cards and diffuse fill. The preset's light and floor remain. |
| `--transparent` | RGBA PNG with straight alpha at the silhouette. Omits the floor and its shadow from the background. Glass still counts as a surface. |
| `--lod N` | Select 0, 1 or 2. Put this option last. |

For a repeatable comparison use `./mw render examples/Calibration.mesh --studio product --hdr @loft --angle 8 10 --width 1800 --samples 48`. Both panoramas are embedded in the binary. Radiance environments use three bands of spherical harmonics for diffuse illumination so tiny bright sources contribute consistently at low sample counts. Glossy rays still sample the original panorama. The CPU camera, key light, tone mapping and ray bounces differ from the realtime view.

The CPU renderer traces camera rays, soft shadows, contact occlusion and separate glossy base and clearcoat reflections. Secondary hits use their own material, normal maps, emission and local lighting. Terminal rays, very rough surfaces and weak paths use the environment. One cosine-weighted probe gathers nearby diffuse and emissive light within 13.5% of the scene diagonal. Raise the sample count when glossy parts reflect one another or a bright insert sits close to a dark panel.

For a solid lens, set `transmission` and a positive `thickness`. Match the physical back wall to the optical thickness. The camera ray refracts at both modeled boundaries using Snell’s law and dielectric Fresnel factors. The shell sets the lateral shift. The material sets the absorption distance through the nominal thickness, adjusted for oblique incidence. Total internal reflection can continue to a further wall. Thin sheets with zero thickness transmit straight through.

The solver follows up to six transmitting objects and checks at most six interior wall hits per solid. Use closed, outward-oriented volumes, separate the optical layers and keep the camera outside the glass. The interior trace assumes a homogeneous body. Nested media, caustics, partial internal reflection paths and full diffuse global illumination are outside this approximation. Shadow rays filter through colour and absorption along a straight connection to the key. The floor is a presentation element and never enters a mesh or GLB. The saved camera's studio radius affects raster inspection stripes only.

Compare the same camera at two transport settings.

```sh
./mw render examples/corner.mesh out/direct.png --studio automotive --view examples/views/corner.json --bounces 0 --indirect 0 --samples 16
./mw render examples/corner.mesh out/transport.png --studio automotive --view examples/views/corner.json --bounces 3 --indirect 0.5 --samples 16
```

## Twelve-view review

```sh
./mw review examples/motor.mesh --visual
./mw review examples/motor.mesh --visual out/motor-review --lod 1
```

Look in `out/NAME/visual-lod0` by default, with the suffix following the selected LOD. The JSON response names the sheet, report and selected parts.

- `visual.png` contains front and rear three-quarter views, the front, right and top orthographic views, grazing reflection stripes, a section at the X midpoint, base color, roughness and three detail views.
- `visual.json` maps each image rectangle to its camera file and render pass. Rectangles exclude the caption. Subtract the rectangle's left and top coordinates to get local pick coordinates.
- `tile-01.json` through `tile-12.json` are ordinary saved cameras. Render any tile again after an edit, with the same LOD and pass.

The detail selector scores first hits in eight low-resolution views. Visible seams, changes in normals, depth and color, multiple materials and provisional parts increase the score. It reduces scores for nearby, repeated and overlapping features. Each detail records its selected point, material and source in the report. Surrounding geometry stays visible so you can judge the fit. Glass counts as a first hit. A very thin or heavily occluded part may be missed. The visual review complements the separate `review` command for measured gaps and explicit visibility constraints.

```sh
./mw render examples/motor.mesh out/detail.png --view out/Relay132/visual-lod0/tile-10.json
./mw pick examples/motor.mesh 192 192 --view out/Relay132/visual-lod0/tile-10.json
```
