"""Cross-validate fixed-camera match plans with leave-one-view-out shape fits."""

import argparse
import json
from math import acos, ceil, degrees, hypot, isfinite
import os
from pathlib import Path
from statistics import median
import subprocess
import sys
import tempfile

from . import MeshError, _CLI


def _prepare(path, *, require_controls=True):
    plan = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(plan, dict) or not isinstance(plan.get("views"), list):
        raise ValueError("Expected a match plan with a views array")
    if not 2 <= len(plan["views"]) <= 64:
        raise ValueError("Provide 2 to 64 camera views")
    directions = {}
    trainable = []
    for view in plan["views"]:
        if not isinstance(view, dict) or not isinstance(view.get("name"), str):
            raise ValueError("Every view needs a name")
        name = view["name"]
        if type(view.get("holdout", False)) is not bool:
            raise ValueError(f"{name}: holdout must be a boolean")
        if not view.get("holdout"):
            trainable.append(name)
        camera = view.get("camera")
        if isinstance(camera, str):
            camera = json.loads((path.parent / camera).read_text(encoding="utf-8"))
            view["camera"] = camera
        if not isinstance(camera, dict):
            raise ValueError(f"{name}: missing camera")
        if view.get("fit_camera") or camera.get("fit_fov"):
            raise ValueError(f"{name}: freeze camera pose and field of view before validation")
        points = [camera.get("position"), camera.get("target")]
        for point in points:
            if (not isinstance(point, list) or len(point) != 3 or
                    not all(type(x) in (float, int) and isfinite(x) for x in point)):
                raise ValueError(f"{name}: expected camera position and target")
        axis = [a-b for a, b in zip(*points)]
        length = hypot(*axis)
        if not length or not isfinite(length):
            raise ValueError(f"{name}: invalid camera axis")
        directions[name] = [x/length for x in axis]
        for field in ("mask", "photo"):
            if field in view:
                if not isinstance(view[field], str):
                    raise ValueError(f"{name}: expected a {field} path")
                view[field] = str((path.parent / view[field]).resolve())
    if len(directions) != len(plan["views"]):
        raise ValueError("Repeated view name")
    if len(trainable) < 2:
        raise ValueError("Need at least two training views in addition to permanent holdouts")
    if plan.get("require_holdout") and len(trainable) == len(directions):
        raise ValueError("require_holdout needs an explicitly reserved validation view")
    if require_controls and (not plan.get("controls") or plan.get("iterations", 18) == 0):
        raise ValueError("Specify adjustable controls and nonzero fitting iterations")
    return plan, trainable, directions


def _stats(values):
    values = sorted(values)
    mid = median(values)
    return dict(n=len(values), median=mid, mad=median(abs(x-mid) for x in values),
                p90=values[ceil(.9*len(values))-1], maximum=values[-1])


def _view(before, after):
    curves = after.get("curves", [])
    worst_curve = max(curves, key=lambda x: x["max_px"], default=None)
    return dict(name=after["name"], passed=after["target_met"], initial_px=before["rms_px"],
                rms_px=after["rms_px"], improvement_px=before["rms_px"]-after["rms_px"],
                worst_anchor=after.get("worst"), worst_curve=worst_curve,
                silhouette=after.get("silhouette"))


