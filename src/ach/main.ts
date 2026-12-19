// Aviso de logro conseguido sobre el juego (ver src-tauri/src/achpop.rs). La app lo cambia con `window.__ach(datos)`;
// la primera vez los datos van en el fragmento de la URL (JSON en base64).
// Descongelado por plasma: el perímetro neón cierra a la derecha, devuelve una ola aurora y, al cruzar el icono
// rectángulo congelado, lo revela a todo color con costura luminosa y onda rectangular.
export {};
interface Data {
  name: string;
  desc: string;
  icon: string | null;
  /** 0 Común, 1 Poco común, 2 Raro, 3 Ultra raro, 4 Legendario (5 Platino opcional). */
  tier: number;
  /** % de jugadores que lo tienen; null si no hay datos de rareza. */
  pct: number | null;
}

interface RarDef {
  label: string;
  v: string;
  v2: string;
  alt: string;
  rgb: string;
  altRgb: string;
  embers: number;
  burst: number;
  waveOp: number;
  comet: boolean;
  wave2: boolean;
}

const TOTAL = 5000;
const OUT = 'cubic-bezier(.16,1,.3,1)';
const IN = 'cubic-bezier(.55,0,1,.45)';
const BACK = 'cubic-bezier(.34,1.56,.64,1)';
const SVG_NS = 'http://www.w3.org/2000/svg';

/** Parejas ordenadas del arcoíris por rareza e intensidad escalada. */
const RAR: RarDef[] = [
  { label: 'Común',      v: '#00A0D8', v2: '#6BE0FF', alt: '#3F63E0', rgb: '0, 160, 216',  altRgb: '63, 99, 224',  embers: 8,  burst: 8,  waveOp: 0.72, comet: false, wave2: false },
  { label: 'Poco común', v: '#3BB54A', v2: '#7BF089', alt: '#00A0D8', rgb: '59, 181, 74',  altRgb: '0, 160, 216',  embers: 12, burst: 10, waveOp: 0.82, comet: false, wave2: false },
  { label: 'Raro',       v: '#F27A1A', v2: '#FFB366', alt: '#F2B807', rgb: '242, 122, 26', altRgb: '242, 184, 7',  embers: 16, burst: 13, waveOp: 0.90, comet: true,  wave2: false },
  { label: 'Ultra raro', v: '#E8384F', v2: '#FF788B', alt: '#F27A1A', rgb: '232, 56, 79',  altRgb: '242, 122, 26', embers: 22, burst: 16, waveOp: 0.96, comet: true,  wave2: true },
  { label: 'Legendario', v: '#9A4BD8', v2: '#D194FF', alt: '#E8384F', rgb: '154, 75, 216', altRgb: '232, 56, 79',  embers: 28, burst: 20, waveOp: 1.00, comet: true,  wave2: true },
  { label: 'Platino',    v: '#38C6FF', v2: '#B8ECFF', alt: '#9A4BD8', rgb: '56, 198, 255', altRgb: '154, 75, 216', embers: 30, burst: 22, waveOp: 1.00, comet: true,  wave2: true },
];

const FALLBACK = 'data:image/svg+xml;utf8,' + encodeURIComponent(
  '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><defs><radialGradient id="b" cx="35%" cy="30%" r="75%"><stop offset="0%" stop-color="#607090"/><stop offset="100%" stop-color="#23293a"/></radialGradient></defs><rect width="64" height="64" fill="url(#b)"/><path d="M32 14l4.5 12.5L49 31l-12.5 4.5L32 48l-4.5-12.5L15 31l12.5-4.5z" fill="#fff"/></svg>',
);

const $ = (id: string) => document.getElementById(id)!;
const card = $('c');
const an = $('an') as unknown as SVGSVGElement;
const afx = $('afx');
const pctFmt = (p: number) => p.toLocaleString('es-ES', { maximumFractionDigits: 1 }) + ' %';

let running: Animation[] = [];

function anim(el: Element, kf: Keyframe[], opts: KeyframeAnimationOptions): Animation {
  const a = el.animate(kf, { fill: 'both', ...opts });
  running.push(a);
  return a;
}

