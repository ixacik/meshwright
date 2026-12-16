# Fit the model across reference views

Choose photographs of the same variant. Keep wheels, trim and suspension consistent and reserve an angle for validation. A silhouette can hide a deep bonnet valley, so trace the internal lines too. Use one fixed camera per photograph throughout the shape edit.

## Try a controlled edit

[match.json](../examples/f40_corner/match.json) contains synthetic projections of the nominal shoulder and fender crest in two fitting views and one withheld view. The target coordinates come from the guide intersections. This checks edit recovery. Real-world accuracy needs measured references.

```sh
d=examples/f40_corner
sed -e 's/crown = 627mm/crown = 607mm/' -e 's/fender = 948mm/fender = 968mm/' "$d/FrontQuarter.mesh" > "$d/trial.mesh"
mkdir -p out
./mw fit-shape "$d/trial.mesh" "$d/match.json" "$d/recovered.mesh" --inspect out/fit-trial
./mw build "$d/recovered.mesh" out/Recovered
```

Open `front-before.png` and `front-after.png` in the inspection folder. Amber shows the observed lines, cyan shows the projections and pink joins corresponding landmarks. Use the saved `front.json` camera to render further edits. Check the oblique image independently. The nominal values are 627 mm and 948 mm.

## Trace photographs in the browser

Open [trace.html](../scripts/trace.html) in a browser. On macOS, run `open scripts/trace.html` from the project directory. Keep `trace.js` beside the page. It works offline and reads only the images you select.

1. Choose a PNG, name the view and expand **Camera**. Load a saved camera JSON or set the position, target, width and lens. Set width before tracing. The canvas centers the image automatically. Scroll to zoom, Shift-drag to pan and use **Fit image** to reset.
2. Select **Landmark**, enter a name and a model anchor such as `wheel.center`, then click the corresponding photo location and press **Add**. Use **World datum** for fixed XYZ calibration points in metres. **Curve** takes one model anchor per line. Click consecutive points in the photo to trace the line. Undo removes the last click. Click an existing feature in the list to adjust it.
3. Add views, enable **Fit camera** where needed and mark at least one separate validation view **Hold out for review**. In **Adjustable controls**, enter one control per line such as `crown 587 667`.
4. Export `match.json` and place it beside the PNG files. Only names and measurements are saved. Use distinct photo filenames. Reopen an exported plan with **Open plan** and reselect each PNG to resume work. Plans with external camera paths require converting those paths to inline camera objects before opening. The command line supports either form.

Run `node --test scripts/test_trace.js` to check frame coordinates, annotation editing and plan export.

## Set up a real comparison

1. Center each photograph in a square frame without stretching it. Record landmarks and trace pixels from the top left of that **full frame**. [Camera calibration](camera.md) explains the pose, pixel convention and lens settings. Start with measured wheel centers, corners and other fixed datums. To estimate perspective pose once, choose `fit_camera: true`. For unknown focal length also set `fit_fov: true` in the camera and supply at least six well distributed landmarks. Prefer stable world points for calibration. A movable anchor can bias the camera before shape fitting begins.
2. Select a few independent scalar declarations in the main source. A declaration such as `crown = 627mm` uses numeric bounds in mm. Keep each literal on its own assignment line. Variables that use this value can contain expressions. For JSON, give a numeric JSON pointer such as `/parts/0/form/cylinder/height` with bounds in the file's native units. Both formats use the same compiler.
3. Save a [match plan](match.schema.json). Camera paths and PNGs resolve relative to the plan file. A camera can also be an inline [view](view.schema.json). The following excerpt shows the structure of one observation. Adapt the pixel values and camera to your own photograph.

```json
{
  "controls": [{"name": "crown", "min": 587, "max": 667}],
  "target_px": 1.5,
  "views": [{
    "name": "front",
    "camera": "front.json",
    "photo": "front.png",
    "mask": "foreground.png",
    "curves": [{
      "name": "shoulder",
      "anchors": ["bonnet.surface(0,0.5)", "bonnet.surface(0.166667,0.5)", "bonnet.surface(0.333333,0.5)"],
      "pixels": [[192, 370], [240, 368], [304, 371], [390, 373]]
    }]
  }]
}
```

