"""Builds design/guide/corvy-design-guide.html, one file with everything in it,
from page.html, the tokens, the icons, the logos and the app's own drawings.

    python3 design/guide/build.py
"""
import base64
import pathlib
import re
import sys

HERE = pathlib.Path(__file__).parent
DESIGN = HERE.parent
sys.path.insert(0, str(DESIGN))
from contrast import modes, table  # noqa: E402

css = (DESIGN.parent / 'app/ui/tokens.css').read_text()
day, night = modes(css)
KIND = {'webp': 'image/webp', 'png': 'image/png', 'woff2': 'font/woff2'}
data = lambda p: f'data:{KIND[p.suffix[1:]]};base64,' + base64.b64encode(p.read_bytes()).decode()
tokens = css + '\n.day { color-scheme: light }\n.night { color-scheme: dark }\n'

drawings = dict(re.findall(r"^  (\w+): '(M[^']+)'", (DESIGN.parent / 'app/ui/app.js').read_text(), re.M))
drawings = {k: re.sub(r'(\d)\.(\d+)', r'\1.\2', v) for k, v in drawings.items()}
P = lambda k: f'<path d="{drawings[k]}"/>'
K = lambda k: f'<svg class="k" viewBox="0 0 16 16" aria-hidden="true">{P(k)}</svg>'
YES = '<svg viewBox="0 0 18 18" aria-hidden="true"><path d="M3.500 9.500l3.700 3.700 7.300-8"/></svg>'
NO = '<svg viewBox="0 0 18 18" aria-hidden="true"><path d="M4.500 4.500l9 9M13.500 4.500l-9 9"/></svg>'

count = 0


def inline(path, size, cls=''):
    """An SVG file in the page, with ids of its own."""
    global count
    count += 1
    s = pathlib.Path(path).read_text().strip()
    s = re.sub(r'id="([^"]+)"', rf'id="u{count}-\1"', s).replace('url(#', f'url(#u{count}-')
    return s.replace('<svg ', f'<svg class="{cls}" width="{size}" height="{size}" aria-hidden="true" ', 1)


mark = lambda n, cls='mark', size=18: inline(DESIGN.parent / 'app/ui/networks' / f'{n}.svg', size, cls)

# --- people, as in people.mjs ---------------------------------------------------
js = (DESIGN / 'app/people.mjs').read_text()
person = lambda g, s, c, h: f'<svg viewBox="0 0 40 40" aria-hidden="true"><rect width="40" height="40" fill="{g}"/><circle cx="20" cy="42" r="14" fill="{c}"/><circle cx="20" cy="17" r="7.5" fill="{s}"/><path d="M12 16c0-6 3.500-9 8-9s8 3 8 9c-2-3-4-4.500-8-4.500S14 13 12 16z" fill="{h}"/></svg>'
FACES = {k: person(*v) for k, *v in re.findall(r"(\w+): svg\('0 0 40 40', person\('(#\w+)', '(#\w+)', '(#\w+)', '(#\w+)'\)\)", js)}
FACES['hills'] = '<svg viewBox="0 0 40 40" aria-hidden="true">' + re.search(r"hills: svg\('0 0 40 40', '(.+?)'\)", js).group(1) + '</svg>'
initials = lambda t, c: f'<span style="background: {c}">{t}</span>'
FACES |= {'jonas': initials('JW', '#3d5a80'), 'neigh': initials('N', '#6b4fa0'), 'nadia': initials('NV', '#8a5a1c')}
WHO = {'jonas': ('Jonas Weber', '15:20', 'Passt, ich schicke eine Einladung', 'whatsapp'), 'lea': ('Lea Krause', '14:02', 'You: Bis gleich am Bahnhof', 'signal'),
       'ben': ('Ben Weber', '13:47', 'Holst du die Getränke?', 'whatsapp'), 'hills': ('Kletterrunde', '12:10', 'Tobi: wer ist dabei?', 'signal'),
       'mara': ('Mara Lindt', 'Tue 09:00', 'Danke fürs Vorstellen!', 'whatsapp'), 'neigh': ('Nachbarn', '11:31', 'Sam: Location', 'whatsapp'), 'nadia': ('Nadia Vogt', '24 Dec', 'Frohe Weihnachten!', 'signal')}


