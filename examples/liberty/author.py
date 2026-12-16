"""Liberty Enlightening the World. Original Meshwright geometry, metres, Y up.
Run with Python, numpy and scipy. Dimensions follow NPS and HAER NY-138 sheet 26.
The figure origin is the upper surface of the copper socle.
"""

from pathlib import Path
from math import cos, sin, pi, radians
import numpy as np
from scipy.interpolate import PchipInterpolator
from scipy.spatial.transform import Rotation

here = Path(__file__).resolve().parent
dst = here.parent / "statue-of-liberty.mesh"
B = 27.8
out = []


def fmt(x):
    if isinstance(x, str):
        return x
    if isinstance(x, (list, tuple, np.ndarray)):
        return "[" + ",".join(map(fmt, x)) + "]"
    return ("%.6f" % x).rstrip("0").rstrip(".") or "0"


def emit(s):
    out.append("    " + s)


def part(name, shape, mat="patina", pos=(0, 0, 0), rot=None, uv=True, detail=False):
    x, y, z = pos
    s = f"{name} = {shape}.material({mat})"
    if uv:
        s += '.uv("box")'
    if y != -B or x or z:
        s += ".offset(" + fmt([x, y + B, z]) + ")"
    if rot is not None:
        s += ".rotate(" + fmt(rot) + ")"
    if detail:
        s += ".detail()"
    emit(s)


def box(n, p, size, m="patina", bevel=0.015, rot=None, detail=False):
    part(n, "box(" + fmt([*size, bevel])[1:-1] + ")", m, p, rot, detail=detail)


def loft(n, rows, mat="patina", pos=(0, 0, 0), rot=None, smooth=True):
    s = ",\n        ".join(map(fmt, rows))
    if n in ("himation", "gathered_sleeve"):
        part(
            n,
            "profile_loft([\n        " + s + "],smooth=false).subdivide(levels=1,crease=78deg)",
            mat,
            pos,
            rot,
        )
    else:
        part(n, "profile_loft([\n        " + s + "],smooth=" + str(smooth).lower() + ")", mat, pos, rot)


def oval(n, rows, mat="patina", N=48, action=None, **kwargs):
    A = np.arange(N) * 2 * pi / N
    result = []
    for y, cx, z, rx, rz in rows:
        x = cx + rx * np.sin(A)
        d = z + rz * np.cos(A)
        if action:
            x, d = action(y, A, x, d)
        result.append([y, np.c_[x, d]])
    loft(n, result, mat, **kwargs)


def tube(n, path, r, mat="patina", detail=False, up=None):
    if np.isscalar(r) and len(path) > 2:
        r = [r, r]
    if np.isscalar(r):
        part(n, "sweep(" + fmt(path) + "," + fmt(r) + ")", mat, detail=detail)
    else:
        sect = [[i / (len(r) - 1), [2 * a, 2 * a] if np.isscalar(a) else a] for i, a in enumerate(r)]
        part(
            n,
            "profile_sweep(" + fmt(path) + "," + fmt(sect) + (",up=" + fmt(up) if up else "") + ")",
            mat,
            detail=detail,
        )


def g(t, c, w):
    return np.exp(-(((t - c) / w) ** 2))


def ramp(t, l, h):
    t = np.clip((t - l) / (h - l), 0, 1)
    return t * t * (3 - 2 * t)


def ip(rows):
    a = np.array(rows)
    return PchipInterpolator(a[:, 0], a[:, 1:])


def body():
    global tunic
    emit("# Chiton and tunic. The advancing knee pulls the folds off the centre line.")
    sections = [
        [-0.01, -0.1, 0, 5.62, 5.38],
        [0.13, -0.09, 0.03, 5.56, 5.33],
        [0.4, 0.02, -0.05, 5.27, 5.12],
        [0.85, 0.13, -0.17, 5.02, 4.91],
        [1.55, 0.29, -0.25, 4.92, 4.69],
        [2.5, 0.4, -0.23, 4.8, 4.43],
        [3.6, 0.53, -0.16, 4.74, 4.36],
        [5, 0.65, -0.04, 4.7, 4.26],
        [7, 0.79, 0.07, 4.61, 4.21],
        [9, 0.94, 0.18, 4.51, 4.14],
        [11, 1, 0.28, 4.51, 4.07],
        [13, 0.93, 0.1, 4.5, 4.08],
        [15, 0.86, -0.04, 4.45, 3.98],
        [17, 0.76, -0.13, 4.38, 3.84],
        [19, 0.69, -0.21, 4.21, 3.78],
        [20.7, 0.6, -0.33, 4.0, 3.55],
        [22.3, 0.57, -0.39, 3.8, 3.21],
        [23.8, 0.4, -0.35, 3.66, 3.03],
        [25, 0.29, -0.29, 3.66, 2.78],
        [26, 0.1, -0.28, 3.78, 2.48],
        [26.85, -0.16, -0.28, 3.71, 2.14],
        [27.5, -0.51, -0.39, 3.4, 1.87],
        [28.05, -0.91, -0.52, 2.89, 1.57],
        [28.55, -1.43, -0.47, 2.12, 1.36],
        [29, -2.46, -0.156, 1.146, 0.97],
        [29.14, -2.696, 0.006, 1.004, 0.923],
        [29.24, -2.861, 0.133, 0.893, 0.84],
    ]

    def pleats(y, a, x, z):
        t = (
            a
            - 0.018 * y
            + 0.11 * np.sin(a * 3 + y * 0.23)
            + 0.105 * np.cos(a * 2 - y * 0.17)
            + 0.18 * g(y, 0, 1.3) * np.sin(2 * a + 0.5)
        )
        r = (
            0.139 * np.sin(23 * t + 0.45 * np.sin(4 * t))
            + 0.107 * np.cos(37 * t - 0.3 * y)
            + 0.063 * np.sin(53 * t)
            + 0.047 * np.cos(67 * t)
            + 0.116 * np.sin(14 * t)
        ) * (0.45 + 0.7 * g(y, 3, 7) + 0.4 * g(y, 26, 2))
        r += 0.58 * np.cos(2 * t + 0.45) * g(y, 4, 5) + 0.2 * np.sin(6 * t + 0.6) * g(y, 3, 6)
        r += 0.39 * np.cos(9 * t + 0.8) * g(y, 22, 6) + 0.11 * np.sin(13 * t + y * 1.1) * g(y, 26, 2)
        r *= (0.64 + 0.36 * ramp(y, 0.04, 0.62)) * ramp(y, 29.26, 26.35)
        return x + r * np.sin(a), z + r * np.cos(a) + g(x, -1, 1.62) * g(y, 8, 7) * ramp(
            np.cos(a), 0.2, 0.95
        ) * 1.13

    tunic = (ip(sections), pleats)
    oval("fluted_chiton", sections, N=224, action=pleats)
    oval(
        "throat",
        [
            [26.5, 0.41, 0.19, 1.86, 1.8],
            [27.1, 0.52, 0.06, 1.63, 1.53],
            [27.9, 0.54, 0.01, 1.3, 1.25],
            [28.8, 0.54, 0.06, 1.15, 1.22],
            [29.6, 0.55, 0.09, 1.06, 1.26],
            [30.33, 0.56, 0.0, 1.016, 1.24],
        ],
        N=80,
        action=lambda y, a, x, z: (
            x,
            z + 0.1 * (g(x, 0.05, 0.22) + g(x, 1.03, 0.22)) * np.maximum(0, np.cos(a)),
        ),
    )
    oval(
        "torch_arm",
        [
            [28.55, -3.39, 0.15, 0.93, 1.09],
            [29, -3.68, 0.64, 1.08, 1.25],
            [30, -3.91, 1.39, 0.96, 1.17],
            [31.4, -3.99, 2.28, 0.91, 1.16],
            [32.5, -4.06, 2.96, 0.89, 1.13],
            [33.4, -4.16, 3.38, 0.93, 1.15],
            [34.35, -4.23, 3.88, 1.01, 1.16],
            [35.5, -4.32, 4.41, 1.02, 1.11],
            [36.3, -4.39, 4.78, 0.93, 0.99],
            [37.6, -4.47, 5.29, 0.81, 0.86],
            [38.6, -4.51, 5.61, 0.74, 0.76],
            [39.58, -4.63, 5.87, 0.74, 0.75],
            [40.17, -4.67, 6, 0.68, 0.71],
        ],
        N=80,
        action=lambda y, a, x, z: (
            x + 0.05 * np.cos(a * 3 + 0.4 * y),
            z + 0.056 * np.sin(4 * a + 0.24 * y),
        ),
    )
    oval(
        "support_arm",
        [
            [17.8, 5.01, 0.26, 0.54, 0.74],
            [18.25, 5.2, 0.44, 1.2, 1.23],
            [19, 5.48, 0.61, 1.45, 1.51],
            [20, 5.32, 0.7, 1.33, 1.66],
            [21, 4.95, 0.36, 1.16, 1.78],
            [22.4, 4.29, -0.24, 1.24, 1.79],
            [24, 3.68, -0.46, 1.3, 1.69],
            [25.3, 3.12, -0.48, 1.33, 1.71],
            [26.44, 2.74, -0.49, 1.1, 1.44],
            [27.16, 2.41, -0.43, 0.68, 0.71],
        ],
        action=lambda y, a, x, z: (
            x + 0.14 * np.sin(7 * a + 0.62 * y) * np.sin(a),
            z + 0.14 * np.sin(7 * a + 0.62 * y) * np.cos(a),
        ),
    )


