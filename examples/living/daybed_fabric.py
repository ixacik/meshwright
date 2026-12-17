"""Re-sample bedding surfaces in daybed.mesh; leave hardware and furniture editable."""
from math import sin,cos,pi,exp
from random import Random
from pathlib import Path
src=Path(__file__).with_name('daybed.mesh')
mark='# Begin sampled soft goods'
end='# End sampled soft goods'
def n(x):
    return f'{x*.001:.6f}'
def pt(*v):
    return '['+','.join(map(n,v))+']'
def bell(t):
    return exp(-t*t)
def smooth(t):
    t=min(max(0,t),1)
    return t*t*(3-2*t)
parts=[mark]
def loft(name,sections,mat,placement=''):
    parts.append('db_'+name+' = profile_loft([\n    '+',\n    '.join('['+n(z)+',['+','.join(pt(*p) for p in row)+']]' for z,row in sections)+'],smooth=false)\n    .material(db_'+mat+')'+placement)
def pillow(name,w,h,d,x,y,z,rx,ry,rz,seed,mat):
    rng=Random(seed)
    q=rng.random()*5
    lines=[(rng.choice([-1,1]),rng.uniform(-1,1),rng.uniform(-.62,.62),rng.uniform(.016,.09),rng.uniform(.3,.88),rng.uniform(.035,.13)) for i in range(37)]
    def outline(u,v,face):
        # The corner tips sit proud of the seam. The filling bows away from it.
        edge=(max(.0,1-u*u)*max(.0,1-v*v))**.34
        cr=0
        for sign,start,slope,width,reach,depth in lines:
            along=1-sign*v
            if along>1.8*reach: continue
            across=(u-start-along*slope-.02*sin(9*along+start*7))/width
            cr+=depth*bell(along/reach)*(bell(across-1)*.52-bell(across))
        shape=1+.07*sin(v*4+q)*cos(3*u+q)+cr*1.58+.025*sin(9*u+3*v+q)+.019*cos(17*v-4*u+q)
        fold=.12*sin(2.4*u+q)*cos(v*3+q)+.053*sin(13*u+q+v*3)*v+.033*cos(19*v+q+2*u)*u
        return u*w*.5*(.936+.064*v**6+.009*sin(9*v+q)),d*.5*(fold+face*(.024+edge*shape))
    rows=[]
    for j in range(49):
        v=-cos(j*pi/48)
        row=[]
        for i in range(49):row.append(outline(-cos(i*pi/48),v,1))
        for i in range(49):row.append(outline(cos(i*pi/48),v,-1))
        rows.append((v*h/2,row))
    loft(name,rows,mat,f'.rotate({rx},{ry},{rz}).offset({n(x)},{n(y)},{n(z)})')
