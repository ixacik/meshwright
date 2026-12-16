"""992 GT3 RS. Dimensions in mm, s aft from splitter. Run from any directory."""
from math import *
from pathlib import Path
from functools import lru_cache
import numpy as np
from scipy.interpolate import PchipInterpolator, CubicSpline, RectBivariateSpline
from scipy.sparse import coo_matrix
from scipy.optimize import root
D=Path(__file__).resolve().parent
L=4572
F,R=982,3439
out=['''asset GT3RS:
    include "materials/automotive.mesh"
    segments = 64
    triangle_budget = 1250000
    twill = material("#FAFAFF",1,0.24,albedo_map="rs992/Fabric004_1K-PNG_Color.png",normal_map="rs992/Fabric004_1K-PNG_NormalGL.png",roughness_map="rs992/Fabric004_1K-PNG_Roughness.png",metallic_map="rs992/Fabric004_1K-PNG_Metalness.png",normal_scale=0.37,tile=[57mm,57mm],clearcoat=0.85,clearcoat_roughness=0.17,source="ambientCG Fabric004 CC0")
    steel009 = material("#999B9F",0.86,0.85,normal_map="rs992/Metal009_1K-PNG_NormalGL.png",roughness_map="rs992/Metal009_1K-PNG_Roughness.png",metallic_map="rs992/Metal009_1K-PNG_Metalness.png",normal_scale=0.36,tile=[370mm,370mm],anisotropy=0.38,source="ambientCG Metal009 CC0")
    graphite = material("#FAFAFA",0.85,0.54,albedo_map="rs992/Metal009_1K-PNG_Color.png",normal_map="rs992/Metal009_1K-PNG_NormalGL.png",roughness_map="rs992/Metal009_1K-PNG_Roughness.png",normal_scale=0.3,tile=[170mm,170mm],source="ambientCG Metal009 CC0")
    fins = material("#08080A",0.56,0.19,size=[36mm,36mm],resolution=256,padding=0)
        .mask("radiator",rect=[[0.4,0.001],[0.61,0.999]],repeat=[6,1],color="#292C30",height=0.6mm)
        .mask("crossbars",rect=[[0.001,0.425],[0.999,0.56]],repeat=[1,3],color="#393A3D",height=1mm)
    duct_carbon = material("#17181C",0.48,0.12,finish="carbon_fiber",normal_scale=0.25,tile=[110mm,110mm],clearcoat=0.17,clearcoat_roughness=0.34)
    intake_mesh = material("#08090B",0.7,0.12,size=[225mm,255mm],resolution=512,padding=0)
        .mask("vertical",rect=[[0.43,0.001],[0.57,0.999]],repeat=[21,1],color="#26262A",height=0.8mm)
        .mask("ties",rect=[[0.001,0.455],[0.999,0.545]],repeat=[1,15],color="#222328",height=0.75mm)
    satin = material("#24252A",0.31,0.25,clearcoat=0.57,clearcoat_roughness=0.21)
    chalk = material("#F2F1EE",0.26,0.06,finish="paint",grain=0.018,normal_scale=0.13,clearcoat=1,clearcoat_roughness=0.105,tile=[65mm,65mm],orange_peel=0.08)
    carmine = material("#DA2029",0.26,0.36,clearcoat=0.94,clearcoat_roughness=0.17)
    ink = material("#07090C",0.88)
    glass = material("#101820",0.105,0.30,clearcoat=1,clearcoat_roughness=0.045)
    piano = material("#111114",0.21,0.23,clearcoat=0.85,clearcoat_roughness=0.14)
    meshblack = material("#1B1C1F",0.47,0.45)
    darkalloy = material("#44444A",0.28,0.82)
    rubber004 = material("#DAD6CB",0.96,0,albedo_map="rs992/Rubber004_1K-PNG_Color.png",normal_map="rs992/Rubber004_1K-PNG_NormalGL.png",roughness_map="rs992/Rubber004_1K-PNG_Roughness.png",normal_scale=0.19,tile=[350mm,350mm],source="ambientCG Rubber004 CC0")
    ruby = material("#8F0014",0.19,0.18,clearcoat=1)
    redled = material("#FC1024",0.23,emissive="#F80616")
    drl = material("#E0F4FF",0.17,emissive="#DDEEFF")
    projector = material("#375073",0.085,0.58,clearcoat=1)
    brass = material("#D5A344",0.28,0.74)
    amber = material("#D45605",0.28,0.35,size=[32mm,160mm],resolution=512,padding=0)
        .mask("reflectors",rect=[[0.06,0.08],[0.94,0.89]],repeat=[5,32],color="#FF950E",height=0.6mm,emissive="#802701")
        .mask("guide",path=[[0.30,0.09],[0.44,0.52],[0.55,0.91]],width=2.2mm,color="#FFB232",height=0.6mm,emissive="#CD5502")
''']
def fmt(x):
    return ('%.7f'%(x*.001)).rstrip('0').rstrip('.') if abs(x)>.00005 else '0'
def vec(p):return '['+','.join(map(fmt,p))+']'
def xyz(p):return vec((p[0],p[1],L/2-p[2]))
def emit(name,mat,shape,pos=None,rot=None,opts=''):
    a='    '+name+' = '+shape+'.material('+mat+')'
    if pos:a+='.offset('+xyz(pos)+')'
    if rot:a+='.rotate(['+','.join(str(round(v,5)) for v in rot)+'])'
    out.append(a+opts)
def save():
    tmp=D/'build.tmp'
    tmp.write_text('\n'.join(out)+'\n')
    tmp.replace(D.parent/'gt3rs.mesh')
def panel(name,mat,rows,b=(0,-6,0),opts=''):
    data=',\n        '.join('['+','.join(map(xyz,row))+']' for row in rows)
    emit(name,mat,'panel([\n        '+data+'], '+vec((b[0],b[1],-b[2]))+')',opts=opts)
def ring(name,mat,p,ri,ro,h,bev,rot,opts=''):
    emit(name,mat,'ring('+','.join(map(fmt,(ri,ro,h,bev)))+')',p,rot,opts)
def cyl(name,mat,p,r,h,bev=0,rot=None,opts='',n=None):
    emit(name,mat,'cylinder('+','.join(map(fmt,(r,h,bev)))+(',sides='+str(n) if n else '')+')',p,rot,opts)
def box(name,mat,p,w,h,d,b=0,rot=None,opts=''):
    emit(name,mat,'box('+','.join(map(fmt,(w,h,d,b)))+')',p,rot,opts)
# Closed section lofts. Map every station to the same spline knots, then
# offset the sampled curve along its planar normals to roll the edges.
def loop(points,n=4):
    pts=np.array([*points,points[0]],float)
    t=np.r_[0,np.cumsum(np.linalg.norm(np.diff(pts,axis=0),axis=1)**.55)]
    return CubicSpline(t,pts,bc_type="periodic")(np.concatenate([np.linspace(a,b,n,endpoint=False) for a,b in zip(t,t[1:])]))
def inset(p,d):
    tangent=np.roll(p,-1,axis=0)-np.roll(p,1,axis=0)
    normal=tangent[:,::-1]*[1,-1]
    normal*=np.sign(np.sum(p*normal))/np.linalg.norm(normal,axis=1)[:,None]
    return p-d*normal
def loft(name,m,sections,pos,rot):
    data=','.join('['+fmt(h)+',['+','.join(map(vec,p))+']]' for h,p in sorted(sections,key=lambda a:a[0]))
    emit(name,m,'profile_loft(['+data+'],smooth=false)',pos,rot)
def cross_loft(name,m,sections):
    # Section coordinates are [aft, height], expressed around a local
    # datum to preserve precision when tessellating very small fillets.
    x=sections[0][0]
    z,y=np.mean(sections[0][1],axis=0)
    loft(name,m,[(a-x,np.column_stack((y-p[:,1],z-p[:,0]))) for a,p in sections],(x,y,z),(0,0,-90))
