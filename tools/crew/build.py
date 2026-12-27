#!/usr/bin/env python3
"""Draws the crew: original low-poly pixel cats, one per coat and mood.

    python3 tools/crew/build.py [--sheet out.png]

Every cat is the same set of flat facets (coordinates below, in a 128px square) filled from its
coat's colours with no smoothing, then scaled up by whole pixels, so it reads as low-poly art
seen through big pixels. Writes crates/app/assets/crew/<coat>-<mood>.png (the bust that sits on
the chat box) and <coat>-<mood>-face.png (the close crop in the sidebar)."""
import pathlib, sys
from PIL import Image, ImageDraw

OUT = pathlib.Path(__file__).resolve().parents[2] / "crates/app/assets/crew"
N, UP = 128, 3

# fur: lightest to darkest. ear: inner ear light, dark. eye: light, dark. scarf: light, mid, dark.
COATS = {
    "snow":   dict(fur="f8f9ff e6eafc d3d9f4 bcc4e8 9fa8d6 7d86bb", ear="ffb3a8 e98a86", eye="ffd36a e39a2d", ink="2a2b4a", nose="f08d8d", scarf="ff7a66 e0523f a93434", mark="none"),
    "ink":    dict(fur="5a5c86 474a73 383a60 2c2d4e 22223f 18182e", ear="c26a9a 8d4274", eye="c6ff7a 6fcf4a", ink="0d0d1c", nose="d77a9c", scarf="ffd166 e8a838 b0762a", mark="blaze"),
    "clay":   dict(fur="ffc08a f9a76a ec8f52 d67640 b75f33 8f4728", ear="ffd2c0 e89b86", eye="8fe3c2 3aa98a", ink="3b1a12", nose="b8503e", scarf="5fb7ff 3a86e0 2a5cae", mark="tabby"),
    "latte":  dict(fur="fff1dc f7e2c4 ebcfa9 d9b78c bd9669 94704b", ear="6b4a3f 4a312c", eye="8fd0ff 3f8fe0", ink="2e1d1a", nose="7a4a42", scarf="8ee08a 55b862 35824a", mark="mask"),
    "rose":   dict(fur="ffdbe6 fbc2d4 f1a6c0 e08aaa c66f92 9c5073", ear="fff0c9 f0c98a", eye="b79bff 7a57e0", ink="4a1c38", nose="d1547f", scarf="7be3e0 3fb8be 2a8290", mark="none"),
    "moss":   dict(fur="d5efc6 b9dfa9 9ccb90 7fb27a 629664 45744f", ear="ffd0b0 e59a7c", eye="ffb347 e0701f", ink="17301f", nose="c56a5a", scarf="f2a0ff c166e0 8a3fae", mark="socks"),
    "storm":  dict(fur="d5dee6 b9c6d2 9caebd 8094a6 66798c 4a5b6d", ear="f5b5c2 cf8397", eye="ffe27a d9a92b", ink="1a2430", nose="c47485", scarf="ff9f5a e2742f a94d22", mark="tabby"),
    "plum":   dict(fur="dcb8ff c497f7 a977e6 8c5bcc 7046ab 523284", ear="ffc2dd e589b4", eye="7ff0ff 2fb4d6", ink="24103f", nose="f08fb8", scarf="fff08a e6cd45 a89228", mark="blaze"),
}
MOODS = ["calm", "blink", "happy", "work", "talk", "sleepy", "oops", "curious"]


def cols(s):
    return ["#" + c for c in s.split()]


