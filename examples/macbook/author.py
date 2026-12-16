"""Generate the Meshwright source for an open 16-inch 2021 MacBook Pro."""
from math import *
from maps import D,keys
out=['''asset MacBookPro16:
    # A2485 • M1 Pro • Space Gray • ANSI • 105 degrees
    # Regenerate with python3 examples/macbook/author.py
    include "materials/automotive.mesh"
    segments = 48
    triangle_budget = 160000
    metal = material("#A1A1A5",0.415,0.68,grain=0.055,normal_scale=0.18,tile=[31mm,31mm],seed=16)
    engraved = material("#A1A1A5",0.415,0.68,albedo_map="macbook/underside.png",height_map="macbook/underside.png",normal_scale=1.8)
    satin = material("#97979C",0.47,0.49,grain=0.034,normal_scale=0.11,tile=[25mm,25mm])
    gap = material("#101014",0.72)
    shadow = material("#070708",0.8)
    mirror = material("#34343A",0.085,0.95,clearcoat=1,clearcoat_roughness=0.08)
    bezel = material("#060609",0.165,0.28,clearcoat=0.29,clearcoat_roughness=0.1)
    retina = material("#060609",0.165,0.28,emissive_map="macbook/radiance.png",clearcoat=0.29,clearcoat_roughness=0.1)
    optic = material("#1B2442",0.08,0.42,clearcoat=1)
    keys = material("#FFFFFF",0.59,0.04,albedo_map="macbook/keycaps.png",emissive="#646565",emissive_map="macbook/backlight.png")
    perforated = material("#FFFFFF",1,1,albedo_map="macbook/perforation.png",orm_map="macbook/perforation_orm.png",normal_map="macbook/perforation_n.png",normal_scale=0.5)
    ink = material("#202022",0.49)
    nickel = material("#7D8185",0.31,0.9)
    gold = material("#ECC476",0.28,0.88)
''']
def add(line):out.append('    '+line)
def f(x):return str(round(x,6)).rstrip('0').rstrip('.') if isinstance(x,float) else str(x)
def mm(x):return f(x)+'mm'
def vals(l):return ','.join(map(mm,l))
def arr(l):return '['+','.join(arr(i) if isinstance(i,(list,tuple)) else mm(i) for i in l)+']'
def part(name,shape,mat,pos=(0,0,0),extra=''):
    add(f'{name} = {shape}.material({mat})'+('.offset('+vals(pos)+')' if any(pos) else '')+extra)
def loft(name,sections,mat,pos=(0,0,0),extra=''):
    part(name,'loft('+arr(sections)+')',mat,pos,extra)
def slab(name,w,d,r,h,mat,pos,extra=''):
    loft(name,[(0,w,d,r),(h,w,d,r)],mat,pos,extra)
def prof(name,sections,mat,pos=(0,0,0),extra=''):
    part(name,'profile_loft('+arr(sections)+',smooth=false)',mat,pos,extra)
def disc(name,r,h,mat,pos,extra='',bevel=0):
    part(name,'cylinder('+vals([r,h,bevel])+')',mat,pos,extra)
def arc(x,z,r,a,b,n=9):
    return [(x+r*cos(radians(a+(b-a)*t/n)),z+r*sin(radians(a+(b-a)*t/n))) for t in range(n+1)]
def flat(name,p,h,mat,pos,extra=''):
    prof(name,[(0,p),(h,p)],mat,pos,extra)
detail='.detail()'
lid='.attach(cover.origin)'
fit='.uv("fit")'
add('# Milled bottom and service seam')
loft('bottom',[(1.2,339.3,231.7,8),(1.2005,343.3,235.7,10),(1.24,345,237.4,10.8),(1.48,347.6,240,12.1),(2.05,350.6,243,13.6),(2.68,352.54,244.94,14.4),(3.1,353.38,245.78,14.75)],'engraved',(0,0,0),'.uv("box",[2.79017857,4],[0.5,0.5])')
loft('gasket',[(3.08,353.22,245.62,14.72),(3.23,353.5,245.9,14.8)],'gap')
loft('lower_case',[(3.21,353.54,245.94,14.82),(3.87,354.56,246.96,15.1),(4.68,355.32,247.72,15.37),(5.6,355.7,248.1,15.5)],'metal')
# Shared perimeter for both halves of top case
def perimeter(inset=0):
    r=15.5-inset
    return arc(162.35,-108.55,r,-90,0,16)+arc(162.35,108.55,r,0,90,16)
