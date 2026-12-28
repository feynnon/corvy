# Draws the icon on light grounds from night.svg: light-a … light-d.svg, and
# light.html, which shows them next to each other down to 16 pixels.
import re,pathlib
S=pathlib.Path(__file__).parent
src=(S/'night.svg').read_text()
CLIP=re.search(r'<path d="([^"]+)"',src).group(1)
BIRD=''.join(re.findall(r'<polygon[^>]+/>',src))
def icon(k,defs,back,scale=1.04,dx=0,dy=36,eye='#ffd257',front=''):
    # The raven's own middle is at (513, 474).
    t=f'translate({512+dx} {474+dy}) scale({scale}) translate(-513 -474)'
    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" role="img"><defs><clipPath id="{k}c"><path d="{CLIP}"/></clipPath>{defs}</defs><g clip-path="url(#{k}c)">{back}<g transform="{t}">{BIRD}<circle cx="738" cy="392" r="15" fill="{eye}"/></g>{front}</g></svg>'''
def grad(i,a,b): return f'<linearGradient id="{i}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{a}"/><stop offset="1" stop-color="{b}"/></linearGradient>'
full=lambda g:f'<rect width="1024" height="1024" fill="{g}"/>'
L={
 # The whole tile is the moon.
 'LightA':icon('la',grad('la1','#fdf3d6','#f2d999'),full('url(#la1)')),
 # Paper white with a full moon.
 'LightB':icon('lb',grad('lb1','#ffffff','#e6e9f6'),full('url(#lb1)')+'<circle cx="566" cy="452" r="300" fill="#ffdf8f"/>'),
 # Dawn, moon low.
 'LightC':icon('lc',grad('lc1','#c9d2ff','#ffd9c2'),full('url(#lc1)')+'<circle cx="566" cy="452" r="300" fill="#fff6e2"/>'),
 # Gold.
 'LightD':icon('ld',grad('ld1','#ffd76a','#ffb52e'),full('url(#ld1)'),eye='#ffd76a'),
}
L['Now']=src
for k,v in L.items(): k!='Now' and (S/f'light-{k[-1].lower()}.svg').write_text(v)
def at(k,n): return L[k].replace('<svg ',f'<svg width="{n}" height="{n}" style="display:block;flex-shrink:0" ',1).replace('id="',f'id="{k}{n}').replace('url(#',f'url(#{k}{n}')
rows=''
for k in ['Now','LightA','LightB','LightC','LightD']:
    small=''.join(at(k,n) for n in (64,40,32,24,16))
    dock=lambda bg:f'<div style="background:{bg};padding:12px;border-radius:14px;display:flex;gap:10px;align-items:center">'+at(k,49)+at(k,33)+at(k,17)+'</div>'
    rows+=f'<div style="display:flex;flex-direction:column;align-items:center;gap:18px;font:600 15px -apple-system">{k}{at(k,230)}<div style="display:flex;gap:12px;align-items:end">{small}</div>{dock("#e9eef4")}{dock("#1d1f26")}</div>'
(S/'light.html').write_text(f'<!doctype html><meta charset=utf-8><body style="margin:0;background:#fff"><div style="display:flex;gap:34px;padding:26px">{rows}</div>')
