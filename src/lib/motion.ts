/* Transiciones de pantalla «Abanico elástico + Ondas con forma heredada» (ritmo juicy Wii U).
 * Dos estilos seleccionables en Ajustes (config.motionStyle: 'cristal' = Doble onda · 'burbuja' = Cristal líquido).
 * Principios:
 *  - Todas las ondas heredan la silueta exacta (cuadrado, rectángulo 16:9, portada vertical, píldora) y el radio del elemento pulsado.
 *  - Ritmo disfrutable (~440–480 ms en entrada, vuelo legible en arco, ondas clavadas al despegue en ~240–270 ms para no quedarse flotando).
 *  - Cero parpadeo y 60/120 fps constantes: solo transform/opacity en hojas GPU, sin filter:drop-shadow ni sombras gigantes; TopBar y Hints firmes. */
import { IS_TABLET } from './backend';
import { app } from './store.svelte';

const BOUNCE = 'cubic-bezier(.32,1.32,.52,1)';
const FAN_EASE = 'cubic-bezier(.28,.76,.34,1.14)';
const GLIDE_EASE = 'cubic-bezier(.30,.72,.34,1.09)';
const OUT_EASE = 'cubic-bezier(.36,.08,.42,1)';
const SOFT = 'cubic-bezier(.28,.66,.36,1)';
const WAVE_EASE = 'cubic-bezier(.26,.62,.36,1)';

/** Lo que tarda en despejarse la pantalla vieja (acompaña el despegue de la onda con ritmo sedoso). */
export const LEAVE_MS = 280;

const reduced = () => matchMedia('(prefers-reduced-motion: reduce)').matches;
/** Las transiciones nuevas: no en la tablet (va con las suyas) ni con «reducir movimiento». */
export const motionOn = () => !IS_TABLET && !reduced();

type StyleKind = 'double' | 'liquid';
const activeStyle = (): StyleKind => (app.config.motionStyle === 'burbuja' ? 'liquid' : 'double');

type Rect = { x: number; y: number; w: number; h: number; cx: number; cy: number; radius: string };
type Unit = { e: HTMLElement; cx: number; cy: number };
type Captured = {
  rect: Rect;
  heroKey: string | null;
  colors: [string, string];
  srcClone: HTMLElement | null;
};

function stage() {
  const st = document.getElementById('stage');
  if (!st) return null;
  const sb = st.getBoundingClientRect();
  return {
    st,
    sb,
    k: sb.width / (st.offsetWidth || 1280) || 1,
    W: st.offsetWidth || 1280,
    H: st.offsetHeight || 720,
    dark: st.dataset.theme === 'dark',
  };
}

function fxBack(): HTMLElement | null { return document.getElementById('fx-back'); }
function fxFront(): HTMLElement | null { return document.getElementById('fx-front'); }
function flightLayer(): HTMLElement | null { return document.getElementById('flight-layer'); }

/** Rectángulo y border-radius de un elemento en px del escenario 1280×720. */
function rectOf(el: Element | null | undefined): Rect | null {
  const s = stage();
  if (!el || !s) return null;
  const r = el.getBoundingClientRect();
  if (!r.width || !r.height) return null;
  const cs = getComputedStyle(el);
  return {
    x: (r.left - s.sb.left) / s.k,
    y: (r.top - s.sb.top) / s.k,
    w: r.width / s.k,
    h: r.height / s.k,
    cx: ((r.left + r.right) / 2 - s.sb.left) / s.k,
    cy: ((r.top + r.bottom) / 2 - s.sb.top) / s.k,
    radius: cs.borderRadius || '22px',
  };
}

function midRect(): Rect {
  const s = stage();
  const cx = (s?.W ?? 1280) / 2;
  const cy = (s?.H ?? 720) / 2;
  return { x: cx - 70, y: cy - 70, w: 140, h: 140, cx, cy, radius: '24px' };
}

/** Lee la pareja de acento vivo (--v1/--v2 o colores propios del elemento pulsado). */
function readColors(el?: Element | null): [string, string] {
  const s = stage();
  const stageCs = s ? getComputedStyle(s.st) : null;
  const sv1 = stageCs?.getPropertyValue('--v1').trim() || '#00A0D8';
  const sv2 = stageCs?.getPropertyValue('--v2').trim() || '#3F63E0';
  if (!el) return [sv1, sv2];
  const cs = getComputedStyle(el);
  const c1 =
    cs.getPropertyValue('--pc').trim()
    || cs.getPropertyValue('--dc').trim()
    || cs.getPropertyValue('--ep1').trim()
    || cs.getPropertyValue('--p1').trim()
    || cs.getPropertyValue('--v1').trim()
    || cs.getPropertyValue('--accv').trim()
    || sv1;
  const c2 =
    cs.getPropertyValue('--ep2').trim()
    || cs.getPropertyValue('--p2').trim()
    || cs.getPropertyValue('--pg').trim()
    || cs.getPropertyValue('--v2').trim()
    || sv2;
  return [c1 || sv1, c2 || sv2];
}

