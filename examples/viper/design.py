"""SR II Viper GTS. Station distances in mm from nose. Run with Python, SciPy and NumPy."""

from pathlib import Path
from math import sin, cos, pi, sqrt, exp
import numpy as np
from scipy.interpolate import CubicSpline
from provenance import Document

root = Path(__file__).resolve().parents[1]
doc = Document(__file__)
doc.write("asset Viper:\n")


def line(s):
    print("    " + s, file=doc)


def group(s):
    line("\n    # " + s)


def fmt(v):
    if isinstance(v, (list, tuple, np.ndarray)):
        return "[" + ",".join(map(fmt, v)) + "]"
    return ("%.7f" % v).rstrip("0").rstrip(".") if abs(v) > 0.00000005 else "0"


def mm(v):
    return fmt(np.asarray(v) * 0.001)


def args(v):
    return mm(v)[1:-1]


def part(name, shape, mat="red", pos=None, rot=None, extra=""):
    if pos is not None:
        shape += ".offset(" + args(pos) + ")"
    if rot is not None:
        shape += ".rotate(" + fmt(rot) + ")"
    line(name + " = " + shape + ".material(" + mat + ")" + extra + doc.link(name))


def box(n, d, p, m="red", b=0, r=None, e=""):
    part(n, "box(" + args([*d, b]) + ")", m, p, r, e)


def cyl(n, r, h, p, m="dark", rot=None, b=0, s=0, e=""):
    part(n, "cylinder(" + args([r, h, b]) + (",sides=" + str(s) if s else "") + ")", m, p, rot, e)


def ring(n, a, b, h, p, m="alloy", rot=None, fil=0, e=""):
    part(n, "ring(" + args([a, b, h, fil]) + ")", m, p, rot, e)


def simplify_path(points, tolerance):
    """Keep the original ends and bends whose chord error exceeds tolerance (mm)."""
    if len(points) <= 2:
        return points
    chord = points[-1] - points[0]
    t = np.clip((points - points[0]) @ chord / max(chord @ chord, 1e-12), 0, 1)
    errors = np.linalg.norm(points - points[0] - t[:, None] * chord, axis=1)
    i = np.argmax(errors)
    if errors[i] <= tolerance:
        return points[[0, -1]]
    return np.vstack((
        simplify_path(points[:i + 1], tolerance)[:-1],
        simplify_path(points[i:], tolerance),
    ))


def tube(n, points, r, m="seal", e=""):
    if n.endswith(("RearJoint", "TailJoint", "LightSplit")):
        points = roll_tail(points)
    if len(points) > 9 and "Script" not in n:
        points = simplify_path(np.asarray(points), min(1.0, r * 0.15))
        # Limit the aspect ratio along long, nearly straight trim.
        longest = np.linalg.norm(np.diff(points, axis=0), axis=1).max()
        steps = max(1, int(np.ceil(longest / (60 * r))))
        if r < 8:
            outline = mm([[r * cos(t), r * sin(t)] for t in lin(0, 2 * pi, 6)[:-1]])
        else:
            outline = mm([2 * r, 2 * r])
        sections = f"[[0,{outline}],[1,{outline}]]"
        part(n, f"profile_sweep({mm(points)},{sections},steps={steps})", m, extra=e)
        return
    part(
        n,
        "sweep(" + mm(points) + "," + mm(r) + (", " + mm(1.25 * r) if len(points) > 2 else "") + ")",
        m,
        extra=e,
    )


def roll_tail(rows):
    a = np.asarray(rows, dtype=float)
    s = 2244 - a[..., 2]
    t = np.abs(a[..., 0])
    a[..., 2] += 158 * np.clip((s - 3730) / 590, 0, 1) ** 2 * np.clip((t - 556) / 300, 0, 1) ** 2
    return a


def panel(n, rows, back, m="red", e=""):
    if n.startswith(("Coach", "TailPanel")) or n[1:].startswith(("Flank2", "Brake", "TailVent", "Signal")):
        rows = roll_tail(rows)
    part(n, "panel([\n        " + ",\n        ".join(map(mm, rows)) + "], " + mm(back) + ")", m, extra=e)


def region(n, uv, d, params):
    if "wall=" in params and "lip=" not in params:
        params += ",lip=1mm"
    return '\n        .region("' + n + '",' + fmt(uv) + ",depth=" + mm(d) + "," + params + ")"


def lin(a=0, b=1, k=10):
    return np.linspace(a, b, k + 1)


def mix(a, b, t):
    return a + (b - a) * t


def strip(n, func, b, m="red", nu=18, nv=6, e=""):
    panel(n, [[func(u, v) for u in lin(k=nu)] for v in lin(k=nv)], b, m, e)


sides = [(1, "L"), (-1, "R")]


def save():
    # Normal builds publish Viper.mesh. Trace and explain never change it.
    doc.save(root)



def P(x, h, s):
    return np.array([x, h, 2244 - s])


def g(a):
    return exp(-a * a)


def sat(a):
    return min(1, max(0, a))


def ease(a):
    t = sat(a)
    return t * t * (3 - 2 * t)


line("""include "materials/automotive.mesh"
    segments = 12
    silhouette = [0.45,400]
    triangle_budget = 175000
    red = material("#D90910",0.26,0.06,clearcoat=1,clearcoat_roughness=0.105,orange_peel=0.06)
    stone = material("#F0F1EE",0.245,0.13,clearcoat=1,clearcoat_roughness=0.105)
    recess = material("#680408",0.37,clearcoat=0.5)
    seal = material("#121216",0.49)
    dark = material("#07070A",0.84)
    glass = material("#AFBBC0",0.074,transmission=0.86,ior=1.51,thickness=5mm,tint="#82ADA5",attenuation_distance=25mm)
    hide = material("#1F2024",0.52,finish="leather",grain=0.3,tile=[65mm,65mm])
    alloy = material("#CFD0D6",0.225,0.86)
    gun = material("#26252B",0.29,0.68,clearcoat=0.58)
    coal = material("#151519",0.31,0.37)
    ruby = material("#950210",0.19,0.2,clearcoat=1)
    amber = material("#F37107",0.23,0.2,clearcoat=1)""")
