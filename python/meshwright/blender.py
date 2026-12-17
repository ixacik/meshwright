"""Compile a Meshwright asset and run Blender in an isolated background process."""

import argparse
from hashlib import sha256
import json
import math
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
import time

from . import MeshError, _CLI
from .photography import InvalidPlan, load_plan


def _executable(blender):
    name = blender or os.environ.get("BLENDER") or "blender"
    binary = shutil.which(name)
    if not binary and name == "blender":
        binary = shutil.which("/Applications/Blender.app/Contents/MacOS/Blender")
    if not binary:
        raise ValueError(f"Cannot find {name}. Install Blender or set BLENDER to its executable.")
    return binary


def _compile(source, cli, destination, groom_scale):
    proc = subprocess.run([cli or os.environ.get("MESHWRIGHT_CLI") or _CLI, "live-glb", source,
                           "--groom", destination.parent, str(groom_scale)],
                          capture_output=True)
    diagnostics = proc.stderr.decode(errors="replace").strip()
    try:
        report = json.loads(diagnostics.splitlines()[-1])
    except (ValueError, IndexError):
        raise MeshError({"error": diagnostics or "Missing compiler output"}) from None
    if proc.returncode:
        raise MeshError(report)
    # Blender truncates long names and resolves collisions by appending .001.
    # Preserve the exact compiler IDs in imported custom properties.
    glb = proc.stdout
    length, kind = struct.unpack_from("<I4s", glb, 12)
    if glb[:4] != b"glTF" or kind != b"JSON":
        raise ValueError("Expected a GLB from Meshwright")
    model = json.loads(glb[20:20+length])
    # The binary chunk follows the JSON payload and its own 8-byte header.
    # Resolve each image index to a content hash. Merely adding an unrelated
    # texture can renumber existing indices without changing a finish.
    pixels = memoryview(glb)[28+length:]
    hashes = []
    for image in model.get("images", []):
        view = model["bufferViews"][image["bufferView"]]
        start = view.get("byteOffset", 0)
        hashes.append(sha256(pixels[start:start+view["byteLength"]]).hexdigest())

    def content(obj):
        if not isinstance(obj, dict):
            return obj
        props = {k: content(v) for k, v in obj.items()}
        for key, value in props.items():
            if key.endswith("Texture") and isinstance(value, dict) and "index" in value:
                value["index"] = hashes[model["textures"][value["index"]]["source"]]
        return props

    for material in model["materials"]:
        digest = sha256(json.dumps(content(material), sort_keys=True).encode()).hexdigest()
        material.setdefault("extras", {})["mw_fingerprint"] = digest
    for key, prop in [("nodes", "mw_id"), ("materials", "mw_material")]:
        for item in model[key]:
            item.setdefault("extras", {})[prop] = item["name"]
    data = json.dumps(model, separators=(",", ":"), ensure_ascii=False).encode()
    data += b" " * (-len(data) % 4)
    with destination.open("wb") as stream:
        stream.write(struct.pack("<4sIII4s", b"glTF", 2, len(glb)+len(data)-length, len(data), kind))
        stream.write(data)
        stream.write(memoryview(glb)[20+length:])
    return report["dependencies"], model.get("extras", {}).get("mw_shots", {}), report["grooms"]


def _named_shot(shots, name, width, height):
    if name not in shots:
        raise InvalidPlan(f"Unknown shot '{name}'. Available shots: {', '.join(shots) or 'none'}")
    spec = {k: v for k, v in shots[name].items() if v is not None}
    sensor = spec.get("sensor", 36)
    view = {k: spec[k] for k in ("position", "target", "up") if k in spec}
    view["fov"] = math.degrees(2 * math.atan(sensor / (2 * spec.get("lens", 60))))
    optics = {k: spec[k] for k in ("focus", "f_stop", "blades", "exposure") if k in spec}
    plan = {"camera": dict(optics, sensor_mm=sensor)}
    plan["floor"] = {k: spec[k] for k in ("ground", "roughness", "backdrop", "floor_y") if k in spec}
    plan["volumes"] = [{k: v for k, v in box.items() if v is not None}
                       for box in spec.get("volumes", [])]
    if "ambient" in spec:
        plan["ambient"] = spec["ambient"]
    if spec["lights"]:
        plan["lights"] = [{k: v for k, v in light.items() if v is not None}
                          for light in spec["lights"]]
    if spec.get("materials"):
        plan["materials"] = {}
        for material, recipe in spec["materials"].items():
            layer = dict(recipe)
            for key, units, factor in (("grain", "grain_mm", 1e3), ("relief", "relief_um", 1e6)):
                if key in layer:
                    layer[units] = layer.pop(key)*factor
            plan["materials"][material] = layer
    original = spec.get("width", 1024)
    w = width if width is not None else original
    h = height if height is not None else round(w * spec.get("height", original) / original)
    if not (64 <= w <= 16384 and 64 <= h <= 16384):
        raise InvalidPlan("Shot dimensions must be 64..16384")
    return view, plan, w, h


