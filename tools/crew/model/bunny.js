// The crew as small 3D models: one low-poly bunny, eight coats with an outfit each, eight moods.
// Everything is built here in code; render.js opens it in a browser and saves the pictures.
import * as T from 'three';
const V=(x,y,z)=>new T.Vector3(x,y,z);
const mix=(a,b,t)=>'#'+new T.Color(a).lerp(new T.Color(b),t).getHexString();
// ---- coats: fur (top, bottom), ear inside, eye, blush, outfit
export const COATS={
 snow:{fur:['#ffffff','#e9ecfb'],ear:'#ffc4c0',eye:'#e39a2d',ink:'#3a3550',blush:'#ffb3b0',ears:'up',wear:['scarf','coat'],c1:'#e4523f',c2:'#30364f'},
 ink:{fur:['#6262a0','#3b3b6c'],ear:'#b0668f',eye:'#b6f26a',ink:'#12121f',blush:'#7d5a94',ears:'up',pen:'#d8d5f2',cape:'#a02f4c',wear:['cape','tophat'],c1:'#1d1d33',c2:'#f0b840',mark:'blaze'},
 clay:{fur:['#ffbd85','#ec8a4c'],ear:'#ffe0cc',eye:'#2f9c80',ink:'#4a2014',blush:'#f0683f',ears:'bent',wear:['overalls','leaf'],c1:'#3f78c9',c2:'#ffd166',mark:'muzzle'},
 latte:{fur:['#fff3df','#ecd2ab'],ear:'#8a6352',eye:'#3f8fe0',ink:'#3a241f',blush:'#f2b48c',ears:'up',wear:['cardigan','glasses'],c1:'#5b8f5a',c2:'#f5efe0',mark:'tips'},
 rose:{fur:['#ffc9da','#f493b3'],ear:'#fff0c9',eye:'#7a57e0',ink:'#5a2140',blush:'#f0588a',ears:'lop',wear:['dress','bow'],c1:'#38a9b0',c2:'#eafcfb'},
 moss:{fur:['#bfe3a8','#79b06c'],ear:'#ffd0b0',eye:'#e0701f',ink:'#1d3a24',blush:'#e59a7c',ears:'bent',wear:['robe','mushroom'],c1:'#7a5236',c2:'#e2553f'},
 storm:{fur:['#aebccb','#74879b'],ear:'#f5b5c2',eye:'#f0c03a',ink:'#1f2a36',blush:'#cf8397',ears:'up',wear:['hoodie','headset'],c1:'#e2742f',c2:'#2b3440',mark:'patch'},
 plum:{fur:['#c795f2','#8652c6'],ear:'#ffc2dd',eye:'#7ff0ff',ink:'#2a1247',blush:'#f08fb8',ears:'lop',wear:['robe','beret'],c1:'#33235c',c2:'#e6cd45'},
};
export const MOODS=['calm','blink','happy','work','talk','sleepy','oops','curious'];
// ---- helpers
function grad(top,bot,extra){const c=document.createElement('canvas');c.width=512;c.height=512;const g=c.getContext('2d');const l=g.createLinearGradient(0,40,0,470);l.addColorStop(0,top);l.addColorStop(1,bot);g.fillStyle=l;g.fillRect(0,0,512,512);
 // a little hand-painted unevenness
 let s=7;const r=()=>(s=(s*16807)%2147483647)/2147483647;for(let i=0;i<150;i++){g.globalAlpha=.018;g.fillStyle=r()>.5?'#fff':'#40305a';g.beginPath();g.ellipse(r()*512,r()*512,20+r()*50,8+r()*20,r()*3,0,7);g.fill()}g.globalAlpha=1;extra&&extra(g);const t=new T.CanvasTexture(c);t.colorSpace=T.SRGBColorSpace;t.anisotropy=8;return t}