def casting(name,m,q,x,width,outline,radius):
    p=loop(outline,5 if name.endswith('_pylon') else 4)
    sections=[]
    for a in seq(0,pi/2,4):
        inset_p=inset(p,radius*(1-sin(a)))
        for d in [1,-1]:
            sections.append((q*(x+d*(width/2-radius+radius*cos(a))),inset_p))
    cross_loft(name,m,sections)

def seq(a,b,n):return [a+(b-a)*i/n for i in range(n+1)]
def unit(n):return seq(0,1,n)
def interp(*pts):return PchipInterpolator(*zip(*pts))
def mix(a,b,t):return a+(b-a)*t
def G(x):return exp(-x*x)
def clamp(t):return min(1,max(0,t))
def smooth(t):
    t=clamp(t)
    return t*t*(3-2*t)
sides=[('port',1),('star',-1)]
# Station, half breadth, centre crown, peak shoulder, tangent to side.
table=[[55,886,502,532,490],[190,893,563,609,556],[400,904,634,724,643],[630,928,707,799,720],
[900,945,775,847,776],[1110,939,816,854,779],[1410,899,856,851,755],
[1660,882,866,848,736],[2120,870,865,855,732],[2500,880,873,869,747],
[2860,908,897,900,784],[3190,940,911,921,804],[3495,950,900,920,802],
[3810,939,882,897,774],[4140,918,850,858,752],[4370,902,826,829,742],[4510,883,805,804,720]]
curve=CubicSpline([r[0] for r in table],[r[1:] for r in table])
@lru_cache(None)
def st(s):return tuple(map(float,curve(s)))
def shift(s):return 350*max(0,(1060-s)/1005)**1.35-288*max(0,(s-3500)/1010)**1.25
def S(s,t):return s+shift(s)*(.38*t*t+.62*t**7)
@lru_cache(None)
def cross(s):
    w,c,h,y=st(s)
    return interp((0,c),(.35,c-4),(.56,c-13),(.67,c-9+(h-c)*.19),(.807,h-4),(.863,h),(.912,h-6),(.958,mix(h,y,.24)),(.988,mix(h,y,.54)),(1,y))
def base_deck(s,t,q=1):
    return (q*t*st(s)[0],float(cross(s)(abs(t))),S(s,abs(t)))
def nominal(z):
    a,b=55,4510
    for _ in range(24):
        m=(a+b)/2
        if S(m,1)<z:a=m
        else:b=m
    return (a+b)/2
@lru_cache(None)
def edge(z):
    a=nominal(z)
    return st(a)[0],st(a)[3]
def flank(z,y):
    w,h=edge(z)
    d=max(0,h-y)
    f=1-.84*G((z-F)/460)-.82*G((z-R)/520)
    return w+3*(1-exp(-d/28))-f*(.00019*d*d+17*G((d-440)/115)+7*G((d-68)/43))-max(0,d-510)*.12
def floor(z):return 154+46*smooth((z-3600)/622)
# A single quad cage spans the crown, front bumper and wheel flank.
# Shared vertices at the three-way corner are relaxed simultaneously.
# Keep the hood recesses and lamp trims out of the fairing solve.
interpFore=interp((0,0),(32,-20),(62,-26),(101,-18),(142,8),(167,30),(310,34),(420,8))
interpRear=interp((0,0),(34,-9),(76,-15),(120,-4),(175,26),(212,29),(246,15),(268,-21),(480,-53),(650,-75))
s0=nominal(607)
stations=seq(55,s0,29)[:-1]+seq(s0,1100,55)[:-1]+seq(1100,1474,30)[:-1]+seq(1474,3600,51)[:-1]+seq(3600,3713.05,8)[:-1]+seq(3713.05,4510,21)
ts=unit(60)[:-1]+[.991,.997,1]
def fair_front():
    # Smooth spanwise rails from hood valley to shoulder crown.
    top=[]
    for s in stations[:85]:
        w,c,h,y=st(s)
        f=CubicSpline([0,.33,.51,.59,.705,.806,.865,.923,.966,.991,1],
           [c,c-5,c-10,c-4+.09*(h-c),c+.56*(h-c),h-4,h,h-.084*(h-y),h-.29*(h-y),h-.62*(h-y),y],
           bc_type=((1,0),'natural'))
        top.append([mixvec((w*t,float(f(t)),S(s,t)),base_deck(s,t),smooth((s-875)/225)) for t in ts])
    top=np.array(top)
    face=np.array([[(x+t**6*(flank(405,mix(490,135,v))-886),y-v*(y-135),z+float(interpFore(v*(y-135)))*(1-t**6))
                    for t,(x,y,z) in zip(ts,top[0])] for v in unit(29)])
    side=np.array([[(flank(z,yy),yy,z) for yy in seq(y,135,29)] for x,y,z in top[:,-1]])
    return fair_corner(top,face,side,lambda y,z:smooth((1100-z)/340)*smooth((y-135)/68),54)
def fair_rear():
    def rear_station(s,t):
        x,y,z=base_deck(s,t)
        # Form the trailing kick in the panel, including the corner roll.
        rise=68*smooth((s-4160)/305)**2*smooth((.95-t)/.26)
        return x,y+rise,z
    top=np.array([[rear_station(s,t) for t in ts] for s in seq(4510,nominal(3833),42)])
    side=np.array([[(flank(z,yy),yy,z) for yy in seq(y,floor(z),29)] for x,y,z in top[:,-1]])
    face=np.array([[(x+t**6*(flank(4222,mix(720,200,v))-883),mix(y,200,v),
        z+float(interpRear(max(0,float(cross(4510)(t))-mix(y,200,v))))*(1-t**6))
        for t,(x,y,z) in zip(ts,top[0])] for v in unit(29)])
    return fair_corner(top,face,side,lambda y,z:smooth((z-3833)/200)*smooth((y-200)/90),30)
def fair_corner(top,face,side,rate,passes):
    span=len(top)-1
    idx=np.arange(top.shape[0]*len(ts)).reshape(top.shape[:2])
    nose=np.vstack([idx[0],np.arange(29*len(ts)).reshape(29,-1)+idx.size])
    wall=np.column_stack([idx[:,-1],np.vstack([nose[1:,-1],np.arange(span*29).reshape(span,29)+nose.max()+1])])
    points=np.vstack([top.reshape(-1,3),face[1:].reshape(-1,3),side[1:,1:].reshape(-1,3)])
    edges=[]
    for grid in [idx,nose,wall]:
        for g in [grid,grid.T]:
            edges.extend(zip(g[:-1].ravel(),g[1:].ravel()))
    a,b=np.unique(edges,axis=0).T
    i,j=np.r_[a,b],np.r_[b,a]
    mean=coo_matrix((1/np.bincount(i)[i],(i,j)),shape=(len(points),)*2).tocsr()
    weights=np.ones(len(points))
    weights[idx[-1]]=weights[wall[-1]]=0
    weights[nose[-1]]=weights[wall[:,-1]]=0
    weights*=np.array([rate(y,z) for x,y,z in points])
    degree=np.bincount(i)
    for _ in range(passes):
        delta=mean@points-points
        # The symmetry plane is a reflecting boundary.
        for center,adj in [(idx[:,0],idx[:,1]),(nose[:,0],nose[:,1])]:
            delta[center,0]=0
            delta[center,1:]=(delta[center,1:]*degree[center,None]+points[adj,1:]-points[center,1:])/(degree[center,None]+1)

        points+=.56*weights[:,None]*delta
    # Subsample both sides of each patch boundary along its common
    # tangent plane. A secant computed on just one side creases the paint.
    cap,front,side=points[idx],points[nose],points[wall]
    for outer,inner in [(front,side.transpose(1,0,2)),(cap,side)]:
        for i in range(2,len(outer)):
            amount=1-.86*smooth((i-1)/5)*smooth((span-i)/24)*smooth((len(outer)-1-i)/4)
            crossline=CubicSpline([-2,-1,0,1,2],np.vstack([outer[i,-3:],inner[i,1:3]]))
            outer[i,-2]=crossline(-amount)
            inner[i,1]=crossline(amount)
    return cap,front,side
