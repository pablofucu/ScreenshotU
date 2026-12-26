// Helpers puros para el gráfico de traducción v2 (paleta oficial de 8 colores, inyección local de furigana y layout).
import type {
  ArcColor,
  BandKind,
  GraphBand,
  GraphChunk,
  GraphColor,
  GraphDecomp,
  GraphGroup,
  ParticleColor,
  Tok,
  TranslationGraph,
} from '../lib/novel-types';

/** Paleta maestra oficial (Modo Claro, alto contraste legible a distancia de tele). */
export const GRAPH_COLORS: Record<GraphColor, string> = {
  base: '#334155',
  voice: '#0284c7',
  voice2: '#4f46e5',
  desire: '#7c3aed',
  neg: '#e11d48',
  past: '#d97706',
  tone: '#ea580c',
  focus: '#059669',
};

/** Colores de banda por función de frase (`kind`). */
export const BAND_COLORS: Record<BandKind, string> = {
  main: '#2563eb',
  contrast: '#ea580c',
  result: '#059669',
  thought: '#7c3aed',
  question: '#0891b2',
  intense: '#e11d48',
};

export function colorHex(key: GraphColor | ParticleColor | ArcColor | string | null | undefined, fallback = GRAPH_COLORS.base): string {
  if (!key) return fallback;
  return (GRAPH_COLORS as Record<string, string>)[key] ?? fallback;
}

export function bandColorHex(kind: BandKind | string | null | undefined): string {
  if (!kind) return BAND_COLORS.main;
  return (BAND_COLORS as Record<string, string>)[kind] ?? BAND_COLORS.main;
}

