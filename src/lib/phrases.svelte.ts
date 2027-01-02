// Pantalla de estudio de frases y cola de Anki de la app principal: salud del motor neural local,
// puente Multi-PC -> AnkiWeb, filtros por estado/audio, vista previa rica y repaso SRS con mando.
import { IS_TAURI, backend } from './backend';
import { blip } from './sound';
import { pushOverlay, popOverlay, toast, toastErr } from './controller.svelte';
import { fmtDur } from './format';
import type { AudioEngineStatus, AudioSessionDiag, Phrase, QueuedCard, QueueSummary, ReadStats } from './novel-types';

export type PhFilter = 'all' | 'starred' | 'due';
export const FILTERS: PhFilter[] = ['all', 'starred', 'due'];
export const FILTER_LABEL: Record<PhFilter, string> = { all: 'Todas', starred: 'Destacadas', due: 'Pendientes' };

export type CardFilter = 'all' | 'pending' | 'noaudio' | 'error' | 'word' | 'sentence';
export const CARD_FILTERS: CardFilter[] = ['all', 'pending', 'noaudio', 'error', 'word', 'sentence'];
export const CARD_FILTER_LABEL: Record<CardFilter, string> = {
  all: 'Todas',
  pending: 'Pendientes',
  noaudio: 'Sin audio',
  error: 'Error',
  word: 'Vocabulario',
  sentence: 'Frases',
};

export interface CardFilterCounts {
  all: number;
  pending: number;
  noaudio: number;
  error: number;
  word: number;
  sentence: number;
  withAudio: number;
  synced: number;
}

const EMPTY_COUNTS: CardFilterCounts = {
  all: 0,
  pending: 0,
  noaudio: 0,
  error: 0,
  word: 0,
  sentence: 0,
  withAudio: 0,
  synced: 0,
};