def mixvec(a,b,u):return np.array(a)*(1-u)+np.array(b)*u
cage,bumper,cheek=fair_front()
surface=[RectBivariateSpline(stations[:85],ts,cage[:,:,j]) for j in range(3)]
@lru_cache(None)
def deck(s,t,q=1):
    if s>=1100:return base_deck(s,t,q)
    x,y,z=[float(f.ev(s,abs(t))) for f in surface]
    return q*copysign(x,t),y,z
# Each air outlet shares its parametric rails with the surrounding paint.
def bonnet(u,v):
    inner=.098+.047*v-.012*sin(pi*v)
    outer=.34+.136*v+.013*sin(pi*v)
    return 345+608*v+18*u**2,mix(inner,outer,u)
def gill(u,v):
    return 774+237*u+43*u*u+(261+14*u)*v,.947-.212*u+.006*v
def skin_uv(s,t):
    return .5+q*t*60/124,(29+np.interp(s,stations,seq(0,194,194)))/202
def slot(func):
    uv=[(.02,.04),(.09,.006),(.38,0),(.68,0),(.91,.006),(.98,.04),
        (1,.15),(1,.42),(1,.73),(.99,.92),(.94,.99),(.57,1),(.18,1),
        (.05,.98),(.008,.91),(0,.66),(0,.38),(0,.16)]
    return [skin_uv(*func(u,v)) for u,v in uv]
def socket_uv(u,v):
    return 320+213*v-54*u,.759+.156*u+.017*v
def lamp(u,v,d=0):
    x,y,z=deck(*socket_uv(u,v),q)
    return x,y+d,z
def region(name,points,opts):
    return '.region("'+name+'",['+','.join('[%.8f,%.8f]'%p for p in points)+'],'+opts+')'
pockets=''
for tag,q in sides:
    pockets+=region(tag+'_lamp',[skin_uv(*socket_uv(cos(a),sin(a))) for a in seq(0,2*pi,88)[:-1]],
        'depth=68mm,lip=4mm,edge_radius=2mm,gasket=6mm,rim=chalk,seal=seal_rubber,wall=piano')
    pockets+=region(tag+'_extractor',slot(bonnet),
        'smooth=true,depth=103mm,lip=5mm,edge_radius=1.8mm,rim=satin,wall=meshblack,floor=intake_mesh')
    pockets+=region(tag+'_wheel_vent',slot(gill),
        'smooth=true,depth=30mm,lip=2.8mm,edge_radius=1.2mm,rim=piano,wall=satin,floor=ink')
nose_rows=np.concatenate([bumper[:0:-1,:0:-1]*[-1,1,1],bumper[:0:-1]],axis=1)
assert np.all(nose_rows[:,62,0]==0)
upper=[*nose_rows, *[[deck(s,t) for t in [-t for t in ts[:0:-1]]+ts] for s in stations]]
panel('upper_shell','chalk',upper[:203],(0,-6,4),pockets)
trunk,tail,quarter_return=fair_rear()
transition=np.array([[base_deck(s,t) for t in ts] for s in seq(stations[173],nominal(3833),8)[:-1]])
# The last crown row fixes the common tangent at the deck split.
transition[1]=transition[0]+(transition[0]-np.asarray(upper[201])[62:])*(transition[1,0,2]-transition[0,0,2])/(transition[0,0,2]-upper[201][62][2])
rear_rows=np.concatenate([transition,trunk[::-1],tail[1:]],axis=0)
panel('tail_deck','chalk',np.concatenate([rear_rows[:,:0:-1]*[-1,1,1],rear_rows],axis=1),(0,-8,-4))

# Draw the side stripe and slanted GT3 RS characters in the door UVs.
letters=[
[(98,76),(52,76),(37,71),(27,58),(26,35),(35,25),(72,25),(72,40),(48,40),(48,59),(99,59),(99,15),(87,4),(73,0),(24,0),(7,8),(0,23),(0,68),(12,87),(34,98),(98,98)],
[(0,98),(94,98),(94,74),(61,74),(61,0),(32,0),(32,74),(0,74)],
[(0,98),(77,98),(93,91),(98,79),(98,65),(89,51),(98,43),(98,20),(90,7),(76,0),(0,0),(0,23),(63,23),(69,29),(69,36),(62,41),(25,41),(25,60),(63,60),(69,65),(69,71),(63,76),(0,76)],
[(0,0),(0,98),(76,98),(90,92),(98,81),(98,59),(89,47),(67,38),(101,0),(66,0),(31,41),(31,57),(63,57),(69,62),(69,70),(63,75),(27,75),(27,0)],
[(98,98),(22,98),(8,92),(0,80),(0,59),(8,47),(23,41),(66,41),(71,36),(71,28),(66,23),(0,23),(0,0),(77,0),(93,8),(99,20),(99,42),(89,55),(75,60),(32,60),(27,65),(27,71),(32,76),(98,76)]]
def decal(name,base,transform,white,red,stripe=True):
    out.append('    '+name+' = '+base)
    def paint(key,pts,col,width=0):
        points=','.join('[%.6f,%.6f]'%transform(x,y) for x,y in pts)
        stroke=',width='+fmt(width) if width else ''
        out.append('        .mask("'+key+'",polygon=['+points+'],color="#'+col+'"'+stroke+')')
    if stripe:paint('band',[(-89,-9),(666,-9),(669,65),(-93,65)],red)
    glyphs=[[(o+x+.47*y,y) for x,y in glyph] for o,glyph in zip([0,105,203,331,438],letters)]
    if stripe:
        for i,g in enumerate(glyphs):paint('keyline'+str(i),g,red,22)
        for i,g in enumerate(glyphs):paint('outline'+str(i),g,white,8)
    for i,g in enumerate(glyphs):paint('text'+str(i),g,white if stripe and i<3 else red)
for label,sign in sides:
    def door(u,v):
        z=2263+sign*(u-291)*1.8
        return (z-1357)/1688,(261+v*1.17+.026*(z-1560)-154)/(edge(z)[1]-154)
    decal('livery_'+label,'material("#F2F1EE",0.26,0.06,clearcoat=1,clearcoat_roughness=0.105,size=[1688mm,610mm],resolution=2048)',door,'F2F1EE','C51625')
