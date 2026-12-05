// Colecciones: funciones puras para ordenar sus juegos por año, sacar sus colores, sugerir grupos y montar la vista de
// capturas combinada. No tocan el estado de la app (eso está en coleccion.svelte.ts) ni los archivos de capturas.
import type { Collection, Platform, Shot, Title } from './types';
import { hexToRgb, lchToRgb, rgbToHex, rgbToLch } from './oklch.ts';
import { rng } from './rng.ts';

const EMPTY: Omit<Title, 'name' | 'cover' | 'shots' | 'id' | 'members'> = {
  hero: null, logo: null, folder: '', dir: '', hasFolder: false, gameId: null, source: null, launchable: false,
  removable: false, lastPlayed: null, playSeconds: 0, launcher: null, sessions: 0, firstPlayed: null,
  week: [0, 0, 0, 0, 0, 0, 0], plays: [], hidden: false, accent: null, accentOverride: null, sortMode: null,
};

/** Convierte `s.date` (hora local codificada como UTC) a epoch real en hora local para compararlo con `firstPlayed`. */
function shotRealMs(date: number): number {
  const u = new Date(date);
  return new Date(u.getUTCFullYear(), u.getUTCMonth(), u.getUTCDate(), u.getUTCHours(), u.getUTCMinutes(), u.getUTCSeconds(), u.getUTCMilliseconds()).getTime();
}

/** Instante de la primera captura o la primera partida de un juego (null = ninguno de los dos). */
export function firstMs(t: Title): number | null {
  let m = t.firstPlayed ?? Infinity;
  for (const s of t.shots) {
    const ms = shotRealMs(s.date);
    if (ms < m) m = ms;
  }
  return Number.isFinite(m) ? m : null;
}
/** Año de un juego: el de su fecha de lanzamiento y, si no la tiene, el de su primera captura o partida. */
export const gameYear = (t: Title): number | null => {
  if (t.release) return t.release.year;
  const ms = firstMs(t);
  return ms === null ? null : new Date(ms).getFullYear();
};
/** Clave para ordenar por fecha: la de lanzamiento (lo que falte de mes o día cuenta como el principio del año o del
 *  mes) o, si no hay, la primera captura o partida. null = sin fecha. */
export function gameDateMs(t: Title): number | null {
  const r = t.release;
  if (r) return new Date(r.year, (r.month ?? 1) - 1, r.day ?? 1).getTime();
  return firstMs(t);
}

/** Índices (en `p.titles`) de los juegos visibles de la colección, por fecha de lanzamiento (o, sin ella, de primera
 *  captura o partida) de menor a mayor (los sin fecha al final) y,
 *  a igualdad, en el orden en que están en la colección. Los juegos que ya no están en la categoría no se muestran. */
export function collItems(c: Collection, p: Platform): number[] {
  const at = new Map<string, number>();
  p.titles.forEach((t, i) => { if (!t.hidden && !t.members && t.id) at.set(t.id, i); });
  const out: Array<{ i: number; y: number; k: number }> = [];
  c.members.forEach((id, k) => {
    const i = at.get(id);
    if (i !== undefined) out.push({ i, y: gameDateMs(p.titles[i]) ?? Infinity, k });
  });
  return out.sort((a, b) => (a.y === b.y ? 0 : a.y < b.y ? -1 : 1) || a.k - b.k).map((o) => o.i);
}

/** Vista de capturas de una colección: un título virtual cuyas capturas son la unión de las de sus juegos. */
export function collectionTitle(c: Collection, titles: Title[]): Title {
  const byId = new Map<string, Title>();
  for (const t of titles) if (!t.hidden && t.id) byId.set(t.id, t);
  const members = c.members.map((id) => byId.get(id)).filter((t): t is Title => !!t);
  const shots: Shot[] = members
    .flatMap((t) => t.shots.map((x) => ({ ...x, game: t.name, gid: t.id })))
    .sort((a, b) => b.date - a.date);
  const covers = members.map((t) => t.cover ?? t.shots[0]?.path ?? null);
  return {
    ...EMPTY, id: `coll:${c.id}`, name: c.name, cover: covers.find(Boolean) ?? null, shots,
    members: members.map((t, i) => ({ id: t.id, name: t.name, cover: covers[i] })),
  };
}

/** Color de acento (`#rrggbb`) de un juego: el manual o el sacado de su arte. */
export const titleHex = (t: Title): string | null => t.accentOverride ?? t.accent?.accent.color ?? null;

/** Color automático de una colección: el tono que más se repite entre los acentos de sus portadas (en cubos de 30°),
 *  con el acento más vivo de ese cubo. null = ninguna portada tiene color. */
export function autoHex(titles: Title[]): string | null {
  const bins = new Map<number, { w: number; hex: string; c: number }>();
  for (const t of titles) {
    const hex = titleHex(t);
    const rgb = hex ? hexToRgb(hex) : null;
    if (!hex || !rgb) continue;
    const [, c, h] = rgbToLch(rgb);
    if (c < 0.04) continue;
    const b = Math.floor((((h % 360) + 360) % 360) / 30);
    const cur = bins.get(b);
    if (!cur) bins.set(b, { w: 1, hex, c });
    else { cur.w++; if (c > cur.c) { cur.hex = hex; cur.c = c; } }
  }
  let best: { w: number; hex: string } | null = null;
  for (const v of bins.values()) if (!best || v.w > best.w) best = v;
  return best ? best.hex : null;
}

