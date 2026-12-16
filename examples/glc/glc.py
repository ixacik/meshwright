"""Generate a Meshwright asset in metres. Authoring coordinates are mm,
(x across, y up, s aft from front bumper). Run with Python 3, no dependencies.
"""

import json
from itertools import pairwise
from math import cos, exp, pi, sin, sqrt
from pathlib import Path

L = 4669
AXLES = (836, 3709)
R = 370
parts, checks, materials = [], [], {}
for name, color, roughness, metallic in [
    ("iridium", "A7B5C2", 0.24, 0.59),
    ("satin", "A6ADB1", 0.32, 0.68),
    ("bright", "E3EBF0", 0.16, 0.86),
    ("alloy", "BFC6CE", 0.23, 0.79),
    ("rubber", "242528", 0.79, 0),
    ("cladding", "292C30", 0.48, 0.1),
    ("shadow", "0B0E12", 0.6, 0),
    ("seal", "14181D", 0.32, 0.1),
    ("glazing", "223442", 0.12, 0.39),
    ("obsidian", "131D28", 0.14, 0.42),
    ("lens", "354553", 0.16, 0.51),
    ("reflector", "778CA0", 0.23, 0.67),
    ("white", "F3FDFF", 0.16, 0.04),
    ("stop", "F43631", 0.2, 0.22),
    ("garnet", "930F1C", 0.17, 0.36),
    ("oxblood", "490C16", 0.26, 0.31),
    ("rotor", "686C71", 0.38, 0.68),
    ("gunmetal", "414850", 0.32, 0.62),
    ("amber", "FF9018", 0.2, 0.2),
]:
    materials[name] = {"color": "#" + color, "roughness": roughness, "metallic": metallic}
materials["white"]["emissive"] = "#A7C4D8"
materials["stop"]["emissive"] = "#B20902"


def m(x):
    return round(x / 1000, 6)


def xyz(x, y, s):
    return [m(x), m(y), m(L / 2 - s)]


def seq(a, b, n):
    return [a + (b - a) * i / n for i in range(n + 1)]


def curve(t, keys):
    """Shape-preserving cubic through ordered (station, value) pairs."""
    if t <= keys[0][0]:
        return keys[0][1]
    if t >= keys[-1][0]:
        return keys[-1][1]

    def slope(i):
        a, b = keys[i : i + 2]
        return (b[1] - a[1]) / (b[0] - a[0])

    def tangent(i):
        if i == 0 or i == len(keys) - 1:
            return slope(i if i == 0 else i - 1)
        p, q = slope(i - 1), slope(i)
        return 2 * p * q / (p + q) if p * q > 0 else 0

    i = next(i for i in range(len(keys) - 1) if t <= keys[i + 1][0])
    (a, c), (b, d) = keys[i : i + 2]
    u = (t - a) / (b - a)
    return (
        c
        + (d - c) * u * u * (3 - 2 * u)
        + (b - a) * u * (1 - u) * ((1 - u) * tangent(i) - u * tangent(i + 1))
    )


def part(name, mat, **kw):
    parts.append(dict(id=name, material=mat, **kw))


def panel(name, mat, rows, back, detail=False):
    x, y, s = back
    grid = [[xyz(*p) for p in row] for row in rows]
    part(name, mat, detail=detail, form={"panel": {"rows": grid, "back": [m(x), m(y), m(-s)]}})


def box(name, mat, x, y, s, w, h, d, b=0, detail=False):
    part(
        name,
        mat,
        offset=xyz(x, y - h / 2, s),
        detail=detail,
        form={"box": {"width": m(w), "height": m(h), "depth": m(d), "bevel": m(b)}},
    )


def oval(name, mat, x, y, s, w, h, d):
    part(
        name,
        mat,
        offset=xyz(x, y - h / 2, s),
        form={"ellipsoid": {"radii": list(map(m, (w / 2, h / 2, d / 2)))}},
    )


def tube(name, mat, path, r, b=None, detail=False):
    part(
        name,
        mat,
        detail=detail,
        form={"sweep": {"path": [xyz(*p) for p in path], "radius": m(r), "bend": m(b or r * 1.3)}},
    )


def disc(name, mat, pos, rot, r, d, b=0, inner=0, detail=False):
    f = {"radius": m(r), "height": m(d), "bevel": m(b)}
    if inner:
        f["outer"] = f.pop("radius")
        f["inner"] = m(inner)
    part(
        name, mat, offset=xyz(*pos), rotate=rot, detail=detail, form={"ring" if inner else "cylinder": f}
    )


# Shoulder and fender sections. The two end panels share the side boundary.
def belt(s):
    return curve(
        s,
        [
            (0, 855),
            (300, 892),
            (840, 976),
            (1480, 1004),
            (2300, 1020),
            (3200, 1051),
            (3900, 1085),
            (4400, 1095),
            (L, 1090),
        ],
    )


