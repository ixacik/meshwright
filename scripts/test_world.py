"""Run python3 -B scripts/test_world.py after cargo build --release --locked."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "python"))
from meshwright.world import Cache, World

ENGINE = ROOT / "target/release/meshwright"


def part(name, x, cost=10):
    return {"id": name, "bounds": [[x, 0, 0], [x+1, 1, 1]], "triangles": cost}


class Regions(unittest.TestCase):
    def test_distance_order_boundary_and_replacement(self):
        w = World()
        w.add_inspect("far", {"parts": [part(str(i), -i) for i in range(1000)]},
                      offset=(10, 0, 0))
        near = w.nearby((0, 0, 0), 1)
        self.assertEqual([(d, u.part) for d, u in near],
                         [(0, "10"), (0, "11"), (1, "12"), (1, "9")])
        self.assertFalse(w.nearby((0, 2, 2), 1))
        w.add_inspect("far", {"parts": [part("a", 9)]})
        self.assertFalse(w.nearby((0, 0, 0), 1))
        w.remove("far")
        self.assertFalse(w.nearby((0, 0, 0), 1000))

    def test_sparse_levels_and_budget(self):
        w = World()
        w.add_inspect("test", {"parts": [part("a", 1, 100), part("b", 20, 70)]},
                      {"parts": [part("a", 1, 40)]},
                      {"parts": [part("a", 1, 15), part("b", 20, 9)]})
        p = w.plan((0, 0, 0), 25, 200)
        self.assertEqual([r.level.lod for r in p.selected], [0, 2])
        self.assertEqual(p.triangles, 109)
        p = w.plan((0, 0, 0), 25, 48)
        self.assertEqual([r.level.lod for r in p.selected], [1])
        self.assertEqual(p.skipped, (("test", "b"),))
        self.assertEqual(w.plan((0, 0, 0), 25, 9).selected[0].unit.part, "b")
        self.assertFalse(w.plan((0, 0, 0), 25, 0).selected)

    def test_progressive_and_changed_metadata(self):
        w = World()
        records = {"parts": [part("a", 1), part("b", 5), part("c", 30)]}
        calls = []
        c = Cache(lambda request: calls.append(request.key))
        w.add_inspect("x", records)
        p = w.plan((0, 0, 0), 8, 30)
        self.assertFalse(calls)
        a,b = ("x", "a"), ("x", "b")
        d = c.update(p, max_loads=1)
        self.assertEqual((d.enter, d.pending, d.triangles), ((a,), (b,), 10))
        d = c.update(p, max_loads=1)
        self.assertEqual((d.enter, d.stay, d.triangles), ((b,), (a,), 20))
        records["parts"][0]["material"] = "new"
        w.add_inspect("x", records)
        d = c.update(w.plan((0, 0, 0), 8, 30))
        self.assertEqual((d.changed, d.stay), ((a,), (b,)))
        self.assertEqual(calls, [a,b,a])
        c.update(w.plan((0, 0, 0), 8, 30), max_loads=0)
        self.assertEqual(calls, [a,b,a])
        d = c.update(w.plan((0, 0, 0), 1, 30))
        self.assertEqual(d.leave, (b,))
        self.assertRaises(KeyError, c.__getitem__, b)
        w.add_inspect("x", records, version="new-geometry")
        self.assertEqual(c.update(w.plan((0, 0, 0), 1, 30)).changed, (a,))

    def test_loader_failure_does_not_commit_partial_state(self):
        def loader(r):
            if r.unit.part == "b":
                raise OSError("missing resource")
            return r.level.lod

        w = World()
        w.add_inspect("q", {"parts": [part("a", 0),part("b", 3)]})
        c = Cache(loader)
        c.update(w.plan((0, 0, 0), 1, 25))
        with self.assertRaises(OSError):
            c.update(w.plan((4, 0, 0), 1, 25))
        self.assertEqual(c["q", "a"], 0)

    def test_invalid_input_and_unknown_units(self):
        w = World()
        p = part("a", 1)
        for parts in ([p,p], [part("b", float("nan"))], [part("b", 0, -5)],
                      [dict(p,bounds=[[2,0,0],[1,1,1]])]):
            with self.assertRaises(ValueError):
                w.add_inspect("bad", {"parts": parts})
        w.add_inspect("ok", {"parts":[p]})
        for bands in ((1,1), (2,1), (-1,), (float("inf"),)):
            with self.assertRaises(ValueError):
                w.plan((0, 0, 0), 20, 100, bands=bands)
        with self.assertRaises(ValueError):
            Cache().update(w.plan((0, 0, 0), 20, 100))

    def test_real_compiler_glbs_and_inspect(self):
        with tempfile.TemporaryDirectory() as tmp:
            file = Path(tmp) / "demo.mesh"
            file.write_text("asset Demo:\n    m = material()\n    pad = cylinder(.3,.2).material(m)\n")
            folder = Path(tmp) / "out"
            subprocess.run([ENGINE, "build", file, folder, "--all-lods"], cwd=tmp,
                           check=True, stdout=subprocess.PIPE)
            report = json.loads(subprocess.check_output([ENGINE, "inspect", file, "--part", "pad"], cwd=tmp))
            w = World()
            w.add_build("test", folder)
            cache = Cache()
            p = w.plan((0, 0, 0), 1, 1000000)
            cache.update(p)
            self.assertEqual(cache["test", None], (folder/"model.glb").read_bytes())
            far = w.plan((0, 30, 0), 100, 1000000, bands=(1, 10))
            self.assertEqual(cache.update(far).changed,(("test",None),))
            self.assertEqual(cache["test",None], (folder/"lod2.glb").read_bytes())
            w.add_inspect("parts", report)
            self.assertEqual(len(w.nearby((0, 0, 0), 0)), 2)


if __name__ == "__main__":
    unittest.main()