const mat=o=>new T.MeshStandardMaterial({roughness:.92,metalness:0,side:T.DoubleSide,...o});
const paint=(top,bot)=>mat({map:grad(top,bot)});
function planar(geo,w,h){ // uv from the front, so paint runs top to bottom
 geo.computeBoundingBox();const b=geo.boundingBox,p=geo.attributes.position,uv=new Float32Array(p.count*2);
 for(let i=0;i<p.count;i++){uv[2*i]=(p.getX(i)-b.min.x)/(b.max.x-b.min.x);uv[2*i+1]=(p.getY(i)-b.min.y)/(b.max.y-b.min.y)}geo.setAttribute('uv',new T.BufferAttribute(uv,2));return geo}
function mesh(geo,m){const k=new T.Mesh(geo,m);k.castShadow=k.receiveShadow=true;return k}
function lathe(pts,seg=12){return new T.LatheGeometry(pts.map(p=>new T.Vector2(p[0],p[1])),seg)}
// the head: a low sphere, flat on top, wide and a little pointed at the cheeks
function headShape(s=1){const g=new T.SphereGeometry(1,22,16);const p=g.attributes.position;
 for(let i=0;i<p.count;i++){let x=p.getX(i),y=p.getY(i),z=p.getZ(i);
  const sq=v=>Math.sign(v)*Math.pow(Math.abs(v),.86);x=sq(x);y=sq(y);z=sq(z);
  const low=Math.max(0,-y+.1);const wide=1.02+.13*Math.exp(-Math.pow((y+.38)/.36,2));
  x*=wide;y*=y>0?.86:.8;z*=.92;if(y<-.45)x*=1-.12*(-.45-y);
  p.setXYZ(i,x*s,y*s,z*s)}
 g.computeVertexNormals();return planar(g)}
function tuft(side,m){ // pointed fur at the cheek
 const g=new T.ConeGeometry(.2,.46,5);const k=mesh(planar(g),m);k.position.set(side*1.02,-.47,.12);k.rotation.z=side*-1*(Math.PI*.68);k.scale.z=.6;return k}
function earShape(len,w,tip){ // a leaf: root narrow, widest past the middle, then a point
 const g=new T.SphereGeometry(1,10,12);const p=g.attributes.position;for(let i=0;i<p.count;i++){let x=p.getX(i),y=p.getY(i),z=p.getZ(i);const t=(y+1)/2;
  const wd=w*(.62+.55*Math.sin(Math.PI*Math.min(1,t*.95)))*(t>.82?1-(t-.82)*1.6:1);const r=Math.sqrt(Math.max(1e-6,1-y*y));const prof=Math.pow(Math.sin(Math.PI*Math.min(1,.12+t*.88)),.72);
  p.setXYZ(i,(x/r||0)*wd*prof,t*len,(z/r||0)*.13*prof+(t*t)*.05)}
 g.computeVertexNormals();return planar(g)}
function bend(g,at,ang,len){const p=g.attributes.position;for(let i=0;i<p.count;i++){let y=p.getY(i),z=p.getZ(i),x=p.getX(i);const t=Math.max(0,y-at);if(!t)continue;const R=len/ang,a=Math.min(ang,t/R),over=Math.max(0,t-len);
  const ny=at+Math.sin(a)*(R)+Math.cos(ang)*over,nx=(1-Math.cos(a))*R+Math.sin(ang)*over;const w=x;p.setXYZ(i,nx+w*Math.cos(a),ny-w*Math.sin(a),z)}g.computeVertexNormals();return g}
