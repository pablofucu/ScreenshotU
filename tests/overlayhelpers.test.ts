import test from 'node:test';
import assert from 'node:assert/strict';
import {
  computeReachableRight,
  evaluateHookThread,
  pickAutoHookThread,
} from '../src/reader/overlay-helpers.ts';
import type { ThreadInfo } from '../src/lib/novel-types.ts';

const mkThread = (overrides: Partial<ThreadInfo> = {}): ThreadInfo => ({
  key: 'BGI|ABCD|0001',
  name: 'BGI_Dialogue',
  code: 'HB0@44A120',
  lines: 3,
  last: '夜風がハッチから吹き込んでいる……嵐もようやく収まったらしい。',
  live: true,
  ...overrides,
});

test('computeReachableRight respeta el borde derecho real del juego en 4:3 y 16:9', () => {
  // Monitor 1920x1080 con VN 4:3 centrada (x=240, w=1440 -> right=1680)
  assert.equal(computeReachableRight(1920, { x: 240, w: 1440 }), 1680);
  // VN 16:9 a pantalla completa
  assert.equal(computeReachableRight(1920, { x: 0, w: 1920 }), 1920);
  // Clamp si gameLogical excede viewW
  assert.equal(computeReachableRight(1280, { x: 0, w: 1400 }), 1280);
});

test('evaluateHookThread descarta titulo de ventana, rutas y menus ASCII', () => {
  const titleTh = mkThread({ key: 'Title|0001|0000', last: '鎖 -クサリ-' });
  assert.equal(evaluateHookThread(titleTh, titleTh.last, '鎖 -クサリ-').isNoise, true);

  const pathTh = mkThread({ key: 'File|0002|0000', last: 'data/script/ch01.scb' });
  assert.equal(evaluateHookThread(pathTh, pathTh.last, '鎖 -クサリ-').isNoise, true);

  const uiTh = mkThread({ key: 'Ui|0003|0000', last: 'NEW GAME / LOAD / CONFIG' });
  assert.equal(evaluateHookThread(uiTh, uiTh.last, '鎖 -クサリ-').isNoise, true);

  const dlgTh = mkThread();
  const ev = evaluateHookThread(dlgTh, dlgTh.last, '鎖 -クサリ-');
  assert.equal(ev.isNoise, false);
  assert.equal(ev.isStrongDialogue, true);
});

test('pickAutoHookThread elige un unico ganador claro y evita elegir en empate ambiguo', () => {
  const dlg = mkThread({ key: 'BGI|ABCD|0001', lines: 2 });
  const noise = mkThread({ key: 'Win|0001|0000', last: 'C:\\Games\\vn\\bg01.png', lines: 10 });
  const picked = pickAutoHookThread(
    [noise, dlg],
    { [dlg.key]: dlg.last, [noise.key]: noise.last },
    { [dlg.key]: true },
    '鎖 -クサリ-',
  );
  assert.equal(picked?.key, dlg.key);

  // Si hay dos hilos fuertes de dialogo japones parecidos -> devuelve null (muestra badge discreto)
  const dlg2 = mkThread({ key: 'BGI|9999|0002', lines: 2, last: 'まだ油断はできないわ。操舵室の鍵が開けられていた。' });
  const ambiguous = pickAutoHookThread(
    [dlg, dlg2],
    { [dlg.key]: dlg.last, [dlg2.key]: dlg2.last },
    { [dlg.key]: true, [dlg2.key]: true },
    '鎖 -クサリ-',
  );
  assert.equal(ambiguous, null);
});
