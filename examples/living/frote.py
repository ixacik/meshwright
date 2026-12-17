"""Generate seamless white short-pile maps, 144 mm square. Requires NumPy, SciPy and Pillow."""
from pathlib import Path

import numpy as np
from PIL import Image
from scipy.ndimage import gaussian_filter, map_coordinates

root = Path(__file__).parent
rng = np.random.default_rng(413)
size = 1024
y, x = np.indices((size, size), dtype=np.float32)


def field(length, width=None):
    raw = rng.standard_normal(x.shape, dtype=np.float32)
    smoothed = gaussian_filter(raw, (length, width or length), mode="wrap")
    return smoothed / smoothed.std()


# A slow change of comb direction, then a short, kinked layer of fibres.
# The same displacements bend the clumps and the strands within them.
sweep = field(42)
u = x + 12 * sweep + 2.7 * field(10) + .62 * field(2)
v = y + 9 * field(35) + 2.2 * field(7)


def comb(length, width):
    return map_coordinates(field(length, width), (v, u), order=1, mode="grid-wrap")


tuft = comb(10, 4) + .55 * comb(4, 1.65)
strand = comb(2.4, .52)
tips = field(.45)
nap = np.tanh(.86 * tuft + .34 * strand)
# Broad, soft crowns, narrower channels between them, occasional pale tips.
height = 1.55 * nap + .56 * strand + .28 * tips + 1.2 * field(15)
gray = 235 + 5 * sweep + 9 * nap + 7 * strand + 6 * tips
Image.fromarray(np.uint8(gray.clip(0, 255))).save(root / "frote.png")


def slope(axis):
    return (np.roll(height, 1, axis) - np.roll(height, -1, axis)) * .5


normal = np.stack((slope(1) + .13 * sweep, -slope(0) + .16 * nap, np.ones_like(x)), axis=-1)
normal /= np.linalg.norm(normal, axis=-1, keepdims=True)
Image.fromarray(np.uint8(127.5 * (1 + normal) + .5)).save(root / "frote_n.png")
