"""Draws the four icons of the second round: the raven of night.svg, as it is,
on light grounds. Each comes twice: <name>.svg, and <name>-small.svg for up to 32
points, where the raven is a little larger, has fewer facets and a larger eye,
and nothing else is in the picture.

    python3 design/icon/draw.py
"""
import pathlib
import re

HERE = pathlib.Path(__file__).parent
NIGHT = (HERE / 'night.svg').read_text()
TILE = re.search(r'<path d="([^"]+)"', NIGHT).group(1)
FACETS = ''.join(re.findall(r'<polygon[^>]+/>', NIGHT))

# The same outline in seven areas instead of thirteen: blue where the light
# falls, one dark body, one lighter neck.
def poly(points, fill):
    return f'<polygon points="{points}" fill="{fill}" stroke="{fill}" stroke-width="3" stroke-linejoin="round"/>'
SMALL = ''.join([
    poly('752,346 640,372 560,520 396,560 404,700 640,668 736,560 724,452 858,414', '#171b36'),
    poly('858,414 752,346 724,452', '#2b3160'),
    poly('560,520 630,400 470,176 396,560', '#171b36'),
    poly('560,520 630,400 470,176', '#2f366a'),
    poly('396,560 404,700 168,772', '#262c56'),
    poly('396,560 168,772 204,640', '#5563c9'),
    poly('396,560 470,176 250,296', '#5563c9'),
])


def raven(scale, dx, dy, small, eye='#ffd257'):
    # The raven's own middle is at (513, 474).
    r = 30 if small else 16
    return (f'<g transform="translate({512 + dx} {512 + dy}) scale({scale}) translate(-513 -474)">'
            f'{SMALL if small else FACETS}<circle cx="742" cy="394" r="{r}" fill="{eye}"/></g>')


def grad(name, a, b):
    return (f'<linearGradient id="{name}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{a}"/>'
            f'<stop offset="1" stop-color="{b}"/></linearGradient>')


FULL = '<rect width="1024" height="1024" fill="{}"/>'.format


def moon(small):
    """The whole tile is the moon: one clear yellow, nothing else."""
    return grad('g', '#ffe9ad', '#ffcf5c'), FULL('url(#g)'), raven(1.06 if small else 1.0, 0, 0, small), ''


def letter(small):
    """Dawn, and the raven brings a sealed letter. At 16 and 32 pixels only the
    light of dawn is left."""
    note = '' if small else (
        '<g transform="translate(650 782) rotate(-7) scale(.96)">'
        + poly('-150,-92 150,-92 150,92 -150,92', '#ffffff')
        + poly('-150,92 0,-14 150,92', '#f1e6e2') + poly('-150,-92 0,22 150,-92', '#fffaf7')
        + '<path d="M-150-92 0 22 150-92" fill="none" stroke="#dcc8c1" stroke-width="7" stroke-linejoin="round"/>'
        '<circle cx="0" cy="24" r="36" fill="#d13a30"/><path d="M36 24A36 36 0 0 1-25.500 49.500L0 24z" fill="#a82a24"/></g>')
    bird = raven(1.06, 0, 0, True) if small else raven(.97, 0, -58, False)
    return grad('g', '#ffe0cf', '#ffb795'), FULL('url(#g)') + note, bird, ''


def bubble(small):
    """The moon has become a speech bubble."""
    b = ('<circle cx="526" cy="486" r="344" fill="#ffffff"/>'
         '<path d="M640 800C700 846 776 868 858 866 812 826 790 772 800 690z" fill="#ffffff"/>')
    return grad('g', '#cdd4ff', '#aab5fa'), FULL('url(#g)') + b, raven(1.06 if small else .98, 0, 0 if small else -8, small), ''


def winter(small):
    """Clear winter air over folded mountains."""
    m = '' if small else (
        poly('40,940 286,752 330,940', '#b3cde4') + poly('286,752 330,940 500,940', '#8db3d3')
        + poly('330,940 716,652 742,940', '#bfd6e9') + poly('716,652 742,940 1040,940', '#8db3d3')
        + poly('716,652 604,735 668,730 722,768', '#ffffff') + poly('716,652 722,768 762,728 822,746', '#e3eef7'))
    return grad('g', '#cfe6f8', '#e6f3fc'), FULL('url(#g)') + m, raven(1.06 if small else 1.0, 0, 0 if small else -62, small), ''


ICONS = {'moon': moon, 'letter': letter, 'bubble': bubble, 'winter': winter}


def svg(name, small):
    defs, back, bird, front = ICONS[name](small)
    k = name + ('s' if small else '')
    body = (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024"><defs><clipPath id="c"><path d="{TILE}"/></clipPath>'
            f'{defs}</defs><g clip-path="url(#c)">{back}{bird}{front}</g></svg>')
    # Ids of their own, so that several can stand in one page.
    return body.replace('id="', f'id="{k}-').replace('url(#', f'url(#{k}-')


if __name__ == '__main__':
    for name in ICONS:
        for small in (False, True):
            (HERE / f'{name}{"-small" if small else ""}.svg').write_text(svg(name, small) + '\n')
