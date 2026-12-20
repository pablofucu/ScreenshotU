import { app } from './store.svelte';
import { IS_TAURI } from './backend';
import { invoke } from './ipc';

export type UiHapticsLevel = 'off' | 'soft' | 'normal';

export interface HapticStep {
  heavy: number;
  light: number;
  durMs: number;
  delayMs?: number;
}

type InputSource = 'pad' | 'other';

let inputSource: InputSource = 'other';
let lastPadAt = 0;
let lastMoveAt = 0;
let lastTickAt = 0;
let lastActionAt = 0;
let busyUntil = 0;
let busyPriority = 0;

/** Marca que la última interacción del usuario viene del mando (habilita háptica de navegación). */
export function notePadInput(): void {
  inputSource = 'pad';
  lastPadAt = performance.now();
}

/** Marca que el usuario está usando ratón o teclado (silencia la háptica de navegación para no vibrar el mando en la mesa). */
export function notePointerOrKeyInput(): void {
  inputSource = 'other';
}

function isPadNavigating(): boolean {
  return inputSource === 'pad' && performance.now() - lastPadAt < 15_000;
}

function scaleFactor(): number {
  const mode = (app.config.uiHaptics ?? 'normal') as UiHapticsLevel;
  if (mode === 'off') return 0;
  if (mode === 'soft') return 0.55;
  return 1;
}

function patternDurationMs(steps: HapticStep[]): number {
  let total = 0;
  for (const s of steps) {
    total += Math.max(0, s.delayMs ?? 0) + Math.max(12, Math.min(1200, s.durMs));
  }
  return total;
}

interface SendOpts {
  /** Prioridad: 1 = tick/move, 2 = confirmación/cambio/tope, 3 = hito/aviso/error/preview. */
  priority?: number;
  /** Si es `true`, solo vibra cuando el usuario está navegando activamente con el mando. */
  padOnly?: boolean;
  /** Ignora el nivel `off` (usado solo si se necesitase forzar). */
  ignoreSetting?: boolean;
  /** Tiempo mínimo entre envíos del mismo nivel para evitar ráfagas/solapes. */
  cooldownMs?: number;
}

function send(steps: HapticStep[], opts: SendOpts = {}) {
  const k = opts.ignoreSetting ? 1 : scaleFactor();
  if (k <= 0 || !steps.length) return;
  if (opts.padOnly && !isPadNavigating()) return;
  if (typeof document !== 'undefined' && !document.hasFocus()) return;

  const now = performance.now();
  const prio = opts.priority ?? 2;
  // No interrumpir un patrón de mayor prioridad que aún está en curso.
  if (now < busyUntil && prio < busyPriority) return;
  if (opts.cooldownMs && now - lastActionAt < opts.cooldownMs && prio <= busyPriority) return;

  const scaled = steps.map((s) => ({
    heavy: Math.max(0, Math.min(255, Math.round(s.heavy * k))),
    light: Math.max(0, Math.min(255, Math.round(s.light * k))),
    durMs: Math.max(14, Math.min(1200, Math.round(s.durMs))),
    delayMs: Math.max(0, Math.round(s.delayMs ?? 0)),
  }));

  lastActionAt = now;
  busyPriority = prio;
  busyUntil = now + patternDurationMs(scaled) + 25;

  if (IS_TAURI) {
    void invoke('pad_haptic', { steps: scaled }).catch(() => {});
  }
}

