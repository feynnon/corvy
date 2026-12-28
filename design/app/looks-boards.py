"""Boards for the design canvas: the four layouts of looks.mjs, each by day
and by night. The pictures lie next to the boards as looks/LETTER-day.webp.

    python3 design/app/looks-boards.py OUT_FOLDER
"""
import pathlib
import sys

OUT = pathlib.Path(sys.argv[1])
FONT = '-apple-system, BlinkMacSystemFont, Inter, system-ui, sans-serif'
W, H = 1344, 1800
LOOKS = {
    'A': ('Zwei Spalten', 'Suche, Chats und Fächer stehen in einer Leiste, daneben hat das Gespräch viel Platz.'),
    'B': ('Drei Spalten', 'Aufgeteilt wie heute: Ansichten und Netzwerke sind immer zu sehen.'),
    'C': ('Karte am Rand', 'Links dreizeilige Karten wie in T3 Code, rechts eine Karte mit allem über den Chat.'),
    'D': ('Eine Zeile pro Chat', 'Die meisten Chats auf einen Blick und die Tasten unten in der Leiste; das Gespräch wird schmaler.'),
}


def picture(letter, light, name):
    return (f'<img src="looks/{letter}-{light}.webp" alt="{name}, {"hell" if light == "day" else "dunkel"}" '
            'style="width: 1280px; height: 800px; display: block; border-radius: 12px; box-shadow: 0 0 0 1px #c9ccda">')


for letter, (name, about) in LOOKS.items():
    title = f'{letter} · {name}' + (' (Empfehlung)' if letter == 'A' else '')
    (OUT / f'Look{letter}.dc.html').write_text(f'''<!doctype html>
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
<div style="width: {W}px; height: {H}px; box-sizing: border-box; padding: 32px; background: #e4e6ef; color: #14152a; font-family: {FONT}; display: flex; flex-direction: column; gap: 24px">
<div style="display: flex; flex-direction: column; gap: 8px"><h1 style="margin: 0; font-size: 30px; line-height: 38px; font-weight: 600">{title}</h1><p style="margin: 0; font-size: 20px; line-height: 28px; color: #4b4f6b">{about}</p></div>
{picture(letter, 'day', name)}
{picture(letter, 'night', name)}
</div>
</x-dc>
<script type="text/x-dc" data-dc-script data-props='{{"$preview":{{"width":{W},"height":{H}}}}}'>
class Component extends DCLogic {{
renderVals() {{ return {{}}; }}
}}
</script>
</body>
</html>
''')
