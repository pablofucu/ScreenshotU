// Ajustes de la seccion «Lectura»: IA (traduccion), Anki (AnkiConnect) y motor neural de audio automatico.
import { app } from './store.svelte';
import { openOsk } from './osk.svelte';
import { blip } from './sound';
import { IS_TAURI } from './backend';
import { patchConfig, toast } from './controller.svelte';
import { openPhrases } from './phrases.svelte';
import type { AnkiMap } from './types';
import type { AudioEngineStatus } from './novel-types';
import { goalAt, goalCfgKey, goalHistOf, groupOf, localDay, type GoalHist, type GoalKey } from './readgoals';

export type MapSlot = keyof AnkiMap;
export type ReadingId =
  | 'readermode'
  | 'aiprovider' | 'geminikey' | 'geminimodel' | 'geminiauto' | 'geminirefresh'
  | 'dskey' | 'dsmodel'
  | 'ankiurl' | 'ankitest' | 'ankisyncnow' | 'ankisyncexit' | 'ankiauto' | 'ankiexe'
  | 'ankideckwords' | 'ankideck' | 'ankiwordhint' | 'ankiautograph' | 'ankicreate' | 'ankimodel' | 'ankistyle'
  | 'audioengine' | 'phrasesreview' | 'goalvn' | 'goaljvn' | 'goalpc' | 'goalswitch'
  | 'map_word' | 'map_reading' | 'map_meaning' | 'map_sentence' | 'map_translation' | 'map_shot' | 'map_audio';

export const READING_ROWS: ReadingId[] = [
  'readermode',
  'goalvn', 'goaljvn', 'goalpc', 'goalswitch',
  'aiprovider', 'geminikey', 'geminimodel', 'geminiauto', 'geminirefresh',
  'dskey', 'dsmodel',
  'ankiurl', 'ankitest', 'ankisyncnow', 'ankisyncexit', 'ankiauto', 'ankiexe',
  'ankideckwords', 'ankideck', 'ankiwordhint', 'ankiautograph', 'ankicreate', 'ankimodel', 'ankistyle',
  'map_word', 'map_reading', 'map_meaning', 'map_sentence', 'map_translation', 'map_shot', 'map_audio',
  'audioengine', 'phrasesreview',
];
export const isReadingId = (id: string): id is ReadingId => (READING_ROWS as string[]).includes(id);
export const READING_CYCLE = new Set<ReadingId>([
  'readermode', 'aiprovider', 'geminimodel', 'geminiauto', 'dsmodel',
  'ankisyncexit', 'ankiauto', 'ankideckwords', 'ankideck', 'ankiwordhint', 'ankiautograph', 'ankimodel', 'ankistyle',
  'map_word', 'map_reading', 'map_meaning', 'map_sentence', 'map_translation', 'map_shot', 'map_audio',
  'goalvn', 'goaljvn', 'goalpc', 'goalswitch',
]);

const READER_MODES: Array<{ id: 'auto' | 'overlay' | 'browser'; label: string }> = [
  { id: 'auto', label: 'Automático (1 pantalla: overlay · 2: doble pantalla)' },
  { id: 'overlay', label: 'Una pantalla (overlay sobre el juego)' },
  { id: 'browser', label: 'Doble pantalla (navegador en otro monitor)' },
];

/** Metas diarias que se pueden elegir con ‹ › (minutos). */
const GOALS = [10, 15, 20, 30, 45, 60, 90, 120, 180];
const goalLabel = (m: number) => m === 0 ? 'Desactivada' : (m % 60 === 0 ? `${m / 60} h` : m > 60 ? `${Math.floor(m / 60)} h ${m % 60} min` : `${m} min`) + ' al día';
/** Meta siguiente (dir > 0 o A) o anterior (dir < 0); da la vuelta en los extremos. */
const nextGoal = (cur: number, dir: number, allowOff = false) => {
  const list = allowOff ? [0, ...GOALS] : GOALS;
  return dir < 0
    ? [...list].reverse().find((g) => g < cur) ?? list[list.length - 1]
    : list.find((g) => g > cur) ?? list[0];
};
/** Fila de Ajustes -> meta. */
const GOAL_ROWS: Partial<Record<ReadingId, GoalKey>> = { goalvn: 'vn', goaljvn: 'jvn', goalpc: 'pc', goalswitch: 'switch' };
const goalValue = (gk: GoalKey) => {
  const cfg = app.config[goalCfgKey(gk)];
  const todayGoal = goalAt(goalHistOf(app.config, gk), localDay(Date.now()), cfg);
  const base = goalLabel(cfg);
  return cfg > 0 && todayGoal !== cfg ? `${base} · desde mañana` : base;
};

