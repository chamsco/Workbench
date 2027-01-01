// The low poly crew, as paper toys: a wide flat-chinned head with cut-paper cheeks on a tiny body,
// creased faces, grain and stitches painted on, and heavy deadpan eyes. Eight coats, each its own
// idea (its props are in `bunny`); eight moods.
// Built in code; render.js opens it in a browser and saves the pictures.
import * as T from 'three';
const mix = (a, b, t) => '#' + new T.Color(a).lerp(new T.Color(b), t).getHexString();
const dark = (c, t = .2) => mix(c, '#120c1c', t), pale = (c, t = .2) => mix(c, '#ffffff', t);

// eyes: how they are drawn (see `eye`). pupil: the shape cut into the `lid` and `gem` ones. lash: how many spikes hang under it.
export const COATS = {
  snow: { fur: '#ebe4d3', ear: '#b9685c', ink: '#1b1620', eye: '#ff8b3d', eyes: 'lid', pupil: 'ring', ears: 'nick', cheek: 2, lash: 2 },
  ink: { fur: '#3b3650', ear: '#7d9b86', ink: '#100d18', eye: '#b9f27c', eyes: 'void', pupil: 'slit', ears: 'up', cheek: 3, lash: 3, mask: '#d9d3c4' },
  clay: { fur: '#cf7145', ear: '#f0c79c', ink: '#2c120c', eye: '#8fd6a0', eyes: 'bead', pupil: 'seed', ears: 'short', cheek: 1, lash: 1 },
  latte: { fur: '#cfac7d', ear: '#f1e6cf', ink: '#2b1c14', eye: '#6fb1ea', eyes: 'half', pupil: 'box', ears: 'bent', cheek: 2, lash: 1 },
  rose: { fur: '#e09aae', ear: '#fbe3dd', ink: '#3a1226', eye: '#d23a63', eyes: 'gem', pupil: 'heart', ears: 'lop', cheek: 1, lash: 3 },
  moss: { fur: '#8aa568', ear: '#d9b98b', ink: '#18240f', eye: '#f1d75e', eyes: 'swirl', pupil: 'dot', ears: 'lop', cheek: 2, lash: 0 },
  storm: { fur: '#7c8ea3', ear: '#48566a', ink: '#131a24', eye: '#ffd84a', eyes: 'sharp', pupil: 'bolt', ears: 'swept', cheek: 3, lash: 2 },
  plum: { fur: '#7a58a8', ear: '#d9a3cf', ink: '#1a0d2c', eye: '#9df0ff', eyes: 'moon', pupil: 'star', ears: 'up', cheek: 2, lash: 3 },
};

// ---- shapes: straight sides between a few rings, shaded mostly flat
function solid(tris, box, soft = .35) {
  const pos = [], key = v => v.map(n => Math.round(n * 1e3)).join(), sum = {}, flat = [];
  for (const t of tris) {
    const [a, b, c] = t.map(v => new T.Vector3(...v)), n = b.clone().sub(a).cross(c.clone().sub(a));
    if (n.length() < 1e-7) continue;
    const u = n.clone().normalize(); flat.push(u);
    for (const v of t) { pos.push(...v); (sum[key(v)] ||= new T.Vector3()).add(n); }
  }
  const nor = [], uv = [], [x0, y0, x1, y1] = box;
  for (let i = 0; i < pos.length; i += 3) {
    const v = pos.slice(i, i + 3), n = flat[i / 9 | 0].clone().lerp(sum[key(v)].clone().normalize(), soft).normalize();
    nor.push(n.x, n.y, n.z); uv.push((v[0] - x0) / (x1 - x0), (v[1] - y0) / (y1 - y0));
  }
  const g = new T.BufferGeometry();
  g.setAttribute('position', new T.Float32BufferAttribute(pos, 3)); g.setAttribute('normal', new T.Float32BufferAttribute(nor, 3)); g.setAttribute('uv', new T.Float32BufferAttribute(uv, 2));
  return g;
}
// rings of points, bottom to top, closed at both ends
function skin(rings) {
  const out = [], mid = r => r[0].map((_, i) => r.reduce((s, p) => s + p[i], 0) / r.length);
  for (let k = 0; k + 1 < rings.length; k++) { const a = rings[k], b = rings[k + 1], n = a.length; for (let i = 0; i < n; i++) { const j = (i + 1) % n; out.push([a[i], b[j], a[j]], [a[i], b[i], b[j]]); } }
  const lo = rings[0], hi = rings.at(-1), ml = mid(lo), mh = mid(hi);
  for (let i = 0; i < lo.length; i++) { const j = (i + 1) % lo.length; out.push([lo[i], lo[j], ml], [hi[j], hi[i], mh]); }
  return out;
}
const boundsOf = t => { const f = t.flat(); return [Math.min(...f.map(v => v[0])), Math.min(...f.map(v => v[1])), Math.max(...f.map(v => v[0])), Math.max(...f.map(v => v[1]))]; };
// [y, half width, half depth, x, z] per ring, n sides
const loft = (rows, n, turn = .5) => skin(rows.map(([y, w, d = w, x = 0, z = 0]) => Array.from({ length: n }, (_, i) => { const a = (i + turn) / n * Math.PI * 2; return [x + Math.sin(a) * w, y, z + Math.cos(a) * d]; })).map(r => r.reverse()));
// a blade along a path: [x, y, half width, half depth, direction]
const blade = rows => skin(rows.map(([x, y, w, d, a]) => { const c = Math.cos(a), s = Math.sin(a); return [[x + c * w, y - s * w, 0], [x, y, d], [x - c * w, y + s * w, 0], [x, y, -d]].reverse(); }));

// the same grain every run: specks, fibres and a few worn patches over a flat colour
function grain(g, w, h, seed, k = 1) {
  let r = seed * 7919 + 13; const R = () => (r = (r * 16807) % 2147483647) / 2147483647;
  for (let i = 0; i < 46; i++) { const x = R() * w, y = R() * h, q = (.04 + R() * .12) * w, c = R() < .5 ? '255,250,235' : '20,10,30', s = g.createRadialGradient(x, y, 0, x, y, q); s.addColorStop(0, `rgba(${c},${.07 * k})`); s.addColorStop(1, `rgba(${c},0)`); g.fillStyle = s; g.fillRect(x - q, y - q, q * 2, q * 2); }
  for (let i = 0; i < w * h / 130; i++) { g.fillStyle = R() < .45 ? `rgba(255,252,240,${R() * .2 * k})` : `rgba(15,8,25,${R() * .17 * k})`; const q = w / 1000 * (1 + R() * 2.4); g.fillRect(R() * w, R() * h, q, q); }
  for (let i = 0; i < 260; i++) { const x = R() * w, y = R() * h, a = R() * 7, l = w * .012 * (1 + R()); g.strokeStyle = R() < .5 ? `rgba(255,252,240,${.13 * k})` : `rgba(15,8,25,${.11 * k})`; g.lineWidth = w / 900; g.beginPath(); g.moveTo(x, y); g.quadraticCurveTo(x + Math.cos(a) * l, y + Math.sin(a) * l, x + Math.cos(a + .6) * l * 1.6, y + Math.sin(a + .6) * l * 1.6); g.stroke(); }
}
const canvas = (w, h, draw) => { const c = document.createElement('canvas'); c.width = w; c.height = h; draw(c.getContext('2d', { willReadFrequently: false }), w, h); const t = new T.CanvasTexture(c); t.colorSpace = T.SRGBColorSpace; t.anisotropy = 8; return t; };
const mat = o => new T.MeshLambertMaterial({ side: T.DoubleSide, ...o });
const SEED = s => [...s].reduce((h, c) => (h * 31 + c.charCodeAt(0)) % 9973, 7);
const papers = {}, paper = c => papers[c] ||= mat({ map: canvas(256, 256, g => { g.fillStyle = c; g.fillRect(0, 0, 256, 256); grain(g, 256, 256, SEED(c), 1.1); }) });
// every solid shows its folds: a pale worn line along each crease
const creases = {};
const add = (to, tris, m, soft = .12, box) => {
  const g = solid(tris, box || boundsOf(tris), soft), own = typeof m === 'string' ? paper(m) : m, k = new T.Mesh(g, own); k.castShadow = k.receiveShadow = true;
  k.add(new T.LineSegments(new T.EdgesGeometry(g, 16), creases.on ||= new T.LineBasicMaterial({ color: '#fff3dc', transparent: true, opacity: .2 }))); to.add(k); return k;
};