/** Piezas animables de contenido: cada cristal hoja y cada bloque sin cristal dentro.
 *  Con skipChrome=true excluye .top y .hints para que el marco fijo quede sereno. */
function units(root: HTMLElement, skipEl?: Element | null, skipChrome = false): Unit[] {
  const s = stage();
  if (!s) return [];
  const all = root.querySelectorAll<HTMLElement>('*');
  const glass = new Set<Element>();
  for (const e of all) {
    if (getComputedStyle(e).backdropFilter !== 'none') glass.add(e);
  }
  const holds = new Set<Element>();
  for (const g of glass) {
    for (let p = g.parentElement; p && p !== root; p = p.parentElement) {
      if (holds.has(p)) break;
      holds.add(p);
    }
  }
  const out: Unit[] = [];
  const walk = (n: Element) => {
    for (const c of n.children) {
      if (!(c instanceof HTMLElement)) continue;
      if (c === skipEl || c.classList.contains('hero-hidden')) continue;
      if (skipChrome && (c.classList.contains('top') || c.classList.contains('hints'))) continue;
      if (holds.has(c)) {
        walk(c);
      } else {
        const r = c.getBoundingClientRect();
        if (!r.width || !r.height || r.bottom < s.sb.top || r.top > s.sb.bottom || r.right < s.sb.left || r.left > s.sb.right) continue;
        out.push({ e: c, cx: ((r.left + r.right) / 2 - s.sb.left) / s.k, cy: ((r.top + r.bottom) / 2 - s.sb.top) / s.k });
      }
    }
  };
  walk(root);
  return out;
}

function safe(fn: () => void) {
  try { fn(); } catch { /* sin animaciones web */ }
}

function wa(el: Element, kf: Keyframe[], opt: KeyframeAnimationOptions): Promise<void> {
  try {
    return el.animate(kf, opt).finished.then(() => {}, () => {});
  } catch {
    return Promise.resolve();
  }
}

function copyColorVars(src: Element, dst: HTMLElement) {
  const cs = getComputedStyle(src);
  const keys = ['--acc', '--accv', '--pc', '--pg', '--pf', '--g1', '--g2', '--f1', '--f2', '--v1', '--v2', '--p1', '--p2', '--ep1', '--ep2', '--dc', '--r', '--bw'];
  for (const k of keys) {
    const v = cs.getPropertyValue(k).trim();
    if (v) dst.style.setProperty(k, v);
  }
}

/* ---------- Efectos juicy GPU puros con la silueta exacta del objeto ---------- */

function expandFor(rect: Rect): number {
  const maxDim = Math.max(rect.w, rect.h);
  if (maxDim > 700) return 1.07; // Visor pantalla completa
  if (maxDim > 260) return 1.38; // Tarjeta grande / «Seguir jugando»
  if (maxDim < 80) return 2.05;  // Insignia pequeña de TopBar / botones
  return 1.68;                   // Teselas de Inicio, portadas, capturas 16:9
}

function makeShapeLayer(rect: Rect): HTMLDivElement {
  const el = document.createElement('div');
  el.className = 'fx-el';
  el.style.left = `${rect.x}px`;
  el.style.top = `${rect.y}px`;
  el.style.width = `${rect.w}px`;
  el.style.height = `${rect.h}px`;
  el.style.borderRadius = rect.radius;
  return el;
}

