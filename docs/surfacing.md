# Shaping and connecting surfaces

Start with the [bonnet and wheel](benchmarks.md) to see how to edit the source and inspect the result. For a painted shell, block out the perimeter and check its silhouette first. Inspect the base under reflected stripes before adding ridges, openings or material detail. For a casting, inspect the sweep paths and section sizes before blending the parts.

## Pick a representation

| Design task | Start with | What stays editable |
| --- | --- | --- |
| Large curved panel | [patch](patch.md) or surface | A rectangular cage or four boundary curves, fairing, sculpted features and symmetry |
| Intake or socket | [opening](openings.md) for a through-hole, inset for a closed floor | Position in surface coordinates, taper, depth, transition and rolled edge |
| Twisting spoke or handle | [profile_sweep](profiles.md) | Path, section sizes, outlines, initial orientation and twist |
| Housing with changing outline | [profile_loft](profiles.md) | Height and corresponding profile at each station |
| Gap between two skins | bridge | Referenced edges, direction, continuity target and tension |
| Organic union or cutting tool | [blend or sdf](blend.md) | Source solids or fields, operation, blend width and sampling resolution |
| Inspection | [render and inspect](diagnostics.md) | Isolated surfaces, lighting angle, section plane and sampled quality metrics |

## Share an edge

This small assembly takes the left border of a bonnet from the adjacent fender. The crest rises 30 mm at the center and returns to zero height and slope on all four boundaries. The badge attaches to the actual triangulated surface and follows the crown.

```python
asset Crown:
    paint = material("#29545E",0.24,0.65)
    chrome = material("#D8CABC",0.19,0.94)
    fender = patch([
        [[-850mm,0,500mm],[-600mm,0,500mm]],
        [[-870mm,80mm,0],[-600mm,65mm,0]],
        [[-850mm,90mm,-500mm],[-600mm,90mm,-500mm]]
    ],[0,-8mm,0]).material(paint)
    bonnet = surface(
        front=[[-600mm,0,500mm],[600mm,0,500mm]],
        rear=[[-600mm,90mm,-500mm],[600mm,90mm,-500mm]],
        left=fender.right,
        right=[[600mm,0,500mm],[600mm,65mm,0],[600mm,90mm,-500mm]],
        back=[0,-8mm,0]).crown(30mm).material(paint)
    badge = cylinder(24mm,3mm,1mm).attach(bonnet.surface(0.5,0.12))
        .offset(y=-1mm).material(chrome)
    check(fender.surface(1,0.5),bonnet.surface(0,0.5))
```

The `surface` call lowers to a JSON `patch` with `edges` ordered front, rear, left, right. Supply curves as XYZ lists or as part references such as `"fender.right"`. Front and rear follow increasing U. Left and right follow increasing V. Any reference makes the compiler sample all four curves in world space at the new patch resolution. Use matching edge subdivisions, consistent corner positions and an identity transform for a flush join. The referenced parts remain individually editable. A later transform, symmetry correction or sculpted stroke can move an edge.

Use `part.surface(u,v)` on a patch, panel or bridge. Coordinates run from 0 to 1 independently of texture transforms. The anchor interpolates position and shading normal on the actual outer triangle. A point inside a through-opening gives a diagnostic. Check dimensions at each LOD if the anchor lies between sampled landmarks.

## Span a gap

```python
asset Transition:
    enamel = material("#275D66",0.25,0.5)
    nose = patch([[[-1,0,1],[1,0,1]],[[-1,0,0.5],[1,0,0.5]]],[0,-0.01,0]).material(enamel)
    cowl = patch([[[-1,0.2,-0.5],[1,0.2,-0.5]],[[-1,0.2,-1],[1,0.2,-1]]],[0,-0.01,0]).material(enamel)
    strip = bridge(nose.rear,cowl.front,[0,-0.01,0],continuity="G2").material(enamel)
```

A bridge is a separate closed strip with the same four edge names as a panel. It samples both boundaries in world space and spans them in V. Use `reverse=true` to reverse the second edge. Set `tension` in (0,4], default 1, to scale the tangent lengths relative to the gap. If the strip folds, check edge orientation and reduce tension.

