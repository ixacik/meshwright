"""Measure edited snapshots and verify them against fresh processes. No dependencies."""
import argparse
import json
import math
from pathlib import Path
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
BINARY = ROOT / "target/release/meshwright"
SOURCE = """asset EditBench:
    body=material("#cfc9bc")
    print=material("#ffffff",size=[60mm,20mm],density=12000)
        .mask("word",text="Type",font_size=SIZE,at=[0.6,0.65],color="#000000")
    panel=box(60mm,3mm,20mm).material(print).uv("top")
    badge=box(3mm,1mm,4mm).material(body).attach(panel.ink(0.25,0,1,1,0.5)).offset(x=-18mm)
    housing=box(54mm,7mm,4mm).material(body).offset(y=6mm,z=POS)
    socket=box(12mm,5mm,10mm).material(body).offset(z=-15mm)
    cap=box(WIDTH,9mm,17mm,0.7mm).material(body).dish(0.45mm).offset(x=-40mm,z=40mm)
    for x in range(10):
        row=box(17mm,9mm,17mm,0.7mm).material(body).dish(0.45mm).offset(x=x*19mm,z=40mm)
    pad=box(6mm,2mm,4mm).material(body).offset(x=27mm,y=3mm,z=2mm)
    lip=box(10mm,2mm,4mm).material(body).offset(x=27mm,y=2mm)
"""
PLAN = {
    "zones": [{"name": "Socket", "view": {"position": [0, 0.2, -0.015], "target": [0, 0, -0.015],
        "up": [0, 0, -1], "width": 128, "projection": "orthographic",
        "span": 0.04, "crop": [60, 60, 8, 8]}, "allow": ["socket"]}],
    "access": [{"name": "Travel", "parts": ["socket"], "size": [0.006, 0.006],
                "depth": 0.025, "against": ["housing"]}],
    "alignments": [{"name": "Baseline", "host": "panel", "body": ["badge"],
                    "ink": [[0.25, 0], [1, 1]], "tolerance": 0.0001}],
    "profiles": [{"name": "Dish", "parts": ["cap", "row*"], "fraction": 0.5,
                  "max_roll_deg": 0.5, "sag": [0.00002, 0.0005]}],
    "clearance_groups": [{"name": "Bezel", "parts": ["panel", "pad"], "against": ["lip"]}]
}


def summarize(data):
    def percentile(q):
        return round(sorted(data)[math.ceil(len(data) * q) - 1], 2)
    return {"p50": percentile(0.5), "p95": percentile(0.95)}


def run(folder, count):
    file = folder / "edit.mesh"
    file.with_suffix(".review.json").write_text(json.dumps(PLAN))
    edits = {"housing": ("POS", ["-15mm", "-28mm"]), "key": ("WIDTH", ["19mm", "17mm"]),
             "typography": ("SIZE", ["7mm", "5mm"])}
    state = {k: options[1] for k, options in edits.values()}

    def save():
        text = SOURCE
        for key, value in state.items():
            text = text.replace(key, value)
        file.write_text(text)

    def send(op, **fields):
        worker.stdin.write(json.dumps(dict(op=op, **fields)) + "\n")
        worker.stdin.flush()
        line = worker.stdout.readline()
        result = json.loads(line)
        if "error" in result:
            raise RuntimeError(result["error"])
        return result, len(line.encode())

    def clean(*args):
        p = subprocess.run([BINARY, *args], stdout=subprocess.PIPE, check=False)
        return json.loads(p.stdout)

    def observations(report):
        payload = json.dumps({k: report[k] for k in ("ok", "coverage", "geometry_checks", "views")})
        return payload.replace(str(folder / "warm"), "$OUT").replace(str(folder / "cold"), "$OUT")

    save()
    with subprocess.Popen([BINARY, "agent", file], text=True, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as worker:
        baseline, _ = send("reload")
        send("review", out=str(folder / "warm"))
        records = {key: [] for key in edits}
        for i in range(count):
            for name, (key, options) in edits.items():
                state[key] = options[i % 2]
                save()
                start = time.perf_counter()
                reload, n = send("reload")
                rev = reload["revision"]
                render, m = send("render", views=["hero"], width=192, out=str(folder / "warm"), revision=rev)
                first = time.perf_counter()
                inspection, k = send("inspect", changed=True, revision=rev)
                review, r = send("review", out=str(folder / "warm"), revision=rev)
                end = time.perf_counter()
                cold_start = time.perf_counter()
                cold = clean("render", file, "--views", "hero", folder / "cold", "192")
                cold_review = clean("doctor", file, "--out", folder / "cold", "--no-closeups")["levels"][0]
                cold_time = time.perf_counter() - cold_start
                assert Path(render["views"][0]["image"]).read_bytes() == Path(cold["views"][0]["image"]).read_bytes()
                reports = [json.loads(Path(o["report"]).read_text()) for o in (review, cold_review)]
                assert observations(reports[0]) == observations(reports[1]), name
                assert inspection["instances"] and reload["reused"] and review["reused_crossing_tests"] == (1 if name=="typography" else 2), (name,reload,review["reused_crossing_tests"])
                assert review["coverage"]["visibility"]["failed"] == (i % 2 == 0)
                records[name].append(dict(first_png_ms=(first-start)*1000, complete_ms=(end-start)*1000,
                    clean_render_review_ms=cold_time*1000, response_bytes=n+m+k+r, reused_instances=reload["reused"],
                    reused_crossings=review["reused_crossing_tests"]))
        worker.stdin.close()
    print(json.dumps({"iterations_per_edit": count, "instances": baseline["instances"],
        "edits": {name: {metric: summarize([x[metric] for x in rows]) for metric in rows[0]}
                  for name, rows in records.items()}}, indent=2))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--iterations", type=int, default=20)
    args = parser.parse_args()
    if args.iterations < 1:
        parser.error("positive iteration count required")
    with tempfile.TemporaryDirectory(prefix="agent-bench-", dir=ROOT / "target") as tmp:
        run(Path(tmp), args.iterations)