export const ph = $state({
  gameId: null as string | null,
  gameName: '',
  tab: 'cards' as 'cards' | 'phrases',
  items: [] as Phrase[],
  allCards: [] as QueuedCard[],
  cards: [] as QueuedCard[],
  cardCounts: { ...EMPTY_COUNTS } as CardFilterCounts,
  cardRow: 0,
  cardFilter: 'all' as CardFilter,
  cardSummary: { pending: 0, synced: 0, error: 0, total: 0, words: 0, sentences: 0 } as QueueSummary,
  localUnsyncedCount: 0,
  syncing: false,
  row: 0,
  filter: 'all' as PhFilter,
  mode: 'list' as 'list' | 'review',
  queue: [] as Phrase[],
  qi: 0,
  revealed: false,
  media: '',
  localMedia: '',
  due: 0,
  furi: true,
  /** Resumen de lectura del juego (o de todos); null = sin datos o sin soporte. */
  stats: null as ReadStats | null,
  /** Salud del motor neural de audio en ESTE equipo (siempre local). */
  engine: null as AudioEngineStatus | null,
  /** Diagnóstico del búfer WASAPI en este equipo (si hay novela activa). */
  diag: null as AudioSessionDiag | null,
  /** Nombre del PC principal cuando este equipo corre como PC cliente; null en el PC principal. */
  hostName: null as string | null,
  /** Estado de AnkiConnect en el PC principal. */
  ankiOk: false,
  ankiError: '',
  /** ID de tarjeta o frase cuyo audio está reproduciéndose ahora mismo. */
  playingId: null as string | null,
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

const MOCK_CARDS: QueuedCard[] = [
  {
    id: 'mock-c1',
    gameId: 'mock',
    gameName: 'Summer Pockets Sunnyside Stories',
    phraseId: 'mock0',
    kind: 'word',
    deck: 'Japonés::Vocabulario',
    model: 'Visor · Japonés',
    wordBase: '夫婦',
    wordTok: 2,
    word: {
      tok: 2,
      surface: '夫婦',
      base: '夫婦',
      pos: 'n',
      defs: [{ term: '夫婦', reading: 'ふうふ', dict: 'JMdict', senses: [{ tags: ['n'], glosses: ['matrimonio', 'pareja casada'] }] }],
      freq: 1420,
      kanji: [],
    },
    who: '鴎',
    text: '「若い夫婦……パパとママがここにきて、これを買った……？」',
    toks: [{ parts: [['「', null], ['若', 'わか'], ['い', null], ['夫婦', 'ふうふ'], ['……', null]], pos: 'n' }],
    words: [],
    grammar: [],
    translation: '¿Una pareja joven…? ¿Papá y mamá vinieron aquí y compraron esto…?',
    explanation: null,
    graph: null,
    shot: null,
    audio: 'audio-mock.mp3',
    audioKind: 'clip',
    wordHint: true,
    note: '',
    tags: ['visor-lectura', 'tipo::vocabulario', 'novela::Summer_Pockets'],
    status: 'pending',
    ankiNoteId: null,
    lastError: null,
    createdAt: Date.now() - 3600e3,
    updatedAt: Date.now() - 3600e3,
    syncedAt: null,
  },
  {
    id: 'mock-c2',
    gameId: 'mock',
    gameName: 'Summer Pockets Sunnyside Stories',
    phraseId: 'mock1',
    kind: 'sentence',
    deck: 'Japonés::Frases',
    model: 'Visor · Japonés',
    wordBase: null,
    wordTok: null,
    word: null,
    who: '鞄屋の店長',
    text: '「おたからをさがしてる？？？ほっほう。それは、子宝のことかの」',
    toks: [{ parts: [['「おたからをさがしてる？？？ほっほう。それは、', null], ['子宝', 'こだから'], ['のことかの」', null]], pos: 'x' }],
    words: [],
    grammar: [],
    translation: '¿Buscando un tesoro??? Vaya, vaya. ¿Te refieres a un tesoro de hijos, acaso?',
    explanation: null,
    graph: null,
    shot: null,
    audio: null,
    audioKind: 'none',
    wordHint: false,
    note: '',
    tags: ['visor-lectura', 'tipo::frase', 'novela::Summer_Pockets'],
    status: 'pending',
    ankiNoteId: null,
    lastError: null,
    createdAt: Date.now() - 7200e3,
    updatedAt: Date.now() - 7200e3,
    syncedAt: null,
  },
];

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
    if (cmd === 'anki_queue_list') return MOCK_CARDS as T;
    if (cmd === 'anki_queue_summary') return { pending: 2, synced: 0, error: 0, total: 2, words: 1, sentences: 1 } as T;
    if (cmd === 'anki_test') return { ok: true, decks: ['Japonés::Vocabulario', 'Japonés::Frases'], models: ['Visor · Japonés'] } as T;
    if (cmd === 'anki_sync_now') return { synced: 2, failed: 0, remaining: 0, ankiwebSynced: true, message: 'Cola sincronizada (demo).' } as T;
    if (cmd === 'anki_queue_delete' || cmd === 'anki_queue_requeue') return true as T;
    if (cmd === 'audio_engine_status') {
      return { ready: true, installing: false, progress: 100, stage: 'Motor listo', version: 'demo', dir: '', sizeMb: 168, error: null } as T;
    }
    if (cmd === 'audio_session_diag') {
      return {
        engine: { ready: true, installing: false, progress: 100, stage: 'Motor listo', version: 'demo', dir: '', sizeMb: 168, error: null },
        ring: { active: false, pid: 0, mode: 'idle', bufferedSecs: 0, packets: 0, nonSilentPackets: 0, levelPct: 0, lastError: null },
        timelineLines: 0,
        cachedClips: 0,
        recent: [],
      } as T;
    }
    return null as T;
  }
  const { invoke } = await import('./ipc');
  return invoke<T>(cmd, args);
}

const filterArg = () => (ph.filter === 'starred' ? { starred: true } : ph.filter === 'due' ? { due: true } : {});

let phSeq = 0;
let engineProgressListening = false;

function matchesCardFilter(c: QueuedCard, f: CardFilter): boolean {
  if (f === 'pending') return c.status === 'pending' || (!c.hostSyncedMs && !!ph.hostName);
  if (f === 'noaudio') return !c.audio && !c.wordAudio;
  if (f === 'error') return c.status === 'error';
  if (f === 'word') return c.kind === 'word';
  if (f === 'sentence') return c.kind === 'sentence';
  return true;
}

