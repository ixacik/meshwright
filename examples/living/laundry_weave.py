"""Generate two repeating cotton weave tiles. Requires NumPy and Pillow."""
from pathlib import Path

import numpy as np
from PIL import Image

root = Path(__file__).parent
rng = np.random.default_rng(128)
size = 512
y, x = np.indices((size, size))
noise = rng.standard_normal((size, size))
warp = rng.standard_normal((1, size))
weft = rng.standard_normal((size, 1))


def save(name, value):
    Image.fromarray(value.clip(0, 255).astype(np.uint8)).save(root / (name + ".png"))


# Raised floats along each cell edge with alternating warp and weft highlights.
u = x + .5 * np.sin(y * np.pi / 32) + .21 * weft
v = y + .6 * np.sin(x * np.pi / 64) + .18 * warp
a, b = [(.5 + .5 * np.cos(q * np.pi / 16)) for q in (u, v)]
rim = np.maximum(a, b)
yarn = np.cos(u * np.pi / 2) * b + np.cos(v * np.pi / 2) * a
save("waffle", 189 + 35 * rim + 23 * rim**8 + 14 * yarn + 6 * noise + 3 * (warp + weft))

# Three warp yarns lifted for every weft yarn. Stagger one pick per row.
rib = np.cos((u - v) * np.pi / 4)
bleach = rng.standard_normal((1, size // 4)).repeat(4, axis=1)
save("twill", 183 + 39 * rib + 14 * np.sin(np.pi * u) + 10 * bleach +
     9 * warp + 5 * weft + 13 * noise)