def width(y, s):
    f = max(exp(-(((s - a) / 480) ** 2)) for a in AXLES)
    top = belt(s)
    shape = curve(
        y,
        [
            (160, 834),
            (263, 877),
            (354, 885),
            (402, 904),
            (474, 896),
            (650, 908),
            (top - 104, 919),
            (top - 72, 921),
            (top - 56, 919),
            (top - 32, 905),
            (top - 12, 879),
            (top, 850),
        ],
    )
    # Shallow, rising door scallop blending back into the arch flares.
    door = exp(-(((s - 2330) / 970) ** 4))
    line = 438 + 0.069 * (s - 1360)
    return (
        shape
        + f * min(1, max(0, (top - y) / 75)) * 16
        + door * (7 * exp(-(((y - line) / 46) ** 2)) - 10 * exp(-(((y - line - 98) / 98) ** 2)))
    )


def end(x, y, rear=False):
    u = abs(x) / 915
    if rear:
        return L - (
            65 * u**2
            + 122 * u**8
            + curve(
                y,
                [
                    (200, 92),
                    (320, 23),
                    (466, 3),
                    (520, 9),
                    (577, 38),
                    (614, 67),
                    (830, 75),
                    (998, 55),
                    (1100, 84),
                ],
            )
        )
    return (
        29.55
        + 102 * u**2
        + 165 * u**8
        + curve(
            y,
            [
                (185, 100),
                (276, 27),
                (359, 9),
                (501, 0),
                (559, 14),
                (635, 39),
                (770, 51),
                (865, 72),
                (950, 123),
            ],
        )
    )


def edge(y, rear):
    s = L - 210 if rear else 280
    for _ in range(6):
        x = width(y, s)
        s = end(x, y, rear)
    return x, y, s


def sill(s):
    return curve(s, [(0, 272), (360, 251), (500, 211), (4000, 211), (4250, 270), (L, 300)])


def lower(s):
    d = min(abs(s - a) for a in AXLES)
    return R + sqrt(max(0, 412**2 - d * d)) if d <= 412 else sill(s)


def side(s, y, add=0):
    return (sign * (width(y, s) + add), y, s)


def stations():
    zz = [393]
    for a in AXLES:
        zz += [a - 427, a - 419] + [a - 412 * cos(t) for t in seq(0, pi, 36)] + [a + 419, a + 427]
    return sorted(zz + seq(1330, 3220, 32) + [4200, 4290])


# A deck bridging the fenders, with two raised bonnet creases.
def deck(t, u):
    sn = t * L
    crown = curve(sn, [(0, 47), (780, 62), (1500, 59), (3200, 28), (L, 18)])
    ridge = exp(-(((abs(u) - 0.62) / 0.08) ** 2)) * 13 * max(0, 1 - ((sn - 770) / 800) ** 2)
    y = belt(sn) + crown * (1 - u**4) + ridge
    x = u * 850
    s = (
        sn
        + max(0, 1 - sn / 620) ** 2 * end(x, y)
        + max(0, 1 - (L - sn) / 620) ** 2 * (end(x, y, True) - L)
    )
    # Lift the outer corners to meet the shoulder as the nose wraps back.
    for _ in range(3):
        y = belt(sn) * (1 - u**4) + belt(s) * u**4 + crown * (1 - u**4) + ridge
        s = (
            sn
            + max(0, 1 - sn / 620) ** 2 * end(x, y)
            + max(0, 1 - (L - sn) / 620) ** 2 * (end(x, y, True) - L)
        )
    return x, y, s


def lower_body():
    for rear, prefix in [(False, "nose"), (True, "tailgate")]:
        for mat, base, limit in [
            ("cladding", 221 if not rear else 263, 365 if not rear else 416),
            ("iridium", 365 if not rear else 416, belt(L if rear else 0)),
        ]:
            rows = []
            for y in seq(base, limit, 32):
                row = []
                blend = max(0, 1 - (limit - y) / 110) if mat == "iridium" else 0
                half = edge(y + blend * (deck(int(rear), 1)[1] - limit), rear)[0]
                for u in seq(-1, 1, 56):
                    x = u * half
                    py = y + blend * (deck(int(rear), u)[1] - limit)
                    row.append((x, py, end(x, py, rear)))
                rows.append(row)
            panel(prefix + "_" + mat, mat, rows, (0, 0, -52 if rear else 52))
    panel(
        "bonnet_and_deck",
        "iridium",
        [[deck(t, u) for u in seq(-1, 1, 48)] for t in seq(0, 1, 68)],
        (0, -64, 0),
    )
    box("floorpan", "shadow", 0, 380, 2280, 1300, 444, 3600)
    box("inner_shell", "shadow", 0, 730, 2360, 1530, 318, 4020)
    for a in AXLES:
        disc("axle_" + str(a), "shadow", (-823, R, a), [0, 0, -90], 93, 1646)
    box("sill", "cladding", 0, 264, 2272, 1720, 131, 2045)
    for rear, name, y, stop in [(False, "apron", 223, 490), (True, "valance", 265, 4070)]:
        panel(
            name,
            "cladding",
            [
                [
                    (x, y - 34 * t, stop * t + (1 - t) * (end(x, y, rear) + (-8 if rear else 8)))
                    for x in seq(-822, 822, 32)
                ]
                for t in seq(0, 1, 6)
            ],
            (0, 92, 0),
        )


