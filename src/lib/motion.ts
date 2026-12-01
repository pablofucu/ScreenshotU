/* Movimiento de la interfaz: «Cristal elástico» (por defecto) o «Burbuja» (Ajustes › Apariencia).
 * Maquetas: docs/maquetas/animaciones-nuevas/1-cristal.html y 4-burbuja.html. Plan: docs/planes/animaciones-nuevas.md.
 * Al abrir, un «fantasma» del color de lo pulsado crece desde ello hasta cubrir la pantalla (panel de cristal o burbuja)
 * y los elementos nuevos aparecen encima; al volver, el fantasma se encoge hasta la casilla de la que salió. */
import { app } from './store.svelte';
import { IS_TABLET } from './backend';

export type MotionStyle = 'cristal' | 'burbuja';

const D3 = 300;
const ES = 'cubic-bezier(.2,.8,.3,1)';
const EB = 'cubic-bezier(.34,1.32,.64,1)';

const reduced = () => matchMedia('(prefers-reduced-motion: reduce)').matches;
/** Las transiciones nuevas: no en la tablet (va con las suyas) ni con «reducir movimiento». */
export const motionOn = () => !IS_TABLET && !reduced();
export const motionStyle = (): MotionStyle => (app.config.motionStyle === 'burbuja' ? 'burbuja' : 'cristal');
export const bubbly = () => motionOn() && motionStyle() === 'burbuja';

type Box = { x: number; y: number; w: number; h: number; r: number; c1: string; c2: string };

function stage() {
  const st = document.getElementById('stage');
  if (!st) return null;
  const sb = st.getBoundingClientRect();
  const W = st.offsetWidth || 1280, H = st.offsetHeight || 720;
  return { st, sb, W, H, k: sb.width / W || 1 };
}

/** Rectángulo (en px del escenario de 1280×720), radio y colores de un elemento. */
function boxOf(el: Element | null | undefined): Box | null {
  const s = stage();
  if (!el || !s) return null;
  const r = el.getBoundingClientRect();
  if (!r.width || !r.height) return null;
  const cs = getComputedStyle(el);
  const c1 = cs.getPropertyValue('--f1').trim() || cs.getPropertyValue('--acc').trim() || '#5aa9ff';
  const c2 = cs.getPropertyValue('--f2').trim() || c1;
  return { x: (r.left - s.sb.left) / s.k, y: (r.top - s.sb.top) / s.k, w: r.width / s.k, h: r.height / s.k, r: parseFloat(cs.borderTopLeftRadius) || 24, c1, c2 };
}

function centerBox(W: number, H: number): Box {
  const c = getComputedStyle(document.getElementById('stage')!).getPropertyValue('--acc').trim() || '#5aa9ff';
  return { x: W / 2 - 60, y: H / 2 - 60, w: 120, h: 120, r: 28, c1: c, c2: c };
}

const insetOf = (b: Box, W: number, H: number) =>
  `inset(${b.y.toFixed(1)}px ${(W - b.x - b.w).toFixed(1)}px ${(H - b.y - b.h).toFixed(1)}px ${b.x.toFixed(1)}px round ${b.r}px)`;
const FULL = 'inset(0px 0px 0px 0px round 0px)';
const circle = (r: number, b: Box) => `circle(${r.toFixed(0)}px at ${(b.x + b.w / 2).toFixed(1)}px ${(b.y + b.h / 2).toFixed(1)}px)`;

function ghost(b: Box, z: number, bub: boolean, st: HTMLElement) {
  const g = document.createElement('div');
  g.className = bub ? 'mghost bub' : 'mghost';
  g.style.setProperty('--c1', b.c1);
  g.style.setProperty('--c2', b.c2);
  g.style.zIndex = String(z);
  st.appendChild(g);
  return g;
}

function safe(fn: () => void) {
  try {
    fn();
  } catch {
    /* sin animaciones web */
  }
}

/* ---------- origen de la pantalla que se abre ---------- */
let origin: Box | null = null;
/** Antes de cambiar de pantalla: guarda lo enfocado en la actual, de donde crecerá la nueva. */
export function captureOrigin(anim: string) {
  origin = anim === 'fwd' && motionOn() ? boxOf(document.querySelector('#screen .fx.f')) : null;
}

/** Cuánto aguanta la pantalla que se va, para que el fantasma la tape antes de quitarla. */
export function leaveMs(anim: string) {
  if (anim === 'fwd') return motionStyle() === 'burbuja' ? 340 : 300;
  return 110;
}

function visible(root: HTMLElement) {
  const sr = root.getBoundingClientRect();
  return [...root.querySelectorAll<HTMLElement>('.glass.fx')]
    .map((e) => ({ e, r: e.getBoundingClientRect() }))
    .filter(({ r }) => r.bottom > sr.top && r.top < sr.bottom && r.right > sr.left && r.left < sr.right)
    .sort((a, b) => a.r.top - b.r.top || a.r.left - b.r.left);
}

