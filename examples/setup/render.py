"""Path-traced lighting study of the Meshwright exports. Run at the repo root with bpy."""
import bpy,sys
from mathutils import Vector
from pathlib import Path
view=sys.argv[1]
width=int(sys.argv[2])
samples=int(sys.argv[3])
dst=Path('out/LivingRoom')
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
sc.render.resolution_y=int(width*({'controls':.43,'thermostat':.67,'detail':.58,'overview':.78,'entry':.78,'window':.78,'media':.72,'room':.72,'desk':.64}.get(view,.78)))
sc.render.image_settings.file_format='PNG'
sc.render.filepath=str((dst/(view+'.png')).resolve())
sc.view_settings.view_transform='AgX'
sc.view_settings.look='AgX - Medium High Contrast'
sc.world=bpy.data.worlds.new("Ambient")
sc.world.color=(0,0,0)
def pos(p):
    x,y,z=p
    return Vector((x,-z,y))
def aim(obj,p,q):
    obj.location=pos(p)
    obj.rotation_euler=(pos(q)-pos(p)).to_track_quat('-Z','Y').to_euler()
def camera(p,q,lens):
    data=bpy.data.cameras.new('Camera')
    o=bpy.data.objects.new('Camera',data)
    sc.collection.objects.link(o)
    sc.camera=o
    aim(o,p,q)
    data.lens=lens
    data.clip_start=.005
    data.clip_end=30
# Use only the modeled emitters, with the same relative radiance as Walk.
# The strip and ring face the wall and light the desk by reflection.
radiance={'bias_led':65,'aura':215,'av_paper':7.5,'av_paper_core':7.5,
          'av_bamboo':1,'av_led':260,'oled':1.65,'db_retina':3.2}
for mat in bpy.data.materials:
    if not mat.node_tree:continue
    for n in mat.node_tree.nodes:
        if n.type!='BSDF_PRINCIPLED':continue
        n.inputs['Emission Strength'].default_value=radiance.get(mat.name,0)
        if 'crystal' in mat.name: n.inputs['IOR'].default_value=1.4
for obj in sc.objects:
    if 'glass_' in obj.name and obj.name.endswith(('cup','foot','lip','drink','cube')):
        obj.visible_shadow=False
if view=='desk':camera((0,1.135,.94),(0,.927,-.094),20)
elif view=='controller':camera((-.521,.971,.113),(-.599,.767,-.038),39)
elif view=='mouse':camera((.172,.904,.149),(.309,.765,.085),43)
elif view=='detail':camera((-.073,1.156,.519),(.092,.755,.005),39)
elif view=='entry':camera((-1.595,1.53,2.263),(.56,.90,.48),17.5)
elif view=='media':camera((2.44,1.28,.25),(.97,1.02,2.55),19)
elif view=='devices':
    sc.render.resolution_y=int(width*.61)
    camera((.758,1.43,1.695),(.995,.936,2.597),40)
elif view=='window':camera((-.55,1.58,1.34),(2.66,.92,1.33),19.5)
elif view=='controls':camera((-1.049,1.266,1.563),(-1.681,1.138,1.563),33)
elif view=='thermostat':camera((-1.369,1.224,1.365),(-1.679,1.173,1.407),64)
elif view=='switch':camera((-1.483,1.141,1.666),(-1.693,1.102,1.767),59)
elif view=='dining':camera((.38,1.51,1.73),(-1.62,1.04,1.435),20)
elif view=='overview':
    # Keep roof and walls for light transport while showing the interior.
    for obj in sc.objects:
        if obj.name in ['ceiling','diffuser','plafond','tvwall','tvpanel','window_header','window_apron'] or obj.name.startswith(('tvrail_','tv_boards_','pier_','apron_')):
            obj.visible_camera=False
    camera((2.49,6.51,6.12),(.69,.87,1.28),40)
else:camera((-.18,1.305,2.68),(-.065,.58,.41),31)
bpy.ops.render.render(write_still=True)
