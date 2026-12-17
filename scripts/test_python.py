"""Run from the checkout with python3 -B scripts/test_python.py."""
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "python"))
from meshwright import Asset, MeshError, expr, mm


class Bindings(unittest.TestCase):
    def test_solve_without_writes(self):
        model = Asset("Solve")
        width = model.let("width", 25*mm)
        paint = model.material("paint")
        body = model.box("body", width, 2*mm, 12*mm).material(paint)
        with tempfile.TemporaryDirectory() as folder:
            path = model.save(Path(folder) / "assembly.mesh")
            with model.session() as q:
                report = q.solve({
                    "controls": [{"name": width, "min": 10*mm, "max": 50*mm}],
                    "goals": [{"from": body.left, "to": body.right, "measure": "distance",
                               "target": 36, "tolerance": 0.1}],
                })
                self.assertTrue(report["ok"])
                self.assertAlmostEqual(report["controls"][0]["value"], 36*mm, places=5)
                self.assertEqual(path.read_text(), model.source())
                self.assertEqual(q.revision, 1)
                self.assertIn("priorities", q.critique(folder, part=body, closeups=False))
                with self.assertRaises(ValueError):
                    model.update(width=40*mm, missing=1)
                self.assertEqual(path.read_text(), model.source())
                model.update(**{c["name"]: c["value"] for c in report["controls"]})
                model.save(path)
                self.assertEqual(q.reload()["changed_count"], 1)
                low, high = q.inspect(body)["parts"][0]["bounds"]
                self.assertAlmostEqual(high[0]-low[0], 36*mm, places=5)

    def test_native_sampling_and_session(self):
        model = Asset("BodyPanel", capture_source=True)
        paint = model.material("paint")
        depth = model.let("crown", 8*mm)

        @model.function
        def skin(u, v):
            return [(2*u-1)*180*mm, 4*depth*u*(1-u), -500*mm*v]

        panel = model.patch("panel1", skin.fair_grid(2, 2, 0.1*mm, 3), [0, -2*mm, 0]).material(paint)

        @model.component
        def stud(local, r):
            shank = local.cylinder("shank", r, 8*mm).material(paint)
            local.cylinder("head", 2*r, 2*mm).attach(shank.top).material(paint)

        stud("bolt", mm)
        self.assertIn("fair_grid(skin,2,2,0.0001,3)", model.source())
        self.assertLess(len(model.source()), 1600)
        with self.assertRaises(RuntimeError):
            model.session()
        with tempfile.TemporaryDirectory() as folder:
            path = model.save(Path(folder) / "panel.mesh")
            with model.session() as q:
                self.assertEqual(q.initial["instances"], 3)
                self.assertEqual(q.revision, 1)
                info, group = q.batch({"op": "inspect", "part": panel},
                                      {"op": "inspect", "group": "bolt"})
                part = info["parts"][0]
                self.assertAlmostEqual(part["bounds"][1][1], 8*mm)
                self.assertIn("test_python.py:", part["source"])
                self.assertEqual(group["instances"], 2)
                self.assertTrue(all("test_python.py:" in p["source"] for p in group["parts"]))
                self.assertEqual(q.explain(panel)["source"], part["source"])
                self.assertIn("top", q.understand(panel)["anchors"])
                self.assertEqual(len(q.neighbors(panel, limit=1)["neighbors"]), 1)
                self.assertEqual(len(q.space(panel, axis=[0, 1, 0])["rays"]), 1)
                result = q.influence(panel, [{"name": "crown", "step": mm}], anchor="top")
                self.assertEqual(len(result["effects"]), 1)
                path.write_text("invalid edit")
                with self.assertRaises(MeshError):
                    q.reload()
                self.assertEqual(q.inspect(panel)["revision"], 1)
                panel.offset(y=mm)
                model.save(path)
                change = q.reload(compact=False)
                self.assertEqual(change["revision"], 2)
                self.assertEqual(change["changed"], ["panel1"])
                self.assertEqual(change["reused"], 2)
                with self.assertRaisesRegex(MeshError, "stale revision"):
                    q.request("inspect", revision=1)
            with self.assertRaises(RuntimeError):
                q.reload()

    def test_function_capture(self):
        model = Asset("Samples")
        paint = model.material("paint")

        @model.function
        def skin(u, v):
            return [u, abs(u-0.5)**2, -v]

        @model.function
        def rim(t):
            return [expr("cos", t), expr("sin", t)]

        model.panel("sheet", skin.grid(12, 4), [0, -mm, 0]).material(paint)
        model.extrude("collar", rim.sample(0, 360, 20, closed=True), mm).material(paint)
        self.assertEqual(model.check()["instances"], 2)
        self.assertIn("grid_sample(skin", model.source())
        def default(x=1):
            return x

        with self.assertRaises(TypeError):
            model.function(default)
        with self.assertRaises(TypeError):
            bool(skin(0, 1))

    def test_documented_example(self):
        source = (ROOT / "docs" / "python.md").read_text()
        example = source.split("```python\n")[1].split("```")[0]
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / "examples").mkdir()
            env = dict(os.environ, PYTHONPATH=str(ROOT / "python"))
            subprocess.run([sys.executable, "-B", "-c", example], cwd=root,
                           env=env, check=True, stdout=subprocess.PIPE)
            self.assertTrue((root / "out" / "Panel" / "keys.png").is_file())

    def test_build(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            model = Asset("Panel", segments=32)
            alloy = model.material("alloy", "#AEAEAE", 0.32, 0.7)
            outline = expr("rounded_rect", 60*mm, 20*mm, 4*mm)
            body = model.plate("body", outline, 2*mm).material(alloy)
            for i in range(3):
                model.cylinder(f"button{i}", 4*mm, mm).attach(body.top).offset(x=(i-1)*15*mm).material(alloy)
            model.constraint(body.bottom, body.top, distance=2*mm)
            self.assertEqual(model.check()["instances"], 4)
            self.assertIn("rounded_rect(0.06,0.02,0.004)", model.source())
            self.assertIn(".attach(body.top)", model.source())
            source = model.save(root / "panel.mesh")
            self.assertEqual(source.read_text(), model.source())
            self.assertAlmostEqual(model.inspect(body.top)["position"][1], 0.002)
            model.render(root / "sample.png", width=128, part=body, lod=1)
            self.assertTrue((root / "sample.png").read_bytes().startswith(b"\x89PNG"))
            self.assertEqual(model.build(root / "out")["lods"], [])
            self.assertFalse((root / "out" / "lod1.glb").exists())
            self.assertEqual(len(model.build(root / "out", all_lods=True)["lods"]), 2)
            for name in ["model.glb", "lod1.glb", "lod2.glb"]:
                self.assertEqual((root / "out" / name).read_bytes()[:4], b"glTF")
            source.write_text("external edit")
            with self.assertRaises(RuntimeError):
                model.check()
            self.assertEqual(source.read_text(), "external edit")

    def test_include_locations(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / "lib.mesh").write_text('finish = material("#D2D1D0",0.31)\ncomponent stud(r) = cylinder(r,1mm).material(finish)\n')
            model = Asset("Pattern")
            model.include("lib.mesh")
            model.part("stud","pin",mm).array(4,[4*mm,0,0])
            model.save(root / "pattern.mesh")
            self.assertEqual(model.check()["instances"], 4)

    def test_fit_and_studio(self):
        model = Asset("Panel")
        alloy = model.material("alloy", "#AEAEAE", 0.32, 0.7)
        pocket = [[0, 0], [20*mm, 12*mm, 0], mm, 0]
        body = model.plate("body", [60*mm, 20*mm, 2*mm], 2*mm, [pocket]).material(alloy)
        model.box("pad", 20*mm, mm, 10*mm).material(alloy).offset(y=mm).fit_in(body, 0, gap=mm)
        self.assertFalse(model.audit()["ok"])
        with self.assertRaises(MeshError) as err:
            model.check(strict=True)
        self.assertEqual(err.exception.report["audit"]["failed_fits"], 1)
        with tempfile.TemporaryDirectory() as folder:
            out = Path(folder)
            with self.assertRaises(MeshError) as err:
                model.build(out, strict=True, texture_lod=True, summary=True)
            self.assertEqual(len(err.exception.report["failed_fits"]), 3)
            model.studio(out / "photo.png", width=128, samples=1, angle=(31, 16))
            self.assertTrue((out / "photo.png").is_file())
            self.assertTrue(Path(model.review(out)["sheet"]).is_file())

    def test_validation(self):
        with self.assertRaises(ValueError):
            Asset("A:\n    x = 2")
        m = Asset("Invalid")
        with self.assertRaises(ValueError):
            m.let("width", float("nan"))
        m.let("width", 1e-7)
        self.assertIn("0.0000001", m.source())
        with self.assertRaises(ValueError):
            m.let("width", 2)
        m.box("body", 1, -2, 1).material(m.material("alloy", "#BABABA", 0.4))
        with self.assertRaises(MeshError) as err:
            m.check()
        self.assertIn("error", err.exception.report)

    def test_text_and_references(self):
        m = Asset("Badge")
        mat = m.material("plastic", "#202124", 0.5, size=[20*mm,20*mm], resolution=128)
        mat.mask("name", text='F1', font_size=4*mm, color="#FEFEFE")
        row = m.box("button", 20*mm, 2*mm, 20*mm).material(mat).radial(4, 50*mm)
        m.cylinder("lamp", mm, 0.1*mm).attach(row[2].top).material(mat)
        self.assertEqual(m.check()["instances"], 5)


if __name__ == "__main__":
    unittest.main()
