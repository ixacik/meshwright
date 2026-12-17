"""Measure reference fixtures or score independently recorded modelling runs."""
import argparse
import hashlib
import json
import math
import re
import subprocess
import time
from statistics import median
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
EXAMPLES = ROOT / "examples"
ENGINE = ROOT / "target/release/meshwright"
WORKFLOWS = ("blender-python", "meshwright", "meshwright-python")
TASKS = {
    "motor": ("Industrial motor with a shaft, end bearings, fins and mounted feet.",
              "Lengthen the main housing by 8 mm and keep the mounting rail fixed.",
              "Shaft concentricity, mount engagement and fan clearances."),
    "stratocaster": ("Yellow electric guitar with six strings and a recessed jack.",
                      "Increase neck heel width by 2 mm. Preserve scale length and saddle pitch.",
                      "Jack section, neck pocket contact, string clearance and engraving."),
    "Viper": ("Sports coupe with independent glazing, painted pillars, a side vent and tail lamps.",
              "Increase roof crown by 9 mm, move the vent toward the badge and widen one haunch by 12 mm.",
              "Reflected stripes, transmitted grid, vent depth, rigid lettering and emitter pitch."),
    "ribbon-chair": ("Upholstered chair with continuous sling, frame and feet.",
                     "Widen the sling by 40 mm while maintaining frame contact and foot height.",
                     "Fabric grain, silhouette, bend radii and contacts."),
}


# The coordinator releases the three columns separately. Assignment-only
# subjects need no fixture files and never enter the existing baseline build.
BLIND_TASKS = {
    "stratocaster": TASKS["stratocaster"],
    "watch": ("Mechanical wristwatch with case, crown, indices, hands, crystal and articulated strap.",
              "Enlarge the case diameter by 15% while preserving lug width and stem engagement.",
              "Stem section, hand stack clearance, index alignment, crystal and links."),
    "Viper": TASKS["Viper"],
    "hand": ("Anatomical human hand with wrist, relaxed fingers, nails and palm creases.",
             "Flex the wrist by 30 degrees and curl the index finger toward the palm.",
             "Digit lengths, joint locations, webbing, palm volume and folded creases."),
    "oak": ("Mature oak with branching trunk, roots, bark, twigs and leaf clusters.",
            "Change to winter and remove the leaves without changing the branch structure.",
            "Branch junctions, trunk taper, ground contact, underside and repetition."),
    "sofa": ("Upholstered sofa with legs, arms, seams, welt and removable cushions.",
             "Increase seating width by 25% and place the back against a wall.",
             "Compressed cushion contacts, seams, feet and wall clearances."),
    "camera": ("Vintage camera with body, controls, textured covering, lens and viewfinder.",
               "Extend the focus barrel by 8 mm and retain control and mount alignment.",
               "Barrel overlap, glass, grips, markings and underside."),
    "shoe": ("Running shoe with layered sole, heel counter, tongue, eyelets, mesh and laces.",
             "Widen the forefoot by 8 mm while keeping the heel and lace thickness fixed.",
             "Stitching, layer interfaces, crossing laces, tread and heel profile."),
    "dining-room": ("Dining room with table, six chairs, settings, pendant and window light.",
                    "Pull one chair out 40 cm and add a seventh place setting and chair.",
                    "Clearances, scale, support, underside, reflections and light leakage."),
    "bicycle": ("Road bicycle with frame, drivetrain, wheels, brakes and control cables.",
                "Steer the front assembly by 20 degrees and increase saddle height by 4 cm.",
                "Fork travel, cables, hub spacing, chain routing and spoke connections."),
    "flower": ("Flower with stem, sepals, overlapping petals, stamens, pollen and leaves.",
               "Open the petals another 20 degrees while retaining their attachment points.",
               "Petal thickness, underside, overlaps, translucency and organic variation."),
    "building": ("Medieval timber-framed building with masonry base, windows and tiled roof.",
                 "Add another story and retain the ground floor openings and roof pitch.",
                 "Structural alignment, tile coverage, joints, repeated textures and eaves."),
    "garment": ("Crumpled long-sleeved shirt draped over the back of a chair.",
                "Raise the chair back by 10 cm and settle the garment over the new shape.",
                "Self-intersections, drape, seams, cuffs and contact shadows."),
    "coast": ("Rocky coastline with cliffs, eroded strata, pebbles, tide pools and sea.",
              "Raise the tide by 50 cm without moving rocks and update the wet shoreline.",
              "Waterline, scale consistency, strata continuity and repetition."),
    "apartment": ("Furnished apartment with kitchen, living area, bathroom and bedroom.",
                  "Widen the bedroom door by 20 cm and open it to 80 degrees.",
                  "Room connectivity, hinge sweep, light leaks, furniture and unseen angles."),
}
BLIND_METRICS = ("first_shape_seconds", "tool_calls", "manual_coordinates", "external_scripts",
                 "false_positives", "edit_survived", "unseen_score", "reference_score")