def _fit(cli, source, plan, scratch, name):
    fold = dict(plan, views=[dict(v, holdout=v.get("holdout", False) or v["name"] == name)
                             for v in plan["views"]])
    scratch.write_text(json.dumps(fold, allow_nan=False), encoding="utf-8")
    proc = subprocess.run([cli, "fit-shape", source, scratch], capture_output=True, text=True)
    if proc.returncode:
        raise MeshError({"error": f"Fold {name}: {(proc.stderr or proc.stdout).strip()}"})
    report = json.loads(proc.stdout)
    if not report.get("ok"):
        raise MeshError(report)
    initial = {v["name"]: v for v in report["initial_views"]}
    held = [_view(initial[v["name"]], v) for v in report["views"] if v["holdout"]]
    return dict(omitted=name, held=held, training_px=report["rms_px"],
                training_passed=report["target_met"], all_passed=report["all_views_pass"],
                controls={c["name"]: c["value"] for c in report["controls"]},
                at_limit=[c["name"] for c in report["controls"] if c["at_limit"]],
                trials=report["trials"],
                responsive=[c["name"] for c in report["controls"] if c["affected"]],
                units={c["name"]: c["unit"] for c in report["controls"]},
                invalid_trials=report["invalid_trials"], last_invalid=report["last_invalid"])


def validate(source, match, *, max_spread=.1, cli=None):
    """Measure a proposal in each fold. Never write a fitted model or edit input files."""
    if not 0 <= max_spread <= 1:
        raise ValueError("max_spread must be a fraction of the allowed control range")
    source = Path(source).resolve(strict=True)
    match = Path(match).resolve(strict=True)
    binary = cli or os.environ.get("MESHWRIGHT_CLI") or _CLI
    plan, trainable, axes = _prepare(match)
    original = source.read_bytes()
    folds = []
    with tempfile.TemporaryDirectory() as work:
        for name in trainable:
            folds.append(_fit(binary, source, plan, Path(work) / "fold.json", name))
            if source.read_bytes() != original:
                raise ValueError("Source changed during validation. Run again on a stable input.")
    controls = []
    for control in plan["controls"]:
        key = control["name"]
        values = [fold["controls"][key] for fold in folds]
        span = control["max"] - control["min"]
        spread = (max(values)-min(values))/span if span else 0
        mid = median(values)
        influential = max(folds, key=lambda fold: abs(fold["controls"][key] - mid))
        response = ("observed" if any(key in f["responsive"] for f in folds)
                    else "none_observed" if any(f["trials"] for f in folds) else "unprobed")
        controls.append(dict(name=key, response=response, unit=folds[0]["units"][key], values=_stats(values),
                             minimum=min(values), spread_fraction=spread, unstable=spread > max_spread,
                             most_deviant_omission=influential["omitted"] if spread else None,
                             limit_hits=sum(key in fold["at_limit"] for fold in folds)))
    views = []
    for view in plan["views"]:
        name = view["name"]
        results = [(f["omitted"], r) for f in folds for r in f["held"] if r["name"] == name]
        errors = [r["rms_px"] for _, r in results]
        closest = max(sum(a*b for a, b in zip(axes[name], direction))
                      for other, direction in axes.items() if other != name)
        views.append(dict(name=name, permanent=view.get("holdout", False),
                          rms_px=_stats(errors), width=view["camera"].get("width", 900),
                          nearest_angle_deg=degrees(acos(max(-1., min(1., closest)))),
                          passed=all(r["passed"] for _, r in results),
                          worst_omission=max(results, key=lambda pair: pair[1]["rms_px"])[0]))
    stable = all(not c["unstable"] for c in controls)
    passed = all(fold["all_passed"] and fold["training_passed"] for fold in folds)
    near_angles = [v["name"] for v in views if v["nearest_angle_deg"] < 1]
    return dict(ok=stable and passed, stable=stable, all_views_pass=passed,
                similar_directions=near_angles,
                max_spread=max_spread, target_px=plan.get("target_px", .25),
                held_px=_stats([v["rms_px"]["maximum"] for v in views]),
                views=views, controls=controls, folds=folds)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source")
    parser.add_argument("match")
    parser.add_argument("--max-spread", type=float, default=.1)
    args = parser.parse_args()
    try:
        report = validate(**vars(args))
        print(json.dumps(report, allow_nan=False))
        return 0 if report["ok"] else 1
    except (MeshError, OSError, ValueError, OverflowError) as exc:
        print(json.dumps(dict(ok=False, error=str(exc))), file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
