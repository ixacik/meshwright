# Native construction

Start with [FieldStudio.mesh](../examples/FieldStudio.mesh). Change `lean` to turn a single branch with its leaf. Change `span` to resettle the seat. The source contains the entire model. The same compiler receives normal point lists, parts and [indexed](organic.md) cages from these calls. The JSON equivalent of a sheet is its indexed point and triangle arrays.

## Reusable recipes

Functions and single-line or assembly components accept trailing defaults. A default is an expression evaluated once in the surrounding scope at definition time. Use a function body for values that depend on earlier arguments. Positional arguments precede named ones. Samplers also accept omitted trailing arguments.

```mesh
asset Terrace:
    clay = material()
    fn bank(u,v,rise=7mm) = [100mm*u,rise*sin(180*u),-60mm*v]
    fn scale(x,k=2) = x*k
    fn positive(x) = x
    fn sum(total,x) = total+x
    widths = map(scale,filter(positive,[-1mm,1mm,2mm]))
    component tile(t=1mm) = sheet(grid_sample(bank,16,6),t).material(clay)
    deck = tile(t=fold(sum,widths,0))
```

`map(fn,items,args=[])`, `filter(fn,items,args=[])` and `fold(fn,items,initial,args=[])` visit at most 65,536 values in order. Supply the function's bare name first. Optional extra arguments follow the item in the function signature. Fold passes the running value before the item. Filter retains the original item for true or a positive number. Use `enumerate(items)` when the callback also needs an index.

## Surfaces and openings

`sheet(rows,thickness=0,wrap="",crease=...,subdivisions=0,keep=...)` takes rectangular XYZ samples with columns varying in U and rows varying in V. Supply a literal grid, `grid_sample`, `fair_grid`, `settle`, or a posed `skin`. All axes may vary. A rectangular cell uses the diagonal from its first point to its last.

* An open boundary needs positive thickness. Half the thickness goes on either side along area-weighted normals. The operator closes outer rims and the rims of holes. The default crease is 60° on a thickened sheet.
* For `wrap="u"`, include the matching last column. For `"v"`, include the matching last row. Use at least three intervals on each periodic axis. A collapsed end ring on a singly wrapped grid becomes a welded pole. Use `"uv"` for a torus. An already closed boundary encloses a solid and requires zero thickness.
* `keep` takes one number **per cell**. Positive keeps the cell. On a 3 × 3 cell grid, `keep=[[1,1,1],[1,0,1],[1,1,1]]` opens the centre. Disconnected islands or pinches fail indexed validation. This is cell trimming. The boundary follows the grid resolution.
* Limits are 150,000 sampled points, 100,000 cage vertices and 400,000 refined triangles. The compiler checks manifold edges and orientation. Inspect tight folds for contact and self-intersection. Offset checks are local.
* For a physical pattern on a shallow panel use `.uv("box")` and a material `tile=[width,height]` in metres. This fixes scale on the dominant projection plane. A steep fold can switch planes. A rest-space textile parametrization is a separate problem.

```mesh
asset Bearing:
    clay = material()
    fn torus(u,v,r=4mm):
        section = 25mm+r*cos(360*v)
        return [section*cos(360*u),r*sin(360*v),section*sin(360*u)]
    race = sheet(grid_sample(torus,48,16),wrap="uv").material(clay)
```

## Paths, frames and growth

* `catenary(start,end,length,segments=32,up=[0,1,0])` samples the constant-gravity equilibrium at equal analytic arc lengths including both ends. The polygonal line is slightly shorter than the mathematical curve. Length must cover the chord. Slack requires horizontal separation. Use at least two intervals.
* `spline3(points,steps=8,closed=false,tangents=...)` fits cubic Hermite spans with centred interior tangents. Supply one derivative per knot or both open end derivatives. A closed input omits the duplicate endpoint and the result includes it.
* `resample3(path,segments,start=0,end=1)` trims a polyline to a normalized arc-length interval and returns equal arc-distance samples including both ends. Each path operator emits at most 65,536 samples.
* `frames(path,up=[0,1,0],twist=0)` returns one `[origin,x,y,z]` frame per knot. +Z follows the tangent. The first +Y uses the projected up direction. Parallel transport distributes closure correction and total twist in degrees by arc length. Avoid reversals and choose an up direction away from the first tangent.
* `sprout(path,count,length,angle=50,pitch=137.508,phase=0,start=0.15,end=1,bend=0,growth=1,steps=6,up=[0,1,0])` returns paths rooted at equal arc distances in the interval. Angle tilts away from +Z. Phase rotates around +Z, then pitch advances per branch. Bend adds up to ±180° over the full arc. Growth in (0,1] exposes the initial fraction of that arc. Set start and end equal for a whorl. Use a second call on individual paths for further branching. Attach the roots to a parent sweep or merge shapes explicitly for a single solid.

