"""Render the embedded GLB with bpy from repository root. Arguments are view, width and samples."""
import sys
from pathlib import Path
from math import radians
import bpy
from mathutils import Vector

view, width, samples = sys.argv[1:4]
root = Path('out/Stratocaster').resolve()
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=str(root / 'model.glb'))
scene = bpy.context.scene
scene.render.engine = 'CYCLES'
prefs = bpy.context.preferences.addons['cycles'].preferences
if 'gpu' in sys.argv and prefs.get_devices_for_type('METAL'):
    prefs.compute_device_type = 'METAL'
    for dev in prefs.devices:
        dev.use = dev.type == 'METAL'
    scene.cycles.device = 'GPU'
scene.cycles.samples = int(samples)
scene.cycles.use_denoising = True
scene.cycles.sample_clamp_indirect = 4
scene.render.resolution_percentage = 100
scene.render.resolution_x = int(width)
scene.view_settings.view_transform = 'Khronos PBR Neutral'
scene.view_settings.look = 'None'
scene.world = bpy.data.worlds.new('Studio')
scene.world.color = (.55, .59, .66)
rear = view in ('rear', 'keys', 'transition', 'profile', 'heel')
side = -1 if rear else 1

def xyz(triple):
    x, y, z = triple
    return Vector((x, -z*side, y))

def point(obj, position, target):
    obj.location = xyz(position)
    obj.rotation_euler = (xyz(target)-obj.location).to_track_quat('-Z','Y').to_euler()

def box(name, pos, target, wh, power, rgb):
    data = bpy.data.lights.new(name, 'AREA')
    data.shape = 'RECTANGLE'
    data.size, data.size_y = wh
    data.energy = power
    data.color = rgb
    obj = bpy.data.objects.new(name, data)
    scene.collection.objects.link(obj)
    point(obj, pos, target)

box('Silk',(-.48,.29,.68),(0,.31,0),(.54,1.14),16,(1,.952,.9))
box('Strip',(.38,.47,.29),(0,.48,0),(.092,1.38),5,(.87,.93,1))
box('Edge',(-.095,1.46,.21),(0,.66,0),(.82,.19),6,(1,.98,.92))
box('Bounce',(.035,-.44,.36),(0,.14,0),(.69,.46),4,(1,.95,.89))

box('Front card',(.29,.42,1.18),(0,.48,0),(.82,1.46),5,(.95,.98,1))
bpy.ops.mesh.primitive_plane_add(size=10, location=xyz((0,.5,-.098 if rear else -.029)), rotation=(radians(90*side),0,0))
paper = bpy.data.materials.new('Graphite')
paper.node_tree.nodes.get('Principled BSDF').inputs['Base Color'].default_value = (.024,.031,.042,1)
scene.view_settings.exposure = -1.22
bpy.context.object.data.materials.append(paper)

views = {
    'front': ((0,.505,2),(0,.505,.03),1.105,.38),
    'rear': ((0,.505,2),(0,.505,0),1.105,.38),
    'body': ((.265,-.068,.888),(0,.211,.038),.512,.797),
    'head': ((.11,.768,.448),(.003,.9,.042),.251,.536),
    'keys': ((-.06,.82,.59),(0,.881,0),.288,.49),
    'transition': ((.162,.738,.32),(0,.818,-.033),.179,.58),
    'heel': ((.24,.583,.154),(0,.414,-.026),.188,.74),
    'profile': ((.45,.807,.012),(0,.807,-.039),.177,.48),
    'strap': ((-.052,.565,.18),(-.103,.47,.022),.059,.72),
    'saddles': ((.004,.14,.245),(0,.146,.055),.082,.67),
    'bridge': ((.238,.073,.279),(.023,.16,.053),.223,.695),
}
eye, focus, span, ratio = views[view]
scene.render.resolution_y = round(int(width)*ratio)
camera = bpy.data.cameras.new(view)
scene.camera = bpy.data.objects.new(view,camera)
scene.collection.objects.link(scene.camera)
point(scene.camera, eye, focus)
scene.camera.rotation_euler.rotate_axis('Z', radians(0 if view in ('saddles', 'strap') else 90*side))
camera.clip_start = .001
if view in ('front','rear'):
    camera.type = 'ORTHO'
    camera.ortho_scale = span
else:
    camera.lens = 36*(xyz(eye)-xyz(focus)).length/span
scene.render.filepath = str(root / (view+'.png'))
bpy.ops.render.render(write_still=True)
