import os, sys, bpy
from mathutils import Vector
from math import radians

bpy.ops.wm.read_factory_settings(use_empty=True)
sc = bpy.context.scene
bpy.ops.import_scene.gltf(filepath=os.path.abspath("out/Liberty/model.glb"), merge_vertices=False)
sc.render.engine = "CYCLES"
sc.cycles.samples = int(sys.argv[2])
sc.cycles.max_bounces = 4
sc.cycles.diffuse_bounces = 2
sc.cycles.use_denoising = True
sc.cycles.adaptive_threshold = 0.031
sc.render.resolution_percentage = int(sys.argv[3])
sc.render.resolution_x = 1728
sc.render.resolution_y = 2720
sc.view_settings.view_transform = "AgX"
sc.view_settings.look = "AgX - Medium High Contrast"
sc.view_settings.exposure = -0.73
sc.world = bpy.data.worlds.new("Harbor")
sc.world.use_nodes = True
tree = sc.world.node_tree
nodes = tree.nodes
bg = nodes.get("Background")
sky = nodes.new("ShaderNodeTexSky")
sky.sky_type = "NISHITA"
sky.sun_disc = False
sky.sun_elevation = radians(38)
sky.sun_rotation = radians(146)
sky.altitude = 8
sky.air_density = 1.17
sky.dust_density = 1.15
sky.ozone_density = 1
tree.links.new(sky.outputs[0], bg.inputs[0])
bg.inputs[1].default_value = 0.31
# Atmosphere seen by long lens looking across water. Subtle cloud veil.
tc = nodes.new("ShaderNodeTexCoord")
mapping = nodes.new("ShaderNodeVectorMath")
mapping.operation = "MULTIPLY"
mapping.inputs[1].default_value = (3, 5, 11)
tree.links.new(tc.outputs["Normal"], mapping.inputs[0])
noise = nodes.new("ShaderNodeTexNoise")
noise.inputs["Scale"].default_value = 1.083
noise.inputs["Detail"].default_value = 6
noise.inputs["Roughness"].default_value = 0.53
tree.links.new(mapping.outputs[0], noise.inputs[0])
ramp = nodes.new("ShaderNodeValToRGB")
ramp.color_ramp.elements[0].position = 0.34
ramp.color_ramp.elements[0].color = (0.451, 1.06, 2.022, 1)
ramp.color_ramp.elements[1].position = 0.72
ramp.color_ramp.elements[1].color = (1.94, 2.416, 3.124, 1)
tree.links.new(noise.outputs[0], ramp.inputs[0])
cam_bg = nodes.new("ShaderNodeBackground")
tree.links.new(ramp.outputs[0], cam_bg.inputs[0])
lp = nodes.new("ShaderNodeLightPath")
mix = nodes.new("ShaderNodeMixShader")
for i, a in enumerate((lp, bg, cam_bg)):
    tree.links.new(a.outputs[0], mix.inputs[i])
tree.links.new(mix.outputs[0], nodes.get("World Output").inputs[0])
bpy.ops.object.light_add(type="SUN")
sun = bpy.context.object
sun.rotation_euler = Vector((0.79, 0.56, -0.669)).to_track_quat("-Z", "Y").to_euler()
sun.data.energy = 5.7
sun.data.angle = radians(2.45)
sun.data.color = (1, 0.904, 0.78)
bpy.ops.object.camera_add()
cam = bpy.context.object
sc.camera = cam
cam.data.clip_end = 1600


def render(file, point, offset, span):
    cam.location = Vector(point) + Vector(offset)
    cam.rotation_euler = (-Vector(offset)).to_track_quat("-Z", "Y").to_euler()
    cam.data.lens = 36 * Vector(offset).length / span
    sc.render.filepath = os.path.abspath("out/Liberty/" + file + ".png")
    bpy.ops.render.render(write_still=True)


for shot in sys.argv[1].split(","):
    if shot == "portrait":
        render(shot, (0, 0, 36.64), (6, -295, -22), 79.4)
    if shot == "bust":
        sc.render.resolution_x = 1920
        sc.render.resolution_y = 2080
        render(shot, (0, -0.8, 58.35), (17, -47, -7), 15.25)
    if shot == "threequarter":
        render(shot, (0, 0, 36.6), (72, -155, -26), 80)
    if shot == "compare":
        render(shot, (0.06, 0, 41.4), (0, -326, -25), 70.5)
