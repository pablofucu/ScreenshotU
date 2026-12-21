// Logica pura del overlay de lectura japonesa: redimensionado por 8 tiradores en %,
// posicionamiento inteligente del popover de diccionario y seleccion de primera palabra nueva.
import type { OverlayRect, ReaderLine, ThreadInfo, WordInfo } from '../lib/novel-types';
import { recommend, type Reco } from '../hook/score.ts';

export type ResizeHandle = 'move' | 'n' | 's' | 'e' | 'w' | 'nw' | 'ne' | 'sw' | 'se';

export const DEFAULT_OVERLAY_RECT: OverlayRect = {
  x: 8,
  y: 68,
  w: 84,
  h: 28,
  opacity: 0.94,
  fontSize: 36,
  locked: false,
  hoverMode: 'direct',
};

const round2 = (v: number) => Math.round(v * 100) / 100;
const clamp = (v: number, min: number, max: number) => Math.max(min, Math.min(max, v));

/** Escala visual del overlay segun la altura logica del area del juego (legible en monitor y en tele 4K). */
export function computeOverlayUiScale(gameLogicalHeight: number): number {
  if (!Number.isFinite(gameLogicalHeight) || gameLogicalHeight <= 0) return 1;
  return round2(clamp(gameLogicalHeight / 900, 1.0, 2.4));
}

export function normalizeOverlayRect(raw: Partial<OverlayRect> | null | undefined): OverlayRect {
  const b = { ...DEFAULT_OVERLAY_RECT, ...(raw ?? {}) };
  const w = clamp(Number.isFinite(b.w) ? b.w : 84, 10, 100);
  const h = clamp(Number.isFinite(b.h) ? b.h : 28, 8, 100);
  const x = clamp(Number.isFinite(b.x) ? b.x : 8, 0, Math.max(0, 100 - w));
  const y = clamp(Number.isFinite(b.y) ? b.y : 68, 0, Math.max(0, 100 - h));
  const opacity = clamp(Number.isFinite(b.opacity) ? b.opacity : 0.94, 0.15, 1.0);
  const fontSize = Math.round(clamp(Number.isFinite(b.fontSize) ? b.fontSize : 36, 18, 80));
  const hoverMode = b.hoverMode === 'shift' ? 'shift' : 'direct';
  return {
    x: round2(x),
    y: round2(y),
    w: round2(w),
    h: round2(h),
    opacity: round2(opacity),
    fontSize,
    locked: !!b.locked,
    hoverMode,
  };
}

/** Aplica arrastre libre (`move`) o cualquiera de los 8 tiradores en delta de porcentaje (`dxPct`, `dyPct`). */
export function applyBoxResize(
  start: OverlayRect,
  handle: ResizeHandle,
  dxPct: number,
  dyPct: number,
): OverlayRect {
  let { x, y, w, h } = start;
  const minW = 14;
  const minH = 10;

  if (handle === 'move') {
    x = clamp(start.x + dxPct, 0, 100 - start.w);
    y = clamp(start.y + dyPct, 0, 100 - start.h);
    return normalizeOverlayRect({ ...start, x, y });
  }

  const right = start.x + start.w;
  const bottom = start.y + start.h;

  if (handle.includes('e')) {
    w = clamp(start.w + dxPct, minW, 100 - start.x);
  }
  if (handle.includes('w')) {
    const newX = clamp(start.x + dxPct, 0, right - minW);
    w = right - newX;
    x = newX;
  }
  if (handle.includes('s')) {
    h = clamp(start.h + dyPct, minH, 100 - start.y);
  }
  if (handle.includes('n')) {
    const newY = clamp(start.y + dyPct, 0, bottom - minH);
    h = bottom - newY;
    y = newY;
  }

  return normalizeOverlayRect({ ...start, x, y, w, h });
}

export interface SimpleRect {
  left: number;
  top: number;
  width: number;
  height: number;
}

/** Calcula la posicion `(left, top)` del popover de diccionario sobre/bajo la palabra sin salirse de pantalla. */
export function placePopover(
  anchor: SimpleRect,
  popWidth: number,
  popHeight: number,
  viewW: number,
  viewH: number,
  margin = 12,
): { left: number; top: number; above: boolean } {
  const cx = anchor.left + anchor.width / 2;
  const left = clamp(cx - popWidth / 2, margin, Math.max(margin, viewW - popWidth - margin));
  const gap = 10;
  const topAbove = anchor.top - popHeight - gap;
  if (topAbove >= margin) {
    return { left: Math.round(left), top: Math.round(topAbove), above: true };
  }
  const topBelow = Math.min(viewH - popHeight - margin, anchor.top + anchor.height + gap);
  return { left: Math.round(left), top: Math.round(Math.max(margin, topBelow)), above: false };
}

/**
 * Elige la primera palabra nueva (no en `known`) con definicion en la frase actual.
 * Si todas son conocidas, cae a la primera palabra con definicion (o primera palabra de la frase).
 */