def head():
    emit("# Axial profiles across mandible, temples, cheeks and skull")
    shape = ip(
        [
            [29.07, 0.23, 1.16, 1.64],
            [29.15, 0.59, 0.63, 1.88],
            [29.38, 0.92, -0.27, 2.025],
            [29.64, 1.01, -0.81, 2.012],
            [29.97, 1.122, -1.28, 2.026],
            [30.35, 1.22, -1.58, 2.013],
            [30.88, 1.393, -1.75, 2.0],
            [31.37, 1.423, -1.82, 1.925],
            [31.82, 1.483, -1.83, 1.995],
            [32.3, 1.526, -1.73, 2.018],
            [32.94, 1.48, -1.50, 1.91],
            [33.57, 1.17, -1.12, 1.47],
            [33.9, 0.72, -0.61, 1.08],
            [34.02, 0.09, 0.11, 0.5],
        ]
    )
    rows = []
    for y in np.unique(
        np.r_[
            29.07,
            29.1,
            29.15,
            29.24,
            29.34,
            29.46,
            29.53,
            np.linspace(29.58, 30.23, 34),
            np.linspace(30.265, 30.61, 16),
            30.68,
            30.75,
            30.84,
            30.93,
            31,
            np.linspace(31.06, 31.7, 33),
            31.75,
            31.8,
            31.89,
            31.98,
            32.1,
            32.27,
            32.54,
            32.8,
            33,
            33.23,
            33.49,
            33.7,
            33.84,
            33.94,
            34,
            34.02,
        ]
    ):
        rx, rear, front = shape(y)
        a = np.r_[np.linspace(-1.36, 1.36, 141), np.linspace(1.40, 2 * pi - 1.40, 39)]
        x = rx * np.sin(a)
        A = abs(x)
        c = np.cos(a)
        z = rear + (front - rear) * (0.5 + 0.5 * c) + 0.24 * c * (1 - c * c)
        G = lambda u, v, w, h: g(A, u, w) * g(y, v, h)
        # Recessed orbital bowl, angled upper eyelid, globe, iris and brow
        e = (A - 0.585) / 0.386
        arc = np.maximum(0, 1 - e**2)
        top = 31.335 + 0.139 * arc + 0.022 * e
        bottom = 31.335 - 0.083 * arc + 0.022 * e
        eye = ramp(abs(e), 1.1, 0.86)
        d = -0.277 * G(0.58, 31.4, 0.458, 0.297) + 0.165 * G(
            0.62, 31.675 + 0.108 * np.sin(e * 1.43), 0.515, 0.158
        )
        d += 0.172 * G(0.57, 31.35, 0.305, 0.149) + 0.095 * G(0.68, 31.115, 0.41, 0.154)
        d += eye * (
            0.078 * g(y, top + 0.035, 0.051)
            + 0.049 * g(y, bottom - 0.025, 0.05)
            - 0.06 * g(y, top - 0.009, 0.024)
            - 0.033 * g(y, bottom + 0.008, 0.017)
            - 0.049 * g(y, top + 0.126, 0.036)
        )
        d -= 0.055 * G(0.565, 31.369, 0.106, 0.102) + 0.052 * G(0.56, 31.37, 0.043, 0.049)
        d += 0.191 * G(0.86, 30.93, 0.36, 0.33) - 0.071 * G(0.94, 30.42, 0.3, 0.34)
        # Bridge, tip and wings of nose
        d += (
            0.28 * G(0, 31.1, 0.177, 0.67)
            + 0.37 * G(0, 30.685, 0.205, 0.385)
            + 0.164 * G(0, 30.567, 0.19, 0.143)
            + 0.163 * G(0.266, 30.532, 0.129, 0.114)
            - 0.13 * G(0.199, 30.47, 0.071, 0.04)
            - 0.068 * G(0.32, 30.46, 0.079, 0.047)
        )
        d += (
            0.063 * G(0.095, 30.276, 0.065, 0.132)
            - 0.018 * G(0, 30.258, 0.05, 0.117)
            + 0.049 * G(0.26, 30.21, 0.212, 0.199)
        )
        lip = 30.004 + 0.028 * g(A, 0.126, 0.074) - 0.026 * (A / 0.476) ** 3
        d += ramp(A, 0.55, 0.36) * (
            0.148 * G(0.115, lip + 0.071, 0.36, 0.079)
            + 0.147 * G(0.0, lip - 0.089, 0.401, 0.086)
            - 0.069 * G(0.04, lip, 0.52, 0.021)
        )
        d -= 0.062 * G(0.456, 29.964, 0.057, 0.073) + 0.067 * G(0.0, 29.777, 0.33, 0.079)
        d += 0.093 * G(0.0, 29.492, 0.42, 0.202)
        d += 0.051 * G(0.875, 29.98, 0.188, 0.37) - 0.044 * G(
            0.414 + (30.41 - y) * 0.3, 30.135, 0.069, 0.271
        )
        z += d * ramp(c, 0.07, 0.46)
        rows.append([y, np.c_[x + 0.56, z + 0.10]])
    loft("portrait", rows, "face_copper")


def frame(n, side):
    n = np.array(n, dtype=float)
    n /= np.linalg.norm(n)
    v = np.cross(side, n)
    v /= np.linalg.norm(v)
    u = np.cross(n, v)
    return Rotation.from_matrix(np.array([u, n, v]).T).as_euler("XYZ", degrees=True)


