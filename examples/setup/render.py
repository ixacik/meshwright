"""Path-traced lighting study of the Meshwright exports. Run at the repo root with bpy."""
import bpy,sys,math
from mathutils import Vector
from pathlib import Path
view=sys.argv[1]
width=int(sys.argv[2])
samples=int(sys.argv[3])
dst=Path("out/Setup")
bpy.ops.wm.read_factory_settings(use_empty=True)
sc=bpy.context.scene
bpy.ops.import_scene.gltf(filepath=str((dst/'model.glb').resolve()))
sc.render.engine='CYCLES'
pref=bpy.context.preferences.addons['cycles'].preferences
if 'gpu' in sys.argv and pref.get_devices_for_type('METAL'):
    pref.compute_device_type='METAL'
    for dev in pref.devices: dev.use=dev.type=='METAL'
    sc.cycles.device='GPU'
sc.cycles.samples=samples
sc.cycles.use_denoising=True
sc.cycles.max_bounces=10
sc.cycles.transmission_bounces=8
sc.cycles.sample_clamp_indirect=5
sc.render.resolution_percentage=100
sc.render.resolution_x=width
sc.render.resolution_y=int(width*({'detail':.58,'overview':.78,'entry':.78,'window':.78,'media':.72,'room':.72,'desk':.64}.get(view,.78)))
sc.render.image_settings.file_format='PNG'
sc.render.filepath=str((dst/(view+'.png')).resolve())
sc.view_settings.view_transform='AgX'
sc.view_settings.look='AgX - Medium High Contrast'
sc.world=bpy.data.worlds.new("Ambient")
sc.world.color=(0.055,0.049,0.06)
def pos(p):
    x,y,z=p
    return Vector((x,-z,y))
def aim(obj,p,q):
    obj.location=pos(p)
    obj.rotation_euler=(pos(q)-pos(p)).to_track_quat('-Z','Y').to_euler()
def lamp(name,p,q,watts,c,w,h):
    data=bpy.data.lights.new(name,'AREA')
    o=bpy.data.objects.new(name,data)
    sc.collection.objects.link(o)
    data.energy=watts
    data.color=c
    data.shape='RECTANGLE'
    data.size=w
    data.size_y=h
    aim(o,p,q)
def camera(p,q,lens):
    data=bpy.data.cameras.new('Camera')
    o=bpy.data.objects.new('Camera',data)
    sc.collection.objects.link(o)
    sc.camera=o
    aim(o,p,q)
    data.lens=lens
    data.clip_start=.005
    data.clip_end=30
for mat in bpy.data.materials:
    if not mat.node_tree:continue
    print(mat.name,end=' ')
    for n in mat.node_tree.nodes:
        if n.type!='BSDF_PRINCIPLED':continue
        if 'oled' in mat.name: n.inputs['Emission Strength'].default_value=3.0
        if 'plaster' in mat.name: n.inputs['Emission Strength'].default_value=0
        if 'crystal' in mat.name: n.inputs['IOR'].default_value=1.4
print()
# Finite emitters at the lamp shades, plus indirect cool doorway fill.
for obj in sc.objects:
    if 'glass_' in obj.name and obj.name.endswith(('cup','foot','lip','drink','cube')):
        obj.visible_shadow=False
for mat in bpy.data.materials:
    if mat.name in ['av_paper','av_led','av_paper_core']:
        for n in mat.node_tree.nodes:
            if n.type=='BSDF_PRINCIPLED': n.inputs['Emission Strength'].default_value=4.8
lamp('Doorway',(-1.83,1.52,2.38),(.4,.8,1.15),19,(1,.79,.53),.72,1.7)
lamp('Bounce',(-.4,2.61,1.52),(-.38,.52,.71),13,(.85,.85,1),2.1,1.4)
lamp('Floor lantern',(.218,.74,2.605),(.06,.68,.89),22,(1,.62,.27),.18,.81)
lamp('Amber wall',(.218,.74,2.88),(.217,.83,3.01),7,(1,.64,.27),.18,.9)
lamp('Upper shade',(.218,1.25,2.745),(.34,2.67,2.4),10,(1,.73,.42),.2,.2)
lamp('Floor wash',(.218,.17,2.745),(.23,0,2.74),2.5,(1,.67,.34),.2,.2)
lamp('Reading light',(2.34,1.29,2.54),(2.65,.76,2.2),16,(1,.91,.77),.18,.16)
lamp('Window bounce',(2.44,1.67,1.97),(2.97,.88,1.55),8,(.9,.95,1),.6,.6)
lamp('Bias',(0,.775,-.348),(0,.83,-.415),3.7,(.56,.23,1),1.35,.034)
lamp('LED under desk',(0,.7,-.345),(0,.51,-.39),1.9,(.64,.25,1),1.3,.04)
lamp('Core',(0,1.092,-.356),(0,1.15,-.42),2.65,(.48,.38,1),.37,.22)
lamp('Screen',(0,1.054,-.252),(0,.89,.28),2.65,(.84,.92,1),.66,.35)
if view=='desk':camera((.015,1.135,1.148),(0,.927,-.094),24)
elif view=='detail':camera((-.073,1.156,.519),(.092,.755,.005),39)
elif view=='entry':camera((-1.595,1.53,2.263),(.56,.90,.48),17.5)
elif view=='media':camera((2.44,1.28,.25),(.97,1.02,2.55),19)
elif view=='window':camera((-.55,1.58,1.34),(2.66,.92,1.33),19.5)
elif view=='overview':
    # Keep roof and walls for light transport while showing the interior.
    for obj in sc.objects:
        if obj.name in ['ceiling','diffuser','plafond','tvwall','tvpanel','window_header','window_apron'] or obj.name.startswith(('tvrail_','pier_')):
            obj.visible_camera=False
    camera((2.49,6.51,6.12),(.69,.87,1.28),40)
else:camera((-.18,1.30,2.523),(-.065,.61,.41),33)
bpy.ops.render.render(write_still=True)