/** 4 destellos finos en las esquinas del rectángulo/cuadrado pulsado (CSS puro sin filter:drop-shadow → 0 coste GPU). */
function spawnCornerGlints(rect: Rect, c1: string, c2: string, dir: 'fwd' | 'back') {
  const front = fxFront();
  if (!front || Math.max(rect.w, rect.h) > 700) return;
  const corners = [
    { x: rect.x + 6, y: rect.y + 6, dx: -34, dy: -34, col: c1 },
    { x: rect.x + rect.w - 6, y: rect.y + 6, dx: 34, dy: -34, col: c2 },
    { x: rect.x + rect.w - 6, y: rect.y + rect.h - 6, dx: 34, dy: 34, col: c1 },
    { x: rect.x + 6, y: rect.y + rect.h - 6, dx: -34, dy: 34, col: c2 },
  ];
  for (let i = 0; i < corners.length; i++) {
    const pt = corners[i];
    const g = document.createElement('div');
    g.className = 'fx-el';
    g.style.left = `${pt.x - 6}px`;
    g.style.top = `${pt.y - 6}px`;
    g.style.width = '12px';
    g.style.height = '12px';
    g.style.borderRadius = '2px';
    g.style.background = `linear-gradient(135deg, #fff 15%, ${pt.col} 75%)`;
    front.appendChild(g);
    const kf: Keyframe[] = dir === 'fwd'
      ? [
          { transform: 'translate3d(0,0,0) rotate(45deg) scale(0.3)', opacity: 0 },
          { transform: `translate3d(${(pt.dx * 0.45).toFixed(1)}px,${(pt.dy * 0.45).toFixed(1)}px,0) rotate(90deg) scale(1.15)`, opacity: 0.92, offset: 0.35 },
          { transform: `translate3d(${pt.dx}px,${pt.dy}px,0) rotate(135deg) scale(0.15)`, opacity: 0 },
        ]
      : [
          { transform: `translate3d(${pt.dx}px,${pt.dy}px,0) rotate(135deg) scale(0.85)`, opacity: 0.78 },
          { transform: 'translate3d(0,0,0) rotate(45deg) scale(0.15)', opacity: 0 },
        ];
    void wa(g, kf, { duration: 330, delay: i * 18, easing: WAVE_EASE }).then(() => g.remove());
  }
}

/** Eco jugoso de aterrizaje con la forma exacta del destino (insignia TopBar o Visor). */
function spawnLandingEcho(rect: Rect, c1: string, c2: string) {
  const front = fxFront();
  if (!front) return;
  const el = makeShapeLayer(rect);
  const exp = Math.min(1.68, expandFor(rect) * 0.92);
  el.style.border = `3px solid ${c1}`;
  el.style.boxShadow = `0 0 16px color-mix(in srgb, ${c1} 62%, transparent), inset 0 0 12px color-mix(in srgb, ${c2} 36%, transparent)`;
  front.appendChild(el);
  void wa(el, [
    { transform: 'scale(0.94)', opacity: 0.88 },
    { transform: `scale(${exp.toFixed(3)})`, opacity: 0 },
  ], { duration: 310, easing: WAVE_EASE }).then(() => el.remove());
}

