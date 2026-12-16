"""Author the F40 as metric Meshwright panels. Run with Python 3, numpy, scipy and Pillow."""
from pathlib import Path
import math, os
from math import sin, cos, pi, sqrt, radians
import numpy as np
from scipy.interpolate import PchipInterpolator, CubicSpline
from PIL import Image, ImageDraw, ImageFont
os.chdir(Path(__file__).parent)
doc=open('F40.mesh','w')
print('asset F40:',file=doc)
def line(s): print('    '+s,file=doc)
def group(s): line('\n    # '+s)
def fmt(v):
    if isinstance(v,(list,tuple,np.ndarray)):return '['+','.join(map(fmt,v))+']'
    return ('%.7f'%v).rstrip('0').rstrip('.') if abs(v)>0.00000005 else '0'
def mm(v):return fmt(np.asarray(v)*.001)
def args(v):return mm(v)[1:-1]
def part(name,shape,mat='rosso',pos=None,rot=None,extra=''):
    if pos is not None: shape+='.offset('+args(pos)+')'
    if rot is not None: shape+='.rotate('+fmt(rot)+')'
    line(name+' = '+shape+'.material('+mat+')'+extra)
def box(n,d,p,m='rosso',b=0,r=None,e=''):part(n,'box('+args([*d,b])+')',m,p,r,e)
def cyl(n,r,h,p,m='dark',rot=None,b=0,s=0,e=''):
    part(n,'cylinder('+args([r,h,b])+(',sides='+str(s) if s else '')+')',m,p,rot,e)
def ring(n,a,b,h,p,m='alloy',rot=None,fil=0,e=''):
    part(n,'ring('+args([a,b,h,fil])+')',m,p,rot,e)
def tube(n,points,r,m='seal',e=''):
    if 'Lead' in n or 'Stay' in n or 'Brace' in n:
        for i,(p,q) in enumerate(zip(points,points[1:])):
            f=lambda t:np.asarray(p)*(1-t)+np.asarray(q)*t
            count=int(np.linalg.norm(np.subtract(q,p))/(12*r))+1
            for j in range(count):
                part(n+'p'+str(i)+'s'+str(j),'sweep('+mm([f((j-.012)/count),f((j+1.012)/count)])+','+mm(r)+')',m,extra=e)
        return
    part(n,'sweep('+mm(points)+','+mm(r)+(', '+mm(1.25*r) if len(points)>2 else '')+')',m,extra=e)
def panel(n,rows,back,m='rosso',e=''):
    part(n,'panel([\n        '+',\n        '.join(map(mm,rows))+'], '+mm(back)+')',m,extra=e)
def region(n,uv,d,params='wall=shade,floor=dark'):
    if 'wall=' in params and 'lip=' not in params:params+=',lip=1mm'
    return '\n        .region("'+n+'",'+fmt(uv)+',depth='+mm(d)+','+params+')'
def lin(a=0,b=1,k=10):return np.linspace(a,b,k+1)
def mix(a,b,t):return a+(b-a)*t
def curve(tab):
    x,y=zip(*tab)
    f=CubicSpline(x,y,bc_type='natural')
    return lambda v:float(f(v))
def strip(n,func,b,m='rosso',nu=18,nv=6,e=''):
    panel(n,[[func(u,v) for u in lin(k=nu)] for v in lin(k=nv)],b,m,e)
sides=[(1,'L'),(-1,'R')]
line('segments = 64')
line('meshBlack = material(albedo_map="mesh.png",height_map="mesh.png",metallic=0.36,roughness=0.53,normal_scale=0.8)')
def grille():
    y,x=np.indices((256,2048))
    f=np.hypot((x%16)-8,(y%16)-8)
    b=(8+np.clip((f-5)*.8,0,1)*(34+15*np.cos(f))).astype('uint8')
    Image.fromarray(b).save('mesh.png')
grille()
line('triangle_budget = 2300000')
line('include "../materials/factory.mesh"')
line('''rosso = material("#DA100D",0.24,0.07,clearcoat=1,clearcoat_roughness=0.105,finish="paint",grain=0.035,normal_scale=0.12)
    shade = material("#730B07",0.36,clearcoat=0.5)
    seal = material("#141416",0.55)
    dark = material("#08090B",0.85)
    plastic = material("#26272A",0.43)
    carbon = material("#26272B",0.36,0.22,finish="carbon_fiber",grain=0.16,clearcoat=0.4)
    glass = material("#BACED1",0.075,transmission=0.95,ior=1.5)
    clear = material("#F0F6FF",0.08,transmission=0.98,ior=1.48)
    alloy = material("#CFD0D0",0.27,0.67,clearcoat=0.32)
    chrome = material("#EEEFEF",0.145,0.94)
    iron = material("#636164",0.38,0.79,finish="brushed",grain=0.09)
    rubber = material("#202023",0.57,grain=0.13)
    lensRed = material("#9D0304",0.21,0.21,clearcoat=1)
    amber = material("#F46A04",0.24,0.14,clearcoat=1)
    yellow = material("#FFCF1A",0.26,0.11)
    cloth = material("#AF1115",0.85,finish="cast",grain=0.18)
    suede = material("#36373A",0.9,grain=0.17)''')
# Body sections defined from tail to tip. z is positive towards the front.
W=curve([(-1950,925),(-1770,958),(-1430,979),(-1120,981),(-820,970),(-640,940),(-300,913),(200,904),(720,923),(1180,945),(1540,942),(1900,920),(2110,886)])
H=curve([(-1950,779),(-1570,772),(-1150,770),(-830,766),(-570,752),(0,723),(580,704),(900,702),(1170,704),(1360,692),(1570,646),(1850,549),(2110,402)])
def belt(z):return 440 if z<-810 else 365 if z>820 else 440-(z+810)*75/1630
def roll(z):return 1+min(1,max(0,(2110-z)/300))*min(1,max(0,(z+1950)/190))*30
def shoulder(z):return H(z)-roll(z)
def nose(t):return 2350-132*t*t-70*t**8-38*t**24
def tail(t):return -2008+19*t*t+20*t**8+19*t**38
def sx(z,y):
    a=(y-belt(z))/(shoulder(z)-belt(z))
    return W(z)+(4*sin(pi*a)-7*a*a if a>=0 else 13*(y-belt(z))/250-24*((y-belt(z))/250)**2)
def topedge(z):return W(z)-7
def arch(c,q):return 1225*c+c*q
def arc(c,t):
    # arch edge rises very steeply, then rounds over at the crown
    h,r=(659,350) if c>0 else (701,371)
    z=1225*c+r*cos(t)
    return z,belt(z)+10+(h-belt(z)-10)*sin(t)**0.88