def row(who, net=None, cls='', end='', dot='', acts='', name=''):
    title, time, text, own = WHO[who]
    net = own if net is None else net
    return (f'<div class="row {cls}"><div class="face">{FACES[who]}{mark(net) if net else ""}</div><div class="b"><div class="t"><span class="n">{title}</span>{name}<time>{time}</time></div>'
            f'<div class="p">{dot}<span class="x">{text}</span>{end}</div></div>{acts}</div>')


EYE = '<span class="eye"></span>'
fresh = f'<span class="fresh">{EYE}2 new</span>'
down = '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4.4 6.4L8 10l3.6-3.6"/></svg>'
acts = lambda *ks: '<span class="acts">' + ''.join(f'<button type="button" class="ib word">{k.title()}</button>' for k in ks) + '</span>'
group = lambda name, n: f'<div class="sect">{name}<span>{n}</span>{down}</div>'
states = (row('lea', name=K('pin')) + row('ben', cls='new', end=fresh) + row('jonas', cls='on') + row('hills', cls='over', acts=acts('snooze', 'settle'))
          + group('Snoozed', 1) + row('mara') + group('Muted', '1 unread') + row('neigh') + group('Settled', 1) + row('nadia'))

# --- colours -------------------------------------------------------------------------
worst = {ink: w for ink, _, w in table(day, night)}
ABOUT = re.findall(r'^  --([\w-]+): (?:light-dark\(#|#)[^;]+;(?:\s*/\* (.+?) \*/)?', css, re.M)
GERMAN = {'side': 'Spalte mit den Chats', 'bg': 'Knöpfe mit Rand', 'pane': 'der offene Chat', 'bubble': 'Antwortfeld, Sprachnachricht', 'float': 'Menüs', 'float-line': 'Rand von Menüs', 'new-ink': '„2 new“ in der Liste', 'me': 'was du schreibst, der eine blaue Knopf', 'me-over': 'dieser Knopf unter dem Zeiger', 'hover': 'unter dem Zeiger',
          'active': 'der offene Chat', 'chip': 'Schildchen, Knopfgruppen', 'chip-on': 'der gedrückte Knopf darin', 'text': 'Namen, Nachrichten', 'soft': 'zweite Zeile, Zeichen', 'muted': 'Uhrzeiten, Zahlen, Hinweise', 'me-text': 'deine Nachrichten',
          'me-soft': 'Uhrzeit in deinen Nachrichten', 'line': 'zwischen Flächen', 'edge': 'Rand von Feldern in Menüs, ausgeschalteter Schalter', 'accent': 'was man anklicken kann, Tastatur-Ring', 'new': 'neu für dich, sonst nichts',
          'new-line': 'Linie über neuen Nachrichten', 'new-text': 'Zahl auf Gold', 'now': 'gerade jetzt: jemand schreibt', 'alert': 'etwas ging schief', 'hit': 'gefundenes Wort',
          'map-land': 'Land', 'map-green': 'Wald, Park', 'map-plaza': 'Platz', 'map-water': 'Wasser', 'map-house': 'Haus', 'map-road': 'Straße', 'map-main': 'große Straße', 'map-edge': 'Rand der Straßen',
          'map-rail': 'Bahn', 'map-border': 'Grenze', 'map-ink': 'Namen auf der Karte', 'map-ink-green': 'Name eines Parks', 'map-ink-water': 'Name eines Gewässers'}