const DS_MODELS = ['deepseek-chat', 'deepseek-reasoner'];
const GEMINI_DEFAULT_MODELS = [
  'gemini-3.8-flash',
  'gemini-4-hydrogen',
  'gemini-3.6-flash',
  'gemini-3.5-flash',
  'gemini-3.5-flash-lite',
  'gemini-3.1-flash-lite',
  'gemini-2.5-flash',
  'gemini-2.5-flash-lite',
];
const AI_PROVIDERS: Array<{ id: 'gemini' | 'deepseek'; label: string }> = [
  { id: 'gemini', label: 'Gemini (gratis · cambio automático)' },
  { id: 'deepseek', label: 'DeepSeek' },
];
const geminiModelList = () => {
  const live = app.config.geminiModels?.filter((m) => m.trim()) ?? [];
  const base = live.length ? live : GEMINI_DEFAULT_MODELS;
  const cur = app.config.geminiModel?.trim();
  return cur && !base.includes(cur) ? [cur, ...base] : base;
};

/** Tipo de nota propio de la app (se crea solo en Anki) y sus diseños de tarjeta. */
export const OWN_MODEL = 'Visor · Japonés';
const STYLES: { id: string; name: string; d: string }[] = [
  { id: 'limpio', name: 'Limpio', d: 'palabra grande centrada y la frase debajo; detrás lectura, acepciones y la captura.' },
  { id: 'escena', name: 'Escena de juego', d: 'la captura de fondo con la frase en un cuadro de diálogo de novela visual.' },
  { id: 'cuaderno', name: 'Cuaderno', d: 'papel crema y letra mincho, la palabra en vertical y el juego como sello rojo.' },
  { id: 'contexto', name: 'Contexto primero', d: 'solo la frase con la palabra subrayada (la captura como pista); detrás todo en fichas.' },
];
const styleOf = (id: string) => STYLES.find((s) => s.id === id) ?? STYLES[0];

const SLOT: Record<string, { slot: MapSlot; l: string; d: string }> = {
  map_word: { slot: 'word', l: 'Campo · palabra', d: 'Campo del tipo de nota que recibe la palabra (en las notas de frase recibe la frase entera).' },
  map_reading: { slot: 'reading', l: 'Campo · lectura', d: 'Lectura en kana de la palabra.' },
  map_meaning: { slot: 'meaning', l: 'Campo · acepciones', d: 'Acepciones del diccionario (en las notas de frase, las palabras de la frase con su significado).' },
  map_sentence: { slot: 'sentence', l: 'Campo · frase', d: 'La frase donde salió, con la palabra en negrita.' },
  map_translation: { slot: 'translation', l: 'Campo · traducción', d: 'Traducción de la frase, si ya la pediste a DeepSeek.' },
  map_shot: { slot: 'shot', l: 'Campo · captura', d: 'Imagen de la captura del juego.' },
  map_audio: { slot: 'audio', l: 'Campo · audio', d: 'Audio de la frase (voz extraída automáticamente del juego o voz sintética opcional).' },
};

/** Lo ultimo que Anki y el motor de audio han contestado. */
const rd = $state({
  decks: [] as string[],
  models: [] as string[],
  fields: [] as string[],
  status: '',
  syncStatus: '',
  queuePending: 0,
  queueProbed: false,
  geminiStatus: '',
  engine: null as AudioEngineStatus | null,
  engineProbed: false,
});

function probeAnkiQueue() {
  if (rd.queueProbed) return;
  rd.queueProbed = true;
  if (!IS_TAURI) return;
  void call<{ pending: number; error: number }>('anki_queue_summary')
    .then((s) => { rd.queuePending = (s?.pending ?? 0) + (s?.error ?? 0); })
    .catch(() => {});
}

