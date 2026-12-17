// Pruebas de la lógica adaptativa 5×5 de las estanterías de logros.
// Se ejecutan con: node --test tests/achshelves.test.ts
import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  computeAdaptiveShelves,
  fmtRarityPct,
  pickShelfSlots,
  rarityTierOf,
  type ShelfAchItem,
} from '../src/lib/achShelves.ts';

function mk(id: string, tier: number, earned: boolean, pct: number | null = null): ShelfAchItem {
  return { id, name: id, tier, pct, earned, hidden: false };
}

test('clasifica porcentajes en las 6 rarezas', () => {
  assert.equal(rarityTierOf(1.5), 0);
  assert.equal(rarityTierOf(5.0), 1);
  assert.equal(rarityTierOf(12.0), 2);
  assert.equal(rarityTierOf(25.0), 3);
  assert.equal(rarityTierOf(50.0), 4);
  assert.equal(rarityTierOf(null), 5);
  assert.equal(rarityTierOf(undefined), 5);
  assert.equal(fmtRarityPct(3.4), '3,4 %');
});

test('0 % mantiene todas las rarezas en orden natural sin agrupar', () => {
  const items = [
    mk('c1', 0, false, 2),
    mk('u1', 1, false, 8),
    mk('r1', 2, false, 18),
    mk('p1', 3, false, 35),
    mk('m1', 4, false, 70),
  ];
  const res = computeAdaptiveShelves(items);
  assert.equal(res.mergedUntouched, false);
  assert.equal(res.shelves.length, 5);
  assert.deepEqual(
    res.shelves.map((s) => (s.type === 'tier' ? [s.tier, s.rows] : ['pool', s.rows])),
    [[0, 1], [1, 1], [2, 1], [3, 1], [4, 1]],
  );
});

test('4 azules mantienen 5 baldas; al pasar a 5 agrupa las vacías y Azul expande', () => {
  const base = [
    mk('c1', 0, false, 2), mk('c2', 0, false, 3),
    mk('u1', 1, false, 7), mk('u2', 1, false, 9),
    mk('r1', 2, false, 16), mk('r2', 2, false, 20),
    mk('p1', 3, false, 32), mk('p2', 3, false, 40),
    mk('m1', 4, true, 90), mk('m2', 4, true, 85), mk('m3', 4, true, 80), mk('m4', 4, true, 75),
    mk('m5', 4, false, 70), mk('m6', 4, false, 65), mk('m7', 4, false, 60), mk('m8', 4, false, 58),
    mk('m9', 4, false, 56), mk('m10', 4, false, 54), mk('m11', 4, false, 52), mk('m12', 4, false, 51),
  ];

  const r4 = computeAdaptiveShelves(base);
  assert.equal(r4.mergedUntouched, false);
  assert.equal(r4.shelves.length, 5);
  assert.ok(r4.shelves.every((s) => s.type === 'tier' && s.rows === 1));

  // Al desbloquear el 5.º azul, Azul necesita 2 filas y agrupa 0..3 en .pool
  base[12].earned = true;
  const r5 = computeAdaptiveShelves(base);
  assert.equal(r5.mergedUntouched, true);
  assert.equal(r5.shelves.length, 2);
  assert.equal(r5.shelves[0].type, 'tier');
  if (r5.shelves[0].type === 'tier') {
    assert.equal(r5.shelves[0].tier, 4);
    assert.equal(r5.shelves[0].rows, 3);
  }
  assert.equal(r5.shelves[1].type, 'pool');
  if (r5.shelves[1].type === 'pool') {
    assert.deepEqual(r5.shelves[1].tiers, [0, 1, 2, 3]);
    const slots = pickShelfSlots(r5.shelves[1]);
    assert.equal(slots.showL.length, 4);
    assert.equal(slots.moreN, 4);
  }
});

test('juego indie con 2 rarezas expande Azul sin +N y no estira de más', () => {
  const items = [
    mk('p1', 3, true, 32), mk('p2', 3, false, 40), mk('p3', 3, false, 45),
    mk('m1', 4, true, 90), mk('m2', 4, true, 84), mk('m3', 4, true, 78), mk('m4', 4, true, 71),
    mk('m5', 4, false, 62), mk('m6', 4, false, 55),
  ];
  const res = computeAdaptiveShelves(items);
  assert.equal(res.mergedUntouched, false);
  assert.equal(res.shelves.length, 2);
  assert.equal(res.shelves[0].rows, 1);
  assert.equal(res.shelves[1].rows, 2);
  const sBlue = pickShelfSlots(res.shelves[1]);
  assert.equal(sBlue.moreN, 0);
  assert.equal(sBlue.showE.length, 4);
  assert.equal(sBlue.showL.length, 2);
});

test('garantiza grises visibles y visibilidad del logro recién desbloqueado', () => {
  const items = Array.from({ length: 12 }, (_, i) => mk(`m${i}`, 4, i < 8, 95 - i * 3));
  const res = computeAdaptiveShelves(items);
  assert.equal(res.shelves.length, 1);
  // 12 items -> 3 rows (maxRows = 3), caben todos sin +N
  assert.equal(res.shelves[0].rows, 3);

  // Con 5 rarezas activas (1 fila cada una) y 12 comunes: 1 fila (5 huecos) -> 3 conseguidos + 1 gris + "+8"
  const full5 = [
    mk('c1', 0, true, 2),
    mk('u1', 1, true, 7),
    mk('r1', 2, true, 18),
    mk('p1', 3, true, 35),
    ...items,
  ];
  const res5 = computeAdaptiveShelves(full5);
  assert.equal(res5.shelves.length, 5);
  const blueShelf = res5.shelves[4];
  const slots = pickShelfSlots(blueShelf, 'm7');
  assert.equal(slots.showE.length, 3);
  assert.equal(slots.showL.length, 1);
  assert.equal(slots.moreN, 8);
  assert.ok(slots.showE.some((x) => x.id === 'm7'));
});

test('soporta logros sin rareza (tier 5) como balda propia', () => {
  const items = Array.from({ length: 8 }, (_, i) => mk(`nd${i}`, 5, i < 3, null));
  const res = computeAdaptiveShelves(items);
  assert.equal(res.shelves.length, 1);
  assert.equal(res.shelves[0].type, 'tier');
  if (res.shelves[0].type === 'tier') {
    assert.equal(res.shelves[0].tier, 5);
    assert.equal(res.shelves[0].rows, 2);
  }
});
