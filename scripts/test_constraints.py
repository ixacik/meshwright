"""Small point-system tests for assembly layout and linkage diagnosis."""
import math
from pathlib import Path
import sys
import unittest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "python"))
from meshwright.constraints import solve

BARS = [
    dict(name="pivot", a="A", pin=[0, 0]),
    dict(name="support", a="D", pin=[3, 0]),
    dict(name="base", a="A", b="D", distance=3),
    dict(name="rocker", a="A", b="B", distance=2),
    dict(name="coupler", a="B", b="C", distance=2),
    dict(name="arm", a="C", b="D", distance=2),
]


def start(sign=1):
    return dict(A=[0, 0], B=[.1, sign*1.7], C=[2.6, sign*2.15], D=[3, 0])


class Layout(unittest.TestCase):
    def test_four_bar(self):
        for sign in (-1, 1):
            result = solve(start(sign), BARS)
            self.assertTrue(result["ok"], result)
            self.assertEqual(result["local_dof"], 1)
            self.assertLessEqual(result["max_error"], 1e-7)
            p = result["points"]
            self.assertGreater(sign*p["B"][1], 0)
            for c in BARS[2:]:
                self.assertAlmostEqual(math.dist(p[c["a"]], p[c["b"]]), c["distance"], delta=1e-7)
        locked = solve(start(), BARS + [dict(name="lock", a="B", pin=[.4, None])])
        self.assertTrue(locked["ok"])
        self.assertEqual(locked["local_dof"], 0)

    def test_conflict(self):
        result = solve(start(), BARS + [dict(name="lock", a="B", pin=[3, None])])
        self.assertFalse(result["ok"])
        self.assertIsNone(result["local_dof"])
        self.assertEqual(set(result["conflict_candidates"]), {"pivot", "rocker", "lock"})
        self.assertGreater(result["max_error"], .3)

    def test_mixed_3d_offsets_and_coincidence(self):
        result = solve(dict(x=[0,0,0], y=[0,0,0], z=[1,1,1]), [
            dict(name="x", a="x", pin=[0,0,0]),
            dict(name="slide", a="x", b="y", offset=[None,0,0]),
            dict(name="reach", a="x", b="y", distance=.25),
            dict(name="pair", a="y", b="z", distance=0),
        ])
        self.assertTrue(result["ok"])
        self.assertEqual(result["local_dof"], 0)
        self.assertLess(math.dist(result["points"]["z"], [.25,0,0]), 1e-6)

    def test_priority_and_invalid_constraints(self):
        result = solve(dict(x=[0,0]), [dict(name="a", a="x", pin=[0,0], weight=10),
                                       dict(name="b", a="x", pin=[1,0])])
        self.assertFalse(result["ok"])
        self.assertAlmostEqual(result["points"]["x"][0], 1/11)
        for c in [BARS+[BARS[0]], [dict(name="bad", a="Z", pin=[0,0])],
                  [dict(name="bad", a="B", pin=[None, None])],
                  [dict(name="bad", a="A", b="B", distance=float("nan"))]]:
            with self.assertRaises(ValueError):
                solve(start(), c)


if __name__ == "__main__":
    unittest.main()
