"""Draws Snap's logo: snap.svg, and snap-small.svg for 24 pixels and under."""
import math
def squircle(c=256, r=236, n=5.0, steps=180):
    p = []
    for i in range(steps):
        t = 2 * math.pi * i / steps; a, b = math.cos(t), math.sin(t)
        p.append((c + r * math.copysign(abs(a) ** (2 / n), a), c + r * math.copysign(abs(b) ** (2 / n), b)))
    return 'M' + ' L'.join(f'{x:.1f} {y:.1f}' for x, y in p) + 'Z'
T = squircle()
DEFS = '''<linearGradient id="body" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#3A3C44"/><stop offset=".5" stop-color="#1F2025"/><stop offset="1" stop-color="#121316"/></linearGradient>
<linearGradient id="edge" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fff" stop-opacity=".62"/><stop offset=".45" stop-color="#fff" stop-opacity=".12"/><stop offset="1" stop-color="#fff" stop-opacity=".2"/></linearGradient>
<linearGradient id="ink" gradientUnits="userSpaceOnUse" x1="0" y1="120" x2="0" y2="392"><stop offset="0" stop-color="#fff"/><stop offset="1" stop-color="#CFD2DB"/></linearGradient>
<radialGradient id="sheen" cx=".5" cy="0" r=".9"><stop offset="0" stop-color="#fff" stop-opacity=".2"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></radialGradient>
<filter id="soft" x="-50%" y="-50%" width="200%" height="200%"><feGaussianBlur stdDeviation="46"/></filter>
<filter id="drop" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="9" stdDeviation="9" flood-color="#000" flood-opacity=".5"/></filter>
<clipPath id="tile"><path d="TILE"/></clipPath>'''.replace('TILE', T)
doc = lambda inner: f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512"><defs>{DEFS}</defs>{inner}</svg>'
BASE = f'<path d="{T}" fill="url(#body)"/>'
EDGE = f'<path d="{T}" fill="url(#sheen)"/><path d="{T}" fill="none" stroke="url(#edge)" stroke-width="5" clip-path="url(#tile)"/>'
def glow(*b):
    return '<g clip-path="url(#tile)"><g filter="url(#soft)">' + ''.join(f'<circle cx="{x}" cy="{y}" r="{r}" fill="{c}" opacity="{o}"/>' for x, y, r, c, o in b) + '</g></g>'
# Two opposite crop corners. Together they also trace an S.
MARK = '<g id="mark" fill="none" stroke="url(#ink)" stroke-width="44" stroke-linecap="round" stroke-linejoin="round" filter="url(#drop)"><path d="M352 146H206Q146 146 146 206V238"/><path d="M160 366H306Q366 366 366 306V274"/></g>'
# For the tray: the tile fills its square and the mark is larger and bolder.
SMALL = ('<g transform="translate(256 256) scale(1.075) translate(-256 -256)">' + BASE + EDGE + '</g>'
         '<g fill="none" stroke="#fff" stroke-width="62" stroke-linecap="round" stroke-linejoin="round"><path d="M372 130H196Q130 130 130 196V236"/><path d="M140 382H316Q382 382 382 316V276"/></g>')
for name, inner in (('snap', BASE + EDGE + MARK), ('snap-small', SMALL)):
    open(f'{name}.svg', 'w', newline='\n').write(doc(inner))
    open(f'{name}.html', 'w', newline='\n').write(f'<body style="margin:0;background:transparent"><img src="{name}.svg" width=1024 style="display:block">')
