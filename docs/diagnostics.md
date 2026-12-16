# Inspecting freeform surfaces

Start with the untextured skin. A stripe that jumps across a panel joint can indicate a gap or a normal discontinuity. A stripe that stays connected but changes direction abruptly can indicate a curvature change. Vary the lighting and repeat the inspection at a higher tessellation to distinguish a shape issue from sampling noise.

```sh
./mw inspect examples/bonnet.mesh --surface skin
./mw render examples/bonnet.mesh --mode zebra skin
./mw render examples/bonnet.mesh out/curvature.png 25 65 900 curvature:40 skin
./mw render examples/bonnet.mesh out/cut.png 90 0 900 section:0.66
./mw render examples/alloy.mesh out/outline.png 0 0 900 silhouette casting
for phase in 0 30 60 90 120 150; do
    ./mw render examples/bonnet.mesh "out/studio-$phase.png" 25 65 900 "studio-reflections:$phase" skin
done
```

With `--mode`, the default camera uses azimuth 33°, elevation 19° and width 900 px. The command creates `out/<asset>/<pass>.png`, replacing any previous image for that pass. Choose a filename before `--mode` to keep multiple images. In the positional form, specify the output file, azimuth, elevation, width, pass and optional instance. An explicit output directory must already exist. Isolating a part changes automatic framing. Use a [saved camera](camera.md) to hold framing fixed while isolating a part.

| Pass | Interpretation |
| --- | --- |
| `zebra` or `zebra:90` | Black and white stripes reflected from a surrounding sphere. The angle shifts the stripe pattern by a fraction of a cycle, with 360° per cycle. |
| `studio-reflections` or `studio-reflections:45` | Five reflected softbox strips. The argument rotates the lights around the view axis in degrees, default 23°. |
| `glossy-black` | Inspect the surface under studio lighting with a uniform dark gloss. |
| `curvature` or `curvature:40` | Per-triangle heatmap of the fastest rate of normal change. Blue represents flat faces and red the specified limit in inverse metres, default 100. Intermediate colors follow a logarithmic scale. A cylinder of radius 25 mm reads about 40 on the side. |
| `section` or `section:0.75` | Intersect every triangle with a plane parallel to the image. Depth runs from 0 at the far bounds to 1 at the near bounds. The default 0.5 cuts through the middle. Use a value strictly inside the bounds to avoid coincident faces. |
| `silhouette` | Black mask on white, including visible openings. |
| `overlay:reference.png` | Center a PNG from the working directory in the frame and draw the model mask in translucent cyan with a red contour. Crop and align the reference to match the orthographic view first. Aspect ratio is preserved. |
| `normals` | Shaded world-space normals including material normal maps. |

Zebra, studio reflections, gloss and curvature use the compiled mesh normals before material perturbations. Surface renders respect alpha cutouts. A section uses physical triangles and ignores material transparency.

## Measuring flat and steep stretches separately

A long chord can hide a short, steep shoulder. Run `./mw inspect FILE --section PART AXIS=STATION [START END] [--lod N]` over each stretch and compare the results. For example, take two measurements across the bonnet at the same station, then check a trimmed section lengthwise.

```sh
./mw inspect examples/f40_corner/FrontQuarter.mesh --section bonnet v=0.5 0 0.3
./mw inspect examples/f40_corner/FrontQuarter.mesh --section bonnet v=0.5 0.3 0.67
./mw inspect examples/f40_corner/FrontQuarter.mesh --section bonnet u=0.55 --lod 1
```

- `v=0.5` fixes V and measures toward increasing U. `u=0.55` fixes U and measures toward increasing V. The optional interval defaults to 0 through 1. Coordinates use the same normalized design domain as `surface(u,v)`, independent of texture packing.
- `rise_mm` is the signed endpoint displacement along the outward axis, opposite the local back vector for a patch or panel. Bridges use world Y. `world_up` gives the measurement axis after placement. `run_mm` is the endpoint distance projected onto the plane perpendicular to that axis. `slope_deg` is the signed angle of this chord above that plane.
- `length_mm` follows the triangulated skin. `max_slope_deg` is the largest absolute segment angle. `steepest_deg` and `steepest_interval` give its signed value and location. `max_chord_deviation_mm` measures the greatest 3D distance from the finite chord, at `worst_t`. These extrema use every intersected triangle. The nine `samples` are a compact preview with world coordinates in **millimetres** and local slope in degrees.
- `complete` means continuous coverage. On a trimmed host, `gaps` lists the missing intervals. For `partial` coverage, read the separate `spans`. Endpoint measurements across missing geometry are null. A section entirely inside a hole is `unmeasured`. Inspect the cover separately if it has its own skin. This command measures the selected LOD, before normal maps or material relief.