/** Ondas con la silueta exacta del objeto pulsado: sedosas y legibles, sincronizadas con la salida de 280 ms. */
function spawnShapeWaves(origin: Rect, c1: string, c2: string, dir: 'fwd' | 'back', style: StyleKind) {
  const back = fxBack();
  const front = fxFront();
  const s = stage();
  if (!back || !front || !s) return;
  const dark = s.dark;
  const baseExp = expandFor(origin);

  // Baño cromático siguiendo la silueta exacta del objeto (se apaga justo al acabar el despegue)
  const wash = makeShapeLayer(origin);
  const washExp = Math.min(2.4, baseExp * 1.32);
  wash.style.background = `linear-gradient(145deg, color-mix(in srgb, ${c1} ${dark ? 42 : 34}%, transparent), color-mix(in srgb, ${c2} ${dark ? 28 : 20}%, transparent))`;
  back.appendChild(wash);
  void wa(wash, dir === 'fwd'
    ? [{ transform: 'scale(0.94)', opacity: 0.9 }, { transform: `scale(${washExp.toFixed(3)})`, opacity: 0 }]
    : [{ transform: `scale(${washExp.toFixed(3)})`, opacity: 0.52 }, { transform: 'scale(0.94)', opacity: 0 }],
    { duration: style === 'liquid' ? 350 : 320, easing: WAVE_EASE },
  ).then(() => wash.remove());

  spawnCornerGlints(origin, c1, c2, dir);

  if (style === 'double') {
    /* ===== A · DOBLE ONDA PRISMÁTICA (silueta exacta + doble pulso sedoso) ===== */
    const specs = [
      { col: c1, glow: c2, bw: 3, delay: 0, dur: 310, exp: baseExp, op: 0.94 },
      { col: c2, glow: c1, bw: 2.2, delay: 55, dur: 325, exp: baseExp * 1.22, op: 0.72 },
    ];
    for (const sp of specs) {
      const wave = makeShapeLayer(origin);
      wave.style.border = `${sp.bw}px solid ${sp.col}`;
      wave.style.boxShadow = `0 0 18px color-mix(in srgb, ${sp.col} 62%, transparent), inset 0 0 14px color-mix(in srgb, ${sp.glow} 34%, transparent)`;
      front.appendChild(wave);
      void wa(wave, dir === 'fwd'
        ? [
            { transform: 'scale(0.97)', opacity: sp.op },
            { transform: `scale(${(1 + (sp.exp - 1) * 0.46).toFixed(3)})`, opacity: sp.op * 0.76, offset: 0.45 },
            { transform: `scale(${sp.exp.toFixed(3)})`, opacity: 0 },
          ]
        : [
            { transform: `scale(${sp.exp.toFixed(3)})`, opacity: 0 },
            { transform: `scale(${(1 + (sp.exp - 1) * 0.4).toFixed(3)})`, opacity: sp.op * 0.74, offset: 0.38 },
            { transform: 'scale(0.96)', opacity: 0 },
          ],
        { duration: sp.dur, delay: sp.delay, easing: WAVE_EASE },
      ).then(() => wave.remove());
    }
  } else {
    /* ===== B · CRISTAL LÍQUIDO (banda translúcida jugosa + filo especular con la silueta exacta) ===== */
    const band = makeShapeLayer(origin);
    const bandExp = baseExp * 1.16;
    band.style.border = `9px solid color-mix(in srgb, ${c1} ${dark ? 58 : 48}%, transparent)`;
    band.style.boxShadow = `inset 0 0 0 2px rgba(255,255,255,${dark ? 0.62 : 0.86}), 0 0 18px color-mix(in srgb, ${c2} 52%, transparent)`;
    front.appendChild(band);
    void wa(band, dir === 'fwd'
      ? [
          { transform: 'scale(0.95)', opacity: 0.94 },
          { transform: `scale(${(1 + (bandExp - 1) * 0.46).toFixed(3)})`, opacity: 0.74, offset: 0.46 },
          { transform: `scale(${bandExp.toFixed(3)})`, opacity: 0 },
        ]
      : [
          { transform: `scale(${bandExp.toFixed(3)})`, opacity: 0 },
          { transform: `scale(${(1 + (bandExp - 1) * 0.4).toFixed(3)})`, opacity: 0.7, offset: 0.38 },
          { transform: 'scale(0.95)', opacity: 0 },
        ],
      { duration: 345, easing: WAVE_EASE },
    ).then(() => band.remove());

    const edge = makeShapeLayer(origin);
    const edgeExp = baseExp * 1.3;
    edge.style.border = `2px solid color-mix(in srgb, ${c2} 72%, white)`;
    front.appendChild(edge);
    void wa(edge, dir === 'fwd'
      ? [{ transform: 'scale(0.97)', opacity: 0.72 }, { transform: `scale(${edgeExp.toFixed(3)})`, opacity: 0 }]
      : [{ transform: `scale(${edgeExp.toFixed(3)})`, opacity: 0.56 }, { transform: 'scale(0.96)', opacity: 0 }],
      { duration: 330, delay: 62, easing: WAVE_EASE },
    ).then(() => edge.remove());
  }
}

/** Destello diagonal suave de cristal (ligero, solo CSS transform/opacity). */
function addCardSheen(el: HTMLElement, c1: string, c2: string, delayMs = 20, durMs = 340) {
  const face = el.querySelector<HTMLElement>(':scope > .face');
  if (!face) return;
  const g = document.createElement('div');
  g.className = 'glint-sweep';
  g.style.setProperty('--gc', c1);
  g.style.setProperty('--gc2', c2);
  face.appendChild(g);
  void wa(g, [
    { transform: 'translateX(-125%)', opacity: 0 },
    { transform: 'translateX(10%)', opacity: 0.68, offset: 0.45 },
    { transform: 'translateX(145%)', opacity: 0 },
  ], { duration: durMs, delay: delayMs, easing: SOFT }).then(() => g.remove());
}