# Nominal station, plan half-width, central spine, fender peak, outer roll-off, plan sweep.
stations = [
    [100, 887, 542, 564, 101, 255],
    [210, 902, 609, 636, 106, 210],
    [420, 919, 694, 732, 100, 132],
    [660, 925, 747, 794, 80, 54],
    [840, 926, 768, 808, 71, 21],
    [1140, 918, 783, 803, 86, 0],
    [1400, 896, 788, 790, 95, 0],
    [1660, 866, 789, 779, 102, 0],
    [1960, 855, 801, 780, 109, 0],
    [2360, 875, 822, 799, 106, 0],
    [2670, 911, 846, 832, 103, 0],
    [3010, 948, 870, 855, 99, 0],
    [3264, 961.5, 873, 862, 100, 0],
    [3590, 951, 841, 828, 110, 0],
    [3910, 936, 807, 797, 126, -10],
    [4120, 912, 807, 800, 123, -20],
    [4260, 889, 843, 832, 130, -32],
    [4360, 850, 891, 872, 145, -45],
]
st = np.array(stations)
schedule = CubicSpline(st[:, 0], st[:, 1:], bc_type="natural")


def sweep(t):
    return 0.32 * t * t + 0.68 * abs(t) ** 6


def crown(a, t):
    w, c, h, d, l = schedule(a)
    b = abs(t)
    h0 = c + (h - c) * ease(b / 0.755)
    h0 -= d * (1 - sqrt(max(0, 1 - sat((b - 0.755) / 0.245) ** 2)))
    h0 -= (39 * g((a - 1350) / 600) + 18 * g((a - 615) / 420)) * g((b - 0.50) / 0.135)
    return P(w * t, h0, a + l * sweep(t))


# Body colour and Stone White bands share station rows.
def bands(name, f, cuts, back, stations, outer):
    for i, (l, r, mat) in enumerate(
        [
            (-1, -cuts[1], "red"),
            (-cuts[1], -cuts[0], "stone"),
            (-cuts[0], cuts[0], "red"),
            (cuts[0], cuts[1], "stone"),
            (cuts[1], 1, "red"),
        ]
    ):

        def fun(u, v):
            if i == 0:
                u = 1 - cos(u * pi / 2)
            if i == 4:
                u = sin(u * pi / 2)
            return f(mix(l, r, u), v)

        columns = lin(k=[outer, 4, 2, 4, outer][i])
        rows = [[fun(u, v) for u in columns] for v in stations]
        panel(name + str(i), rows, back, mat)


group("Clamshell and haunches")


def scoop_width(v):
    return 32 + 94 * ease((v - 0.12) / 0.77)


def hood(t, a):
    w = schedule(a)[0]
    x = abs(t) * 900
    v = sat((a - 170) / 216)
    # Keep two columns on either side of the scoop wall. A uniform grid
    # here lets white paint break through the recessed intake floor.
    if 45 < x < 252 and a < 550:
        inner = max(49, scoop_width(v))
        fitted = np.interp(x, lin(45, 252, 4), [45, inner, inner + 6, 180, 252])
        x = mix(fitted, x, ease((a - 392) / 158))
        t = np.copysign(x / 900, t)
    q = crown(
        a, t * 900 / w if x <= 252 else (1 if t > 0 else -1) * (252 + (w - 252) * (x - 252) / 648) / w
    )
    if a <= 392 and x <= max(45, scoop_width(v)) + 0.1:
        q[1] -= 55 * v**1.65
    # Sink the cockpit pan within the footprint of the greenhouse.
    x = abs(q[0])
    opening = (
        ease((a - 1640 - 395 * (x / 752) ** 2) / 110)
        * ease((4100 - 490 * (x / 830) ** 2 - a) / 145)
        * ease((739 + 0.046 * (a - 1999) - x) / 93)
    )
    q[1] -= 535 * opening
    return q


# Keep the scoop and hood at matching stations, then open up the spacing.
hood_rows = np.r_[100, 135, lin(170, 386, 10), 394, lin(440, 4360, 58)]
bands("Coach", hood, [0.05, 0.28], [0, -20, 0], hood_rows, 23)
ss = lin(100, 4360, 600)
inv = CubicSpline(ss + schedule(ss)[:, 4], ss)


def shoulder(s):
    w, c, h, d, l = schedule(inv(s))
    return w, h - d


def flank(s, y, k):
    w, h = shoulder(s)
    t = (h - y) / 500
    inset = 1 - 0.93 * g((s - 820) / 440) - 0.94 * g((s - 3264) / 480)
    # The leading edge of each door sits deep in the hot air outlet.
    b = sat((y - 270) / 480)
    axis = 1620 - 47 * sin(pi * b) + 376 * b**3
    gap = s - axis
    void = ease((s - 1290) / 190) * ease((2120 - s) / 140) * ease((y - 238) / 139) * ease((760 - y) / 170)
    inset2 = void * (80 * g(gap / 104) + 36 * g((gap - 64) / 230))
    shoulder_line = 13 * g((y - 622 - 0.081 * (s - 1830)) / 92) * g((s - 2270) / 580)
    if s > 3643:
        w += ease((s - 3643) / 320) * (
            13 * g((y - 363) / 57) - 16 * g((y - 477) / 74) - 53 * ease((330 - y) / 100)
        )
    return P(
        k * (w - 48 * t * t * inset + 6 * sin(3 * t) + (-inset2 + shoulder_line) * ease((h - y) / 115)),
        y,
        s,
    )


# The disc face has a normalized planar UV chart. Share the drilled pattern
# between all four wheels instead of placing a cylinder at each mark.
line('drilled = material("#999895",0.4,0.88,finish="brushed",grain=0.2,size=[330mm,330mm],resolution=256)')
for i, radius in enumerate([118, 134, 150]):
    for j in range(20):
        angle = pi * (18 * j + 3 * i) / 180
        center = fmt([0.5 + radius * cos(angle) / 330, 0.5 + radius * sin(angle) / 330])
        line(f'    .mask("hole{i}_{j}",circle={center},radius=3mm,color="#08080B",height=-1mm)')