COMPARISON = ("total_seconds", "total_tokens", "edit_seconds", "failed_attempts",
              "geometry_defects", "human_only_defects", "visual_score", *BLIND_METRICS)


def assignments(stage, blind):
    tasks = BLIND_TASKS if blind else TASKS
    fields = ("brief", "edit", "review")
    if blind and stage == "review":
        return [{"task": task, "review": values[2]} for task, values in tasks.items()]
    return [{"task": task, "workflow": w,
             **{k: v for k, v in zip(fields, values) if not blind or k == stage}}
            for task, values in tasks.items() for w in WORKFLOWS]


def paired_summary(runs, tasks):
    # Missing workflows must not bias comparisons toward easier subjects.
    paired = [task for task in tasks if all((task, w) in runs for w in WORKFLOWS)]
    result = {"tasks": paired, "workflows": {}}
    if not paired:
        return result
    for workflow in WORKFLOWS:
        rows = [runs[(task, workflow)] for task in paired]
        result["workflows"][workflow] = {
            k: (sum(row[k] for row in rows) / len(rows) if k == "edit_survived"
                else median(row[k] for row in rows))
            for k in COMPARISON
        }
    return result


def inputs(source):
    files = {}

    def add(path):
        path = path.resolve()
        if path in files:
            return
        text = path.read_text()
        files[path] = text
        for match in re.finditer(r'^\s*include\s+"([^"]+)"', text, re.MULTILINE):
            add(path.parent / match[1])

    add(source)
    return files


def baseline(task):
    path = EXAMPLES / (task + ".mesh")
    files = inputs(path)
    shared = {p for p in files if p.relative_to(EXAMPLES).parts[0] in ("materials", "components")}
    source = {str(p.relative_to(ROOT)): {"bytes": len(text.encode()), "shared": p in shared,
                                         "sha256": hashlib.sha256(text.encode()).hexdigest()}
              for p, text in files.items()}
    review = path.with_suffix(".review.json")
    started = time.monotonic()
    p = subprocess.run([ENGINE, "check", path, "--agent", "--brief", "--strict"],
                       capture_output=True, cwd=ROOT, check=False)
    elapsed = time.monotonic() - started
    data = json.loads(p.stdout or p.stderr)
    return {"files": source, "model_bytes": sum(len(t.encode()) for k, t in files.items() if k not in shared),
            "shared_bytes": sum(len(files[k].encode()) for k in shared),
            "review_bytes": review.stat().st_size if review.exists() else 0,
            "generator_bytes": (EXAMPLES / "viper/design.py").stat().st_size if task == "Viper" else None,
            "check_seconds": round(elapsed, 4), "response_bytes": len(p.stdout or p.stderr),
            "exit": p.returncode, "brief": data}