decal('showplate','material("#EEEFED",0.35,size=[507mm,106mm],resolution=1024)',lambda u,v:(.24+u*.00092,.245+v*.0052),'FFFFFF','15171B',False)
for tag,q in sides:
    for i,(a,b,rad,cy) in enumerate([(405,F-375,0,0),(F-375,F+375,375,350),(F+375,R-394,0,0),(R-394,R+394,394,367),(R+394,4222,0,0)]):
        zs=seq(a,b,max(10,int((b-a)/28))) if not rad else [a+rad*(1-cos(t)) for t in seq(0,pi,60)]
        rows=[]
        for z in zs:
            lo=cy+sqrt(max(0,rad**2-(z-a-rad)**2)) if rad else floor(z)
            rows.append([(q*flank(z,y),y,z) for y in seq(lo,edge(z)[1],15)])
        if i==2:
            def intake_uv(z,y):
                return (z-1357)/1688,(y-154)/(edge(z)[1]-154)
            mouth=[(2804,510),(2808,553),(2880,698),(2926,739),(2989,745),
                   (3014,731),(3014,696),(2967,619),(2866,521),(2822,498)]
            cut=region(tag+'_intake',[intake_uv(*p) for p in mouth],
                'smooth=true,depth=64mm,lip=6mm,edge_radius=3mm,gasket=3mm,rim=chalk,wall=piano,floor=intake_mesh,seal=piano')
            handle=[(2395,685),(2413,672),(2491,673),(2588,677),(2616,685),
                    (2623,699),(2608,711),(2550,714),(2429,708),(2401,701)]
            cut+=region(tag+'_handle',[intake_uv(*p) for p in handle],
                'smooth=true,depth=21mm,lip=2mm,edge_radius=1mm,gasket=2mm,clearance=1mm,thickness=7mm,flush=1mm,rim=chalk,seal=piano,wall=ink,floor=ink,cover=chalk')
            def quarter(u,v):
                z=mix(a,b,u)
                y=mix(154,edge(z)[1],v)
                return q*flank(z,y),y,z
            panel(tag+'_haunch2','livery_'+tag,[[quarter(u,v) for u in unit(90)] for v in unit(42)],(-q*7,0,0),'.uv("wrap")'+cut)
            # Recessed latch pivots connect the flush handle to its carrier.
            for j,z in enumerate([2434,2584]):
                y=691+(z-2434)*.03
                cyl(tag+'_latch'+str(j),'meshblack',(q*(flank(z,y)-24),y,z),6,20,1,(0,0,-q*90),n=18)
        elif i==0:
            indicator=[(431,469),(443,459),(496,459),(552,465),(578,476),
                       (579,485),(566,491),(522,490),(462,482),(443,480)]
            cut=region(tag+'_repeater',[((y-135)/(edge(z)[1]-135),np.interp(nominal(z),stations[:30],unit(29))) for z,y in indicator],
                  'smooth=true,depth=16mm,lip=1.2mm,edge_radius=0.7mm,gasket=0.8mm,rim=piano,wall=darkalloy,seal=seal_rubber,floor=amber,cover=fluted_lens,thickness=3mm,flush=0.8mm')
            panel(tag+'_haunch0','chalk',cheek[:30,::-1]*[q,1,1],(-q*6,0,0),cut)
        elif i==1:
            # Follow the same shoulder through the wheel opening.
            rows=[]
            for n in range(29,85):
                z=S(stations[n],1)
                lo=350+sqrt(max(0,375**2-(z-F)**2))
                start=max(0,(cheek[n,0,1]-lo)/(edge(z)[1]-135))
                rows.append([tuple(q*p if j==0 else p for j,p in enumerate(
                    [np.interp(v,unit(29),cheek[n,:,k]) for k in range(3)])) for v in seq(start,min(start/2,1/29),15)+[0]])
            for ang in seq(acos((F-1100)/375),pi,29)[1:]:
                z=F-375*cos(ang)
                rows.append([(q*flank(z,y),y,z) for y in seq(350+375*sin(ang),edge(z)[1],16)])
            panel(tag+'_haunch1','chalk',rows,(-q*10,0,0))
        elif i==4:
            panel(tag+'_haunch4','chalk',quarter_return[::-1,::-1]*[q,1,1],(-q*6,0,0))
        else:
            panel(tag+'_haunch'+str(i),'chalk',rows,(-q*13,0,0))
    for label,z,r,w,x,rr in [('front',F,350,275,815,262),('rear',R,367,335,791,275)]:
        k=tag+'_'+label
        rot=(0,0,-q*90)
        ring(k+'_tire','rubber004',(q*(x-w/2),r,z),rr-9,r-.75,w,28,rot)
        ring(k+'_tread','tyre_tread',(q*(x-w/2+29),r,z),r-8,r,w-58,2,rot,'.uv("wrap",[18,1],rotate=90deg)')
        ring(k+'_rim','carmine',(q*(x+w/2-27),r,z),rr-15,rr+4,27,3,rot)
        cyl(k+'_disc','steel009',(q*(x+w/2-76),r,z),204 if z==F else 190,28,2,rot)
# Greenhouse stations run along the glass centre line.
# Both panes share a strictly concave graph in world coordinates.
# Monotone longitudinal rake integrated once gives continuous curvature.
rake=interp((1200,.665),(1550,.585),(1780,.508),(1960,.343),(2120,.142),
    (2310,.017),(2480,-.057),(2710,-.135),(2900,-.19),(3300,-.26),
    (3700,-.305),(4050,-.337),(4300,-.36))
integral=rake.antiderivative()
def roof(z):return 1282+float(integral(z)-integral(2350))
def crown(z,x):return roof(z)-.000145*x*x
def sideglass(z,y):
    h=y-860
    return 759-.385*h-.000257*h*h-.000038*(z-2340)**2+104*smooth((z-3380)/760)
@lru_cache(None)
def rail(z):
    offset=151*(1-smooth((z-1300)/830))-128*smooth((z-2870)/1240)
    a=z+offset
    x=640
    for _ in range(12):x=sideglass(a,crown(a,x))
    return x,offset
def cap(z,t):
    w,off=rail(z)
    x=w*t
    a=z+t*t*off
    return x,crown(a,x),a
def sail(z,u,q):
    x,y,a=cap(z,1)
    h=mix(y,773,u)
    return q*sideglass(a,h),h,a
for a,b in [(1220,2010),(2890,4210)]:
    # Negative definite Hessian guarantees one bow along every section.
    assert max(rake.derivative()(seq(a,b,500)))<0
    for z in seq(a,b,110):
        x,y,v=cap(z,1)
        assert abs(sideglass(v,y)-x)<.01
for name,a,b,m in [('windshield',1220,2010,'glass'),('roof',2010,2890,'chalk'),('backlight',2890,3890,'glass'),('shroud',3890,4210,'chalk')]:
    panel(name,m,[[cap(z,t) for t in seq(-1,1,64)] for z in seq(a,b,52)])
for tag,q in sides:
    panel(tag+'_pillar','chalk',[[sail(z,u,q) for u in unit(15)] for z in seq(1220,4210,106)],(-q*7,0,0))

# Running gear. Spoke paths local to the forged centre, +Y outward.
def blade(name,mat,path,sizes,up=(0,0,1),opts=''):
    p=','.join(vec(v) for v in path)
    sec=','.join('[%.4f,%s]'%(i/(len(sizes)-1),vec(v)) for i,v in enumerate(sizes))
    emit(name,mat,'profile_sweep(['+p+'],['+sec+'],up='+str(list(up))+')',opts=opts)
def tube(name,mat,pts,r,opts=''):
    emit(name,mat,'sweep(['+','.join(map(xyz,pts))+'],'+fmt(r)+')',opts=opts)
