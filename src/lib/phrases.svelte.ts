// Pantalla de frases (glosario) de la app principal: lista por juego con filtros y repaso SRS, manejable con el mando.
import { IS_TAURI, backend } from './backend';
import { blip } from './sound';
import { pushOverlay, popOverlay, toast, toastErr } from './controller.svelte';
import { fmtDur } from './format';
import type { Phrase, QueuedCard, QueueSummary, ReadStats } from './novel-types';

export type PhFilter = 'all' | 'starred' | 'due';
export const FILTERS: PhFilter[] = ['all', 'starred', 'due'];
export const FILTER_LABEL: Record<PhFilter, string> = { all: 'Todas', starred: 'Destacadas', due: 'Pendientes' };

export type CardFilter = 'all' | 'pending' | 'word' | 'sentence';
export const CARD_FILTERS: CardFilter[] = ['all', 'pending', 'word', 'sentence'];
export const CARD_FILTER_LABEL: Record<CardFilter, string> = {
  all: 'Todas',
  pending: 'Pendientes',
  word: 'Vocabulario',
  sentence: 'Frases',
};

export const ph = $state({
  gameId: null as string | null,
  gameName: '',
  tab: 'cards' as 'cards' | 'phrases',
  items: [] as Phrase[],
  cards: [] as QueuedCard[],
  cardRow: 0,
  cardFilter: 'all' as CardFilter,
  cardSummary: { pending: 0, synced: 0, error: 0, total: 0, words: 0, sentences: 0 } as QueueSummary,
  syncing: false,
  row: 0,
  filter: 'all' as PhFilter,
  mode: 'list' as 'list' | 'review',
  queue: [] as Phrase[],
  qi: 0,
  revealed: false,
  media: '',
  due: 0,
  furi: true,
  /** Resumen de lectura del juego (o de todos); null = sin datos o sin soporte. */
  stats: null as ReadStats | null,
});

/* ---------- acceso al nucleo (o simulado en el navegador) ---------- */
const MOCK: Phrase[] = [
  ['窓の外では、雪が音もなく降り続いていた。', null, 'Fuera de la ventana, la nieve seguía cayendo sin hacer ruido.', true],
  ['明日、駅まで一緒に行ってくれないかな', '美雪', '¿Me acompañarías mañana hasta la estación?', false],
  ['うん、起きてるよ。寒いから、早めに出よう。', '僕', null, false],
].map(([text, who, tr, star], i) => ({
  id: `mock${i}`, gameId: 'mock', gameName: 'Juego de ejemplo', who: who as string | null, text: text as string,
  toks: [{ parts: [[text as string, null]], pos: 'x' as const }], words: [], grammar: [], context: [],
  createdAt: Date.now() - i * 864e5, lastSeenAt: Date.now() - i * 864e5, seen: 1 + i, translation: tr as string | null, explanation: null,
  starred: !!star, note: '', tags: [], shot: null, audio: null, synth: null, ankiNoteId: null,
  review: { due: i === 2 ? Date.now() + 864e5 : 0, intervalDays: 0, ease: 2.5, reps: 0, lapses: 0 },
}));

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!IS_TAURI) {
    const f = (args?.filter ?? {}) as { starred?: boolean; due?: boolean };
    if (cmd === 'phrases_list') return MOCK.filter((p) => (!f.starred || p.starred) && (!f.due || p.review.due <= Date.now())) as T;
    if (cmd === 'phrases_due_count') return MOCK.filter((p) => p.review.due <= Date.now()).length as T;
    if (cmd === 'phrases_media_dir') return '' as T;
    if (cmd === 'readstats_get') {
      const t = { lines: 540, chars: 15200, activeMs: 4.1 * 3600e3, phrases: 3, cph: 3700, days: 6 };
      return { today: 0, total: t, games: [], days: [], weeks: [], streak: 3, bestStreak: 5, charsPerDay: 2500, knownTotal: 120, knownDated: 40 } as T;
    }
    if (cmd === 'phrases_grade') {
      const p = MOCK.find((x) => x.id === args?.id)!;
      p.review.due = Date.now() + 864e5 * ([0.01, 1, 3, 4][args?.gradeN as number] ?? 1);
      return p as T;
    }
    if (cmd === 'phrases_update') {
      const p = MOCK.find((x) => x.id === args?.id)!;
      Object.assign(p, args?.patch as object);
      return p as T;
    }
    if (cmd === 'anki_queue_list') return [] as T;
    if (cmd === 'anki_queue_summary') return { pending: 0, synced: 0, error: 0, total: 0, words: 0, sentences: 0 } as T;
    if (cmd === 'anki_sync_now') return { synced: 0, failed: 0, remaining: 0, ankiwebSynced: true, message: 'Cola sincronizada (demo).' } as T;
    if (cmd === 'anki_queue_delete' || cmd === 'anki_queue_requeue') return true as T;
    return null as T;
  }
  const { invoke } = await import('./ipc');
  return invoke<T>(cmd, args);
}

