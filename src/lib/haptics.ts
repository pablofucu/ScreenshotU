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

let lastMoveAt = 0;
let lastTickAt = 0;

function scaleFactor(): number {
  const mode = (app.config.uiHaptics ?? 'normal') as UiHapticsLevel;
  if (mode === 'off') return 0;
  if (mode === 'soft') return 0.55;
  return 1;
}

function send(steps: HapticStep[], ignoreSetting = false) {
  const k = ignoreSetting ? 1 : scaleFactor();
  if (k <= 0 || !steps.length) return;
  const scaled = steps.map((s) => ({
    heavy: Math.max(0, Math.min(255, Math.round(s.heavy * k))),
    light: Math.max(0, Math.min(255, Math.round(s.light * k))),
    durMs: Math.max(10, Math.min(1200, Math.round(s.durMs))),
    delayMs: Math.max(0, Math.round(s.delayMs ?? 0)),
  }));
  if (IS_TAURI) {
    void invoke('pad_haptic', { steps: scaled }).catch(() => {});
  }
}

/** Vocabulario háptico para navegación, acciones y avisos en el mando. */
export const haptic = {
  move() {
    const now = performance.now();
    if (now - lastMoveAt < 55) return;
    lastMoveAt = now;
    send([{ heavy: 0, light: 44, durMs: 18 }]);
  },
  confirm() {
    send([{ heavy: 20, light: 98, durMs: 30 }]);
  },
  back() {
    send([{ heavy: 44, light: 36, durMs: 26 }]);
  },
  tab() {
    send([{ heavy: 26, light: 82, durMs: 26 }]);
  },
  page() {
    send([{ heavy: 32, light: 88, durMs: 30 }]);
  },
  bump() {
    send([{ heavy: 135, light: 25, durMs: 42 }]);
  },
  modal(open = true) {
    if (open) {
      send([{ heavy: 22, light: 84, durMs: 28 }]);
    } else {
      send([{ heavy: 34, light: 42, durMs: 24 }]);
    }
  },
  tick() {
    const now = performance.now();
    if (now - lastTickAt < 45) return;
    lastTickAt = now;
    send([{ heavy: 0, light: 32, durMs: 14 }]);
  },
  step() {
    this.tick();
  },
  fav(on = true) {
    if (on) {
      send([
        { heavy: 18, light: 85, durMs: 24 },
        { heavy: 30, light: 130, durMs: 34, delayMs: 40 },
      ]);
    } else {
      send([{ heavy: 35, light: 50, durMs: 24 }]);
    }
  },
  play() {
    send([
      { heavy: 70, light: 110, durMs: 44 },
      { heavy: 115, light: 145, durMs: 65, delayMs: 36 },
    ]);
  },
  capture() {
    send([
      { heavy: 35, light: 135, durMs: 24 },
      { heavy: 85, light: 155, durMs: 34, delayMs: 45 },
    ]);
  },
  rec(started = true) {
    if (started) {
      send([{ heavy: 30, light: 120, durMs: 32 }]);
    } else {
      send([
        { heavy: 40, light: 80, durMs: 24 },
        { heavy: 25, light: 60, durMs: 28, delayMs: 45 },
      ]);
    }
  },
  achievement(rare = false) {
    if (rare) {
      send([
        { heavy: 40, light: 110, durMs: 38 },
        { heavy: 75, light: 150, durMs: 48, delayMs: 55 },
        { heavy: 120, light: 195, durMs: 85, delayMs: 65 },
      ]);
    } else {
      send([
        { heavy: 35, light: 105, durMs: 36 },
        { heavy: 70, light: 155, durMs: 58, delayMs: 55 },
      ]);
    }
  },
  goal() {
    send([
      { heavy: 35, light: 100, durMs: 40 },
      { heavy: 65, light: 145, durMs: 70, delayMs: 60 },
    ]);
  },
  phraseSaved() {
    send([{ heavy: 18, light: 110, durMs: 28 }]);
  },
  done() {
    send([
      { heavy: 28, light: 92, durMs: 30 },
      { heavy: 45, light: 120, durMs: 44, delayMs: 50 },
    ]);
  },
  error() {
    send([
      { heavy: 145, light: 45, durMs: 52 },
      { heavy: 145, light: 45, durMs: 52, delayMs: 65 },
    ]);
  },
  profileSwitch(index = 0) {
    const count = Math.max(1, Math.min(3, index + 1));
    const steps: HapticStep[] = [];
    for (let i = 0; i < count; i++) {
      steps.push({ heavy: 40, light: 120, durMs: 34, delayMs: i === 0 ? 0 : 65 });
    }
    send(steps);
  },
  quickMenu(open = true) {
    if (open) {
      send([{ heavy: 48, light: 110, durMs: 34 }]);
    } else {
      send([{ heavy: 28, light: 65, durMs: 24 }]);
    }
  },
  batteryLow() {
    send([
      { heavy: 95, light: 25, durMs: 75 },
      { heavy: 95, light: 25, durMs: 75, delayMs: 140 },
    ]);
  },
  preview() {
    send([
      { heavy: 30, light: 100, durMs: 32 },
      { heavy: 65, light: 140, durMs: 48, delayMs: 50 },
    ]);
  },
};
