# Fit several parts to one outline

## Give the glass its own curvature

Build [CoachworkStudy](../examples/CoachworkStudy.mesh) first. Its window and quarter light leave a continuous pillar that narrows toward the rail. The quarter light follows the body. The larger window sets the shape of the surrounding metal.

```mesh
body = patch([sill,belt,rail],[0,0,-3mm],resolution=[100,80],normal_offset=true)
    .crown(roof)
    .region("window",window,depth=28mm,lip=7mm,gasket=6mm,clearance=1mm,
            thickness=4mm,rim=paint,wall=dark,seal=rubber,cover=glass,floor=dark)
    .pane("window",[-114mm,108.8mm,28mm],[282mm,0,0],[0,108.8mm,-29mm],
          crown=[9mm,9mm],transition=[.14,.15])
    .material(paint)
```

- Draw the outer rim using normal host UVs. Put `.pane` after that covered `.region`. In JSON put a `pane` object inside that region, with the same fields except its name.
- Specify `center`, `half_u` and `half_v` in host-local metres. They locate the centre and two half-span vectors of the outline's UV bounding rectangle. Align the axes with increasing U and V. For coordinates x and y scaled to −1…1 in that rectangle, the mating point is `center + x*half_u + y*half_v - outward*(crown[0]*x² + crown[1]*y²)`. Positive crown drops the edges. Omit crown for flat glass.
- `transition` gives the available width on each side in UV. The compiler reserves two cells for the cubic interpolation stencil, then smoothly fades the displacement to zero with a quintic curve. Leave at least four cells per transition and one untouched cell at the outside edges. E430 flags incompatible axes, folds and overlapping pane transitions. Increase patch resolution or bring the design closer to the host. A nearby feature inside the transition follows the fitted metal.
- The host is fitted after patch edits and before cuts. This drives the aperture, wall, seal, cover, offsets and mounts together. `flush` shifts the actual exterior along the normal. Inspect the signed flush and seal clearance in `checks`. The nested `pane` report measures the actual lattice at the outline knots and the two centre section curvatures in inverse metres. It compares reflections of a ray along `back` from each cover triangle and the continuous mating surface at its centroid. This is a geometric sampling check. Inspect shading and refraction separately. Lower the region `tolerance` for smaller facets.

### Exercise the interfaces

Include [components/coachwork.mesh](../examples/components/coachwork.mesh) to reuse `lamp_bank(cover,at,stand_off,count,pitch,carrier_finish,bezel,emitter)`. The first three arguments match `.behind`. A 9 mm deep carrier holds the rigid 36 mm diameter optics on one axis. Allow at least 12 mm beyond its face for the rings and enough space around the ends. The rear mount tests the carrier against the cavity. Check the descendants against the lens and walls separately.

Try each [fixture](../examples/CoachworkStudy.mesh) edit independently. Keep the same camera and compare the side view against an oblique view. Run `./mw inspect examples/CoachworkStudy.mesh --audit` for the badge seat and `cargo test --release --locked --test coachwork_study` for the numerical checks.

| Edit | Expected result |
| --- | --- |
| Raise `roof` from 14 to 23 mm | The surrounding patch changes while glass, seal and wall vertices stay fixed. |
| Move `vent` from .08 to .14 | The outlet wall, floor and blades move together. At .17 the badge perimeter loses support in the seat audit. Moving to .19 cuts away the badge mount and fails the build. |
| Increase `haunch` from 24 to 36 mm | The lens and carrier move while the outer emitter centres remain 152 mm apart. |

## Roll a wheel arch and cut a removable panel

Shape the whole exterior first. For an open wheel arch, use the lower boundary of a side patch for the lip. For a removable panel surrounded by bodywork, draw one closed outline on the same patch. [Coachwork](../examples/coachwork.mesh) uses both operations.

```python
quarter = patch([lip,waist,belt],[0,0,-3mm],resolution=[96,48],normal_offset=true)
    .return_edge("arch","front",depth=24mm,radius=4mm,liner=rubber,
                 length=290mm,clearance=32mm,floor_height=-85mm)
    .extract_region("door",hatch,gap=3mm,return_edge=12mm,edge_radius=1.5mm,seal=rubber)
    .material(paint)
```