const filterArg = () => (ph.filter === 'starred' ? { starred: true } : ph.filter === 'due' ? { due: true } : {});

let phSeq = 0;

export async function reloadPhrases() {
  const seq = ++phSeq;
  const gameId = ph.gameId;
  const filter = filterArg();
  try {
    const [items, due] = await Promise.all([
      call<Phrase[]>('phrases_list', { gameId, filter }),
      call<number>('phrases_due_count', { gameId }),
    ]);
    if (seq !== phSeq) return;
    ph.items = items;
    ph.due = due;
  } catch (e) {
    if (seq !== phSeq) return;
    toastErr('No se pudieron cargar las frases', e, 3200);
  }
  if (seq === phSeq) ph.row = Math.max(0, Math.min(ph.row, ph.items.length - 1));
}

export async function reloadCards() {
  const gameId = ph.gameId;
  const status = ph.cardFilter === 'pending' ? 'pending' : null;
  const kind = ph.cardFilter === 'word' || ph.cardFilter === 'sentence' ? ph.cardFilter : null;
  try {
    const [cards, summary] = await Promise.all([
      call<QueuedCard[]>('anki_queue_list', { gameId, status, kind }),
      call<QueueSummary>('anki_queue_summary', { gameId }),
    ]);
    ph.cards = cards ?? [];
    ph.cardSummary = summary ?? { pending: 0, synced: 0, error: 0, total: 0, words: 0, sentences: 0 };
    ph.cardRow = Math.max(0, Math.min(ph.cardRow, ph.cards.length - 1));
  } catch (e) {
    toastErr('No se pudo cargar la cola de Anki', e, 3000);
  }
}

export async function syncCardsNow() {
  if (ph.syncing) return;
  ph.syncing = true;
  toast('Sincronizando cola con Anki y AnkiWeb…', 2600);
  try {
    const rep = await call<{ synced: number; failed: number; remaining: number; message: string }>('anki_sync_now');
    toast(rep?.message || 'Sincronización terminada', 3200);
    await Promise.all([reloadCards(), reloadPhrases()]);
  } catch (e) {
    toastErr('No se pudo sincronizar con Anki', e, 4200);
  } finally {
    ph.syncing = false;
  }
}

export async function deleteQueuedCard(id: string) {
  try {
    await call<boolean>('anki_queue_delete', { id });
    await reloadCards();
    blip(620);
  } catch (e) {
    toastErr('No se pudo borrar la tarjeta', e, 3000);
  }
}

export async function requeueCard(id: string) {
  try {
    await call<boolean>('anki_queue_requeue', { id });
    await reloadCards();
    toast('Tarjeta marcada para volver a sincronizar', 2200);
    blip(1100);
  } catch (e) {
    toastErr('No se pudo re-encolar la tarjeta', e, 3000);
  }
}

export function playCardAudio(c: QueuedCard | undefined) {
  const u = mediaUrl(c?.audio ?? null);
  if (!u) { toast('Esta tarjeta no tiene audio', 1800); return; }
  player?.pause();
  player = new Audio(u);
  void player.play().catch(() => toast('No se pudo reproducir el audio', 2200));
}

export function setPhrasesTab(tab: 'cards' | 'phrases') {
  ph.tab = tab;
  blip(980);
  if (tab === 'cards') void reloadCards();
  else void reloadPhrases();
}

export function pickCardRow(i: number) {
  ph.cardRow = i;
}

/** Abre las frases y cola de Anki de un juego (`gameId` = null: de todos). Con `review`, empieza directamente el repaso. */
export async function openPhrases(gameId: string | null, gameName: string, review = false) {
  ph.gameId = gameId;
  ph.gameName = gameName;
  ph.row = 0;
  ph.cardRow = 0;
  ph.filter = 'all';
  ph.cardFilter = 'all';
  ph.mode = 'list';
  try { ph.media = await call<string>('phrases_media_dir'); } catch { ph.media = ''; }
  await Promise.all([reloadPhrases(), reloadCards()]);
  ph.tab = review ? 'phrases' : (ph.cardSummary.total > 0 ? 'cards' : 'phrases');
  try { ph.stats = await call<ReadStats>('readstats_get', { gameId }); } catch { ph.stats = null; }
  pushOverlay('phrases');
  blip(1320);
  if (review) await startReview();
}

export async function startReview() {
  let due: Phrase[] = [];
  try { due = await call<Phrase[]>('phrases_list', { gameId: ph.gameId, filter: { due: true } }); } catch { /* */ }
  if (!due.length) { toast('No hay frases pendientes de repaso ahora mismo', 2600); blip(520); return; }
  due.sort((a, b) => a.review.due - b.review.due);
  ph.queue = due;
  ph.qi = 0;
  ph.revealed = false;
  ph.mode = 'review';
  blip(1320);
}

