// Tipos compartidos de «Novelas japonesas» (ver docs/referencia/novelas-japonesas.md). Espejo de src-tauri/src/novel.rs y visor_core::jp.
export interface ProcInfo { pid: number; exe: string; arch: 32 | 64; connected: boolean }
export interface ThreadInfo { key: string; name: string; code: string; lines: number; last: string; live: boolean }
export interface ThStatus { proc: ProcInfo | null; threads: ThreadInfo[]; selected: string | null; nameThread: string | null; gameId: string | null; gameName: string | null; logs?: string[] }
export interface SearchHit { code: string; text: string }
export type Pos = 'n' | 'v' | 'a' | 'adv' | 'p' | 'aux' | 'i' | 'x';
export interface Tok { parts: [string, string | null][]; pos: Pos; base?: string }
export interface Sense { tags: string[]; glosses: string[] }
export interface WordDef { term: string; reading: string; dict: string; senses: Sense[] }
/** Palabra principal de una linea: `tok` = indice en `toks`. */
export interface KanjiInfo { ch: string; meanings: string[]; onyomi: string[]; kunyomi: string[] }
/** `freq` = puesto en el diccionario de frecuencias (JPDB): menor = mas comun. */
export interface WordInfo { tok: number; surface: string; base: string; pos: Pos; defs: WordDef[]; freq?: number; kanji?: KanjiInfo[] }
/** Punto gramatical: tokens `toks[0]..=toks[1]` de la linea y su entrada del diccionario de gramatica. */
export interface GrammarHit { toks: [number, number]; term: string; defs: WordDef[] }
export interface DictState { names: string[]; loading: boolean; dir: string }
export interface ReaderLine { id: number; at: number; who: string | null; color: string | null; text: string; toks: Tok[]; words?: WordInfo[]; grammar?: GrammarHit[] }
export interface RegexRule { pattern: string; replace: string; on: boolean }
export interface Character { name: string; color: string | null; reading?: string | null; aliases?: string[] }
export interface OverlayRect {
  x: number;
  y: number;
  w: number;
  h: number;
  opacity: number;
  fontSize: number;
  locked: boolean;
  hoverMode: 'direct' | 'shift';
}
export interface NovelPrefs {
  hookCodes: string[];
  threadKey: string | null;
  nameThreadKey: string | null;
  filters: { dedupeChars: boolean; joinLines: boolean; dedupeLines: boolean; splitName: boolean;
    dedupePhrase: boolean; dedupeSegments: boolean; dedupeIncremental: boolean; removeControl: boolean; removeTags: boolean; removeBraces: boolean; regex: RegexRule[] };
  characters: Character[];
  ignoredNames?: string[];
  reader: { furigana: 'all' | 'off'; posColors: boolean; fontSize: number };
  overlay?: OverlayRect;
  out: { reader: boolean; clipboard: boolean };
}
export interface ChainPiece { kind: 'v' | 'g' | 'n'; piece: string; meaning: string }
export interface Explanation { translation: string; literal: string; chain: ChainPiece[]; notes: string[] }
export type GraphColor = 'base' | 'voice' | 'voice2' | 'desire' | 'neg' | 'past' | 'tone' | 'focus';
export type ParticleColor = 'voice' | 'past' | 'desire' | 'tone' | 'focus';
export type ArcColor = 'base' | 'voice' | 'desire' | 'neg' | 'past' | 'tone' | 'focus';
export type BandKind = 'main' | 'contrast' | 'result' | 'thought' | 'question' | 'intense';
export type GroupKind = 'desc' | 'contrast' | 'quote';
export interface GraphPiece {
  jp: string;
  color: GraphColor;
  mini: string;
  kind: string;
  hint: string;
  es: string;
  why: string;
}
export interface GraphDecomp {
  base_jp: string;
  base_es: string;
  pieces: GraphPiece[];
}
export interface GraphChunk {
  id: number;
  jp: string;
  omitted: boolean;
  omitted_es: string | null;
  particle: string | null;
  particle_color: ParticleColor | null;
  color: GraphColor;
  gloss: string | null;
  explain: string | null;
  group: number | null;
  target: number | null;
  rel: string | null;
  arc_color: ArcColor | null;
  core: boolean;
  decomp: GraphDecomp | null;
}
export interface GraphGroup {
  id: number;
  kind: GroupKind;
  label: string;
}
export interface GraphBand {
  id: string;
  kind: BandKind;
  role: string;
  raw: string;
  es: string;
  groups: GraphGroup[];
  chunks: GraphChunk[];
  notes: string[];
}
export interface TranslationGraph {
  version: number;
  translation: string;
  scene: string;
  bands: GraphBand[];
  model?: string | null;
  rev?: number | null;
}
export interface AudioEngineStatus {
  ready: boolean;
  installing: boolean;
  progress: number;
  stage: string;
  version: string;
  dir: string;
  sizeMb: number;
  error: string | null;
}
export type AudioExtractStatus = 'analyzing' | 'listening' | 'ready' | 'noEngine' | 'expired' | 'error';
export interface AudioInfo {
  lineId: number;
  status: AudioExtractStatus;
  verdict: 'voiced' | 'unvoiced' | 'manual' | null;
  confidence: 'high' | 'medium' | 'manual' | null;
  reason: 'noSpeech' | 'bleedPrev' | 'bleedNext' | 'mismatch' | 'noEngine' | 'expired' | 'noSession' | 'rescue' | 'encodeFailed' | null;
  score: number;
  transcript: string;
  durationMs: number;
  windowDurMs: number;
  lineStartMs: number;
  lineEndMs: number;
  stepStartsMs?: number[];
  trimStartMs: number;
  trimEndMs: number;
  peaks: number[];
  hasClip: boolean;
  hasWindow: boolean;
  audioVer: number;
  engine: AudioEngineStatus;
  error: string | null;
}
/** Estado de AnkiConnect y cola local para la cabecera y la ventana de envio. */
export interface QueueSummary { pending: number; synced: number; error: number; total: number; words: number; sentences: number }
export interface QueuedCard {
  id: string;
  gameId: string;
  gameName: string;
  phraseId: string;
  kind: 'word' | 'sentence';
  deck: string;
  model: string;
  wordBase: string | null;
  wordTok: number | null;
  word: WordInfo | null;
  who: string | null;
  text: string;
  toks: Tok[];
  words: WordInfo[];
  grammar: GrammarHit[];
  translation: string | null;
  explanation: Explanation | null;
  graph: TranslationGraph | null;
  shot: string | null;
  audio: string | null;
  audioKind: 'clip' | 'synth' | 'none';
  wordAudio?: string | null;
  wordAudioSource?: string;
  wordHint: boolean;
  note: string;
  tags: string[];
  status: 'pending' | 'synced' | 'error';
  ankiNoteId: number | null;
  lastError: string | null;
  createdAt: number;
  updatedAt: number;
  syncedAt: number | null;
  hostSyncedMs?: number | null;
  sourceDevice?: string;
}
export interface RingDiag {
  active: boolean;
  pid: number;
  mode: 'process' | 'default' | 'starting' | 'error' | 'idle' | string;
  bufferedSecs: number;
  packets: number;
  nonSilentPackets: number;
  levelPct: number;
  lastError: string | null;
}
export interface RecentAudioEvent {
  lineId: number;
  atMs: number;
  who: string | null;
  text: string;
  verdict: string;
  reason: string | null;
  score: number;
  transcript: string;
  durationMs: number;
  hasClip: boolean;
  hasWindow: boolean;
}
export interface AudioSessionDiag {
  engine: AudioEngineStatus;
  ring: RingDiag;
  timelineLines: number;
  cachedClips: number;
  recent: RecentAudioEvent[];
}
export interface AnkiState {
  ok: boolean;
  clientHost?: string;
  deck: string;
  deckWords?: string;
  deckSentences?: string;
  wordHint?: boolean;
  autoGraph?: boolean;
  syncOnExit?: boolean;
  model: string;
  decks: string[];
  models: string[];
  queue?: QueueSummary;
  syncing?: boolean;
  error?: string;
}
/** Captura guardada en memoria para una linea (`/shot/<lineId>` la sirve la app). */
export interface ShotRef { lineId: number; at: number }
/** Frase del glosario (espejo de visor_core::jp::phrases::Phrase). */
export interface Phrase {
  id: string; gameId: string; gameName: string; who: string | null; text: string;
  toks: Tok[]; words: WordInfo[]; grammar: GrammarHit[];
  context: { who: string | null; text: string }[];
  createdAt: number; lastSeenAt: number; seen: number;
  translation: string | null; explanation: Explanation | null; graph?: TranslationGraph | null;
  starred: boolean; note: string; tags: string[];
  shot: string | null; audio: string | null; synth: string | null; ankiNoteId: number | null;
  review: { due: number; intervalDays: number; ease: number; reps: number; lapses: number };
}
export interface PhraseFilter { query: string; starred: boolean; audio: boolean; anki: boolean; due: boolean }
/** Estadisticas de lectura (espejo de visor_core::jp::readstats). Los dias son dias locales desde 1970-01-01. */
export interface ReadTotals { lines: number; chars: number; activeMs: number; phrases: number; cph: number; days: number }
export interface ReadGame extends ReadTotals { gameId: string; gameName: string; lastDay: number }
export interface ReadStats {
  today: number; total: ReadTotals; games: ReadGame[];
  days: { day: number; chars: number; activeMs: number; newKnown: number; phrases: number }[];
  weeks: { start: number; newKnown: number }[];
  streak: number; bestStreak: number; charsPerDay: number; knownTotal: number; knownDated: number;
}
/** Sesion de lectura en curso. `lastMs`/`pauseMs` permiten seguir el reloj en la pagina. */
export interface ReadLive { startMs: number; lines: number; chars: number; activeMs: number; cph: number; lastMs: number; pauseMs: number }
export interface NotebookState {
  cards: QueuedCard[];
  summary: QueueSummary;
  allSummary?: QueueSummary;
  scopeAll?: boolean;
}
export type ReaderMsg =
  | { type: 'hello'; game: string | null; prefs: NovelPrefs | null; history: ReaderLine[]; dicts?: DictState; known?: string[]; anki?: AnkiState; shots?: ShotRef[]; readLive?: ReadLive | null; needHook?: boolean; audioEngine?: AudioEngineStatus; audioDiag?: AudioSessionDiag; notebook?: NotebookState }
  | { type: 'readLive'; live: ReadLive | null }
  | { type: 'stats'; stats: ReadStats }
  | { type: 'line'; line: ReaderLine }
  | { type: 'prefs'; prefs: NovelPrefs }
  | { type: 'dicts'; dicts: DictState }
  | { type: 'known'; list: string[] }
  | { type: 'ai'; lineId: number; kind: 'translate' | 'explain' | 'graph'; text?: string; explanation?: Explanation; graph?: TranslationGraph; model?: string | null; switchedFrom?: string | null; done: boolean; error?: string }
  | { type: 'phrase'; lineId: number; starred: boolean; inAnki: boolean; hasAudio: boolean; hasSynth: boolean; translation?: string | null; explanation?: Explanation | null; graph?: TranslationGraph | null }
  | ({ type: 'audioInfo' } & AudioInfo)
  | { type: 'audioEngine'; engine: AudioEngineStatus }
  | { type: 'audioDiag'; diag: AudioSessionDiag }
  | { type: 'anki'; state: AnkiState }
  | { type: 'shots'; shots: ShotRef[] }
  | { type: 'ankiResult'; lineId: number; word?: string; ok: boolean; noteId?: number; queued?: boolean; quick?: boolean; cardId?: string; deck?: string; kind?: 'word' | 'sentence'; hasAudio?: boolean; hasWordAudio?: boolean; wordAudioSource?: string; audioVerdict?: string | null; audioReason?: string | null; audioScore?: number; audioDurationMs?: number; audioTranscript?: string; hasGraph?: boolean; queue?: QueueSummary; error?: string }
  | { type: 'toast'; msg: string; bad?: boolean }
  | { type: 'glossary'; phrases: Phrase[]; dueCount: number }
  | { type: 'notebook'; cards: QueuedCard[]; summary: QueueSummary; allSummary?: QueueSummary; scopeAll?: boolean }
  | { type: 'hookRes'; id: number; ok: boolean; value?: unknown; error?: string }
  | { type: 'hookEvt'; event: string; payload: unknown }
  | { type: 'tAction'; action: 'open' | 'close' | 'holdStart' | 'holdEnd' | 'toggleScreen' | 'screenMap' | 'screenVerbs' | 'saveSentence' | 'adjustSentence' | 'pickWord' | 'wordPrev' | 'wordNext' | 'confirmWord' }
  | { type: 'bye' };
