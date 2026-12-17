"""Deterministic, offline draping for shallow horizontal sheets. Units are metres."""

from dataclasses import dataclass
from math import dist, isfinite, sqrt


@dataclass(frozen=True)
class Drape:
    """Closed sheet with upper vertices first, then matching lower vertices."""

    points: tuple
    triangles: tuple
    max_strain: float
    last_motion: float
    contacts: int
    sampled_penetration: float

    def add(self, asset, name):
        """Add a frozen indexed shape and return its Meshwright part handle."""
        return asset.part("indexed", name, self.points, self.triangles, crease=55)

    def form(self):
        """Return a JSON-serializable native part form."""
        return {"indexed": {"points": self.points, "triangles": self.triangles}}


def _integer(value, high):
    return type(value) is int and 1 <= value <= high


def _shell(particles, nx, nz, thickness):
    count = len(particles)
    points = tuple((x, y + h, z) for h in (thickness, 0.) for x, y, z in particles)
    tris = []
    stride = nx + 1
    for j in range(nz):
        for i in range(nx):
            a = j * stride + i
            b, c, d = a + stride, a + stride + 1, a + 1
            top = ((a, b, d), (b, c, d)) if (i+j) % 2 else ((a, b, c), (a, c, d))
            tris.extend(top)
            for x, y, z in top:
                tris.append((x+count, z+count, y+count))
            for edge, u, v in ((i == 0, a, b), (j == nz-1, b, c),
                               (i == nx-1, c, d), (j == 0, d, a)):
                if edge:
                    tris.extend(((v, u, u+count), (v, u+count, v+count)))
    return points, tuple(tris)


def drape(width, depth, *, center=(0., .2, 0.), cells=(12, 12), thickness=.002,
          floor=0., pins=None, steps=80, iterations=4, dt=1/60, gravity=9.81,
          damping=.1, stretch=.88, bend=.15):
    """Settle a rectangular XZ sheet over a constant or callable floor(x,z).

    center and pins refer to the lower surface. pins maps (column,row) to
    world Y heights. steps is the integration budget, not a convergence test.
    """
    nx, nz = cells
    if not (_integer(nx, 96) and _integer(nz, 96) and _integer(steps, 1000)
            and _integer(iterations, 32) and nx*nz*steps*iterations <= 2_000_000):
        raise ValueError("Use 1..96 cells per axis, 1..1000 steps, 1..32 iterations "
                         "and at most 2 million cell iterations")
    cx, cy, cz = center
    if not all(isfinite(x) for x in (width, depth, thickness, cx, cy, cz, dt,
                                      gravity, damping, stretch, bend)):
        raise ValueError("Drape parameters must be finite")
    if not (0 < dt <= .05 and 0 <= gravity <= 100 and 0 <= damping <= 1
            and 0 <= stretch <= 1 and 0 <= bend <= 1):
        raise ValueError("Expected dt in (0,.05], gravity in [0,100] and weights in [0,1]")
    dx, dz = width/nx, depth/nz
    if not (1e-6 <= thickness <= min(dx,dz) and max(width, depth) <= 1e4):
        raise ValueError("Use positive cell spans at least as large as thickness (>=1 micron)")

    def height(x, z):
        h = float(floor(x, z) if callable(floor) else floor)
        if not isfinite(h) or abs(h) > 1e5:
            raise ValueError("Floor must return finite heights within 100 km")
        return h

    stride = nx + 1
    fixed = {}
    for (i, j), h in ({} if pins is None else pins).items():
        if not (type(i) is int and type(j) is int and 0 <= i <= nx and 0 <= j <= nz
                and isfinite(h) and abs(h) <= 1e5):
            raise ValueError("Pins need valid grid indices and finite bounded heights")
        fixed[i + j*stride] = h
    if max(abs(cx), abs(cy), abs(cz)) > 1e5:
        raise ValueError("Drape closer to the local origin")
    particles, rest, constraints = [], [], []
    for j in range(nz+1):
        for i in range(nx+1):
            idx = len(particles)
            x, z = cx + (i-nx*.5)*dx, cz + (j-nz*.5)*dz
            ground = height(x, z)
            if idx in fixed and fixed[idx] < ground:
                raise ValueError(f"Pin {(i,j)} lies below the floor")
            rest.append((x, z))
            particles.append([x, fixed.get(idx, max(cy, ground)), z])
            # Structural springs, two diagonals, and longer bending links.
            for u, v, weight in ((1,0,stretch), (0,1,stretch),
                                  (1,1,stretch*.65), (-1,1,stretch*.65),
                                  (2,0,bend), (0,2,bend)):
                end = idx + u + stride*v
                if weight and 0 <= i+u <= nx and j+v <= nz:
                    length = sqrt((u*dx)**2 + (v*dz)**2)
                    share = weight if idx in fixed or end in fixed else weight*.5
                    constraints.append((idx,end,length,share))
    free = [i for i in range(len(particles)) if i not in fixed]
    previous = [p[:] for p in particles]
    for _ in range(steps):
        for i in free:
            p, old = particles[i], previous[i]
            for k in range(3):
                old[k], p[k] = p[k], p[k] + (p[k]-old[k])*(1-damping)
            p[1] -= gravity*dt*dt
        for iteration in range(iterations):
            order = reversed(constraints) if iteration % 2 else constraints
            for i, j, length, share in order:
                a, b = particles[i], particles[j]
                x, y, z = b[0]-a[0], b[1]-a[1], b[2]-a[2]
                size = sqrt(x*x+y*y+z*z)
                if size == 0:
                    continue
                scale = share*(1-length/size)
                if i not in fixed:
                    a[0] += x*scale
                    a[1] += y*scale
                    a[2] += z*scale
                if j not in fixed:
                    b[0] -= x*scale
                    b[1] -= y*scale
                    b[2] -= z*scale
            # Preserve a single-valued graph. A 20% tether leaves every
            # projected triangle positively oriented even at extreme strain.
            for i in free:
                p = particles[i]
                x, z = rest[i]
                p[0] = min(x+.2*dx,max(x-.2*dx,p[0]))
                p[2] = min(z+.2*dz,max(z-.2*dz,p[2]))
                p[1] = max(p[1],height(p[0],p[2]))
    strain = max((abs(dist(particles[i], particles[j])/length-1)
                  for i,j,length,_ in constraints), default=0.)
    motion = max((dist(particles[i], previous[i]) for i in free), default=0.)
    contacts = sum(abs(y-height(x,z)) < 1e-8 for x,y,z in particles)
    points, triangles = _shell(particles, nx, nz, thickness)
    # Probe lower face centroids and edge midpoints as a coarse check for
    # collisions that fall between constrained samples on a curved support.
    penetration = 0.
    for tri in triangles:
        if min(tri) < len(particles):
            continue
        a, b, c = (points[i] for i in tri)
        for corners in ((a,b), (b,c), (c,a), (a,b,c)):
            x,y,z = (sum(axis)/len(corners) for axis in zip(*corners))
            penetration = max(penetration, height(x,z)-y)
    return Drape(points, triangles, strain, motion, contacts, penetration)