export const mediaUrl = (file: string | null) => (file && ph.media ? backend.fullUrl(`${ph.media}/${file}`) : '');
let player: HTMLAudioElement | null = null;
/** Para el audio al salir de la revisión o de Frases. */
function stopAudio() { player?.pause(); }
export function playAudio(p: Phrase | undefined) {
  const f = p?.audio ?? p?.synth ?? null;
  const u = mediaUrl(f);
  if (!u) { toast('Esta frase no tiene audio', 1800); return; }
  player?.pause();
  player = new Audio(u);
  void player.play().catch(() => toast('No se pudo reproducir el audio', 2200));
}

let grading = false;
async function grade(n: 0 | 1 | 2 | 3) {
  const p = ph.queue[ph.qi];
  if (!p || grading) return;
  grading = true;
  try { await call('phrases_grade', { gameId: p.gameId, id: p.id, gradeN: n }); } catch (e) { toastErr('No se pudo guardar la nota', e, 3200); }
  grading = false;
  ph.qi++;
  ph.revealed = false;
  blip(n === 0 ? 520 : 1000 + n * 200);
  if (ph.qi >= ph.queue.length) { await reloadPhrases(); }
}

async function toggleStar() {
  const p = ph.items[ph.row];
  if (!p) return;
  try { await call('phrases_update', { gameId: p.gameId, id: p.id, patch: { starred: !p.starred } }); } catch (e) { toastErr('No se pudo marcar la frase', e, 3200); return; }
  await reloadPhrases();
  blip(1320);
}

export function phrasesCmd(c: string) {
  if (ph.mode === 'review') {
    const done = ph.qi >= ph.queue.length;
    if (c === 'b' || (done && c === 'a')) { stopAudio(); ph.mode = 'list'; void reloadPhrases(); blip(520); return; }
    if (done) return;
    if (!ph.revealed) {
      if (c === 'a') { ph.revealed = true; blip(1320); }
      else if (c === 'rb') playAudio(ph.queue[ph.qi]);
      else if (c === 'y') { ph.furi = !ph.furi; blip(880); }
      return;
    }
    if (c === 'x') void grade(0);
    else if (c === 'lb') void grade(1);
    else if (c === 'a') void grade(2);
    else if (c === 'y') void grade(3);
    else if (c === 'rb') playAudio(ph.queue[ph.qi]);
    return;
  }
  if (ph.tab === 'cards') {
    if (c === 'up') { ph.cardRow = Math.max(0, ph.cardRow - 1); blip(880); }
    else if (c === 'down') { ph.cardRow = Math.min(ph.cards.length - 1, ph.cardRow + 1); blip(880); }
    else if (c === 'lb' || c === 'rb') setPhrasesTab('phrases');
    else if (c === 'a') void syncCardsNow();
    else if (c === 'x') {
      const sel = ph.cards[ph.cardRow];
      if (sel) {
        if (sel.status === 'pending') void deleteQueuedCard(sel.id);
        else void requeueCard(sel.id);
      }
    } else if (c === 'y') {
      ph.cardFilter = CARD_FILTERS[(CARD_FILTERS.indexOf(ph.cardFilter) + 1) % CARD_FILTERS.length];
      ph.cardRow = 0;
      void reloadCards();
      blip(1000);
    } else if (c === 'lt' || c === 'rt') playCardAudio(ph.cards[ph.cardRow]);
    else if (c === 'b' || c === 'menu') { stopAudio(); popOverlay(); blip(520); }
    return;
  }
  if (c === 'up') { ph.row = Math.max(0, ph.row - 1); blip(880); }
  else if (c === 'down') { ph.row = Math.min(ph.items.length - 1, ph.row + 1); blip(880); }
  else if (c === 'lb' || c === 'rb') setPhrasesTab('cards');
  else if (c === 'a') void startReview();
  else if (c === 'x') void toggleStar();
  else if (c === 'y') { ph.filter = FILTERS[(FILTERS.indexOf(ph.filter) + 1) % FILTERS.length]; ph.row = 0; void reloadPhrases(); blip(1000); }
  else if (c === 'lt' || c === 'rt') playAudio(ph.items[ph.row]);
  else if (c === 'b' || c === 'menu') { stopAudio(); popOverlay(); blip(520); }
}

export const closePhrases = () => phrasesCmd('b');
export function pickRow(i: number) { ph.row = i; }
export function reviewReveal() { phrasesCmd('a'); }

/** Resumen corto de lectura para la cabecera de la pantalla de frases (null si aun no hay lectura registrada). */
export function readSummary(): string | null {
  const s = ph.stats;
  if (!s || !s.total.chars) return null;
  const n = (x: number) => x.toLocaleString('es-ES');
  const parts = [`${n(s.total.chars)} caracteres`, fmtDur(Math.round(s.total.activeMs / 1000))];
  if (s.total.cph) parts.push(`${n(s.total.cph)} car/h`);
  if (s.streak > 1) parts.push(`racha de ${s.streak} días`);
  return parts.join(' · ');
}
