"""Printed wall art and non-identifying display illustrations for the sofa vignette."""
from math import sin,cos,pi
from pathlib import Path
from random import Random
from PIL import Image,ImageDraw,ImageFont
root=Path(__file__).parent
rng=Random(513)
def save(im,name):
    im.save(root/('daybed_'+name+'.png'))
def choose(a):
    return rng.choice(a)
paper='#f7f4ec'
def frame(w,h):
    global im,d
    im=Image.new('RGB',(w,h),paper)
    d=ImageDraw.Draw(im)
def mark(points,c,k):
    d.line(points,c,k,joint='curve')
def line(a,b,c,k=2):
    mark([a,b],c,k)
def pen(points,n=3):
    for j in range(n):
        mark([(x+rng.randrange(-4,5),y+rng.randrange(-4,5)) for x,y in points],choose(['#302725','#584e48','#9d9790']),1)
frame(600,800)
# Old Dutch mill and riverbank, pen and ink.
pen([(30,443),(125,437),(309,442),(386,432),(490,428),(575,434)])
for j in range(92):
    x=rng.randint(35,519)
    y=rng.randint(440,572)
    line((x,y),(x+rng.randint(2,34),y),choose(['#514e4d','#948c87','#bcb7b5']),rng.randint(1,3))
for j in range(23):
    x=rng.randint(25,570)
    if 151<x<355:continue
    y=rng.randint(336,410)
    for k in range(9): pen([(x,424),(x-4,y+14),(x+rng.randint(-23,17),y+rng.randint(-14,28))],1)
pen([(182,439),(215,278),(267,231),(308,276),(342,440),(182,439)],5)
pen([(197,291),(313,290),(279,242),(253,239),(197,291)],3)
for j in range(22):
    pen([(216+j*4,291),(187+j*6,435)],1)
pen([(163,374),(361,374),(350,383),(177,383),(163,374)],6)
for i in range(4):
    a=pi*.31+i*pi/2
    pts=[]
    for u,v in [(3,0),(189,0),(189,28),(41,28),(25,1)]:pts.append((254+u*cos(a)-v*sin(a),302+u*sin(a)+v*cos(a)))
    pen(pts,4)
    for j in range(15):
        u=42+j*10
        pen([(254+u*cos(a),302+u*sin(a)),(254+u*cos(a)-27*sin(a),302+u*sin(a)+27*cos(a))],2)
save(im,'mill')
frame(700,535)
# Small charcoal illustration.
for j in range(260):
    x=rng.gauss(362,59)
    y=rng.gauss(386,6)
    line((x,y),(x+rng.randrange(4,53),y-2),'#bbb3a6',1)
cat=[(294,386),(268,371),(256,347),(254,325),(259,290),(279,237),(300,219),(286,192),(276,162),(284,133),(288,85),(315,108),(369,108),(411,82),(410,139),(415,167),(403,201),(389,219),(402,242),(419,278),(428,326),(434,367),(433,380),(385,382),(365,375),(357,340),(358,376),(331,387),(294,386)]
pen(cat,5)
pen([(264,365),(224,375),(184,371),(161,356),(157,335),(169,313),(182,306),(185,312),(176,332),(177,345),(197,354),(225,358),(254,347)],4)
for s in [-1,1]:
    def eye(x,y):return (349+s*x,y)
    pen([eye(56,158),eye(36,149),eye(21,153),eye(29,167),eye(47,165),eye(56,158)],4)
    for j in range(7):
        pen([eye(17,186+j),eye(49,182+j*2),eye(88,174+j*4)],1)
    pen([eye(4,175),eye(14,174),eye(2,185),eye(13,193),eye(30,188)],4)
    pen([eye(3,240),eye(16,310),eye(13,368),eye(20,379)],3)
for j in range(134):
    x=rng.randint(282,326)
    y=rng.randint(247,361)
    pen([(x,y),(x+8,y+12)],1)
save(im,'study')
frame(600,800)
# Delft-blue canal.
palette=['#355882','#749ec2','#315882','#587da9','#4f7ca4','#1d395a']
d.rectangle((17,127,582,676),'#a6cde2')
for x in range(18,580,80):
    w=rng.randint(63,80)
    y=rng.randint(203,390)
    c=choose(palette)
    d.polygon([(x,y),(x+w/2,y-56),(x+w,y),(x+w,513),(x,513)],c)
    line((x,y),(x+w/2,y-56),'#e9edf0',4)
    line((x+w/2,y-56),(x+w,y),'#e9edf0',4)
    for j in range(y+12,480,42):
        for k in range(3):
            p=x+10+k*20
            d.rectangle((p,j,p+11,j+26),choose(palette),outline='#ebf5f9',width=2)
d.rectangle((17,510,582,676),'#618bac')
for j in range(630):
    x=rng.randint(18,540)
    y=rng.randint(515,675)
    line((x,y),(x+rng.randint(2,38),y),choose(palette+['#d7e7ed']),rng.randint(1,4))
d.polygon([(110,565),(352,565),(327,577),(138,578)],'#14284d')
d.rectangle((166,534,272,565),'#f0efea')
for i in range(6):
    d.rectangle((170+i*17,537,182+i*17,559),'#355882')
save(im,'canal')
frame(960,600)
# Night desktop and editor windows.
for j in range(600):
    c=(int(13+57*j/600),int(17+15*j/600),int(62+83*j/600))
    line((0,j),(960,j),c)
d.rounded_rectangle((45,62,913,550),15,'#d7e9f7')
d.rectangle((51,97,225,539),'#e6ecfa')
d.rectangle((226,97,907,539),'#fcfcff')
for i,c in enumerate(['#ff7365','#ffbd5b','#68df68']):d.ellipse((64+i*19,73,76+i*19,85),c)
for i in range(13):
    d.rounded_rectangle((70,131+i*27,70+rng.randint(38,141),138+i*27),3,'#828798')
for i in range(19):
    d.rounded_rectangle((281,133+i*19,280+rng.randint(103,547),141+i*19),2,'#8293ab' if i%5 else '#31435b')
for i in range(16):
    x=221+i*33
    d.rounded_rectangle((x,565,x+25,591),6,choose(['#e4e6f3','#7768aa','#bf7979','#668fec']))
save(im,'editor')
