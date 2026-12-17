# Blender and Cycles

Use Blender's own glTF importer to open the full-detail Meshwright geometry with its part hierarchy, animation clips, UVs and packed material maps. Each part stays selectable in Blender. Editable Principled materials, a camera, lights and a curved studio sweep are saved in the scene.

The checkout launcher needs Python 3.9+ and Blender with glTF and Cycles available. On macOS, `brew install --cask blender` installs Blender. The bridge looks for `blender` on PATH and in the standard macOS app location. Use `--blender /path/to/blender` or the `BLENDER` environment variable to override it. The bridge starts a fresh background process with script auto-execution disabled. It leaves open Blender windows alone and requires no MCP server.

## Export and render

```sh
./mw blender examples/motor.mesh
./mw render examples/motor.mesh out/motor-shot.png --engine cycles \
    --update out/motor-blender/motor.blend --gpu --samples 32 --width 1200
./mw blender examples/stratocaster.mesh --out out/guitar --render \
    --angle 8 11 --width 720 --height 1500 --samples 64 --gpu
./mw render examples/Viper.mesh --engine cycles --studio automotive \
    --angle 35 13 --width 1600 --height 960 --samples 64
```

The first command creates `out/motor-blender/motor.blend`. The next updates that scene and writes a PNG. A positional PNG path implies rendering. Without one, `--render` writes next to the scene. The command returns a JSON report with absolute output paths, dependencies, part and material counts, packed texture count, Blender version and selected device. A new export refuses to overwrite an existing scene. Use `--update FILE.blend` or choose a separate `--out DIR`. Rendered PNGs at the specified path are replaced.

| Option | Effect |
| --- | --- |
| `--studio product` | Balanced key, fill and strip lights with a neutral sweep. Default. |
| `--studio softbox` | Larger key and lighter backdrop |
| `--studio automotive` | Darker sweep, overhead strip and narrow highlights |
| `--angle AZ EL` | Fit a 60 mm perspective camera, using degrees from the front and horizon. Default 33 and 19. |
| `--view FILE.json` | Use a [saved camera](view.schema.json) in Meshwright coordinates. Supports position, target, up, projection, span, fov, width and exposure. Use a resolved view without crop or fit_fov. Studio lighting is independent of the view's raster light. |
| `--width W --height H` | Default 1024 square. Height defaults to width unless using a live viewport camera. Saved camera span and field of view are horizontal. |
| `--hdr FILE` | Pack an environment image into the studio world |
| `--transparent` | Hide the sweep and render RGBA with film transparency |
| `--samples N --gpu` | Default 64 samples on CPU. With `--gpu`, select an available Metal, OptiX, CUDA, HIP or oneAPI device, falling back to CPU when no backend is detected. |

The geometry uses Blender's Z-up convention after glTF import. Meshwright `[x,y,z]` in metres becomes Blender `[x,-z,y]`. Material translation depends on the glTF extensions supported by that Blender installation. Check reflective, translucent and anisotropic finishes under the intended lights. A successful export carries through existing intersections and fit errors. Run the normal checks and closeup review before rendering.

## Match the live viewport

Open the inspector with **I**. Choose **Geometry → Save Cycles camera** to download a [bridge camera](cycles-view.schema.json). The file records the viewport dimensions, horizontal field of view or orthographic span, orientation, pan, zoom and exposure. Pan becomes lens shift so objects at different depths keep their framing. Pass its path to `--view`. For example, with the download in the current directory, run

```sh
./mw render examples/motor.mesh --engine cycles --view motor.cycles.json \
    --out out/motor-framed --width 1600 --samples 64
```

With a viewport file, setting only the width keeps the aspect ratio to the nearest pixel. Setting both dimensions explicitly overrides it. The bridge exports the full assembly. Inspection overlays, cut planes, hidden neighbours, playback, preview lighting and reference images stay in the viewer. Use **Copy view** to return to the interactive session.

## Photography plans

