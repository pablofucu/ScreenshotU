import test from 'node:test';
import assert from 'node:assert/strict';
import { outboxDrops } from '../src/lib/remote/outbox.ts';

test('el buzón solo borra ante rechazos de validación', () => {
  for (const s of [400, 404, 409, 422]) assert.equal(outboxDrops(s), true, String(s));
});
test('el buzón reintenta ante 401, 403, 426, 429 y 5xx', () => {
  for (const s of [401, 403, 426, 429, 500, 502, 503]) assert.equal(outboxDrops(s), false, String(s));
});
