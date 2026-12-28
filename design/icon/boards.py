"""Boards for the design canvas: each icon in the places where it is seen, and
all of them next to today's. The pictures (icons/NAME-PIXELS.png, twice the
points) are what macOS itself makes of the packed icon.

    python3 design/icon/boards.py OUT_FOLDER
"""
import pathlib
import sys

OUT = pathlib.Path(sys.argv[1])
FONT = '-apple-system, BlinkMacSystemFont, Inter, system-ui, sans-serif'
NAMES = {'night': 'Heute', 'moon': 'A · Mond', 'letter': 'B · Brief', 'bubble': 'C · Sprechblase', 'winter': 'D · Winter'}
LIGHT = dict(bg='#ffffff', wall='#c3cfdd', dock='#eef2f7', text='#1c1c1e', soft='#5c5c63', line='#e2e2e6', pick='#d9d9de', card='#f6f7f9')
DARK = dict(bg='#1e1e20', wall='#262b3a', dock='#3a4052', text='#f2f2f4', soft='#a9a9b1', line='#3a3a3e', pick='#45454c', card='#3a4052')


def img(name, pt):
    return f'<img src="icons/{name}-{pt * 2}.png" alt="" style="width: {pt}px; height: {pt}px; display: block; flex-shrink: 0">'


def tile(pt, bg, inner):
    # macOS leaves a tenth around every icon.
    return (f'<svg aria-hidden="true" width="{pt}" height="{pt}" viewBox="0 0 100 100" style="display: block; flex-shrink: 0">'
            f'<rect x="10" y="10" width="80" height="80" rx="20" fill="{bg}"></rect>{inner}</svg>')


# Neighbours in the Dock: made-up apps in the colours that real ones have.
NEXT = [('#2f7cf6', '<circle cx="50" cy="50" r="22" fill="#ffffff"></circle>'),
        ('#30c25b', '<rect x="28" y="34" width="44" height="30" rx="12" fill="#ffffff"></rect>'),
        ('#fbfbfd', '<path d="M28 38h44M28 50h44M28 62h28" stroke="#c9c9d0" stroke-width="6" stroke-linecap="round"></path>'),
        ('#17181c', '<path d="M32 38l14 12-14 12M52 64h18" fill="none" stroke="#ffffff" stroke-width="6" stroke-linecap="round" stroke-linejoin="round"></path>'),
        ('#f2683c', '<path d="M50 28l20 38H30z" fill="#ffffff"></path>')]


def dock(name, c):
    n = [tile(48, *x) for x in NEXT]
    return (f'<div style="background: {c["wall"]}; border-radius: 12px; height: 104px; display: flex; align-items: center; justify-content: center">'
            f'<div style="display: flex; gap: 4px; padding: 6px 8px; border-radius: 18px; background: {c["dock"]}">{n[0]}{n[1]}{n[2]}{img(name, 48)}{n[3]}{n[4]}</div></div>')


def finder(name, c):
    def row(icon, text, kind, on=False):
        return (f'<div style="display: flex; align-items: center; gap: 7px; height: 24px; padding: 0 10px; border-radius: 6px; font-size: 13px; color: {c["text"]}'
                f'{"; background: " + c["pick"] if on else ""}">{icon}<span>{text}</span><span style="margin-left: auto; color: {c["soft"]}; font-size: 12px">{kind}</span></div>')
    t = [tile(16, *x) for x in NEXT]
    return (f'<div style="background: {c["bg"]}; border: 1px solid {c["line"]}; border-radius: 12px; padding: 8px; display: flex; flex-direction: column">'
            + row(t[2], 'Aufgaben', 'Programm') + row(img(name, 16), 'Corvy', 'Programm', True) + row(t[0], 'Kompass', 'Programm') + row(t[3], 'Terminal', 'Programm') + '</div>')


