# Plates, pockets and through cuts

Use a `plate` for a machined deck, a connector panel or a cut sheet. Describe the external profile and all the holes together. The compiler joins the two planar caps, pocket floors, wall strips and chamfers into a single closed solid. No voxel resolution is involved.

```python
asset Deck:
    alloy = material("#C1C3C6",0.4,0.7)
    keyboard = [[0,-47.6mm],[277.4mm,115.4mm,4.7mm],1.05mm,0.21mm]
    pad = [[0,65.8mm],[160.7mm,99.2mm,6.35mm],1.05mm,0.21mm]
    deck = plate([355.7mm,248.1mm,15.5mm],2mm,[keyboard,pad],bevel=0.21mm)
        .material(alloy).uv("fit")
```

By default the plate extends from local Y = 0 to `height` in the XZ sketch plane. Cuts start at the top face and point toward the base. Pick a sketch plane or rotate the finished part to make a vertical panel. This rail has three through openings and one smaller, circular opening.

```python
asset Rail:
    alloy = material("#B4B5B9",0.4,0.65)
    usb = [3.54mm,9.25mm,1.77mm]
    rail = plate([5.85mm,96mm,0],3mm,cuts=[
        [[0,-37mm],[4.55mm,17.4mm,1.08mm],0,0.15mm],
        [[0,-15.9mm],usb,0,0.15mm],
        [[0,0.7mm],usb,3mm,0.15mm],
        [[0,22.6mm],[4.08mm,4.08mm],0,0.15mm]
    ]).rotate(z=90deg).material(alloy).uv("wrap")
```

## Sketch planes

Both `plate` and `extrude` take a `plane` and a boolean `reverse` in .mesh and JSON. The two letters specify how outline points and cut centers map into the parent frame. The direction is the remaining axis, positive by default. Use `reverse=true` to extrude toward its negative side without flipping the drawing. Height stays positive.

| Plane | Input pair | Depth | Local +Z in the parent frame |
| --- | --- | --- | --- |
| `"xz"` (default) | X, Z | +Y | +Z |
| `"xy"` | X, Y | +Z | −Y |
| `"yz"` | Y, Z | +X | −Z |

```python
asset Bracket:
    iron = material("#6E7378",0.48,0.8)
    cheek = plate([70mm,60mm,3mm],5mm,plane="xy",
        cuts=[[[20mm,15mm],[9mm,9mm],0,1mm]],bevel=1mm).material(iron)
    rib = extrude([[0,0],[24mm,0],[0,30mm]],4mm,
        plane="yz",reverse=true).material(iron)
```

Local +X follows the first sketch axis. Local +Y and the `.top` anchor follow the extrusion. Reversing the extrusion also reverses local +Z, keeping a right-handed frame. Use this local frame for subsequent face features, UV projection and child offsets. An explicit `.rotate` turns the oriented solid, and `.offset` moves its origin in the parent frame.

## Automatic bevels

Set `auto_bevel=true` on a plate to let the compiler narrow a chamfer around short edges, at thin walls and where neighboring rims collide. With the default `false`, the requested width must fit. For example, a small diagonal between two long edges often requires a narrower bevel just at its two ends.

```python
asset Cover:
    alloy = material("#B4B5B9",0.4,0.65)
    cover = plate([[0,0],[100mm,0],[100mm,99.5mm],[99.5mm,100mm],[0,100mm]],
        20mm,bevel=5mm,auto_bevel=true).material(alloy)
```

The solver first limits the chamfer to 98% of available wall depth. It halves conflicting corners along their bisectors and reduces their rise to match. It leaves the base outline and cut floors intact. W302 reports the part, affected rim, number of adjusted corners and minimum resulting width in each LOD. Reductions can vary with sampling. After 18 passes, unresolved conflicts still fail. Overlapping cuts at the original wall always fail. Use direct plate cuts for this treatment. Chained machining features such as `.pocket` and independent top and bottom fillets keep their own strict fit checks.

## Dimensions

