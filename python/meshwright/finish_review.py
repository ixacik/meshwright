"""Inspect a material at a saved pixel and export matched diagnostic views."""

import argparse
import json
import math
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from . import MeshError, Session, _CLI
from .blender import _compile, _named_shot, export


def _revision(cli, source):
    proc = subprocess.run([cli, "history", source, "revision"], capture_output=True, text=True)
    if proc.returncode:
        raise ValueError(proc.stderr or proc.stdout)
    return json.loads(proc.stdout)["revision"]


def _shot_camera(cli, source, shot, width):
    with tempfile.TemporaryDirectory() as work:
        _, shots, _ = _compile(source, cli, Path(work)/"scene.glb", 0)
    view, _, w, h = _named_shot(shots, shot, width, None)
    if max(w, h) > 1536 and width is None:
        _, _, w, h = _named_shot(shots, shot, int(w*1536/max(w, h)), None)
    if not 64 <= min(w, h) <= max(w, h) <= 1536:
        raise ValueError("Choose a shot width giving both dimensions in 64..1536")
    # Cycles fits the horizontal sensor. Preserve the same focal length in
    # pixels on the native square sensor, then crop the shorter dimension.
    frame = max(w, h)
    view["fov"] = math.degrees(2*math.atan(math.tan(math.radians(view["fov"]/2))*frame/w))
    view.update(width=frame, crop=[(frame-w)//2, (frame-h)//2, w, h])
    return view, w, h


def review(source, out, *, view=None, shot=None, width=None, cycles=False, photo=None,
           pixel=None, samples=16, cli=None):
    if bool(shot) == bool(view) or (photo and (shot or not cycles)):
        raise ValueError("Choose a saved view or a native shot. --photo requires --cycles and --view.")
    cli = cli or os.environ.get("MESHWRIGHT_CLI") or _CLI
    source, out = Path(source).resolve(strict=True), Path(out).absolute()
    stamp = _revision(cli, source)
    if shot:
        camera, w, h = _shot_camera(cli, source, shot, width)
    else:
        camera = json.loads(Path(view).read_text())
        if not isinstance(camera, dict) or camera.get("crop") or camera.get("viewport") or camera.get("fit_fov"):
            raise ValueError("Use an uncropped resolved survey or save-view camera")
        w = h = width if width is not None else camera.get("width", 900)
        if type(w) is not int or not 64 <= w <= 1536:
            raise ValueError("Choose a width in 64..1536")
        camera["width"] = w
    x, y = pixel if pixel is not None else (w//2, h//2)
    if not (0 <= x < w and 0 <= y < h):
        raise ValueError("Pixel outside the requested frame")
    out.mkdir(parents=True, exist_ok=False)
    path = out/"camera.json"
    path.write_text(json.dumps(camera, allow_nan=False))
    images = {}
    with Session(source, cli=cli) as session:
        hit = session.pick(x, y, view=path)
        for mode in ("glossy-black", "studio-reflections", "albedo", "roughness", "normals", "uv", "beauty"):
            result = session.render([path], out/mode, mode=mode)
            images[mode] = result["views"][0]["image"]
    report = dict(ok=hit.get("hit", False), pixel=[x, y], dimensions=[w, h],
                  source_revision=stamp, pick=hit, views=images,
                  warnings=list(hit.get("finish", {}).get("warnings", [])))
    if cycles:
        data = export(source, output=out/"blender", render=True, samples=samples, cli=cli,
                      shot=shot, view=None if shot else path, photo=photo, width=w, height=h)
        images["cycles"] = data["png"]
        report["cycles"] = data
        for entry in data["finish_overrides"].values():
            if entry["source"] == hit.get("material"):
                report["warnings"].extend(entry["warnings"])
                if entry["replaces"]:
                    report["warnings"].append("cycles_replaces_authored_inputs")
                report["picked_override"] = entry
    if stamp != _revision(cli, source):
        raise ValueError("The model changed during review. Repeat on a stable revision.")
    report["manifest"] = str(out/"finish.json")
    Path(report["manifest"]).write_text(json.dumps(report, indent=2, allow_nan=False))
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source")
    parser.add_argument("--out", required=True, help="New directory for all review artifacts")
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--view")
    group.add_argument("--shot")
    parser.add_argument("--pixel", type=int, nargs=2)
    parser.add_argument("--width", type=int)
    parser.add_argument("--cycles", action="store_true")
    parser.add_argument("--photo")
    parser.add_argument("--samples", type=int, default=16)
    try:
        report = review(**vars(parser.parse_args()))
        print(json.dumps(report, allow_nan=False))
        return 0 if report["ok"] else 1
    except (MeshError, OSError, ValueError, OverflowError) as exc:
        print(json.dumps(dict(ok=False, error=str(exc))), file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
