# Shading and fit checks

## Clean highlights across a small bevel

Inspect a machined edge in a zebra render. If the stripes bend across the
flat panel, try `.shading("machined")` on that part before adding extra
support rings.

```python
asset Deck:
    alloy = material("#A1A1A5",0.415,0.68)
    lid = loft([[0,356mm,248mm,14mm],[4mm,356mm,248mm,14mm],
        [4.1mm,355.8mm,247.8mm,13.9mm]]).material(alloy).shading("machined")
```

All modes keep the source mesh topology and UVs. They run before tangent
generation at each LOD. In JSON, put `"shading":"machined"` on the part.

| Mode | Use |
| --- | --- |
| `auto` | Default. Unmodified lofts, profile lofts, cylinders and revolved profiles keep planar cap normals. Smooth bevels meet the cap at its normal. Rounded boxes use analytic normals on all six faces and their fillets. Other surfaces use corner angles or their analytic normals. |
| `machined` | Protect broad planar faces adjacent to narrow bevels. At a smooth corner, discard faces with less than a quarter of the largest compatible face area, then blend by corner angle. |
| `weighted` | For a softer transition, weight compatible normals by connected face area times corner angle. |
| `flat` | Use each triangle's geometric normal. Useful for facets and diagnosing shading problems. |

Area is shared by connected coplanar triangles, including cap fans. The
shape's crease threshold still controls which faces can contribute. Explicit
patch joins continue to enforce seam continuity. Shading normals can affect
attachments that follow a smooth surface normal.

```sh
./mw inspect examples/macbook-pro-16-m1-pro.mesh --audit
./mw render examples/macbook-pro-16-m1-pro.mesh out/stripe.png 30 25 900 zebra
```

The audit samples local axis-aligned lands before texture perturbation.
A triangle occupying at least 0.1% of its projected bounding rectangle
with vertex normals that differ by more than about 2.9° can generate a
shading advisory. Inspect the part and indicated triangle. The report
gives peak angular deviation from the face normal and the steepest change
in normal per metre along an edge. A curved transition may be intentional.
Shading advisories do not fail a fit check.

## Check a separately modeled insert

```python
asset Trackpad:
    alloy = material("#A1A1A5",0.415,0.68)
    deck = plate([350mm,240mm,10mm],10mm,
        [[[0,60mm],[160mm,96mm,0],2mm,0]]).material(alloy)
    pad = box(159.5mm,1.9mm,95.5mm).material(alloy)
        .attach(deck.top).offset(0,-1.9mm,60mm)
        .fit_in(deck,0,gap=0.25mm,clearance=0.1mm)
```

The second argument selects a zero-based plate cut. Use a string for a named
pocket, for example `.fit_in(deck,"trackpad",gap=0.25mm)`. In JSON add
`"fit_in":{"host":"deck","pocket":0,"gap":0.00025,"clearance":0.0001}`
to the insert. Both distances default to zero. A through cut has no floor.

Run `./mw inspect FILE --audit` for all measurements or `./mw check FILE --summary`
for counts and failure samples. Increase the pad width to 160.2 mm and run
the check again. The fit report identifies the pad source, the host source,
the new width and the 159.5 mm maximum width given the required side gap.
A fit failure keeps the scene available for inspection. Use the audit's `ok`
field to decide whether to accept a model. Run `./mw check FILE --summary --strict`
to exit with a failure status on a missed fit. Append `--lod 1` or `--lod 2`
to check the coarser geometry. The build report also records each LOD's audit.
Use `./mw build FILE --strict --summary` to return a failure status on a missed
fit at any level. The CLI lists the failing levels and preserves the generated
files for review. A coarse rounded corner can reduce clearance. Give that
cut a fixed profile such as `rounded_rect(160.7mm,99.2mm,6.35mm,steps=12)`
to keep the same outline at all three levels.

The check projects the insert's convex hull into the host's local face
coordinates and checks the narrow pocket contour, accounting for corner
radii and placement. It measures the minimum lateral separation and the
depth above the floor, with a 0.0001 mm numerical tolerance. A fit reserves
the entire projected footprint, including overhanging lips and the space
between lobes. This can be conservative for flanged or concave parts. Use
an undeformed host. Anonymous detail cuts and arbitrary intersections
between unconstrained parts are outside this check.

## Investigate long triangles

```sh
./mw check examples/macbook-pro-16-m1-pro.mesh --summary
./mw check examples/macbook-pro-16-m1-pro.mesh --explain W301
./mw check examples/macbook-pro-16-m1-pro.mesh --explain W301 --part trackpad
```

The summary groups warnings by code. W301 means the longest edge exceeds
150 times the altitude to that edge and merits inspection. On a broad solid,
triangles with three shading normals aligned to the face (dot product at least
0.999999) are counted separately as `planar_thin_skipped` in the summary.
Inspect `planar_skipped` with `--explain W301 --part ID` even on a part
without warnings. W301 still flags variable normals, extremely thin faces
(ratio at least 100000), and parts whose longest local bounding span exceeds
150 times the shortest. The latter can lose their entire thickness at a
distance. Degenerate triangles remain errors. The detailed explanation gives the
worst retained triangle, its three world positions in millimetres, source
location and a breakdown by material. Use a specific instance such as
`'pins[2]'` for radial copies. A radial declaration counts once in the
summary. Removed blend inputs and baked detail can still appear in the raw
warning count, but have no retained geometry to locate. Append `--lod 1`
or `--lod 2` to investigate a coarser mesh.