/** La pantalla nueva entra (acción de #screen). */
export function enter(root: HTMLElement, dir: 'fwd' | 'back') {
  const s = stage();
  if (!s) return;
  const bub = motionStyle() === 'burbuja';
  root.dataset.mx = '';
  if (dir === 'fwd') {
    const b = origin ?? centerBox(s.W, s.H);
    origin = null;
    const g = ghost(b, 1, bub, s.st);
    const cx = (b.x + b.w / 2) * s.k + s.sb.left, cy = (b.y + b.h / 2) * s.k + s.sb.top;
    safe(() => {
      if (bub) g.animate({ clipPath: [circle(0, b), circle(Math.hypot(s.W, s.H), b)] }, { duration: D3 + 160, easing: ES, fill: 'both' });
      else g.animate({ clipPath: [insetOf(b, s.W, s.H), FULL] }, { duration: 420, easing: EB, fill: 'both' });
      const show = bub ? 260 : 200;
      root.animate({ opacity: [0, 1] }, { duration: 160, delay: show, easing: ES, fill: 'backwards' });
      visible(root).forEach(({ e, r }, k) => {
        if (bub) {
          const d = Math.min(Math.hypot((r.left + r.right) / 2 - cx, (r.top + r.bottom) / 2 - cy) / s.k, 1300) * 0.2;
          e.animate(
            [{ opacity: 0, scale: 0.5 }, { opacity: 1, scale: 1.08, offset: 0.6 }, { scale: 0.97, offset: 0.8 }, { opacity: 1, scale: 1 }],
            { duration: D3 + 160, delay: show - 60 + d, easing: ES, fill: 'backwards' },
          );
        } else {
          e.animate(
            [{ opacity: 0, translate: '0 14px', scale: 0.9 }, { opacity: 1, translate: '0 0', scale: 1 }],
            { duration: D3 + 60, delay: show + Math.min(k, 10) * 22, easing: EB, fill: 'backwards' },
          );
        }
      });
      g.animate({ opacity: [1, 0] }, { duration: bub ? 260 : 220, delay: bub ? 420 : 330, easing: ES, fill: 'forwards' }).finished.finally(() => g.remove());
    });
    setTimeout(() => g.remove(), 1200);
    return;
  }
  // Volver: el fantasma tapa lo que se va y se encoge hasta la casilla enfocada de la pantalla a la que se vuelve.
  const t = root.querySelector<HTMLElement>('.fx.f');
  const b = boxOf(t) ?? centerBox(s.W, s.H);
  const g = ghost(b, 3, bub, s.st);
  safe(() => {
    g.animate({ opacity: [0, 1] }, { duration: 100, easing: ES, fill: 'backwards' });
    const shrink = bub
      ? g.animate({ clipPath: [circle(Math.hypot(s.W, s.H), b), circle(0, b)] }, { duration: D3 + 80, delay: 100, easing: ES, fill: 'both' })
      : g.animate({ clipPath: [FULL, insetOf(b, s.W, s.H)] }, { duration: D3 + 40, delay: 100, easing: ES, fill: 'both' });
    shrink.finished.then(() => {
      if (bub) g.remove();
      else g.animate({ opacity: [1, 0] }, { duration: 120, easing: ES, fill: 'forwards' }).finished.finally(() => g.remove());
      if (t) land(t, bub);
    }, () => g.remove());
  });
  setTimeout(() => g.remove(), 1200);
}

/** La casilla recibe al fantasma: rebote (Cristal) o gelatina (Burbuja). */
function land(el: HTMLElement, bub: boolean) {
  safe(() => {
    if (bub) jelly(el, 1.3);
    else el.animate({ scale: [1.12, 1] }, { duration: D3, easing: EB });
  });
}

export function jelly(el: HTMLElement, k = 1) {
  el.animate(
    { scale: ['1 1', `${1 + 0.13 * k} ${1 - 0.1 * k}`, `${1 - 0.06 * k} ${1 + 0.08 * k}`, `${1 + 0.03 * k} ${1 - 0.03 * k}`, '1 1'] },
    { duration: 460, easing: 'ease-out' },
  );
}

/** Burbuja: al pulsar, la casilla se aplasta y lanza un anillo de su color. */
export function bubblePress(el: HTMLElement) {
  const s = stage(), b = boxOf(el);
  safe(() => el.animate({ scale: [1, 0.9, 1.06, 1] }, { duration: D3, easing: ES }));
  if (!s || !b) return;
  const size = Math.max(b.w, b.h) * 2, w = document.createElement('div');
  w.className = 'mwave';
  w.style.cssText = `left:${b.x + b.w / 2 - size / 2}px;top:${b.y + b.h / 2 - size / 2}px;width:${size}px;height:${size}px;--c1:${b.c1}`;
  s.st.appendChild(w);
  safe(() => { w.animate({ scale: [0.2, 1], opacity: [1, 0] }, { duration: D3 + 200, easing: ES }).finished.finally(() => w.remove()); });
  setTimeout(() => w.remove(), 900);
}

/** Burbuja: en el borde, la casilla se aplasta contra la pared invisible. */
export function bubbleBump(el: HTMLElement, dx: number, dy: number) {
  safe(() => el.animate(
    { scale: ['1 1', dx ? '.9 1.06' : '1.06 .9', '1 1'], translate: ['0 0', `${dx * 8}px ${dy * 8}px`, '0 0'] },
    { duration: D3, easing: EB },
  ));
}
