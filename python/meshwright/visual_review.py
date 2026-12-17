"""Prepare image-only review packets and return localized findings to the modeller."""

import argparse
from hashlib import sha256
import json
from pathlib import Path
import secrets
import sys

from . import MeshError, Session


def _load(path):
    return json.loads(Path(path).read_text(encoding="utf-8"))


def _write(path, value):
    path.write_text(json.dumps(value, indent=2, allow_nan=False)+"\n", encoding="utf-8")


def _image(path, width):
    """Only share plain RGB PNGs from the survey encoder, with no metadata chunks."""
    data = path.read_bytes()
    if data[:8] != b"\x89PNG\r\n\x1a\n" or data[16:24] != width.to_bytes(4, "big")*2:
        raise ValueError(f"{path}: wrong image dimensions or format")
    offset = 8
    while offset < len(data):
        tag = data[offset+4:offset+8]
        if tag not in (b"IHDR", b"IDAT", b"IEND"):
            raise ValueError(f"{path}: unexpected PNG metadata")
        offset += 12+int.from_bytes(data[offset:offset+4], "big")
        if tag == b"IEND" and offset == len(data):
            return data
    raise ValueError(f"{path}: malformed PNG")


def prepare(kit, observations):
    """Pass only the newly created images directory to the reviewer."""
    packet = Path(kit)
    sequence = []
    fingerprint = None
    for report in observations:
        observation = _load(report)
        stamp = observation.get("fingerprint")
        if not stamp or (fingerprint and stamp != fingerprint):
            raise ValueError("Require one model revision across all surveys")
        fingerprint = stamp
        views = observation["survey"]["views"]
        if len(views) != 3 or not all("image" in v for v in views):
            raise ValueError("Run observe with --surface-pixels N first")
        for i in range(1, 4):
            path = Path(report).parent / f"view-{i}"
            camera = _load(path.with_suffix(".json"))
            width = camera["width"]
            if type(width) is not int or not 128 <= width <= 768 or camera.get("crop"):
                raise ValueError("Expected uncropped survey views")
            sequence.append((_image(path.with_suffix(".png"), width), camera))
    if not sequence:
        raise ValueError("Provide at least one observation")
    secrets.SystemRandom().shuffle(sequence)
    packet.mkdir(parents=True, exist_ok=False)
    images = packet / "images"
    images.mkdir()
    key, forms = {}, []
    for data, camera in sequence:
        name = secrets.token_hex(8)
        (images / f"{name}.png").write_bytes(data)
        _write(packet / f"{name}.json", camera)
        key[name] = dict(width=camera["width"], span_m=camera["span"],
                         image_hash=sha256(data).hexdigest(),
                         camera_hash=sha256((packet / f"{name}.json").read_bytes()).hexdigest())
        forms.append(dict(image=name+".png", status="pending", issues=[]))
    _write(packet / "key.json", dict(fingerprint=fingerprint, views=key))
    _write(images / "review.json", forms)
    return dict(images=str(images), count=len(forms))


def reveal(kit, current, review=None, source=None):
    """Read an untrusted review form. Resolve only private, locally recorded cameras."""
    packet = Path(kit).resolve()
    key = _load(packet / "key.json")
    if _load(current)["fingerprint"] != key["fingerprint"]:
        raise ValueError("Revision changed. Review the current images before picking.")
    forms = _load(review or packet / "images" / "review.json")
    if not isinstance(forms, list):
        raise ValueError("Expected a list of review records")
    remaining = {name+".png": name for name in key["views"]}
    findings, unresolved = [], []
    for record in forms:
        if not isinstance(record, dict) or not isinstance(record.get("image"), str):
            raise ValueError("Expected an image identifier")
        image = record["image"]
        name = remaining.pop(image, None)
        if not name:
            raise ValueError("Unknown or duplicate image")
        camera = packet / f"{name}.json"
        entry = key["views"][name]
        if (sha256(camera.read_bytes()).hexdigest() != entry["camera_hash"]
                or sha256((packet / "images" / image).read_bytes()).hexdigest() != entry["image_hash"]):
            raise ValueError("Review pixels or camera changed")
        issues, status = record.get("issues"), record.get("status")
        if (not isinstance(issues, list) or status not in ("clear", "flagged", "pending", "uncertain")
                or (status == "flagged") != bool(issues)):
            raise ValueError("Only flagged images must have one or more issues")
        if status in ("pending", "uncertain"):
            unresolved.append(image)
        for finding in issues:
            if not isinstance(finding, dict):
                raise ValueError("Invalid issue")
            pixel, description = finding.get("pixel"), finding.get("description")
            if (not isinstance(pixel, list) or len(pixel) != 2 or not all(
                    type(x) is int and 0 <= x < entry["width"] for x in pixel)
                    or not isinstance(description, str) or not description.strip()):
                raise ValueError("An issue needs a description and an in-frame integer pixel")
            findings.append(dict(image=image, description=description,
                                 mm_per_pixel=1000*entry["span_m"]/entry["width"],
                                 pick=dict(op="pick", view=str(camera),
                                           x=pixel[0], y=pixel[1], handles=True)))
    unresolved.extend(remaining)
    if source is not None:
        # Only the local caller chooses the model. Never accept file paths
        # or operations from the review form.
        if len(findings) > 32:
            raise ValueError("Resolve at most 32 issues at once with --source")
        with Session(source) as session:
            if session.request("fingerprint")["fingerprint"] != key["fingerprint"]:
                raise ValueError("Source changed since inspection. Prepare a new packet.")
            for issue in findings:
                hit = session.request(**issue["pick"])
                issue["location"] = {k: hit[k] for k in ("hit", "id", "source", "triangle", "position")
                                     if k in hit}
                authored = hit.get("design", {}).get("authored", {})
                issue["construction_path"] = authored.get("path", [])
                handles = hit.get("handles") or {}
                issue["controls"] = handles.get("controls", [])
                if not issue["controls"]:
                    issue["next"] = ("Inspect the construction path. Promote the relevant inline "
                                     "value to a root scalar and probe again." if issue["construction_path"]
                                     else handles.get("note") or "Inspect a neighbouring pixel or another view.")
    return dict(ok=not findings and not unresolved, fingerprint=key["fingerprint"],
                findings=findings, unresolved=unresolved)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(required=True)
    pack = commands.add_parser("prepare")
    pack.set_defaults(func=prepare)
    pack.add_argument("kit")
    pack.add_argument("observations", nargs="+")
    resolve = commands.add_parser("reveal")
    resolve.set_defaults(func=reveal)
    resolve.add_argument("kit")
    resolve.add_argument("current")
    resolve.add_argument("--review")
    resolve.add_argument("--source", help="Verify compiled scene and locate flagged pixels on this model")
    args = vars(parser.parse_args())
    try:
        report = args.pop("func")(**args)
        print(json.dumps(report, allow_nan=False))
        return 0 if report.get("ok", True) else 1
    except (ValueError, KeyError, TypeError, OSError, MeshError) as exc:
        print(json.dumps(dict(ok=False, error=str(exc))), file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