- G0 uses straight segments between corresponding edge positions.
- G1 uses cubic curves fitted to estimated outward tangents. This is the default.
- G2 uses quintic curves fitted to estimated tangents and curvature vectors. With only two samples across a source edge, the estimated curvature is zero.

Inspect `seams` in the build report or run `./mw inspect FILE --surface strip nose`. The report records the requested continuity and measured gap, normal angle and curvature difference on matched edges. Align the edge sampling before interpreting these metrics. A zero match count can mean different tessellation or a gap. These are measurements of a triangle mesh. They cannot certify analytic Class-A continuity. For a single fused solid use a sufficiently resolved blend.

## Modify a welded mesh

```python
asset Grip:
    finish = material("#5E6469",0.32,0.75)
    bar = box(55mm,380mm,35mm).refine(4)
        .twist(45deg,region=[0.1,0.9],falloff=1)
        .taper(0.25).flare(0.15,region=[0.8,1])
        .bend(55deg).material(finish)
```

Apply up to 32 mesh operations in order. In JSON, add a `modifiers` list to the part, for example `[{"refine":{"levels":3}},{"twist":{"angle":25,"axis":"y"}}]`. Shape construction, cage fairing, patch features and openings happen first. Mesh operations follow, then normal and tangent generation. A chained `.blend_into(...)` or `.remesh(...)` consumes the resulting placed geometry. Use explicit named stages to apply a deformation to a fused output.

| Operation | Behavior |
| --- | --- |
| `.refine(levels=1)` | Split each triangle into four with shared midpoints. Use this before bending long sparse faces. |
| `.subdivide(levels=1,crease=180deg)` | Loop subdivision. Edges above the angle threshold retain a sharp crease. Two incident creases follow a cubic boundary stencil and three pin a corner. Smooth subdivision rounds and can shrink a shape. |
| `.twist(angle)` | Rotate cross-sections progressively around the local bounds centerline. |
| `.bend(angle,pivot="start")` | Integrate an arc along the chosen axis. Positive Y and Z bends turn toward +X. A positive X bend turns toward +Y. |
| `.dish(depth,axis="x",skirt=...,tolerance=0.015mm)` | Recess the center of the flat +Y cap. A negative depth raises a convex crown. |
| `.taper(amount)` | Reduce both transverse spans by the specified fraction at the far end. Use 0 ≤ amount < 1. |
| `.flare(amount)` | Increase transverse spans by a nonnegative fraction, using a smooth ramp by default. |
| `.conform(target,offset=0,direction=[0,1,0],strength=1)` | Fit the source to the outer envelope of one target or a list of parts. |
| `.drape(target,span,sag=0)` | Extend a conform fit across short unsupported gaps with a parabolic drop. |
| `.wrap(target,angle,offset=0,phase=0,height=0)` | Wrap the source around the target’s local Y axis. |
| `.follow_edge(edge,offset=0,up=...,reverse=false,region=[0,1])` | Bend a strip along a named panel edge or an XYZ polyline. |

Bend, twist, taper and flare accept `axis="x"|"y"|"z"` (default Y), an increasing normalized `region=[0,1]`, and `falloff` between 0 for a linear ramp and 1 for a smoothstep ramp. With the default pivot, geometry before the interval stays fixed. Beyond it, the full change carries through. Bend continues along the final tangent. These operations need sufficient samples. Inspect narrow bends and deep recesses for self-intersection. A radial pattern shares a single mesh, so use separate instances for different conform targets.

### Fit to other geometry

```python
asset Sling:
    cloth = material("#6B8C88",0.76)
    rail = material("#BCAD93",0.45)
    a = box(50cm,20cm,50cm).offset(x=-35cm).material(rail)
    b = box(50cm,20cm,50cm).offset(x=35cm).material(rail)
    cover = box(1,2cm,30cm).refine(4)
        .drape([a,b],span=30cm,sag=4cm,offset=1mm).material(cloth)
```