function applyCardFilter() {
  const all = ph.allCards;
  const counts: CardFilterCounts = { ...EMPTY_COUNTS, all: all.length };
  for (const c of all) {
    if (c.status === 'pending' || (!c.hostSyncedMs && !!ph.hostName)) counts.pending++;
    if (c.status === 'error') counts.error++;
    if (c.status === 'synced') counts.synced++;
    if (!c.audio && !c.wordAudio) counts.noaudio++;
    else counts.withAudio++;
    if (c.kind === 'word') counts.word++;
    else counts.sentence++;
  }
  ph.cardCounts = counts;
  ph.cards = all.filter((c) => matchesCardFilter(c, ph.cardFilter));
  ph.cardRow = Math.max(0, Math.min(ph.cardRow, ph.cards.length - 1));
}

export function setCardFilter(f: CardFilter) {
  ph.cardFilter = f;
  ph.cardRow = 0;
  applyCardFilter();
  blip(1000);
}

export function setPhraseFilter(f: PhFilter) {
  ph.filter = f;
  ph.row = 0;
  void reloadPhrases();
  blip(1000);
}

export async function refreshSystemHealth() {
  if (!IS_TAURI) {
    ph.hostName = null;
    ph.engine = await call<AudioEngineStatus>('audio_engine_status');
    ph.diag = await call<AudioSessionDiag>('audio_session_diag');
    ph.ankiOk = true;
    ph.ankiError = '';
    return;
  }
  const { clientMode, invokeLocal, ready } = await import('./ipc');
  await ready;
  ph.hostName = clientMode?.hostName ?? null;

  if (!engineProgressListening) {
    engineProgressListening = true;
    void import('@tauri-apps/api/event')
      .then(({ listen }) =>
        listen<{ engine?: AudioEngineStatus }>('audio-engine-progress', (ev) => {
          if (ev.payload?.engine) ph.engine = ev.payload.engine;
        }),
      )
      .catch(() => {});
  }

  await Promise.all([
    invokeLocal<AudioEngineStatus>('audio_engine_status')
      .then((st) => { ph.engine = st; })
      .catch((e) => {
        ph.engine = {
          ready: false,
          installing: false,
          progress: 0,
          stage: '',
          version: '',
          dir: '',
          sizeMb: 0,
          error: typeof e === 'string' ? e : e instanceof Error ? e.message : 'Error comprobando motor',
        };
      }),
    invokeLocal<AudioSessionDiag>('audio_session_diag')
      .then((d) => { ph.diag = d; })
      .catch(() => {}),
    call<{ ok?: boolean; error?: string }>('anki_test')
      .then((s) => {
        ph.ankiOk = !!s?.ok;
        ph.ankiError = s?.error ?? '';
      })
      .catch((e) => {
        ph.ankiOk = false;
        ph.ankiError = typeof e === 'string' ? e : e instanceof Error ? e.message : '';
      }),
  ]);
}

