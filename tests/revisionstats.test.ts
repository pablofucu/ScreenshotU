// Arreglos de la revisión en estadísticas: cambio de hora, años de partidas, días de consola y medias.
// Se ejecutan con: node --test tests/revisionstats.test.ts
process.env.TZ = 'Europe/Madrid'; // el cambio de hora de marzo depende de la zona
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { goalTrack, readDetail, localDay } from '../src/lib/readgoals.ts';
import { playYears, titleStats, evoBuckets, yearReview } from '../src/lib/stats.ts';

const MIN = 60000;
const at = (y: number, m: number, d: number, h = 0, min = 0) => new Date(y, m - 1, d, h, min).getTime();
const noFavs = { has: () => false };
const title = (extra: Record<string, unknown> = {}) => ({ name: 'T', gameId: 'g', hidden: false, shots: [], plays: [], playSeconds: 0, sessions: 0, ...extra });
const lib = (id: string, ...titles: any[]) => ({ platforms: [{ id, name: id, titles }] }) as any;

test('addSpan: el domingo del cambio de hora de marzo, de 7:00 a 8:30 cuenta todo para el domingo', () => {
  const t = title({ plays: [[at(2026, 3, 29, 7), at(2026, 3, 29, 8, 30)]] });
  const now = at(2026, 3, 29, 20);
  const g = goalTrack('vn', 60, lib('vn', t).platforms, null, now, 4);
  assert.equal(Math.round(g.today), 90);
});

test('playYears: una partida que acaba justo a las 0:00 de año nuevo no crea un año vacío', () => {
  const t = title({ plays: [[at(2026, 12, 31, 23), at(2027, 1, 1, 0)]] });
  assert.deepEqual(playYears(lib('pc', t)), [2026]);
  const t2 = title({ plays: [[at(2026, 12, 31, 23), at(2027, 1, 1, 1)]] });
  assert.deepEqual(playYears(lib('pc', t2)), [2026, 2027]);
});

const now = at(2026, 11, 20, 20);
const sw = (extra: Record<string, unknown> = {}) => title({
  plays: [[at(2026, 11, 3, 18), at(2026, 11, 3, 19)]], playSeconds: 3600 + 150 * 60, sessions: 1,
  console: { seconds: 150 * 60, firstPlayed: null, lastPlayed: null, source: 'history', days: [[at(2026, 11, 5), 150]] },
  ...extra,
});

test('readDetail: los días de consola cuentan tiempo, pero no partidas ni horas del día', () => {
  const d = readDetail('vn', 30, lib('vn', sw()).platforms, null, now);
  assert.equal(d.year.sessions, 1);
  assert.equal(Math.round(d.hours.reduce((a, b) => a + b, 0)), 60);
  assert.equal(Math.round(d.year.min), 210);
});

test('readDetail: los días cumplidos usan la meta de cada día (historial)', () => {
  const t = title({ plays: [[at(2026, 11, 3, 18), at(2026, 11, 3, 18, 40)]] });
  const hist: Array<[number, number]> = [[0, 30]];
  assert.equal(readDetail('vn', 120, lib('vn', t).platforms, null, now).year.met, 0);
  assert.equal(readDetail('vn', 120, lib('vn', t).platforms, null, now, hist).year.met, 1);
  assert.equal(readDetail('vn', 120, lib('vn', t).platforms, null, now, hist).month.met, 1);
  assert.ok(localDay(now) > 0);
});

test('titleStats: cada día de consola es una sesión y entra en la media', () => {
  // Del núcleo llega `sessions` con el día de consola ya sumado (1 partida del PC + 1 día).
  const s = titleStats(sw({ sessions: 2 }) as any);
  assert.equal(s.sessions, 2);
  assert.equal(s.avg, (3600000 + 150 * MIN) / 2);
  assert.equal(s.longest?.ms, 3600000);
  assert.equal(titleStats(title({ plays: [[0, 600000]], playSeconds: 600, sessions: 1 }) as any).avg, 600000);
});

test('evoBuckets y yearReview: la consola cuenta como sesión pero no como récord', () => {
  const t = sw();
  const B = evoBuckets(t as any, 'year', now);
  const b = B[B.length - 1];
  assert.equal(b.ms, 3600000 + 150 * MIN);
  assert.equal(b.realMs, 3600000 + 150 * MIN);
  assert.equal(b.n, 2);
  assert.equal(b.longest, 3600000);
  const Y = yearReview(lib('switch', t), 2026, noFavs, now);
  assert.equal(Y.realMs, 3600000 + 150 * MIN);
  assert.equal(Y.n, 2);
  assert.equal(Y.ms, 3600000 + 150 * MIN);
});