def endarc(c,q):return 1225*c+q*(350 if c>0 else 371)
front,rear=2110,-1950
A,B,C,D=875,1575,-1596,-854
def sidevents(j,S):
    if j==1:
        return region(S+'Duct',[(.06,.105),(.115,.13),(.245,.39),(.35,.507),(.35,.66),(.238,.695),(.108,.85),(.06,.859)],62,'wall=shade,floor=dark')
    ports=''
    for i in range(5 if j==0 else 3):
        a=(.135+.155*i) if j==0 else (.105+.105*i)
        b=.079 if j==0 else .036
        ports+=region(S+'Gill'+str(j)+str(i),[(a,.105),(a+b,.105),(a+b+.027,.84-i*.043),(a+.027,.84-i*.043)],19,'wall=shade,floor=dark')
    return ports
group('Upper and lower clamshells, arch returns and waist reveal')
for s,S in sides:
    def upper(z,t,y0=None):
        y=mix(belt(z)+10 if y0 is None else y0,shoulder(z),t)
        return s*sx(z,y),y,z
    for j,(a,b) in enumerate([(rear,C),(D,A),(B,front)]):
        strip(S+'Flank'+str(j),lambda u,v:upper(mix(a,b,u),v),[-s*9,0,0],nu=[80,84,128][j],nv=16,e=sidevents(j,S))
    for c,N in [(1,'Fore'),(-1,'Aft')]:
        strip(S+N+'Brow',lambda u,v:upper(arc(c,(.002+.996*u)*pi)[0],v,arc(c,(.002+.996*u)*pi)[1]),[-s*23,0,0],nu=64,nv=16)
    for j,(a,b) in enumerate([(rear,C),(D,A),(B,front)]):
        def low(u,t):
            z=mix(a,b,u)
            for _ in range(3):
                y=mix(126 if j==1 else 146,belt(z)-10,t)
                da,db=(0,1) if j==0 else (-1,1) if j==1 else (-1,0)
                z=mix(a-da*0+(-da)*(1-t)*9,b-db*(1-t)*9,u)
            return s*sx(z,y),y,z
        strip(S+'Valance'+str(j),low,[-s*14,0,0],nu=[18,80,28][j],nv=12,e=region(S+'LowerScoop',[(.054,.16),(.088,.16),(.223,.42),(.26,.46),(.26,.63),(.182,.70),(.087,.91),(.054,.91)],54) if j==1 else '')
        strip(S+'Reveal'+str(j),lambda u,v:(s*(W(mix(a,b,u))-2),belt(mix(a,b,u))-11+22*v,mix(a,b,u)),[-s*19,0,0],'seal',40,2)
    strip(S+'Rocker',lambda u,v:(s*(W(mix(D+10,A-10,u))-30+3*sin(pi*v)),102+36*v,mix(D+10,A-10,u)),[-s*120,0,0],'carbon',42,3,e='.uv("surface",[8,8])')
box('Undertray',[1500,33,3580],[0,105,30],'carbon',10,e='.uv("box",[7,7])')
# Cross-car surfaces. Spline shoulder radii concentrate samples along the break.
def rim(t):return 1-(1-t)**2
def bonnet(u,v):
    a=abs(u)
    z=mix(nose(a),1130-310*a*a,v)
    ze=mix(front,820,v)
    x=u*topedge(ze)
    # central valley fades into wheel crowns
    mid=401+217*v+25*sin(pi*v)
    edge=H(ze)
    rise=(1-cos(pi*min(1,max(0,(a-.37)/.48))))*.5
    y=mix(mid,edge,rise)+18*sin(pi*min(v*2.35,1))*rise+6*(1-a*a)-roll(ze)*(a**32)
    return x,y,z
def aft(u,v):
    a=abs(u)
    z=mix(tail(a),-720,v)
    ze=mix(rear,-720,v)
    return u*topedge(ze),H(ze)+10*(1-u*u)-roll(ze)*a**32,z
hood_ports=''
for s,S in sides:
    def hcut(n,path,d,opt):
        global_dummy=None
        return region(S+n,[(.5+s*x*.5,y) for x,y in path],d,opt)
    hood_ports+=hcut('Light',[(.55,.026),(.846,.026),(.873,.048),(.90,.155),(.891,.171),(.593,.171),(.577,.153)],92,'wall=seal,floor=dark,rim=rosso,lip=3mm,edge_radius=1mm,seal=seal,gasket=6mm,thickness=3mm,cover=clear')
    hood_ports+=hcut('Popup',[(.579,.194),(.887,.194),(.873,.385),(.869,.394),(.576,.394),(.568,.388)],13,'wall=seal,floor=seal,seal=seal,gasket=3.8mm,cover=rosso,thickness=4mm')
    hood_ports+=hcut('Naca',[(.259,.088),(.313,.088),(.337,.162),(.395,.252),(.398,.275),(.183,.275),(.186,.25),(.237,.157)],36,'wall=shade,floor=dark')
    hood_ports+=hcut('Radiator',[(.022,.579),(.446,.579),(.442,.807),(.022,.807)],42,'wall=shade,floor=dark')
strip('Bonnet',lambda u,v:bonnet(u*2-1,v),[0,-6,0],nu=144,nv=72,e=hood_ports)
# rear shelf will frame engine cover
strip('EngineDeck',lambda u,v:aft(u*2-1,v),[0,-6,0],nu=112,nv=48,e=region("MotorBay",[(.175,.235),(.825,.235),(.825,.99),(.175,.99)],24,"wall=seal"))
for s,S in sides:
    def shelf(u,v):
        z=mix(-720,820,v)
        w=topedge(z)
        x=mix(772,w,u)
        return s*x,H(z)-roll(z)*(x/w)**32,z
    strip(S+'Cantrail',shelf,[0,-7,0],nu=14,nv=66)
