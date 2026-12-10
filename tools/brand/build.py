"""Build Cauldron's pufferfish marks from pufferfish-paths.txt (Charles, 10 Dec 2026).

Each line of the paths file is `K <d>` (ink, #070707) or `W <d>` (belly, #FDF8F5), in the
2048-unit space of the original drawing. Writes, into crates/app/assets/brand/:
  pufferfish.svg        the fish in its own colours
  pufferfish-plain.svg  one even-odd path in black (the app tints it): the plain mark, and the
                        ink of the coloured mark
  pufferfish-belly.svg  the belly, eyes and spots in black (the app tints it cream under the ink)
  pufferfish-tile.svg   the app icon: the fish on its lavender-to-cream tile
pufferfish-tray.png (the tile at 32 px, the notification-area icon), and, into
installer/windows/, cauldron.ico (16-256 px) from the tile: the exe's and the installer's icon.
Needs cairosvg and ImageMagick's `convert`. Run from the repository root.
"""
import os, shutil, subprocess, sys, tempfile

root = os.getcwd()
here = os.path.join(root, "tools", "brand")
out = os.path.join(root, "crates", "app", "assets", "brand")
lines = [l.split(" ", 1) for l in open(os.path.join(here, "pufferfish-paths.txt")).read().splitlines() if l.strip()]
INK, BELLY = "#070707", "#FDF8F5"
# A square round the fish (it spans about x 373-1700, y 490-1640).
FISH_VB = "356 383 1364 1364"

def svg(vb, body, size=None):
    wh = f' width="{size}" height="{size}"' if size else ""
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{vb}"{wh}>{body}</svg>\n'

colour = "".join(f'<path d="{d}" fill="{INK if k == "K" else BELLY}"/>' for k, d in lines)
plain = '<path fill-rule="evenodd" fill="#000" d="' + " ".join(d for _, d in lines) + '"/>'
# The tile: Charles's gradient (lavender at the bottom right to cream at the top left).
tile = (
    '<defs><linearGradient id="g" gradientUnits="userSpaceOnUse" x1="1566.13" y1="1828.42" x2="471.089" y2="213.653">'
    '<stop offset="0" stop-color="#c4a2f8"/><stop offset="1" stop-color="#fffff6"/></linearGradient></defs>'
    '<rect x="128" y="128" width="1792" height="1792" rx="420" fill="url(#g)"/>'
    f'<g transform="translate(1024 1024) scale(1.22) translate(-1038 -1065)">{colour}</g>'
)
belly = '<path fill="#000" d="' + " ".join(d for k, d in lines if k == "W") + '"/>'
files = {"pufferfish.svg": svg(FISH_VB, colour), "pufferfish-plain.svg": svg(FISH_VB, plain), "pufferfish-belly.svg": svg(FISH_VB, belly), "pufferfish-tile.svg": svg("0 0 2048 2048", tile)}
for name, text in files.items():
    open(os.path.join(out, name), "w").write(text)

import cairosvg
with tempfile.TemporaryDirectory() as t:
    pngs = []
    for s in (16, 24, 32, 48, 64, 128, 256):
        p = os.path.join(t, f"{s}.png")
        cairosvg.svg2png(bytestring=files["pufferfish-tile.svg"].encode(), write_to=p, output_width=s, output_height=s)
        pngs.append(p)
    shutil.copy(os.path.join(t, "32.png"), os.path.join(out, "pufferfish-tray.png"))
    subprocess.run(["convert", *pngs, os.path.join(root, "installer", "windows", "cauldron.ico")], check=True)
    cairosvg.svg2png(bytestring=files["pufferfish-tile.svg"].encode(), write_to=os.path.join(t, "preview.png"), output_width=512, output_height=512)
    if len(sys.argv) > 1:
        shutil.copy(os.path.join(t, "preview.png"), sys.argv[1])
print("wrote", ", ".join(files), "and cauldron.ico")
