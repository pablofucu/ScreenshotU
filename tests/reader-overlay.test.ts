// Pruebas unitarias de la logica pura del overlay de lectura japonesa.
// Se ejecutan con: node --test tests/reader-overlay.test.ts
import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  DEFAULT_OVERLAY_RECT,
  applyBoxResize,
  computeOverlayUiScale,
  normalizeOverlayRect,
  pickFirstNewWord,
  placePopover,
  stepWordInLine,
} from '../src/reader/overlay-helpers.ts';
import type { ReaderLine } from '../src/lib/novel-types.ts';

function sampleLine(): ReaderLine {
  return {
    id: 1,
    at: 1000,
    who: '小鳥',
    color: '#3bb54a',
    text: '不思議な森の中へ',
    toks: [
      { parts: [['不思議', 'ふしぎ']], pos: 'n', base: '不思議' },
      { parts: [['な', null]], pos: 'aux' },
      { parts: [['森', 'もり']], pos: 'n', base: '森' },
      { parts: [['の', null]], pos: 'p' },
      { parts: [['中', 'なか']], pos: 'n', base: '中' },
    ],
    words: [
      { tok: 0, surface: '不思議', base: '不思議', pos: 'n', defs: [{ term: '不思議', reading: 'ふしぎ', dict: 'JMdict', senses: [{ tags: ['adj-na'], glosses: ['misterioso'] }] }] },
      { tok: 2, surface: '森', base: '森', pos: 'n', defs: [{ term: '森', reading: 'もり', dict: 'JMdict', senses: [{ tags: ['n'], glosses: ['bosque'] }] }] },
      { tok: 4, surface: '中', base: '中', pos: 'n', defs: [{ term: '中', reading: 'なか', dict: 'JMdict', senses: [{ tags: ['n'], glosses: ['dentro'] }] }] },
    ],
    grammar: [],
  };
}

test('applyBoxResize mueve y redimensiona por los 8 tiradores respetando 0..100%', () => {
  const base = normalizeOverlayRect({ ...DEFAULT_OVERLAY_RECT, x: 10, y: 70, w: 80, h: 20 });

  // Arrastre libre clampado al borde derecho
  const moved = applyBoxResize(base, 'move', 30, -10);
  assert.equal(moved.x, 20);
  assert.equal(moved.y, 60);
  assert.equal(moved.w, 80);

  // Tirador noroeste (nw): encoge por izquierda y arriba manteniendo esquina inferior derecha
  const nw = applyBoxResize(base, 'nw', 5, 5);
  assert.equal(nw.x, 15);
  assert.equal(nw.y, 75);
  assert.equal(nw.w, 75);
  assert.equal(nw.h, 15);

  // Tirador sureste (se): crece hasta el limite 100%
  const se = applyBoxResize(base, 'se', 50, 50);
  assert.equal(se.x, 10);
  assert.equal(se.w, 90);
  assert.equal(se.y, 70);
  assert.equal(se.h, 30);

  // Ancho minimo garantizado
  const tiny = applyBoxResize(base, 'w', 95, 0);
  assert.ok(tiny.w >= 14);
});

test('placePopover prefiere abrir encima de la palabra y cae debajo si no cabe arriba', () => {
  const above = placePopover({ left: 400, top: 520, width: 60, height: 32 }, 356, 240, 1280, 720);
  assert.equal(above.above, true);
  assert.ok(above.top < 520);
  assert.ok(above.left >= 12 && above.left + 356 <= 1268);

  const below = placePopover({ left: 10, top: 30, width: 60, height: 32 }, 356, 240, 1280, 720);
  assert.equal(below.above, false);
  assert.ok(below.top >= 62);
  assert.equal(below.left, 12);
});

test('pickFirstNewWord elige la primera palabra nueva y hace fallback si todas son conocidas', () => {
  const line = sampleLine();
  assert.equal(pickFirstNewWord(line, new Set())?.base, '不思議');
  assert.equal(pickFirstNewWord(line, new Set(['不思議']))?.base, '森');
  assert.equal(pickFirstNewWord(line, new Set(['不思議', '森']))?.base, '中');
  // Todas conocidas -> fallback a primera con definicion
  assert.equal(pickFirstNewWord(line, new Set(['不思議', '森', '中']))?.base, '不思議');
});

test('stepWordInLine recorre las palabras hacia delante y atras en circulo', () => {
  const line = sampleLine();
  const known = new Set(['不思議']);
  assert.equal(stepWordInLine(line, null, 1, known)?.base, '森');
  assert.equal(stepWordInLine(line, 2, 1)?.base, '中');
  assert.equal(stepWordInLine(line, 4, 1)?.base, '不思議');
  assert.equal(stepWordInLine(line, 0, -1)?.base, '中');
});

test('computeOverlayUiScale y normalizeOverlayRect aseguran legibilidad y opacidad completa en monitor y tele 4K', () => {
  assert.equal(computeOverlayUiScale(720), 1);
  assert.equal(computeOverlayUiScale(1080), 1.2);
  assert.equal(computeOverlayUiScale(1440), 1.6);
  assert.equal(computeOverlayUiScale(2160), 2.4);

  assert.equal(DEFAULT_OVERLAY_RECT.opacity, 0.94);
  assert.equal(DEFAULT_OVERLAY_RECT.fontSize, 36);

  const solid = normalizeOverlayRect({ opacity: 1.0, fontSize: 96 });
  assert.equal(solid.opacity, 1);
  assert.equal(solid.fontSize, 80);

  const min = normalizeOverlayRect({ opacity: 0.01, fontSize: 8 });
  assert.equal(min.opacity, 0.15);
  assert.equal(min.fontSize, 18);
});
