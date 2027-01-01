#!/usr/bin/env python3
"""The front page's pictures: docs/front/hero.png and the download buttons. Needs Google Chrome.
The little FM-1 is Joakim Eriksson's 3D model (MIT), from a rendered picture with its screen's four corners."""
import base64, os, subprocess, sys, tempfile
ROOT = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
OUT = os.path.join(ROOT, 'docs/front')
# the letters of an LCD: 5 x 7 dots
F = {'F': '11111 10000 10000 11110 10000 10000 10000', 'M': '10001 11011 10101 10101 10001 10001 10001', '-': '000 000 000 111 000 000 000',
     '1': '010 110 010 010 010 010 111', 'B': '11110 10001 10001 11110 10001 10001 11110', 'I': '111 010 010 010 010 010 111',
     'G': '01110 10001 10000 10111 10001 10001 01110', 'S': '01111 10000 10000 01110 00001 00001 11110', 'C': '01110 10001 10000 10000 10000 10001 01110',
     'R': '11110 10001 10001 11110 10100 10010 10001', 'E': '11111 10000 10000 11110 10000 10000 11111', 'N': '10001 11001 10101 10011 10001 10001 10001'}


def dots(word, x, y, d, fill):
    out = []
    for ch in word:
        rows = F[ch].split()
        for r, row in enumerate(rows):
            for c, v in enumerate(row):
                if v == '1':
                    out.append(f'<rect x="{x + c * d:.1f}" y="{y + r * d:.1f}" width="{d * .9:.2f}" height="{d * .9:.2f}"/>')
        x += (len(rows[0]) + 1) * d
    return f'<g fill="{fill}">{"".join(out)}</g>'


def uri(path, kind):
    return f'data:image/{kind};base64,' + base64.b64encode(open(path, 'rb').read()).decode()


def hero(model, corners):
    W, H, k, ox, oy = 1000, 500, .46, -58, 196
    c = [(ox + x * k, oy + y * k) for x, y in corners]
    bx, by, bw = 508, 32, 480                                     # the big screen: whole, its last rows off the bottom edge
    b = [(bx, by), (bx + bw, by), (bx + bw, by + bw), (bx, by + bw)]
    beam = ''
    for i, j, o in ((0, 1, .30), (3, 0, .18), (1, 2, .12), (2, 3, .10)):
        pts = ' '.join(f'{x:.1f},{y:.1f}' for x, y in (c[i], c[j], b[j], b[i]))
        beam += f'<polygon points="{pts}" fill="url(#l)" opacity="{o}"/>'
    html = f'''<!doctype html><meta charset=utf-8><style>*{{margin:0}}body{{width:{W}px;height:{H}px;background:#000;overflow:hidden;position:relative}}
img,svg{{position:absolute}}</style>
<svg style="left:0;top:0" width="{W}" height="{H}"><defs><linearGradient id="l" gradientUnits="userSpaceOnUse" x1="200" y1="0" x2="540" y2="0">
<stop offset="0" stop-color="#9cc4ff"/><stop offset="1" stop-color="#2f6fe0"/></linearGradient></defs></svg>
<img src="{uri(model, 'png')}" style="left:{ox}px;top:{oy}px;width:{1200 * k}px">
<img id="s" src="{uri(os.path.join(ROOT, 'docs/big-screen.png'), 'png')}" style="left:0;top:0;width:600px;height:600px;transform-origin:0 0">
<svg style="left:0;top:0;mix-blend-mode:screen" width="{W}" height="{H}">{beam}</svg>
<img src="{uri(os.path.join(ROOT, 'docs/big-screen.png'), 'png')}" style="left:{bx}px;top:{by}px;width:{bw}px;box-shadow:0 0 0 2px #6aa5ff,0 0 70px #1d4fb0">
<svg style="left:0;top:0" width="{W}" height="{H}">{dots('FM-1', 44, 40, 5.5, '#ffffff')}{dots('BIG', 44, 92, 8.5, '#ffffff')}{dots('SCREEN', 44, 166, 11.6, '#ffffff')}</svg>
<script>const q={[[round(x, 2), round(y, 2)] for x, y in c]},n=600;
const [[x0,y0],[x1,y1],[x2,y2],[x3,y3]]=q,d1=x1-x2,d2=x3-x2,sx=x0-x1+x2-x3,e1=y1-y2,e2=y3-y2,sy=y0-y1+y2-y3,D=d1*e2-d2*e1;
const g=(sx*e2-d2*sy)/D,h=(d1*sy-sx*e1)/D,a=x1-x0+g*x1,b=x3-x0+h*x3,d=y1-y0+g*y1,e=y3-y0+h*y3;
document.getElementById('s').style.transform=`matrix3d(${{[a/n,d/n,0,g/n,b/n,e/n,0,h/n,0,0,1,0,x0,y0,0,1]}})`;</script>'''
    with tempfile.TemporaryDirectory() as t:
        p = os.path.join(t, 'h.html')
        open(p, 'w').write(html)
        subprocess.run(['/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', '--headless=new', '--disable-gpu', f'--user-data-dir={t}/c',
                        '--hide-scrollbars', '--force-device-scale-factor=2', f'--window-size={W},{H}', f'--screenshot={OUT}/hero.png', 'file://' + p],
                       check=True, capture_output=True)


ICON = {'mac': '............ .##########. .#........#. .#........#. .#........#. .#........#. .##########. ............ ############ .##########.',
        'windows': '............ .####.#####. .####.#####. .####.#####. .####.#####. ............ .####.#####. .####.#####. .####.#####. .####.#####.',
        'android': '...######... ...#....#... ...#....#... ...#....#... ...#....#... ...#....#... ...#....#... ...######... ...##..##... ...######...',
        'linux': '############ #..........# #.#........# #..#.......# #...#......# #..#.......# #.#..####..# #..........# #..........# ############'}


def button(key, name, color):
    rects = ''.join(f'<rect x="{20 + c * 3.4:.1f}" y="{19 + r * 3.4:.1f}" width="3.1" height="3.1"/>'
                    for r, row in enumerate(ICON[key].split()) for c, v in enumerate(row) if v == '#')
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="206" height="72" viewBox="0 0 206 72" role="img" aria-label="{name}">'
            f'<rect x="1" y="1" width="204" height="70" rx="6" fill="#000" stroke="#4b5563" stroke-width="2"/><rect x="1" y="64" width="204" height="7" fill="{color}"/>'
            f'<g fill="{color}">{rects}</g><text x="76" y="44" font-family="-apple-system,Segoe UI,Roboto,Arial,sans-serif" font-size="26" font-weight="700" fill="#fff">{name}</text></svg>\n')


if __name__ == '__main__':
    os.makedirs(OUT, exist_ok=True)
    # the colours of the FM-1's own tracks 1 to 4, as in the picture
    for key, name, color in (('mac', 'Mac', '#4a95ff'), ('windows', 'Windows', '#19e6ff'), ('android', 'Android', '#4fdc74'), ('linux', 'Linux', '#a78bfa')):
        open(f'{OUT}/{key}.svg', 'w').write(button(key, name, color))
    if len(sys.argv) > 1:
        hero(sys.argv[1], [(366.73, 249.28), (628.03, 226.11), (676.32, 397.85), (378.29, 428.12)])
