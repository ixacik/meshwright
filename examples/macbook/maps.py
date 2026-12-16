"""Generate UV maps for the A2485 exterior. Distances on the deck are in mm."""
from pathlib import Path
import math
import numpy as np
from PIL import Image, ImageDraw, ImageFont
D=Path(__file__).parent
rng=np.random.default_rng(16)

def save(a,name):
    Image.fromarray(np.uint8(np.clip(a,0,255))).save(D/(name+'.png'))

def light():
    # A pair of opposing fans of light. Integrate in display pixel space.
    W,H=3456,2234
    x=np.arange(W,dtype='f')[None,:]/W
    out=[]
    for i in range(0,H,96):
        y=np.arange(i,min(i+96,H),dtype='f')[:,None]/H
        v=np.zeros((len(y),W,3),'f')+[2.,2.,6.]
        def glow(cx,cy,sx,sy,c):
            v[:]+=np.exp(-((x-cx)/sx)**2-((y-cy)/sy)**2)[:,:,None]*c
        glow(.25,.36,.33,.32,[2,23,56])
        glow(.49,-.045,.39,.255,[12,56,107])
        glow(.88,.98,.46,.32,[72,6,6])
        glow(.65,.61,.36,.21,[23,3,4])
        for hot in [False, True]:
            a,b=(1-x,1-y) if hot else (x,y)
            # offset the source of each ray to curl the two bundles past one another
            t=a+.1
            q=b-.60+.25*a+.135*np.sin(3.6*a-.7)
            for k in range(23):
                f=k/22
                slope=(f-.57)*1.58
                mid=slope*(.9*t**1.42+.048)+.052*np.sin(f*5.7+1)*t
                width=(.004+(.014+.013*(math.sin(k*7.1)**2))*t**1.5)
                z=(q-mid)/width
                body=np.exp(-z*z*.55)
                line=np.exp(-((z+.75)*2.9)**2)
                halo=np.exp(-z*z*.038)
                length=.31+.55*(math.sin(f*2.9)**2)+.18*math.sin(5.1*k)
                env=np.exp(-((t-.05)/length)**4)*(.68+.32*math.cos(4.2*k))*(1-.46*f)
                if hot:
                    c=[255,22+125*f**3,8+38*(1-f)**5]
                    high=[255,140+85*f,62+90*f]
                else:
                    c=[14+72*(1-f)**5,45+114*f**2,255]
                    high=[106+58*f,191+51*f,255]
                v+=((body*.88+halo*.092)*env)[:,:,None]*c+(line*env*.93)[:,:,None]*high
        out.append(np.uint8(np.clip(v+rng.normal(0,.68,v.shape[:2])[:,:,None],0,255)))
    save(np.concatenate(out),'radiance')

def speaker():
    # Staggered hole field, baked bevel normals and dark absorbent cavities.
    y,x=np.mgrid[:2048,:384]
    u=x/16; v=y/10.24
    z=v-np.round(v)
    w=(u+.5*(np.round(v)%2))%1-.5
    rr=np.hypot(w,z*.866)
    bore=np.clip((.34-rr)*21,0,1)
    bevel=np.exp(-((rr-.343)/.054)**2)
    noise=rng.normal(0,4,w.shape)
    save((1-bore[:,:,None])*([161,161,165]+noise[:,:,None])+bore[:,:,None]*[20,19,23],'perforation')
    save(np.stack([255-bore*160,108+bore*97+noise,173-bore*169],-1),'perforation_orm')
    save(np.stack([128-180*w*bevel+noise,128+156*z*bevel+noise,255-19*bevel],-1),'perforation_n')

P=19
rows=[
 [('esc',1.5)]+['F%d'%i for i in range(1,13)]+['touch'],
 list('~` !1 @2 #3 $4 %5 ^6 &7 *8 (9 )0 _- +='.split())+[('delete',1.5)],
 [('tab',1.5)]+list('QWERTYUIOP')+['{[','}]','|\\'],
 [('caps lock',1.75)]+list('ASDFGHJKL')+[':;',"\"'",('return',1.75)],
 [('shift',2.25)]+list('ZXCVBNM')+['<,','>.','?/']+[('shift',2.25)],
 ['fn','control','option',('command',1.25),('space',5),('command',1.25),'option','left','up','right']]
def keys():
    for i,row in enumerate(rows):
        l=-7.25*P
        for j,k in enumerate(row):
            label,n=k if isinstance(k,tuple) else (k,1)
            w=P*n-2.65
            x=l+n*P/2; z=(i-2.5)*P-47.6
            l+=n*P
            if label=='up':yield i,j,'down',x,z+4.55,w,7.25
            yield i,j,label,x,z+(4.55 if label in ('left','right') else -4.55 if label=='up' else 0),w,7.25 if i==5 and j>=7 else 16.35
        assert abs(l-7.25*P)<.01

