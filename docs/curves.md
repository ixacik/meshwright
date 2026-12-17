# Draw a profile once

For spatial paths use [spline3, resample3, catenary and frames](construction.md#paths-frames-and-growth). Pass a sampled XYZ grid to [sheet](construction.md#surfaces-and-openings) for arbitrary thickened surfaces, welded poles, or two periodic axes.

Use a `fn` to return a value. The following example makes three buttons from a common corner radius and varies each button's width. Editing the corner radius keeps corresponding control points aligned between both loft sections.

```python
asset Buttons:
    rubber = material("#202124", 0.62)
    radius = 3mm
    fn cap(w,d) = rounded_rect(w,d,radius,steps=4)
    fn section(h,w) = [h,cap(w,12mm)]
    component button(w) = profile_loft([section(0,w),section(2mm,w-1mm)],smooth=false).material(rubber)
    for i in range(3):
        part = button(18mm+i*1mm).offset(x=i*20mm)
```

A function body can be one expression or an indented block ending in `return`. Define functions at module scope and pass every parameter, using positional or named arguments. Functions can return numbers, strings and arrays, including nested sections and paths. For a solid or assembly use a [component](composition.md). Arguments shadow global names inside the function. Calls can nest up to 16 levels. A parse allows 2,097,152 evaluated user function calls and 8,388,608 local and returned values counting array entries. The sampler reuses repeated scalar evaluations and decoded station columns within a run.

## Sculpt a closed surface from a function

Keep a few dimensions and a displacement formula in the file. The compiler samples each horizontal ring around U, joins the rows along V and closes both caps. This example keeps the waist and the position of each fold editable.

```python
asset Pleats:
    copper = material("#689C90",0.58,0.12)
    depth = 14mm
    fn relief(x,y):
        t = [x,y]
        return depth*gauss(t,[0.25,0.5],[0.2,0.1])
    fn pleat(u,v,w):
        a = 360*u
        r = w
        r += relief(sin(a),v)
        r += 5mm*cos(4*a+v*60)
        return [r*cos(a), v, -r*sin(a)]
    robe = parametric(pleat,64,16,args=[1],lod_error=[6mm,30mm]).material(copper)
```

- A block `fn` accepts up to 256 assignments followed by one `return`. Each call has its own locals, which can shadow globals. Use `+=`, `-=`, `*=` and `/=` on an existing local or parameter. These blocks work in all samplers. A failing expression reports the function and local line. Fixed-grid surfaces evaluate independent rings in parallel.
- `gauss(x,center,width)` gives `exp(-pow((x-center)/width,2))` for scalar inputs. Pass vectors of 2–4 components for an elliptical falloff. Squared distances add across axes. Widths must be positive. Use one width for all axes or one per coordinate.
- `parametric(f,u=16,v=8,tolerance=...,turn=45deg,lod_error=...,args=[],wrap="u")` calls `f(u,v,...)` returning XYZ. Extra arguments follow u and v. Interval counts span [0,1]. Alternatively, pass strictly increasing parameter lists in your own units, such as `[0,90,180,270,360]` for U and `[0,25mm,1m]` for V. U endpoints must coincide to within one part per billion of the ring span or 1 nanometre, whichever is larger. Each ring must be simple with constant Y, and Y must increase with V. Use `panel(grid_sample(...),back)` for open surfaces.
- Omit `tolerance` for an exact grid, or specify a chord tolerance to use [adaptive sampling](adaptive.md). Seed narrow features and periodic waves explicitly. The final grid must have 3–256 intervals around the ring and 2–128 rows. For example, `parametric(pleat,16,8,tolerance=2mm,args=[1])` adapts both directions. An adaptive probe consumes the same function budget as a regular sample.
- The result is a [polygon loft](profiles.md) with `smooth=false`. JSON uses `profile_loft` with `sections=[[height,[[x,z],...]],...]` and omits the repeated closing vertex. Use `lod_error=[6mm,30mm]` to reduce the sampled surface at levels 1 and 2. A three-element list also specifies level 0. The optional error is measured against sampled vertices before modifiers.
- `pick` reports `design.parametric.vertices` as three original [u,v] function inputs and `interpolated` as the hit location interpolated inside that triangle. These are independent of texture UVs. Coordinates require a wall triangle whose three original samples survive, including at a reduced LOD. Caps and modified triangles can lack this mapping.

## Arcs, corners and curves

A point is `[x,z]` in a horizontal profile and `[u,v]` in a mask. These expressions produce plain 2D point arrays. Use the same functions wherever the JSON input would accept a list of pairs.

```python
asset Badge:
    steel = material("#A3A6A9",0.31,0.82)
    half = path([0,-6mm], arc([8mm,-2mm],4mm,-90,0),
                [12mm,2mm], bezier([[12mm,2mm],[12mm,6mm],[0,6mm]],steps=10))
    outline = mirror2(half,"x",join=true)
    face = offset2(outline,-0.2mm)
    badge = profile_loft([[0,outline],[2mm,outline],[2.2mm,face]],smooth=false).material(steel)
```

| Expression | Result |
| --- | --- |
| `line(a,b)` | Two endpoints. |
| `path(a,b,...)` | Concatenates points and paths, connecting separated endpoints with a straight segment. |
| `arc(center,radius,start,end,steps=8)` | Angles in degrees. Zero points along +X and 90 points along +Z. End angles below the start reverse travel. Use a sweep of 360 degrees for a circle. |
| `rounded_rect(width,depth,radius,steps=8,center=[0,0])` | Full spans. Radius zero gives square corners. For a capsule use a radius of half the shorter span. |
| `bezier(points,steps=8)` | Three control points for a quadratic or four for a cubic, including endpoints. |
| `spline2(points,steps=8,closed=false,tangents=...)` | Cubic spans interpolating a list of knots. Specify a vector per knot to constrain direction and reach. |
| `transform2(points,scale=1,rotate=0,offset=[0,0])` | Scale about the origin using a scalar or pair, then rotate in degrees, then translate. |
| `mirror2(points,axis,join=false)` | Negate the specified coordinate. Use `"x"` for left/right, `"z"` or `"y"` for the second coordinate. With `join=true` append the reversed mirror to the original. |
| `reverse2(points)` | Reverse point order. |
| `offset2(points,distance)` | Offset closed polygon edges with miter joins. Positive grows and negative shrinks, in either winding. Reduce distance if edges collapse. This operation preserves point correspondence, rejects self-intersections and requires a simple 3–256 point polygon. |
| `svg_path(data,scale=1,steps=8)` | Sample one SVG path data string. Multiply coordinates by scale. |

For a different radius or step count on each corner, pass a list in order **(+X,−Z), (+X,+Z), (−X,+Z), (−X,−Z)**. For example, the following display has larger corners along its top edge.

```python
    display = rounded_rect(345.6mm,223.4mm,[9.72mm,0.38mm,0.38mm,9.72mm],[14,3,3,14])
```

All path expressions merge consecutive identical points at mesh precision and omit a repeated closing point. A full circle has one vertex per step. A standalone partial arc includes both endpoints. The expression limit is 4,096 sampled points. Consumers have their own limits, including [profile_loft](profiles.md) at 256 points and convex `extrude` at 128.

### Smooth transitions

A spline uses a shared tangent at each knot. By default the interior tangent is half the vector between its neighbors, as in a uniform Catmull–Rom curve. For an open path the end tangents follow the adjacent segments. Supply `tangents=[first,last]` to set just the ends, or one vector per knot to control every transition. Tangents are derivatives per span in the same units as the points. Dividing by three gives the corresponding Bézier handle length. A closed path wraps around to the first knot.

```python
    brow = spline2([[0,0],[22mm,-3mm],[38mm,1mm],[50mm,2mm]],
                   tangents=[[14mm,0],[10mm,0]],tolerance=0.1mm)
```

Name segments by assigning them to variables. For instance `return_path = reverse2(brow)` runs along the same points in reverse order.

### Choosing detail

For arcs, rounded rectangles, Béziers, splines and SVG curves, use either a fixed number of steps per curved segment or a positive `tolerance` for maximum chord error in the curve's coordinates. For example, `arc([0,0],25mm,0,180,tolerance=0.02mm)` automatically increases detail as the radius grows. A later `transform2` also scales the error. Fixed steps make it easier to match corresponding points across loft stations. Sampling happens during parsing and stays fixed across LODs.

### SVG path data

Copy the `d` attribute of one contour. Absolute and relative M, L, H, V, C, S, Q, T, A and Z commands are supported. Supply each contour separately, including holes. Apply any SVG transforms explicitly with `transform2`. External SVG files and XML are never loaded. By default SVG +Y maps to profile +Z.

```python
    logo = svg_path("M0 0 H10 V6 Q5 8 0 6 Z",scale=1mm,tolerance=0.02mm)
    mark = transform2(logo,offset=[-5mm,-3mm])
```

Use a scale of `0.01` to put coordinates from a 100 × 100 view box into a unit mask.

## Scalar expressions

Use `sin(angle)`, `cos(angle)`, `tan(angle)` and `atan2(y,x)` in degrees. Also available are `abs(value)`, `sqrt(value)`, `min(a,b)`, `max(a,b)` and `clamp(value,lo,hi)`. Numbers follow the usual Meshwright length conventions. For example `12mm*cos(60deg)` evaluates to 0.006 metres.

## Trim outlines before extrusion

Use `subtract2(a,b)` for the portion of A outside B, `intersect2(a,b)` for the common area, and `union2(a,b)` to combine both. Inputs are two simple polygons of 3–256 points each. Either winding works. Curves have already been sampled when the cut runs. The result is a list of loops, which can be empty, disconnected or contain holes.

```python
asset Slot:
    metal = material("#9D9EA2",0.35,0.68)
    outline = rounded_rect(96mm,24mm,3mm)
    cutter = rounded_rect(12mm,16mm,2mm,center=[0,10mm])
    loops = subtract2(outline,cutter)
    rail = plate(loops[0],3mm,bevel=0.12mm).material(metal)
```

Loops are sorted by descending signed area. Outer boundaries have positive area and holes have negative area in the 2D coordinate plane. Use `for contour in loops:` to process separated pieces. For a hole wholly inside the outer contour, supply the second loop as a [plate cut](plate.md), for example `plate(loops[0],3mm,[[[0,0],loops[1],0,0]])`. This avoids filling the hole with another solid. A cut that creates a point-only connection is rejected. Move or resize the cutter to leave a finite gap or overlap.

## Sample a design function

This panel uses three measured stations to control half-width and height independently. Change the shoulder width once and every section updates. Increase the two sampling counts to inspect the same design more closely.

```python
asset CrownPanel:
    paint = material("#D8DCE2",0.24,0.28)
    shoulder = 230mm
    sections = [[0,190mm,24mm],[0.55,shoulder,40mm],[1,200mm,38mm]]
    fn section(u,v,lift) = [(2*u-1)*pchip(sections,v),pchip(sections,v,2)+lift*4*u*(1-u),-600mm*v]
    cage = grid_sample(section,12,16,14mm)
    skin = patch(cage,[0,-3mm,0],resolution=[72,96]).material(paint)
```

All functions below take positional arguments. Use a bare user-defined function name as the first argument of a sampler or numerical solver. Any extra arguments follow the required controls and pass through unchanged to each evaluation. The language evaluates these expressions in Rust and gives the compiler ordinary scalar values and nested arrays. In JSON, set the same patch's `rows` to the evaluated grid of XYZ points in metres. The schema for these values is unchanged.

| Expression | Result |
| --- | --- |
| `sample(f,a,b,n,...)` | Evaluate `f(t,...)` over n equal intervals, including both ends. Use `sample(f,0,len(rows)-1,len(rows)-1,rows)` to map over integer row indices. |
| `path_sample(f,a,b,n,...)` | The same sequence with the last point omitted. Use `path_sample(rim,0,360,64,radius)` for a closed profile. |
| `grid_sample(f,nu,nv,...)` | Evaluate `f(u,v,...)` on the unit square. Each of nv+1 rows has nu+1 points. U increases across each row. |
| `interp(rows,x,column)` | Piecewise linear station table. Each row begins with a strictly increasing station. Choose a zero-based value column, default 1. Outside the table use the nearest endpoint. |
| `pchip(rows,x,column)` | Same input with shape-preserving cubic Hermite interpolation. Flat stretches stay flat. Use for roof rails or outlines that should stay monotonic. |
| `derivative(f,x,h,...)` | Centred finite difference of a scalar or vector at x with positive step h. Supply a function defined at x−h and x+h. |
| `surface_normal(f,u,v,h,...)` | Unit cross product of U and V secants of an XYZ function. The sample interval clips to the unit square at boundaries. Reverse a parameter to reverse orientation. |
| `solve_root(f,lo,hi,...)` | Bisect a continuous scalar residual bracketed by opposite signs or a zero endpoint. For `fn gap(x,target) = x*x-target`, `solve_root(gap,0,2,2)` returns √2. Fails if the bracket is invalid or the residual does not converge in 80 iterations. |

Each sampled axis allows 1 through 65,535 intervals, with up to 150,000 points in a grid. Station tables take 2 through 4,096 rows. The target geometry can have tighter limits. For example, a patch cage has at most 128 points per axis. Use coarse design stations to drive a resampled patch or pass dense points directly to `panel`.

## Vector, path and surface queries

- Arithmetic on numbers extends componentwise to vectors with 2–4 components. A scalar on either side broadcasts to every component. Index an expression directly, e.g. `section(0.5,0.2,0)[1]`. Use `mix(a,b,t)` for linear interpolation, `smoothstep(lo,hi,x)` for cubic easing including descending intervals, and `pow(x,y)`, `exp(x)`, `sign(x)`, `floor(x)`, `ceil(x)` or `round(x)` for scalar shaping.
- Use `dot(a,b)`, `distance(a,b)`, `length(a)` and `normalize(a)` with 2D or 3D vectors. Use `cross(a,b)` in 3D. `matmul(A,B)` multiplies a row-major matrix by a column vector or another matrix. Each dimension must be 2–4.
- For an open polyline of 2–65,536 points in 2D or 3D, `arc_length(path)` sums chord lengths, `arc_point(path,t)` locates fraction t in [0,1] of that length, and `project_path(path,p)` finds the closest point. Append the starting point to include a closing edge.
- `project_plane(p,origin,normal)` projects orthogonally. `intersect_plane(p,direction,origin,normal)` intersects the infinite line through p with a plane. Both return XYZ. Parallel lines and zero normals produce errors.
- `project_grid(rows,p)` returns the closest surface point. `intersect_grid(rows,p,direction)` traces a forward ray to its first hit. Both return `[xyz,[u,v],distance]` on a rectangular untrimmed grid. Each query visits every cell, using its top-left to bottom-right diagonal. Path and grid searches share a budget of 16,777,216 visited points per parse. Keep the grid modest for repeated queries. The answer describes the input triangles before later sculpting, cuts or LOD reduction. Inspect the final export to verify fitted parts.

For curved spans with a physical chord tolerance use [adaptive sampling](adaptive.md).

## Joining sampled sheets

- `grid_at(rows,u,v)` evaluates a named rectangular XYZ array by bilinear interpolation. Coordinates in [0,1] address column and row indices. `grid_normal(rows,u,v)` uses the normalized cross product of those two derivatives. A singular query fails.
- `reflect_grid(half)` extends each row from X=0 to its mirror image, keeping one centre sample. `cat(a,b,...)`, `flip(a)` and `slice(a,lo,hi)` concatenate arrays, reverse order and take a half-open range. Join adjacent sheets with `cat(a,slice(b,1,len(b)))` when their end rows coincide.
- `min_value(a)` and `max_value(a)` reduce scalar samples. `slope_integral(table,start,end)` integrates a named table of increasing [station,slope] pairs using exact linear spans. A monotone slope sequence keeps one curvature sign. See `examples/rs992/glazing.mesh`.
- For adaptive curve and surface sampling read [adaptive.md](adaptive.md). Live workers cache the last successful numerical evaluation by arguments, referenced values and reachable function definitions. Blade bank edits on unchanged panels reuse the cut shell and recheck blade fit.