Change `flare` from 60 mm to 80 mm, then `crown` from 340 mm to 355 mm. Rebuild and check `arch_liner.edge(0.5)`, `arch_back.surface(0.5,0)` and the door's `sampled_gap_mm` in the report. Each LOD derives all pieces from its own sampled master. Each piece is an independently closed solid, inherits the host transform and source, and can be picked separately.

### Open boundary

`return_edge` takes a name, one of `front`, `rear`, `left`, `right`, and the return depth. Front and rear follow increasing U at V = 0 and 1. Left and right follow increasing V at U = 0 and 1. Use `span=[0.1,0.9]` for a subcurve. The endpoints interpolate the actual boundary chords. Up to 64 disjoint spans can share one unsplit panel, patch or network surface.

- `arch_return` begins on both the outer and inner rails of the host. A lip one shell thickness wide rolls through the optional radius into the aperture. Allow for both dimensions when sizing the wheel opening. The return extends along the host back direction to `depth`, which must exceed the thickness and radius. Set `material` to override the exterior paint.
- Supply `liner` and `length` together for `arch_liner`. Its mouth shares the two terminal rails of the return. The optional `clearance` eases the liner away from the aperture over the first half of its length.
- For a static wheel fit check, add `tyre=[[797mm,314mm,1225mm],314mm,245mm,10mm]` to the return. These values specify the local wheel center, outer radius, full width and required margin. The axle follows the host back vector. The compiler clips all return, liner and back wall triangles to the tyre width plus a margin at each end, then checks the nearest radial distance against the radius plus the margin. A conflict names the offending component and fails the build with E425. The report's `radial_margin_in_padded_width_mm` is null if everything is outside that axial interval. This conservative cylinder gives square shoulders to the tyre. Check steering, suspension travel and unrelated panels separately.
- For a vertical wheel well, `floor_height` extends `arch_back` down from the rear liner rail to a local Y coordinate. This uses the liner material and host thickness. The back vector must be horizontal, the entire rail must sit above the floor, and vertical projection must be free of folds. Omit the back to leave a passage open.
- `.edge(t)` on each piece samples the starting rail by fraction of open arc length. `.surface(u,v)` follows the visible side from start to finish, with U increasing along the boundary and V across the profile. A pick on that side maps back to the controlling host edge.

### Closed panel

`extract_region` cuts the master and fills it with a flush panel of the host thickness. `door_rim` rolls inward from the surrounding skin. `door_return` rolls from the new `door_cover` toward it, with a physical gap between the facing walls. Their depth is `return_edge`. Supply `seal` for a recessed `door_seal` spanning the bottom of the gap. Omit the seal to leave the slot open. An optional `cover` material changes the panel and its return. Both sides use the same `edge_radius`.

The outline marks the **outside of the rim**. Reserve room for two bands of shell thickness plus radius, and the specified gap. The engine solves the offsets in the tangent plane at each station. The report compares `target_gap_mm` to the sampled transverse separation at the wall locations on the untrimmed surface. Curvature and tessellation can change this distance through the depth. Use a section and an exposure check for final inspection. The same outline, `smooth` and cover `tolerance` limits apply as for the pockets below.

JSON represents both operations on a host part. For a removable panel, use `gap` and set `depth` to the return depth.

```json
{
  "returns":[{"name":"arch","edge":"front","depth":0.024,"radius":0.004,
              "liner":"rubber","length":0.29,"clearance":0.032,"floor_height":-0.085}],
  "regions":[{"name":"door","outline":[[0.59,0.54],[0.8,0.54],[0.8,0.9],[0.59,0.9]],
              "gap":0.003,"depth":0.012,"edge_radius":0.0015,"seal":"rubber"}]
}
```

## Fit a lens, seal and internal assembly

Start by looking at [corner.mesh](../examples/corner.mesh). The two controls to edit are at the top. Change `shoulder = 350mm` to `shoulder = 380mm` and `tip = [0.89,0.735]` to `tip = [0.86,0.68]`. Leave the outline, pocket, seal, lens, light guides, projector and cameras alone. Run `mkdir -p out && cp examples/corner.mesh out/edited.mesh` first and make both edits in the copy.