All fits move vertices and route points. Wrap splits source edges over 7.5°, 15° or 30° at LOD 0, 1 or 2. Follow edge splits long Z edges to match the average guide spacing with up to 64, 32 or 16 target intervals respectively. These splits interpolate UVs within each chart. Sample the source densely enough to cover every bend, gap and ridge at **each** export LOD. Use an authored panel grid to control the sample count precisely. Each named target is an individual solved instance. Target edits rebuild dependent shapes. Use a loop for separately fitted copies. Inspect for clipping between samples, particularly on a sharp corner or a coarse curved surface.

- **Conform** projects a part in its placed position. Each column shifts along the normalized world `direction` until the lowest source plane lies at the highest target hit plus signed `offset`. Pass 1–64 distinct target names. All columns must hit. Set `strength` in 0–1 to scale the shift, and `smooth` in metres to average heights on two rings around each projected point. An optional nonnegative `clearance` then clamps the base plane to a minimum gap measured from the original hit along that direction. This is a sampled directional gap. It does not bound the closest 3D distance between triangles.
- **Drape** takes the same options and defaults clearance to zero. Missing columns probe four crossing axes in the projection plane. The shortest pair of opposing supports within `span` supplies the linearly interpolated height. Positive `sag` is the maximum drop opposite the projection direction midway between the supports. Unsupported margins produce a diagnostic. Probes step at span/16 and refine the first contact, so very narrow supports can be missed. This is geometric fitting without cloth dynamics.
- **Wrap** maps local X onto an arc of `angle` degrees in (0,360), centred at `phase` from target +Z toward +X. Y retains height, centred on the target bounds plus `height`. The lowest local Z follows the outermost radial hit plus `offset`, with the rest of the thickness extending radially. The axis passes through the target’s local bounding-box centre. A band such as `box(40cm,4cm,2mm).wrap(handle,230deg,offset=1mm)` needs a filled arc of support at each sampled height.
- **Follow edge** maps the source Z extent to arc length on a guide. Use a panel, patch or bridge edge (`front`, `rear`, `left` or `right`) or 2–65536 world XYZ points. X is centred across the line. The lowest Y follows the line plus `offset` along the skin normal. A raw path starts with world +Y up (+Z for near-vertical starts), then transports the frame along the guide. Optional `up` sets a fixed world reference projected perpendicular to each tangent. Reversal precedes the normalized `region` selection. Use `.follow_edge(fender.left,2mm,region=[0.1,0.9])` for a continuous trim strip. A named edge also accepts the shorthand `.follow(fender.left,offset=2mm)` on a single part. Use [rigid follow](composition.md) for individual objects.
- Wrap and follow_edge derive world positions from the guide. Shape the source in its own local axes and use the modifier’s positioning controls. Apply these fits last so later deformations do not disturb the fit.

In JSON use the same named fields inside `modifiers`. For example, `[{"refine":{"levels":4}},{"drape":{"target":["a","b"],"span":0.3,"sag":0.04,"offset":0.001}}]` produces the sling above. Pick a fitted part to read its deformation measurements, including minimum gap at direct hits and the number of bridged samples for drape.

### Centered bends and measured crowns

`.bend(12deg,axis="x",pivot="center")` holds the center of the selected interval and its tangent fixed. The two outer arms turn −6° and +6° from the original axis. With a symmetric input and region the result stays symmetric. The JSON operation is `{"bend":{"angle":12,"axis":"x","pivot":"center"}}`. Only bend accepts a pivot. Add `.refine()` before bending a sparse solid.

Use `.dish()` for a signed center depth independent of width. A key with a 10 mm top and a 90 mm top can share the same 0.45 mm recess. Apply the operation in local coordinates before rotating the part.

```python
    cap = box(18mm,12mm,18mm,1mm).material(finish)
        .dish(0.45mm,axis="x",skirt=8mm)
    bar = box(110mm,12mm,18mm,1mm).material(finish)
        .dish(-0.3mm,axis="z",skirt=8mm).offset(z=20mm)
```

Choose X for left-to-right sag or Z for front-to-back sag. The flat upper cap sets the span, excluding any bevels. At normalized coordinate `u` from −1 to 1, the cap drops by `depth * (1 - u*u)`. The displacement fades linearly to zero at the protected skirt height measured from the base. The default skirt is 75% of the total height. Keep a positive depth smaller than the remaining height. The operator requires a flat-topped solid such as a box or a profile loft. Use patch tools for grids.

