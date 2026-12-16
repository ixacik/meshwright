"""Generate the five-row keyboard's drawing and placements together. Run from this directory."""
from html import escape
from pathlib import Path
import subprocess

rows = [
    ["esc", *zip('!@#$%^&*()_+', '1234567890-='), (2,"delete")],
    [(1.5,"tab"), *"QWERTYUIOP", ("{","["), ("}","]"), (1.5,("|","\\"))],
    [(1.75,"caps lock"), *"ASDFGHJKL", (":",";"), ('"',"'"), (2.25,"return")],
    [(2.25,"shift"), *"ZXCVBNM", ("<",","), (">","."), ("?","/"), (2.75,"shift")],
    ["control","option",(1.5,"⌘"),(6.5,""),"⌘","←","→","↓","↑"]]
pad = [["clear","=","/","*"],[*"789","−"],[*"456","+"],[*"123","enter"],[(2,"0"),"."]]
svg=['<svg xmlns="http://www.w3.org/2000/svg" width="4096" height="1280" viewBox="0 0 400 125">',
     '<rect width="400" height="125" fill="#c2baa4"/>',
     '<g font-family="Helvetica,Arial,sans-serif" fill="#34332e">']
parts=[]
def letter(x,z,c,pt,center=False):
    a="middle" if center else "start"
    svg.append(f'<text x="{x+200:.3f}" y="{z+62.5:.3f}" font-size="{pt}" text-anchor="{a}">{escape(c)}</text>')
for group,left in [(rows,-183.5),(pad,107.5)]:
    for row,items in enumerate(group):
        cursor=left
        for item in items:
            units,legend=item if isinstance(item,tuple) and isinstance(item[0],(int,float)) else (1,item)
            tall=legend=="enter"
            x=cursor+units*9.5
            z=(row-2)*19+13+9.5*tall
            w,d=units*19-1.05,17.95+19*tall
            cursor+=units*19
            tilt=[-4,-2,0,2,4][row]
            bend=round(14/units,3) if legend else -2
            parts.append(f'    [{x},{z},{w},{d},{tilt},{bend}]')
            u=x-w/2+4
            if isinstance(legend,tuple):
                letter(u,z-1.2,legend[0],3.9)
                letter(u,z+4.4,legend[1],3.9)
            elif legend in ("←","→","↓","↑","⌘"):
                letter(x,z+2,legend,6,True)
            elif len(legend)==1:
                letter(u,z,legend,4.7)
            elif legend:
                letter(x if units==1 else u,z+d/2-4.9,legend,2.95 if len(legend)<6 else 2.67,units==1)
svg.append('</g></svg>')
Path('legends.svg').write_text('\n'.join(svg))
Path('layout.mesh').write_text('# x, z, width, depth in mm, row rake and dish angle in degrees\nlayout = [\n'+',\n'.join(parts)+'\n]\n')
for name in ['legends','fascia','registry']:
    if Path(name+'.svg').exists():
        subprocess.run(['rsvg-convert',name+'.svg','-o',name+'.png'],check=True)