for tag,q in sides:
    for label,z,r,w,x,rr,br in [('front',F,350,275,815,262,204),('rear',R,367,335,791,275,190)]:
        k=tag+'_'+label
        rot=(0,0,-q*90)
        def loc(d):return (q*(x+w/2+d),r,z)
        ring(k+'_barrel','graphite',loc(-w+14),rr-17,rr,w-29,3,rot)
        ring(k+'_lip','carmine',loc(-14),rr-10,rr+9,15,3.8,rot)
        ring(k+'_bead','seal_rubber',loc(-11),rr+8,rr+21,10,3,rot,'.detail()')
        ring(k+'_stamp','rubber004',loc(-1),rr+24,rr+27,2,0.65,rot,'.detail()')
        ring(k+'_hat','darkalloy',loc(-51),44,108,14,2,rot)
        cyl(k+'_hub','carmine',loc(-47),64,33,6,rot)
        cyl(k+'_nut','piano',loc(-18),46,22,2,rot,n=12)
        ring(k+'_clamp','darkalloy',loc(2),26,38,5,1.3,rot)
        cyl(k+'_cap','piano',loc(3),26,5,1,rot)
        ring(k+'_pinstripe','polished_aluminium',loc(7),22,23.5,1,0.3,rot,'.detail()')
        # Axle stub joins brake bell, bearing and hub.
        cyl(k+'_axle','ink',(q*505,r,z),78,x+w/2-548,3,rot)
        for hand,d in [('cw',1),('ccw',-1)]:
            blade(k+'_'+hand,'carmine',[(0,-21,0),(31,-15,d*7),(61,-7,d*22),(106,-3,d*43),(rr-62,-8,d*78)],
                  [(39,39,9),(22,32,5),(15,26,4),(14,24,3),(20,21,4)],
                  opts='.attach('+k+'_hub.top).radial(5,43mm,18deg)')
        # Wheel valve, lock serrations and concentric bead lines.
        emit(k+'_valve','seal_rubber','cylinder(6mm,14mm,1mm,sides=12)',opts='.attach('+k+'_rim.top).offset(y=-12mm).radial(1,'+fmt(rr-9)+',64deg).detail()')
        emit(k+'_splines','darkalloy','box(4mm,5mm,5mm)',opts='.attach('+k+'_nut.top).offset(y=-4mm).radial(12,43mm,15deg).detail()')
        ring(k+'_mold','tyre_rubber',loc(-.7),rr+41,rr+42.5,1.1,0,rot,'.detail()')
        for j in range(5):
            emit(k+'_drills'+str(j),'ink','cylinder(3.35mm,1.2mm,sides=8)',opts='.attach('+k+'_disc.top).offset(y=-0.8mm).radial(24,%dmm,%ddeg).detail()'%(br-11-j*15,2*j))
        emit(k+'_fixings','brushed_aluminium','cylinder(5mm,3mm,sides=6)',opts='.attach('+k+'_hat.top).offset(y=-1mm).radial(12,93mm).detail()')
        # Rotor-relative castings. The pad follows the swept annulus,
        # two bridges straddle the disc with a service opening between them.
        face=x+w/2
        hand=1 if z==F else -1
        span=.655 if z==F else .603
        def radial(t,rho):
            return z+hand*rho*cos(t),r+rho*sin(t)
        def shoe(label,mat,axial,width,pts,fillet):
            casting(k+'_'+label,mat,q,face+axial,width,[radial(t*span,br+d) for t,d in pts],fillet)
        pad=[(-.86,-56),(-.85,-23),(-.74,-9),(-.42,-6),(0,-5),(.42,-6),(.74,-9),(.85,-23),(.86,-56),(.65,-64),(0,-64),(-.65,-64)]
        shell=[(-.98,-1),(-.90,10),(-.59,14),(-.34,10),(0,9),(.34,10),(.59,14),(.9,10),
               (.98,-1),(.98,-28),(.86,-51),(.77,-62),(.56,-68),(.34,-64),(.18,-69),
               (0,-72),(-.18,-69),(-.34,-64),(-.56,-68),(-.77,-62),(-.91,-45),(-.98,-24)]
        for j,d in enumerate([-1,1]):
            shoe('pad'+str(j),'graphite',-62+d*18,8,pad,1.3)
            shoe('casting'+str(j),'caliper_red',-62+d*27,12,shell,3.8)
            shoe('bridge'+str(j),'caliper_red',-62,61,[(d*t,dr) for t,dr in [(.37,9),(.46,17),(.69,19),(.87,14),(.89,6),(.76,3),(.52,3)]],1.7)
            zz,yy=radial(d*.75*span,br-28)
            ring(k+'_bolt_seat'+str(j),'darkalloy',(q*(face-30),yy,zz),4.3,8.5,2,.6,rot)
            cyl(k+'_tie'+str(j),'brushed_aluminium',(q*(face-30),yy,zz),4.6,3,.4,rot,n=6)
        shoe('spine','caliper_red',-29,6,[(-.61,-41),(-.61,-22),(-.46,-18),(0,-21),(.46,-18),(.61,-22),(.61,-41),(.45,-47),(0,-48),(-.45,-47)],1.8)
        for j,t in enumerate([-.19,.19]):
            zz,yy=radial(t*span,br+6)
            cyl(k+'_pin'+str(j),'steel009',(q*(face-90),yy,zz),3,60,.75,rot,n=16)

        # Closed dark wells under both fenders.
        panel(k+'_liner','wheel_well_felt',[[(q*512,y,z+side*sqrt(max(1,(r+30)**2-(y-r)**2))) for side in seq(-1,1,16)] for y in seq(134,2*r+29,44)],(-q*28,0,0))
        rad=r+(25 if z==F else 27)
        for j,(aa,bb) in enumerate([(0,.5*pi),(.5*pi,pi)]):
            arc=seq(aa+.0004,bb-.0004,36)
            panel(k+'_well'+str(j),'wheel_well_felt',[[(q*xw,r+(rad+1)*sin(v),z-(rad+1)*cos(v)) for xw in seq(490,930,8)] for v in arc],(0,6,-3 if j==0 else 3))
        for j,d in enumerate([-1,1]):
            a=z+d*rad
            panel(k+'_return'+str(j),'ink',[[(q*xx,y,a) for xx in (491,928)] for y in [floor(a),r+5]],(0,0,d*6))
box('belly','ink',(0,133,2270),1060,303,3800,52)
for name,a,b in [('chin',407,F-374),('rocker',F+374,R-392),('diffuser',R+392,4221)]:
    box(name+'_infill','ink',(0,155,(a+b)/2),1590,280,b-a,25)
# Black ceramic borders wrap the front and back panes.
for name,a,b in [('front',1230,2010),('back',2890,3890)]:
    for j,z in enumerate([a,b-26]):
        panel(name+'_frit'+str(j),'piano',[[(x,y+2,s) for x,y,s in [cap(z+dz,t) for t in seq(-1,1,64)]] for dz in [0,26]],(0,-3,0))
for tag,q in sides:
    # Upper rail turns continuously downward into a tangent end radius.
    def rails(z,margin=0):
        x,y,a=cap(z,1)
        bottom=860+(a-1490)*.023+.000009*max(0,a-2250)**2
        top=y-23-.000125*max(0,a-2490)**2
        return top-margin,bottom+margin
    # A monotonic rake avoids a hook in the trailing quarter light.
    samples=seq(2670,3350,160)
    rake_side=np.diff([rails(z)[0] for z in samples])/np.diff([cap(z,1)[2] for z in samples])
    assert np.max(np.diff(rake_side))<0
    for name,m,a,b,d,margin in [('outline','seal_rubber',1348,3393,4,0),('glazing','glass',1400,3357,7,13),('post','piano',2660,2750,10,2)]:
        def window(z,v):
            if name=='post':z-=v*87
            s=cap(z,1)[2]
            top,bottom=rails(z,margin)
            r=1-sqrt(1-clamp((z-b+40)/40)**2)
            yy=mix(top,bottom,v)+r*(2*v-1)*((rails(b,margin)[0]-rails(b,margin)[1])/2-2) if name!='post' else mix(top,bottom,v)
            return q*(sideglass(s,yy)+d),yy,s
        zz=seq(a,b-40,94)[:-1]+[b-40+40*sin(t) for t in seq(0,pi/2,12)] if name!='post' else seq(a,b,5)
        assert rails(b,margin)[0]>rails(b,margin)[1]
        panel(tag+'_'+name,m,[[window(z,v) for v in unit(12)] for z in zz],(-q*5,0,0))
    for name,a,b in [('front',1220,2010),('rear',2890,3890),('rain',2010,2890)]:
        panel(tag+'_'+name+'_reveal','piano' if name!='rain' else 'seal_rubber',[[ (x,y+3,s) for x,y,s in (cap(z,t*q) for t in ([.955,.98,1] if name!='rain' else [.991,1]))] for z in seq(a,b,38)],(0,-5,0))
    # Roof air guides
    panel(tag+'_strake','twill',[[ (x,y+4+31*sin(pi*u)**.45,s) for x,y,s in [cap(mix(2410,2950,u),q*t) for t in [.793,.812]]] for u in unit(28)],(0,-35,0))

# Fascias return around the corners to the same point as the side skins.
def end(x,y,rear=False):
    a=4510 if rear else 55
    w=st(a)[0]
    t=min(1,abs(x)/w)
    h=float(cross(a)(t))
    if rear:
        off=interpRear(h-y)
    else:
        off=interpFore(h-y)
    return S(a,t)+float(off)*(1-t**6)