function buildNeonPerimeter(w: number, h: number, r: RarDef) {
  const rad = Math.min(20, h / 2 - 1.5);
  const pad = 1.2;
  const rr = rad - pad;
  const cy = h / 2;
  const top = `M ${pad} ${cy} L ${pad} ${rad} A ${rr} ${rr} 0 0 1 ${rad} ${pad} L ${w - rad} ${pad} A ${rr} ${rr} 0 0 1 ${w - pad} ${rad} L ${w - pad} ${cy}`;
  const bot = `M ${pad} ${cy} L ${pad} ${h - rad} A ${rr} ${rr} 0 0 0 ${rad} ${h - pad} L ${w - rad} ${h - pad} A ${rr} ${rr} 0 0 0 ${w - pad} ${h - rad} L ${w - pad} ${cy}`;

  an.setAttribute('viewBox', `0 0 ${w} ${h}`);
  an.innerHTML = `<defs><linearGradient id="ach-ag" x1="0%" y1="0%" x2="100%" y2="0%">
    <stop offset="0%" stop-color="${r.v2}"/>
    <stop offset="50%" stop-color="#ffffff"/>
    <stop offset="100%" stop-color="${r.alt}"/>
  </linearGradient></defs>`;

  const mk = (cls: string, d: string, dash: string, off: string, stroke?: string) => {
    const el = document.createElementNS(SVG_NS, 'path');
    el.setAttribute('class', cls);
    el.setAttribute('pathLength', '100');
    el.setAttribute('d', d);
    el.setAttribute('stroke-dasharray', dash);
    el.setAttribute('stroke-dashoffset', off);
    if (stroke) el.setAttribute('stroke', stroke);
    an.appendChild(el);
    return el;
  };
  return {
    traces: [
      mk('glow', top, '100', '100', 'url(#ach-ag)'),
      mk('glow', bot, '100', '100', 'url(#ach-ag)'),
      mk('core', top, '100', '100', 'url(#ach-ag)'),
      mk('core', bot, '100', '100', 'url(#ach-ag)'),
    ],
    comets: r.comet
      ? [mk('comet', top, '20 120', '20'), mk('comet', bot, '20 120', '20')]
      : [],
  };
}

function spawnStar(x: number, y: number, color: string, size: number, delay: number) {
  const el = document.createElement('div');
  el.innerHTML = `<svg viewBox="0 0 24 24" width="${size}" height="${size}"><path fill="${color}" d="M12 0L14.4 9.6L24 12L14.4 14.4L12 24L9.6 14.4L0 12L9.6 9.6Z"/></svg>`;
  Object.assign(el.style, { left: `${x - size / 2}px`, top: `${y - size / 2}px`, filter: `drop-shadow(0 0 8px ${color})` });
  afx.appendChild(el);
  anim(el, [
    { transform: 'scale(0) rotate(-30deg)', opacity: 0 },
    { transform: 'scale(1.2) rotate(15deg)', opacity: 1, offset: 0.34 },
    { transform: 'scale(.16) rotate(80deg)', opacity: 0 },
  ], { duration: 480, delay, easing: OUT });
}

function spawnRectWave(x: number, y: number, sz: number, color: string, delay: number) {
  const el = document.createElement('i');
  Object.assign(el.style, {
    left: `${x}px`, top: `${y}px`, width: `${sz}px`, height: `${sz}px`,
    borderRadius: '14px', border: `2px solid ${color}`, boxShadow: `0 0 14px ${color}`,
  });
  afx.appendChild(el);
  anim(el, [
    { transform: 'scale(.96)', opacity: 0.9 },
    { transform: 'scale(1.48)', opacity: 0 },
  ], { duration: 540, delay, easing: OUT });
}

function spawnSparks(x: number, y: number, colors: string[], count: number, delay: number, degFrom: number, degTo: number) {
  for (let i = 0; i < count; i++) {
    const a = (degFrom + ((degTo - degFrom) * (i + 0.5)) / count + (Math.random() - 0.5) * 14) * (Math.PI / 180);
    const dist = 22 + Math.random() * 54;
    const dx = Math.cos(a) * dist;
    const dy = Math.sin(a) * dist;
    const sz = 3 + Math.random() * 3.2;
    const col = colors[i % colors.length];
    const el = document.createElement('i');
    Object.assign(el.style, {
      left: `${x - sz * 1.2}px`, top: `${y - 1.2}px`, width: `${sz * 2.4}px`, height: `${Math.max(2, sz * 0.38)}px`,
      borderRadius: '2px', background: col, boxShadow: `0 0 8px ${col}`,
    });
    afx.appendChild(el);
    const rot = `${Math.round((a * 180) / Math.PI)}deg`;
    anim(el, [
      { transform: `translate(0,0) scale(.2) rotate(${rot})`, opacity: 0 },
      { transform: `translate(${(dx * 0.45).toFixed(1)}px,${(dy * 0.45).toFixed(1)}px) scale(1.1) rotate(${rot})`, opacity: 1, offset: 0.24 },
      { transform: `translate(${dx.toFixed(1)}px,${(dy + 6).toFixed(1)}px) scale(.2) rotate(${rot})`, opacity: 0 },
    ], { duration: 520 + Math.random() * 200, delay: delay + Math.random() * 55, easing: OUT });
  }
}

