/* Transiciones de pantalla «Acercar». Plan: docs/planes/transiciones.md. Maqueta: docs/maquetas/transiciones/1-acercar.html.
 * Al abrir, lo nuevo crece desde lo pulsado y lo viejo se aleja hacia ti; al volver, al revés, hacia la casilla de la que saliste.
 * Reglas: solo se animan translate, scale y opacity, y nunca se funde un elemento que tenga cristal (backdrop-filter) dentro:
 * un fundido en un contenedor lo vuelve la raíz del fondo de sus cristales, que dejan de ver el fondo y saltan al acabar. */
import { IS_TABLET } from './backend';

const BOUNCE = 'cubic-bezier(.34,1.32,.64,1)';
const SOFT = 'cubic-bezier(.2,.8,.3,1)';
/** Lo que tarda en irse la pantalla vieja (la salida de Svelte la quita al acabar). */
export const LEAVE_MS = 150;

const reduced = () => matchMedia('(prefers-reduced-motion: reduce)').matches;
/** Las transiciones nuevas: no en la tablet (va con las suyas) ni con «reducir movimiento». */
export const motionOn = () => !IS_TABLET && !reduced();

type Pt = { cx: number; cy: number };
type Unit = { e: HTMLElement; cx: number; cy: number };

function stage() {
  const st = document.getElementById('stage');
  if (!st) return null;
  const sb = st.getBoundingClientRect();
  return { sb, k: sb.width / (st.offsetWidth || 1280) || 1, W: st.offsetWidth || 1280, H: st.offsetHeight || 720 };
}

/** Centro de un elemento en px del escenario de 1280×720. */
function centerOf(el: Element | null | undefined): Pt | null {
  const s = stage();
  if (!el || !s) return null;
  const r = el.getBoundingClientRect();
  if (!r.width || !r.height) return null;
  return { cx: ((r.left + r.right) / 2 - s.sb.left) / s.k, cy: ((r.top + r.bottom) / 2 - s.sb.top) / s.k };
}

