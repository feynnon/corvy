"""Makes the round network marks of the app (app/ui/networks) from the logos,
unchanged, in the networks' own colours. Logos: simple-icons 16.0.0, Slack from 13.21.0 (CC0).
They belong to their owners and only ever say which network a chat is on.

    python3 design/logos/marks.py
"""
import pathlib
import re

HERE = pathlib.Path(__file__).parent
GROUND = {'whatsapp': '#25d366', 'signal': '#3b45fd', 'messenger': '#0866ff', 'instagram': '#ff0069', 'slack': '#ffffff'}
NAMED = {'messenger': 'facebook'}  # as the app calls it
# White needs an edge on white.
EDGE = '<circle cx="12" cy="12" r="11.4" fill="none" stroke="#171a30" stroke-opacity=".18" stroke-width="1.2"/>'
SLACK = ['#e01e5a'] * 2 + ['#36c5f0'] * 2 + ['#2eb67d'] * 2 + ['#ecb22e'] * 2

for name, ground in GROUND.items():
    d = re.search(r' d="([^"]+)"', (HERE / f'{name}.svg').read_text()).group(1)
    if name == 'slack':
        logo = ''.join(f'<path fill="{c}" d="{p}"/>' for p, c in zip(re.findall(r'M[^M]+', d), SLACK))
    else:
        logo = f'<path fill="#fff" d="{d}"/>'
    size = .58 if name in ('slack', 'instagram') else .66
    (HERE.parent.parent / 'app/ui/networks' / f'{NAMED.get(name, name)}.svg').write_text(
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><circle cx="12" cy="12" r="12" fill="{ground}"/>{EDGE if name == "slack" else ""}'
        f'<g transform="translate(12 12) scale({size}) translate(-12 -12)">{logo}</g></svg>\n')