# One tile around the rim per rivet. The outer wall, face, bore and back
# are each 18 mm wide, placing the front face at V = 0.625.
line("""hardware = material("#151519",0.31,0.37,size=[34mm,72mm],resolution=128,padding=0)
        .mask("rivet",circle=[0.5,0.625],radius=4.5mm,color="#CFD0D6",roughness=0.22,metallic=0.86,height=1mm)
    component bbs(w,r,d):
        carcass = ring(222mm,r-0.8mm,w,31mm).offset(y=-w).material(tyre_rubber)
        pattern = ring(r-9mm,r,w-62mm).offset(y=31mm-w).material(tyre_tread).uv("wrap",[16,1],rotate=90deg)
        for radius in [258,291]:
            ridge = ring((radius-1)*1mm,radius*1mm,1.8mm).offset(y=-0.9mm).material(tyre_rubber)
        barrel = ring(208mm,229mm,w-38mm).offset(y=14mm-w).material(gun)
        rim = ring(214mm,237mm,13mm,4mm).offset(y=-10mm).material(polished_aluminium)
        step = ring(210mm,218mm,d+8mm).offset(y=-d-7mm).material(alloy)
        bead = ring(201mm,213mm,8mm).offset(y=-d).material(polished_aluminium)
        web = ring(188mm,206mm,18mm).offset(y=-d-15mm).material(hardware).uv("wrap",[36,1])
        rotor = cylinder(165mm,26mm).offset(y=-d-80mm).material(drilled).uv("wrap")
        bell = cylinder(90mm,26mm,3mm).attach(rotor.top).material(gun)
        pads = box(55mm,69mm,147mm,12mm).offset(145mm,-d-100mm,0).material(caliper_red)
        central = cylinder(74mm,38mm,5mm).offset(y=-d-35mm).material(coal)
        ribs = [[0,[27mm,26mm,4mm]],[0.33,[14mm,24mm,3mm]],[0.8,[11mm,20mm,3mm]],[1,[18mm,23mm,3mm]]]
        for branch in [1,-1]:
            spoke = profile_sweep([[0,-12mm,0],[34mm,-6mm,branch*7mm],[80mm,-4mm,branch*28mm],[135mm,-13mm,branch*48mm]],ribs,up=[0,0,1],steps=1)
                .attach(central.top).radial(12,56mm,0deg).material(gun)
        seat = cylinder(13mm,3mm).attach(central.top).radial(6,51mm,15deg).material(dark)
        bolt = cylinder(9mm,9mm,sides=6).attach(central.top).radial(6,51mm,15deg).material(alloy)
        cap = cylinder(35mm,8mm,2mm).attach(central.top).material(gun)
        trim = ring(29mm,31mm,2mm).attach(cap.top).material(alloy)
        crest = cylinder(19mm,1.5mm,sides=5).attach(cap.top).material(ruby)
        valve = cylinder(5mm,22mm,1mm,sides=12).attach(web.top).radial(1,202mm,22deg).material(seal)""")
axles = [(820, 325, 275, 760, 366), (3264, 329, 335, 770, 379)]
for k, S in sides:
    for i, (a, b, base) in enumerate([(355, 454, 119), (1186, 2885, 270), (3643, 4315, 243)]):

        def side(u, v):
            s = mix(a, b, u)
            return flank(s, mix(shoulder(s)[1], base, v), k)

        strip(S + "Flank" + str(i), side, [-k * 7, 0, 0], "red", [3, 44, 13][i], [6, 15, 16][i])
    for i, (a, r, w, track, ar) in enumerate(axles):
        n = S + ["Front", "Rear"][i]

        def arch(u, v):
            s = a - ar * cos(pi * u)
            y = r + (ar + 1) * sin(pi * u)
            return flank(s, mix(shoulder(s)[1], y, v), k)

        strip(n + "Eyebrow", arch, [-k * 14, 0, 0], "red", 32, 5)
        strip(
            n + "Well",
            lambda u, v: arch(u, 1) - np.array([k * (12 + v * 420), 0, 0]),
            [0, 6, 0],
            "wheel_well_felt",
            32,
            1,
        )
        rot = [0, 0, -k * 90]

        def hub(x):
            return P(k * (track + x), r, a)

        partname = n + "BBS"
        line(
            partname
            + " = bbs("
            + args([w, r, 22 if not i else 41])
            + ").offset("
            + args(hub(w / 2))
            + ").rotate("
            + fmt(rot)
            + ")"
        )

    def rocker(u, v):
        s = 1186 + 1699 * u
        x = abs(flank(s, 270, k)[0])
        return P(
            k
            * (
                mix(x, 879 + 20 * cos(u * pi * 2), ease(v * 2))
                + 34 * sin(pi * v) ** 0.57
                - 18 * ease((v - 0.7) / 0.3)
            ),
            270 - 168 * v,
            s,
        )

    strip(S + "Sill", rocker, [-k * 116, 0, 0], "red", 20, 10)
    strip(
        S + "RunningBoard",
        lambda u, v: P(k * (776 + 158 * v + 15 * cos(2 * pi * u)), 107 - 3 * v, 1191 + 1689 * u),
        [0, -8, 0],
        "carbon_twill",
        16,
        1,
    )

    def fall(y):
        b = sat((y - 270) / 480)
        return 1620 - 47 * sin(pi * b) + 376 * b**3

    def seam(s, y):
        return flank(s, y, k) + [1.2 * k, 0, 0]

    tube(S + "SillGap", [seam(s, 271) for s in lin(1193, 2878, 72)], 4)
    tube(
        S + "HingeGap", [seam(fall(y) + 94 - 50 * ease((y - 582) / 100), y) for y in lin(280, 692, 43)], 3.1
    )
    tube(S + "LatchGap", [seam(2674 + 391 * v + 12 * sin(pi * v), 280 + 463 * v) for v in lin(k=36)], 3.4)
    tube(S + "DoorGap", [seam(s, 280) for s in lin(fall(280) + 94, 2674, 55)], 3)
    strip(
        S + "Gills",
        lambda u, v: (
            seam(fall(291 + 347 * v) + mix(-33, 20, u) * sin(0.01 + 3.1 * v) ** 0.5, 291 + 347 * v)
            + [k * 7, 0, 0]
        ),
        [-k * 10, 0, 0],
        "dark",
        2,
        18,
    )


# Cabin
def rail(s):
    return 752 + 0.048 * (s - 1999)


def sill(s):
    return 765 + 0.066 * (s - 1999)


def edge(s):
    return 1116.7 + 24 * sin(pi * (s - 2390) / 760)


def roof(t, s):
    return P(t * 586, edge(s) + 62 * sqrt(max(0, 1 - t * t)) - 21 * g(t / 0.3), s)


def window(t, v):
    b = 1595 + 404 * t * t
    a = 2290 + 100 * t * t
    return P(
        t * (mix(752, 586, v) + 22 * sin(pi * v)),
        mix(789 - 24 * t * t - 26 * g((abs(t) - 0.59) / 0.22), roof(t, a)[1], v) + 22 * sin(pi * v),
        mix(b, a, v) - 34 * sin(pi * v),
    )


def hatch(t, v):
    q = roof(t, 3170 - 110 * t * t) * (1 - v) + P(rail(3620) * t, 805 + 67 * t * t, 4110 - 490 * t * t) * v
    return q + np.array([22 * t * sin(pi * v), 19 * sin(pi * v), 0])


for name, fn, back in [("Screen", window, [0, -6, -5]), ("Backlight", hatch, [0, -7, 4])]:
    strip(name, lambda u, v: fn(2 * u - 1, v), back, "glass", 40, 10)
    for i, d in enumerate([0, 1]):
        tube(name + "Seal" + str(i), [fn(t, d) for t in lin(-1, 1, 80)], 9 if d else 13)
