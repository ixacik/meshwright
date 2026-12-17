"""Validate the optional Cycles photography plan before starting Blender."""

import json
import math
from pathlib import Path


def _fields(obj, name, allowed, required=()):
    if not isinstance(obj, dict):
        raise ValueError(f"{name} must be an object")
    for field in required:
        if field not in obj:
            raise ValueError(f"Missing {name}.{field}")
    for field in obj:
        if field not in allowed:
            raise ValueError(f"Unknown {name}.{field}")


def _number(value, name, low, high):
    if (type(value) not in (int, float) or not low <= value <= high
            or not math.isfinite(value)):
        raise ValueError(f"{name} must be a number in [{low}, {high}]")


def _vector(value, name, count, low, high):
    if not isinstance(value, list) or len(value) != count:
        raise ValueError(f"{name} must have {count} values")
    for item in value:
        _number(item, name, low, high)


class InvalidPlan(ValueError):
    """Retryable errors for plans that can change under a running watcher."""


def load_plan(path, view):
    try:
        return _read_plan(path, view)
    except ValueError as exc:
        raise InvalidPlan(f"{path}: {exc}") from exc


def _read_plan(path, view):
    plan = json.loads(Path(path).read_text(encoding="utf-8"))
    _fields(plan, "photo", {"camera", "lights", "ambient", "materials"})
    camera = plan.get("camera", {})
    optics = {"lens_mm": (1, 2000), "sensor_mm": (1, 100), "f_stop": (.1, 256),
              "margin": (1, 10), "exposure": (-20, 20), "blades": (0, 16)}
    _fields(camera, "camera", set(optics) | {"subject", "focus"})
    for key in optics.keys() & camera.keys():
        _number(camera[key], f"camera.{key}", *optics[key])
    for key in ("subject", "focus"):
        if key in camera and (not isinstance(camera[key], str) or not camera[key].strip()):
            raise ValueError(f"camera.{key} must name a part")
    blades = camera.get("blades", 0)
    if type(blades) is not int or blades in (1, 2):
        raise ValueError("camera.blades must be 0 or an integer from 3 to 16")
    if ("focus" in camera or "blades" in camera) and "f_stop" not in camera:
        raise ValueError("camera.focus and camera.blades require camera.f_stop")
    if view and {"subject", "margin", "lens_mm"} & camera.keys():
        raise ValueError("A saved view already defines framing and focal angle")
    if view and view.get("projection") == "orthographic" and "f_stop" in camera:
        raise ValueError("Depth of field requires a perspective view")
    if "ambient" in plan:
        _number(plan["ambient"], "ambient", 0, 1000)
    if "lights" in plan:
        lights = plan["lights"]
        if not isinstance(lights, list) or len(lights) > 64:
            raise ValueError("lights must be an array of up to 64 lights")
        for i, light in enumerate(lights):
            name = f"lights[{i}]"
            _fields(light, name, {"offset", "size", "power", "color", "roll"},
                    ("offset", "size", "power"))
            _vector(light["offset"], name + ".offset", 3, -1000, 1000)
            if not any(light["offset"]):
                raise ValueError(name + ".offset must be nonzero")
            _vector(light["size"], name + ".size", 2, .0001, 1000)
            _number(light["power"], name + ".power", 0, 1e8)
            _number(light.get("roll", 0), name + ".roll", -360, 360)
            _vector(light.get("color", [1, 1, 1]), name + ".color", 3, 0, 1)
    layers = {"coat": (0, 1), "coat_roughness": (0, 1), "coat_ior": (1, 4),
              "film_nm": (0, 100000), "film_ior": (1, 4), "sheen": (0, 1),
              "sheen_roughness": (0, 1), "subsurface": (0, 1),
              "anisotropy": (0, 1), "roughness_variation": (0, 1),
              "grain_mm": (.001, 10000), "relief_um": (0, 10000)}
    materials = plan.get("materials", {})
    if not isinstance(materials, dict):
        raise ValueError("materials must map finish names to settings")
    for key, layer in materials.items():
        name = f"materials.{key}"
        grain_fields = {"grain_origin_mm", "grain_axis", "grain_aspect"}
        _fields(layer, name, set(layers) | grain_fields)
        if grain_fields & layer.keys() and "grain_mm" not in layer:
            raise ValueError(f"{name} needs grain_mm to place or stretch the grain")
        if "grain_origin_mm" in layer:
            _vector(layer["grain_origin_mm"], name + ".grain_origin_mm", 3, -1e8, 1e8)
        if "grain_axis" in layer or "grain_aspect" in layer:
            _vector(layer.get("grain_axis"), name + ".grain_axis", 3, -1e6, 1e6)
            if math.hypot(*layer["grain_axis"]) < 1e-6:
                raise ValueError(f"{name}.grain_axis must have length at least 0.000001")
            _number(layer.get("grain_aspect"), name + ".grain_aspect", 1, 10000)
        for field in layer.keys() & layers.keys():
            _number(layer[field], f"{name}.{field}", *layers[field])
        if "grain_mm" in layer and not (layer.get("roughness_variation") or layer.get("relief_um")):
            raise ValueError(name + ".grain_mm needs roughness_variation or relief_um")
    return plan
