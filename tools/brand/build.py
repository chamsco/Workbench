"""Build Cauldron's bunny marks (Charles, 27 Dec 2026: the winking bunny redrawn in heavy line, in a
black and a white version; it replaced the 17 Dec one and its pink glossy app icon).

Input: bunny-paths.txt, both of Charles's drawings traced at twice their size, the outline first:
  `K <d>`  the black version, for light ground
  `N <d>`  the white version, for dark ground: its line is thinner, as white on black looks heavier
Writes, into crates/app/assets/brand/ (each one path in black, which the app tints):
  bunny-plain.svg  the black version's line
  bunny-night.svg  the white version's line
  bunny-belly.svg  the whole silhouette, to go under the line
  bunny-tray.png   the app icon at 32 px, the notification-area icon
and, into installer/windows/, cauldron.ico (16-256 px): the white version on a black tile, the exe's
and the installer's icon. Needs cairosvg and ImageMagick's `convert`. Run from the repo root; an
argument names a file to write the app icon to, at 512 px.
"""
import os, subprocess, sys, tempfile

import cairosvg

root = os.getcwd()
here = os.path.join(root, "tools", "brand")
out = os.path.join(root, "crates", "app", "assets", "brand")
lines = [l.split(" ", 1) for l in open(os.path.join(here, "bunny-paths.txt")).read().splitlines() if l.strip()]
SIDE = 1960
# A square round each: the black one spans x 533-2039, y 335-2205; the white one x 525-2033, y 335-2051.
DAY_VB = f"306 290 {SIDE} {SIDE}"
NIGHT_VB = f"299 213 {SIDE} {SIDE}"


def svg(vb, body):
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{vb}">{body}</svg>\n'


def ink(d, fill="#000"):
    return f'<path fill-rule="evenodd" fill="{fill}" d="{d}"/>'


day = [d for k, d in lines if k == "K"]
night = [d for k, d in lines if k == "N"]
files = {
    "bunny-plain.svg": svg(DAY_VB, ink(" ".join(day))),
    "bunny-night.svg": svg(NIGHT_VB, ink(" ".join(night))),
    "bunny-belly.svg": svg(DAY_VB, ink(day[0])),
}
for name, text in files.items():
    open(os.path.join(out, name), "w").write(text)

# The tile leaves the bunny a little air, less than the drawing's own square does.
x, y, _, _ = map(int, NIGHT_VB.split())
pad = 60
tile = svg(
    f"{x - pad} {y - pad} {SIDE + 2 * pad} {SIDE + 2 * pad}",
    f'<rect x="{x - pad}" y="{y - pad}" width="{SIDE + 2 * pad}" height="{SIDE + 2 * pad}" rx="470" fill="#0b0b0c"/>' + ink(" ".join(night), "#fff"),
)


def png(size, to):
    cairosvg.svg2png(bytestring=tile.encode(), write_to=to, output_width=size, output_height=size)


with tempfile.TemporaryDirectory() as t:
    pngs = []
    for s in (16, 24, 32, 48, 64, 128, 256):
        pngs.append(os.path.join(t, f"{s}.png"))
        png(s, pngs[-1])
    png(32, os.path.join(out, "bunny-tray.png"))
    subprocess.run(["convert", *pngs, os.path.join(root, "installer", "windows", "cauldron.ico")], check=True)
if len(sys.argv) > 1:
    png(512, sys.argv[1])
print("wrote", ", ".join(files), "bunny-tray.png and cauldron.ico")