Use `plate(outline, height, cuts=[], bevel=0)`. Height must be positive. Each entry in `cuts` is `[[x,z], outline, depth, bevel]`.

- Both outer and cut outlines accept `[width,depth]` for an ellipse, `[width,depth,radius]` for a rectangle, or a simple polygon of 3–256 coordinate pairs in either winding. A rectangle with zero radius has square corners. Setting the radius to half the smaller span gives a capsule.
- The cut position translates its outline. Rectangles and ellipses are centered at the origin. Polygon coordinates retain their original reference point. Omit a repeated closing vertex.
- A depth of zero or the full plate height opens the underside. A smaller positive depth leaves a flat floor at `height - depth`.
- Bevels are 45° chamfers on the top face. The outer bevel moves the top edge inward. A cut bevel enlarges the mouth while retaining the specified wall dimensions below it. Use a smaller bevel than the depth of its wall and allow clearance for the entire mouth. The compiler rejects offsets that fold an edge or cross a contour.
- All cuts must be disjoint and strictly inside the outer contour. Include any edge notches directly in the outer polygon. The limit is 64 cuts and 4096 total contour vertices per LOD. Circular arcs and ellipses follow the asset segment count. Polygon corners are retained at every LOD.
- All faces inherit the material of the plate. A through opening can expose a separate internal component. Use `surface` for metric wall and face coordinates, `wrap` for normalized charts or `atlas` for non-overlapping charts. Use [regions](regions.md) on a curved patch when the insert must follow its host surface.

## Placing parts on a solid

Use `.attach(body.left)` to orient a child outward from the middle of the parent's left bounding face. Offsets and rotations are relative to that face. Moving or rotating the parent carries the attached parts along.

| Anchor | Outward direction (child +Y) | Child +X | Child +Z |
| --- | --- | --- | --- |
| `left` | −X | +Y | +Z |
| `right` | +X | −Y | +Z |
| `front` | +Z | +X | −Y |
| `back` or `rear` | −Z | +X | +Y |
| `top` | +Y | +X | +Z |
| `bottom` | −Y | +X | −Z |

```python
asset Housing:
    alloy = material("#B4B5B9",0.4,0.65)
    body = plate([100mm,200mm,10mm],40mm).material(alloy)
    pin = cylinder(2mm,4mm).attach(body.left).offset(x=5mm,z=-20mm).material(alloy)
    check(body.left,body.right,distance=100mm)
```

These origins use local bounding planes, including where a through hole removes the face center. For curved walls use `.side(angle,fraction)` to sample the actual surface. On a panel, patch or bridge, `left`, `right`, `front` and `rear` continue to denote full skin edges for joins and checks.

## JSON form

Use metres in JSON. This form has one through cut and one blind pocket.

```json
{
  "plate": {
    "outline": [0.08,0.04,0.003],
    "height": 0.003,
    "cuts": [
      [[-0.02,0],[0.012,0.012],0,0.00015],
      [[0.02,0],[0.015,0.007,0.001],0.001,0.0001]
    ],
    "bevel": 0.0002
  }
}
```

## Named cuts on an existing solid

A single housing can carry several top recesses and side ports. Each `at=[x,z]` uses the face axes in the table above. A positive offset in the first coordinate of the **left** face raises a connector. Start with a box, plate, extruded convex polygon or cylinder and select a flat face.

```python
asset Laptop:
    alloy = material("#A7A7A9",0.4,0.68)
    glass = material("#999999",0.48)
    seal = material("#17161A",0.64)
    body = box(355.7mm,12.5mm,248.1mm)
        .fillet(plan=15.5mm,top=0.25mm,bottom=3.1mm)
        .inlay("pad",[160.7mm,99.2mm,6.35mm],1.05mm,at=[0,65.8mm],
            lip=0.21mm,gap=0.3mm,liner=seal,lining=0.06mm,cover=glass,clearance=0.05mm)
        .pocket("keys",[277.4mm,115.4mm,4.7mm],1.05mm,at=[0,-47.6mm],bevel=0.2mm)
        .pocket("usb",[3.54mm,9.25mm,1.77mm],3mm,at=[2mm,-72.9mm],
            face="left",liner=seal,bevel=0.15mm)
        .material(alloy)
    contact = cylinder(0.5mm,0.5mm).attach(body_usb_liner.top).material(alloy)
```