for rear,prefix,a in [(False,'nose',55),(True,'tail',4510)]:
    w=st(a)[0]
    def face(x,y,off=0):return x,y,end(x,y,rear)+(off if rear else -off)

    if not rear:
        # Carbon horseshoe surrounds the single centre radiator.
        def lower(x,y,d):return face(x,y,d+13+21*(1-smooth((y-165)/180)))
        for name,m,ys,widths,dep in [
              ('valance','twill',[146,157,184,314,346,363,372],[833,806,792,706,683,650,599],3),
              ('grille_surround','grained_plastic',[151,161,182,285,320,334,342],[503,546,559,542,519,487,398],26),
              ('radiator','fins',[164,169,185,284,311,320,324],[484,517,530,518,501,474,420],29)]:
            panel(name,m,[[lower(t*w,y,dep) for t in seq(-1,1,62)] for y,w in zip(ys,widths)],(0,0,20),'.uv("wrap",[23,5])' if name=="radiator" else "")
        for tag,q in sides:
            for j,(m,x1,x2,y,d) in enumerate([('piano',419,700,365,25),('darkalloy',463,681,372,31),('drl',478,673,376,34)]):
                panel(tag+'_running'+str(j),m,[[face(q*mix(x1,x2,t),y+v*[33,17,7][j]+6*t,d) for t in unit(15)] for v in [0,1]],(0,0,12))
            for j in range(3):
                panel(tag+'_airfoil'+str(j),'meshblack',[[lower(q*mix(546,750-j*26,t),201+j*47+u*7+6*t,12) for t in unit(12)] for u in [0,1]],(0,0,18))
        # Splitter rolled leading edge.
        panel('splitter','twill',[[ (t*936,127+15*u+9*t**4,mix(-11+321*t*t+52*t**8,535,u)) for t in seq(-1,1,94)] for u in unit(5)],(0,-22,0))
        panel('blade_edge','seal_rubber',[[ (t*936,107+9*t**4+v*22,-11+321*t*t+52*t**8) for t in seq(-1,1,94)] for v in [0,1]],(0,0,12))
    else:
        for name,m,ys,widths,d in [
            ('rear_undertray','grained_plastic',[190,212,291,450,478,498,514],[839,844,802,731,694,646,572],9),
            ('garnish','piano',[696,707,726,765,787,793],[670,777,834,873,857,791],12),
            ('ruby_strip','ruby',[747,753,772,779],[788,832,861,830],20),
            ('signature','redled',[757,767],[829,851],24)]:
            panel(name,m,[[face(t*w,y+be*t*t,d) for t in seq(-1,1,84)] for y,w in zip(ys,widths) for be in [16 if y>680 else -8]],(0,0,-15))
        for tag,q in sides:
            for j,(start,stop,y,h,m) in enumerate([(448,795,716,8,'darkalloy'),(493,814,730,6,'ruby'),(578,786,352,25,'ruby'),(597,764,360,7,'redled')]):
                panel(tag+'_reflector'+str(j),m,[[face(q*mix(start,stop,t),y+u*h+17*t**4,18+j) for t in unit(16)] for u in [0,1]],(0,0,-22))
        box('registration_trim','piano',(0,327,4479),560,149,37,11)
        panel('registration','showplate',[[ (x,y,4502) for x in [253,-253]] for y in [351,458]],(0,0,-8),'.uv("wrap")')
        for tag,q in sides:
            ring(tag+'_tip','graphite',(q*65,239,4556),51,60,219,3,(90,0,0))
            ring(tag+'_throat','satin',(q*65,239,4554),48,52,68,1.4,(90,0,0))
            ring(tag+'_rolled','brushed_aluminium',(q*65,239,4561),51.5,58,14,2,(90,0,0))
            cyl(tag+'_exhaust','ink',(q*65,239,4492),52,61,1,(90,0,0))
        panel('venturi','twill',[[ (t*875,110+99*u+18*t*t,mix(3870,4500-235*t**4,u)) for t in seq(-1,1,54)] for u in unit(6)],(0,-18,0))
        for j,x in enumerate([-614,-490,-360,-188,188,360,490,614]):
            def diffuser_fin(u,v):
                span=4540-231*(x/875)**4
                s=mix(3920+23*(1-v),span-23*(1-v)**3,u)
                upper=134+93*u+9*(1-(x/800)**2)
                lower=109+24*u+14*u**4+13*(1-u)**5
                return x*(1+.053*u*u)+copysign(8*sin(pi*u)*(1-v),x),mix(lower,upper,v),s
            panel('fence'+str(j),'twill',[[diffuser_fin(u,v) for u in unit(26)] for v in unit(8)],(-7,0,0))


def lifted(p,d):return p[0],p[1]+d,p[2]
for tag,q in sides:
    def surround(name,m,sections):
        panel(tag+'_'+name,m,[[lamp(r*cos(a),r*sin(a),d) for a in seq(0,2*pi,100)] for r,d in sections],(0,-4,0))
    def cap_disk(name,m,fn,b,n=30):
        panel(tag+'_'+name,m,[[fn(u*sqrt(1-.5*v*v),v*sqrt(1-.5*u*u)) for u in seq(-1,1,n)] for v in seq(-1,1,n)],b)
    surround('socket','piano',[(1,-9),(.94,-7),(.91,-10),(.84,-33),(.79,-37),(.68,-86)])
    surround('bezels','darkalloy',[(.92,-9),(.895,-11),(.855,-19),(.842,-25)])
    surround('light_ring','polished_aluminium',[(.883,-11),(.868,-13),(.864,-17)])
    cap_disk('bucket','ink',lambda u,v:lamp(.88*u,.88*v,-60-51*(1-u*u-v*v)),(0,-6,0))
    # Forward-facing projector barrel and aspherical optical surface.
    # Check the sloping cover over the leading edge of each bezel.
    def clearance(z,radius,a):
        x=683+radius*sin(a)
        uv=root(lambda uv: (q*lamp(*uv)[0]-x,lamp(*uv)[2]-z), [0,0])
        assert uv.success and np.linalg.norm(uv.x)<.951
        return lamp(*uv.x)[1]+19*(1-np.dot(uv.x,uv.x)/.951**2)-5-616-radius*cos(a)
    if q==1:
        assert min(clearance(z,r,a) for z,r in [(400,58),(394,51),(387,44),(387,38)] for a in seq(-pi,pi,72))>5

    for j,(m,ri,ro,z,h) in enumerate([('meshblack',39,58,509,109),('darkalloy',37,51,413,19),
            ('polished_aluminium',36,44,404,17),('piano',32,38,406,19)]):
        ring(tag+'_barrel'+str(j),m,(q*683,616,z),ri,ro,h,2,(90,0,0))
    cap_disk('optic','projector',lambda u,v:(q*(683+33*u),616+33*v,387-16*(1-u*u-v*v)),(0,0,14),22)
    for i,(cx,cy) in enumerate([(-.48,.46),(.48,.46),(-.49,-.41),(.49,-.41)]):
        for j,(m,w,h,d) in enumerate([('darkalloy',.206,.125,-29),('polished_aluminium',.17,.094,-23),('drl',.135,.059,-18)]):
            def element(v,u):
                a=u*sqrt(1-.73*v**6)
                return lamp(cx+w*a,cy+h*v+.016*a,d-6*a*a-3*v*v)
            panel(tag+'_led'+str(i)+'_'+str(j),m,[[element(v,u) for u in seq(-1,1,9)] for v in seq(-1,1,8)],(0,-26,0))
    cap_disk('cover','headlight_lens',lambda u,v:lamp(.951*u,.951*v,19*(1-u*u-v*v)-2),(0,-3,0),32)
    # Exit ramp rises aft from the exposed core. Recessed stators on
    # the forward face turn the flow, leaving a gap between each pair.
    def outlet(u,v,d):
        return lifted(deck(*bonnet(u,v),q),d)
    panel(tag+'_duct','duct_carbon',[[outlet(u,v,-95+95*smooth((v-.26)/.76)-8*sin(pi*u))
           for u in seq(.002,.998,24)] for v in seq(.35,1,39)],(0,-7,0))
    for j in range(5):
        def stator(u,t):
            v=.085+j*.066+.03*t+.012*sin(pi*u)
            return outlet(u,v,-75+25*t+6*j+4*sin(pi*t))
        panel(tag+'_stator'+str(j),'meshblack',[[stator(u,t) for u in seq(.006,.994,21)] for t in unit(7)],(0,-5,0))
    # Rounded asymmetric guide sections with a return to the duct wall.
    for j,d in enumerate([1,-1]):
        def guide(v,w,h):
            reach=sin(pi*v)**1.35
            u=j+d*(w*(.35+.65*reach)-.015*reach+.046*exp(-((v-.025)/.042)**2)+.052*exp(-((v-.975)/.045)**2))
            return outlet(u,v,1.5+h*(2+(53 if not j else 24)*reach)-6*(1-smooth(min(v,1-v)/.065)))
        profile=[(-.015,-.2),(-.012,.03),(-.001,.23),(.017,.84),(.024,.97),(.033,1),(.046,.95),(.058,.79),(.067,.42),(.069,-.46)]
        panel(tag+'_guide'+str(j),'twill',[[guide(v,w,h) for w,h in profile] for v in seq(.025,.975,53)],(0,-9,0))
    # Hood shut line and front shoulder gills.
    panel(tag+'_shut','seal_rubber',[[lifted(deck(s,q*(.483+.126*(s-68)/1240+d)),2.2) for d in [0,.0036]] for s in seq(68,1307,109)],(0,-3,0))
    # Each wheelhouse blade is set down inside the pocket at the
    # leading edge and curls up into a thin exposed trailing edge.
    for j in range(3):
        def louver(u,t):
            v=.05+j*.305+.223*t+.023*sin(pi*u)
            reach=sin(pi*u)**.7
            height=-17+19*t+reach*(18*sin(pi*.73*t)+9*t)
            return lifted(deck(*gill(u,v),q),height)
        panel(tag+'_louvre'+str(j),'twill',[[louver(u,t) for t in unit(14)] for u in unit(34)],(0,-4,0))
        for e,u in enumerate([.027,.958]):
            panel(tag+'_tab'+str(j)+'_'+str(e),'satin',[[louver(a,t) for t in seq(.05,.94,9)] for a in [u,u+.02]],(0,-35,0))

