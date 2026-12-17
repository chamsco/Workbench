"""Build Cauldron's bunny marks (Charles, 17 Dec 2026: the winking bunny, after the 16 Dec lop-eared one).

Inputs, both from Charles's 17 Dec sheet (a pink glossy bunny and the same bunny in black outline):
  bunny-paths.txt  `K <d>` (ink, #070707) and `W <d>` (face and ears, #FDF8F5): the outline bunny traced
                   in a 2048-unit space
  bunny-tile.png   the pink glossy bunny cut out of its white background, 1024 px
Writes, into crates/app/assets/brand/:
  bunny.svg        the bunny in its own colours, no background
  bunny-plain.svg  the ink as one even-odd path in black (the app tints it): the plain mark, and
                   the ink of the coloured mark
  bunny-belly.svg  the face and ears in black (the app tints them cream under the ink)
  bunny-tray.png   the tile at 32 px, the notification-area icon
and, into installer/windows/, cauldron.ico (16-256 px) from the tile: the exe's and the
installer's icon. Needs cairosvg, Pillow and ImageMagick's `convert`. Run from the repo root.
"""
import os, subprocess, sys, tempfile

from PIL import Image

root = os.getcwd()
here = os.path.join(root, "tools", "brand")
out = os.path.join(root, "crates", "app", "assets", "brand")
lines = [l.split(" ", 1) for l in open(os.path.join(here, "bunny-paths.txt")).read().splitlines() if l.strip()]
INK, BELLY = "#070707", "#FDF8F5"
# A square round the bunny (it spans about x 224-1722, y 99-1983).
MARK_VB = "-7 61 1960 1960"


def svg(vb, body):
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{vb}">{body}</svg>\n'


ink = " ".join(d for k, d in lines if k == "K")
face = " ".join(d for k, d in lines if k == "W")
files = {
    "bunny.svg": svg(MARK_VB, f'<path fill="{BELLY}" d="{face}"/><path fill-rule="evenodd" fill="{INK}" d="{ink}"/>'),
    "bunny-plain.svg": svg(MARK_VB, f'<path fill-rule="evenodd" fill="#000" d="{ink}"/>'),
    "bunny-belly.svg": svg(MARK_VB, f'<path fill="#000" d="{face}"/>'),
}
for name, text in files.items():
    open(os.path.join(out, name), "w").write(text)

tile = Image.open(os.path.join(here, "bunny-tile.png")).convert("RGBA")
with tempfile.TemporaryDirectory() as t:
    pngs = []
    for s in (16, 24, 32, 48, 64, 128, 256):
        p = os.path.join(t, f"{s}.png")
        tile.resize((s, s), Image.LANCZOS).save(p)
        pngs.append(p)
    tile.resize((32, 32), Image.LANCZOS).save(os.path.join(out, "bunny-tray.png"))
    subprocess.run(["convert", *pngs, os.path.join(root, "installer", "windows", "cauldron.ico")], check=True)
if len(sys.argv) > 1:
    import cairosvg

    cairosvg.svg2png(bytestring=files["bunny.svg"].encode(), write_to=sys.argv[1], output_width=512, output_height=512)
print("wrote", ", ".join(files), "bunny-tray.png and cauldron.ico")