## Measuring a part or joint

`./mw inspect FILE --surface PART` measures one full-resolution instance. The result includes the following fields.

- `curvature` reports the maximum and 95th percentile across triangles. The measurement is the largest singular value of the linear normal gradient inside each triangle. Up to eight high values are listed with triangle IDs and world positions in metres, separated by at least 3% of the part's bounding diagonal.
- `curvature_reversals` counts smooth edges where the signed normal curvature across the edge switches sign. Each side must contribute roughly 0.25° of normal change over its triangle altitude. It reports the largest jump in inverse metres and the edge midpoint in world space. Inspect the location with zebra stripes. Designed inflections, sampling noise and ripples can all cause reversals.
- `normal_split_edges` counts edges where the compiled corner normals disagree by more than 0.01° at either shared vertex. Hard edges and intentional creases contribute. `max_normal_split_deg` gives the largest disagreement.
- `symmetry` reflects every vertex across local X = 0 and measures the distance to the nearest point of the same mesh. It reports maximum and RMS error in mm, plus the worst vertex in local coordinates. This is a sampled bilateral measurement. Radial and off-center objects can score poorly by design.
- `self_intersections` counts touching or crossing triangle pairs within the part and lists up to eight pairs of triangle IDs. Pairs sharing a vertex are excluded. The test uses floating-point separating axes with zero added tolerance. It can miss numerical edge cases or folds between immediate neighbors.

## Checking seam coverage

For a declared join, bridge or named patch boundary, the build report includes a `seams` entry for each requested span at each LOD. Incomplete declared coverage raises W404. To measure one pair of skin edges, use `front`, `rear`, `left` or `right` after the instance name.

```sh
./mw inspect examples/shoulder.mesh --seam hood.right fender.left
./mw check examples/shoulder.mesh --seam hood.right fender.left --lod 2
./mw check examples/failures/seam.mesh
```

The last fixture deliberately loses contact halfway along the edge. Both parts still belong to one contact group. Its explicit edge check reports the unmatched interval `[0.5,1]`, the largest gap of 4 mm and the location of that gap. The final check exits with E402. Change `4mm` to `0` to repair it.

To enforce a physical gap on every build, add a pair of full skin edges to `check`. The two sides can have different segment counts. The check covers the entire edge, even if a separate join covers only a span. It uses the declared bridge direction where applicable, the requested distance and a default tolerance of 0.1 mm. Its result appears in `checks`. The CLI also returns a structured `seam` on E402 when the comparison fails.

```python
    check(hood.right, fender.left, distance=3mm, tolerance=0.05mm)
```

The equivalent JSON entry in `checks` uses metres.

```json
{"from":"hood.right","to":"fender.left","distance":0.003,"tolerance":0.00005}
```

The tool merges the UV breakpoints of both edges, then compares each interval's endpoints, midpoint and point of minimum separation under linear interpolation. The comparison uses the unwrapped skin parameter even after texture packing. For undeclared edges it assumes increasing parameters and a zero gap. For a declared edge it uses the authored span, direction and gap. Inspect the full report when several spans connect the same pair. A direct query selects the first matching declaration.

