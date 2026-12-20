import test from 'node:test';
import assert from 'node:assert/strict';
import { fmtElapsedShort } from '../src/lib/format.ts';

test('fmtElapsedShort devuelve vacío sin marca válida', () => {
  assert.equal(fmtElapsedShort(0, 100000), '');
  assert.equal(fmtElapsedShort(-5, 100000), '');
});

test('fmtElapsedShort formatea minutos, horas y días', () => {
  const now = 10 * 86_400_000;
  assert.equal(fmtElapsedShort(now - 20_000, now), '< 1 min');
  assert.equal(fmtElapsedShort(now - 12 * 60_000, now), '12 min');
  assert.equal(fmtElapsedShort(now - 3 * 3_600_000 - 10 * 60_000, now), '3 h');
  assert.equal(fmtElapsedShort(now - 2 * 86_400_000 - 5 * 3_600_000, now), '2 d');
});
