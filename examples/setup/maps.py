"""Generate print and finish maps. Run from repository root after rendering Liberty."""
from pathlib import Path
import numpy as np
from PIL import Image,ImageDraw,ImageFont
root=Path(__file__).parent
rng=np.random.default_rng(42)
def save(a,name):
    Image.fromarray(np.uint8(np.clip(a,0,255))).save(root/(name+'.png'))
def font(n):
    return ImageFont.truetype('/System/Library/Fonts/Supplemental/Arial.ttf',n)
def text(x,y,s,c='#393839',sz=12):
    d.text((x,y),s,fill=c,font=font(sz))
def desktop():
    global d
    bg=Image.new('RGB',(2048,1152),'#191718')
    d=ImageDraw.Draw(bg)
    for i in range(10):
        text(i*49+12,6,str(i+1)+'   ▪','#fafaff',14)
    text(1012,6,'Arc','#ffffff',14)
    text(1651,6,'100%    ◇     22:38      Wed 16 Dec     2026','#ffffff',14)
    d.rounded_rectangle((7,36,2040,1144),16,'#292425','#665a55',2)
    for i,col in enumerate(['#ff7365','#ffbd5b','#68df68']):
        d.ellipse((26+i*26,54,43+i*26,71),fill=col)
    for i,c in enumerate('◇▣M●X✳◒◈◉◍▶'):
        x,y=19+i%4*59,98+(i//4)*54
        d.rounded_rectangle((x,y,x+51,y+45),10,'#53494a')
        text(x+14,y+8,c,['#eeeef1','#869cea','#fa715c','#ecb15c'][i%4],23)
    text(22,282,'Recents','#bbbbbb',16)
    d.rounded_rectangle((17,315,249,354),9,'#81776d')
    text(28,324,'◎  Liberty · Meshwright','#ffffff',17)
    text(28,377,'+  New','#dddddd',16)
    d.rounded_rectangle((257,42,2038,1142),13,'#fafbf9')
    text(280,59,'‹      ›      ↻        http://127.0.0.1 / Liberty · Meshwright','#777778',17)
    text(280,112,'MW   Meshwright     /     Liberty','#274246',21)
    text(1680,117,'●   Live         Copy view       ◉        ⛶        ▥','#444448',17)
    d.rectangle((257,164,2038,1060),'#e7ebee')
    icon=Image.open('target/liberty.png').convert('RGB').resize((896,896),Image.Resampling.LANCZOS)
    bg.paste(icon.resize((1781,896),Image.Resampling.NEAREST,box=(0,0,1,896)),(257,164))
    bg.paste(icon,(700,164))
    text(280,181,'Liberty   /   Model preview','#4d5254',15)
    d.rounded_rectangle((899,1075,985,1105),5,'#3f4240')
    text(909,1080,'Realtime','#ffffff',16)
    text(1004,1080,'Design       Photography         Custom    ▾         Load view      ↶','#676768',16)
    text(813,1117,'Drag to orbit     Shift-drag to pan     Scroll or pinch to zoom     Click to inspect     Double-click to isolate','#717173',13)
    bg.save(root/'desktop.png')
desktop()
# Contours of a warped multi-scale field, measured in mm. Keep a constant printed stroke.
h,w=1768,4096
y,x=np.ogrid[:h,:w]
x=x.astype('f')*.252
y=y.astype('f')*.252
u=x+10*np.sin(.048*y+.013*x)+6*np.sin(.072*x-.031*y)
v=y+8*np.sin(.049*x+.018*y)+4*np.cos(.076*y+.015*x)
a=4*np.sin(.020*u+.009*v)+3.6*np.cos(.018*v-.006*u)+1.8*np.cos(.022*u-.031*v)+1.2*np.sin(.035*u+.027*v)+.51*np.sin(.06*u+.046*v)
a+=0.18*np.sin(.107*u+.063*v)+.14*np.sin(.092*v-.074*u)+.056*np.sin(.154*u-.108*v)
a*=.79
dy,dx=np.gradient(a)
dist=np.abs((a+.5)%1-.5)/(.00005+np.hypot(dx,dy))
level=21+141*np.clip(2.04-dist,0,1)+rng.normal(0,2,(h,w))
save(level,'contour')
y,x=np.mgrid[:256,:256]%16
r=np.hypot(y-7.5,x-7.5)
save(6+36*np.clip((r-5.0)*2,0,1),'arc')
save(np.clip((r-4.9)*.45,0,1)*235,'bore')
# A subtle splash of violet behind the desk for the non-GI viewer.
y,x=np.mgrid[:512,:1536]
light=np.exp(-((x-647)/497)**2-((y-441)/180)**2)
save(light[:,:,None]*[131,95,206],'wash')