pillow('upright',611,473,223,1240,754,-77,-16,3,-7,42,'frote')
pillow('crease',520,383,163,1141,640,86,-48,3,7,9,'frote')
pillow('far',534,391,166,2502,581,102,83,2,9,13,'frote')
pillow('far_back',432,360,114,2524,670,49,82,-1,-8,32,'frote')
pillow('wedge',373,269,135,1660,590,-96,67,4,-7,120,'frote')
# Folded blankets and two cushions by the window.
pillow('bundle',385,449,183,2691,730,-55,90,1,2,33,'tweed')
pillow('bundle_top',298,407,112,2714,826,-45,90,8,7,23,'frote')
pillow('rose_pillow',365,352,97,2702,902,-86,87,7,4,36,'blush')
def duvet(name,x0,span,mat):
    rows=[]
    for i in range(93):
        u=(1-.55*cos(pi*i/92)+.45*(2*i/92-1))/2
        x=x0+span*u
        z0=-228+47*cos(6*u)+16*sin(18*u)
        z1=782-328*u+81*sin(7*u)+24*cos(21*u)
        row=[]
        for face in [1,-1]:
            for j in range(101):
                v=(1-face*(.35*cos(pi*j/100)+.65*(1-2*j/100)))/2
                z=z0+(z1-z0)*v
                edge=(max(0,sin(pi*u))*max(0,sin(pi*v)))**.25
                # Down is compressed under the laptop and piled into scallops at the foot.
                relax=smooth(max(abs(x-1870)/247,abs(z-250)/193)-.7)
                crest=(82*bell((x-1510+145*sin(5*v))/195)*bell((z-501)/233)
                     +75*bell((x-2170+45*sin(6*v))/136)*bell((z-293)/198)
                     +71*bell((x-1076+89*cos(4*v))/172)*bell((z-313)/172))
                folds=(21*sin(19*u+4*cos(4*v)+v)+12*cos(44*u-7*v+3*sin(6*v))
                     +9*cos(5*u+18*v+1.6*sin(15*u))+6*sin(28*v+14*u-2*cos(23*u))
                     +2.6*sin(51*v+31*u)+2.5*sin(62*u-26*v+sin(25*u+6*v)))
                thick=4+edge*(41+relax*(29+crest+folds+19*bell((v-.93)/.047)))
                top=528+thick+edge*relax*(11*sin(26*u+sin(19*v))+12*sin(v*11+u*7))
                top+=edge*relax*(18*bell((v-.59-.26*sin(11*u))/.072)-22*bell((v-.50-.26*sin(11*u))/.045))
                top+=edge*relax*(19*bell((u-.92+.2*v)/.025)-15*bell((u-.895+.2*v)/.022))
                top-=smooth((x-2220)/223)*14
                top+=smooth(1-max(abs(x-1870)/215,abs(z-250)/217))*(573-top)
                low=min(519,top-9-edge*(63+42*relax))
                row.append((-(top if face>0 else low),z))
        rows.append((x,row))
    loft(name,rows,mat,'.rotate(z=-90)')
duvet('quilt',849,1594,'frote')
# The plush throw bunches toward the left armrest with a turned-over hem.
def throw(name,kind):
    rows=[]
    for i in range(97):
        u=i/96
        z=295+737*u if not kind else 568+462*u
        if not kind:
            x0=915+76*cos(4.5*u)-40*sin(12*u)-23*sin(19*u)
            x1=1537+68*sin(9*u)+29*cos(21*u)+131*bell((u-.89)/.16)-140*bell(u/.23)
        else:
            x0=895+145*bell((u-.55)/.2)
            x1=1379+101*sin(5*u)+48*cos(21*u)
        row=[]
        for face in [1,-1]:
            for j in range(117):
                v=(1-face*(.46*cos(pi*j/116)+.54*(1-2*j/116)))/2
                x=x0+(x1-x0)*v
                edge=(max(0,sin(pi*u))*max(0,sin(pi*v)))**.35
                if kind==0:
                    t=u+.11*sin(7*v)+.048*sin(13*v+3*u)
                    q=v+.13*sin(6*u)+.057*cos(15*u+5*v)
                    ridge=(81*bell((t-.35)/.09)+69*bell((t-.72)/.1)+53*bell((t-.07)/.11)
                         +53*bell((q-.26)/.084))+43*bell((q-.75)/.08)-24*bell((q-.84)/.044)
                    fine=(18*sin(14*v+cos(6*u)*3)+15*cos(16*u-2*sin(17*v+4*u))
                        +5*cos(31*u-7*v+cos(10*v))+4.5*sin(27*v+15*u+sin(11*u))+2.2*sin(30*v-46*u))
                    baseline=518+78*(1-smooth((z-438)/408))
                    top=baseline+10+edge*(64+ridge+fine)+11*sin(16*v+9*u)
                    low=min(top-8-edge*(71+.72*ridge),518+70*(1-smooth((z-405)/323)))
                else:
                    t=v-.15*sin(8*u)+.09*sin(11*v+6*u)
                    ridge=54*bell((t-.5)/.14)+58*bell((t-.85)/.09)-29*bell((t-.42)/.07)
                    baseline=514+117*(1-u)+14*sin(16*u+3*v)+27*sin(9*v+7*u)
                    top=baseline+28+edge*(83+ridge+34*sin(7*v+5*u)+6*cos(24*u+4*v))
                    low=top-8-edge*68
                row.append((x,-(top if face>0 else low)))
        rows.append((z,row))
    loft(name,rows,'frote','.rotate(x=90)')
