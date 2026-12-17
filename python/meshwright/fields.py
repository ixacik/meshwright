"""Numerical surface populations and suspended paths for the Python source builder."""

from bisect import bisect_right
from dataclasses import dataclass
from itertools import product
from math import asinh, dist, floor, hypot, isfinite, sinh, sqrt
from random import Random


def _xyz(p):
    xyz = tuple(float(x) for x in p)
    if len(xyz) != 3 or not all(map(isfinite, xyz)):
        raise ValueError("Expected three finite coordinates")
    return xyz


def _unit(p):
    size = hypot(*p)
    if not size or not isfinite(size):
        raise ValueError("Expected a finite nonzero direction")
    return tuple(x / size for x in p)


def _delta(a, b):
    return tuple(y - x for x, y in zip(a, b))


def _frame(surface, u, v):
    h = 1e-5
    x, y, z = _delta(_xyz(surface(max(0, u-h), v)), _xyz(surface(min(1, u+h), v)))
    a, b, c = _delta(_xyz(surface(u, max(0, v-h))), _xyz(surface(u, min(1, v+h))))
    cross = (y*c-z*b, z*a-x*c, x*b-y*a)
    du = min(1, u+h) - max(0, u-h)
    dv = min(1, v+h) - max(0, v-h)
    return (_unit(cross), hypot(*cross)/(du*dv)) if any(cross) else (None, 0.)


def _areas(surface, grid):
    # Approximate each cell's area from the Jacobian at its midpoint.
    weights = []
    total = 0.
    for j in range(grid):
        for i in range(grid):
            _, area = _frame(surface, (i+.5)/grid, (j+.5)/grid)
            total += area
            weights.append(total)
    if not isfinite(total):
        raise ValueError("Surface area exceeded the numerical range")
    return weights


@dataclass(frozen=True)
class Site:
    """Candidate in [0,1]² with position, oriented normal and sampled scale."""
    u: float
    v: float
    position: tuple
    normal: tuple
    scale: float

    def attach(self, part, host):
        """Keep the original UV anchor as a relationship in native source."""
        return part.attach(host.surface(self.u, self.v))


def scatter(surface, count, radius, *, seed=0, mask=None, scale=(1, 1),
            attempts=None, area_grid=0):
    """Sample up to count sites with nonoverlapping spherical footprints.

    Use area_grid=N to weight an N by N grid by estimated surface area.
    Default candidates use uniform UVs. mask(site) gives acceptance probability in
    [0,1]. radius is in metres at scale 1. A fixed proposal budget can yield
    fewer sites than requested, including zero on a singular surface.
    """
    if type(count) is not int or count < 0:
        raise ValueError("Count must be a nonnegative integer")
    if attempts is None:
        attempts = 40 * count
    if type(attempts) is not int or attempts < 0:
        raise ValueError("Attempts must be a nonnegative integer")
    low, high = scale
    cell = 2 * radius * high
    if not (0 < low <= high and 0 < cell and isfinite(cell)):
        raise ValueError("Use a positive radius and an ordered positive scale range")
    if type(seed) is not int:
        raise ValueError("Seed must be an integer")
    if type(area_grid) is not int or not 0 <= area_grid <= 256:
        raise ValueError("Use an integer area_grid from 0 to 256")
    if not count or not attempts:
        return []
    weights = _areas(surface, area_grid)
    if weights and not weights[-1]:
        return []
    rng = Random(seed)
    bins = {}
    sites = []
    for _ in range(attempts):
        u, v, size, draw = (rng.random() for _ in range(4))
        if weights:
            index = min(bisect_right(weights, rng.random() * weights[-1]), len(weights)-1)
            u = (index % area_grid + u) / area_grid
            v = (index // area_grid + v) / area_grid
        normal, _ = _frame(surface, u, v)
        if normal is None:
            continue
        p = _xyz(surface(u, v))
        site = Site(u, v, p, normal, low + (high-low) * size)
        if mask is not None:
            chance = mask(site)
            if not 0 <= chance <= 1:
                raise ValueError("Mask probability must be between zero and one")
            if draw >= chance:
                continue
        # The largest possible exclusion diameter sets the cell size. Checking
        # all adjacent bins catches contacts across both UV seams and folds.
        x, y, z = (floor(t/cell) for t in p)
        neighbors = product(range(x-1, x+2), range(y-1, y+2), range(z-1, z+2))
        if any(dist(p, other.position) < radius * (site.scale + other.scale)
               for key in neighbors for other in bins.get(key, ())):
            continue
        bins.setdefault((x, y, z), []).append(site)
        sites.append(site)
        if len(sites) == count:
            break
    return sites


def catenary(start, end, length, *, segments=32, up=(0, 1, 0)):
    """Sample the equilibrium of an inextensible uniform suspended cable.

    The output includes both fixed ends. Samples are equally spaced along
    the analytic arc. The chordal polyline will be slightly shorter.
    """
    if type(segments) is not int or not 2 <= segments <= 65536:
        raise ValueError("Use 2 to 65536 segments")
    start, end, up = _xyz(start), _xyz(end), _unit(_xyz(up))
    delta = _delta(start, end)
    chord = hypot(*delta)
    if not isfinite(length) or not 0 < chord <= length:
        raise ValueError("Use distinct ends and a finite length at least their separation")
    rise = sum(d*n for d, n in zip(delta, up))
    horizontal = tuple(d-rise*n for d, n in zip(delta, up))
    span = hypot(*horizontal)
    if length == chord:
        return [start] + [tuple(x + d*(i/segments) for x, d in zip(start, delta))
                          for i in range(1, segments)] + [end]
    if span <= 1e-10 * length:
        raise ValueError("A hanging cable needs nonzero horizontal span")

    # y = a cosh(t) + constant, t = (x - x0)/a. Eliminate x0 using
    # arc length and endpoint rise, then solve the monotone sinh(q)/q.
    target = sqrt((length-rise)/span) * sqrt((length+rise)/span)
    lo, hi = 0., 32.
    for _ in range(64):
        q = (lo+hi)/2
        if sinh(q)/q < target:
            lo = q
        else:
            hi = q
    a = span / (2*q)
    mid = asinh(rise / (2*a*sinh(q)))
    t0 = mid - q
    samples = [start]
    for i in range(1, segments):
        t = asinh(sinh(t0) + (length/a)*(i/segments))
        fraction = (t-t0)/(2*q)
        # Difference of coshes without subtracting nearly equal heights.
        height = 2*a*sinh((t+t0)/2)*sinh((t-t0)/2)
        samples.append(tuple(x + fraction*d + height*n
                             for x, d, n in zip(start, horizontal, up)))
    return samples + [end]