def _stamp(path):
    try:
        info = Path(path).stat()
        return info.st_mtime_ns, info.st_size
    except FileNotFoundError:
        return None


def export(source, output=None, *, render=False, png=None, update=None, studio="product",
           width=None, height=None, samples=64, angle=None, view=None, hdr=None,
           transparent=False, gpu=False, refresh_materials=False, reframe=False,
           keep_materials=False, blender=None, cli=None, photo=None, shot=None, groom_scale=1.0):
    """Export at full detail. Reuse an existing managed scene only with explicit update."""
    binary = _executable(blender)
    source = Path(source).resolve(strict=True)
    if update:
        blend = Path(update).resolve(strict=True)
        if output or blend.suffix.lower() != ".blend":
            raise ValueError("Use --update FILE.blend by itself, without --out")
    else:
        folder = Path(output or Path("out") / (source.stem + "-blender")).resolve()
        blend = folder / (source.stem + ".blend")
        if blend.exists():
            raise ValueError(f"{blend} already exists. Use --update {blend} or choose another --out.")
    if studio not in ("product", "softbox", "automotive"):
        raise ValueError(f"Unknown studio {studio}")
    if keep_materials and refresh_materials:
        raise ValueError("Choose either --keep-materials or --refresh-materials")
    if view and angle is not None:
        raise ValueError("Choose either --view or --angle")
    if shot and (view or angle is not None or photo):
        raise ValueError("--shot already supplies a camera and lighting. Omit --view, --angle and --photo")
    if not 0 <= groom_scale <= 1:
        raise ValueError("--groom-scale needs a number in 0..1")
    requested_size = width, height
    camera = json.loads(Path(view).read_text(encoding="utf-8")) if view else None
    if view and (not isinstance(camera, dict) or not {"position", "target"} <= camera.keys()):
        raise ValueError("A view requires position and target")
    if camera and (camera.get("crop") or camera.get("fit_fov")):
        raise ValueError("Use a resolved camera without crop or fit_fov")
    plan = load_plan(photo, camera) if photo else None
    width = width if width is not None else (camera or {}).get("width", 1024)
    if camera and "viewport" in camera:
        viewport = camera["viewport"]
        if not isinstance(viewport, dict) or set(viewport) != {"height", "pan"}:
            raise ValueError("A viewport requires height and pan")
        if not all(type(v) is int and 64 <= v <= 16384 for v in (camera.get("width"), viewport["height"])):
            raise ValueError("Invalid viewport dimensions")
        pan = viewport["pan"]
        if not (isinstance(pan, list) and len(pan) == 2 and
                all(type(v) in (float, int) and math.isfinite(v) for v in pan)):
            raise ValueError("Invalid viewport pan")
        if height is None:
            height = round(width * viewport["height"] / camera["width"])
    height = height if height is not None else width
    if not (64 <= width <= 16384 and 64 <= height <= 16384 and 1 <= samples <= 16777216):
        raise ValueError("Use dimensions between 64 and 16384 and positive Cycles samples")
    image = Path(png).resolve() if png else blend.with_suffix(".png") if render else None
    if image and (image.suffix.lower() != ".png" or image == source):
        raise ValueError("Expected a .png output path")
    original = _stamp(blend)
    with tempfile.TemporaryDirectory() as work:
        work = Path(work)
        deps, shots, grooms = _compile(source, cli, work / "scene.glb", groom_scale)
        if shot:
            camera, plan, width, height = _named_shot(shots, shot, *requested_size)
        deps = sorted({str(source), *deps, *(str(Path(p).resolve()) for p in (view, hdr, photo) if p)})
        if image and str(image) in deps:
            raise ValueError("PNG output would overwrite an input file")
        blend.parent.mkdir(parents=True, exist_ok=True)
        if image:
            image.parent.mkdir(parents=True, exist_ok=True)
        # Stage each output on its own filesystem. A failed render or canceled
        # invocation must leave the last successful scene and preview intact.
        with tempfile.TemporaryDirectory(dir=blend.parent) as stage, \
                tempfile.TemporaryDirectory(dir=image.parent if image else work) as previews:
            staged = Path(stage) / blend.name
            preview = Path(previews) / image.name if image else None
            settings = dict(source=str(source), update=bool(update), studio=studio,
                            width=width, height=height, samples=samples, angle=angle or [33, 19],
                            view=camera, hdr=str(Path(hdr).resolve(strict=True)) if hdr else None,
                            transparent=transparent, gpu=gpu, refresh=refresh_materials,
                            keep=keep_materials, photo=plan, grooms=grooms,
                            recipe_origin=("shot:"+shot if shot else str(Path(photo).resolve()) if photo else None),
                            reframe=bool(reframe or angle is not None or view or shot or
                                         (plan and {"camera", "lights", "ambient"} & plan.keys())),
                            staged=str(staged), shot=str(preview) if preview else None,
                            png=str(image) if image else None)
            config = work / "config.json"
            config.write_text(json.dumps(settings, allow_nan=False), encoding="utf-8")
            cmd = [binary, "-b", "--factory-startup", "--disable-autoexec"]
            if update:
                cmd.append(blend)
            cmd += ["--python-exit-code", "1", "-P", Path(__file__).with_name("_cycles.py"),
                    "--", config]
            proc = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
            result = work / "result.json"
            if proc.returncode or not result.is_file():
                raise MeshError({"error": proc.stdout[-2000:].decode(errors="replace").strip()
                                 or f"Blender exited with status {proc.returncode}"})
            report = json.loads(result.read_text(encoding="utf-8"))
            if _stamp(blend) != original:
                raise ValueError(f"{blend} changed during export. Retry to include those edits.")
            if image:
                os.replace(preview, image)
            os.replace(staged, blend)
    return dict(ok=True, source=str(source), blend=str(blend), png=str(image) if image else None,
                dependencies=deps, shot=shot, shots=list(shots),
                strands={b["host"]: b["count"] for b in grooms}, **report)


