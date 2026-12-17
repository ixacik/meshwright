"""Spatial streaming plans over Meshwright reports. Python 3.9+, no renderer required."""

from dataclasses import dataclass
import hashlib
import json
import math
from pathlib import Path
from typing import Optional


def _number(x):
    if type(x) not in (int, float) or not math.isfinite(x):
        raise ValueError("expected a finite coordinate")
    return x


def _point(xyz):
    if len(xyz) != 3:
        raise ValueError("expected three coordinates in metres")
    return tuple(map(_number, xyz))


def _count(n):
    if type(n) is not int or n < 0:
        raise ValueError("expected a nonnegative integer count")
    return n


def _bounds(bounds, offset):
    a, b = (_point(v) for v in bounds)
    if any(x > y for x, y in zip(a, b)):
        raise ValueError("inverted bounds")
    return tuple(_point(tuple(x + d for x, d in zip(v, offset))) for v in (a, b))


def _union(boxes):
    if not boxes:
        raise ValueError("empty region")
    return tuple(tuple(op(axis) for axis in zip(*(b[i] for b in boxes)))
                 for i, op in enumerate((min, max)))


def _distance(point, bounds):
    return math.hypot(*(max(a - v, v - b, 0) for v, a, b in zip(point, *bounds)))


def _digest(obj):
    return hashlib.sha256(json.dumps(obj, sort_keys=True, allow_nan=False).encode()).hexdigest()


@dataclass(frozen=True)
class Level:
    lod: int
    triangles: int
    version: str
    file: Optional[Path] = None


@dataclass(frozen=True)
class Unit:
    region: str
    part: Optional[str]
    bounds: tuple
    offset: tuple
    levels: tuple

    @property
    def key(self):
        return self.region, self.part


@dataclass(frozen=True)
class Request:
    unit: Unit
    level: Level

    @property
    def key(self):
        return self.unit.key


@dataclass(frozen=True)
class Plan:
    selected: tuple
    skipped: tuple
    triangles: int


@dataclass(frozen=True)
class Delta:
    enter: tuple
    stay: tuple
    leave: tuple
    changed: tuple
    pending: tuple
    triangles: int


class _Node:
    """Median-split bounding volume hierarchy with compact leaves."""

    def __init__(self, units):
        self.bounds = _union([u.bounds for u in units])
        self.children = ()
        self.leaf = ()
        if len(units) <= 8:
            self.leaf = tuple(units)
        else:
            lo, hi = self.bounds
            axis = max(range(3), key=lambda k: hi[k] - lo[k])
            units.sort(key=lambda u: u.bounds[0][axis] + u.bounds[1][axis])
            mid = len(units) // 2
            self.children = _Node(units[:mid]), _Node(units[mid:])

    def query(self, eye, radius):
        if _distance(eye, self.bounds) > radius:
            return
        for child in self.children:
            yield from child.query(eye, radius)
        for unit in self.leaf:
            distance = _distance(eye, unit.bounds)
            if distance <= radius:
                yield distance, unit


class World:
    """Index whole builds or separately loadable inspection records by region."""

    def __init__(self):
        self._regions = {}
        self._tree = None

    def _replace(self, name, units):
        if not isinstance(name, str) or not name:
            raise ValueError("expected a nonempty region name")
        self._regions[name] = units
        self._tree = None

    def remove(self, name):
        del self._regions[name]
        self._tree = None

    def add_build(self, name, directory, *, offset=(0, 0, 0), version=None):
        """Read report and GLB file stats only. Call again to refresh after a build."""
        offset = _point(offset)
        directory = Path(directory).resolve()
        report = json.loads((directory / "report.json").read_text())
        bounds = _union([_bounds(p["bounds"], offset) for p in report["parts"]])
        levels = []
        for lod, level in enumerate([report, *report.get("lods", [])]):
            filename = level["file"] if lod else "model.glb"
            if filename != (f"lod{lod}.glb" if lod else "model.glb"):
                raise ValueError("unexpected build level filename")
            path = directory / filename
            stat = path.stat()
            stamp = _digest([stat.st_mtime_ns, stat.st_size, stat.st_ino, version])
            levels.append(Level(lod, _count(level["triangles"]), stamp, path))
        self._replace(name, [Unit(name, None, bounds, offset, tuple(levels))])

    def add_inspect(self, name, *reports, offset=(0, 0, 0), version=None):
        """Register inspect replies ordered by LOD. Each part is a separate load unit."""
        if not reports:
            raise ValueError("provide at least one inspect reply")
        offset = _point(offset)
        records = {}
        for lod, report in enumerate(reports):
            seen = set()
            for p in report["parts"]:
                part = p["id"]
                if not isinstance(part, str) or not part or part in seen:
                    raise ValueError("expected unique, nonempty part IDs at each level")
                seen.add(part)
                boxes, levels = records.setdefault(part, ([], []))
                boxes.append(_bounds(p["bounds"], offset))
                levels.append(Level(lod, _count(p["triangles"]), _digest([p, version])))
        self._replace(name, [Unit(name, key, _union(boxes), offset, tuple(levels))
                             for key, (boxes, levels) in records.items()])

    def nearby(self, eye, radius):
        """Return (distance, unit) pairs ordered by sphere-to-bounds proximity."""
        eye = _point(eye)
        if _number(radius) < 0:
            raise ValueError("negative radius")
        if self._tree is None:
            units = [u for region in self._regions.values() for u in region]
            if not units:
                return []
            self._tree = _Node(units)
        return sorted(self._tree.query(eye, radius), key=lambda item: (item[0], item[1].key))

    def plan(self, eye, radius, triangles, *, bands=(10, 40)):
        """Choose actual available levels, nearest first, within a triangle ceiling."""
        remaining = _count(triangles)
        bands = tuple(map(_number, bands))
        if any(a >= b for a, b in zip((0, *bands), bands)):
            raise ValueError("use strictly increasing positive LOD distances")
        selected, skipped = [], []
        for distance, unit in self.nearby(eye, radius):
            target = sum(distance >= b for b in bands)
            # Some detail parts disappear or have no record at a coarser LOD.
            # Prefer the desired level, then coarser, then closest finer.
            available = [v for v in unit.levels if v.triangles <= remaining]
            level = min(available, key=lambda v: (v.lod < target, abs(v.lod-target)),
                        default=None)
            if level is None:
                skipped.append(unit.key)
                continue
            remaining -= level.triangles
            selected.append(Request(unit, level))
        return Plan(tuple(selected), tuple(skipped), triangles - remaining)


def _read(request):
    if request.level.file is None:
        raise ValueError("inspect streams require a per-part loader")
    return request.level.file.read_bytes()


class Cache:
    """Keep only selected resources. By default read GLB bytes on demand."""

    def __init__(self, loader=_read):
        self._loader = loader
        self._active = {}

    def __getitem__(self, key):
        return self._active[key][1]

    def update(self, plan, *, max_loads=None):
        """Stage a new snapshot. A loader error leaves the previous snapshot intact."""
        limit = len(plan.selected) if max_loads is None else _count(max_loads)
        enter, stay, changed, pending = [], [], [], []
        active = {}
        for request in plan.selected:
            key = request.key
            old = self._active.get(key)
            if old and old[0] == request:
                stay.append(key)
                active[key] = old
            elif limit:
                active[key] = (request, self._loader(request))
                (changed if old else enter).append(key)
                limit -= 1
            else:
                pending.append(key)
        leave = [key for key in self._active if key not in active]
        self._active = active
        return Delta(tuple(enter), tuple(stay), tuple(leave), tuple(changed), tuple(pending),
                     sum(r.level.triangles for r, _ in active.values()))
