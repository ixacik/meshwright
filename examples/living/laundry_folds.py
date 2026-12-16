"""Write the cloth part of laundry.mesh after editing the cut list, in mm."""
from math import sin, cos, pi, tau
from pathlib import Path
src=Path(__file__).with_name('laundry.mesh')
start='# Drapery from laundry_folds.py'
base=src.read_text().split(start)[0]
lines=[start]
def fmt(a):
    return str(round(a/1000,6))
def pt(*v):
    return '['+','.join(fmt(a) for a in v)+']'
def grid(name,rows,back,material,res):
    lines.append(f'{name} = patch([\n    '+',\n    '.join('['+','.join(r)+']' for r in rows)+f'],{back},resolution={res}).material({material})')
def drape(name,z,left,right,length,back,cloth,seed=1,wave=10):
    # The ridge spans the line. Gravity draws each hanging panel straight,
    # leaving a little bias and an uneven selvedge at the bottom of the fold.
    fold = [[pt(x,1095+8*cos(p),z+7*sin(p)) for p in [-1.57,-1.23,-.76,0,.76,1.23,1.57]] for x in [left,right]]
    grid(name+'_crease',fold,'[0,-5mm,0]',cloth,[16,8])
    for side,drop,tag in [(1,length,'front'),(-1,back,'back')]:
        def row(t,dy=0,dz=0):
            points=[]
            for n in range(27):
                u=n/26
                fall=1-(1-t)**4
                a=(u+.035*sin(5*u+seed+4*t)+.019*cos(9*u+7*t))*tau
                bias=sin(2.4*t+seed)*7
                d=wave*(.85*sin(4*a+seed)+.5*sin(7*a+.8*t)+.42*cos(2*a+2.6*t))
                d+=3*sin(t*16+u*7+seed)*sin(t*pi)
                y=1095-t*drop+dy+t**3*(13*cos(7*u+seed)+6*sin(27*u+seed)+27*(u-.5)*sin(seed))
                x=left+(right-left)*u+fall*(bias+7*cos(4*t+u*5+seed)+4*(u-.5)*sin(9*t))
                depth=z+side*(7+fall*(9+dz))+d*fall
                points.append(pt(x,y,depth))
            return points
        faces=[row(i/12) for i in range(13)]
        grid(name+'_'+tag,faces,pt(0,0,-side*3.4),cloth,[55,31])
        grid(name+'_'+tag+'_hem',[row(1,13,1.4),row(1,0,1.4)],pt(0,0,-side*2.7),cloth,[55,3])
drape('lr_towel',1306,1797,2311,411,379,'lr_cream',1.8,11)
drape('lr_pants_left',1450,1802,2028,773,720,'lr_blackcotton',1.2,9)
drape('lr_pants_right',1450,2040,2294,791,715,'lr_blackcotton',1.5,9)
drape('lr_tee',1594,1806,2292,640,552,'lr_pine',3.3,12)
drape('lr_tee_slate',1738,1851,2308,651,693,'lr_denim',6.9,10)
drape('lr_towel_dark',1882,1891,2324,512,577,'lr_navy',2.2,11)
drape('lr_pants_grey',2026,1787,2285,725,642,'lr_ash',8.9,9)
drape('lr_towel_end',2144,1842,2265,601,535,'lr_navy',1.8,8)
src.write_text(base+'\n'.join(lines)+'\n')
