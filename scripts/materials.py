"""Install immutable, compiler-checked PBR packs from ambientCG or local PNGs."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import re
import struct
import subprocess
import sys
import tempfile
from urllib.parse import urlencode
from urllib.request import Request, urlopen
import zipfile

ROOT = Path(__file__).resolve().parents[1]
CHANNELS = {
    "albedo": "albedo", "color": "albedo", "basecolor": "albedo",
    "normalgl": "normal", "normaldx": "normal_dx", "normal": "normal",
    "ao": "ao", "ambientocclusion": "ao", "roughness": "roughness",
    "metalness": "metallic", "metallic": "metallic", "orm": "orm",
    "emissive": "emissive",
}
MAX_MAP = 140 << 20


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def get(url, dest, limit):
    digest = hashlib.sha256()
    request = Request(url, headers={"User-Agent": "Meshwright-Materials/1"})
    with urlopen(request, timeout=45) as stream:
        require(stream.geturl().startswith("https://"), "Expected HTTPS download")
        while chunk := stream.read(1024 * 1024):
            limit -= len(chunk)
            require(limit >= 0, "Download exceeds limit")
            digest.update(chunk)
            dest.write(chunk)
    dest.seek(0)
    return digest.hexdigest()


def search(args):
    query = dict(q=args.query, type="material", sort="popular", limit=12,
                 include="title,technique,dimensions,releaseDate")
    if args.scans:
        query["technique"] = "surface-photogrammetry,surface-photometric-stereo"
    with tempfile.TemporaryFile() as f:
        get("https://ambientcg.com/api/v3/assets?" + urlencode(query), f, 2 << 20)
        items = json.load(f)["assets"]
    for item in items:
        item["source"] = "https://ambientcg.com/a/" + item["id"]
    return dict(provider="ambientCG", license="https://docs.ambientcg.com/license/", results=items)


def read_maps(names, read, args, folder):
    # Never extract paths from archives. Only the canonical names below
    # become files, even for nested or malformed archive member names.
    found = {}
    for name in sorted(names):
        path = Path(name)
        if path.suffix.lower() != ".png":
            continue
        key = CHANNELS.get(path.stem.lower().split("_")[-1])
        if key:
            require(key not in found, f"Multiple {key} maps. Supply one material at a time")
            found[key] = name
    directx = args.directx or ("normal" not in found and "normal_dx" in found)
    if directx and "normal_dx" in found:
        found["normal"] = found["normal_dx"]
    found.pop("normal_dx", None)
    for channel in ["albedo", "normal"]:
        require(channel in found, "Missing " + channel + " PNG")
    if "orm" in found:
        require(not {"roughness", "metallic", "ao"} & found.keys(),
                "Choose packed ORM or separate AO, roughness and metallic maps")
    else:
        require("roughness" in found, "Missing roughness or ORM PNG")
    require(not (directx and Path(found["normal"]).stem.lower().endswith("normalgl")),
            "Cannot apply --directx to a NormalGL map")
    channels = {}
    size = None
    for channel, name in sorted(found.items()):
        raw = read(name)
        require(len(raw) >= 33 and raw.startswith(b"\x89PNG\r\n\x1a\n") and raw[12:16] == b"IHDR",
                f"Invalid {channel} PNG")
        w, h = struct.unpack(">II", raw[16:24])
        require(0 < w <= 8192 and 0 < h <= 8192 and w*h <= 4096**2, f"{channel} PNG exceeds limits")
        require(size is None or size == (w, h), f"{channel} does not match {size} pixels")
        require(channel != "normal" or raw[25] in (2, 6), "Expected RGB tangent normals")
        require(channel != "orm" or raw[25] in (2, 6), "Expected RGB packed occlusion, roughness and metallic")
        size = (w, h)
        path = folder / (channel + ".png")
        path.write_bytes(raw)
        channels[channel] = dict(file=path.name, pixels=size, bits=raw[24],
                                 space="sRGB" if channel in ("albedo", "emissive") else "linear",
                                 sha256=hashlib.sha256(raw).hexdigest())
    return channels, directx


def import_files(args, folder):
    if args.command == "fetch":
        require(re.fullmatch(r"[a-zA-Z0-9]+", args.asset), "Invalid ambientCG asset ID")
        args.source = "https://ambientcg.com/a/" + args.asset
        args.author = "ambientCG"
        args.license = "CC0-1.0"
        url = f"https://ambientcg.com/get?file={args.asset}_{args.resolution}K-PNG.zip"
        archive = folder / "download.zip"
        with archive.open("wb") as stream:
            digest = get(url, stream, 512 << 20)
        require(not args.sha256 or args.sha256.lower() == digest, "Downloaded archive SHA-256 mismatch")
    elif args.path.is_dir():
        def read(name):
            path = args.path / name
            require(not path.is_symlink() and path.is_file() and path.stat().st_size <= MAX_MAP,
                    "Expected regular PNG under 140 MiB")
            return path.read_bytes()
        return (*read_maps((p.name for p in args.path.iterdir()), read, args, folder), None)
    else:
        archive = args.path
        digest = None
    with zipfile.ZipFile(archive) as source:
        def read(name):
            require(source.getinfo(name).file_size <= MAX_MAP, "PNG exceeds 140 MiB")
            return source.read(name)
        maps, dx = read_maps(source.namelist(), read, args, folder)
    if args.command == "fetch":
        archive.unlink()
    return maps, dx, digest


def install(args):
    require(re.fullmatch("[a-zA-Z_][a-zA-Z_0-9]*", args.name), "Use a Meshwright identifier for --name")
    require(all(1e-6 <= v <= 1e5 for v in args.tile), "--tile requires two dimensions in metres")
    require(math.isfinite(args.orientation), "Invalid orientation")
    dest = args.output.resolve() / args.name
    require(not dest.exists() and not dest.is_symlink(), f"{dest} already exists. Choose a new version name")
    dest.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=dest.parent) as tmp:
        package = Path(tmp) / "pack"
        package.mkdir()
        channels, dx, archive = import_files(args, package)
        pin = hashlib.sha256(json.dumps(channels, sort_keys=True).encode()).hexdigest()
        fields = dict(source=args.source, author=args.author, license=args.license, version=pin)
        require(all(v.strip() for v in fields.values()), "Source, license and author are required")
        material = dict(fields, tile=args.tile, orientation=args.orientation, flip_green=dx,
                        color="#FFFFFF", roughness=1, metallic=int("metallic" in channels or "orm" in channels))
        material.update({k+"_map": v["file"] for k, v in channels.items()})
        def mesh_value(v):
            if isinstance(v, float):
                return format(v, ".12f").rstrip("0").rstrip(".")
            if isinstance(v, list):
                return "[" + ",".join(mesh_value(x) for x in v) + "]"
            return json.dumps(v)
        declaration = ",\n    ".join(k+"="+mesh_value(v) for k, v in material.items())
        (package/"material.mesh").write_text(f"{args.name} = material({declaration})\n")
        manifest = dict(name=args.name, material=material, channels=channels,
                        normal_convention="DirectX" if dx else "OpenGL", archive_sha256=archive)
        if args.command == "fetch":
            manifest["license_url"] = "https://docs.ambientcg.com/license/"
        (package/"manifest.json").write_text(json.dumps(manifest, indent=2)+"\n")
        # Validate all PNGs and generated syntax using the real compiler.
        swatch = Path(tmp) / "check.mesh"
        sample = "_sample_" + args.name
        swatch.write_text('asset Test:\n    include "pack/material.mesh"\n'
                          f'    {sample} = box(1,1,1).material({args.name})\n')
        check = subprocess.run([ROOT/"mw", "check", swatch], capture_output=True, text=True)
        require(check.returncode == 0, check.stderr or check.stdout)
        package.rename(dest)
    return dict(ok=True, name=args.name, include=str(dest/"material.mesh"), version=pin,
                source=args.source, license=args.license, channels=sorted(channels),
                archive_sha256=archive)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    query = commands.add_parser("search", help="Find CC0 ambientCG materials")
    query.add_argument("query")
    query.add_argument("--scans", action="store_true", help="Photogrammetry and photometric stereo")
    fetch = commands.add_parser("fetch", help="Download and check an ambientCG PNG pack")
    fetch.add_argument("asset")
    fetch.add_argument("--resolution", choices=["1", "2", "4"], default="1", help="K pixels")
    fetch.add_argument("--sha256", help="Pin the expected ZIP hash")
    local = commands.add_parser("import", help="Check a local PNG directory or ZIP")
    local.add_argument("path", type=Path)
    for key in ["source", "author", "license"]:
        local.add_argument("--"+key, required=True)
    for cmd in [local, fetch]:
        cmd.add_argument("--name", required=True)
        cmd.add_argument("--tile", type=float, nargs=2, required=True, metavar=("WIDTH_M", "HEIGHT_M"))
        cmd.add_argument("--orientation", type=float, default=0, help="Degrees")
        cmd.add_argument("--directx", action="store_true", help="Flip the green channel of the normal map")
        cmd.add_argument("--output", type=Path, default=ROOT/"examples/materials")
    args = parser.parse_args()
    try:
        result = search(args) if args.command == "search" else install(args)
    except (OSError, ValueError, KeyError, RuntimeError, zipfile.BadZipFile) as e:
        print(json.dumps(dict(ok=False, error=str(e))), file=sys.stderr)
        return 1
    print(json.dumps(result, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