- `.fillet(plan=…,top=…,bottom=…)` controls the XZ corner radius and each vertical edge roll separately. Use it on a box or a rectangular plate without a uniform bevel. Missing top and bottom rolls default to zero. The plan defaults to the plate's existing corner radius or the larger roll on a box. Keep the sum of rolls below the stock height. A small residual plan radius preserves corresponding vertices when the roll would consume the entire corner.
- `.pocket(name,outline,depth,at=[0,0],face="top")` leaves a flat floor. `.cut(name,outline,at=[0,0],face="top")` goes through the full stock, including the opposite wall. Supply `bevel` or its alias `lip` for a 45° lead-in. Choose a blind pocket to show an inset connector without opening the opposite side.
- Supply `liner=material` to fit a separate solid sleeve between the base and the start of the lip. The radial width `lining` defaults to 0.05 mm. The floor retains the host material.
- `.inlay(name,outline,depth,gap=…,cover=…)` adds a flush insert. `.extract(...)` defaults to the host material. The positive per-side `gap` is measured from the inner edge of the liner, if present. A positive `clearance` leaves room below the cover. By default the cover fills the remaining depth. Specify `thickness` for a thinner cover. The compiler rejects excessive thickness and any floor clearance request on a through cut.
- Use the resulting `host_name_cover` and `host_name_liner` parts for subsequent attachments. Fit results in `report.json` include each feature's design gap, liner width, through status, depth and floor clearance. A named pocket and its inserts all follow the parent transform.
- Use at most 64 total features on a solid, with at most 4096 contour vertices per face. Cuts must stay within one flat face and leave material between neighboring apertures. Cuts from different faces require disjoint axis-aligned envelopes. This conservatively rejects some closely spaced cuts. Avoid post-cut deformation, radial replication, patch regions, split or behind on the host. Repeat whole assemblies to duplicate a housing with its named children.

### JSON equivalent

Set `edge_fillet` and `pockets` on the part alongside `form`. Use `bevel` for the lip, zero or omitted `depth` for through cuts and a named `cover` material for fitted inserts.

```json
{
  "id":"deck",
  "material":"alloy",
  "form":{"box":{"width":0.3557,"height":0.0125,"depth":0.2481}},
  "edge_fillet":{"plan":0.0155,"top":0.00025,"bottom":0.0031},
  "pockets":[
    {"name":"pad","outline":[0.1607,0.0992,0.00635],"depth":0.00105,"at":[0,0.0658],
     "bevel":0.00021,"gap":0.0003,"liner":"seal","lining":0.00006,"cover":"glass","clearance":0.00005},
    {"name":"usb","outline":[0.00354,0.00925,0.00177],"depth":0.003,
     "face":"left","at":[0.002,-0.0729],"liner":"seal","bevel":0.00015}
  ]
}
```

In a `plate` declaration or its JSON equivalent, `detail_cuts` uses the same tuples as `cuts`. Set `detail_until_lod` to 0 or 1 to retain these additional holes through that LOD. The combined cut count includes both lists. A matching `lod_material` can carry the appearance of the omitted holes at distance.

## Pocket attachment frames

- `panel.mouth("bay")` is the pocket centre on its original stock face.
- `panel.floor("bay")` is the same point at the blind cut's depth. A through cut has no floor.
- `panel.inset("bay",0)` is the first contour point after liner allowance at the end of the entry bevel. The index is zero based and follows the current LOD contour. Prefer a centre and offset for locations that must stay stable as tessellation changes.

All three use the outward face normal as +Y. JSON uses the same strings without inner quotes, such as `"on":"panel.floor(bay)"`. See `examples/components/controls.mesh` for `panel_socket(w,d,h,r,metal,insulator)`. Attach it to the floor, then test the generated socket's top with an [access rule](review.md).