/** Los dos tonos (en grados) que más se repiten entre los acentos de las portadas, en cubos de 30° (cada uno con el
 *  acento más vivo de su cubo). Con un solo tono, el segundo es el contiguo (+35°), como en `gamePair`. null = ninguna
 *  portada tiene color. */
export function topHues(titles: Title[]): [number, number] | null {
  const bins = new Map<number, { w: number; h: number; c: number }>();
  for (const t of titles) {
    const hex = titleHex(t);
    const rgb = hex ? hexToRgb(hex) : null;
    if (!rgb) continue;
    const [, c, h0] = rgbToLch(rgb);
    if (c < 0.04) continue;
    const h = ((h0 % 360) + 360) % 360;
    const b = Math.floor(h / 30);
    const cur = bins.get(b);
    if (!cur) bins.set(b, { w: 1, h, c });
    else { cur.w++; if (c > cur.c) { cur.h = h; cur.c = c; } }
  }
  const top = [...bins.values()].sort((a, b) => b.w - a.w || b.c - a.c);
  if (!top.length) return null;
  return [top[0].h, top[1] ? top[1].h : (top[0].h + 35) % 360];
}

/** Mismo tono que `hex`, pero con luz e intensidad fijas (OKLCH): así combinan aunque las portadas sean muy distintas. */
export function harmonize(hex: string, L: number, C: number): string {
  const rgb = hexToRgb(hex);
  if (!rgb) return hex;
  const [, , h] = rgbToLch(rgb);
  return rgbToHex(lchToRgb(L, C, h));
}

/** Colores armonizados de las portadas de una colección (en el orden de los juegos, sin repetir tonos casi iguales). */
export function coverColors(titles: Title[], L: number, C: number, max: number): string[] {
  const out: string[] = [];
  const hues: number[] = [];
  for (const t of titles) {
    const hex = titleHex(t);
    const rgb = hex ? hexToRgb(hex) : null;
    if (!hex || !rgb) continue;
    const [, c, h] = rgbToLch(rgb);
    if (c < 0.03) continue;
    if (hues.some((x) => Math.min(Math.abs(x - h), 360 - Math.abs(x - h)) < 14)) continue;
    hues.push(h);
    out.push(harmonize(hex, L, C));
    if (out.length >= max) break;
  }
  return out;
}

/** Prefijo común de los nombres (sin números ni signos finales): sugerencia de nombre de colección. */
export function suggestName(names: string[]): string {
  if (names.length < 2) return '';
  let p = names[0];
  for (const n of names.slice(1)) {
    let i = 0;
    while (i < p.length && i < n.length && p[i].toLowerCase() === n[i].toLowerCase()) i++;
    p = p.slice(0, i);
  }
  p = p.replace(/[\s:\-–—_.,0-9IVXivx]+$/, '').trim();
  return p.length >= 3 ? p : '';
}

const ARTICLES = new Set(['the', 'a', 'an', 'el', 'la', 'los', 'las', 'un', 'una', 'de', 'of']);
const wordsOf = (name: string) => name.toLowerCase().split(/[^\p{L}\p{N}]+/u).filter(Boolean);

/** Grupos de juegos con un comienzo en común (Trails…, Kingdom Hearts…) entre los `titles` que se pasan. */
export function suggestGroups(titles: Title[]): Array<{ name: string; ids: string[] }> {
  const groups = new Map<string, Title[]>();
  for (const t of titles) {
    const w = wordsOf(t.name).filter((x, i, a) => !(i === 0 && ARTICLES.has(x) && a.length > 1));
    const key = w[0];
    if (!key || key.length < 3) continue;
    (groups.get(key) ?? groups.set(key, []).get(key)!).push(t);
  }
  const out: Array<{ name: string; ids: string[] }> = [];
  for (const [key, list] of groups) {
    if (list.length < 2) continue;
    const name = suggestName(list.map((t) => t.name)) || key.charAt(0).toUpperCase() + key.slice(1);
    out.push({ name, ids: list.map((t) => t.id) });
  }
  return out.sort((a, b) => b.ids.length - a.ids.length || a.name.localeCompare(b.name, 'es')).slice(0, 8);
}

/** Línea de tiempo de una colección: posición horizontal de cada portada según su año. Los años seguidos se separan
 *  unos píxeles y los muy lejanos se comprimen (tope); las de año desconocido van al final, sin marca de año. */