export async function installLocalAudioEngine() {
  if (ph.engine?.installing) {
    toast('La descarga del motor neural ya está en marcha', 2200);
    return;
  }
  toast('Descargando motor neural en este PC (~167 MB)…', 3000);
  blip(1180);
  try {
    if (!IS_TAURI) {
      ph.engine = { ready: true, installing: false, progress: 100, stage: 'Motor listo', version: 'demo', dir: '', sizeMb: 168, error: null };
      return;
    }
    const { invokeLocal } = await import('./ipc');
    ph.engine = await invokeLocal<AudioEngineStatus>('audio_engine_install');
  } catch (e) {
    toastErr('No se pudo iniciar la descarga del motor neural', e, 4000);
  }
}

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
  try {
    let hostCards: QueuedCard[] = [];
    let hostSummary: QueueSummary = { pending: 0, synced: 0, error: 0, total: 0, words: 0, sentences: 0 };
    try {
      const [c, s] = await Promise.all([
        call<QueuedCard[]>('anki_queue_list', { gameId, status: null, kind: null }),
        call<QueueSummary>('anki_queue_summary', { gameId }),
      ]);
      hostCards = c ?? [];
      hostSummary = s ?? hostSummary;
    } catch (e) {
      if (!IS_TAURI) throw e;
      const { clientMode } = await import('./ipc');
      if (!clientMode) throw e;
    }
    let unsyncedLocal = 0;
    // En un PC cliente, mezclamos también las tarjetas locales aún sin subir al host para que nunca desaparezcan.
    if (IS_TAURI) {
      const { clientMode, invokeLocal } = await import('./ipc');
      if (clientMode) {
        try {
          const localCards = (await invokeLocal<QueuedCard[]>('anki_queue_list', { gameId, status: null, kind: null })) ?? [];
          const seen = new Set(hostCards.map((x) => x.id));
          const extra = localCards.filter((x) => !x.hostSyncedMs && !seen.has(x.id));
          unsyncedLocal = localCards.filter((x) => !x.hostSyncedMs).length;
          if (extra.length) {
            hostCards = [...extra, ...hostCards];
            for (const x of extra) {
              hostSummary = {
                ...hostSummary,
                total: hostSummary.total + 1,
                pending: hostSummary.pending + (x.status === 'pending' ? 1 : 0),
                error: hostSummary.error + (x.status === 'error' ? 1 : 0),
                synced: hostSummary.synced + (x.status === 'synced' ? 1 : 0),
                words: hostSummary.words + (x.kind === 'word' ? 1 : 0),
                sentences: hostSummary.sentences + (x.kind === 'sentence' ? 1 : 0),
              };
            }
          }
        } catch { /* sin tarjetas locales */ }
      }
    }
    ph.localUnsyncedCount = unsyncedLocal;
    ph.allCards = hostCards;
    ph.cardSummary = hostSummary;
    applyCardFilter();
  } catch (e) {
    toastErr('No se pudo cargar la cola de Anki', e, 3000);
  }
}

export async function syncCardsNow() {
  if (ph.syncing) return;
  ph.syncing = true;
  toast(ph.hostName ? `Subiendo cola a ${ph.hostName} y sincronizando con AnkiWeb…` : 'Sincronizando cola con Anki y AnkiWeb…', 2600);
  try {
    if (IS_TAURI) {
      const { clientMode, invokeLocal } = await import('./ipc');
      if (clientMode) {
        await invokeLocal('client_sync').catch(() => {});
      }
    }
    const rep = await call<{ synced: number; failed: number; remaining: number; message: string }>('anki_sync_now');
    toast(rep?.message || 'Sincronización terminada', 3200);
    await Promise.all([reloadCards(), reloadPhrases(), refreshSystemHealth()]);
  } catch (e) {
    toastErr('No se pudo sincronizar con Anki', e, 4200);
  } finally {
    ph.syncing = false;
  }
}