/** Vuelo compartido FLIP parabólico legible y disfrutable + aterrizaje elástico con eco de forma. */
function runHeroFlight(
  sr: Rect,
  dstEl: HTMLElement,
  srcClone: HTMLElement | null,
  dir: 'fwd' | 'back',
  style: StyleKind,
  c1: string,
  c2: string,
): Rect | null {
  const layer = flightLayer();
  const dr = rectOf(dstEl);
  if (!layer || !dr) return null;
  // Si origen y destino están en el mismo sitio y tamaño (p. ej. misma insignia de barra), no hacer vuelo en falso.
  if (Math.hypot(sr.cx - dr.cx, sr.cy - dr.cy) < 8 && Math.abs(sr.w - dr.w) < 8 && Math.abs(sr.h - dr.h) < 8) {
    return null;
  }

  // Si hubo una navegación muy rápida anterior, retirar cualquier clon pendiente en la capa de vuelo.
  layer.replaceChildren();

  const dstHasImg = !!dstEl.querySelector('img[src]');
  const bareViewer = dstEl.classList.contains('vframe') && !!dstEl.closest('.vw.bare');
  const useSrc = dstEl.classList.contains('vframe') && !dstHasImg && srcClone;
  const clone = (useSrc ? srcClone : dstEl.cloneNode(true)) as HTMLElement;
  clone.classList.remove('f', 'fx', 'hero-hidden', 'ret-pulse');
  if (dir === 'fwd') clone.classList.add('hero-open');
  clone.removeAttribute('id');
  clone.style.position = 'absolute';
  clone.style.left = `${dr.x}px`;
  clone.style.top = `${dr.y}px`;
  clone.style.width = `${dr.w}px`;
  clone.style.height = `${dr.h}px`;
  clone.style.right = 'auto';
  clone.style.bottom = 'auto';
  clone.style.margin = '0';
  clone.style.transformOrigin = '50% 50%';
  clone.style.willChange = 'transform';
  copyColorVars(useSrc && srcClone ? srcClone : dstEl, clone);
  if (bareViewer) {
    clone.style.setProperty('--r', '0px');
    clone.style.setProperty('--bw', '0px');
    clone.style.padding = '0';
    clone.style.background = '#000';
    clone.style.boxShadow = '0 18px 34px -10px rgba(0,0,0,.55)';
    const face = clone.querySelector<HTMLElement>(':scope > .face');
    if (face) { face.style.borderRadius = '0'; face.style.background = '#000'; }
    const img = clone.querySelector<HTMLImageElement>('img');
    if (img) img.style.objectFit = 'contain';
  } else {
    clone.style.boxShadow = `0 0 0 2px rgba(255,255,255,.9), 0 18px 34px -10px color-mix(in srgb, ${c1} 62%, rgba(0,0,0,.48))`;
  }

  layer.appendChild(clone);
  dstEl.classList.add('hero-hidden');

  const dx = sr.cx - dr.cx;
  const dy = sr.cy - dr.cy;
  const sx = sr.w / dr.w;
  const sy = sr.h / dr.h;
  const arcLift = -46;
  const rot = dx > 0 ? -7.5 : 7.5;
  const dur = dir === 'fwd' ? (style === 'liquid' ? 590 : 540) : 490;
  const ease = GLIDE_EASE;

  const kf: Keyframe[] = [
    { transform: `translate3d(${dx.toFixed(1)}px,${dy.toFixed(1)}px,0) scale(${(sx * 0.94).toFixed(3)},${(sy * 1.05).toFixed(3)}) rotate(${rot}deg)` },
    { transform: `translate3d(${(dx * 0.40).toFixed(1)}px,${(dy * 0.40 + arcLift).toFixed(1)}px,0) scale(${((sx + 1) * 0.56).toFixed(3)},${((sy + 1) * 0.52).toFixed(3)}) rotate(${(-rot * 0.3).toFixed(1)}deg)`, offset: 0.5 },
    { transform: 'translate3d(0,0,0) scale(1,1) rotate(0deg)' },
  ];

  addCardSheen(clone, c1, c2, 45, dur);
  void wa(clone, kf, { duration: dur, easing: ease, fill: 'forwards' }).then(() => {
    dstEl.classList.remove('hero-hidden');
    clone.remove();
    safe(() => dstEl.animate(
      [{ scale: '1.08 0.93', offset: 0 }, { scale: '0.975 1.025', offset: 0.54 }],
      { duration: 280, easing: BOUNCE },
    ));
    spawnLandingEcho(rectOf(dstEl) ?? dr, c1, c2);
  });
  return dr;
}

/* ---------- origen: lo pulsado en la pantalla que se deja ---------- */
let captured: Captured | null = null;
let leaveCaptured: Captured | null = null;