sw = lambda c: f'<span class="sw-in"><span class="sw" style="--c: {c}"></span></span><code>{c}</code>'
de = lambda r: f'{r:.1f}'.replace('.', ',')
colours = '<tr><th>Name</th><th>Nacht</th><th>Tag</th><th>wofür</th><th>Kontrast<br>Nacht, Tag</th></tr>'
HEADS = {'side': 'Gründe', 'text': 'Tinte', 'line': 'Linien', 'accent': 'Signale', 'map-land': 'Karte'}
for name, _ in ABOUT:
    if name in HEADS:
        colours += f'<tr class="g"><td colspan="5">{HEADS[name]}</td></tr>'
    w = worst.get(name)
    colours += f'<tr><td><code>--{name}</code></td><td>{sw(night[name])}</td><td>{sw(day[name])}</td><td>{GERMAN[name]}</td><td class="num">{de(w[1][0]) + ", " + de(w[0][0]) if w else ""}</td></tr>'

# --- icon -------------------------------------------------------------------------------
facets = re.findall(r'<polygon points="([^"]+)" fill="([^"]+)"', (DESIGN / 'icon/night.svg').read_text())
hero = '<svg class="bird" viewBox="150 150 730 650" aria-hidden="true">' + ''.join(
    f'<polygon style="--i: {i}" points="{p}" fill="{f}" stroke="{f}" stroke-width="1.5" stroke-linejoin="round"/>' for i, (p, f) in enumerate(reversed(facets))) + '<circle cx="742" cy="394" r="16" fill="#ffd257"/></svg>'
bird = ''.join(f'<polygon points="{p}" fill="{f}" stroke="{f}" stroke-width="2" stroke-linejoin="round"/>' for p, f in facets) + '<circle cx="742" cy="394" r="16" fill="#ffd257"/>'
moon = (DESIGN / 'icon/moon.svg').read_text()
tile = re.search(r'<path d="([^"]+)"', moon).group(1)
wrong = lambda ground, inside: f'<svg class="big" viewBox="90 90 844 844" aria-hidden="true"><path d="{tile}" fill="{ground}"/>{inside}</svg>'
mid = lambda t='': f'<g transform="translate(512 512) {t} translate(-513 -474)">{bird}</g>'
flat = ''.join(f'<polygon points="{p}" fill="#c8322b" stroke="#c8322b" stroke-width="2"/>' for p, _ in facets)
nots = ''.join(f'<figure class="no">{pic}<figcaption>{NO}<span>{text}</span></figcaption></figure>' for pic, text in [
    (wrong('#1d1a45', mid()), 'auf dunklem Grund'),
    (wrong('#ffdc85', mid('rotate(-28)')), 'gedreht oder gespiegelt'),
    (wrong('#ffdc85', f'<g transform="translate(-1 38)">{flat}</g>'), 'umgefärbt, ohne Falten'),
    (wrong('#ffdc85', mid('scale(1.32)')), 'angeschnitten'),
    (wrong('#ffdc85', '<g transform="translate(0 -90) scale(1)">' + f'<g transform="translate(512 512) scale(.72) translate(-513 -474)">{bird}</g></g><text x="512" y="826" font-family="-apple-system, sans-serif" font-size="150" font-weight="700" text-anchor="middle" fill="#171a30">Corvy</text>'), 'mit Schrift im Icon')])
clear = (f'<svg width="190" height="190" viewBox="60 60 904 904" aria-hidden="true"><path d="{tile}" fill="#ffdc85"/>{mid()}'
         '<g fill="none" stroke="#a82a24" stroke-width="5" stroke-dasharray="16 12"><rect x="167" y="167" width="690" height="690"/></g>'
         '<g stroke="#a82a24" stroke-width="7"><path d="M100 512h60M864 512h60M512 100v60M512 864v60"/></g></svg>')

