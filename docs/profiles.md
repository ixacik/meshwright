# Variable profiles

Use `profile_loft` to connect closed outlines at successive Y heights. Use
`profile_sweep` to carry them along a curved path. Both make one capped solid.
Here the first section starts wide at the hub, narrows to an ellipse and
flares again as the spoke twists toward the rim.

```python
asset Spoke:
    alloy = material("#ADB9CC", 0.26, 0.85)
    path_points = [[0,0,0],[36mm,5mm,0],[95mm,16mm,8mm],[160mm,11mm,28mm]]
    shapes = [[0,[45mm,22mm,5mm]],[0.42,[24mm,16mm]],[1,[44mm,17mm,6mm]]]
    arm = profile_sweep(path_points, shapes, twist=18deg, up=[0,0,1])
        .material(alloy).uv("wrap")
```

## Outlines

Each section is `[station, outline]`. Give 2 to 128 sections in increasing order.

| Outline | Geometry |
| --- | --- |
| `[width, depth]` | Ellipse, with full diameters |
| `[width, depth, radius]` | Rounded rectangle, with a positive corner radius below both half-spans |
| `[[x,z], ...]` | Simple polygon with 3 to 256 points, including concave shapes. Either winding works. Omit the closing point |

Choose a matching first point on each polygon, such as the leading edge of
a blade. Equal vertex counts map by index after winding normalization. For
different counts the compiler adds edge splits at matching fractions of the
perimeter, up to 512 vertices per section. The built-in outlines start on
positive width and proceed toward negative depth.

For a malformed input loop, E200 gives the section, station and offending
edges in input order. An edge starts at the vertex with the same zero-based
index. A reversal between samples identifies the edge after winding
normalization and perimeter matching, together with the two station values.

## Loft

`profile_loft(sections, smooth=true)` places each outline at its station in
metres along local Y. The two coordinates of each polygon vertex are local
X and Z. This channel has a deep concave notch on the same side of both caps.

```python
asset Channel:
    steel = material("#BAC5C9", 0.35, 0.75)
    bottom = [[0,0],[4,0],[4,4],[3,4],[3,1],[1,1],[1,4],[0,4]]
    top = [[0,0],[5,0],[5,3],[4,3],[4,1],[1,1],[1,3],[0,3]]
    wall = profile_loft([[0,bottom],[2,top]]).material(steel)
```

### Reduce dense polygon lofts