def deck(s,bite,b):
    # Mirror along the narrow webs between apertures
    outer=[(0,-124.05+b)]+perimeter(b)
    if bite:
        outer+= [(52,124.05-b),(49.4,124.05-b-.08*bite),(47,124.05-b-.43*bite),(44,124.05-b-.91*bite),(41,124.05-b-bite)]
    outer.append((0,124.05-b-bite))
    for cx,cz,r in [(74,65.8,6.35+b),(134,-47.6,4.7+b)]:
        dz=43.25 if cx==74 else 53.0
        outer+=[(0,cz+dz+r)]+arc(cx,cz+dz,r,90,0,10)+arc(cx,cz-dz,r,0,-90,10)+[(0,cz-dz-r)]
    return [(s*x,z) for x,z in outer]
def rim(y,scoop):
    p=perimeter()
    p=p[:17]+[(177.85,-105),(169.85,-105),(169.85,-9),(177.85,-9)]+p[17:]
    p += [(52,124.05),(49.4,124.05-.08*scoop),(47,124.05-.43*scoop),(44,124.05-.91*scoop),(41,124.05-scoop)]
    return y,p+[(-x,z) for x,z in p[::-1]]
prof('unibody',[rim(y,cut) for y,cut in [(5.6,0),(8.7,0),(9,.18),(9.42,1.43),(10.02,2.7),(10.78,3.54),(11.45,3.93)]],'metal')
for s,side in [(-1,'left'),(1,'right')]:
    prof('palmrest_'+side,[(y,deck(s,cut,b)) for y,cut,b in [(11.45,3.93,0),(12.18,4.12,0),(12.39,4.15,.048),(12.49,4.15,.21),(12.5,4.15,.35)]],'metal')
    slab('speaker_'+side,15.8,112.6,1.8,.07,'perforated',(s*158.55,12.443,-47.6),fit)
    for j,z in enumerate([-103.55,103.55]):
        p=(s*157.35,0,z)
        part('foot_'+side+str(j),'revolve([[7.97mm,0],[8.65mm,0.16mm],[9.26mm,0.8mm],[9.5mm,1.26mm]])','seal_rubber',p)
        disc('seat_'+side+str(j),9.78,.22,'gap',(p[0],1.02,z))
    for j,z in enumerate([-109,-44,44,109]):
        x=s*(139 if j in [0,3] else 166.5)
        disc('screw_well_'+side+str(j),1.65,.13,'gap',(x,1.09,z),detail)
        disc('screw_'+side+str(j),1.47,.14,'nickel',(x,1.075,z),detail,.05)
        p=[(cos(i*pi/5)*(.68 if i%2 else .37),sin(i*pi/5)*(.68 if i%2 else .37)) for i in range(10)]
        flat('pentalobe_'+side+str(j),p,.055,'gap',(x,1.034,z),detail)
add('# Glass trackpad with a machined lip')
slab('pad_gap',160.62,99.13,6.31,.66,'gap',(0,11.44,65.8))
loft('trackpad',[(0,159.96,98.54,6.04),(.24,159.96,98.54,6.04),(.33,159.67,98.25,5.91),(.335,159.32,97.9,5.72)],'satin',(0,12.09,65.8))
add('# ANSI keyboard. Project the entire printed atlas onto each sculpted cap.')
slab('keyboard',277.34,115.34,4.67,.24,'shadow',(0,11.44,-47.6))
for i,j,label,x,z,w,d in keys():
    id='key_'+str(i)+'_'+str(j)+'_'+(label if label.isalnum() else 'symbol')
    r=1.69
    y=d/2-1.11
    uv=f'.uv("box",[3.47222222,8.33333333],[{f(.5+x/288)},{f(.5+(z+47.6)/120)}])'
    loft(id,[(y,w+.13,d+.13,r+.08),(y+.21,w+.16,d+.16,r+.08),(y+.8,w-.08,d-.08,r),(y+.98,w-.42,d-.42,r-.2),(y+1.05,w-.91,d-.91,r-.42),(y+1.08,w-1.5,d-1.5,r-.6),(y+1.082,w-1.73,d-1.73,r-.7)],'keys',(x,11.64-y,z),uv)
    if label=='touch':
        disc('sensor_seal',6.43,.09,'gap',(x,12.68,z))
        part('touch_id_ring','ring(5.96mm,6.25mm,0.13mm,0.04mm)','nickel',(x,12.68,z))
        disc('touch_id',5.96,.14,'ink',(x,12.66,z),'',.05)
    if label=='caps lock':disc('caps_light',.57,.08,'shadow',(x-w/2+3.1,12.67,z-4),detail)
    if label in ('F','J'):slab('index_'+label,3.65,.53,.26,.23,'ink',(x,12.68,z+5.73),detail)
