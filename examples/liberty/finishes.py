"""Generate seamless, physically sized Liberty enamel, verdigris and stone maps.
No photographs or sampled geometry. Textures are built in linear data channels
and sRGB albedo with a shared deterministic seed.
"""

from pathlib import Path
import numpy as np
from PIL import Image
from scipy.ndimage import map_coordinates

base = Path(__file__).parent
rng = np.random.default_rng(1886)


def surface(name, N, tile, color, stone=False, metal=False):
    v, u = np.indices((N, N), dtype=np.float32) / N

    def noise(x, y=None):
        k = rng.normal(size=(y or x, x)).astype("f4")
        return map_coordinates(k, [v * len(k), u * x], mode="grid-wrap", order=3)

    broad = noise(5) + 0.6 * noise(13) + 0.29 * noise(25) + 0.2 * noise(51)
    med = noise(42) + 0.45 * noise(98) + 0.24 * noise(195)
    fine = rng.normal(size=u.shape).astype("f4")
    runs = noise(121, 8) + 0.81 * noise(288, 14) + 0.49 * noise(639, 23)
    variation = broad * 0.31 + 0.29 * med + 0.22 * noise(320) + fine * 0.18

    def save(k, a):
        Image.fromarray(np.uint8(np.clip(a, 0, 255))).save(
            base / (name + "_" + k + ".png"), compress_level=3
        )

    if stone:
        minerals = 0.47 * noise(486) + 0.54 * fine
        stains = np.clip(-broad * 0.56 - 0.4 + 0.16 * runs, 0, 1.3)
        tone = variation * 19 + minerals * 19 - 17 * stains + runs * 2.7
        relief = med * 0.57 + minerals * 0.52 + 0.38 * broad
        ao = 246 + np.minimum(0, minerals) * 21
        rough = 205 + variation * 16
        metall = u * 0
        rgb = (
            np.array(color)
            + tone[:, :, None]
            + stains[:, :, None] * [-9, -3, 0]
            + noise(25)[:, :, None] * [4, 1, -1]
        )
    else:
        # Seams in the hammered sheets, interrupted vertical joints and staggered
        # fasteners. Dark oxide gathers in the sheltered sides of joints.
        bands = np.floor(v * 4)
        width = (u * 3 + 0.367 * bands) % 1
        dx = np.minimum(width, 1 - width) * tile / 3
        dz = np.abs((v * 4 + 0.5) % 1 - 0.5) * tile / 4
        dy = np.minimum(dx, dz)
        seam = np.exp(-((dy / 0.010) ** 2))
        lip = np.exp(-(((dy - 0.016) / 0.009) ** 2))
        drip = np.maximum(0, runs * 0.61 + broad * 0.44 - 0.39)
        rain = np.exp(-dy / 0.088)
        rivet = np.exp(
            -(((dz - 0.043) / 0.012) ** 2) - ((((u * 72 + 0.5) % 1 - 0.5) * tile / 72) / 0.011) ** 2
        )
        ox = np.clip(0.37 * med + 0.58 * broad - 0.68 + drip * 0.4, -0.23, 1.17)
        islands = np.clip(med * 0.61 + variation * 0.78 - 0.93, 0, 1)
        tone = variation * 11 - 13 * drip - 8 * rain + lip * 6 - seam * 13 + 6 * rivet + fine * 3
        relief = (
            0.38 * med
            + 0.51 * noise(14)
            + 0.17 * noise(221)
            + 0.14 * fine
            + 1.15 * lip
            - 2.1 * seam
            + 2 * rivet
        )
        ao = 249 - 23 * seam - 10 * rain - 9 * islands
        rough = 176 + variation * 16 + 12 * drip + 12 * rain
        metall = 32 - variation * 11 + islands * 16
        rgb = (
            np.array(color)
            + tone[:, :, None]
            + ox[:, :, None] * [-14, -9, -5]
            + islands[:, :, None] * [11, -4, -7]
            + noise(23, 6)[:, :, None] * [3, 3, 1]
        )
    save("color", rgb)
    save("orm", np.stack([ao, rough, metall], axis=-1))
    du, dv = [np.roll(relief, -1, i) - np.roll(relief, 1, i) for i in [1, 0]]
    strength = 0.227 if stone else 0.119
    normals = np.stack([-du * strength, dv * strength, np.ones_like(u)], axis=-1)
    save("normal", 127.5 + 127.5 * normals / np.linalg.norm(normals, axis=-1, keepdims=True))


surface("liberty", 2048, 12, (125, 182, 173))
surface("rock", 1024, 3.54, (161, 145, 131), True)