## Posing and settling

`skin(rows,joints,weights,method="linear")` applies linear blend skinning to rows of XYZ samples. A single curve can use `skin([path],joints,weights)[0]`. Each joint is `[parent,pivot,angles]` with an optional fourth XYZ translation. Use −1 for a root, otherwise an earlier zero-based joint index. Intrinsic XYZ degrees rotate around the rest-space pivot before the parent transform. Supply one weight per joint as a single vector for the whole grid or a vector at each grid point. A sum below one leaves the remaining influence at rest. Negative weights or sums over one fail. Use up to 128 joints. Use `method="dual"` for dual quaternion blending around twists and bending joints. This can reduce local volume loss. Inspect inner folds on steep bends. This is a baked pose. No animation rig is exported.

`settle(rows,pins=[],floor=...,steps=64,passes=6,dt=1/120,gravity=[0,-9.81,0],damping=0.08,stretch=0.95,bend=0.15,supports=[],stitches=[],seam=0,collider=...,clearance=0,pressure=0,friction=0,max_strain=...)` returns the deformed mid-surface. Form the rest grid in metres before settling. The deterministic position solver integrates gravity, constrains structural, diagonal and two-step links, and projects free particles out of supports.

* Pin a rest point with `[column,row]` or add an XYZ target. Each spherical support is `[center,radius]`. Supply a horizontal floor height or pass the bare name of a signed-distance function as `collider`. Its three coordinates are in metres and the interior is negative. The solver projects along the numerical gradient. Use a true distance near contact. Leave at least half the finished thickness as clearance.
* `pressure` applies a signed acceleration in m/s² along the changing U × V normal. Its absolute value is limited to 100. `friction` removes a fraction in [0,1] of tangential velocity at contacts. Set `max_strain=0.05` to fail when any horizontal or vertical grid link ends more than 5% longer than its rest length.
* A stitch `[i,j,k,l]` joins two grid points with target separation `seam`. Stitch constraints preserve separate topology. For true edge welding see the wrapping rules above.
* Use 1–1,000 steps, 1–64 constraint passes, time steps up to 0.05 seconds and damping, stretch and bend in [0,1]. Work shares the file's 16,777,216 spatial query budget. Settling costs points × steps × passes × (1 + support count + field cost rounded up in groups of eight). Check tight folds for triangle crossings. Particle contacts omit self-collision and continuous collision detection.

## Stable populations

`scatter(rows,count,radius=0,seed=0,scale=[1,1],density=...,attempts=...)` samples the grid triangles by physical area. `density` is a grid of per-vertex acceptance probabilities in [0,1]. `scatter_box([low,high],count,radius=0,seed=0,scale=[1,1],attempts=...)` samples inside XYZ bounds.

Each row contains `[position,normal,size,uv,id]`. Surface normals follow U × V and UVs are normalized grid indices. Box rows use +Y and normalized XYZ. The exclusion radius of each point is radius × size, measured in 3D. A failed quota reports how many fit. Attempts default to 64 per requested sample, capped at one million. Up to 65,536 sites are supported. Each emitted part still counts against expansion and geometry budgets.

`rand(seed,index,channel=0)` returns an indexed draw in [0,1) from nonnegative integer arguments. Candidate IDs survive changes in the requested count and can drive independent random attributes. Density edits can affect which candidates pass spatial exclusion. Loop part names still use ordinal indices. Inspect actual geometry for collisions.

```mesh
asset Gravel:
    clay = material()
    fn ground(u,v) = [100mm*u,0,-80mm*v]
    for p,n,size,uv,id in scatter(grid_sample(ground,8,6),30,4mm,seed=32,scale=[0.6,1.3]):
        pebble = ellipsoid([4mm,2mm,3mm]*size).offset(p).rotate(y=360*rand(5,id)).material(clay)
```

## Coupled mechanical layout

