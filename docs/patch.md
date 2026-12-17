# Sculpting a continuous panel

Start with a few landmarks for each cross-section. The engine interpolates
the surface through them, applies edits, cuts any openings and closes the
shell. This example raises two shoulders that fade out at the ends. A
shallow central depression leaves the shoulders intact.

```python
asset Hood:
    red = material("#9C2536", 0.21, 0.48)
    nose = [[-540mm,0,500mm],[0,30mm,580mm],[540mm,0,500mm]]
    waist = [[-680mm,140mm,0],[0,180mm,0],[680mm,140mm,0]]
    rear = [[-760mm,220mm,-550mm],[0,240mm,-530mm],[760mm,220mm,-550mm]]
    line = [[0.35,0.02],[0.22,0.45],[0.13,0.97]]
    skin = patch([nose,waist,rear], [0,-8mm,0], resolution=[96,80])
        .ridge(line, [0,32mm,0], [0.07,0.12,0.08], sharpness=0.25, mirror=true)
        .depress([0.5,0.5], [0.16,0.34], 15mm)
        .material(red)
```

See [bonnet.mesh](../examples/bonnet.mesh) for a larger example with two
openings. Inspect the skin in isolation to see the cut edges.

```sh
./mw render examples/bonnet.mesh skin.png 25 48 900 zebra skin
```

## Smooth a local ripple and preserve nearby details

Use `.polish([.74,.44],[.26,.32],strength=.75,iterations=8,protect=[[[.62,.18],[.95,.37]]])` after the feature that needs smoothing. The first two arguments give the UV centre and elliptical radii. Each pass reduces abrupt changes of curvature along the direction opposite `back`. It keeps projected positions, the perimeter and the next row of controls fixed. The strength fades to zero at the ellipse boundary.

`protect` accepts up to 32 rectangles given by lower and upper UV corners. It preserves the sampled positions at this stage. Subsequent sculpting, locks and pane fitting can still move them. Strength must be above zero and at most one. Iterations range from 1 to 64. The footprint of a smoothing step depends on the sampled grid. Inspect at the intended resolution with zebra lighting. For global smoothing of the sparse input use `.fair` or `.relax`.

In JSON append `{"polish":{"center":[0.74,0.44],"radii":[0.26,0.32],"protect":[[[0.62,0.18],[0.95,0.37]]]}}` to the patch's `features`. See [CoachworkStudy](../examples/CoachworkStudy.mesh) for a protected lamp recess.

## Choosing the base surface

Use exactly one of these inputs.