/** Vocabulario háptico para navegación, acciones y avisos en el mando. */
export const haptic = {
  move() {
    if (!isPadNavigating()) return;
    const now = performance.now();
    if (now - lastMoveAt < 105) return;
    lastMoveAt = now;
    send([{ heavy: 0, light: 36, durMs: 18 }], { priority: 1, padOnly: true });
  },
  confirm() {
    send([{ heavy: 18, light: 92, durMs: 28 }], { priority: 2, padOnly: true, cooldownMs: 45 });
  },
  back() {
    send([{ heavy: 40, light: 34, durMs: 24 }], { priority: 2, padOnly: true, cooldownMs: 45 });
  },
  tab() {
    send([{ heavy: 24, light: 78, durMs: 24 }], { priority: 2, padOnly: true, cooldownMs: 50 });
  },
  page() {
    send([{ heavy: 30, light: 84, durMs: 28 }], { priority: 2, padOnly: true, cooldownMs: 50 });
  },
  bump() {
    send([{ heavy: 115, light: 22, durMs: 36 }], { priority: 2, padOnly: true, cooldownMs: 90 });
  },
  modal(open = true) {
    if (open) {
      send([{ heavy: 20, light: 80, durMs: 26 }], { priority: 2, padOnly: true, cooldownMs: 60 });
    } else {
      send([{ heavy: 30, light: 38, durMs: 22 }], { priority: 2, padOnly: true, cooldownMs: 60 });
    }
  },
  tick() {
    if (!isPadNavigating()) return;
    const now = performance.now();
    if (now - lastTickAt < 90) return;
    lastTickAt = now;
    send([{ heavy: 0, light: 28, durMs: 16 }], { priority: 1, padOnly: true });
  },
  step() {
    this.tick();
  },
  fav(on = true) {
    if (on) {
      send(
        [
          { heavy: 18, light: 85, durMs: 24 },
          { heavy: 30, light: 130, durMs: 34, delayMs: 45 },
        ],
        { priority: 3, padOnly: true, cooldownMs: 80 },
      );
    } else {
      send([{ heavy: 35, light: 50, durMs: 24 }], { priority: 2, padOnly: true, cooldownMs: 60 });
    }
  },
  play() {
    send(
      [
        { heavy: 70, light: 110, durMs: 44 },
        { heavy: 115, light: 145, durMs: 65, delayMs: 40 },
      ],
      { priority: 3, padOnly: true, cooldownMs: 120 },
    );
  },
  capture() {
    send(
      [
        { heavy: 35, light: 135, durMs: 24 },
        { heavy: 85, light: 155, durMs: 34, delayMs: 45 },
      ],
      { priority: 3 },
    );
  },
  rec(started = true) {
    if (started) {
      send([{ heavy: 30, light: 120, durMs: 32 }], { priority: 3 });
    } else {
      send(
        [
          { heavy: 40, light: 80, durMs: 24 },
          { heavy: 25, light: 60, durMs: 28, delayMs: 45 },
        ],
        { priority: 3 },
      );
    }
  },
  achievement(rare = false) {
    if (rare) {
      send(
        [
          { heavy: 40, light: 110, durMs: 38 },
          { heavy: 75, light: 150, durMs: 48, delayMs: 55 },
          { heavy: 120, light: 195, durMs: 85, delayMs: 65 },
        ],
        { priority: 3 },
      );
    } else {
      send(
        [
          { heavy: 35, light: 105, durMs: 36 },
          { heavy: 70, light: 155, durMs: 58, delayMs: 55 },
        ],
        { priority: 3 },
      );
    }
  },
  goal() {
    send(
      [
        { heavy: 35, light: 100, durMs: 40 },
        { heavy: 65, light: 145, durMs: 70, delayMs: 60 },
      ],
      { priority: 3, padOnly: true },
    );
  },
  phraseSaved() {
    send([{ heavy: 18, light: 110, durMs: 28 }], { priority: 3, padOnly: true });
  },
  done() {
    send(
      [
        { heavy: 28, light: 92, durMs: 30 },
        { heavy: 45, light: 120, durMs: 44, delayMs: 50 },
      ],
      { priority: 3, padOnly: true },
    );
  },
  error() {
    send(
      [
        { heavy: 125, light: 40, durMs: 46 },
        { heavy: 125, light: 40, durMs: 46, delayMs: 65 },
      ],
      { priority: 3, padOnly: true, cooldownMs: 120 },
    );
  },
  profileSwitch(index = 0) {
    const count = Math.max(1, Math.min(3, index + 1));
    const steps: HapticStep[] = [];
    for (let i = 0; i < count; i++) {
      steps.push({ heavy: 40, light: 120, durMs: 34, delayMs: i === 0 ? 0 : 65 });
    }
    send(steps, { priority: 3 });
  },
  quickMenu(open = true) {
    if (open) {
      send([{ heavy: 48, light: 110, durMs: 34 }], { priority: 3 });
    } else {
      send([{ heavy: 28, light: 65, durMs: 24 }], { priority: 3 });
    }
  },
  batteryLow() {
    send(
      [
        { heavy: 95, light: 25, durMs: 75 },
        { heavy: 95, light: 25, durMs: 75, delayMs: 140 },
      ],
      { priority: 3 },
    );
  },
  preview() {
    send(
      [
        { heavy: 30, light: 100, durMs: 32 },
        { heavy: 65, light: 140, durMs: 48, delayMs: 50 },
      ],
      { priority: 3 },
    );
  },
};