// ---- the head's paint: fur, marks, then the face
const PX = 1536, HALF = 1.72, U = PX / HALF / 2, HX = x => PX / 2 + x * U, HY = y => PX / 2 - y * U;
function headPaint(name, k, mood, small) {
  return canvas(PX, PX, g => {
    g.fillStyle = k.fur; g.fillRect(0, 0, PX, PX); g.lineCap = 'butt'; g.lineJoin = 'miter';
    const path = p => { g.beginPath(); for (let i = 0; i < p.length; i += 2) g.lineTo(HX(p[i]), HY(p[i + 1])); };
    const poly = (c, ...p) => { g.fillStyle = c; path(p); g.closePath(); g.fill(); };
    const ink = (w, c, ...p) => { g.lineWidth = w * 1.5; g.strokeStyle = c; path(p); g.stroke(); };
    // a seam: dashes with a small cross stitch now and then
    const seam = (c, ...p) => { g.setLineDash([22, 13]); ink(5, c, ...p); g.setLineDash([]); };
    const f = k.fur, edge = dark(f, .45);
    // darker paper toward the chin and the cheeks' tips
    let s = g.createLinearGradient(0, HY(.2), 0, HY(-.85)); s.addColorStop(0, 'rgba(18,10,30,0)'); s.addColorStop(1, 'rgba(18,10,30,.2)'); g.fillStyle = s; g.fillRect(0, 0, PX, PX);
    if (name === 'snow') { // ink spilled down from one ear, and a stitched brow
      poly('#4a3a78', .16, 1.2, .2, .62, .27, .36, .33, .56, .4, .2, .47, .08, .53, .3, .6, .54, .68, .32, .74, .5, 1.5, 1.2);
      seam(edge, -.78, .5, -.5, .58, -.3, .42); for (const x of [-.68, -.52, -.4]) ink(5, edge, x - .03, .62, x + .05, .44);
    }
    if (name === 'ink') { // a pale moth-shaped mask
      poly(k.mask, 0, .16, .24, .1, .62, .2, 1.02, .06, 1.1, -.22, .86, -.56, .5, -.64, .22, -.54, 0, -.72, -.22, -.54, -.5, -.64, -.86, -.56, -1.1, -.22, -1.02, .06, -.62, .2, -.24, .1);
      poly('#8fae98', 0, .74, .09, .5, 0, .28, -.09, .5); for (const q of [-1, 1]) poly('#8fae98', q * .2, .64, q * .27, .5, q * .2, .36, q * .15, .5);
    }
    if (name === 'clay') { // mended cracks
      const gold = '#f4cf6b'; ink(9, gold, .34, .95, .28, .62, .44, .44, .36, .22, .52, .06); ink(7, gold, .44, .44, .7, .36, .84, .14); ink(7, gold, .28, .62, .08, .5); ink(8, gold, -1.2, -.42, -.94, -.5, -.84, -.74);
      for (let x = -1.2; x < 1.2; x += .2) poly('#f0c79c', x, -.62, x + .1, -.72, x + .2, -.62, x + .1, -.66);
    }
    if (name === 'latte') { // parcel paper: a stamp, a postmark, airmail edge
      for (let x = -1.7, i = 0; x < 1.7; x += .17, i++) poly(['#c8483f', '#f1e6cf', '#3f68a8', '#f1e6cf'][i % 4], x, -.62, x + .17, -.62, x + .11, -.9, x - .06, -.9);
      poly('#f6efdd', -.86, .6, -.4, .66, -.36, .2, -.82, .14); poly('#b8443d', -.81, .55, -.45, .6, -.41, .25, -.77, .2); poly('#f6efdd', -.68, .28, -.72, .42, -.66, .52, -.63, .42, -.58, .43, -.54, .54, -.5, .44, -.55, .3);
      for (const r of [.2, .15]) { g.strokeStyle = '#3b2a22'; g.globalAlpha = .6; g.lineWidth = 6; g.beginPath(); g.arc(HX(-.28), HY(.48), r * U, 0, 7); g.stroke(); } for (const y of [.56, .48, .4]) ink(4, '#3b2a22', -.08, y, .04, y + .03, .14, y - .02, .26, y + .02); g.globalAlpha = 1;
    }
    if (name === 'rose') { // a doll's seam and a patch
      seam('#8d3a58', 0, .95, .03, .5, -.03, .14); poly('#f7d9c9', .5, .5, .84, .42, .78, .12, .46, .2); seam('#8d3a58', .53, .46, .8, .39, .75, .16, .5, .23, .53, .46);
      for (const q of [-1, 1]) poly('#cf5f80', q * .92, -.44, q * 1.02, -.5, q * .92, -.6, q * .82, -.5);
    }
    if (name === 'moss') { for (const [x, y, q] of [[-.96, -.02, .1], [-.8, .18, .06], [.92, .1, .09], [1.08, -.12, .05], [-.2, .1, .05], [.14, -.68, .07], [-1.08, -.28, .05]]) poly('#5f7d45', x - q, y, x - q * .4, y + q, x + q * .7, y + q * .8, x + q, y - q * .2, x, y - q); ink(6, '#5f7d45', -.5, .3, -.44, .1, -.48, 0); ink(6, '#5f7d45', .46, .3, .5, .14); }
    if (name === 'storm') { // a pale bolt-torn half, whisker cuts
      poly('#d5dde6', .1, 1.2, .2, .5, .04, .44, .2, .08, .06, .02, .3, -.44, .16, -.9, 1.72, -.9, 1.72, 1.2);
      for (const d of [0, .11, .22]) ink(9, '#2b3645', -1.14, -.34 - d, -.9, -.37 - d);
    }
    if (name === 'plum') { poly('#f0cf63', 0, .28, .1, .22, .15, .1, .1, -.02, 0, -.08, .06, .1); for (const [x, y, q] of [[-.9, .1, .07], [.94, .16, .06], [-.72, .28, .04], [1.0, -.52, .05], [-1.02, -.54, .06]]) poly('#f0cf63', x, y + q, x + q * .28, y + q * .28, x + q, y, x + q * .28, y - q * .28, x, y - q, x - q * .28, y - q * .28, x - q, y, x - q * .28, y + q * .28); }
    grain(g, PX, PX, SEED(name));
    // ---- the face: wide-set and low, a heavy straight lid over a dark eye
    const pen = k.mask || name !== 'ink' ? k.ink : '#d9d3c4', z = small ? 1.36 : 1.2, W = small ? 15 : 10, X = small ? .6 : .58, Y = small ? -.13 : -.14;
    const P = (q, x, y) => [q * (X + x * z), Y + y * z];
    const shape = (q, c, ...p) => { const o = []; for (let i = 0; i < p.length; i += 2) o.push(...P(q, p[i], p[i + 1])); poly(c, ...o); };
    const line = (q, t, c, ...p) => { const o = []; for (let i = 0; i < p.length; i += 2) o.push(...P(q, p[i], p[i + 1])); ink(W * t, c, ...o); };
    const both = fn => [-1, 1].forEach(fn), brow = (q, y, a = 0) => line(q, .8, pen, -.1, y - a, .09, y + a);
    const star = (q, c, x, y, r) => shape(q, c, x, y + r, x + r * .3, y + r * .3, x + r, y, x + r * .3, y - r * .3, x, y - r, x - r * .3, y - r * .3, x - r, y, x - r * .3, y + r * .3);
    const oval = (q, c, x, y, rx, ry) => { const [a, b] = P(q, x, y); g.fillStyle = c; g.beginPath(); g.ellipse(HX(a), HY(b), Math.max(0, rx * z * U), Math.max(0, ry * z * U), 0, 0, 7); g.fill(); };
    const glint = (q, x, y, rx, ry = rx) => oval(q, '#fffdf6', q * x, y, rx, ry); // `q * x`: both eyes catch the light on the same side
    const white = mix('#fffaf0', f, .08);
    // open: how far the eye is open, 0 to 1. lean: the lid's tilt, outer end up. Each coat has its own kind.
    const STYLE = {
      // huge, black, a pale rim and lower lashes
      void: (q, open, lean) => {
        const ry = .09 + open * .17, cy = -ry + .04;
        oval(q, white, 0, cy, .26, ry + .028); oval(q, k.ink, 0, cy, .232, ry);
        line(q, 2, k.ink, -.25, cy + ry * .72 - lean * .25, 0, cy + ry + .012, .24, cy + ry * .74 + lean * .25, .33, cy + ry * .95 + lean * .25);
        glint(q, -.09, cy + ry * .28, .055, ry * .24); glint(q, .08, cy - ry * .5, .025, ry * .12);
        oval(q, k.eye, 0, cy - ry * .72, .11, ry * .1);
        for (const a of [.17, .05, -.08]) shape(q, k.ink, a - .022, cy - ry * .93, a + .022, cy - ry * .9, a + .02, cy - ry - .08);
      },
      // two small bright beads
      bead: (q, open, lean) => {
        const ry = .06 + open * .1;
        oval(q, k.ink, 0, -.11, .12, ry); glint(q, -.04, -.11 + ry * .35, .034, ry * .24);
        if (lean > .1) line(q, 1.5, k.ink, -.18, -.01 - lean * .3, .18, -.01 + lean * .3);
        oval(q, mix(f, '#ff5a4a', .45), .17, -.3, .08, .035);
      },
      // half shut: a flat lid with a half moon of colour under it
      half: (q, open, lean) => {
        const ry = .1 + open * .18, t = x => lean * x * .8;
        const under = (c, rx, h) => { const p = []; for (let i = 0; i <= 12; i++) { const a = i / 12 * Math.PI, x = -Math.cos(a) * rx; p.push(x, t(x) - Math.sin(a) * h); } shape(q, c, ...p); };
        under(white, .23, ry + .025); under(k.ink, .15, ry); under(k.eye, .085, ry * .62); glint(q, -.06, -ry * .32, .03);
        line(q, 1.9, k.ink, -.27, t(-.27), .27, t(.27), .33, t(.27) + .05);
      },
      // tall and glossy, a heart inside, long upper lashes
      gem: (q, open, lean) => {
        const ry = .11 + open * .16, cy = -ry + .04;
        oval(q, white, 0, cy, .2, ry + .025); oval(q, k.ink, 0, cy, .17, ry); oval(q, k.eye, 0, cy - ry * .22, .13, ry * .7);
        const y = cy - ry * .25, m = .07; shape(q, '#ffe6ea', 0, y + m * .4, m * .5, y + m, m, y + m * .4, 0, y - m, -m, y + m * .4, -m * .5, y + m);
        glint(q, -.07, cy + ry * .45, .055, ry * .26); glint(q, .07, cy - ry * .62, .026, ry * .12);
        shape(q, k.ink, -.22, .005 - lean * .2, -.1, .075, .14, .08 + lean * .2, .34, .15 + lean * .3, .22, .01 + lean * .2, .02, .03);
        for (const a of [.16, .24]) shape(q, k.ink, a, .04, a + .06, .03, a + .14, .16 + (a - .16));
      },
      // wide open rings, a little dazed
      swirl: (q, open, lean) => {
        const ry = .08 + open * .16, cy = -ry * .75;
        for (const [c, n] of [[k.ink, 1], [k.eye, .82], [k.ink, .56], [k.eye, .38], [k.ink, .17]]) oval(q, c, 0, cy, .21 * n, ry * n);
        glint(q, -.08, cy + ry * .4, .035, ry * .18);
        line(q, 1.4, k.ink, -.23, cy + ry + .05 - lean * .3, .23, cy + ry + .05 + lean * .3);
      },
      // narrow, slanted, out for trouble
      sharp: (q, open, lean) => {
        const h = .07 + open * .17, up = .07 + lean * .15;
        shape(q, white, -.24, -.06, .32, up + .05, .18, -h, -.08, -h - .015);
        shape(q, k.eye, -.11, -.04, .17, .025, .1, -h + .012, -.05, -h);
        shape(q, k.ink, .025, .02, .065, -h * .5, .025, -h, -.015, -h * .5);
        line(q, 2, k.ink, -.28, -.07, .02, -.005, .36, up + .075);
        line(q, .8, k.ink, -.09, -h - .045, .16, -h - .025);
        glint(q, -.05, -.05, .022);
      },
      // pale almonds lit from inside, no white at all
      moon: (q, open, lean) => {
        const h = .08 + open * .19, t = x => lean * x;
        shape(q, k.ink, -.28, -.07, -.14, .065, .08, .095, .36, .12 + t(.3), .2, -h * .75, 0, -h - .05, -.17, -h * .8);
        shape(q, k.eye, -.21, -.07, -.11, .02, .08, .048, .22, .055 + t(.2), .15, -h * .66, 0, -h - .005, -.13, -h * .7);
        shape(q, k.ink, .01, .05, .055, -h * .45, .01, -h, -.035, -h * .45);
        glint(q, -.08, -h * .25, .038, h * .16);
      },
    };
    const eye = (q, open, lean = 0) => {
      if (STYLE[k.eyes]) return STYLE[k.eyes](q, open, lean);
      const h = .1 + open * .24, t = x => lean * x, paperWhite = mix('#fffaf0', f, .08);
      shape(q, paperWhite, -.25, t(-.25), .25, t(.25), .23, -h * .72, .13, -h - .015, -.13, -h - .015, -.23, -h * .72);
      shape(q, k.ink, -.17, t(-.17), .19, t(.19), .175, -h * .7, .1, -h, -.08, -h, -.155, -h * .7);
      // the colour lies low in the eye, like light from a screen
      shape(q, k.eye, -.125, -h * .36, .145, -h * .36, .13, -h * .7, .075, -h * .92, -.055, -h * .92, -.11, -h * .7);
      const c = [.01, -h * .6], r = Math.min(.075, h * .32), [x, y] = c;
      ({ ring: () => { shape(q, k.ink, x - r, y + r, x + r, y + r, x + r, y - r * .6, x - r, y - r * .6); shape(q, k.eye, x - r * .4, y + r * .5, x + r * .4, y + r * .5, x + r * .4, y, x - r * .4, y); },
        slit: () => shape(q, k.ink, x, y + r * 1.5, x + r * .45, y, x, y - r * 1.2, x - r * .45, y), seed: () => shape(q, k.ink, x, y + r * 1.3, x + r * .8, y - r * .2, x, y - r * .9, x - r * .8, y - r * .2),
        box: () => shape(q, k.ink, x - r, y + r, x + r, y + r, x + r, y - r * .8, x - r, y - r * .8), heart: () => shape(q, '#ffe6ea', x, y + r * .4, x + r * .5, y + r, x + r, y + r * .4, x, y - r, x - r, y + r * .4, x - r * .5, y + r),
        dot: () => shape(q, k.ink, x - r, y, x, y + r, x + r, y, x, y - r), bolt: () => shape(q, k.ink, x + r * .5, y + r * 1.4, x - r * .7, y - r * .1, x, y - r * .1, x - r * .4, y - r * 1.2, x + r * .8, y + r * .3, x + r * .1, y + r * .3),
        star: () => star(q, k.ink, x, y, r * 1.25) })[k.pupil]();
      if (open > .3) shape(q, '#fffdf6', -.12, -.035, -.045, -.035, -.045, -.035 - h * .2, -.12, -.035 - h * .2);
      // the lid: a slab that runs out past the eye and flicks
      shape(q, k.ink, -.29, t(-.29) - .03, -.27, t(-.27) + .035, .2, t(.2) + .055, .37, t(.37) + .11, .29, t(.29) - .01, .26, t(.26) - .035);
      if (k.pupil === 'slit' || k.pupil === 'bolt') shape(q, k.ink, .24, -.04, .36, -.03, .23, -.1);
      for (let i = 0; i < k.lash; i++) { const a = .2 - i * .12; shape(q, k.ink, a - .03, -h * (i ? .96 : .74), a + .025, -h * (i ? .96 : .7), a + .03 - i * .015, -h - .075); }
    };
    const shut = (q, up) => { up ? line(q, 1.9, pen, -.25, -.14, -.13, -.02, .05, .01, .18, -.05, .29, -.17) : shape(q, pen, -.27, -.1, -.14, -.15, .1, -.16, .24, -.12, .37, -.06, .25, -.18, .1, -.215, -.14, -.205); if (!up) for (const a of [.16, .05, -.06].slice(0, k.lash)) shape(q, pen, a - .025, -.19, a + .025, -.19, a + .012, -.27); };
    const my = Y - .36 * (small ? 1.1 : 1), mz = z * 1.15, M = (...p) => ink(W * .95, pen, ...p.map((v, i) => i % 2 ? my + v * mz : v * mz));
    const gape = (a, b) => { const m = (c, ...p) => poly(c, ...p.map((v, i) => i % 2 ? my + v * mz : v * mz)); m(k.ink, -a, .02, 0, -.01, a, .02, a * .6, -b, -a * .6, -b); m('#d9566b', -a * .5, -b * .55, a * .5, -b * .55, a * .42, -b * .92, -a * .42, -b * .92); m('#fff8ea', -a * .62, .008, -a * .2, -.004, -a * .4, -b * .42); };
    const flush = () => both(q => { for (const d of [0, .075, .15]) ink(W * .65, mix(f, '#d8304f', .6), q * (X + .15 + d), Y - .3 * z, q * (X + .1 + d), Y - .38 * z); });
    const pout = () => M(-.1, .01, -.055, -.025, 0, .008, .055, -.025, .1, .01);
    ({
      calm() { both(q => { eye(q, .5, .03); brow(q, .2); }); pout(); },
      blink() { both(q => { shut(q); brow(q, .17); }); pout(); },
      happy() { both(q => { shut(q, 1); brow(q, .2, .02); }); gape(.13, .15); flush(); },
      work() { both(q => { eye(q, .38, .2); brow(q, .2, .05); }); M(-.07, 0, .07, 0); },
      talk() { both(q => { eye(q, .7, .03); brow(q, .25); }); gape(.1, .11); },
      sleepy() { both(q => shut(q)); M(-.035, .01, .035, .01, .035, -.05, -.035, -.05, -.035, .01); flush(); },
      oops() { both(q => { line(q, 1.9, pen, .24, .05, -.17, -.08, .24, -.21); brow(q, .2, -.05); }); M(-.13, -.03, -.08, .015, -.03, -.03, .03, .015, .08, -.03, .13, .015); flush(); },
      curious() { both(q => { eye(q, 1, -.02); brow(q, q > 0 ? .32 : .22, -.02); }); M(-.03, 0, .03, 0, .02, -.05, -.02, -.05, -.03, 0); },
    })[mood]();
  });
}
// ---- the outfits' paint, front view, 256 units wide
const cloth = (c, draw) => mat({ map: canvas(512, 512, g => { g.fillStyle = c; g.fillRect(0, 0, 512, 512); g.save(); g.scale(2, 2); g.lineJoin = 'miter';
  const go = p => { g.beginPath(); for (let i = 0; i < p.length; i += 2) g.lineTo(p[i], p[i + 1]); };
  const box = (col, x, y, w, h) => { g.fillStyle = col; g.fillRect(x, y, w, h); }, line = (col, w, ...p) => { g.strokeStyle = col; g.lineWidth = w; go(p); g.stroke(); }, poly = (col, ...p) => { g.fillStyle = col; go(p); g.closePath(); g.fill(); };
  const stitch = (col, ...p) => { g.setLineDash([9, 6]); line(col, 3, ...p); g.setLineDash([]); }; draw?.(box, line, poly, stitch); g.restore(); grain(g, 512, 512, SEED(c), 1.1); }) });