Use the [motor plan](motor.photo.json) as a starting point. The [JSON schema](photo.schema.json) lists valid ranges. Plans work on both native and JSON assets. The Python equivalent is `export(..., photo="docs/motor.photo.json")`.

```sh
./mw render examples/motor.mesh --engine cycles --out out/motor-photo \
    --photo docs/motor.photo.json --width 1200 --height 960 --samples 64
```

All plan sections are optional. Missing part IDs, unknown finishes and misspelled keys fail the export. An update with a materials-only or empty plan keeps the camera, studio and environment. Plans containing `camera`, `lights` or `ambient` rebuild the generated studio and environment, including the camera. Give `--hdr`, `--studio` and `--angle` again if needed. The live watcher tracks plan edits.

**Camera.** The default perspective camera fits the whole asset using a 60 mm lens, 36 mm horizontal sensor and 1.12 framing margin. Use `camera.subject` to fit the bounding box of one exact part ID while keeping the surrounding geometry visible. Set `lens_mm`, `sensor_mm` and `margin` to adjust the composition. A saved `--view` already defines framing and focal angle, so omit subject, lens and margin with it.

For depth of field, use `f_stop` on a perspective camera. The focus plane passes through the center of the subject or the saved camera target. Set `focus` to another exact part ID for a different focal plane. `blades` selects circular bokeh at 0 or a polygon with 3 to 16 blades. `exposure` adjusts the image in stops independently of aperture. The report includes the resulting lens, sensor width, aperture and generated focus distance in metres.

**Light panels.** Set `lights` to replace the studio panels. An empty list leaves just the environment. Every panel points at the full asset center. `offset` is an XYZ vector in Meshwright coordinates from that center, with Y up. Both offset and the two values in `size` use the largest full asset dimension as one unit. The bridge multiplies `power` by the square of that dimension in metres for consistent illumination when the asset scales. `color` is linear RGB from 0 to 1. `roll` rotates the panel about local Z in degrees. `ambient` sets the world strength, including when using an HDR.

**Surface layers.** Each key in `materials` is an exact compiled finish name. On Blender's Principled shader the specified inputs replace their imported values. Unspecified inputs retain the imported material.

| Fields | Effect |
| --- | --- |
| `coat`, `coat_roughness`, `coat_ior` | Clear finish weight, roughness and refractive index |
| `film_nm`, `film_ior` | Thin film thickness in nanometres and film index |
| `anisotropy`, `subsurface`, `sheen`, `sheen_roughness` | Reflection anisotropy, subsurface and sheen controls |
| `grain_mm`, `relief_um`, `roughness_variation` | Local 3D noise with a nominal feature scale in millimetres, bump distance in micrometres and maximum additive roughness deviation |
| `grain_axis`, `grain_aspect` | Direction and length-to-width ratio of the 3D noise. Supply both with `grain_mm`. The direction uses Meshwright XYZ and must have length at least 0.000001. |
| `grain_origin_mm` | World-space XYZ origin in millimetres. Include it with `grain_mm` to share a continuous field across parts. |

For example, this plan gives the motor's enamel a vertical brushed finish with a nominal 0.4 mm width and 4.8 mm length. The grain affects both roughness and relief.

```json
{"materials":{"enamel":{"grain_mm":0.4,"grain_axis":[0,1,0],"grain_aspect":12,
  "grain_origin_mm":[0,0,0],"roughness_variation":0.05,"relief_um":6}}}
```

With a world origin, resizing panels or moving their seams keeps grain phase fixed at unchanged world positions. Omit the origin for part-local coordinates when a piece rotates or translates. Local coordinates assume a stable object origin. Neither mode tracks material flow through deformation.

Relief composes with the imported normal map. Roughness variation adds to the texture or base value and clamps the result to 0–1. These additions affect shading only. They leave the source geometry and exported GLB unchanged. Physical scales assume unit-scale imported objects. Thin film and other shader inputs require a Blender version that supports them. The background tests use Blender 5.3.