`layout(points,pins=[],offsets=[],distances=[],bounds=[],tolerance=0.0000001,iterations=80,dof=...)` returns solved points in input order. Supply up to 24 initial 2D or 3D positions. Each rule references these points by zero-based index. Use up to 64 constraint groups.

* A pin is `[i,target]`. An offset `[i,j,vector]` constrains point j minus point i. Use `"*"` in a target or offset vector to leave an axis free. A distance `[i,j,length]` fixes separation. Zero makes the two points coincide.
* Append a positive weight between 0.000001 and 1000000 to a rule to prioritize its squared error. The solver requires every scalar residual to satisfy the absolute tolerance in metres. Failure reports the largest residuals and their rule indices. A local failure may reflect an unsuitable initial pose.
* Set `dof` to check the expected local degrees of freedom after solving (coordinate count minus numerical Jacobian rank). Singular poses can overestimate mobility. `bounds=[[i,low,high],...]` checks up to 64 coordinate envelopes on the result. These are postconditions. A violated bound stops the build.
* Use between one and 256 iterations. The dense damped least-squares solve is for small layouts. Edit the initial points to select a different linkage branch.

Here a port and its printed legend share a centreline. The port retains 2 mm or more of stock at the sides, 2 mm below its floor and a 0.2 mm insert clearance. Moving `portX` past 32 mm fails the wall check.

```mesh
asset Interface:
    alloy = material("#DFDFDF",0.4,0.65)
    resin = material("#252B34",0.5)
    portX = 12mm
    station = layout([[0,0],[0,9mm]],pins=[[0,[portX,0]]],
        offsets=[[0,1,[0,9mm]]],bounds=[[0,[-32mm,0],[32mm,0]]],dof=0)
    rail = box(80mm,7mm,30mm).material(alloy)
        .pocket("io",[12mm,6mm,0],5mm,at=station[0])
        .label("USB",2.4mm,color="#151515",offset=station[1],density=16000)
    insert = box(11.6mm,4.8mm,5.6mm).material(resin)
        .attach(rail.floor("io")).offset(y=0.2mm)
        .fit_in(rail,"io",gap=0.19mm,clearance=0.19mm)
    check(rail.mouth("io"),insert.top,tolerance=0.001mm)
```

## Hollow sections and fitted ends

One radius profile drives the outside, cavity, rounded rim, fill and both handle ends. Change `dia` to 70 mm to widen the entire assembly.

```mesh
asset Vessel:
    china = material()
    dia = 67mm
    wall = [[dia/2-11.5mm,0],[dia/2-5.5mm,15mm],[dia/2-2.5mm,25mm],[dia/2,49mm]]
    bowl = revolve_section(wall,4mm,rim=2mm).material(china)
    liquid = fill_section(wall,4mm,level=0.68,rim=2mm,clearance=0.15mm).material(china)
    ear = fitted_handle(wall,4mm,start=38mm,end=15mm,reach=18mm,
        section=[7mm,8mm],flare=1.5mm,embed=1mm).material(china)
```

All three constructors use the same local Y axis. Keep the profile, thickness and rim arguments identical and transform the enclosing component when placing it. Each call creates a separate closed solid. Values use ordinary .mesh lengths.

- `exterior` is an ascending list of 2 to 160 `[radius,y]` pairs. The radius is linearly interpolated in height. `thickness` is radial. Use a denser profile on curved sections. The wall returns along the interior with an integral bottom and welded 360° rings.
- `rim` defaults to half the thickness. Two quarter circles replace the top strip of this height. Smaller radii leave a flat band. Use zero for a square lip. The final Y is the height of the top of the rim. The outer rim starts at the interpolated radius one rim radius below the top. Add a station at that height to specify the exact diameter. `base` on vessel and fill is the vertical floor thickness and defaults to the wall thickness.
- `fill_section` takes a level greater than 0 and at most 1, expressed as a fraction of the interval from the floor to the start of the lip. The flat-topped fill follows interior stations with a positive radial and bottom `clearance` of 0.05 mm by default. Keep `sides` identical for the bowl and liquid so facets line up.
- `fitted_handle` places the upper `start` and lower `end` on +X at the given heights. `reach` is the distance from the largest input radius to the outermost centreline of the return bend. The oval `section` holds the full width along Z and full height at the roots. Each end grows by `flare` on each side, defaulting to one fifth of the height. An embedded skirt extends into the wall by `embed`, defaulting to one quarter of the thickness. Decreasing the embed leaves the exposed radius unchanged.
- The handle samples the host radius around each root footprint and turns through a quarter-round transition. A conservative check requires the X coordinate of the closed handle to stay beyond the inner radius at each height. It may reject wide ends that would clear at their actual Z coordinate. The solids overlap at the roots. There is no Boolean union or guaranteed G2 join. Check both ends independently, especially with few sides, tight profiles or additional modifiers.

