"""Run python3 -B scripts/test_fields.py from the checkout."""
from itertools import combinations
from math import cos, dist, hypot, sin, tau
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "python"))
from meshwright import Asset, mm
from meshwright.fields import scatter, catenary


class Populations(unittest.TestCase):
    def test_scale_mask_repeatability_and_seam(self):
        def surface(u, v):
            return cos(u*tau), v, sin(u*tau)

        def sample(n):
            return scatter(surface, n, .065, scale=(.65, 1.4),
                           mask=lambda s: s.normal[0] < -.25, seed=35)

        sites = sample(70)
        self.assertEqual(len(sites), 70)
        self.assertEqual(sites[:20], sample(20))
        self.assertTrue(any(s.u < .05 for s in sites))
        self.assertTrue(any(s.u > .95 for s in sites))
        for site in sites:
            self.assertAlmostEqual(hypot(*site.normal), 1)
            self.assertLess(site.normal[0], -.25)
            self.assertTrue(.65 <= site.scale <= 1.4)
        for a, b in combinations(sites, 2):
            self.assertGreaterEqual(dist(a.position, b.position), .065 * (a.scale + b.scale))

    def test_area_weights(self):
        def stretch(u, v):
            return u**3, 0., -v

        def mean_x(grid):
            sites = scatter(stretch, 800, .0001, area_grid=grid)
            return sum(s.position[0] for s in sites) / len(sites)

        self.assertAlmostEqual(mean_x(0), .25, delta=.04)
        self.assertAlmostEqual(mean_x(24), .5, delta=.04)

    def test_bounds(self):
        def surface(u, v):
            return (u, 0, v)
        self.assertEqual(len(scatter(surface, 100, 1, attempts=1)), 1)
        self.assertEqual(scatter(surface, 10, .1, mask=lambda s: 0), [])
        self.assertEqual(scatter(lambda u,v: (0,0,0), 5, .1), [])
        for kw in [{"mask": lambda s: 1.01}, {"scale": (2,1)}, {"attempts": -1}]:
            with self.assertRaises(ValueError):
                scatter(surface, 2, .1, **kw)

    def test_arc(self):
        a, b = (0,0,0), (1,.4,1)
        points = catenary(a, b, 1.8, segments=512)
        self.assertEqual((a,b), (points[0],points[-1]))
        self.assertLess(points[256][1], -.1)
        self.assertAlmostEqual(sum(dist(x,y) for x,y in zip(points,points[1:])), 1.8, places=5)
        for x,y in zip(reversed(points),catenary(b,a,1.8,segments=512)):
            self.assertLess(dist(x,y),1e-12)
        self.assertEqual(catenary(a,(0,1,0),1,segments=2)[1], (0,.5,0))
        self.assertLess(catenary(a,(0,1,0),1.2,up=(0,0,1))[16][2],0)
        with self.assertRaises(ValueError):
            catenary(a,b,1)
        with self.assertRaises(ValueError):
            catenary(a,(0,1,0),2)

    def test_native_attachments_and_sweep(self):
        def skin(u, v):
            return [u*.12, v*u*.01, -v*.12]
        model = Asset("Study")
        paint = model.material("paint")
        fn = model.function(skin)
        panel = model.patch("panel", fn.grid(8,8), [0,-.002,0]).material(paint)
        for i, site in enumerate(scatter(skin,5,.004)):
            site.attach(model.cylinder(f"peg{i}",.002,.01),panel).material(paint)
        arc = catenary([0,.1,0],[.2,.12,0],.22)
        model.sweep("lead", arc, mm, bend=2*mm).material(paint)
        self.assertEqual(model.source().count(".attach(panel.surface("), 5)
        self.assertEqual(model.check(strict=True,summary=True)["instances"], 7)


if __name__ == "__main__":
    unittest.main()
