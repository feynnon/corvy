"""Checks the colours of app/ui/tokens.css against WCAG 2.2 AA and prints a table. Text needs 4.5 to 1; edges and marks that carry meaning, 3 to 1.

    python3 design/contrast.py [FILE.css]
"""
import pathlib
import re
import sys

GROUNDS = ['bg', 'side', 'pane', 'hover', 'active']
SHADE = re.compile(r'--shade: rgb\(0 0 0 / (\.\d+)\);')
CAPS = [g + '+cap' for g in GROUNDS + ['bubble', 'chip', 'float']]  # a key's cap: 8 % of --text on the ground
PAIRS = [  # ink, grounds, needs
    ('text', GROUNDS + ['bubble', 'float', 'chip', 'chip-on', 'hit'], 4.5),
    ('soft', GROUNDS + ['bubble', 'float', 'chip'] + CAPS, 4.5),
    ('muted', GROUNDS + ['bubble', 'float', 'bubble+cap'], 4.5),  # the last is a bit darker than the card of a link
    ('accent', GROUNDS + ['bubble', 'float', 'chip'], 4.5),
    ('now', GROUNDS, 4.5),
    ('alert', GROUNDS + ['bubble'], 4.5),
    ('me-text', ['edge'], 3),  # a switch that is off
    ('me-text', ['me', 'me-over'], 4.5),
    ('me-soft', ['me'], 4.5),
    ('me-quiet', ['me'], 3),
    ('me-read', ['me', 'shade'], 3),
    ('read', ['side', 'hover', 'active', 'float'], 3),
    ('new-text', ['new'], 4.5),
    ('new-ink', ['side', 'hover', 'active'], 4.5),
    ('new-line', ['pane'], 3),
    ('edge', ['bg', 'side', 'pane', 'bubble', 'float'], 3),
    ('me', ['pane'], 3),
    ('map-ink', ['map-land', 'map-house', 'map-road', 'map-main', 'map-plaza'], 4.5),  # names have a rim of --map-land
    ('map-ink-green', ['map-land', 'map-green'], 4.5),
    ('map-ink-water', ['map-land', 'map-water'], 4.5),
    ('muted', ['map-land'], 4.5),  # whose map it is
    ('white', ['shade'], 4.5),  # the time on a picture, at its worst: on one that is white
]


def light(h):
    c = [int(h[i:i + 2], 16) / 255 for i in (1, 3, 5)]
    c = [x / 12.92 if x <= .04045 else ((x + .055) / 1.055) ** 2.4 for x in c]
    return .2126 * c[0] + .7152 * c[1] + .0722 * c[2]


def ratio(a, b):
    a, b = sorted((light(a), light(b)), reverse=True)
    return (a + .05) / (b + .05)


def modes(css):
    """The colours by day and by night, by name."""
    found = re.findall(r'--([\w-]+): (?:light-dark\((#[0-9a-f]{6}), (#[0-9a-f]{6})\)|(#[0-9a-f]{6}));', css)
    left = f'{round(255 * (1 - float(SHADE.search(css)[1]))):02x}'  # what a white picture still gives through it
    over = {'white': '#ffffff', 'shade': '#' + left * 3}
    return {n: d or same for n, d, _, same in found} | over, {n: k or same for n, _, k, same in found} | over


def ground(m, name):
    name, cap = (name.split('+') + [''])[:2]
    if not cap:
        return m[name]
    return '#' + ''.join(f"{round(int(m['text'][i:i + 2], 16) * .08 + int(m[name][i:i + 2], 16) * .92):02x}" for i in (1, 3, 5))


def table(day, night):
    for ink, grounds, need in PAIRS:
        worst = [min((ratio(m[ink], ground(m, g)), g) for g in grounds) for m in (day, night)]
        yield ink, need, worst


if __name__ == '__main__':
    css = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else pathlib.Path(__file__).parent.parent / 'app/ui/tokens.css').read_text()
    day, night = modes(css)
    bad = False
    print('| Colour | needs | day, worst case | night, worst case |\n|---|---|---|---|')
    for ink, need, worst in table(day, night):
        bad |= any(r < need for r, _ in worst)
        print(f'| `--{ink}` | {need} | ' + ' | '.join(f'{r:.1f} on `--{g}`{"" if r >= need else " **too low**"}' for r, g in worst) + ' |')
    sys.exit(bad)