let engineListenerReady = false;
function probeAudioEngine() {
  if (rd.engineProbed) return;
  rd.engineProbed = true;
  if (!IS_TAURI) {
    rd.engine = { ready: true, installing: false, progress: 100, stage: 'Motor listo', version: 'demo', dir: '', sizeMb: 168, error: null };
    return;
  }
  void call<AudioEngineStatus>('audio_engine_status').then(
    (st) => { rd.engine = st; },
    (e) => {
      rd.engine = {
        ready: false,
        installing: false,
        progress: 0,
        stage: '',
        version: '',
        dir: '',
        sizeMb: 0,
        error: errText(e),
      };
    },
  );
  if (!engineListenerReady) {
    engineListenerReady = true;
    void import('@tauri-apps/api/event').then(({ listen }) =>
      listen<{ engine?: AudioEngineStatus }>('audio-engine-progress', (ev) => {
        if (ev.payload?.engine) rd.engine = ev.payload.engine;
      }),
    ).catch(() => {});
  }
}

const secret = (k: string | undefined) => {
  const v = k?.trim() ?? '';
  return v ? `••••${v.slice(-4)}` : 'Sin clave';
};

export function readingRow(id: ReadingId): { l: string; v: string; d: string } {
  switch (id) {
    case 'readermode': {
      const m = READER_MODES.find((x) => x.id === app.config.readerMode) ?? READER_MODES[0];
      return {
        l: 'Modo de lectura',
        v: m.label,
        d: 'Dónde se abre la lectura al lanzar una novela japonesa. Automático usa el overlay nativo sobre el juego en 1 monitor y el navegador en 2 o más monitores. «Siempre overlay» funciona también en la tele con varios monitores. ‹ › o A para cambiar.',
      };
    }
    case 'goalvn':
      return { l: 'Meta diaria · novelas visuales', v: goalValue('vn'), d: 'Minutos al día de novelas visuales para el anillo amarillo de Inicio. Cada día que la cumples suma a la racha. Puedes tener 2 días libres cada 7 si recuperas lo que faltó. Los cambios valen desde mañana. ‹ › la cambia.' };
    case 'goaljvn':
      return { l: 'Meta diaria · novelas japonesas', v: goalValue('jvn'), d: 'Minutos al día de novelas en japonés para el anillo verde de Inicio. Cada día que la cumples suma a la racha. Puedes tener 2 días libres cada 7 si recuperas lo que faltó. Los cambios valen desde mañana. ‹ › la cambia.' };
    case 'goalpc':
      return { l: 'Meta diaria · juegos de PC', v: goalValue('pc'), d: 'Minutos al día de juegos de PC para el anillo naranja de «Juego de hoy» en Inicio. Cada día que la cumples suma a la racha. Puedes tener 2 días libres cada 7 si recuperas lo que faltó. Los cambios valen desde mañana. Desactivada: sin anillo. ‹ › la cambia.' };
    case 'goalswitch':
      return { l: 'Meta diaria · Switch', v: goalValue('switch'), d: 'Minutos al día de Switch para el anillo rojo de «Juego de hoy» en Inicio. Cada día que la cumples suma a la racha. Puedes tener 2 días libres cada 7 si recuperas lo que faltó. Los cambios valen desde mañana. Desactivada: sin anillo. ‹ › la cambia.' };
    case 'aiprovider': {
      const p = AI_PROVIDERS.find((x) => x.id === (app.config.aiProvider || 'gemini')) ?? AI_PROVIDERS[0];
      return {
        l: 'Proveedor de IA',
        v: p.label,
        d: 'Servicio usado al pulsar T para generar el gráfico de traducción v2. Gemini ofrece cuota gratuita y rotación automática de modelos; DeepSeek sigue disponible como alternativa. ‹ › o A para cambiar.',
      };
    }
    case 'geminikey':
      return {
        l: 'Clave de Gemini',
        v: secret(app.config.geminiKey),
        d: 'Clave gratuita de Google AI Studio (aistudio.google.com/apikey). Se guarda solo en la aplicación: la página de lectura nunca la recibe. Al guardarla se consultan solos los modelos disponibles para tu clave. Pulsa A para pegarla con Ctrl+V.',
      };
    case 'geminimodel': {
      const list = geminiModelList();
      return {
        l: 'Modelo principal de Gemini',
        v: app.config.geminiModel || list[0],
        d: `Modelo que se intenta primero al pulsar T (${list.length} modelos en cascada). ‹ › recorre los modelos disponibles y A te deja escribir cualquier nombre exacto de modelo.`,
      };
    }
    case 'geminiauto':
      return {
        l: 'Cambio automático si se acaba la cuota',
        v: app.config.geminiAutoFallback !== false ? 'Sí' : 'No',
        d: 'Si el modelo principal agota su cuota gratuita (429), está saturado (503) o fue retirado (404), salta automáticamente al siguiente modelo disponible de la cascada sin interrumpir tu lectura.',
      };
    case 'geminirefresh': {
      const n = app.config.geminiModels?.length ?? 0;
      return {
        l: 'Actualizar modelos de Gemini',
        v: rd.geminiStatus || (n ? `${n} modelos cargados` : 'Lista por defecto'),
        d: 'Consulta en vivo los modelos actuales de tu clave en Google AI Studio para mantener la cascada siempre actualizada con los últimos modelos gratuitos.',
      };
    }
    case 'dskey':
      return { l: 'Clave de DeepSeek', v: secret(app.config.deepseekKey), d: 'Clave de API de platform.deepseek.com. Sirve para generar el gráfico de traducción v2 al pulsar T. La clave se queda en la aplicación: la página de lectura nunca la recibe. Pulsa A para escribirla o pegarla con Ctrl+V.' };
    case 'dsmodel':
      return { l: 'Modelo de DeepSeek', v: app.config.deepseekModel || 'deepseek-chat', d: 'Pulsa A para escribir otro nombre de modelo, o ‹ › para alternar entre deepseek-chat (rápido y barato, recomendado) y deepseek-reasoner.' };
    case 'ankiurl':
      return { l: 'Anki · dirección de AnkiConnect', v: app.config.ankiUrl, d: 'Dirección local de AnkiConnect (complemento 2055492159). Por defecto http://127.0.0.1:8765. No hace falta tener Anki abierto mientras lees: las tarjetas se encolan en local y se sincronizan al cerrar la novela.' };
    case 'ankitest':
      return { l: 'Anki · probar conexión', v: rd.status, d: 'Comprueba AnkiConnect y trae la lista de mazos y tipos de nota para elegir con ‹ ›.' };
    case 'ankisyncnow': {
      probeAnkiQueue();
      const v = rd.syncStatus || (rd.queuePending > 0 ? `${rd.queuePending} pendiente${rd.queuePending === 1 ? '' : 's'}` : 'Al día');
      return { l: 'Anki · sincronizar cola ahora', v, d: 'Vuelca todas las tarjetas pendientes de la cola local a Anki (abriéndolo minimizado si está cerrado), dispara la sincronización con AnkiWeb para AnkiDroid y cierra Anki al terminar.' };
    }
    case 'ankisyncexit':
      return { l: 'Sincronizar con AnkiWeb al cerrar la novela', v: app.config.ankiSyncOnExit !== false ? 'Sí' : 'No', d: 'Recomendado: mientras lees, Anki permanece cerrado; al salir de la novela, si guardaste tarjetas nuevas, Visor abre Anki minimizado, sube todo, sincroniza con AnkiWeb (móvil/AnkiDroid) y lo cierra solo.' };
    case 'ankideckwords':
      return { l: 'Mazo · Vocabulario', v: app.config.ankiDeckWords || 'Japonés::Vocabulario', d: 'Mazo donde van las tarjetas de palabra en contexto (con etiqueta automática de la novela). ‹ › recorre los mazos de Anki; A para escribirlo.' };
    case 'ankideck':
      return { l: 'Mazo · Frases', v: app.config.ankiDeckSentences || app.config.ankiDeck || 'Japonés::Frases', d: 'Mazo donde van las tarjetas de frase completa y gramática (con el gráfico v2 en el reverso y etiqueta de la novela). ‹ › recorre los mazos; A para escribirlo.' };
    case 'ankiwordhint':
      return { l: 'Palabras · pista de frase (Click Card)', v: app.config.ankiWordHint !== false ? 'Sí' : 'No', d: 'Estilo Lapis: en el anverso de las tarjetas de palabra sale la palabra limpia y un botón táctil «Ver frase de pista» por si necesitas contexto antes de girar la tarjeta.' };
    case 'ankiautograph':
      return { l: 'Generar gráfico v2 al guardar tarjeta', v: app.config.ankiAutoGraph !== false ? 'Sí' : 'No', d: 'Si guardas una frase o palabra antes de pulsar T, Visor pide el gráfico de traducción v2 en segundo plano y lo adjunta automáticamente en la tarjeta de Anki.' };
    case 'ankicreate':
      return { l: 'Anki · crear mazos y plantilla v2', v: 'Vocabulario + Frases', d: `Crea en Anki los mazos de Vocabulario y Frases y actualiza el tipo de nota propio «${OWN_MODEL}» con los campos de Gráfico v2 y Click Card.` };
    case 'ankimodel':
      return { l: 'Anki · tipo de nota', v: app.config.ankiModel || `${OWN_MODEL} (propio)`, d: `Tipo de nota. Por defecto «${OWN_MODEL}», el de la app: incluye Click Card y renderizado offline del Gráfico v2 en AnkiDroid y PC. ‹ › recorre también los tuyos (Lapis, etc.).` };
    case 'ankistyle': {
      const s = styleOf(app.config.ankiStyle);
      return { l: 'Anki · diseño de tarjeta', v: s.name, d: `${s.name}: ${s.d} ‹ › cambia de diseño y A lo aplica en Anki (actualiza también las tarjetas ya creadas del tipo «${OWN_MODEL}»).` };
    }
    case 'ankiauto':
      return { l: 'Anki · abrir ya al empezar la novela', v: app.config.ankiAutostart ? 'Sí' : 'No', d: 'Opcional: normalmente no hace falta tener Anki abierto al jugar porque Visor guarda en cola local y sincroniza al cerrar.' };
    case 'ankiexe':
      return { l: 'Anki · programa', v: app.config.ankiExe || 'Buscar solo', d: 'Ruta de anki.exe. Vacío = se busca en las carpetas de instalación habituales (Archivos de programa\\Anki, AppData\\Local\\Programs\\Anki). Pulsa A para escribirla.' };
    case 'phrasesreview':
      return { l: 'Frases guardadas · repasar', v: '', d: 'Abre el glosario de frases de todos los juegos con su repaso (SRS): ves la frase, descubres la traducción y la calificas con Otra vez / Difícil / Bien / Fácil. Cada juego también tiene «Frases y repaso…» en su ficha (Y) si es una novela japonesa.' };
    case 'audioengine': {
      probeAudioEngine();
      const e = rd.engine;
      const v = !e
        ? 'Comprobando…'
        : e.installing
          ? `Instalando ${e.progress} % · ${e.stage}`
          : e.ready
            ? `Listo · ${e.sizeMb} MB (Silero VAD + SenseVoice)`
            : 'Sin instalar (~167 MB)';
      const err = e?.error ? ` Último error: ${e.error}` : '';
      return {
        l: 'Audio de frases · motor neural',
        v,
        d: `Captura continua en RAM del audio de la novela (últimos 3 min) con detección neuronal de voz y verificación fonética en japonés (Silero VAD v5 + SenseVoice-Small) para extraer automáticamente solo las frases dobladas y descartar pensamientos sin voz, música o colas anteriores. Sin grabación manual.${err} Pulsa A para instalar o reinstalar.`,
      };
    }
    default: {
      const s = SLOT[id];
      if (!app.config.ankiModel || app.config.ankiModel === OWN_MODEL) return { l: s.l, v: 'Automático', d: `Con el tipo de nota propio «${OWN_MODEL}» los campos se rellenan solos. Esta fila solo sirve con un tipo de nota ajeno.` };
      return { l: s.l, v: app.config.ankiMap[s.slot] || 'No se envía', d: `${s.d} ‹ › recorre los campos del tipo de nota (o «No se envía»); A para escribir el nombre.` };
    }
  }
}