add('# Display assembly and hinge')
part('clutch','cylinder(3.43mm,297mm,0.21mm)','gap',(-148.5,9.12,-121.15),'.rotate(z=-90deg)')
for s in [-1,1]:
    part('hinge_'+str(s+1),'cylinder(3.54mm,21mm,0.23mm)','metal',(s*148-10.5,9.12,-121.15),'.rotate(z=-90deg)')
theta=radians(75)
loft('cover',[(0,348,240.4,11.8),(.002,349.1,241.5,12.3),(.06,350.4,242.8,12.8),(.29,352.6,245,13.85),(.91,354.65,247.05,15.03),(1.68,355.53,247.93,15.4),(2.32,355.7,248.1,15.5),(3.16,355.7,248.1,15.5),(3.31,355.37,247.77,15.35)],'metal',(0,9.1+121*sin(theta)-2*cos(theta),-121.15-121*cos(theta)-2*sin(theta)),'.rotate(x=75deg)')
slab('bumper',354.43,246.82,14.92,.94,'seal_rubber',(0,3.28,0),lid)
slab('glass',352.41,244.62,13.86,.42,'bezel',(0,3.91,0),lid)
# Upper radii follow the glass. The bottom two corners are almost square.
def display(w,d,rt,rb):
    x=w/2;z=d/2
    return arc(x-rt,-z+rt,rt,-90,0,14)+arc(x-rb,z-rb,rb,0,90,3)+arc(-x+rb,z-rb,rb,90,180,3)+arc(-x+rt,-z+rt,rt,180,270,14)
flat('display',display(345.6,223.4,9.72,.38),.075,'retina',(0,4.313,-6.93),lid+fit)
p=arc(-18.6,1.55,1.55,-90,0,6)+arc(-14.69,6.45,2.36,180,90,8)
flat('notch',p+[(-x,y) for x,y in p[::-1]],.085,'bezel',(0,4.36,-118.66),lid)
for name,r,mat,h in [('camera_seat',2.24,'shadow',4.42),('lens',1.53,'optic',4.47),('aperture',.92,'bezel',4.52)]:
    disc(name,r,.07,mat,(0,h,-114.34),lid+detail)
disc('camera_glint',.3,.04,'optic',(.42,4.57,-114.82),lid+detail)
slab('chin',315,8.91,1,.13,'bezel',(0,4.31,116.8),lid)
# Split the rail through the horizontal centre of each receptacle. The opening
# profile is continuous at the joint. The inner station forms the lead-in bevel.
ports={'left':[('magsafe',-94,17.4,4.55),('usb1',-72.9,9.25,3.54),('usb2',-56.3,9.25,3.54),('audio',-34.4,4.08,4.08)],
       'right':[('hdmi',-92.7,15.1,5.04),('usb3',-70.6,9.25,3.54),('sdxc',-41.9,26.8,2.77)]}
