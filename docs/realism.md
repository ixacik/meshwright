# Fitting, carving and lettering

Run `./mw check FILE --agent --brief --strict` after a change. Add `--since-last --out target/edits` for ranked close-ups. The [Stratocaster](../examples/stratocaster.mesh) uses these tools at full scale.

## Place a fitting or make its pocket

```python
asset Bracket:
    brass = material("#bf9147",.25,.95)
    enamel = material("#44545a",.32)
    base = box(90mm,14mm,50mm,2mm).material(enamel)
    key = plate([21mm,17mm,2mm],5mm).material(brass)
        .nest(base,4mm,.2mm,at=[20mm,0]).seat(radius=7mm)
    plug = cylinder(5mm,4mm,.2mm).material(brass)
        .seat(base.top,radius=4.5mm,gap=.1mm,compression=.05mm,angle=2)
        .offset(x=-22mm)
```

- `.nest(host,depth,gap,at=[0,0],name=…,clearance=0,bevel=0)` creates a named top pocket from the unmodified XZ outline of a plate, box or cylinder. It sets the floor attachment and a fit check. The name defaults to the insert ID. `at` is the pocket centre on the stock face. `clearance` raises the insert above the floor. Use a matching seat gap if testing deliberate clearance. Extra transforms move only the insert. For concave shapes the existing convex fit test is conservative. See the [stock restrictions](plate.md).
- `.seat(host,radius,gap,compression,angle,samples)` tests the centre and perimeter against both triangle meshes. Give an anchor to place and test in one call. Give a bare host to audit an existing placement or omit the host to use the parent. Use `host.side(degrees,fraction)` to orient a fitting to a curved side.
- Replace `radius` with `outline=[[-w,-d],[w,-d],[w,d],[-w,d]]` for a rectangular bearing. Keep samples inside the bearing land. Defaults are local `origin=[0,0,0]`, `normal=[0,1,0]`, `right=[1,0,0]`, gap and compression 0.1 mm, angle 3° and 24 perimeter samples. Polygons round the count up to a multiple of the edge count.
- A missed sample on either part fails. Each ray selects the closest correctly facing surface to the declared plane. Positive separation measures a gap. Negative separation measures compression. The angle limit compares mean perimeter normals. Peak local angle is reported separately for curved hosts. Inspect world positions in metres and errors in mm with `./mw inspect FILE --audit`. Use `./mw doctor FILE --require fits` for a delivery gate. Add clearance tests for crossings outside the footprint.

For an open-sided cut like a neck heel, share the bearing plane and width across the host, insert and guard. Use `nearest_index(points,position)` to find the corner of a sampled 2D or 3D outline without relying on the number of segments. The first closest vertex wins.

## Control a continuous surface

```python
asset Grip:
    wood = material("#d2a770",.3,finish="maple",tile=[40mm,320mm])
    shaft = profile_loft([[0,[50mm,19mm,1mm]],[40mm,[45mm,20mm,7mm]],[260mm,[41mm,21mm,9mm]]],
        landmarks=[["right",0],["back",14],["left",28],["front",42]],
        tangents=[["back",[0,1,0]]],grain=true,
        slope_limits=[["back","z",0,40mm,4]]).material(wood)
```

- `landmarks` accepts pairs of a unique name and a zero-based outline vertex index or a list of indices, one per section. The first named vertex defines the seam. After winding normalization all rows must visit the landmarks in the same cyclic order. Each span with equal counts retains vertex correspondence. Other spans share the union of their fractional arc lengths. Keep the final ring within 512 vertices. Dense polygon reduction requires unnamed sections.
- `tangents` scales each named derivative by one factor per station from 0 to 4. A zero holds the cross section constant to first order. One keeps the automatic slope. Scales interpolate between named landmarks. Use smooth interpolation. Both lofts and sweeps support this. Prefer explicit polygon rows for stable indices when changing segment counts. The example uses the default 48 segments at full detail.
- `grain=true` fixes transverse metric UV distances to the longest input ring and advances the other coordinate along the path. Use surface mapping for grain that follows changing sections. For wood cut from a straight plank use box projection.
- `slope_limits` on a loft takes [landmark, "x" or "z", start Y, end Y, maximum degrees]. W317 locates the steepest sampled segment in that range before mesh modifiers. A slope limit is a visual advisory.

## Print on a curved part

```python
asset Can:
    steel = material("#747779",.24,.85)
    paint = material("#f9f1dc",.5)
    body = cylinder(80mm,110mm).material(steel)
    name = print_on(body,[0,55mm,80mm],[0,0,1],[42mm,12mm])
        .material(paint).label("SAMPLE",6mm,density=14000,color="#f9f1dc")
```

`print_on(host,at,normal,span,right=[1,0,0],reach=…,lift=…)` uses coordinates local to the host. It clips facing triangles inside a projector box and interpolates their normals. The exported transfer is an open, alpha-masked surface with no rim. The host keeps its original material. The default right axis changes to +Z for normals within about 2.6° of ±X. Give an explicit right axis independent of the normal to lock the orientation. Reach extends in both directions and defaults to half the smaller span. Lift defaults to 0.025 mm.

For a text label the tile covers only the declared span. Use a plain base material for ink. Label layers generate the transparent background automatically. For a custom material or JSON use `alpha_cutoff=0.5`, clear the full tile with an alpha-zero rectangle, then paint masks with alpha one. Avoid projecting through several facing layers. For relief on a flat face keep using [direct engraving](graphics.md).

Ink checks sample the actual text tile on top-mapped parts and projected transfers. W314 means the outline runs outside the tile or sampled ink misses the surface. W315 means fewer than 16 pixels per em or no sampled ink. W316 identifies overlapping UV coverage. Sampling can miss very small defects and these warnings do not test readability under lighting.

## JSON and verification

Use the same fields under `form.profile_loft`, `form.profile_sweep` and `form.print_on`. Place `seat` and `nest` beside `form`. Use metres and degrees. See [schema](../asset.schema.json), [agent feedback](feedback.md) and [the release exercise](Stratocaster-Engineering-Feedback.md).
