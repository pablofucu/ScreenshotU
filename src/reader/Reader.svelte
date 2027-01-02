<script lang="ts">
  // Pagina de estudio: la frase actual con su barra de ayuda (traduccion tapada, «Estoy perdido», guardar, Anki),
  // las palabras en acordeon (nuevas, gramatica, conocidas) y un pie con las estadisticas de la sesion.
  // Todo lo que usa IA, Anki o audio lo hace la app: aqui solo se piden cosas por WebSocket y se pintan las respuestas.
  import { onMount, tick } from 'svelte';
  import type { AnkiState, AudioEngineStatus, AudioInfo, AudioSessionDiag, DictState, Explanation, NovelPrefs, QueuedCard, QueueSummary, ReadLive, ReadStats, ReaderLine, ReaderMsg, ShotRef, TranslationGraph, WordInfo } from '../lib/novel-types';
  import { connect, type Link } from './ws';
  import { createDemoLink, demoPrefs } from './demo';
  import { lineHtml } from './render';
  import { ICON, demo, fmtDur, fmtNum } from './util';
  import WordList from './WordList.svelte';
  import AnkiModal, { type SendOpts } from './AnkiModal.svelte';
  import AudioStudioPanel from './AudioStudioPanel.svelte';
  import TranslationGraphView from './TranslationGraphView.svelte';
  import NotebookView from './NotebookView.svelte';
  import Stats from './Stats.svelte';
  import HookPanel from './HookPanel.svelte';
  import type { HookApi } from '../hook/api';

  const GRAY = 'var(--rd-gray)';
  const MAX_LINES = 500;
  const FS_MIN = 16;
  const FS_MAX = 72;

  /** Estado de una linea: lo que la app ha respondido (IA, glosario, audio). */
  interface LineSt {
    translation: string | null;
    explanation: Explanation | null;
    graph: TranslationGraph | null; gLoading: boolean; gError: string; gModel: string | null; gSwitchedFrom: string | null;
    starred: boolean; inAnki: boolean; hasAudio: boolean; hasSynth: boolean; audioVer: number;
  }
  const BLANK: LineSt = {
    translation: null, explanation: null,
    graph: null, gLoading: false, gError: '', gModel: null, gSwitchedFrom: null,
    starred: false, inAnki: false, hasAudio: false, hasSynth: false, audioVer: 0,
  };

  let lines = $state<ReaderLine[]>([]);
  let prefs = $state<NovelPrefs | null>(null);
  let game = $state<string | null>(null);
  let closed = $state(false); // el juego se cerro
  let online = $state(false);
  let dicts = $state<DictState | null>(null);
  let reader = $state<{ furigana: 'all' | 'off'; posColors: boolean; fontSize: number }>({ furigana: 'all', posColors: true, fontSize: 30 });
  let stick = $state(true); // seguir el final del historial
  let selId = $state<number | null>(null); // frase elegida en el historial (null = la ultima)
  let scroller: HTMLElement | undefined = $state();
  let latestH = $state(0);
  let link: Link | null = null;

  // palabras
  let known = $state(new Set<string>());
  let filter = $state<'all' | 'new'>('all');
  let openKey = $state<string | null>(null);
  let hoverTok = $state(-1);
  let hoverRow = $state<string | null>(null);
  let wordList: WordList | undefined = $state();
  let ankiDone = $state(new Set<string>());

  // ayuda (gráfico de traducción v2 unificado en T)
  let st = $state<Record<number, LineSt>>({});
  let trOpen = $state(false);
  let trScreen = $state<'map' | 'verbs'>('map');
  let trWordPicker = $state(false);
  let trPickedIdx = $state(0);
  let localTDown = false;
  let localTOpenedThisPress = false;
  let localTHoldFired = false;
  let localTHoldTimer: number | undefined;

  // Anki y audio automatico retroactivo
  let anki = $state<AnkiState | null>(null);
  let shots = $state<ShotRef[]>([]);
  let ankiFor = $state<{ lineId: number; word: WordInfo | null; openTrimmer?: boolean } | null>(null);
  let sending = $state(false);
  let ankiErr = $state('');
  let audioMap = $state<Record<number, AudioInfo>>({});
  let audioEngine = $state<AudioEngineStatus | null>(null);
  let audioDiag = $state<AudioSessionDiag | null>(null);
  let aOpen = $state(false);
  let toastMsg = $state<{ msg: string; bad: boolean } | null>(null);
  let toastTimer: number | undefined;

  // Cuaderno unificado (pestaña integrada en 2 pantallas)
  let viewTab = $state<'read' | 'notebook'>('read');
  let nbCards = $state<QueuedCard[]>([]);
  let nbSummary = $state<QueueSummary | null>(null);
  let nbAllSummary = $state<QueueSummary | null>(null);
  let nbScopeAll = $state(false);
  const nbCount = $derived(nbSummary?.total ?? nbCards.length);

  // estadisticas de la sesion
  let startedAt = $state(Date.now());
  let now = $state(Date.now());
  let chars = $state(0);
  let sentCount = $state(0);
  const seenIds = new Set<number>();
  // Sesion de lectura segun la app (caracteres japoneses sin repetidas, tiempo activo sin pausas) y ventana de estadisticas.
  let live = $state<ReadLive | null>(null);
  let sOpen = $state(false);
  let readStats = $state<ReadStats | null>(null);

  // Configuracion del texthook: los comandos y eventos de la ventana «Texthook» van por el WebSocket.
  let hOpen = $state(false);
  let hookSeq = 0;
  const hookCalls = new Map<number, { ok: (v: unknown) => void; fail: (e: unknown) => void }>();
  const hookSubs = new Map<string, Set<(p: unknown) => void>>();
  // Al caer la conexión, las llamadas del hook en vuelo no van a recibir respuesta: se rechazan.
  function onLinkState(o: boolean) {
    online = o;
    if (!o) {
      for (const c of hookCalls.values()) c.fail('Sin conexión con la app');
      hookCalls.clear();
    }
  }
  const hookApi: HookApi | null = demo
    ? null // modo demo: la ventana usa su propio backend simulado
    : {
        call<T>(cmd: string, args?: Record<string, unknown>) {
          if (!online) return Promise.reject('Sin conexión con la app');
          const id = ++hookSeq;
          return new Promise<T>((ok, fail) => {
            hookCalls.set(id, { ok: ok as (v: unknown) => void, fail });
            if (!send({ type: 'hook', id, cmd, args: args ?? {} })) {
              hookCalls.delete(id);
              fail('Sin conexión con la app');
              return;
            }
            window.setTimeout(() => {
              if (hookCalls.delete(id)) fail('La app no ha contestado a tiempo');
            }, 30000);
          });
        },
        on<T>(event: string, cb: (p: T) => void) {
          const set = hookSubs.get(event) ?? new Set();
          hookSubs.set(event, set);
          const f = cb as (p: unknown) => void;
          set.add(f);
          return Promise.resolve(() => void set.delete(f));
        },
      };

  const latest = $derived(lines.length ? lines[lines.length - 1] : null);
  const current = $derived((selId !== null && lines.find((l) => l.id === selId)) || latest);
  const prevLine = $derived.by(() => {
    if (!current) return null;
    const idx = lines.findIndex((l) => l.id === current.id);
    if (idx <= 0) return null;
    const prev = lines[idx - 1];
    return { who: prev.who, text: prev.text };
  });
  const cur = $derived<LineSt>((current && st[current.id]) || BLANK);
  const hasDict = $derived(!!dicts?.names.length);
  // Altura de la franja de frases: la de la ultima frase; al subir por el historial (o con una anterior elegida) se amplia.
  const expanded = $derived(!stick || selId !== null);
  const stageH = $derived(expanded ? '55vh' : `min(${Math.max(latestH, reader.fontSize * 2.6) + 30}px, 55vh)`);
  const newWordCount = $derived.by(() => {
    const s = new Set<string>();
    for (const l of lines) for (const w of l.words ?? []) if (!known.has(w.base)) s.add(w.base);
    return s.size;
  });
  const minutes = $derived(Math.max(0, Math.floor((now - startedAt) / 60000)));
  // Tiempo activo en pantalla: el de la app mas el tramo en curso mientras no haya pausa larga.
  const activeMs = $derived(live ? live.activeMs + (live.lastMs > 0 && now > live.lastMs && now - live.lastMs <= live.pauseMs ? now - live.lastMs : 0) : 0);
  const speed = $derived(live && activeMs >= 30000 && live.chars > 0 ? Math.round((live.chars * 3600000) / activeMs) : 0);
  // Resaltado de palabra <-> fila: lo que se ve marcado en el texto de la frase actual.
  const hlProp = $derived.by((): number | [number, number] => {
    if (hoverRow?.startsWith('g:')) return current?.grammar?.[Number(hoverRow.slice(2))]?.toks ?? -1;
    if (hoverRow?.startsWith('w:')) return Number(hoverRow.slice(2));
    return hoverTok;
  });

  function setPrefs(p: NovelPrefs | null) {
    prefs = p;
    if (p?.reader) reader = { furigana: p.reader.furigana === 'off' ? 'off' : 'all', posColors: !!p.reader.posColors, fontSize: p.reader.fontSize || 30 };
  }

  function addLine(l: ReaderLine) {
    const i = lines.findIndex((x) => x.id === l.id);
    if (i >= 0) {
      lines[i] = l;
      return;
    }
    lines.push(l);
    if (!seenIds.has(l.id)) {
      seenIds.add(l.id);
      chars += l.text.length;
    }
    if (lines.length > MAX_LINES) {
      const removed = lines.splice(0, lines.length - MAX_LINES);
      for (const r of removed) delete st[r.id];
      if (seenIds.size > MAX_LINES * 4) {
        seenIds.clear();
        for (const x of lines) seenIds.add(x.id);
      }
    }
    if (stick) selId = null;
  }

  const lineSt = (id: number): LineSt => (st[id] ??= { ...BLANK });

  function toast(msg: string, bad = false) {
    toastMsg = { msg, bad };
    clearTimeout(toastTimer);
    toastTimer = window.setTimeout(() => (toastMsg = null), 2600);
  }

  function onMsg(m: ReaderMsg) {
    if (m.type === 'hello') {
      ankiFor = null;
      sending = false;
      ankiErr = '';
      if (m.game !== game) {
        // cambio de juego: lo que dependía del anterior se descarta
        audioMap = {};
        hOpen = false;
        seenIds.clear();
        chars = 0;
        sentCount = 0;
        ankiDone = new Set();
      }
      game = m.game;
      closed = false;
      setPrefs(m.prefs);
      if (m.dicts) dicts = m.dicts;
      if (m.audioEngine) audioEngine = m.audioEngine;
      if (m.audioDiag) {
        audioDiag = m.audioDiag;
        audioEngine = m.audioDiag.engine;
      }
      known = new Set(m.known ?? []);
      anki = m.anki ?? anki;
      shots = m.shots ?? [];
      live = m.readLive ?? null;
      lines = [];
      st = {};
      audioMap = {};
      selId = null;
      trOpen = false;
      trScreen = 'map';
      if (m.notebook) {
        nbCards = m.notebook.cards ?? [];
        nbSummary = m.notebook.summary ?? null;
        nbAllSummary = m.notebook.allSummary ?? null;
        nbScopeAll = !!m.notebook.scopeAll;
      }
      (m.history ?? []).forEach(addLine);
      stick = true;
      if (m.needHook && m.game) hOpen = true; // primera vez con este juego: hay que elegir el hilo de texto
      send({ type: 'notebookList', scopeAll: nbScopeAll });
      send({ type: 'ankiTest' }); // el estado guardado puede ser de antes de abrir Anki
    } else if (m.type === 'line') {
      closed = false;
      addLine(m.line);
    } else if (m.type === 'prefs') {
      setPrefs(m.prefs);
    } else if (m.type === 'dicts') {
      dicts = m.dicts;
    } else if (m.type === 'known') {
      known = new Set(m.list);
    } else if (m.type === 'ai') {
      const s = lineSt(m.lineId);
      if (m.error) {
        s.gLoading = false;
        s.gError = m.error;
      } else if (m.graph) {
        s.gLoading = false;
        s.gError = '';
        s.graph = m.graph;
        s.translation = m.text ?? m.graph.translation ?? s.translation;
        if (m.explanation) s.explanation = m.explanation;
        s.gModel = m.model ?? m.graph.model ?? null;
        s.gSwitchedFrom = m.switchedFrom ?? null;
        if (m.switchedFrom && s.gModel) {
          toast(`Cuota agotada en ${m.switchedFrom} → usando ${s.gModel}`);
        }
      } else if (m.done) {
        s.gLoading = false;
        if (m.text) s.translation = m.text;
        if (m.explanation) s.explanation = m.explanation;
      }
    } else if (m.type === 'tAction') {
      handleTAction(m.action);
    } else if (m.type === 'phrase') {
      const s = lineSt(m.lineId);
      s.starred = m.starred;
      s.inAnki = m.inAnki;
      if (m.hasAudio !== s.hasAudio || m.hasSynth !== s.hasSynth) s.audioVer = Date.now();
      s.hasAudio = m.hasAudio;
      s.hasSynth = m.hasSynth;
      if (m.translation) s.translation = m.translation;
      if (m.explanation) s.explanation = m.explanation;
      if (m.graph) {
        s.graph = m.graph;
        s.gModel = m.graph.model ?? s.gModel;
      }
    } else if (m.type === 'anki') {
      anki = m.state;
    } else if (m.type === 'shots') {
      shots = m.shots;
    } else if (m.type === 'audioInfo') {
      const { type: _t, ...info } = m;
      audioMap[info.lineId] = info;
      audioEngine = info.engine;
      if (info.hasClip) {
        const s = lineSt(info.lineId);
        s.hasAudio = true;
        s.audioVer = info.audioVer;
      }
    } else if (m.type === 'audioEngine') {
      audioEngine = m.engine;
      if (audioDiag) audioDiag = { ...audioDiag, engine: m.engine };
      if (ankiFor && audioMap[ankiFor.lineId]) {
        audioMap[ankiFor.lineId] = { ...audioMap[ankiFor.lineId], engine: m.engine };
      }
    } else if (m.type === 'audioDiag') {
      audioDiag = m.diag;
      audioEngine = m.diag.engine;
    } else if (m.type === 'ankiResult') {
      const mine = !!ankiFor && ankiFor.lineId === m.lineId;
      if (mine) sending = false;
      if (m.queue && anki) anki = { ...anki, queue: m.queue };
      if (m.ok) {
        if (mine) ankiFor = null;
        sentCount++;
        if (m.word) {
          ankiDone.add(m.word);
          ankiDone = new Set(ankiDone);
        } else {
          lineSt(m.lineId).inAnki = true;
        }
        const target = m.word ? `«${m.word}» → Vocabulario` : 'Frase → Frases';
        if (m.word) {
          if (m.hasWordAudio && m.hasAudio) toast(`${target} · pronunciación + audio de frase`);
          else if (m.hasWordAudio) toast(`${target} · con pronunciación`);
          else if (m.hasAudio) toast(`${target} · solo audio de frase`);
          else toast(`${target} · sin audio`);
        } else if (m.hasAudio) {
          const aud = m.audioScore && m.audioScore > 0 ? ` · voz ${Math.round(m.audioScore * 100)} %` : ' · con audio';
          toast(`${target}${aud}`);
        } else if (m.audioReason === 'noEngine') {
          toast(`${target} · SIN AUDIO: falta instalar el motor neural en este PC (Ajustar o Ajustes › Lectura)`, true);
        } else {
          const why =
            m.audioReason === 'mismatch' ? 'solo música/ruido'
              : m.audioReason === 'bleedPrev' || m.audioReason === 'bleedNext' ? 'cola de otra frase'
                : m.audioReason === 'noSession' || m.audioReason === 'expired' ? 'fuera del búfer'
                  : 'sin doblaje';
          toast(`${target} · ${why}`);
        }
      } else if (mine) ankiErr = m.error ?? 'No se pudo guardar la tarjeta.';
      else toast(m.error ?? 'No se pudo guardar la tarjeta.', true);
    } else if (m.type === 'notebook') {
      nbCards = m.cards ?? [];
      nbSummary = m.summary ?? null;
      nbAllSummary = m.allSummary ?? nbAllSummary;
      nbScopeAll = !!m.scopeAll;
    } else if (m.type === 'toast') {
      toast(m.msg, !!m.bad);
    } else if (m.type === 'readLive') {
      live = m.live;
    } else if (m.type === 'stats') {
      readStats = m.stats;
    } else if (m.type === 'hookRes') {
      const c = hookCalls.get(m.id);
      hookCalls.delete(m.id);
      if (m.ok) c?.ok(m.value);
      else c?.fail(m.error ?? 'Error');
    } else if (m.type === 'hookEvt') {
      hookSubs.get(m.event)?.forEach((f) => f(m.payload));
    } else if (m.type === 'bye') {
      closed = true;
    }
  }

  // Color de la burbuja: el del personaje en las preferencias (asi se recolorea al cambiarlo) o el de la linea; gris por defecto.
  function colorOf(l: ReaderLine): string {
    const c = prefs?.characters?.find((c) => c.name === l.who);
    if (c) return c.color ?? l.color ?? GRAY;
    return l.color ?? GRAY;
  }

  // ---- barra de herramientas
  function changed() {
    link?.send({ type: 'prefs', reader: { furigana: reader.furigana, posColors: reader.posColors, fontSize: reader.fontSize } });
    if (prefs) prefs = { ...prefs, reader: { ...reader } };
  }
  const toggleFurigana = () => {
    reader.furigana = reader.furigana === 'all' ? 'off' : 'all';
    changed();
  };
  const toggleColors = () => {
    reader.posColors = !reader.posColors;
    changed();
  };
  const size = (d: number) => {
    reader.fontSize = Math.min(FS_MAX, Math.max(FS_MIN, reader.fontSize + d));
    changed();
  };

  // ---- historial: scroll automatico al final
  // El historial va en `column-reverse`: el navegador ancla el final (scrollTop 0 = abajo del todo, negativo hacia arriba),
  // asi la ultima frase sigue entera aunque la franja cambie de altura o lleguen lineas mientras se anima.
  const atBottom = () => !scroller || Math.abs(scroller.scrollTop) < 24;
  function onScroll() {
    stick = atBottom();
  }
  async function toBottom() {
    await tick();
    scroller?.scrollTo({ top: 0 });
  }
  function goBottom() {
    stick = true;
    selId = null;
    toBottom();
  }
  $effect(() => {
    // Se reejecuta al llegar lineas o cambiar el tamano/furigana (cambia la altura).
    lines.length;
    reader.fontSize;
    reader.furigana;
    stageH;
    if (stick) toBottom();
  });

  // Al cambiar de frase: se cierra el gráfico de traducción y el acordeón.
  let lastId: number | null = null;
  $effect(() => {
    const id = current?.id ?? null;
    if (id !== lastId) {
      lastId = id;
      trOpen = false;
      trScreen = 'map';
      openKey = null;
      hoverTok = -1;
      hoverRow = null;
      wordList?.scrollTop();
    }
  });

  // Sincroniza el estado abierto/cerrado con el hook global T de la app (modo 2 pantallas).
  $effect(() => {
    send({ type: 'translationState', open: trOpen && !ankiFor && !hOpen && !sOpen && !aOpen });
  });

  /** Mide la ultima frase (`active`) para ajustar la altura de la franja. */
  function measure(el: HTMLElement, active: boolean) {
    let ro: ResizeObserver | undefined;
    const set = (a: boolean) => {
      ro?.disconnect();
      ro = undefined;
      if (!a) return;
      ro = new ResizeObserver(() => (latestH = el.offsetHeight));
      ro.observe(el);
    };
    set(active);
    return { update: set, destroy: () => ro?.disconnect() };
  }

  // ---- palabra del texto <-> fila
  function tokAt(e: Event): number {
    const w = (e.target as HTMLElement | null)?.closest?.('.w') as HTMLElement | null;
    return w?.dataset.i ? Number(w.dataset.i) : -1;
  }
  function pick(l: ReaderLine, e: MouseEvent) {
    if (window.getSelection()?.toString()) return; // seleccionando texto (Yomitan, copiar)
    if (l.id !== current?.id) {
      selId = l.id === latest?.id ? null : l.id;
      return;
    }
    const i = tokAt(e);
    if (i < 0) return;
    const t = l.toks[i];
    const base = t?.base ?? t?.parts.map((p) => p[0]).join('');
    const w = l.words?.find((w) => w.base === base);
    const gi = l.grammar?.findIndex((g) => i >= g.toks[0] && i <= g.toks[1]) ?? -1;
    const key = w ? `w:${w.tok}` : gi >= 0 ? `g:${gi}` : null;
    if (!key) return;
    if (w && known.has(w.base) && filter === 'new') filter = 'all';
    openKey = key;
    tick().then(() => wordList?.reveal(key));
  }

  // ---- acciones
  const send = (m: Record<string, unknown>): boolean => link?.send(m) ?? false;
  const NOLINK = 'Sin conexión con la app';

  function toggleKnown(base: string) {
    if (!send({ type: 'known', base })) { toast(NOLINK, true); return; }
    const n = new Set(known);
    n.has(base) ? n.delete(base) : n.add(base);
    known = n; // optimista; la app contesta con la lista buena
    if (openKey && current?.words?.find((w) => `w:${w.tok}` === openKey)?.base === base && n.has(base)) openKey = null;
    toast(n.has(base) ? `${base} marcada como conocida` : `${base} vuelve a la lista`);
  }

  function openTranslation(force = false) {
    if (!current) return;
    trOpen = true;
    trScreen = 'map';
    const s = lineSt(current.id);
    if (!force && (s.graph || s.gLoading)) return;
    if (!send({ type: 'translateGraph', lineId: current.id, force })) {
      s.gError = NOLINK;
      return;
    }
    s.gLoading = true;
    s.gError = '';
    if (force) {
      s.graph = null;
      s.translation = null;
    }
  }

  function closeTranslation() {
    trOpen = false;
    trScreen = 'map';
    trWordPicker = false;
    trPickedIdx = 0;
  }

  function handleTAction(action: 'open' | 'close' | 'holdStart' | 'holdEnd' | 'toggleScreen' | 'screenMap' | 'screenVerbs' | 'saveSentence' | 'adjustSentence' | 'pickWord' | 'wordPrev' | 'wordNext' | 'confirmWord') {
    if (ankiFor || hOpen || sOpen || aOpen) return;
    const ws = current?.words ?? [];
    if (action === 'open') openTranslation(false);
    else if (action === 'close') { if (trWordPicker) trWordPicker = false; else closeTranslation(); }
    else if (action === 'holdStart') { if (trOpen) trScreen = 'verbs'; }
    else if (action === 'holdEnd') { if (trOpen) trScreen = 'map'; }
    else if (action === 'toggleScreen') { if (trOpen) trScreen = trScreen === 'map' ? 'verbs' : 'map'; }
    else if (action === 'screenMap') { if (trOpen) trScreen = 'map'; }
    else if (action === 'screenVerbs') { if (trOpen) trScreen = 'verbs'; }
    else if (action === 'saveSentence') { if (current) quickSaveCard(current.id, null); }
    else if (action === 'adjustSentence') { if (current) openAnki(null, true); }
    else if (action === 'pickWord') { if (trOpen && ws.length) { trWordPicker = !trWordPicker; trPickedIdx = Math.max(0, ws.findIndex((w) => !known.has(w.base))); } }
    else if (action === 'wordPrev' || action === 'wordNext') { if (trOpen && trWordPicker && ws.length) trPickedIdx = (trPickedIdx + (action === 'wordNext' ? 1 : -1) + ws.length) % ws.length; }
    else if (action === 'confirmWord') { if (trOpen && trWordPicker && current && ws.length) quickSaveCard(current.id, ws[((trPickedIdx % ws.length) + ws.length) % ws.length]); }
  }
  function quickSaveCard(lineId: number, word: WordInfo | null) {
    if (!send({
      type: 'anki',
      quick: true,
      lineId,
      word: word?.base ?? null,
      tok: word?.tok ?? null,
      shotLineId: lineId,
      audio: 'auto',
      deck: word ? (anki?.deckWords || 'Japonés::Vocabulario') : (anki?.deckSentences || 'Japonés::Frases'),
      model: anki?.model || '',
      wordHint: anki?.wordHint ?? true,
      autoGraph: anki?.autoGraph ?? true,
    })) {
      toast(NOLINK, true);
    }
  }
  function openAnki(word: WordInfo | null, openTrimmer = false) {
    if (!current) return;
    ankiFor = { lineId: current.id, word, openTrimmer };
    if (!anki?.ok) testAnki();
    sending = false;
    ankiErr = '';
  }
  function openAnkiForLine(lineId: number, word: WordInfo | null, openTrimmer = true) {
    aOpen = false;
    ankiFor = { lineId, word, openTrimmer };
    if (!anki?.ok) testAnki();
    sending = false;
    ankiErr = '';
  }
  $effect(() => {
    if (!aOpen) return;
    send({ type: 'audioDiagGet' });
    const id = window.setInterval(() => send({ type: 'audioDiagGet' }), 1200);
    return () => clearInterval(id);
  });
  const extractAudio = (lineId: number, force: boolean) => {
    if (!send({ type: 'audioExtract', lineId, force })) toast(NOLINK, true);
  };
  const trimAudio = (lineId: number, startMs: number, endMs: number) => {
    if (!send({ type: 'audioTrim', lineId, startMs, endMs })) toast(NOLINK, true);
  };
  const expandAudio = (lineId: number) => {
    if (!send({ type: 'audioRescueExpand', lineId })) toast(NOLINK, true);
  };
  const installAudioEngine = (lineId: number) => {
    if (!send({ type: 'audioEngineInstall', lineId })) toast(NOLINK, true);
  };
  function sendAnki(o: SendOpts) {
    if (!ankiFor) return;
    ankiErr = '';
    const fl = lines.find((l) => l.id === ankiFor!.lineId) ?? current;
    if (!fl) return;
    const w = ankiFor.word;
    if (!send({ type: 'anki', lineId: fl.id, word: w?.base ?? null, tok: w?.tok ?? null, ...o })) { ankiErr = NOLINK; return; }
    sending = true;
  }
  const testAnki = () => send({ type: 'ankiTest' });
  const syncAnki = () => send({ type: 'ankiSync' });
  const qPend = $derived((anki?.queue?.pending ?? 0) + (anki?.queue?.error ?? 0));

  function onKeyDown(e: KeyboardEvent) {
    const t = e.target as HTMLElement | null;
    if (t && (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.tagName === 'SELECT' || t.isContentEditable)) return;
    if (e.ctrlKey || e.altKey || e.metaKey || ankiFor || hOpen || sOpen || aOpen) return;
    const k = e.key.toLowerCase();
    if (k === 'escape' && trOpen) {
      e.preventDefault();
      closeTranslation();
      return;
    }
    if (k === 't') {
      if (e.repeat || localTDown) return;
      localTDown = true;
      localTHoldFired = false;
      if (!trOpen) {
        localTOpenedThisPress = true;
        openTranslation(false);
      } else {
        localTOpenedThisPress = false;
        clearTimeout(localTHoldTimer);
        localTHoldTimer = window.setTimeout(() => {
          if (localTDown && trOpen) {
            localTHoldFired = true;
            trScreen = 'verbs';
          }
        }, 240);
      }
    } else if (k === 'f') {
      if (!e.repeat && current) {
        e.preventDefault();
        if (e.shiftKey) openAnki(null, true);
        else quickSaveCard(current.id, null);
      }
    } else if (k === 'a' && !trOpen && viewTab === 'read') {
      if (!e.repeat) openAnki(openKey?.startsWith('w:') ? (current?.words?.find((w) => `w:${w.tok}` === openKey) ?? null) : null, true);
    }
  }
  function onKeyUp(e: KeyboardEvent) {
    if (e.key.toLowerCase() === 't' && localTDown) {
      localTDown = false;
      clearTimeout(localTHoldTimer);
      const wasOpenPress = localTOpenedThisPress;
      const wasHold = localTHoldFired;
      localTOpenedThisPress = false;
      localTHoldFired = false;
      if (wasOpenPress) return;
      if (wasHold) trScreen = 'map';
      else if (trOpen) closeTranslation();
    }
  }

  const dictCmd = (type: 'openDicts' | 'reloadDicts') => link?.send({ type });

  onMount(() => {
    const tick = window.setInterval(() => (now = Date.now()), 5000);
    if (demo) {
      setPrefs(structuredClone(demoPrefs) as NovelPrefs);
      link = createDemoLink(onMsg, (o) => (online = o));
    } else link = connect(onMsg, onLinkState);
    return () => {
      clearInterval(tick);
      clearTimeout(localTHoldTimer);
      link?.close();
    };
  });

  const initial = (n: string) => Array.from(n.trim())[0] ?? '?';