/* ---------- acceso al nucleo (o simulado en el navegador) ---------- */
async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!IS_TAURI) {
    if (cmd === 'ai_list_gemini_models') return GEMINI_DEFAULT_MODELS as T;
    if (cmd === 'anki_test') return { ok: true, deck: 'Japonés::Frases', model: 'Visor · Japonés', decks: ['Japonés::Vocabulario', 'Japonés::Frases'], models: ['Visor · Japonés', 'Lapis'] } as T;
    if (cmd === 'anki_sync_now') return { synced: 0, failed: 0, remaining: 0, ankiwebSynced: true, message: 'Cola sincronizada (demo).' } as T;
    if (cmd === 'anki_queue_summary') return { pending: 0, synced: 0, error: 0, total: 0, words: 0, sentences: 0 } as T;
    if (cmd === 'anki_create_deck') return app.config.ankiDeck as T;
    if (cmd === 'anki_apply_style') return styleOf(app.config.ankiStyle).name as T;
    if (cmd === 'anki_fields') return ['Expression', 'ExpressionReading', 'MainDefinition', 'Sentence', 'SentenceAudio', 'Picture'] as T;
    if (cmd === 'audio_engine_status' || cmd === 'audio_engine_install') {
      return { ready: true, installing: false, progress: 100, stage: 'Motor listo', version: 'demo', dir: '', sizeMb: 168, error: null } as T;
    }
    return { word: 'Expression', reading: 'ExpressionReading', meaning: 'MainDefinition', sentence: 'Sentence', translation: '', shot: 'Picture', audio: 'SentenceAudio' } as T;
  }
  const { invoke } = await import('./ipc');
  return invoke<T>(cmd, args);
}

