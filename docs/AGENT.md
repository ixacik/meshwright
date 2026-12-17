# Meshwright authoring guide

Start with `examples/motor.mesh` and its shared library in `examples/materials/factory.mesh`. Run `./mw guide` anywhere the binary is installed to read this reference. The engine is headless. Keep the .mesh files and source PNGs together in version control. The GLBs and previews are build products.

Keep [live preview](viewer.md) open for modelling and use [observe](observe.md) to find unseen parts, test edits in memory and verify relationships. Start with [native authoring](native.md) for models from one source. Use [implicit fields](implicit.md) for continuous skin, [organic forms](organic.md) for cages, [construction](construction.md) for sheets, cables, posing, constraints and populations, [appearance](appearance.md) for paint, groom and shots, and [sectors](world.md) for spatial budgets. Send finished geometry to [Blender and Cycles](blender.md) for photographic rendering.

When a pick needs to turn into an edit, run `./mw handles FILE PART --triangle INDEX` or send a pick with `"handles":true`. Inspect the measured response, preview one change with `./mw trial FILE PART NAME=VALUE --out NEW_DIR` and protect any fixed parts. See [observe](observe.md) for the agent protocol. Use [repair](repair.md) to compare fixes for a failed fit and [history](history.md) to prepare, apply or reverse a revision-checked edit. Inspect the proposal before applying it.

Use [assembly](assembly.md) or `./mw guide assembly` for face-relative rows, spanning supports, bands, insertion limits, reach, access, slides and pixel-based curve quality. Run `./mw doctor FILE --physical` for grouped collision candidates and section sheets. Use `./mw check FILE --agent --brief --physical --strict` for a short edit response.

Use `./mw ops shape` for signatures and `./mw how fit a windshield` to discover a workflow. The [agent modelling guide](intelligence.md) covers spatial queries, guarded edits, solving, tracing, variants and revision comparisons. Start vehicles with [CoachworkStudy](../examples/CoachworkStudy.mesh). See [independent panes](regions.md), [local polishing](patch.md), [rigid parts](assembly.md), [Python sessions](python.md) and [Blender handoff](blender.md). Run `./mw critique FILE` for ranked inspection sheets and coverage gaps.