def flanks(tag):
    rows = []
    for s in stations():
        low = lower(s)
        high = belt(s)
        ys = seq(low, high - 110, 21) + [high - k for k in (82, 72, 56, 40, 30, 18, 8, 0)]
        rows.append([side(s, y) for y in ys])
    for rear in (False, True):
        row = []
        stop = deck(int(rear), 1)[1]
        for y in seq(263 if rear else 221, stop - 110, 21) + [
            stop - k for k in (82, 72, 56, 40, 30, 18, 8, 0)
        ]:
            x, y, s = edge(y, rear)
            row.append((sign * x, y, s))
        rows.insert(len(rows) if rear else 0, row)
    panel(tag + "fenders", "iridium", rows, (-sign * 74, 0, 0))
    for a in AXLES:

        def arch(r, t, offset, a=a):
            return side(a - r * cos(t), R + r * sin(t), offset)

        rows = [
            [arch(r, t, d) for r, d in [(399, 9), (406, 14), (420, 13), (436, 8), (444, 1)]]
            for t in seq(0, pi, 52)
        ]
        for idx, t in [(0, 0), (-1, pi)]:
            k = 1 if t else -1
            base = [
                [side(a + k * r, y, d) for r, d in [(399, 9), (406, 14), (420, 13), (436, 8), (444, 1)]]
                for y in [sill(a + k * 405), 300, 343]
            ]
            rows = rows + base[::-1] if idx else base + rows
        panel(tag + "arch_" + str(a), "cladding", rows, (-sign * 244, 0, 0))
        disc(tag + "well_" + str(a), "shadow", (sign * 640, R, a), [0, 0, -sign * 90], 365, 46)
        panel(
            tag + "liner_" + str(a),
            "shadow",
            [[(sign * 666, y, a + z) for z in (-425, 425)] for y in (190, 760)],
            (-sign * 40, 0, 0),
        )
    for rear in (False, True):
        low, high, stop = (263, 416, 4140) if rear else (221, 365, 432)
        cladding = []
        for y in seq(low, high, 16):
            x, _, start = edge(y, rear)
            cladding.append(
                [side(s, y, 5 + 14 * v) for v in seq(0, 1, 7) for s in [start + v * (stop - start)]]
            )
        panel(tag + "corner_" + str(rear), "cladding", cladding, (-sign * 124, 0, 0))
    panel(
        tag + "rocker",
        "cladding",
        [[side(s, h, 6) for h in seq(sill(s) - 8, 338, 5)] for s in seq(1244, 3301, 24)],
        (-sign * 72, 0, 0),
    )
    panel(
        tag + "sill_blade",
        "satin",
        [[side(s, 294 + d, 20 - abs(d) * 0.5) for d in (-9, 0, 9)] for s in seq(1260, 3280, 20)],
        (-sign * 28, 0, 0),
    )
    for j, path in enumerate(
        [
            [(330, 1394), (452, 1374), (710, 1367), (918, 1400), (1020, 1450)],
            [(331, 2410), (633, 2399), (884, 2410), (1046, 2430)],
            [(339, 3220), (420, 3263), (666, 3340), (838, 3434), (1082, 3450)],
        ]
    ):
        panel(
            tag + "shut_" + str(j),
            "seal",
            [
                [side(s + d, y, 5) for d in (-2.7, 2.7)]
                for y in seq(path[0][0], path[-1][0], 44)
                for s in [curve(y, path)]
            ],
            (-sign * 9, 0, 0),
        )
    for j, s in enumerate([2230, 3240]):
        y = belt(s) - 111
        oval(tag + "cup" + str(j), "gunmetal", *side(s, y, 0), 13, 59, 208)
        oval(tag + "pull" + str(j), "iridium", *side(s, y, 15), 36, 38, 191)
        panel(
            tag + "pull_trim" + str(j),
            "bright",
            [[side(s + t, y + d, 30 - 8 * (t / 77) ** 2) for d in (0, 10)] for t in seq(-77, 77, 6)],
            (-sign * 15, 0, 0),
            True,
        )
    panel(
        tag + "bonnet_seam",
        "seal",
        [
            [
                (x, y + 2, s)
                for u in (-0.003, 0.003)
                for x, y, s in [deck(t, sign * (0.83 - 0.05 * t + u))]
            ]
            for t in seq(0.013, 0.31, 28)
        ],
        (0, -7, 0),
    )
    if sign < 0:
        tube(
            tag + "fuel_door",
            "gunmetal",
            [side(3790 + 84 * cos(t), 933 + 76 * sin(t), 1.2) for t in seq(0, 2 * pi, 32)],
            2.3,
            4,
            True,
        )