const errText = (e: unknown) => (typeof e === 'string' ? e : e instanceof Error ? e.message : 'Error desconocido');

async function loadFields(model: string) {
  try { rd.fields = model ? await call<string[]>('anki_fields', { model }) : []; } catch { rd.fields = []; }
}

async function refreshGeminiModels(keyOverride?: string) {
  rd.geminiStatus = 'Consultando…';
  try {
    const models = await call<string[]>('ai_list_gemini_models', keyOverride ? { key: keyOverride } : {});
    if (models?.length) {
      const cur = app.config.geminiModel?.trim();
      const nextModel = cur && models.some((m) => m.toLowerCase() === cur.toLowerCase()) ? cur : models[0];
      await patchConfig({ geminiModels: models, geminiModel: nextModel });
      rd.geminiStatus = `${models.length} modelos actualizados`;
      toast(`Gemini: ${models.length} modelos disponibles (${nextModel})`, 2800);
    } else {
      rd.geminiStatus = 'Sin modelos';
    }
  } catch (e) {
    rd.geminiStatus = 'Error';
    toast(errText(e), 4200);
  }
}

async function testAnki() {
  rd.status = 'Probando…';
  try {
    const s = await call<{ ok: boolean; decks: string[]; models: string[]; model: string; error?: string }>('anki_test');
    rd.decks = s.decks ?? [];
    rd.models = s.models ?? [];
    rd.status = s.ok ? `Conectado · ${rd.decks.length} mazos` : 'Sin conexión';
    if (s.ok && app.config.ankiModel) await loadFields(app.config.ankiModel);
    toast(s.ok ? 'Anki conectado' : (s.error ?? 'No se pudo conectar con Anki'), s.ok ? 2200 : 4200);
  } catch (e) {
    rd.status = 'Sin conexión';
    toast(errText(e), 4200);
  }
}