</script>

<svelte:window onkeydown={onKeyDown} onkeyup={onKeyUp} />

<div class="bg" aria-hidden="true">
  <i class="blob w" style="left:-8%;top:-14%;width:46vmax;height:46vmax"></i>
  <i class="blob a" style="right:-12%;top:8%;width:42vmax;height:42vmax"></i>
  <i class="blob w" style="left:30%;bottom:-24%;width:52vmax;height:52vmax"></i>
  <i class="blob a" style="left:-10%;bottom:-18%;width:34vmax;height:34vmax"></i>
</div>

<header class="top">
  <div class="crumb pill">
    <span class="dot" class:on={online} title={online ? 'Conectado' : 'Sin conexión con la app'}></span>
    <span>Lectura</span>
    {#if game}<span class="sep">›</span><span class="cur jp">{game}</span>{/if}
    {#if !online}<span class="off">Sin conexión…</span>{:else if closed}<span class="off">Juego cerrado</span>{/if}
  </div>
  <div class="seg pill" role="tablist" aria-label="Vista principal">
    <button type="button" role="tab" aria-selected={viewTab === 'read'} class:on={viewTab === 'read'} onclick={() => (viewTab = 'read')}>
      Lectura en vivo
    </button>
    <button
      type="button"
      role="tab"
      aria-selected={viewTab === 'notebook'}
      class:on={viewTab === 'notebook'}
      onclick={() => {
        viewTab = 'notebook';
        send({ type: 'notebookList', scopeAll: nbScopeAll });
      }}
    >
      Cuaderno ({nbCount})
    </button>
  </div>
  <span class="sp"></span>
  <button class="ankist pill" class:ok={anki?.ok || qPend === 0} class:bad={!!anki?.queue?.error}
    onclick={() => (qPend > 0 ? syncAnki() : testAnki())}
    title={qPend > 0 ? `${qPend} tarjeta(s) pendientes en cola local · clic para sincronizar ahora con Anki y AnkiWeb` : anki?.ok ? 'AnkiConnect conectado (clic para comprobar)' : 'Anki cerrado (las tarjetas se guardan en la cola local y se sincronizan al cerrar la novela)'}>
    <i></i>Anki{#if qPend > 0}<b>· {qPend} en cola</b>{:else if anki?.clientHost}<b>· vía {anki.clientHost}</b>{:else if anki?.ok}<b>· conectado</b>{:else}<b>· cola lista</b>{/if}
  </button>
  <button
    class="ankist pill"
    class:ok={!!(audioDiag?.engine ?? audioEngine)?.ready}
    class:warn={!!(audioDiag?.engine ?? audioEngine) && !(audioDiag?.engine ?? audioEngine)?.ready}
    onclick={() => { aOpen = true; send({ type: 'audioDiagGet' }); }}
    title="Estudio de audio de frases: motor neural local, señal WASAPI en vivo y rescate de onda"
  >
    <i></i>Audio{#if (audioDiag?.engine ?? audioEngine)?.installing}<b>· {(audioDiag?.engine ?? audioEngine)?.progress}%</b>{:else if (audioDiag?.engine ?? audioEngine) && !(audioDiag?.engine ?? audioEngine)?.ready}<b>· sin motor</b>{:else if audioDiag?.ring?.active}<b>· listo</b>{/if}
  </button>
  <button class="ankist pill" onclick={() => (sOpen = true)} title="Estadísticas de lectura: velocidad, días, palabras nuevas">{@html ICON.chart}Estadísticas</button>
  <button class="ankist pill" onclick={() => (hOpen = true)} title="Configuración del texthook: hilo de texto, filtros, personajes, códigos H">{@html ICON.gear}Texthook</button>
  <button class="ankist pill" onclick={() => { if (!send({ type: 'switchMode', mode: 'overlay' })) toast(NOLINK, true); else toast('Activando lector en una pantalla…'); }} title="Pasar al overlay nativo sobre la propia pantalla del juego (ideal en 1 monitor o en la tele)">Una pantalla</button>
  <div class="tools pill" role="toolbar" aria-label="Opciones de lectura">
    <button class="tl" class:on={reader.furigana === 'all'} onclick={toggleFurigana} aria-pressed={reader.furigana === 'all'}>ふりがな</button>
    <button class="tl" class:on={reader.posColors} onclick={toggleColors} aria-pressed={reader.posColors}>Colores</button>
    <span class="sep"></span>
    <button class="tl" onclick={() => size(-2)} disabled={reader.fontSize <= FS_MIN} aria-label="Reducir texto">A−</button>
    <span class="fs">{reader.fontSize}</span>
    <button class="tl" onclick={() => size(2)} disabled={reader.fontSize >= FS_MAX} aria-label="Aumentar texto">A+</button>
  </div>
</header>

<div class="layout" style="--fs:{reader.fontSize}px">
  {#if viewTab === 'notebook'}
    <NotebookView
      mode="embedded"
      cards={nbCards}
      summary={nbSummary}
      allSummary={nbAllSummary}
      scopeAll={nbScopeAll}
      {anki}
      {audioEngine}
      furigana={reader.furigana === 'all'}
      onrefresh={(all) => {
        nbScopeAll = all;
        send({ type: 'notebookList', scopeAll: all });
      }}
      onsync={syncAnki}
      ondelete={(id) => send({ type: 'notebookDelete', id, scopeAll: nbScopeAll })}
      onrequeue={(id) => send({ type: 'notebookRequeue', id, scopeAll: nbScopeAll })}
    />
  {:else}
  <!-- Frases: la ultima abajo del todo de la franja; deslizando hacia arriba, las anteriores -->
  <section class="stage" class:hist={expanded} style="height:{lines.length ? stageH : 'auto'}">
    <main bind:this={scroller} onscroll={onScroll}>
      <div class="log">
        {#each lines as l, i (l.id)}
          {@const last = i === lines.length - 1}
          {@const sel = l.id === current?.id}
          <article class="line" class:latest={last && !closed} class:sel class:narr={!l.who} style={l.who ? `--c:${colorOf(l)}` : ''} use:measure={last}>
            {#if l.who}<div class="ico" aria-hidden="true">{initial(l.who)}</div>{/if}
            <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions, a11y_mouse_events_have_key_events -->
            <div class="bubble" onclick={(e) => pick(l, e)}
              onmouseover={(e) => sel && (hoverTok = tokAt(e))} onmouseleave={() => (hoverTok = -1)}>
              {#if l.who}<div class="name">{l.who}</div>{/if}
              <p class="tx jp" class:pos={reader.posColors} lang="ja">{@html lineHtml(l, reader.furigana === 'all', { known, grammar: l.grammar, hl: sel ? hlProp : -1 })}</p>
            </div>
          </article>
        {/each}
        {#if lines.length === 0}
          <div class="rd-empty">
            {#if closed}
              <b>Juego cerrado</b>
              <span>La lectura se reanudará al abrir otra novela.</span>
            {:else}
              <b>Esperando texto…</b>
              <span class="dots"><i></i><i></i><i></i></span>
            {/if}
          </div>
        {:else if closed}
          <div class="closed pill">Juego cerrado</div>
        {/if}
      </div>
    </main>
    {#if expanded && lines.length}
      <button class="goend" onclick={goBottom}>Última frase <span aria-hidden="true">↓</span></button>
    {/if}
  </section>

  {#if current}
    <!-- Ayuda bajo la frase: pulsar T abre en grande el gráfico de traducción v2 (unifica traducción y explicación) -->
    <div class="help">
      <button class="trans" class:show={!!cur.translation && !cur.gError} class:err={!!cur.gError} onclick={() => openTranslation(false)}
        title="Clic o pulsa T para abrir en grande el gráfico de traducción v2 (mantén T dentro para Verbos)">
        {#if cur.gError}
          <span>{cur.gError}</span>
        {:else if cur.gLoading}
          <i class="spin"></i><em style="display:inline">Generando gráfico…</em>
        {:else if cur.translation}
          <em>Traducción <span class="kbd">T</span></em>
          <span>{cur.translation}</span>
        {:else}
          <em>Traducción gráfica <span class="kbd">T</span></em>
          <span>Pulsa T para abrir el gráfico completo (traducción, mapa y verbos)</span>
        {/if}
      </button>
      <button class="btn anki" onclick={(e) => {
        if (!current) return;
        if (e.shiftKey) openAnki(null, true);
        else quickSaveCard(current.id, null);
      }} title="Guardar frase en Japonés::Frases en 1 clic sin abrir traductor (F · Shift+clic para ajustar)">{@html ICON.camera}{cur.inAnki ? 'En Frases ✓' : '+ Frase'} <span class="kbd">F</span></button>
      <button class="btn" onclick={() => openAnki(null, true)} title="Ajustar onda de audio, captura o mazo antes de guardar (Shift+F / A)">{@html ICON.wave}Ajustar onda <span class="kbd">Shift+F</span></button>
    </div>
  {/if}

  <!-- Palabras de la frase en acordeon -->
  {#if lines.length}
    <section class="words">
      <div class="wbar">
        <span class="wtitle">{selId !== null ? 'Palabras de la frase elegida' : 'Palabras de la frase'}</span>
        {#if selId !== null}<button class="rd-chip acc" onclick={goBottom}>Volver a la última</button>{/if}
        <span class="sp"></span>
        {#if dicts?.loading}<span class="dinfo">Cargando diccionarios…</span>{/if}
        {#if !demo}
          <button class="rd-chip" onclick={() => dictCmd('openDicts')} title="Carpeta donde van los .zip de Yomitan">Diccionarios</button>
          <button class="rd-chip" onclick={() => dictCmd('reloadDicts')} disabled={dicts?.loading} title="Volver a leer la carpeta">Recargar</button>
        {/if}
        <div class="seg" role="group" aria-label="Filtro de palabras">
          <button class:on={filter === 'all'} onclick={() => (filter = 'all')}>Todas</button>
          <button class:on={filter === 'new'} onclick={() => (filter = 'new')}>Sólo nuevas</button>
        </div>
      </div>
      {#if !hasDict && !dicts?.loading}
        <div class="hint">
          <b>Sin diccionario.</b> Copia en la carpeta <i>Diccionarios</i> el <span class="mono">.zip</span> de un diccionario de Yomitan
          (JMdict en inglés o <span class="mono">jmdict-es</span> en español; también valen los de gramática, frecuencias JPDB y KANJIDIC) y pulsa <i>Recargar</i>.
        </div>
      {/if}
      <WordList bind:this={wordList} line={current} {known} {ankiDone} {dicts} bind:filter bind:openKey {hoverTok} bind:hoverRow onknown={toggleKnown} onanki={openAnki} onquickanki={(w) => current && quickSaveCard(current.id, w)} />
      <div class="foot">
        {#if live}
          <span title="Caracteres japoneses leídos en esta sesión (sin repetidas)"><b>{fmtNum(live.chars)}</b> caracteres</span>
          <span title="Tiempo activo: las pausas largas sin líneas nuevas no cuentan"><b>{fmtDur(activeMs)}</b></span>
          {#if speed}<span><b>{fmtNum(speed)}</b> car/h</span>{/if}
        {:else}
          <span><b>{chars.toLocaleString('es-ES')}</b> caracteres</span>
          <span><b>{minutes} min</b></span>
        {/if}
        <span><b>{newWordCount}</b> palabras nuevas</span>
        <span><b>{sentCount}</b> a Anki</span>
        <span class="sp"></span>
        {#if hasDict}<span title={dicts?.dir}>{dicts?.names.join(' · ')}</span>{/if}
      </div>
    </section>
  {/if}
  {/if}
</div>

<TranslationGraphView
  open={trOpen}
  mode="browser"
  line={current}
  {prevLine}
  graph={cur.graph}
  loading={cur.gLoading}
  error={cur.gError}
  modelUsed={cur.gModel}
  switchedFrom={cur.gSwitchedFrom}
  furigana={reader.furigana === 'all'}
  {ankiDone}
  inAnki={cur.inAnki}
  bind:activeScreen={trScreen}
  bind:wordPickerOpen={trWordPicker}
  bind:pickedWordIdx={trPickedIdx}
  onclose={closeTranslation}
  onretry={() => openTranslation(true)}
  onsavephrase={(quick) => {
    if (!current) return;
    if (quick) quickSaveCard(current.id, null);
    else openAnki(null, true);
  }}
  onsaveword={(w, quick) => {
    if (!current) return;
    if (quick) quickSaveCard(current.id, w);
    else openAnki(w, true);
  }}
/>

{#if aOpen}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="veil" onclick={(e) => e.target === e.currentTarget && (aOpen = false)}>
    <div class="modal" style="width:min(680px,100%)" role="dialog" aria-label="Estudio de audio de frases">
      <div class="mh">
        <span class="logo">{@html ICON.wave}</span>
        <span>Estudio de audio de frases</span>
        <span class="sp"></span>
        <button class="ib" onclick={() => (aOpen = false)} aria-label="Cerrar">✕</button>
      </div>
      <AudioStudioPanel
        diag={audioDiag}
        engine={audioEngine}
        {anki}
        currentLine={current}
        oninstall={() => installAudioEngine(current?.id ?? 0)}
        onextract={(lid, force) => extractAudio(lid, force)}
        onrescue={(lid) => openAnkiForLine(lid, null)}
        onsync={syncAnki}
        onrefresh={() => send({ type: 'audioDiagGet' })}
      />
    </div>
  </div>
{/if}

{#if ankiFor && current}
  {@const fl = lines.find((l) => l.id === ankiFor!.lineId) ?? current}
  {@const fs = st[fl.id] ?? BLANK}
  <AnkiModal line={fl} word={ankiFor.word} translation={fs.translation} graph={fs.graph} {anki} {shots}
    audioInfo={audioMap[fl.id] ?? null} hasSynth={fs.hasSynth} audioVer={fs.audioVer}
    openTrimmer={!!ankiFor.openTrimmer}
    {sending} error={ankiErr} onsend={sendAnki} onclose={() => (ankiFor = null)}
    onextract={(force) => extractAudio(fl.id, force)}
    ontrim={(a, b) => trimAudio(fl.id, a, b)}
    onexpand={() => expandAudio(fl.id)}
    oninstall={() => installAudioEngine(fl.id)}
    onsynth={() => send({ type: 'synth', lineId: fl.id })} />
{/if}

{#if sOpen}
  <Stats stats={readStats} onclose={() => (sOpen = false)} {send} />
{/if}

{#if hOpen}
  {#key game}<HookPanel api={hookApi} theme="light" onclose={() => (hOpen = false)} />{/key}
{/if}

{#if toastMsg}<div class="toast" class:bad={toastMsg.bad}><i>{toastMsg.bad ? '!' : '✓'}</i><span>{toastMsg.msg}</span></div>{/if}