Use [check_units()](units.md) to catch incompatible scalar dimensions. Try [`./mw layout PLAN.json`](constraints.md) for a coupled linkage and [`./mw triangulate MATCH.json`](validation.md) for multi-view landmarks. Add `--surface-pixels 128` to a 320 px survey for directional coverage and suggested cameras. Use [`./mw visual-review prepare`](observe.md#ask-for-an-independent-image-review) for image-only evaluation. Record decisions and recheck repaired contacts across sessions with [remember and recall](intent.md).

## Share live progress first

Before writing the first model declaration, choose the source paths and run `./mw preview examples/Project.mesh` with the actual paths for this request, in tab order. They can be missing. **Immediately send the complete `viewer` URL from the JSON as a clickable HTTP link in chat.** Keep that URL and edit the same sources throughout. The local browser shows Waiting until the first successful save. Save an early silhouette and then small, valid changes. Keep part names stable so selections, isolation and pinned views survive edits.

The launcher starts or reuses the local server. It needs Node.js 18+ and a WebGL 2 browser on the same machine. The active source tab watches includes, maps and its review plan. A failed edit leaves the previous good model visible. Use Copy view or Copy details to revisit the same angle and source. Press I for lighting, LODs, checks and exterior review. If the launcher reports a blocked server, explain how to start `./mw live` locally and open the registered link. Continue authoring and validating the model. See [viewer.md](viewer.md) or `./mw guide viewer` for controls and limits.

Use [revolve_section, fill_section, fitted_handle, guided_loft and scatter_vessel](construction.md) for connected profiles, parameterised attachments and contained populations. Check [individual endpoints and shape limits](review.md#local-joins-silhouettes-and-finish-limits). Run [`./mw fit-sections`](fit-sections.md) on measured outline targets and [`./mw finish-review`](finishes.md) for a questionable highlight.

## Detail levels

Use full detail by default. Only generate or check lower levels when requested or explicitly needed by the target, such as a game. Then add `--all-lods` to build or doctor. For smaller distant textures, `build --texture-lod` also enables all levels.

Set a full-detail `triangle_budget` early. In `report.json`, rank `costs.features` by `triangles` to include all copies. A small repeated detail can cost more than the entire body. Use material masks for surface marks, share panel rows at joins and use `profile_sweep(...,steps=1)` on pre-sampled paths. Check the silhouette and highlights from fixed cameras after each reduction.

On a repeated round feature use `.sampling(error_px=0.15,px_per_m=4000)` to choose angular samples from the closest delivery scale. JSON parts accept `"sampling":[0.15,4000]`. The error bounds the circular chord approximation at the supplied scale. It does not predict shading quality or displaced geometry. This uses the same round forms and 12–192 segment range as `silhouette`. An explicit local target beyond the maximum is rejected. Unmarked objects retain their usual segment counts.

For round parts of very different sizes, try `silhouette = [0.45,400]` at asset scope (JSON uses the same pair). This targets 0.45 pixels of circular chord error at 400 pixels per metre. The compiler chooses 12–192 segments for supported round forms at full detail. A tight budget can reduce those counts and trigger W318. Explicit cylinder sides, profile sweeps and panel grids still need their own sampling choices. See the [Viper generator](../examples/viper/design.py) for an example.

## Physical detail

Read `./mw guide realism` for worked examples. Use `.seat(host.side(angle,fraction),radius=…)` to orient a fitting and verify its footprint, `.nest` to cut a matching top pocket, and named loft `landmarks` with `tangents` for carved transitions. Use `print_on` for local lettering on curved hosts. Use `./mw check FILE --agent --brief --strict` for the shortest fit and lettering report.

## Compact editing

Try [Liberty](../examples/liberty-compact.mesh) for a complete organic model in one native entry file. Use [block functions and closed parametric surfaces](curves.md) to keep expensive samples out of source, [fitting](surfacing.md) to seat secondary layers, and [spatial finishes](finishes.md) to vary repeated materials. Run `./mw check FILE --agent --since-last --out target/edits` before and after each change. For an important part add `--part ID --min-visible 0.6`. See [edit feedback](feedback.md) for crops, thresholds and persistent requests.

## Verify intent before export

Run `./mw doctor FILE` and inspect the returned close-ups and coverage. Pin a finding in the viewer or use **Review tests** to capture an expected first hit or pair clearance. Give critical relationships explicit rules in `NAME.review.json`, then use `./mw doctor FILE --require visibility,clearance` with the categories that matter for this design. Zero tests means untested. See [doctor](doctor.md) for fast filtered inspection, stack picks, repeated requests and delivery checks. Place text on its host with `.label` or `.engrave`, using `offset=[dx,dy]` for physical distances from the face centre. Use `.attach(host.side(angle,fraction))` to seat fittings normal to a curved solid. For curved key rows, signed crown dishes and named legends use [controls](../examples/components/controls.mesh) and [graphics](graphics.md).

## Deliver the finished review

Use the web viewer for every model. After checking all builds, share the same clickable HTTP review URL in the final reply. Keep the requested models in tab order. If a standalone export is needed, link the GLB directly. Do not launch a desktop viewer. Use `./mw preview out/Relay132 out/Aster` to review existing builds in the browser.

### Check the shape before the finish

Compare the silhouette and internal landmarks against fixed views before tuning materials. Use [the radio review](../examples/StudioRadio.review.json) as a compact example. In the viewer, inspect oblique clay, sweep the light, then compare sections at the same station. Verify direction with [bends](direction.md) and openings with [depths](depth.md). Record the actual passed, failed and unchecked counts. An untested category cannot establish a match. See [review](review.md#verify-a-design-at-every-detail-level) and [matching](matching.md#use-fixed-views-in-builds).

## Complex and parallel models

For a complete native exterior see `examples/gt3rs-native.mesh`. Run `./mw guide adaptive` for curvature-driven tessellation and `./mw guide team` for section contracts. Use `./mw team examples/gt3rs-native.mesh optics` to validate one contribution with its prerequisites. Include cross-section clearance and required contact tests in the full model review.

## Find a small working example

Run `./mw guide quick` for one complete asset or `./mw guide --task keyboard` for a task recipe. Use `./mw describe loft` for syntax and `./mw examples --feature hinge` for source locations. Guide chapters are embedded in the binary.

- For a computer or machined enclosure, read [macbook-compact.mesh](../examples/macbook-compact.mesh). Include [electronics components](../examples/components/electronics.mesh) and [finishes](../examples/materials/electronics.mesh) independently. Use a single [plate](plate.md) with cutouts or chain named `.pocket`, `.cut`, `.inlay` and `.extract` on stock. Specify independent radii with `.fillet(plan=…,top=…,bottom=…)`.
- Put repeated subassemblies in a [component](composition.md). Use `for`, `mirror(x):`, `.array`, `.grid`, `.pivot` and `.hinge` to move them together. For curved upholstery, read [ribbon-chair.mesh](../examples/ribbon-chair.mesh). Draw a [profile](curves.md) once with arcs, Béziers, tangent constraints or SVG paths and vary it with a `fn`.
- Use [graphics](graphics.md) for `.label`, `.engrave`, `.decal`, text atlases and `.perforate`. Check [shading and fit](shading.md) with `./mw inspect FILE --audit`. Run `./mw check FILE --summary --strict` to catch a failed `.fit_in` constraint. Find the worst retained triangle with `./mw check FILE --explain W301 --part ID`.
- Run `./mw build FILE --summary --strict` to check full detail. Use `./mw review FILE --visual` for 12 inspection views and `./mw render FILE --studio product` for a [studio render](studio.md). Use [Python](python.md) to generate a source file from external data.

## Start here for a vehicle, lamp or fitted window

For a bonnet or stamped panel, shape the continuous skin before cutting openings. See [FrontQuarter.mesh](../examples/f40_corner/FrontQuarter.mesh) for a network of center, valley, crest and outer guides. To raise or lower a whole side of a fold, use `.shoulder(path,height,width)`. Vary the height along the path and tune `round`, `inner_slope` and `outer_slope` for the transition. For a rib with a flat top and two ramps, use `.section_profile(path,profile)` with physical offset and height pairs. Copy the folds and ribs in [pressed_panel.mesh](../examples/pressed_panel.mesh). Run `./mw guide patch` for the full options.

For wheel wells and removable panels start with [coachwork.mesh](../examples/coachwork.mesh). Build the whole skin first. Use `.return_edge` for a rolled edge, matching liner and optional back wall. Use `.extract_region` to cut a flush panel with a physical gap, two facing returns and a recessed seal. See [the region guide](regions.md) for sizing and checks.

1. Approve the silhouette and section profiles before small details. Check the paint under moving stripes. Start with `examples/shoulder.mesh` for two connected panels.
2. Cut the opening once. Follow [corner.mesh](../examples/corner.mesh) for a wraparound pocket, seal, lens and rigid internals. Use `./mw guide regions` for the whole workflow. Keep one named outline and fit rigid objects with `.behind`. Use the same approach on a machine window as in [instrument.mesh](../examples/instrument.mesh).
3. Paint fine graphics with `.mask`. Never add a raised mesh just to change color. Inspect the maps and try `beauty-off` before switching the lights on. When exporting multiple levels, compare them from the same saved view. Use [the bake guide](bake.md) for transferring rigid detail to the floor at LOD 2. Add `samples=4,ao_radius=18mm` to a baked mount for smoother projected edges and local contact shading. At this level the insert checks describe the fit before baking and the section shows an empty pocket.

For a two-edit test, **copy** `examples/corner.mesh`, change `shoulder` from 350mm to 380mm and `tip` from [0.89,0.735] to [0.86,0.68]. Keep all other declarations intact. Run `./mw build COPY out/CornerEdited`, then `./mw render COPY out/CornerEdited/corner.png --view examples/views/corner.json`. Inspect the region and mount checks at each LOD in report.json. The maximum flush deviation should stay below 0.5 mm and the internal clearances should remain positive. Compare the front and grazing cameras too. Use the fixed section view in [regions.md](regions.md). For the underlying light path, run `./mw pick examples/corner.mesh 565 272 --view examples/views/corner.json lamp_floor`.

## Freeform modeling

For vehicle surfaces start with [bonnet.mesh](../examples/bonnet.mesh) and [alloy.mesh](../examples/alloy.mesh). Run `./mw guide surfacing` for the worked examples and `./mw guide benchmarks` for the inspection cameras. The command also accepts `patch`, `profiles`, `openings`, `blend`, `diagnostics` and `finishes`.

For a trimmed panel, the visible outer edge normal comes from the original grid. Align the last two rows with the neighboring surface tangent and verify with the zebra pass. See the shared corner grids in [the native GT3 RS shell](../examples/rs992/coach.mesh).

For a continuous corner, use [fold.mesh](../examples/fold.mesh). Set the outgoing tangent with `.turn_edge` and let the next panel follow with `.flow`. For a long glossy highlight use `.join("rear",bonnet.right,"G2",width=36mm)` as in the front quarter. Measure the final joint with `./mw inspect FILE --seam flank.rear bonnet.right` at each LOD. A zero gap alone can hide a sharp change in slope.

For machined or forged parts, draw the flat faces and fillets in the sweep profile. Keep mating lands coplanar and try a zero-radius union first. Check with moving strip lights before increasing the blend radius.

1. If both lengthwise guides and cross-sections control the shape, start with [network.mesh](../examples/network.mesh). Edit a guide, split the common surface with `.span` and join the sections. Run `./mw guide patch` for guide reconciliation and measured G2 enforcement. For a simple grid, define the perimeter and primary curvature with a patch. Use a surface with named edges to follow adjacent panels. Check the silhouette and studio reflections before adding detail.
2. Shape the skin with `.crown`, `.inflate`, `.depress`, `.bulge`, `.inset`, `.emboss`, `.ridge`, `.groove`, `.crease` and `.pinch`. Use `.fair` or `.relax` to smooth the underlying cage while keeping the perimeter. Use `.opening` or `.intake` for a recessed through-hole.
3. For flowing solid forms, use a variable profile sweep, then `.blend_into` or `blend` to combine closed inputs. Use `.refine` before `.twist`, `.bend`, `.taper` and `.flare` on sparse geometry. Use `.subdivide` for Loop smoothing. [Fit to other geometry](surfacing.md#fit-to-other-geometry) with `.conform([a,b],clearance=1mm)`, `.drape([a,b],span=5cm,sag=2mm)`, `.wrap(handle,200deg)` or `.follow_edge(panel_a.front)`.
4. Run `./mw inspect examples/bonnet.mesh --surface skin` for sampled symmetry, curvature and intersection diagnostics. Add a second part to compare shared edges. Try `./mw render examples/bonnet.mesh --mode zebra skin`. Other surface passes include `studio-reflections:45`, `curvature:40`, `glossy-black`, `silhouette`, `section:0.5` and `overlay:reference.png`.

See the [surfacing guide](surfacing.md) for parameter ranges, operation order, continuity limits and LOD behavior.

## First asset

```python
asset Pedestal:
    segments = 48
    triangle_budget = 18000
    lightmap = 512
    radius = 120mm
    teal = material("#307783", 0.37, finish="cast", wear=0.46, seed=3)
    steel = material("#C9D0D5", 0.25, 0.93, finish="brushed")
    component bolt(r, h) = cylinder(r, h, sides=6).fillet(r/10).material(steel)

    column = revolve([[radius,0],[radius,24mm],[76mm,52mm],[70mm,230mm]], smooth=true)
        .material(teal).uv("wrap", [3,1]).collision("cylinder")
    flange = cylinder(radius,20mm).fillet(2mm).attach(column.top).material(teal)
    bolts = bolt(7mm,6mm).attach(flange.top).radial(8,radius-18mm).detail()
    check(column.top, flange.origin)
```

Save as `pedestal.mesh`, run `./mw build pedestal.mesh`, and open `out/Pedestal/sheet.png`. Extend the column and rebuild. The flange and bolts follow the new height.

## How to iterate

1. Set the real dimensions, dominant silhouette, symmetry and triangle budget. Build the largest parts first. Select `segments` from 12 to 192, default 48. A budget overrun is a warning. The separate compiler safety limit is 3 million triangles per detail level. Estimate repeated geometry by triangle cost. The solver has no fixed scene-wide instance limit. See [composition](composition.md) for source expansion limits.
2. Connect parts with anchors. Run `./mw check examples/motor.mesh` for full-resolution checks. Run `./mw inspect examples/motor.mesh` for bounds, contact groups, source lines, ID colors, UV ranges and colliders. Check an anchor with `./mw inspect examples/motor.mesh 'body.side(-90,0.5)'`.
3. Inspect clearances with `./mw measure examples/motor.mesh bearing.top shaft.origin`. Record important distances as `check(from, to, distance=0, tolerance=0.1mm)`. Use a pair of complete skin edges for a [seam check](diagnostics.md), such as `check(hood.right, fender.left, distance=3mm, tolerance=0.05mm)`. These must pass on each requested level. Contact groups detect separate shells. Overlap can count as contact. Inspect penetrations and nested shells visually.
4. Tune bevels, material response, texel density and wear under a fixed view. Positional renders auto-fit visible geometry. Freeze framing with `./mw save-view FILE view.json`, then use `./mw render FILE preview.png --view view.json` across edits and LODs. See [camera.md](camera.md) or `./mw guide camera` for perspective, cropping, landmark fitting and pixel comparisons. Use [multi-view fitting](matching.md) or `./mw guide matching` to optimize selected controls against traced curves, anchors and silhouettes. Keep a withheld view for validation.
5. Build the requested levels and inspect the report and PNGs. Import the GLBs in the target engine and check dimensions, texture filtering, shadows, pivots, collision and animation under game lighting.

```sh
./mw build examples/motor.mesh
./mw render examples/motor.mesh out/hero.png 33 19 900 beauty
./mw pick examples/motor.mesh 380 270
./mw render examples/motor.mesh out/plate.png 0 0 512 albedo nameplate
./mw render examples/motor.mesh out/checker.png 33 19 768 uv
./mw uv examples/motor.mesh body out/body-lightmap.svg 1
```

`render FILE OUTPUT.png [azimuth elevation width pass instance]` takes positional options. The destination directory must exist. The defaults are 33°, 19°, 900 pixels and `beauty`, matching preview.png. Zero azimuth faces the front from +Z. Positive angles orbit toward +X. Elevation ranges from −90 to 90 and width from 64 to 1536. Quote instance names containing brackets, such as `'fins[3]'`. Isolation shows only that instance. Passes are `beauty`, `clay`, `normals` (shaded world normals), `albedo`, `roughness`, `metallic`, `ao`, `emissive`, `uv` (eight checker cells per tile), `repeat` (source tile coordinates before atlas packing), `weather` (assembly fields), and `ids`.

`pick FILE X Y [azimuth elevation width]` uses the full assembly and zero-based pixel coordinates from the top left. It returns the part, declaration, material, triangle, world position, shading normal and UV at pixel center. A supersampled edge can contain multiple parts. Use a nearby interior pixel. The motor example above hits the rating plate.

## Language

One unindented `asset Name:` header starts a file. Indent its declarations with a consistent number of spaces. Use double-quoted strings, lowercase `true` and `false`, lists, `#` comments and ASCII identifiers like `end_cap`. Calls may span lines inside brackets or parentheses. A line starting with a dot continues the previous shape. Positional arguments precede named arguments.

Constants support decimal numbers, unary minus, parentheses, and scalar `+ - * /` with standard precedence. Bare lengths are metres. Suffixes are `mm`, `cm`, `m` and `deg`. Suffixes convert to numbers without dimensional type checking. Declare constants and component templates before use. Part references can point forward. Keep names unique across a build.

`include "materials/factory.mesh"` loads a headerless file of declarations into the current namespace. Paths resolve relative to the file containing the include or map. Use each library once. A `component name(parameters) = shape(...).modifier(...)` is a reusable single-part template. An indented `component name(parameters):` defines a local assembly. All parameters are required. Repeating a placement or material setting replaces its previous value. Sculpting strokes, cuts and mesh operations accumulate. Use an include for a collection of named parts. Includes require a file input. With stdin, map paths resolve from the working directory.

### Shapes

The coordinate frame is right-handed with +Y up, +Z front. For upright solids the origin is at the base center unless the profile supplies another origin. Arguments below are listed in positional order.

| Expression | Interpretation |
| --- | --- |
| `plate(outline,height,cuts=[],bevel=0)` | Flat stock with a rounded or polygonal outline, blind pockets and through holes. Use [sketch planes](plate.md) with `plane="xy"`, `"xz"` or `"yz"` and optional `reverse=true`. Set `auto_bevel=true` to narrow conflicting chamfers locally and report W302. Each cut uses `[[x,z],outline,depth,bevel]`. |
| `box(width,height,depth,bevel=0)` | Base centered in XZ. A positive bevel rounds all twelve edges and corners. |
| `cylinder(radius,height,bevel=0,sides=...)` | Omit sides for smooth walls. Set 3–192 for fixed faceted prisms. |
| `ring(inner,outer,height,bevel=0)` | Open bore. Keep bevel below half the wall thickness and height. |
| `ellipsoid([rx,ry,rz])` | Positive radii. Extends from Y=0 to Y=2ry. |
| `revolve(profile,smooth=false)` | List of [radius,height] pairs in strictly increasing height order. Only endpoints may touch the axis. |
| `loft(sections,smooth=false)` | Rows of [height,width,depth,corner_radius] with increasing height. Corner radius must be positive and smaller than each half-span. |
| `patch(rows,back)` | Interpolated cage with G0, G1 or G2 interior interpolation. Use `resolution=[u,v]` for explicit span counts. |
| `network_surface(longitudinal,transverse,back)` | Interpolate intersecting guide families, with independent detail between crossings. Network joins enforce sampled continuity at every compiled LOD. |
| `surface(front,rear,left,right,back)` | Four boundary curves or named edges. Equivalent to a patch with an edges array. |
| `bridge(from,to,back,continuity="G1")` | Join two named skin edges with a shaped strip. |
| `profile_loft(sections,smooth=true,lod_error=...)` | Height and changing closed outline pairs. For dense polygons use `smooth=false,lod_error=[1mm,4mm]` to reduce coarse levels. |
| `parametric(f,u=16,v=8,tolerance=...,turn=45deg,lod_error=...,args=[])` | Capped solid from `fn f(u,v)` returning XYZ. Close U, increase Y with V. Use multiline functions, `gauss` and `pchip` for organic shapes. See [curves](curves.md). |
| `profile_sweep(path,sections,twist=0,up=...,smooth=true,steps=...)` | Transport variable outlines along a spatial curve. Section stations run from 0 to 1. Use `steps=1` for pre-sampled paths and 2–16 for extra intervals between stations. |
| `blend(parts,radius=0,resolution=...,operation="union")` | Combine or remesh closed solids. Also supports subtract and intersect. |
| `sdf(balls,radius=0,resolution=...,operation="union")` | Generate a closed mesh from sphere and capsule fields. |
| `panel(rows,back,tolerance=...)` | A rectangular grid of XYZ points and a nonzero XYZ extrusion vector. Keep the surface single-valued along that vector. |
| `extrude(polygon,height,plane="xz",reverse=false)` | Strictly convex loop in either winding. Same plane options as plate. Omit the repeated last point. |
| `sweep(path,radius,bend=0)` | XYZ waypoints. For corners, bend must exceed radius and fit between neighboring points. |
| `pipe(from,to,radius,bend,lead=...)` | Route between anchors. Default lead is 2.5 × bend. Placement follows the endpoints in the rest pose. |

Smooth loft and revolve use shape-preserving cubic interpolation. Use closely spaced stations for a lip or shoulder. Avoid duplicate heights. Pipe routing does not avoid obstacles. For explicit control over a bend, define a sweep path.

### Carry a feature over a panel joint

Start with [shoulder.mesh](../examples/shoulder.mesh). Set `shoulder = 740mm` for the 30 mm widening test. One component defines the entire surface, including its metric ridge. Split it with `.span([0,0],[0.5,1])` and `.span([0.5,0],[1,1])`. Add `.join("left",hood.right,"G2")` to the second part so it follows the first at every LOD. Inspect `./mw inspect examples/shoulder.mesh --surface fender hood` and the [patch guide](patch.md) before tuning the ridge.

- `normal_offset=true` on a patch uses the length of the back vector along local inward normals for thickness. Leave it off for parallel translation.
- `.groove(path,0.5mm,1.5mm,metric=true)` cuts a 3 mm wide stroke. Use `.lock(path,20mm,metric=true)` to protect a glass edge from sculpting. The width is the falloff on each side.
- `.screen(0.5,[1,5,20],1080,60deg)` simplifies against a half-pixel target at three representative distances. An explicit `resolution` controls the reference grid. Check the coarse result from the intended distance.

### Modifiers and anchors

- `.material(name)` assigns one material to the part. Required on each final part.
- [`.sculpt(center,radius,delta,hardness=0)`](profiles.md) moves local vertices inside a spherical or ellipsoidal brush. Add `samples=4` for local refinement on a sparse form. Inspect movement, witnesses and section profiles with `./mw check FILE --explain W303`.
- `.fillet(radius)` sets the bevel on box, cylinder or ring.
- `.attach(body.top)` aligns the child's +Y with the parent anchor normal. Available anchors are `origin`, `center`, `top`, `bottom`, `left`, `right`, `front`, `back` (or `rear`), `side(angle,fraction)`, `surface(u,v)` on skins, and `start` or `end` on tubes and profile sweeps. A ring's top is on its axis. Side rays start at the bounds centerline and find the outermost surface. Angle 0 faces +X and −90 faces +Z. The height fraction lies strictly between 0 and 1.
- `.offset(x,y,z)` moves the origin in the parent attachment frame. `.rotate(x,y,z)` applies local intrinsic XYZ rotation in degrees. Both accept a list or individual axes, such as `.rotate(z=-90deg)`. Missing axes default to zero. Leave placement modifiers off pipes.
- `.radial(count,radius,phase=0)` repeats 1–256 copies around the attachment's Y axis. Each copy rotates with the pattern. Use `bolts[0].top` to target the first. Offset moves the pattern center.
- `.detail()` omits this part from LOD 2. Tag its dependent parts too. Distance checks must reference parts present at every level.
- `.spin(45)` exports a one-turn clip at 45 rpm around the part's local +Y. A negative value reverses motion. Attached children follow the parent. Enable looping on the receiving player. Each spinning node has a separate clip.
- `.collision("box")`, `.collision("sphere")` or `.collision("cylinder")` requests a fitted primitive in report.json. The cylinder axis is local Y. The report gives full box sizes, radii, heights, local centers and world transforms in metres with XYZW quaternions. Use the local center when parenting the proxy to the corresponding GLB node. Colliders are metadata for your importer.

## UVs and texturing

`.uv(mapping="surface", scale=[1,1], offset=[0,0], rotate=0)` scales first, rotates about UV zero in degrees and adds the offset. Negative scales mirror the image. All maps on one material share UV0. Images repeat outside the unit tile. Use `./mw uv FILE INSTANCE OUTPUT.svg [0|1]` to get a painting template clipped to the unit tile. Use atlas mapping for a unique paint layout.

| Mapping | Practical use |
| --- | --- |
| `"surface"` | Metric distances along generated surfaces. Scale [5,5] repeats a material about every 20 cm. |
| `"wrap"` | Normalize the perimeter and length of a tube or profile. Caps get their own overlapping tile. An integer U scale closes a repeating seam. |
| `"box"` | Project onto the dominant local face axis in metres. Useful for castings. Inspect seams on curved regions. |
| `"top"` | Fit the local +Y face. Keep the upper-left texel clear for side walls and the underside. |
| `"fit"` | Fit the local bounding box to one tile on each projection. Useful for flat labels. |
| `"atlas"` | Pack the generated charts into a padded unit square per mesh. Leave transforms at their defaults for unique coverage. |

Set `lightmap = 512` at asset scope to add a separate per-mesh TEXCOORD_1 with two pixels of padding on each chart boundary at that resolution. Use a power of two from 64 to 8192. Charts split by surface area and can stretch. Copies reuse their mesh's coordinates. The game engine must allocate per-instance lightmap space and bake lighting. UV0 atlas mode defaults to 1024 for padding when lightmap is absent. UV seams split render vertices. Normals and tangent handedness are embedded in each GLB.

### Imported PBR maps

```python
    scanned = material(
        albedo_map="steel/color.png", normal_map="steel/normal.png",
        roughness_map="steel/roughness.png", metallic_map="steel/metallic.png",
        ao_map="steel/ao.png", normal_scale=0.8, ao_strength=0.7)
    housing = box(24cm,12cm,18cm,4mm).material(scanned).uv("box", [4,4])
```

Use PNGs up to 16,777,216 pixels, maximum 8192 per side. Input is converted to 8 bits per channel. Supply sRGB albedo and emissive images and linear data maps. Convert color profiles before import. Use seamless tiles for repeating materials.

| Parameter | Meaning |
| --- | --- |
| `color`, `roughness`, `metallic` | First three positional material arguments. Hex sRGB tint, perceptual roughness and metallic factors. Defaults are white, 0.5 and 0. Corresponding map inputs default their scalar multipliers to 1 in .mesh. |
| `albedo_map` | Base color multiplied by linearized tint and vertex dust. Use `alpha_cutoff=0.5` for cutouts and `double_sided=true` to render back faces. |
| `normal_map` | Tangent-space +Y map. Use `flip_green=true` on −Y maps. `normal_scale` defaults to 1 and accepts 0–32. |
| `height_map` | Alternative to normal_map. Wrapped red-channel differences generate a normal map. Does not displace vertices. |
| `orm_map` | Single linear PNG, red occlusion, green roughness, blue metallic. |
| `ao_map`, `roughness_map`, `metallic_map` | Alternative to orm_map. Equal-size PNGs packed from their red channels. Missing channels use white multiplied by their factors. `ao_strength` defaults to 1. |
| `emissive`, `emissive_map` | Hex sRGB emission and an optional sRGB map. With a map the default multiplier is white. Emission does not cast light in the CPU preview. |

### Real-scale materials

Start with `include "materials/automotive.mesh"` beside the examples. Review all 18 authored looks with `./mw live examples/materials.mesh`. Use `tile=[95mm,95mm]` to set the physical repeat on metric charts and `orientation=90deg` to turn the grain. Use `anisotropy=0.6` for brushed metal, `sheen_color="#606066"` for fibres, or `clearcoat=1,clearcoat_roughness=0.12,orange_peel=0.16` for an independent coat normal. Leave `size` for masks.

For missing scans, run `./mw materials search fabric --scans`. Verify the source, visual match, tile dimensions, license and normal convention before importing. `./mw materials fetch` handles ambientCG PNG archives. `./mw materials import` validates local packs. Keep the saved declaration, manifest and PNGs together. See [finishes.md](finishes.md) or `./mw guide finishes` for commands and limitations.

### Local material detail

For a light signature, fuel door or marking, see [masks.md](masks.md) or run `./mw guide masks`. Chain `.mask("name",path=line,width=4mm,emissive="#CAEEFF")` after a material with `size=[width,height]` and `density=2000`. One outline can change color, roughness, metallic, occlusion, emission and the tangent-space normal map without changing the mesh. Use `.lod_material(baked,from_lod=1)` on a part to switch to a prepared replacement at a distance. Inspect its maps with `./mw textures FILE OUTPUT_DIR --lod 1`.

### Paint and glass

Use `clearcoat=1, clearcoat_roughness=0.1` for a smooth coat over paint.
For a lens, put emissive masks on the recessed interior and use a separate
cover with `material("#F7FCFF",0.08,transmission=1,ior=1.5,thickness=3mm)`.
Match this optical thickness to the geometry or omit it for a thin sheet.
Check the result in `beauty`, `beauty-off` (emission disabled) and
`beauty-opaque` (fallback without glTF extensions). See
[`./mw guide optics`](optics.md) for tint, absorption and preview limitations.

### Procedural finishes

```python
    blue = material("#276573", 0.34, finish="cast", grain=0.09, wear=0.53, seed=23)
    nickel = material("#C8CCD3", 0.24, 0.95, finish="brushed", resolution=1024)
```

Use `finish="cast"` for stippled metal, `"brushed"` for directional tool marks or `"paint"` for fine orange peel. Use `"carbon_fiber"` for twill weave and `"metallic_flake"` for flecked paint. The default `"plain"` supports grain and wear too. These controls generate a matched tile of color, normal and packed ORM images. Choose imported maps or procedural generation for those channels. An emissive map can accompany either. Grain, wear, dust and material factors are 0–1. Resolution defaults to 512 and accepts powers of two from 64 to 2048. Seed is an unsigned 32-bit integer.

Use `finish="oak"`, `"walnut"`, `"maple"`, `"wood"` or `"leather"` for organic surfaces. Try `variation=0.3` on the base and `clearcoat=0.7,clearcoat_roughness=0.19,coat_variation=0.35` for uneven varnish. `clearcoat_map` takes a linear PNG with strength multiplier in red and absolute roughness in green.

`wear` adds tiled chips and oxide. Use `edge_wear=0.5,cavity_dirt=0.4,wear_width=2mm,resolution=1024` for geometry-aware wear on convex and concave edges. This packs a texture atlas per material. Set `exposed_color`, `exposed_metallic` and `exposed_roughness` to specify the substrate. See [finishes](finishes.md) or `./mw guide finishes` for chained material syntax, directional scratches and atlas limits. Dust darkens upward-facing vertices in the rest pose. Inspect material repeats in the albedo and metallic passes.

For repeated blocks, `.instance_variation(hue=0.05,value=0.2,phase=1)` varies tint and UV offsets by instance name while retaining full texture resolution. For continuous assembly-space weathering, use `.macro_noise(scale=2m,strength=0.3)`, `.exposure(0.4)`, `.oxidation(0.7,exposure=true,tint="#418D7D")` or `.runoff(from=copper,length=1m)`. `.stochastic_tile()` breaks up repeats within large surfaces. [These effects](finishes.md#detail-across-many-parts) use an atlas cell per copy except standalone instance variation.

## Delivery

GLBs and separate texture manifests share identical images across materials. For smaller delivery files run `./mw build FILE --meshopt --ktx2` with native gltfpack installed. This adds one compressed copy per requested level alongside the ordinary viewer files. See [export](export.md) or `./mw guide export` for setup, required decoders and size reporting.

For a pipeline that assembles materials separately, run `./mw textures examples/motor.mesh out/Relay132/textures`. This writes the same PNGs embedded in the GLB plus materials.json with filenames, linear multipliers, normal scale, occlusion strength, cutoff and sidedness. Treat basecolor and emissive as sRGB. Treat normal and ORM as data. Connect ORM red to ambient occlusion, green to roughness and blue to metallic. In a smoothness workflow use one minus roughness after applying the factor. Multiply base color by the mesh vertex colors to retain dust.

Run [`./mw review FILE`](review.md) to spot possible openings before delivery. A sibling `NAME.review.json` declares allowed first hits, section gaps and seam pairs for automatic checks at each requested level during build. Tag provisional parts with `.quality("blockout")` or `.quality("hidden")` for visibility warnings. Set `visibility_lod = 512` to reduce coarse sampling on free curved parts according to visible coverage. See `./mw guide review` for the F40 regression and limits.

`./mw build FILE [OUTPUT_DIR]` writes model.glb, report.json, preview.png and sheet.png. Add `--all-lods` for lod1.glb and lod2.glb. LODs halve and quarter segment counts with a 12-segment floor. Explicit sides and panel grids without a tolerance remain fixed. Explicit signed-distance resolutions use 75% and 50% with a minimum of 24. Choose LOD switch distances in the engine. A GLB embeds textures, PBR factors, vertex colors, tangents, named nodes, parent-relative transforms and authored animation clips. Keep vertex colors enabled and use the supplied tangents. Use one world unit per metre. The renderer uses direct GGX lighting, approximate studio reflections, directional shadows and screen-space occlusion. The receiving engine controls environment lighting, mip filtering, exposure and tone mapping.

`./mw schema` prints the JSON input schema. JSON uses metres and degrees, explicit color and roughness, and a default metallic factor of zero even when a metallic map is present. For Rust use `parse_file(path)`, `Compiler::new(&asset)` and `compiler.lod(level)` for each integer level from 0 to 2. Reuse the compiler across levels to share prepared textures. Commands emit JSON on success and a JSON diagnostic with nonzero status on failure. Help, guide and schema print text directly.

For interior orthographic views set `"clip_at_eye":true` in the saved camera. Raster rendering, picking and review then discard surfaces at or behind the eye plane. Existing orthographic views retain their full depth range by default. Perspective views still require the whole scene in front of the camera.