The compiler splits shared edges at the skirt and shoulders and refines the crown to the requested cap chord tolerance. The tolerance doubles at each coarser LOD, with limits of 128 intervals across the cap and 600,000 triangles. JSON uses metres, for example `{"dish":{"depth":0.00045,"axis":"x","skirt":0.008,"tolerance":0.000015}}`.

## Choose a mesh budget

Refinement and subdivision allow 1–6 levels. Each coarser LOD removes one level down to one. Each step is capped at 600,000 output triangles. A fixed grid `panel(rows,back,tolerance=1mm)` can instead discard redundant rows and columns. The compiler tests every original landmark against its interpolated position on the reduced triangles. The tolerance doubles at LOD 1 and quadruples at LOD 2. This bound applies at source samples before any later modifiers. It cannot bound a continuous surface between samples. Omit tolerance to retain the original grid, or when using cutouts. A one-input `blend` resamples an arbitrary closed solid and can change topology.

### Roll the perimeter of a thin aero skin

```python
    vane = panel([[[0,0,0],[32mm,1mm,0],[58mm,0,0]],
                  [[4mm,2mm,-30mm],[32mm,4mm,-30mm],[54mm,2mm,-30mm]]],
                 [0,-5mm,0],edge_radius=1.5mm,edge_steps=5).material(paint)
```

`edge_radius` trims both faces of a standalone sampled panel and connects them with circular sections and a shared wall around all four outer edges. The wall stays on the original outline. Each section uses the local slope and the extrusion direction to locate its two tangent points. At a corner the rolls meet on the offset miter. Shape the plan outline separately if the tips also need rounding. Automatic shading uses the sampled skin normals at both tangencies. `.roll_edge` on a patch remains a separate tool for shaping a larger surface transition.

Supply `edge_steps` from 2 through 24 per lip, default 5. JSON uses the same keys on the panel with radius in metres. Choose a positive radius under half the local thickness and keep enough room before the next grid station. The compiler rejects collapsed walls and inverted adjacent cells. Space the boundary samples closely enough to avoid very long thin triangles. Surface anchors at the perimeter follow the trimmed face. `lod_error` and `.screen` can still simplify the interior. This operation requires a standalone panel without region cuts, splits, returns, legacy openings or whole-row `tolerance`.

### Preserve panel edges while reducing an interior

```python
    skin = panel(rows,[0,-6mm,0],lod_error=[0,0.5mm,2mm],max_angle=8deg).material(paint)
```

Choose `lod_error` for dense sampled panels, including hosts with region pockets or splits. Supply the physical deviation allowed at each of the three levels. A zero keeps the full grid at that level. In JSON use an array of three nonnegative metre values and degrees for `max_angle`. The latter defaults to 8 and accepts positive angles up to 60. The older whole-row `tolerance` mode is mutually exclusive with `lod_error`.

For a pixel budget replace `lod_error` with `.screen(0.5,[1,5,20],1080,60deg)` after the panel call. It converts the pixel threshold into a physical distance using the specified three viewing depths, viewport height and vertical field of view. The JSON `screen` key uses the same object as a patch. This approximation evaluates positions at nominal depths. Verify actual silhouettes and reflections with a held camera.

The compiler tests complete interior squares of 16, 8 and 4 cells per side after trimming. Each replacement preserves every boundary sample, the paired back skin and the original UVs at retained vertices. The algorithm keeps a collar near incomplete cells, skips folded or extremely thin candidates, and checks every source landmark against the new triangles. Both old and new face normals must lie within half `max_angle` of the block's area-weighted normal. Tighten this limit to preserve sensitive polished highlights. In automatic smooth mode, retained vertices on a simplified skin reuse the source grid’s angle-weighted normals where the original fan is smooth. Hard edges and wall charts keep their own normals.

These tests bound sampled positions and the local face normal cone before modifiers. They cannot guarantee continuous surface distance, texture distortion or identical interpolated shading. Only the host skins are simplified. Rims, insert walls and lenses retain their own resolution. A narrow or heavily cut grid can stay at full density. Compare the same camera with `zebra` and `uv` passes at each LOD. Check the smallest holes and wall thicknesses at every level.