Use `ear.start` and `ear.end` for the two contact centres, including as regional review anchors. They lie on the ideal exterior at the given heights. Each points out of the tube along local −X. They follow component transforms and wall changes. A coordinate marks the intended attachment. Check the actual triangles for contact at each end.

The handle carries its centreline through the optional `route` field of `indexed`. In .mesh or JSON, supply 2 to 65,536 local XYZ positions with distinct consecutive points. The first and last positions define the two anchors and the adjacent chords supply their directions. Route metadata leaves the cage geometry unchanged. Avoid adding arbitrary routes to surfaces without a meaningful centreline.

## A seeded population inside a vessel

```mesh
asset VesselSites:
    m = material()
    wall = [[15mm,0],[17mm,12mm],[31mm,22mm],[26mm,31mm],[33mm,49mm]]
    bowl = revolve_section(wall,4mm,sides=16).material(m)
    for p,rot,size,id in scatter_vessel(wall,4mm,48,3mm,seed=12,level=0.85,
        clearance=0.2mm,scale=[0.8,1.2],sides=16):
        bead = box(2mm*size,4mm*size,4mm*size).pivot(y=2mm*size).offset(p).rotate(rot).material(m)
```

`scatter_vessel(exterior,thickness,count,radius,seed=0,level=1,clearance=0.05mm,scale=[1,1],base=...,rim=...,sides=64,attempts=...)` returns `[position,rotationXYZ,size,candidateID]` per site. Position uses vessel-local coordinates, angles are in degrees and the candidate ID drives additional `rand` calls. Increasing only the count keeps the previously accepted positions, sizes and rotations.

Match the vessel's exterior, thickness, base, rim and side count. Supply the positive bounding sphere radius of a single unscaled item about its placement pivot. The 2 × 4 × 4 mm box above has a 3 mm half-diagonal. Boxes and ellipsoids have a bottom origin, so use `.pivot` to place the centre at the sampled position before rotating. Apply the returned scale to every dimension. The sampler reserves the scaled radius and clearance above the floor, below the level and inside the polygonal wall. It checks distances to sloping meridian segments, including narrow shoulders. Each pair of centres must clear the sum of the scaled radii plus the requested gap.

The default limit is 64 attempts per item, capped at one million, with at most 65,536 returned sites under the shared query budget. An overfull request fails with the number placed. Random placement can leave gaps and floating objects. It models neither gravity nor contact mechanics. Add separate checks for obstacles, deformed hosts or geometry extending outside its declared sphere.

## Independent silhouette guides

```mesh
asset Housing:
    paint = material()
    body = guided_loft(front=[[0,50mm],[141mm,55mm],[200mm,60mm]],rear=[[0,-40mm],[200mm,-40mm]],
        left=[[0,-60mm],[100mm,-70mm],[200mm,-60mm]],right=[[0,60mm],[200mm,60mm]],
        corner=[[0,8mm],[200mm,10mm]]).material(paint)
```

Each guide is an ascending list of 2 to 128 `[y,coordinate]` pairs. Front and rear control maximum and minimum Z. Left and right control minimum and maximum X. The guides share first and last heights and can have different intermediate stations. `corner` is a positive radius or a fifth guide of `[y,radius]` pairs. Keep it below both half-spans at every sampled height.

The compiler samples the union of the guide heights. By default, `continuity="G2"` evaluates natural cubic guides at six steps per interval. This describes the mathematical guide curves. The final surface uses sampled rounded rectangles and planar caps. Raise `steps` for fast-changing profiles or use `continuity="G0"` for linear interpolation with one step per interval. `steps` accepts 1 through 64.

These four constructors lower to the existing JSON `form.indexed` representation with points, triangles and a 50° crease. The indexed compiler checks connectivity, manifold edges and winding. Use `no_self_intersections` to check for crossings. `sides` sets the number of vertices per ring, a multiple of four from 12 to 256. Defaults are 32 on handles and 64 elsewhere. Keep each solid within 100,000 vertices.
