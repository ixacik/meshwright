# Implicit surfaces

One field describes one continuous boundary, including the transitions between features. Use positive values outside, negative inside. Meshwright extracts the zero surface once. To keep separate physical pieces, such as a cornea under a lid, put each piece in its own part.

```mesh
asset Hook:
    clay = material()
    root = 6mm
    terminal = 1mm
    spine = [[14mm,0,0,7mm],[33mm,0,0,6mm],[39mm,17mm,0,5mm],
             [32mm,29mm,0,4mm],[16mm,29mm,0,3mm]]
    fn joint(y) = root*smoothstep(16mm,9mm,y)
    fn skin(x,y,z):
        body = egg(x,y,z,22mm,22mm,22mm)
        branch = tube(x,y,z,spine)-terminal*smoothstep(12mm,27mm,y)
        return smin(body,branch,joint(y))
    hook = implicit(skin,[-30mm,-30mm,-30mm],[51mm,41mm,30mm],56,
                    refine=[[15mm,20mm,-5mm,38mm,35mm,5mm,0.8mm]]).material(clay)
```

Here `root` changes the transition at the base. The smooth union becomes an exact minimum by Y = 16 mm. The independent `terminal` control changes the far end of the hook. Keep enough room between surfaces for positive samples in the gap.

## Sampling and inspection

`implicit(fn, lo, hi, resolution, refine=...)` uses local XYZ coordinates in metres. Length suffixes work as usual. The resolution counts cells along the longest side, with 8–768 allowed. The default is twice the segment count, clamped to 40–160. Leave two exterior samples on every side. A clipped or empty result fails the build.

Each optional refinement box is `[x0,y0,z0,x1,y1,z1,pitch]`. In the projected interval on each axis, split cells to the requested maximum pitch. Adjacent intervals gradually return to base spacing. These shared planes extend through the whole model. Widely separated refinements can multiply the work. For exact control, use `implicit(fn,axes=[xs,ys,zs])` alone with three increasing arrays of 4–1025 coordinates. Explicit axes are retained at every LOD.

The extractor handles disconnected contour loops and ambiguous faces, then smooths in world units and projects toward the zero set using the local gradient. A projection that would invert a triangle is rejected. Closed topology alone does not establish that a thin feature survived sampling. Check component count, holes and contact in multiple views. Increase density where a gap or wall has fewer than three samples across it. Limits include 32 refinement boxes, 32 million lattice points, 1.4 million surface vertices and 16 billion weighted sampling operations. The combined projection and sampling limit is 24 billion.

A pick on an unmodified field reports `design.field` with local position, field value, contributing function and local names, tube station pairs, active blend widths and scalar sensitivities. The .mesh trace adds source lines and prioritizes active controls in `design.authored.controls`. Sensitivity estimates the change in field value at a fixed point per unit input change. It can vanish at an extremum or jump at a hard switch. Use a probe to verify how an actual surface moves. Post-extraction modifiers can break the mapping and are flagged.

## Scalar functions

The compiler reuses `fn` declarations, including local assignments and compound assignments. The entry function receives three scalar coordinates in order. Call other user functions with positional or named arguments, including optional trailing defaults. Expressions use numeric literals, scalar module controls, parentheses and ordinary arithmetic. Global station tables can be generated with existing samplers. A field uses a bounded scalar subset of the expression language. It cannot call a component, read the current mesh or run host code.

| Function | Meaning |
| --- | --- |
| `egg(x,y,z,rx,ry,rz)` | Origin-centred ellipsoid with positive radii. Approximate signed distance, exact zero set. |
| `box(x,y,z,rx,ry,rz)` | Box distance with positive half-extents. Subtract a radius to round the outside. |
| `length(x,y,z)` | Euclidean length. Subtract a radius for a sphere. |
| `tube(x,y,z,stations)` | Minimum distance to a path of 2–256 `[x,y,z,r]` stations. Tangent conical sections with spherical caps. Each segment must exceed its radius change. |
| `smin(a,b,k)`, `smax(a,b,k)` | Smooth union and intersection. Use `smax(a,-b,k)` to cut. A nonnegative width can vary spatially. Zero gives hard CSG. |
| `sin cos tan asin acos atan atan2` | Angles in degrees, `atan2(y,x)`. |
| `abs sqrt exp log tanh floor ceil round sign fract` | Scalar operations. Log is natural and `fract(x)=x-floor(x)`. |
| `min max pow clamp mix` | Min/max accept two or more operands. Use `pow(x,p)`, `clamp(x,lo,hi)` or `mix(a,b,t)`. |
| `smoothstep(lo,hi,x)`, `gauss(x,center,width)` | Cubic step with distinct, optionally reversed edges. Gaussian is `exp(-((x-center)/width)^2)` with positive width. |
| `noise(x,y,z)` | Continuous deterministic value noise in [−1,1] with integer lattice sites. |

For a mirrored pair, use `abs(x)-spacing` as a local X coordinate. To adjust just one side, mix controls by `smoothstep(-1mm,1mm,x)`. For a relaxed eye, cut the intersection of a socket and a curved aperture from the head with `smax(head,-max(socket,aperture),width)`. The upper and lower boundaries can be independent functions of position. This leaves real lid material over a separate insert.

## Reusable operators

Include [components/implicit.mesh](../examples/components/implicit.mesh) from a model in the examples folder. The source definitions show how to author additional operators. For an insert of radius 11 mm, provide coordinates relative to the centre with Z pointing out of the host.

```mesh
    include "components/implicit.mesh"
    fn cover(host,x,y,z):
        insert = length(x,y,z)-11mm
        mouth = aperture(x,y,8mm,5mm,4mm)
        return drape(host,insert,mouth,z,2mm,0.3mm,0.8mm)
```

`aperture(u,v,half_width,top,bottom,tilt=0,skew=0)` uses positive half-heights, slope and a fractional horizontal taper with magnitude below one. `drape(host,insert,opening,depth,thickness,clearance=0,softness=0)` extends the host skin, seats the insert and opens only the front. Allow several cells across the thickness. A disconnected insert cannot establish a connection to a distant host.

The same module includes `falloff` for an ellipsoidal brush, `inflate`, `pull`, `pinch`, `crease`, `flatten`, `shell`, `toroid`, planar rotation and axis repetition. Apply `pull` or `pinch` to an input coordinate. Apply `inflate` to a signed distance. Apply `shell` after unioning the solids to hollow out one continuous interior.

## JSON

An implicit form accepts the same domain and a `program` object containing `code`. Instructions store their output in order, starting at register 0. The final output is the field value. Each operand in `args` must reference an earlier register. The compiler allows 2048 registers and 4096 total tube segments. Rust validates every program at load time and never reparses expressions per sample.

```json
{"implicit":{"lo":[-1,-1,-1],"hi":[1,1,1],"resolution":32,
  "program":{"code":[{"op":"x"},{"op":"y"},{"op":"z"},
    {"op":"length","args":[0,1,2]},
    {"op":"constant","value":0.65,"name":"radius"},
    {"op":"sub","args":[3,4],"name":"sphere"}]}}}
```

Operations match the function names above, with binary `min` and `max`. Arithmetic uses `add sub mul div neg`. `label` passes through its one input. An optional `name` annotates a result for picks. `tube` receives three coordinate registers and a `path` array of stations. Only `constant` accepts `value`. For named constants, `handles` reports editable JSON pointers. In this example the radius lives at `/parts/0/form/implicit/program/code/4/value`.
