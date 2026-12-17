"""Print artwork for the four books at the window, in reading orientation."""
from pathlib import Path
from math import sin, cos, pi
from random import Random
from PIL import Image, ImageDraw, ImageFont

root = Path(__file__).parent
rng = Random(53)
ink = '#17203a'
gold = '#ffe5ae'


def font(size, face='Arial'):
    return ImageFont.truetype('/System/Library/Fonts/Supplemental/'+face+'.ttf', size)


def globe(draw, x, y, r):
    draw.ellipse((x-r,y+r*.73,x+r*.9,y+r*1.14), '#33385b')
    for i in range(r):
        c = i/r
        draw.ellipse((x-r+i,y-r+i*.65,x+r-i,y+r-i*1.35),
                     (58+int(169*c),79+int(155*c),146+int(108*c)))
    for f in (.35,.72):
        draw.ellipse((x-r*f,y-r,x+r*f,y+r),outline='#aabfea',width=2)
        draw.ellipse((x-r,y-r*f,x+r,y+r*f),outline='#bbcdf3',width=2)
    for land in [[(-.98,-.19),(-.32,-.13),(-.15,.04),(.13,.14),(.09,.45),(.66,.62),(.05,.95),(-.28,.6),(-.39,.18),(-.81,.12)],
                 [(.7,-.63),(.98,-.13),(.67,.23),(.39,.15),(.52,-.11)]]:
        draw.polygon([(x+r*u,y+r*v) for u,v in land], '#faf5e3')
    draw.arc((x-r+6,y-r+6,x+r-6,y+r-6),195,266,'white',4)


def paragraph(draw, text, x, y, width, size, leading, color=ink, face='Arial'):
    f = font(size, face)
    line = ''
    for word in text.split()+['']:
        if not word or f.getlength(line+word)>width:
            draw.text((x,y),line,color,f)
            y += leading
            line = ''
        line += word+' '
    return y


def algebra():
    im = Image.new('RGB',(1664,2112),'#a6c1ee')
    d = ImageDraw.Draw(im)
    for x in range(im.width):
        t = 1-(1-x/im.width)**4
        d.line((x,0,x,324),(75+int(91*t),118+int(75*t),197+int(41*t)))
    globe(d,132,161,79)
    d.text((236,89),'GLOBAL\nEDITION',ink,font(58),spacing=3)
    paragraph(d,'This is a special edition of an established title widely used by colleges and universities throughout the world. Pearson published this exclusive edition for the benefit of students outside the United States and Canada. If you purchased this book within the United States or Canada, you should be aware that it has been imported without the approval of the Publisher or Author.',610,59,975,28,34)
    y = paragraph(d,'Linear Algebra and Its Applications, now in its sixth edition, not only follows the recommendations of the original Linear Algebra Curriculum Study Group (LACSG) but also includes ideas currently being discussed by the LACSG 2.0 and continues to provide a modern elementary introduction to linear algebra. This edition adds exciting new topics, examples, and online resources to highlight the linear algebraic foundations of machine learning, artificial intelligence, data science, and digital signal processing.',90,383,1478,31,42)
    d.text((90,y+27),'Features',ink,font(34,'Arial Bold'))
    y += 96
    for lead,body in [
        ('Many fundamental ideas of linear algebra are introduced early,','in the concrete setting of a system of linear equations.'),
        ('Utilizing a modern view of matrix multiplication','simplifies many arguments and ties vector space ideas into the study of linear systems.'),
        ('Every major concept is given a geometric interpretation','to help students learn better by visualizing the idea.'),
        ('Keeping with the recommendations of the original LACSG,','because orthogonality plays an important role in computer calculations and numerical linear algebra, and because inconsistent linear systems arise so often in practical work, a comprehensive treatment of both orthogonality and the least-squares problem is provided.'),
        ('Projects at the end of each chapter','cover a wide range of themes including using linear transformations to create art and detecting and correcting errors in encoded messages.'),
        ('NEW! Resource Answers','provide advice and exercises to encourage students to check their computations and explain their reasoning.')]:
        d.text((88,y),'•',ink,font(33))
        d.text((123,y),lead,ink,font(30,'Arial Bold'))
        y = paragraph(d,body,124,y+38,1430,30,38)+17
    d.line((90,1760,1570,1760),'#758eb3',3)
    d.text((95,1860),'Pearson',ink,font(64,'Times New Roman Bold'))
    d.rectangle((1094,1800,1560,2035),'white')
    for x in range(1120,1536,6):
        d.line((x,1826,x,1990),ink,rng.randint(1,5))
    d.line((1616,0,1616,2112),'#9bb2d8',3)
    im.save(root/'algebra.png')


