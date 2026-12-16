# Subdivide curved spans by error

Use a chord tolerance in model units and a maximum turn in degrees. Curved runs gain vertices while straight spans keep their endpoints.

```python
asset Canopy:
    white = material("#FCFCFD",0.3)
    fn canopy(u,v,w) = [(u-0.5)*w,42mm*sin(180*u),-300mm*v]
    rows = fair_grid(canopy,[0,0.5,1],1,0.05mm,3deg,240mm)
    skin = panel(rows,[0,-2mm,0]).material(white)
```

The example keeps the centreline at U = 0.5 and uses just two rows along the straight V direction. Change width without manually choosing a section count.

- `fair_sample(f,seed,tolerance,turn,...)` evaluates a function returning XY or XYZ. A quarter circle can use `fn quarter(t,r) = [r*cos(t),r*sin(t)]` and `fair_sample(quarter,[0,90],0.05mm,3deg,50mm)`. Both ends remain. For a closed 2D loop wrap the result in `path(...)` to remove a duplicate end.
- `fair_grid(f,u_seed,v_seed,tolerance,turn,...)` takes an XYZ function. Each optional argument after the angle is passed unchanged to every call. The grid preserves complete rows and columns. Use the evaluated array as `panel.rows` in JSON.
- Each seed is either 1–4096 equal intervals over [0,1] or 2–4097 strictly increasing knots in the function's parameter units. Every seed knot survives. Place one at each intentional corner and join. Hard shading edges still require the appropriate part boundaries or shading settings.

Each span is probed at 25%, 50% and 75%. Refinement bisects spans when the distance to the chord exceeds the tolerance or the total absolute change in direction across the four chords exceeds three quarters of the requested turn. This estimates the full turn for a circular arc. For surfaces the solver also checks the cell centre, the two triangle centroids and the angle across the panel diagonal. These are sampled tests. Seed short features or repeated waves explicitly to prevent aliasing. Independently refined grids can have different knot counts. Use a single shared grid for mating features or explicit matching samples for a loft.

Adaptive sampling stops with a diagnostic if it needs more than 20 subdivision passes, 65,536 curve points, 150,000 grid points or 800,000 distinct probes. The function limits in [curves](curves.md) also apply. Inspect exported detail levels when applying subsequent relaxation, trimming or simplification.

## Reuse the same stations

`fair_knots` accepts the same arguments as `fair_sample` and returns the refined parameter list. `fair_grid_knots` mirrors `fair_grid` and returns `[u_list,v_list]`. Adaptive rows have nonuniform parameter spacing. A downstream grid lookup or trim uses fractional sample indices, so a design parameter need not equal its grid coordinate.

For a loft, refine the section with the tightest bends first. Reuse those parameters on the other sections to keep vertex correspondence. If different sections need local detail, pass the previous parameter list as the next section's seed to retain all earlier stations before evaluating the final sections.

```python
    fn rim(t,r) = [r*cos(t),r*sin(t)]
    angles = fair_knots(rim,[0,90,180,270,360],0.05mm,4deg,55mm)
    fn vertex(i,r) = rim(angles[i],r)
    fn band(r) = path_sample(vertex,0,len(angles)-1,len(angles)-1,r)
    bezel = profile_loft([[0,band(55mm)],[8mm,band(48mm)]]).material(white)
```
