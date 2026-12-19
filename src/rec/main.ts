// Indicador de grabación y aviso de meta cumplida sobre el juego (ver src-tauri/src/overlay.rs).
// La app lo actualiza con `window.__rec(estado, segundos, texto)`.
// En `goal` llega `clave|dias|titular|subtitulo` (4º campo opcional) y reproduce Forja eléctrica aurora.
import { GOAL_COL, GOAL_TXT, groupOf, type GoalKey } from '../lib/readgoals';

export {};
const p = document.getElementById('p')!;
const t = document.getElementById('t')!;
const g = document.getElementById('g')!;
const gn = document.getElementById('gn') as unknown as SVGSVGElement;
const gfx = document.getElementById('gfx')!;
const gbl = document.getElementById('gbl')!;
const mmss = (s: number) => { const n = Number.isFinite(s) && s > 0 ? Math.floor(s) : 0; return `${Math.floor(n / 60)}:${String(n % 60).padStart(2, '0')}`; };

const TOTAL = 4500;
const OUT = 'cubic-bezier(.16,1,.3,1)';
const IN = 'cubic-bezier(.55,0,1,.45)';
const BACK = 'cubic-bezier(.34,1.56,.64,1)';
const SVG_NS = 'http://www.w3.org/2000/svg';

/** Parejas ordenadas del arcoíris por categoría (el color base sale de GOAL_COL). */
const AURORA: Record<GoalKey, { v2: string; alt: string; rgb: string; altRgb: string }> = {
  switch: { v2: '#FF758A', alt: '#F27A1A', rgb: '232, 56, 79', altRgb: '242, 122, 26' },
  pc:     { v2: '#FFA858', alt: '#F2B807', rgb: '242, 122, 26', altRgb: '242, 184, 7' },
  vn:     { v2: '#FFE46B', alt: '#F27A1A', rgb: '242, 184, 7', altRgb: '242, 122, 26' },
  jvn:    { v2: '#72EA80', alt: '#00A0D8', rgb: '59, 181, 74', altRgb: '0, 160, 216' },
};

function subtitle(title: string, days: number, key: GoalKey): string {
  if (title.includes('recuperado') || title.includes('recuperada')) return 'Recuperaste el día libre pendiente';
  return days > 1 ? 'Hoy ya cuenta para tu racha' : GOAL_TXT[groupOf(key)].sub1;
}

let running: Animation[] = [];

function anim(el: Element, kf: Keyframe[], opts: KeyframeAnimationOptions): Animation {
  const a = el.animate(kf, { fill: 'both', ...opts });
  running.push(a);
  return a;
}

function buildNeonPerimeter(w: number, h: number, v2: string, alt: string) {
  const rad = Math.min(18, h / 2 - 1.5);
  const pad = 1.2;
  const r = rad - pad;
  const cy = h / 2;
  const top = `M ${pad} ${cy} L ${pad} ${rad} A ${r} ${r} 0 0 1 ${rad} ${pad} L ${w - rad} ${pad} A ${r} ${r} 0 0 1 ${w - pad} ${rad} L ${w - pad} ${cy}`;
  const bot = `M ${pad} ${cy} L ${pad} ${h - rad} A ${r} ${r} 0 0 0 ${rad} ${h - pad} L ${w - rad} ${h - pad} A ${r} ${r} 0 0 0 ${w - pad} ${h - rad} L ${w - pad} ${cy}`;

  gn.setAttribute('viewBox', `0 0 ${w} ${h}`);
  gn.innerHTML = `<defs><linearGradient id="rec-ag" x1="0%" y1="0%" x2="100%" y2="0%">
    <stop offset="0%" stop-color="${v2}"/>
    <stop offset="52%" stop-color="#ffffff"/>
    <stop offset="100%" stop-color="${alt}"/>
  </linearGradient></defs>`;

  const mk = (cls: string, d: string, dash: string, off: string, stroke?: string) => {
    const el = document.createElementNS(SVG_NS, 'path');
    el.setAttribute('class', cls);
    el.setAttribute('pathLength', '100');
    el.setAttribute('d', d);
    el.setAttribute('stroke-dasharray', dash);
    el.setAttribute('stroke-dashoffset', off);
    if (stroke) el.setAttribute('stroke', stroke);
    gn.appendChild(el);
    return el;
  };
  return {
    traces: [
      mk('glow', top, '100', '100', 'url(#rec-ag)'),
      mk('glow', bot, '100', '100', 'url(#rec-ag)'),
      mk('core', top, '100', '100', 'url(#rec-ag)'),
      mk('core', bot, '100', '100', 'url(#rec-ag)'),
    ],
    comets: [
      mk('comet', top, '18 120', '18'),
      mk('comet', bot, '18 120', '18'),
    ],
  };
}

