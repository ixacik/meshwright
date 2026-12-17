"""Compile the authored fixture and independent control edits. No source generation."""
import json
from pathlib import Path
import shutil
import subprocess
import tempfile


HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
TOOL = ROOT / "target/release/meshwright"
CHANGES = {
    "fender": ("948mm", "968mm"),
    "arch_radius": ("350mm", "365mm"),
    "lamp_tip": ("0.705", "0.741"),
}


def run(*args):
    result = subprocess.run([TOOL, *args], cwd=ROOT, capture_output=True, text=True)
    if result.returncode:
        raise RuntimeError(result.stderr + result.stdout)
    data = json.loads(result.stdout)
    if not data["ok"]:
        raise RuntimeError(result.stdout)
    return data


def require(condition, reason):
    if not condition:
        raise RuntimeError(reason)


def verify(file, output, edits):
    run("build", file, output, "--all-lods")
    report = json.loads((output / "report.json").read_text())
    bounds = {p["id"]: p["bounds"] for p in report["parts"]}
    hits = []
    for index, lod in enumerate([report, *report["lods"]]):
        require(not lod["warnings"], lod["warnings"])
        join = next(j for j in lod["seams"] if j["from"] == "flank.rear")
        result = join["continuity_check"]
        require(join["target"] == "G2" and result["enforced"] and result["passed"],
                "the bonnet and flank must flow through their shared edge")
        regions = {c["region"]: c for c in lod["checks"] if "region" in c}
        require(regions["lid"]["backed"], "pop-up panel needs backing")
        require(all(abs(g - 3) < 0.35 for g in regions["lid"]["sampled_gap_mm"]), "lid gap")
        for region in ("lamp", "lid"):
            require(regions[region]["max_deviation_mm"] <= 0.5, f"{region} flush at LOD {index}")
        mounts = [c for c in lod["checks"] if "behind" in c]
        require(len(mounts) == 4 and all(c["floor_clearance_mm"] > 0 and
                c["signed_clearance_mm"] > 0 for c in mounts), "optical clearance")
        if index == 2:
            require(any(c.get("baked_into") == "lamp_floor" and c["covered_texels"] > 0
                        for c in lod["checks"]), "far bake")
        # Section just behind the pop-up lid. A single broad bulge can
        # match the total rise but fails both the flats and the wall.
        def section(start, end):
            return run("inspect", file, "--section", "bonnet", "v=0.43",
                       str(start), str(end), "--lod", str(index))

        center = section(0, 0.33)
        wall = section(0.341, 0.418)
        landing = section(0.44, 0.655)
        require(not any(s["gaps"] for s in (center, wall, landing)), "broken section")
        require(center["max_slope_deg"] < 3, "center has too much crown")
        require(landing["max_slope_deg"] < 5, "lamp landing rolls off")
        require(50 < wall["rise_mm"] < 65 and wall["max_slope_deg"] > 45, "soft shoulder")
        run("review", file, HERE / "FrontQuarter.review.json", output / f"review-{index}",
            "--lod", str(index))
        pick = run("pick", file, "64", "64", "--view", HERE / "arch.json", "--lod", str(index))
        require(pick["id"].startswith("arch_"), pick)
        hits.append(pick["id"])
    print(f"{'+'.join(edits) or 'base'}: 3 LODs, first hits {hits}", flush=True)
    return bounds


def main():
    subprocess.run(["cargo", "build", "--release", "--locked"], cwd=ROOT, check=True)
    with tempfile.TemporaryDirectory() as work:
        scratch = Path(work)
        for sibling in ("f40", "materials"):
            (scratch / sibling).symlink_to(HERE.parent / sibling, target_is_directory=True)
        project = scratch / HERE.name
        project.mkdir()
        for source in HERE.glob("*.mesh"):
            shutil.copyfile(source, project / source.name)
        file = project / "FrontQuarter.mesh"
        base = file.read_text()
        output = scratch / "build"
        reference = verify(file, output, [])
        for edits in [*([name] for name in CHANGES), list(CHANGES)]:
            text = base
            for name in edits:
                before, after = CHANGES[name]
                key = f"{name} = {before}"
                require(text.count(key) == 1, f"missing control {name}")
                text = text.replace(key, f"{name} = {after}")
            file.write_text(text)
            bounds = verify(file, output, edits)
            require(bounds["tyre"] == reference["tyre"], "wheel moved")
            if "fender" in edits:
                for part in ("arch_liner", "arch_return", "arch_back"):
                    change = bounds[part][1][0] - reference[part][1][0]
                    require(abs(change - 0.02) < 0.0001, f"{part} failed to follow fender")
            if "arch_radius" in edits:
                for part in ("aft_guard", "forward_guard"):
                    change = bounds[part][1][2] - reference[part][1][2]
                    require(abs(abs(change) - 0.015) < 0.0001, f"{part} did not follow opening")
            if "lamp_tip" in edits:
                require(bounds["lamp_cover"][1][0] > reference["lamp_cover"][1][0] + 0.01,
                        "lens failed to resize")


if __name__ == "__main__":
    main()
