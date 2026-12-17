"""Reconstruct named landmarks from calibrated full-frame match-plan pixels."""

import argparse
import json
from math import hypot, isfinite, radians, sqrt, tan
from pathlib import Path
import sys

from .validation import _prepare


def _dot(a, b):
    return sum(x*y for x, y in zip(a, b))


def _cross(a, b):
    return [a[i-2]*b[i-1] - a[i-1]*b[i-2] for i in range(3)]


def _unit(a):
    n = hypot(*a)
    if n < 1e-12 or not isfinite(n):
        raise ValueError("Degenerate camera orientation")
    return [x/n for x in a]


def _finite(x):
    return type(x) in (float, int) and isfinite(x)


class _Camera:
    def __init__(self, view, eye):
        self.name = view["name"]
        c = view["camera"]
        self.origin = c["position"]
        self.holdout = view.get("holdout", False)
        up = c.get("up", [0, 1, 0])
        width, span, fov = c.get("width", 900), c.get("span", 1), c.get("fov", 45)
        projection = c.get("projection", "perspective")
        if (type(width) is not int or not 64 <= width <= 1536
                or not _finite(span) or span <= 0 or not _finite(fov) or not 1 <= fov <= 170
                or projection not in ("orthographic", "perspective")
                or not isinstance(up, list) or len(up) != 3 or not all(map(_finite, up))):
            raise ValueError(f"{self.name}: invalid camera")
        self.perspective = projection == "perspective"
        self.forward = [-x for x in eye]
        right = _unit(_cross(up, eye))
        self.axes = [right, _cross(right, eye)]
        self.center = width/2
        self.scale = width/(2*tan(radians(fov)/2)) if self.perspective else width/span

    def equations(self, pixel, point):
        # Obtain a linear starting point by cross-multiplying depth. Then
        # minimize geometric reprojection error with exact pixel Jacobians.
        if point is not None:
            v = [x-y for x, y in zip(point, self.origin)]
            depth = _dot(v, self.forward) if self.perspective else 1.
            if depth <= 1e-7:
                raise ValueError(f"behind camera {self.name}")
        for axis, target in zip(self.axes, pixel):
            if point is None:
                offset = (target-self.center)/self.scale
                row = [a-offset*b for a, b in zip(axis, self.forward)] if self.perspective else axis
                yield row, _dot(row, self.origin) + (0 if self.perspective else offset)
            else:
                q = _dot(axis, v)/depth
                row = [a-q*b for a, b in zip(axis, self.forward)] if self.perspective else axis
                yield [a*self.scale/depth for a in row], target-self.center-self.scale*q


def _solve(rows):
    # Three unknown coordinates. Invert J^T J for the local covariance too.
    normal = [[sum(r[i]*r[j] for r, _ in rows) for j in range(3)] for i in range(3)]
    scale = max(normal[i][i] for i in range(3))
    a = [row + [float(i == j) for j in range(3)] for i, row in enumerate(normal)]
    for i in range(3):
        k = max(range(i, 3), key=lambda k: abs(a[k][i]))
        a[i], a[k] = a[k], a[i]
        if abs(a[i][i]) <= 1e-12*scale:
            raise ValueError("insufficient parallax")
        a[i] = [x/a[i][i] for x in a[i]]
        for k in range(3):
            if k != i:
                a[k] = [x-a[k][i]*y for x, y in zip(a[k], a[i])]
    inverse = [row[3:] for row in a]
    rhs = [sum(r[i]*b for r, b in rows) for i in range(3)]
    return [_dot(r, rhs) for r in inverse], inverse


def _fit(samples, sigma):
    training = [(c, p) for c, p in samples if not c.holdout]
    if len(training) < 2:
        raise ValueError("fewer than two training views")

    def fit_at(point):
        return _solve([r for c, p in training for r in c.equations(p, point)])

    point, _ = fit_at(None)
    for _ in range(20):
        delta, inv = fit_at(point)
        if hypot(*delta) < 1e-10*max(1., hypot(*point)):
            break
        point = [a+b for a, b in zip(point, delta)]
    else:
        raise ValueError("reprojection fit did not converge")
    errors = []
    for c, p in samples:
        try:
            residual = [err for _, err in c.equations(p, point)]
            errors.append(dict(view=c.name, holdout=c.holdout, error_px=hypot(*residual),
                               predicted_px=[x-y for x, y in zip(p, residual)]))
        except ValueError as exc:
            # A failed validation projection must never remove a training fit.
            if not c.holdout:
                raise
            errors.append(dict(view=c.name, holdout=True, error=str(exc)))
    return dict(world_m=point, sigma_m=[sigma*sqrt(inv[i][i]) for i in range(3)],
                covariance_m2=[[x*sigma*sigma for x in row] for row in inv],
                observations=errors)


def triangulate(match, *, sigma_px=1.0, max_error_px=2.0):
    """Match landmarks by name. Ignore model priors and exclude permanent holdouts."""
    if not _finite(sigma_px) or sigma_px <= 0 or not _finite(max_error_px) or max_error_px < 0:
        raise ValueError("Expected positive sigma and nonnegative error threshold")
    plan, _, axes = _prepare(Path(match), require_controls=False)
    tracks = {}
    for view in plan["views"]:
        camera = _Camera(view, axes[view["name"]])
        names = set()
        marks = view["camera"].get("landmarks", [])
        if not isinstance(marks, list) or len(marks)>4096:
            raise ValueError("Expected at most 4096 landmarks per view")
        for mark in marks:
            if not isinstance(mark, dict):
                raise ValueError("Invalid landmark")
            name, p = mark.get("name"), mark.get("pixel")
            if (not isinstance(name, str) or not name or name in names or not isinstance(p, list)
                    or len(p) != 2 or not all(map(_finite, p))):
                raise ValueError(f"{camera.name}: require unique landmark names and finite pixel pairs")
            names.add(name)
            tracks.setdefault(name, []).append((camera, p))
    if not tracks:
        raise ValueError("No named camera landmarks. Curve samples are not correspondences.")
    results = []
    for name, samples in tracks.items():
        try:
            fit = _fit(samples, sigma_px)
            passed = all(e.get("error_px", float("inf")) <= max_error_px for e in fit["observations"])
            results.append(dict(name=name, ok=passed, **fit))
        except ValueError as exc:
            results.append(dict(name=name, ok=False, error=str(exc)))
    return dict(ok=all(r["ok"] for r in results), landmarks=results, sigma_px=sigma_px,
                max_error_px=max_error_px)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("match")
    parser.add_argument("--sigma-px", type=float, default=1.)
    parser.add_argument("--max-error-px", type=float, default=2.)
    try:
        report = triangulate(**vars(parser.parse_args()))
        print(json.dumps(report, allow_nan=False))
        return 0 if report["ok"] else 1
    except (ValueError, OSError, OverflowError) as exc:
        print(json.dumps(dict(ok=False, error=str(exc))), file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
