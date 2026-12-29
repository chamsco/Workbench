// Saves one set of bunnies (low or soft) as WebP into crates/app/assets/crew/<set>: <coat>-<mood>.webp (whole, 432 px) and
// <coat>-<mood>-face.webp (head, 224 px, with a bolder face for small sizes).
//
//     cd tools/crew/model && npm i --no-save three playwright && node render.js low
const { chromium } = require('playwright');
const http = require('http'), fs = require('fs'), path = require('path');
const set = process.argv[2] || 'low';
const out = path.join(__dirname, '../../../crates/app/assets/crew', set);
const coats = 'snow,ink,clay,latte,rose,moss,storm,plum'.split(',');
const moods = 'calm,blink,happy,work,talk,sleepy,oops,curious'.split(',');
const server = http.createServer((q, r) => {
  const f = path.join(__dirname, decodeURIComponent(q.url.split('?')[0]));
  fs.readFile(f, (e, d) => {
    if (e) { r.writeHead(404); return r.end(); }
    r.writeHead(200, { 'content-type': f.endsWith('js') ? 'text/javascript' : 'text/html' });
    r.end(d);
  });
}).listen(0, '127.0.0.1', async () => {
  const b = await chromium.launch({ args: ['--use-gl=angle', '--use-angle=swiftshader', '--enable-unsafe-swiftshader'] });
  const p = await b.newPage();
  await p.goto(`http://127.0.0.1:${server.address().port}/${set}.html`);
  await p.waitForFunction('window.ready');
  fs.mkdirSync(out, { recursive: true });
  for (const c of coats) for (const m of moods) for (const [kind, size, end] of [['body', 432, ''], ['face', 224, '-face']]) {
    // drawn three times larger, then scaled down, for clean edges
    const d = await p.evaluate(async ([c, m, kind, size]) => {
      const i = new Image(); i.src = window.shot(c, m, kind, size * 3); await i.decode();
      const k = document.createElement('canvas'); k.width = k.height = size;
      const g = k.getContext('2d'); g.imageSmoothingQuality = 'high'; g.drawImage(i, 0, 0, size, size);
      return k.toDataURL('image/webp', 0.9);
    }, [c, m, kind, size]);
    fs.writeFileSync(path.join(out, `${c}-${m}${end}.webp`), Buffer.from(d.split(',')[1], 'base64'));
  }
  await b.close(); server.close();
});
