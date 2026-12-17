# Verify depth and openings

A dark mark, a recessed socket and an open cable grommet can look alike head-on. A [review plan](review.md) can test all three against the compiled triangles, alongside the image the camera sees. This check is independent of colour, lighting, normal maps, transparency and alpha cutouts.

## Desk example

The example uses a flat desktop 10 mm above the origin. Both circular openings have an inner radius of 8 mm and a flat rim out to 16 mm. The three checks share a 12 mm rim sample radius and a 5 mm inspection disk. Place this array at the top level of the sibling `Desk.review.json` plan. The matching inline fixture lives in [review_depth.rs](../tests/review_depth.rs).

```json
{
  "depths": [
    {
      "name": "Printed dot", "expect": "flush", "part": "decal",
      "center": [-0.05, 0.01, 0], "direction": [0, -1, 0],
      "rim_radius": 0.012, "radius": 0.005
    },
    {
      "name": "Socket floor", "expect": "recess", "part": "base",
      "center": [0, 0.01, 0], "direction": [0, -1, 0],
      "rim_radius": 0.012, "radius": 0.005,
      "min_depth": 0.0069, "max_depth": 0.0071
    },
    {
      "name": "Cable grommet", "expect": "open",
      "center": [0.05, 0.01, 0], "direction": [0, -1, 0],
      "rim_radius": 0.012, "radius": 0.005
    }
  ]
}
```

## Choosing a test

Use metres in the [plan](depth.schema.json) and a unique name per depth check. The limit is 64 checks. Each check creates a square orthographic view of the entire assembly.

- Put `center` on the intended entrance plane and point `direction` into the scene. Both use world coordinates. An optional nonparallel `up` sets the image orientation. The default is world Y, switching to Z close to vertical.
- Place `rim_radius` over flat surrounding material. Samples left, right, above and below the centre must all hit this plane within `tolerance` (default 0.00005 m). A missing or misaligned rim makes the result **unchecked** and blocks strict approval. An empty view cannot certify an opening.
- Leave `radius` at zero to test just the central ray. A positive radius tests a filled disk of pixel centres and must be at least one pixel and smaller than the rim radius. Pixel spacing is `rim_radius / 64`. Small features between rays can escape detection.
- Use `flush` when every sampled first hit should be within the entrance tolerance. Use `recess` when every hit should be deeper than the tolerance. Optional `min_depth` and `max_depth` give inclusive bounds for a recess. As with section checks, comparisons allow 0.0001 mm for rounding. For either test, optional `part` requires a specific instance at every first hit.
- Use `open` when every ray should reach the background. Any geometry behind the opening, including glass or another object, counts as a hit. For an opening facing a backing panel use a recess check targeting that panel. This measures a set of sight lines and does not establish a watertight topology.

## Reading the evidence

`./mw review FILE` checks the selected LOD. A sibling plan runs during `./mw build FILE` at full detail by default or on all levels with `--all-lods`. Look in each `review-lod*/review.json` under `depths`. A checked result passes only when every sample agrees. The brief summary includes `depth_count`, `failed_depths` and `unchecked_depths`.

| Evidence | Meaning |
| --- | --- |
| `first_hit`, `position`, `depth_mm` | First triangle at the centre, counting both sides. A hit behind the plane has positive depth. Background has null position and depth. |
| `visible_hit`, `visible_depth_mm` | Same pixel with ordinary pick rules, including winding and alpha cutouts. Replay with `./mw pick FILE 128 128 --view CAMERA.json` at the matching LOD. |
| `rim`, `witness`, `observed_range_mm` | Four rim measurements, the first rejected sample in row order if any, and the range of finite depths in the inspection disk. Check `clear_samples` separately. |
| `view`, `crop` | Saved camera and head-on image. Red marks rejected samples or the four rim positions for an unchecked test. The centre reticle takes precedence. |
| `oblique_view`, `oblique` | Matching angled camera and beauty image with the same target. |
| `section` | Cross-section through the centre. Depth increases down the page. A dashed green line traces the ray and an orange square marks its first hit. Deep recesses automatically widen the section framing. |
