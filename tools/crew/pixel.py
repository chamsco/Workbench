#!/usr/bin/env python3
"""Draws the crew: original low-poly pixel bunnies, one per coat and mood.

    python3 tools/crew/pixel.py [--sheet out.png]

Every bunny is the same set of flat facets (coordinates below, in a 144px square) filled from its
coat's colours with no smoothing, then scaled up by whole pixels, so it reads as low-poly art
seen through big pixels. Writes crates/app/assets/crew/pixel/<coat>-<mood>.webp (the bust that sits on
the chat box) and <coat>-<mood>-face.webp (the close crop in the sidebar)."""
import pathlib, sys
from PIL import Image, ImageDraw

OUT = pathlib.Path(__file__).resolve().parents[2] / "crates/app/assets/crew/pixel"
N, UP, OX, OY = 144, 3, 5, 16

# fur: lightest to darkest. ear: inner ear light, dark. eye: light, dark. scarf: light, mid, dark.
COATS = {
    "snow":   dict(fur="f8f9ff e6eafc d3d9f4 bcc4e8 9fa8d6 7d86bb", ear="ffb3a8 e98a86", eye="ffd36a e39a2d", ink="2a2b4a", nose="f08d8d", scarf="ff7a66 e0523f a93434", mark="none", ears="up"),
    "ink":    dict(fur="5a5c86 474a73 383a60 2c2d4e 22223f 18182e", ear="c26a9a 8d4274", eye="c6ff7a 6fcf4a", ink="0d0d1c", nose="d77a9c", scarf="ffd166 e8a838 b0762a", mark="dutch", ears="up"),
    "clay":   dict(fur="ffc08a f9a76a ec8f52 d67640 b75f33 8f4728", ear="ffd2c0 e89b86", eye="8fe3c2 3aa98a", ink="3b1a12", nose="b8503e", scarf="5fb7ff 3a86e0 2a5cae", mark="dutch", ears="bent"),
    "latte":  dict(fur="fff1dc f7e2c4 ebcfa9 d9b78c bd9669 94704b", ear="6b4a3f 4a312c", eye="8fd0ff 3f8fe0", ink="2e1d1a", nose="7a4a42", scarf="8ee08a 55b862 35824a", mark="mask", ears="up", wear="glasses"),
    "rose":   dict(fur="ffdbe6 fbc2d4 f1a6c0 e08aaa c66f92 9c5073", ear="fff0c9 f0c98a", eye="b79bff 7a57e0", ink="4a1c38", nose="d1547f", scarf="7be3e0 3fb8be 2a8290", mark="none", ears="lop"),
    "moss":   dict(fur="d5efc6 b9dfa9 9ccb90 7fb27a 629664 45744f", ear="ffd0b0 e59a7c", eye="ffb347 e0701f", ink="17301f", nose="c56a5a", scarf="f2a0ff c166e0 8a3fae", mark="socks", ears="bent"),
    "storm":  dict(fur="d5dee6 b9c6d2 9caebd 8094a6 66798c 4a5b6d", ear="f5b5c2 cf8397", eye="ffe27a d9a92b", ink="1a2430", nose="c47485", scarf="ff9f5a e2742f a94d22", mark="patch", ears="up", wear="headset"),
    "plum":   dict(fur="dcb8ff c497f7 a977e6 8c5bcc 7046ab 523284", ear="ffc2dd e589b4", eye="7ff0ff 2fb4d6", ink="24103f", nose="f08fb8", scarf="fff08a e6cd45 a89228", mark="dutch", ears="lop", teeth=True),
}
MOODS = ["calm", "blink", "happy", "work", "talk", "sleepy", "oops", "curious"]


def cols(s):
    return ["#" + c for c in s.split()]


def turn(pts, about, deg):
    """`pts` turned `deg` clockwise (as seen) round `about`."""
    import math
    a, (x0, y0) = math.radians(deg), about
    return [(round(x0 + (x - x0) * math.cos(a) - (y - y0) * math.sin(a)), round(y0 + (x - x0) * math.sin(a) + (y - y0) * math.cos(a))) for x, y in pts]