bands(
    "Roof",
    lambda t, v: roof(t, mix(2290 + 100 * t * t, 3170 - 110 * t * t, v)),
    [45 / 586, 252 / 586],
    [0, -5, 0],
    lin(k=10),
    14,
)


def sail(u, v, k):
    q = mix(window(k, v), hatch(k, 1 - v), u)
    q[1] += v * (edge(mix(2390, 3060, u)) - mix(edge(2390), edge(3060), u))
    q[0] += k * 14 * sin(pi * u) * sin(pi * v)
    return q


for k, S in sides:
    cut = [
        (0.028, 0.075),
        (0.036, 0.265),
        (0.058, 0.61),
        (0.105, 0.803),
        (0.209, 0.891),
        (0.412, 0.91),
        (0.63, 0.889),
        (0.775, 0.82),
        (0.814, 0.69),
        (0.769, 0.47),
        (0.714, 0.26),
        (0.667, 0.09),
        (0.63, 0.052),
        (0.48, 0.05),
        (0.22, 0.047),
        (0.067, 0.043),
    ]
    strip(
        S + "Sail",
        lambda u, v: sail(u, v, k),
        [-k * 6, 0, 0],
        "red",
        24,
        14,
        region(
            S + "SideWindow",
            cut,
            22,
            "smooth=true,lip=3mm,rim=seal,wall=seal,cover=glass,thickness=3mm,clearance=1mm",
        ),
    )
    strip(
        S + "Pillar",
        lambda u, v: sail(0.51 + 0.14 * v + 0.029 * u, 0.047 + 0.85 * v, k) + [k * 2, 0, 0],
        [-k * 5, 0, 0],
        "seal",
        1,
        10,
    )
    tube(S + "Drip", [window(k, v) for v in lin(k=36)], 15, "red")
    strip(S + "BeltFill", lambda u, v: sail(u, 0, k) - [0, 90 * v, 0], [-k * 12, 0, 0], "red", 24, 1)
    tube(S + "HatchRail", [hatch(k, v) for v in lin(k=36)], 23, "red")
    tube(S + "WindowBase", [sail(u, 0.044, k) for u in lin(0.016, 0.68, 44)], 9)
    tube(S + "Crown", [sail(u, 1, k) for u in lin(k=44)], 14, "red")
    # Rear quarter filler cap and latch
    q = sail(0.824, 0.375, k)
    if k == -1:
        rot = [0, 0, 63]
        axis = np.array([-0.891, 0.454, 0])
        cyl("FillerSeat", 91, 20, q - 13 * axis, "seal", rot, 6)
        cyl("FuelDoor", 78, 24, q - 7 * axis, "polished_aluminium", rot, 9)
        ring("FillerBand", 62, 66, 2, q + 16 * axis, "gun", rot)
        cyl("Cap", 56, 6, q + 14 * axis, "alloy", rot, 2)
        for i in range(8):
            a = pi * i / 4
            cyl(
                "CapBolt" + str(i),
                4,
                3,
                q + 16 * axis + np.array([0.454 * cos(a), 0.891 * cos(a), sin(a)]) * 71,
                "gun",
                rot,
                0,
                6,
            )
    q = sail(0.621, 0.204, k)
    cyl(S + "ReleaseRing", 31, 13, q - [6 * k, 0, 0], "seal", [0, 0, -k * 63], 4)
    cyl(S + "Release", 23, 15, q, "gun", [0, 0, -k * 63], 4)
    # Streamlined pedestal and mirror shell
    tube(S + "Foot", [P(k * 780, 765, 2010), P(k * 860, 858, 2038), P(k * 937, 873, 2040)], 26, "red")

    def mirror(u, v):
        t = 2 * pi * u
        d = sin(v * pi * 0.49) * 0.978 + 0.022
        return P(
            k * (951 + d * (117 * cos(t) + 12 * sin(t))),
            878 + d * 65 * sin(t),
            1966 + 121 * (1 - cos(v * pi * 0.5)) + 22 * d * cos(t),
        )

    strip(S + "Mirror", mirror, [0, 0, -6], "red", 24, 7)

    def face(u, v):
        q = mirror(u, 1)
        return mix(P(k * 951, 878, 2088), q, v**2 * 0.95 + 0.025)

    strip(S + "LookingGlass", face, [0, 0, 6], "reflector_chrome", 24, 2)
    tube(S + "Gasket", [mirror(t, 1) for t in lin(k=48)], 5)
    blade = lambda u: window(k * (0.07 + 0.8 * u), 0.064 + 0.059 * u) + [0, 12, 8]
    tube(S + "Wiper", [blade(u) for u in lin(k=32)], 8, "seal")
    tube(S + "Arm", [window(k * 0.67, 0.01), blade(0.46) + [0, 8, 7], blade(0.27)], 7, "coal")
group("Front fascia and air ducts")


# Bumper follows rolled bonnet seam. The grille has a separate, painted splitter.
def lip(x):
    return crown(100, x / 887)


def nose(x, h):
    t = x / 887
    _, h0, _ = lip(x)
    b = sat((h - 350) / (h0 - 350))
    d = 100 * (1 - sqrt(max(0, 1 - b * b))) * 0.32 + 68 * b * b * b
    d += 30 * ease((336 - h) / 90) - 30 * ease((195 - h) / 55) + 47 * ease((136 - h) / 49)
    d += 28 * ease((380 - h) / 100) * ease((h - 175) / 60)
    d *= 1 - abs(t) ** 6
    x1 = x + (flank(355, h, 1)[0] - 887) * t**9
    d += 93 * exp(-((((abs(x) - 718) / 105) ** 2 + ((h - 281) / 95) ** 2) ** 2))
    return P(x1, h, d + 355 * sweep(t))


# Exact continuous station at leading edge
def facept(x, h):
    p = nose(x, h)
    f = sat((h - 352) / (lip(x)[1] - 352))
    return p + (lip(x) - nose(x, lip(x)[1])) * f * f


def throat(x):
    return 336 + 12 * (x / 540) ** 2


def lower(x):
    return 168 + 7 * (x / 540) ** 2


def upper(x):
    return throat(x) - 53 * (1 - sqrt(max(0, 1 - sat((abs(x) - 470) / 90) ** 2)))


def bottom(x):
    return lower(x) + 45 * (1 - sqrt(max(0, 1 - sat((abs(x) - 470) / 90) ** 2)))