def crown():
    emit("# Diadem, 25 glazed arches between ribs, seven folded copper rays")
    up = np.array([0, 0.792, -0.61055])
    fore = np.array([0, 0.61055, 0.792])

    def arch(t, h=0, dr=0):
        return [0.56, 32.23, 0] + up * h + fore * (2.66 + dr) * cos(t) + np.array([(2 + dr) * sin(t), 0, 0])

    def rail(n, h, dr, r, mat):
        tube(n, [arch(t, h, dr) for t in np.linspace(-1.66, 1.66, 23)], r, mat)

    rail("diadem_sill", -0.705, -0.14, 0.097, "edge")
    rail("diadem_brow", -0.638, -0.098, 0.070, "patina")
    rail("diadem_lip", 0.065, 0.03, 0.082, "edge")
    rail("diadem_cap", 0.135, -0.013, 0.044, "edge")
    rail("diadem_inner", 0.091, -0.19, 0.079, "patina")
    for j in range(25):
        t = (j - 12) * 0.131
        p = arch(t, -0.69, -0.161)
        tang = np.array([2 * cos(t), 0, 0]) - fore * 2.66 * sin(t)
        rot = frame(up, tang)
        w = np.linalg.norm(tang) * 0.131
        # The polygon is a semicircular headed opening in a separate metal surround.
        for kind, s, d, h, r, mat in [
            ("frame", 1, 0.21, 0.760, 0.0, "patina"),
            ("arch", 0.77, 0.228, 0.699, 0.032, "deep"),
            ("pane", 0.616, 0.236, 0.653, 0.048, "glass"),
        ]:
            b = w * s / 2
            points = [[-b, r], [b, r]] + [[b * cos(a), h - b + b * sin(a)] for a in np.linspace(0, pi, 9)]
            part(f"{kind}_{j}", "plate(" + fmt(points) + "," + fmt(d) + ',plane="xy")', mat, p, rot)
        tube(f"jamb_{j}", [arch(t - 0.0655, -0.681, -0.048), arch(t - 0.0655, 0.075, 0.015)], 0.037, "edge")
    for j, ang in enumerate([-83, -55, -28, 0, 28, 55, 83]):
        t = radians(ang)
        root = arch(t, 0.047, -0.16)
        tip = np.array(
            [
                0.56 + 4.67 * sin(t),
                32.18 + 4.10 * max(0, cos(t)) ** 2.92,
                4.63 * cos(t) - 0.44 * abs(sin(t)),
            ]
        )
        rot = frame(tip - root, [cos(t), -0.73 * sin(t), -0.61 * sin(t)])
        length = np.linalg.norm(tip - root)
        loop = [
            [-1, 0],
            [-0.65, -0.38],
            [0, -0.55],
            [0.65, -0.38],
            [1, 0],
            [0.61, 0.36],
            [0, 0.77],
            [-0.61, 0.36],
        ]
        loft(
            "sunray_" + str(j),
            [
                [h, np.array(loop) * [w, d]]
                for h, w, d in [
                    (0, 0.201, 0.137),
                    (0.18, 0.242, 0.141),
                    (0.31, 0.237, 0.12),
                    (length * 0.63, 0.11, 0.061),
                    (length - 0.09, 0.019, 0.016),
                    (length, 0.004, 0.004),
                ]
            ],
            "edge",
            root,
            rot,
            False,
        )
    # Parted spiral locks hug the temple before returning behind the ear.
    for sign, side in [(-1, "west"), (1, "east")]:

        def lockline(t, k):
            x = 0.56 + sign * (1.60 + 0.044 * k) * sin(t)
            y = (
                32.867
                - 1.11 * (sin(t) ** 1.51)
                - 0.48 * (1 - cos(t))
                + 0.128 * k
                + 0.115 * sin(3 * t - 0.29 * k)
            )
            z = (2.18 + 0.023 * k) * cos(t) + 0.115 - 0.059 * k
            return [x, y, z]

        path = [lockline(t, 1.75) for t in np.linspace(0.035, 2.797, 13)]
        tube(
            "coiffure_" + side,
            path,
            [0.19, 0.332, 0.402, 0.411, 0.394, 0.364, 0.325, 0.28, 0.266, 0.245, 0.21],
            "patina",
        )
        for k in range(6):

            def strand(t):
                x, y, z = lockline(t, k)
                return [x + sign * 0.223 * sin(t), y + 0.06 * cos(t * 4 + k * 0.55), z + 0.169 * cos(t)]

            tube(
                f"wave_{side}_{k}",
                [strand(t) for t in np.linspace(0.008, 2.827, 12)],
                [0.035, 0.112, 0.12, 0.113, 0.11, 0.087, 0.038],
                "patina" if k % 2 else "edge",
            )
        for k in range(7):
            t = 0.19 + k * 0.213
            tube(
                f"curl_{side}_{k}",
                [
                    [0.56 + sign * (1.76 * sin(t) - 0.055), 32.17 + 1.23 * cos(t), 2.21 * cos(t)],
                    [0.56 + sign * 1.72 * sin(t), 32.78 + 0.788 * cos(t), 1.85 * cos(t)],
                    [0.56 + sign * 1.38 * sin(t), 33.498 + 0.12 * cos(t), 0.66 * cos(t)],
                    [0.56 + sign * 1.14 * sin(t), 33.309, -1.117],
                    [0.56 + sign * 0.923 * sin(t), 32.42, -1.781],
                    [0.56 + sign * 0.642 * sin(t), 31.518, -1.928],
                ],
                [0.109, 0.185, 0.239, 0.244, 0.182, 0.087],
            )
        oval(
            f"ear_{side}",
            [
                [29.99, 0.56 + sign * 1.24, 0.05, 0.077, 0.131],
                [30.13, 0.56 + sign * 1.36, 0.128, 0.176, 0.24],
                [30.61, 0.56 + sign * 1.39, 0.032, 0.205, 0.28],
                [30.95, 0.56 + sign * 1.42, 0.02, 0.169, 0.213],
                [31.05, 0.56 + sign * 1.37, 0.05, 0.022, 0.030],
            ],
            N=32,
        )
        tube(
            f"ribbon_{side}",
            [
                [0.56 + sign * 1.66, 31.87, 0.06],
                [0.56 + sign * 1.7, 30.99, -0.48],
                [0.56 + sign * 1.769, 30, -0.671],
                [0.56 + sign * 1.865, 29.24, -0.31],
                [0.56 + sign * 2.05, 28.27, -0.28],
                [0.56 + sign * 2.289, 27.23, -0.24],
            ],
            [[0.479, 0.604], [0.463, 0.561], [0.383, 0.647], [0.285, 0.64], [0.243, 0.722]],
            up=[1, 0, 0],
        )
    oval(
        "chignon",
        [
            [29.47, 0.56, -1.61, 0.35, 0.29],
            [29.83, 0.56, -1.97, 0.98, 0.656],
            [30.67, 0.56, -2, 1.28, 0.815],
            [31.391, 0.56, -1.86, 1.149, 0.787],
            [31.92, 0.56, -1.65, 0.685, 0.507],
            [32.11, 0.56, -1.51, 0.293, 0.154],
        ],
        N=80,
        action=lambda y, a, x, z: (
            x + 0.038 * np.cos(a * 11 + y * 3) * np.sin(a),
            z + 0.038 * np.cos(a * 11 + y * 3) * np.cos(a),
        ),
    )
    oval(
        "swept_hair",
        [
            [30.41, 0.56, -1.13, 1.034, 0.857],
            [30.97, 0.56, -0.84, 1.47, 1.31],
            [31.64, 0.56, -0.52, 1.736, 1.621],
            [32.23, 0.56, -0.28, 1.759, 1.771],
            [32.88, 0.56, -0.159, 1.634, 1.858],
            [33.306, 0.56, -0.078, 1.473, 1.745],
            [33.692, 0.56, 0.14, 1.108, 1.381],
            [33.98, 0.56, 0.21, 0.65, 0.871],
            [34.054, 0.56, 0.318, 0.183, 0.399],
        ],
        N=104,
        action=lambda y, a, x, z: (
            x + 0.05 * np.cos(a * 18 + y * 1.65) * np.sin(a),
            z + 0.061 * np.cos(a * 18 + y * 1.65) * np.cos(a),
        ),
    )
    for j in range(10):
        t = 2 * pi * j / 10
        tube(
            "knot_" + str(j),
            [
                [
                    0.56 + 1.23 * sin(q) * cos(t + 0.37 * q),
                    30.7 + 1.07 * sin(q) * sin(t + 0.37 * q),
                    -1.78 - 0.951 * cos(q),
                ]
                for q in np.linspace(0.07, 1.81, 10)
            ],
            [0.046, 0.101, 0.153, 0.143, 0.092],
            "edge",
            True,
        )