```sh
./mw build examples/corner.mesh out/Corner
./mw build out/edited.mesh out/CornerEdited
./mw render examples/corner.mesh out/Corner/corner.png --view examples/views/corner.json
./mw render out/edited.mesh out/CornerEdited/corner.png --view examples/views/corner.json
./mw render out/edited.mesh out/CornerEdited/front.png --view examples/views/front.json
./mw render out/edited.mesh out/CornerEdited/grazing.png --view examples/views/grazing.json
./mw render out/edited.mesh out/CornerEdited/dark.png --view examples/views/corner.json beauty-off
./mw render out/edited.mesh out/CornerEdited/far.png --view examples/views/corner.json beauty --lod 2
./mw render out/edited.mesh out/CornerEdited/section.png --view examples/views/section.json section:0.5
./mw textures out/edited.mesh out/CornerEdited/maps
./mw inspect out/edited.mesh 'lamp_cover.edge(0.25)'
./mw pick out/edited.mesh 520 320 --view examples/views/corner.json
```

Look at the reflected light across the lens, the change in apparent projector position as you orbit and the outline of the seal. At LOD 0 and 1 the section should show the cover outside the projector. At LOD 2 the projector is [baked into the floor](bake.md). In report.json, check `checks` and each `lods[].checks`. The corner target is a maximum sampled flush deviation of 0.5 mm and positive clearances. Physical contact groups remain separate where a fitted assembly has intentional air gaps.

## One pocket, five optional parts

```python
asset Window:
    body = material("#264450",0.26,0.48)
    rubber = material("#191D21",0.75)
    glass = material("#F0FDFF",0.12,transmission=1,thickness=3mm)
    path = [[0.12,0.28],[0.61,0.16],[0.85,0.35],[0.78,0.78],[0.18,0.75]]
    skin = patch([[[-0.4,-0.2,0],[0,-0.2,0.03],[0.4,-0.2,0]],
                  [[-0.4,0.2,0],[0,0.2,0.03],[0.4,0.2,0]]],
                  [0,0,-6mm], normal_offset=true)
        .region("port",path,depth=65mm,lip=7mm,edge_radius=2mm,gasket=4mm,
                clearance=1mm,thickness=3mm,rim=body,wall=rubber,
                floor=rubber,seal=rubber,cover=glass)
        .material(body)
    dial = cylinder(24mm,12mm).behind(port_cover,[0.5,0.5],10mm).material(body)
```

Use a patch or a rectangular panel. Sculpt the host before cutting. The outline belongs to the original surface, independent of atlas layout and triangulation. Use 3–256 distinct knots in [U,V] strictly inside the patch, without a repeated closing point. Both windings work. A simple concave path is fine. For a closed interpolated Catmull–Rom curve use `smooth=true`. Leave enough radius for all the insets. The compiler rejects collapsed offsets, crossings, overlapping trim collars and folds. Up to 64 regions may share a host.

| Field | Effect |
| --- | --- |
| name, outline, depth | Required. Depth runs inward along the surface normal. For a through-hole, omit floor, cover and the other unwanted parts. Depth can be zero. |
| rim, lip, edge_radius | The material name creates a separate rim of physical width lip. An optional quarter-circle rolls into the opening. Its radius must be smaller than the lip and host thickness. |
| wall, floor | The return wall follows the lip to the specified depth, past the host thickness. The floor starts at that depth and extends inward by the host thickness. Supply materials separately. |
| seal, gasket | A seal material and a positive gasket width go together. The seal follows the inner rim with a small setback. |
| cover, clearance, thickness, flush | The cover inherits the original surface inside lip + gasket + clearance. A positive thickness extends inward. Flush defaults to zero. A positive value stands proud. Use a matching optical thickness on glass unless deliberately modeling a thin sheet. |
| tolerance | Maximum sampled chord error for a cover relative to the uncut grid at this LOD, default 0.5 mm. Tightening it can increase the triangle count. |
| baked | Optional replacement material on the floor at LOD 2. Use a lower density map when the pattern is small on screen. |