def note(name, c):
    return (f'<div style="background: {c["wall"]}; border-radius: 12px; padding: 16px; display: flex; justify-content: center">'
            f'<div style="width: 100%; box-sizing: border-box; display: flex; gap: 10px; align-items: center; padding: 10px 12px; border-radius: 16px; background: {c["card"]}; color: {c["text"]}; font-size: 13px; line-height: 1.35">'
            f'{img(name, 38)}<div style="min-width: 0"><div style="font-weight: 600">Lea Krause</div><div>Der Zug ist da, bis gleich!</div></div>'
            f'<span style="margin-left: auto; align-self: flex-start; color: {c["soft"]}; font-size: 12px">jetzt</span></div></div>')


def sizes(name, c):
    cell = lambda pt: (f'<div style="display: flex; flex-direction: column; align-items: center; gap: 8px"><div style="height: 64px; display: flex; align-items: center">{img(name, pt)}</div>'
                       f'<span style="font-size: 12px; color: {c["soft"]}">{pt}</span></div>')
    return (f'<div style="flex: 1; background: {c["bg"]}; border: 1px solid {c["line"]}; border-radius: 12px; display: flex; align-items: center; justify-content: space-around; padding: 14px 18px">'
            + ''.join(cell(p) for p in (64, 32, 24, 16)) + '</div>')


def page(title, w, h, body):
    return f'''<!doctype html>
<html lang="de">
<head>
<meta charset="utf-8">
<title>{title}</title>
<script src="./support.js"></script>
</head>
<body>
<x-dc>
<helmet>
<style>
body{{margin:0}}
a{{color:#4350b5}}a:hover{{color:#2f3a8f}}
</style>
</helmet>
<div style="width: {w}px; height: {h}px; box-sizing: border-box; padding: 32px; background: #eceef4; color: #1c1c1e; font-family: {FONT}; display: flex; flex-direction: column; gap: 20px">
{body}
</div>
</x-dc>
<script type="text/x-dc" data-dc-script data-props='{{"$preview":{{"width":{w},"height":{h}}}}}'>
class Component extends DCLogic {{
renderVals() {{ return {{}}; }}
}}
</script>
</body>
</html>
'''


def one(name):
    def part(label, f):
        return (f'<div style="display: flex; flex-direction: column; gap: 8px"><h2 style="margin: 0; font-size: 13px; font-weight: 600">{label}</h2>'
                f'<div style="display: grid; grid-template-columns: 1fr 1fr; gap: 16px">{f(name, LIGHT)}{f(name, DARK)}</div></div>')
    top = (f'<div style="display: flex; gap: 24px; align-items: stretch">{img(name, 256)}'
           f'<div style="flex: 1; display: flex; flex-direction: column; gap: 12px">{sizes(name, LIGHT)}{sizes(name, DARK)}</div></div>')
    return page(NAMES[name], 860, 770, top + part('Dock', dock) + part('Finder', finder) + part('Mitteilung', note))


def everything():
    def line(pts, c):
        cells = ''.join(f'<div style="flex: 1; display: flex; align-items: center; justify-content: center; gap: 18px">{"".join(img(n, p) for p in pts)}</div>' for n in NAMES)
        return f'<div style="display: flex; background: {c["bg"]}; border: 1px solid {c["line"]}; border-radius: 12px; padding: 16px 0">{cells}</div>'
    head = ''.join(f'<div style="flex: 1; text-align: center; font-size: 16px; font-weight: 600">{t}{" (Empfehlung)" if n == "moon" else ""}</div>' for n, t in NAMES.items())
    big = ''.join(f'<div style="flex: 1; display: flex; justify-content: center">{img(n, 256)}</div>' for n in NAMES)
    return page('Alle nebeneinander', 1500, 600, f'<div style="display: flex">{head}</div><div style="display: flex">{big}</div>{line((64, 32, 24, 16), LIGHT)}{line((64, 32, 24, 16), DARK)}')


for i, name in zip('ABCD', ('moon', 'letter', 'bubble', 'winter')):
    (OUT / f'Icon{i}.dc.html').write_text(one(name))
(OUT / 'Icons.dc.html').write_text(everything())