def drapery():
    emit("# Himation, draped from left shoulder across the leading leg")
    contour = ip(
        [
            [2.2, 0.35, -0.19, 4.78, 4.36],
            [4, 0.44, -0.15, 4.97, 4.7],
            [6, 0.58, -0.06, 5.04, 4.88],
            [9, 0.87, 0.09, 4.97, 4.77],
            [12, 0.96, 0.08, 4.99, 4.63],
            [15, 0.86, -0.02, 4.89, 4.49],
            [17, 0.79, -0.08, 4.68, 4.46],
            [19, 0.68, -0.08, 4.49, 4.18],
            [21, 0.59, -0.22, 4.25, 3.98],
            [23, 0.43, -0.33, 4.06, 3.67],
            [25, 0.27, -0.32, 3.95, 3.21],
            [26.5, -0.05, -0.27, 3.84, 2.77],
            [27.25, -0.32, -0.32, 3.59, 2.26],
            [28, -0.85, -0.37, 2.92, 1.82],
            [28.68, -1.95, -0.14, 1.87, 1.26],
            [29.31, -2.86, 0.24, 1.51, 1.17],
        ]
    )

    def drape(y, a, x, z):
        # Shift the samples with the strongest ridge so the pleats run smoothly.
        if a.size == 216:
            shift = (
                (2.06 - 0.62 * (27.27 - y) + 0.013 * (27.27 - y) ** 2)
                / 4.3
                * ramp(y, 12, 22)
                * ramp(y, 29.3, 25.9)
            )
            shift = np.clip(shift, -0.79, 0.65)
            t = a + shift * (0.5 + 0.5 * np.cos(a))
            x = x + (np.sin(t) - np.sin(a)) * contour(y)[2]
            z = z + (np.cos(t) - np.cos(a)) * contour(y)[3]
            a = t
        s = np.sin(a)
        c = np.cos(a)
        front = ramp(c, -0.2, 0.35)
        back = ramp(-c, -0.28, 0.6)
        rx, rz = contour(y)[-2:]
        # From the ankles, the crossgrain pulls towards the tablet and waist.
        hem = 6.1 + 3.46 * s + 1.6 * np.sin(2 * a + 0.12) + 1.4 * np.sin(3 * a - 0.16)
        hem += 1.35 * g(s, 0.26, 0.084) * front + 1.04 * back
        q = a + 0.025 * y - 0.4 + 0.139 * np.sin(3 * a - y * 0.115)
        f = 0.25 * np.sin(10 * q) + 0.094 * np.cos(21 * q + 0.48) + 0.043 * np.sin(32 * q + 0.23 * y)
        f += 0.25 * np.cos(7 * q + 0.7) * g(y, 13, 9)
        f += front * 0.32 * g(x, -1, 1.52) * g(y, 10, 5.4)
        f += 0.29 * g(y, hem + 0.32, 0.42)
        # Tight oblique flutes fan out from the brooch. Asymmetric knife edges
        # on each fold give a broad convex face and a narrow shadowed return.
        t = 27.27 - y
        line = 2.06 - 0.77 * t + 0.020 * t * t + 0.004 * max(t - 8, 0) ** 2
        for off, rate, amp, w in [
            (-1.06, -0.296, 0.36, 0.35),
            (-0.74, -0.155, 0.43, 0.207),
            (-0.27, -0.100, 0.67, 0.324),
            (0.04, 0.007, 0.84, 0.334),
            (0.376, 0.115, 0.47, 0.252),
            (0.62, 0.226, 0.398, 0.303),
            (0.87, 0.317, 0.55, 0.418),
        ]:
            p = line + off + rate * t - 0.016 * max(t - 9, 0) ** 2
            width = w * (1.07 + 0.059 * max(t, 0))
            f += (
                front
                * ramp(t, -0.14, 1.4)
                * ramp(y, 5, 13)
                * amp
                * (g(x, p, width) - 0.29 * g(x, p - 0.99 * width, 0.54 * width))
            )
        # Tension folds across chest, radiating away from the raised sleeve
        skirt = ramp(y, 20, 26) * front
        theta = np.arctan2(y - 28.47, x + 2.35)
        f += (
            skirt
            * (0.094 * np.sin(theta * 15) + 0.04 * np.sin(theta * 24))
            * ramp(x, line + 0.1, line - 1.6)
        )
        u = y - 19.75 - 0.15 * x - 0.291 * x * x
        for offset, amp, w in [
            (-4.3, 0.25, 0.58),
            (-2.51, 0.515, 0.68),
            (-0.77, 0.57, 0.51),
            (0.46, 0.51, 0.363),
            (1.6, 0.41, 0.38),
            (2.57, 0.28, 0.34),
            (3.4, 0.225, 0.31),
            (4.05, 0.17, 0.24),
        ]:
            width = w * (1.16 + 0.15 * abs(x))
            f += back * amp * (g(u, offset, width) - 0.39 * g(u, offset - width, 0.66 * width))
        f += (
            0.34
            * g(s, -0.96, 0.21)
            * (np.sin(y * 3.59 - 4 * c) * 0.63 + 0.24 * np.cos(y * 7 - 8 * c))
            * g(y, 5.43, 2.91)
        )
        f += 0.64 * g(s, -0.962, 0.224) * g(y, 19.5, 2.35)
        f += 0.142 * np.cos(13 * a + 0.34 * y) * g(y, 22, 6)
        f += 0.37 * g(x, 2.38, 0.69) * g(y, 26.83, 0.5) * front
        f *= ramp(y, 28.96, 26.8)
        scale = ramp(y, hem - 0.73, hem + 0.15)
        radius = (f + 0.062) * scale - 1.68 * (1 - scale)
        # Move the high end of the mantle into the left shoulder.
        radius -= 0.27 * ramp(y, 27.88, 29.24)
        return x + s * radius, z + c * radius + 0.57 * g(x, -0.97, 1.74) * g(y, 8, 6) * front * scale

    ys = np.r_[np.linspace(2.2, 12.4, 49), np.linspace(12.63, 27.1, 61), np.linspace(27.27, 29.31, 13)]
    # Sharply stepped hem. Fine vertical stations allow the drapery to double back.
    oval("himation", [[y, *contour(y)] for y in ys], N=216, action=drape)
    # Bunched neckline, the cascading creases pull toward the right clavicle
    # Shoulder draping with a curved neckline and converging pressed pleats.
    crest = ip(
        [
            [-3.4, 29.64, 1.54],
            [-2.8, 29.33, 1.67],
            [-2.04, 28.59, 1.402],
            [-1.31, 28.096, 1.284],
            [-0.77, 27.77, 1.378],
            [0.12, 27.498, 1.672],
            [1.04, 27.371, 1.737],
            [1.73, 27.482, 1.572],
            [2.27, 27.425, 1.33],
            [2.93, 26.76, 1.077],
        ]
    )
    xs = np.linspace(-3.4, 2.93, 83)
    h, z = crest(xs).T
    from scipy.ndimage import gaussian_filter

    # Fit the new layer to both garments at the neckline before fluting it.
    def sample(y):
        a = np.linspace(-2, 2, 320)
        layers = []
        for shape, fn in [(contour, drape), tunic]:
            cx, cz, rx, rz = shape(min(29.24, y))
            x, z = fn(y, a, cx + rx * np.sin(a), cz + rz * np.cos(a))
            q = np.minimum(
                len(xs) - 1,
                np.maximum(0, ((x - xs[0]) / (xs[-1] - xs[0]) * (len(xs) - 1) + 0.5).astype(int)),
            )
            e = np.zeros_like(xs)
            np.maximum.at(e, q, z)
            e[(xs < x.min()) | (xs > x.max())] = 0
            layers.append(e)
        return np.maximum(*layers)

    heights = np.linspace(24.2, 29.67, 130)
    grid = gaussian_filter(np.array([sample(y) for y in heights]), (1.44, 0.95))
    rows = []
    for t in np.linspace(0, 1, 66):
        drop = t * (1.06 + 0.274 * np.cos(xs * 0.71))
        phase = t * 3.62 + xs * 0.244 + 0.268 * np.sin(xs * 2.15 + t * 4.8)
        wave = 0.068 * np.cos(phase * 2 * pi) + 0.013 * np.cos(phase * 4 * pi + 0.47)
        d = np.array([np.interp(y, heights, v) for y, v in zip(h - drop + 0.139, grid.T)])
        fade = ramp(t, 0, 0.19) * ramp(t, 1, 0.721) * ramp(xs, -3.39, -2.84) * ramp(xs, 2.56, 1.16)
        d += -0.17 + fade * (0.328 + wave * (1.05 + 0.236 * np.cos(xs + t)))
        rows.append(np.c_[xs, h - drop + 0.139, d])
    part(
        "neckline",
        "panel([\n        " + ",\n        ".join(fmt(q) for q in rows) + "],[0,0,-.268])",
        "patina",
    )

    # Sleeve around uplifted right upper arm, cuff angled across the biceps.
    def gather(y, a, x, z):
        phi = a + 0.154 * (y - 29)
        phase = y - 29.1 - 1.34 * np.sin(a) + 0.21 * np.cos(a * 2)
        f = 0.093 * np.sin(7 * phi) + 0.059 * np.cos(11 * phi)
        for at, amp, w in [
            (-2.8, 0.33, 0.31),
            (-1.93, 0.273, 0.29),
            (-1.15, 0.42, 0.3),
            (-0.48, 0.29, 0.19),
            (0.03, 0.31, 0.149),
            (0.43, 0.227, 0.162),
            (0.78, 0.151, 0.117),
        ]:
            f += amp * g(phase, at, w * 1.35)
        f *= ramp(y, 24.53, 26.8)
        f -= 0.76 * ramp(phase, 0.84, 1.39)
        return x + np.sin(a) * f, z + np.cos(a) * f

    shape = ip(
        [
            [24.47, -3.3, 0.09, 0.59, 0.79],
            [25.27, -3.44, 0.0, 0.957, 1.3],
            [26.3, -3.63, 0.18, 1.13, 1.68],
            [27.35, -3.81, 0.41, 1.29, 1.84],
            [28.57, -3.92, 0.8, 1.44, 1.94],
            [29.83, -3.94, 1.21, 1.45, 1.83],
            [30.91, -3.94, 1.93, 1.3, 1.55],
            [31.58, -4, 2.4, 1.28, 1.46],
        ]
    )
    oval("gathered_sleeve", [[y, *shape(y)] for y in np.linspace(24.47, 31.58, 79)], N=128, action=gather)

    # The overfold falls over the top of the tunic. Sample the front of the
    # ellipse with a nonuniform outline so its edge crosses the knee.
    def sheet(n, rows, mat="patina", thick=0.14):
        part(
            n,
            "panel([\n        " + ",\n        ".join(fmt(q) for q in rows) + "],[0,0,-" + fmt(thick) + "])",
            mat,
        )

    # Local garment depth, interpolated from the actual undulating contour
    a = np.linspace(-2, 2, 600)
    from functools import lru_cache

    @lru_cache(None)
    def outer(y):
        cx, cz, rx, rz = contour(y)
        X, Z = drape(y, a, cx + rx * np.sin(a), cz + rz * np.cos(a))
        return X, Z

    def front(y, x):
        X, Z = outer(y)
        limits = np.flatnonzero((X[:-1] - x) * (X[1:] - x) <= 0)
        if not len(limits):
            return Z[np.argmin(abs(X - x))]
        return max(Z[j] + (Z[j + 1] - Z[j]) * (x - X[j]) / (X[j + 1] - X[j]) for j in limits)

    # Mantle border with an actual thin returned edge, from right shoulder to left hip
    from scipy.ndimage import gaussian_filter

    rows = []
    for y in np.linspace(9.15, 27.12, 102):
        h = (y - 9.15) / 17.97
        edge = -3.68 + 6.84 * (1 - (1 - h) ** 2.23) + 0.194 * sin(10 * h)
        width = 0.35 + 3.15 * sin(pi * h) ** 0.74
        xs = np.linspace(edge - width, edge, 43)
        zs = np.array([front(y, u) for u in xs])
        rows.append(np.c_[xs, np.full_like(xs, y), zs])
    rows = np.array(rows)
    t = np.linspace(0, 1, 43)[None, :]
    h = np.linspace(0, 1, len(rows))[:, None]
    rows[:, :, 2] = (
        gaussian_filter(rows[:, :, 2], (1.05, 1.21))
        + (
            -0.26
            + 0.4 * ramp(t, 0, 0.45)
            + 0.28 * g(t, 0.92, 0.1)
            + 0.115 * g(t, 0.56, 0.11)
            + 0.038 * np.sin(27 * t)
        )
        * ramp(h, 0, 0.15)
        * ramp(h, 1, 0.86)
        - 0.15 * g(h, 0, 0.09)
        - 0.56 * g(h, 1, 0.056)
    )
    sheet("turned_border", rows, thick=0.21)