# Glasshouse. Section widths and swept screen edges meet at the pillars.
def roof_width(y):
    return curve(
        y,
        [
            (950, 862),
            (1080, 846),
            (1280, 790),
            (1490, 717),
            (1550, 684),
            (1585, 637),
            (1604, 559),
            (1618, 387),
            (1623, 90),
        ],
    )


def screen_s(y, u, rear):
    if rear:
        return curve(
            y,
            [
                (976, 4610),
                (1100, 4587),
                (1200, 4527),
                (1450, 4360),
                (1520, 4284),
                (1570, 4173),
                (1608, 3974),
                (1623, 3510),
            ],
        ) - (76 * u * u + 61 * u**8)
    return (
        curve(
            y,
            [
                (976, 1120),
                (1090, 1317),
                (1430, 1780),
                (1520, 1926),
                (1570, 2054),
                (1608, 2300),
                (1623, 2790),
            ],
        )
        + 135 * u * u
        + 46 * u**8
    )


def screen(y, u, rear, offset=0):
    return (roof_width(y) * u, y, screen_s(y, u, rear) + offset * (1 if rear else -1))


def cabin():
    ys = seq(976, 1520, 24) + [1540, 1555, 1570, 1585, 1596, 1604, 1612, 1618, 1623]
    for rear, name in [(False, "windscreen"), (True, "backlight")]:
        direction = -1 if rear else 1
        panel(
            name + "_frame",
            "iridium",
            [[screen(y, u, rear) for u in seq(-1, 1, 32)] for y in ys],
            (0, 0, direction * 76),
        )
        for mat, off, inset in [("seal", 7, 0), ("obsidian" if rear else "glazing", 11, 14)]:
            grid = []
            for v in seq(0, 1, 24):
                row = []
                for u in seq(-1, 1, 32):
                    base = 1140 if rear else 1056
                    cap = 1514 if rear else 1548
                    y = (base + inset - 16 * u * u) * (1 - v) + (cap - inset - 32 * u**4) * v
                    row.append(
                        screen(
                            y,
                            u * (0.95 - inset * 0.0015 - 0.025 * v**8 - 0.012 * (1 - v) ** 8),
                            rear,
                            off,
                        )
                    )
                grid.append(row)
            panel(name + "_" + mat, mat, grid, (0, 0, 18 * direction))
    for k in [-1, 1]:
        panel(
            "pillar_" + str(k),
            "iridium",
            [[(k * roof_width(y), y, screen_s(y, 1, r)) for r in (False, True)] for y in ys],
            (-k * 85, 0, 0),
        )
        tube(
            "rail_" + str(k),
            "satin",
            [
                (k * x, y, s)
                for x, y, s in [
                    (640, 1562, 2195),
                    (630, 1613, 2320),
                    (618, 1639, 2600),
                    (605, 1649, 3130),
                    (608, 1645, 3640),
                    (618, 1618, 3980),
                    (624, 1570, 4100),
                ]
            ],
            15,
            83,
        )
        for i, s in enumerate([2520, 3660]):
            box("foot_" + str(k) + "_" + str(i), "seal", k * 611, 1605, s, 32, 63, 128)
    box("roof_crown", "iridium", 0, 1614, 3100, 206, 18, 849)
    # Panoramic roof follows the crown in both directions.
    panel(
        "panorama",
        "obsidian",
        [
            [
                (x, 1627 - 14 * (x / 530) ** 4 - 12 * ((s - 3070) / 820) ** 4, s)
                for x in seq(-530, 530, 24)
            ]
            for s in seq(2310, 3780, 28)
        ],
        (0, -29, 0),
    )
    panel(
        "spoiler",
        "iridium",
        [
            [
                (x, 1579 - 26 * (x / 698) ** 4 - 31 * v, 4130 + v * 310 - 108 * (x / 698) ** 4)
                for x in seq(-698, 698, 38)
            ]
            for v in seq(0, 1, 5)
        ],
        (0, -38, 0),
    )
    panel(
        "spoiler_lip",
        "seal",
        [
            [(x, 1514 - 26 * (x / 686) ** 4, s - 108 * (x / 686) ** 4) for x in seq(-686, 686, 38)]
            for s in (4330, 4441)
        ],
        (0, -13, 0),
    )
    box("high_stop", "stop", 0, 1531, 4440, 492, 19, 10)
    tube(
        "rear_wiper",
        "seal",
        [screen(y, u, True, 21) for y, u in [(1172, 0.06), (1195, 0.02), (1202, -0.25), (1209, -0.51)]],
        10,
        18,
    )
    for j in [-1, 1]:
        panel(
            "blade_" + str(j),
            "seal",
            [
                [screen(1071 + 15 * i / 12 + d, u, False, 16) for d in (-6, 6)]
                for i, u in enumerate(seq(-0.84 if j < 0 else -0.04, -0.055 if j < 0 else 0.78, 12))
            ],
            (0, 0, 14),
        )


