"""Headless product photograph. Run with bpy and a built Meshwright model."""
import sys
import bpy
from mathutils import Vector
from math import sin, cos, pi
from pathlib import Path
out=Path(__file__).resolve().parents[2]/'out'/'MacintoshClassic'
bpy.ops.wm.read_factory_settings(use_empty=True)
sc=bpy.context.scene
bpy.ops.import_scene.gltf(filepath=str(out/'model.glb'))
print("materials", [m.name for m in bpy.data.materials])
sc.render.engine='CYCLES'
sc.cycles.samples=int(sys.argv[2])
sc.cycles.use_denoising=sc.cycles.samples < 64
sc.cycles.max_bounces=7
sc.cycles.diffuse_bounces=4
sc.render.resolution_x=int(sys.argv[1])
sc.render.resolution_y=int(sys.argv[1]) * 513 // 600
sc.render.resolution_percentage=100
sc.view_settings.view_transform='AgX'
sc.view_settings.look='AgX - High Contrast'
sc.world=bpy.data.worlds.new("Ambient")
sc.world.color=(0.13,0.15,0.17)
def aim(o,p):
    o.rotation_euler=(Vector(p)-o.location).to_track_quat('-Z','Y').to_euler()
def softbox(name,location,target,w,h,power,tint):
    data=bpy.data.lights.new(name,'AREA')
    o=bpy.data.objects.new(name,data)
    sc.collection.objects.link(o)
    o.location=location
    aim(o,target)
    data.energy=power
    data.shape='RECTANGLE'
    data.color=tint
    data.size=w
    data.size_y=h
    return o
softbox('Daylight',(.62,-.09,.5),(0,0,.12),.285,.42,4.7,(1,.965,.91))
softbox('Fill',(-.67,-.39,.65),(0,-.08,.14),.64,.58,2.8,(.86,.92,1))
softbox('Top',(.05,.14,.83),(0,0,0),.48,.21,.76,(1,.98,.95))
softbox('Sweep',(-.25,.04,.69),(.18,.44,.28),.53,.32,5.9,(.93,.96,1))
softbox('Front',(.31,-.92,.47),(0,-.06,.17),.65,.51,1.48,(1,.963,.87))
# Unbleached cloth over a cyclorama.
v=[]; faces=[]
for j in range(221):
    t=j/220*2.35-1.05
    theta=min(max((t-.22)/.17,0),pi/2)
    y=min(t,.22)+.17*sin(theta)
    z=.17*(1-cos(theta))+max(0,t-.22-.17*pi/2)
    for i in range(201):
        x=i/100-1
        g=min(1,max(0,(t-.15)*5))
        wave=.004*sin(46*x+2*t)+.0023*sin(78*x+3*sin(t*4))+.0015*sin(110*x+8*t)
        v.append((x,y+g*wave,z-.00012+.00015*sin(50*x+10*t)*sin(72*t)))
        a=len(v)-1
        if i*j: faces.append((a-202,a-201,a,a-1))
mesh=bpy.data.meshes.new("Cloth")
mesh.from_pydata(v,[],faces)
mesh.update()
for f in mesh.polygons: f.use_smooth=True
floor=bpy.data.objects.new("Sweep",mesh)
sc.collection.objects.link(floor)
cloth=bpy.data.materials.new("Muslin")
cloth.use_nodes=True
floor.data.materials.append(cloth)
def tooth(mat,scale,distance,strength):
    nodes=mat.node_tree.nodes
    link=mat.node_tree.links.new
    shader=next(n for n in nodes if n.type=='BSDF_PRINCIPLED')
    noise=nodes.new("ShaderNodeTexNoise")
    coord=nodes.new("ShaderNodeTexCoord")
    link(coord.outputs['Object'],noise.inputs['Vector'])
    noise.inputs['Scale'].default_value=scale
    noise.inputs['Detail'].default_value=2
    bump=nodes.new("ShaderNodeBump")
    bump.inputs['Strength'].default_value=strength
    bump.inputs['Distance'].default_value=distance
    link(noise.outputs['Fac'],bump.inputs['Height'])
    link(bump.outputs[0],shader.inputs['Normal'])
    return shader
shader=tooth(cloth,1550,.0003,.46)
shader.inputs["Base Color"].default_value=(.57,.565,.54,1)
shader.inputs["Roughness"].default_value=.86
for m in bpy.data.materials:
    if m.name in ('face_abs','platinum','key_case','legends','base_abs'):
        tooth(m,3800,.000085,.43)
bpy.ops.object.camera_add(location=(.349,-1.103,.406))
cam=bpy.context.object
sc.camera=cam
aim(cam,(0,-.129,.123))
cam.data.lens=63
cam.data.clip_start=.01
cam.data.dof.use_dof=True
cam.data.dof.focus_distance=(cam.location-Vector((0,-.156,.133))).length
cam.data.dof.aperture_fstop=20
sc.render.filepath=str(out/(sys.argv[3]+'.png'))
bpy.ops.render.render(write_still=True)
