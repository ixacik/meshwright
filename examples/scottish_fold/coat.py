import numpy as np

# The tail starts along the sacrum, drops, then curls around the right flank.
path = np.array(
    [
        [0, 94, -149, 21],
        [0, 71, -169, 20],
        [4, 43, -184, 18],
        [18, 26, -192, 17],
        [50, 19, -195, 17],
        [100, 19, -181, 18],
        [130, 20, -143, 19],
        [139, 21, -93, 20],
        [138, 22, -45, 21],
        [144, 22, 1, 22],
        [140, 21, 39, 21],
        [123, 19, 66, 19],
        [99, 16, 76, 16],
        [91, 14, 76, 12],
    ],
    dtype=np.float32,
)
sn, cs = np.sin(np.pi / 12), np.cos(np.pi / 12)


def local(v):
    x, y, z = v.T
    return np.column_stack([cs * x - sn * (z - 85), y - 304, sn * x + cs * (z - 85)])


def region(v):
    x, y, z = v.T
    h = sat((y - 235 + 17 * sat((z - 98) / 27)) / 40)
    tail = sat((62 - y) / 17) * sat(
        np.maximum.reduce(
            [(-z - 151) / 28, (x - 110) / 17, (z - 50) / 14 * sat((x - 55) / 15)]
        )
    )
    return h, tail


def radius(a, y):
    x = a - 26
    # Resting aperture. The upper lid crosses the iris just above the pupil.
    v = y + 1.54 - 0.036 * x + 0.52 * np.exp(-(((x + 10) / 2.9) ** 2))
    height = 7.87 - 0.68 * np.tanh(v * 0.42)
    return 11 * np.hypot(x / 11.38, v / height) + 0.007 * np.abs(x * v)


def gauss(q):
    return np.exp(-q * q)


def sat(x):
    return np.clip(x, 0, 1)


def mix(a, b, x):
    return a + (np.asarray(b) - a) * x[:, None]


