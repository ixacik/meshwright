"""Run independent, disposable LineaBar mutations and inspect actual witnesses."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
EXAMPLES = ROOT / "examples"
CASES = (
    ("baseline", None, None, None, None),
    ("sampled_details", None, None, None, None),
    ("original_seat", None, None, None, ("region_contact", "tablecup_ear")),
    ("fitted_seat", None, None, None, None),
    ("detached_end", "linea/service.mesh", "[29mm,15mm,0]", "[38mm,15mm,0]", ("region_contact", "tablecup_ear")),
    ("wide_shoulder", "linea/mill.mesh", "141mm,149mm,181mm", "141mm,209mm,181mm", ("silhouette", "grinder_case")),
    ("stretched_flank", "linea/chassis.mesh", ".material(satin)\n    stanchion",
        '.material(satin).uv("box",[8,1])\n    stanchion', ("finish_limit", "flank_1")),
    ("oversized_paint", "LineaBar.mesh", 'finish="paint",grain=0.12', 'finish="paint",grain=0.12,tile=[1,1]',
        ("finish_limit", "frame")),
    ("noisy_paint", "LineaBar.mesh", 'finish="paint",grain=0.12', 'finish="paint",grain=0.95',
        ("finish_limit", "frame")),
)


def detail_counts(binary, folder):
    requests = [{"op": "reload", "compact": True}]
    requests.extend({"op": "inspect", "group": group} for group in ("dew_", "speck_"))
    stream = "".join(json.dumps(item) + "\n" for item in requests)
    output = subprocess.run([binary, "agent", "LineaBar.mesh"], cwd=folder, input=stream,
                            capture_output=True, text=True, check=True)
    scene, dew, speck = map(json.loads, output.stdout.splitlines())
    details = dew["parts"] + speck["parts"]
    return dict(scene_triangles=scene["triangles"], detail_count=len(details),
                detail_triangles=sum(item["triangles"] for item in details))


def run(binary, folder):
    files = [Path("LineaBar.mesh"), Path("LineaBar.review.json")]
    files += [f.relative_to(EXAMPLES) for f in (EXAMPLES/"linea").glob("*.mesh")]
    originals = {f: (EXAMPLES/f).read_bytes() for f in files}
    (folder/"linea").mkdir()
    shutil.copytree(EXAMPLES/"materials", folder/"materials")
    rows = []
    for label, name, old, new, expected in CASES:
        for path, data in originals.items():
            (folder/path).write_bytes(data)
        if label in ("original_seat", "fitted_seat"):
            plan = folder / "LineaBar.review.json"
            rules = json.loads(plan.read_text())
            for contact in rules["region_contacts"]:
                contact.update(radius_mm=2, max_gap_mm=0.8, max_embed_mm=2.5)
            plan.write_text(json.dumps(rules))
            if label == "fitted_seat":
                source = folder / "linea/service.mesh"
                text = source.read_text()
                start = text.index("    ear = profile_sweep(")
                end = text.index("for i in range(3):", start)
                replacement = """    ear = fitted_handle([[25.4mm,10mm],[28mm,15mm],[31mm,25mm],[32.5mm,36mm],[33.5mm,46mm],[33mm,49mm]],
        4mm,start=39mm,end=17mm,reach=17mm,section=[7mm,8mm],flare=1.5mm,embed=1mm).material(wine)
"""
                source.write_text(text[:start] + replacement + text[end:])
        if label == "sampled_details":
            source = folder / "linea/service.mesh"
            lines = source.read_text().splitlines(keepends=True)
            edit = ".sampling(error_px=0.15,px_per_m=4000).offset("
            source.write_text("".join(
                line.replace(".offset(", edit) if line.lstrip().startswith(
                    ("dew = ellipsoid(", "speck = ellipsoid(")) else line for line in lines))
        if name:
            path = folder / name
            text = path.read_text()
            if text.count(old) != 1:
                raise ValueError(f"{label} fixture changed")
            path.write_text(text.replace(old, new))
        start = time.perf_counter()
        response = subprocess.run([binary, "review", "LineaBar.mesh", "LineaBar.review.json", label,
                                   "--strict"], cwd=folder, capture_output=True, text=True)
        report = folder/label/"review.json"
        if not report.exists():
            raise RuntimeError((response.stderr + response.stdout)[:800])
        body = json.loads(report.read_text())
        checks = body["geometry_checks"]
        failed = [c for c in checks if c.get("ok") is False]
        hits = [c for c in failed if (c["kind"], c.get("part")) == expected]
        ok = (body["ok"] and response.returncode == 0) if not expected else (
            bool(hits) and not body["ok"] and response.returncode != 0)
        if label == "original_seat":
            ok = ok and hits[0]["anchor"] == "end" and hits[0]["gap_mm"] > 2
        if label == "fitted_seat":
            roots = [c for c in checks if c["kind"] == "region_contact"]
            ok = ok and len(roots) == 2 and all(c["supported"] == 25 for c in roots)
        if label == "detached_end":
            ok = ok and hits[0]["anchor"] == "end" and any(
                c.get("anchor") == "start" and c["ok"] for c in checks)
        if label == "stretched_flank":
            ok = ok and hits[0]["fraction_over"] > .8
        if label == "oversized_paint":
            ok = ok and hits[0]["peak_repeat_mm"] > 990 and hits[0]["fraction_over"] < .02
        if label == "noisy_paint":
            ok = ok and any(c["roughness_span"] > .12 for c in hits)
        counts = detail_counts(binary, folder) if label in ("baseline", "sampled_details") else {}
        if label == "sampled_details":
            baseline = rows[0]["counts"]
            saved = baseline["detail_triangles"] - counts["detail_triangles"]
            ok = (ok and counts["detail_count"] == baseline["detail_count"] == 55
                  and 0 < counts["detail_triangles"] < baseline["detail_triangles"] / 4
                  and baseline["scene_triangles"] - counts["scene_triangles"] == saved)
        rows.append(dict(case=label, passed=ok, counts=counts, seconds=round(time.perf_counter()-start, 3),
                         blockers=body["blockers"], failures=failed,
                         evidence=[c for c in checks if c["kind"] in
                                   ("region_contact", "silhouette", "finish_limit")] if not name else []))
    return dict(ok=all(r["passed"] for r in rows), cases=rows,
                binary_sha256=sha256(binary.read_bytes()).hexdigest(),
                limits="Geometric and material regressions. Visual preference and agent token costs unmeasured.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT/"target/release/meshwright")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="mw-espresso-") as work:
        result = run(args.binary.resolve(), Path(work))
        print(json.dumps(result, indent=2))
        raise SystemExit(0 if result["ok"] else 1)