panel('bonnet_edge','seal_rubber',[[lifted(deck(s,t),1.6) for t in seq(-.485,.485,47)] for s in [66,70]],(0,-3,0))
# Porsche shield
for i,(m,w,d) in enumerate([('piano',35,3),('brass',32,6)]):
    panel('crest'+str(i),m,[[lifted(deck(202+u*87,w*v*scale/890),d) for v in seq(-1,1,6)] for u,scale in [(0,.05),(.14,.57),(.35,.91),(.53,.98),(.94,1),(1,.57)]],(0,-5,0))
for j in range(3):
    panel('enamel'+str(j),'ruby' if j!=1 else 'piano',[[lifted(deck(s,t),8) for t in [-.028,.028]] for s in [234+j*13,240+j*13]],(0,-3,0),'.detail()')

# Slotted two-element aerofoil. Analytic thickness around a camber line
# and a finite trailing edge, with independent incidence and spanwise sweep.
for name,z,w,h,rise,camber,thick in [('plane',4020,261,1166,35,12,30),('flap',4181,269,1232,70,9,23)]:
    def aerofoil(t):
        def section(a):
            u=.5-.5*cos(a)
            dy=thick*5*(.2969*sqrt(u)-.126*u-.3516*u*u+.2843*u**3-.1015*u**4)+1.4*u
            return z+w*u+23*t*t,h-11*t*t+rise*u+4*camber*u*(1-u)+copysign(dy,a)
        return np.array([section(a) for a in seq(-pi,pi,76)])
    cross_loft('wing_'+name,'satin',[(906*t,aerofoil(t)) for t in seq(-1,1,28)])
for tag,q in sides:
    def sidepatch(name,m,rows,depth=16):
        panel(tag+'_'+name,m,[[(q*x,y,z) for x,y,z in row] for row in rows],(-q*depth,0,0))
    def cast(name,m,x,w,outline,r):
        casting(tag+'_'+name,m,q,x,w,outline,r)
    endplate=[(3987,1136),(3999,1121),(4053,1115),(4150,1120),(4293,1141),(4419,1183),(4488,1233),
              (4501,1266),(4494,1305),(4470,1319),(4386,1320),(4267,1308),(4164,1282),(4081,1240),(4019,1189)]
    cast('wing_end','satin',906,21,endplate,4)
    def inset_face(d):
        p=loop(endplate)-[4240,1220]
        p[:,1]-=.22*p[:,0]
        p*=[1-d/256,1-d/82]
        p[:,1]+=.22*p[:,0]
        return p+[4240,1220]
    cross_loft(tag+'_wing_inset','chalk',[(q*x,inset_face(d)) for x,d in [(915,14),(917,14.4),(918,15.3),(918.5,17)]])
    # Continuous swan neck swept over the mainplane. The lower return
    # and the brace meet the upright below the shoulder.
    neck=[(3694,864),(3706,916),(3775,997),(3887,1123),(3955,1208),(3997,1238),
          (4053,1244),(4091,1230),(4101,1198),(4091,1186),(4056,1183),
          (4041,1196),(4024,1202),(3996,1186),(3962,1126),(3908,1001),(3872,893),(3833,861)]
    cast('pylon','satin',444,37,neck,4)
    cast('brace','meshblack',444,25,[(3964,1158),(3975,1175),(3992,1162),(4021,1060),(4088,893),(4111,852),(4065,848),(4031,933),(3988,1081)],3)
    cast('hinge','darkalloy',444,28,[(4160,1192),(4182,1190),(4229,1194),(4248,1213),(4239,1232),(4210,1227),(4185,1215)],1.2)
    for j,(z,y) in enumerate([(4040,1222),(4074,1204),(3953,1164),(3820,966),(4223,1212)]):
        a=462 if j!=4 else 457
        ring(tag+'_seat'+str(j),'darkalloy',(q*a,y,z),5,10,3,1,(0,0,-q*90),'.detail()')
        cyl(tag+'_pivot'+str(j),'brushed_aluminium',(q*(a-2),y,z),5,6,.5,(0,0,-q*90),'.detail()',6)
    # Shield and guide vanes outside the wheel housings.
    for j,(x,a,b,h) in enumerate([(939,402,585,455),(949,1344,1510,553),(949,3825,4016,587)]):
        sidepatch('aero'+str(j),'twill',[
            [(x-22*v**3+7*sin(pi*u)-25*u**3-7*sin(pi*v)-14*v**5,mix(122,h,v),mix(a-(28 if j else -90)*v,b-(57 if j else -20)*v,u)+29*v**8*(1-2*u)) for u in unit(6)] for v in unit(13)],20)
        # Hidden return closes the blade against the flank inside the visible edge.
        sidepatch('apron'+str(j),'grained_plastic',[
            [(mix(x-24-15*v,796,u),mix(119,h-87,v),mix(b-38,a+66,u)+v*(-21 if j else 34)) for u in unit(6)] for v in unit(7)],14)
    # Side sill with a swept waist and a thin reflective break.
    panel(tag+'_skirt','twill',[[ (q*mix(733,915-19*sin(pi*u),v),139+14*v+10*sin(pi*u),mix(1365,3051,u)) for v in unit(5)] for u in unit(34)],(0,-44,0))
    panel(tag+'_sill','chalk',[[ (q*mix(742,flank(z,187)+9,v),170+28*v*v,z) for v in unit(6)] for z in seq(1370,3052,47)],(0,-42,0))
    def side(z,y,d=0):return flank(z,y)+d,y,z
    # Door shut lines meet the jamb at the shoulder.
    def shut(name,keys):
        c=interp(*keys)
        sidepatch(name,'seal_rubber',[[side(float(c(y))+u,y,2.1) for u in [-2,2]] for y in [mix(keys[0][0],keys[-1][0],v**1.5) for v in unit(79)]],4)
    shut('leading',[(224,1574),(361,1543),(541,1534),(716,1551),(edge(1552)[1]+2,1552)])
    shut('trailing',[(224,2333),(231,2395),(255,2493),(328,2582),(573,2690),(716,2696),(edge(2693)[1]+2,2693)])
    sidepatch('rocker_seam','seal_rubber',[[side(z,y,2) for z in seq(1574,2334,34)] for y in [222,226]],4)

    # Two branches share a mounting shoe and support an asymmetric
    # shell. Leading nose, crown, chine and glass lip use common stations.
    for j in [0,1]:
        path=[(q*x,y,L/2-s) for x,y,s in [(765,829,1730+j*46),(789,852,1734+j*53),(817,889,1737+j*66),(855,914,1748+j*55)]]
        blade(tag+'_stem'+str(j),'piano',path,[(44,46,9),(20,28,8),(15,23,6),(26,35,8)],(0,0,1))
    # s, centre x, half breadth, parting line height, upper and lower reach
    sections=[(1670,873,6,946,2,2),(1674,875,36,945,13,10),(1685,879,68,943,26,17),
              (1714,884,100,940,47,30),(1755,889,119,937,63,38),(1798,891,122,935,70,42),
              (1823,892,121,934,70,41),(1830,892,120,934,69,40)]
    fair=CubicSpline([r[0] for r in sections],[r[1:] for r in sections])
    def housing(s,upper):
        x,w,y,h,b=fair(s)
        profile=([(-1,0),(-.95,.32),(-.77,.68),(-.42,.91),(.03,1),(.48,.95),(.83,.71),(.977,.34),(1,0)] if upper else
                 [(-1,0),(-.89,-.42),(-.68,-.79),(-.42,-.97),(.04,-1),(.51,-.89),(.86,-.57),(.98,-.21),(1,0)])
        knots=np.array(profile)
        uv=CubicSpline(range(len(knots)),knots)(seq(0,len(knots)-1,32))
        return np.array([(q*(x-890+w*u),y-940+v*(h if upper else b)+w*.03*u) for u,v in uv])
    def half_shell(s,upper):
        p=housing(s,upper)
        return np.vstack([p,[mix(p[-1],p[0],u) for u in seq(0,1,10)[1:-1]]])
    for upper,m in [(True,'chalk'),(False,'piano')]:
        loft(tag+('_mirror' if upper else '_housing'),m,[(s-1670,half_shell(s,upper)) for s in [1670.0,1670.75,1672]+seq(1674,1830,30)],(q*890,940,1670),(-90,0,0))
    rim=np.vstack([housing(1830,True),housing(1830,False)[-2:0:-1]])
    def reveal(d):return (rim-[0,8])*[1-d/94,1-d/58]+[0,8]
    def rimpoint(p,d):
        return q*890+p[0],940+p[1],1830+d
    panel(tag+'_mirror_return','piano',[[rimpoint(p,d) for p in np.vstack([reveal(a),reveal(a)[:1]])]
          for a,d in [(0,2),(1,5),(3,7),(7,8),(10,6),(11,3)]],(0,0,-9))
    loft(tag+'_silver','reflector_chrome',[(0,reveal(9)),(3,reveal(10))],(q*890,940,1830),(-90,0,0))