/** Cambia el tipo de nota y adivina el mapeo de campos. */
async function setModel(model: string) {
  if (model === OWN_MODEL) model = '';
  await patchConfig({ ankiModel: model });
  if (!model) { rd.fields = []; toast(`Tipo de nota propio «${OWN_MODEL}»: los campos se rellenan solos`, 2800); return; }
  try {
    const map = await call<AnkiMap>('anki_guess_map', { model });
    await patchConfig({ ankiMap: map });
    await loadFields(model);
    toast('Campos asignados solos: revísalos en las filas siguientes', 3200);
  } catch (e) {
    rd.fields = [];
    toast(errText(e), 3600);
  }
}

function cycle(list: string[], cur: string, dir: number, withNone = false): string {
  const all = withNone ? ['', ...list] : list;
  const i = Math.max(0, all.indexOf(cur));
  return all[(i + dir + all.length) % all.length];
}

export function readingAct(id: ReadingId, dir: number) {
  if (id === 'readermode') {
    const step = dir < 0 ? -1 : 1;
    const ids = READER_MODES.map((m) => m.id);
    const cur = app.config.readerMode || 'auto';
    const next = cycle(ids, cur, step) as 'auto' | 'overlay' | 'browser';
    void patchConfig({ readerMode: next });
    blip(880);
    return;
  }
  const gk = GOAL_ROWS[id];
  if (gk) {
    const k = goalCfgKey(gk);
    const g0 = app.config[k];
    const g1 = nextGoal(g0, dir, groupOf(gk) === 'play');
    const today = localDay(Date.now());
    const prev = goalHistOf(app.config, gk);
    const from = g0 === 0 || g1 === 0 ? today : today + 1;
    const base = prev.length ? prev.filter(([d]) => d < from) : [[0, g0] as [number, number]];
    const nextHist: GoalHist = [...base, [from, g1]];
    void patchConfig({ [k]: g1, goalHist: { ...(app.config.goalHist ?? {}), [gk]: nextHist } });
    blip(880);
    return;
  }
  if (id === 'aiprovider') {
    const step = dir < 0 ? -1 : 1;
    const ids = AI_PROVIDERS.map((p) => p.id);
    const cur = app.config.aiProvider || 'gemini';
    const next = cycle(ids, cur, step) as 'gemini' | 'deepseek';
    void patchConfig({ aiProvider: next });
    blip(880);
  } else if (id === 'geminikey' && dir === 0) {
    openOsk({
      label: 'Clave de API de Gemini',
      hint: 'aistudio.google.com/apikey (gratuita). Puedes pegarla con Ctrl+V.',
      value: app.config.geminiKey ?? '',
      maxLen: 120,
      onDone: (v) => {
        const key = v.replace(/\s+/g, '');
        void patchConfig({ geminiKey: key }).then(() => {
          toast(key ? 'Clave de Gemini guardada · buscando modelos…' : 'Clave de Gemini quitada');
          if (key) void refreshGeminiModels(key);
        });
      },
    });
  } else if (id === 'geminimodel') {
    const list = geminiModelList();
    if (dir === 0) {
      openOsk({
        label: 'Modelo principal de Gemini',
        value: app.config.geminiModel ?? list[0],
        maxLen: 80,
        hint: `Por ejemplo ${list[0]}`,
        onDone: (v) => void patchConfig({ geminiModel: v.trim() || list[0] }),
      });
    } else {
      void patchConfig({ geminiModel: cycle(list, app.config.geminiModel || list[0], dir) });
      blip(880);
    }
  } else if (id === 'geminiauto') {
    void patchConfig({ geminiAutoFallback: app.config.geminiAutoFallback === false });
    blip(1320);
  } else if (id === 'geminirefresh' && dir === 0) {
    void refreshGeminiModels();
  } else if (id === 'dskey' && dir === 0) {
    openOsk({
      label: 'Clave de API de DeepSeek',
      hint: 'platform.deepseek.com → API keys. Puedes pegarla con Ctrl+V.',
      value: app.config.deepseekKey ?? '',
      maxLen: 80,
      onDone: (v) => {
        const key = v.replace(/\s+/g, '');
        void patchConfig({ deepseekKey: key }).then(() => toast(key ? 'Clave de DeepSeek guardada' : 'Clave quitada'));
      },
    });
  } else if (id === 'dsmodel') {
    if (dir === 0) {
      openOsk({ label: 'Modelo de DeepSeek', value: app.config.deepseekModel ?? '', maxLen: 60, hint: 'Por ejemplo deepseek-chat', onDone: (v) => void patchConfig({ deepseekModel: v.trim() || 'deepseek-chat' }) });
    } else {
      void patchConfig({ deepseekModel: cycle(DS_MODELS, app.config.deepseekModel, dir) });
      blip(880);
    }
  } else if (id === 'ankiurl' && dir === 0) {
    openOsk({ label: 'Dirección de AnkiConnect', value: app.config.ankiUrl, maxLen: 120, hint: 'Por defecto http://127.0.0.1:8765', onDone: (v) => void patchConfig({ ankiUrl: v.trim() || 'http://127.0.0.1:8765' }) });
  } else if (id === 'ankitest' && dir === 0) {
    void testAnki();
  } else if (id === 'ankisyncnow' && dir === 0) {
    rd.syncStatus = 'Sincronizando…';
    toast('Sincronizando cola local con Anki y AnkiWeb…', 2600);
    void call<{ synced: number; failed: number; remaining: number; message: string }>('anki_sync_now').then(
      (rep) => {
        rd.queuePending = rep.remaining;
        rd.syncStatus = rep.remaining > 0 ? `${rep.remaining} pendientes` : 'Al día';
        toast(rep.message, 3200);
      },
      (e) => {
        rd.syncStatus = 'Error';
        toast(errText(e), 4200);
      },
    );
  } else if (id === 'ankisyncexit') {
    void patchConfig({ ankiSyncOnExit: app.config.ankiSyncOnExit === false });
    blip(1320);
  } else if (id === 'ankideckwords') {
    const cur = app.config.ankiDeckWords || 'Japonés::Vocabulario';
    if (dir === 0) openOsk({ label: 'Mazo de Vocabulario', value: cur, maxLen: 120, hint: 'Ejemplo: Japonés::Vocabulario', onDone: (v) => void patchConfig({ ankiDeckWords: v.trim() || 'Japonés::Vocabulario' }) });
    else if (!rd.decks.length) toast('Pulsa antes «probar conexión» para traer los mazos', 2600);
    else { void patchConfig({ ankiDeckWords: cycle(rd.decks, cur, dir) }); blip(880); }
  } else if (id === 'ankideck') {
    const cur = app.config.ankiDeckSentences || app.config.ankiDeck || 'Japonés::Frases';
    if (dir === 0) openOsk({ label: 'Mazo de Frases', value: cur, maxLen: 120, hint: 'Ejemplo: Japonés::Frases', onDone: (v) => { const d = v.trim() || 'Japonés::Frases'; void patchConfig({ ankiDeckSentences: d, ankiDeck: d }); } });
    else if (!rd.decks.length) toast('Pulsa antes «probar conexión» para traer los mazos', 2600);
    else { const d = cycle(rd.decks, cur, dir); void patchConfig({ ankiDeckSentences: d, ankiDeck: d }); blip(880); }
  } else if (id === 'ankiwordhint') {
    void patchConfig({ ankiWordHint: app.config.ankiWordHint === false });
    blip(1320);
  } else if (id === 'ankiautograph') {
    void patchConfig({ ankiAutoGraph: app.config.ankiAutoGraph === false });
    blip(1320);
  } else if (id === 'ankicreate' && dir === 0) {
    void call<string>('anki_create_deck').then((d) => { toast(`Mazo «${d}» listo en Anki`, 2600); void testAnki(); }, (e) => toast(errText(e), 4200));
  } else if (id === 'ankimodel') {
    if (dir === 0) openOsk({ label: 'Tipo de nota de Anki', value: app.config.ankiModel, maxLen: 120, hint: 'Ejemplo: Lapis', onDone: (v) => void setModel(v.trim()) });
    else if (!rd.models.length) toast('Pulsa antes «probar conexión» para traer los tipos de nota', 2600);
    else { void setModel(cycle(rd.models.filter((m) => m !== OWN_MODEL), app.config.ankiModel, dir, true)); blip(880); }
  } else if (id === 'ankistyle') {
    if (dir === 0) {
      void call<string>('anki_apply_style').then((n) => toast(`Diseño «${n}» aplicado en Anki`, 2600), (e) => toast(errText(e), 4200));
    } else {
      void patchConfig({ ankiStyle: cycle(STYLES.map((s) => s.id), app.config.ankiStyle, dir) });
      blip(880);
    }
  } else if (id === 'ankiauto') {
    void patchConfig({ ankiAutostart: !app.config.ankiAutostart });
    blip(1320);
  } else if (id === 'ankiexe' && dir === 0) {
    openOsk({ label: 'Ruta de anki.exe', value: app.config.ankiExe, maxLen: 260, hint: 'Vacío = buscarlo solo. Ejemplo: C:\\Program Files\\Anki\\anki.exe', onDone: (v) => void patchConfig({ ankiExe: v.trim().replace(/^"|"$/g, '') }) });
  } else if (id === 'phrasesreview' && dir === 0) {
    void openPhrases(null, 'todos los juegos', false);
  } else if (id === 'audioengine' && dir === 0) {
    if (rd.engine?.installing) {
      toast('La descarga del motor neural ya está en marcha', 2400);
      return;
    }
    toast('Descargando motor neural de audio (~167 MB)…', 3000);
    void call<AudioEngineStatus>('audio_engine_install').then((st) => {
      rd.engine = st;
    }, (e) => toast(errText(e), 4200));
  } else if (id.startsWith('map_')) {
    const slot = SLOT[id].slot;
    const set = (f: string) => void patchConfig({ ankiMap: { ...app.config.ankiMap, [slot]: f.trim() } });
    if (dir === 0) openOsk({ label: SLOT[id].l, value: app.config.ankiMap[slot], maxLen: 60, hint: 'Nombre exacto del campo; vacío = no se envía', onDone: set });
    else if (!rd.fields.length) toast('Pulsa antes «probar conexión» para traer los campos', 2600);
    else { set(cycle(rd.fields, app.config.ankiMap[slot], dir, true)); blip(880); }
  }
}