def score(path, blind=False):
    tasks = BLIND_TASKS if blind else TASKS
    runs = {}
    for line in path.read_text().splitlines():
        if not line.strip():
            continue
        r = json.loads(line)
        key = (r["task"], r["workflow"])
        if key[0] not in tasks or key[1] not in WORKFLOWS or key in runs:
            raise ValueError(f"unknown or duplicate run {key}")
        for field in ("reference_set", "agent", "evidence", "reviewer"):
            if not isinstance(r[field], str) or not r[field].strip():
                raise ValueError(f"missing {field}")
        for field in ("tokens", "edit_tokens", "seconds", "edit_seconds", "corrections",
                      "failed_attempts", "docs_lookups", "geometry_defects", "human_only_defects",
                      "visual_score"):
            n = r[field]
            if type(n) not in (int, float) or not math.isfinite(n) or n < 0:
                raise ValueError(field)
            if field not in ("seconds", "edit_seconds", "visual_score") and type(n) is not int:
                raise ValueError(f"{field} must be a count")
        if not (1 <= r["visual_score"] <= 5 and r["all_context_counted"] is True
                and r["blind_review"] is True and min(r["seconds"], r["edit_seconds"],
                                                      r["tokens"], r["edit_tokens"]) > 0):
            raise ValueError("use blind review, a 1–5 score and complete, positive usage measurements")
        matched = ("reference_set", "agent", "reviewer")
        if blind:
            if r.get("edit_withheld") is not True:
                raise ValueError("the edit must be withheld during initial modelling")
            if type(r.get("edit_survived")) is not bool:
                raise ValueError("edit_survived must be a boolean")
            if not isinstance(r.get("conditions"), str) or not r["conditions"].strip():
                raise ValueError("identify fixed cameras, hardware and budgets in conditions")
            matched += ("conditions",)
            for field in BLIND_METRICS:
                if field == "edit_survived":
                    continue
                n = r.get(field)
                if type(n) not in (int, float) or not math.isfinite(n) or n < 0:
                    raise ValueError(field)
                if field.endswith("_score"):
                    if not 1 <= n <= 5:
                        raise ValueError(field)
                elif field == "first_shape_seconds":
                    if not 0 < n <= r["seconds"]:
                        raise ValueError(field)
                elif type(n) is not int:
                    raise ValueError(f"{field} must be a count")
        for (task, _), other in runs.items():
            if task == key[0] and any(other[f] != r[f] for f in matched):
                raise ValueError(f"unmatched references, agent, reviewer or conditions for {task}")
        runs[key] = dict(r, total_tokens=r["tokens"] + r["edit_tokens"],
                         total_seconds=r["seconds"] + r["edit_seconds"])
    missing = [{"task": task, "workflow": w} for task in tasks for w in WORKFLOWS if (task, w) not in runs]
    report = {"complete": not missing, "missing": missing, "runs": list(runs.values())}
    if blind:
        report["paired"] = paired_summary(runs, tasks)
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--blind", action="store_true", help="use 15 cross-domain subjects")
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--score", type=Path, help="independent runs, JSON lines")
    group.add_argument("--briefs", action="store_true", help="print assignment cards")
    group.add_argument("--edits", action="store_true", help="reveal withheld edits for --blind")
    group.add_argument("--rubrics", action="store_true", help="review cards without workflow IDs for --blind")
    args = parser.parse_args()
    if args.score:
        report = score(args.score, args.blind)
    elif args.briefs or args.edits or args.rubrics:
        if not args.blind and not args.briefs:
            parser.error("--edits and --rubrics require --blind")
        stage = "brief" if args.briefs else "edit" if args.edits else "review"
        report = assignments(stage, args.blind)
    elif args.blind:
        parser.error("--blind requires --briefs, --edits, --rubrics or --score")
    else:
        subprocess.run(["cargo", "build", "--release", "--locked"], check=True, cwd=ROOT)
        report = {"scope": "Existing native fixtures, single full-detail CLI check. No agent authoring costs.",
                  "baseline": {t: baseline(t) for t in TASKS}}
    print(json.dumps(report, indent=2))
    if isinstance(report, dict) and any(r["exit"] != 0 for r in report.get("baseline", {}).values()):
        raise SystemExit(1)


if __name__ == "__main__":
    main()
