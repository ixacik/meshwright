"""Generate worn pile and an original red, ivory and indigo floral rug in millimetres."""
from pathlib import Path
import math, random
import numpy as np
from PIL import Image,ImageDraw
random.seed(3)
p=Path(__file__).parent
W,H=2880,2040
carpet=Image.new('RGB',(W,H),'#6b3d34')
d=ImageDraw.Draw(carpet)
ivory='#be9c72'
wine='#663b32'
rust='#965342'
navy='#3e4148'
sand='#9f805d'
leaf='#746e55'
def frame(k,w,c):
    d.rectangle([k,k,W-1-k,H-1-k],outline=c,width=w)
def line(a,b,c,r):d.line((a,b),c,r)
def flower(x,y,r,n=8):
    for i in range(n):
        a=2*math.pi*i/n
        def at(t,q=0):
            return x+r*t*math.cos(a+q),y+r*t*math.sin(a+q)
        d.polygon([at(.16),at(.68,.35),at(1),at(.68,-.35)],ivory if i%2 else rust,outline=navy,width=2)
        line(at(.33),at(.74),navy,2)
    for k,c in [(.33,navy),(.24,sand),(.15,rust),(.078,ivory)]:
        d.ellipse([x-k*r,y-k*r,x+k*r,y+k*r],fill=c)
def diamond(x,y,r,c,width=4):
    pts=[(x+r,y),(x,y+r),(x-r,y),(x,y-r),(x+r,y)]
    d.line(pts,c,width)
d.rectangle([273,273,W-273,H-273],fill='#645049')
for j in range(13):
    for i in range(19):
        x=180+140*i;y=180+140*j
        diamond(x,y,140,navy,7)
        diamond(x,y,131,sand,3)
        flower(x,y,random.choice([26,38,47]))
        for side in (-1,1):
            d.polygon([(x+side*43,y+8),(x+side*58,y+27),(x+side*50,y+41),(x+side*37,y+29)],fill=leaf,outline=ivory)
for w,c in [(635,navy),(608,ivory),(586,rust),(571,sand),(562,wine),(505,navy),(480,wine),(412,ivory),(405,navy),(312,sand),(297,wine),(257,navy)]:
    x,y=W//2,H//2
    pts=[]
    for i in range(64):
        a=math.pi*i/32
        t=w*(1-.058*(i%2)-.08*(i%4==0))
        pts.append((x+t*1.41*math.cos(a),y+t*math.sin(a)))
    d.polygon(pts,fill=c)
for r,n,size in [(512,32,31),(361,24,44),(199,16,36)]:
    for i in range(n):
        a=math.pi*i*2/n
        flower(W/2+r*1.397*math.cos(a),H/2+r*math.sin(a),size)
flower(W/2,H/2,179,16)
for k,w,c in [(0,330,wine),(12,5,ivory),(23,38,navy),(68,6,ivory),(83,5,sand),(234,7,sand),(248,45,navy),(304,16,ivory),(324,4,rust)]:
    frame(k,w,c)
for side in range(2):
    for orient in range(2):
        wh=H if orient else W
        def xy(i,j):
            c=((W if orient else H)-j if side else j)
            return (c,i) if orient else (i,c)
        for k in (42,271):
            for i in range(k,wh-k,34):diamond(*xy(i,k),14,ivory,3)
        for i in range(154,wh-125,168):
            flower(*xy(i,161),72,10)
            flower(*xy(i+84,161),23,6)
            for k in [-47,47]:diamond(*xy(i+84,161+k),24,sand)
rng=np.random.default_rng(16)
y,x=np.ogrid[:H,:W]
grain=1+.09*np.sin(x*2.9)+.06*np.cos(y*2.4)+rng.normal(0,.125,(H,W))
v=np.asarray(carpet)*grain[:,:,None]
Image.fromarray(np.uint8(np.clip(v,0,255))).save(p/'floral.png')
Image.fromarray(np.uint8(np.clip(grain[:512,:512]*128,0,255))).save(p/'pile.png')