def windows(tag):
    # Belt-line trim turns up to meet the D-pillar.
    keys = [
        (1480, 1055, 1064),
        (1510, 1045, 1090),
        (1600, 1040, 1154),
        (1810, 1040, 1312),
        (2060, 1047, 1463),
        (2210, 1050, 1507),
        (2490, 1055, 1527),
        (3020, 1064, 1530),
        (3510, 1079, 1517),
        (3790, 1094, 1491),
        (3970, 1117, 1450),
        (4100, 1144, 1352),
        (4170, 1177, 1269),
        (4185, 1201, 1231),
    ]

    def span(s, i):
        return curve(s, [(p[0], p[i]) for p in keys])

    def window(s, y, d):
        return sign * (roof_width(y) + d), y, s

    for name, mat, start, stop, inset, d in [
        ("surround", "bright", 1480, 4185, 0, 7),
        ("pillars", "seal", 1510, 4160, 14, 10),
        ("front_glass", "glazing", 1596, 2358, 26, 13),
        ("rear_glass", "obsidian", 2493, 3395, 26, 13),
        ("quarter_glass", "obsidian", 3470, 4127, 26, 13),
    ]:
        rows = []
        for t in seq(0, 1, max(18, int((stop - start) / 31))):
            row = []
            for v in seq(0, 1, 14):
                s = start + t * (stop - start)
                if name == "front_glass":
                    s += t * v * 6 + 36 * v * (1 - t)
                if name == "rear_glass":
                    s += v * (6 - 92 * t)
                if name == "quarter_glass":
                    s -= v * (88 - 88 * t)
                y = (span(s, 1) + inset) * (1 - v) + (span(s, 2) - inset) * v
                row.append(window(s, y, d))
            rows.append(row)
        panel(tag + name, mat, rows, (-sign * 12, 0, 0))
    for j, s in enumerate([2430, 3446]):
        panel(
            tag + "pillar_gap" + str(j),
            "shadow",
            [
                [
                    window(
                        s + (6 if j == 0 else -86) * v + d,
                        span(s, 1) + (span(s, 2) - span(s, 1)) * v,
                        14,
                    )
                    for d in (-2, 2)
                ]
                for v in seq(0, 1, 12)
            ],
            (-sign * 9, 0, 0),
        )
    tube(
        tag + "mirror_arm",
        "seal",
        [(sign * 819, 1083, 1652), (sign * 912, 1098, 1691), (sign * 950, 1154, 1704)],
        27,
        33,
    )
    oval(tag + "mirror_base", "seal", sign * 952, 1160, 1710, 185, 108, 159)
    oval(tag + "mirror_cap", "iridium", sign * 952, 1186, 1701, 192, 103, 158)
    oval(tag + "mirror_glass", "reflector", sign * 956, 1168, 1774, 143, 80, 40)
    tube(
        tag + "repeater",
        "white",
        [(sign * x, 1166, s) for x, s in [(922, 1630), (973, 1629), (1020, 1645), (1037, 1675)]],
        5,
        22,
    )


def wheel(tag, a):
    label = tag + ("front_" if a == AXLES[0] else "rear_")
    x = 805
    rot = [0, 0, -90 * sign]

    def radial(name, mat, r, d, offset, b=0, inner=0, detail=False):
        disc(label + name, mat, (sign * (x + offset), R, a), rot, r, d, b, inner, detail)

    radial("tire", "rubber", R, 244, -122, 37, 248)
    radial("bead", "rubber", 316, 249, -124, 9, 242)
    radial("lip", "bright", 257, 219, -93, 4, 243)
    radial("barrel", "gunmetal", 245, 203, -92, 2, 227)
    radial("brake", "rotor", 173, 30, 44, 4)
    radial("bell", "gunmetal", 93, 38, 44, 6)
    radial("hub", "alloy", 66, 57, 67, 6)
    radial("cap", "seal", 37, 7, 122, 1)
    radial("cap_ring", "bright", 37, 4, 126, 0, 32)
    box(label + "caliper", "gunmetal", sign * 864, 385, a + 162, 58, 139, 70, 19)

    def polar(r, angle, d):
        return sign * (x + d), R + r * cos(angle), a + r * sin(angle)

    for i in range(5):
        phi = 2 * pi * i / 5

        disc(label + "lug" + str(i), "gunmetal", polar(49, phi + 0.56, 122), rot, 8, 7, 1, detail=True)
        for k in (-1, 1):
            name = label + "spoke" + str(i) + "_" + str(k)
            for mat, off, scale in [("gunmetal", 0, 1), ("alloy", 4, 0.73)]:
                rows = []
                for r, angle, w, d in [
                    (53, 11, 11, 120),
                    (91, 15, 12, 126),
                    (150, 24, 11, 132),
                    (219, 46, 15, 128),
                    (249, 57, 19, 121),
                ]:
                    rows.append(
                        [polar(r, phi + (k * angle + t * w * scale) / r, d + off) for t in [-1, 0, 1]]
                    )
                panel(name + mat, mat, rows, (-sign * (24 if not off else 7), 0, 0))
    for i in range(3):
        phi = 2 * pi * i / 3
        panel(
            label + "mark" + str(i),
            "bright",
            [[polar(r, phi + t, 131) for t in [-w, w]] for r, w in [(3, 1.02), (34, 0.045)]],
            (-sign * 4, 0, 0),
            True,
        )