/** Antes de cambiar de pantalla: guarda rectángulo, forma (border-radius), clave hero y colores de lo pulsado. */
export function captureOrigin(anim: string, explicitEl?: Element | null, explicitHeroKey?: string | null) {
  if (!anim || !motionOn()) {
    captured = null;
    leaveCaptured = null;
    return;
  }
  let el: Element | null = explicitEl ?? null;
  if (!el && anim === 'back') {
    el =
      document.querySelector('#screen .vframe[data-hero]')
      ?? document.querySelector('#screen .ghead .mini[data-hero]')
      ?? document.querySelector('#screen .sec-emblem[data-hero]')
      ?? document.querySelector('#screen .fx.f');
  } else if (!el) {
    el = document.querySelector('#screen .fx.f');
  }
  const rect = rectOf(el) ?? midRect();
  const heroKey = explicitHeroKey ?? (el instanceof HTMLElement ? el.dataset.hero ?? null : null);
  const colors = readColors(el);
  let srcClone: HTMLElement | null = null;
  if (el instanceof HTMLElement) {
    srcClone = el.cloneNode(true) as HTMLElement;
    copyColorVars(el, srcClone);
  }
  captured = { rect, heroKey, colors, srcClone };
  leaveCaptured = captured;
}

/** La pantalla nueva entra: ondas con forma heredada + vuelo FLIP disfrutable + abanico elástico escalonado (marco fijo quieto). */
export function enter(root: HTMLElement, dir: 'fwd' | 'back') {
  root.dataset.mx = '';
  const style = activeStyle();
  const cap = captured;
  captured = null;

  const heroKey = cap?.heroKey ?? null;
  let dstHero: HTMLElement | null = heroKey ? root.querySelector<HTMLElement>(`[data-hero="${CSS.escape(heroKey)}"]`) : null;
  if (!dstHero && dir === 'back') {
    const focused = root.querySelector<HTMLElement>('.fx.f[data-hero]');
    if (focused && cap?.heroKey && focused.dataset.hero === cap.heroKey) dstHero = focused;
  }

  const fallbackOrigin = dir === 'fwd'
    ? (cap?.rect ?? midRect())
    : (rectOf(dstHero) ?? rectOf(root.querySelector('.fx.f')) ?? cap?.rect ?? midRect());

  const [stageC1, stageC2] = readColors(dstHero ?? root.querySelector('.fx.f'));
  const [c1, c2] = cap?.colors ?? [stageC1, stageC2];

  let heroRect: Rect | null = null;
  if (cap && dstHero) {
    heroRect = runHeroFlight(cap.rect, dstHero, cap.srcClone, dir, style, c1, c2);
  }

  const waveOrigin = dir === 'fwd' ? (cap?.rect ?? fallbackOrigin) : (heroRect ?? fallbackOrigin);
  spawnShapeWaves(waveOrigin, c1, c2, dir, style);

  // Solo el contenido hace el abanico elástico; TopBar y Hints permanecen firmes y serenos
  const list = units(root, dstHero, true);
  const withDist = list.map((u) => ({ ...u, dist: Math.hypot(u.cx - waveOrigin.cx, u.cy - waveOrigin.cy) }));
  withDist.sort((a, b) => a.dist - b.dist);

  const inRotMax = style === 'liquid' ? 8.5 : 7.5;
  const pull = style === 'liquid' ? 0.32 : 0.28;
  const durIn = style === 'liquid' ? 620 : 560;
  let sheenCount = 0;

  safe(() => {
    for (const { e, cx, cy, dist } of withDist) {
      const dx = (waveOrigin.cx - cx) * pull;
      const dy = (waveOrigin.cy - cy) * pull;
      const rot = Math.max(-inRotMax, Math.min(inRotMax, ((cx - waveOrigin.cx) / 480) * inRotMax)) * (dir === 'fwd' ? 1 : -1);
      const delay = 55 + Math.min(dist * 0.17, 185);
      const liftY = dir === 'fwd' ? 28 : -18;

      e.animate([
        { opacity: 0, translate: `${dx.toFixed(1)}px ${(dy + liftY).toFixed(1)}px`, scale: '0.78 0.90', rotate: `${rot.toFixed(1)}deg`, offset: 0 },
        { opacity: 1, translate: '0px -4px', scale: '1.04 0.97', rotate: `${(-rot * 0.22).toFixed(1)}deg`, offset: 0.66 },
      ], { duration: durIn, delay, easing: FAN_EASE, fill: 'backwards' });

      // Brillo suave de cristal solo en las 6 tarjetas más cercanas (jugoso y sin penalizar FPS)
      if (sheenCount < 6 && e.classList.contains('glass') && !e.classList.contains('banner')) {
        sheenCount++;
        addCardSheen(e, c1, c2, delay + 75, 420);
      }
    }
  });
}

