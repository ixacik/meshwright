"""Background integration tests. Run python3 -B scripts/test_blender.py."""

import json
import os
from pathlib import Path
import queue
import shutil
import signal
import subprocess
import sys
import tempfile
import threading
import unittest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "python"))
from meshwright import MeshError
from meshwright.blender import _executable, export


class Cycles(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        try:
            cls.binary = _executable(None)
        except ValueError as exc:
            raise unittest.SkipTest(str(exc))

    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)
        self.model = self.root / "motor.mesh"
        self.finish = self.root / "materials" / "factory.mesh"
        self.finish.parent.mkdir()
        for item in (self.model, self.finish, self.finish.with_name("plate.png")):
            shutil.copyfile(ROOT / "examples" / item.relative_to(self.root), item)

    def blender(self, scene, code):
        proc = subprocess.run([self.binary, "-b", "--factory-startup", "--disable-autoexec",
                               scene, "--python-exit-code", "1", "--python-expr", code],
                              capture_output=True, text=True)
        self.assertEqual(proc.returncode, 0, proc.stdout + proc.stderr)

    def test_native_appearance(self):
        self.model.write_text("""asset Test:
    fn stripe(x,y,z) = 0.6 + 0.3*sin(5000*x)
    m = material().paint(stripe,0.6,0.2,rough=stripe)
        .strands(20000,4mm,flow=[1,-1,0],seed=7)
    swatch = ellipsoid([45mm,40mm,45mm]).material(m)
    studio silk(ground=[0.6,0.2,0.1],roughness=0.82,backdrop=false,floor_y=-2mm)
        .light([1,1,1],[1,1],90)
    shot front([0,40mm,300mm],[0,40mm,0],lens=60,width=256,height=160,f_stop=8,studio=silk)
        .fog([0,40mm,0],[.12,.11,.13],0.2,glow=0.1,emission=[1,0.3,0.1])
    shot back([0,40mm,-300mm],[0,40mm,0],lens=70,studio=silk,ground=false)
        .light([-1,1,-1],[1,1],40)
""")
        result = export(self.model, self.root, render=True, samples=1, shot="front", width=128)
        blend = Path(result["blend"])
        self.assertAlmostEqual(result["camera"]["lens_mm"], 60, places=3)
        count = result["strands"]["swatch"]
        self.assertTrue(18500 < count < 21500)
        self.blender(blend, f"""
import bpy
scene = bpy.context.scene
assert (scene.render.resolution_x, scene.render.resolution_y) == (128,80)
host = scene.objects["swatch"]
assert "_MW_ROUGH" in host.data.attributes
assert any(n.type == "ATTRIBUTE" and n.attribute_name == "_MW_ROUGH"
           for n in host.active_material.node_tree.nodes)
curves = [o for o in scene.objects if o.type == "CURVES"]
assert len(curves) == 1 and curves[0].parent == host
assert len(curves[0].data.curves) == {count}
assert len(curves[0].data.attributes["pigment"].data) == {count}
assert len([o for o in scene.objects if o.type == "LIGHT"]) == 1
floor = next(o for o in scene.objects if o.get("mw_floor"))
assert len(floor.data.polygons) == 1
assert abs(floor.location.z + 0.002) < 1e-6
bsdf = next(n for n in floor.active_material.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
assert abs(bsdf.inputs["Roughness"].default_value - 0.82) < 1e-6
assert abs(bsdf.inputs["Base Color"].default_value[0] - 0.6) < 1e-6
fog = next(o for o in scene.objects if o.get("mw_fog"))
assert abs(fog.location.z - 0.04) < 1e-6 and abs(fog.dimensions.y - 0.13) < 1e-6
volume = next(n for n in fog.active_material.node_tree.nodes if n.type == "PRINCIPLED_VOLUME")
assert abs(volume.inputs["Density"].default_value - 0.2) < 1e-6
assert abs(volume.inputs["Emission Strength"].default_value - 0.1) < 1e-6
""")
        result = export(self.model, update=blend, shot="back", groom_scale=0.1)
        self.assertAlmostEqual(result["camera"]["lens_mm"], 70, places=3)
        self.assertTrue(1700 < result["strands"]["swatch"] < 2300)
        self.blender(blend, """
import bpy
assert len([o for o in bpy.context.scene.objects if o.type == "CURVES"]) == 1
assert len([o for o in bpy.context.scene.objects if o.type == "LIGHT"]) == 2
assert not any(o.get("mw_floor") for o in bpy.context.scene.objects)
assert not any(o.get("mw_fog") for o in bpy.context.scene.objects)
""")
        with self.assertRaisesRegex(ValueError, "Available shots"):
            export(self.model, update=blend, shot="other")

    def test_viewport_camera(self):
        path = self.root / "motor.cycles.json"
        view = dict(position=[0, 0, 2], target=[0, 0, 0], up=[0, 1, 0],
                    viewport=dict(height=900, pan=[0.3, -0.25]), width=1200)
        blend = None
        for lens in [dict(projection="perspective", fov=45),
                     dict(projection="orthographic", span=1.5)]:
            path.write_text(json.dumps({**view, **lens}))
            result = export(self.model, None if blend else self.root, update=blend,
                            view=path, width=160, render=True, samples=1)
            blend = Path(result["blend"])
            self.blender(blend, """
import bpy
from mathutils import Vector
from bpy_extras.object_utils import world_to_camera_view
scene = bpy.context.scene
assert (scene.render.resolution_x, scene.render.resolution_y) == (160,120)
p = world_to_camera_view(scene, scene.camera, Vector((0,0,0)))
assert abs(p.x - 0.65) < 1e-5 and abs(p.y - 0.375) < 1e-5, p
""")
        view["viewport"]["pan"] = [True]
        path.write_text(json.dumps(view))
        with self.assertRaisesRegex(ValueError, "viewport pan"):
            export(self.model, update=blend, view=path)

    def test_roundtrip(self):
        result = export(self.model, self.root, render=True, samples=1, width=128, height=96)
        blend = Path(result["blend"])
        image = Path(result["png"])
        self.assertTrue(image.read_bytes().startswith(b"\x89PNG"))
        self.assertEqual(result["parts"], 113)
        self.assertGreater(result["packed_textures"], 0)
        self.assertIn(str(self.finish.resolve()), result["dependencies"])
        self.blender(blend, """
import bpy
scene = bpy.context.scene
body = bpy.data.objects["body"]
assert body["source"].startswith("motor.mesh:")
assert body["mw_id"] == "body"
assert bpy.data.objects["key"].parent.name == "shaft"
assert scene.render.engine == "CYCLES"
assert body.active_material.node_tree
body.active_material.name = "Hand painted"
body.active_material["custom"] = True
scene.camera.data.lens = 72
extra = bpy.data.objects.new("Detail added in Blender", None)
scene.collection.objects.link(extra)
extra.parent = body
bpy.ops.wm.save_as_mainfile(filepath=bpy.data.filepath)
""")
        self.model.write_text(self.model.read_text().replace("radius = 110mm", "radius = 106mm"))
        with self.assertRaises(ValueError):
            export(self.model, self.root)
        update = export(self.model, update=blend)
        self.assertGreater(update["reused_materials"], 0)
        self.blender(blend, """
import bpy
body = bpy.data.objects["body"]
assert body.active_material["custom"]
assert body.active_material.name == "Hand painted"
assert bpy.context.scene.camera.data.lens == 72
assert bpy.data.objects["Detail added in Blender"].parent == body
assert abs(body.dimensions.x - .212) < .001
assert len([o for o in bpy.data.objects if "mw_id" in o]) == 113
assert len([m for m in bpy.data.materials if m.users and "mw_material" in m]) == 6
""")
        saved = blend.read_bytes()
        with self.assertRaises(MeshError):
            export(ROOT / "examples" / "motor.mesh", update=blend)
        self.assertEqual(saved, blend.read_bytes())
        self.finish.write_text(self.finish.read_text().replace("#307783", "#cc4499"))
        update = export(self.model, update=blend)
        self.assertLess(update["reused_materials"], update["materials"])
        self.blender(blend, """
import bpy
assert not bpy.data.objects["body"].active_material.get("custom")
""")

    def test_photo(self):
        plan = self.root / "motor.photo.json"
        recipe = json.loads((ROOT / "docs" / plan.name).read_text())
        recipe["camera"]["subject"] = "bearing"
        recipe["camera"]["focus"] = "body"
        recipe["materials"]["brass"] = {"film_nm": 300, "film_ior": 1.4}
        plan.write_text(json.dumps(recipe))
        result = export(self.model, self.root, render=True, samples=1, width=128, height=96,
                        photo=plan)
        blend = Path(result["blend"])
        self.assertIn(str(plan.resolve()), result["dependencies"])
        self.assertEqual(result["camera"]["lens_mm"], 82)
        self.assertAlmostEqual(result["camera"]["f_stop"], 7.1, places=4)
        self.assertGreater(result["camera"]["focus_m"], 0)
        self.blender(blend, """
import bpy
from mathutils import Vector
scene = bpy.context.scene
cam = scene.camera
assert cam.data.dof.use_dof and cam.data.dof.aperture_blades == 7
assert len([o for o in scene.objects if o.type == "LIGHT"]) == 3
body = bpy.data.objects["body"]
def center(obj):
    return sum((obj.matrix_world @ Vector(p) for p in obj.bound_box), Vector()) / 8
forward = cam.matrix_world.to_quaternion() @ Vector((0,0,-1))
assert forward.dot((center(bpy.data.objects["bearing"])-cam.location).normalized()) > .99999
assert abs(forward.dot(center(body) - cam.location) - cam.data.dof.focus_distance) < 1e-5
bsdf = next(n for n in body.active_material.node_tree.nodes if n.type == 'BSDF_PRINCIPLED')
assert abs(bsdf.inputs['Coat Weight'].default_value - .65) < .001
bump = bsdf.inputs['Normal'].links[0].from_node
assert bump.type == "BUMP" and abs(bump.inputs["Distance"].default_value - .000008) < 1e-7
assert bump.inputs["Normal"].is_linked
rough = bsdf.inputs['Roughness'].links[0].from_node
assert rough.operation == "ADD" and rough.inputs[0].is_linked
""")
        same = export(self.model, update=blend)
        self.assertEqual(same["materials"], same["reused_materials"])
        recipe["materials"]["enamel"]["relief_um"] = 20
        plan.write_text(json.dumps(recipe))
        changed = export(self.model, update=blend, photo=plan)
        self.assertEqual(changed["materials"] - 1, changed["reused_materials"])
        original = blend.read_bytes()
        recipe["camera"]["focus"] = "missing_part"
        plan.write_text(json.dumps(recipe))
        with self.assertRaisesRegex(MeshError, "missing_part"):
            export(self.model, update=blend, photo=plan)
        self.assertEqual(original, blend.read_bytes())

    def test_shader_conflict_and_rename(self):
        blend = Path(export(self.model, self.root)["blend"])
        self.blender(blend, """
import bpy
obj = bpy.data.objects['key']
obj.active_material = obj.active_material.copy()
node = next(n for n in obj.active_material.node_tree.nodes if n.type == 'BSDF_PRINCIPLED')
node.inputs['IOR'].default_value = 1.777
obj.name = 'Saved part name'
bpy.ops.wm.save_as_mainfile(filepath=bpy.data.filepath)
""")
        # A geometry-only pass must keep the original shader baseline.
        self.model.write_text(self.model.read_text().replace("radius = 110mm", "radius = 106mm"))
        export(self.model, update=blend)
        plan = self.root / "change.json"
        plan.write_text(json.dumps({"materials": {"trim": {"coat": .5}}}))
        saved = blend.read_bytes()
        with self.assertRaisesRegex(MeshError, "shader conflicts on key"):
            export(self.model, update=blend, photo=plan)
        self.assertEqual(saved, blend.read_bytes())
        self.model.write_text(self.model.read_text().replace("key = box", "renamed_key = box"))
        with self.assertRaisesRegex(MeshError, "key .removed"):
            export(self.model, update=blend)
        self.assertEqual(saved, blend.read_bytes())
        export(self.model, update=blend, refresh_materials=True)
        self.blender(blend, """
import bpy
assert "key" not in bpy.data.objects
assert bpy.data.objects["renamed_key"]["mw_id"] == "renamed_key"
""")

    def test_anchored_grain(self):
        path = self.root / "grain.json"
        path.write_text(json.dumps({"materials": {"enamel": {
            "grain_mm": 1.25, "grain_axis": [0, 1, 0], "grain_aspect": 16,
            "grain_origin_mm": [40, 50, 60], "relief_um": 12, "roughness_variation": .1}}}))
        result = export(self.model, self.root, render=True, samples=1, width=128, height=96,
                        photo=path)
        blend = Path(result["blend"])
        probe = """
import bpy
from mathutils import Quaternion, Vector
nodes = bpy.data.objects['body'].active_material.node_tree.nodes
noise = next(n for n in nodes if n.type == 'TEX_NOISE' and n.label == 'Meshwright surface')
assert noise.inputs['Scale'].default_value == 800
stretch = noise.inputs['Vector'].links[0].from_node
assert stretch.operation == 'MULTIPLY' and stretch.inputs[1].default_value[0] == .0625
rot = stretch.inputs[0].links[0].from_node
q = Quaternion(rot.inputs['Axis'].default_value, rot.inputs['Angle'].default_value)
assert (q @ Vector((0,0,1)) - Vector((1,0,0))).length < 1e-5
anchor = rot.inputs['Vector'].links[0].from_node
assert anchor.operation == 'SUBTRACT'
assert (Vector(anchor.inputs[1].default_value) - Vector((.04,-.06,.05))).length < 1e-6
assert anchor.inputs[0].links[0].from_socket.name == 'Position'
"""
        self.blender(blend, probe + """
bpy.context.scene.camera.data.lens = 72
bpy.ops.wm.save_as_mainfile(filepath=bpy.data.filepath)
""")
        self.model.write_text(self.model.read_text().replace("radius = 110mm", "radius = 106mm"))
        updated = export(self.model, update=blend, photo=path)
        self.assertAlmostEqual(updated["camera"]["lens_mm"], 72)
        self.blender(blend, probe)

    def test_photo_validation(self):
        plan = self.root / "invalid.json"
        for recipe in ({"lights": [{"offset": [0,0,0], "size": [2,3], "power": 10}]},
                       {"materials": {"enamel": {"coat": 3}}},
                       {"materials": {"enamel": {"grain_origin_mm": [1, 2, 3]}}},
                       {"materials": {"enamel": {"grain_mm": 1, "relief_um": 1, "grain_aspect": 5}}},
                       {"materials": {"enamel": {"grain_mm": 1, "relief_um": 1,
                                                  "grain_axis": [0,0,0], "grain_aspect": 5}}},
                       {"camera": {"blades": 2}}, {"camera": {"lens_mm": -3}},
                       {"camera": {"focus": "body"}}, {"ambient": True},
                       {"camera": {"exposure": float("nan")}}, {"unknown": 2}):
            with self.subTest(recipe=recipe):
                plan.write_text(json.dumps(recipe))
                with self.assertRaises(ValueError):
                    export(self.model, self.root, photo=plan)
        self.assertFalse((self.root / "motor.blend").exists())

    def test_live_includes(self):
        env = dict(os.environ, PYTHONPATH=str(ROOT / "python"))
        command = [sys.executable, "-B", "-m", "meshwright.blender", self.model,
                   "--out", self.root, "--live"]
        with subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                              text=True, env=env) as proc:
            events = queue.Queue()

            def read():
                for line in proc.stdout:
                    events.put(line)

            thread = threading.Thread(target=read, daemon=True)
            thread.start()
            try:
                first = json.loads(events.get(timeout=90))
                self.assertTrue(first["ok"], first)
                blend = Path(first["blend"])
                original = blend.read_bytes()
                text = self.finish.read_text()
                self.finish.write_text("invalid edit")
                error = json.loads(events.get(timeout=30))
                self.assertFalse(error["ok"])
                self.assertEqual(blend.read_bytes(), original)
                self.finish.write_text(text.replace("#307783", "#cc4499"))
                repaired = json.loads(events.get(timeout=90))
                self.assertTrue(repaired["ok"], repaired)
                self.assertGreater(repaired["reused_materials"], 0)
                self.assertLess(repaired["reused_materials"], repaired["materials"])
            finally:
                proc.send_signal(signal.SIGINT)
                proc.wait(timeout=10)
                thread.join(timeout=10)


if __name__ == "__main__":
    unittest.main()