def wheels(tag):
    for a in AXLES:
        wheel(tag, a)
    checks.append({"from": tag + "front_tire.center", "to": tag + "rear_tire.center", "distance": 2.873})


# Radiator, lamps, valances and tailgate. Wrap each element around the same
# bumper surface so the light signatures follow it through the corners.
def face(x, y, d, rear=False):
    return x, y, end(x, y, rear) + d * (1 if rear else -1)


def trim(name, mat, path, d, r, rear=False, detail=False):
    tube(name, mat, [face(x, y, d, rear) for x, y in path], r, detail=detail)


def fascia(name, mat, keys, d, rear=False, mirror=1, detail=False):
    rows = []
    for a, b in pairwise(keys):
        for x in seq(a[0], b[0], max(1, int(abs(b[0] - a[0]) / 21)))[:-1]:
            lo, hi = [curve(x, [(k[0], k[i]) for k in keys]) for i in (1, 2)]
            rows.append(
                [
                    face(mirror * x, y, d, rear)
                    for y in seq(lo, hi, max(2, int((keys[0][2] - keys[0][1]) / 25)))
                ]
            )
    x, lo, hi = keys[-1]
    rows.append([face(mirror * x, y, d, rear) for y in seq(lo, hi, len(rows[0]) - 1)])
    panel(name, mat, rows, (0, 0, (1 - 2 * int(rear)) * (d + 6)), detail)


def bar(name, mat, x1, x2, y, h, d, rear=False, detail=False):
    fascia(name, mat, [(x1, y - h / 2, y + h / 2), (x2, y - h / 2, y + h / 2)], d, rear, detail=detail)


def emblem(name, y, r, s, rear=False):
    sign = -1 if rear else 1
    rot = [90 * sign, 0, 0]
    disc(name + "_base", "seal", (0, y, s + sign * 25), rot, r, 25, 2)
    disc(name + "_ring", "bright", (0, y, s + sign * 3), rot, r, 9, 1, r * 0.91)
    for i in range(3):
        a = 2 * pi * i / 3
        for k in [-1, 1]:
            rows = []
            for h, w in [(0.002, 0.13), (0.14, 0.125), (0.94, 0.009)]:
                rows.append(
                    [
                        (
                            r * (h * sin(a) + k * t * w * cos(a)),
                            y + r * (h * cos(a) - k * t * w * sin(a)),
                            s - sign * (7 + (1 - t) * (1 - h) * r * 0.087),
                        )
                        for t in (0, 1)
                    ]
                )
            panel(
                name + "_ray" + str(i) + "_" + str(k),
                "bright" if k == 1 else "satin",
                rows,
                (0, 0, sign * min(18, r * 0.26)),
            )