def legends():
    S=14
    atlas=Image.new('L',(288*S,120*S))
    d=ImageDraw.Draw(atlas)
    font='/System/Library/Fonts/SFNS.ttf'
    for i,j,label,x,z,w,h in keys():
        x+=144; z+=107.6
        def xy(a,b):return (round((x+a)*S),round((z+b)*S))
        def txt(s,a=0,b=0,size=4.5):
            f=ImageFont.truetype(font,round(size*S))
            bounds=f.getbbox(s)
            px,py=xy(a,b)
            d.text((px-(bounds[0]+bounds[2])/2,py-(bounds[1]+bounds[3])/2),s,font=f,fill=248)
        def line(*points,t=.24):
            d.line([xy(*p) for p in points],fill=240,width=round(t*S),joint='curve')
        def ring(a,b,r,ry=None,t=.23):
            ry=ry or r
            d.ellipse([xy(a-r,b-ry),xy(a+r,b+ry)],outline=242,width=round(t*S))
        def box(a,b,c,e,r=.3):
            d.rounded_rectangle([xy(a,b),xy(c,e)],r*S,outline=248,width=3)
        if label in ('space','touch'):continue
        if label in ('left','right','down','up'):
            txt(dict(left='←',right='→',up='↑',down='↓')[label],size=4.25)
        elif i==0 and j:
            txt(label,0,4.52,2.1)
            if j<3:
                r=1.04 if j==1 else 1.32
                ring(0,-1.7,r)
                for k in range(8):
                    a=math.pi*k/4
                    line(*[(p*math.cos(a),-1.7+p*math.sin(a)) for p in (r+.42,r+.85)])
            elif j==3:
                box(-2.2,-3.45,2.2,-.12)
                for k in range(3):box(-1.75+1.23*k,-2.46,-.75+1.23*k,-.6,.15)
            elif j==4:ring(-.32,-2,1.48);line((.73,-.95),(2,.32),t=.39)
            elif j==5:
                ring(0,-2.47,.85,1.53);line((-1.51,-2.2),(-1.4,-1.2),(-.83,-.56),(0,-.31),(.83,-.56),(1.4,-1.2),(1.51,-2.2));line((0,-.3),(0,.55))
            elif j==6:
                line(*[(1.85,-1.55),(1.55,-.76),(.73,-.06),(-.44,.04),(-1.34,-.53),(-1.74,-1.53),(-1.58,-2.54),(-.85,-3.4),(-.31,-3.55),(-.51,-2.77),(-.2,-1.94),(.42,-1.43),(1.18,-1.36),(1.85,-1.55)])
            elif j<=9:
                for a in [-1.85,.0] if j!=8 else [-1.7]:
                    q=-1 if j==7 else 1
                    d.polygon([xy(q*u,v) for u,v in [(a,-3.2),(a+1.87,-1.77),(a,-.34)]],fill=241)
                if j==8:
                    for a in [.7,1.55]:line((a,-3.2),(a,-.34),t=.52)
            else:
                d.polygon([xy(u,v) for u,v in [(-2,-2.35),(-1.14,-2.35),(0,-3.47),(0,-.05),(-1.14,-1.12),(-2,-1.12)]],fill=243)
                for r in range(j-10):
                    line(*[(.47+(1+r*.75)*math.cos(a),-1.74+(1+r*.75)*math.sin(a)) for a in np.linspace(-.9,.9,12)])
        elif len(label)==1:txt(label,size=4.65)
        elif label=='fn':
            txt('fn',4.47,-4.32,2.8)
            ring(-4.2,4.13,1.69);ring(-4.2,4.13,.77,1.69);line((-5.85,4.13),(-2.55,4.13))
        elif len(label)==2:
            txt(label[0],0,-3.6,3.8);txt(label[1],0,3.6,3.8)
        elif label in ['command','option','control']:
            txt(label,0,4.15,2.83);txt(dict(command='⌘',option='⌥',control='⌃')[label],(w/2-3.96)*(1 if j<4 else -1),-4.1,3.95)
        else:
            f=ImageFont.truetype(font,round(S*2.85))
            s=1 if (j>5) else -1
            txt(label,s*(w/2-2.15-f.getlength(label)/(2*S)),4.27 if label!='esc' else 0,2.85)
    a=np.asarray(atlas,dtype='f')/255
    noise=rng.normal(0,2.6,a.shape).astype('f')
    save(([31,31,34]+noise[:,:,None])*(1-a[:,:,None])+a[:,:,None]*[244,244,240],'keycaps')
    save(np.asarray(atlas),'backlight')
def engraving():
    a=Image.new('L',(3584,2500),255)
    d=ImageDraw.Draw(a)
    for sz,y,text,color in [(161,1250,'MacBook Pro',176),(15,2285,'Designed by Apple in California    Assembled in China    Model A2485',128)]:
        font=ImageFont.truetype('/System/Library/Fonts/SFNS.ttf',sz)
        d.text((1792,y),text,anchor='mm',fill=color,font=font,stroke_width=1 if sz>100 else 0)
    a.save(D/'underside.png')

if __name__=='__main__':
    engraving()
    light()
    speaker()
    legends()