Use `profile_loft(sections,smooth=false,lod_error=[1mm,4mm])` for a sampled loft. A [parametric surface](curves.md#sculpt-a-closed-surface-from-a-function) generates the same form. In JSON, set `"smooth":false,"lod_error":[0.001,0.004]` on the loft. Supply only polygon profiles.

Two lengths control LOD 1 and 2. Three lengths control LOD 0, 1 and 2. Zero keeps all samples. The reducer retains the seam and both end stations and inserts whole rows and columns where source samples exceed the allowed distance from the reduced wall triangles or boundary segments. The length bounds sampled deviation before any modifiers. The reducer keeps extra support rings around steep tapers to prevent thin triangles. A failed contour or cap check falls back to the full input. A subdivided loft with a W301 warning retries finer sampling from a previous level while keeping the requested scene and material LOD. Inspect clearances and triangle counts again at each LOD.

## Sweep

`profile_sweep(path, sections, twist=0, up=..., smooth=true)` interpolates
2 to 4096 distinct successive waypoints with a clamped cubic spline. Stations
are fractions of the estimated path length. Start at 0 and end at 1. The
first and last segments define the directions at the `start` and `end`
anchors. The rotation of each section follows the changing tangent with
minimal roll, then adds a linear share of `twist` (degrees around the forward
tangent, ±1440° maximum).

`up` sets the initial **width** axis after projection perpendicular to the
path. Omit it for local X, with a Z fallback near an X-aligned path. Depth
is width crossed with the tangent. An X-directed path with Z width has Y depth.

For an already sampled path use `profile_sweep(path, sections, steps=1)` or set `"steps":1` inside the JSON `profile_sweep` object. Each waypoint and section key contributes a station. The optional `steps` setting gives the number of intervals between successive stations (1–16). Twist still adds intervals as needed to keep each rotation at most 15°. Each interval costs two triangles per outline edge, multiplied by the number of copies. Check tight bends before reducing the count.

By default the compiler adds subdivisions based on section resolution for paths of up to 128 waypoints and uses one interval for denser paths. The limit is 300,000 vertices across all section rings. Decrease `segments` or increase the path tolerance to stay within this budget.

### Winding a cable along a guide

```python
asset Cable:
    segments = 24
    plastic = material()
    guide = [[0,0,0],[0,0,80mm],[0,12mm,160mm],[0,45mm,235mm]]
    turns = coil(guide,radius=6.65mm,pitch=5.4mm,
        leads=[15mm,24mm],tolerance=0.06mm)
    cable = profile_sweep(turns,[[0,[2mm,2mm]],[1,[2mm,2mm]]]).material(plastic)
```

`coil(path,radius,pitch,leads=[0,0],tolerance=0.05mm,up=...,phase=0deg)` returns ordinary XYZ points. JSON uses the expanded point list as the sweep's `path` in metres. The guide uses the same spline, arc length and transported frame as a profile sweep. Radius measures from the guide to the wire center. The outline controls wire diameter. Pitch advances one revolution along the guide, with negative pitch reversing the winding. Set `up` for the initial radial direction and `phase` for a rotation about the starting tangent.

The two lead lengths extend the sampled coil in straight lines along its end tangents. Chord tolerance controls sampling of the wire centerline. The sampler limits each step to 45° and checks the quarter, half and three-quarter positions along bends. Use at most 4096 points including lead samples. Leave enough pitch and bend radius for the wire thickness and inspect tight turns for self-intersection.

## Local sculpting

Use `.sculpt(center,radius,delta,hardness=0)` to move a patch of vertices on an organic loft, sweep or other closed solid. All coordinates use the current part-local frame, before placement. A single positive radius gives a spherical brush. Three positive radii give an ellipsoid. The signed XYZ vector `delta` sets the displacement at the center.

```python
asset Cushion:
    fabric = material("#937A62",0.8)
    side = profile_loft([[0,[120mm,100mm]],[45mm,[150mm,130mm]],
                         [90mm,[120mm,100mm]]])
        .sculpt([75mm,45mm,0],[25mm,35mm,45mm],[-8mm,0,0],hardness=0.15,samples=4)
        .material(fabric)
```

The displacement stays constant inside the `hardness` fraction of the radius, then fades with a cubic smoothstep to zero at the boundary. Choose a value from 0 inclusive to 1 exclusive. Brushes run in declaration order. By default they move existing welded vertices and path waypoints. A small brush can miss the entire mesh when no vertex falls within its radius.

For a sparse surface, set `samples=4` to refine the brush footprint before moving it. Each triangle intersecting the brush gets edges no longer than a quarter of the brush radius, measured after scaling each axis by its radius. The compiler shares edge splits with neighbouring triangles to prevent cracks, and interpolates UVs separately on each side of a seam. The rest of the mesh keeps its original resolution. This only resamples faces, so it cannot recover curves missing from the original form.

Choose an integer from 1 to 16. The same density applies at each detail level, even when the underlying mesh gets coarser. Refinement stops with an error if it would exceed 600,000 triangles, 16 passes or vertex precision. A zero delta skips refinement. The compiler rejects a stroke that flips a triangle. Distant folds can still intersect, so inspect deep strokes from both sides.

The JSON equivalent goes in the part's `modifiers` array.

```json
{"sculpt":{"center":[0.075,0.045,0],"radius":[0.025,0.035,0.045],"delta":[-0.008,0,0],"hardness":0.15,"samples":4}}
```

### Check what moved

`W303` flags a stroke that moved zero welded vertices. Run `./mw check FILE --explain W303 --part ID --lod 2` to inspect that instance at its coarsest level, including successful strokes. Omit `--part ID` for the whole scene. A result with `checked=0` means the selection contains no retained sculpt strokes.

`./mw inspect FILE` and the build report include a `sculpts` array. Read each record at the point where its stroke ran.

- `stroke` starts at 1 for each part. A radial pattern shares one mesh, so its first copy represents the others.
- `added_vertices` counts newly inserted vertices. `moved_vertices` counts actual changes including original vertices. `affected_faces` counts triangles with at least one changed point. These counts exclude path waypoints.
- `max_displacement_mm` measures peak movement. `moved_bounds` encloses the positions before and after the stroke in local metres. It is null for a miss.
- `witnesses` pairs local positions before and after for up to 64 welded vertex indices, including the point of greatest movement. A later modifier can still change them when `final_shape` is false. Use the reported world origin and rotation for placement.

### Compare the sections

Each stroke includes two `sections` through the brush centre, sampled on the actual triangles immediately before and after the edit. The `height` axis follows the largest absolute component of `delta`. Each section runs along one of the two remaining local axes, named `axis`. Its `before` and `after` arrays hold 33 absolute heights in local metres. Sample `i` runs from 0 to 32 at `center[axis] + radii[axis] * (i / 16 - 1)`.

A null sample means the probe found no comparable surface. The probe selects the nearest original height within one brush radius, then the hit nearest its expected new position within the extended reach. Multiple surfaces can overlap a probe, and a nearly tangential edit can slide off it. Use both sections alongside the [clay and moving reflection passes](diagnostics.md).

## Interpolation and limits

For a machined rail or spoke, give every section a rounded rectangle. With
`smooth=true`, the compiler interpolates width, depth and fillet radius as
three physical dimensions. Changes in radius preserve flat faces and circular
corner arcs between stations. Uneven station spacing affects the interpolation.
Keep the radius constant to specify a single cutter size. For example, this
rail narrows by 18 mm with a 3.5 mm fillet throughout.

```python
    rail = profile_sweep([[0,0,0],[150mm,0,0]],
        [[0,[50mm,25mm,3.5mm]],[0.65,[32mm,25mm,3.5mm]],[1,[42mm,25mm,3.5mm]]],
        up=[0,0,1]).material(alloy)
```

Profile orientation follows the same transport samples across LODs. Adding
another section along an unchanged path does not roll the remaining stations.
Smooth sweeps and lofts made entirely of rounded rectangles or entirely of
ellipses derive side normals from the cross section and the longitudinal
taper. Caps have their own flat normals. Mixed outlines, polygons and solids
with additional mesh modifiers use the ordinary mesh smoothing rules. A
subsequent volumetric blend generates a new mesh and computes its own normals.

Other outline combinations use shape-preserving cubic interpolation of
corresponding coordinates. Set `smooth=false` for linear profile transitions. The
sweep path stays curved. Analytic outline resolution and longitudinal sampling
follow the asset's segment count and LOD. Polygon corners stay in the mesh.
The compiler checks sampled contours and rejects local reversals inside bends.
Keep bend radii generous and inspect for collisions between distant parts of a
path. A single outline cannot have holes.


## Diagnosing a tight bend

Sweep station numbers start at zero. Each circular fillet consumes `bend*tan(turn/2)` on its two adjacent straight segments. A failed sweep reports the tightest segment, the upper bound on the bend radius and the current tube radius. Choose a bend strictly above the tube radius and below the reported bound. When there is no such value, spread the limiting waypoints apart or shrink the tube.

A folded `profile_sweep` reports the two sampled stations and the failing profile vertex. If the centreline is still advancing, the suggested scale bounds uniform shrinkage of both profile axes at that pair. Other pairs may impose tighter limits. Recheck all LODs after the edit.