# --- measures ------------------------------------------------------------------------------
PINK = '#ff9c8c'
measure = f'''<svg viewBox="0 0 424 168" style="width:100%;max-width:600px;margin:0 auto;display:block" role="img" aria-label="Eine Zeile der Liste mit ihren Maßen: 52 hoch, innen 10 und 8, Bild 36">
<rect x="60" y="52" width="304" height="52" rx="8" fill="{night['hover']}"/>
<circle cx="88" cy="78" r="18" fill="#3d5a80"/><text x="88" y="82" text-anchor="middle" fill="#fff" font-size="12" font-weight="600">JW</text>
<text x="116" y="74" fill="{night['text']}" font-size="13" font-weight="500">Jonas Weber</text><text x="354" y="74" text-anchor="end" fill="{night['muted']}" font-size="12">15:20</text>
<text x="116" y="92" fill="{night['muted']}" font-size="13">Passt, ich schicke eine Einladung</text>
<g stroke="{PINK}" stroke-width="1" fill="none"><path d="M60 44v-10M70 44v-10M60 39h10M106 44v-10M70 39h36M116 44v-10M106 39h10M354 44v-10M364 44v-10M354 39h10"/><path d="M52 52h-10M52 60h-10M47 52v8M52 96h-10M47 60v36M52 104h-10M47 96v8M372 52h10M372 104h10M377 52v52"/></g>
<g fill="{PINK}" font-size="11" text-anchor="middle"><text x="65" y="28">10</text><text x="88" y="28">36</text><text x="111" y="28">10</text><text x="359" y="28">10</text><text x="34" y="60">8</text><text x="34" y="82">36</text><text x="34" y="104">8</text><text x="392" y="82">52</text></g>
<text x="212" y="142" text-anchor="middle" fill="{night['muted']}" font-size="12">Eine Zeile der Liste, in Punkt</text></svg>'''

line = lambda k, text, key='', cls='', now='': f'<div class="{cls}">{K(k)}{text}<span class="now">{now}</span>{key and f"<kbd>{key}</kbd>"}</div>'
parts = (row('ben', cls='new', end=fresh) + row('jonas', cls='on') + row('hills') + group('Snoozed', 1) + row('mara')
         + '<div class="tmenu">' + line('pin', 'Pin', '⇧⌘P') + line('mute', 'Mute', '⇧⌘M') + line('snooze', 'Snooze…', '⌘S', 'h') + line('settle', 'Settle', '⌘E') + line('move', 'Move to…', '⌥⌘M', now='In Private') + line('kept', 'Keep from agents', now='They may read') + '</div>'
         + '<div class="tcard"><p>Message Ben Weber</p><div><button type="button" class="tb go">Send <kbd>↩</kbd></button></div></div>')
LOOKS = {'A': ('Zwei Spalten', 'Gewählt. Eine Leiste statt zwei gibt dem Gespräch auch im kleinen Fenster Platz, und die Bilder bleiben groß genug, um Leute sofort zu erkennen.'),
         'B': ('Drei Spalten', 'Aufgeteilt wie vorher: Ansichten und Netzwerke sind immer zu sehen.'),
         'C': ('Karte am Rand', 'Links dreizeilige Karten wie in T3 Code, rechts eine Karte mit allem über den Chat.'),
         'D': ('Eine Zeile pro Chat', 'Die meisten Chats auf einen Blick, das Gespräch wird schmaler.')}
looks = ''.join(f'<figure><img src="{data(HERE / "pictures" / f"look-{k.lower()}.webp")}" alt="{n}"><figcaption><b>{k} · {n}.</b> {t}</figcaption></figure>' for k, (n, t) in LOOKS.items())