# perimeter, bumper and blade
for c,N,edge,cap,z,lev in [(1,'Nose',nose,bonnet,front,146),(-1,'Tail',tail,aft,rear,146)]:
    def bumper(u,v,mode):
        t=u*2-1
        if mode==0:y=mix(lev,belt(z)-10,v)
        if mode==1:y=belt(z)-11+22*v
        if mode==2:y=mix(belt(z)+10,cap(t,0)[1],v)
        if mode==3:y=mix(103,147,v)
        x=t*(sx(z,y) if mode in [0,2] else W(z)-2 if mode==1 else sx(z,146)+3)
        f=([(-12+12*v+6*sin(v*pi)), -3, -7*v, 0][mode] if c>0 else [(-36+36*v),-3,-7*v,-32][mode])
        return x,y,edge(t)+c*f*(1-t*t)
    for j,(m,k) in enumerate([('rosso',12),('seal',2),('rosso',8),('carbon',3)]):
        cuts=''
        if c==1 and j==0:
            cuts+=region('Mouth',[(.204,.084),(.796,.084),(.814,.15),(.831,.81),(.823,.87),(.177,.87),(.169,.81),(.186,.15)],74,'wall=shade,floor=meshBlack,rim=rosso,lip=6mm,edge_radius=3mm')
            for s,S in sides:
                cuts+=region(S+'Brake',[(.5+s*t*.5,v) for t,v in [(.702,.17),(.869,.24),(.89,.76),(.877,.80),(.706,.8),(.697,.74)]],46,'wall=shade,floor=dark,rim=rosso,lip=5mm,edge_radius=2mm')
        if c==-1 and j==2:
            cuts=region('TailPanel',[(.034,.095),(.966,.095),(.966,.88),(.954,.92),(.046,.92),(.034,.88)],30,'wall=seal,floor=meshBlack,rim=rosso,lip=5mm,edge_radius=2mm')
        if c==-1 and j==0:
            cuts=region('Diffuser',[(.048,.033),(.952,.033),(.952,.49),(.048,.49)],50,'wall=seal,floor=meshBlack')
        strip(N+['Apron' ,'Band','Header','Splitter'][j],lambda u,v:bumper(u,v,j),[0,0,-12*c],m,96,k,cuts)
    for s,S in sides:
        a,b=((B+8,front) if c==1 else (rear,C-8))
        strip(S+N+'Chin',lambda u,v:(s*(sx(mix(a,b,u),146)+3),103+44*v,mix(a,b,u)),[-s*56,0,0],'carbon',24,3,e='.uv("surface",[7,7])')
    strip(N+'Floor',lambda u,v:((2*u-1)*sx(z,146),108,mix(edge(2*u-1)-c*(8 if c==1 else 40),c*1670,v)),[0,-5,0],'carbon',48,16)
group('Windshield, roof and side glazing')
def screen(u,v):
    a=abs(u)
    x0,y0,z0=bonnet(u,1)
    return (mix(x0,630*u,v),mix(y0,1095-31*a*a,v)+32*sin(pi*v),mix(z0,108-113*a*a,v)+24*sin(pi*v))
def roof(u,v):
    return u*(630-12*v),1095+8*v+19*sin(pi*v)*(1-u**6)-31*u*u-9*v*u**8,108-113*u*u-v*(668-83*u*u)
def backlight(u,v):
    x,y,z=roof(u,1)
    return mix(x,628*u,v),mix(y,791-12*u*u,v)+16*sin(pi*v),mix(z,-1740+10*u*u,v)
def windshield(u,v):return screen((u-.5)*1.84,.045+.90*v)
strip('Windscreen',windshield,[0,-4,-1],'glass',60,28)
def framed(n,f,b,lo=.045,hi=.945,w=.92,mat='seal'):
    strip(n+'Lower',lambda u,v:f(u*2-1,v*lo),b,mat,64,3)
    strip(n+'Upper',lambda u,v:f(u*2-1,mix(hi,1,v)),b,mat,64,3)
    for s,S in sides:strip(n+S,lambda u,v:f(s*mix(w,1,u),mix(lo,hi,v)),b,mat,6,24)
framed('Frit',screen,[0,-10,-3])
strip('Pavilion',lambda u,v:roof(u*2-1,v),[0,-16,0],nu=60,nv=24)
strip('Headliner',lambda u,v:np.array(roof((u*2-1)*.988,v))+[0,-14,0],[0,-9,0],'suede',46,15)
# Louver openings in the Lexan cover. The three separate banks leave two stiffening ribs.
for j,(a,b) in enumerate([(-1,-.925),(-.34,-.29),(.29,.34),(.925,1)]):
    strip('LexanRib'+str(j),lambda u,v:backlight(mix(a,b,u),v),[0,-5,0],'glass',4,48)
for j,(a,b) in enumerate([(-.925,-.34),(-.29,.29),(.34,.925)]):
    for i in range(12):
        t0=0 if i==0 else .06+.08*(i-1)
        t1=1 if i==11 else .048+.08*i
        strip('Louver'+str(j)+'x'+str(i),lambda u,v:np.array(backlight(mix(a,b,u),mix(t0,t1,v)))+[0,(0 if i==11 else 17)*v**2*sin(pi*u)**.45,0],[0,-4,0],'glass',16,6)
        if i!=11:
            strip('VentShadow'+str(j)+'x'+str(i),lambda u,v:np.array(backlight(mix(a,b,u),mix(t1,t1+.014,v)))+[0,-2,0],[0,-3,0],'seal',16,1)
strip('RearSeal',lambda u,v:backlight(2*u-1,.974+.026*v),[0,-19,0],'seal',40,3)
for s,S in sides:
    def side(u,v):
        x1,y1,z1=screen(1,v)
        x2,y2,z2=roof(1,1)
        return s*mix(x1,mix(828,x2,v),u),mix(y1,mix(H(-720),y2,v),u),mix(z1,mix(-720,z2,v),u)
    strip(S+'DoorGlass',lambda u,v:side(mix(.065,.935,u),mix(.074,.92,v)),[-s*4,0,0],'glass',36,24)
    framed(S+'Surround',lambda u,v:side(.50+.50*u,v),[-s*14,0,0],.074,.92,.87,'seal')
    strip(S+'Buttress',lambda u,v:np.array(backlight(s,v))+u*(np.array([s*mix(828,792,v),H(mix(-720,-1730,v)),mix(-720,-1730,v)])-backlight(s,v)),[-s*9,-3,0],nu=18,nv=44)
    # Thin red cant rails. The black seal remains visible at the glass edge.
    strip(S+'Apillar',lambda u,v:np.array(side(.033*u,v))+[s*3,2,0],[-s*12,0,-6],nu=4,nv=36)
    strip(S+'Bpillar',lambda u,v:np.array(side(1-.034*u,v))+[s*4,2,0],[-s*12,0,0],nu=4,nv=18)
    strip(S+'Header',lambda u,v:np.array(side(u,1-v*.046))+[s*4,2,0],[-s*12,-4,0],nu=32,nv=4)
    strip(S+'GlassSill',lambda u,v:np.array(side(u,v*.032))+[s*4,1,0],[-s*12,0,0],nu=40,nv=3)
    strip(S+'PillarSeal',lambda u,v:np.array(backlight(s*(1-.036*u),v))+[0,2,0],[0,-24,0],'seal',4,44)
    strip(S+'AftFrit',lambda u,v:np.array(backlight(s*(1-.055*u),v))+[0,2.4,0],[0,-9,0],'seal',4,44)
    strip(S+'QuarterDivider',lambda u,v:np.array(side(.777+u*.016,v))+[s*2,0,0],[-s*16,0,0],'seal',3,20)
    # Shoulder intake below the rear quarter window
    def air(u,v):
        x,y,z=backlight(s,v)
        return np.array([mix(x,s*mix(828,792,v),u)+s*3,mix(y,H(mix(-720,-1730,v)),u),mix(z,mix(-720,-1730,v),u)])
    strip(S+'Scoop',lambda u,v:air(.17+u*.68,.066+v*(.34-.18*u)),[-s*9,0,0],'dark',16,16)
    strip(S+'ScoopLip',lambda u,v:air(.16+.7*u,.395-.18*u+.044*v)+[s*(5+19*sin(pi*u)),2,0],[-s*28,0,0],nu=12,nv=3)