def noseband(n, start, end, fn, ny):
    for i, (l, r, m, nx) in enumerate(
        [
            (-end, -252, "red", 14),
            (-252, -45, "stone", 4),
            (-45, 45, "red", 2),
            (45, 252, "stone", 4),
            (252, end, "red", 14),
        ]
    ):
        strip(n + str(i), lambda u, v: fn(mix(l, r, u), v), start, m, nx, ny)


noseband("Bridge", [0, 0, -6], 560, lambda x, v: facept(x, mix(upper(x), lip(x)[1], v)), 12)
noseband("Airdam", [0, 0, -6], 560, lambda x, v: facept(x, mix(88 + 23 * (x / 560) ** 2, bottom(x), v)), 8)


def duct(x, v, y):
    p = facept(x, y)
    return p + [0, (-1 if y > 240 else 1) * 15 * (1 - exp(-v * 10)), -v * 170]


for i, yfn in enumerate([upper, bottom]):
    noseband("Duct" + str(i), [0, (-1 if i else 1) * 5, 0], 560, lambda x, v: duct(x, v, yfn(x)), 4)
noseband(
    "Blade",
    [0, -12, 0],
    554,
    lambda x, v: P(x, 260 + 10 * (x / 560) ** 2 + 5 * sin(pi * v), 39 + 355 * sweep(x / 887) + 175 * v),
    3,
)
strip(
    "Crosshair",
    lambda u, v: P(
        39 * (2 * u - 1) * (1 + 0.4 * cos(2 * pi * v)), 156 + 192 * v, 40 - 27 * v + 11 * (2 * u - 1) ** 2
    ),
    [0, 0, -155],
    "red",
    5,
    8,
)
line("""matrix = material("#07080B",0.67,0.12,size=[64mm,64mm],resolution=256,padding=0)
        .mask("fins",rect=[[0.43,0],[0.57,1]],repeat=[8,1],color="#27282B",height=0.75mm)
        .mask("supports",rect=[[0,0.44],[1,0.56]],repeat=[1,4],color="#242528",height=0.85mm)
    optic = material("#405975",0.078,0.66,clearcoat=1)
    reversingFog = material("#D6DCE5",0.26,0.22,clearcoat=1,emissive="#6F6D6C")
    silver = material("#B9C1CA",0.19,0.59,clearcoat=1)""")
box("Radiator", [1160, 232, 34], P(0, 138, 272), "matrix", 8, e='.uv("box",[18,4])')
for k, S in sides:

    def cheek(u, v):
        x = 560 + 327 * u
        h = mix(111 + 8 * u, lip(x)[1], v)
        return facept(k * x, h)

    strip(S + "Cheek", cheek, [0, 0, -8], "red", 22, 23)
    strip(
        S + "IntakeSide",
        lambda u, v: facept(k * 560, mix(bottom(560), upper(560), u)) - [k * 15 * v, 0, 180 * v],
        [-k * 6, 0, 0],
        "recess",
        2,
        2,
    )
    # Fog reflector in a moulded well
    rot = [90, 0, -k * 28]
    axis = np.array([k * 0.469, 0, 0.883])
    q = facept(718 * k, 281) + axis * 21
    cyl(S + "FogCup", 64, 63, q - 56 * axis, "seal", rot, 6)
    cyl(S + "FogBright", 55, 25, q - 14 * axis, "alloy", rot, 4)
    ring(S + "FogBezel", 51, 56, 8, q + 7 * axis, "reflector_chrome", rot, 2)
    cyl(S + "FogFill", 49, 5, q + 9 * axis, "reversingFog", rot, 2)

    def fog(u, v):
        b = 2 * pi * u
        d = 0.014 + 0.986 * v
        return (
            q
            + axis * (15 + 14 * (1 - d * d))
            + 49 * d * np.array([0.883 * cos(b), sin(b), -k * 0.469 * cos(b)])
        )

    strip(S + "FogGlass", fog, -axis * 3, "headlight_lens", 24, 5)
    ring(S + "SealRing", 49, 58, 8, q + 12 * axis, "seal", rot, 2)
    tube(
        S + "HoodJoint",
        [flank(s, 462 - 5 * sin(pi * (s - 355) / 130) + 3 * (s - 355) / 130, k) for s in lin(355, 485, 14)],
        2.8,
    )
    # Front wheel-arch and rocker returns
    for j, (s, y, m) in enumerate([(454, 119, -1), (1186, 105, 1), (2885, 105, -1), (3643, 243, 1)]):
        r = 325 if j < 2 else 329
        strip(
            S + "Spat" + str(j),
            lambda u, v: flank(s + u * m * 24, mix(y, r, v), k),
            [-k * 124, 0, 0],
            "red",
            1,
            4,
        )
    for i, (a, r, w, track, ar) in enumerate(axles):
        strip(
            S + "Tub" + str(i),
            lambda u, v: P(k * 526, mix(105, r + (ar + 1) * sin(pi * u), v), a - ar * cos(pi * u)),
            [-32 * k, 0, 0],
            "wheel_well_felt",
            32,
            1,
        )
        cyl(S + "Shaft" + str(i), 55, 326, P(k * 500, r, a), "gun", [0, 0, -90 * k])
        for j, side in enumerate([-1, 1]):
            box(
                S + "Flap" + str(i) + str(j),
                [w + 70, 137, 9],
                P(k * (track - 65), 191 if side < 0 or i == 0 else 240, a + ar * side),
                "dark",
                0,
            )
    # Wrap-around indicator
    for j, m in enumerate(["recess", "amber"]):

        def marker(u, v):
            t = 2 * pi * u
            b = 0.04 + v * (0.96 - 0.11 * j)
            y = 391 + 31 * sin(t) * b
            s = 354 + 58 * cos(t) * b
            return flank(s, y, k) + [k * (3 + j * 4 + 2 * (1 - b * b)), 0, 0]

        strip(S + "Marker" + str(j), marker, [-k * 5, 0, 0], m, 20, 2)
    tube(
        S + "JointReturn",
        [facept(k * x, mix(462, lip(x)[1], ease((887 - x) / 51))) for x in lin(836, 887, 18)],
        2.9,
    )
tube("ClamshellSeam", [lip(x) for x in lin(-836, 836, 114)], 3.3, "seal")
box("Pan", [1590, 92, 1530], P(0, 118, 2040), "dark", 25)


group("Compound headlamps, Fresnel rings and scoop")


def oval(u, v):
    a, b = 2 * u - 1, 2 * v - 1
    return a * sqrt(1 - 0.47 * b * b), b * sqrt(1 - 0.47 * a * a)


def lamp(k, u, v, h=0):
    x = 623 + 219 * u
    a = 100 + 20 + 32 * u + 105 * v * (1 + 0.29 * u)
    # Continue through the bonnet shut line onto the bumper.
    q = crown(a, k * x / 887)
    q[2] -= 0.005 * max(0, 100 - a) ** 2
    return q + np.array([0, 0.76, 0.76]) * h