def _watch(source, **options):
    inputs = (source, options["view"], options["hdr"], options["photo"])
    paths = {str(Path(p).resolve()) for p in inputs if p}
    while True:
        started = time.time_ns()
        before = {path: _stamp(path) for path in paths}
        try:
            result = export(source, **options)
        except (MeshError, FileNotFoundError, InvalidPlan) as exc:
            report = exc.report if isinstance(exc, MeshError) else {"error": str(exc)}
            paths.update(report.get("dependencies", []))
            print(json.dumps(dict(report, ok=False)), file=sys.stderr, flush=True)
        else:
            print(json.dumps(result), flush=True)
            paths = set(result["dependencies"])
            options.update(update=result["blend"], output=None)
        for path in paths:
            if path not in before:
                stamp = _stamp(path)
                # Changes to a newly discovered include during Blender's work
                # must also trigger another pass.
                before[path] = stamp if not stamp or stamp[0] <= started else None
        while all(_stamp(path) == before[path] for path in paths):
            time.sleep(0.6)


def main():
    parser = argparse.ArgumentParser(prog="mw blender", description=__doc__)
    parser.add_argument("source")
    parser.add_argument("png", nargs="?", help="Render a PNG at this path")
    parser.add_argument("--out", dest="output", help="Directory for a new scene")
    parser.add_argument("--update", help="Update a previously exported .blend in place")
    parser.add_argument("--engine", choices=["cycles"], help=argparse.SUPPRESS)
    parser.add_argument("--studio", choices=["product", "softbox", "automotive"], default="product")
    parser.add_argument("--angle", type=float, nargs=2, metavar=("AZ", "EL"))
    parser.add_argument("--view", help="Meshwright saved camera JSON")
    parser.add_argument("--shot", help="Named camera and lighting declared in the asset")
    parser.add_argument("--groom-scale", type=float, default=1.0,
                        help="Fraction of authored strand density for a study (0..1, default 1)")
    parser.add_argument("--photo", help="Cycles photography JSON with camera, lights and materials")
    parser.add_argument("--hdr", help="Environment image to pack into the scene")
    parser.add_argument("--blender", help="Override the Blender executable")
    for option in ("width", "height", "samples"):
        parser.add_argument("--" + option, type=int, default=64 if option == "samples" else None)
    for option, description in [
            ("render", "Also render a PNG with Cycles"),
            ("gpu", "Prefer GPU rendering, fall back to CPU"),
            ("transparent", "Hide the backdrop and enable RGBA"),
            ("refresh-materials", "Replace material edits with the current source materials"),
            ("keep-materials", "Retain edits by part and finish name even if texture data changed"),
            ("reframe", "Refit the studio and camera to changed geometry"),
            ("live", "Watch source and includes and refresh the saved scene")]:
        parser.add_argument("--" + option, action="store_true", help=description)
    options = vars(parser.parse_intermixed_args())
    options.pop("engine")
    live = options.pop("live")
    try:
        if live:
            _watch(**options)
        else:
            print(json.dumps(export(**options)))
    except KeyboardInterrupt:
        return 130
    except (MeshError, OSError, ValueError) as exc:
        report = exc.report if isinstance(exc, MeshError) else {"error": str(exc)}
        print(json.dumps(dict(report, ok=False)), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