/** La pantalla vieja se despide en 280 ms en abanico sedoso; el marco se apaga limpio en su sitio. */
export function leave(root: HTMLElement, dir: string) {
  const cap = leaveCaptured;
  const o = cap?.rect ?? midRect();
  const srcHero = cap?.heroKey ? root.querySelector<HTMLElement>(`[data-hero="${CSS.escape(cap.heroKey)}"]`) : null;
  if (srcHero) srcHero.style.visibility = 'hidden';

  safe(() => {
    for (const sel of ['.top', '.hints']) {
      const chrome = root.querySelector<HTMLElement>(sel);
      if (!chrome) continue;
      for (const { e } of units(chrome, srcHero)) {
        e.animate([{ opacity: 0, offset: 1 }], { duration: 140, easing: SOFT, fill: 'forwards' });
      }
    }
  });

  const list = units(root, srcHero, true);
  safe(() => {
    for (const { e, cx, cy } of list) {
      const vx = cx - o.cx;
      const vy = cy - o.cy;
      const rot = Math.max(-7, Math.min(7, (vx / 500) * 7)) * (dir === 'fwd' ? 1 : -0.8);
      const to = dir === 'fwd'
        ? { opacity: 0, translate: `${(vx * 0.24).toFixed(1)}px ${(vy * 0.24 - 16).toFixed(1)}px`, scale: '0.89', rotate: `${rot.toFixed(1)}deg` }
        : { opacity: 0, translate: `${(-vx * 0.24).toFixed(1)}px ${(-vy * 0.24).toFixed(1)}px`, scale: '0.82', rotate: `${rot.toFixed(1)}deg` };
      e.animate([{ ...to, offset: 1 }], { duration: LEAVE_MS, easing: OUT_EASE, fill: 'forwards' });
    }
  });
}

/** Cambio de pestañas (Títulos / Estadísticas): abanico lateral sedoso + barrido de acento. */
export function tabEnter(node: HTMLElement, dir = 1) {
  if (!motionOn()) return;
  const dirSign = dir >= 0 ? 1 : -1;
  const [c1, c2] = readColors();
  const front = fxFront();
  if (front) {
    const band = document.createElement('div');
    band.className = 'fx-el fx-band';
    band.style.background = `linear-gradient(${dirSign > 0 ? 105 : 255}deg, transparent 26%, color-mix(in srgb, ${c1} 26%, transparent) 48%, color-mix(in srgb, ${c2} 16%, rgba(255,255,255,.38)) 54%, transparent 74%)`;
    front.appendChild(band);
    void wa(band, [
      { transform: `translateX(${dirSign > 0 ? '-100%' : '100%'})`, opacity: 0.8 },
      { transform: `translateX(${dirSign > 0 ? '100%' : '-100%'})`, opacity: 0 },
    ], { duration: 480, easing: SOFT }).then(() => band.remove());
  }
  const s = stage();
  const W = s?.W ?? 1280;
  let sheenCount = 0;
  safe(() => {
    for (const { e, cx } of units(node)) {
      const col = dirSign > 0 ? cx / W : 1 - cx / W;
      const delay = Math.min(col * 125, 145);
      const rot = dirSign * 4.8;
      e.animate([
        { opacity: 0, translate: `${dirSign * 76}px 14px`, scale: '0.88 0.94', rotate: `${rot}deg`, offset: 0 },
        { opacity: 1, translate: '0px -3px', scale: '1.028 0.982', rotate: `${(-rot * 0.22).toFixed(1)}deg`, offset: 0.68 },
      ], { duration: 460, delay, easing: FAN_EASE, fill: 'backwards' });
      if (sheenCount < 5 && e.classList.contains('glass')) {
        sheenCount++;
        addCardSheen(e, c1, c2, delay + 65, 380);
      }
    }
  });
}