| Measurement | How to read it |
| --- | --- |
| `status` | `complete` means every interval meets the positional tolerance. `partial` and `detached` indicate missing coverage. `unmeasured` means there were no comparable intervals. Only `complete` passes the explicit seam check. |
| `measured_length_mm`, `expected_length_mm`, `coverage` | Length within 0.05 mm of design clearance, total sampled span length and their ratio. The first edge supplies lengths, falling back to the second for missing segments. A missing interval on both edges is flagged in `unmatched_spans` even if its length is unknown. |
| `min_gap_mm`, `max_gap_mm`, `max_gap_error_mm` | Minimum and maximum separation and largest absolute error relative to `design_gap_mm`. Positions use world metres. |
| `max_normal_angle_deg`, `max_facet_angle_deg` | Shaded normal disagreement and geometric triangle normal disagreement. Compare both when a smooth highlight conceals coarse tessellation. |
| `max_cross_curvature_delta_per_m` | Sampled difference in signed curvature from the normal gradients across neighboring triangles. Use `continuity_exempt` to skip smoothness judgments at sharp edges and intentional gaps. |
| `base_curvature` | For two declared patches with explicit control data, compare analytic normal curvatures along the transverse parameter directions at up to 17 locations. This measures the fair base surfaces before sculpting and seam corrections. A null result means the derivatives are unavailable. |

Neither the sampled measurements nor a finite set of analytic derivative evaluations certifies continuity between samples. Compare the zebra pass at successive resolutions.

`./mw inspect FILE --surface LEFT RIGHT` includes the first declared comparison between the parts. Without a declaration, it looks for oppositely wound edges with coincident endpoints within 0.05 mm. It compares skin edges on two panels, patches or bridges, and split edges on other solids. An unmatched search reports `unmeasured`. Use `--seam` when you know which edges were intended to match. The Rust equivalents are `diagnostics::inspect`, `diagnostics::inspect_seam` and `Scene::seams`.

## Locating a folded grid

Run `./mw check examples/failures/fold.mesh` to reproduce a folded cell. The CLI writes `out/Fold/grid-error.png` even if no valid mesh exists. A build with an explicit output directory places the diagnostic there. The image marks the failing cell in red and the failing sample with a cross. U increases rightward and V downward. Dense grids show a subset of lines.

The JSON error's `grid` object records the operation, source, zero-based sampled row and column, grid dimensions in vertices, normalized UV, local and world position in metres, LOD and suggested repair. Radial transforms use the first instance. For a patch, check `grid.patch` for nearby cage controls and candidate sculpting features. The failing sample may lie between authored controls. Change the last vertex's X from `-0.2` to `1` in the fixture and repeat the check.

## Reviewing geometry and texture costs

Inspect `costs` in `./mw inspect FILE` or in each level of `report.json`. The report groups radial copies under their source declaration, lists generated components by name and totals costs by material and assembly. `triangles` and `vertices` count every drawn instance. The vertex count uses the GLB exporter's split key, including normals, tangents and both UV sets. `stored_triangles`, `stored_vertices` and `unique_meshes` count shared geometry once. A change in the local direction of world up can require an extra stored mesh for vertex dust. `texture_bytes` estimates uncompressed RGBA8 base levels without mipmaps. Feature entries show all maps on their material. The assembly counts each material's maps once.

`review` flags features with at least 512 triangles, more triangles than projected pixels and less than 2,025 projected pixels per instance. The estimate sums front-facing triangle areas in the standard 900 px preview before occlusion. Overlapping faces can inflate it. Check the target camera and LOD before simplifying a flagged feature. The compiler leaves the geometry unchanged.

## Find the authored control behind a pick

```sh
./mw pick examples/gt3rs-native.mesh 275 326 --view examples/rs992/Fender.json
./mw pick examples/gt3rs-native.mesh 345 170 --view examples/rs992/Wing.json
```

For native sources the CLI traces the expanded part to `design.authored.path`, including the assembly call, loop or mirror block and declaration, with file and line locations. `controls` lists up to eight named numeric literals referenced by that construction. `tables` gives the first three referenced arrays and `functions` the first six helper definitions. Follow `truncated` when the dependency closure is larger. The ordinary `source` field keeps any custom author label. JSON input retains its original picking behaviour.

The trace follows lexical references through named expressions. A named region on a generated component narrows the search to that feature and the host. A pick on the entire host can include several features. These references are editing candidates. They cannot establish that a scalar changes the selected pixel, particularly when function arguments or conditionals are involved. Ordinary compilation and live updates skip this trace.
