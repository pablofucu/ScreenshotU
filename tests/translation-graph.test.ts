// Pruebas unitarias de los helpers puros del gráfico de traducción v2.
// Ejecutar con: node --test tests/translation-graph.test.ts
import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  BAND_COLORS,
  GRAPH_COLORS,
  analyzeGraphLayout,
  buildFlowSteps,
  buildFuriganaMap,
  groupBandChunks,
  highlightSourceHtml,
  injectFuriganaHtml,
  renderDiffEsHtml,
  renderWhyHtml,
} from '../src/reader/translation-graph.ts';
import type { GraphBand, GraphChunk, TranslationGraph, Tok } from '../src/lib/novel-types.ts';

function mkChunk(overrides: Partial<GraphChunk> = {}): GraphChunk {
  return {
    id: 0,
    jp: '昨日',
    omitted: false,
    omitted_es: null,
    particle: null,
    particle_color: null,
    color: 'base',
    gloss: 'ayer',
    explain: null,
    group: null,
    target: null,
    rel: null,
    arc_color: null,
    core: false,
    decomp: null,
    ...overrides,
  };
}

test('paleta maestra oficial tiene los 8 colores y las 6 bandas exactas', () => {
  assert.equal(GRAPH_COLORS.base, '#334155');
  assert.equal(GRAPH_COLORS.voice, '#0284c7');
  assert.equal(GRAPH_COLORS.voice2, '#4f46e5');
  assert.equal(GRAPH_COLORS.desire, '#7c3aed');
  assert.equal(GRAPH_COLORS.neg, '#e11d48');
  assert.equal(GRAPH_COLORS.past, '#d97706');
  assert.equal(GRAPH_COLORS.tone, '#ea580c');
  assert.equal(GRAPH_COLORS.focus, '#059669');
  assert.equal(BAND_COLORS.main, '#2563eb');
  assert.equal(BAND_COLORS.question, '#0891b2');
});

test('injectFuriganaHtml añade ruby local sin tocar hiragana ni escapar mal HTML', () => {
  const toks: Tok[] = [
    { parts: [['昨日', 'きのう']], pos: 'n' },
    { parts: [['本当', 'ほんとう'], ['のこと', null]], pos: 'n' },
    { parts: [['言', 'い'], ['えなかった', null]], pos: 'v' },
  ];
  const map = buildFuriganaMap(toks);
  assert.equal(injectFuriganaHtml('本当のこと', map, true), '<ruby>本当<rt>ほんとう</rt></ruby>のこと');
  assert.equal(injectFuriganaHtml('言え', map, true), '<ruby>言<rt>い</rt></ruby>え');
  assert.equal(injectFuriganaHtml('本当のこと', map, false), '本当のこと');
  assert.equal(injectFuriganaHtml('<script>', map, true), '&lt;script&gt;');
});

test('renderDiffEsHtml, renderWhyHtml y highlightSourceHtml formatean de forma segura', () => {
  assert.equal(renderDiffEsHtml('**no pude** decir <nada>'), '<span class="hl">no pude</span> decir &lt;nada&gt;');
  assert.equal(renderWhyHtml('De **なる** (ponerse)'), 'De <strong>なる</strong> (ponerse)');
  assert.equal(highlightSourceHtml('昨日言えなかったよ', '言えなかった'), '昨日<mark>言えなかった</mark>よ');
});

test('analyzeGraphLayout decide 1 pantalla apilada, 1 pantalla lateral (5+ capas) o 2 pantallas', () => {
  const mkPieces = (n: number) =>
    Array.from({ length: n }, (_, i) => ({
      jp: `p${i}`,
      color: 'base' as const,
      mini: 'm',
      kind: 'k',
      hint: 'h',
      es: '**x**',
      why: 'w',
    }));

  const band1 = (pieces: number): GraphBand => ({
    id: '1',
    kind: 'main',
    role: 'Idea central',
    raw: 'test',
    es: 'prueba',
    groups: [],
    chunks: [mkChunk({ id: 0, core: true, decomp: { base_jp: 'b', base_es: 'e', pieces: mkPieces(pieces) } })],
    notes: [],
  });

  // 1 frase + verbo 4 capas -> 1 pantalla apilada
  const g4: TranslationGraph = { version: 2, translation: 't', scene: 's', bands: [band1(4)] };
  const l4 = analyzeGraphLayout(g4);
  assert.equal(l4.isSplitMode, false);
  assert.equal(l4.useSideLayout, false);
  assert.ok(l4.singleVerb);

  // 1 frase + verbo 6 capas -> 1 pantalla lateral
  const g6: TranslationGraph = { version: 2, translation: 't', scene: 's', bands: [band1(6)] };
  const l6 = analyzeGraphLayout(g6);
  assert.equal(l6.isSplitMode, false);
  assert.equal(l6.useSideLayout, true);

  // 2 frases con verbos -> 2 pantallas
  const gSplit: TranslationGraph = { version: 2, translation: 't', scene: 's', bands: [band1(3), band1(3)] };
  const lSplit = analyzeGraphLayout(gSplit);
  assert.equal(lSplit.isSplitMode, true);
  assert.equal(lSplit.verbs.length, 2);

  // Flujo acumulado
  const steps = buildFlowSteps({ base_jp: '言う', base_es: 'decir', pieces: mkPieces(3) });
  assert.deepEqual(
    steps.map((s) => [s.prevJp, s.piece.jp, s.isFinal]),
    [
      ['', 'p0', false],
      ['p0', 'p1', false],
      ['p0p1', 'p2', true],
    ],
  );
});

test('groupBandChunks agrupa chunks contiguos de un mismo grupo en caja envolvente', () => {
  const band: GraphBand = {
    id: '1',
    kind: 'main',
    role: 'Idea central',
    raw: '昨日駅で会った先輩に',
    es: 'al senpai',
    groups: [{ id: 0, kind: 'desc', label: 'Describe a 先輩' }],
    chunks: [
      mkChunk({ id: 0, omitted: true, group: null }),
      mkChunk({ id: 1, jp: '昨日', group: 0 }),
      mkChunk({ id: 2, jp: '駅', group: 0 }),
      mkChunk({ id: 3, jp: '先輩', group: null }),
    ],
    notes: [],
  };
  const nodes = groupBandChunks(band);
  assert.equal(nodes.length, 3);
  assert.equal(nodes[0].type, 'chunk');
  assert.equal(nodes[1].type, 'group');
  if (nodes[1].type === 'group') {
    assert.equal(nodes[1].chunks.length, 2);
    assert.equal(nodes[1].group.label, 'Describe a 先輩');
  }
  assert.equal(nodes[2].type, 'chunk');
});