for k, S in sides:

    def pod(u, v, f, h, bulge):
        a, b = oval(u, v)
        return lamp(k, a * f, b * f, h + (1 - a * a - b * b) * bulge)

    for i, (f, h, bulge, m) in enumerate(
        [(1.04, 5, 4, "seal"), (1, 7, 5, "gun"), (0.952, 9, 6, "silver"), (0.885, 11, 6, "gun")]
    ):
        strip(S + "Bucket" + str(i), lambda u, v: pod(u, v, f, h, bulge), [0, -4, -4], m, 14, 7)
    for i, (u0, v0, r) in enumerate([(-0.52, -0.08, 40), (-0.035, 0.035, 56), (0.52, 0.05, 61)]):
        n = S + "Projector" + str(i)

        def light(u, v, f, d):
            a, b = oval(u, v)
            return lamp(k, u0 + f * a * r / 219, v0 + f * b * r / 149, 17 + d)

        for j, (f, d, m) in enumerate(
            [
                (1.16, 0, "seal"),
                (1.05, 1.8, "reflector_chrome"),
                (0.93, 3, "alloy"),
                (0.81, 4, "coal"),
                (0.715, 5, "silver"),
                (0.595, 6, "optic" if i != 1 else "reflector_chrome"),
            ]
        ):
            strip(n + "Ring" + str(j), lambda u, v: light(u, v, f, d), [0, -1.7, -1.7], m, 5, 5)
        strip(
            n + "Lens",
            lambda u, v: light(u, v, 0.61, 7 + 7 * (1 - sum(t * t for t in oval(u, v)))),
            [0, -1.5, -1.5],
            "headlight_lens",
            7,
            7,
        )
    strip(S + "Fairing", lambda u, v: pod(u, v, 1.012, 10, 31), [0, -2, -2], "headlight_lens", 20, 12)

    # Five stamped louvers on the crest, with individual rolled leading edges
    def hoodpoint(x, a, h=0):
        return crown(a, k * x / schedule(a)[0]) + [0, h, 0]

    def vent(x, a, h=0):
        return hoodpoint(633 + x * 115, a + 13 * x * x, h)

    for i in range(5):
        a = 680 + i * 66
        strip(
            S + "Slot" + str(i),
            lambda u, v: vent((u * 2 - 1) * (0.87 + 0.09 * sin(pi * v)), a + 50 * v, 2),
            [0, -3, 0],
            "recess",
            8,
            2,
        )
        strip(
            S + "Vane" + str(i),
            lambda u, v: vent(2 * u - 1, a - 15 + 51 * v, 2 + 17 * (sin(u * pi) ** 0.38) * v**1.65),
            [0, -4, 0],
            "red",
            10,
            3,
        )
    for j in range(2):
        tube(
            S + "ExtractorBorder" + str(j),
            [vent(j * 2.18 - 1.09, a, 1) for a in lin(646, 1012, 18)],
            1.8,
            "recess",
        )
        tube(
            S + "ExtractorEnd" + str(j),
            [vent(x, 646 + j * 366, 1) for x in lin(-1.09, 1.09, 18)],
            1.8,
            "recess",
        )


def ductpoint(x, a, h):
    return crown(a, x / schedule(a)[0]) + [0, h, 0]


def scoop(u, v):
    w = scoop_width(v)
    return ductpoint(w * (2 * u - 1), 170 + 216 * v, 1 - 46 * v**1.65)


strip("RamAirFloor", scoop, [0, -6, 0], "recess", 10, 10)
for i in range(2):
    strip(
        "RamAirSide" + str(i),
        lambda u, v: scoop(i, u) + [0, v * (1 + 46 * u**1.65), 0],
        [4 * (1 - 2 * i), 0, 0],
        "recess",
        10,
        1,
    )
strip("RamAirMouth", lambda u, v: scoop(u, 1) + [0, 50 * v, 0], [0, 0, -6], "dark", 8, 1)
strip(
    "RamAirBrow",
    lambda u, v: ductpoint((u * 2 - 1) * 137, 381 + 57 * v, (1 - v) ** 2 * (5 + 7 * sin(pi * u))),
    [0, -5, 0],
    "red",
    12,
    4,
)


group("Kamm tail, rear lamps and centre exhaust")
# Closed rear valance with a rolled kick and projecting bumper.
tail = CubicSpline(
    [207, 225, 249, 277, 309, 340, 371, 396, 417, 430, 449, 510, 580, 640, 700, 745, 790, 842, 875, 891],
    [
        4200,
        4290,
        4366,
        4412,
        4449,
        4475,
        4488,
        4484,
        4465,
        4412,
        4376,
        4373,
        4377,
        4365,
        4337,
        4306,
        4302,
        4331,
        4362,
        4360,
    ],
    bc_type="natural",
)


def stern(x, y):
    t = x / 850
    top = crown(4360, t)
    base = 207 + 36 * t * t
    a = sat((y - base) / (top[1] - base))
    s = tail(207 + 684 * a)
    q = flank(4315, y, 1)
    w = x + (q[0] - 850) * t**7 - 75 * t**17 * (1 - abs(t))
    # Plate recess and lateral pressure vents
    d = 65 * ease((265 - abs(x)) / 42) * ease((y - 450) / 37) * ease((656 - y) / 37)
    d += 30 * ease((672 - abs(x)) / 34) * ease((28 - abs(y - 288)) / 14)
    return P(w, y, mix(s, 4315, sweep(t)) - d)


def tailpoint(t, v):
    x = 850 * t
    return stern(x, mix(207 + 36 * t * t, crown(4360, t)[1], v))


bands("TailPanel", tailpoint, [45 / 850, 252 / 850], [0, 0, 9], lin(k=42), 24)
line("""stop = material("#9D0212",0.22,0.22,clearcoat=1,clearcoat_roughness=0.1,size=[42mm,46mm],resolution=256,padding=0)
        .mask("lenses",rect=[[0.14,0.12],[0.84,0.91]],repeat=[8,8],color="#C0111E",height=0.35mm)
        .mask("reflector",rect=[[0,0.1],[1,0.24]],repeat=[1,6],color="#760310",height=0.2mm)
    reversing = material("#DBDCE0",0.21,0.48,clearcoat=1)""")