# Engine cover ribs pick up the rear glass rake. The return eases back
# to the integrated deck lip. Both heeled ends sit below the rib crest.
def screen(t,u,lift=0):
    x=587*t
    z=3893+357*u-81*t*t
    return x,crown(z,x)+7+smooth((u-.5)*2)*(8+13*t*t)+lift,z
panel('engine_screen','ink',[[screen(t,u) for t in seq(-1,1,58)] for u in unit(25)],(0,-29,0))
for i in range(-10,11):
    t=i/11
    def rib(u,v):
        h=2+smooth(u/.10)*smooth((1-u)/.11)*(14+6*sin(pi*u))
        return screen(t+.017*v,u,h-4*(1-sqrt(1-v*v)))
    panel('slat'+str(i+10),'meshblack' if i else 'ruby',[[rib(u,sin(a)) for a in seq(-pi/2,pi/2,6)] for u in unit(33)],(0,-22,0))
panel('brake_light','redled',[[screen(v,u,19+6*sin(pi*u)) for v in [-.008,.008]] for u in seq(.14,.86,23)],(0,-4,0))

# Wrap panel gaps over the shoulder and carry them up to the glass.
for tag,q in sides:
    for label,z,stop in [('front',1552,.84),('back',2693,.85)]:
        def jamb(t,d):
            x,y,a=deck(z+(1-t)*(-214 if label=='front' else -115)+d,t,q)
            return x+q*2.2*smooth((t-.927)/.06),y+1.9*smooth((1-t)/.034),a
        panel(tag+'_'+label+'_jamb','seal_rubber',[[jamb(t,d) for t in seq(stop,1,40)] for d in [-2,2]],(-3*q,-4,0))
    # Wheel-arch edge roll.
    for k,r,z,rad in [('fore',350,F,375),('aft',367,R,394)]:
        def arch(t,b):
            y=r+(rad+b)*sin(t)
            s=z+(rad+b)*cos(t)
            return q*(flank(s,y)+2.5*sin(b*pi/16)),y,s
        panel(tag+'_'+k+'_arch','chalk',[[arch(a,b) for b in [0,3,7,11,16]] for a in seq(.017,pi-.017,80)],(-q*7,0,0))
    # Wiper blades, arms and pivots tuck into the cowl.
    def wipe(x,z,d):return x,crown(z,x)+d,z
    panel(tag+'_blade','seal_rubber',[[wipe(q*mix(30,610,u),1347+128*u*u+v,11) for u in unit(29)] for v in [0,12]],(0,-12,0))
    panel(tag+'_arm','piano',[[wipe(q*mix(567,266,u),1410-43*u+v,17) for u in unit(16)] for v in [0,14]],(0,-13,0))
    cyl(tag+'_knuckle','meshblack',wipe(q*563,1410,-10),13,34,2,opts='.detail()')
# Lettering spans the black trim beneath the LED band.
lettersRear={
'P':[[(0,0),(0,1),(.85,1),(1,.87),(1,.52),(.85,.39),(.05,.39)]],
'O':[[(.12,0),(0,.12),(0,.88),(.12,1),(.88,1),(1,.88),(1,.12),(.88,0),(.12,0)]],
'R':[[(0,0),(0,1),(.86,1),(1,.85),(1,.58),(.86,.43),(0,.43)],[(.58,.43),(1,0)]],
'S':[[(1,1),(.12,1),(0,.9),(0,.62),(.12,.52),(.88,.52),(1,.4),(1,.12),(.88,0),(0,0)]],
'C':[[(1,1),(.12,1),(0,.88),(0,.12),(.12,0),(1,0)]],
'H':[[(0,0),(0,1)],[(0,.49),(1,.49)],[(1,0),(1,1)]],
'E':[[(1,1),(0,1),(0,0),(1,0)],[(0,.5),(.92,.5)]]}
out.append('    lettering = material("#111114",0.24,0.42,size=[790mm,39mm],resolution=2048)')
for i,char in enumerate('PORSCHE'):
    for j,stroke in enumerate(lettersRear[char]):
        a=','.join('[%.6f,%.6f]'%(.06+i*.13+.094*x,.19+.62*y) for x,y in stroke)
        out.append(f'        .mask("glyph{i}_{j}",path=[{a}],width=4.5mm,color="#BEC3C5",metallic=0.84,height=0.6mm)')
# The casting's narrow inscription follows the rotor arc.
out.append('    caliper_print = material("#B72213",0.42,0.04,size=[106mm,14mm],resolution=512,padding=0,clearcoat=0.55)')
for i,char in enumerate('PORSCHE'):
    for j,stroke in enumerate(lettersRear[char]):
        a=','.join('[%.6f,%.6f]'%(.035+i*.134+.101*x,.18+.64*y) for x,y in stroke)
        out.append(f'        .mask("print{i}_{j}",path=[{a}],width=1.6mm,color="#F9F5EC")')
for tag,q in sides:
    for label,z,r,x,br,d in [('front',F,350,952.5,204,1),('rear',R,367,958.5,190,-1)]:
        def imprint(u,v):
            angle=q*d*(u-.5)*.57
            rho=br-34+14*(v-.5)
            return q*(x-25.7),r+rho*sin(angle),z+d*rho*cos(angle)
        panel(tag+'_'+label+'_mark','caliper_print',[[imprint(u,v) for u in unit(29)] for v in [0,1]],(-q*1,0,0),'.uv("wrap").detail()')
panel('wordmark','lettering',[[ (x,y,end(x,y,True)+15) for x in seq(395,-395,48)] for y in [702,714,727,741]],(0,0,-6),'.uv("wrap")')
# Baseline factory dimensions checked on the actual wheel centres at every LOD.
for tag,q in sides:
    out.append('    check('+tag+'_front_tire.center,'+tag+'_rear_tire.center,distance=2457.176mm,tolerance=0.1mm)')
for name,w in [('front',1630),('rear',1582)]:
    out.append(f'    check(port_{name}_tire.center,star_{name}_tire.center,distance={w}mm,tolerance=0.1mm)')
save()