- `network_surface(longitudinal, transverse, back)` interpolates two families of intersecting design curves. See [the worked example](#intersecting-design-curves).
- `patch(rows, back)` takes a rectangular grid from 2×2 through 128×128
  landmarks. U runs across each row and V runs from the first row to the
  last. Each axis uses equal knot spacing in parameter space. Large changes
  in landmark spacing can cause a cubic spline to overshoot.
- `patch(back=[0,-8mm,0], edges=[front,rear,left,right])` constructs a Coons
  patch from four boundary curves. Supply front and rear from left to right,
  then both sides from front to rear. Opposite curves must have equal point
  counts between 2 and 128. Shared corners must agree within one micrometre.

The [surface form](surfacing.md#share-an-edge) accepts named edges as well as arrays. When any boundary references another skin the compiler resamples all four boundaries at the target resolution. Shared corners must still agree. Use `.crown(height)` to lift the center with zero displacement and slope at the perimeter.

By default the back surface is a copy translated by the vector `back`. Keep the front
single-valued when looking along that vector. A fold in the sampled surface
fails compilation. The distance between the two skins along the local
surface normal can vary on sloped sections.

| Option | Effect |
| --- | --- |
| `continuity="G2"` | Natural cubic interpolation in both axes. Second derivatives vanish at the ends of each interpolated curve. This is the default. |
| `continuity="G1"` | Cubic Hermite with centered interior tangents and one-sided endpoint tangents. Keeps changes local. |
| `continuity="G0"` | Linear interpolation along each axis. Useful for deliberate kinks. |
| `symmetry=true` | Average the complete cage with its reflection across local X = 0. Requires back.x = 0. |
| `.relax(0.2)` | Move interior cage points toward their four immediate neighbors. |
| `.fair(0.2)` | Reduce the sum of squared discrete Laplacians with eight gradient descent steps. |
| `resolution=[96,80]` | Sample 96 U spans and 80 V spans. Defaults to the asset segment count on each axis. Explicit values halve per LOD with a minimum of two spans. |

Both smoothing operations take strengths from 0 to 1 and pin the cage
boundary. The default strength is zero. Calling either method without an
argument sets its strength to 0.5. Symmetry, relaxation and fairing run in
that order before interpolation. The resolution limit is 2 to 1,024 spans
per axis and 150,000 sampled grid points in total.

The continuity settings govern the interior knot lines of the **base**
surface. They provide C2, C1 or C0 parametric continuity respectively,
which implies the corresponding geometric continuity at regular points.
Separate patches have independent boundary derivatives. The exported
triangles, later sculpting, openings and shell walls have no automatic G2
guarantee. Match shared boundary samples and inspect reflections across
joints. Use a multiple of the knot interval count for resolution if you
need landmarks to land exactly on mesh vertices.

## Fair several sheets around a shared corner

Use `fair_network` on the design samples **before** cutting any recesses. Link only edges intended to share a rail. Each linked point has one position throughout the solve, including the point where three skins meet. The lowest sheet index supplies the initial shared position. The result is a list of rectangular grids, so use `panel` for dense samples or `patch` for sparse controls. A patch interpolates the solved control points again. Inspect the final joins after interpolation, trimming and LOD changes.

```python
asset Corner:
    paint = material()
    top = [[[0,1,1],[0.5,1,1],[1,1,1]],[[0,1,0.5],[0.5,1,0.5],[1,1,0.5]],[[0,1,0],[0.5,1,0],[1,1,0]]]
    face = [[[0,1,1],[0.5,1,1],[1,1,1]],[[0,0.5,1],[0.5,0.5,1],[1,0.5,1]],[[0,0,1],[0.5,0,1],[1,0,1]]]
    side = [[[1,1,1],[1,0.5,1],[1,0,1]],[[1,1,0.5],[1,0.5,0.5],[1,0,0.5]],[[1,1,0],[1,0.5,0],[1,0,0]]]
    rails = [[0,"front",1,"front"],[0,"right",2,"left"],[1,"right",2,"front"]]
    result = fair_network([top,face,side],rails,passes=1,strength=0.6)
    deck = panel(result[0],[0,-3mm,0]).material(paint)
    nose = panel(result[1],[0,0,-3mm]).material(paint)
    cheek = panel(result[2],[-3mm,0,0]).material(paint)
```

This single pass moves all three copies of the corner to `[0.9,0.9,0.9]`. Increase the input resolution for a tighter turn. For a full example using sampled stations and spatial weights, see [the GT3 RS coachwork](../examples/rs992/coach.mesh).

| Argument | Meaning |
| --- | --- |
| `grids`, `links` | 1–64 grids and up to 128 rail pairs. Append `true` as a fifth item in a pair to reverse correspondence. Each rail can participate once. |
| `align=true` | Unequal paired span counts refine to the least common multiple by bilinear subdivision across the connected axes. Original landmarks and pins remain at their exact stations. Use compatible counts so the result fits 1,024 spans per axis. The default requires matching counts. |
| `passes=30`, `strength=0.56` | 1–256 simultaneous passes. Strength above zero and at most one. A pass moves each free vertex towards its one-ring mean, counting neighbours along shared edges once. The limit is 150,000 points on one sheet, 300,000 across all sheets and 32 million point passes. |
| `bending=0` | Blend from Laplacian fairing at zero to a bi-Laplacian step at one. Use the latter to reduce bending while retaining more of the original volume. Validate tight bends for overshoot. |
| `pins=[[0,1,2]]` | Freeze the welded position at sheet 0, row 1, column 2. Unlinked outer boundaries are pinned automatically. |
| `mirror=true` | On any free outer rail entirely in X = 0, include the reflected neighbour in the mean, constrain X and let height and depth change. |
| `weights` | One scalar grid per sheet in the same row and column order. Zero freezes a point and one applies the full step. A shared point uses the lowest incident weight. |
| `tolerance=0.01mm` | Stop early if the largest step in a pass is at most this distance. Zero by default. This is a convergence criterion, not a bound on total displacement. |
| `tangency=[0,0.15,0.15]` | Optional common chord direction on selected rails. Zero skips the rail. A positive value up to one sets the retained fraction of each first free chord. Supply one fraction for all rails or a fraction per pair. Corrections fade near the rail ends and respect local weights. |

Fairing leaves the boundary topology intact. Tangency acts on the first *free* row on each side and does not guarantee G1 continuity at poles or locked stations. Use an enforced `.join` for a measured G1 or G2 requirement. Leave deliberate shut gaps unlinked. In JSON, `panel.rows` and `patch.rows` accept a selector such as `{"fair_network":{"grids":[[[[0,0,0],[1,0,0]],[[0,0,1],[1,0,1]]]],"passes":2},"sheet":0}`. Use the same parameter names, lengths in metres, and zero-based sheet indices. Supplying evaluated grids directly avoids repeating a solve per JSON selector.

## Intersecting design curves

Use a curve network when the bonnet centreline and fender crowns need different detail from the sections across the nose and axle. See [network.mesh](../examples/network.mesh) for a complete example. Change `crown` or `width` independently and inspect both sides of the join with `./mw inspect examples/network.mesh --seam fender.left bonnet.right`.

```python
    component body() = network_surface(
        longitudinal=[centre,crease,outside], transverse=[nose,axle,cowl],
        back=[0,-4mm,0], resolution=[80,64], continuity="G2"
    ).material(paint)
    bonnet = body().span([0,0],[0.5,1])
    fender = body().span([0.5,0],[1,1]).join("left",bonnet.right,"G2")
```

- List longitudinal guides in increasing U, each running front to rear. List transverse sections in increasing V, each running left to right. Each family takes 2–128 curves and each curve takes 2–128 XYZ landmarks.
- Stations are uniform both within and across curves. With three guides and three sections, the crossings are at 0, 0.5 and 1 on each axis. A five-point guide can add detail at 0.25 and 0.75 while a neighboring guide still uses three points. Use a resolution divisible by the station counts at every intended LOD.
- Bind shared XYZ points to variables. The default `reconcile="strict"` names both indices and the UV if any crossing misses by over one micrometre. Set `reconcile="longitudinal"` to drive the sections from lengthwise guides or `"transverse"` for the reverse. The other family follows by interpolation of the crossing displacements.
- The Gordon surface adds the two interpolated lofts and subtracts the interpolated crossing grid. It uses the same G0/G1/G2 splines as a patch. `symmetry=true` or `symmetry="x"` averages both halves after evaluation. Relaxation and fairing would move the guides and are rejected. Strokes, locks, spans, joins and trimming operate on the solved skin.
- In JSON use `form.patch.network` with `longitudinal`, `transverse` and optional `reconcile`. Put `back`, boolean `symmetry`, `resolution`, `continuity` and `joins` directly under `patch`. Pick results identify the nearest guide and knot in each family. When a .mesh family is written as a list of named variables, a pick also returns the guide name and its declaration location when available, even through a component span.

## Local edits

Use normalized [U,V] coordinates from 0 to 1 for locations, independent of
texture mapping. Local strokes and elliptical edits use fractions of the
patch domain by default. Shoulders and section profiles use physical distances. Heights
and depths are physical lengths along the axis of `back`. Positive heights
move away from the back skin. Depths move toward it. Up to 64 features run
in order. On elliptical edits and local strokes, `mirror=true` adds a second copy across U = 0.5. The displacement
adds up where the two copies overlap.

| Tool | Parameters and effect |
| --- | --- |
| `.inflate(center, radii, height)`, `.bulge(...)` | Raise an elliptical region with a smooth fade to its rim. |
| `.depress(center, radii, depth)` | Lower an elliptical region with the same profile. |
| `.emboss(center, radii, height)`, `.inset(center, radii, depth)` | Raise or lower a region with a plateau at the center. The plateau follows the underlying surface. |
| `.ridge(path, height, width)` | Raise a line along a natural cubic through 2 to 64 UV points. |
| `.groove(path, depth, width)`, `.crease(...)` | Sink a line. Crease defaults to a sharper center. |
| `.pinch(path, amount, width)` | Pull vertices sideways toward a curve, preserving their heights. Use after a ridge to compress its profile. The fraction `amount` must be at least zero and below one. |
| `.shoulder(path, height, width)` | Raise or lower the skin on one side of a guide. Width is the full ramp width in metres. |
| `.section_profile(path, profile)` | Draw a whole cross-section in physical units and carry it along a guide. The last height on each side continues to the patch edge. |
| `.roll_edge(edge, toward, radius)` | Replace the last portion of each transverse section with a circular arc. Radius accepts a scalar or 2–128 keys. |
| `.turn_edge(edge, toward, width, setback=0)` | Bend the last part of the skin toward a chosen outgoing direction. Use [a smooth join](#turn-a-top-surface-into-a-side) to carry that tangent into a neighboring patch. |

For elliptical edits, `falloff` is the fraction of each radius occupied by
a quintic fade. Use a value above 0 and up to 1. Emboss and inset default
to 0.25, and the other tools default to 1.

For ridge, groove, crease and pinch, `width` is the distance from the centerline to the edge of
the effect. `sharpness` runs from 0 to 1 and defaults to 0 except on
creases, which use 0.85. Width and strength each accept a scalar or 2 to
128 evenly spaced keys along the spline parameter. The keys use
shape-preserving cubic interpolation. Use zero strength at both ends for a
line that fades away. Leave several grid samples across the narrowest
feature, especially when inspecting a coarse LOD. Tight hairpin bends or
self-crossing strokes can give ambiguous nearest points. Split these into
shorter strokes.

## Keep a height change across a panel

Imagine a desktop recorder with a raised control deck on the right. A ridge
would rise and fall again. Use a shoulder to keep the controls above the rest
of the enclosure. For the front edge, draw a cross-section that dips into a
finger recess and rises to a lip.

```python
asset Recorder:
    enamel = material("#52646A",0.31,0.28)
    front = [[-160mm,0,90mm],[160mm,0,90mm]]
    rear = [[-160mm,0,-90mm],[160mm,0,-90mm]]
    deck = [[0.56,0],[0.59,0.35],[0.59,1]]
    rail = [[0,0.18],[1,0.18]]
    lip = [[-24mm,0],[-10mm,0],[0,-2mm],[10mm,0],[20mm,3mm]]
    lid = patch([front,rear],[0,-3mm,0],resolution=[128,96])
        .shoulder(deck,7mm,28mm,round=0.25)
        .section_profile(rail,lip,axis="u",side="left",scale=[0,1,1,0])
        .material(enamel)
```

In this example U increases toward the right and V toward the rear. The
deck runs along V, so its 7 mm rise continues to the right edge. The lip
runs along U. Choosing `side="left"` there points positive distance toward
decreasing V, the front. Its scale fades at the two ends of the rail.

For a machine enclosure with several bends, start with
[pressed_panel.mesh](../examples/pressed_panel.mesh). Pick a point on the
skin to see the guide segment, station, side and values at that station.
The pick's `signed_uv` is a design coordinate. Use the millimetre fields
for physical dimensions.

### Place the guide

- Supply 2–128 `[u,v]` points inside the unit square. With the default
  `axis="v"`, V must increase strictly from 0 to 1. For `axis="u"`, U must
  do so. The other coordinate can bend back and forth. A shape-preserving
  Hermite curve follows the stated stations, including uneven spacing.
- Measure distance from the guide along each crossing row or column,
  projected onto the plane perpendicular to `back`. With `side="right"`
  (default), positive distance follows the increasing cross-axis coordinate.
  With `side="left"` it follows the decreasing coordinate. These directions
  stay fixed when the camera moves.
- Height, width, slopes and scale each take a constant or 2–128 evenly
  spaced values along the chosen station axis. Their spacing is independent
  of the guide points. To fade a shoulder at each end, use a height such as
  `[0,7mm,7mm,0]` and keep every width positive.

### Check the sampled result

The compiler estimates grid spacing across the guide and increases the
cross-axis resolution to capture a narrow ramp or profile interval. The
targets are 7, 3.5 and 1.75 spans across the narrowest changing interval
at LODs 0, 1 and 2. A larger authored resolution wins. The 1,024 spans
per axis and 150,000 points per patch limits still apply. For close-ups
of tight radii, increase resolution or split the panel. A fixed join
or a later tolerance reduction can change the final sample count.

Run `./mw inspect examples/f40_corner/FrontQuarter.mesh --section bonnet v=0.43 0.341 0.418`
to measure the wall across the guide. Compare it with the flat stretches
at U ranges 0–0.33 and 0.44–0.655. Add `--lod 2` to check the distant mesh.
Check neighboring seams if the sample counts differ.

### Shape the transition

For `.shoulder`, the path marks the middle of the ramp. The deck above
rises from 0 at −14 mm through 3.5 mm on the path to 7 mm at +14 mm.
Negative height lowers the selected side. `round` is the fraction of the
width softened at **each** end. The default 0.25 leaves a straight middle
half. Zero gives sharp breaks and 0.5 rounds the whole ramp.

Both sides follow the current skin by default. To give a machine cover a
flat mounting pad on the outside, set `outer_slope=0`. Set `inner_slope`
to control the inside independently. Each slope is signed rise per unit
of increasing signed distance. For example, `outer_slope=-0.05` drops
5 mm per 100 mm as you go outward. The inside line passes through the
skin height at the guide. The outside line passes through that height
plus the requested rise. Each setting replaces the corresponding side's
underlying curvature across the section, all the way to the patch edge.

For `.section_profile`, give 2–128 `[signed distance, offset]` pairs in
metres, ordered by strictly increasing distance. Include at least one
change in offset. The cubic interpolation preserves each interval's
direction and reaches the endpoints with zero slope. Beyond them the
endpoint values continue unchanged. End both sides at zero for a recessed
channel, or leave a raised outer edge as in the lip above. `scale` defaults
to 1 and multiplies only the offsets. A negative scale inverts the relief
while preserving the distances.

The recorder's two entries in `form.patch.features` use metres in JSON.

```json
[
  {"shoulder":{"path":[[0.56,0],[0.59,0.35],[0.59,1]],"height":0.007,"width":0.028,"round":0.25}},
  {"section_profile":{"path":[[0,0.18],[1,0.18]],"axis":"u","side":"left",
    "profile":[[-0.024,0],[-0.01,0],[0,-0.002],[0.01,0],[0.02,0.003]],"scale":[0,1,1,0]}}
]
```

## Turn a top surface into a side

For a rounded enclosure, bend the right edge of the top down toward the
side. Start the side at the new edge and let it follow the outgoing
tangent for the first part of the transition. Here the top sits at
120 mm and the turn lowers its edge by 60 mm. The side starts at 60 mm
and gradually flares out by 10 mm.

```python
asset Fold:
    paint = material("#88AABB",0.25)
    deck = patch([
        [[0,120mm,100mm],[300mm,120mm,100mm]],
        [[0,120mm,-100mm],[300mm,120mm,-100mm]]],
        [0,-3mm,0],resolution=[96,24])
        .turn_edge("right",[0,-1,0],60mm,setback=60mm).material(paint)
    side = patch([
        [[300mm,60mm,100mm],[310mm,-140mm,100mm]],
        [[300mm,60mm,-100mm],[310mm,-140mm,-100mm]]],
        [-3mm,0,0],resolution=[96,24])
        .flow("left",deck.right,30mm).material(paint)
```

- For a circular section, replace the turn in this example with
  `.roll_edge("right",[0,-1,0],[60mm,48mm,60mm])`. Each section uses
  the original edge as the virtual corner. A 90° turn consumes one
  radius of the flat and shifts its endpoint one radius along `toward`.
  For other angles, the tangency distance is `radius * tan(angle / 2)`.
  On a curved input the incoming direction is the chord to the tangency
  point. Distances are solved per sampled section. Inspect adjacent
  surfaces where the input was already curved. An oversized radius or
  a projected fold reports the offending station or cell. Interpolation,
  post-sculpt edits and coarse tessellation can affect the final profile.
- `turn_edge` takes `"left"`, `"right"`, `"front"` or `"rear"`. Use a
  nonzero local XYZ vector for `toward`, pointing out of the selected
  edge. The direction may turn all the way down along the back vector.
  An inward vector or one parallel to the boundary fails. Width is positive
  and must fit across every section projected perpendicular to `back`.
  The turn uses at least two spans even on coarse grids. Allow several
  more for a smooth silhouette.
- `setback` shifts the endpoint along the normalized direction. It defaults
  to zero, which keeps the endpoint fixed. For a quarter turn on a flat
  sheet, try a setback close to the width. Both width and setback accept
  a scalar or 2–128 evenly spaced keys in increasing edge coordinates.
- `.flow("left",deck.right,30mm)` is shorthand for
  `.join("left",deck.right,"G1",width=30mm)`. The first 30 mm **on the
  receiving side** blend from the shared tangent into its authored shape.
  Width follows the 3D section length and is limited to the available
  strip. The solver needs at least three transverse spans. Allow more
  than three within the chosen width to keep the transition local at
  coarse LODs. A join matches the two outer skins. Check the inside
  separately when their thickness directions differ.

In JSON place the turn in the deck's `form.patch.features` and the join
in the side's `form.patch.joins`. Distances are in metres.

```json
{"features":[{"turn_edge":{"edge":"right","toward":[0,-1,0],"width":0.06,"setback":0.06}}]}
```

```json
{"joins":[{"edge":"left","target":"deck.right","continuity":"G1","width":0.03}]}
```

Save the example as `fold.mesh`. Inspect the end of the turn at V = 0.5
and check that both panels still meet at the coarsest level.

```sh
./mw inspect fold.mesh --section deck v=0.5 0.8 1
./mw inspect fold.mesh --seam side.left deck.right --lod 2
```

## Adjacent panels

In [shoulder.mesh](../examples/shoulder.mesh), change `shoulder` from
710 mm to 740 mm. Check the same boundary in clay, stripes and section
before adjusting details. See the [benchmark](shoulder.md) for fixed-view comparisons and LOD measurements.

```sh
./mw build examples/shoulder.mesh
./mw inspect examples/shoulder.mesh --surface fender hood
for phase in 0 60 120; do
    ./mw render examples/shoulder.mesh "out/Shoulder/zebra-$phase.png" 20 54 640 "zebra:$phase"
done
./mw render examples/shoulder.mesh out/Shoulder/section.png 0 0 640 section:0.5
```

Author the full shape once, then give each panel an increasing rectangular
UV `.span(start,end)`. A shared component keeps the sparse cage, symmetry
and strokes in one place. Both panels evaluate the whole cage before taking
their span. Each resulting skin has its own local 0–1 domain for attachments
and openings. Pick a resolution divisible by the number of spans, with
enough samples left at the coarsest level for the narrowest sculpt.

```python
    component sheet() = patch([nose,mid,rear],[0,-4mm,0],resolution=[96,80],normal_offset=true)
        .ridge([[0.1,0.3],[0.45,0.4],[0.9,0.6]],[0,6mm,0],155mm,metric=true)
        .lock([[0,1],[1,1]],55mm,metric=true).material(paint)
    hood = sheet().span([0,0],[0.5,1])
    fender = sheet().span([0.5,0],[1,1]).join("left",hood.right,"G2")
```

A join also works between independent cages. Its first argument selects
the receiving edge and its second names a previously solved edge in world
coordinates. Both use the same increasing direction. The receiver inherits
the target edge's sample count at each LOD. Up to 16 joins are allowed.

| Option | Effect |
| --- | --- |
| `continuity="G0"` | Move the receiver to the target, preserving independent shading. |
| `continuity="G1"` | Also match the sampled tangent and copy skin shading normals. Default. |
| `continuity="G2"` | Also compensate for the difference in estimated normal curvature. |
| `width=30mm` | Set a positive physical transition width into the receiver. Supply a constant or 2–128 keys such as `[40mm,65mm,35mm]` to vary the reach along the edge. Use only on smooth G1 or G2 joins with zero gap. |
| `enforce=true` | Fail compilation if the final edge misses the specified order. Default on curve network receivers and joins with a width. Other patch receivers warn by default. |
| `angle=1deg` | Maximum mismatch for sampled cross-edge tangents and shading normals on smooth joins. |
| `curvature=0.5` | Maximum difference in sampled cross-edge curvature vectors per metre for G2. |
| `sharp=true` | Keep a deliberate crease. Overrides tangent and curvature matching. |
| `gap=3mm` | Offset along each target sample's outward cross-edge tangent. The seam report measures deviation from the requested gap. |
| `span=[0.25,0.75]` | Constrain samples in this interval of the edge. For exact endpoints, align them with target stations on all LODs. |

Each linked edge needs uniform sampling with 2–1024 spans. Use matching
sample counts on opposing target edges. Leave transforms and mesh modifiers
off the receiver. Keep at least three spans across the receiver for G2.
A legacy opening can introduce extra edge stations. Use a named region
for a cut within a joined panel. For a region straddling a split, use
`.split` on a single host without independent joins.

The seam report includes `continuity_check` for patch joins. G0 checks full edge coverage within 0.05 mm of the design gap. Sharp edges and deliberate gaps require only G0. On enforced smooth joins the solver also adjusts the first two receiving chords to match the sampled tangent and, for G2, the curvature. It measures the assembled positions again after trimming and tessellation, independently of copied shading normals. The report lists the worst stations and residuals. E405 means a required sample is missing or misses its tolerance. W405 reports the same problem on a non-enforcing join. Keep cuts away from the first two chords on both sides. These are discrete checks along the paired transverse sections. They do not prove continuous analytic curvature across every point on a triangulated surface.

The compiler estimates derivatives from the first two chords and blends
the correction into the receiver with a quintic fade. These are sampled
constraints. Inspect the facet angle and cross-curvature residual as well
as the shading angle. The report's `base_curvature` uses analytic derivatives
of the fair tensor spline at 17 seam stations before sculpting, joining
or trimming. This value is unavailable for boundaries sampled from a
different mesh. A continuous base alone cannot guarantee a continuous
final highlight.

## Distances, locks and LODs

- `normal_offset=true` uses the length of `back` as shell thickness along
  local inward normals. The direction of `back` still selects the outside.
  Local offset inversions report the failed cell. The compiler also checks
  the resulting shell for contact between triangles with disjoint vertex
  sets, including distant faces and opening walls. An intersection reports
  both triangle indices and approximate patch UVs. This check covers the
  sampled shell before subsequent modifiers. Review the final surface with
  `no_self_intersections` after further edits. Use the fixed translation mode
  for legacy rolled lips.
- On ridge, groove, crease and pinch, `metric=true` measures half-width
  in metres by nearest 3D distance to a curve on the sampled skin. This is
  a chord distance. Avoid paths passing close to a second fold of the surface.
  Depth and height still follow the back axis. `until_lod=0` keeps a
  detail only at full resolution. Pair it with a baked replacement as in
  [fuel_door.mesh](../examples/fuel_door.mesh).
- `.lock(path,width,metric=false)` restores the unsculpted cage along the
  sampled path and fades to the edited surface over the specified width.
  Up to 16 locks apply after sculpting and before joins. Locks follow the
  fair cage when landmarks move. Use a named boundary or a distance check
  when a point must stay fixed in world coordinates. For a local asymmetry
  on a symmetric cage, omit `mirror` on the individual stroke.
- Choose `tolerance=0.3mm` on the patch or
  `.screen(0.5,[1,5,20],1080,60deg)`. The latter converts pixel error to
  metres with the specified depths, viewport height and vertical field of
  view. Distances correspond to LODs 0, 1 and 2. At each level the compiler
  tries successively halved grids and checks every reference vertex against
  the resulting triangles in UV. The test precedes trimming and compares
  positions, so also review the silhouette, normals and thin details. Linked
  axes retain the target count. Set explicit `resolution` for a repeatable
  reference density.

## JSON

Place the surface inside a part's `form`. Use `fairness` and `relax` for
cage smoothing. Store sculpting operations in `features` and separate cuts
in `openings`. Cuts run after all sculpting.

```json
{
  "patch": {
    "rows": [[[-1,0,1],[1,0,1]],[[-1,0,-1],[1,0,-1]]],
    "back": [0,-0.01,0],
    "resolution": [96,80],
    "features": [
      {"ridge": {"path": [[0.3,0],[0.2,1]], "height": [0,0.032,0], "width": 0.1, "mirror": true}},
      {"depress": {"center": [0.5,0.5], "radii": [0.16,0.34], "depth": 0.015}}
    ]
  }
}
```


The corresponding JSON patch fields for the second half of a shared cage
are shown below. Include the same rows, back vector and features as the
first half.

```json
{
  "normal_offset": true,
  "span": [[0.5,0],[1,1]],
  "joins": [{"edge":"left","target":"hood.right","continuity":"G2"}],
  "locks": [{"path":[[0,1],[1,1]],"width":0.055,"metric":true}],
  "screen": {"error":0.5,"distances":[1,5,20],"height":1080,"fov":60}
}
```