LABELS = {'settle': 'Settle', 'front': 'Bring back', 'snooze': 'Snooze', 'mute': 'Mute', 'unmute': 'Unmute', 'pin': 'Pin', 'unpin': 'Unpin', 'agents': 'Let agents read it', 'kept': 'Keep from agents', 'image': 'Photo', 'video': 'Video', 'audio': 'Voice message', 'sticker': 'Sticker', 'location': 'Location', 'file': 'File'}
FILL = {
    'FONT': data(HERE / 'geologica-sharp.woff2'), 'TOKENS': tokens, 'HERO': hero, 'YES': YES, 'NO': NO, 'COLOURS': colours, 'MEASURE': measure, 'CLEAR': clear, 'NOTS': nots, 'STATES': states, 'PARTS': parts, 'LOOKS': looks,
    'MARKS': ''.join(f'<figure>{mark(n, "", 44)}<figcaption>{t}</figcaption></figure>' for n, t in [('whatsapp', 'WhatsApp'), ('signal', 'Signal'), ('slack', 'Slack'), ('facebook', 'Messenger'), ('instagram', 'Instagram')]),
    'OVER': '<span></span><small>sonst</small><small>mit Zeiger</small>' + ''.join(f'<span>{name}</span>{part.replace("@", "")}{part.replace("@", " h")}' for name, part in [
        ('Knopf', '<button type="button" class="btn@">Reply</button>'),
        ('Blauer Knopf', '<button type="button" class="btn main@">Send</button>'),
        ('Zeichen', f'<button type="button" class="ib@" aria-label="Settle">{K("settle")}</button>'),
        ('Menü', f'<button type="button" class="mi@">{K("mute")}Mute</button>'),
        ('Schalter', '<button type="button" class="sw2@" aria-label="off"></button>'),
        ('Zitat', '<button type="button" class="qu@">Morgen?</button>'),
        ('Wort', '<button type="button" class="wd@">Apfelkuchen</button>')]),
    'HAND': ''.join(f'<div><span class="{cls}">{part}</span><small><b>{name}</b>{what}</small></div>' for name, what, cls, part in [
        ('Gedrückt', 'links sonst, rechts 97 %', '', '<button type="button" class="btn main">Send</button><button type="button" class="btn main p">Send</button>'),
        ('Hinweis', 'nach 600 ms, 4 daneben', 'hinted', f'<span class="hint">Filter <kbd>⇧⌘F</kbd></span><button type="button" class="ib h" aria-label="Filter">{K("filter")}</button>'),
        ('Ring der Tastatur', '2 stark, innen am Rand', '', f'<button type="button" class="btn f">Reply</button><button type="button" class="btn main f">Send</button><button type="button" class="ib f" aria-label="Mute">{K("mute")}</button>'),
        ('Zu treffen', '24 × 24, auch wenn es 18 aussieht', '', '<span class="aim"><i><svg viewBox="0 0 10 10" aria-hidden="true"><path d="M2 2l6 6M8 2l-6 6"/></svg></i></span>'),
        ('Zurück zum Ende', 'weiter oben im Chat', '', f'<span class="toend">To the end {fresh}</span>')]),
    'GLYPHS': ''.join(f'<div>{K(k)}{t}</div>' for k, t in LABELS.items()),
    'DEMO': ''.join(row(w, acts=acts('settle')) for w in ('jonas', 'lea', 'hills')),
    'MUTED yes': group('Muted', '1 unread') + row('neigh'),
    'MUTED no': group('Muted', '<b class="pill">4</b>') + row('neigh', cls='new', end=fresh),
}


def fill(m):
    key = m.group(1)
    if key in FILL:
        return FILL[key]
    what, *rest = key.split()
    if what == 'IMG':
        return data(HERE / 'pictures' / rest[0])
    if what == 'ICON':
        return inline(DESIGN / 'icon' / f'{rest[0]}.svg', rest[1])
    if what in 'KP':
        return {'K': K, 'P': P}[what](rest[0])
    if what == 'ROW' and rest[1] == 'dot':
        return row(rest[0], net='', dot=f'<span style="width:6px;height:6px;border-radius:50%;background:{rest[2]};flex-shrink:0"></span>')
    if what == 'ROW':
        return row(rest[0], rest[1])
    raise KeyError(key)


html = re.sub(r'\{\{([^{}]+)\}\}', fill, (HERE / 'page.html').read_text())
out = HERE / 'corvy-design-guide.html'
out.write_text(html)
print(out, len(html) // 1024, 'KB')