// ---- the face, drawn as thin ink over the head
function faceTex(k,mood,close){const c=document.createElement('canvas');c.width=c.height=1024;const g=c.getContext('2d');const W=close?1.45:1.12;g.lineCap='round';g.lineJoin='round';
 const ink=k.ink,X=512,Y=575,DX=226;const light=k.dark;
 const pen=k.pen||ink;const line=(w,...p)=>{g.lineWidth=w*W;g.strokeStyle=pen;g.beginPath();g.moveTo(p[0],p[1]);for(let i=2;i<p.length;i+=4)g.quadraticCurveTo(p[i],p[i+1],p[i+2],p[i+3]);g.stroke()};
 for(const s of[-1,1]){const x=X+s*(DX+70),y=Y+118;const b=g.createRadialGradient(x,y,4,x,y,82);b.addColorStop(0,k.blush+'cc');b.addColorStop(1,k.blush+'00');g.fillStyle=b;g.fillRect(x-90,y-90,180,180)}
 // an open eye: a heavy lid over a tall iris
 const open=(s,h,lid,o={})=>{const line=(w,...p)=>{g.lineWidth=w*W;g.strokeStyle=ink;g.beginPath();g.moveTo(p[0],p[1]);g.quadraticCurveTo(p[2],p[3],p[4],p[5]);g.stroke()};const x=X+s*DX+(o.dx||0),y=Y+(o.dy||0),w=close?100:90;h*=close?1.32:1.2;const ly=lid?y-h+2*h*lid:y-h*.8,tl=(o.tilt||0)*s;g.save();if(lid){g.beginPath();g.moveTo(x-w-30,ly-tl);g.lineTo(x+w+30,ly+tl);g.lineTo(x+w+30,y+h+30);g.lineTo(x-w-30,y+h+30);g.closePath();g.clip()}g.beginPath();g.ellipse(x,y,w,h,0,0,7);g.closePath();g.fillStyle='#fffdf8';g.fill();g.save();g.clip();
   const ig=g.createLinearGradient(0,y-h,0,y+h);ig.addColorStop(0,mix(k.eye,ink,.55));ig.addColorStop(.55,k.eye);ig.addColorStop(1,mix(k.eye,'#ffffff',.35));g.fillStyle=ig;g.beginPath();g.ellipse(x+(o.look||0),y+4,w*.74,h*.92,0,0,7);g.fill();
   g.fillStyle=ink;g.beginPath();g.ellipse(x+(o.look||0),y+2,w*.34,h*.5,0,0,7);g.fill();g.fillStyle='#fff';g.beginPath();g.ellipse(x+(o.look||0)-20,y-h*.3,15*W,17*W,0,0,7);g.fill();
   g.restore();g.restore();const tilt=tl;
   if(lid)line(19,x-w-6,ly-tilt+4,x,ly-10,x+w+6,ly+tilt+4);else line(19,x-w*.86,ly+h*.32,x,ly-h*.5,x+w*.86,ly+h*.32);
   line(12,x+s*(w-2),ly+tilt*s+4,x+s*(w+14),ly+2,x+s*(w+24),ly-12)};
 const shut=(s,up,w=96,o=0)=>{const x=X+s*DX,y=Y+18+o;line(20,x-w,y+(up?16:-12),x,y+(up?-46:36),x+w,y+(up?16:-12));};
 const brow=(s,dy,t)=>{const x=X+s*DX;line(12,x-56,Y-118+dy+s*t,x,Y-130+dy,x+56,Y-118+dy-s*t)};
 const nose=()=>{g.fillStyle=k.nose||mix(k.blush,ink,.25);g.beginPath();g.moveTo(X-20*W,Y+62);g.quadraticCurveTo(X,Y+54,X+20*W,Y+62);g.quadraticCurveTo(X+8,Y+84,X,Y+84);g.quadraticCurveTo(X-8,Y+84,X-20*W,Y+62);g.fill()};
 const mouth=(t)=>{const y=Y+90;if(t==='w'){line(11,X,y-4,X,y+4,X,y+8);line(11,X-40,y+4,X-22,y+30,X,y+8);line(11,X,y+8,X+22,y+30,X+40,y+4)}
  if(t==='flat')line(11,X-26,y+26,X,y+12,X+26,y+26);if(t==='line')line(11,X-24,y+18,X,y+20,X+24,y+16);
  if(t==='open'){g.fillStyle=ink;g.beginPath();g.moveTo(X-36,y+6);g.quadraticCurveTo(X,y+16,X+36,y+6);g.quadraticCurveTo(X+30,y+66,X,y+68);g.quadraticCurveTo(X-30,y+66,X-36,y+6);g.fill();g.fillStyle='#ff8a94';g.beginPath();g.ellipse(X,y+54,20,13,0,0,7);g.fill()}
  if(t==='o'){g.fillStyle=ink;g.beginPath();g.ellipse(X,y+26,13*W,16*W,0,0,7);g.fill()}
  if(t==='wave')line(11,X-42,y+24,X-28,y+6,X-14,y+22,X,y+38,X+14,y+22,X+28,y+6,X+42,y+24)};
 nose();
 ({calm(){open(-1,74,.44,{tilt:-6});open(1,74,.44,{tilt:-6});mouth('w')},
   blink(){shut(-1,0);shut(1,0);mouth('w')},
   happy(){shut(-1,1);shut(1,1);mouth('open')},
   work(){open(-1,74,.42,{tilt:-15});open(1,74,.42,{tilt:-15});brow(-1,22,20);brow(1,22,20);mouth('line')},
   talk(){open(-1,80,.2,{tilt:0});open(1,80,.2,{tilt:0});mouth('open')},
   sleepy(){shut(-1,0,96,14);shut(1,0,96,14);mouth('o')},
   oops(){for(const s of[-1,1]){const x=X+s*DX,y=Y+6;g.lineWidth=20*W;g.strokeStyle=pen;g.beginPath();g.moveTo(x+s*62,y-44);g.lineTo(x-s*48,y);g.lineTo(x+s*62,y+40);g.stroke()}mouth('wave')},
   curious(){open(-1,88,0,{look:8});open(1,88,0,{look:8});brow(-1,-20,-8);brow(1,-34,-8);mouth('o')}})[mood]();
 const t=new T.CanvasTexture(c);t.colorSpace=T.SRGBColorSpace;t.anisotropy=8;return t}
