"""Generate repeatable material tiles from periodic fields, without image inputs."""
from pathlib import Path
import numpy as np
from scipy.ndimage import map_coordinates, gaussian_filter
from PIL import Image, ImageDraw

root = Path(__file__).parent
rng = np.random.default_rng(74621)
def grid(h,w):
    global X,Y,H,W
    H,W=h,w
    Y,X=np.mgrid[0:h,0:w].astype('f')
    X/=w
    Y/=h

def field(nx,ny,y=None):
    a=rng.standard_normal((ny,nx),dtype='f')
    return map_coordinates(a,[(Y if y is None else y)*ny,X*nx],mode="grid-wrap",order=3)
def sat(m):
    return np.clip(m,0,1)
def save(name,m):
    Image.fromarray(np.uint8(np.clip(m,0,255))).save(root/(name+'.png'),compress_level=3)
def marks(n,avg,skew):
    layer=Image.new("L",(W,H))
    pen=ImageDraw.Draw(layer)
    for i in range(n):
        x,y=rng.uniform(0,W),rng.uniform(0,H)
        angle=rng.normal(0,skew)
        length=min(170,rng.exponential(avg))
        dx,dy=length*np.cos(angle),length*np.sin(angle)
        v=int(rng.uniform(32,255))
        for a,b in [(0,0),(-W,0),(0,H),(0,-H),(W,0)]:
            pen.line((x+a,y+b,x+a+dx,y+b+dy),fill=v)
    return np.asarray(layer,dtype='f')/255

grid(1024,2048)
twist=field(4,4)*.024+field(7,11)*.006+field(15,27)*.0019+field(46,45)*.0008
warp=Y+twist
phase=warp*45+field(6,23,warp)*.18
ring=(phase%1)
stripe=np.exp(-((ring-.24)/.095)**2)
flame=field(4,18,warp)
streak=field(8,78,warp)
fine=field(24,540,warp)
pores=sat((-field(112,905,warp)-1.0)*1.6)
fibre=field(69,840,warp)
micro=rng.standard_normal(X.shape,dtype='f')
scrape=marks(5200,12,.54)
cloud=field(12,13)+.6*field(47,45)+.35*field(96,100)
wear=sat(.78*cloud-1.6+micro*.28)
shade=flame*14+streak*9+fine*6+fibre*4-15*stripe+6*np.cos(phase*6.28)-pores*32+cloud*4+micro*3
glints=wear*34+scrape*63
save('amber',np.stack([151+shade+glints,73+shade*.81+glints,32+shade*.48+glints*.88],axis=-1))
save('satin',94+cloud*10+micro*3+pores*19+wear*34+scrape*42)
save('fibres',149+fine*4+fibre*2+micro*1.6-pores*35-stripe*5-scrape*35)
grid(1024,1024)
coarse=field(5,6)+field(14,13)*.6+field(34,32)*.45
pit=field(90,85)*.45+field(243,261)*.45
grit=rng.standard_normal(X.shape,dtype='f')
brush=field(10,916)
nicks=marks(2450,10,1.1)+marks(1800,26,.074)*.46
chips=sat((coarse*.34+pit*.7+grit*.32-1.33)*2.1)
bright=(nicks*(.7+pit*.42)+chips*.7)
value=70+coarse*2.7+pit*4+grit*3.3+brush*2+bright*78
save('oxide',np.stack([value-2+coarse*1.5,value,value+4-coarse*2],axis=-1))
save('haze',103+coarse*7+pit*8+grit*5+brush*3-45*bright)
save('patina',130+pit*6+grit*3+brush*2-bright*31)