The five names for the example are `port_rim`, `port_wall`, `port_seal`, `port_floor` and `port_cover`. Changing a material leaves the name intact. Each is a closed mesh parented to the host. `port_cover.surface(u,v)` and `port_floor.surface(u,v)` take coordinates in the outline's bounding box. The exterior skin and UV0 use the same normalized frame before map padding. Open space outside a concave outline cannot host an attachment. Use `port_rim.edge(t)` to follow a generated outer perimeter by fraction of its length, counterclockwise in design space from the first knot.

## Split panels and place rigid parts

Chain `.split([0.613,0.617],"fender")` on the host. For a 3 mm shut line, use `.split([0.615,0.615],"fender",width=3mm)`. The engine solves the offsets perpendicular to the seam in the local tangent plane. The left skin keeps its name, the right skin becomes fender. This removes a real strip along U through the full V range. An optional third material changes the right skin. One region can cross this split. Its cover and light pattern stay continuous. Choose a common design grid for this operation. Independent joins on an unsplit receiver can still shape the outer boundary. For unrelated surfaces use a bridge or build a shared source cage. Avoid combining a region with legacy openings, radial copies or post-cut modifiers. For a panel, use `lod_error=[0,0.5mm,2mm]` to reduce detail after trimming while protecting the pocket boundaries.

`.behind(port_cover,[0.5,0.5],10mm)` aligns local +Y with the cover normal at a point in the region. The compiler projects the rigid mesh and the inner cover triangles along that axis. It solves the minimum signed separation over their overlapping footprints and moves the mesh inward to reach the clearance. The shape stays rigid. An offset along local Y applies after fitting. A positive offset that violates clearance fails. A footprint outside the opening or under an ambiguous fold fails too. These are directional checks on tessellated surfaces. They cannot certify the fit of unrelated objects. If the region has a floor, the compiler also measures the rear clearance across the footprint and rejects penetration. Inspect the section for side-wall clearance.

To aim a projector in a fixed world direction while moving its socket, use `.behind(port_cover,[0.5,0.5],5mm,aim=[0,0,1])`. Its origin follows the lens. The shortest rotation from local +Y to the given direction sets its orientation, followed by any local `.rotate`. The solver fits that oriented mesh along the cover normal. The check reports both `aim` and `axis`. Leave out `aim` to rotate with the cover. The same optional `aim` vector lives inside JSON `behind`.

## Fit a bank of blades to a curved vent

An open pocket can own a repeated, curved set of blades. One count controls pitch, chord, the number of supports and every LOD. The inner wall defines four rails. Each rail uses distances along the sampled surface. The compiler interpolates between all four rails on the original skin and offsets the resulting blades along local normals.

```python
asset Vent:
    paint = material("#DBE0DF",0.24)
    black = material("#161A20",0.46)
    count = 3
    a = [[-0.3,-0.2,0],[0,-0.2,0.06],[0.3,-0.2,0]]
    b = [[-0.3,0.2,0],[0,0.2,0.06],[0.3,0.2,0]]
    skin = patch([a,b],[0,0,-5mm],resolution=[24,24])
        .region("inlet",[[0.12,0.15],[0.43,0.22],[0.86,0.31],[0.83,0.86],[0.15,0.72]],
                depth=32mm,lip=4mm,wall=black,rim=paint,floor=black)
        .louvers("inlet",count,black,span=[0.06,0.94],corners=[0,2,3,4],overlap=-0.27,
                 thickness=4mm,drop=17mm,rise=19mm,camber=18mm,crown=13mm,
                 sweep=5mm,margin=4mm,mounts=paint)
        .material(paint)
```

