# Assembly and physical review

Start with `./mw doctor FILE --physical`. Read the first finding and open its `sheet` to compare the joint in context, the isolated pair, a section at the marked point and a typical copy when available. Run `./mw check FILE --agent --brief --physical --strict` after an edit. Add `--since-last --out target/edits` for changed-pair priority and saved inspection sheets. In `mw agent` use `{"op":"feedback","physical":true,"brief":true}` on the loaded revision.

## Choose what should move

[CoachworkStudy](../examples/CoachworkStudy.mesh) pairs a tangent-mounted metal badge with lettering projected onto the same curved panel. Use a rigid carrier for fixed emitter spacing, an independent [pane](regions.md#give-the-glass-its-own-curvature) for controlled lens curvature and a fitted gasket for the compliant border.

```mesh
asset BadgeMount:
    metal = material("#CCD6D8",.2,.87)
    paint = material("#155860",.23,.57)
    lower = [[-300mm,-150mm,0],[0,-150mm,10mm],[300mm,-150mm,0]]
    upper = [[-300mm,150mm,0],[0,150mm,10mm],[300mm,150mm,0]]
    body = patch([lower,upper],[0,0,-3mm],resolution=[48,24]).material(paint)
    badge = cylinder(24mm,3mm,.7mm).material(metal).rigid(.05mm)
        .seat(body.surface(.3,.5),radius=21mm,gap=1mm,compression=1mm)
    mark = print_on(body,[0,0,25mm],[0,0,1],[84mm,26mm],reach=70mm)
        .material(metal).label("GT",18mm,density=9000)
```

- `.rigid(tolerance=.05mm)` measures distances after the entire modifier stack. It chooses up to four widely separated reference vertices and checks each against every vertex. Refinement inserts matching midpoints in the rest shape. A rigid placement or rotation preserves those lengths. E429 reports the worst pair, change and limit. This sampled guard checks distortion within one build. Resizing the source geometry defines a new rest shape.
- To protect a selected pattern, supply `landmarks=[[-10mm,0,-5mm],[10mm,0,-5mm],[10mm,6mm,5mm]]`. The guard snaps 2–32 local points to distinct nearest rest vertices and tests only the pairs among them. Inspect the snapped positions in `checks`. In JSON set `rigid` beside `form` with `tolerance` in metres and optional `landmarks`. Use a single source solid. For reflected copies protect the original. For a pocket assembly protect its separate hardware.
- Check the bearing with [seat](realism.md). Apply [conform or drape](surfacing.md) to a separate flexible layer. Use `.between` for a span whose length adapts to two endpoints, or `.band` for a ring that resizes to a host. These operations determine the rest dimensions before the guard runs.
- For an articulated assembly attach descendants to a single hinge or slide root. Name obstacles in `against` and sample the motion. Spans resolve in the rest pose. A hinge does not solve a changing linkage length.

## Fit parts to the finished geometry

```mesh
asset Cooling:
    metal = material()
    bank = box(14mm,4mm,37mm,.68mm).material(metal).rotate(z=90)
    blade = box(13.18mm,3.2mm,1.58mm,.41mm).material(metal).rotate(y=-14)
        .distribute(11,bank.top,"z",margin=.4mm,gap=-.24mm,interleave=true)
        .joint(bank,.3mm,"y")
```

- `.mount(panel.top,gap=0,margin=0)` centres one part on a local bounds face. Use top, bottom, left, right, front, back or rear. The face normal becomes local +Y. A positive gap stands off the surface and a negative gap inserts into it.
- `.distribute(count,across=panel.top,axis="x",margin=0,gap=0,interleave=false)` fits 1–256 copies along local X or Z. A single copy keeps its name. Multiple copies use suffixes `_0`, `_1`, etc. The solver measures the rotated mesh, reserves the margin on all four edges and places the outer copies at the limits. A lateral offset consumes space. E428 gives the missing length. Interleaving allows overlapping projections only where an axis of the oriented part bounds separates the copies.
- These operations fit rectangular bounds. A cut, curved surface or missing corner may still need a [seat or nest](realism.md), an access check or a clearance group. Use an independent solid for a row. A rotated component can carry a row on its local backing part.
- `.joint(host,depth,"y")` requires contact and limits insertion measured from the nearer end of the host's projected bounds on its local X, Y or Z axis. Only this pair leaves the inferred crossing list. A failed joint still fails strict checks. Use separate checks for other faces or a pocket with complex geometry.
- `.between(a.top,b.bottom,gap=0,start_offset=[0,0,0],end_offset=[0,0,0])` sets the local Y direction and height of a box, cylinder or ring. Offsets are world-space vectors, applied before trimming the same gap from each end. The original height is replaced. Moving an endpoint recomputes the span. Avoid additional placement transforms and cycles.
- `ring(10mm,14mm,30mm).band(tank,gap=2mm)` keeps 4 mm wall thickness and sets the bore to the maximum radius about the host bounds centre plus 2 mm. The band shares the host's Y axis. Use `.offset(y=...)` for the axial station. On tapered hosts this is a cylindrical envelope. Use [wrap](surfacing.md) to follow a partial arc, or `pipe` between named sockets for a routed link. Spans and routes resolve in the rest pose.

The [component library](../examples/components/assembly.mesh) includes louvers, a knurled dial, socket screw, angle bracket, connector, cable run and fixed ladder. Include `"components/assembly.mesh"` from an asset in examples. For a vertical ladder choose aligned endpoints, a width, a rung count and the required approach depth. The component reserves the upper landing in front of the rails. Edit the working dimensions for the intended user and task.

## Check use and motion

```mesh
asset Drawer:
    m = material()
    floor = box(2,.1,2).material(m)
    tray = box(.4,.1,.4).material(m).offset(y=.9)
        .reach(floor.top,.8,1.1)
        .slide("z",.5,duration=1.2,clip="open",against=["stop"],clearance=1mm)
    grip = box(.1,.04,.05).material(m).attach(tray.top)
        .access([.1,.08],.2,against=["stop"])
    stop = box(.1,.4,.1).offset(.5,.8,.3).material(m)
```

| Relationship | Evidence |
| --- | --- |
| `.reach(datum,min,max)` | Height of the part's top anchor above the specified datum along world Y. Choose the limits explicitly. |
| `.access([width,depth],travel,offset=[0,0,0],against=["*"],exclude=[])` | Rectangular approach from the top anchor along local +Y. Tests the swept volume, reports the nearest obstruction and draws the envelope in section. |
| `.slide(axis,distance,duration=1,clip=...,against=[...],clearance=0)` | Signed translation along a local axis or vector. The viewer cycles the stroke. GLB exports a linear translation channel. Continuous triangle tests include attached children. The earliest blocking fraction and distance refer to the moving root. Touch counts as blocked. Positive clearance pads projection intervals conservatively, so inspect borderline diagonal gaps. The marker identifies the blocking face. |
| `.hinge("z",0,90,samples=33,against=["wall"])` | Checks crossings and containment at the specified poses. A collision between samples can be missed. |

Motion checks hold other geometry at rest and carry attached descendants rigidly. Choose independent obstacles, leaving guide surfaces and bearings out of travel selectors. With no `against`, motion discovery is advisory and uses at most nine hinge samples. Explicit selectors enable strict travel checks. The review categories are `travel`, `reach`, `access` and `joints`. Use `--require` with doctor to enforce coverage. See [the cyberdeck](../examples/Cyberdeck.mesh) for an 83 mm display stroke.

## Interpret the results

Build reports include `physical`. Doctor writes `physical.json` and prints a short selection. With `--physical` it saves up to six SVG sheets and camera JSON files. Open the sheet for a blocked pose. The camera alone frames the rest model. Findings include source locations where available, IDs, an example point in metres and a repair hint.

- Declared failures rank first. Inferred candidates never make a strict build fail. Untested categories remain visible. Inspect the reported evidence before declaring a joint.
- Discovery groups transverse triangle crossings by source and prioritizes exceptional copies. Axis bounds overlap in millimetres is not penetration depth. It also checks for possible enclosures using a point inside strict bounds, isolated contact groups, gaps of 0.05–1 mm between disconnected bounds, axis-aligned row outliers and pipe endpoints missing their host surface. Hollow sockets may legitimately have no surface beneath their centre.
- Names such as button, knob, door and ladder trigger a tentative top approach. This cannot infer the user's dimensions, gravity support or intended operating direction. Specify access and reach for those requirements. Discovery caps the sweep at two million comparisons or 50,000 nearby pairs and checks up to 64 named approaches. Inspect `scan_truncated`, `groups` and `omitted_groups`. Up to 128 ranked groups are retained. The scan does not certify fabrication readiness.

## Spot a missed mounting surface without a seat declaration

A part attached near an edge can touch its parent and still hang over it. Run `./mw check FILE --agent --brief --physical` on this fixture, then change the offset from 18 to 14 mm. The first run should highlight the unsupported rim. The second should report zero flagged bearings.

```mesh
asset Edge:
    m = material()
    guard = box(40mm,2mm,25mm,.1mm).rotate(z=37).material(m)
    head = cylinder(3mm,1.3mm,.08mm).material(m).attach(guard.top).offset(x=18mm)
```

Discovery rasterizes a 13 × 13 grid on the flat underside of each eligible attachment in its local frame. Both meshes must have material at a sample for it to count as supported. Holes, curved edges and the rotation of the host affect the result. Inspect the witness `position` in metres and the assembly sheet before moving a part. The reported `fraction_supported` estimates local contact with this parent alone. Other supports and gravity are outside this measurement.

| Candidate | Measured evidence |
|---|---|
| `partial_bearing` | At least four samples touch within 0.05 mm but at least 5% lack contact. Check intentional overhangs and openings. |
| `mount_gap` | No contact and at least 90% of samples see a nearly parallel land 0.05–1 mm away with at most 0.05 mm of gap variation. |
| `missed_bearing` | No opposing surface within range, while a majority of at least two comparable copies have full contact. |

`evidence: peer_contrast` gets higher priority and `high` confidence. A single sampled footprint has `moderate` confidence. These labels describe evidence for a geometric anomaly, not probabilities of an error. A measured mounting gap supersedes a bounds-only `near_gap` for the same pair. Copies share child and host source locations. Inspect `typical` against the reported example. The inference is advisory. Declare a [seat](realism.md) to enforce a specific contact or allowed gap.

`physical.bearings` covers attachments to top, bottom, left, right, front and back/rear faces, including radial copies and JSON `on` relationships. Existing seats, fits and insertions declared on that host are counted separately as `declared`. The grid requires at least 16 flat underside samples near local Y = 0. `skipped` counts unsuitable bases and penetrations. `omitted` counts budget exclusions after up to 4,096 mounts or two million triangle visits and sets `scan_truncated`. Narrow edge losses, curved contact, small holes and tilted faces can escape the test.

## Set a radial silhouette target

Set `silhouette = [.5,1200]` for half a pixel of chord error at 1200 pixels per metre. For a perspective estimate, use `silhouette = [.5,1200,[0,1,4]]` with focal length in pixels and a world-space eye position. The nearest point on each part's bounds sets its scale. The solver uses 12–192 segments for supported cylinders, rings, ellipsoids, revolves, round sweeps, pipes and loft corners. Explicit cylinder sides stay fixed. Use `triangle_budget` to trade error for cost. W318 lists the number of missed targets, with examples in the silhouette check. W402 reports a remaining budget overrun. These are geometric estimates without occlusion or post-deformation pixel guarantees. See [adaptive sampling](adaptive.md) for patches and paths.

## JSON input

The same compiler accepts metre-valued part properties matching the named arguments above. For example, `"distribute":{"count":11,"across":"bank.top","axis":"z","margin":0.0004,"gap":-0.00024,"interleave":true}`. Use count 1 for mount. The fields for a span are `from`, `to`, `gap`, `start_offset` and `end_offset`. For access use `size` and `depth`. The [schema](../asset.schema.json) lists all options.

## Screen for possible tipping

Physical discovery estimates the centre of mass of each rigid contact group from signed tetrahedral volumes at uniform density. It projects the centre onto the convex hull of vertices within 0.001 mm of the lowest horizontal plane. The `balance` summary reports the worst signed edge margin and counts unmeasured groups. A projection more than 0.05 mm beyond a support edge raises a `possible_tipping` advisory with the projected point.

This assumes a free-standing group under gravity along negative Y. External fastenings, material densities, overlapping volumes, flexible joints and moving loads can change the outcome. A positive margin alone cannot certify stability. Groups with point or line contact, degenerate volume or beyond the two-million-triangle scan budget are unmeasured.