def draw(coat, mood):
    k = COATS[coat]
    f, ear, eye, scarf, ink = cols(k["fur"]), cols(k["ear"]), cols(k["eye"]), cols(k["scarf"]), "#" + k["ink"]
    im = Image.new("RGBA", (N, N), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    P = lambda c, *p: d.polygon([(x, y) for x, y in p], fill=c)
    L = lambda c, w, *p: d.line([(x, y) for x, y in p], fill=c, width=w)
    droop = {"sleepy": 9, "oops": 7}.get(mood, 0)      # the ears say it too
    perk = {"curious": -3, "talk": -2, "happy": -1}.get(mood, 0)
    mask = k["mark"] == "mask"
    e_out, e_dk = (f[5], ink) if mask else (f[1], f[3])

    # the bust and its scarf, behind the head
    P(f[3], (44, 96), (84, 96), (96, 128), (34, 128))
    P(f[4], (66, 100), (84, 96), (96, 128), (70, 128))
    P(f[1], (52, 108), (68, 106), (64, 128), (48, 128))
    P(scarf[1], (40, 101), (64, 109), (88, 100), (93, 111), (66, 121), (36, 112))
    P(scarf[2], (66, 110), (88, 100), (93, 111), (66, 121))
    P(scarf[0], (40, 101), (56, 106), (52, 116), (36, 112))
    P(scarf[0], (58, 112), (70, 111), (66, 126)); P(scarf[2], (70, 111), (78, 122), (66, 126))

    # ears: outer face, shaded side, inner
    lt, rt = (20 - droop, 9 + droop + perk), (108 + droop, 5 + droop)
    P(e_out, lt, (54, 36), (24, 56)); P(e_dk, lt, (32, 48), (24, 56))
    P(ear[0], (lt[0] + 5, lt[1] + 9), (46, 37), (31, 48)); P(ear[1], (lt[0] + 5, lt[1] + 9), (35, 41), (31, 48))
    P(e_out if mask else f[2], rt, (78, 34), (108, 54)); P(e_dk if mask else f[4], rt, (104, 46), (108, 54))
    P(ear[0], (rt[0] - 5, rt[1] + 9), (84, 35), (101, 47)); P(ear[1], (rt[0] - 5, rt[1] + 9), (97, 40), (101, 47))

    # the head: its whole outline first, so no seam between two facets shows through, then facet
    # by facet: light falls from the top left
    P(f[1], (24, 54), (52, 34), (68, 31), (80, 33), (108, 52), (108, 74), (98, 91), (86, 101), (68, 110), (48, 102), (36, 92), (26, 74))
    P(f[1], (24, 54), (52, 34), (62, 56), (40, 66))
    P(f[0], (52, 34), (68, 31), (70, 56), (62, 56))
    P(f[1], (68, 31), (80, 33), (92, 58), (70, 56))
    P(f[2], (80, 33), (108, 52), (92, 62))
    P(f[1], (24, 54), (40, 66), (26, 74))
    P(f[2], (108, 52), (108, 74), (92, 62))
    P(f[0], (26, 74), (40, 66), (52, 82), (36, 92))
    P(f[2], (108, 74), (92, 62), (82, 82), (98, 92))
    P(f[1], (40, 66), (62, 56), (60, 78), (52, 82))
    P(f[1], (70, 56), (92, 60), (82, 82), (72, 78))
    P(f[0], (62, 56), (70, 56), (72, 78), (60, 78))
    # cheek tufts
    P(f[1], (25, 68), (10, 76), (27, 80)); P(f[2], (27, 78), (15, 88), (35, 91))
    P(f[3], (108, 66), (121, 73), (106, 78)); P(f[4], (106, 76), (116, 86), (98, 91))
    # muzzle and jaw
    P(f[2], (36, 91), (52, 82), (58, 100), (48, 102)); P(f[4], (98, 91), (82, 82), (76, 100), (86, 101))
    P(f[0], (52, 82), (60, 76), (66, 84), (56, 95)); P(f[1], (82, 82), (72, 76), (66, 84), (78, 95))
    P(f[2], (56, 95), (66, 84), (78, 95), (76, 101), (66, 105), (57, 101))
    P(f[3], (48, 101), (57, 99), (66, 105), (76, 100), (86, 100), (68, 110))

    # markings
    if k["mark"] == "tabby":
        for p in ([(60, 32), (64, 32), (64, 48)], [(68, 31), (72, 32), (69, 48)], [(50, 36), (54, 34), (58, 47)], [(78, 33), (82, 35), (75, 47)]):
            P(f[4], *p)
        for p in ([(24, 70), (36, 73), (25, 74)], [(26, 79), (38, 80), (28, 83)], [(107, 68), (96, 72), (107, 72)], [(105, 77), (94, 79), (104, 81)]):
            P(f[4], *p)
    elif k["mark"] == "blaze":
        P(f[0], (64, 38), (69, 38), (71, 62), (66, 74), (62, 62)); P("#ffffff" if coat == "plum" else "#8385ad", (56, 90), (66, 82), (77, 90), (75, 101), (66, 105), (57, 101))
    elif mask:
        P(f[4], (50, 74), (61, 66), (71, 66), (83, 74), (80, 95), (66, 106), (54, 95)); P(f[5], (56, 80), (66, 74), (76, 80), (74, 98), (66, 104), (58, 98))
    elif k["mark"] == "socks":
        P("#f6fbef", (56, 84), (66, 78), (77, 84), (76, 101), (66, 106), (57, 101)); P("#f6fbef", (62, 36), (69, 35), (66, 50))

    # eyes. Boxes: left (38..56, 60..78), right (76..94, 58..76)
    def open_eye(cx, cy, tall, look=(0, 0), wide=9, pupil=3):
        P(ink, (cx - wide - 1, cy - 1), (cx - wide // 2, cy - tall - 2), (cx + wide // 2 + 1, cy - tall - 2), (cx + wide + 1, cy), (cx + wide // 2, cy + tall + 1), (cx - wide // 2, cy + tall + 1))
        P(eye[1], (cx - wide + 1, cy), (cx - wide // 2, cy - tall), (cx + wide // 2, cy - tall), (cx + wide - 1, cy), (cx + wide // 2 - 1, cy + tall), (cx - wide // 2 + 1, cy + tall))
        P(eye[0], (cx - wide + 2, cy + 1), (cx + wide - 2, cy + 1), (cx + wide // 2 - 1, cy + tall), (cx - wide // 2 + 1, cy + tall))
        x, y = cx + look[0], cy + look[1]
        d.rectangle((x - pupil, y - tall + 1, x + pupil, y + tall - 1), fill=ink)
        d.rectangle((x - pupil, y - tall + 2, x - pupil + 2, y - tall + 4), fill="#ffffff")

    A, B = (47, 69), (85, 67)
    if mood in ("calm", "talk"):
        open_eye(*A, 7, (1, 0)); open_eye(*B, 7, (-1, 0))
        L(ink, 2, (36, 60), (53, 59)); L(ink, 2, (79, 57), (96, 57))
    elif mood == "curious":
        open_eye(*A, 9, (1, -1), pupil=4); open_eye(*B, 9, (1, -1), pupil=4)
        L(ink, 2, (36, 57), (52, 54)); L(ink, 2, (78, 49), (94, 51))
    elif mood == "work":
        open_eye(A[0], A[1] + 1, 5, (2, 1)); open_eye(B[0], B[1] + 1, 5, (-2, 1))
        L(ink, 3, (34, 58), (56, 65)); L(ink, 3, (98, 55), (76, 63))
    elif mood == "oops":
        open_eye(*A, 9, (0, 0), pupil=2); open_eye(*B, 9, (0, 0), pupil=2)
        L(ink, 2, (35, 59), (51, 52)); L(ink, 2, (97, 57), (81, 50))
        P("#9fdcff", (108, 36), (112, 46), (108, 49), (104, 46))
    elif mood == "happy":
        for (x, y) in (A, B):
            L(ink, 3, (x - 9, y + 3), (x - 4, y - 3), (x + 4, y - 3), (x + 9, y + 3))
        P(ear[0], (33, 79), (41, 78), (39, 83)); P(ear[0], (91, 77), (99, 76), (94, 82))
    else:  # blink, sleepy
        for (x, y) in (A, B):
            L(ink, 3, (x - 9, y), (x - 4, y + 4), (x + 4, y + 4), (x + 9, y))
    if mood == "sleepy":
        for x, y, s in ((112, 24, 7), (120, 10, 5)):
            L("#ffffff", 2, (x - s, y), (x, y), (x - s, y + s), (x, y + s))

    # nose, mouth, whiskers
    P("#" + k["nose"], (61, 82), (71, 82), (66, 88))
    m = ink if not mask else f[1]
    if mood == "talk":
        P(ink, (57, 91), (75, 91), (71, 103), (61, 103)); P("#e8637a", (62, 98), (70, 98), (69, 103), (63, 103)); P("#ffffff", (59, 91), (63, 91), (61, 96)); P("#ffffff", (69, 91), (73, 91), (71, 96))
    elif mood == "oops":
        L(m, 2, (59, 97), (63, 93), (69, 93), (73, 97))
    elif mood == "happy":
        L(m, 2, (66, 88), (66, 91), (60, 96), (54, 93)); L(m, 2, (66, 91), (72, 96), (78, 93))
    else:
        L(m, 2, (66, 88), (66, 92), (61, 95), (57, 93)); L(m, 2, (66, 92), (71, 95), (75, 93))
    w = f[4] if coat not in ("ink", "plum") else f[0]
    for p in (((34, 84), (16, 82)), ((34, 88), (18, 93)), ((99, 83), (118, 80)), ((99, 87), (116, 91))):
        L(w, 1, *p)
    if coat == "storm":     # the round-the-ears headset
        L(ink, 5, (30, 50), (44, 27), (66, 20), (90, 26), (104, 48)); L(scarf[0], 2, (31, 48), (45, 26), (66, 19), (89, 25), (103, 46))
        P(ink, (17, 52), (30, 48), (32, 72), (20, 72)); P(scarf[1], (20, 55), (28, 52), (29, 69), (22, 69))
        P(ink, (103, 46), (116, 50), (113, 70), (102, 70)); P(scarf[1], (106, 50), (113, 53), (111, 67), (105, 67))
    return im


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    sheet = Image.new("RGBA", (len(MOODS) * 200, len(COATS) * 200), "#0b0b0b")
    for r, coat in enumerate(COATS):
        for q, mood in enumerate(MOODS):
            im = draw(coat, mood)
            big = im.resize((N * UP, N * UP), Image.NEAREST)
            big.quantize(48).save(OUT / f"{coat}-{mood}.png")
            face = im.crop((26, 6, 128, 108)).resize((102 * 2, 102 * 2), Image.NEAREST)
            face.quantize(48).save(OUT / f"{coat}-{mood}-face.png")
            s = big.resize((192, 192), Image.LANCZOS)
            sheet.alpha_composite(s, (q * 200, r * 200))
    if "--sheet" in sys.argv:
        sheet.save(sys.argv[sys.argv.index("--sheet") + 1])


main()
