"""Fit one loft station to measured silhouette limits and review the resulting proposal."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import subprocess
import sys

from . import MeshError, _CLI


_MM = {"um": .001, "mm": 1., "cm": 10., "m": 1000.}


def _run(binary, *args):
    proc = subprocess.run([binary, *args], capture_output=True, text=True)
    try:
        data = json.loads(proc.stdout or proc.stderr)
    except ValueError as exc:
        raise ValueError((proc.stderr or proc.stdout).strip() or "missing compiler output") from exc
    if proc.returncode:
        raise MeshError(data)
    return data


def _measure(report):
    checks = json.loads(Path(report).read_text(encoding="utf-8"))["geometry_checks"]
    rows = []
    for c in checks:
        if c["kind"] == "silhouette":
            rows.extend(dict(r, part=c["part"], axis=c["axis"], tolerance_mm=c["tolerance_mm"])
                        for r in c["stations"])
    if not rows:
        raise ValueError("the review plan needs at least one silhouette")
    return rows


def _error(row):
    return max(abs(v) for v in row["error_mm"])


def _control(rows, target, label):
    def unique(matches, description):
        if len(matches) != 1:
            raise ValueError(f"expected one {description}, found {len(matches)}. "
                             "Inspect handles and provide --control LABEL for a direct span control.")
        return matches[0]

    if label:
        chosen = unique([c for c in rows if label in (c["name"], c.get("label"))], label)
    else:
        heights = [c for c in rows if ".station[" in c.get("label", "")
                   and c["label"].endswith(".height") and c["unit"] in _MM
                   and abs(c["value"]*_MM[c["unit"]]-target["height_mm"]) < .0001]
        height = unique(heights, "loft station at this local height")
        field = "width" if target["axis"] == "x" else "depth"
        key = height["label"].rsplit(".", 1)[0] + "." + field
        chosen = unique([c for c in rows if c.get("label") == key
                         and c["source"].rsplit(":", 1)[0] == height["source"].rsplit(":", 1)[0]], key)
    if chosen["unit"] not in _MM:
        raise ValueError("the control must be a length with explicit units")
    return chosen


def fit(source, plan, out, *, control=None, protect=(), max_step_mm=100., cli=None):
    """Make one bounded direct-span proposal, never modifying the input files."""
    if not math.isfinite(max_step_mm) or max_step_mm <= 0:
        raise ValueError("max_step_mm must be finite and positive")
    source = Path(source).resolve(strict=True)
    plan = Path(plan).resolve(strict=True)
    out = Path(out).absolute()
    out.mkdir()
    binary = cli or os.environ.get("MESHWRIGHT_CLI") or _CLI
    plan_bytes = plan.read_bytes()
    revision = _run(binary, "history", source, "revision")["revision"]
    baseline = _run(binary, "review", source, plan, out/"baseline")
    rows = _measure(baseline["report"])
    result = dict(ok=False, source=str(source), source_revision=revision, committed=False,
                  plan=str(plan), plan_sha256=hashlib.sha256(plan_bytes).hexdigest(),
                  baseline=baseline["report"], stations=len(rows), prepare_args=None)

    def finish(state, **fields):
        if (plan.read_bytes() != plan_bytes
                or _run(binary, "history", source, "revision")["revision"] != revision):
            raise ValueError("source or reference plan changed during fitting")
        result.update(state=state, **fields)
        (out/"fit.json").write_text(json.dumps(result, indent=2, allow_nan=False)+"\n", encoding="utf-8")
        return result

    missing = [r for r in rows if r.get("missing")]
    if missing:
        return finish("missing_section", missing=missing)
    index = max(range(len(rows)), key=lambda i: _error(rows[i])-rows[i]["tolerance_mm"])
    target = rows[index]
    result.update(before=target, before_error_mm=_error(target))
    if _error(target) <= target["tolerance_mm"]+.0001:
        return finish("within_tolerance" if baseline["ok"] else "blocked_by_review", ok=baseline["ok"])

    # A span changes opposite edges equally. Do not spend a width change on a
    # centreline error which needs an independent lateral control.
    if abs(target["center_correction_mm"]) > target["tolerance_mm"]+.0001:
        return finish("needs_center_control")
    handles = _run(binary, "handles", source, target["part"])
    if handles.get("source_revision", revision) != revision:
        raise ValueError("stale handle discovery")
    c = _control(handles["controls"], target, control)
    scale = _MM[c["unit"]]
    delta = max(-max_step_mm, min(max_step_mm, target["width_correction_mm"]))
    raw = c["value"] + delta/scale
    value = max(c["min"], min(c["max"], raw))
    result.update(control=c.get("label", c["name"]), unit=c["unit"], previous=c["value"],
                  proposed=value, bounded=delta != target["width_correction_mm"] or value != raw,
                  control_source=c["source"], protected=list(protect))
    if value <= 0 or value == c["value"]:
        return finish("no_positive_step")
    args = ["trial", source, target["part"], f'{c["name"]}={value}', "--out", out/"trial",
            "--sections", plan]
    for part in protect:
        args.extend(["--protect", part])
    try:
        trial = _run(binary, *args)
    except MeshError as exc:
        return finish("rejected", reason=str(exc))
    if trial["source_revision"] != revision:
        raise ValueError("stale trial")
    summary = trial["sections_review"]
    measured = _measure(summary["report"])
    identity = lambda row: (row["part"], row["axis"], row["height_mm"], row.get("expected_mm"))
    if len(rows) != len(measured) or any(identity(a) != identity(b) for a,b in zip(rows, measured)):
        return finish("changed_or_missing_sections")
    after = measured[index]
    result.update(after=after, after_error_mm=_error(after), candidate=summary["report"],
                  observation=trial["observation"], changed=trial["changed"], sheet=trial["sheet"],
                  review_failures=trial["review_failures"], failed_fits=trial["failed_fits"])
    if _error(after) >= _error(target):
        return finish("no_improvement")
    if trial["blocked"] or not summary["ok"] or not trial["prepare_args"]:
        return finish("improved_but_blocked")
    return finish("verified_proposal", ok=True, prepare_args=trial["prepare_args"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source")
    parser.add_argument("plan", help="review plan containing local silhouettes")
    parser.add_argument("--out", required=True, help="new directory for all evidence")
    parser.add_argument("--control", help="explicit direct width or depth control name or label")
    parser.add_argument("--protect", action="append", default=[])
    parser.add_argument("--max-step-mm", type=float, default=100.)
    try:
        report = fit(**vars(parser.parse_args()))
        print(json.dumps(report, allow_nan=False))
        return 0 if report["ok"] else 1
    except (MeshError, OSError, ValueError, OverflowError) as exc:
        print(json.dumps(dict(ok=False, error=str(exc))), file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