def torch():
    emit("# Raised hand and chased handle")
    X, Z = -4.85, 6.51

    def lathe(n, sections, mat="patina"):
        part(n, "revolve(" + fmt(sections) + ")", mat, (X, 0, Z))

    def ring(n, h, r, d, mat="edge"):
        part(n, "ring(" + fmt([r - d, r + d, 2 * d, d * 0.69])[1:-1] + ")", mat, (X, h - d, Z))

    def belt(n, h, r, w, d, count, mat="edge", phase=0):
        emit(
            f"{n} = cylinder({w},{d},sides=10).offset("
            + fmt([X, B + h, Z])
            + f").material({mat}).radial({count},{r},{phase})"
        )

    oval(
        "palm",
        [
            [38.78, -4.53, 5.63, 0.67, 0.68],
            [39.24, -4.55, 5.72, 0.8, 0.814],
            [39.86, -4.49, 5.979, 0.84, 0.708],
            [40.6, -4.73, 6.106, 0.958, 0.856],
            [41.18, -4.969, 6.254, 0.816, 0.788],
            [41.45, -4.991, 6.299, 0.448, 0.576],
        ],
        N=52,
    )
    lathe(
        "shaft",
        [
            [0.346, 38.04],
            [0.451, 38.13],
            [0.472, 38.37],
            [0.548, 38.43],
            [0.547, 38.55],
            [0.462, 38.63],
            [0.498, 39.58],
            [0.571, 41.41],
            [0.726, 41.58],
            [0.727, 41.73],
            [0.843, 41.78],
            [0.754, 41.91],
            [0.769, 42.01],
            [1.078, 42.172],
            [1.456, 42.307],
            [1.591, 42.38],
            [1.625, 42.49],
            [1.602, 42.55],
        ],
    )
    belt("flutes", 38.594, 0.464, 0.036, 1.289, 28)
    for j, (h, r, w) in enumerate(
        [
            (38.16, 0.452, 0.044),
            (38.4, 0.513, 0.047),
            (38.57, 0.54, 0.041),
            (41.625, 0.706, 0.041),
            (41.75, 0.812, 0.062),
            (41.933, 0.74, 0.032),
            (42.356, 1.59, 0.04),
            (42.504, 1.641, 0.057),
            (42.583, 1.62, 0.038),
        ]
    ):
        ring("moulding_" + str(j), h, r, w)
    for j in range(4):
        h = 39.72 + j * 0.47
        x = X - 0.02 - 0.018 * j
        path = [
            [X - 0.49, h + 0.26, 5.829],
            [X - 0.714, h + 0.17, 6.161],
            [X - 0.778, h + 0.149, 6.616],
            [X - 0.598, h + 0.106, 7.004],
            [X - 0.23, h + 0.126, 7.187],
            [x + 0.22, h + 0.11, 7.203],
            [x + 0.442, h + 0.039, 7.109],
        ]
        tube("grip_" + str(j), path, [0.202, 0.278, 0.268, 0.248, 0.232, 0.207, 0.142])
        oval(
            f"cuticle_{j}",
            [
                [h - 0.092, x + 0.17, 7.371, 0.079, 0.019],
                [h - 0.034, x + 0.173, 7.386, 0.121, 0.023],
                [h + 0.087, x + 0.168, 7.393, 0.134, 0.023],
                [h + 0.148, x + 0.17, 7.385, 0.057, 0.015],
            ],
            "edge",
            N=16,
        )
    tube(
        "opposing_thumb",
        [
            [X + 0.604, 39.81, 6.07],
            [X + 0.833, 40.198, 6.357],
            [X + 0.737, 40.722, 6.79],
            [X + 0.525, 41.032, 7.061],
            [X + 0.22, 41.253, 7.111],
            [X + 0.088, 41.311, 7.062],
        ],
        [0.222, 0.326, 0.334, 0.291, 0.245, 0.15],
    )
    emit("# Acanthus ribs under the torch balcony, pierced parapet and hand rail")
    for j in range(24):
        t = j * pi / 12

        def radial(r, h, a=0):
            return [X + r * sin(t + a), h, Z + r * cos(t + a)]

        tube(
            "calyx_" + str(j),
            [radial(0.736, 41.88), radial(0.885, 42.059), radial(1.165, 42.197), radial(1.494, 42.33)],
            [0.031, 0.082, 0.068, 0.024],
            "edge",
            True,
        )
        path = [
            radial(
                1.487 + 0.048 * sin(pi * i / 8), 42.82 + 0.367 * sin(pi * i / 8), 0.109 * cos(pi * i / 8)
            )
            for i in range(9)
        ]
        tube(f"arcade_{j}", path, 0.029, "edge", True)
        for k in (-1, 1):
            tube(
                f"scroll_{j}_{k + 1}",
                [radial(1.533, 42.72), radial(1.482, 42.862, 0.06 * k), radial(1.494, 43.04, 0.086 * k)],
                0.022,
                "patina",
                True,
            )
    lathe(
        "lantern",
        [
            [1.58, 42.495],
            [1.643, 42.56],
            [1.51, 42.641],
            [0.951, 42.654],
            [0.782, 42.931],
            [0.658, 43.424],
            [0.65, 43.71],
            [0.569, 43.749],
            [0.564, 44.101],
            [0.806, 44.14],
            [0.80, 44.194],
        ],
    )
    for j, (h, r, d) in enumerate(
        [
            (42.646, 1.572, 0.083),
            (42.79, 1.515, 0.037),
            (43.203, 1.541, 0.047),
            (43.285, 1.546, 0.033),
            (43.839, 1.413, 0.022),
            (43.635, 0.647, 0.04),
            (44.136, 0.772, 0.049),
        ]
    ):
        ring("rail_" + str(j), h, r, d)
    belt("posts", 42.636, 1.51, 0.045, 0.684, 24, phase=7.5)
    belt("stanchions", 42.63, 1.413, 0.021, 1.216, 12)
    belt("caps", 43.275, 1.515, 0.072, 0.076, 24, phase=7.5)
    belt("reed", 42.675, 0.699, 0.035, 0.914, 24)

    def licks(y, a, x, z):
        f = (
            (0.088 * np.sin(5 * a - 2 * y) + 0.035 * np.cos(11 * a - 3 * y))
            * ramp(y, 44.15, 44.97)
            * ramp(y, 46.04, 45.55)
        )
        return x + f * np.sin(a), z + f * np.cos(a)

    oval(
        "flame",
        [
            [44.156, X, Z, 0.616, 0.584],
            [44.316, X - 0.043, Z, 0.761, 0.675],
            [44.658, X - 0.007, Z, 0.914, 0.746],
            [44.898, X + 0.055, Z + 0.028, 0.827, 0.653],
            [45.107, X + 0.106, Z + 0.013, 0.718, 0.604],
            [45.27, X + 0.195, Z - 0.029, 0.566, 0.528],
            [45.42, X + 0.275, Z - 0.058, 0.409, 0.384],
            [45.654, X + 0.31, Z - 0.045, 0.262, 0.245],
            [45.87, X + 0.493, Z + 0.061, 0.164, 0.153],
            [46.05, X + 0.697, Z + 0.188, 0.027, 0.031],
        ],
        "gold",
        72,
        licks,
    )
    for j in range(9):
        t = j * 2 * pi / 9
        high = [45.39, 45.88, 45.41, 45.634, 45.8, 45.454, 45.681, 45.33, 45.766][j]
        rows = []
        for u, w in [
            (0, 0.143),
            (0.24, 0.244),
            (0.44, 0.232),
            (0.63, 0.178),
            (0.8, 0.119),
            (0.92, 0.066),
            (1, 0.009),
        ]:
            theta = t - 0.51 * u + 0.11 * sin(6 * u)
            r = 0.536 + 0.154 * sin(u * pi) + 0.172 * u**6
            rows.append(
                [
                    44.325 + u * (high - 44.325),
                    X + r * sin(theta) + 0.214 * u**2,
                    Z + 0.944 * r * cos(theta),
                    w,
                    0.87 * w,
                ]
            )
        oval(f"gold_leaf_{j}", rows, "gold", N=20)