function spawnStar(x: number, y: number, color: string, size: number, delay: number) {
  const el = document.createElement('div');
  el.innerHTML = `<svg viewBox="0 0 24 24" width="${size}" height="${size}"><path fill="${color}" d="M12 0L14.4 9.6L24 12L14.4 14.4L12 24L9.6 14.4L0 12L9.6 9.6Z"/></svg>`;
  Object.assign(el.style, { left: `${x - size / 2}px`, top: `${y - size / 2}px`, filter: `drop-shadow(0 0 8px ${color})` });
  gfx.appendChild(el);
  anim(el, [
    { transform: 'scale(0) rotate(-30deg)', opacity: 0 },
    { transform: 'scale(1.2) rotate(15deg)', opacity: 1, offset: 0.34 },
    { transform: 'scale(.16) rotate(80deg)', opacity: 0 },
  ], { duration: 460, delay, easing: OUT });
}

function spawnInwardSparks(x: number, y: number, colors: string[], count: number, delay: number) {
  for (let i = 0; i < count; i++) {
    const a = (118 + (124 * (i + 0.5)) / count + (Math.random() - 0.5) * 14) * (Math.PI / 180);
    const dist = 24 + Math.random() * 54;
    const dx = Math.cos(a) * dist;
    const dy = Math.sin(a) * dist;
    const sz = 3 + Math.random() * 3.2;
    const col = colors[i % colors.length];
    const el = document.createElement('i');
    Object.assign(el.style, {
      left: `${x - sz * 1.2}px`, top: `${y - 1.2}px`, width: `${sz * 2.4}px`, height: `${Math.max(2, sz * 0.38)}px`,
      borderRadius: '2px', background: col, boxShadow: `0 0 8px ${col}`,
    });
    gfx.appendChild(el);
    const rot = `${Math.round((a * 180) / Math.PI)}deg`;
    anim(el, [
      { transform: `translate(0,0) scale(.2) rotate(${rot})`, opacity: 0 },
      { transform: `translate(${(dx * 0.45).toFixed(1)}px,${(dy * 0.45).toFixed(1)}px) scale(1.1) rotate(${rot})`, opacity: 1, offset: 0.24 },
      { transform: `translate(${dx.toFixed(1)}px,${(dy + 6).toFixed(1)}px) scale(.2) rotate(${rot})`, opacity: 0 },
    ], { duration: 520 + Math.random() * 200, delay: delay + Math.random() * 55, easing: OUT });
  }
}

function spawnEmbers(w: number, h: number, colors: string[], count: number, delay: number) {
  for (let i = 0; i < count; i++) {
    const sz = 2.4 + Math.random() * 3.2;
    const col = colors[i % colors.length];
    const ox = 16 + Math.random() * Math.max(40, w - 32);
    const oy = h - 4 - Math.random() * 10;
    const drift = (Math.random() - 0.5) * 26;
    const rise = 24 + Math.random() * Math.max(18, h - 26);
    const el = document.createElement('i');
    Object.assign(el.style, {
      left: `${ox}px`, top: `${oy}px`, width: `${sz}px`, height: `${sz}px`,
      borderRadius: '50%', background: col, boxShadow: `0 0 8px ${col}`,
    });
    gfx.appendChild(el);
    anim(el, [
      { transform: 'translate(0,0) scale(.35)', opacity: 0 },
      { transform: `translate(${(drift * 0.48).toFixed(1)}px,${(-rise * 0.45).toFixed(1)}px) scale(1.05)`, opacity: 1, offset: 0.3 },
      { transform: `translate(${drift.toFixed(1)}px,${(-rise).toFixed(1)}px) scale(.18)`, opacity: 0 },
    ], { duration: 760 + Math.random() * 520, delay: delay + Math.random() * 1700, easing: 'ease-out' });
  }
}

function clearRunning() {
  running.forEach((a) => { try { a.cancel(); } catch { /* noop */ } });
  running = [];
  gfx.innerHTML = '';
}