for k, S in sides:

    def tail_lamp(u, v, f, d):
        a, b = oval(u, v)
        x = 561 + 204 * a * f
        y = 603 + 63 * b * f - 18 * a * a - 13 * a
        return stern(k * x, y) + [0, 0, -d]

    for j, (f, d, m) in enumerate([(1.045, 5, "seal"), (1, 11, "ruby"), (0.93, 16, "stop")]):
        strip(
            S + "Brake" + str(j),
            lambda u, v: tail_lamp(u, v, f, d),
            [0, 0, 9],
            m,
            16,
            6,
            '.uv("wrap",[8,3])',
        )

    def signal(u, v, d):
        a, b = oval(u, v)
        return stern(k * (513 + 143 * a), 494 + 26 * b) + [0, 0, -d]

    strip(S + "SignalSeal", lambda u, v: signal(u, v, 6), [0, 0, 8], "seal", 14, 5)
    for i, m in enumerate(["reversing", "amber"]):
        strip(
            S + "Signal" + str(i),
            lambda u, v: signal(0.04 + 0.46 * (i + u), 0.09 + 0.82 * v, 12),
            [0, 0, 8],
            m,
            8,
            4,
        )
    strip(
        S + "TailVent",
        lambda u, v: stern(k * (219 + 423 * u), 276 + 24 * v) + [0, 0, -4],
        [0, 0, 6],
        "dark",
        16,
        2,
    )
    tube(S + "TailJoint", [stern(k * (807 - 41 * sin(pi * t)), 435 + 343 * t) for t in lin(k=36)], 3)
    # Twin stainless outlets rolled over dark bores.
    ring(S + "Tip", 52, 59, 314, P(k * 66, 209, 4090), "polished_aluminium", [-90, 0, 0], 3)
    cyl(S + "Outlet", 53, 288, P(k * 66, 209, 4090), "dark", [-90, 0, 0])
    ring(S + "TipReturn", 49, 56, 22, P(k * 66, 209, 4380), "gun", [-90, 0, 0], 2)
    tube(S + "LightSplit", [stern(k * 593, h) + [0, 0, -16] for h in lin(553, 660, 12)], 1.9, "recess")
    for j in [0, 1]:
        cyl(S + "Fastener" + str(j), 7, 8, P(k * 151, 495 + 111 * j, 4334), "alloy", [-90, 0, 0], 1)
tube("RearJoint", [stern(x, 433) for x in lin(-832, 832, 35)], 2.3, "recess")
line("""plate = material("#18191B",0.42,0.48,size=[373mm,143mm],resolution=1024)
        .mask("script",text="V I P E R",font_size=51mm,at=[0.5,0.5],color="#EDEDEA",height=0.4mm)""")
box("PlateMount", [399, 157, 24], P(0, 468, 4323), "seal", 9)
box("Plate", [374, 143, 4], P(0, 475, 4337), "plate", 1, e='.uv("fit")')
box("Diffuser", [1192, 65, 737], P(0, 177, 3795), "dark", 28)
strip(
    "RearFloor",
    lambda u, v: P((2 * u - 1) * 754, 218 + 35 * (2 * u - 1) ** 2, 3660 + 434 * v),
    [0, -6, 0],
    "dark",
    10,
    1,
)
group("High-mounted rear aerofoil")


def wing(x, v):
    return P(x, 1036 + 28 * v + 14 * sin(pi * v) + 8 * (x / 838) ** 2, 4070 + 254 * v + 32 * (x / 838) ** 2)


bands("Wing", lambda t, v: wing(t * 838, v), [45 / 838, 252 / 838], [0, -17, 0], lin(k=8), 6)
for k, S in sides:
    strip(
        S + "Pylon",
        lambda u, v: P(k * (439 + 32 * v + 6 * sin(pi * u)), 796 + 252 * v, 4132 + 95 * u + 52 * v),
        [-k * 22, 0, 0],
        "red",
        6,
        1,
    )
    box(S + "Plinth", [84, 28, 187], P(k * 432, 801, 4179), "red", 10)
    strip(
        S + "Endplate",
        lambda u, v: P(
            k * (838 + 6 * sin(pi * v)),
            1027 + v * 80 - 78 * (1 - v) * sin(pi * u) ** 0.55 + 12 * u,
            4076 + 300 * u + 13 * v,
        ),
        [-k * 12, 0, 0],
        "red",
        16,
        3,
    )
    for j in [0, 1]:
        cyl(
            S + "WingBolt" + str(j),
            5,
            7,
            P(k * 840, 1035 + j * 17, 4154 + 162 * j),
            "gun",
            [0, 0, -90 * k],
            1,
        )


group("Cockpit, bolster shells and trim")
strip("HatchFoot", lambda u, v: hatch(u * 2 - 1, 1) - [0, 95 * v, 0], [0, 0, 12], "red", 40, 1)
strip("Cowl", lambda u, v: window(u * 2 - 1, 0) - [0, 80 * v, 0], [0, 0, -12], "seal", 40, 1)
strip(
    "Brow",
    lambda u, v: window((u * 2 - 1) * 0.99, 0.972 + v * 0.028) - [0, 4, 6],
    [0, -3, -2],
    "seal",
    28,
    1,
)
box("Carpet", [1330, 73, 1370], P(0, 296, 2620), "black_alcantara", 19)
box("Tunnel", [284, 229, 925], P(0, 313, 2526), "hide", 40)
box("Rest", [243, 68, 424], P(0, 536, 2721), "hide", 24)
cyl("Boot", 67, 77, P(0, 530, 2378), "seal", None, 12)
cyl("ChromeStick", 11, 78, P(0, 593, 2378), "alloy")
cyl("Knob", 36, 64, P(0, 646, 2378), "hide", None, 16)


def dash(t, v):
    return P(
        724 * t,
        782 - 38 * t * t - 80 * v**6 + 32 * g((t - 0.556) / 0.29) * sin(pi * v),
        1610 + 402 * t * t + v * (577 - 334 * t * t),
    )