algebra()
for name,base,h in [('lay','#7596ca',248),('griffiths','#641b20',208),('petzold','#182333',176),('ostep','#171719',304)]:
    im = Image.new('RGB',(2112,h),base)
    d = ImageDraw.Draw(im)
    def title(x,text,size,fill,face='Arial'):
        d.text((x,h//2),text,fill,font(size,face),anchor='lm')
    if name=='lay':
        globe(d,116,123,71)
        d.text((224,72),'GLOBAL\nEDITION',ink,font(44))
        title(526,'Linear Algebra and Its Applications',74,ink)
        d.text((1746,78),'SIXTH\nEDITION',ink,font(39))
    if name=='griffiths':
        cap = Image.new('RGB',(208,520),base)
        c = ImageDraw.Draw(cap)
        c.text((104,42),'GRIFFITHS\nSCHROETER',gold,font(27,'Times New Roman Italic'),anchor='ma',align='center',spacing=9)
        c.rectangle((41,163,167,348),outline=gold,width=3)
        c.polygon([(51,207),(82,238),(129,238),(154,207),(143,306),(104,333),(64,299)],'#201819')
        c.polygon([(65,300),(103,264),(143,299),(124,345),(81,345)],'#eadaba')
        for x in (82,124):
            c.ellipse((x-6,252,x+6,265),gold)
        c.polygon([(95,281),(111,281),(104,291)],ink)
        im.paste(cap.transpose(Image.Transpose.ROTATE_90),(0,0))
        title(438,'I N T R O D U C T I O N   T O',36,gold,'Times New Roman')
        title(955,'QUANTUM MECHANICS',69,gold,'Times New Roman')
    if name=='petzold':
        for i in range(160):
            x,y=rng.randint(460,1520),rng.randint(124,175)
            d.line((x,y,x+2,y+2),rng.choice(['#ac8652','#4e6673',gold]),2)
        title(94,'P E T Z O L D',43,gold,'Arial Bold')
        title(709,'C   O   D   E',108,'#f5964d')
        d.text((1690,49),'SECOND\nEDITION',gold,font(34))
    if name=='ostep':
        title(69,'Operating Systems: Three Easy Pieces',77,'#f1ece1')
        title(1625,'Arpaci-Dusseau',47,'#e3dbcf')
    im.transpose(Image.Transpose.ROTATE_270).save(root/(name+'.png'))
    if name=='ostep':
        im=Image.new('RGB',(1140,1550),base)
        d=ImageDraw.Draw(im)
        paragraph(d,'Operating Systems: Three Easy Pieces is the culmination of years of teaching at the University of Wisconsin–Madison. The book explores virtualization, concurrency and persistence.',52,40,1036,28,36,'#eee8df')
        im.save(root/'systems.png')

# Edge of the page block and the small gridded insert in the front pocket.
im = Image.new('RGB',(512,256),'#efe3c9')
d = ImageDraw.Draw(im)
for y in range(256):
    t = rng.randrange(-18,10)
    d.line((0,y,512,y), (238+t,224+t,196+t))
im.save(root/'leaves.png')
im = Image.new('RGB',(740,565),'#f2df9e')
d = ImageDraw.Draw(im)
d.rectangle((55,45,557,524),'#956939')
for x in range(59,557,8):
    for y in range(49,525,8):
        t = sin(x*.027+y*.009)+cos(x*.023-y*.02)+.29*rng.random()
        d.rectangle((x,y,x+6,y+6),['#3d3127','#899047','#ecac3c','#e7c288'][min(3,int(abs(t)*2))])
        d.line((x,y,x+4,y),'#fff2bb')
d.text((590,45),'V',ink,font(76,'Times New Roman Bold'))
im.save(root/'clipping.png')

# Soft moulded ovals in the tray walls. Two offset rows per repeat.
im=Image.new('L',(512,512),223)
d=ImageDraw.Draw(im)
for x,y in [(128,128),(384,384)]:
    for i in range(24):
        d.ellipse((x-106+i,y-62+i,x+106-i,y+62-i),int(132+91*cos(pi*i/23)))
im.save(root/'tray_relief.png')