// ---- one bunny
export function bunny(name,mood,close){const k={...COATS[name]};k.lid=mix(k.fur[0],k.fur[1],.55);const root=new T.Group(),head=new T.Group();
 const fur=mat({map:grad(k.fur[0],k.fur[1],g=>{
   if(k.mark==='blaze'){g.fillStyle='#d9daf0';g.beginPath();g.moveTo(256,40);g.quadraticCurveTo(222,210,170,400);g.quadraticCurveTo(256,500,342,400);g.quadraticCurveTo(290,210,256,40);g.fill()}
   if(k.mark==='muzzle'){g.fillStyle='#fff1e2';g.beginPath();g.ellipse(256,400,110,90,0,0,7);g.fill()}
   if(k.mark==='patch'){g.fillStyle='#e9eef4';g.beginPath();g.ellipse(350,270,96,110,.3,0,7);g.fill()}
   if(k.mark==='tips'){g.fillStyle='#dfb98a';g.beginPath();g.moveTo(130,0);g.quadraticCurveTo(256,170,382,0);g.fill()}})});
 const plain=paint(k.fur[0],k.fur[1]);
 const hg=headShape();head.add(mesh(hg,fur));for(const s of[-1,1])head.add(tuft(s,paint(mix(k.fur[0],k.fur[1],.6),k.fur[1])));
 // the face hugs the front of the head
 const fg=headShape(1.006);{const p=fg.attributes.position,uv=fg.attributes.uv,ix=fg.index.array,keep=[];for(let i=0;i<p.count;i++)uv.setXY(i,(p.getX(i)+1.15)/2.3,(p.getY(i)+1.15)/2.3);
  for(let i=0;i<ix.length;i+=3)if((p.getZ(ix[i])+p.getZ(ix[i+1])+p.getZ(ix[i+2]))/3>.12)keep.push(ix[i],ix[i+1],ix[i+2]);fg.setIndex(keep)}
 const fm=new T.MeshStandardMaterial({map:faceTex(k,mood,close),transparent:true,roughness:.8,depthWrite:false,polygonOffset:true,polygonOffsetFactor:-2});const fmesh=new T.Mesh(fg,fm);fmesh.renderOrder=2;head.add(fmesh);
 // ears, which say the mood too
 const lean={sleepy:.62,oops:.5,work:.22,happy:.1,talk:.02,curious:-.06}[mood]||0;
 const earTop=k.mark==='tips'?'#6b4a3f':k.fur[0];
 for(const s of[-1,1]){const E=new T.Group();const lop=k.ears==='lop';let g=earShape(lop?1.75:1.45,lop?.3:.27),gi=earShape(lop?1.55:1.2,lop?.2:.165);
  if(k.ears==='lop'){for(const q of[g,gi])bend(q,.3,2.25,.62)}
  else if(k.ears==='bent'&&s>0||mood==='curious'&&s>0){for(const q of[g,gi])bend(q,.72,1.75,.3)}
  const o=mesh(planar(g),paint(earTop,mix(k.fur[0],k.fur[1],.35)));const i=mesh(planar(gi),paint(k.ear,mix(k.ear,k.fur[1],.35)));i.position.set(0,.1,.075);i.castShadow=false;
  E.add(o,i);E.scale.x=s;E.position.set(s*(k.ears==='lop'?.6:.44),k.ears==='lop'?.52:.62,k.ears==='lop'?.08:-.06);if(close)E.scale.set(s*(k.ears==='lop'?.84:1),k.ears==='lop'?.84:.86,1);E.rotation.z=-s*(k.ears==='lop'?.85-(mood==='curious'?.25:0)+lean*.3:.13+lean);E.rotation.x=-.05-lean*.25;head.add(E)}
 // ---- body
 const body=new T.Group();const legs=paint(k.fur[1],mix(k.fur[1],k.ink,.12));
 const torso=mesh(planar(lathe([[0,.72],[.2,.7],[.3,.5],[.38,.2],[.36,.02],[.2,-.06],[0,-.06]])),plain);body.add(torso);
 for(const s of[-1,1]){const l=mesh(planar(lathe([[0,.3],[.14,.28],[.15,.1],[.17,.02],[.12,0],[0,0]],9)),legs);l.position.set(s*.18,-.27,.03);l.scale.z=1.2;body.add(l)}
 const arms=[];const sleeve=(m,len=.4,r=.1)=>{for(const s of[-1,1]){const a=new T.Group();const g=mesh(planar(lathe([[0,0],[r*.8,-.01],[r,-len*.5],[r*1.25,-len],[0,-len]],9)),m);const h=mesh(new T.SphereGeometry(.105,9,7),plain);h.position.y=-len-.03;a.add(g,h);a.position.set(s*.25,.56,.04);
   const up={happy:1.6,talk:.95,oops:1.2,work:.5,curious:.4,sleepy:.2}[mood]??.36;const fw={happy:0,work:-1.05,talk:-.5,oops:-.9,sleepy:-.3,curious:-.7}[mood]??-.25;
   a.rotation.set(fw,0,s*(mood==='talk'&&s<0||mood==='curious'&&s<0?.35:up));body.add(a);arms.push(a)}};
 const c1=paint(mix(k.c1,'#ffffff',.1),mix(k.c1,'#000022',.16)),c2=paint(mix(k.c2,'#ffffff',.1),mix(k.c2,'#000022',.12)),c1d=paint(mix(k.c1,'#000022',.2),mix(k.c1,'#000022',.32));
 const cp=k.cape&&paint(mix(k.cape,'#ffffff',.1),mix(k.cape,'#000022',.2));const w=n=>k.wear.includes(n);const ring=(r,t,y,m)=>{const g=mesh(new T.TorusGeometry(r,t,7,14),m);g.rotation.x=Math.PI/2;g.position.y=y;return g};
 const btn=(x,y,z,m,r=.032)=>{const b=mesh(new T.SphereGeometry(r,8,6),m);b.position.set(x,y,z);body.add(b)};
 const shell=(pts,m,seg=12)=>body.add(mesh(planar(lathe(pts,seg)),m));
 if(w('coat')){shell([[.23,.72],[.33,.5],[.42,.22],[.48,-.08],[.43,-.1]],c2);sleeve(c2);btn(0,.34,.4,c1);btn(0,.14,.46,c1)}
 if(w('scarf')){{const q=ring(.37,.13,.5,c1);q.rotation.y=.12;body.add(q)}const t=mesh(new T.BoxGeometry(.17,.42,.06),c1d);t.position.set(.2,.24,.47);t.rotation.set(-.2,0,.12);body.add(t)}
 if(w('cape')){shell([[.24,.74],[.42,.5],[.55,.12],[.6,-.16],[.5,-.13]],cp,9);body.add(ring(.37,.06,.52,c2));btn(0,.46,.43,c2,.075);if(!['calm','blink','sleepy'].includes(mood))sleeve(cp,.28)}
 if(w('overalls')){shell([[.32,.42],[.4,.2],[.42,0],[.3,-.1]],c1);const b=mesh(new T.BoxGeometry(.36,.26,.05),c1);b.position.set(0,.47,.31);b.rotation.x=-.24;body.add(b);for(const s of[-1,1]){const p=mesh(new T.BoxGeometry(.07,.32,.04),c1d);p.position.set(s*.17,.62,.22);p.rotation.x=-.6;body.add(p);btn(s*.14,.55,.33,c2)}sleeve(plain)}
 if(w('cardigan')){shell([[.24,.7],[.34,.48],[.42,.2],[.43,.0],[.38,-.04]],c1);const v=mesh(new T.ConeGeometry(.15,.32,3),c2);v.rotation.set(-.2,Math.PI,Math.PI);v.position.set(0,.57,.26);v.scale.z=.5;body.add(v);sleeve(c1);btn(0,.3,.4,c2);btn(0,.14,.44,c2)}
 if(w('dress')){shell([[.23,.7],[.31,.46],[.5,.06],[.6,-.12],[.5,-.13]],c1,11);body.add(ring(.58,.035,-.11,c2));body.add(ring(.26,.06,.69,c2));sleeve(c1,.2,.13)}
 if(w('robe')){shell([[.24,.72],[.35,.48],[.46,.1],[.52,-.18],[.42,-.18]],c1);body.add(ring(.43,.045,.2,c2));body.add(ring(.27,.06,.69,c1d));sleeve(c1,.38,.12)}
 if(w('hoodie')){shell([[.24,.7],[.37,.48],[.45,.2],[.43,-.02],[.36,-.05]],c1);const h=ring(.38,.12,.52,c1d);h.position.z=-.06;body.add(h);sleeve(c1);const p=mesh(new T.BoxGeometry(.34,.15,.05),c1d);p.position.set(0,.13,.44);body.add(p);for(const s of[-1,1]){const l=mesh(new T.CylinderGeometry(.014,.014,.2,6),c2);l.position.set(s*.09,.36,.47);l.rotation.x=-.25;body.add(l)}}
 // ---- what the head wears
 if(w('tophat')){const H=new T.Group();H.add(mesh(planar(lathe([[0,.52],[.3,.52],[.27,.06],[.48,.03],[.48,-.02],[0,-.02]],12)),c1));H.add(ring(.28,.045,.11,c2));H.position.set(.08,.84,.18);H.rotation.set(.12,0,-.2);H.scale.setScalar(.82);head.add(H)}
 if(w('leaf')){const st=mesh(new T.CylinderGeometry(.025,.03,.22,6),paint('#6f9a3f','#4d7a30'));st.position.set(.02,.93,.1);head.add(st);for(const s of[-1,1]){const g=new T.SphereGeometry(.22,8,6);g.scale(1,.18,.55);const l=mesh(planar(g),paint('#9fd45f','#5e9c3c'));l.position.set(s*.19,1.07,.1);l.rotation.z=s*.35;head.add(l)}}
 if(w('glasses')){const m=mat({color:'#5a3a22',roughness:.5});for(const s of[-1,1]){const r=mesh(new T.TorusGeometry(.3,.034,8,22),m);r.position.set(s*.47,-.16,.93);r.rotation.y=s*.36;head.add(r);}const b=mesh(new T.CylinderGeometry(.028,.028,.38,6),m);b.rotation.z=Math.PI/2;b.position.set(0,-.1,1.03);head.add(b)}
 if(w('bow')){for(const s of[-1,1]){const g=new T.ConeGeometry(.2,.34,5);const l=mesh(planar(g),c1);l.rotation.z=s*Math.PI/2;l.position.set(.5+s*.17,.76,.42);l.scale.z=.55;head.add(l)}const n=mesh(new T.SphereGeometry(.085,8,6),c2);n.position.set(.5,.76,.46);head.add(n)}
 if(w('mushroom')){const M=new T.Group();M.add(mesh(planar(lathe([[0,.44],[.3,.38],[.54,.2],[.62,.02],[.5,-.03],[0,0]],12)),c2));const d=paint('#fff6ea','#f0e2d0');for(const[a,r,y,q]of[[.3,.38,.3,.09],[1.7,.42,.25,.075],[2.9,.4,.3,.08],[-1.1,.5,.18,.065],[1.05,.16,.42,.06]]){const s=mesh(new T.SphereGeometry(q,8,6),d);s.position.set(Math.cos(a)*r,y,Math.sin(a)*r);s.scale.y=.5;M.add(s)}M.position.set(0,.74,.12);M.rotation.x=.08;M.scale.setScalar(.92);head.add(M)}
 if(w('headset')){const m=c2;const a=mesh(new T.TorusGeometry(1.1,.06,8,20,Math.PI),m);a.scale.y=.86;a.position.set(0,.0,.1);head.add(a);for(const s of[-1,1]){const e=mesh(new T.CylinderGeometry(.27,.27,.17,12),c1);e.rotation.z=Math.PI/2;e.position.set(s*1.1,-.06,.1);head.add(e)}}
 if(w('beret')){const b=mesh(planar(lathe([[0,.2],[.3,.19],[.6,.06],[.58,-.05],[.36,-.1],[0,-.1]],12)),c1);b.position.set(-.16,.86,.16);b.rotation.set(.16,0,.24);head.add(b);const n=mesh(new T.CylinderGeometry(.025,.03,.12,6),c1d);n.position.set(-.22,1.1,.17);head.add(n);const p=mesh(new T.SphereGeometry(.06,8,6),c2);p.position.set(.2,.86,.72);head.add(p)}
 head.position.y=1.5;head.rotation.x={sleepy:.2,work:.13,oops:.08,curious:-.05,happy:-.06}[mood]??.03;head.rotation.z={sleepy:.13,curious:-.15,talk:.04,happy:.03}[mood]??0;
 body.position.y=.29;body.scale.set(1.12,1.08,1.1);root.add(body,head);return root}