strip("DashPad", lambda u, v: dash(2 * u - 1, v), [0, -198, 0], "grained_plastic", 22, 8)
strip(
    "ParcelShelf",
    lambda u, v: P(724 * (2 * u - 1), 806 - 83 * v, 3127 + 713 * v),
    [0, -178, 0],
    "black_alcantara",
    1,
    1,
)
box("RearWall", [1378, 524, 88], P(0, 282, 3148), "seal", 20)
for k, S in sides:
    strip(
        S + "DoorCard",
        lambda u, v: P(k * (698 + 52 * u - 32 * sin(pi * v)), 329 + v * (433 + 72 * u), 2018 + 1215 * u),
        [-k * 47, 0, 0],
        "hide",
        2,
        8,
    )
    box(S + "Cushion", [477, 124, 489], P(k * 394, 340, 2670), "hide", 52)

    def chair(t, v):
        b = 1 - 0.33 * ease((v - 0.61) / 0.34)
        x = k * 394 + t * 237 * b
        y = 416 + 615 * v - 38 * abs(t) ** 3 * v**6
        s = 2825 + 165 * v - 113 * t * t * (1 - ease((v - 0.64) / 0.22)) - 19 * g((v - 0.19) / 0.14)
        return P(x, y, s)

    strip(S + "BucketSeat", lambda u, v: chair(2 * u - 1, v), [0, 0, -80], "hide", 12, 10)
    strip(
        S + "Insert",
        lambda u, v: chair((2 * u - 1) * 0.58, 0.04 + v * 0.66) + [0, 0, 4],
        [0, 0, -9],
        "black_alcantara",
        8,
        7,
    )
    for j in [-1, 1]:
        tube(S + "Welt" + str(j + 1), [chair(j * 0.64, v) for v in lin(0.04, 0.77, 24)], 2.3, "ruby")
        tube(S + "Support" + str(j + 1), [chair(0.92 * j, v) for v in lin(0.04, 0.68, 26)], 27, "hide")
    box(S + "Headrest", [308, 202, 111], P(k * 394, 843, 2949), "hide", 50)
tube("Column", [P(396, 613, 2038), P(396, 712, 2322)], 44, "seal")


def wheel(t, r=163):
    return P(396 + r * cos(t), 705 + r * 0.934 * sin(t), 2320 - r * 0.357 * sin(t))


tube("Steering", [wheel(t) for t in lin(0, 2 * pi, 68)], 18, "hide")
for j, t in enumerate([0, pi, pi * 1.5]):
    tube("Grip" + str(j), [wheel(t, 37), wheel(t, 158)], 23, "hide")
box("Airbag", [158, 112, 64], P(396, 648, 2336), "grained_plastic", 28)
for j in range(5):
    q = P(50 + 101 * j, 701, 2184)
    cyl("Dial" + str(j), 44, 27, q, "gun", [-90, 0, 0], 4)
    cyl("Instrument" + str(j), 38, 30, q, "seal", [-90, 0, 0], 4)
    ring("Rim" + str(j), 37, 41, 3, q - [0, 0, 28], "alloy", [-90, 0, 0])
tube("Stem", [window(0, 0.94) - [0, 6, 6], P(0, 1051, 2290)], 12)
box("MirrorCase", [228, 76, 45], P(0, 1007, 2298), "seal", 19)
box("RearView", [212, 62, 7], P(0, 1014, 2321), "alloy", 3)


group("Cloisonne Viper shields and fender signatures")
for n in ["Nose", "Deck"]:
    front = n == "Nose"
    axis = np.array([0, 0.55, 0.88]) if front else np.array([0, 0, -1])

    def emblem(x, y, d):
        return (facept(x, 468 + y * 0.74) if front else stern(-x, 819 + y)) + axis * d

    def shield(u, v, f, d):
        w = 34 * (0.085 + 0.915 * (1 - (1 - v) ** 1.85) ** 0.64) * (1 - 0.09 * ease((v - 0.83) / 0.17))
        return emblem(f * w * (u * 2 - 1), f * (69 * v - 36 + 2.5 * sin(pi * u) * v), d)

    for j, (f, d, m) in enumerate(
        [(1.06, 2, "gun"), (1, 3, "polished_aluminium"), (0.9, 4, "red" if front else "coal")]
    ):
        strip(n + "Enamel" + str(j), lambda u, v: shield(u, v, f, d), -axis * 3, m, 4, 8)
    snake = [
        (-20, 5),
        (-12, 14),
        (-6, 16),
        (-12, 20),
        (-4, 23),
        (14, 22),
        (20, 19),
        (23, 10),
        (19, 2),
        (12, -4),
        (5, -17),
        (-1, -24),
        (-1, -13),
        (4, -3),
        (9, 2),
        (0, 5),
        (-8, 4),
        (-13, -3),
        (-16, 3),
        (-21, 2),
    ]
    for j, (a, b) in enumerate(zip(snake, snake[1:])):
        tube(n + "Viper" + str(j), [emblem(x, y, 5.5) for x, y in (a, b)], 1.65, "alloy")
    tube(n + "Eye", [emblem(-3, 15, 5.2), emblem(4, 12, 5.2)], 1.9, "alloy")
    tube(n + "Fang", [emblem(12, 5, 5.2), emblem(7, -7, 5.2)], 1.4, "alloy")
# Italic V I P E R / G T S strokes, fitted to the actual clamshell.
letters = [
    [(0, 1), (0.26, 0), (0.71, 1)],
    [(0.9, 1), (0.9, 0.06)],
    [(1.18, 0), (1.18, 1), (1.66, 1), (1.8, 0.85), (1.8, 0.64), (1.68, 0.51), (1.19, 0.51)],
    [(2.66, 1), (2.03, 1), (2.03, 0.15), (2.12, 0.06), (2.68, 0.06)],
    [(2.07, 0.54), (2.57, 0.54)],
    [(2.93, 0), (2.93, 1), (3.45, 1), (3.57, 0.87), (3.57, 0.67), (3.45, 0.54), (2.96, 0.54)],
    [(3.23, 0.54), (3.67, -0.18)],
    [
        (4.36, 0.63),
        (3.99, 0.63),
        (3.9, 0.52),
        (3.9, 0.19),
        (3.99, 0.1),
        (4.36, 0.1),
        (4.36, 0.36),
        (4.19, 0.36),
    ],
    [(4.54, 0.63), (5.09, 0.63)],
    [(4.81, 0.61), (4.81, 0.1)],
    [(5.73, 0.63), (5.28, 0.63), (5.23, 0.41), (5.66, 0.35), (5.66, 0.1), (5.18, 0.1)],
]
for k, S in sides:
    for j, stroke in enumerate(letters):
        pts = [
            flank(1362 + k * (x + 0.48 * y - 3) * 41, 404 + y * 40, k) + [k * 0.6, 0, 0] for x, y in stroke
        ]
        tube(S + "Script" + str(j), pts, 2.4 if j < 7 else 1.65, "alloy")
# Physical datums on the completed wheel set.
line("""check(LFrontBBS_carcass.center,RFrontBBS_carcass.center,distance=1520mm,tolerance=0.1mm)
    check(LRearBBS_carcass.center,RRearBBS_carcass.center,distance=1540mm,tolerance=0.1mm)
    check(LFrontBBS_carcass.center,LRearBBS_carcass.center,distance=2444.024mm,tolerance=0.1mm)
    check(RFrontBBS_carcass.center,RRearBBS_carcass.center,distance=2444.024mm,tolerance=0.1mm)""")


save()