export async function deleteQueuedCard(id: string) {
  try {
    if (IS_TAURI && ph.hostName) {
      const { invokeLocal } = await import('./ipc');
      await invokeLocal<boolean>('anki_queue_delete', { id }).catch(() => false);
    }
    await call<boolean>('anki_queue_delete', { id }).catch(() => false);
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

let localConvertFn: ((p: string) => string) | null = null;

export const mediaUrl = (file: string | null) => (file && ph.media ? backend.fullUrl(`${ph.media}/${file}`) : '');

/** Resuelve captura o audio de una tarjeta: usa disco local si aún no se subió al host en modo cliente. */
export function cardMediaUrl(c: QueuedCard | undefined, file: string | null): string {
  if (!file) return '';
  if (c && ph.hostName && !c.hostSyncedMs && ph.localMedia && localConvertFn) {
    return localConvertFn(`${ph.localMedia}/${file}`);
  }
  return mediaUrl(file);
}

let player: HTMLAudioElement | null = null;
/** Para el audio al salir de la revisión o de Frases. */
function stopAudio() {
  player?.pause();
  player = null;
  ph.playingId = null;
}

export function playCardAudio(c: QueuedCard | undefined, which: 'auto' | 'word' | 'sentence' = 'auto') {
  if (!c) return;
  const file =
    which === 'word'
      ? (c.wordAudio ?? null)
      : which === 'sentence'
        ? (c.audio ?? null)
        : (c.kind === 'word' ? (c.wordAudio ?? c.audio ?? null) : (c.audio ?? c.wordAudio ?? null));
  const playKey = `${c.id}:${which === 'sentence' ? 's' : which === 'word' ? 'w' : 'a'}`;
  if (ph.playingId === playKey || ph.playingId === c.id) {
    stopAudio();
    return;
  }
  const u = cardMediaUrl(c, file);
  if (!u) { toast('Esta tarjeta no tiene audio', 1800); return; }
  stopAudio();
  const a = new Audio(u);
  player = a;
  ph.playingId = playKey;
  a.onended = () => { if (ph.playingId === playKey) ph.playingId = null; };
  a.onerror = () => {
    if (ph.playingId === playKey) ph.playingId = null;
    toast('No se pudo reproducir el audio', 2200);
  };
  void a.play().catch(() => {
    if (ph.playingId === playKey) ph.playingId = null;
    toast('No se pudo reproducir el audio', 2200);
  });
}

export function setPhrasesTab(tab: 'cards' | 'phrases') {
  stopAudio();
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
  stopAudio();
  ph.gameId = gameId;
  ph.gameName = gameName;
  ph.row = 0;
  ph.cardRow = 0;
  ph.filter = 'all';
  ph.cardFilter = 'all';
  ph.mode = 'list';
  try { ph.media = await call<string>('phrases_media_dir'); } catch { ph.media = ''; }
  if (IS_TAURI) {
    const { clientMode, invokeLocal, localConvertFileSrc, ready } = await import('./ipc');
    await ready;
    localConvertFn = localConvertFileSrc;
    if (clientMode) {
      try { ph.localMedia = await invokeLocal<string>('phrases_media_dir'); } catch { ph.localMedia = ''; }
    } else {
      ph.localMedia = '';
    }
  }
  await Promise.all([reloadPhrases(), reloadCards(), refreshSystemHealth()]);
  ph.tab = review ? 'phrases' : (ph.cardSummary.total > 0 || ph.localUnsyncedCount > 0 || (ph.engine && !ph.engine.ready) ? 'cards' : 'phrases');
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

export function playAudio(p: Phrase | undefined) {
  if (!p) return;
  if (ph.playingId === p.id) {
    stopAudio();
    return;
  }
  const f = p.audio ?? p.synth ?? null;
  const u = mediaUrl(f);
  if (!u) { toast('Esta frase no tiene audio', 1800); return; }
  stopAudio();
  const a = new Audio(u);
  player = a;
  ph.playingId = p.id;
  a.onended = () => { if (ph.playingId === p.id) ph.playingId = null; };
  a.onerror = () => {
    if (ph.playingId === p.id) ph.playingId = null;
    toast('No se pudo reproducir el audio', 2200);
  };
  void a.play().catch(() => {
    if (ph.playingId === p.id) ph.playingId = null;
    toast('No se pudo reproducir el audio', 2200);
  });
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
      const next = CARD_FILTERS[(CARD_FILTERS.indexOf(ph.cardFilter) + 1) % CARD_FILTERS.length];
      setCardFilter(next);
    } else if (c === 'lt') {
      playCardAudio(ph.cards[ph.cardRow]);
    } else if (c === 'rt') {
      if (ph.engine && !ph.engine.ready && !ph.engine.installing) void installLocalAudioEngine();
      else playCardAudio(ph.cards[ph.cardRow]);
    } else if (c === 'b' || c === 'menu') { stopAudio(); popOverlay(); blip(520); }
    return;
  }
  if (c === 'up') { ph.row = Math.max(0, ph.row - 1); blip(880); }
  else if (c === 'down') { ph.row = Math.min(ph.items.length - 1, ph.row + 1); blip(880); }
  else if (c === 'lb' || c === 'rb') setPhrasesTab('cards');
  else if (c === 'a') void startReview();
  else if (c === 'x') void toggleStar();
  else if (c === 'y') {
    const next = FILTERS[(FILTERS.indexOf(ph.filter) + 1) % FILTERS.length];
    setPhraseFilter(next);
  } else if (c === 'lt' || c === 'rt') playAudio(ph.items[ph.row]);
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
