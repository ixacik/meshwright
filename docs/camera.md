# Keep the camera fixed during edits

An auto-fit view can hide a change in width. Capture the view before the edit and reuse it for both builds. A saved view also keeps the same framing when you isolate a part.

```sh
./mw save-view examples/bonnet.mesh out/hood.json 25 48 800
./mw render examples/bonnet.mesh out/start.png --view out/hood.json clay
./mw render examples/bonnet.mesh out/stripe.png --view out/hood.json zebra:45 skin
./mw render examples/bonnet.mesh out/coarse.png --view out/hood.json clay --lod 2
./mw pick examples/bonnet.mesh 400 400 --view out/hood.json
```

The save command takes optional azimuth, elevation and width, as in the positional render command. It freezes the orthographic view, including the reflection sphere. To use perspective, create a JSON file like this one.

```json
{
  "position": [0.58, 0.5, 0.88],
  "target": [0.03, 0.18, 0],
  "projection": "perspective",
  "up": [0, 1, 0],
  "width": 640,
  "fov": 36,
  "light": [-0.65, 1.3, 0.8],
  "exposure": 0,
  "crop": [210, 100, 320, 220]
}
```

Only `position` and `target` are required. See [view.schema.json](view.schema.json). The same file works with both .mesh and JSON assets.

- Positions use world metres. Keep the whole model in front of a perspective camera. A part crossing the camera plane produces a named diagnostic. For an overhead shot set `up` to an axis such as [0,0,-1] perpendicular to the view direction.
- The full frame is square. `width` defaults to 900 pixels and accepts 64–1536. Perspective uses a centered pinhole camera with `fov` in degrees (default 45, range 1–170). Orthographic uses `span` in metres across the frame (default 1). The renderer interpolates camera depth, normals and UVs with perspective correction.
- `crop` is [left, top, width, height] in full-frame pixels. It extracts pixels after shading, keeping neighbors, occlusion and reflections. Picking uses the output image's zero-based coordinates and samples the center of the pixel. To examine geometry behind glass, render an isolated part. The ordinary pick hits the nearest surface.
- `light` points toward the directional key in world coordinates. `exposure` adjusts shaded radiance by powers of two before tone mapping, from −16 to +16 EV. The studio environment stays fixed. `studio_radius` optionally sets the reflection sphere radius in metres for stripe diagnostics. Keep it large enough to enclose the model. A section fraction uses the visible geometry's depth bounds, even with fixed framing.
- Append `--lod 0`, `--lod 1` or `--lod 2` to a render, pick or comparison. Omit it for full resolution. Use a saved view so any change in silhouette comes from tessellation or detail removal.

## Match a reference

First choose a plausible camera position, target and FOV. Align the reference PNG inside a square frame, centering it and preserving its aspect ratio. Mark points in that full frame before cropping. Coordinates start at the upper-left image edge. Pixel (0,0) has its center at [0.5,0.5]. Add a `landmarks` array to the camera file. Each pair takes a model anchor or world point and an observed image location.

```json
[
  {"name":"shaft tip", "anchor":"shaft.top", "pixel":[587.9,385.4]},
  {"name":"base datum", "world":[0,0,0], "pixel":[298.3,462.8]}
]
```

Use at least four landmarks, spread across the image and in depth. In a vehicle scene use wheel centers, the roof apex, lamp corners and points on the beltline. Keep known FOV fixed. If it is unknown, set `fit_fov` to true and use at least six pairs at different depths. The solver minimizes squared reprojection error with local translation and rotation updates. It reports ambiguous fits when the system is singular. Bad initial guesses, lens distortion, repeated points or nearly planar landmarks can lead to incorrect solutions. Check the overlay and per-point errors.

The motor example contains synthetic landmark pairs rounded to a tenth of a pixel. Fit once, keep the resulting camera fixed, then compare the same landmarks and silhouette at another level of detail.

```sh
./mw fit-camera examples/motor.mesh examples/views/motor.json out/fitted.json
./mw render examples/motor.mesh out/motor-mask.png --view out/fitted.json silhouette
./mw compare examples/motor.mesh out/fitted.json out/motor-mask.png --lod 2
./mw render examples/motor.mesh out/overlay.png --view out/fitted.json overlay:out/motor-mask.png --lod 2
```

`delta_px` is projected minus observed, with positive Y downward. RMS is the square root of the mean squared 2D error. No depth or physical error is inferred from pixels. Fit confidence is a heuristic. Low means RMS above 4 px or a relative pivot below 0.00001 in the undamped normal equations. Medium means RMS above 1 px, a pivot below 0.001 or fewer than eight points. Otherwise the label is high. A good fit can still reflect incorrect correspondences.

The optional silhouette reference must be a black-on-white PNG at the full uncropped square resolution. An empty mask fails explicitly. The report gives intersection over union, RMS and maximum symmetric distances between foreground contours in pixels. Distances use an eight-neighbor grid with diagonal cost √2. A soft overlay can use an ordinary reference photograph. The silhouette comparison needs a segmented mask.

For several reference images, use [multi-view shape fitting](matching.md) or `./mw guide matching`. The shape solver can calibrate each camera once, then vary selected scalar controls against projected internal curves, landmark pairs and silhouettes. Holdout views check the result independently.

For interior orthographic views set `"clip_at_eye":true` in the saved camera. Raster rendering, picking and review then discard surfaces at or behind the eye plane. Existing orthographic views retain their full depth range by default. Perspective views still require the whole scene in front of the camera.