group('Rear aerofoil')
for s,S in sides:
    def fin(u,v):
        a,b=-1938+27*v,-1420-260*v**.57
        return s*(877-19*v+9*sin(v*pi)),760+305*v+13*u*v,mix(a,b,u)
    strip(S+'Wing',fin,[-s*48,0,0],nu=16,nv=24)
strip('Aerofoil',lambda u,v:((u-.5)*1702,1062+15*v-12*sin(pi*v),-1911+215*v),[0,-32,0],nu=60,nv=14)
group('Speedline modular wheels, P Zero markings and slotted tread')
def font(px,face='Arial Bold'):
    try:return ImageFont.truetype('/System/Library/Fonts/Supplemental/'+face+'.ttf',px)
    except OSError:return ImageFont.load_default(size=px)
def tire_maps():
    for name,r in [('Front',314),('Rear',333)]:
        tile=Image.new('L',(2048,2048),36)
        ink=ImageDraw.Draw(tile)
        for j in [231,235,243,268,r-37,r-35,r-32]:
            d=1024*j/r
            ink.ellipse((1024-d,1024-d,1024+d,1024+d),outline=61,width=4)
        for phrase,a,sz in [('P I R E L L I',0,72),('P   Z E R O',pi,57),('245/40 ZR 17' if r==314 else '335/35 ZR 17',pi*.5,35),('RADIAL   TUBELESS',pi*1.5,26)]:
            for i,ch in enumerate(phrase):
                t=a+(i-(len(phrase)-1)*.5)*sz*.70/835
                mark=Image.new('L',(112,112))
                ImageDraw.Draw(mark).text((56,56),ch,255,font=font(sz,'Arial Black'),anchor='mm')
                mark=mark.rotate(-math.degrees(t),resample=Image.Resampling.BICUBIC)
                tile.paste(64,(round(968+1024*255/r*sin(t)),round(968-1024*255/r*cos(t))),mark)
        tile.save(name+'Tyre.png')
        line(f'{name}Compound = material(albedo_map="{name}Tyre.png",height_map="{name}Tyre.png",normal_scale=2,roughness=0.56)')
    groove=Image.new('L',(128,512),39)
    pen=ImageDraw.Draw(groove)
    for x in [-128,0,128]:
        for y in range(0,512,128):
            pen.line([(x,y),(x+18,y+32),(x+26,y+82),(x+61,y+128)],fill=9,width=16)
            pen.line([(x+62,y),(x+81,y+48),(x+85,y+92)],fill=16,width=5)
    for y in [0,128,256,384,512]:pen.rectangle((0,y-9,127,y+9),fill=7)
    groove.save('Tread.png')
    line('tread = material(albedo_map="Tread.png",height_map="Tread.png",roughness=0.69,normal_scale=6)')
tire_maps()
for s,S in sides:
    for c,N,track,h,t in [(1,'Front',797,314,245),(-1,'Rear',803,333,335)]:
        n=S+N
        z=c*1225
        rot=[0,0,-90*s]
        def at(d):return [s*(track+d),h,z]
        outer=t/2
        dish=outer-(24 if c==1 else 68)
        ring(n+'Tyre',216,h-1,t,at(-outer),N+'Compound',rot,32,'.uv("fit")')
        ring(n+'Tread',h-10,h,t-65,at(-outer+32.5),'tread',rot,4,'.uv("wrap",[66,2])')
        ring(n+'Barrel',202,219,t-24,at(-outer+12),'iron',rot,3)
        ring(n+'Lip',212,228,14,at(outer-19),'chrome',rot,4)
        ring(n+'LipStep',204,214,outer-dish+4,at(dish-12),'chrome',rot,2)
        ring(n+'RolledEdge',212,215,5,at(outer-11),'alloy',rot,1)
        ring(n+'Flange',178,205,20,at(dish-20),'alloy',rot,4)
        cyl(n+'Hub',65,51,at(dish-41),'alloy',rot,7)
        def radial(d,num,r,p=0):return '.attach('+n+'Barrel.origin).offset(y='+mm(d+outer-12)+').radial('+str(num)+','+mm(r)+','+str(p)+')'
        part(n+'Spoke','profile_sweep([[0,0,0],[33mm,6mm,0],[87mm,5mm,0],[139mm,-3mm,0]],[[0,[78mm,36mm,9mm]],[0.20,[60mm,34mm,8mm]],[0.77,[39mm,26mm,6mm]],[0.90,[40mm,23mm,5mm]],[1,[67mm,21mm,5mm]]],up=[0,0,1])','alloy',extra=radial(dish-10,5,48,180 if s>0 else 0))
        part(n+'RimBolt','cylinder(4.3mm,4mm,sides=8)','chrome',extra=radial(dish-1,30,192,6)+'.detail()')
        part(n+'BoltSeat','cylinder(6mm,1.4mm,sides=12)','iron',extra=radial(dish-.4,30,192,6)+'.detail()')
        cyl(n+'Axis',51,15,at(dish+5),'chrome',rot,2)
        cyl(n+'Socket',44,5,at(dish+18),'iron',rot)
        cyl(n+'Nut',39,22,at(dish+21),'chrome',rot,2,6)
        ring(n+'Lock',24,29,5,at(dish+42),'iron',rot,1)
        cyl(n+'Cap',24,5,at(dish+42),'chrome',rot,1)
        cyl(n+'CapInset',16,1,at(dish+47),'plastic',rot)
        ring(n+'Disc',74,165,23,at(dish-88),'steel',rot,2)
        cyl(n+'Hat',86,34,at(dish-71),'iron',rot,3)
        for i in range(3):
            part(n+'Perforation'+str(i),'cylinder(3mm,1mm,sides=8)','dark',extra=radial(dish-65.4,32,115+19*i,i*3)+'.detail()')
        box(n+'Caliper',[68,158,73],[s*(track+dish-77),h-79,z-138*c],'plastic',16)
        cyl(n+'Axle',52,375,at(dish-425),'iron',rot)
        # Recessed tub closes sightlines through the arch without filling the open spokes.
        strip(n+'Tub',lambda u,v:(s*(track-outer-25),mix(119,h+4+(h+28)*sin(pi*u),v),z+(h+28)*cos(pi*u)),[-s*12,0,0],'dark',48,14)
        strip(n+'Liner',lambda u,v:(s*mix(track-outer-29,track+outer-3,v),h+(h+28)*sin(pi*u),z+(h+28)*cos(pi*u)),[0,10,0],'dark',48,12)
        for k in [-1,1]:
            box(n+'Flap'+str(k+1),[t+28,224,6],[s*(track-15),123,z+k*(h+30)],'dark')

