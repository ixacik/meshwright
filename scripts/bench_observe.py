"""Measure Meshwright worker startup, incremental edits and revision-local observations."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import subprocess
import tempfile
from time import perf_counter

ROOT = Path(__file__).resolve().parents[1]
BINARY = ROOT / "target/release/meshwright"
FIXTURE = """asset ObserveBench:
    radius = @R@mm
    case = material("#274458",.31)
    alloy = material("#c8c0bc",.25,.84)
    base = box(220mm,8mm,135mm,2mm).material(case)
    pad = cylinder(radius,10mm,1mm).material(alloy).attach(base.top)
    for i in range(12):
        pin = cylinder(4mm,6mm,.3mm).attach(base.top).material(alloy)
            .offset(x=i*16mm-88mm,z=50mm)
"""
OPERATIONS = ("cold_load", "reload", "edited_reload", "query", "observe")
METRICS = {f"{name}_ms" for name in OPERATIONS} | {
    "edit_to_observation_ms", "response_bytes", "observe_response_bytes", "json_bytes", "png_bytes"
}


def summarize(values):
    samples = sorted(values)
    return {f"p{q}": samples[math.ceil(q * len(samples) / 100) - 1] for q in (50, 95)}


def iteration(binary, directory, width, reverse):
    file = directory / "bench.mesh"
    out = directory / "report"
    initial, edited = (34, 24) if reverse else (24, 34)
    file.write_text(FIXTURE.replace("@R@", str(initial)))
    row = {"response_bytes": 0}
    revision = 0

    def request(name, op, start=None, **args):
        nonlocal revision
        if start is None:
            start = perf_counter()
        data = json.dumps(dict(op=op, revision=revision, **args)).encode() + b"\n"
        worker.stdin.write(data)
        worker.stdin.flush()
        line = worker.stdout.readline()
        if not line:
            raise RuntimeError(f"{op}: worker produced no JSON")
        result = json.loads(line)
        row[f"{name}_ms"] = (perf_counter() - start) * 1000
        row["response_bytes"] += len(line)
        if name == "observe":
            row["observe_response_bytes"] = len(line)
        if op == "reload":
            revision += 1
        if result.get("ok") is False or "error" in result or result["revision"] != revision:
            raise RuntimeError(f"{op}: failed or stale response {result}")
        return result

    start = perf_counter()
    with subprocess.Popen([binary, "agent", file], cwd=directory,
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE) as worker:
        baseline = request("cold_load", "reload", start, compact=True)
        warm = request("reload", "reload", compact=True)
        edit_start = perf_counter()
        file.write_text(FIXTURE.replace("@R@", str(edited)))
        changed = request("edited_reload", "reload", compact=True)
        query = request("query", "find", changed=True, near="base.top", limit=3)
        report = request("observe", "observe", changed=True, width=width,
                         closeups=False, out=str(out))
        row["edit_to_observation_ms"] = (perf_counter() - edit_start) * 1000

    # Check that incremental reuse and visible change actually happened.
    if (worker.returncode or warm["changed_count"] or changed["changed_count"] != 1
            or changed["reused"] < 1 or [p["id"] for p in query["parts"]] != ["pad"]):
        raise RuntimeError(f"unexpected edit or reuse: {warm}, {changed}, {query}")
    survey = report["survey"]
    if (not survey["previous"] or survey["focus"] != "pad"
            or not any(v["changed_pixels"] > 0 for v in survey["views"])
            or not Path(survey["sheet"]).read_bytes().startswith(b"\x89PNG\r\n\x1a\n")):
        raise RuntimeError("expected a changed pad and previous/current PNG comparison")
    for suffix in ("json", "png"):
        files = list(out.rglob("*." + suffix))
        row[f"{suffix}_bytes"] = sum(f.stat().st_size for f in files)
    row["instances"] = baseline["instances"]
    row["reused"] = changed["reused"]
    return row


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=BINARY)
    parser.add_argument("--iterations", type=int, default=20)
    parser.add_argument("--width", type=int, default=192)
    parser.add_argument("--budget", metavar="METRIC=MAX", action="append", default=[],
                        help="fail when a p95 exceeds the limit, repeatable. Metrics: "
                        + ", ".join(sorted(METRICS)))
    args = parser.parse_args()
    if args.iterations < 1 or not 128 <= args.width <= 768:
        parser.error("use positive iterations and width 128..768")
    budgets = {}
    for pair in args.budget:
        name, _, raw = pair.partition("=")
        try:
            value = float(raw)
        except ValueError:
            parser.error(f"invalid limit {pair}")
        if name not in METRICS or name in budgets or not math.isfinite(value) or value < 0:
            parser.error(f"invalid or duplicate budget {pair}. See --help for metrics.")
        budgets[name] = value
    binary = args.binary.resolve()
    if not binary.is_file():
        parser.error("build the release engine with cargo build --release --locked first")

    binary_digest = hashlib.sha256(binary.read_bytes()).hexdigest()
    rows = []
    for i in range(args.iterations):
        with tempfile.TemporaryDirectory(prefix="mw-observe-") as tmp:
            rows.append(iteration(binary, Path(tmp), args.width, i % 2))
    if hashlib.sha256(binary.read_bytes()).hexdigest() != binary_digest:
        raise RuntimeError("engine binary changed during benchmark. Rerun after rebuilding.")
    summary = {k: summarize([row[k] for row in rows]) for k in sorted(rows[0])}
    violations = {k: {"max": v, "p95": summary[k]["p95"]}
                  for k, v in budgets.items() if summary[k]["p95"] > v}
    print(json.dumps({
        "ok": not violations, "iterations": len(rows), "width": args.width,
        "fixture_sha256": hashlib.sha256(FIXTURE.encode()).hexdigest(),
        "binary_sha256": binary_digest,
        "metrics": summary, "p95_budgets": budgets, "exceeded": violations,
    }, indent=2))
    if violations:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
