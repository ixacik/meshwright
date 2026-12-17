"""Generate tangent normals, roughness and paper transmission for the media wall.

Run with Python, NumPy, SciPy and Pillow. All fields are periodic. Heights and
sample spacing are in mm. Roughness is multiplied by the factor in the mesh.
"""
from pathlib import Path

import numpy as np
from PIL import Image
from scipy.ndimage import gaussian_filter

ROOT = Path(__file__).parent


def noise(seed, shape):
    rng = np.random.default_rng(seed)

    def field(sigma):
        raw = rng.standard_normal(shape, dtype=np.float32)
        f = gaussian_filter(raw, sigma, mode="wrap")
        return (f - f.mean()) / f.std()

    return field


def save(name, value):
    Image.fromarray(np.uint8(np.rint(value.clip(0, 1) * 255))).save(ROOT / (name + ".png"))


def finish(name, size, height, roughness):
    dx, dy = np.array(size) / height.shape[::-1]
    u = (np.roll(height, 1, 1) - np.roll(height, -1, 1)) / (2 * dx)
    v = (np.roll(height, -1, 0) - np.roll(height, 1, 0)) / (2 * dy)
    normal = np.stack((u, v, np.ones_like(u)), axis=-1)
    normal /= np.linalg.norm(normal, axis=-1, keepdims=True)
    save(name + "_n", .5 + .5 * normal)
    save(name + "_r", roughness)


def molded():
    # One wrap. Keep the printed shell's original UVs and ink placement.
    f = noise(319, (448, 2048))
    stipple = np.tanh(f(.62))
    satin = f(2.2)
    flow = f((12, 36))
    finish("molded", (754, 157), .029 * stipple + .012 * satin + .021 * flow,
           .79 + .065 * stipple + .043 * satin + .044 * flow + .025 * f(7))


def lacquer():
    # Shallow orange peel under a wiped, glossy top coat.
    f = noise(127, (768, 768))
    peel = f(1.7)
    ripple = f(10)
    wipe = f((2, 46))
    finish("lacquer", (360, 360), .006 * peel + .022 * ripple + .003 * wipe,
           .79 + .056 * peel + .074 * wipe + .069 * f(28))


def painted():
    # Long vertical brush tracks on the panel faces, with pooled paint
    # softening the deeper furrows. Each panel spans one tile.
    f = noise(628, (1536, 256))
    tracks = f((26, .92))
    furrows = np.maximum(0, tracks - 1.15)
    roll = f(1.3)
    finish("satin_paint", (157, 940), .035 * tracks + .03 * furrows + .023 * roll,
           .81 + .055 * tracks + .055 * roll + .038 * f((35, 7)))

    # Tile horizontally only so the corner of the cutaway mask never
    # crosses the front face. The full height spans the upper TV wall.
    f = noise(619, (2048, 512))
    fleck = f(.68)
    stipple = f(1.65)
    pores = np.maximum(0, -fleck - 1.45)
    finish("roller", (446, 1796), .068 * fleck + .066 * stipple - .092 * pores + .11 * f(6),
           .90 + .052 * stipple + .04 * fleck)


def paper():
    # Nonuniform pulp density, with occasional long translucent fibres.
    f = noise(817, (512, 512))
    save("rice_paper", .88 + .054 * f(13) + .053 * f(2) + .061 * f((.8, 8)) + .045 * f(.5))


if __name__ == "__main__":
    molded()
    lacquer()
    painted()
    paper()