def tablet():
    emit("# Tabula ansata, 7.19 x 4.14 x 0.61 metres")
    v = np.array([0.451, 0.887, -0.103])
    v /= np.linalg.norm(v)
    n = np.cross([0.724, -0.301, 0.628], v)
    n /= np.linalg.norm(n)
    u = np.cross(v, n)
    rot = frame(v, u)

    def pt(x, y, z):
        return np.array([6.46, 20.56, 2.77]) + x * u + y * v + z * n

    outline = [
        [-2.07, -3.595],
        [2.07, -3.595],
        [2.07, 3.126],
        [1.784, 3.126],
        [1.784, 3.595],
        [-1.784, 3.595],
        [-1.784, 3.126],
        [-2.07, 3.126],
    ]
    part(
        "tablet", "plate(" + fmt(outline) + ',0.61,bevel=0.035,plane="xy")', "patina", pt(0, 0, -0.305), rot
    )
    # Stroke outlines cut in relief, individually modelled so letters cast shadows.
    glyph = {
        "J": [
            [(0.12, 0.99), (0.91, 0.99)],
            [(0.65, 1), (0.65, 0.16), (0.5, 0.015), (0.17, 0.015), (0, 0.169)],
        ],
        "U": [[(0, 1), (0, 0.18), (0.2, 0.015), (0.79, 0.015), (1, 0.18), (1, 1)]],
        "L": [[(0, 1), (0, 0), (1, 0)]],
        "Y": [[(0, 1), (0.5, 0.54), (1, 1)], [(0.5, 0.54), (0.5, 0)]],
        "I": [[(0.12, 1), (0.88, 1)], [(0.5, 1), (0.5, 0)], [(0.12, 0), (0.88, 0)]],
        "V": [[(0, 1), (0.5, 0), (1, 1)]],
        "M": [[(0, 0), (0, 1), (0.5, 0.36), (1, 1), (1, 0)]],
        "D": [[(0, 0), (0, 1), (0.63, 1), (1, 0.78), (1, 0.23), (0.63, 0), (0, 0)]],
        "C": [
            [(1, 0.919), (0.8, 1), (0.33, 1), (0.05, 0.81), (0.05, 0.19), (0.33, 0), (0.8, 0), (1, 0.087)]
        ],
        "X": [[(0, 1), (1, 0)], [(0, 0), (1, 1)]],
    }
    for line, (text, y, pitch) in enumerate(
        [("JULY", 1.67, 0.411), ("IV", 0.624, 0.414), ("MDCCLXXVI", -0.396, 0.395)]
    ):
        for j, c in enumerate(text):
            for k, stroke in enumerate(glyph[c]):
                for i, ((x1, y1), (x2, y2)) in enumerate(zip(stroke, stroke[1:])):
                    a = lambda x, y0: pt(
                        (j + 0.5 - len(text) / 2) * pitch + (x - 0.5) * pitch * 0.667, y + y0 * 0.62, 0.333
                    )
                    p = a(x1, y1)
                    q = a(x2, y2)
                    length = np.linalg.norm(q - p)
                    axis = (q - p) / length
                    box(
                        f"script_{line}_{j}_{k}_{i}",
                        p - axis * 0.021,
                        [0.064, length + 0.042, 0.082],
                        "edge",
                        0.007,
                        frame(axis, np.cross(axis, n)),
                    )
    tube(
        "forearm",
        [
            [5.034, 18.384, 0.451],
            [5.806, 18.68, 1.14],
            [6.68, 19.132, 1.911],
            pt(1.65, -0.864, -0.628),
            pt(2.081, -0.341, -0.354),
        ],
        [0.832, 0.944, 0.771, 0.67, 0.491],
    )
    tube(
        "left_palm",
        [
            pt(1.061, -1.481, -0.63),
            pt(1.774, -0.771, -0.651),
            pt(2.151, -0.165, -0.446),
            pt(2.111, 0.671, -0.377),
            pt(2.002, 1.112, -0.432),
        ],
        [[1.166, 0.831], [1.19, 0.882], [1.016, 0.826], [0.744, 0.589]],
        up=u.tolist(),
    )
    for i in range(4):
        h = -0.548 + i * 0.506
        length = [1.30, 1.183, 1.198, 1.219][i]
        path = [
            pt(1.823, h - 0.25, -0.49),
            pt(2.264, h - 0.21, -0.205),
            pt(2.365, h - 0.107, 0.17),
            pt(2.15, h, 0.462),
            pt(1.763, h + 0.04, 0.565),
            pt(length, h + 0.029, 0.505),
        ]
        tube("tablet_finger_" + str(i), path, [0.225, 0.25, 0.222, 0.217, 0.202, 0.157])
        box(
            "nail_" + str(i),
            pt(length + 0.122, h - 0.105, 0.668),
            [0.241, 0.261, 0.029],
            "edge",
            0.012,
            rot,
        )
    tube(
        "left_thumb",
        [
            pt(1.985, 0.696, -0.57),
            pt(1.723, 1.123, -0.694),
            pt(1.244, 1.551, -0.61),
            pt(0.739, 1.708, -0.504),
        ],
        [0.362, 0.347, 0.267, 0.182],
    )