def draw(coat, mood):
    k = COATS[coat]
    f, ear, eye, scarf, ink = cols(k["fur"]), cols(k["ear"]), cols(k["eye"]), cols(k["scarf"]), "#" + k["ink"]
    im = Image.new("RGBA", (N, N), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    # The head was laid out in a 128px square; long ears need the room above it.
    P = lambda c, *p: d.polygon([(x + OX, y + OY) for x, y in p], fill=c)
    L = lambda c, w, *p: d.line([(x + OX, y + OY) for x, y in p], fill=c, width=w)
    R = lambda c, x0, y0, x1, y1: d.rectangle((x0 + OX, y0 + OY, x1 + OX, y1 + OY), fill=c)
    mask = k["mark"] == "mask"
    white = "#fff8f0" if coat != "ink" else "#c9cbe6"

    # the bust and its scarf, behind the head
    P(f[3], (44, 96), (88, 96), (100, 128), (32, 128))
    P(f[4], (66, 100), (88, 96), (100, 128), (70, 128))
    P(f[1], (52, 108), (68, 106), (64, 128), (46, 128))
    P(scarf[1], (40, 101), (66, 110), (92, 100), (97, 112), (67, 122), (35, 113))
    P(scarf[2], (67, 111), (92, 100), (97, 112), (67, 122))
    P(scarf[0], (40, 101), (56, 107), (52, 117), (35, 113))
    P(scarf[0], (58, 113), (71, 112), (66, 127)); P(scarf[2], (71, 112), (80, 123), (66, 127))

    # the ears say the mood too: they fall when it sleeps or something went wrong, and lean back at work
    lean = {"sleepy": 44, "oops": 32, "work": 16, "happy": 9, "talk": 2, "curious": -5}.get(mood, 0)
    # outer face, its shaded side, the inside and the inside's shade, for a left ear standing up
    EAR = [(37, 50), (27, 20), (28, -3), (36, -13), (46, -6), (55, 14), (60, 40)]
    SIDE = [(37, 50), (27, 20), (28, -3), (36, -13), (34, 0), (36, 22), (44, 46)]
    IN = [(43, 42), (35, 18), (35, 1), (38, -5), (43, 0), (50, 17), (55, 38)]
    INS = [(43, 42), (35, 18), (35, 1), (38, -5), (39, 4), (42, 22), (48, 40)]
    flip = lambda pts: [(134 - x, y) for x, y in pts]

    def ears(kind):
        for right in (False, True):
            c_out, c_side = (f[5], ink) if mask else (f[2], f[4]) if right else (f[1], f[3])
            sign = 1 if right else -1
            # a lop's ears hang already: they swing in when it is low and out when it perks up
            deg = {"sleepy": -7, "oops": -5, "curious": 14, "happy": 9, "talk": 4}.get(mood, 0) if kind == "lop" else lean
            about = (48, 44)
            put = lambda pts: turn(flip(pts) if right else pts, (134 - about[0], about[1]) if right else about, sign * deg)
            if kind == "lop":
                # up from the crown, over, and down past the cheek
                P(c_out, *put([(60, 40), (52, 25), (37, 18), (21, 22), (9, 38), (2, 62), (1, 84), (7, 97), (17, 98), (25, 86), (28, 66), (34, 50), (46, 46)]))
                P(c_side, *put([(9, 38), (2, 62), (1, 84), (7, 97), (17, 98), (12, 80), (14, 56), (24, 38)]))
                P(f[0] if not right else f[1], *put([(52, 25), (37, 18), (21, 22), (24, 38), (40, 32)]))
                P(f[4], *put([(34, 50), (40, 40), (60, 40), (46, 46)])); P(ear[1], *put([(28, 66), (34, 50), (30, 50), (22, 72), (21, 90), (25, 86)]))
                continue
            if kind == "bent" and right:
                low = [(37, 50), (28, 22), (30, 8), (52, 6), (55, 14), (60, 40)]
                P(c_out, *put(low)); P(c_side, *put([(37, 50), (28, 22), (30, 8), (36, 22), (44, 46)]))
                P(ear[0], *put([(43, 42), (35, 20), (36, 10), (48, 9), (50, 17), (55, 38)])); P(ear[1], *put([(43, 42), (35, 20), (36, 10), (42, 22), (48, 40)]))
                P(f[1], *put([(29, 9), (52, 6), (40, 16), (24, 31), (13, 31), (14, 20)])); P(f[3], *put([(29, 9), (40, 16), (24, 31), (13, 31)]))
                continue
            P(c_out, *put(EAR)); P(c_side, *put(SIDE))
            P(ear[0], *put(IN)); P(ear[1], *put(INS))

    kind = k["ears"]
    ears(kind)

    # the head, round and full in the cheek: its whole outline first, so no seam between two facets
    # shows through, then facet by facet: light falls from the top left
    T1, T2, T3, T4, T5 = (40, 42), (54, 35), (68, 32), (80, 34), (94, 41)
    L1, L2, L3, L4, B = (30, 57), (24, 76), (32, 94), (48, 105), (67, 110)
    R1, R2, R3, R4 = (104, 55), (110, 74), (102, 93), (86, 104)
    a, b, c_, e, g = (44, 58), (61, 52), (72, 52), (41, 82), (93, 80)
    h, m1, m2 = (90, 57), (55, 84), (78, 83)
    P(f[1], T1, T2, T3, T4, T5, R1, R2, R3, R4, B, L4, L3, L2, L1)
    P(f[1], L1, T1, a); P(f[0], T1, T2, b, a); P(f[0], T2, T3, c_, b); P(f[1], T3, T4, c_)
    P(f[2], T4, T5, h, c_); P(f[3], T5, R1, h); P(f[2], R1, R2, g, h)
    P(f[1], L1, a, e, L2); P(f[0], L2, e, L3); P(f[1], L3, e, m1, L4)
    P(f[1], a, b, m1, e); P(f[0], b, c_, m2, m1); P(f[1], c_, h, g, m2)
    P(f[3], R2, R3, g); P(f[2], R3, R4, m2, g); P(f[2], L4, m1, (66, 96)); P(f[3], R4, m2, (66, 96)); P(f[3], L4, (66, 96), R4, B)
    # a bit of fluff at each cheek
    P(f[0], (25, 80), (17, 90), (32, 93)); P(f[3], (108, 80), (116, 88), (103, 92))

    # markings
    mk = k["mark"]
    if mk == "dutch":       # a white blaze that widens into the muzzle
        P(white, (63, 34), (70, 34), (74, 58), (80, 80), (90, 90), (84, 103), (67, 109), (50, 104), (43, 91), (53, 80), (59, 58))
        P(f[0] if coat == "ink" else "#efe2dc", (72, 66), (80, 80), (90, 90), (84, 103), (67, 109), (68, 96))
    elif mask:              # a Himalayan's dark nose
        P(f[4], (50, 76), (61, 66), (72, 66), (84, 76), (83, 96), (67, 107), (51, 96)); P(f[5], (55, 80), (66, 71), (78, 80), (76, 98), (66, 104), (57, 98))
    elif mk == "socks":
        P("#f6fbef", (52, 86), (66, 77), (81, 86), (80, 102), (67, 108), (53, 102)); P("#f6fbef", (62, 34), (70, 33), (66, 50))
    elif mk == "patch":     # a dark ring round one eye
        P(f[4], (74, 54), (92, 50), (104, 60), (104, 78), (90, 86), (75, 78)); P(f[3], (74, 54), (92, 50), (88, 62), (76, 66))

    # the two pads of the muzzle, the chin and the teeth
    pad = (f[3], f[4], f[5]) if mask else (white, "#e6e4ee" if coat in ("snow", "rose") else f[1], f[2]) if mk in ("dutch", "socks") else (f[0], f[1], f[3])
    P(pad[1], (56, 99), (66, 94), (77, 99), (67, 106))
    P(pad[0], (50, 89), (58, 82), (66, 85), (66, 97), (57, 101), (50, 97)); P(pad[1], (82, 88), (74, 82), (66, 85), (66, 97), (76, 101), (83, 96))

    # eyes: round and mostly pupil, a rabbit's
    def open_eye(cx, cy, r, look=(0, 0), pupil=5, lid=0):
        ring = lambda q, t=0: [(cx - q, cy - q // 2 + t), (cx - q // 2, cy - q + t), (cx + q // 2, cy - q + t), (cx + q, cy - q // 2 + t), (cx + q, cy + q // 2), (cx + q // 2, cy + q), (cx - q // 2, cy + q), (cx - q, cy + q // 2)]
        P(ink, *ring(r + 1, lid)); P(eye[1], *ring(r - 1, lid))
        P(eye[0], (cx - r + 2, cy + 2), (cx + r - 2, cy + 2), (cx + r // 2, cy + r - 1), (cx - r // 2, cy + r - 1))
        x, y, q = cx + look[0], cy + look[1], pupil
        top = max(y - q, cy - r + 1 + lid)
        P(ink, (x - q, max(top, y - 2)), (x - q + 2, top), (x + q - 2, top), (x + q, max(top, y - 2)), (x + q, y + 2), (x + q - 2, y + q), (x - q + 2, y + q), (x - q, y + 2))
        R("#ffffff", x - q + 1, top + 1, x - q + 4, top + 4); R("#ffffff", x + q - 3, y + q - 4, x + q - 2, y + q - 3)

    A, Z = (45, 70), (88, 69)
    if mood in ("calm", "talk"):
        open_eye(*A, 9, (1, 1), lid=2); open_eye(*Z, 9, (-1, 1), lid=2)
        L(ink, 2, (34, 57), (50, 59)); L(ink, 2, (83, 57), (99, 54))
    elif mood == "curious":
        open_eye(*A, 10, (1, -2), pupil=6); open_eye(*Z, 10, (1, -2), pupil=6)
        L(ink, 2, (36, 52), (47, 48)); L(ink, 2, (86, 46), (97, 50))
    elif mood == "work":
        open_eye(*A, 9, (2, 2), lid=5); open_eye(*Z, 9, (-2, 2), lid=5)
        L(ink, 3, (33, 60), (54, 67)); L(ink, 3, (100, 59), (79, 66))
    elif mood == "oops":
        open_eye(*A, 10, pupil=3); open_eye(*Z, 10, pupil=3)
        L(ink, 2, (34, 57), (48, 50)); L(ink, 2, (99, 56), (85, 49))
        P("#9fdcff", (106, 38), (111, 50), (106, 53), (102, 50))
    elif mood == "happy":
        for (x, y) in (A, Z):
            L(ink, 3, (x - 9, y + 4), (x - 5, y - 3), (x + 5, y - 3), (x + 9, y + 4))
        P(ear[0], (31, 81), (41, 80), (37, 86)); P(ear[0], (94, 80), (103, 79), (98, 85))
    else:  # blink, sleepy
        for (x, y) in (A, Z):
            L(ink, 3, (x - 9, y), (x - 4, y + 5), (x + 4, y + 5), (x + 9, y))
    if mood == "sleepy":
        for x, y, q in ((104, 14, 7), (114, 0, 5)):
            L("#ffffff", 2, (x - q, y), (x, y), (x - q, y + q), (x, y + q))

    # nose and mouth. Only one of them shows its front teeth (Charles, 27 Dec)
    teeth = k.get("teeth")
    P("#" + k["nose"], (59, 79), (73, 79), (70, 84), (66, 87), (62, 84))
    m = ink if not mask else f[1]
    if mood == "talk":
        P(ink, (56, 92), (76, 92), (72, 107), (60, 107)); P("#e8637a", (61, 101), (71, 101), (70, 106), (62, 106))
        L(m, 2, (66, 87), (66, 91))
        if teeth:
            R("#ffffff", 61, 92, 65, 98); R("#ffffff", 67, 92, 71, 98)
    elif mood == "oops":
        L(m, 2, (66, 87), (66, 93)); L(m, 2, (56, 100), (61, 95), (71, 95), (76, 100))
    else:
        up = 3 if mood == "happy" else 1
        if teeth:
            R(ink, 60, 95, 72, 104); R("#ffffff", 61, 95, 65, 103); R("#ffffff", 67, 95, 71, 103)
        L(m, 2, (66, 87), (66, 94)); L(m, 2, (66, 94), (59, 97), (53, 96 - up)); L(m, 2, (66, 94), (73, 97), (79, 96 - up))
    w = f[4] if coat not in ("ink", "plum") else f[0]
    for p in (((36, 89), (20, 86)), ((36, 93), (22, 97)), ((97, 88), (114, 84)), ((97, 92), (112, 96))):
        L(w, 1, *p)
    if k.get("wear") == "glasses":
        ring = [(-15, -7), (-7, -15), (7, -15), (15, -7), (15, 7), (7, 15), (-7, 15), (-15, 7), (-15, -7)]
        L(ink, 2, (33, 67), (24, 63)); L(ink, 2, (101, 66), (109, 61)); L(ink, 3, (60, 66), (64, 64), (69, 64), (73, 65))
        for x, y in (A, Z):
            L(ink, 3, *[(x + p, y + q) for p, q in ring])
            L("#ffffff", 1, (x - 12, y - 5), (x - 5, y - 12)); L("#ffffff", 1, (x + 6, y + 11), (x + 11, y + 6))
    if k.get("wear") == "headset":
        L(ink, 5, (26, 58), (38, 38), (66, 27), (95, 37), (108, 57)); L(scarf[0], 2, (27, 56), (39, 37), (66, 26), (94, 36), (107, 55))
        P(ink, (14, 58), (28, 54), (30, 78), (17, 78)); P(scarf[1], (17, 61), (26, 58), (27, 75), (19, 75))
        P(ink, (107, 54), (121, 58), (118, 78), (105, 77)); P(scarf[1], (110, 58), (118, 61), (116, 75), (108, 74))
    return im


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    sheet = Image.new("RGBA", (len(MOODS) * 200, len(COATS) * 200), "#0b0b0b")
    for r, coat in enumerate(COATS):
        for q, mood in enumerate(MOODS):
            im = draw(coat, mood)
            big = im.resize((N * UP, N * UP), Image.NEAREST)
            big.quantize(48).convert("RGBA").save(OUT / f"{coat}-{mood}.webp", lossless=True)
            face = im.crop((27, 13, 139, 125)).resize((112 * 2, 112 * 2), Image.NEAREST)
            face.quantize(48).convert("RGBA").save(OUT / f"{coat}-{mood}-face.webp", lossless=True)
            s = big.resize((192, 192), Image.LANCZOS)
            sheet.alpha_composite(s, (q * 200, r * 200))
    if "--sheet" in sys.argv:
        sheet.save(sys.argv[sys.argv.index("--sheet") + 1])


main()