def front():
    outline = [
        (536, 326),
        (544, 379),
        (570, 415),
        (624, 439),
        (804, 498),
        (851, 496),
        (878, 469),
        (891, 406),
        (893, 367),
        (895, 334),
        (896, 0),
    ]
    for name, mat, off, pad in [("grille_frame", "bright", 19, 0), ("radiator", "shadow", 23, 12)]:
        keys = [(y + (1 - (y - 536) / 182) * pad, w - pad) for y, w in outline]
        panel(
            name,
            mat,
            [
                [face(u * curve(y, keys), y, off) for u in seq(-1, 1, 36)]
                for y in seq(keys[0][0], keys[-2][0], 40)
            ],
            (0, 0, off + 8),
        )
    for i in range(-13, 14):
        x = i * 34
        lo = 562 + max(0, abs(x) - 365) * 1.75
        bar("slat_" + str(i), "cladding", x - 4, x + 4, (lo + 875) / 2, 875 - lo, 26, detail=True)
    for i, y in enumerate(range(584, 870, 36)):
        w = 394 + (y - 560) * 0.288
        bar("mesh_" + str(i), "gunmetal", -w, w, y, 5, 26, detail=True)
    for i, (y, w) in enumerate([(665, 450), (769, 481)]):
        bar("louvre_" + str(i), "gunmetal", -w, w, y, 45, 33)
        bar("grille_blade_" + str(i), "bright", -w, w, y + 4, 26, 40)
        bar("glint_" + str(i), "satin", -w, w, y + 13, 4, 43)
    emblem("star", 717, 133, 18.55)
    disc("bonnet_badge", "bright", (0, 909, 173), [35, 0, 0], 32, 6, 1)
    disc("bonnet_roundel", "seal", (0, 913, 171), [35, 0, 0], 25, 6, 1)
    fascia(
        "intake",
        "shadow",
        [
            (-522, 326, 350),
            (-463, 309, 417),
            (-351, 305, 478),
            (0, 300, 486),
            (351, 305, 478),
            (463, 309, 417),
            (522, 326, 350),
        ],
        12,
    )
    for i in range(4):
        w = 465 - i * 37
        bar("intake_rib_" + str(i), "gunmetal", -w, w, 336 + i * 37, 9, 17, detail=True)
    fascia(
        "front_skid",
        "satin",
        [
            (-747, 304, 313),
            (-562, 244, 300),
            (-400, 227, 280),
            (0, 216, 270),
            (400, 227, 280),
            (562, 244, 300),
            (747, 304, 313),
        ],
        13,
    )
    for i in range(-3, 4):
        bar(
            "flute_" + str(i), "gunmetal", i * 88 - 22, i * 88 + 22, 246 + abs(i) * 3, 9, 16, detail=True
        )
    for i in [-1, 1]:
        tag = "l_" if i > 0 else "r_"
        fascia(
            tag + "air_curtain",
            "seal",
            [
                (490, 497, 507),
                (536, 432, 536),
                (616, 355, 538),
                (747, 344, 528),
                (811, 369, 493),
                (822, 416, 454),
            ],
            13,
            False,
            i,
        )
        for j in range(3):
            bar(
                tag + "fog_rib" + str(j),
                "gunmetal",
                i * (599 - j * 28),
                i * 786,
                393 + j * 45,
                12,
                17,
                detail=True,
            )
        trim(
            tag + "intake_trim",
            "bright",
            [
                (i * x, y)
                for x, y in [
                    (543, 499),
                    (685, 498),
                    (773, 487),
                    (792, 470),
                    (788, 403),
                    (773, 388),
                    (637, 381),
                ]
            ],
            20,
            7,
        )
        lamp = [
            (473, 697, 735),
            (487, 668, 790),
            (511, 659, 835),
            (552, 655, 849),
            (738, 651, 855),
            (821, 681, 850),
            (864, 736, 839),
            (885, 802, 830),
        ]
        fascia(tag + "housing", "seal", lamp, 13, False, i)
        fascia(tag + "led_lens", "lens", [(x, lo + 9, hi - 9) for x, lo, hi in lamp], 17, False, i)
        trim(
            tag + "brow",
            "bright",
            [(x * i, y) for x, y in [(512, 810), (542, 828), (696, 836), (792, 834), (858, 817)]],
            23,
            6,
        )
        for j, x in enumerate([580, 721]):
            fascia(
                tag + "projector_" + str(j),
                "reflector",
                [(x - 51, 726, 774), (x - 34, 711, 799), (x + 32, 715, 803), (x + 50, 740, 783)],
                23,
                False,
                i,
            )
            fascia(
                tag + "iris_" + str(j),
                "obsidian",
                [(x - 36, 741, 773), (x - 21, 725, 791), (x + 21, 725, 792), (x + 36, 740, 775)],
                27,
                False,
                i,
            )
            trim(tag + "beam_" + str(j), "white", [(i * (x + dx), 760) for dx in [-26, 23]], 30, 9)
        trim(
            tag + "running_light",
            "white",
            [
                (i * x, y)
                for x, y in [
                    (506, 751),
                    (510, 708),
                    (530, 687),
                    (575, 681),
                    (732, 679),
                    (785, 703),
                    (821, 752),
                    (840, 800),
                ]
            ],
            28,
            10,
        )
        trim(tag + "signal", "amber", [(i * 844, 756), (i * 859, 807)], 23, 5)