export function escHtml(s: string): string {
  return s
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

/** Convierte `**...**` en `<span class="hl">...</span>` para el dif de color sincronizado JP ⇄ ES (Diseño A). */
export function renderDiffEsHtml(s: string): string {
  return escHtml(s).replace(/\*\*(.+?)\*\*/g, '<span class="hl">$1</span>');
}

/** Convierte `**...**` en `<strong>...</strong>` para explicaciones y notas rápidas. */
export function renderWhyHtml(s: string): string {
  return escHtml(s).replace(/\*\*(.+?)\*\*/g, '<strong>$1</strong>');
}

/** Resalta la ocurrencia del verbo dentro de `band.raw` en la franja superior de Pantalla 2. */
export function highlightSourceHtml(raw: string, word: string): string {
  if (!word) return escHtml(raw);
  const idx = raw.indexOf(word);
  if (idx < 0) return escHtml(raw);
  return `${escHtml(raw.slice(0, idx))}<mark>${escHtml(word)}</mark>${escHtml(raw.slice(idx + word.length))}`;
}

export interface FuriganaEntry {
  base: string;
  rt: string;
}

/** Extrae un mapa ordenado (claves más largas primero) de secuencias kanji → lectura desde `line.toks`. */
export function buildFuriganaMap(toks?: Tok[]): FuriganaEntry[] {
  if (!toks?.length) return [];
  const seen = new Map<string, string>();
  for (const t of toks) {
    for (const [base, rt] of t.parts) {
      if (!base || !rt || base === rt) continue;
      if (!seen.has(base)) seen.set(base, rt);
    }
  }
  return [...seen.entries()]
    .map(([base, rt]) => ({ base, rt }))
    .sort((a, b) => b.base.length - a.base.length);
}

/**
 * Inyecta `<ruby>漢字<rt>かんじ</rt></ruby>` en `jp` usando únicamente las lecturas locales del tokenizador.
 * No depende de la IA ni consume tokens extra.
 */
export function injectFuriganaHtml(jp: string, map: FuriganaEntry[], enabled: boolean): string {
  if (!enabled || !map.length || !jp) return escHtml(jp);
  let out = '';
  let i = 0;
  while (i < jp.length) {
    let matched: FuriganaEntry | null = null;
    for (const entry of map) {
      if (jp.startsWith(entry.base, i)) {
        matched = entry;
        break;
      }
    }
    if (matched) {
      out += `<ruby>${escHtml(matched.base)}<rt>${escHtml(matched.rt)}</rt></ruby>`;
      i += matched.base.length;
    } else {
      out += escHtml(jp[i]);
      i += 1;
    }
  }
  return out;
}

export interface VerbEntry {
  key: string;
  bandIdx: number;
  band: GraphBand;
  chunk: GraphChunk;
  decomp: GraphDecomp;
}

export interface GraphLayoutInfo {
  verbs: VerbEntry[];
  quickNotes: Array<{ band: GraphBand; note: string }>;
  isSplitMode: boolean;
  useSideLayout: boolean;
  singleVerb: VerbEntry | null;
  inlineVerbs: VerbEntry[];
}

/** Decide automáticamente 1 pantalla (apilada, multi-columna compacta o lateral) vs 2 pantallas (Mapa + Verbos). */
export function analyzeGraphLayout(graph: TranslationGraph): GraphLayoutInfo {
  const verbs: VerbEntry[] = [];
  const quickNotes: Array<{ band: GraphBand; note: string }> = [];

  graph.bands.forEach((band, bandIdx) => {
    band.chunks.forEach((chunk) => {
      if (chunk.decomp && chunk.decomp.pieces.length > 0) {
        verbs.push({
          key: `b${bandIdx}-c${chunk.id}`,
          bandIdx,
          band,
          chunk,
          decomp: chunk.decomp,
        });
      }
    });
    for (const note of band.notes ?? []) {
      if (note.trim()) quickNotes.push({ band, note });
    }
  });

  const hasMultipleBands = graph.bands.length > 1;
  const maxPieces = verbs.reduce((m, v) => Math.max(m, v.decomp.pieces.length), 0);

  // En 1 sola banda, si los verbos caben bien en la misma pantalla los mostramos inline sin obligar a abrir Pantalla 2:
  // - 1 verbo (cualquier nº de capas; con >= 5 capas pasa a diseño lateral izquierda/derecha)
  // - 2 verbos de hasta 4 capas cada uno (en 2 columnas bajo la banda única)
  // - 3 verbos compactos de hasta 3 capas cada uno (en 3 columnas bajo la banda única)
  // En el resto (varias bandas con verbos, o varios verbos largos) → 2 pantallas (Mapa + Verbos).
  const fitsInlineSingleBand =
    !hasMultipleBands &&
    (verbs.length === 1 ||
      (verbs.length === 2 && maxPieces <= 4) ||
      (verbs.length === 3 && maxPieces <= 3));

  const isSplitMode = verbs.length > 0 && !fitsInlineSingleBand;
  const inlineVerbs = !isSplitMode ? verbs : [];
  const singleVerb = inlineVerbs.length === 1 ? inlineVerbs[0] : null;
  const useSideLayout = !!singleVerb && singleVerb.decomp.pieces.length >= 5;

  return { verbs, quickNotes, isSplitMode, useSideLayout, singleVerb, inlineVerbs };
}

export type BandRowNode =
  | { type: 'group'; group: GraphGroup; chunks: GraphChunk[] }
  | { type: 'chunk'; chunk: GraphChunk };

/** Agrupa chunks contiguos que comparten el mismo `group` id en una caja envolvente. */
export function groupBandChunks(band: GraphBand): BandRowNode[] {
  const byId = new Map<number, GraphGroup>();
  for (const g of band.groups ?? []) byId.set(g.id, g);
  const out: BandRowNode[] = [];
  const chunks = band.chunks ?? [];
  let i = 0;
  while (i < chunks.length) {
    const ch = chunks[i];
    if (ch.group !== null && ch.group !== undefined && byId.has(ch.group)) {
      const gId = ch.group;
      const group = byId.get(gId)!;
      const items: GraphChunk[] = [];
      while (i < chunks.length && chunks[i].group === gId) {
        items.push(chunks[i]);
        i++;
      }
      out.push({ type: 'group', group, chunks: items });
    } else {
      out.push({ type: 'chunk', chunk: ch });
      i++;
    }
  }
  return out;
}

/** Cuenta el texto acumulado de piezas anteriores para cada paso de Diseño A. */
export function buildFlowSteps(decomp: GraphDecomp): Array<{
  idx: number;
  prevJp: string;
  piece: GraphDecomp['pieces'][number];
  isFinal: boolean;
}> {
  let acc = '';
  return decomp.pieces.map((piece, idx) => {
    const prevJp = acc;
    acc += piece.jp;
    return {
      idx,
      prevJp,
      piece,
      isFinal: idx === decomp.pieces.length - 1,
    };
  });
}