def feet():
    emit("# Advancing foot and sandal, bent back foot, and broken fetter")
    for j in range(5):
        cx = 1.062 + j * 0.364
        length = 5.634 - 0.104 * j - 0.018 * j * j
        rad = 0.238 - 0.017 * j
        oval(
            "toe_" + str(j),
            [
                [0.115, cx, length - 0.312, rad * 0.75, 0.281],
                [0.161, cx, length - 0.285, rad, 0.342],
                [0.28, cx, length - 0.327, rad, 0.399],
                [0.34 + 0.055 * (4 - j), cx - 0.05, length - 0.51, rad * 0.95, 0.458],
                [0.427 + 0.061 * (4 - j), cx - 0.042, length - 0.562, rad * 0.52, 0.24],
            ],
            N=24,
        )
    oval(
        "sandal",
        [
            [0.006, 1.535, 3.787, 1.398, 1.797],
            [0.071, 1.535, 3.787, 1.49, 1.93],
            [0.163, 1.535, 3.787, 1.49, 1.933],
            [0.224, 1.53, 3.788, 1.398, 1.79],
        ],
        "edge",
        N=48,
    )
    oval(
        "instep",
        [
            [0.165, 1.58, 3.8, 1.299, 1.428],
            [0.467, 1.59, 3.689, 1.121, 1.45],
            [0.861, 1.467, 3.669, 0.917, 1.197],
            [1.42, 1.36, 3.512, 0.74, 0.935],
            [1.88, 1.29, 3.27, 0.66, 0.824],
        ],
        N=40,
    )
    for k in range(3):
        tube(
            "sandal_lace_" + str(k),
            [
                [
                    1.576 + 1.201 * cos(t),
                    0.223 + (0.526 + 0.126 * k) * sin(t),
                    4.916 - 0.238 * k - 0.232 * cos(t),
                ]
                for t in np.linspace(0.035, pi - 0.035, 11)
            ],
            0.065,
            "edge",
        )
    oval(
        "heel",
        [
            [0.052, -3.311, -4.446, 0.812, 1.237],
            [0.25, -3.411, -4.593, 0.951, 1.256],
            [0.615, -3.419, -4.628, 0.915, 1.102],
            [1.12, -3.367, -4.54, 0.892, 0.886],
            [1.86, -3.233, -4.28, 0.884, 0.78],
            [2.84, -2.899, -3.263, 1.036, 0.881],
        ],
        N=40,
    )
    for i in range(10):
        p = [-4.9 + i * 0.716, 0.009 if i % 2 == 0 else 0.44, -5.489 + 0.416 * cos(i * 0.78)]
        part(
            "link_" + str(i),
            "ring(.33,.486,.157,.047)",
            "edge",
            p,
            ([0, 0, 0] if i % 2 == 0 else [90, 0, 0]),
        )