add('# Sidewall sockets, connector tongues and contacts')
for s,name in [(-1,'left'),(1,'right')]:
    rotate=f'.rotate(z={-90*s}deg)'
    def opening(t,w,h,b,d):
        a,bh=w/2+d,h/2+d
        if t=='hdmi':
            if b==1:return [(-a,0),(-a,bh-.25),(-a+.25,bh),(a-.25,bh),(a,bh-.25),(a,0)]
            return [(-a,0),(-a,-.54),(-a+1.31,-bh+.73),(-a+1.31,-bh+.16),(-a+1.5,-bh),(a-1.5,-bh),(a-1.31,-bh+.16),(a-1.31,-bh+.73),(a,-.54),(a,0)]
        r=bh if t=='audio' else min(bh-.025,1.08 if t=='magsafe' else .43 if t=='sdxc' else 1.72)
        if t=='audio':return [(x,b*y) for x,y in arc(0,0,r,180,0,20)]
        p=arc(-a+r,bh-r,r,180,90,9)+arc(a-r,bh-r,r,90,0,9)
        return [(-a,0)]+[(x,b*y) for x,y in p]+[(a,0)]
    def rail(b,d):
        p=[(-105,0)]
        for t,z,w,h in ports[name]:
            p.extend((z+u,v) for u,v in opening(t,w,h,b,d))
        p.extend([(-9,0),(-9,b*2.925),(-105,b*2.925)])
        return [(-s*y,z) for z,y in p]
    for b,half in [(-1,'below'),(1,'above')]:
        prof(name+'_'+half,[(0,rail(b,0)),(2.84,rail(b,0)),(2.994,rail(b,.14)),(3.0,rail(b,.19))],'metal',(s*174.85,8.525,0),rotate)
    part(name+'_liner','box(5.03mm,5.85mm,96mm)','shadow',(s*172.35,5.6,-57))
    for t,z,w,h in ports[name]:
        def at(x,dy=0,dz=0):return s*x,8.525+dy,z+dz
        if t.startswith('usb'):
            slab(t+'_tongue',.74,6.73,.26,2.18,'ink',at(174.84),rotate)
            slab(t+'_lip',.46,6.15,.22,.11,'nickel',at(176.99),rotate+detail)
            for i in range(12):
                part(t+'_pin'+str(i),'box(1.48mm,0.84mm,0.185mm)','gold',at(175.83,-.42,(i-5.5)*.49),detail)
        elif t=='magsafe':
            slab('magnet',4.49,17.35,1.07,1.95,'nickel',at(174.835),rotate)
            slab('mag_isolator',2.52,12.95,1.19,.21,'gap',at(176.76),rotate)
            for j in range(5):disc('pogo_pad'+str(j),.695,.155,'gold',at(176.935,0,(j-2)*2.43),rotate+detail,.04)
        elif t=='audio':
            part('headphone_jack','ring(1.76mm,2.04mm,2.91mm,0.055mm)','nickel',at(174.82),rotate)
        elif t=='hdmi':
            slab('hdmi_blade',1.06,10.81,.16,2.28,'ink',at(174.82,.09),rotate)
            for j in range(10):
                part('hdmi_contact'+str(j),'box(1.72mm,1.17mm,0.26mm)','gold',at(175.94,-.5,j-4.5),detail)
        else:
            slab('sd_gate',1.39,25.32,.42,.67,'gap',at(174.83,-.36),rotate)
    # Dark intake slots on the undercut of the lower case
    for j in range(3):
        slab(name+'_intake'+str(j),1.35,32,.59,.22,'shadow',(s*177.15,4.09,11+j*33.5),f'.rotate(z={-s*112}deg)')
# Vector mark inlaid in the outside of the lid. Trace the two closed contours.
from fontTools.ttLib import TTFont
from fontTools.pens.basePen import BasePen
font=TTFont('/System/Library/Fonts/SFNS.ttf')
gs=font.getGlyphSet()
class Mark(BasePen):
    def _moveTo(self,p):
        contours.append([p])
    def _lineTo(self,p):contours[-1].append(p)
    def _curveToOne(self,p,q,r):
        a=contours[-1][-1]
        for j in range(1,7):
            t=j/6;u=1-t
            self._lineTo(tuple(u**3*a[k]+3*u*u*t*p[k]+3*u*t*t*q[k]+t**3*r[k] for k in [0,1]))
    def _qCurveToOne(self,p,q):
        a=contours[-1][-1]
        for j in range(1,5):
            t=j/4;u=1-t
            self._lineTo(tuple(u*u*a[k]+2*u*t*p[k]+t*t*q[k] for k in [0,1]))
contours=[]
gs[font.getBestCmap()[0xf8ff]].draw(Mark(gs))
xs,ys=zip(*(p for loop in contours for p in loop))
scale=42.2/(max(ys)-min(ys))
for j,loop in enumerate(contours):
    if loop[-1]==loop[0]:loop.pop()
    p=[((.5*(max(xs)+min(xs))-x)*scale,(.5*(max(ys)+min(ys))-y)*scale) for x,y in loop]
    flat('apple_'+str(j),p,.115,'mirror',(0,-.076,0),lid)

(D.parent/'macbook-pro-16-m1-pro.mesh').write_text('\n'.join(out)+'\n')
