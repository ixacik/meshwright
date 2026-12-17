"""Light the Meshwright bridge export. See README.md for commands."""
import sys
import random
from pathlib import Path
import bpy
from mathutils import Vector

dest = Path(bpy.data.filepath).parent.parent
view, width, samples = sys.argv[-3:]
rng = random.Random(505)
scene = bpy.context.scene
for obj in list(bpy.data.collections["Meshwright • Studio"].objects):
    bpy.data.objects.remove(obj, do_unlink=True)
scene.render.engine = 'CYCLES'
pref = bpy.context.preferences.addons['cycles'].preferences
if pref.get_devices_for_type('METAL'):
    pref.compute_device_type = 'METAL'
    for dev in pref.devices:
        dev.use = dev.type == 'METAL'
    scene.cycles.device = 'GPU'
scene.cycles.samples = int(samples)
scene.cycles.use_denoising = True
scene.cycles.max_bounces = 10
scene.cycles.transmission_bounces = 7
scene.cycles.sample_clamp_indirect = 4
scene.render.resolution_percentage = 100
scene.render.resolution_x = int(width)
scene.render.resolution_y = int(width)*2//3
scene.render.film_transparent = False
scene.render.image_settings.file_format = 'PNG'
scene.render.filepath = str(dest/(view+'.png'))
scene.view_settings.view_transform = 'AgX'
scene.view_settings.look = 'AgX - Medium High Contrast'
scene.view_settings.exposure = -1.07
scene.world = bpy.data.worlds.new("Cafe")
scene.world.use_nodes = True
world = scene.world.node_tree
env = world.nodes.new('ShaderNodeTexEnvironment')
env.image = bpy.data.images.load(bpy.utils.system_resource('DATAFILES',path='studiolights/world')+'/interior.exr')
env.image.pack()
world.links.new(env.outputs[0],world.nodes['Background'].inputs[0])
world.nodes['Background'].inputs[1].default_value = 0.52

def aim(o,p,q):
    o.location = p
    o.rotation_euler = (Vector(q)-Vector(p)).to_track_quat('-Z','Y').to_euler()

def light(name,p,q,size,power,col):
    lamp = bpy.data.lights.new(name,'AREA')
    lamp.shape = 'RECTANGLE'
    lamp.size,lamp.size_y = size
    lamp.energy = power
    lamp.color = col
    o = bpy.data.objects.new(name,lamp)
    scene.collection.objects.link(o)
    aim(o,p,q)

light('West window',(-1.6,-.18,1.28),(0,0,.2),(1.05,1.52),62,(1,.86,.68))
light('Bounce',(.85,-1.7,.73),(0,0,.25),(.48,1.5),22,(.84,.93,1))
light('Pass',(.88,.31,1.25),(0,-.2,0),(.27,1.23),67,(1,.75,.49))
light('Sun',(-2,-.92,1.62),(0,0,0),(.14,.14),240,(1,.71,.43))
bpy.ops.object.camera_add()
cam = scene.camera = bpy.context.object
p,q,lens,aperture = {
    'bar': ((.63,-2.19,.8),(-.091,-.097,.223),61,7.1),
    'pull': ((.245,-1.047,.397),(-.069,-.186,.263),58,7.1),
    'service': ((.56,-.92,.53),(.186,-.29,.116),58,4.5),
}[view]
aim(cam,p,q)
cam.data.lens = lens
cam.data.dof.use_dof = True
cam.data.dof.aperture_fstop = aperture
cam.data.dof.aperture_blades = 9
cam.data.dof.focus_distance = (Vector(q)-Vector(p)).length - (.09 if view=='bar' else 0)

def surface(name,rgb,rough):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    b = m.node_tree.nodes.get('Principled BSDF')
    b.inputs['Base Color'].default_value = (*rgb,1)
    b.inputs['Roughness'].default_value = rough
    return m

def slab(name,loc,size,m,bevel=.001):
    mesh = bpy.data.meshes.new(name)
    x,y,z = [a*.5 for a in size]
    mesh.from_pydata([(i*x,j*y,k*z) for k in (-1,1) for i,j in [(-1,-1),(1,-1),(1,1),(-1,1)]],[],
                     [(3,2,1,0),(4,5,6,7),(0,1,5,4),(1,2,6,5),(2,3,7,6),(3,0,4,7)])
    ob = bpy.data.objects.new(name,mesh)
    ob.location = loc
    scene.collection.objects.link(ob)
    ob.data.materials.append(m)
    mod = ob.modifiers.new('Eased edge','BEVEL')
    mod.width = bevel
    mod.segments = 4
    mod.harden_normals = True
    return ob