def pedestal():
    emit("# Richard Morris Hunt pedestal. Origin at the foot of the entrance facade.")

    def course(n, h, y, w, top=None, mat="granite"):
        if top is None:
            box(n, (0, h - B, 0), (w, y - h, w), mat, min(0.039, (y - h) * 0.19))
        else:
            part(n, "loft(" + fmt([[h, w, w, 0.078], [y, top, top, 0.078]]) + ")", mat, (0, -B, 0))

    def bands(n, rows):
        for j, ((h, w), (y, t)) in enumerate(zip(rows, rows[1:])):
            course(
                n + str(j),
                h,
                y,
                w,
                t if abs(w - t) > 0.001 else None,
                "capstone" if j % 3 != 1 else "granite",
            )

    bands("footing_", [(0, 20.18), (0.198, 20.18), (0.361, 19.877), (0.56, 19.877), (0.73, 19.554)])
    course("entry_core", 0.73, 3.396, 18.61, 18.21, "joints")
    bands("door_frieze_", [(3.396, 18.509), (3.519, 18.509), (3.96, 17.609), (4.075, 17.609)])
    course("roundel_core", 4.075, 5.715, 17.42, mat="joints")
    bands(
        "dentil_course_",
        [
            (5.715, 17.592),
            (5.856, 17.627),
            (6.087, 18.074),
            (6.298, 18.074),
            (6.477, 17.935),
            (6.89, 17.935),
            (7.06, 17.602),
            (7.325, 17.602),
            (7.493, 16.928),
            (7.824, 16.928),
            (7.978, 16.06),
            (8.362, 16.06),
            (8.573, 15.675),
        ],
    )
    course("rusticated_core", 8.573, 12.58, 14.751, mat="joints")
    bands(
        "stylobate_",
        [(12.58, 15.196), (12.741, 15.196), (12.872, 15.546), (12.991, 15.546), (13.116, 15.208)],
    )
    course("loggia", 13.116, 18.77, 11.616, mat="ashlar")
    for i in range(4):
        angle = i * 90
        rad = radians(angle)

        def p(x, y, z):
            return [x * cos(rad) + z * sin(rad), y - B, -x * sin(rad) + z * cos(rad)]

        def block(name, x, y, z, w, h, d, m="granite", b=0.017, detail=False):
            box("side" + str(i) + "_" + name, p(x, y, z), [w, h, d], m, b, [0, angle, 0], detail)

        def medallion(n, x, y, z, r, d, mat):
            part(
                "front" + str(i) + "_" + n,
                "cylinder(" + fmt([r, d, 0.027])[1:-1] + ")",
                mat,
                p(x, y, z),
                [90, 0, -angle],
            )

        def pediment(n, y, w, h, z):
            points = [[-w / 2, 0], [w / 2, 0], [0, h]]
            part(
                "gable" + str(i) + "_" + n,
                "plate(" + fmt(points) + ',.284,bevel=.021,plane="xy")',
                "capstone",
                p(0, y, z),
                [0, angle, 0],
            )

        for r in range(5):
            z = 9.642 - 0.038 * r
            edges = [1.11, 3.39, 5.89, 8.05, z] if r % 2 == 0 else [1.11, 2.28, 4.91, 7.36, z]
            for j, (a, b) in enumerate(zip(edges, edges[1:])):
                for s in [-1, 1]:
                    block(
                        f"base_{r}_{j}_{s + 1}",
                        s * (a + b) / 2,
                        0.73 + 0.5332 * r,
                        z - 0.28,
                        b - a - 0.009,
                        0.526,
                        0.56,
                        "granite" if (j + r) % 3 else "ashlar",
                    )
        block("entrance", 0, 0.721, 9.288, 2.04, 2.325, 0.253, "bronze")
        block("lintel", 0, 2.802, 9.479, 2.735, 0.427, 0.527, "capstone")
        for s in [-1, 1]:
            block("jamb" + str(1 + s), s * 1.029, 0.727, 9.488, 0.28, 2.098, 0.572, "capstone")
            block("reveal" + str(1 + s), s * 0.799, 0.726, 9.409, 0.141, 2.136, 0.247, "deep")
            medallion("seal" + str(s + 1), s * 1.692, 1.719, 9.442, 0.485, 0.345, "ashlar")
        for k in range(8):
            block(
                "bar" + str(k), -0.692 + k * 0.196, 0.739, 9.433, 0.034, 2.14, 0.073, "joints", 0.005, True
            )
        pediment("entry", 3.159, 4.786, 0.846, 9.263)
        for j in range(10):
            x = (j - 4.5) * 1.747
            block(
                "panel_" + str(j),
                x,
                4.082,
                8.67,
                1.737,
                1.629,
                0.257,
                "ashlar" if j % 3 == 0 else "granite",
            )
            medallion("disc" + str(j), x, 4.912, 8.769, 0.722, 0.118, "capstone")
            part(f"rim_{i}_{j}", "ring(.66,.728,.083,.012)", "ashlar", p(x, 4.912, 8.837), [90, 0, -angle])
        for j in range(9):
            x = (j - 4) * 2.042
            block("modillion_" + str(j), x, 6.212, 9.029, 0.785, 0.728, 0.311, "capstone")
            points = [[-0.41, 0], [0.41, 0], [0.41, 0.092], [0, 0.318], [-0.41, 0.092]]
            part(
                f"cap_{i}_{j}",
                "plate(" + fmt(points) + ',.283,bevel=.017,plane="xy")',
                "granite",
                p(x, 6.873, 8.933),
                [0, angle, 0],
            )
        for r in range(7):
            h = 8.573 + 0.5724 * r
            edges = [-4.81, -2.16, 1.813, 4.81] if r % 2 else [-4.81, -3.86, -0.151, 3.525, 4.81]
            for j, (a, b) in enumerate(zip(edges, edges[1:])):
                block(f"ashlar_{r}_{j}", (a + b) / 2, h, 7.372, b - a - 0.01, 0.563, 0.241, "granite", 0.01)
        for j in range(15):
            h = 8.575 + j * 0.5724 if j < 7 else 13.117 + (j - 7) * 0.7066
            height = 0.553 if j < 7 else 0.693
            ext = 7.767 - 0.014 * j if j < 7 else 7.589 - 0.034 * (j - 7)
            width = ext - 4.813
            # One masonry corner per face, coursed and chamfered
            block(
                f"quoin_{j}",
                (ext + 4.813) / 2,
                h,
                (ext + 4.813) / 2,
                width,
                height,
                width,
                "ashlar" if j % 4 in [0, 2] else "granite",
                0.046,
            )
            if j >= 7:
                block(f"backing_{j}", 6.084, h, 6.084, 2.426, height + 0.014, 2.426, "joints", 0.0)
                for k in (0, 1):
                    block(
                        f"course_shade_{j}_{k}",
                        (ext + 4.813) / 2,
                        h - 0.012,
                        ext - 0.267,
                        width - 0.087,
                        0.025,
                        0.486,
                        "joints",
                        0.003,
                        True,
                    )
        block("observation_window", 0, 14.391, 5.818, 1.575, 1.363, 0.171, "bronze")
        block("observation_light", 0, 14.626, 5.899, 1.192, 0.917, 0.077, "glass")
        block("balustrade", 0, 13.119, 6.615, 9.91, 1.156, 0.509, "granite")
        block("sill", 0, 14.263, 6.62, 9.938, 0.171, 0.624, "capstone")
        for j in range(4):
            x = (j - 1.5) * 2.934
            block(f"column_{j}", x, 13.114, 6.891, 1.043, 5.336, 1.078, "granite", 0.046)
            for k in range(6):
                block(
                    f"fluting_{j}_{k}",
                    x + (k - 2.5) * 0.167,
                    13.173,
                    7.425,
                    0.099,
                    4.983,
                    0.051,
                    "capstone",
                    0.021,
                    True,
                )
            for k, (y, w, h) in enumerate(
                [
                    (18.103, 1.154, 0.128),
                    (18.211, 1.245, 0.108),
                    (18.314, 1.368, 0.254),
                    (18.55, 1.411, 0.22),
                ]
            ):
                block(f"capital_{j}_{k}", x, y, 6.891, w, h, w, "capstone")
        for j in range(6):
            x = (j - 2.5) * 3.215
            block("parapet_post_" + str(j), x, 21.193, 8.013, 0.632, 1.72, 0.637)
            block("post_cap_" + str(j), x, 22.871, 8.013, 0.671, 0.119, 0.672, "capstone")
            if j < 5:
                block("parapet_bay_" + str(j), x + 1.607, 21.203, 8.009, 2.699, 1.181, 0.377, "granite")
                block("coping_" + str(j), x + 1.607, 22.367, 8.01, 2.712, 0.145, 0.468, "capstone")
        block("exit", 0, 21.194, 6.83, 1.193, 2.128, 0.247, "bronze")
        block("exit_glass", 0, 21.384, 6.944, 0.98, 1.228, 0.071, "glass")
        pediment("exit", 23.204, 2.988, 0.749, 6.562)
        for j in range(9):
            block("frieze_" + str(j), (j - 4) * 1.35, 23.743, 6.617, 1.333, 0.453, 0.244, "ashlar", 0.011)
    bands(
        "entablature_",
        [
            (18.75, 15.087),
            (18.914, 15.126),
            (19.042, 15.638),
            (19.354, 15.638),
            (19.885, 16.408),
            (20.013, 16.408),
            (20.15, 16.697),
            (20.766, 16.697),
            (20.929, 16.811),
            (21.059, 16.811),
            (21.212, 16.689),
        ],
    )
    bands(
        "neck_",
        [
            (21.202, 13.779),
            (22.783, 13.779),
            (22.893, 13.991),
            (23.342, 13.991),
            (23.61, 13.248),
            (24.173, 13.248),
            (24.352, 13.071),
            (24.885, 13.071),
            (25.961, 13.655),
            (26.156, 13.655),
            (26.302, 13.954),
            (26.477, 13.954),
        ],
    )
    course("copper_flashing", 26.477, 26.695, 13.944, 12.583, "edge")
    course("socle", 26.684, 27.8, 12.512, mat="patina")
    course("socle_bead", 26.671, 26.773, 12.608, mat="edge")


def run():
    out.clear()
    emit("segments = 32")
    emit("triangle_budget = 1600000")
    emit('include "liberty/materials.mesh"')
    body()
    head()
    crown()
    drapery()
    torch()
    tablet()
    feet()
    pedestal()
    dst.write_text("asset Liberty:\n" + "\n".join(out) + "\n")


if __name__ == "__main__":
    run()