/** Menús, modales, Logros y Ajustes: onda con la forma exacta de lo enfocado + entrada elástica sedosa. */
let menuFrom: Rect | null = null;
export function menuIn(root: HTMLElement) {
  if (!motionOn()) return;
  const focused = document.querySelector('#screen .fx.f');
  const o = rectOf(focused) ?? midRect();
  menuFrom = o;
  const [c1, c2] = readColors(focused);
  spawnShapeWaves(o, c1, c2, 'fwd', activeStyle());

  const panel = root.querySelector<HTMLElement>('.modal');
  if (panel) {
    const b = rectOf(panel) ?? midRect();
    const dx = (o.cx - b.cx) * 0.30;
    const dy = (o.cy - b.cy) * 0.30;
    const rot = dx > 0 ? -4.5 : 4.5;
    safe(() => panel.animate([
      { opacity: 0, translate: `${dx.toFixed(1)}px ${dy.toFixed(1)}px`, scale: '0.78 0.90', rotate: `${rot}deg`, offset: 0 },
      { opacity: 1, translate: '0px -4px', scale: '1.036 0.974', rotate: '0deg', offset: 0.68 },
    ], { duration: 480, easing: FAN_EASE, fill: 'backwards' }));
    addCardSheen(panel, c1, c2, 75, 420);
    return;
  }

  const cols = [...root.querySelectorAll<HTMLElement>('.st-rail, .st-body, .st-prev, .ac-side, .ac-main')];
  if (cols.length) {
    safe(() => {
      cols.forEach((col, i) => {
        const delay = i * 72;
        const rot = (i - 1) * 4.5;
        col.animate([
          { opacity: 0, translate: `${(i - 1) * 30}px 36px`, scale: '0.84 0.92', rotate: `${rot}deg`, offset: 0 },
          { opacity: 1, translate: '0px -4px', scale: '1.032 0.978', rotate: '0deg', offset: 0.68 },
        ], { duration: 510, delay, easing: FAN_EASE, fill: 'backwards' });
        addCardSheen(col, c1, c2, delay + 80, 420);
      });
    });
  }
}

export function menuOut(panel: HTMLElement, ms: number) {
  if (!motionOn()) return;
  const o = menuFrom ?? midRect();
  const c = rectOf(panel) ?? midRect();
  const dx = (o.cx - c.cx) * 0.24;
  const dy = (o.cy - c.cy) * 0.24;
  safe(() => panel.animate(
    [{ opacity: 0, translate: `${dx.toFixed(1)}px ${dy.toFixed(1)}px`, scale: '0.86', offset: 1 }],
    { duration: ms, easing: SOFT, fill: 'forwards' },
  ));
}

/** El fondo se para mientras dura una transición (menos desenfoques que recalcular). */
let movingT: ReturnType<typeof setTimeout> | undefined;
export function hold(ms: number) {
  const st = document.getElementById('stage');
  if (!st) return;
  st.classList.add('moving');
  clearTimeout(movingT);
  movingT = setTimeout(() => st.classList.remove('moving'), ms);
}

/** Cancela animaciones WAAPI activas en un subárbol. */
export function cancelAnims(root: HTMLElement) {
  safe(() => {
    for (const a of root.getAnimations({ subtree: true })) a.cancel();
  });
}

/** Cierre de un panel superpuesto: cada pieza se apaga por su cuenta (nunca el contenedor con cristal). */
export function fadeOut(root: HTMLElement, ms: number, skip?: Element | null) {
  safe(() => {
    const scrim = root.querySelector<HTMLElement>('.scrim');
    if (scrim) {
      if (scrim.classList.contains('gs-scrim') || scrim.classList.contains('spage')) {
        scrim.animate([{ backgroundColor: 'rgba(0,0,0,0)', offset: 1 }], { duration: ms, easing: SOFT, fill: 'forwards' });
      } else {
        scrim.animate([{ opacity: 0, offset: 1 }], { duration: ms, easing: SOFT, fill: 'forwards' });
      }
    }
    const cols = [...root.querySelectorAll<HTMLElement>('.st-rail, .st-body, .st-prev, .ac-side, .ac-main')];
    if (cols.length) {
      cols.forEach((col, i) => {
        col.animate(
          [{ opacity: 0, translate: `${(i - 1) * 16}px 18px`, scale: '0.92', offset: 1 }],
          { duration: ms, delay: i * 18, easing: SOFT, fill: 'forwards' },
        );
      });
      for (const sel of ['.top', '.hints']) {
        const chrome = root.querySelector<HTMLElement>(sel);
        if (!chrome) continue;
        for (const { e } of units(chrome)) {
          e.animate([{ opacity: 0, offset: 1 }], { duration: Math.min(ms, 160), easing: SOFT, fill: 'forwards' });
        }
      }
      return;
    }
    for (const { e } of units(root)) {
      if (e !== skip && e !== scrim) e.animate([{ opacity: 0, offset: 1 }], { duration: ms, easing: SOFT, fill: 'forwards' });
    }
  });
}
