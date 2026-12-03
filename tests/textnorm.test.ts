import test from 'node:test';
import assert from 'node:assert/strict';
import { nameMatches, normText } from '../src/lib/textnorm.ts';

test('la búsqueda ignora acentos y mayúsculas', () => {
  assert.ok(nameMatches('Pokémon Escarlata', 'pokemon'));
  assert.ok(nameMatches('Pokemon', 'POKÉMON'));
  assert.ok(nameMatches('Zelda', '  zel '));
  assert.ok(!nameMatches('Zelda', 'mario'));
});

test('el ancho completo se normaliza', () => {
  assert.equal(normText('ＺＥＬＤＡ'), 'zelda');
  assert.ok(nameMatches('ＦＦ７ Remake', 'ff7'));
});
