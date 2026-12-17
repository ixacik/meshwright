"""Path-traced lighting study of the Meshwright exports. Run at the repo root with bpy."""

import bpy, sys
from math import sin, cos, pi
from mathutils import Vector
from pathlib import Path

view = sys.argv[1]
width = int(sys.argv[2])
samples = int(sys.argv[3])
dst = Path("out/Viper")
bpy.ops.wm.read_factory_settings(use_empty=True)
sc = bpy.context.scene
bpy.ops.import_scene.gltf(filepath=str((dst / "model.glb").resolve()))
sc.render.engine = "CYCLES"
pref = bpy.context.preferences.addons["cycles"].preferences
if "gpu" in sys.argv and pref.get_devices_for_type("METAL"):
    pref.compute_device_type = "METAL"
    for dev in pref.devices:
        dev.use = dev.type == "METAL"
    sc.cycles.device = "GPU"
sc.cycles.samples = samples
sc.cycles.use_denoising = True
sc.cycles.max_bounces = 10
sc.cycles.transmission_bounces = 8
sc.cycles.sample_clamp_indirect = 5
sc.render.resolution_percentage = 100
sc.render.resolution_x = width
sc.render.resolution_y = int(width * 0.60)
sc.render.image_settings.file_format = "PNG"
sc.render.filepath = str((dst / (view + ".png")).resolve())
sc.view_settings.view_transform = "AgX"
sc.view_settings.look = "AgX - Medium High Contrast"
sc.world = bpy.data.worlds.new("Ambient")
sc.world.color = (0.21, 0.23, 0.27)


def pos(p):
    x, y, z = p
    return Vector((x, -z, y))


def aim(obj, p, q):
    obj.location = pos(p)
    obj.rotation_euler = (pos(q) - pos(p)).to_track_quat("-Z", "Y").to_euler()


def camera(p, q, lens):
    data = bpy.data.cameras.new("Camera")
    o = bpy.data.objects.new("Camera", data)
    sc.collection.objects.link(o)
    sc.camera = o
    aim(o, p, q)
    data.lens = lens
    data.clip_start = 0.005
    data.clip_end = 500


def softbox(name, p, w, h, energy, tint=(1, 1, 1), q=(0, 0.6, 0)):
    light = bpy.data.lights.new(name, "AREA")
    light.energy = energy
    light.color = tint
    light.shape = "RECTANGLE"
    light.size = w
    light.size_y = h
    o = bpy.data.objects.new(name, light)
    sc.collection.objects.link(o)
    aim(o, p, q)


softbox("ceiling", (-1, 5, 0), 6, 2.8, 295)
softbox("bank", (2.7, 3.8, -1.7), 6, 1.65, 295, (0.85, 0.94, 1))
softbox("strip", (-4.2, 2.4, 0), 7, 0.78, 148, (1, 0.96, 0.91))
softbox("nose", (1, 2.4, 5), 4, 2, 185)
softbox("edge", (0, 2.1, -4), 4, 0.72, 290, (0.85, 0.92, 1))
softbox("backdrop", (3, 4, -4.8), 6, 4, 320, q=(3, 1, -6))
softbox("fill", (-3, 1.9, 5.6), 2.1, 1.9, 54)
# Seamless photographic sweep, pointing away from the selected camera.
forward = Vector((0.58, 0.815, 0)) if view != "rear" else Vector((-0.58, -0.815, 0))
if view == "side":
    forward = Vector((1, 0, 0))
across = Vector((forward.y, -forward.x, 0))
profile = (
    [(-14, 0)] + [(5 + 3 * sin(i * pi / 96), 3 * (1 - cos(i * pi / 96))) for i in range(49)] + [(8, 15)]
)
vertices = [forward * d + across * w + Vector((0, 0, h + 0.001)) for d, h in profile for w in (-17, 17)]
mesh = bpy.data.meshes.new("Cyclorama")
mesh.from_pydata(vertices, [], [(i, i + 1, i + 3, i + 2) for i in range(0, len(vertices) - 2, 2)])
mesh.shade_smooth()
floor = bpy.data.objects.new("Floor", mesh)
sc.collection.objects.link(floor)
mat = bpy.data.materials.new("Slate")
mat.use_nodes = True
bsdf = mat.node_tree.nodes.get("Principled BSDF")
bsdf.inputs["Base Color"].default_value = (0.085, 0.095, 0.105, 1)
bsdf.inputs["Roughness"].default_value = 0.32
floor.data.materials.append(mat)
if view == "rear":
    camera((4.8, 1.89, -5.7), (0, 0.57, -0.27), 54)
elif view == "side":
    camera((-9, 1.23, 0.1), (0, 0.58, 0), 61)
else:
    camera((-3.24, 1.5, 4.67), (0, 0.565, 0.45), 44)
bpy.ops.render.render(write_still=True)
