// Switch jugado en la consola → «Jugando» en Mi lista. Se ejecutan con: node --test tests/consolelist.test.ts
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { consoleListPicks, lastConsoleDay } from '../src/lib/consolelist.ts';

const DAY = 864e5;
const NOW = new Date(2026, 11, 4, 20).getTime();
const day = (n: number) => { const d = new Date(NOW); d.setHours(0, 0, 0, 0); d.setDate(d.getDate() - n); return d.getTime(); };
const sw = (id: string, days: Array<[number, number]>, extra: Record<string, unknown> = {}) => ({
  id, hidden: false, members: undefined, status: null as never,
  console: { seconds: 0, firstPlayed: null, lastPlayed: null, source: 'history', days },
  ...extra,
});

test('lastConsoleDay: el último día con minutos', () => {
  assert.equal(lastConsoleDay(sw('a', [[day(3), 20], [day(1), 0], [day(5), 40]])), day(3));
  assert.equal(lastConsoleDay({ console: null }), 0);
});

test('un juego sin estado o pendiente jugado hace poco pasa a Jugando; terminados y abandonados no', () => {
  const ts = [
    sw('none', [[day(1), 30]]),
    sw('pend', [[day(2), 30]], { status: 'pending' }),
    sw('fin', [[day(1), 30]], { status: 'finished' }),
    sw('drop', [[day(1), 30]], { status: 'dropped' }),
    sw('play', [[day(1), 30]], { status: 'playing' }),
  ];
  const r = consoleListPicks(ts, {}, NOW, 30);
  assert.deepEqual(r.pick.map((t) => t.id), ['none', 'pend']);
  // Todos quedan apuntados: no se vuelven a mirar hasta otro día de consola.
  assert.equal(Object.keys(r.seen).length, 5);
});

test('quitado a mano no vuelve hasta que se juegue otro día', () => {
  const t = sw('a', [[day(1), 30]]);
  const first = consoleListPicks([t], {}, NOW, 30);
  assert.equal(first.pick.length, 1);
  assert.equal(consoleListPicks([t], first.seen, NOW, 30).pick.length, 0);
  const again = sw('a', [[day(1), 30], [day(0), 15]]);
  assert.equal(consoleListPicks([again], first.seen, NOW + DAY, 30).pick.length, 1);
});

test('lo jugado hace más de los días de «parado» no entra, sin cuenta o sin id tampoco', () => {
  assert.equal(consoleListPicks([sw('old', [[day(40), 30]])], {}, NOW, 30).pick.length, 0);
  assert.equal(consoleListPicks([{ ...sw('x', []), console: null }], {}, NOW, 30).pick.length, 0);
  assert.equal(consoleListPicks([sw('', [[day(1), 30]])], {}, NOW, 30).pick.length, 0);
  assert.equal(consoleListPicks([sw('h', [[day(1), 30]], { hidden: true })], {}, NOW, 30).pick.length, 0);
});
