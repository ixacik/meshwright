"""Measure checked local edits from control discovery through reversible source updates."""

import argparse
import hashlib
import json
import math
from pathlib import Path
import platform
import subprocess
import tempfile
from time import perf_counter

ROOT = Path(__file__).resolve().parents[1]
CANOPY = b"""asset Canopy:
    m = material()
    crown = 26mm
    nodes = [[0,0,0,12mm],[0,40mm,0,10mm],[-26mm,72mm,0,6mm],[crown,72mm,0,7mm]]
    frame = envelope(nodes,[[0,1],[1,2],[1,3]],radius=5mm,resolution=32).material(m)
    base = box(55mm,4mm,55mm).material(m).offset(y=-12mm)
"""
PANEL = "CoachworkStudy.mesh"
INCLUDE = "components/coachwork.mesh"


def digest(data):
    return hashlib.sha256(data).hexdigest()


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def sample(binary, root, inputs, source, part, control, target, protect):
    for name, data in inputs.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
    original = inputs[source]
    timings = {}

    def call(stage, cmd, *args, error=None):
        start = perf_counter()
        proc = subprocess.run([binary, cmd, source, *args], cwd=root,
                              capture_output=True, timeout=120)
        output = json.loads(proc.stderr if proc.returncode else proc.stdout)
        timings[stage] = (perf_counter() - start) * 1000
        if error is not None:
            require(proc.returncode != 0 and error in output.get("error", ""),
                    f"{stage} should have failed with {error!r}, got {output}")
        else:
            require(proc.returncode == 0 and output.get("ok") is True,
                    f"{stage} failed: {output}")
        return output

    def unchanged(expected):
        require((root / source).read_bytes() == expected, "unexpected source bytes")
        for name, data in inputs.items():
            if name != source:
                require((root / name).read_bytes() == data, f"edited include {name}")

    edit = f"{control}={target}"
    handles = call("handles", "handles", part)
    options = [c for c in handles["controls"] if c["name"] == control]
    require(len(options) == 1 and options[0]["changed"] > 0, "missing measured control")
    handle = options[0]
    trial = call("trial", "trial", part, edit, "--protect", protect, "--out", "trial")
    require(trial["blocked"] is False and trial["committed"] is False
            and trial["from"] == handle["value"] and trial["to"] == target,
            "trial rejected or wrong control value")
    observation = json.loads((root / trial["observation"]).read_bytes())
    revision = trial["source_revision"]
    require(observation["proposal"]["source_revision"] == revision
            and observation["survey"]["previous"] is True
            and observation["proposal"]["protected"] == [protect], "trial evidence missing")
    sheet = (root / trial["sheet"]).read_bytes()
    require(sheet.startswith(b"\x89PNG\r\n\x1a\n"), "invalid trial sheet")
    unchanged(original)

    receipt = "edit.json"
    call("protected_rejection", "history", "prepare", receipt, edit, "--expect", revision,
         "--protect", part, error="protected part")
    require(not (root / receipt).exists(), "rejected edit published a receipt")
    unchanged(original)

    plan = call("prepare", "history", "prepare", receipt, edit,
                "--expect", revision, "--protect", protect)
    require(plan["from"] == revision and plan["to"] != revision
            and plan["after"]["ok"] and plan["protected"] == [protect]
            and plan["before"]["shape"] != plan["after"]["shape"]
            and plan["after"]["shape"] == observation["fingerprint"]
            and plan["changed"] == trial["changed"] and part in trial["changed"]["parts"]
            and protect not in trial["changed"]["parts"], "trial and prepared edit disagree")
    unchanged(original)
    receipt_bytes = (root / receipt).read_bytes()
    old = f'{control} = {handle["literal"]}'.encode()
    new = f'{control} = {target}{handle["unit"]}'.encode()
    require(original.count(old) == 1, "fixture literal is ambiguous")
    edited = original.replace(old, new)
    for action, expected, side in (("apply", edited, "to"), ("undo", original, "from"),
                                   ("redo", edited, "to")):
        result = call(action, "history", action, receipt)
        require(result["action"] == action and result["revision"] == plan[side]
                and result["before"] == plan["before"] and result["after"] == plan["after"],
                f"{action} failed shape, review or revision check")
        unchanged(expected)
        require((root / receipt).read_bytes() == receipt_bytes, "receipt was modified")

    drift = INCLUDE if INCLUDE in inputs else source
    path = root / drift
    modified = path.read_bytes() + b"\n# external edit\n"
    path.write_bytes(modified)
    call("stale_rejection", "history", "undo", receipt, error="stale")
    require(path.read_bytes() == modified and (root / source).read_bytes() ==
            (edited if drift == INCLUDE else modified), "stale undo overwrote the external edit")

    timings["through_apply"] = sum(timings[k] for k in ("handles", "trial", "prepare", "apply"))
    timings["through_redo"] = timings["through_apply"] + timings["undo"] + timings["redo"]
    evidence = dict(edited_sha256=digest(edited), shape_before=plan["before"]["shape"],
                    shape_after=plan["after"]["shape"], changed=plan["changed"]["count"],
                    trial_status=trial["status"], protected=protect, stale_input=drift)
    return timings, evidence


def summarize(rows):
    result = {}
    for key in rows[0]:
        values = sorted(r[key] for r in rows)
        result[key] = {f"p{q}": round(values[math.ceil(q * len(values) / 100) - 1], 3)
                       for q in (50, 95)}
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "target/release/meshwright")
    parser.add_argument("--iterations", type=int, default=3, help="iterations per fixture")
    args = parser.parse_args()
    if args.iterations < 1:
        parser.error("--iterations must be positive")
    binary = args.binary.resolve(strict=True)
    identity = digest(binary.read_bytes())
    coachwork = {p: (ROOT / "examples" / p).read_bytes() for p in (PANEL, INCLUDE)}
    cases = [(coachwork, PANEL, "outlet_wall", "vent", 0.14, "window_cover"),
             ({"canopy.mesh": CANOPY}, "canopy.mesh", "frame", "crown", 32, "base")]
    report = dict(binary_sha256=identity, platform=platform.platform(), machine=platform.machine(),
                  iterations_per_fixture=args.iterations, fixtures={})
    for inputs, source, *params in cases:
        rows, evidence = [], None
        for index in range(args.iterations):
            with tempfile.TemporaryDirectory(prefix="mw-edit-") as work:
                timings, observed = sample(binary, Path(work), inputs, source, *params)
            require(evidence is None or evidence == observed,
                    f"{source} iteration {index + 1} diverged")
            evidence = observed
            rows.append(timings)
        report["fixtures"][source] = dict(input_sha256={k: digest(v) for k, v in inputs.items()},
                                          evidence=evidence, timings_ms=summarize(rows))
    require(digest(binary.read_bytes()) == identity, "compiler changed during benchmark")
    print(json.dumps(report, indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
