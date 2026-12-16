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
            self.assertEqual(len(model.build(root / "out")["lods"]), 2)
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