def shade(m):
    global nt, bs, xyz
    nt = m.node_tree
    bs = next(n for n in nt.nodes if n.type=='BSDF_PRINCIPLED')
    xyz = nt.nodes.new('ShaderNodeNewGeometry').outputs['Position']

def link(out,inp):
    nt.links.new(out,inp)

def noise(scale,detail=4,distort=.1):
    mul = nt.nodes.new('ShaderNodeVectorMath')
    mul.operation = 'MULTIPLY'
    link(xyz,mul.inputs[0])
    mul.inputs[1].default_value = scale
    n = nt.nodes.new('ShaderNodeTexNoise')
    link(mul.outputs[0],n.inputs[0])
    n.inputs['Scale'].default_value = 1
    n.inputs['Detail'].default_value = detail
    n.inputs['Distortion'].default_value = distort
    return n.outputs[0]

def ramp(src,stops):
    r = nt.nodes.new('ShaderNodeValToRGB')
    link(src,r.inputs[0])
    for i,(p,c) in enumerate(stops):
        el = r.color_ramp.elements[i] if i<2 else r.color_ramp.elements.new(p)
        el.position = p
        el.color = (*c,1) if isinstance(c,tuple) else (c,c,c,1)
    return r.outputs[0]

def bump(src,distance,strength):
    b = nt.nodes.new('ShaderNodeBump')
    b.inputs['Distance'].default_value = distance
    b.inputs['Strength'].default_value = strength
    if bs.inputs['Normal'].links:
        link(bs.inputs['Normal'].links[0].from_socket,b.inputs['Normal'])
    link(src,b.inputs['Height'])
    link(b.outputs[0],bs.inputs['Normal'])

wood = surface('Oiled elm',(.3,.13,.06),.4)
shade(wood)
grain = noise((4.5,53,60),7,1.3)
link(ramp(grain,[(.24,(.043,.014,.006)),(.74,(.235,.108,.053)),(.48,(.125,.057,.024)),(.54,(.153,.065,.028))]),bs.inputs[0])
pore = noise((19,730,660),3,.25)
link(ramp(pore,[(.34,.23),(.69,.49)]),bs.inputs['Roughness'])
bump(pore,.00019,.52)
bump(grain,.00037,.29)
for j in range(10):
    slab('Elm',(-.25,-.724+j*.143,-.03),(4.7,.1429,.06),wood,.00045)

grout = surface('Mineral grout',(.044,.039,.029),.88)
slab('Back',(-.25,.567,1.3),(4.6,.04,1.8),grout)
tiles = []
for k in range(7):
    f = rng.uniform(.72,1.24)
    m = surface('Celadon',(.044*f,.083*f,.062*f),.22)
    shade(m)
    bump(noise((28,26,28),3),.002,.48)
    tiles.append(m)
for i in range(-14,10):
    for j in range(8):
        tile = slab('Glaze',(i*.14,.541,j*.14+.069),(.138,.015,.138),rng.choice(tiles),.0035)
        tile.rotation_euler.z = rng.uniform(-.009,.009)
slab('Shelf',(-.25,.443,.768),(4,.213,.043),wood,.003)

for name,lo,hi in [('bright',.14,.205),('chrome',.065,.17),('satin',.21,.29),('steel',.16,.31),('phenol',.25,.42)]:
    shade(next(m for m in bpy.data.materials if m.get('mw_material')==name))
    patina = noise((45,45,46),6,.22)
    link(ramp(patina,[(.32,lo),(.62,hi),(.715,hi+.026)]),bs.inputs['Roughness'])
    if name in ('bright','satin','steel'):
        bump(noise((8,13,1700),2),.000009,.25)
        bump(noise((11,11,11),3),.00017,.08)
    elif name=='phenol':
        bump(noise((1150,1150,1150),2),.000025,.36)
shade(next(m for m in bpy.data.materials if m.get('mw_material')=='crema'))
foam = noise((126,126,126),7,1.8)
link(ramp(foam,[(.23,(.095,.019,.005)),(.72,(.80,.43,.115)),(.45,(.395,.129,.027))]),bs.inputs[0])
bump(noise((3200,3200,3200),2),.00012,.45)
if int(width)>=1500 and view=='bar':
    bpy.ops.wm.save_as_mainfile(filepath=str(dest/'Cafe.blend'),compress=True)
bpy.ops.render.render(write_still=True)