4. Add another view and a third with `"holdout": true`. Each needs at least one traced curve, anchor landmark or silhouette. A photo is an optional PNG backdrop for inspection. It does not supply automatic segmentation or correspondences. The optional mask is a black-on-white PNG at full camera resolution. Use only visible runs of each curve. Projection does not filter occluded anchors. Use enough surface or edge anchors to represent bends. The two polylines can have different sample counts and can run in either direction.
5. Run `./mw fit-shape FILE MATCH.json [OUTPUT] [--inspect NEW_DIR] [--lod 0|1|2]`. Omit OUTPUT for proposals only. Choose a new sibling filename to preserve relative includes and texture paths. The original source is never edited. Choose a new inspection directory under an existing parent. Fit at one LOD at a time, then validate the accepted model at every LOD. For measurement only, omit controls or set `iterations` to 0.

## Read the result

- A curve's score uses evenly spaced projected samples and distances to the closest segment of the other line, in both directions. The report identifies the largest residual, signed pixel delta, nearest anchor and declaration. Add landmark pairs if endpoints or other exact correspondences matter.
- Each anchor landmark, curve and silhouette contributes one mean squared error to a view. World-only landmarks contribute to camera calibration. The aggregate RMS combines views using `weight` (default 1). Holdouts are measured before and after without influencing edits.
- `initial_views` and `views` preserve each result. `target_met` compares the training RMS to `target_px` (default 0.25). `all_views_pass` checks each view separately, including holdouts. For a strict automated test pipe the result through `jq -e '.all_views_pass'`. A successful command means the measurement ran.
- The bounded search tries positive and negative changes of one quarter of each interval. It halves the step after an unsuccessful sweep and stops at the training target or the iteration limit (default 18, maximum 64). Failed builds and invalid projections are skipped and counted. `affected` names the measurements that changed during successful trials. An empty list can mean no trials were necessary. Inspect `at_limit`, calibration confidence, and the withheld image before accepting the changes. A local fit can be ambiguous, especially when several controls move the same feature.

## Use fixed views in builds

The viewer can save a complete match plan. In **Inspector → Overlay photo**, align the image and add named model landmarks. Name the view and choose **Capture view**. Keep the camera fixed for that view. Capture another angle with **Hold out of fitting** selected. Choose error limits in pixels of the full exported square, then **Save match plan**. Each snapshot contains a camera, its landmark observations and an aligned PNG. The browser keeps drafts per tab until reload. Check the image content before sharing the file.

Store the download beside the source as `NAME.match.json`. Both `review` and `build` detect that name. For a required comparison, put `"reference_plan":"NAME.match.json"` in the sibling review plan. This explicit path takes precedence and reports a deleted file as unchecked. Without either file there is no declared reference test.

- `target_px` bounds per-view RMS. An optional `max_landmark_px` also bounds the largest error at any model anchor. A view with one large miss among many good matches can fail the second limit while passing the first. The solver still optimizes the fitting RMS. Inspect `all_views_pass` for final acceptance.
- `require_holdout` defaults to false. Set it to true to require a separately marked validation view. The author chooses an independent camera and observations. A holdout flag alone cannot establish independence.
- A view accepts either `photo` as a relative PNG path or `photo_png` as standard padded base64 PNG data up to 32 MiB encoded. The latter must match the camera width on both sides. A photograph is optional when landmarks, curves or a mask supply the observations.
- Review keeps the camera fixed. The full report lists the worst anchor, projected and observed pixels, signed error and overlay. The pink ring locates the largest nontrivial anchor miss. Amber marks observations and cyan marks projections. Missing required evidence is unchecked and blocks a strict build.

The [radio comparison](../examples/StudioRadio.match.json) uses synthetic design targets. Its front and oblique views check internal spacing even when the outside silhouette is unchanged.
