# Check shape fits from held-out angles

Use the [calibrated matching workflow](matching.md) first. Take at least two training views and optionally set aside independent final views with `"holdout": true`. Freeze all camera poses and fields of view. Leave `fit_camera` and `fit_fov` off. Choose controls and a positive iteration count. The Python helper runs the release CLI once for each training view.

```sh
export PYTHONPATH="$PWD/python"
python3 -B -m meshwright.validation examples/f40_corner/FrontQuarter.mesh \
  examples/f40_corner/match.json --max-spread 0.1
```

This fixture uses synthetic targets. Its original shape already meets the targets, so there may be no optimization trials. For a meaningful stability test begin with a plausible displaced shape, record independent photographs and keep the source, masks, textures and includes unchanged during validation.

Each fold starts from the original source. Meshwright temporarily withholds one training angle and keeps every permanent holdout excluded. A three-view plan with two training views and one permanent holdout therefore makes two fits. The first trains on view two and measures views one and three. The second trains on view one and measures views two and three. A high weight on view three cannot influence either fit.

```python
from meshwright.validation import validate

result = validate("examples/f40_corner/FrontQuarter.mesh",
                  "examples/f40_corner/match.json", max_spread=.1)
for view in result["views"]:
    print(view["name"], view["rms_px"]["maximum"], view["worst_omission"])
for control in result["controls"]:
    print(control["name"], control["spread_fraction"], control["response"])
```

The helper loads referenced camera files and resolves masks and photographs relative to the original plan. It writes temporary plan files only. It never requests an output model or changes a source. The root source is checked for changes after each fold. Keep dependencies stable separately. Plans can use a native source or JSON with pointer controls.

## Read the report

- `views` groups **held-out** RMS errors for each angle. The statistics give count, median, median absolute deviation, nearest-rank 90th percentile and maximum in full-frame pixels. Rotating views have one held-out measurement each. Permanent holdouts have one per fold. `held_px` summarizes the worst error per view so permanent holdouts do not dominate the summary. Use matching image widths to compare pixel errors across angles.
- `folds` shows training RMS, excluded views, before and after errors, worst anchor, largest curve deviation, silhouette metrics if supplied, rejected trial count and the proposed control values. Positive improvement means a smaller error. Check individual residuals even when the average passes.
- `controls` reports each scalar in its source units. Spread is the range of fitted values across folds divided by the allowed control interval. Above `--max-spread` (default 0.1) the control is flagged unstable. `most_deviant_omission` is a fold farthest from the median. Ties use plan order. Check limit hits and whether any trials changed the measured features. Stable values with `unprobed` or `none_observed` response give little evidence of identifiability.
- `similar_directions` lists views whose optical axes are less than one degree apart. This advisory does not assess camera baseline, occlusion, image independence or calibration quality.
- The CLI exits 0 when all folds meet the matching thresholds and all controls stay within the spread limit. Exit 1 means measured errors or instability. Exit 2 means validation could not run, with an error on stderr. The report describes proposals only. To generate a model from all training angles, run the ordinary `fit-shape` command with your original plan and inspect the resulting independent validation errors.

Run `python3 -B scripts/test_validation.py` for CLI integration tests covering biased holdouts, conflicting training views, malformed plans and source preservation.

## Reconstruct fixed-camera landmarks

Use this before fitting shape when a feature's world position is unknown. Put matching names in each camera's `landmarks` list. Give each landmark an observed `pixel` in the uncropped square frame. Cameras can be inline or relative files. The helper accepts ordinary match-plan cameras and ignores `world` and `anchor` priors. For direct triangulation alone those priors can be omitted. Other camera consumers still require one. Control ranges are unnecessary here.

```json
{
  "views": [
    {"name":"front","camera":{"position":[0,0,2],"target":[0,0,0],"width":400,"fov":90,
      "landmarks":[{"name":"tip","pixel":[225,187.5]}]}},
    {"name":"right","camera":{"position":[1,0,2],"target":[1,0,0],"width":400,"fov":90,
      "landmarks":[{"name":"tip","pixel":[125,187.5]}]}},
    {"name":"check","holdout":true,"camera":{"position":[-1,0,2],"target":[-1,0,0],"width":400,"fov":90,
      "landmarks":[{"name":"tip","pixel":[325,187.5]}]}}
  ]
}
```

Save the example as `target/landmarks.json`, then run

```sh
PYTHONPATH=python python3 -B -m meshwright.triangulate target/landmarks.json --sigma-px 1 --max-error-px 2
```

The two training cameras recover `world_m` near `[0.25, 0.125, 0]`. The third checks that prediction without influencing it. Exit status 1 reports an unresolved point or a reprojection above the threshold in any view. Exit 2 means invalid input. A point seen by only one training camera, or with insufficient parallax, carries an error instead of an invented depth.

The solver initializes from linear projection equations and refines each landmark independently by minimizing squared pixel error. It supports calibrated perspective and orthographic cameras. Each view has equal weight. Only use matching names for the **same physical point**. Similar curve samples and apparent silhouette edges may describe different places on a surface. Calibrate beforehand and correct any lens distortion.

`sigma_m` gives one standard deviation along each world axis. `covariance_m2` uses the inverse normal matrix at the fit and assumes independent isotropic measurement noise of `sigma_px` per coordinate. This local estimate excludes camera errors, bad correspondences and systematic bias. Check uncertainty as well as reprojection error. Nearly parallel rays can agree closely in image space while depth remains weakly constrained. To exercise a withheld discrepancy and a 100-fold reduction in baseline, run `python3 -B scripts/test_inspection.py` after building the release CLI.
