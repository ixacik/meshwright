"""Generate the original skin maps used by Hand.mesh. NumPy and Pillow only.

Box UVs split palm and dorsum at U=.5. Coordinates and wavelengths are mm.
No images are sampled. Ridges are illustrative, not biometric impressions.
"""
from pathlib import Path
import numpy as np
from PIL import Image

HERE = Path(__file__).parent
rng = np.random.default_rng(7633)
W, H = 1680, 3200
X = (np.arange(W, dtype='f')+.5)*192/W - 96
Y = 201-(np.arange(H, dtype='f')+.5)*256/H
sin, cos = np.sin, np.cos

def g(x, width):
    return np.exp(-np.square(x/width))

def noise(mm, aspect=1):
    w, h = round(192/mm), round(256/mm/aspect)
    samples = rng.standard_normal((h,w),dtype='f')
    return np.asarray(Image.fromarray(samples).resize((W,H), Image.Resampling.BICUBIC))

def detail(palm):
    x, y = X[None,:], Y[:,None]
    fine, middle, large = noise(.17), noise(.74), noise(2.8)
    grit = rng.standard_normal((H,W),dtype='f')
    warp = .036*fine+.083*middle+.16*large
    pores = np.maximum(0, fine-1.11)**1.4
    folds = np.zeros_like(fine)
    relief = np.zeros_like(fine)
    # Superficial furrows form an irregular lattice. Stronger at the wrist.
    for i,angle in enumerate([.44,-.56,1.28]):
        t = x*sin(angle)+y*cos(angle)+.35*large+.072*middle+.014*fine
        broken = g(noise(2.3), .87)
        relief += g(sin(t*(2.5+.45*i)),.37)*broken*(.55 if palm else .86)
    wrist = y+.09*x-.002*x*x+.52*cos(.1745*x)
    for i in range(32 if not palm else 13):
        v = wrist+rng.uniform(-7,21)+rng.uniform(-.22,.19)*x+.33*sin(.42*x+i)+warp
        folds += g(v,rng.uniform(.09,.23))*g(x-rng.uniform(-25,25),rng.uniform(5,20))*.34
    if palm:
        distal = y-71.4+.275*x+.0022*x*x+.22*sin(.244*x)+.13*sin(.454*x-.14*y)
        proximal = y-51+.525*x+.001*x*x-.22*sin(.244*x)-.13*sin(.454*x-.14*y)
        radial = x+4.2+.013*(y-27)**2-.26*sin(.349*y)
        for t,at,r in [(distal,x-15,28),(proximal,x+12,31),(radial,y-38,29),(wrist,x,27),(wrist+7.5+.11*x,x,25)]:
            folds += (g(t+.52*warp,.31)+.46*g(t+.23+warp,.12))*g(at,r)
            for i in range(6):
                branch = t+rng.uniform(-3.5,3.5)+rng.uniform(-.36,.37)*at+.47*warp
                folds += .38*g(branch,.14)*g(at-rng.uniform(-15,15),11)
        for i in range(78):
            px,py = rng.uniform(-32,32),rng.uniform(7,90)
            v = y-py+rng.uniform(-1.6,1.8)*(x-px)+.014*(x-px)**2+warp
            folds += g(v,.155)*g(x-px,rng.uniform(3,14))*rng.uniform(.13,.5)
        relief += .57*cos(13.45*(y+.17*x+.003*x*x+.74*large*.07+.12*warp))*g(y-51,43)
    else:
        for px,py in [(-31,85),(-10,88),(11,82),(31,72)]:
            for i in range(14):
                u = x-px
                v = y-py+rng.uniform(-6,6)+rng.uniform(-.38,.38)*u+.037*u*u+warp
                folds += g(v,rng.uniform(.1,.26))*g(u-rng.uniform(-3,3),5.2)*.49
        # Narrow raised veins with a wider soft shoulder.
        a = .89*sin(y*.227)+.53*cos(y*.454)+.32*large
        for t,at,r in [(x+16+.08*y+a+3.6*sin(y*.07),y-42,39),
                       (x-21-.04*y-a+5*sin(y*.056),y-27,40),
                       (x+1.5-.3*y+a+4*sin(.087*y),y-39,27),
                       (y-57+.41*x+.016*x*x+a,x+3,20)]:
            relief -= (g(t,1.68)*2.5+g(t,3)*1.4)*g(at,r)
    # Work in small rectangles around the five local digit axes.
    for px,py,a,l,s in [(-43.5,184,8,1.055,.94),(-11.5,196,1,1.14,.961),
                        (20.2,187,-5,1.085,.901),(47.6,160,-12,.903,.774),(-78,111,34,1.14,1.18)]:
        thumb = a==34
        area = np.ix_((Y>py-(68 if thumb else 91)) & (Y<py+4),
                      (X>px-29) & (X<px+(54 if thumb else 29)))
        xx,yy = np.meshgrid(X[area[1]]-px,Y[area[0]]-py)
        theta = np.deg2rad(a)
        u = (xx*cos(theta)+yy*sin(theta))/s
        v = (yy*cos(theta)-xx*sin(theta))/l
        w = warp[area]
        if palm:
            r = np.hypot(u+.095*v+1.24*sin(v*.24),.83*(v+12))
            relief[area] += .95*cos(14.2*r+1.93*w+.75*sin(u+.46*v))*g(r,10)
            relief[area] += .65*cos(14*(v+.021*u*u+.15*w))*g(v+44,27)*g(u,9)
        for j in ([25,53] if thumb else [24,48,76]):
            if (j==76 or (thumb and j==53)) and not palm:
                continue
            t = v+j+.073*u+.014*u*u
            if palm:
                folds[area] += 1.32*g(t+.55*w,.27)*g(u,8.2)
                if j==48:
                    folds[area] += .77*g(t+3-.12*u+w,.23)*g(u,7)
            for i in range(7 if palm else 21):
                c = rng.uniform(-.066,.062)
                branch = t+rng.uniform(-3.9,3.9)+rng.uniform(-.24,.24)*u+c*u*u+.71*w
                folds[area] += g(branch,rng.uniform(.115,.32))*g(u-rng.uniform(-3,3),rng.uniform(2,6))*rng.uniform(.33,.86)
    envelope = np.clip((x+87)/6,0,1)*np.clip((55-x)/4,0,1)
    folds *= envelope
    relief = relief*envelope
    bump = 158+6.6*grit+8*fine+6*middle-14*pores-14*relief-60*folds
    color = 236+4.6*grit+5.1*fine+4.7*middle+4.4*large-6*pores-2.6*relief-32*np.minimum(folds,1.67)
    return [np.clip(z,0,255).astype('uint8') for z in [bump,color]]

back, palm = detail(False), detail(True)
for name,a,b in zip(['relief','epidermis'],back,palm):
    Image.fromarray(np.hstack((b[:,::-1],a))).save(HERE/(name+'.png'),compress_level=2)
