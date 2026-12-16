# Through-openings

For a wheel arch, use [a returned patch boundary](regions.md#open-boundary) to derive the lip, liner and back wall from one curve. For a removable panel or recessed lamp, see [extract_region and region](regions.md). The through-opening below leaves a clear passage.

Cut a vent into a sculpted patch or a sampled panel. Both surfaces follow the recessed lip. A strip of faces connects the two rims, leaving the center open. The shape stays a closed solid and exports as a single mesh.

```text
asset Intake:
    paint = material("#C72C1C",0.24,0.45)
    skin = patch([
        [[-600mm,0,500mm],[0,30mm,580mm],[600mm,0,500mm]],
        [[-680mm,60mm,-500mm],[0,90mm,-500mm],[680mm,60mm,-500mm]]
    ], [0,-8mm,0])
        .opening([0.3,0.5],[0.2,0.38],depth=35mm,transition=0.04,radius=0.025,taper=0.25,mirror=true,lip_radius=2mm)
        .material(paint)
```

The same operation is available as `.intake(...)`. For JSON, add an `openings` array to the `patch` or `panel` form.

```json
{"openings":[{"center":[0.3,0.5],"size":[0.2,0.38],"depth":0.035,"transition":0.04,"radius":0.025,"taper":0.25,"mirror":true,"lip_radius":0.002}]}
```

## Dimensions

Use the normalized grid coordinates of the parent surface, independent of the texture mapping. The first point of the first row is [0,0]. Increasing u goes across a row and increasing v goes down the rows. Depth and lip_radius are physical lengths. Curvature and uneven grid spacing can stretch a circular cut into an oval.

| Field | Meaning |
| --- | --- |
| center | Center of the bounding rectangle in [u,v] |
| size | Full width and length of the aperture in grid coordinates |
| depth | Distance along the normalized back vector. Defaults to zero |
| transition | Width of the band outside the aperture in grid coordinates. Specify a positive width for any positive depth. Displacement follows a quintic smoothstep with zero first and second derivatives at both ends |
| radius | Circular corner fillet in grid coordinates. Use half the smaller size component on a rectangle to get a slot or circle |
| taper | Fraction of the width removed from the low-v end when positive, or the high-v end when negative. Range −0.8 to 0.8 |
| mirror | Set true to add a second cut across u = 0.5 |
| lip_radius | Physical radius of the rolled edge on both sides of the through-hole. Defaults to zero for a sharp edge |

A rolled edge follows a quarter-circle in a section perpendicular to the wall, measured along the back vector and into the aperture. It preserves the authored cut outline at the skin. A 2 mm radius narrows the clear passage by 4 mm between parallel walls. Use less than half the shell thickness and keep the radius small enough for the inner contour to stay open.

The compiler cuts after sculpting. It samples the perimeter independently at each level of detail, refines the transition collar and gives each inner wall a separate UV chart. The projected thickness along the back vector stays constant up to the rolled edge.

Keep the bounding rectangles expanded by their transition widths strictly inside the surface and separate from one another. Each form allows up to 64 opening entries, with up to 150,000 sampled front vertices including trim. For sampled panels, omit adaptive tolerance when cutting openings. For a recessed solid floor, use a patch `.inset(...)` instead.