An update without a plan carries the saved surface recipe forward. Supply an empty plan `{}` to return to source finishes. A changed recipe refreshes only the affected finishes. Omit `--keep-materials` when changing the recipe.

## Update a saved scene

```sh
./mw blender examples/motor.mesh --update out/motor-blender/motor.blend --live
```

The foreground watcher checks the source, compiler-reported includes and maps, camera and environment paths. Each successful edit produces a new saved scene. Add `--render` to update the PNG too. Stop with Ctrl-C. Reopen the saved file in Blender to see the result. The bridge cannot see unsaved changes in an open window. Save Blender work before running an update.

- The active scene must carry the same absolute `mw_source` path. Each imported object has an exact `mw_id` and compiler `source` in its custom properties. Use those IDs even if Blender shortened a name. Meshwright owns the objects tagged with `mw_id` in the Geometry collection and rebuilds their meshes, parenting, animation and transforms. Model geometry changes in the source. Keep custom objects outside the generated collection.
- An update keeps edited materials for matched part IDs with the same finish name and unchanged source material data, including texture bytes. Source changes normally refresh the affected finish. When they would overwrite detected saved Blender shader edits, the update stops before publishing and reports conflicting part IDs. This includes deleting a part, changing its source ID or assigning a different finish. Use `--keep-materials` to prefer existing edits for matching part and finish IDs, or `--refresh-materials` to deliberately rebuild all generated materials from source.
- The comparison uses a saved fingerprint of the original top-level node types, names, socket values, links and common operation modes. Renaming a material or changing a custom property alone does not count as a shader change. Edits inside groups, repainted images, animation, unsupported node properties and unsaved changes can go undetected. Older scenes lack fingerprints until updated. Back up manually edited scenes before updating.
- Camera and light edits remain unless you pass `--reframe`, `--angle`, `--view`, a named shot or a plan with camera, lighting or ambient settings. Those options rebuild the generated studio and world. Use `--reframe --studio automotive` to change the studio on an existing scene. Supply the desired render settings again on each invocation.
- A failed compile or render leaves the previous exports in place. The watcher reports errors and retries after a dependency changes. A scene changed on disk during export is protected against replacement.

## Python

```python
from meshwright.blender import export

result = export("examples/motor.json", "out/motor-json", render=True,
                samples=16, width=640, angle=(24, 15))
print(result["blend"], result["png"])
export("examples/motor.json", update=result["blend"], keep_materials=True)
```

The [Python builder](python.md) offers the same export via `asset.blender(...)`. Use the checkout launcher or `python3 -m meshwright.blender` for the foreground watcher. Run `python3 -B scripts/test_blender.py` for background render, update and live-reload tests.

## Shot finishes

A native studio or shot can declare Cycles material settings with `.finish("steel",coat=.2,grain=.3mm,relief=1um,roughness_variation=.01)`. Use a material name once per shot including inherited studio settings. A shot's JSON `materials` maps exact finish names to objects. For example, `{"steel":{"coat":0.2,"grain":0.0003,"relief":0.000001,"roughness_variation":0.01}}` uses metres. The bridge converts these two lengths to `grain_mm` and `relief_um`. The remaining scalar settings use the same names as photography plans. Axis, origin and aspect overrides are available in external photography plans. Native brush maps and local Cycles relief are cumulative.

Export results now list `finish_overrides` by Blender material name. Each entry identifies the source material, requested recipe, recipe origin, replaced Principled inputs, grain frame, field-driven roughness, saved material reuse, detected graph changes and digest. Saved manual edits can change the final appearance. In particular `saved_material_replaces_incoming` identifies an incoming recipe that was superseded. The report covers the managed importer and bridge. External shader scripts and later hand edits require separate checking. An extra warning marks additive roughness variation over 0.1 or relief over 10% of grain scale. For a fixed-camera comparison see [finish inspection](finishes.md#trace-a-visible-finish).