function spawnEmbers(w: number, h: number, colors: string[], count: number, delay: number, span = 1800) {
  for (let i = 0; i < count; i++) {
    const sz = 2.4 + Math.random() * 3.4;
    const col = colors[i % colors.length];
    const ox = 16 + Math.random() * Math.max(40, w - 32);
    const oy = h - 5 - Math.random() * 12;
    const drift = (Math.random() - 0.5) * 28;
    const rise = 28 + Math.random() * Math.max(22, h - 30);
    const el = document.createElement('i');
    Object.assign(el.style, {
      left: `${ox}px`, top: `${oy}px`, width: `${sz}px`, height: `${sz}px`,
      borderRadius: '50%', background: col, boxShadow: `0 0 8px ${col}`,
    });
    afx.appendChild(el);
    anim(el, [
      { transform: 'translate(0,0) scale(.35)', opacity: 0 },
      { transform: `translate(${(drift * 0.48).toFixed(1)}px,${(-rise * 0.45).toFixed(1)}px) scale(1.05)`, opacity: 1, offset: 0.3 },
      { transform: `translate(${drift.toFixed(1)}px,${(-rise).toFixed(1)}px) scale(.18)`, opacity: 0 },
    ], { duration: 780 + Math.random() * 540, delay: delay + Math.random() * span, easing: 'ease-out' });
  }
}