function playGoal(raw: string) {
  const parts = raw.split('|');
  const rawKey = parts[0] ?? '';
  const key: GoalKey = rawKey in GOAL_COL ? (rawKey as GoalKey) : 'vn';
  const days = Math.max(1, Number(parts[1]) || 1);
  const title = parts[2] ?? '';
  const customSub = parts.slice(3).join('|').trim();
  const base = GOAL_COL[key];
  const aur = AURORA[key];

  g.style.setProperty('--v', base.c);
  g.style.setProperty('--v2', aur.v2);
  g.style.setProperty('--alt', aur.alt);
  g.style.setProperty('--rgb', aur.rgb);
  g.style.setProperty('--alt-rgb', aur.altRgb);

  document.getElementById('gt')!.textContent = title;
  document.getElementById('gs')!.textContent = customSub || subtitle(title, days, key);
  document.getElementById('go')!.textContent = String(Math.max(0, days - 1));
  document.getElementById('gv')!.textContent = String(days);
  document.getElementById('gd')!.textContent = days === 1 ? 'día' : 'días';

  clearRunning();
  const w = g.clientWidth || 380;
  const h = g.clientHeight || 64;
  const { traces, comets } = buildNeonPerimeter(w, h, aur.v2, aur.alt);
  const q = (s: string) => g.querySelector(s)!;
  const colors = ['#fff', aur.v2, aur.alt];

  // Entrada y salida arriba a la derecha (TOTAL = 4500 ms)
  anim(g, [{ opacity: 0, transform: 'translateY(-8px) scale(.94)' }, { opacity: 1, transform: 'translateY(0) scale(1)' }], { duration: 280, easing: OUT });
  anim(g, [{ opacity: 1, transform: 'translateY(0) scale(1)' }, { opacity: 0, transform: 'translateY(-8px) scale(.94)' }], { duration: 380, delay: TOTAL - 400, easing: IN, fill: 'forwards' });

  // Perímetro neón degradado + cometas
  traces.forEach((el) => anim(el, [{ strokeDashoffset: 100 }, { strokeDashoffset: 0 }], { duration: 540, delay: 80, easing: 'cubic-bezier(.4,0,.2,1)' }));
  comets.forEach((el) => anim(el, [{ strokeDashoffset: 18 }, { strokeDashoffset: -102 }], { duration: 500, delay: 110, easing: 'cubic-bezier(.4,0,.2,1)' }));

  // Insignia, llama y textos
  anim(q('.badge'), [{ transform: 'scale(.35)' }, { transform: 'scale(1.16)', offset: 0.56 }, { transform: 'scale(1)' }], { duration: 420, delay: 110, easing: BACK });
  anim(q('.flame'), [{ transform: 'scale(1,1)' }, { transform: 'scale(1.16,.86) rotate(-2deg)' }, { transform: 'scale(.91,1.16) rotate(2deg)' }, { transform: 'scale(1,1)' }], { duration: 460, delay: 780, iterations: 5, easing: 'ease-in-out' });
  anim(q('.txt b'), [{ opacity: 0, transform: 'translateY(6px)' }, { opacity: 1, transform: 'translateY(0)' }], { duration: 320, delay: 180, easing: OUT });
  anim(q('.txt span'), [{ opacity: 0, transform: 'translateY(6px)' }, { opacity: 1, transform: 'translateY(0)' }], { duration: 320, delay: 250, easing: OUT });

  // Cortinas aurora
  const aurora = q('.aurora');
  anim(aurora, [{ opacity: 0.2 }, { opacity: 0.78 }], { duration: 520, delay: 560, easing: OUT });
  anim(aurora, [{ transform: 'translate(-16px,5px) scale(1)' }, { transform: 'translate(16px,-5px) scale(1.08)' }], { duration: 2200, iterations: 2, direction: 'alternate', easing: 'ease-in-out' });

  // Choque derecho (595 ms): ola aurora de rebote + evaporación del número + resplandor suave
  anim(q('.wave'), [
    { transform: `translateX(${w + 20}px) skewX(18deg)`, opacity: 0 },
    { opacity: 1, offset: 0.22 },
    { transform: `translateX(${-w * 0.48 - 30}px) skewX(18deg)`, opacity: 0 },
  ], { duration: 540, delay: 590, easing: OUT });

  anim(q('.old'), [
    { opacity: 1, transform: 'translateY(0) scale(1)', filter: 'blur(0)' },
    { opacity: 1, transform: 'translateY(0) scale(1)', offset: 0.56 },
    { opacity: 0, transform: 'translateY(-22px) scale(1.3)', filter: 'blur(4px)' },
  ], { duration: 740, delay: 120, easing: IN });
  anim(q('.new'), [
    { opacity: 0, transform: 'translateY(20px) scale(.5)', filter: 'brightness(3)' },
    { opacity: 1, transform: 'translateY(-3px) scale(1.2)', filter: 'brightness(1.55)', offset: 0.54 },
    { opacity: 1, transform: 'translateY(0) scale(1)', filter: 'brightness(1)' },
  ], { duration: 480, delay: 610, easing: BACK });

  anim(gbl, [
    { opacity: 0, transform: 'scale(.45)' },
    { opacity: 0.95, transform: 'scale(1.18)', offset: 0.35 },
    { opacity: 0.28, transform: 'scale(.95)' },
  ], { duration: 760, delay: 610, easing: OUT });

  anim(q('.badge'), [{ transform: 'scale(1)' }, { transform: 'scale(1.12)', offset: 0.45 }, { transform: 'scale(1)' }], { duration: 340, delay: 930, easing: OUT, fill: 'none' });

  spawnStar(w - 10, h / 2, '#fff', 36, 595);
  spawnInwardSparks(w - 6, h / 2, colors, 14, 595);
  spawnEmbers(w, h, colors, 24, 620);
}

function set(state: string, secs: number, text = '') {
  if (state === 'goal') {
    p.className = 'pill goal';
    g.classList.add('on');
    playGoal(text);
    return;
  }
  clearRunning();
  g.classList.remove('on');
  p.className = `pill ${state}`;
  t.textContent = state === 'recording' ? `REC ${mmss(secs)}` : state === 'done' ? `✓ ${secs} s` : state === 'audio' ? `Audio: ${text}` : 'Sin audio';
}

(window as unknown as { __rec: typeof set }).__rec = set;
const q = new URLSearchParams(location.search);
set(q.get('s') ?? 'recording', Number(q.get('t') ?? 0), q.get('x') ?? '');
