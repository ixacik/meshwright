# Smooth unions, cuts and remeshing

Use `blend` when the shape of the joint matters. It samples signed distances to the actual closed solids, combines the fields, and reconstructs a new closed surface. The source parts are consumed. One material covers the result. In [the alloy benchmark](../examples/alloy.mesh), the hub, ten twisting spokes and rim become one casting. The barrel, trim and bolts keep their own materials.

```text
asset Casting:
    bronze = material("#BA956D", 0.27, 0.8)
    hub = cylinder(80mm,60mm).material(bronze)
    spokes = box(160mm,50mm,50mm).material(bronze).radial(5,140mm)
    rim = ring(190mm,240mm,60mm).material(bronze)
    cast = blend([hub,spokes,rim],radius=12mm,resolution=128).material(bronze)
```

Use a radial base name for every copy or quote a particular instance such as `"spokes[2]"`. The inputs are sampled in world space. Keep the casting transform at the identity to preserve their placement. Offsetting or rotating the casting transforms the reconstructed geometry. For one local join use `.blend_into(other,radius,resolution)` on a part. Give the expression its own material.

## Organic shapes

`sdf` accepts spheres as `[x,y,z,r]` and capsules as `[x,y,z,x2,y2,z2,r]`. Combine a few overlapping volumes to draw a silhouette without authoring cross-sections.

```text
asset Pull:
    nickel = material("#AABAC9",0.31,0.82)
    grip = sdf([
        [-72mm,0,0,-58mm,43mm,0,11mm],
        [-58mm,43mm,0,58mm,43mm,0,13mm],
        [58mm,43mm,0,72mm,0,0,11mm],
        [0,43mm,0,15mm]
    ],radius=18mm,resolution=128).material(nickel)
```

The following settings work on both forms in JSON and the authoring language.

| Setting | Meaning |
| --- | --- |
| `operation` | `"union"` by default. `"subtract"` carves subsequent inputs out of the first. `"intersect"` keeps their shared volume. |
| `radius` | Width of the smooth minimum or maximum in distance space. With two equally distant inputs, union moves the surface out by up to a quarter of this value. Zero makes a hard Boolean before reconstruction. |
| `resolution` | 24–256 intervals across the longest dimension. Smooth union includes padding of one radius on each end. Explicit resolution scales to 75% and 50% at LOD 1 and 2, with a minimum of 24. By default Meshwright uses twice the LOD segment count, clamped to 40–160. |

Inputs combine from left to right. Smoothing three or more overlapping surfaces can depend on order. Use up to 256 solids after pattern expansion. A single input is a remesh. For instance, `shell = box(1,1,1).material(paint).remesh(64)` resamples the box with approximately uniform spacing. This can simplify a dense source and increase the face count on a simple part.

## Quality and limits

Keep the thinnest wall or gap at least three samples wide at the coarsest LOD. At 500 mm span and resolution 200, those samples cover 15 mm at LOD 2 before smoothing margins. Inspect bores and slender branches in every export. Disjoint solids can still give separate shells. Overlap the inputs where a connection is essential. The smooth transition is approximate and does not guarantee a precise fillet or curvature continuity.

Reconstruction traces a contour per cell and separates disconnected branches at saddles. A bounded projection then moves samples toward the source surface, using its normals where the grid resolves the shape. Near tight fillets the reconstruction also uses filtered geometric normals. This reduces rounding on machined flats and ripples under moving highlights. For a positive blend radius with automatic shading, tight joins use a shared normal when it faces outward on every adjacent triangle. Zero-radius creases keep the existing angular guard. Inspect the result with `./mw inspect FILE --surface PART` and check `normal_split_edges`. Later shape modifiers invalidate the source normals.

In [wheel.mesh](../examples/f40_corner/wheel.mesh), the spokes and mounting flange share a front plane. The sweep defines the taper and fillets. A zero-radius union preserves the flat face. If a blend looks inflated, check the alignment of the source faces and the radius before increasing resolution.

Sampling can round sharp corners and remove fine geometry. Default UVs project in metres along the dominant face axis. The optional packed chart allocates one small island per triangle, so use adequate lightmap resolution or a dedicated unwrap for baked detailing.