throw('fold',0)
throw('ruffle',1)
# Follow the mattress over the lip and down to the free hem in one skin.
# The buried return closes the profile without a join across the roll.
def sheet(x,u):
    row=[]
    # Two folds of slack die away under the heavier blanket on the left.
    # Lean each crown over its valley, keeping the return clear of the core.
    crest=773-197*(u-.67)+39*sin(9*u+1)+7*sin(23*u)
    slack=bell((u-.65)/.26)*smooth((u-.29)*7)
    for j in range(129):
        z=-247+754*j/30 if j<30 else 507+513*(j-30)/98
        a=z-crest
        b=z-(crest+101+28*cos(11*u+1))
        first=bell(a/(31+6*sin(13*u)))
        second=bell(b/(24+7*cos(16*u)))
        tuck=bell((a+28)/17)+.7*bell((b+24)/14)
        light=2.2*sin(29*u+6*sin(.010*z+3*u))+1.35*sin(.034*z+28*u+3*cos(15*u))+1.1*cos(69*u-.003*z)
        pull=0
        for start,slope,width,depth in [(.96,-.13,.019,7),(.927,-.22,.014,4),(.936,-.52,.017,6),(.98,-.375,.036,10),(.82,-.5,.02,3)]:
            k=(u-start-slope*(1040-z)/1268+.014*sin(.01*z+10*start))/width
            pull+=depth*(bell(k)-.5*bell(k+1.6))*bell((1040-z)/260)
        slack_height=slack*((47+9*sin(14*u))*first+36*second-5*tuck)
        y=529+light+pull+slack_height+3*sin(.019*z+18*u)*slack
        y=528+(y-528)*smooth((1020-z)/62)*smooth(min(u,1-u)*40)
        row.append((-max(523,y),z+slack*(40*first+28*second)))
    for j in range(1,13):
        angle=pi*j/24
        row.append((-480-48*cos(angle),1020+48*sin(angle)))
    hem=249+13*sin(21*u)+14*sin(10*u+.3)+4*cos(57*u)-23*bell((u-.88)/.14)
    def drape(v):
        q=u+.016*v*cos(11*u)+.009*v*sin(18*u)
        pleat=(8*sin(37*q)+4*cos(77*q+v)+3*sin(105*q-2*v)
               +19*bell((q-.878)/.021)+12*bell((q-.086)/.035))
        return 1068+smooth(v)*(14+pleat)+3*bell((v-.97)/.032)
    for j in range(1,33):
        v=j/32
        row.append((-480+(480-hem)*v,drape(v)))
    for j in range(1,9):
        angle=j*pi/8
        row.append((-hem+4*sin(angle),drape(1)-4+4*cos(angle)))
    for j in reversed(range(32)):
        v=j/32
        row.append((-480+(480-hem)*v,drape(v)-8))
    for j in reversed(range(12)):
        angle=pi*j/24
        row.append((-480-40*cos(angle),1020+40*sin(angle)))
    for j in range(1,25):
        row.append((-514,1020-1267*j/24))
    return x,row

loft('fitted',[sheet(841+1944*i/127,i/127) for i in range(128)],'frote','.rotate(z=-90)')
parts.append(end)
old=src.read_text()
new=old.split(mark)[0].rstrip()+'\n'+'\n'.join(parts)+'\n'
if end in old:new+=old.split(end)[1].lstrip()
src.write_text(new)
