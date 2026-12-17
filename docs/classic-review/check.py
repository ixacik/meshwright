"""Reproduce the Classic review in target/. A failing design returns status 1.

Run with Python 3 from any directory after building Meshwright in release mode.
The GLB probe is specific to the default unpacked Meshwright export.
"""
import json
import math
from pathlib import Path
import struct
import subprocess
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
OUT = ROOT / "target" / "classic-review"
MODEL = ROOT / "examples" / "MacintoshClassic.mesh"
MW = ROOT / "target" / "release" / "meshwright"
# Symmetric samples in local mm, inside the upper keycap fillet.
SPAN = {"deck_key_0_crown": 5, "deck_key_13_crown": 13, "deck_key_56_crown": 53}
ROLL_LIMIT_DEG = 0.5


def run(command, *args):
    result = subprocess.run([MW, command, MODEL, *args], check=True, stdout=subprocess.PIPE)
    return json.loads(result.stdout)


def cap_meshes(path):
    with path.open("rb") as stream:
        magic, version, _ = struct.unpack("<4sII", stream.read(12))
        size, tag = struct.unpack("<I4s", stream.read(8))
        if (magic, version, tag) != (b"glTF", 2, b"JSON"):
            raise ValueError(f"{path} requires a GLB 2.0 export")
        scene = json.loads(stream.read(size))
        size, tag = struct.unpack("<I4s", stream.read(8))
        if tag != b"BIN\0":
            raise ValueError(f"Missing embedded data in {path}")
        data = stream.read(size)

    def decode(index):
        accessor = scene["accessors"][index]
        view = scene["bufferViews"][accessor["bufferView"]]
        count = {"SCALAR": "", "VEC3": "3"}[accessor["type"]]
        number = {5126: "f", 5123: "H", 5125: "I", 5121: "B"}[accessor["componentType"]]
        unpacker = struct.Struct("<" + count + number)
        start = view.get("byteOffset", 0) + accessor.get("byteOffset", 0)
        step = view.get("byteStride", unpacker.size)
        return [unpacker.unpack_from(data, start + i * step) for i in range(accessor["count"])]

    nodes = {node.get("name"): node for node in scene["nodes"]}
    for name in SPAN:
        node = nodes[name]
        # All authored rotations here are around X. A changed mounting convention
        # needs a new measurement frame before these numbers can be compared.
        _, ry, rz, _ = node.get("rotation", [0, 0, 0, 1])
        if "matrix" in node or max(abs(ry), abs(rz)) > 1e-6 or "scale" in node:
            raise ValueError(f"Verify the measurement frame for {name}")
        primitive, = scene["meshes"][node["mesh"]]["primitives"]
        vertices = [tuple(x * 1000 for x in xyz) for xyz in decode(primitive["attributes"]["POSITION"])]
        indices = [i for i, in decode(primitive["indices"])]
        yield name, [tuple(vertices[i] for i in tri) for tri in zip(*[iter(indices)] * 3)]


def top(triangles, x):
    """Highest intersection with a Y ray at (x, z=0) in the cap's frame."""
    heights = []
    for (ax, ay, az), (bx, by, bz), (cx, cy, cz) in triangles:
        det = (bx - ax) * (cz - az) - (bz - az) * (cx - ax)
        if abs(det) < 1e-10:
            continue
        u = ((x - ax) * (cz - az) + az * (cx - ax)) / det
        v = (-az * (bx - ax) - (bz - az) * (x - ax)) / det
        if min(u, v, 1 - u - v) >= -1e-7:
            heights.append(ay + u * (by - ay) + v * (cy - ay))
    if not heights:
        raise ValueError(f"No key surface at X={x} mm")
    return max(heights)


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    run("build", OUT, "--summary", "--all-lods")
    for view in ("keys", "profile", "badge", "rear"):
        run("render", OUT / f"{view}.png", "--view", HERE / f"{view}.json", "beauty")
    summary = {"limits_deg": {"absolute_roll": ROLL_LIMIT_DEG},
               "manual": ["badge alignment", "keyboard profile"], "levels": []}
    for lod, file in enumerate(("model.glb", "lod1.glb", "lod2.glb")):
        folder = OUT / f"probe-{lod}"
        review = run("review", HERE / "ports.json", folder, "--lod", str(lod))
        detail = json.loads((folder / "review.json").read_text())
        groups = [g for g in detail["geometry_checks"] if g["kind"] == "clearance_group"]
        level = {"lod": lod, "review_ok": review["ok"], "clearance": groups, "keys": {}}
        for name, triangles in cap_meshes(OUT / file):
            half = SPAN[name]
            left, middle, right = (top(triangles, x) for x in (-half, 0, half))
            roll = math.degrees(math.atan2(right - left, 2 * half))
            level["keys"][name] = {
                "roll_deg": round(roll, 3), "dish_mm": round((left + right) / 2 - middle, 3),
                "ok": abs(roll) <= ROLL_LIMIT_DEG,
            }
        level["ok"] = review["ok"] and all(k["ok"] for k in level["keys"].values())
        summary["levels"].append(level)
    summary["ok"] = all(level["ok"] for level in summary["levels"])
    text = json.dumps(summary, indent=2)
    (OUT / "classic.json").write_text(text + "\n")
    print(text)
    return 0 if summary["ok"] else 1


if __name__ == "__main__":
    sys.exit(main())