def rear():
    for k in [-1, 1]:
        tag = "port_" if k > 0 else "stbd_"
        lamp = [
            (364, 925, 967),
            (391, 884, 1007),
            (508, 860, 1025),
            (724, 857, 1029),
            (839, 881, 1025),
            (890, 944, 1011),
            (906, 990, 1006),
        ]
        fascia(tag + "tail_lamp", "oxblood", lamp, 14, True, k)
        fascia(tag + "tail_lens", "garnet", [(x, lo + 6, hi - 6) for x, lo, hi in lamp], 18, True, k)
        for j, (a, b) in enumerate([(407, 596), (646, 840)]):
            path = [
                (a + 20, 916),
                (a + 4, 937),
                (a + 9, 976),
                (a + 24, 989),
                (b - 20, 996),
                (b, 981),
                (b - 6, 929),
                (b - 22, 912),
                (a + 20, 916),
            ]
            trim(tag + "led_" + str(j), "stop", [(x * k, y) for x, y in path], 23, 10, True)
            bar(tag + "reverse_" + str(j), "reflector", k * (a + 29), k * (b - 26), 951, 21, 24, True)
        hatch = [
            (619, 490),
            (631, 564),
            (675, 601),
            (809, 606),
            (857, 619),
            (1026, 622),
            (1043, 680),
            (1100, 750),
        ]
        panel(
            tag + "hatch",
            "seal",
            [
                [face(k * (curve(y, hatch) + d), y, 13, True) for d in (-3, 3)]
                for y in seq(619, 1100, 60)
            ],
            (0, 0, -18),
        )
        bar(tag + "hatch_base", "seal", 0, k * 493, 619, 6, 13, True)
        fascia(
            tag + "reflector",
            "garnet",
            [(577, 493, 503), (657, 482, 508), (810, 477, 513), (850, 483, 501)],
            12,
            True,
            k,
        )
        for j, (mat, d) in enumerate([("bright", 19), ("shadow", 24)]):
            fascia(
                tag + "exhaust_" + str(j),
                mat,
                [
                    (485 + j * 14, 328, 357),
                    (512 + j * 12, 294 + 12 * j, 382 - 12 * j),
                    (701 - 12 * j, 300 + 12 * j, 382 - 12 * j),
                    (753 - 15 * j, 342, 360),
                ],
                d,
                True,
                k,
            )
    fascia(
        "diffuser",
        "satin",
        [
            (-821, 339, 348),
            (-715, 279, 315),
            (-374, 255, 318),
            (0, 254, 331),
            (374, 255, 318),
            (715, 279, 315),
            (821, 339, 348),
        ],
        10,
        True,
    )
    for i in range(-3, 4):
        bar("strake_" + str(i), "cladding", i * 101 - 15, i * 101 + 15, 290, 44, 15, True)
    bar("rear_chrome", "bright", -742, 742, 418, 15, 5, True)
    bar("garnish", "bright", -396, 396, 888, 19, 14, True)
    emblem("crest", 991, 59, 4626, True)
    fascia(
        "plate_recess",
        "gunmetal",
        [(-320, 803, 827), (-254, 702, 851), (254, 702, 851), (320, 803, 827)],
        10,
        True,
    )
    box("number_plate", "seal", 0, 776, 4611, 511, 119, 15)
    # Block lettering on a black display plate.
    alphabet = {
        "G": [
            (1, 0.86),
            (0.84, 1),
            (0.12, 1),
            (0, 0.86),
            (0, 0.12),
            (0.12, 0),
            (1, 0),
            (1, 0.49),
            (0.55, 0.49),
        ],
        "L": [(0, 1), (0, 0), (1, 0)],
        "C": [(1, 0.9), (0.82, 1), (0.12, 1), (0, 0.86), (0, 0.12), (0.12, 0), (0.82, 0), (1, 0.1)],
        "3": [(0, 1), (0.96, 1), (0.45, 0.58), (0.95, 0.49), (1, 0.15), (0.81, 0), (0, 0)],
        "0": [
            (0.15, 0),
            (0, 0.16),
            (0, 0.84),
            (0.15, 1),
            (0.85, 1),
            (1, 0.84),
            (1, 0.16),
            (0.85, 0),
            (0.15, 0),
        ],
    }
    for i, c in enumerate("GLC300"):
        tube(
            "letter_" + str(i),
            "bright",
            [
                (153 - 51 * i - 35 * x - (15 if i >= 3 else 0), 746 + 62 * y, 4620)
                for x, y in alphabet[c]
            ],
            3.8,
            4.1,
            True,
        )


if __name__ == "__main__":
    lower_body()
    cabin()
    front()
    rear()
    for sign, tag in [(1, "left_"), (-1, "right_")]:
        flanks(tag)
        windows(tag)
        wheels(tag)
    dest = Path(__file__).resolve().parents[2] / "out" / "GLC_2020"
    dest.mkdir(parents=True, exist_ok=True)
    file = dest / "glc.json"
    file.write_text(
        json.dumps(
            {
                "name": "GLC_2020",
                "segments": 48,
                "materials": materials,
                "parts": parts,
                "checks": checks,
            },
            separators=(",", ":"),
        )
    )
    print(file)