export function pickFirstNewWord(line: ReaderLine | null | undefined, known: Set<string>): WordInfo | null {
  const words = line?.words ?? [];
  if (!words.length) return null;
  const withDef = words.filter((w) => w.defs && w.defs.length > 0);
  const pool = withDef.length ? withDef : words;
  const firstNew = pool.find((w) => !known.has(w.base));
  return firstNew ?? pool[0] ?? null;
}

/** Salta a la palabra anterior o siguiente dentro de las palabras de la frase. */
export function stepWordInLine(
  line: ReaderLine | null | undefined,
  currentTok: number | null,
  dir: -1 | 1,
  known?: Set<string>,
): WordInfo | null {
  const words = line?.words ?? [];
  if (!words.length) return null;
  if (currentTok === null) {
    return known ? pickFirstNewWord(line, known) : words[0];
  }
  const idx = words.findIndex((w) => w.tok === currentTok);
  if (idx < 0) {
    return known ? pickFirstNewWord(line, known) : words[0];
  }
  return words[(idx + dir + words.length) % words.length] ?? null;
}

/** Borde derecho alcanzable del area real del juego (crucial para novelas 4:3 con pilares negros en Magpie). */
export function computeReachableRight(viewW: number, gameLogical: { x: number; w: number }): number {
  const right = gameLogical.w > 0 ? gameLogical.x + gameLogical.w : viewW;
  return Math.max(24, Math.min(viewW, right));
}

const FILE_PATH_RE = /(?:[a-z]:\\|\/[\w.-]+\/|\.(?:exe|dll|png|jpe?g|bmp|webp|ogg|wav|mp3|scb|xp3|arc|bin|dat|txt|ini|json|ks|lua)\b)/i;
const KANA_RE = /[぀-ヿㇰ-ㇿ]/;
const JP_PUNCT_RE = /[。、「」『』！？…]/;

export interface HookEval extends Reco {
  isNoise: boolean;
  isStrongDialogue: boolean;
}

/** Evalua un hilo de LunaHook descartando ruido comun (titulo de ventana, rutas de archivo, botones ASCII). */
export function evaluateHookThread(t: ThreadInfo, text: string, gameTitle?: string | null): HookEval {
  const raw = (text ?? t.last ?? '').trim();
  const compact = raw.replace(/\s+/g, '');
  if (!compact) {
    return { score: 0, level: 'none', label: 'Sin texto', why: 'Aún sin texto.', isNoise: true, isStrongDialogue: false };
  }
  if (gameTitle && compact.toLowerCase() === gameTitle.replace(/\s+/g, '').toLowerCase()) {
    return { score: 0, level: 'bad', label: 'Título', why: 'Coincide con el título de la ventana.', isNoise: true, isStrongDialogue: false };
  }
  if (FILE_PATH_RE.test(raw)) {
    return { score: 0, level: 'bad', label: 'Ruta', why: 'Parece una ruta o nombre de archivo.', isNoise: true, isStrongDialogue: false };
  }
  const r = recommend({ ...t, last: raw });
  const isNoise = r.level === 'bad' || r.level === 'none';
  const len = [...compact].length;
  const hasKana = KANA_RE.test(compact);
  const hasPunct = JP_PUNCT_RE.test(compact);
  const isStrongDialogue =
    !isNoise &&
    r.level === 'good' &&
    hasKana &&
    ((r.score >= 76 && len >= 6 && (hasPunct || t.lines >= 2)) || (r.score >= 82 && len >= 8));
  return { ...r, isNoise, isStrongDialogue };
}

/**
 * Autoseleccion silenciosa para juegos nuevos sin hook guardado:
 * elige un hilo solo cuando hay evidencia clara de dialogo japones (y no hay empate ambiguo entre dos candidatos).
 */
export function pickAutoHookThread(
  threads: ThreadInfo[],
  texts: Record<string, string>,
  cadenceOk: Record<string, boolean>,
  gameTitle?: string | null,
): ThreadInfo | null {
  const scored = threads
    .map((t) => ({ t, ev: evaluateHookThread(t, texts[t.key] ?? t.last, gameTitle) }))
    .filter((x) => !x.ev.isNoise)
    .sort((a, b) => b.ev.score - a.ev.score || b.t.lines - a.t.lines);

  if (!scored.length) return null;
  const top = scored[0];
  if (!top.ev.isStrongDialogue) return null;

  // Si hay un segundo candidato fuerte con puntuacion cercana, dejamos elegir al usuario con el badge discreto.
  const second = scored[1];
  if (second && second.ev.level === 'good' && second.ev.score >= top.ev.score - 12) {
    return null;
  }
  // Exige al menos 2 lineas con ritmo humano (>250 ms) o una frase japonesa muy clara (>=10 caracteres).
  const len = [...(texts[top.t.key] ?? top.t.last ?? '').replace(/\s+/g, '')].length;
  if ((top.t.lines >= 2 && cadenceOk[top.t.key]) || (top.ev.score >= 84 && len >= 10)) {
    return top.t;
  }
  return null;
}
