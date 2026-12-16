"""Reproject a nominal quarter or test the stored synthetic measurements."""
import argparse
import json
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
PLAN = HERE / "match.json"
MODEL = HERE / "FrontQuarter.mesh"
CAMERAS = {
    "front": [0.47, 1.4, 4.2],
    "above": [1.1, 3.4, 2.1],
    "oblique": [2.45, 1.58, 3.44],
}
# Stay inboard of the lamp cut at the forward stations. Sample both sides of
# the transition even where no guide intersection lies on the cross-section.
INNER = [0, 1 / 6, 0.30, 1 / 3, 0.36, 0.38, 0.40, 0.42]
FULL = INNER + [0.5, 2 / 3, 5 / 6, 1]
LINES = {
    "brow": [(u, 0.32) for u in INNER],
    "valley": [(u, 0.38) for u in INNER],
    "transition": [(u, 0.43) for u in FULL],
    "shoulder": [(u, 0.50) for u in FULL],
    "crest": [(2 / 3, v) for v in (0.50, 2 / 3, 5 / 6, 1)],
}


def run(*args):
    result = subprocess.run([ROOT / "target/release/meshwright", *args], cwd=ROOT,
                            capture_output=True, text=True)
    if result.returncode:
        raise RuntimeError(result.stderr + result.stdout)
    return json.loads(result.stdout)


def literal(source, name):
    hits = list(re.finditer(rf"^[ \t]*{name}[ \t]*=[ \t]*([0-9.]+)mm\b", source, re.M))
    if len(hits) != 1:
        raise ValueError(f"Expected one literal {name} assignment in mm")
    return hits[0]


def generate(source, folder):
    controls = []
    for name in ("crown", "fender"):
        value = float(literal(source, name)[1])
        controls.append({"name": name, "min": value - 40, "max": value + 40})
    lines = {name: [f"bonnet.surface({u:.7f},{v:.7f})" for u, v in points]
             for name, points in LINES.items()}
    landmarks = [{"name": a, "anchor": a, "pixel": [0, 0]}
                 for a in dict.fromkeys(a for anchors in lines.values() for a in anchors)]
    views = []
    camera_file = folder / "camera.json"
    for name, position in CAMERAS.items():
        camera = {"position": position, "target": [0.45, 0.53, 1.49], "width": 800, "fov": 36}
        camera_file.write_text(json.dumps(dict(camera, landmarks=landmarks)))
        # Use the compiler's camera and final tessellated anchors. The zero
        # reference is ignored. Only the predicted pixel is included.
        report = run("compare", MODEL, camera_file)
        pixels = {p["name"]: [round(n, 3) for n in p["projected_px"]]
                  for p in report["landmarks"]}
        curves = [{"name": line, "anchors": anchors, "pixels": [pixels[a] for a in anchors]}
                  for line, anchors in lines.items()]
        views.append({"name": name, "camera": camera, "holdout": name == "oblique",
                      "curves": curves})
    return {"controls": controls, "target_px": 0.25, "views": views}


def verify(source, folder, plan):
    baseline = run("fit-shape", MODEL, plan)
    if baseline["initial_rms_px"] > 0.01 or not baseline["all_views_pass"]:
        raise RuntimeError("Stored projections disagree with the nominal shape")
    # Use a private copy. The nominal source and live review stay unchanged.
    for sibling in ("f40", "materials"):
        (folder / sibling).symlink_to(HERE.parent / sibling, target_is_directory=True)
    project = folder / HERE.name
    project.mkdir()
    for path in HERE.glob("*.mesh"):
        if path != MODEL:
            shutil.copyfile(path, project / path.name)
    hit = literal(source, "crown")
    nominal = float(hit[1])
    trial = project / MODEL.name
    trial.write_text(source[:hit.start(1)] + f"{nominal - 20:g}" + source[hit.end(1):])
    result = run("fit-shape", trial, plan)
    edits = {c["name"]: c for c in result["controls"]}
    if (result["initial_rms_px"] <= result["target_px"] or not result["all_views_pass"]
            or abs(edits["crown"]["value"] - nominal) > 0.1
            or edits["fender"]["initial"] != edits["fender"]["value"]):
        raise RuntimeError(f"Synthetic crown recovery failed: {edits}")
    print(f"Crown {nominal - 20:g} → {nominal:g} mm, training RMS "
          f"{result['initial_rms_px']:.4f} → {result['rms_px']:.4f} px. "
          "All views passed, including the oblique holdout.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="replace match.json after validation")
    args = parser.parse_args()
    subprocess.run(["cargo", "build", "--release", "--locked"], cwd=ROOT, check=True)
    source = MODEL.read_text()
    with tempfile.TemporaryDirectory() as work:
        folder = Path(work)
        plan = PLAN
        if args.write:
            plan = folder / PLAN.name
            plan.write_text(json.dumps(generate(source, folder), indent=2) + "\n")
        verify(source, folder, plan)
        if args.write:
            if MODEL.read_text() != source:
                raise RuntimeError("Source changed during calibration. Repeat from a stable revision.")
            PLAN.write_text(plan.read_text())


if __name__ == "__main__":
    main()
