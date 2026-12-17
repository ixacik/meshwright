"""Reproduce the surfacing acceptance builds and matched views from the repo root."""
import json
from pathlib import Path
import shutil
import subprocess
import time

OUT = Path("out/SurfacingReview")
MW = "target/release/meshwright"
VIEWS = Path("examples/views")


def cli(*args):
    result = subprocess.run([MW, *args], capture_output=True, text=True)
    if result.returncode:
        raise RuntimeError(result.stderr)
    return json.loads(result.stdout)


def sheet(output, images, width=740):
    if shutil.which("magick"):
        subprocess.run(["magick", "montage", *images, "-tile", "2x",
                        "-geometry", f"{width}x+3+3", "-depth", "8", output], check=True)


def build(source, folder, edits):
    start = time.perf_counter()
    cli("build", source, folder, "--all-lods")
    seconds = time.perf_counter() - start
    report = json.loads((folder / "report.json").read_text())
    levels = [report, *report["lods"]]
    result = dict(source=str(source), edits=edits, seconds=round(seconds, 3),
                  triangles=[lod["triangles"] for lod in levels],
                  warnings=[lod["warnings"] for lod in levels])
    print(folder, result, flush=True)
    return result


def compare(name, example, substitutions, passes):
    root = OUT / name
    root.mkdir(exist_ok=True)
    source = Path(f"examples/{example}.mesh")
    text = source.read_text()
    for old, new in substitutions:
        if text.count(old) != 1:
            raise ValueError(f"{source} needs exactly one {old}")
        text = text.replace(old, new)
    edited = root / "edited.mesh"
    edited.write_text(text)
    results = {}
    for src, variant in [(source, "before"), (edited, "after")]:
        folder = root / variant
        results[variant] = build(src, folder, 0 if src == source else len(substitutions))
        for filename, camera, mode, lod in passes:
            cli("render", src, folder / f"{filename}.png", "--view",
                camera, mode, "--lod", str(lod))
        if name == "Corner":
            for maps, lod in [("maps", "0"), ("maps-far", "2")]:
                cli("textures", src, folder / maps, "--lod", lod)
            signature = Path("maps/optics_emissive.png")
            if (folder / signature).read_bytes() != (folder / "maps-far" / signature.name).read_bytes():
                raise RuntimeError(f"Emission changed during bake in {folder}")
    for lod in sorted({p[3] for p in passes}):
        rows = [root / v / f"{f}.png" for f, _, _, level in passes if level == lod
                for v in ("before", "after")]
        sheet(root / f"comparison{lod}.png", rows)
    return results


def main():
    subprocess.run(["cargo", "build", "--release", "--locked"], check=True)
    OUT.mkdir(parents=True, exist_ok=True)
    summary = {}
    corner = [(view + (f"_lod{lod}" if lod else ""), VIEWS / f"{camera}.json", mode, lod)
              for lod in range(3)
              for view, camera, mode in [("front", "front", "beauty"), ("corner", "corner", "beauty"),
                                         ("dark", "corner", "beauty-off"), ("grazing", "grazing", "beauty"),
                                         ("section", "section", "section:0.5")]]
    summary["corner"] = compare("Corner", "corner", [
        ("shoulder = 350mm", "shoulder = 380mm"), ("0.89,0.735", "0.86,0.68")], corner)
    for mode in ("uv", "normals", "albedo", "beauty-opaque"):
        cli("render", OUT / "Corner/edited.mesh", OUT / f"Corner/after/{mode}.png",
            "--view", VIEWS / "corner.json", mode)
    summary["floor_pick"] = cli("pick", "examples/corner.mesh", "565", "272",
                                "--view", VIEWS / "corner.json", "lamp_floor")
    fuel = OUT / "fuel.json"
    cli("save-view", "examples/fuel_door.mesh", fuel, "0", "0", "900")
    summary["fuel_door"] = compare("FuelDoor", "fuel_door", [
        ("radius = 72mm", "radius = 83mm"), ("crown = 13mm", "crown = 21mm")],
        [(f"front_lod{i}", fuel, "beauty", i) for i in range(3)])
    top, side = OUT / "shoulder.json", OUT / "profile.json"
    cli("save-view", "examples/shoulder.mesh", top, "20", "54", "640")
    cli("save-view", "examples/shoulder.mesh", side, "0", "0", "640")
    summary["shoulder"] = compare("Shoulder", "shoulder", [("shoulder = 710mm", "shoulder = 740mm")],
        [("clay", top, "clay", 0), ("profile", side, "section:0.5", 0)]
        + [(f"zebra{i}", top, f"zebra:{i}", 0) for i in (0, 60, 120)])
    for name, az, el, edit in [
        ("Arch", "36", "12", ("flare = 11mm", "flare = 23mm")),
        ("Spoiler", "118", "13", ("kick = 36mm", "kick = 72mm")),
    ]:
        key = name.lower()
        view = OUT / f"{key}.json"
        cli("save-view", f"examples/{key}.mesh", view, az, el, "720")
        summary[key] = compare(name, key, [edit],
            [("beauty", view, "beauty", 0), ("stripes", view, "studio-reflections:26", 0),
             ("far", view, "beauty", 2)])
    instrument = "examples/instrument.mesh"
    folder = OUT / "Instrument"
    summary["instrument"] = build(instrument, folder, 0)
    cli("save-view", instrument, folder / "view.json", "18", "12", "800")
    for mode in ("beauty", "beauty-off"):
        cli("render", instrument, folder / f"{mode}.png", "--view", folder / "view.json", mode)
    sheet(folder / "comparison.png", [folder / f"{m}.png" for m in ("beauty", "beauty-off")])
    for name, code in [("fold", "E200"), ("seam", "E402"), ("penetration", "E422")]:
        src = f"examples/failures/{name}.mesh"
        start = time.perf_counter()
        run = subprocess.run([MW, "check", src], capture_output=True, text=True)
        if not run.returncode or code not in run.stderr:
            raise RuntimeError(f"Expected {code} from {src}")
        summary[name] = dict(source=src, seconds=round(time.perf_counter()-start, 4),
                             diagnostic=json.loads(run.stderr))
    (OUT / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    subprocess.run(["cargo", "test", "--release", "--locked", "--test",
                    "benchmarks", "spoke_review", "--", "--ignored"], check=True)
    # Exercise the same GLB parser and resource index used by the browser.
    subprocess.run(["node", "scripts/readback.mjs",
                    *sorted((OUT / "Corner").glob("*/*.glb"))], check=True)
    subprocess.run(["./mw", "preview", OUT / "Corner/before", OUT / "Corner/after",
                    folder, OUT / "Shoulder/after", OUT / "FuelDoor/after",
                    "out/Spoke/edited", OUT / "Arch/after", OUT / "Spoiler/after"], check=True)


if __name__ == "__main__":
    main()