def pigment(v, kind):
    x, y, z = v.T
    a = abs(x)
    g = gauss
    if kind == "skin":
        h, t = region(v)
        color = pigment(v, "mantle")
        for weight, layer in [(h, "mask"), (t, "plume")]:
            ix = weight > 0
            points = local(v[ix]) if layer == "mask" else v[ix]
            color[ix] = mix(color[ix], pigment(points, layer), weight[ix])
        return color
    if kind == "iris":
        u = a - 26
        r = radius(a, y)
        dx = u + 0.3
        q = np.hypot(dx, y)
        theta = np.arctan2(y, dx)
        t = theta + 0.026 * np.sin(q * 1.3 + np.sin(17 * theta))
        fibers = (
            0.12 * np.sin(87 * t)
            + 0.07 * np.cos(165 * t + q)
            + 0.09 * np.cos(32 * t + np.cos(theta * 20))
            + 0.05 * np.sin(303 * t - q)
            + 0.08 * np.sin(16 * t + np.sin(7 * t))
        )
        rgb = mix(np.array([165.0, 85, 28]), [244, 165, 63], g((q - 7.9) / 2.8))
        rgb *= (
            (1 + fibers) * (0.76 - 0.38 * y / 10) * (0.65 + 0.35 * sat((11 - q) / 1.8))
        )[:, None]
        rgb = mix(rgb, [15, 10, 9], sat((q - 10.18) / 1.0))
        rgb = mix(
            rgb, [7, 6, 9], sat((1.04 - np.hypot(dx / 4.85, (y + 1.25) / 6.7)) * 22)
        )
        rgb *= ((1 - 0.45 * sat((y - 1.6) / 4.5)) * (1 - 0.46 * sat((r - 8.6) / 2.6)))[
            :, None
        ]

        return rgb
    if kind == "rhinarium":
        wings = sat((a - 2) / 6)
        leather = mix(
            np.array([157.0, 87.0, 79.0]),
            [65, 37, 34],
            0.68 * wings + 0.24 * sat((-y - 22) / 5),
        )
        return (
            leather
            * (
                1 - 0.35 * g(x / 0.54) * sat((-y - 22) / 4) - 0.31 * g((y + 18.2) / 1.1)
            )[:, None]
        )
    # Disturb the markings at multiple scales, in the same coordinates as the groom.
    j = np.sin(0.54 * x + 0.28 * y) * np.sin(0.41 * y + 0.15 * z) + 0.46 * np.cos(
        1.7 * x - 0.67 * z
    ) * np.cos(y * 1.23)
    l = 0.03 * np.sin(0.29 * x + 0.16 * y + 0.24 * z) + 0.036 * j
    white = 0 * a
    if kind == "mask":
        front = sat((z - 10) / 26)
        k = (
            a
            + 1.46 * j
            + 1.9 * np.sin(0.21 * y + 0.05 * z)
            + 1.4 * np.sin(0.36 * x + 0.09 * y)
        )
        r = radius(a, y)
        # Tabby M, fine temple lines, dark eyeliner and pale spectacles.
        brow = sat((y - 1) / 18) * sat((z + 31) / 32)
        m = (
            g((k - 4 - 0.14 * y) / 3.2)
            + 0.84 * g((k - 14 - 0.24 * y) / 4.3)
            + 0.58 * g((k - 25 - 0.31 * y) / 3)
        )
        l -= 0.37 * m * brow
        l -= 0.28 * g((k - 1 - 0.56 * abs(y - 21)) / 2.7) * g((y - 21) / 16) * front
        l -= 0.18 * g((k - 12 + 0.29 * (y - 19)) / 2.1) * g((y - 16) / 8) * front
        l -= 0.21 * g((k - 4 - 0.11 * y) / 2.4) * sat(y / 9) * front
        l += 0.14 * g((k - 9 - 0.12 * y) / 4) * brow
        l -= 0.38 * g((y - 2 - 0.36 * (a - 35) + j) / 2.6) * sat((a - 31) / 8) * front
        l -= 0.32 * g((y + 11 - 0.14 * (a - 32) + j) / 3.3) * sat((a - 33) / 13) * front
        l -= 0.34 * g((y + 26 - 0.28 * (a - 29) + j) / 4.2) * sat((a - 22) / 16) * front
        l -= (0.33 + 0.2 * sat(y / 4)) * g((r - 11) / 2.0) * front
        l -= 0.25 * g((k - 14 - 0.4 * y) / 2.4) * g((y + 7) / 10) * front
        white += 0.46 * g((r - 15) / 3) * front
        white += (
            sat((-y - 8 + 0.9 * j) / 15) * sat((32 - a + j) / 12) * sat((z - 33) / 21)
        )
        white += 0.65 * sat((z - 53) / 12) * g((y + 11) / 11) * g(a / 11)
        l -= 0.77 * g((y + 29) / 6.7) * g(a / 1.12) * front
        l -= 0.64 * g((y + 37.7 - 5 * g(a / 4)) / 1.56) * sat((z - 54) / 9)
        for i in range(4):
            l -= (
                0.43
                * g((y + 23 + i * 3.25 + 0.1 * (a - 10)) / 1.02)
                * g((a - 15) / 7)
                * sat((z - 60) / 8)
            )
        l -= 0.22 * g((y + 43) / 8) * sat((a - 17) / 12)
        u = 0.866 * (a - 46) - 0.5 * (y - 40)
        f = z + 0.24 * u
        pinna = sat((0.5 * (a - 46) + 0.866 * (y - 40) + 6) / 9) * sat(
            (26 - abs(u)) / 7
        )
        l = l * (1 - pinna) - pinna * (
            0.1 + 0.26 * g((f - 24) / 4) + 0.3 * sat((f - 34) / 6)
        )
        white += 0.18 * pinna * g((u + 9) / 5)
    elif kind == "mantle":
        fore = sat((z - 26) / 28)
        leg = sat((a - 12) / 15) * fore * sat((194 - y) / 36)
        stripes = y + 0.22 * a + 0.12 * z + 2.4 * np.sin(a * 0.18 + y * 0.09) + 1.2 * j
        l -= 0.43 * g(np.sin(stripes * 0.155) / 0.51) * leg * sat((y - 25) / 49)
        bib = sat((z - 59) / 33) * g(a / 60)
        l -= (
            0.38
            * g(
                np.sin(
                    (y - 0.33 * a + 1.5 * j + 0.05 * z + 3 * np.cos(0.15 * a)) * 0.134
                )
                / 0.51
            )
            * sat((y - 163) / 40)
            * fore
        )
        phase = (
            0.084 * z
            + 0.024 * y
            + 0.68 * np.sin(0.054 * y + 0.019 * z)
            + 0.27 * np.cos(0.069 * z + 0.107 * y)
            + 0.105 * j
        )
        l -= (
            (0.21 + 0.09 * np.sin(0.08 * y + 0.051 * z))
            * g(np.sin(phase) / (0.46 + 0.09 * np.sin(z * 0.09)))
            * (1 - fore)
            * sat((y - 14) / 50)
        )
        l -= (
            0.12 * g(np.sin(phase * 1.94 + 0.5) / 0.43) * (1 - fore) * g((y - 116) / 65)
        )
        l -= 0.19 * g(a / 25) * (1 - fore)
        white += 0.86 * bib + 0.63 * sat((42 - y + j) / 25) + 0.38 * fore * g(a / 17)
        l -= 0.34 * g((y - 246 + 0.24 * a) / 6) * fore
    elif kind == "plume":
        l -= 0.47 * g(
            np.cos((z + 0.23 * x + 1.2 * j + 2.2 * np.sin(0.17 * y)) * 0.104) / 0.67
        )
        l -= 0.47 * sat((140 - x) / 33) * sat((z - 54) / 24)
    base = mix(np.array([138.0, 135, 131]), [226, 218, 204], sat(white))
    return base * np.maximum(0.18, 1 + l)[:, None]