| Control | Meaning |
| --- | --- |
| `region`, `count`, `material` | Name an earlier open region with a wall on the same host, then supply 1–64 blades and their material. |
| `corners` | Indices of the four outline knots at the front left, front right, rear right and rear left of the bank. Choose them in cyclic authored order. Both windings work. A quadrilateral defaults to `[0,1,2,3]`. Rotate the indices to choose another direction. |
| `span` | Normalized interval along the two side rails, default `[0,1]`. The first blade starts at the lower station and the last blade ends at the upper station before sweep. |
| `overlap` | Signed fraction of pitch between −1 and 1, exclusive. A negative value leaves open space. At −0.25 the blade occupies 75% of a pitch. At +0.1 it occupies 110%. For positive overlap choose enough rise to avoid a crossing. |
| `drop`, `rise`, `thickness` | Required lengths. The leading edge starts at the drop below the host, the trailing edge rises by the given amount, and the maximum thickness tapers to 34% at both ends of the chord. |
| `step`, `camber`, `crown` | Step lifts each successive blade. Camber arches the section over the chord. Crown lifts the middle of the trailing edge. Default zero. |
| `margin`, `sweep` | Margin reserves a fraction of both ends of each blade measured using the shorter cross rail. Sweep moves the middle along the stack based on the shorter side rail. Supply both in length units. |
| `mounts` | Optional material for a left and right foot extending into the floor. Requires a floor and overlap at most 0.1. |
| `clearance` | Optional required spacing from the nominal floor and between the blades. For slots this checks the open distance along the shorter side rail. For overlapping profiles it checks sampled separation along the design normal. |

Each closed blade is named `inlet_blade_0`, `inlet_blade_1` and so on. Supports add `_left` and `_right`. Attach hardware with `inlet_blade_0.surface(0.5,0.5)` or use `.edge(t)` along the leading edge. A pick reports `design.louvers` with the blade index, optional support name and the native declaration. A short count expression and source of a directly referenced scalar are also available. The outer part source still identifies the host.

Review `checks[].louvers` for pitch and chord in millimetres on both side rails, plus the minimum sampled floor allowance. The depth limit applies even when the floor is omitted. A positive `clearance` also checks actual triangle separation between each blade and every other blade, wall, rim, seal and floor at the current detail level. Reserve room at both ends using `margin` and `span`. Look for `verified_mesh_pairs`. The bank check excludes support contacts and unrelated parts. Inspect these in section, especially on strongly concave outlines. E426 identifies a failed fit. Check the corner order first, then adjust the reported dimensions.

For JSON put `louvers` inside the matching `regions[]` entry. The object omits the region name and uses metres.

```json
{"louvers":{"count":3,"material":"black","span":[0.06,0.94],"corners":[0,2,3,4],
            "overlap":-0.27,"thickness":0.004,"drop":0.017,"rise":0.019,
            "camber":0.018,"crown":0.013,"sweep":0.005,"margin":0.004,"mounts":"paint"}}
```

## JSON and picking

Use the same argument names on the host part, alongside form. Use metres for lengths. This fragment shows the host and a rigid child.

```json
[
  {"id":"skin","source":"design/console:window","material":"body",
   "form":{"panel":{"rows":[[[-0.4,-0.2,0],[0.4,-0.2,0]],[[-0.4,0.2,0],[0.4,0.2,0]]],"back":[0,0,-0.006]}},
   "regions":[{"name":"port","outline":[[0.2,0.2],[0.8,0.2],[0.8,0.8],[0.2,0.8]],
               "depth":0.065,"thickness":0.003,"cover":"glass","floor":"rubber"}],
   "split":{"gap":[0.49,0.51],"name":"right"}},
  {"id":"dial","material":"body","form":{"cylinder":{"radius":0.024,"height":0.012}},
   "behind":{"cover":"port_cover","at":[0.5,0.5],"clearance":0.01}}
]
```

The optional part field `source` or `.source("design/console:window")` supplies an authoring identifier. A pick reports the local position, available surface and host coordinates, nearby controls and mask contributions. A pick on glass selects the glass. To inspect the material below it, isolate the floor under a fixed view. Try `./mw pick examples/corner.mesh 565 272 --view examples/views/corner.json lamp_floor`. This identifies segment 2 of the daylight path and the nearest outline segment. Without the last argument, the same pixel selects the cover. For bad input try `./mw check examples/failures/penetration.mesh` and remove its final offset to correct the error.