// ---- the camera and the light
const R=new T.WebGLRenderer({antialias:true,alpha:true,preserveDrawingBuffer:true});R.outputColorSpace=T.SRGBColorSpace;R.shadowMap.enabled=true;R.shadowMap.type=T.PCFShadowMap;R.toneMapping=T.NoToneMapping;document.body.append(R.domElement);
window.shot=(name,mood,kind,size,o={})=>{const S=new T.Scene();const close=kind==='face';const b=bunny(name,mood,close);b.rotation.y=o.turn??(close?-.2:-.34);S.add(b);
 S.add(new T.HemisphereLight('#ffffff','#b9a9d6',2.0));const L=new T.DirectionalLight('#fff6ea',1.75);L.position.set(-2.6,4.6,4.2);L.castShadow=true;L.shadow.mapSize.set(1024,1024);L.shadow.radius=5;L.shadow.bias=-.002;L.shadow.normalBias=.03;Object.assign(L.shadow.camera,{left:-3,right:3,top:3.6,bottom:-1.5});S.add(L);
 if(!close&&o.ground!==false){const c=document.createElement('canvas');c.width=c.height=128;const g=c.getContext('2d');const q=g.createRadialGradient(64,64,10,64,64,62);q.addColorStop(0,'rgba(20,16,40,.5)');q.addColorStop(.7,'rgba(20,16,40,.36)');q.addColorStop(1,'rgba(20,16,40,0)');g.fillStyle=q;g.fillRect(0,0,128,128);const d=new T.Mesh(new T.PlaneGeometry(1.9,1.2),new T.MeshBasicMaterial({map:new T.CanvasTexture(c),transparent:true,depthWrite:false}));d.rotation.x=-Math.PI/2;d.position.y=.005;S.add(d)}
 const C=new T.PerspectiveCamera(20,1,.1,50);
 const low=COATS[name].ears==='lop';
 if(close){const y=low?1.6:2,h=low?2.92:2.78;C.position.set(0,y+.5,h/2/Math.tan(Math.PI/18));C.lookAt(0,y,0)}else{const h=3.84;C.position.set(0,2.6,h/2/Math.tan(Math.PI/18));C.lookAt(0,1.79,0)}
 R.setPixelRatio(1);R.setSize(size,size);R.setClearColor(0,0);R.render(S,C);return R.domElement.toDataURL('image/png')};
window.ready=true;
