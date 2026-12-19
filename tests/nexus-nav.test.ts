// Pruebas de navegación espacial y ajuste con mando de NexusHub.
// Se ejecutan con: node --test tests/nexus-nav.test.ts
import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  NEXUS_HUB_SECTIONS,
  nextHubSection,
  pickSpatialTarget,
  stepRangeValue,
  type NavCandidate,
  type NavRect,
} from '../src/lib/nexus-nav.ts';

function rect(left: number, top: number, width = 120, height = 36): NavRect {
  return { left, top, right: left + width, bottom: top + height, width, height };
}

test('pickSpatialTarget sigue columnas y filas en rejilla 2x2', () => {
  const r00 = rect(0, 0);
  const r10 = rect(200, 0);
  const r01 = rect(0, 80);
  const r11 = rect(200, 80);
  const all: NavCandidate[] = [
    { id: 0, rect: r00 },
    { id: 1, rect: r10 },
    { id: 2, rect: r01 },
    { id: 3, rect: r11 },
  ];

  assert.equal(pickSpatialTarget(r00, all.filter((c) => c.id !== 0), 'right'), 1);
  assert.equal(pickSpatialTarget(r00, all.filter((c) => c.id !== 0), 'down'), 2);
  assert.equal(pickSpatialTarget(r00, all.filter((c) => c.id !== 0), 'left'), -1);
  assert.equal(pickSpatialTarget(r00, all.filter((c) => c.id !== 0), 'up'), -1);
  assert.equal(pickSpatialTarget(r11, all.filter((c) => c.id !== 3), 'up'), 1);
  assert.equal(pickSpatialTarget(r11, all.filter((c) => c.id !== 3), 'left'), 2);
});

test('pickSpatialTarget devuelve -1 en el borde izquierdo para volver al riel', () => {
  const leftBtn = rect(260, 120);
  const rightBtn = rect(440, 120);
  const lowerBtn = rect(260, 200);
  assert.equal(
    pickSpatialTarget(leftBtn, [{ id: 1, rect: rightBtn }, { id: 2, rect: lowerBtn }], 'left'),
    -1,
  );
});

test('stepRangeValue avanza con saltos cómodos y redondeo limpio', () => {
  // Rango 0..255 con step 1 -> saltos de 10 para sofá
  assert.equal(stepRangeValue(100, 0, 255, 1, 1), 110);
  assert.equal(stepRangeValue(5, 0, 255, 1, -1), 0);
  assert.equal(stepRangeValue(250, 0, 255, 1, 1), 255);

  // Rango 0..100 con step 1 -> saltos de 5
  assert.equal(stepRangeValue(50, 0, 100, 1, 1), 55);

  // Decimales (curva Bézier 0..1 step 0.05) sin ruido flotante
  assert.equal(stepRangeValue(0.25, 0, 1, 0.05, 1), 0.3);
  assert.equal(stepRangeValue(0.3, 0, 1, 0.05, -1), 0.25);

  // Velocidad barra de luz (0.25..2.5 step 0.25)
  assert.equal(stepRangeValue(1.0, 0.25, 2.5, 0.25, 1), 1.25);
});

test('nextHubSection recorre las 8 secciones en círculo', () => {
  assert.equal(NEXUS_HUB_SECTIONS.length, 8);
  assert.equal(nextHubSection('resumen', 1), 'luz');
  assert.equal(nextHubSection('resumen', -1), 'diagnostico');
  assert.equal(nextHubSection('diagnostico', 1), 'resumen');
  assert.equal(nextHubSection('perfiles', 1), 'nintendo');
});
