# Branching forms and surface attachments

Use `envelope` to shape a connected network from a few control points. Each node supplies its local position and radius. Moving a node reshapes all the incident branches. A `ray` anchor lets a second part follow the finished surface.

```mesh
asset Fork:
    m = material()
    nodes = [[0,0,0,12mm],[0,40mm,0,10mm],[-26mm,72mm,0,6mm],[26mm,72mm,0,7mm]]
    frame = envelope(nodes,[[0,1],[1,2],[1,3]],radius=5mm,resolution=72).material(m)
    mark = cylinder(1mm,4mm).attach(frame.ray(0,20mm,0,0,0,1)).material(m)
```

Try changing the first radius to 16 mm. The small cylinder follows both the widening trunk and its new slope. Inspect the contact from the side with `./mw inspect FILE 'frame.ray(0,0.02,0,0,0,1)'`.

## Envelope

`envelope(nodes,edges,radius=0,resolution=...)` builds a surface from a graph of 2–257 nodes and 1–256 undirected edges. A node is `[x,y,z,ball_radius]`. Each edge joins two zero-based node indices. Cycles are allowed. Every node must be reachable from node 0. Duplicate edges, self-links, nonpositive radii and edges whose end ball fits entirely inside the other ball produce errors.

A straight segment sweeps a ball whose radius varies linearly between its endpoints. This produces a common tangent flank between rounded ends. Equal radii give a capsule. The separate `radius` parameter controls the smooth union at joins. Increase it gradually to soften a fork. A large value can fill an opening or fuse nearby limbs. Edges combine in sorted node-index order, so reordering or reversing edges leaves the result unchanged. Renumbering nodes can change a multiway blend.

Use the same form in a JSON part. Dimensions are in metres.

```json
{
  "form": {
    "envelope": {
      "nodes": [[0,0,0,0.012],[0,0.04,0,0.01],[-0.026,0.072,0,0.006],[0.026,0.072,0,0.007]],
      "edges": [[0,1],[1,2],[1,3]],
      "radius": 0.005,
      "resolution": 72
    }
  }
}
```

For separate primitives or cutters use [sdf](blend.md). Its eight-value row `[x,y,z,u,v,w,r0,r1]` specifies the two centers followed by their radii. A fully enclosed end reduces to the larger sphere in this form. Sphere and ordinary capsule rows still work in the same list.

Both forms share [volume sampling and its limits](blend.md#quality-and-limits). The resolution controls the number of grid intervals across the longest padded dimension, from 24 to 256. Leave at least three samples across thin branches and gaps at the lowest delivered detail. A connected input graph cannot guarantee that sub-cell features survive extraction. Check the silhouette and gaps after edits. Use [profile sweeps](profiles.md) when you need explicit noncircular sections.

## Local ray anchor

`part.ray(x,y,z,dx,dy,dz)` starts at a host-local point and follows a nonzero local direction to the nearest strictly forward triangle hit. Direction length does not matter. Both sides are eligible. The attached part's local +Y follows the interpolated outward normal. The query uses the current mesh after construction and modifiers, and follows host rotation and placement. A miss produces E106. For a JSON attachment use `"on":"frame.ray(0,0.02,0,0,0,1)"`.

Start inside a branch to select its exit surface. Start outside to select the first visible surface. Avoid starting on the skin or aiming along an edge. On a shell the ray may select an inner wall. This locates one point. Add a [seat test](realism.md) to check a fitting's footprint. A ray scans the host triangles, so use simpler analytical anchors for dense repeated rows on planar hosts.

## Arbitrary closed triangle cages

Use `indexed(points,triangles,crease=...,subdivisions=0)` when the shape needs topology that a sweep or patch cannot express. Coordinates are local XYZ positions. A triangle references three zero-based point indices in outward counterclockwise order. Use the same vertex index on both sides of each shared edge.

```mesh
asset Bud:
    m = material()
    points = [[0,0,0],[1,0,0],[0,1,0],[0,0,1]]
    triangles = [[0,2,1],[0,1,3],[0,3,2],[1,2,3]]
    bud = indexed(points,triangles,subdivisions=2).material(m)
```

The same JSON part uses `"form":{"indexed":{"points":[[0,0,0],[1,0,0],[0,1,0],[0,0,1]],"triangles":[[0,2,1],[0,1,3],[0,3,2],[1,2,3]],"subdivisions":2}}`.

- At zero subdivisions the input triangles and positions pass through unchanged before modifiers. Each Loop subdivision splits every triangle into four, rounds the surface and generally shrinks the cage. A lower LOD removes one subdivision step per level, down to the original cage.
- The optional crease angle in degrees controls the shading normals. It defaults to 55° for raw geometry and 180° for subdivided geometry. It does not pin edges during refinement.
- Define one connected closed shell per part with at least four points and four faces. The compiler checks references, orientation, degeneracy and vertex fans, including pinches where two shells share one vertex. Check for self-intersections separately in a [review plan](review.md).
- Use at most 100,000 input points, six subdivision steps and 400,000 triangles after refinement at LOD 0. Dominant-axis UVs and the optional packed mapping follow the same rules as `sdf`.