export function bunny(name, mood, small) {
  const k = COATS[name], root = new T.Group(), head = new T.Group(), body = new T.Group();
  const HB = [-HALF, -HALF, HALF, HALF], skinM = mat({ map: headPaint(name, k, mood, small) }), fur = k.fur;
  // ---- head: boxy, widest just over a flat chin
  const sq = (v, e) => Math.sign(v) * Math.abs(v) ** e, N = 12;
  const shell = [[-.8, .5, .36], [-.74, .98, .6], [-.5, 1.17, .74], [-.06, 1.13, .78], [.4, .98, .7], [.72, .74, .54], [.86, .4, .3]];
  add(head, skin(shell.map(([y, w, d]) => Array.from({ length: N }, (_, i) => { const a = (i + .5) / N * Math.PI * 2; return [sq(Math.sin(a), .8) * w, y + (y < -.7 ? Math.abs(Math.sin(a)) * .05 : 0), sq(Math.cos(a), .72) * d]; }).reverse())), skinM, .3, HB);
  // cheeks: cut paper points out of the head's lower corners
  const cut = (q, y0, y1, x, y) => add(head, skin([[[q * .86, y0 + .06, .42], [q * .86, y1, .46], [q * .86, y1, -.3], [q * .86, y0 + .06, -.3]], [[q * x, y, .06], [q * x, y - .01, .06], [q * x, y - .01, .05], [q * x, y, .05]]]), skinM, .05, HB);
  for (const q of [-1, 1]) { cut(q, -.28, -.69, 1.52, -.76); if (k.cheek > 1) cut(q, -.06, -.46, 1.44, -.4); if (k.cheek > 2) cut(q, .14, -.2, 1.34, -.06); }
  // ---- ears: broad folded blades
  const lean = { sleepy: .42, oops: .36, work: .14, happy: .04 }[mood] || 0, up = (h, w = 1) => [[0, -.24, .36 * w, .2, 0], [0, .34, .37 * w, .17, 0], [.01, h * .72, .25 * w, .1, 0], [.05, h, .01, .01, 0]];
  const fold = [[0, -.24, .36, .2, 0], [.01, .5, .36, .16, .08], [.1, .84, .3, .12, .8], [.4, .86, .24, .1, 1.95], [.86, .5, .01, .01, 2.2]], lop = [[0, -.1, .32, .22, .2], [.26, .28, .31, .18, .9], [.58, .26, .33, .15, 2.3], [.78, -.3, .36, .13, 2.85], [.84, -1, .01, .01, 3]];
  for (const q of [-1, 1]) {
    const E = new T.Group(), flop = k.ears === 'lop', bend = !flop && ((k.ears === 'bent' && q > 0) || (mood === 'curious' && q > 0));
    const way = flop ? lop : bend ? fold : k.ears === 'short' ? up(1.5, .94) : k.ears === 'swept' ? up(1.5, .92).map(([x, y, w, d, a], i) => [x + [0, .02, .2, .52][i], y, w, d, a + [0, .08, .42, .5][i]]) : k.ears === 'nick' && q > 0 ? [[0, -.24, .36, .2, 0], [0, .34, .37, .17, 0], [.01, .9, .27, .11, 0], [.12, 1.12, .1, .05, .5], [.2, 1.17, .01, .01, .5]] : up(1.6, .94);
    const shade = name === 'snow' && q > 0 ? '#4a3a78' : name === 'storm' && q > 0 ? '#d5dde6' : k.fur;
    add(E, blade(way), shade, .08);
    const n = way.length - 1; add(E, blade(way.map(([x, y, w, d, a], i) => [x - Math.sin(a) * (i === n ? .2 : 0), y - Math.cos(a) * (i === n ? .2 : 0), w * .5, d * .4 + .001, a])), k.ear, .05).position.z = .115;
    if (!flop && !bend && ['ink', 'plum'].includes(name)) { const [, , a, b] = way, c = a.map((v, i) => v + (b[i] - v) * .32); add(E, blade([c, b].map(([x, y, w, d, t], i) => [x, y + i * .012, w * 1.07 + .004, d * 1.2 + .004, t])), dark(k.fur, .62), .05); }
    if (name === 'latte' && !bend) for (const y of [.5, .68]) add(E, blade([[0, y, .385 - (y - .34) * .2, .24, 0], [0, y + .08, .37 - (y - .34) * .2, .23, 0]]), y < .6 ? '#c8483f' : '#3f68a8', 0);
    if ((name === 'storm' && q > 0) || (name === 'ink' && q < 0)) for (const [y, x] of [[.5, .36], [.76, .31]]) { const o = new T.Mesh(new T.TorusGeometry(.1, .028, 5, 9), paper(name === 'storm' ? '#ffd84a' : '#d9d3c4')); o.position.set(x, y, .1); o.rotation.y = .5; o.castShadow = true; E.add(o); } // rings through one ear
    E.scale.x = q; E.position.set(q * .56, .7, -.04); if (small) E.scale.set(q * .95, flop ? .92 : .84, 1);
    E.rotation.z = -q * (flop ? lean * .3 - (mood === 'curious' ? .22 : 0) : .14 + lean); head.add(E);
  }
  // ---- body: stubby legs, a plain trunk, sleeves
  const shoe = { snow: '#2a2431', ink: '#201c2c', clay: '#6d3a26', latte: '#7d4a30', rose: '#8d3a58', moss: '#5a4028', storm: '#e0b32f', plum: '#2a1b46' }[name];
  for (const q of [-1, 1]) add(body, loft([[0, .18, .23, q * .2, .05], [.1, .18, .22, q * .2, .05], [.17, .15, .15, q * .19], [.36, .14, .14, q * .18]], 6), shoe, .05);
  const raise = { happy: 1.75, talk: 1.05, oops: 1.3, work: .75, curious: .6 }[mood] ?? .4, fwd = { work: -.95, talk: -.4, oops: -.6, curious: -.6 }[mood] ?? -.12;
  const arms = (m, len = .4, wide = .13, cuff) => { for (const q of [-1, 1]) { const a = new T.Group(); add(a, loft([[-len, wide * 1.3], [-len * .4, wide], [.04, wide * .7]], 6), m); if (cuff) add(a, loft([[-len - .02, wide * 1.4], [-len + .06, wide * 1.4]], 6), cuff);
    add(a, loft([[-len - .16, .07], [-len - .08, .12], [-len + .02, .09]], 6), fur); a.position.set(q * .27, .84, .04); a.rotation.set(fwd, 0, q * (mood === 'curious' && q < 0 ? .3 : raise)); body.add(a); } };
  const gown = (m, hem = .5, low = .2, n = 8) => add(body, loft([[low, hem, hem * .84], [.54, hem * .84, hem * .7], [.98, .28, .24]], n), m);
  const ring = (y, r, t, m, n = 8, d = .9) => add(body, loft([[y - t, r * .94, r * d * .94], [y, r * 1.12, r * d * 1.12], [y + t, r * .9, r * d * .9]], n), m);
  const slab = (to, w, h, d, m, x, y, z, rx = 0, ry = 0, rz = 0) => { const b = add(to, skin([-1, 1].map(s => [[-w, s * h, d], [w, s * h, d], [w, s * h, -d], [-w, s * h, -d]].reverse())), m, 0); b.position.set(x, y, z); b.rotation.set(rx, ry, rz); return b; };
  const stud = (to, r, t, m, x, y, z, n = 8) => { const b = add(to, loft([[-t, r], [t, r * .86]], n), m, 0); b.position.set(x, y, z); b.rotation.x = Math.PI / 2; return b; };
  if (name === 'snow') { // the chief: a long coat, a red scarf, and a little cauldron hung from the nicked ear
    gown(cloth('#2c2836', (box, line, poly, stitch) => { line('#131019', 5, 128, 0, 128, 256); stitch('#8a7f9a', 118, 0, 118, 256); for (const y of [118, 166, 214]) box('#ff8b3d', 138, y, 14, 14); stitch('#8a7f9a', 24, 196, 92, 190); stitch('#8a7f9a', 168, 190, 232, 196); box('#131019', 0, 240, 256, 16); }), .5, .14); arms('#2c2836', .4, .14, '#b23a34');
    ring(.88, .4, .12, '#b23a34'); slab(body, .12, .26, .035, cloth('#b23a34', (box) => { box('#ebe4d3', 0, 176, 256, 20); box('#ebe4d3', 0, 214, 256, 20); }), .24, .62, .44, -.22, 0, .12); 
    const C = new T.Group(); for (let i = 0; i < 3; i++) slab(C, .035, .055, .02, '#d8b45a', 0, -i * .1, 0, 0, i % 2 * 1.2, 0); add(C, loft([[-.62, .1], [-.54, .2], [-.4, .23], [-.33, .17], [-.29, .21], [-.27, .2]], 8), '#2c2836').position.y = .03; add(C, loft([[-.255, .17], [-.235, .15]], 8), '#ff8b3d', 0).position.y = .03; C.position.set(1.02, .92, .3); C.rotation.z = -.1; C.scale.setScalar(small ? 1.2 : 1.05); head.add(C);
    for (const [x, r] of [[-.34, .6], [-.34, -.6]]) slab(head, .17, .035, .03, '#b23a34', x - .3, .64, .58, -.55, -.3, r);
  }
  if (name === 'ink') { // a moth: feelers, a ruff, and wings behind
    gown(cloth('#211d2d', (box, line, poly, stitch) => { poly('#d9d3c4', 128, 70, 150, 110, 128, 150, 106, 110); poly('#8fae98', 128, 160, 142, 186, 128, 212, 114, 186); stitch('#8fae98', 60, 256, 92, 40); stitch('#8fae98', 196, 256, 164, 40); }), .5, .16); arms('#211d2d', .38, .13, '#8fae98');
    for (const [y, r] of [[.92, .42], [.82, .5]]) { const n = 14, pts = (rr, yy) => Array.from({ length: n }, (_, i) => { const a = i / n * Math.PI * 2, q = rr * (i % 2 ? 1.16 : .86); return [Math.sin(a) * q, yy, Math.cos(a) * q * .9]; }).reverse(); add(body, skin([pts(r, y - .05), pts(r * .7, y + .07)]), '#d9d3c4', 0); }
    const wing = mat({ map: canvas(256, 256, g => { g.fillStyle = '#9dbfa4'; g.fillRect(0, 0, 256, 256); g.fillStyle = '#d9d3c4'; g.fillRect(0, 0, 256, 30); g.fillStyle = '#211d2d'; g.beginPath(); g.arc(150, 120, 34, 0, 7); g.fill(); g.fillStyle = '#e8c35c'; g.beginPath(); g.arc(150, 120, 18, 0, 7); g.fill(); g.strokeStyle = '#6f9179'; g.lineWidth = 6; for (const y of [60, 180, 230]) { g.beginPath(); g.moveTo(0, 120); g.lineTo(256, y); g.stroke(); } grain(g, 256, 256, 5); }) });
    for (const q of [-1, 1]) { const flat = p => skin([p.map(([x, y]) => [q * x, y, .02]), p.map(([x, y]) => [q * x, y, -.02])]); const w = new T.Group(); add(w, flat([[.05, .1], [.6, .5], [1.2, .55], [1.05, .05], [.7, -.12], [.2, -.1]]), wing, 0); add(w, flat([[.1, 0], [.72, -.06], [.95, -.4], [.62, -.66], [.28, -.4]]), wing, 0); w.position.set(0, .68, -.3); w.rotation.set(0, q * .25, q * ({ happy: .25, oops: -.2 }[mood] || 0)); w.scale.setScalar(1.12); body.add(w);
      const a = new T.Group(); for (let i = 0; i < 7; i++) { slab(a, .025, .06, .025, '#d9d3c4', i * i * .009, i * .1, 0, 0, 0, -i * .09); if (i) for (const e of [-1, 1]) slab(a, .07 + (i < 5 ? i : 7 - i) * .018, .016, .02, '#d9d3c4', i * i * .009 + e * .07, i * .1 + .03, 0, 0, 0, e * .6 - i * .09); } a.scale.x = q; a.position.set(q * .14, .8, .3); a.rotation.z = -q * .22; head.add(a); }
  }
  if (name === 'clay') { // a flowerpot, mended with gold, something growing out of it
    gown(cloth('#3f5c4c', (box, line, poly, stitch) => { box('#cf7145', 0, 0, 256, 70); line('#3f5c4c', 20, 86, 80, 74, 0); line('#3f5c4c', 20, 170, 80, 182, 0); box('#f4cf6b', 78, 70, 16, 16); box('#f4cf6b', 162, 70, 16, 16); stitch('#a8c9a0', 88, 128, 168, 128, 168, 190, 88, 190, 88, 128); box('#2a3f34', 0, 240, 256, 16); }), .5); arms(fur, .38, .11);
    const P = new T.Group(); add(P, loft([[-.3, .5], [.1, .64]], 10), '#b55a34'); add(P, loft([[.06, .74], [.3, .78]], 10), '#cf7145'); add(P, loft([[.28, .66], [.31, .64]], 10), '#3a241c', 0); add(P, loft([[.3, .1], [.56, .19], [.88, .2], [1.02, .1]], 7), '#5f8f56'); for (const q of [-1, 1]) { add(P, loft([[0, .06], [.16, .1], [.34, .1], [.42, .05]], 6), '#5f8f56').position.set(q * .3, .56 + q * .06, 0); slab(P, .09, .045, .05, '#5f8f56', q * .2, .64 + q * .06, 0); }
    for (let i = 0; i < 6; i++) { const a = i / 6 * 6.28; slab(P, .035, .085, .02, '#f2a7bd', Math.sin(a) * .09, 1.07, Math.cos(a) * .09, Math.cos(a) * .9, 0, -Math.sin(a) * .9); } slab(P, .05, .04, .05, '#f4cf6b', 0, 1.06, 0); P.position.set(0, .82, .06); P.rotation.set(.1, 0, -.06); P.scale.setScalar(.76); head.add(P);
  }
  if (name === 'latte') { // a parcel, tied with string
    gown(cloth('#3d5a86', (box, line, poly, stitch) => { poly('#f1e6cf', 96, 0, 160, 0, 128, 64); stitch('#c9d6ea', 128, 70, 128, 250); for (const y of [110, 160, 210]) box('#e8c35c', 138, y, 13, 13); box('#c8483f', 0, 232, 256, 12); }), .5); arms('#3d5a86', .4, .13, '#c8483f');
    const st = add(body, blade([[-.3, .96, .03, .03, 2.3], [.42, .36, .03, .03, 2.3]]), '#7d4a30', 0); st.position.z = .4; st.rotation.x = -.2; slab(body, .24, .19, .11, cloth('#9c5f3b', (box, line, poly, stitch) => { poly('#7d4a30', 0, 0, 256, 0, 200, 130, 56, 130); box('#e8c35c', 112, 112, 32, 30); }), .46, .36, .36, 0, .3, -.06); 
    const loop = (rows) => add(head, skin(rows), '#b23a34', 0), band = (x) => shell.slice(1).map(([y, w, d]) => [x * w, y, d * 1.035]); // string down the front and across the brow
    for (const x of [.36]) { const p = band(x); for (let i = 0; i + 1 < p.length; i++) { const [a, b] = [p[i], p[i + 1]]; if (b[1] < .1) continue; loop([[[a[0] - .03, Math.max(a[1], .1), a[2] + .02], [a[0] + .03, Math.max(a[1], .1), a[2] + .02], [a[0] + .03, Math.max(a[1], .1), a[2] - .04], [a[0] - .03, Math.max(a[1], .1), a[2] - .04]].reverse(), [[b[0] - .03, b[1], b[2] + .02], [b[0] + .03, b[1], b[2] + .02], [b[0] + .03, b[1], b[2] - .04], [b[0] - .03, b[1], b[2] - .04]].reverse()]); } }
    const B = new T.Group(); for (const q of [-1, 1]) { add(B, skin([[[q * .03, .05, .05], [q * .03, -.05, .05], [q * .03, -.05, -.05], [q * .03, .05, -.05]], [[q * .34, .26, .06], [q * .4, -.02, .06], [q * .4, -.02, -.06], [q * .34, .26, -.06]]]), '#b23a34', 0); slab(B, .03, .2, .02, '#b23a34', q * .12, -.17, .03, 0, 0, q * .5); } slab(B, .07, .07, .07, '#8f2c28', 0, 0, .02); B.position.set(.3, .68, .66); B.rotation.set(-.4, .2, -.1); head.add(B);
  }
  if (name === 'rose') { // a wind-up doll: a brass key in the side of her head, a stiff bow
    gown(cloth('#4a2340', (box, line, poly, stitch) => { for (let x = 0; x < 256; x += 32) poly('#fbe3dd', x, 256, x + 16, 206, x + 32, 256); stitch('#e09aae', 0, 196, 256, 196); poly('#d23a63', 128, 96, 112, 80, 98, 96, 128, 130, 158, 96, 144, 80); }), .64, .16, 9); arms('#4a2340', .26, .17, '#fbe3dd'); ring(.92, .34, .07, '#fbe3dd', 10);
    const B = new T.Group(); for (const q of [-1, 1]) { add(B, skin([[[q * .05, .09, .07], [q * .05, -.09, .07], [q * .05, -.09, -.07], [q * .05, .09, -.07]], [[q * .56, .36, .13], [q * .48, -.26, .13], [q * .48, -.26, -.13], [q * .56, .36, -.13]]]), '#4a2340', 0); slab(B, .09, .25, .02, '#4a2340', q * .2, -.28, -.02, .1, 0, q * .5); } add(B, loft([[-.12, .08], [0, .14], [.12, .08]], 6), '#d23a63', 0); B.position.set(-.34, .88, .34); B.rotation.set(-.15, 0, .2); head.add(B);
    const K = new T.Group(); add(K, loft([[0, .055], [.42, .055]], 6), '#e0b04f', 0); add(K, loft([[0, .16], [.07, .13]], 8), '#b98532', 0); for (const q of [-1, 1]) { const o = new T.Mesh(new T.TorusGeometry(.15, .05, 4, 7), paper('#e0b04f')); o.position.set(q * .17, .5, 0); o.castShadow = true; K.add(o); } K.position.set(.8, .6, .1); K.rotation.set(0, .3, -.8 + ({ work: .6, happy: 1.2, talk: .3 }[mood] || 0) * .2); K.scale.setScalar(1.15); head.add(K);
  }
  if (name === 'moss') { // under a toadstool too big for it
    gown(cloth('#5e4630', (box, line, poly, stitch) => { box('#d9b98b', 0, 146, 256, 14); line('#d9b98b', 7, 112, 158, 104, 210); line('#d9b98b', 7, 122, 158, 130, 200); stitch('#a98a60', 128, 0, 128, 140); for (let x = 8; x < 256; x += 26) poly('#3f2e1f', x, 256, x + 9, 222, x + 18, 256); poly('#7f9a62', 160, 190, 204, 186, 200, 226, 164, 228); stitch('#d9e3b8', 164, 194, 200, 190, 196, 222, 168, 224, 164, 194); }), .54, .12); arms('#5e4630', .42, .14);
    const cap = new T.Group(); add(cap, loft([[.02, .7, .6], [-.1, 1.42, 1.2], [.1, 1.4, 1.18], [.4, 1.06, .92], [.66, .58, .5, .05], [.82, .2, .18, .12]], 11), '#a8392f'); add(cap, loft([[-.05, .72, .6], [-.105, 1.36, 1.14]], 11), '#e9d8b8', 0);
    for (const [x, y, zz, q] of [[-.72, .22, .84, .18], [.06, .3, .9, .22], [.78, .2, .8, .15], [-.3, .56, .55, .13], [.5, .5, .6, .12], [-1.14, .1, .42, .12], [1.18, .12, .36, .12]]) { const d = add(cap, loft([[-.09, q], [.09, q * .7]], 6), '#efe3ca', 0); d.position.set(x, y, zz); d.lookAt(x * 2.4, y + 1, zz * 2.8); d.rotateX(Math.PI / 2); }
    for (const [x, h] of [[-.62, .34], [-.48, .2], [.9, .28]]) slab(cap, .018, h / 2, .018, '#d9b98b', x, -.1 - h / 2, 1.0 - Math.abs(x) * .32), slab(cap, .05, .05, .04, '#f1d75e', x, -.14 - h, 1.0 - Math.abs(x) * .32, 0, 0, .78);
    cap.position.set(0, .5, 0); cap.rotation.set(.03, 0, .09); head.add(cap);
  }
  if (name === 'storm') { // out in the rain with the music up
    gown(cloth('#dba92c', (box, line, poly, stitch) => { line('#7d5b12', 5, 128, 0, 128, 256); stitch('#7d5b12', 118, 0, 118, 256); for (const y of [90, 146, 202]) { box('#2b3645', 108, y, 40, 10); } box('#2b3645', 0, 214, 256, 10); box('#eef2f5', 0, 224, 256, 10); }), .56, .16); arms('#dba92c', .42, .15, '#eef2f5'); ring(.9, .42, .13, '#c2921f', 8, 1);
    const n = 11, R = 1.2, arc = Array.from({ length: n }, (_, i) => { const a = -Math.PI / 2 + i / (n - 1) * Math.PI; return [Math.sin(a) * R, Math.cos(a) * 1.04 - .08, .08, .15, a + Math.PI / 2]; }); add(head, blade(arc), '#242c38', 0).position.z = .05;
    for (const q of [-1, 1]) { const o = new T.Group(); add(o, loft([[-.14, .42], [.12, .38]], 8), '#242c38', 0); add(o, loft([[.12, .3], [.19, .26]], 8), '#ffd84a', 0); add(o, loft([[.19, .12], [.22, .1]], 6), '#242c38', 0); o.rotation.z = -q * Math.PI / 2; o.position.set(q * 1.2, .06, .08); head.add(o); }
    for (const [x, l, r] of [[-.62, .3, -.1], [-.34, .5, -.06], [-.06, .36, .06]]) add(head, skin([[[x - .13, .84, .5], [x + .13, .84, .5], [x + .13, .84, .3], [x - .13, .84, .3]].reverse(), [[x - .15, .56, .8], [x + .15, .56, .8], [x + .15, .56, .6], [x - .15, .56, .6]].reverse(), [[x + r, .6 - l, .92], [x + r + .01, .6 - l, .92], [x + r + .01, .6 - l, .87], [x + r, .6 - l, .87]].reverse()].reverse()), '#55657a', 0);
  }
  if (name === 'plum') { // a fortune teller: a crooked hat, moon and stars on threads
    gown(cloth('#2c1d4a', (box, line, poly, stitch) => { for (const [x, y, q] of [[56, 196, 14], [184, 206, 15], [96, 150, 9], [160, 120, 9], [214, 156, 8], [30, 140, 8]]) poly('#f0cf63', x, y - q, x + q * .3, y - q * .3, x + q, y, x + q * .3, y + q * .3, x, y + q, x - q * .3, y + q * .3, x - q, y, x - q * .3, y - q * .3); stitch('#a77fd0', 128, 0, 128, 256); box('#f0cf63', 0, 240, 256, 8); }), .6, .12); arms('#2c1d4a', .38, .17, '#f0cf63'); ring(.92, .36, .08, '#a77fd0');
    const H = new T.Group(); add(H, loft([[-.03, 1.02, .84], [.05, .98, .8]], 10), '#2c1d4a'); add(H, loft([[.04, .58, .5], [.2, .56, .48]], 9), '#f0cf63', 0); add(H, loft([[.18, .56, .48], [.52, .42, .36, .02], [.78, .28, .24, .12], [.94, .16, .14, .36], [.9, .03, .03, .66]], 9), '#2c1d4a'); for (const [x, s] of [[-.8, .16], [-.62, .3], [.84, .24]]) { slab(H, .012, s, .012, '#f0cf63', x, -s, .34); slab(H, .07, .07, .03, '#f0cf63', x, -s * 2 - .06, .34, 0, 0, .78); } slab(H, .09, .09, .03, '#9df0ff', .66, .78, 0, 0, 0, .78);
    H.position.set(0, .7, .1); H.rotation.set(.1, 0, -.1); H.scale.setScalar(.96); head.add(H);
  }
  // ---- things worn on the face and ears
  const EX = (small ? .6 : .58), EY = small ? -.3 : -.27;
  const hoop = (to, r, tube, n, m, x, y, z, ry = 0, rz = 0) => { const o = new T.Mesh(new T.TorusGeometry(r, tube, 5, n), paper(m)); o.position.set(x, y, z); o.rotation.set(0, ry, rz); o.castShadow = true; to.add(o); return o; };
  const lens = (r, n, q, z, rz) => { const o = new T.Mesh(new T.CircleGeometry(r, n, rz), new T.MeshBasicMaterial({ color: '#dcecff', transparent: true, opacity: .13, depthWrite: false })); o.position.set(q * EX, EY, z); o.rotation.y = q * .26; head.add(o); };
  if (name === 'latte' || name === 'moss') { // round tortoiseshell for the parcel, square white ones for the toadstool
    const round = name === 'latte', n = round ? 10 : 4, R = (round ? .33 : .42) * (small ? 1.06 : 1), c = round ? '#5a2f1d' : '#f4eedc', w = small ? .05 : .038, turn = round ? 0 : Math.PI / 4;
    for (const q of [-1, 1]) { hoop(head, R, w, n, c, q * EX, EY, .9, q * .26, turn); lens(R, n, q, .895, turn); slab(head, .022, .022, .2, c, q * 1.01, EY + .04, .66, 0, q * .62); }
    slab(head, .2, .024, .024, c, 0, EY + .07, .96);
  }
  if (name === 'plum') { // a monocle on a chain
    hoop(head, .33, small ? .042 : .032, 12, '#f0cf63', EX, EY, .9, .26); lens(.33, 12, 1, .895, 0);
    for (let i = 0; i < 7; i++) { const u = (i + 1) / 7; slab(head, .022, .034, .018, '#f0cf63', EX + .32 + u * .22, EY - .08 - u * .5 + u * u * .16, .82 - u * .14, 0, 0, .35 - u); }
  }
  if (name === 'clay') { // a plaster over one cheek
    for (const a of [.5, -.5]) slab(head, .16, .05, .02, '#f3dcae', -.9, -.5, .72, 0, -.42, a);
  }
  body.scale.set(.96, .92, .96); head.position.y = 1.56; head.rotation.x = { sleepy: .2, work: .12, oops: .08, curious: -.06, happy: -.06 }[mood] ?? .03; head.rotation.z = { sleepy: .12, curious: -.13, talk: .04, happy: .05 }[mood] ?? 0;
  root.add(body, head); return root;
}
// ---- camera and light: a warm lamp from the left, a cold rim behind so dark paper reads on a dark window
const R = new T.WebGLRenderer({ antialias: true, alpha: true, preserveDrawingBuffer: true }); R.shadowMap.enabled = true; R.shadowMap.type = T.PCFShadowMap; document.body.append(R.domElement);
window.shot = (name, mood, kind, size) => {
  const S = new T.Scene(), small = kind === 'face', b = bunny(name, mood, small), flop = COATS[name].ears === 'lop';
  b.rotation.y = small ? -.14 : -.3; S.add(b); S.add(new T.HemisphereLight('#fff6ea', '#8d83b8', 1.9));
  const L = new T.DirectionalLight('#ffeccd', 1.75); L.position.set(-3, 4.4, 4.6); L.castShadow = true; L.shadow.mapSize.set(1024, 1024); L.shadow.bias = -.002; L.shadow.normalBias = .03; Object.assign(L.shadow.camera, { left: -3, right: 3, top: 3.6, bottom: -1.5 }); S.add(L);
  const rim = new T.DirectionalLight('#9fb8ff', 1.5); rim.position.set(4, 2.4, -2.6); S.add(rim);
  if (!small) { const d = new T.Mesh(new T.CircleGeometry(.98, 28), new T.MeshBasicMaterial({ color: '#0c0a18', transparent: true, opacity: .26, depthWrite: false })); d.rotation.x = -Math.PI / 2; d.scale.y = .62; d.position.set(.06, .004, 0); S.add(d); }
  const C = new T.PerspectiveCamera(16, 1, .1, 60), at = (y, h, lift) => { C.position.set(0, y + lift, h / 2 / Math.tan(Math.PI * 8 / 180)); C.lookAt(0, y, 0); };
  small ? at(flop ? 1.72 : 2.0, flop ? 3.16 : 3.24, .5) : at(1.91, 4.3, .9);
  R.setPixelRatio(1); R.setSize(size, size); R.setClearColor(0, 0); R.render(S, C); return R.domElement.toDataURL('image/png');
};
window.ready = true;