function set(d: Data) {
  const tier = Number.isFinite(d.tier) ? Math.min(Math.max(Math.trunc(d.tier), 0), RAR.length - 1) : 0;
  const r = RAR[tier];
  card.style.setProperty('--v', r.v);
  card.style.setProperty('--v2', r.v2);
  card.style.setProperty('--alt', r.alt);
  card.style.setProperty('--rgb', r.rgb);
  card.style.setProperty('--alt-rgb', r.altRgb);

  $('tg').textContent = r.label;
  $('nm').textContent = d.name;
  $('ds').textContent = d.desc;
  const icon = d.icon || FALLBACK;
  ($('i0') as HTMLImageElement).src = icon;
  ($('i1') as HTMLImageElement).src = icon;

  const meta = $('meta');
  meta.innerHTML = '';
  if (typeof d.pct === 'number' && Number.isFinite(d.pct)) {
    const fill = Math.max(6, Math.min(100, d.pct));
    const meter = document.createElement('span');
    meter.className = 'meter';
    const bar = document.createElement('i');
    bar.style.width = `${fill.toFixed(0)}%`;
    meter.appendChild(bar);
    meta.appendChild(meter);
    meta.appendChild(document.createTextNode(`${pctFmt(d.pct)} de jugadores`));
  }

  running.forEach((a) => { try { a.cancel(); } catch { /* noop */ } });
  running = [];
  afx.innerHTML = '';

  const w = card.clientWidth || 410;
  const h = card.clientHeight || 90;
  const { traces, comets } = buildNeonPerimeter(w, h, r);
  const q = (s: string) => card.querySelector(s)!;
  const colors = ['#fff', r.v2, r.alt];

  // Entrada y salida desde ARRIBA a la derecha (TOTAL = 5000 ms)
  anim(card, [{ opacity: 0, transform: 'translateY(-10px) scale(.95)' }, { opacity: 1, transform: 'translateY(0) scale(1)' }], { duration: 300, easing: OUT });
  anim(card, [{ opacity: 1, transform: 'translateY(0) scale(1)' }, { opacity: 0, transform: 'translateY(-10px) scale(.95)' }], { duration: 380, delay: TOTAL - 400, easing: IN, fill: 'forwards' });

  // Perímetro neón degradado + cometas
  traces.forEach((el) => anim(el, [{ strokeDashoffset: 100 }, { strokeDashoffset: 0 }], { duration: 540, delay: 80, easing: 'cubic-bezier(.4,0,.2,1)' }));
  comets.forEach((el) => anim(el, [{ strokeDashoffset: 20 }, { strokeDashoffset: -102 }], { duration: 500, delay: 130, easing: 'cubic-bezier(.4,0,.2,1)' }));

  // Textos escalonados y barra de %
  ['.top', '.nm', '.ds', '.meta'].forEach((sel, i) => {
    const el = card.querySelector(sel);
    if (!el || el.textContent === '') return;
    anim(el, [{ opacity: 0, transform: 'translateY(6px)' }, { opacity: 1, transform: 'translateY(0)' }], { duration: 320, delay: 180 + i * 70, easing: OUT });
  });
  const meter = card.querySelector('.meter i');
  if (meter) anim(meter, [{ transform: 'scaleX(0)' }, { transform: 'scaleX(1)' }], { duration: 600, delay: 640, easing: OUT });

  // Cortinas aurora
  const aurora = q('.aurora');
  anim(aurora, [{ opacity: 0.2 }, { opacity: 0.74 }], { duration: 540, delay: 560, easing: OUT });
  anim(aurora, [{ transform: 'translate(-18px,6px) scale(1)' }, { transform: 'translate(18px,-6px) scale(1.08)' }], { duration: 2400, iterations: 2, direction: 'alternate', easing: 'ease-in-out' });

  // Ola aurora de vuelta sincronizada al píxel con el icono rectángulo
  const waveT0 = 600;
  const waveDur = 580;
  const waveW = 176;
  const startX = w + 10;
  const endX = -waveW - 10;
  anim(q('.wave'), [
    { transform: `translateX(${startX}px) skewX(18deg)`, opacity: 0 },
    { opacity: r.waveOp, offset: 0.16 },
    { opacity: r.waveOp, offset: 0.84 },
    { transform: `translateX(${endX}px) skewX(18deg)`, opacity: 0 },
  ], { duration: waveDur, delay: waveT0, easing: 'linear' });

  const th = $('th');
  const iconLeft = th.offsetLeft || 13;
  const iconSize = th.offsetWidth || 58;
  const iconRight = iconLeft + iconSize;
  const totalTravel = startX - endX;
  const waveCenterStart = startX + waveW / 2;
  const tHitRight = waveT0 + waveDur * ((waveCenterStart - iconRight) / totalTravel);
  const tHitLeft = waveT0 + waveDur * ((waveCenterStart - iconLeft) / totalTravel);
  const thawDur = Math.max(150, tHitLeft - tHitRight + 65);
  const thawStart = Math.max(waveT0 + 180, tHitRight - 25);

  // Descongelado por plasma en el icono rectángulo
  anim(q('.thumb img.col'), [{ clipPath: 'inset(0 0 0 100%)' }, { clipPath: 'inset(0 0 0 0%)' }], { duration: thawDur, delay: thawStart, easing: 'linear' });
  anim(q('.thumb .seam'), [
    { transform: `translateX(${iconSize + 4}px) skewX(14deg)`, opacity: 0 },
    { opacity: 1, offset: 0.2 },
    { opacity: 1, offset: 0.8 },
    { transform: 'translateX(-16px) skewX(14deg)', opacity: 0 },
  ], { duration: thawDur + 40, delay: thawStart - 15, easing: 'linear' });
  anim(q('.thumb .frost'), [{ opacity: 1 }, { opacity: 0 }], { duration: thawDur, delay: thawStart, easing: 'ease-out' });
  anim(q('.thumb .rim'), [{ opacity: 0 }, { opacity: 1 }], { duration: 240, delay: thawStart + thawDur * 0.45, easing: OUT });
  anim(th, [
    { transform: 'scale(1)' },
    { transform: 'scale(1.12)', offset: 0.42 },
    { transform: 'scale(1)' },
  ], { duration: 420, delay: thawStart + thawDur * 0.55, easing: BACK });

  // Choque derecho + destello del descongelado + brasas
  spawnStar(w - 10, h / 2, '#fff', 32 + tier * 3, waveT0);
  spawnSparks(w - 6, h / 2, colors, r.burst, waveT0, 118, 242);

  const thawPop = thawStart + thawDur * 0.65;
  spawnRectWave(iconLeft, (h - iconSize) / 2, iconSize, r.v2, thawPop);
  spawnStar(iconLeft + iconSize - 2, (h - iconSize) / 2 + 2, '#fff', 26 + tier * 2, thawPop + 20);
  spawnSparks(iconLeft + iconSize / 2, h / 2, colors, Math.max(6, Math.round(r.burst * 0.65)), thawPop, -65, 65);
  spawnEmbers(w, h, colors, r.embers, waveT0 + 40, 1800);

  // Segunda oleada en Ultra raro, Legendario y Platino
  if (r.wave2) {
    anim(q('.wave2'), [
      { transform: `translateX(${startX}px) skewX(18deg)`, opacity: 0 },
      { opacity: 0.78, offset: 0.2 },
      { transform: `translateX(${endX}px) skewX(18deg)`, opacity: 0 },
    ], { duration: 560, delay: 2350, easing: OUT });
    spawnStar(iconLeft + iconSize - 2, (h - iconSize) / 2 + 2, '#fff', 28, 2650);
    spawnEmbers(w, h, colors, 12, 2380, 1200);
  }
}

(window as unknown as { __ach: typeof set }).__ach = set;
const first = location.hash.slice(1);
if (first) {
  try {
    const bytes = Uint8Array.from(atob(decodeURIComponent(first)), (c) => c.charCodeAt(0));
    set(JSON.parse(new TextDecoder().decode(bytes)));
  } catch (e) {
    console.error(e);
  }
}
