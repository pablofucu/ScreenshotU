// Filtros puros de entrada del mando para navegación de menús (sin DOM ni Svelte).
// Evita doble lectura WebView2+Rust, rebotes de stick (snapback), temblor en el umbral y repetición desbocada.

export type StickDir = 'up' | 'down' | 'left' | 'right';

export type StickFlags = { up: boolean; down: boolean; left: boolean; right: boolean };

const EMPTY_FLAGS: StickFlags = { up: false, down: false, left: false, right: false };

const OPPOSITE: Record<StickDir, StickDir> = {
  up: 'down',
  down: 'up',
  left: 'right',
  right: 'left',
};

/** Mandos que en Windows ya lee `pad.rs` (XInput / ViGEm / Xbox / DualSense / DualShock).
 *  En Chromium/WebView2 (WGI) los Xbox/ViGEm suelen llegar sin la palabra "xinput" en `id`
 *  (p. ej. `Vendor: 045e Product: 028e`), y leerlos a la vez que `main-pad` produce pulsaciones dobles. */
const RUST_PAD_RE = /xinput|xbox|045e|054c|dualsense|dualshock|wireless controller|sony|playstation|vigem/i;

export function isRustManagedPad(id: string, mapping: string): boolean {
  return mapping !== 'standard' || RUST_PAD_RE.test(id);
}

/** Umbrales del stick izquierdo en menús: histéresis amplia + bloqueo de rebote (snapback) en la dirección opuesta. */
export const STICK_ENGAGE = 0.62;
export const STICK_RELEASE = 0.35;
export const STICK_AXIS_RATIO = 1.25;
export const STICK_SNAPBACK_MS = 135;

export interface StickFilter {
  update(x: number, y: number, active: boolean, now: number): StickFlags;
  reset(): void;
}

export function createStickFilter(): StickFilter {
  let cur: StickDir | null = null;
  let lastDir: StickDir | null = null;
  let releasedAt = -Infinity;

  function isHeld(dir: StickDir, x: number, y: number): boolean {
    if (dir === 'up') return y < -STICK_RELEASE;
    if (dir === 'down') return y > STICK_RELEASE;
    if (dir === 'left') return x < -STICK_RELEASE;
    return x > STICK_RELEASE;
  }

  function toFlags(dir: StickDir | null): StickFlags {
    if (!dir) return EMPTY_FLAGS;
    return {
      up: dir === 'up',
      down: dir === 'down',
      left: dir === 'left',
      right: dir === 'right',
    };
  }

  return {
    update(x: number, y: number, active: boolean, now: number): StickFlags {
      if (!active) {
        if (cur) {
          lastDir = cur;
          releasedAt = now;
          cur = null;
        }
        return EMPTY_FLAGS;
      }

      if (cur) {
        if (isHeld(cur, x, y)) return toFlags(cur);
        lastDir = cur;
        releasedAt = now;
        cur = null;
      }

      const ax = Math.abs(x);
      const ay = Math.abs(y);
      let cand: StickDir | null = null;
      if (ay >= STICK_ENGAGE && ay >= ax * STICK_AXIS_RATIO) {
        cand = y < 0 ? 'up' : 'down';
      } else if (ax >= STICK_ENGAGE && ax >= ay * STICK_AXIS_RATIO) {
        cand = x < 0 ? 'left' : 'right';
      }

      if (cand && lastDir && cand === OPPOSITE[lastDir] && now - releasedAt < STICK_SNAPBACK_MS) {
        return EMPTY_FLAGS;
      }

      cur = cand;
      return toFlags(cur);
    },

    reset() {
      cur = null;
      lastDir = null;
      releasedAt = -Infinity;
    },
  };
}

/** Espera inicial antes de empezar a repetir una dirección o gatillo mantenido. */
export function repeatDelay(inMenu: boolean): number {
  return inMenu ? 360 : 300;
}

/** Cadencia de repetición al mantener pulsado: controlada en menús, rápida en cuadrículas largas. */
export function repeatInterval(heldMs: number, inMenu: boolean): number {
  if (inMenu) {
    return Math.max(95, 130 - Math.max(0, heldMs - 360) / 45);
  }
  return Math.max(40, 90 - Math.max(0, heldMs - 300) / 36);
}