/** Piezas que se animan: cada cristal entero (él solo) y cada bloque sin cristal dentro, si se ven. */
function units(root: HTMLElement): Unit[] {
  const s = stage();
  if (!s) return [];
  const all = root.querySelectorAll<HTMLElement>('*');
  const glass = new Set<Element>();
  for (const e of all) if (getComputedStyle(e).backdropFilter !== 'none') glass.add(e);
  // Antepasados de un cristal: no se pueden fundir, se baja a sus hijos.
  const holds = new Set<Element>();
  for (const g of glass) for (let p = g.parentElement; p && p !== root; p = p.parentElement) { if (holds.has(p)) break; holds.add(p); }
  const out: Unit[] = [];
  const walk = (n: Element) => {
    for (const c of n.children) {
      if (!(c instanceof HTMLElement)) continue;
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
  try {
    fn();
  } catch {
    /* sin animaciones web */
  }
}

/* ---------- origen: lo pulsado en la pantalla que se deja ---------- */
let origin: Pt | null = null;
let leaveFrom: Pt | null = null;
/** Antes de cambiar de pantalla: guarda el centro de lo enfocado, de donde crecerá la nueva. */
export function captureOrigin(anim: string) {
  origin = anim && motionOn() ? centerOf(document.querySelector('#screen .fx.f')) : null;
  leaveFrom = origin;
}
const mid = (): Pt => { const s = stage(); return { cx: (s?.W ?? 1280) / 2, cy: (s?.H ?? 720) / 2 }; };

/** La pantalla nueva entra (acción de #screen). Un solo fotograma clave: el final es el estilo de siempre
 *  (así el foco, que también usa translate y scale, no salta al acabar). */
export function enter(root: HTMLElement, dir: 'fwd' | 'back') {
  root.dataset.mx = '';
  const o = dir === 'fwd' ? origin ?? mid() : centerOf(root.querySelector('.fx.f')) ?? mid();
  origin = null;
  safe(() => {
    for (const { e, cx, cy } of units(root)) {
      const dx = (o.cx - cx) * 0.22, dy = (o.cy - cy) * 0.22;
      const from = dir === 'fwd'
        ? { opacity: 0, translate: `${dx.toFixed(1)}px ${dy.toFixed(1)}px`, scale: '0.86' }
        : { opacity: 0, translate: `${(-dx / 2).toFixed(1)}px ${(-dy / 2).toFixed(1)}px`, scale: '1.08' };
      const delay = 40 + Math.min(Math.hypot(cx - o.cx, cy - o.cy) * 0.1, 90);
      e.animate([{ ...from, offset: 0 }], { duration: 300, delay, easing: BOUNCE, fill: 'backwards' });
    }
  });
}

/** La pantalla vieja se va (salida de #screen): al abrir se aleja hacia ti desde lo pulsado; al volver se encoge. */
export function leave(root: HTMLElement, dir: string) {
  const o = (dir === 'fwd' ? leaveFrom : null) ?? mid();
  safe(() => {
    for (const { e, cx, cy } of units(root)) {
      const dx = (cx - o.cx) * 0.12, dy = (cy - o.cy) * 0.12;
      const to = dir === 'fwd'
        ? { opacity: 0, translate: `${dx.toFixed(1)}px ${dy.toFixed(1)}px`, scale: '1.08' }
        : { opacity: 0, translate: `${(-dx).toFixed(1)}px ${(-dy).toFixed(1)}px`, scale: '0.9' };
      e.animate([{ ...to, offset: 1 }], { duration: LEAVE_MS, easing: SOFT, fill: 'forwards' });
    }
  });
}

/** Menús y modales: crecen desde lo enfocado de la pantalla y vuelven a ello al cerrarse. */
let menuFrom: Pt | null = null;
export function menuIn(panel: HTMLElement) {
  if (!motionOn()) return;
  const o = centerOf(document.querySelector('#screen .fx.f')) ?? mid();
  menuFrom = o;
  const c = centerOf(panel) ?? mid();
  safe(() => panel.animate(
    [{ opacity: 0, translate: `${((o.cx - c.cx) * 0.3).toFixed(1)}px ${((o.cy - c.cy) * 0.3).toFixed(1)}px`, scale: '0.8', offset: 0 }],
    { duration: 300, easing: BOUNCE, fill: 'backwards' },
  ));
}
export function menuOut(panel: HTMLElement, ms: number) {
  if (!motionOn()) return;
  const o = menuFrom ?? mid();
  const c = centerOf(panel) ?? mid();
  safe(() => panel.animate(
    [{ opacity: 0, translate: `${((o.cx - c.cx) * 0.3).toFixed(1)}px ${((o.cy - c.cy) * 0.3).toFixed(1)}px`, scale: '0.85', offset: 1 }],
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

/** Cancela animaciones WAAPI activas en un subárbol (evita que un outro cancelado deje el panel en opacity:0). */
export function cancelAnims(root: HTMLElement) {
  safe(() => {
    for (const a of root.getAnimations({ subtree: true })) a.cancel();
  });
}

/** Cierre de un panel superpuesto: cada pieza se apaga por su cuenta (nunca el contenedor, que tiene cristal dentro). */
export function fadeOut(root: HTMLElement, ms: number, skip?: Element | null) {
  safe(() => {
    const scrim = root.querySelector<HTMLElement>('.scrim');
    if (scrim) {
      // Sin cristal anidado dentro de .scrim (salvo .gs-scrim que lleva .gs-blur), fundir opacidad
      // del velo entero evita que el blur(10px) se apague de golpe al desmontar.
      if (scrim.classList.contains('gs-scrim') || scrim.classList.contains('spage')) {
        scrim.animate([{ backgroundColor: 'rgba(0,0,0,0)', offset: 1 }], { duration: ms, easing: SOFT, fill: 'forwards' });
      } else {
        scrim.animate([{ opacity: 0, offset: 1 }], { duration: ms, easing: SOFT, fill: 'forwards' });
      }
    }
    for (const { e } of units(root)) if (e !== skip && e !== scrim) e.animate([{ opacity: 0, offset: 1 }], { duration: ms, easing: SOFT, fill: 'forwards' });
  });
}
