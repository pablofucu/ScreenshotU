<script lang="ts">
  // Overlay nativo de lectura japonesa (Propuesta A refinada · 100% nativo sin Yomitan ni Edge).
  // Caja calibrable en % sobre el area real del juego (4:3 o 16:9), popover de diccionario por hover
  // (con puente de cursor anti-cierre), cajon lateral derecho desplegable y HookPanel integrado.
  import { onDestroy, onMount, tick } from 'svelte';
  import type {
    AnkiState,
    AudioEngineStatus,
    AudioInfo,
    AudioSessionDiag,
    DictState,
    Explanation,
    NovelPrefs,
    OverlayRect,
    ProcInfo,
    QueuedCard,
    QueueSummary,
    ReadLive,
    ReadStats,
    ReaderLine,
    ReaderMsg,
    ShotRef,
    ThStatus,
    ThreadInfo,
    TranslationGraph,
    WordInfo,
  } from '../lib/novel-types';
  import type { HookApi } from '../hook/api';
  import { connect, type Link } from './ws';
  import { createDemoLink } from './demo';
  import { lineHtml } from './render';
  import { ICON, POS_NAME, demo, fmtNum, freqLabel, setServerBase, showReading } from './util';
  import {
    DEFAULT_OVERLAY_RECT,
    applyBoxResize,
    computeOverlayUiScale,
    computeReachableRight,
    evaluateHookThread,
    normalizeOverlayRect,
    pickAutoHookThread,
    pickFirstNewWord,
    placePopover,
    stepWordInLine,
    type ResizeHandle,
  } from './overlay-helpers';
  import WordList from './WordList.svelte';
  import AnkiModal, { type SendOpts } from './AnkiModal.svelte';
  import AudioStudioPanel from './AudioStudioPanel.svelte';
  import TranslationGraphView from './TranslationGraphView.svelte';
  import NotebookView from './NotebookView.svelte';
  import Stats from './Stats.svelte';
  import HookPanel from './HookPanel.svelte';
  import LiveHookMonitor from './LiveHookMonitor.svelte';

  const isTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
  const MAX_LINES = 250;

  interface LineSt {
    translation: string | null;
    explanation: Explanation | null;
    graph: TranslationGraph | null;
    gLoading: boolean;
    gError: string;
    gModel: string | null;
    gSwitchedFrom: string | null;
    starred: boolean;
    inAnki: boolean;
    hasAudio: boolean;
    hasSynth: boolean;
    audioVer: number;
  }
  const BLANK: LineSt = {
    translation: null,
    explanation: null,
    graph: null,
    gLoading: false,
    gError: '',
    gModel: null,
    gSwitchedFrom: null,
    starred: false,
    inAnki: false,
    hasAudio: false,
    hasSynth: false,
    audioVer: 0,
  };

  interface LogicalRect {
    x: number;
    y: number;
    w: number;
    h: number;
  }

  let theme = $state<'light' | 'dark'>('dark');
  let couchMode = $state(false);
  let gameLogical = $state<LogicalRect>({ x: 0, y: 0, w: typeof window !== 'undefined' ? window.innerWidth : 1280, h: typeof window !== 'undefined' ? window.innerHeight : 720 });
  let viewW = $state(typeof window !== 'undefined' ? window.innerWidth : 1280);
  let viewH = $state(typeof window !== 'undefined' ? window.innerHeight : 720);

  // Estado de lectura recibido por WebSocket
  let lines = $state<ReaderLine[]>([]);
  let prefs = $state<NovelPrefs | null>(null);
  let game = $state<string | null>(null);
  let online = $state(false);
  let dicts = $state<DictState | null>(null);
  let reader = $state<{ furigana: 'all' | 'off'; posColors: boolean; fontSize: number }>({
    furigana: 'all',
    posColors: true,
    fontSize: 28,
  });
  let ovRect = $state<OverlayRect>({ ...DEFAULT_OVERLAY_RECT });
  let selId = $state<number | null>(null);
  let known = $state(new Set<string>());
  let ankiDone = $state(new Set<string>());
  let st = $state<Record<number, LineSt>>({});
  let anki = $state<AnkiState | null>(null);
  let shots = $state<ShotRef[]>([]);
  let audioMap = $state<Record<number, AudioInfo>>({});
  let audioEngine = $state<AudioEngineStatus | null>(null);
  let audioDiag = $state<AudioSessionDiag | null>(null);
  let live = $state<ReadLive | null>(null);
  let nbCards = $state<QueuedCard[]>([]);
  let nbSummary = $state<QueueSummary | null>(null);
  let nbAllSummary = $state<QueueSummary | null>(null);
  let nbScopeAll = $state(false);
  let readStats = $state<ReadStats | null>(null);

  // Interfaz overlay
  let calibrating = $state(false);
  let boxHidden = $state(false);
  let trOpen = $state(false);
  let trScreen = $state<'map' | 'verbs'>('map');
  let trWordPicker = $state(false);
  let trPickedIdx = $state(0);
  let trFrameEl = $state<HTMLElement | undefined>();
  let ankiModalRef = $state<AnkiModal | undefined>();
  let nbModalRef = $state<NotebookView | undefined>();
  let restorePillEl = $state<HTMLElement | undefined>();
  let localTHoldTimer: number | undefined;
  let localTDown = false;
  let localTOpenedThisPress = false;
  let localTHoldFired = false;
  let drawerOpen = $state(false);
  let drawerPinned = $state(false);
  let drawerTab = $state<'study' | 'words' | 'audio' | 'history'>('study');
  let wordFilter = $state<'all' | 'new'>('all');
  let openWordKey = $state<string | null>(null);
  let hoverRow = $state<string | null>(null);
  let toolsHot = $state(false);

  // Modales (piden foco temporalmente si el usuario escribe texto)
  let hOpen = $state(false);
  let nbOpen = $state(false);
  let sOpen = $state(false);
  let ankiFor = $state<{ lineId: number; word: WordInfo | null; openTrimmer?: boolean } | null>(null);
  let sending = $state(false);
  let ankiErr = $state('');

  // Monitor flotante de hooks en vivo (Propuesta 1 · no bloqueante, allow_focus=false salvo al escribir Codigo H)
  let hookFloatOpen = $state(false);
  let hookInputFocused = $state(false);
  let hookFloatEl = $state<HTMLElement | undefined>();
  let hookThreads = $state<ThreadInfo[]>([]);
  let hookTexts = $state<Record<string, string>>({});
  let hookFlashAt = $state<Record<string, number>>({});
  let hookSelected = $state<string | null>(null);
  let hookNameThread = $state<string | null>(null);
  let hookConnected = $state(false);
  let hookAutoPicked = $state(false);
  let hookLogs = $state<string[]>([]);
  const hookLastEmitAt: Record<string, number> = {};
  const hookCadenceOk: Record<string, boolean> = {};
  let drawerOpenedAt = 0;

  // Popover de diccionario por hover / mando
  let activeWord = $state<WordInfo | null>(null);
  let activeAnchor = $state<{ left: number; top: number; width: number; height: number } | null>(null);
  let popPinnedByPad = $state(false);
  let popEl = $state<HTMLElement | undefined>();
  let popBodyEl = $state<HTMLElement | undefined>();
  let boxEl = $state<HTMLElement | undefined>();
  let toolsEl = $state<HTMLElement | undefined>();
  let hotEdgeEl = $state<HTMLElement | undefined>();
  let drawerEl = $state<HTMLElement | undefined>();
  let drawerBodyEl = $state<HTMLElement | undefined>();
  let calibBannerEl = $state<HTMLElement | undefined>();
  let swCursor = $state<{ x: number; y: number; visible: boolean; onWord: boolean }>({
    x: 0,
    y: 0,
    visible: false,
    onWord: false,
  });
  let toastMsg = $state<{ msg: string; bad: boolean } | null>(null);
  let toastTimer: number | undefined;
  let closePopTimer: number | undefined;
  let closeDrawerTimer: number | undefined;
  let saveRectTimer: number | undefined;

  // Arrastre y 8 tiradores de redimensionado
  let dragState = $state<{
    handle: ResizeHandle;
    startX: number;
    startY: number;
    startRect: OverlayRect;
  } | null>(null);

  let link: Link | null = null;
  let hookSeq = 0;
  const hookCalls = new Map<number, { ok: (v: unknown) => void; fail: (e: unknown) => void }>();
  const hookSubs = new Map<string, Set<(p: unknown) => void>>();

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

  const uiScale = $derived(computeOverlayUiScale(gameLogical.h || viewH));

  const boxStyle = $derived.by(() => {
    const x = gameLogical.x + (gameLogical.w * ovRect.x) / 100;
    const y = gameLogical.y + (gameLogical.h * ovRect.y) / 100;
    const w = (gameLogical.w * ovRect.w) / 100;
    const h = (gameLogical.h * ovRect.h) / 100;
    return `left:${x.toFixed(1)}px;top:${y.toFixed(1)}px;width:${w.toFixed(1)}px;height:${h.toFixed(1)}px;--box-op:${ovRect.opacity};--box-fs:${ovRect.fontSize}px`;
  });

  const guideStyle = $derived(
    `left:${gameLogical.x.toFixed(1)}px;top:${gameLogical.y.toFixed(1)}px;width:${gameLogical.w.toFixed(1)}px;height:${gameLogical.h.toFixed(1)}px`,
  );

  const popPos = $derived.by(() => {
    if (!activeWord || !activeAnchor) return null;
    const pw = Math.min(viewW - 24, Math.round((couchMode ? 450 : 410) * uiScale));
    const ph = Math.min(Math.round(420 * uiScale), popEl?.offsetHeight || Math.round(280 * uiScale));
    return placePopover(activeAnchor, pw, ph, viewW, viewH, 12);
  });

  // Sincroniza data-theme en #app para que los tokens oscuros de src/tokens.css (#app[data-theme=dark]) se apliquen de verdad.
  $effect(() => {
    if (typeof document !== 'undefined') {
      document.getElementById('app')?.setAttribute('data-theme', theme);
    }
  });

  const hlTok = $derived.by((): number | [number, number] => {
    if (hoverRow?.startsWith('g:')) return current?.grammar?.[Number(hoverRow.slice(2))]?.toks ?? -1;
    if (hoverRow?.startsWith('w:')) return Number(hoverRow.slice(2));
    return activeWord ? activeWord.tok : -1;
  });

  const modalOpen = $derived(hOpen || nbOpen || sOpen || ankiFor !== null);
  const nbCount = $derived(nbSummary?.total ?? nbCards.length);
  const allowFocus = $derived(modalOpen || hookInputFocused);
  const reachableRight = $derived(computeReachableRight(viewW, gameLogical));
  const hotEdgeStyle = $derived(`left:${Math.max(0, reachableRight - 24).toFixed(1)}px`);
  const hookFloatStyle = $derived(`right:${Math.max(12, Math.round(viewW - reachableRight) + 12)}px;top:12px`);
  const hookCandidateCount = $derived(
    hookThreads.filter((t) => !evaluateHookThread(t, hookTexts[t.key] ?? t.last, game).isNoise).length,
  );
  const hookBadgeState = $derived.by((): { kind: 'open' | 'ok' | 'warn' | 'wait'; label: string } => {
    if (hookFloatOpen || hOpen) return { kind: 'open', label: 'Hooks' };
    if (hookSelected) return { kind: 'ok', label: hookAutoPicked ? 'Hook · auto' : 'Hook' };
    if (hookCandidateCount > 0) return { kind: 'warn', label: `Elegir hook (${hookCandidateCount})` };
    return { kind: 'wait', label: 'Hook…' };
  });

  function showToast(msg: string, bad = false) {
    toastMsg = { msg, bad };
    clearTimeout(toastTimer);
    toastTimer = window.setTimeout(() => {
      toastMsg = null;
    }, bad ? 3800 : 2200);
  }

  function send(msg: Record<string, unknown>): boolean {
    return link ? link.send(msg) : false;
  }

  const hookApi: HookApi | null = demo
    ? null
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

  function persistOverlayRect(next: OverlayRect, immediate = false) {
    ovRect = normalizeOverlayRect(next);
    clearTimeout(saveRectTimer);
    const run = () => {
      if (isTauri) {
        void import('@tauri-apps/api/core')
          .then(({ invoke }) => invoke('reader_overlay_save_rect', { rect: $state.snapshot(ovRect) }))
          .catch(() => {});
      }
    };
    if (immediate) run();
    else saveRectTimer = window.setTimeout(run, 180);
  }

  function pushReaderPrefs() {
    send({ type: 'prefs', reader: { ...reader } });
  }

  function patchLineSt(id: number, p: Partial<LineSt>) {
    st[id] = { ...(st[id] ?? BLANK), ...p };
  }

  function setPrefs(p: NovelPrefs | null) {
    prefs = p;
    if (p?.reader) {
      reader = {
        furigana: p.reader.furigana === 'off' ? 'off' : 'all',
        posColors: !!p.reader.posColors,
        fontSize: p.reader.fontSize || 28,
      };
    }
    if (p?.overlay && !dragState) {
      ovRect = normalizeOverlayRect(p.overlay);
    }
  }

  function addLine(l: ReaderLine) {
    const i = lines.findIndex((x) => x.id === l.id);
    if (i >= 0) {
      lines[i] = l;
      return;
    }
    lines.push(l);
    if (lines.length > MAX_LINES) lines.splice(0, lines.length - MAX_LINES);
    // Comportamiento automatico del plan: al llegar una frase nueva se ocultan popover y traduccion.
    selId = null;
    closePopoverImmediate();
    trOpen = false;
    trScreen = 'map';
  }

  function upsertHookThread(t: ThreadInfo) {
    const prev = hookThreads.find((x) => x.key === t.key);
    const now = Date.now();
    if (!prev || prev.lines !== t.lines || prev.last !== t.last) {
      if (hookLastEmitAt[t.key] && now - hookLastEmitAt[t.key] >= 250) {
        hookCadenceOk[t.key] = true;
      }
      hookLastEmitAt[t.key] = now;
      if (t.last) hookFlashAt = { ...hookFlashAt, [t.key]: now };
    }
    const idx = hookThreads.findIndex((x) => x.key === t.key);
    if (idx >= 0) hookThreads[idx] = t;
    else hookThreads.push(t);
    maybeAutoPickHook();
  }

  function maybeAutoPickHook() {
    if (hookSelected || hookFloatOpen || hOpen || lines.length > 0 || !hookApi) return;
    const winner = pickAutoHookThread(hookThreads, hookTexts, hookCadenceOk, game);
    if (!winner) return;
    hookAutoPicked = true;
    selectHookThread(winner.key, true);
  }

  function selectHookThread(key: string, silentAuto = false) {
    hookSelected = key;
    if (!silentAuto) hookAutoPicked = false;
    void hookApi?.call('th_select_thread', { key }).catch(() => {});
    if (silentAuto) {
      showToast('Hook detectado y guardado automáticamente');
    } else {
      hookFloatOpen = false;
      hookInputFocused = false;
      showToast('Hook guardado para esta novela');
    }
  }

  function toggleHookNameThread(key: string) {
    const next = hookNameThread === key ? null : key;
    hookNameThread = next;
    void hookApi?.call('th_select_name_thread', { key: next }).catch(() => {});
    showToast(next ? 'Hilo de nombre guardado' : 'Hilo de nombre quitado');
  }

  async function insertHookCode(code: string) {
    if (!hookApi) return;
    try {
      await hookApi.call('th_insert_code', { code });
      showToast('Código H añadido y guardado');
    } catch (e) {
      showToast(String(e || 'No se pudo insertar el código H'), true);
    }
  }

  function refreshHookStatus() {
    if (!hookApi) return;
    void hookApi
      .call<ThStatus>('th_status')
      .then((st) => {
        if (!st) return;
        hookConnected = !!st.proc?.connected;
        hookSelected = st.selected ?? prefs?.threadKey ?? null;
        hookNameThread = st.nameThread ?? prefs?.nameThreadKey ?? null;
        hookThreads = st.threads ?? [];
        if (st.logs?.length) hookLogs = st.logs.slice(-200);
        maybeAutoPickHook();
      })
      .catch(() => {});
  }

  function onMsg(m: ReaderMsg) {
    if (m.type === 'hello') {
      game = m.game;
      setPrefs(m.prefs);
      lines = m.history.slice(-MAX_LINES);
      dicts = m.dicts ?? dicts;
      if (m.known) known = new Set(m.known);
      if (m.anki) anki = m.anki;
      if (m.shots) shots = m.shots;
      if (m.audioEngine) audioEngine = m.audioEngine;
      if (m.audioDiag) {
        audioDiag = m.audioDiag;
        audioEngine = m.audioDiag.engine;
      }
      audioMap = {};
      if (m.readLive !== undefined) live = m.readLive;
      if (m.notebook) {
        nbCards = m.notebook.cards ?? [];
        nbSummary = m.notebook.summary ?? null;
        nbAllSummary = m.notebook.allSummary ?? null;
        nbScopeAll = !!m.notebook.scopeAll;
      }
      // Arranque silencioso: nunca abrir el modal bloqueante HookPanel al segundo 0 sobre el menu de titulo.
      hookSelected = m.prefs?.threadKey ?? null;
      hookNameThread = m.prefs?.nameThreadKey ?? null;
      hookAutoPicked = false;
      refreshHookStatus();
    } else if (m.type === 'line') {
      addLine(m.line);
    } else if (m.type === 'prefs') {
      setPrefs(m.prefs);
      if (m.prefs?.threadKey) hookSelected = m.prefs.threadKey;
      if (m.prefs) hookNameThread = m.prefs.nameThreadKey ?? null;
    } else if (m.type === 'dicts') {
      dicts = m.dicts;
    } else if (m.type === 'known') {
      known = new Set(m.list);
    } else if (m.type === 'anki') {
      anki = m.state;
    } else if (m.type === 'shots') {
      shots = m.shots;
    } else if (m.type === 'readLive') {
      live = m.live;
    } else if (m.type === 'stats') {
      readStats = m.stats;
    } else if (m.type === 'notebook') {
      nbCards = m.cards ?? [];
      nbSummary = m.summary ?? null;
      nbAllSummary = m.allSummary ?? nbAllSummary;
      nbScopeAll = !!m.scopeAll;
    } else if (m.type === 'audioInfo') {
      const { type: _t, ...info } = m;
      audioMap[info.lineId] = info;
      audioEngine = info.engine;
      if (info.hasClip) {
        patchLineSt(info.lineId, { hasAudio: true, audioVer: info.audioVer });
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
    } else if (m.type === 'toast') {
      showToast(m.msg, !!m.bad);
    } else if (m.type === 'ai') {
      const prev = st[m.lineId] ?? BLANK;
      if (m.error) {
        patchLineSt(m.lineId, { gLoading: false, gError: m.error });
      } else if (m.graph) {
        patchLineSt(m.lineId, {
          gLoading: false,
          gError: '',
          graph: m.graph,
          translation: m.text ?? m.graph.translation ?? prev.translation,
          explanation: m.explanation ?? prev.explanation,
          gModel: m.model ?? m.graph.model ?? null,
          gSwitchedFrom: m.switchedFrom ?? null,
        });
        if (m.switchedFrom && (m.model ?? m.graph.model)) {
          showToast(`Cuota agotada en ${m.switchedFrom} → usando ${m.model ?? m.graph.model}`);
        }
      } else if (m.done) {
        patchLineSt(m.lineId, {
          gLoading: false,
          translation: m.text ?? prev.translation,
          explanation: m.explanation ?? prev.explanation,
        });
      }
    } else if (m.type === 'tAction') {
      handleTAction(m.action);
    } else if (m.type === 'phrase') {
      const prev = st[m.lineId] ?? BLANK;
      patchLineSt(m.lineId, {
        starred: m.starred,
        inAnki: m.inAnki,
        hasAudio: m.hasAudio,
        hasSynth: m.hasSynth,
        audioVer: m.hasAudio || m.hasSynth ? prev.audioVer + 1 : prev.audioVer,
        ...(m.translation !== undefined ? { translation: m.translation } : {}),
        ...(m.explanation !== undefined ? { explanation: m.explanation } : {}),
        ...(m.graph !== undefined ? { graph: m.graph, gModel: m.graph?.model ?? prev.gModel } : {}),
      });
    } else if (m.type === 'ankiResult') {
      sending = false;
      if (m.queue && anki) anki = { ...anki, queue: m.queue };
      if (m.ok) {
        if (m.word) ankiDone = new Set([...ankiDone, m.word]);
        else patchLineSt(m.lineId, { inAnki: true });
        ankiFor = null;
        ankiErr = '';
        const target = m.word ? `«${m.word}» → Vocabulario` : 'Frase → Frases';
        if (m.word) {
          if (m.hasWordAudio && m.hasAudio) showToast(`${target} · pronunciación + audio de frase`);
          else if (m.hasWordAudio) showToast(`${target} · con pronunciación`);
          else if (m.hasAudio) showToast(`${target} · solo audio de frase`);
          else showToast(`${target} · sin audio`);
        } else if (m.hasAudio) {
          const aud = m.audioScore && m.audioScore > 0 ? ` · voz ${Math.round(m.audioScore * 100)} %` : ' · con audio';
          showToast(`${target}${aud}`);
        } else if (m.audioReason === 'noEngine') {
          showToast(`${target} · SIN AUDIO: falta instalar el motor neural en este PC (Ajustar o Ajustes › Lectura)`, true);
        } else {
          const why =
            m.audioReason === 'mismatch' ? 'solo música/ruido'
              : m.audioReason === 'bleedPrev' || m.audioReason === 'bleedNext' ? 'cola de otra frase'
                : m.audioReason === 'noSession' || m.audioReason === 'expired' ? 'fuera del búfer'
                  : 'sin doblaje';
          showToast(`${target} · ${why}`);
        }
      } else {
        ankiErr = m.error ?? 'No se pudo guardar la tarjeta';
        if (m.quick) showToast(ankiErr, true);
      }
    } else if (m.type === 'hookRes') {
      const c = hookCalls.get(m.id);
      if (c) {
        hookCalls.delete(m.id);
        if (m.ok) c.ok(m.value);
        else c.fail(m.error ?? 'Error en Texthook');
      }
    } else if (m.type === 'hookEvt') {
      if (m.event === 'th-proc') {
        const p = m.payload as ProcInfo | null;
        hookConnected = !!p?.connected;
      } else if (m.event === 'th-thread') {
        upsertHookThread(m.payload as ThreadInfo);
      } else if (m.event === 'th-thread-removed') {
        const key = (m.payload as { key?: string } | null)?.key;
        if (key) {
          hookThreads = hookThreads.filter((t) => t.key !== key);
          if (hookSelected === key) hookSelected = null;
          if (hookNameThread === key) hookNameThread = null;
        }
      } else if (m.event === 'th-log' && typeof m.payload === 'string') {
        hookLogs = [...hookLogs, m.payload].slice(-200);
      } else if (m.event === 'th-text') {
        const p = m.payload as { key?: string; text?: string } | null;
        if (p?.key && typeof p.text === 'string') {
          const now = Date.now();
          if (hookLastEmitAt[p.key] && now - hookLastEmitAt[p.key] >= 250) {
            hookCadenceOk[p.key] = true;
          }
          hookLastEmitAt[p.key] = now;
          hookTexts = { ...hookTexts, [p.key]: p.text };
          hookFlashAt = { ...hookFlashAt, [p.key]: now };
          maybeAutoPickHook();
        }
      }
      const subs = hookSubs.get(m.event);
      if (subs) for (const fn of subs) fn(m.payload);
    }
  }

  /* ------------------------------------------------------------------ */
  /* Acciones de estudio                                                */
  /* ------------------------------------------------------------------ */

  function toggleKnown(base: string) {
    const next = new Set(known);
    const mark = !next.has(base);
    if (mark) next.add(base);
    else next.delete(base);
    known = next;
    send({ type: 'known', base, known: mark });
  }

  function openTranslation(force = false) {
    if (!current) return;
    closePopoverImmediate();
    drawerOpen = false;
    drawerPinned = false;
    trOpen = true;
    trScreen = 'map';
    if (force || (!cur.graph && !cur.gLoading)) {
      patchLineSt(current.id, {
        gLoading: true,
        gError: '',
        ...(force ? { graph: null, translation: null } : {}),
      });
      send({ type: 'translateGraph', lineId: current.id, force });
    }
  }

  function closeTranslation() {
    trOpen = false;
    trScreen = 'map';
    trWordPicker = false;
    trPickedIdx = 0;
  }

  function requestTranslate() {
    if (trOpen) closeTranslation();
    else openTranslation(false);
  }

  function currentTrWords(): WordInfo[] {
    return current?.words ?? [];
  }

  function currentPickedTrWord(): WordInfo | null {
    const ws = currentTrWords();
    if (!ws.length) return null;
    const idx = ((trPickedIdx % ws.length) + ws.length) % ws.length;
    return ws[idx];
  }

  function handleTAction(action: 'open' | 'close' | 'holdStart' | 'holdEnd' | 'toggleScreen' | 'screenMap' | 'screenVerbs' | 'saveSentence' | 'adjustSentence' | 'pickWord' | 'wordPrev' | 'wordNext' | 'confirmWord') {
    if (modalOpen || hookInputFocused) return;
    if (action === 'open') {
      openTranslation(false);
    } else if (action === 'close') {
      if (trWordPicker) trWordPicker = false;
      else closeTranslation();
    } else if (action === 'holdStart') {
      if (trOpen) trScreen = 'verbs';
    } else if (action === 'holdEnd') {
      if (trOpen) trScreen = 'map';
    } else if (action === 'toggleScreen') {
      if (trOpen) trScreen = trScreen === 'map' ? 'verbs' : 'map';
    } else if (action === 'screenMap') {
      if (trOpen) trScreen = 'map';
    } else if (action === 'screenVerbs') {
      if (trOpen) trScreen = 'verbs';
    } else if (action === 'saveSentence') {
      if (current) quickSaveCard(current.id, null);
    } else if (action === 'adjustSentence') {
      if (current) openAnki(null, true);
    } else if (action === 'pickWord') {
      if (trOpen && currentTrWords().length > 0) {
        trWordPicker = !trWordPicker;
        if (trWordPicker) {
          const firstNew = currentTrWords().findIndex((w) => !known.has(w.base));
          trPickedIdx = firstNew >= 0 ? firstNew : 0;
        }
      }
    } else if (action === 'wordPrev' || action === 'wordNext') {
      const ws = currentTrWords();
      if (trOpen && trWordPicker && ws.length > 0) {
        trPickedIdx = (trPickedIdx + (action === 'wordNext' ? 1 : -1) + ws.length) % ws.length;
      }
    } else if (action === 'confirmWord') {
      const pw = currentPickedTrWord();
      if (trOpen && trWordPicker && current && pw) quickSaveCard(current.id, pw);
    }
  }

  function openNotebook() {
    closePopoverImmediate();
    drawerOpen = false;
    drawerPinned = false;
    nbOpen = true;
    send({ type: 'notebookList', scopeAll: nbScopeAll });
  }

  function quickSaveCard(lineId: number, word: WordInfo | null) {
    send({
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
    });
  }

  function openAnki(word: WordInfo | null, openTrimmer = false) {
    if (!current) return;
    ankiErr = '';
    ankiFor = { lineId: current.id, word, openTrimmer };
    if (!anki?.ok) send({ type: 'ankiTest' });
  }

  function openAnkiForLine(lineId: number, word: WordInfo | null, openTrimmer = true) {
    ankiErr = '';
    ankiFor = { lineId, word, openTrimmer };
    if (!anki?.ok) send({ type: 'ankiTest' });
  }

  const audioBadgeState = $derived.by(() => {
    const eng = audioDiag?.engine ?? audioEngine;
    const ring = audioDiag?.ring;
    if (eng?.installing) return { kind: 'warn' as const, label: `Audio ${eng.progress}%` };
    if (eng && !eng.ready) return { kind: 'warn' as const, label: 'Sin motor' };
    if (ring?.mode === 'error') return { kind: 'warn' as const, label: 'Error audio' };
    if (ring?.active && (ring.levelPct ?? 0) > 6) return { kind: 'ok' as const, label: 'Audio' };
    if (eng?.ready) return { kind: 'ok' as const, label: 'Audio' };
    return { kind: 'wait' as const, label: 'Audio' };
  });

  $effect(() => {
    if (!drawerOpen || drawerTab !== 'audio') return;
    send({ type: 'audioDiagGet' });
    const id = window.setInterval(() => send({ type: 'audioDiagGet' }), 1200);
    return () => clearInterval(id);
  });

  function sendAnki(opts: SendOpts) {
    if (!ankiFor) return;
    sending = true;
    ankiErr = '';
    send({
      type: 'anki',
      lineId: ankiFor.lineId,
      word: ankiFor.word?.base ?? null,
      tok: ankiFor.word?.tok ?? null,
      shotLineId: opts.shotLineId,
      audio: opts.audio,
      deck: opts.deck,
      model: opts.model,
      wordHint: opts.wordHint,
      autoGraph: opts.autoGraph,
      note: opts.note,
    });
  }

  function extractAudio(lineId: number, force: boolean) {
    send({ type: 'audioExtract', lineId, force });
  }

  function trimAudio(lineId: number, startMs: number, endMs: number) {
    send({ type: 'audioTrim', lineId, startMs, endMs });
  }

  function expandAudio(lineId: number) {
    send({ type: 'audioRescueExpand', lineId });
  }

  function installAudioEngine(lineId: number) {
    send({ type: 'audioEngineInstall', lineId });
  }

  function requestSynth(lineId: number) {
    send({ type: 'synth', lineId });
  }

  function switchToBrowser() {
    if (isTauri) {
      void import('@tauri-apps/api/core')
        .then(({ invoke }) => invoke('reader_overlay_switch_mode', { mode: 'browser' }))
        .catch(() => {});
    } else {
      showToast('Cambio a doble pantalla disponible en la app de escritorio');
    }
  }

  /* ------------------------------------------------------------------ */
  /* Motor hover + puente de cursor + regiones clickables en Rust       */
  /* ------------------------------------------------------------------ */

  function closePopoverImmediate() {
    clearTimeout(closePopTimer);
    activeWord = null;
    activeAnchor = null;
    popPinnedByPad = false;
  }

  function scheduleClosePopover(ms = 240) {
    if (popPinnedByPad) return;
    clearTimeout(closePopTimer);
    closePopTimer = window.setTimeout(() => {
      activeWord = null;
      activeAnchor = null;
    }, ms);
  }

  function wordForTok(tokIdx: number): WordInfo | null {
    if (!current) return null;
    return current.words?.find((w) => w.tok === tokIdx) ?? null;
  }

  function anchorForTok(tokIdx: number): { left: number; top: number; width: number; height: number } | null {
    const span = boxEl?.querySelector<HTMLElement>(`.w[data-i="${tokIdx}"]`);
    if (!span) return null;
    const r = span.getBoundingClientRect();
    return { left: r.left, top: r.top, width: r.width, height: r.height };
  }

  function openWordAtTok(tokIdx: number, fromPad = false) {
    const w = wordForTok(tokIdx);
    if (!w) return;
    const anchor = anchorForTok(tokIdx);
    clearTimeout(closePopTimer);
    activeWord = w;
    activeAnchor = anchor ?? (boxEl ? boxEl.getBoundingClientRect() : { left: viewW / 2, top: viewH * 0.7, width: 40, height: 28 });
    popPinnedByPad = fromPad;
  }

  function rectContains(r: DOMRect | undefined, x: number, y: number, pad = 0): boolean {
    if (!r) return false;
    return x >= r.left - pad && x <= r.right + pad && y >= r.top - pad && y <= r.bottom + pad;
  }

  function handleCursorMove(x: number, y: number, shift: boolean, softwareCursor = false) {
    if (dragState) return;

    // 1. Borde caliente derecho anclado al borde real del juego (funciona en VNs 4:3 con pilares y en 16:9).
    const nearRightEdge = (x >= reachableRight - 24 && x <= reachableRight + 10) || x >= viewW - 22;
    const drRect = drawerEl?.getBoundingClientRect();
    const overDrawer = drawerOpen && rectContains(drRect, x, y, 32);
    if (nearRightEdge && !drawerOpen && !calibrating && !modalOpen) {
      clearTimeout(closeDrawerTimer);
      drawerOpen = true;
      drawerOpenedAt = Date.now();
    } else if (drawerOpen && !drawerPinned && !modalOpen) {
      if (overDrawer || nearRightEdge) {
        clearTimeout(closeDrawerTimer);
      } else {
        // Periodo de gracia tras abrirse (600 ms) + retardo de cierre (480 ms) para absorber el cambio de sensibilidad de Magpie.
        const graceLeft = Math.max(0, 600 - (Date.now() - drawerOpenedAt));
        const delay = Math.max(480, graceLeft);
        clearTimeout(closeDrawerTimer);
        closeDrawerTimer = window.setTimeout(() => {
          if (!drawerPinned && !modalOpen) drawerOpen = false;
        }, delay);
      }
    }

    // 2. Barra de herramientas de la cabecera de la caja (para poder pulsar Calibrar/Opacidad/Furi)
    const tRect = toolsEl?.getBoundingClientRect();
    toolsHot = rectContains(tRect, x, y, 10);

    // 3. Superficies del overlay para mantener visible el cursor software siempre que Magpie oculte el del SO.
    const bRect = boxEl?.getBoundingClientRect();
    const overBox = !boxHidden && rectContains(bRect, x, y, 4);
    const hkRect = hookFloatEl?.getBoundingClientRect();
    const overHookFloat = hookFloatOpen && rectContains(hkRect, x, y, 10);
    const pRect = popEl?.getBoundingClientRect();
    const overPop = !!(activeWord && pRect && rectContains(pRect, x, y, 14));
    const overAnyOverlay = overBox || overDrawer || overPop || overHookFloat || toolsHot;

    // Si estamos calibrando, con traduccion abierta o con modal abierto, no abrimos hover de diccionario.
    if (calibrating || modalOpen || boxHidden || trOpen) {
      swCursor = { x, y, visible: softwareCursor && (overAnyOverlay || trOpen), onWord: false };
      return;
    }

    // 4. Si el cursor esta sobre el popover o sobre el cajon/monitor de hooks, mantenemos cursor software si Magpie oculta el SO.
    if (overPop) {
      swCursor = { x, y, visible: softwareCursor, onWord: false };
      clearTimeout(closePopTimer);
      return;
    }
    if (overDrawer || overHookFloat) {
      swCursor = { x, y, visible: softwareCursor, onWord: false };
      return;
    }
    if (activeWord && activeAnchor && pRect) {
      const bridgeLeft = Math.min(activeAnchor.left, pRect.left) - 10;
      const bridgeRight = Math.max(activeAnchor.left + activeAnchor.width, pRect.right) + 10;
      const bridgeTop = Math.min(activeAnchor.top, pRect.top) - 6;
      const bridgeBottom = Math.max(activeAnchor.top + activeAnchor.height, pRect.bottom) + 6;
      if (x >= bridgeLeft && x <= bridgeRight && y >= bridgeTop && y <= bridgeBottom) {
        clearTimeout(closePopTimer);
        // Comprobamos si paso a otra palabra distinta dentro del puente
      }
    }

    // 5. Detectar palabra bajo el cursor (funciona incluso con WS_EX_TRANSPARENT activo gracias al watcher Rust).
    const hitEls = document.elementsFromPoint(x, y);
    const wordEl = hitEls.find((el) => el instanceof HTMLElement && el.classList.contains('w') && el.dataset.i != null) as HTMLElement | undefined;

    swCursor = {
      x,
      y,
      visible: softwareCursor && overAnyOverlay,
      onWord: !!wordEl,
    };

    if (wordEl && wordEl.dataset.i != null) {
      if (ovRect.hoverMode === 'shift' && !shift) {
        if (activeWord && !popPinnedByPad) scheduleClosePopover(180);
        return;
      }
      const tokIdx = Number(wordEl.dataset.i);
      const w = wordForTok(tokIdx);
      if (w) {
        if (activeWord?.tok !== w.tok) {
          openWordAtTok(tokIdx, false);
        } else {
          clearTimeout(closePopTimer);
        }
        return;
      }
    }

    if (activeWord && !popPinnedByPad) {
      scheduleClosePopover(240);
    }
  }

  // Sincroniza las regiones interactivas con Rust para alternar WS_EX_TRANSPARENT al instante.
  let syncRaf = 0;
  function syncInteractiveRegions() {
    if (!isTauri) return;
    cancelAnimationFrame(syncRaf);
    syncRaf = requestAnimationFrame(() => {
      const rects: LogicalRect[] = [];
      const addEl = (el: HTMLElement | undefined, pad = 0) => {
        if (!el) return;
        const r = el.getBoundingClientRect();
        if (r.width <= 0 || r.height <= 0) return;
        rects.push({
          x: Math.max(0, r.left - pad),
          y: Math.max(0, r.top - pad),
          w: r.width + pad * 2,
          h: r.height + pad * 2,
        });
      };

      if (trOpen && trFrameEl && !modalOpen) {
        addEl(trFrameEl, 12);
      } else if (calibrating) {
        addEl(boxEl, 12);
        addEl(calibBannerEl, 8);
      } else if (boxHidden) {
        addEl(restorePillEl, 10);
      } else {
        // Cabecera de herramientas de la caja: clickable para guardar frase, ajustar, traducir, cuaderno u ocultar.
        // Nota: `.ov-hot-edge` NO entra en interactive_rects para evitar ping-pong con Magpie antes de abrir el cajon.
        addEl(toolsEl, 10);
      }
      if (!trOpen && drawerOpen) addEl(drawerEl, 10);
      if (!trOpen && hookFloatOpen && !modalOpen) addEl(hookFloatEl, 10);
      if (!trOpen && activeWord && popEl) {
        addEl(popEl, 10);
      }

      const panelOpen = trOpen || !!activeWord || drawerOpen || modalOpen || hookFloatOpen;
      void import('@tauri-apps/api/core')
        .then(({ invoke }) =>
          invoke('reader_overlay_set_interactive', {
            payload: {
              rects,
              calibrating,
              allowFocus,
              panelOpen,
              translationOpen: trOpen && !modalOpen,
            },
          }),
        )
        .catch(() => {});
    });
  }

  $effect(() => {
    void calibrating;
    void trOpen;
    void trFrameEl;
    void drawerOpen;
    void drawerPinned;
    void activeWord;
    void activeAnchor;
    void modalOpen;
    void hookFloatOpen;
    void allowFocus;
    void ovRect;
    void gameLogical;
    void boxHidden;
    void tick().then(() => syncInteractiveRegions());
  });

  // Mantiene interactive_rects siempre exactos ante cambios de tamano o fin de transicion de cajon/popover/monitor.
  $effect(() => {
    if (typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(() => syncInteractiveRegions());
    if (drawerEl) ro.observe(drawerEl);
    if (popEl) ro.observe(popEl);
    if (hookFloatEl) ro.observe(hookFloatEl);
    if (toolsEl) ro.observe(toolsEl);
    const onEnd = () => syncInteractiveRegions();
    drawerEl?.addEventListener('transitionend', onEnd);
    return () => {
      ro.disconnect();
      drawerEl?.removeEventListener('transitionend', onEnd);
    };
  });

  /* ------------------------------------------------------------------ */
  /* Calibracion con 8 tiradores + arrastre libre                       */
  /* ------------------------------------------------------------------ */

  function startDrag(handle: ResizeHandle, e: PointerEvent) {
    if (!calibrating) return;
    e.preventDefault();
    e.stopPropagation();
    dragState = {
      handle,
      startX: e.clientX,
      startY: e.clientY,
      startRect: { ...ovRect },
    };
  }

  function onWindowPointerMove(e: PointerEvent) {
    if (dragState) {
      const gw = Math.max(1, gameLogical.w);
      const gh = Math.max(1, gameLogical.h);
      const dxPct = ((e.clientX - dragState.startX) / gw) * 100;
      const dyPct = ((e.clientY - dragState.startY) / gh) * 100;
      ovRect = applyBoxResize(dragState.startRect, dragState.handle, dxPct, dyPct);
      return;
    }
    if (!isTauri) {
      handleCursorMove(e.clientX, e.clientY, e.shiftKey);
    }
  }

  function onWindowPointerUp() {
    if (!dragState) return;
    dragState = null;
    persistOverlayRect(ovRect, true);
  }

  /* ------------------------------------------------------------------ */
  /* Acciones de mando (puente Fase 3 listo para conectar)              */
  /* ------------------------------------------------------------------ */

  function handlePadAction(action: string, fromPad = true) {
    if (fromPad) couchMode = true;
    // Si el modal de ajuste de tarjeta o el Cuaderno están abiertos, el mando los controla enteros.
    if (ankiFor && ankiModalRef) {
      ankiModalRef.padAction(action);
      return;
    }
    if (nbOpen && nbModalRef) {
      nbModalRef.padAction(action);
      return;
    }
    if (action === 'saveSentenceQuick') {
      if (current) quickSaveCard(current.id, null);
      return;
    }
    if (action === 'saveSentenceAdjust') {
      if (current) openAnki(null, true);
      return;
    }
    if (trOpen) {
      if (action === 'trWordPickToggle') {
        const ws = currentTrWords();
        if (ws.length > 0) {
          trWordPicker = !trWordPicker;
          if (trWordPicker) {
            const firstNew = ws.findIndex((w) => !known.has(w.base));
            trPickedIdx = firstNew >= 0 ? firstNew : 0;
          }
        }
        return;
      }
      if (action === 'wordPrev' || action === 'wordNext') {
        const ws = currentTrWords();
        if (trWordPicker && ws.length > 0) {
          trPickedIdx = (trPickedIdx + (action === 'wordNext' ? 1 : -1) + ws.length) % ws.length;
        }
        return;
      }
      if (action === 'trConfirm') {
        const pw = currentPickedTrWord();
        if (trWordPicker && current && pw) quickSaveCard(current.id, pw);
        return;
      }
      if (action === 'saveQuick') {
        if (!current) return;
        const pw = trWordPicker ? currentPickedTrWord() : null;
        quickSaveCard(current.id, pw);
        return;
      }
      if (action === 'saveAdjust') {
        if (!current) return;
        const pw = trWordPicker ? currentPickedTrWord() : null;
        openAnki(pw, true);
        return;
      }
      if (action === 'verbsHoldStart' || action === 'screenVerbs') {
        trScreen = 'verbs';
        return;
      }
      if (action === 'verbsHoldEnd' || action === 'screenMap') {
        trScreen = 'map';
        return;
      }
      if (action === 'verbsToggle') {
        trScreen = trScreen === 'map' ? 'verbs' : 'map';
        return;
      }
      if (action === 'close') {
        if (trWordPicker) trWordPicker = false;
        else closeTranslation();
        return;
      }
    }
    if (action === 'advanceClose') {
      if (activeWord && !modalOpen) closePopoverImmediate();
      return;
    }
    if (action === 'scrollUp' || action === 'scrollDown') {
      const delta = action === 'scrollDown' ? 120 : -120;
      if (activeWord && popBodyEl) {
        popBodyEl.scrollBy({ top: delta, behavior: 'smooth' });
      } else if (drawerOpen && drawerBodyEl) {
        drawerBodyEl.scrollBy({ top: delta, behavior: 'smooth' });
      }
      return;
    }
    if (action === 'hoverToggle') {
      if (drawerOpen && !activeWord) {
        drawerOpen = false;
        drawerPinned = false;
      } else if (activeWord) {
        closePopoverImmediate();
      } else {
        const w = pickFirstNewWord(current, known);
        if (w) openWordAtTok(w.tok, true);
      }
    } else if (action === 'wordPrev' || action === 'wordNext') {
      if (drawerOpen && !activeWord) {
        const tabs: Array<typeof drawerTab> = ['study', 'words', 'audio', 'history'];
        const i = tabs.indexOf(drawerTab);
        drawerTab = tabs[(i + (action === 'wordNext' ? 1 : -1) + tabs.length) % tabs.length];
      } else {
        const next = stepWordInLine(current, activeWord?.tok ?? null, action === 'wordNext' ? 1 : -1, known);
        if (next) openWordAtTok(next.tok, true);
      }
    } else if (action === 'translate' || action === 'explain') {
      if (drawerOpen && !activeWord && !trOpen && drawerBodyEl) {
        drawerBodyEl.scrollBy({ top: action === 'translate' ? -110 : 110, behavior: 'smooth' });
      } else {
        openTranslation(false);
      }
    } else if (action === 'saveQuick') {
      if (activeWord && current) quickSaveCard(current.id, activeWord);
      else if (drawerOpen && current) quickSaveCard(current.id, null);
    } else if (action === 'saveAdjust' || action === 'anki') {
      if (activeWord) openAnki(activeWord, true);
      else if (drawerOpen && current) openAnki(null, true);
    } else if (action === 'known') {
      if (activeWord) {
        const wasBase = activeWord.base;
        toggleKnown(wasBase);
        const next = pickFirstNewWord(current, known);
        if (next && next.base !== wasBase) openWordAtTok(next.tok, true);
        else closePopoverImmediate();
      } else if (drawerOpen) {
        wordFilter = wordFilter === 'all' ? 'new' : 'all';
      }
    } else if (action === 'drawerToggle') {
      drawerOpen = !drawerOpen;
      drawerPinned = drawerOpen;
    } else if (action === 'boxToggle') {
      boxHidden = !boxHidden;
      if (boxHidden) closePopoverImmediate();
    } else if (action === 'close') {
      if (trOpen) {
        closeTranslation();
      } else if (modalOpen) {
        hOpen = false;
        nbOpen = false;
        sOpen = false;
        ankiFor = null;
      } else if (hookFloatOpen) {
        hookFloatOpen = false;
        hookInputFocused = false;
      } else if (activeWord) {
        closePopoverImmediate();
      } else if (drawerOpen) {
        drawerOpen = false;
        drawerPinned = false;
      } else if (calibrating) {
        calibrating = false;
        persistOverlayRect({ ...ovRect, locked: true }, true);
      }
    }
  }

  function onKeydown(e: KeyboardEvent) {
    if (modalOpen || hookInputFocused) return;
    couchMode = false;
    if (e.key === 'Escape') {
      handlePadAction('close', false);
    } else if (e.altKey && (e.key === 'm' || e.key === 'M')) {
      e.preventDefault();
      drawerOpen = !drawerOpen;
      drawerPinned = drawerOpen;
      if (drawerOpen) drawerOpenedAt = Date.now();
    } else if (!isTauri && (e.key === 't' || e.key === 'T') && !e.ctrlKey && !e.altKey && !e.metaKey) {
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
    } else if (e.key === 'f' || e.key === 'F') {
      if (!e.ctrlKey && !e.altKey && !e.metaKey && !e.repeat && current) {
        e.preventDefault();
        if (e.shiftKey) openAnki(null, true);
        else quickSaveCard(current.id, null);
      }
    } else if (e.key === 'h' || e.key === 'H') {
      hookFloatOpen = !hookFloatOpen;
      if (hookFloatOpen) refreshHookStatus();
    }
  }

  function onKeyup(e: KeyboardEvent) {
    if (!isTauri && (e.key === 't' || e.key === 'T') && localTDown) {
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

  /* ------------------------------------------------------------------ */
  /* Ciclo de vida                                                      */
  /* ------------------------------------------------------------------ */

  const unsubs: Array<() => void> = [];

  onMount(async () => {
    const onResize = () => {
      viewW = window.innerWidth;
      viewH = window.innerHeight;
      if (!isTauri) {
        gameLogical = { x: 0, y: 0, w: viewW, h: viewH };
      }
      syncInteractiveRegions();
    };
    window.addEventListener('resize', onResize);
    unsubs.push(() => window.removeEventListener('resize', onResize));

    let wsUrl: string | undefined;
    if (isTauri) {
      try {
        const [{ invoke }, { listen }] = await Promise.all([
          import('@tauri-apps/api/core'),
          import('@tauri-apps/api/event'),
        ]);
        const init = await invoke<{
          wsUrl: string;
          httpUrl: string;
          theme: string;
          gameLogical: LogicalRect;
        }>('reader_overlay_get_state');
        wsUrl = init.wsUrl;
        setServerBase(init.httpUrl);
        theme = init.theme === 'light' ? 'light' : 'dark';
        if (init.gameLogical?.w > 0 && init.gameLogical?.h > 0) {
          gameLogical = init.gameLogical;
        }
        const u1 = await listen<{ x: number; y: number; shift: boolean; softwareCursor?: boolean }>(
          'reader-overlay-cursor',
          (ev) => {
            handleCursorMove(ev.payload.x, ev.payload.y, ev.payload.shift, !!ev.payload.softwareCursor);
          },
        );
        const u2 = await listen<{ gameLogical: LogicalRect }>('reader-overlay-layout', (ev) => {
          if (ev.payload.gameLogical?.w > 0 && ev.payload.gameLogical?.h > 0) {
            gameLogical = ev.payload.gameLogical;
          }
          syncInteractiveRegions();
        });
        const u3 = await listen<string>('reader-overlay-pad', (ev) => {
          handlePadAction(ev.payload);
        });
        const u4 = await listen<string>('reader-overlay-theme', (ev) => {
          theme = ev.payload === 'light' ? 'light' : 'dark';
        });
        const u5 = await listen<boolean>('reader-overlay-open-hook', () => {
          hookFloatOpen = true;
          refreshHookStatus();
          syncInteractiveRegions();
        });
        unsubs.push(u1, u2, u3, u4, u5);
      } catch {
        /* fallback */
      }
    }

    if (demo) {
      link = createDemoLink(onMsg, (o) => (online = o));
    } else {
      link = connect(onMsg, (o) => {
        online = o;
        if (!o) {
          for (const c of hookCalls.values()) c.fail('Sin conexión con la app');
          hookCalls.clear();
        }
      }, wsUrl);
    }
    syncInteractiveRegions();
  });

  onDestroy(() => {
    cancelAnimationFrame(syncRaf);
    clearTimeout(toastTimer);
    clearTimeout(closePopTimer);
    clearTimeout(closeDrawerTimer);
    clearTimeout(saveRectTimer);
    clearTimeout(localTHoldTimer);
    link?.close();
    for (const u of unsubs) u();
  });
</script>

<svelte:window
  onpointermove={onWindowPointerMove}
  onpointerup={onWindowPointerUp}
  onkeydown={onKeydown}
  onkeyup={onKeyup}
/>

<div class="ov-stage" class:couch={couchMode} data-theme={theme} style="--ov-s:{uiScale}">
  {#if calibrating}
    <div class="ov-game-guide" style={guideStyle} aria-hidden="true"></div>
    <div class="ov-calib-banner" bind:this={calibBannerEl}>
      <span>Calibración: arrastra la caja o los 8 tiradores sobre el diálogo del juego</span>
      <button
        type="button"
        class="ov-btn on"
        onclick={() => {
          calibrating = false;
          persistOverlayRect({ ...ovRect, locked: true }, true);
        }}
      >
        Listo y bloquear
      </button>
    </div>
  {/if}

  <!-- Caja de dialogo superpuesta -->
  <section
    bind:this={boxEl}
    class="ov-box"
    class:locked={ovRect.locked && !calibrating}
    class:calibrating
    class:dragging={!!dragState}
    class:hidden-box={boxHidden}
    class:tools-hot={toolsHot}
    style={boxStyle}
    aria-label="Caja de lectura japonesa"
    onpointerdown={(e) => {
      if (calibrating && !(e.target as HTMLElement).closest('button, input, .rz')) {
        startDrag('move', e);
      }
    }}
  >
    {#each ['n', 's', 'e', 'w', 'nw', 'ne', 'sw', 'se'] as h (h)}
      <div class="rz {h}" role="presentation" onpointerdown={(e) => startDrag(h as ResizeHandle, e)}></div>
    {/each}

    <header class="ov-head">
      {#if current?.who}
        <span class="ov-char-ico" style={current.color ? `background:${current.color}` : ''}>
          {current.who.slice(0, 1)}
        </span>
        <span class="ov-who" style={current.color ? `--c:${current.color}` : ''}>{current.who}</span>
      {:else if game}
        <span class="ov-who">{game}</span>
      {/if}

      <div class="ov-tools" bind:this={toolsEl}>
        <button
          type="button"
          class="ov-btn"
          class:primary={!cur.inAnki}
          class:saved={cur.inAnki}
          disabled={!current}
          title="Guardar frase en 1 toque sin abrir traductor (F / mando ↓ · Shift+clic para ajustar)"
          onclick={(e) => {
            if (!current) return;
            if (e.shiftKey) openAnki(null, true);
            else quickSaveCard(current.id, null);
          }}
        >
          <svg class="ov-ic" viewBox="0 0 24 24" aria-hidden="true">
            {#if cur.inAnki}
              <path d="M5 12.5l4.5 4.5L19 7.5" />
            {:else}
              <line x1="12" y1="5" x2="12" y2="19" />
              <line x1="5" y1="12" x2="19" y2="12" />
            {/if}
          </svg>
          {cur.inAnki ? 'Guardada' : 'Frase (F)'}
        </button>
        <button
          type="button"
          class="ov-btn icon-only"
          disabled={!current}
          title="Ajustar audio y captura de esta frase (Shift+F / mantener ↓)"
          aria-label="Ajustar onda y captura"
          onclick={() => openAnki(null, true)}
        >
          <svg class="ov-ic" viewBox="0 0 24 24" aria-hidden="true">
            <path d="M2 12h3l2-6 4 12 3-8 2 4 2-2h4" />
          </svg>
        </button>
        <button type="button" class="ov-btn" class:on={trOpen} onclick={requestTranslate} title="Abrir gráfico de traducción visual (T / mando ↑)">
          Traducir
        </button>
        <button type="button" class="ov-btn" class:on={nbOpen} onclick={openNotebook} title="Abrir Cuaderno unificado de palabras y frases">
          Cuaderno{#if nbCount > 0}<span class="ov-badge">{nbCount}</span>{/if}
        </button>
        {#if hookBadgeState.kind === 'warn'}
          <button
            type="button"
            class="ov-btn hook-warn"
            title="Elegir hilo de texto de LunaHook (H)"
            onclick={() => {
              hookFloatOpen = !hookFloatOpen;
              if (hookFloatOpen) refreshHookStatus();
            }}
          >
            <span class="ov-dot warn"></span>
            {hookBadgeState.label}
          </button>
        {/if}
        <button
          type="button"
          class="ov-btn icon-only"
          class:on={drawerOpen}
          title="Opciones de lectura, calibración, hooks y audio (Alt+M / R3)"
          aria-label="Panel lateral"
          onclick={() => {
            drawerOpen = !drawerOpen;
            drawerPinned = drawerOpen;
            if (drawerOpen) drawerOpenedAt = Date.now();
          }}
        >
          <svg class="ov-ic" viewBox="0 0 24 24" aria-hidden="true">
            <line x1="4" y1="6" x2="20" y2="6" />
            <line x1="4" y1="12" x2="20" y2="12" />
            <line x1="4" y1="18" x2="20" y2="18" />
          </svg>
        </button>
        <button
          type="button"
          class="ov-btn icon-only"
          title="Ocultar barra y caja para ver la novela entera (L3)"
          aria-label="Ocultar barra y texto"
          onclick={() => {
            boxHidden = true;
            closePopoverImmediate();
          }}
        >
          <svg class="ov-ic" viewBox="0 0 24 24" aria-hidden="true">
            <path d="M17.94 17.94A10.07 10.07 0 0 1 12 20c-7 0-11-8-11-8a18.45 18.45 0 0 1 5.06-5.94" />
            <path d="M9.9 4.24A9.12 9.12 0 0 1 12 4c7 0 11 8 11 8a18.5 18.5 0 0 1-2.16 3.19" />
            <line x1="1" y1="1" x2="23" y2="23" />
          </svg>
        </button>
      </div>
    </header>

    {#if calibrating}
      <div class="ov-calib-bar">
        <label>
          Opacidad {Math.round(ovRect.opacity * 100)}%
          <input
            type="range"
            min="0.15"
            max="1"
            step="0.01"
            value={ovRect.opacity}
            oninput={(e) => persistOverlayRect({ ...ovRect, opacity: Number((e.target as HTMLInputElement).value) })}
          />
        </label>
        <label>
          Letra {ovRect.fontSize}px
          <input
            type="range"
            min="18"
            max="80"
            step="1"
            value={ovRect.fontSize}
            oninput={(e) => persistOverlayRect({ ...ovRect, fontSize: Number((e.target as HTMLInputElement).value) })}
          />
        </label>
        <button
          type="button"
          class="ov-btn"
          class:on={ovRect.hoverMode === 'shift'}
          onclick={() =>
            persistOverlayRect({ ...ovRect, hoverMode: ovRect.hoverMode === 'direct' ? 'shift' : 'direct' }, true)}
        >
          Hover: {ovRect.hoverMode === 'direct' ? 'Directo' : 'Shift'}
        </button>
        <span class="ov-coords">
          X {ovRect.x.toFixed(1)}% · Y {ovRect.y.toFixed(1)}% · {ovRect.w.toFixed(1)}% × {ovRect.h.toFixed(1)}%
        </span>
      </div>
    {/if}

    <div class="ov-text-area">
      {#if current}
        <p
          class="ov-tx"
          class:pos={reader.posColors}
          class:nofuri={reader.furigana === 'off'}
          lang="ja"
        >
          {@html lineHtml(current, reader.furigana === 'all', {
            known,
            hl: hlTok,
            grammar: current.grammar,
          })}
        </p>
      {:else}
        <p class="ov-empty">
          {online ? 'Esperando diálogo de LunaHook…' : 'Conectando con Visor…'}
        </p>
      {/if}
    </div>

    {#if couchMode && !calibrating && !trOpen}
      <div class="ov-couch-hints" aria-hidden="true">
        {#if activeWord}
          <span><b>X</b> Anki</span>
          <span><b>Y</b> Ya la sé</span>
          <span><b>←→</b> Palabra</span>
          <span><b>LB/LT</b> Scroll</span>
          <span><b>B</b> Cerrar</span>
        {:else if drawerOpen}
          <span><b>←→</b> Pestaña</span>
          <span><b>LB/LT</b> Scroll</span>
          <span><b>Y</b> Filtro</span>
          <span><b>R3/B</b> Cerrar</span>
        {:else}
          <span><b>←→</b> Palabra</span>
          <span><b>↓</b> Guardar frase · mantener: ajustar</span>
          <span><b>↑</b> Traducir</span>
          <span><b>R3</b> Panel</span>
          <span><b>L3</b> Ocultar</span>
        {/if}
      </div>
    {/if}
  </section>

  {#if boxHidden && !calibrating && !trOpen && !modalOpen}
    <button
      type="button"
      class="ov-restore-pill"
      bind:this={restorePillEl}
      onclick={() => (boxHidden = false)}
      title="Volver a mostrar la caja de lectura (L3)"
    >
      <svg class="ov-ic" viewBox="0 0 24 24" aria-hidden="true">
        <path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z" />
        <circle cx="12" cy="12" r="3" />
      </svg>
      Mostrar texto (L3)
    </button>
  {/if}

  <!-- Popover nativo de diccionario (hover / mando) -->
  {#if activeWord && popPos && !calibrating && !modalOpen}
    {@const w = activeWord}
    {@const d0 = w.defs[0]}
    {@const isKnown = known.has(w.base)}
    {@const isAnki = ankiDone.has(w.base)}
    <aside
      bind:this={popEl}
      class="ov-pop"
      style="left:{popPos.left}px;top:{popPos.top}px"
      aria-label="Diccionario"
    >
      <div class="ov-pop-head">
        <span class="ov-pop-term" lang="ja">{d0?.term || w.base}</span>
        {#if d0?.reading && showReading(d0.term || w.base, d0.reading)}
          <span class="ov-pop-read" lang="ja">{d0.reading}</span>
        {/if}
        {#if POS_NAME[w.pos]}
          <span class="ov-pop-tag">{POS_NAME[w.pos]}</span>
        {/if}
        {#if w.freq}
          {@const [fl] = freqLabel(w.freq)}
          <span class="ov-pop-tag">#{fmtNum(w.freq)} · {fl}</span>
        {/if}
      </div>

      <div class="ov-pop-body" bind:this={popBodyEl}>
        {#if w.defs.length === 0}
          <p class="ov-empty">Sin entrada en los diccionarios cargados.</p>
        {:else}
          {#each w.defs.slice(0, 2) as def (def.dict + def.term + def.reading)}
            <ol class="ov-pop-gloss">
              {#each def.senses.slice(0, 4) as s}
                <li>{s.glosses.join('; ')}</li>
              {/each}
            </ol>
          {/each}
        {/if}

        {#if w.kanji?.length}
          <div class="ov-krow">
            {#each w.kanji.slice(0, 4) as k (k.ch)}
              <span class="ov-kchip"><b lang="ja">{k.ch}</b>{k.meanings.slice(0, 2).join(', ')}</span>
            {/each}
          </div>
        {/if}
      </div>

      <div class="ov-pop-acts">
        <button type="button" class="ov-btn ov-mini-anki" onclick={() => current && quickSaveCard(current.id, w)}>
          {isAnki ? 'En Vocabulario ✓' : '+ Vocabulario'}
        </button>
        <button type="button" class="ov-btn" title="Ajustar audio, captura o pista" onclick={() => openAnki(w)}>
          Ajustar
        </button>
        <button type="button" class="ov-btn" class:on={isKnown} onclick={() => toggleKnown(w.base)}>
          {isKnown ? 'Conocida ✓' : 'Ya la sé'}
        </button>
        <button type="button" class="ov-btn" onclick={closePopoverImmediate}>Cerrar</button>
        <span class="ov-pop-hint">
          {couchMode ? 'X Guardar · mantén X Ajustar · Y Ya la sé · ←→ Palabra · B Cerrar' : 'Esc cerrar'}
        </span>
      </div>
    </aside>
  {/if}

  <!-- Borde derecho caliente anclado al area real del juego (hover via watcher Rust, fuera de interactive_rects) -->
  <div class="ov-hot-edge" class:hide={drawerOpen || calibrating} style={hotEdgeStyle} bind:this={hotEdgeEl}>
    <div class="ov-edge-tab" aria-hidden="true">
      <span class="vert">LECTURA</span>
    </div>
  </div>

  <!-- Monitor flotante de hooks en vivo (Propuesta 1 · no bloqueante) -->
  {#if hookFloatOpen && !modalOpen}
    <LiveHookMonitor
      bind:el={hookFloatEl}
      style={hookFloatStyle}
      threads={hookThreads}
      texts={hookTexts}
      flashAt={hookFlashAt}
      selected={hookSelected}
      nameThread={hookNameThread}
      gameName={game}
      connected={hookConnected}
      logs={hookLogs}
      onselect={(k) => selectHookThread(k, false)}
      onselectname={(k) => toggleHookNameThread(k)}
      oninsertcode={(c) => insertHookCode(c)}
      onopenadvanced={() => {
        hookFloatOpen = false;
        hookInputFocused = false;
        hOpen = true;
      }}
      onclose={() => {
        hookFloatOpen = false;
        hookInputFocused = false;
      }}
      onfocuschange={(f) => (hookInputFocused = f)}
    />
  {/if}

  <!-- Cajon lateral derecho -->
  <aside class="ov-drawer" class:open={drawerOpen} bind:this={drawerEl} aria-label="Panel lateral de lectura">
    <header class="ov-dr-head">
      <span class="ov-dr-title" title={game ?? 'Lectura japonesa'}>{game ?? 'Lectura japonesa'}</span>
      <span style="flex:1"></span>
      <button type="button" class="ov-btn" class:on={drawerPinned} onclick={() => (drawerPinned = !drawerPinned)}>
        {drawerPinned ? 'Fijado' : 'Fijar'}
      </button>
      <button type="button" class="ov-btn" onclick={switchToBrowser} title="Cambiar a navegador en segundo monitor">
        2 pantallas
      </button>
      <button
        type="button"
        class="ov-btn"
        onclick={() => {
          drawerOpen = false;
          drawerPinned = false;
          hookFloatOpen = true;
          refreshHookStatus();
        }}
      >
        Hooks
      </button>
      <button
        type="button"
        class="ov-btn"
        onclick={() => {
          drawerOpen = false;
          drawerPinned = false;
        }}
      >
        ✕
      </button>
    </header>

    <div class="ov-dr-tabs">
      <button type="button" class="ov-btn" class:on={drawerTab === 'study'} onclick={() => (drawerTab = 'study')}>
        Estudio
      </button>
      <button type="button" class="ov-btn" class:on={drawerTab === 'words'} onclick={() => (drawerTab = 'words')}>
        Palabras ({current?.words?.length ?? 0})
      </button>
      <button
        type="button"
        class="ov-btn"
        class:on={drawerTab === 'audio'}
        class:hook-warn={drawerTab !== 'audio' && !!audioEngine && !audioEngine.ready}
        onclick={() => {
          drawerTab = 'audio';
          send({ type: 'audioDiagGet' });
        }}
      >
        Audio{audioDiag?.recent?.length ? ` (${audioDiag.recent.length})` : ''}
      </button>
      <button type="button" class="ov-btn" class:on={drawerTab === 'history'} onclick={() => (drawerTab = 'history')}>
        Historial ({lines.length})
      </button>
      <span style="flex:1"></span>
      <button type="button" class="ov-btn" onclick={openNotebook} title="Cuaderno de estudio">Cuaderno{#if nbCount > 0} ({nbCount}){/if}</button>
      <button type="button" class="ov-btn" onclick={() => (sOpen = true)} aria-label="Estadísticas">{@html ICON.chart}</button>
    </div>

    <div class="ov-dr-body" bind:this={drawerBodyEl}>
      {#if drawerTab === 'study'}
        <div class="ov-card">
          <div style="display:flex;flex-wrap:wrap;gap:6px">
            <button type="button" class="ov-btn" class:on={trOpen} onclick={() => openTranslation(false)}>Traducción gráfica (T)</button>
            <button type="button" class="ov-btn ov-mini-anki" onclick={() => current && quickSaveCard(current.id, null)}>
              {cur.inAnki ? 'En Frases ✓' : '+ Frase (F)'}
            </button>
            <button type="button" class="ov-btn" onclick={() => openAnki(null, true)}>Ajustar onda</button>
            <button type="button" class="ov-btn" onclick={openNotebook}>Cuaderno ({nbCount})</button>
          </div>
          <button type="button" class="ov-trans-btn" class:shown={!!cur.translation} onclick={() => openTranslation(false)}>
            <span class="blurred">
              {#if cur.gError}
                {cur.gError}
              {:else if cur.translation}
                {cur.translation}
              {:else}
                Pulsa T para abrir el gráfico de traducción v2
              {/if}
            </span>
          </button>
        </div>

        <div class="ov-card">
          <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap">
            <strong style="font-size:12.5px">Ajustes rápidos del overlay</strong>
            <div style="display:flex;gap:5px">
              <button
                type="button"
                class="ov-btn"
                class:on={reader.furigana === 'all'}
                onclick={() => {
                  reader = { ...reader, furigana: reader.furigana === 'all' ? 'off' : 'all' };
                  pushReaderPrefs();
                }}
              >
                Furi
              </button>
              <button
                type="button"
                class="ov-btn"
                class:on={calibrating}
                onclick={() => {
                  calibrating = !calibrating;
                  if (calibrating) {
                    drawerOpen = false;
                    drawerPinned = false;
                  }
                }}
              >
                Calibrar caja
              </button>
            </div>
          </div>
          <label class="ov-slider-row">
            <span>Opacidad {Math.round(ovRect.opacity * 100)}%</span>
            <input
              type="range"
              min="0.15"
              max="1"
              step="0.01"
              value={ovRect.opacity}
              oninput={(e) => persistOverlayRect({ ...ovRect, opacity: Number((e.target as HTMLInputElement).value) })}
            />
          </label>
          <label class="ov-slider-row">
            <span>Letra {ovRect.fontSize}px</span>
            <input
              type="range"
              min="18"
              max="80"
              step="1"
              value={ovRect.fontSize}
              oninput={(e) => persistOverlayRect({ ...ovRect, fontSize: Number((e.target as HTMLInputElement).value) })}
            />
          </label>
          <div style="display:flex;flex-wrap:wrap;gap:6px">
            <button
              type="button"
              class="ov-btn"
              class:on={ovRect.hoverMode === 'direct'}
              onclick={() => persistOverlayRect({ ...ovRect, hoverMode: 'direct' }, true)}
            >
              Hover directo
            </button>
            <button
              type="button"
              class="ov-btn"
              class:on={ovRect.hoverMode === 'shift'}
              onclick={() => persistOverlayRect({ ...ovRect, hoverMode: 'shift' }, true)}
            >
              Hover + Shift
            </button>
            <button type="button" class="ov-btn" class:on={boxHidden} onclick={() => (boxHidden = !boxHidden)}>
              {boxHidden ? 'Mostrar caja' : 'Ocultar caja (CG)'}
            </button>
          </div>
        </div>
      {:else if drawerTab === 'words'}
        <WordList
          line={current}
          {known}
          {ankiDone}
          {dicts}
          bind:filter={wordFilter}
          bind:openKey={openWordKey}
          hoverTok={activeWord?.tok ?? -1}
          bind:hoverRow
          onknown={toggleKnown}
          onanki={(w) => openAnki(w)}
          onquickanki={(w) => current && quickSaveCard(current.id, w)}
        />
      {:else if drawerTab === 'audio'}
        <AudioStudioPanel
          diag={audioDiag}
          engine={audioEngine}
          {anki}
          currentLine={current}
          compact={true}
          oninstall={() => installAudioEngine(current?.id ?? 0)}
          onextract={(lid, force) => extractAudio(lid, force)}
          onrescue={(lid) => openAnkiForLine(lid, null)}
          onsync={() => send({ type: 'ankiSync' })}
          onrefresh={() => send({ type: 'audioDiagGet' })}
        />
      {:else}
        {#each [...lines].reverse().slice(0, 60) as ln (ln.id)}
          <button
            type="button"
            class="ov-hist-item"
            class:on={current?.id === ln.id}
            onclick={() => {
              selId = ln.id === latest?.id ? null : ln.id;
              closePopoverImmediate();
            }}
          >
            {#if ln.who}<span class="ov-hist-who">{ln.who}</span>{/if}
            <span lang="ja">{ln.text}</span>
          </button>
        {/each}
      {/if}
    </div>

    <footer class="ov-dr-foot">
      <span><b>{fmtNum(live?.chars ?? 0)}</b> car.</span>
      <span><b>{fmtNum(known.size)}</b> conocidas</span>
      {#if (anki?.queue?.pending ?? 0) + (anki?.queue?.error ?? 0) > 0}
        <button type="button" class="ov-btn" style="padding:2px 8px;font-size:11px" onclick={() => send({ type: 'ankiSync' })}>
          Cola Anki: {(anki?.queue?.pending ?? 0) + (anki?.queue?.error ?? 0)} · Sincronizar
        </button>
      {/if}
      <span style="margin-left:auto">{dicts?.names.length ? `${dicts.names.length} dicc.` : 'Sin diccionarios'}</span>
    </footer>
  </aside>

  <!-- Pantalla completa de traducción visual v7 + Diseño A -->
  <TranslationGraphView
    open={trOpen}
    mode="overlay"
    line={current}
    {prevLine}
    graph={cur.graph}
    loading={cur.gLoading}
    error={cur.gError}
    modelUsed={cur.gModel}
    switchedFrom={cur.gSwitchedFrom}
    furigana={reader.furigana === 'all'}
    {couchMode}
    {ankiDone}
    inAnki={cur.inAnki}
    bind:activeScreen={trScreen}
    bind:wordPickerOpen={trWordPicker}
    bind:pickedWordIdx={trPickedIdx}
    bind:frameEl={trFrameEl}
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

  <!-- Modales reutilizados (piden foco temporalmente y lo devuelven al juego al cerrar) -->
  {#if hOpen}
    <HookPanel api={hookApi} {theme} onclose={() => (hOpen = false)} />
  {/if}
  {#if ankiFor && current}
    {@const fl = lines.find((l) => l.id === ankiFor!.lineId) ?? current}
    {@const fs = st[fl.id] ?? BLANK}
    <AnkiModal
      bind:this={ankiModalRef}
      line={fl}
      word={ankiFor.word}
      translation={fs.translation}
      graph={fs.graph}
      {anki}
      {shots}
      audioInfo={audioMap[fl.id] ?? null}
      hasSynth={fs.hasSynth}
      audioVer={fs.audioVer}
      {sending}
      error={ankiErr}
      {couchMode}
      openTrimmer={!!ankiFor.openTrimmer}
      onsend={sendAnki}
      onclose={() => (ankiFor = null)}
      onextract={(force) => extractAudio(fl.id, force)}
      ontrim={(a, b) => trimAudio(fl.id, a, b)}
      onexpand={() => expandAudio(fl.id)}
      oninstall={() => installAudioEngine(fl.id)}
      onsynth={() => requestSynth(fl.id)}
    />
  {/if}
  {#if nbOpen}
    <NotebookView
      bind:this={nbModalRef}
      mode="modal"
      cards={nbCards}
      summary={nbSummary}
      allSummary={nbAllSummary}
      scopeAll={nbScopeAll}
      {anki}
      {audioEngine}
      furigana={reader.furigana === 'all'}
      {couchMode}
      onclose={() => (nbOpen = false)}
      onrefresh={(all) => {
        nbScopeAll = all;
        send({ type: 'notebookList', scopeAll: all });
      }}
      onsync={() => send({ type: 'ankiSync' })}
      ondelete={(id) => send({ type: 'notebookDelete', id, scopeAll: nbScopeAll })}
      onrequeue={(id) => send({ type: 'notebookRequeue', id, scopeAll: nbScopeAll })}
    />
  {/if}
  {#if sOpen}
    <Stats stats={readStats} onclose={() => (sOpen = false)} {send} />
  {/if}

  {#if toastMsg}
    <div class="ov-toast" class:bad={toastMsg.bad}>{toastMsg.msg}</div>
  {/if}

  {#if swCursor.visible}
    <svg
      class="ov-sw-cursor"
      class:on-word={swCursor.onWord}
      style="transform:translate3d({swCursor.x.toFixed(1)}px,{swCursor.y.toFixed(1)}px,0)"
      viewBox="0 0 28 28"
      aria-hidden="true"
    >
      <path
        d="M4 3 L4 22 L9.5 17 L13.5 24.5 L16.8 22.8 L12.8 15.4 L20.5 15.4 Z"
        fill="#ffffff"
        stroke="#0f1218"
        stroke-width="2"
        stroke-linejoin="round"
      />
    </svg>
  {/if}
</div>