group('Fresnel optics, enamel badges and rear screen printing')
def optical():
    y,x=np.indices((384,624))
    r=np.hypot((x-312)/315,(y-194)/192)
    value=158+45*np.sin(x*.39)+19*np.sin(y*.093)+60*np.sin(r*8)+np.where((x//65+y//98)%2,12,-14)
    value=np.clip(value,40,255)
    value[r<.23]=240
    value[(r>.24)&(r<.28)]=98
    for m,c in [('Hella',(0.90,.945,1)),('Signal',(1,.46,.039))]:
        img=np.asarray(np.clip(value[:,:,None]*c*(1.22 if m=='Signal' else 1),0,255),'uint8')
        Image.fromarray(img).save(m+'.png')
        line(f'{m} = material(albedo_map="{m}.png",height_map="{m}.png",roughness=0.235,metallic=0.38,normal_scale=0.55,clearcoat=0.85)')
    y,x=np.indices((512,512))
    r=np.hypot(x-256,y-256)
    value=188+30*np.sin(r*.58)+17*np.sin(x*.66)*np.sin(y*.66)-38*np.cos(y*.014)
    value[(r>210)&(r<222)]=65
    value[(r>109)&(r<118)]=81
    for m,c in [('Stop',(1,.047,.03)),('Turn',(1,.457,.022)),('Reverse',(.95,.94,.87))]:
        Image.fromarray(np.asarray(np.clip(value[:,:,None]*c,0,255),'uint8')).save(m+'.png')
        line(f'{m} = material(albedo_map="{m}.png",height_map="{m}.png",roughness=0.2,metallic=0.18,normal_scale=0.55,clearcoat=1)')
optical()
def label(name,size,bg):
    global img,pen,graphic
    graphic=name
    img=Image.new('RGBA',size,bg)
    pen=ImageDraw.Draw(img)
def save(ink=''):
    img.save(graphic+'.png')
    line(f'{graphic} = material(albedo_map="{graphic}.png",roughness=0.29,clearcoat=0.5'+ink+')')
def horse(color):
    pen.polygon([(163,46),(172,82),(149,101),(172,127),(168,164),(155,206),(172,251),(160,301),(185,323),(178,333),(148,314),(142,259),(130,245),(113,283),(119,321),(104,330),(98,315),(99,281),(107,232),(99,203),(114,171),(103,161),(65,173),(47,157),(42,122),(54,129),(68,153),(101,136),(119,138),(130,106),(112,104),(80,117),(71,106),(83,92),(107,81),(134,73),(142,48),(150,68)],color)
    pen.polygon([(157,88),(184,95),(173,101),(194,115),(180,116),(199,147),(174,137),(182,169),(160,155)],color)
    pen.polygon([(159,210),(195,207),(210,189),(199,167),(216,173),(228,197),(217,223),(225,232),(204,231),(173,219)],color)
    pen.line([(124,153),(82,126),(45,118),(31,105)],color,width=11)
label('Cavallino',(256,400),'#FFCD18')
for j,col in enumerate(['#008345','white','#D50012']):pen.rectangle((0,5+j*11,256,16+j*11),fill=col)
horse('#101011')
pen.text((128,360),'Ferrari','#0C0D10',font=font(46,'Times New Roman Bold'),anchor='mm')
pen.line((65,342,195,342),'black',width=4)
save()
label('Emblem',(256,400),'#00000000')
horse('#DEDEDB')
save(',alpha_cutoff=0.45,metallic=0.78')
label('Script',(768,192),'#00000000')
pen.text((384,102),'Ferrari','#ECE9DE',font=font(196,'Times New Roman Bold'),anchor='mm')
pen.line((135,35,643,35),'#ECE9DE',width=13)
save(',alpha_cutoff=0.45,metallic=0.7')
label('F40Stamp',(640,210),'#00000000')
pen.text((316,111),'F40','#800806',font=font(233,'Arial Bold Italic'),anchor='mm',stroke_width=4,stroke_fill='#F54C3A')
save(',alpha_cutoff=0.44')
label('Modena',(1040,220),'#EEEDE7')
pen.rounded_rectangle((8,8,1032,212),radius=12,outline='#171616',width=7)
pen.text((520,112),'MO   816720','#131416',font=font(154),anchor='mm')
save()
fit='.uv("fit")'
wrap='.uv("wrap")'
strip('BonnetBadge',lambda u,v:np.array(bonnet(.046*(u-.5),.09+.054*v))+[0,3,0],[0,-4,0],'Cavallino',6,8,'.uv("wrap",[1,-1])')
strip('DeckScript',lambda u,v:np.array(aft(.225*(.5-u),.142-.04*v))+[0,2,0],[0,-2.5,0],'Script',16,4,wrap)
for s,S in sides:
    # Each optical assembly sits below the common transparent cover.
    def lamp(u,v):
        x,y,z=bonnet(s*mix(.594+.028*v,.845+.026*v,u),mix(.041,.15,v))
        return x,y-50+36*v,z
    for j,(a,b,m) in enumerate([(0,.633,'Hella'),(.667,1,'Signal')]):
        strip(S+'Optic'+str(j),lambda u,v:lamp(mix(a,b,u),v),[0,-11,-5],m,16,10,wrap)
    for j in range(6):
        strip(S+'BonnetVane'+str(j),lambda u,v:np.array(bonnet(s*(.018+.434*u),.586+.036*j+.029*v))+[0,-25+19*v,0],[0,-5,0],'plastic',24,3)
    for j in range(2):
        n=S+['Inner','Outer'][j]
        x=s*(514+200*j)
        y=612
        z=tail(x/920)+18
        rot=[-90,0,0]
        cyl(n+'Grommet',92,34,[x,y,z+22],'seal',rot,6)
        cyl(n+'Rim',85,22,[x,y,z+4],'plastic',rot,4)
        cyl(n+'Lens',81,18,[x,y,z-8],['Stop','Turn'][j],rot,5,e=fit)
        ring(n+'Rib',69,71,2,[x,y,z-25],['lensRed','amber'][j],rot,.6)
        cyl(n+'Core',34,6,[x,y,z-24],['Stop','Reverse'][j],rot,1,e=fit)
        for k in [-1,1]:
            cyl(n+'Screw'+str(k+1),3,3,[x+54*k,y,z-25],'steel',rot,s=8,e='.detail()')
    ring(S+'TailPipe',49,56,180,[s*123,213,-1828],'steel',[-90,0,0],2.5)
    ring(S+'RolledTip',50,57,10,[s*123,213,-1998],'chrome',[-90,0,0],2)
    cyl(S+'Baffle',50,8,[s*123,213,-1958],'dark',[-90,0,0])
    box(S+'Marker',[137,29,13],[s*662,347,-1993],'Stop',6,[0,-s*5,0],fit)
    cyl(S+'Repeater',21,10,[s*(sx(720,550)-3),550,720],'Turn',[0,0,-s*90],3,e=fit)
ring('Wastegate',39,46,168,[0,212,-1840],'iron',[-90,0,0],2)
cyl('Bypass',40,8,[0,212,-1966],'dark',[-90,0,0])
box('PlateMount',[505,122,24],[0,292,-2001],'seal',5)
box('Targa',[482,104,5],[0,301,-2014],'Modena',2,e=fit)
box('Cavallo',[118,157,9],[0,529,-1980],'Emblem',e=fit)
for k in [-1,1]:
    box('NumberLight'+str(k+1),[54,22,32],[k*158,412,-2010],'plastic',5)
    cyl('PlateRivet'+str(k+1),4,4,[k*221,355,-2015],'steel',[-90,0,0],s=8)
group('Door shut lines, mirrors and windshield hardware')
for s,S in sides:
    for j,path in enumerate([[(672,696),(632,570),(609,411),(607,312),(544,156)],[(-611,748),(-652,703),(-704,684),(-770,677),(-770,505),(-749,449),(-799,410),(-799,194),(-735,153)]]):
        for k,((z0,y0),(z1,y1)) in enumerate(zip(path,path[1:])):
            strip(S+'Gap'+str(j)+'x'+str(k),lambda u,v:(s*(sx(mix(z0,z1,v),mix(y0,y1,v))+1.1),mix(y0,y1,v),mix(z0,z1,v)+4*(u-.5)),[-s*3,0,0],'seal',1,10)
    strip(S+'BaseGap',lambda u,v:(s*(sx(mix(-735,544,u),154)+1),152+4*v,mix(-735,544,u)),[-s*3,0,0],'seal',44,1)
    cyl(S+'DoorLock',13,9,[s*(sx(-568,712)-5),712,-568],'chrome',[0,0,-s*90],1)
    box(S+'Handle',[13,22,87],[s*sx(-499,703),696,-499],'seal',5)
    part(S+'MirrorNeck','profile_sweep('+mm([[s*827,749,509],[s*903,782,517],[s*961,802,508]])+',[[0,[88mm,39mm]],[0.46,[53mm,26mm]],[1,[68mm,43mm]]],up=[0,0,1])')
    part(S+'MirrorPod','loft([[0,201mm,100mm,38mm],[14mm,211mm,106mm,42mm],[68mm,177mm,88mm,38mm],[100mm,119mm,62mm,29mm],[112mm,57mm,32mm,15mm]],smooth=true)','rosso',[s*976,829,440],[90,0,s*13])
    box(S+'MirrorSeal',[186,86,17],[s*976,785,441],'seal',5,[0,-s*13,0])
    box(S+'Mirror',[170,74,6],[s*976,791,432],'chrome',2,[0,-s*13,0])
    def wingstamp(u,v):
        v=.26+.295*(1-v)
        return s*(877-19*v+9*sin(v*pi)+1),760+305*v+7*v,-1880+214*(u if s<0 else 1-u)
    strip(S+'Inscription',wingstamp,[-s*3,0,0],'F40Stamp',10,10,wrap)
def wiper(u,v):
    x,y,z=screen(-.83+u*1.12,.084+.04*u+.014*v)
    return x,y+10,z
strip('WiperBlade',wiper,[0,-10,0],'seal',50,2)
strip('WiperArm',lambda u,v:np.array(screen(.37-u*.69,.046+u*.063+.014*v))+[0,18,0],[0,-8,0],'plastic',24,2)
cyl('WiperDrive',17,23,screen(.37,.05),'seal')

group('Cabin, seats and harnesses')
line('webbing = material("#202022",0.79,finish="carbon_fiber",grain=0.11)')
line('vinyl = material("#16171A",0.45,finish="cast",grain=0.12,normal_scale=0.18)')
line('wrinkle = material("#AB1913",0.55,0.12,finish="cast",grain=0.27)')
box('Monocoque',[1630,68,1740],[0,121,42],'carbon',24,e='.uv("box",[9,9])')
box('RearFirewall',[1620,574,85],[0,176,-665],'carbon',29,e='.uv("box",[8,8])')
box('RearScreen',[1264,290,13],[0,740,-614],'glass',4)
box('RearHeader',[1264,64,56],[0,1008,-606],'seal',12)
box('FrontBulkhead',[1490,455,96],[0,179,741],'seal',34)
box('Tunnel',[218,186,1210],[0,182,-70],'suede',30)
for s,S in sides:
    box(S+'InnerDoor',[83,497,1360],[s*784,193,10],'carbon',23,e='.uv("box",[9,9])')
    box(S+'Pull',[35,42,247],[s*729,504,102],'plastic',12)
    box(S+'DoorTop',[102,48,1400],[s*781,658,13],'vinyl',19)
    x=s*391
    box(S+'Frame',[488,56,537],[x,178,-100],'seal',20)
    box(S+'Cushion',[399,95,488],[x,209,-93],'cloth',31,[-7,0,0],'.uv("box",[11,11])')
    def bucket(u,v):
        w=193+57*sin(pi*v)**2-37*v**3
        return x+w*u,248+694*v-32*v**12*u**6,-291-205*v+44*sin(pi*v)+u**4*(153-111*v)+30*sin(pi*v*2)
    strip(S+'Bucket',lambda u,v:bucket(u*2-1,v),[0,0,-34],'cloth',32,36,'.uv("surface",[10,10])')
    strip(S+'SeatShell',lambda u,v:np.array(bucket(u*2-1,v))+[0,0,-32],[0,0,-12],'carbon',32,36,'.uv("surface",[9,9])')
    for k,K in sides:
        part(S+K+'Bolster','profile_sweep('+mm([[x+k*201,260,134],[x+k*218,293,-52],[x+k*217,371,-159],[x+k*208,513,-189],[x+k*196,647,-245]])+',[[0,[75mm,90mm]],[.44,[94mm,166mm]],[.80,[83mm,154mm]],[1,[68mm,91mm]]],up=[1,0,0])','cloth',extra='.uv("surface",[10,10])')
        box(S+K+'Eye',[102,42,61],[x+k*88,694,-381],'plastic',17,[0,0,-k*6])
        strip(S+K+'Strap',lambda u,v:np.array(bucket(k*(.26+.26*v)+.235*(u-.5),.64-.6*v))+[0,0,20+35*sin(pi*v)],[0,0,-8],'webbing',4,26,'.uv("surface",[18,18])')
        box(S+K+'Slider',[58,39,13],[x+k*72,562,-303],'iron',4)
    cyl(S+'Buckle',40,36,[x,329,-218],'seal',[90,0,0],5)
    cyl(S+'Release',26,5,[x,329,-182],'rosso',[90,0,0],2)
    strip(S+'RearTrim',lambda u,v:(s*(621+u*mix(185,7,v)),730+302*v,-638+21*v),[0,0,-65],'suede',12,12)
group('Dashboard and controls')
box('Fascia',[1500,183,376],[0,460,613],'suede',64)
box('DashTop',[1485,69,506],[0,574,694],'suede',23)
box('Binnacle',[514,188,216],[381,545,480],'suede',42)
box('Cluster',[471,149,32],[381,558,380],'seal',11)
label('Veglia',(512,512),'#121213')
for j in range(51):
    a=pi*(1.22-1.44*j/50)
    def hand(d):return 256+d*cos(a),256-d*sin(a)
    pen.line((hand(209),hand(173 if j%5==0 else 192)),fill='#E2C193' if j<40 else '#ED3020',width=6)
    if j%5==0:pen.text(hand(145),str(j//5),fill='#F2E0B7',font=font(36),anchor='mm')
pen.text((256,364),'VEGLIA',fill='#D4CCB8',font=font(21),anchor='mm')
pen.line((256,256,106,354),'#FF4925',width=9)
pen.ellipse((227,227,285,285),fill='#3D3B3D')
save()
for j,(x,r) in enumerate([(193,28),(266,38),(375,67),(506,52),(579,26)]):
    cyl('Dial'+str(j),r,16,[x,629,373],'Veglia',[-90,0,0],e='.uv("fit",[-1,-1])')
    ring('Rim'+str(j),r-4,r+2,11,[x,629,366],'plastic',[-90,0,0],2)
for j,x in enumerate([-635,-98,0,98,662]):
    cyl('Vent'+str(j),42,44,[x,563,454],'seal',[-90,0,0],3)
    ring('VentLip'+str(j),36,44,12,[x,563,420],'plastic',[-90,0,0],2)
    for k in range(5):box('Fin'+str(j)+'x'+str(k),[53,4,8],[x,540+11*k,409],'plastic')
box('Console',[286,252,131],[0,291,393],'suede',16)
for j in range(6):cyl('Switch'+str(j),12,16,[-103+41*j,447,329],'plastic',[-90,0,0],2)
box('GearGate',[106,9,136],[0,366,121],'steel',3)
box('CrossSlot',[81,2,13],[0,374,121],'dark')
for j in range(3):box('GearSlot'+str(j),[12,2,99],[j*34-34,374,121],'dark')
cyl('Lever',7,149,[0,372,121],'chrome',s=28)
part('Knob','ellipsoid([29mm,31mm,29mm])','vinyl',[0,492,121])
cyl('Column',47,240,[386,544,418],'plastic',[-73,0,0],8)
cyl('Boss',52,66,[386,603,222],'plastic',[-73,0,0],5)
ring('Momo',153,182,32,[386,620,170],'vinyl',[-73,0,0],13)
for j in range(3):
    part('WheelArm'+str(j),'box(142mm,12mm,43mm,5mm)','plastic',extra='.attach(Boss.origin).offset(y=60mm).radial(1,99mm,'+str([8,90,172][j])+'deg)')
cyl('Horn',32,9,[386,622,163],'yellow',[-73,0,0],3)
box('InsideMirror',[231,71,29],[0,900,229],'plastic',12)
box('InsideSilver',[212,54,4],[0,908,213],'chrome',1)
tube('MirrorBracket',[[0,938,238],[0,1046,236]],10)
box('MirrorFoot',[54,18,53],[0,1036,228],'seal',7,[-23,0,0])
group('Twin intercoolers, plenum and visible powertrain')
box('Bay',[1290,421,1117],[0,131,-1226],'dark',17)
box('Transaxle',[271,236,534],[0,409,-1518],'iron',41)
box('Crankcase',[526,247,612],[0,478,-1068],'iron',43)
box('Manifold',[343,116,458],[0,708,-1010],'alloy',40)
box('Spine',[65,27,408],[0,809,-1010],'iron',11)
for s,S in sides:
    box(S+'Plenum',[123,95,511],[s*104,751,-1010],'alloy',41)
    box(S+'CamCover',[157,118,497],[s*265,617,-1043],'wrinkle',26,[0,0,-s*18])
    for j in range(4):
        z=-851-109*j
        box(S+'Runner'+str(j),[226,75,79],[s*163,693,z],'alloy',28,[0,0,-s*12])
        cyl(S+'OilPlug'+str(j),17,24,[s*293,730,z],'vinyl',b=4)
        tube(S+'Lead'+str(j),[[s*293,753,z],[s*(348+6*j),763,z-20],[s*(349+6*j),732,-1387]],5,'seal')
    for j in range(5):
        box(S+'Rib'+str(j),[5,8,388],[s*(76+j*14),843,-1015],'chrome',2)
    box(S+'CoolerFrame',[226,111,530],[s*484,649,-1101],'iron',19)
    box(S+'CoreMatrix',[195,16,451],[s*484,749,-1101],'meshBlack',4,e='.uv("box",[.6,6])')
    for i in range(22):
        box(S+'CoolingFin'+str(i),[196,6,3],[s*484,764,-1311+i*20],'alloy',e='.detail()')
    for k,K in sides:
        box(S+K+'EndTank',[210,98,93],[s*484,684,-1101+k*242],'alloy',26)
        box(S+K+'Rail',[12,15,437],[s*484+k*99,756,-1101],'steel',4)
    tube(S+'Boost',[[s*485,729,-853],[s*443,756,-739],[s*292,777,-735],[s*119,782,-825]],42,'steel')
    cyl(S+'Coupler',49,109,[s*392,770,-737],'wrinkle',[0,0,s*90],5)
    for k in [0,1]:
        ring(S+'Clamp'+str(k),48,51,13,[s*(381-k*76),770,-737],'chrome',[0,0,s*90],1)
    tube(S+'Feed',[[s*481,726,-1328],[s*455,696,-1446],[s*304,618,-1521]],41,'alloy')
    cyl(S+'Turbo',91,133,[s*325,605,-1511],'iron',[0,0,s*90],32)
    ring(S+'Compressor',51,95,77,[s*295,608,-1511],'alloy',[0,0,s*90],16)
    tube(S+'Downpipe',[[s*213,615,-1511],[s*158,509,-1629],[s*123,213,-1828]],49,'steel')
    tube(S+'Stay',[[s*609,759,-695],[s*609,694,-1665],[s*155,628,-1688]],16,'plastic')
    tube(S+'Brace',[[s*597,686,-1658],[s*118,712,-1292]],14,'plastic')
    cyl(S+'Reservoir',55,113,[s*317,584,-1593],'alloy',b=8)
    cyl(S+'Cap',35,17,[s*317,696,-1593],'plastic',b=3)
    cyl(S+'StrutTop',48,22,[s*599,742,-1174],'iron',b=5)
    cyl(S+'StrutNut',19,21,[s*599,764,-1174],'brass',s=6)
box('Crossmember',[1236,58,47],[0,615,-1688],'plastic',12)

group('Inlet ramps and fine fittings')
label('Coachbuilder',(1024,144),'#17171A')
pen.text((513,73),'pininfarina','#DDDBD8',font=font(138,'Arial Bold Italic'),anchor='mm')
pen.line((44,134,979,134),'#BBBABB',width=4)
save()
for s,S in sides:
    # Varying depth down a NACA ramp leaves a dark throat at the back.
    for j in [0,1]:
        def ramp(u,v):
            if j==0:
                t=.35-.224*u
                lo=np.interp(t,[.115,.245,.35],[.13,.39,.507])
                hi=np.interp(t,[.108,.238,.35],[.85,.695,.66])
                z=mix(D,A,t)
                y=mix(belt(z)+10,shoulder(z),mix(lo-.016,hi+.016,v))
            else:
                t=.26-.154*u
                lo=np.interp(t,[.088,.223,.26],[.16,.42,.46])
                hi=np.interp(t,[.087,.182,.26],[.91,.70,.63])
                z=mix(D+5,A-5,t)
                y=mix(126,belt(z)-10,mix(lo-.015,hi+.015,v))
            return s*(sx(z,y)-3-43*u**1.3),y,z
        strip(S+'Ramp'+str(j),ramp,[-s*6,0,0],'shade',32,7)
    def inlet(u,v):
        t=mix(.088,.239,v)
        x=np.interp(t,[.088,.157,.25],[.259,.237,.186])
        x2=np.interp(t,[.088,.162,.252],[.313,.337,.395])
        return np.array(bonnet(s*mix(x-.003,x2+.003,u),t))+[0,-2-28*v,0]
    strip(S+'NoseRamp',inlet,[0,-5,0],'shade',9,16)
    strip(S+'Cartouche',lambda u,v:(s*(sx(-1750,250)+2),237+23*(1-v),-1750-s*(u-.5)*162),[-s*5,0,0],'Coachbuilder',10,3,wrap)
    def fuel(u,v):
        a,b=2*pi*u,70+v*3.5
        z=-977+b*cos(a)
        x=874+.83*b*sin(a)
        v=.8
        for _ in range(5):
            u=x/topedge(mix(rear,-720,v))
            v=(z-tail(u))/(-720-tail(u))
        return s*x,aft(u,v)[1]+1.6,z
    strip(S+'Filler',fuel,[0,-4,0],'seal',60,1)
    for k in range(2):
        t=.16+.64*k
        for j in [0,1]:
            q=.041+.113*j
            pos=bonnet(s*(.585+.274*t+.03*j),q)
            cyl(S+'LensFastener'+str(k)+str(j),4.4,4,[pos[0],pos[1]-2,pos[2]],'steel',[-19,0,0],s=12,e='.detail()')
# Blackened metal grille across the radiator aperture
for i in range(39):
    x=i*27-513
    z=nose(x/864)-50
    box('GridPost'+str(i),[2.7,158,7],[x,166,z],'plastic',e='.detail()')
for i in range(6):
    strip('GridRail'+str(i),lambda u,v:((u-.5)*1040,177+27*i+2.6*v,nose((u-.5)*1040/864)-46),[0,0,-8],'plastic',48,1,'.detail()')

group('Cockpit details and visible fasteners')
label('WheelButton',(320,420),'#FAC312')
pen=ImageDraw.Draw(img)
horse('#151412')
img=img.crop((3,40,255,339))
save()
cyl('WheelBadge',22,4,[386,624,156],'WheelButton',[-73,0,0],1,e='.uv("fit",[-1,-1])')
ring('ButtonBezel',22,27,6,[386,624,157],'seal',[-73,0,0],1)
for k in range(6):
    t=pi*k/3
    cyl('SpokeBolt'+str(k),3,4,[386+39*cos(t),622+37*sin(t),163+11*sin(t)],'iron',[-73,0,0],s=6)
for s,S in sides:
    box(S+'MirrorBoot',[56,65,112],[s*841,716,512],'seal',16,[0,0,s*21])
    box(S+'DashReturn',[177,62,343],[s*737,586,643],'suede',18)
    strip(S+'SillLining',lambda u,v:(s*mix(733,832,u),mix(704,755,v)-7*u,mix(768,-720,v)),[0,-24,0],'vinyl',8,26)
    for k,K in sides:
        strip(S+K+'Piping',lambda u,v:np.array(bucket(k*(.837+u*.013),v))+[0,0,2.1],[0,0,-6],'wrinkle',2,36)
        for j in range(4):
            cyl(S+K+'ManifoldStud'+str(j),5,20,[s*104+k*47,820,-859-101*j],'iron',s=6,e='.detail()')
    for j in range(3):
        strip(S+'CushionStitch'+str(j),lambda u,v:np.array(bucket((u*2-1)*.84,.12+.136*j+.006*v))+[0,0,2],[0,0,-5],'wrinkle',24,2)
    strip(S+'Backrest',lambda u,v:np.array(bucket((u*2-1)*.78,.74+.234*v))+[0,0,22*sin(pi*v)**.5*(1-(2*u-1)**4)],[0,0,-6],'cloth',18,12,'.uv("surface",[10,10])')
    for k in range(4):
        cyl(S+'PanelScrew'+str(k),6,9,[s*746,647,433-k*259],'steel',[0,0,90*s],s=8,e='.detail()')
for j in range(3):
    box('PedalArm'+str(j),[19,278,23],[285+j*88,248,622],'iron',3,[13,0,0])
    box('Pedal'+str(j),[56,78,10],[285+j*88,232,607],'alloy',4,[13,0,0])
    for k in range(4):box('NonSlip'+str(j)+'x'+str(k),[45,6,6],[285+j*88,244+15*k,604+3.45*k],'seal',1,e='.detail()')