export interface YearLayout {
  xs: number[];
  /** Primera portada de cada año (lleva la marca del año). */
  marks: boolean[];
  totalW: number;
}
const YEAR_GAP = 10, YEAR_GAP_MAX = 48, UNKNOWN_GAP = 28;
export function yearLayout(years: Array<number | null>, pitch: number, cw: number): YearLayout {
  const xs: number[] = [], marks: boolean[] = [];
  let x = 0;
  years.forEach((y, k) => {
    const prev = k > 0 ? years[k - 1] : null;
    if (k > 0 && prev !== null) {
      if (y === null) x += UNKNOWN_GAP;
      else if (y !== prev) x += Math.min(YEAR_GAP_MAX, Math.abs(y - prev) * YEAR_GAP);
    }
    xs.push(x);
    marks.push(y !== null && (k === 0 || prev !== y));
    x += pitch;
  });
  return { xs, marks, totalW: xs.length ? xs[xs.length - 1] + cw : 0 };
}

/** Degradado (`linear-gradient`) del raíl: el color de cada portada, en orden, sobre su posición. Las que no tienen
 *  color toman el de la vecina. null = ninguna tiene color. */
export function railGradient(xs: number[], cw: number, colors: Array<string | null>, totalW: number): string | null {
  const first = colors.find((c) => c);
  if (!first) return null;
  let last = first;
  const fill = colors.map((c) => (last = c ?? last));
  const stops = fill.map((c, k) => `${c} ${xs[k] + cw / 2}px`);
  return `linear-gradient(90deg,${fill[0]} 0px,${stops.join(',')},${fill[fill.length - 1]} ${totalW}px)`;
}

export interface CollShotPick {
  path: string;
  game: string;
  ti: number;
  tint: string | null;
  date: number;
}

/** Baraja un array nuevo con Fisher-Yates usando el PRNG `rand`. */
function shuffleWith<T>(arr: readonly T[], rand: () => number): T[] {
  const out = [...arr];
  for (let i = out.length - 1; i > 0; i--) {
    const j = Math.floor(rand() * (i + 1));
    [out[i], out[j]] = [out[j], out[i]];
  }
  return out;
}

/** Elige hasta `count` capturas aleatorias repartidas entre todos los juegos de la colección (round-robin con semilla). */
export function pickCollShots(
  games: Array<{ ti: number; name: string; shots: Shot[]; tint: string | null }>,
  count: number,
  seed: number,
): CollShotPick[] {
  if (count <= 0) return [];
  const withShots = games.filter((g) => g.shots.length > 0);
  if (!withShots.length) return [];
  const rand = rng(seed >>> 0);
  const pools = shuffleWith(withShots, rand).map((g) => ({
    ti: g.ti,
    name: g.name,
    tint: g.tint,
    shots: shuffleWith(g.shots, rand),
    at: 0,
  }));
  const out: CollShotPick[] = [];
  while (out.length < count) {
    let picked = false;
    for (const p of pools) {
      if (p.at >= p.shots.length) continue;
      const s = p.shots[p.at++];
      out.push({ path: s.path, game: p.name, ti: p.ti, tint: p.tint, date: s.date });
      picked = true;
      if (out.length >= count) break;
    }
    if (!picked) break;
  }
  return out;
}

/** Rango de años legible de una colección (`"2004 – 2020"`, `"2015"` o `""`). */
export function collYearSpan(years: Array<number | null>): string {
  let min = Infinity;
  let max = -Infinity;
  for (const y of years) {
    if (y === null) continue;
    if (y < min) min = y;
    if (y > max) max = y;
  }
  if (!Number.isFinite(min)) return '';
  return min === max ? String(min) : `${min} – ${max}`;
}

/** Hasta `count` capturas al azar de un solo juego; la misma semilla da la misma tanda. */
export function pickGameShots<T>(shots: readonly T[], count: number, seed: number): T[] {
  if (count <= 0 || !shots.length) return [];
  return shuffleWith(shots, rng(seed >>> 0)).slice(0, count);
}

/** Reparto de las portadas de una colección en filas para que quepan todas en `w`×`h` sin desplazar:
 *  prueba de 1 a `maxRows` filas y se queda con la que deja la portada (3:4) más grande, hasta `maxW`.
 *  `extra` es lo que ocupa bajo cada fila el raíl con su año. Por debajo de `minW` la portada no encoge más
 *  (con muchísimos juegos la zona pasa a desplazarse en vertical). */
export function collGrid(
  n: number, w: number, h: number,
  o: { gap?: number; rowGap?: number; extra?: number; maxW?: number; minW?: number; maxRows?: number } = {},
): { rows: number; perRow: number; cw: number } {
  const { gap = 12, rowGap = 14, extra = 46, maxW = 104, minW = 56, maxRows = 5 } = o;
  if (n <= 0 || w <= 0 || h <= 0) return { rows: 1, perRow: Math.max(1, n), cw: maxW };
  let best = { rows: 1, perRow: n, cw: 0 };
  for (let r = 1; r <= Math.min(maxRows, n); r++) {
    const pr = Math.ceil(n / r);
    if (Math.ceil(n / pr) < r) continue; // misma forma que con menos filas
    const byW = (w - (pr - 1) * gap) / pr;
    const byH = (((h - (r - 1) * rowGap) / r - extra) * 3) / 4;
    const cw = Math.min(maxW, byW, byH);
    if (cw > best.cw + 0.5) best = { rows: r, perRow: pr, cw };
  }
  return { ...best, cw: Math.floor(Math.max(minW, best.cw)) };
}
