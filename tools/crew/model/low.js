// The low poly crew: a handful of flat faces for a head, a small body, and everything else painted on
// by hand. Eight coats, each with its own head shape, eyes and outfit; eight moods.
// Built in code; render.js opens it in a browser and saves the pictures.
import * as T from 'three';
const mix = (a, b, t) => '#' + new T.Color(a).lerp(new T.Color(b), t).getHexString();
const dark = (c, t = .2) => mix(c, '#1a1030', t), pale = (c, t = .2) => mix(c, '#ffffff', t);

export const COATS = {
  snow: { fur: '#f4f3fb', ear: '#f3a9ab', ink: '#2c2740', eye: '#d98324', shape: 'round', ears: 'up', style: 'lid' },
  ink: { fur: '#4b4a7e', ear: '#94547f', ink: '#14122a', pen: '#dcd9f4', eye: '#a6ec58', shape: 'tuft', ears: 'up', style: 'slit' },
  clay: { fur: '#f29a58', ear: '#ffd9bd', ink: '#4c2012', eye: '#2c7d68', shape: 'round', ears: 'bent', style: 'dot' },
  latte: { fur: '#f3dfbd', ear: '#6e4c3f', ink: '#3b251e', eye: '#3f7fcb', shape: 'flare', ears: 'up', style: 'lid' },
  rose: { fur: '#f7a3bd', ear: '#ffe6c2', ink: '#5c1f3d', eye: '#6f49cf', shape: 'round', ears: 'lop', style: 'lash' },
  moss: { fur: '#94c47f', ear: '#f0c39d', ink: '#1c3823', eye: '#1c3823', shape: 'flare', ears: 'bent', style: 'block' },
  storm: { fur: '#8a9bad', ear: '#e3a3b1', ink: '#1e2833', eye: '#f3cb45', shape: 'tuft', ears: 'up', style: 'slit' },
  plum: { fur: '#9b68d3', ear: '#f2b0d2', ink: '#26103f', eye: '#8df1ff', shape: 'tuft', ears: 'lop', style: 'lid' },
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

const canvas = (w, h, draw) => { const c = document.createElement('canvas'); c.width = w; c.height = h; draw(c.getContext('2d'), w, h); const t = new T.CanvasTexture(c); t.colorSpace = T.SRGBColorSpace; t.anisotropy = 8; return t; };
const mat = o => new T.MeshLambertMaterial({ side: T.DoubleSide, ...o });
const add = (to, tris, m, soft, box) => { const k = new T.Mesh(solid(tris, box || boundsOf(tris), soft), typeof m === 'string' ? mat({ color: m }) : m); k.castShadow = k.receiveShadow = true; to.add(k); return k; };

// ---- the head's paint: fur, marks, then the face in thin ink
const U = 1024 / 2.6, HX = x => 512 + x * U, HY = y => 512 - y * U; // head units to paint
function headPaint(name, k, mood, small) {
  return canvas(1024, 1024, g => {
    g.fillStyle = k.fur; g.fillRect(0, 0, 1024, 1024); g.lineCap = 'round'; g.lineJoin = 'round';
    const poly = (c, ...p) => { g.fillStyle = c; g.beginPath(); for (let i = 0; i < p.length; i += 2) g.lineTo(HX(p[i]), HY(p[i + 1])); g.closePath(); g.fill(); };
    const ink = (w, c, ...p) => { g.lineWidth = w; g.strokeStyle = c; g.beginPath(); for (let i = 0; i < p.length; i += 2) g.lineTo(HX(p[i]), HY(p[i + 1])); g.stroke(); };
    const f = k.fur, thin = small ? 13 : 8;
    if (name === 'snow') { for (const [x, y] of [[-.1, .52], [.1, .58], [.3, .5]]) ink(thin, '#8fb4e6', x - .05, y + .05, x + .05, y - .05), ink(thin, '#8fb4e6', x + .05, y + .05, x - .05, y - .05); }
    if (name === 'ink') poly('#cfcdea', -.06, 1, .1, 1, .16, .35, .34, -.3, .3, -.62, 0, -.8, -.3, -.62, -.32, -.3, -.12, .3);
    if (name === 'clay') { poly('#ffe9d3', -.42, -.36, -.2, -.24, .2, -.24, .42, -.36, .46, -.62, .2, -.85, -.2, -.85, -.46, -.62); ink(thin, '#c05f28', -.16, .74, -.12, .5), ink(thin, '#c05f28', 0, .76, 0, .46), ink(thin, '#c05f28', .16, .74, .12, .5); }
    if (name === 'latte') poly('#8d6250', .02, 1.1, .1, .62, .34, .4, .4, .12, .7, .1, 1.3, .2, 1.3, 1.1);
    if (name === 'rose') { poly('#ffd3df', -.36, .42, -.24, .52, -.16, .45, -.08, .52, .04, .42, -.16, .2); }
    if (name === 'moss') { for (const [x, y] of [[-.72, .02], [.72, -.02], [.6, .22], [-.62, .26]]) ink(thin, '#5d9150', x - .06, y - .05, x, y + .05, x + .06, y - .05); }
    if (name === 'storm') { poly('#dfe6ee', .12, .3, .3, .5, .72, .46, .96, .1, .9, -.4, .5, -.52, .16, -.3); for (const s of [-1, 1]) for (const d of [0, .1, .2]) ink(thin * 1.3, '#4b5a6b', s * .98, -.3 - d, s * .82, -.34 - d); }
    if (name === 'plum') { poly('#e8d36a', -.02, .66, .14, .6, .2, .42, .1, .26, -.06, .22, .06, .36, .06, .52); }
    // the face
    const pen = k.pen || k.ink, z = small ? 1.5 : 1, w = small ? 19 : 9.5, X = .5, Y = small ? -.26 : -.3, on = (s, x) => s * (X + x * z);
    const L = (s, t, ...p) => { g.lineWidth = w * t; g.beginPath(); g.moveTo(HX(on(s, p[0])), HY(Y + p[1] * z)); for (let i = 2; i < p.length; i += 4) g.quadraticCurveTo(HX(on(s, p[i])), HY(Y + p[i + 1] * z), HX(on(s, p[i + 2])), HY(Y + p[i + 3] * z)); g.stroke(); };
    const each = fn => [-1, 1].forEach(fn), brow = (s, y, a) => { g.strokeStyle = pen; L(s, .95, -.08, y - a, 0, y + .01, .05, y + a); };
    const fill = (s, c, ...p) => { g.fillStyle = c; g.beginPath(); for (let i = 0; i < p.length; i += 2) g.lineTo(HX(on(s, p[i])), HY(Y + p[i + 1] * z)); g.closePath(); g.fill(); };
    // an open eye, by how far the lid is up (0 to 1) and how it leans
    const eye = (s, up, lean = 0) => {
      const h = .05 + up * .17, t = x => lean * x; g.strokeStyle = k.ink;
      const white = k.style === 'slit' || k.style === 'block' ? null : '#fffdf6';
      if (white) fill(s, white, -.17, t(-.17), .17, t(.17), .15, -h * .7, .08, -h, -.09, -h, -.15, -h * .7);
      if (k.style === 'slit') { fill(s, k.eye, -.17, t(-.17), .19, t(.19), .13, -h * .75, .05, -h, -.08, -h, -.14, -h * .6); fill(s, k.ink, -.035, t(0), .045, t(0), .03, -h * .95, -.02, -h * .95); }
      else if (k.style === 'block') { fill(s, k.eye, -.12, t(-.12), .12, t(.12), .11, -h, -.11, -h); fill(s, '#ffffff', -.075, -.02, -.01, -.02, -.01, -.02 - h * .36, -.075, -.02 - h * .36); }
      else { fill(s, k.eye, -.1, t(-.1), .1, t(.1), .09, -h * .8, .04, -h, -.04, -h, -.09, -h * .8); fill(s, k.ink, -.05, t(0), .05, t(0), .04, -h * .7, -.04, -h * .7); if (up > .25) fill(s, '#ffffff', -.07, -.03, -.015, -.03, -.015, -.03 - h * .25, -.07, -.03 - h * .25); }
      g.strokeStyle = k.style === 'slit' && k.pen ? k.ink : k.ink;
      L(s, 1.5, -.2, t(-.2) - .01, 0, t(0) + .03 + up * .05, .22, t(.22)); L(s, .8, .19, t(.2), .24, t(.2) + .02, .27, t(.2) + .06);
      if (k.style === 'lash') { L(s, .8, .14, t(.15) + .02, .18, t(.15) + .05, .2, t(.15) + .1); L(s, .8, .15, -h * .8, .19, -h * .8, .23, -h * .7); }
      L(s, .7, -.08, -h - .03, .02, -h - .045, .1, -h - .02);
    };
    const shut = (s, up) => { g.strokeStyle = pen; up ? L(s, 1.25, -.2, -.1, 0, .1, .22, -.07) : L(s, 1.25, -.2, -.03, .02, -.13, .22, -.01); L(s, .75, .2, up ? -.07 : -.03, .25, up ? -.03 : -.02, .28, up ? .01 : .03); if (k.style === 'lash') L(s, .75, .15, up ? -.03 : -.05, .2, up ? .02 : -.05, .22, up ? .06 : -.09); };
    const my = Y - (small ? .24 : .2), M = (c, ...p) => ink(w * .9, c, ...p.map((v, i) => i % 2 ? my + v * z : v * z));
    const mpen = name === 'ink' ? k.ink : pen;
    const blush = () => { if (k.pen) return; each(s => { for (const d of [0, .07, .14]) ink(w * .7, mix(f, '#e2344f', .5), s * (X + .14 + d), Y - .24 * z, s * (X + .1 + d), Y - .31 * z); }); };
    const w3 = () => M(mpen, -.1, -.02, -.06, -.05, -.02, -.03, 0, .01, .02, -.03, .06, -.05, .1, -.02);
    const nose = () => { g.fillStyle = mix('#c43d55', k.ink, .25); g.beginPath(); g.moveTo(HX(-.032 * z), HY(my + .05 * z)); g.lineTo(HX(.032 * z), HY(my + .05 * z)); g.lineTo(HX(0), HY(my + .012 * z)); g.fill(); };
    const gape = (a, b) => { g.fillStyle = mix(k.ink, '#6b1230', .4); g.beginPath(); for (const [x, y] of [[-a, 0], [0, -.03], [a, 0], [a * .55, -b], [-a * .55, -b]]) g.lineTo(HX(x * z), HY(my + (y - .02) * z)); g.closePath(); g.fill(); g.fillStyle = '#ef7180'; g.beginPath(); for (const [x, y] of [[-a * .5, -b * .62], [a * .5, -b * .62], [a * .4, -b], [-a * .4, -b]]) g.lineTo(HX(x * z), HY(my + (y - .02) * z)); g.closePath(); g.fill(); };
    ({
      calm() { each(s => { eye(s, .3, .12); brow(s, .15, -.01); }); w3(); },
      blink() { each(s => { shut(s, 0); brow(s, .14, -.01); }); w3(); },
      happy() { each(s => { shut(s, 1); brow(s, .2, 0); }); gape(.12, .14); blush(); },
      work() { each(s => { eye(s, .32, .3); brow(s, .15, .035); }); M(mpen, -.07, -.03, .07, -.03); },
      talk() { each(s => { eye(s, .62, .05); brow(s, .22, 0); }); gape(.1, .11); },
      sleepy() { each(s => shut(s, 0)); M(mpen, -.03, -.02, .03, -.02, .03, -.07, -.03, -.07, -.03, -.02); blush(); },
      oops() { each(s => { g.strokeStyle = pen; g.lineWidth = w * 1.25; g.beginPath(); g.moveTo(HX(on(s, .18)), HY(Y + .1 * z)); g.lineTo(HX(on(s, -.13)), HY(Y - .02 * z)); g.lineTo(HX(on(s, .18)), HY(Y - .12 * z)); g.stroke(); brow(s, .2, -.03); }); M(mpen, -.12, -.06, -.07, -.02, -.02, -.06, .03, -.02, .08, -.06, .12, -.03); blush(); },
      curious() { each(s => { eye(s, .95, -.02); brow(s, s > 0 ? .28 : .22, -.02); }); M(mpen, -.03, -.03, .03, -.03, .02, -.08, -.02, -.08, -.03, -.03); },
    })[mood]();
    nose();
  });
}
// ---- the outfits' paint, front view, 256 wide
const cloth = (c, draw) => mat({ map: canvas(256, 256, g => { g.fillStyle = c; g.fillRect(0, 0, 256, 256); g.lineCap = 'round'; g.lineJoin = 'round'; draw?.(g, (col, x, y, w, h) => { g.fillStyle = col; g.fillRect(x, y, w, h); }, (col, w, ...p) => { g.strokeStyle = col; g.lineWidth = w; g.beginPath(); for (let i = 0; i < p.length; i += 2) g.lineTo(p[i], p[i + 1]); g.stroke(); }, (col, ...p) => { g.fillStyle = col; g.beginPath(); for (let i = 0; i < p.length; i += 2) g.lineTo(p[i], p[i + 1]); g.closePath(); g.fill(); }); }) });

export function bunny(name, mood, small) {
  const k = COATS[name], root = new T.Group(), head = new T.Group(), body = new T.Group();
  // ---- head
  const HB = [-1.3, -1.3, 1.3, 1.3], skinM = mat({ map: headPaint(name, k, mood, small) }), fur = mat({ color: k.fur });
  const rows = { round: [[-.8, .4, .34], [-.66, .8, .64], [-.34, 1, .8], [.12, .97, .8], [.56, .82, .7], [.84, .56, .5]],
    tuft: [[-.78, .42, .36], [-.64, .84, .66], [-.36, .98, .78], [.1, .95, .78], [.56, .82, .68], [.84, .58, .5]],
    flare: [[-.76, .5, .4], [-.7, .98, .74], [-.4, 1.02, .8], [.1, .94, .78], [.56, .8, .68], [.84, .56, .5]] }[k.shape];
  add(head, loft(rows, 10), skinM, .5, HB);
  if (k.shape === 'tuft') for (const s of [-1, 1]) add(head, skin([[[s * .8, -.2, .22], [s * .8, -.62, .26], [s * .8, -.6, -.2], [s * .8, -.2, -.2]], [[s * 1.18, -.68, .02], [s * 1.18, -.69, .02], [s * 1.18, -.69, .01], [s * 1.18, -.68, .01]]]), fur, .1);
  // ears grow out of the corners of the head, wide at the root
  const lean = { sleepy: .5, oops: .42, work: .16, happy: .06 }[mood] || 0;
  for (const s of [-1, 1]) {
    const E = new T.Group(), bent = (k.ears === 'bent' && s > 0) || (mood === 'curious' && s > 0 && k.ears !== 'lop');
    const path = k.ears === 'lop' ? [[0, -.1, .3, .22, .2], [.24, .3, .27, .17, .9], [.52, .3, .28, .14, 2.3], [.68, -.22, .3, .12, 2.85], [.76, -.86, .01, .01, 3]]
      : bent ? [[0, -.2, .27, .24, 0], [.02, .45, .3, .17, .05], [.1, .8, .25, .13, .7], [.36, .84, .2, .1, 1.9], [.72, .56, .01, .01, 2.2]]
      : [[0, -.2, .27, .24, 0], [0, .5, .31, .17, 0], [.01, 1.02, .2, .1, 0], [.03, 1.42, .01, .01, 0]];
    const own = name === 'latte' && s > 0 ? '#8d6250' : name === 'plum' || name === 'ink' ? dark(k.fur, .08) : k.fur;
    add(E, blade(path), own, .15);
    add(E, blade(path.map(([x, y, w, d, a], i) => { const n = path.length - 1, u = i / n; return [x - Math.sin(a) * (i === n ? .22 : 0), y - Math.cos(a) * (i === n ? .22 : 0), w * .52, d * .4 + .001, a]; })), k.ear, .1).position.z = k.ears === 'lop' ? .115 : .12;
    E.scale.x = s; E.position.set(s * .5, .74, -.02);
    if (small && k.ears !== 'lop') E.scale.y = .86; if (small && k.ears === 'lop') E.scale.set(s * .86, .9, 1);
    E.rotation.z = -s * (k.ears === 'lop' ? lean * .3 - (mood === 'curious' ? .25 : 0) : .1 + lean); head.add(E);
  }
  // ---- body: legs, a plain trunk, sleeves
  for (const s of [-1, 1]) add(body, loft([[0, .17, .2, s * .19, .04], [.08, .17, .2, s * .19, .04], [.34, .14, .14, s * .17]], 5), fur, .1);
  const up = { happy: 1.75, talk: 1.05, oops: 1.35, work: .75, curious: .6 }[mood] ?? .42, fwd = { work: -.95, talk: -.4, oops: -.6, curious: -.6 }[mood] ?? -.12;
  const arms = (m, len = .4, wide = .12, cuff) => { for (const s of [-1, 1]) { const a = new T.Group(); add(a, loft([[-len, wide * 1.15], [-len * .4, wide], [.04, wide * .7]], 5), m, .1); if (cuff) add(a, loft([[-len - .02, wide * 1.25], [-len + .07, wide * 1.25]], 5), cuff, .1);
    add(a, loft([[-len - .15, .06], [-len - .08, .11], [-len + .02, .08]], 5), fur, .2); a.position.set(s * .27, .84, .04); a.rotation.set(fwd, 0, s * (mood === 'curious' && s < 0 ? .3 : up)); body.add(a); } };
  const gown = (m, hem = .52, low = .2, n = 7) => add(body, loft([[low, hem, hem * .86], [.52, hem * .8, hem * .7], [.98, .26, .24]], n), m, .15);
  const ring = (y, r, t, m, n = 7, d = .9) => add(body, loft([[y - t, r * .94, r * d * .94], [y, r * 1.12, r * d * 1.12], [y + t, r * .9, r * d * .9]], n), m, .1);
  if (name === 'snow') {
    gown(cloth('#2f3650', (g, box, line) => { line('#1c2136', 6, 128, 0, 128, 256); for (const y of [120, 170, 220]) box('#e0b04a', 140, y, 16, 16); box('#1c2136', 0, 236, 256, 20); }), .46); arms('#2f3650', .38, .12, '#e04a3c');
    ring(.86, .38, .12, '#e04a3c'); const t = add(body, loft([[-.44, .11, .035], [0, .09, .035]], 4), cloth('#e04a3c', (g, box) => { box('#ffd9d0', 0, 180, 256, 22); box('#ffd9d0', 0, 220, 256, 14); }), 0); t.position.set(.2, .84, .4); t.rotation.set(-.28, 0, .12);
  }
  if (name === 'ink') {
    if (!['calm', 'blink', 'sleepy'].includes(mood)) arms('#8f2744', .34); gown(cloth('#a83250', (g, box, line, poly) => { poly('#6d1b34', 116, 60, 140, 60, 168, 256, 88, 256); line('#e9b949', 7, 116, 60, 86, 256); line('#e9b949', 7, 140, 60, 170, 256); }), .6, .06);
    const c = add(body, loft([[.78, .42, .4], [.98, .5, .44]], 7), '#6d1b34', .1); add(body, loft([[.72, .02], [.79, .08, .05], [.86, .02]], 4, 0), '#f0c04c', 0).position.z = .42;
    const H = new T.Group(); add(H, loft([[-.03, .42], [.03, .42]], 8), '#2a2745', 0); add(H, loft([[.03, .26], [.14, .27]], 8), '#e9b949', 0); add(H, loft([[.14, .27], [.56, .34], [.62, .3]], 8), '#2a2745', .1); H.position.set(.42, .84, .24); H.rotation.set(.12, 0, -.34); head.add(H);
  }
  if (name === 'clay') {
    gown(cloth('#3f73bd', (g, box, line, poly) => { box('#f29a58', 0, 0, 256, 96); poly('#3f73bd', 82, 60, 174, 60, 186, 100, 70, 100); line('#3f73bd', 16, 84, 64, 70, 0); line('#3f73bd', 16, 172, 64, 186, 0); box('#ffd166', 80, 62, 14, 14); box('#ffd166', 162, 62, 14, 14); poly('#ff8a3c', 112, 134, 146, 134, 129, 190); line('#6fae4d', 7, 129, 132, 120, 116); line('#6fae4d', 7, 129, 132, 139, 116); box('#2c558f', 0, 238, 256, 18); }), .48); arms(fur, .36, .1);
    add(head, loft([[.8, .035], [1.1, .025]], 4), '#5b8f3b', 0); for (const s of [-1, 1]) add(head, skin([[[0, 1.08, .06], [0, 1.08, -.06], [0, 1.1, 0]], [[s * .2, 1.24, .13], [s * .2, 1.24, -.13], [s * .2, 1.29, 0]], [[s * .44, 1.18, .01], [s * .44, 1.18, -.01], [s * .44, 1.19, 0]]]), '#86c84f', 0);
  }
  if (name === 'latte') {
    gown(cloth('#4f8453', (g, box, line, poly) => { poly('#f7f0dc', 100, 0, 156, 0, 128, 90); line('#365f3b', 6, 128, 90, 128, 256); for (const y of [120, 168, 214]) box('#f7f0dc', 138, y, 15, 15); box('#365f3b', 40, 180, 56, 8); box('#365f3b', 170, 180, 56, 8); box('#365f3b', 0, 238, 256, 18); }), .48); arms('#4f8453', .38, .12, '#f7f0dc');
    for (const s of [-1, 1]) { const r = new T.Mesh(new T.TorusGeometry(small ? .33 : .3, small ? .042 : .032, 4, 8), mat({ color: '#4a2f22', flatShading: true })); r.position.set(s * .47, small ? -.3 : -.34, .82); r.rotation.set(.06, s * .36, Math.PI / 8); r.castShadow = true; head.add(r); }
    add(head, blade([[-.2, 0, .024, .024, Math.PI / 2], [.2, 0, .024, .024, Math.PI / 2]]), '#4a2f22', 0).position.set(0, -.29, .9);
  }
  if (name === 'rose') {
    gown(cloth('#2f9aa1', (g, box, line, poly) => { for (let x = 0; x < 256; x += 32) poly('#f4fffe', x, 256, x + 16, 214, x + 32, 256); for (const [x, y] of [[70, 170], [128, 130], [186, 170], [128, 196]]) box('#bdeaea', x, y, 10, 10); }), .62, .14, 8); arms('#2f9aa1', .24, .15);
    ring(.9, .3, .08, '#f4fffe', 8); const B = new T.Group(); for (const s of [-1, 1]) add(B, skin([[[s * .04, .06, .06], [s * .04, -.06, .06], [s * .04, -.06, -.06], [s * .04, .06, -.06]], [[s * .4, .25, .1], [s * .4, -.2, .1], [s * .4, -.2, -.1], [s * .4, .25, -.1]]]), '#2f9aa1', 0); add(B, loft([[-.1, .07], [0, .11], [.1, .07]], 5), '#f4fffe', 0); B.position.set(.36, .9, .32); B.rotation.z = -.22; head.add(B);
  }
  if (name === 'moss') {
    gown(cloth('#7b5335', (g, box, line) => { box('#e3c08c', 0, 150, 256, 18); line('#e3c08c', 8, 110, 166, 102, 214); line('#e3c08c', 8, 122, 166, 130, 206); line('#5a3a23', 6, 128, 0, 128, 148); for (let x = 10; x < 256; x += 30) line('#5a3a23', 6, x, 256, x + 6, 232); }), .52, .1); arms('#7b5335', .4, .13);
    const cap = add(head, loft([[.44, .62, .54], [.42, 1.14, 1], [.62, 1.06, .94], [.92, .72, .66], [1.08, .3, .28]], 9), '#d8503f', .1); cap.position.z = .02; cap.rotation.z = .06;
    for (const [x, y, z, q] of [[-.5, .82, .7, .13], [.16, .86, .74, .16], [.72, .68, .62, .11], [-.1, 1.06, .34, .1], [-.86, .62, .42, .1]]) { const d = add(head, loft([[-.03, q], [.03, q * .7]], 5), '#fff3df', 0); d.position.set(x, y, z); d.lookAt(x * 2.2, y + .9, z * 2.6); d.rotateX(Math.PI / 2); }
  }
  if (name === 'storm') {
    gown(cloth('#e0702c', (g, box, line, poly) => { poly('#ffe27a', 140, 96, 104, 160, 126, 160, 112, 212, 156, 144, 132, 144); box('#a94d17', 0, 236, 256, 20); line('#2a3440', 6, 104, 20, 100, 84); line('#2a3440', 6, 152, 20, 156, 84); }), .46); arms('#e0702c', .4, .13, '#a94d17'); ring(.88, .37, .12, '#a94d17', 7, 1);
    const n = 9, R = 1.06, arc = Array.from({ length: n }, (_, i) => { const a = -Math.PI / 2 + i / (n - 1) * Math.PI; return [Math.sin(a) * R, Math.cos(a) * .98 - .06, .055, .1, a + Math.PI / 2]; }); add(head, blade(arc), '#28323e', 0).position.z = .06;
    for (const s of [-1, 1]) { const c = add(head, loft([[-.1, .3], [.1, .24]], 7), '#e0702c', 0); c.rotation.z = -s * Math.PI / 2; c.position.set(s * 1.08, -.1, .08); }
  }
  if (name === 'plum') {
    gown(cloth('#2d2154', (g, box, line, poly) => { for (const [x, y, q] of [[60, 200, 11], [124, 150, 9], [180, 206, 12], [100, 236, 7], [160, 110, 7], [214, 170, 7], [36, 150, 7]]) poly('#f0d667', x, y - q, x + q * .4, y - q * .4, x + q, y, x + q * .4, y + q * .4, x, y + q, x - q * .4, y + q * .4, x - q, y, x - q * .4, y - q * .4); box('#f0d667', 0, 244, 256, 12); }), .56, .1); arms('#2d2154', .36, .14, '#f0d667'); ring(.92, .32, .07, '#f0d667');
    const b = new T.Group(); add(b, loft([[-.08, .5, .46], [.02, .78, .7], [.16, .7, .62], [.26, .2, .18]], 8), '#2d2154', .1); add(b, loft([[.24, .04], [.42, .03]], 4), '#2d2154', 0); b.position.set(-.3, .86, .12); b.rotation.set(.14, 0, .3); head.add(b);
    const p = add(head, loft([[-.02, .1], [.03, .07]], 5), '#f0d667', 0); p.position.set(-.02, .86, .78); p.rotation.x = 1.2;
  }
  head.position.y = 1.66; head.rotation.x = { sleepy: .2, work: .12, oops: .08, curious: -.06, happy: -.07 }[mood] ?? .03; head.rotation.z = { sleepy: .15, curious: -.16, talk: .05, happy: .05 }[mood] ?? 0;
  root.add(body, head); return root;
}
// ---- camera and light: bright and even, so the paint carries it
const R = new T.WebGLRenderer({ antialias: true, alpha: true, preserveDrawingBuffer: true }); R.shadowMap.enabled = true; R.shadowMap.type = T.PCFShadowMap; document.body.append(R.domElement);
window.shot = (name, mood, kind, size) => {
  const S = new T.Scene(), small = kind === 'face', b = bunny(name, mood, small), lop = COATS[name].ears === 'lop';
  b.rotation.y = small ? -.2 : -.36; S.add(b); S.add(new T.HemisphereLight('#ffffff', '#a99ccc', 2.35));
  const L = new T.DirectionalLight('#fff4e2', 1.35); L.position.set(-3, 4.4, 4); L.castShadow = true; L.shadow.mapSize.set(1024, 1024); L.shadow.bias = -.002; L.shadow.normalBias = .03; Object.assign(L.shadow.camera, { left: -3, right: 3, top: 3.6, bottom: -1.5 }); S.add(L);
  if (!small) { const d = new T.Mesh(new T.CircleGeometry(.98, 28), new T.MeshBasicMaterial({ color: '#1d2b4a', transparent: true, opacity: .2, depthWrite: false })); d.rotation.x = -Math.PI / 2; d.scale.y = .62; d.position.set(.06, .004, 0); S.add(d); }
  const C = new T.PerspectiveCamera(16, 1, .1, 60), at = (y, h, lift) => { C.position.set(0, y + lift, h / 2 / Math.tan(Math.PI * 8 / 180)); C.lookAt(0, y, 0); };
  small ? at(lop ? 1.78 : 2.13, lop ? 2.9 : 2.84, .6) : at(1.9, 4.12, 1.1);
  R.setPixelRatio(1); R.setSize(size, size); R.setClearColor(0, 0); R.render(S, C); return R.domElement.toDataURL('image/png');
};
window.ready = true;
