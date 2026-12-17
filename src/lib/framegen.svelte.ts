/* Frame Generation (Lossless Scaling + OptiScaler):
 * - Estado y acciones por juego para «Ajustes del juego › Jugar» (GameSettings.svelte).
 * - Estado y acciones globales para «Ajustes › Frame Generation» (Settings.svelte). */
import { backend } from './backend';
import { blip } from './sound';
import { app } from './store.svelte';
import { patchConfig, toast, toastErr } from './controller.svelte';
import type {
  FgEngine,
  FgIssueCode,
  FgMode,
  FgSessionHealth,
  FpsCapPref,
  FrameGenPref,
  GameFgOverview,
  HardwareSummary,
  LsCaptureApi,
  OptiDllChoice,
  OptiFgType,
  OptiPackagesStatus,
  PerfModePref,
  PreFlightReport,
  Title,
} from './types';

/* ------------------------------------------------------------------ */
/* Etiquetas y constantes compartidas                                  */
/* ------------------------------------------------------------------ */

export const FG_ENGINE_ORDER: FgEngine[] = ['off', 'auto', 'optiScaler', 'losslessScaling'];
export const FG_ENGINE_LABEL: Record<FgEngine, string> = {
  off: 'Desactivado',
  auto: 'Automático',
  optiScaler: 'OptiScaler',
  losslessScaling: 'Lossless Scaling',
};

export const FG_MODE_ORDER: FgMode[] = ['fg2x', 'rescue4k', 'adaptive', 'unlock30_60'];
export const FG_MODE_LABEL: Record<FgMode, string> = {
  fg2x: 'Frame Gen 2×',
  rescue4k: 'Rescate 4K',
  adaptive: 'Adaptive FG',
  unlock30_60: 'Desbloqueo 30/60',
};
export const FG_MODE_HELP: Record<FgMode, string> = {
  fg2x: 'Duplica los FPS (OptiScaler nativo en PC DX12 sin Anti-Cheat, o LSFG 3.1 Fixed 2×).',
  rescue4k: 'Pensado para GPUs de 8 GB en 4K: escalado LS1 + LSFG 3.1 2× + Performance Mode.',
  adaptive: 'LSFG 3.1 Adaptive hacia Hz − 3 (VRR) con cadencia continua sin cap fijo.',
  unlock30_60: 'Para emuladores o juegos capados a 30/60 FPS: LSFG 3.1 Fixed 2× o 3× sin cap externo.',
};

const PERF_ORDER: PerfModePref[] = ['auto', 'on', 'off'];
const PERF_LABEL: Record<PerfModePref, string> = {
  auto: 'Automático',
  on: 'Activado',
  off: 'Desactivado',
};

const CAPTURE_ORDER: LsCaptureApi[] = ['auto', 'dxgi', 'wgc'];
const CAPTURE_LABEL: Record<LsCaptureApi, string> = {
  auto: 'Automático',
  dxgi: 'DXGI',
  wgc: 'WGC',
};

const OPTI_DLL_ORDER: OptiDllChoice[] = ['auto', 'dxgi', 'winmm', 'version'];
const OPTI_DLL_LABEL: Record<OptiDllChoice, string> = {
  auto: 'Automático',
  dxgi: 'dxgi.dll',
  winmm: 'winmm.dll',
  version: 'version.dll',
};

const OPTI_FG_ORDER: OptiFgType[] = ['auto', 'optiFg', 'nukems', 'noFg'];
const OPTI_FG_LABEL: Record<OptiFgType, string> = {
  auto: 'Automático',
  optiFg: 'OptiFG',
  nukems: 'Nukem (DLSS-G)',
  noFg: 'Sin FG (solo upscaler)',
};

const FLOW_STEPS: Array<number | null> = [null, 25, 50, 75, 100];
const QUEUE_STEPS: Array<number | null> = [null, 0, 1, 2];
const HUDFIX_STEPS: Array<boolean | null> = [null, true, false];
const MANUAL_CAP_PRESETS = [30, 40, 45, 50, 58, 60, 70, 80, 90, 116, 120, 140, 160];

export const ISSUE_LABEL: Record<FgIssueCode, string> = {
  f1LsNotActivated: 'Lossless Scaling no se activó (revisa modo sin bordes o permisos UAC)',
  f2FgNotEngaged: 'Lossless capturó la ventana pero no generó fotogramas',
  f3OverlayConflict: 'Conflicto de captura con otro overlay (Discord / NVIDIA)',
  f4GpuSaturated: 'GPU saturada (≥ 97 %) sin margen para Frame Gen',
  f5VramSpillover: 'Desbordamiento de VRAM (≥ 95 %)',
  f6OptiInactiveOrHookFailed: 'OptiScaler cargado sin FG activo in-game o fallo de hook',
  f7VsyncOrCapBypassed: 'V-Sync interno activo o límite de FPS ignorado',
};

function defaultPref(): FrameGenPref {
  return {
    engine: 'off',
    mode: 'fg2x',
    performanceMode: 'auto',
    fpsCap: { kind: 'auto' },
    advanced: {
      lsDelaySecs: 5,
      lsFlowScale: null,
      lsCaptureApi: 'auto',
      lsQueueTarget: null,
      lsUnlockMultiplier: 2,
      lsDrawFps: false,
      lsDualGpuId: null,
      lsForceBorderless: false,
      optiDll: 'auto',
      optiFgType: 'auto',
      optiHudfix: null,
      optiPatcher: false,
      optiDisableFlipMetering: false,
      onlineMultiplayer: false,
      healthMonitor: true,
    },
  };
}

function clonePref(p: FrameGenPref): FrameGenPref {
  return {
    ...p,
    fpsCap: p.fpsCap.kind === 'manual' ? { kind: 'manual', fps: p.fpsCap.fps } : { kind: p.fpsCap.kind },
    advanced: { ...p.advanced },
  };
}

function fmtGb(bytes: number): string {
  if (!bytes) return '—';
  const gb = bytes / (1024 * 1024 * 1024);
  return `${gb.toFixed(gb >= 10 ? 0 : 1).replace('.', ',')} GB`;
}

function fmtSize(bytes: number): string {
  if (bytes <= 0) return '0 B';
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1).replace('.', ',')} MB`;
  return `${Math.round(bytes / 1024)} KB`;
}

function fmtCapPref(cap: FpsCapPref, ov: GameFgOverview | null): string {
  if (cap.kind === 'off') return 'Sin límite';
  if (cap.kind === 'manual') return `${cap.fps} FPS`;
  if (ov?.plan.backend === 'optiScaler') {
    return ov.plan.framerateLimitFinal ? `Auto (${ov.plan.framerateLimitFinal} FPS)` : 'Auto (sin cap)';
  }
  if (ov?.plan.backend === 'losslessScaling') {
    return ov.plan.fpsCapBase ? `Auto (${ov.plan.fpsCapBase} FPS)` : 'Auto (sin cap)';
  }
  return 'Automático';
}

function cycleCap(cap: FpsCapPref, dir: number): FpsCapPref {
  const step = dir < 0 ? -1 : 1;
  const list: FpsCapPref[] = [
    { kind: 'auto' },
    { kind: 'off' },
    ...MANUAL_CAP_PRESETS.map((fps): FpsCapPref => ({ kind: 'manual', fps })),
  ];
  let idx = 0;
  if (cap.kind === 'off') idx = 1;
  else if (cap.kind === 'manual') {
    const exact = MANUAL_CAP_PRESETS.indexOf(cap.fps);
    idx = exact >= 0 ? exact + 2 : 2;
  }
  return list[(idx + step + list.length) % list.length];
}

/* ------------------------------------------------------------------ */
/* Estado por juego (GameSettings.svelte)                              */
/* ------------------------------------------------------------------ */

export type FgGameRowId =
  | 'engine'
  | 'mode'
  | 'perf'
  | 'fpscap'
  | 'opti_install'
  | 'opti_repair'
  | 'opti_uninstall'
  | 'switch_ls'
  | 'adv_toggle'
  | 'sub_fg_ls'
  | 'sub_fg_opti'
  | 'sub_fg_compat'
  | 'adv_flow'
  | 'adv_capture'
  | 'adv_queue'
  | 'adv_delay'
  | 'adv_unlock_mult'
  | 'adv_draw_fps'
  | 'adv_dual_gpu'
  | 'adv_borderless'
  | 'adv_opti_dll'
  | 'adv_opti_fg'
  | 'adv_opti_hudfix'
  | 'adv_opti_patcher'
  | 'adv_opti_flip'
  | 'adv_online'
  | 'adv_health';

export interface FgGameRow {
  id: FgGameRowId;
  l: string;
  s?: string;
  v?: string;
  help: string;
  kind: 'cycle' | 'action' | 'toggle';
  danger?: boolean;
  disabled?: boolean;
}

export const fgGame = $state({
  gameId: '',
  overview: null as GameFgOverview | null,
  loading: false,
  busy: '' as '' | 'install' | 'repair' | 'uninstall',
  advOpen: false,
  tick: 0,
});

let loadSeq = 0;

export async function loadGameFg(gameId: string | null | undefined, force = false) {
  if (!gameId) {
    fgGame.gameId = '';
    fgGame.overview = null;
    fgGame.loading = false;
    return;
  }
  if (!force && fgGame.gameId === gameId && fgGame.overview) return;
  const seq = ++loadSeq;
  if (fgGame.gameId !== gameId) {
    fgGame.gameId = gameId;
    fgGame.overview = null;
    fgGame.advOpen = false;
  }
  fgGame.loading = true;
  try {
    const ov = await backend.fgGameOverview(gameId);
    if (seq !== loadSeq) return;
    fgGame.overview = ov;
    fgGame.tick++;
  } catch {
    if (seq === loadSeq) fgGame.overview = null;
  } finally {
    if (seq === loadSeq) fgGame.loading = false;
  }
}

export function fgGameRowSummary(): { value: string; detail: string } {
  const ov = fgGame.overview;
  if (fgGame.loading && !ov) return { value: 'Leyendo…', detail: 'Inspeccionando juego y hardware…' };
  if (!ov) return { value: 'Desactivado', detail: 'OptiScaler y Lossless Scaling · pulsa A para configurar' };
  const p = ov.pref;
  if (p.engine === 'off') {
    if (ov.manifest) {
      return {
        value: 'Desactivado',
        detail: `OptiScaler ${ov.manifest.optiscalerVersion} aún instalado en carpeta · pulsa A para desinstalar o activar`,
      };
    }
    const hint = ov.isEmulator
      ? 'Emulador · Lossless Scaling listo'
      : ov.scan?.antiCheat.length
        ? 'Anti-Cheat detectado · solo Lossless Scaling'
        : ov.scan?.dx12Hint && ov.scan?.upscalers.length
          ? 'Compatible con OptiScaler y Lossless Scaling'
          : 'Lossless Scaling disponible · desactivado por defecto';
    return { value: 'Desactivado', detail: hint };
  }
  const modeLbl = FG_MODE_LABEL[p.mode];
  if (ov.plan.backend === 'optiScaler') {
    const inst = ov.manifest ? `Instalado (${ov.manifest.injectionDllName})` : 'Pendiente de instalar';
    const cap = ov.plan.framerateLimitFinal ? ` · Cap ${ov.plan.framerateLimitFinal}` : '';
    return {
      value: p.engine === 'auto' ? 'Auto · OptiScaler' : 'OptiScaler',
      detail: `${modeLbl} · ${inst}${cap}`,
    };
  }
  if (ov.plan.backend === 'losslessScaling') {
    const cap = ov.plan.fpsCapBase ? ` · Cap ${ov.plan.fpsCapBase}` : '';
    const pm = ov.plan.performanceMode ? ' · Perf' : '';
    return {
      value: p.engine === 'auto' ? 'Auto · LSFG 3.1' : 'LSFG 3.1',
      detail: `${modeLbl} · Flow ${ov.plan.flowScale} %${cap}${pm}`,
    };
  }
  return { value: FG_ENGINE_LABEL[p.engine], detail: modeLbl };
}

export function fgHealthBadge(h: FgSessionHealth | null | undefined): { label: string; tone: 'ok' | 'warn' | 'bad'; detail: string } | null {
  if (!h) return null;
  const parts: string[] = [];
  if (h.avgGameFps != null && h.avgOutputFps != null) {
    parts.push(`${Math.round(h.avgGameFps)} → ${Math.round(h.avgOutputFps)} FPS`);
  }
  if (h.low1pctFps != null) parts.push(`1 % bajos ${Math.round(h.low1pctFps)}`);
  if (h.peakVramMb != null) parts.push(`VRAM ${h.peakVramMb} MB`);
  if (h.summary) parts.push(h.summary);
  else if (h.issues.length) parts.push(ISSUE_LABEL[h.issues[0]] ?? h.issues[0]);
  const tone = h.status === 'healthy' ? 'ok' : h.status === 'warning' ? 'warn' : 'bad';
  const label = h.status === 'healthy' ? 'Última sesión correcta' : h.status === 'warning' ? 'Última sesión con avisos' : 'Fallo en última sesión';
  return { label, tone, detail: parts.join(' · ') || 'Sin incidencias registradas' };
}

async function saveGamePref(t: Title, next: FrameGenPref) {
  if (!t.gameId) return;
  try {
    await backend.fgSetPref(t.gameId, next);
    if (next.engine !== 'off' && t.magpieMode && t.magpieMode !== 'off') {
      t.magpieMode = 'off';
      app.magpieTick++;
      toast('Magpie desactivado (excluyente con Frame Generation)', 3000);
    }
    await loadGameFg(t.gameId, true);
  } catch (e) {
    toastErr('No se pudo guardar la preferencia de Frame Generation', e, 3600);
  }
}

function allowedEngines(ov: GameFgOverview | null): FgEngine[] {
  if (!ov) return FG_ENGINE_ORDER;
  const blockOpti = ov.isEmulator || (ov.scan?.antiCheat.length ?? 0) > 0 || ov.pref.advanced.onlineMultiplayer;
  return blockOpti ? ['off', 'auto', 'losslessScaling'] : FG_ENGINE_ORDER;
}

export function cycleGameFgEngine(t: Title | undefined, dir: -1 | 1) {
  if (!t?.gameId) return;
  const ov = fgGame.overview;
  const cur = clonePref(ov?.pref ?? defaultPref());
  const list = allowedEngines(ov);
  const idx = Math.max(0, list.indexOf(cur.engine));
  cur.engine = list[(idx + dir + list.length) % list.length];
  blip(1320);
  void saveGamePref(t, cur);
}

export function fgGameRows(sub?: 'ls' | 'opti' | 'compat'): FgGameRow[] {
  const ov = fgGame.overview;
  const p = ov?.pref ?? defaultPref();
  const isEmu = ov?.isEmulator ?? false;
  const hasAc = (ov?.scan?.antiCheat.length ?? 0) > 0;
  const online = p.advanced.onlineMultiplayer;
  const optiBlocked = isEmu || hasAc || online;
  const resolved = ov?.plan.backend ?? 'disabled';
  const adv = p.advanced;

  if (sub === 'ls') {
    const lsRows: FgGameRow[] = [
      {
        id: 'adv_flow',
        l: 'Escala de flujo (LSFG 3.1)',
        s: 'Resolución del flujo óptico (50 % en 4K, 75 % en 1440p, 100 % en 1080p)',
        v: adv.lsFlowScale == null ? 'Automático' : `${adv.lsFlowScale} %`,
        help: 'Resolución interna del cálculo de movimiento; bajarla ahorra GPU en resoluciones altas.',
        kind: 'cycle',
      },
      {
        id: 'adv_capture',
        l: 'API de captura',
        s: 'DXGI (menor latencia) o WGC (recomendado con Dual GPU en Win11 24H2)',
        v: CAPTURE_LABEL[adv.lsCaptureApi],
        help: 'Método que usa Lossless Scaling para capturar la imagen del juego (WGC suele ir mejor en ventana).',
        kind: 'cycle',
      },
      {
        id: 'adv_queue',
        l: 'Cola de fotogramas (Queue Target)',
        s: '0 = mínima latencia, 1 o 2 = más suave si hay micro-tirones',
        v: adv.lsQueueTarget == null ? 'Automático' : String(adv.lsQueueTarget),
        help: '0 prioriza la menor latencia posible; 1 o 2 suavizan el ritmo si hay micro-tirones.',
        kind: 'cycle',
      },
      {
        id: 'adv_delay',
        l: 'Retardo de activación',
        s: 'Segundos de estabilización con foco antes de activar Lossless Scaling',
        v: `${adv.lsDelaySecs} s`,
        help: 'Espera unos segundos tras lanzar el juego antes de activar Lossless para evitar pantallas negras en intros.',
        kind: 'cycle',
      },
    ];
    if (p.mode === 'unlock30_60') {
      lsRows.push({
        id: 'adv_unlock_mult',
        l: 'Multiplicador de desbloqueo',
        s: 'Factor de multiplicación usado en el modo de desbloqueo de 30/60 FPS',
        v: `${adv.lsUnlockMultiplier}×`,
        help: 'Usa 2× para pasar de 30→60 o 60→120 FPS, o 3× para 30→90 / 40→120 FPS.',
        kind: 'cycle',
      });
    }
    if (ov?.hw.dualGpuCapable || adv.lsDualGpuId != null) {
      const gpuName = adv.lsDualGpuId != null
        ? (ov?.hw.gpus.find((g) => g.index === adv.lsDualGpuId)?.name ?? `GPU #${adv.lsDualGpuId}`)
        : 'GPU principal';
      lsRows.push({
        id: 'adv_dual_gpu',
        l: 'GPU secundaria (Dual GPU)',
        s: 'Descarga la generación de fotogramas en una segunda gráfica dedicada',
        v: adv.lsDualGpuId == null ? 'Desactivado' : gpuName,
        help: 'Delega el cálculo de Lossless Scaling en una segunda gráfica dedicada para no restar rendimiento al juego.',
        kind: 'cycle',
      });
    }
    lsRows.push({
      id: 'adv_draw_fps',
      l: 'Mostrar contador de FPS',
      s: 'Superpone en pantalla los FPS reales y los generados por Lossless Scaling',
      v: adv.lsDrawFps ? 'Sí' : 'No',
      help: 'Superpone en pantalla los FPS reales y los generados por Lossless Scaling.',
      kind: 'cycle',
    });
    return lsRows;
  }

  if (sub === 'opti') {
    return [
      {
        id: 'adv_opti_dll',
        l: 'DLL de inyección',
        s: 'Nombre del archivo con el que OptiScaler se carga en el juego',
        v: OPTI_DLL_LABEL[adv.optiDll],
        help: 'Nombre del archivo con el que OptiScaler se carga en el juego. Cambia solo si el modo automático no engancha.',
        kind: 'cycle',
      },
      {
        id: 'adv_opti_fg',
        l: 'Motor OptiScaler FG',
        s: 'OptiFG (FSR3 universal DX12), Nukem (DLSS-G→FSR3) o Sin FG',
        v: OPTI_FG_LABEL[adv.optiFgType],
        help: 'Elige el backend de generación de fotogramas o limita OptiScaler únicamente al reescalado.',
        kind: 'cycle',
      },
      {
        id: 'adv_opti_hudfix',
        l: 'Corrección de interfaz (HUDfix)',
        s: 'Evita parpadeos o estelas en menús, subtítulos y minimapas',
        v: adv.optiHudfix == null ? 'Automático' : (adv.optiHudfix ? 'Activado' : 'Desactivado'),
        help: 'Evita parpadeos o estelas en menús, subtítulos y minimapas durante la generación de fotogramas.',
        kind: 'cycle',
      },
      {
        id: 'adv_opti_patcher',
        l: 'Activar OptiPatcher (.asi)',
        s: 'Mejora el soporte en tarjetas AMD e Intel',
        v: adv.optiPatcher ? 'Sí' : 'No',
        help: 'Activa el complemento opcional para mejorar el soporte en tarjetas AMD e Intel.',
        kind: 'cycle',
      },
      {
        id: 'adv_opti_flip',
        l: 'Desactivar Flip Metering',
        s: 'Mitigación si notas tirones irregulares en el ritmo de fotogramas',
        v: adv.optiDisableFlipMetering ? 'Sí' : 'No',
        help: 'Desactiva DisableFlipMetering si notas tirones irregulares en el ritmo de fotogramas.',
        kind: 'cycle',
      },
    ];
  }

  if (sub === 'compat') {
    const cRows: FgGameRow[] = [];
    if (!isEmu) {
      cRows.push({
        id: 'adv_online',
        l: 'Juego online o competitivo',
        s: 'Bloquea la inyección de OptiScaler y el forzado de ventana',
        v: adv.onlineMultiplayer ? 'Sí' : 'No',
        help: 'Bloquea la inyección de OptiScaler y el forzado de ventana para evitar problemas con sistemas Anti-Cheat.',
        kind: 'cycle',
      });
    }
    cRows.push(
      {
        id: 'adv_borderless',
        l: 'Forzar ventana sin bordes',
        s: hasAc || online ? 'Bloqueado por Anti-Cheat / modo online' : 'Convierte el juego a ventana sin bordes para Lossless Scaling',
        v: hasAc || online ? 'Bloqueado' : (adv.lsForceBorderless ? 'Sí' : 'No'),
        help: 'Convierte el juego a ventana sin bordes para que Lossless Scaling pueda capturarlo correctamente.',
        kind: 'cycle',
        disabled: hasAc || online,
      },
      {
        id: 'adv_health',
        l: 'Monitor de salud (F1–F7)',
        s: 'Supervisión en tiempo real del rendimiento y diagnóstico de Frame Gen',
        v: adv.healthMonitor ? 'Sí' : 'No',
        help: 'Activa la supervisión en tiempo real del rendimiento y diagnóstico de Frame Generation.',
        kind: 'cycle',
      },
    );
    return cRows;
  }

  const engineSub = p.engine === 'off'
    ? 'Desactivado por defecto · opt-in juego a juego'
    : p.engine === 'auto'
      ? (resolved === 'optiScaler'
          ? `Resuelto: OptiScaler (${ov?.plan.backend === 'optiScaler' ? ov.plan.dllName : 'dxgi.dll'})`
          : 'Resuelto: Lossless Scaling (LSFG 3.1)')
      : p.engine === 'optiScaler'
        ? 'Inyección DX12 nativa (baja latencia y HUDfix)'
        : 'Universal por captura (emuladores, DX11, Anti-Cheat)';

  const rows: FgGameRow[] = [
    {
      id: 'engine',
      l: 'Motor Frame Generation',
      s: engineSub,
      v: FG_ENGINE_LABEL[p.engine],
      help: optiBlocked
        ? 'OptiScaler está bloqueado aquí (emulador, Anti-Cheat o juego online). Lossless Scaling sigue disponible. Activar FG desactiva Magpie.'
        : 'Pulsa ‹ › o A para cambiar el motor. Automático prioriza OptiScaler en PC DX12 con DLSS/FSR/XeSS y usa Lossless Scaling en el resto.',
      kind: 'cycle',
    },
  ];

  if (p.engine !== 'off') {
    rows.push({
      id: 'mode',
      l: 'Modo',
      s: FG_MODE_HELP[p.mode],
      v: FG_MODE_LABEL[p.mode],
      help: FG_MODE_HELP[p.mode],
      kind: 'cycle',
    });

    if (resolved === 'losslessScaling' || p.engine === 'losslessScaling') {
      const autoPm = ov?.plan.backend === 'losslessScaling' ? (ov.plan.performanceMode ? 'Auto (Activado)' : 'Auto (No)') : 'Automático';
      rows.push({
        id: 'perf',
        l: 'Performance Mode',
        s: 'Reduce carga GPU y VRAM de LSFG 3.1 (recomendado en 4K con 8 GB)',
        v: p.performanceMode === 'auto' ? autoPm : PERF_LABEL[p.performanceMode],
        help: 'En Automático se activa solo en Rescate 4K o cuando juegas en 4K con una GPU única de ≤ 8 GB de VRAM.',
        kind: 'cycle',
      });
    }

    rows.push({
      id: 'fpscap',
      l: 'FPS Cap',
      s: resolved === 'optiScaler'
        ? 'Límite final en OptiScaler.ini (sincronizado con Reflex)'
        : 'Límite base vía NVAPI DRS en pre-arranque (sin RTSS)',
      v: fmtCapPref(p.fpsCap, ov),
      help: 'Con VRR se deja margen bajo los Hz del monitor (FPS_final = Hz − 4, FPS_base = ⌊(Hz − 4)/2⌋). Sin VRR se usa Hz/2.',
      kind: 'cycle',
    });
  }

  // Estado y acciones de OptiScaler: siempre visible si ya hay manifiesto instalado (para poder desinstalar
  // aunque el usuario haya pasado a Magpie o Lossless Scaling), o si el juego PC es elegible.
  if (ov?.manifest) {
    const h = ov.installHealth;
    const healthTxt = !h
      ? 'Verificado'
      : h.state === 'healthy'
        ? 'Íntegro y verificado'
        : h.state === 'iniModified'
          ? 'OptiScaler.ini modificado'
          : h.state === 'missing'
            ? 'Archivos desaparecidos'
            : 'Requiere reparación';
    rows.push({
      id: 'opti_repair',
      l: fgGame.busy === 'repair' ? 'Reparando OptiScaler…' : 'Reparar OptiScaler',
      s: `${ov.manifest.optiscalerVersion} · ${ov.manifest.injectionDllName} · ${healthTxt}`,
      v: fgGame.busy === 'repair' ? '…' : 'Reparar',
      help: 'Reinstala limpiamente la DLL y re-aplica OptiScaler.ini según tu monitor y ajustes actuales sin perder backups originales.',
      kind: 'action',
      disabled: fgGame.busy !== '',
    });
    rows.push({
      id: 'opti_uninstall',
      l: fgGame.busy === 'uninstall' ? 'Desinstalando OptiScaler…' : 'Desinstalar OptiScaler',
      s: `Elimina ${ov.manifest.files.length} archivos y restaura ${ov.manifest.originalBackups.length} respaldo(s)`,
      v: fgGame.busy === 'uninstall' ? '…' : 'Desinstalar',
      help: 'Desinstalación 1-clic usando el manifiesto: borra las DLLs/INI desplegados y restaura cualquier DLL original previa.',
      kind: 'action',
      danger: true,
      disabled: fgGame.busy !== '',
    });
  } else if (!optiBlocked && ov) {
    const dllRec = ov.plan.backend === 'optiScaler' ? ov.plan.dllName : (ov.scan?.existingDxgiDll || ov.scan?.isGamePass ? 'winmm.dll' : 'dxgi.dll');
    const pkgReady = ov.packages.optiscaler ? `Paquete ${ov.packages.optiscaler.version} listo` : 'Descargará última release de GitHub';
    rows.push({
      id: 'opti_install',
      l: fgGame.busy === 'install' ? 'Instalando OptiScaler…' : 'Instalar OptiScaler',
      s: `${pkgReady} · DLL: ${dllRec}`,
      v: fgGame.busy === 'install' ? '…' : 'Instalar',
      help: `${ov.compat.notes} Crea respaldo de cualquier DLL previa y parchea OptiScaler.ini.`,
      kind: 'action',
      disabled: fgGame.busy !== '' || !ov.scan?.injectionDir,
    });
  }

  // Cambio 1-clic a Lossless Scaling cuando OptiScaler está activo o elegido.
  if (p.engine === 'optiScaler' || resolved === 'optiScaler') {
    rows.push({
      id: 'switch_ls',
      l: 'Cambiar a Lossless Scaling',
      s: 'Alternativa universal en 1 clic si OptiScaler da problemas en este juego',
      v: 'Usar LSFG',
      help: 'Cambia inmediatamente el motor de este juego a Lossless Scaling manteniendo tu modo y límite de FPS.',
      kind: 'action',
    });
  }

  // Submenús de ajustes avanzados filtrados por motor activo.
  if (p.engine !== 'off') {
    if (resolved === 'losslessScaling' || p.engine === 'losslessScaling') {
      rows.push({
        id: 'sub_fg_ls',
        l: 'Avanzado · Lossless Scaling',
        s: 'Escala de flujo, API de captura, cola de fotogramas, retardo, Dual GPU y contador FPS',
        v: '',
        help: 'Escala de flujo, API de captura, cola de fotogramas, retardo, Dual GPU y contador FPS.',
        kind: 'toggle',
      });
    }
    if ((resolved === 'optiScaler' || p.engine === 'optiScaler') && !isEmu) {
      rows.push({
        id: 'sub_fg_opti',
        l: 'Avanzado · OptiScaler',
        s: 'DLL de inyección, motor FG, corrección de HUD, OptiPatcher y Flip Metering',
        v: '',
        help: 'DLL de inyección, motor FG, corrección de HUD, OptiPatcher y Flip Metering.',
        kind: 'toggle',
      });
    }
    rows.push({
      id: 'sub_fg_compat',
      l: 'Compatibilidad y diagnóstico',
      s: 'Marca juegos online, fuerza ventana sin bordes y activa el monitor de salud en pantalla',
      v: '',
      help: 'Marca juegos online, fuerza ventana sin bordes y activa el monitor de salud en pantalla.',
      kind: 'toggle',
    });
  }

  return rows;
}

export async function fgGameAct(t: Title | undefined, id: FgGameRowId, dir: number) {
  if (!t?.gameId) return;
  const ov = fgGame.overview;
  const p = clonePref(ov?.pref ?? defaultPref());
  const step = dir < 0 ? -1 : 1;

  switch (id) {
    case 'engine': {
      const list = allowedEngines(ov);
      const idx = Math.max(0, list.indexOf(p.engine));
      p.engine = list[(idx + step + list.length) % list.length];
      blip(1320);
      await saveGamePref(t, p);
      return;
    }
    case 'mode': {
      const idx = Math.max(0, FG_MODE_ORDER.indexOf(p.mode));
      p.mode = FG_MODE_ORDER[(idx + step + FG_MODE_ORDER.length) % FG_MODE_ORDER.length];
      blip(1100);
      await saveGamePref(t, p);
      return;
    }
    case 'perf': {
      const idx = Math.max(0, PERF_ORDER.indexOf(p.performanceMode));
      p.performanceMode = PERF_ORDER[(idx + step + PERF_ORDER.length) % PERF_ORDER.length];
      blip(1100);
      await saveGamePref(t, p);
      return;
    }
    case 'fpscap': {
      p.fpsCap = cycleCap(p.fpsCap, dir);
      blip(1100);
      await saveGamePref(t, p);
      return;
    }
    case 'switch_ls': {
      if (dir !== 0) return;
      p.engine = 'losslessScaling';
      blip(1320);
      await saveGamePref(t, p);
      toast('Motor cambiado a Lossless Scaling', 2600);
      return;
    }
    case 'opti_install':
    case 'opti_repair': {
      if (dir !== 0 || fgGame.busy) return;
      const isRepair = id === 'opti_repair';
      fgGame.busy = isRepair ? 'repair' : 'install';
      blip(1040);
      toast(isRepair ? 'Reparando OptiScaler…' : 'Instalando OptiScaler…', 0);
      try {
        const res = isRepair ? await backend.fgOptiRepair(t.gameId) : await backend.fgOptiInstall(t.gameId);
        if (p.engine === 'off') {
          p.engine = 'optiScaler';
          await saveGamePref(t, p);
        } else {
          await loadGameFg(t.gameId, true);
        }
        toast(
          isRepair
            ? `OptiScaler ${res.manifest.optiscalerVersion} reparado (${res.manifest.injectionDllName})`
            : `OptiScaler ${res.manifest.optiscalerVersion} instalado (${res.manifest.injectionDllName})`,
          3400,
        );
        blip(1320);
      } catch (e) {
        toastErr(isRepair ? 'No se pudo reparar OptiScaler' : 'No se pudo instalar OptiScaler', e, 4500);
        blip(220);
      } finally {
        fgGame.busy = '';
      }
      return;
    }
    case 'opti_uninstall': {
      if (dir !== 0 || fgGame.busy) return;
      fgGame.busy = 'uninstall';
      blip(660);
      try {
        const rep = await backend.fgOptiUninstall(t.gameId);
        await loadGameFg(t.gameId, true);
        const restored = rep.restoredBackups.length ? ` · ${rep.restoredBackups.length} respaldo(s) restaurados` : '';
        toast(`OptiScaler desinstalado (${rep.removedFiles.length} archivos limpiados${restored})`, 3600);
        blip(1320);
      } catch (e) {
        toastErr('No se pudo desinstalar OptiScaler', e, 4500);
        blip(220);
      } finally {
        fgGame.busy = '';
      }
      return;
    }
    case 'adv_toggle': {
      fgGame.advOpen = !fgGame.advOpen;
      blip(960);
      return;
    }
    case 'adv_flow': {
      const idx = Math.max(0, FLOW_STEPS.indexOf(p.advanced.lsFlowScale ?? null));
      p.advanced.lsFlowScale = FLOW_STEPS[(idx + step + FLOW_STEPS.length) % FLOW_STEPS.length];
      blip(1100);
      await saveGamePref(t, p);
      return;
    }
    case 'adv_capture': {
      const idx = Math.max(0, CAPTURE_ORDER.indexOf(p.advanced.lsCaptureApi));
      p.advanced.lsCaptureApi = CAPTURE_ORDER[(idx + step + CAPTURE_ORDER.length) % CAPTURE_ORDER.length];
      blip(1100);
      await saveGamePref(t, p);
      return;
    }
    case 'adv_queue': {
      const idx = Math.max(0, QUEUE_STEPS.indexOf(p.advanced.lsQueueTarget ?? null));
      p.advanced.lsQueueTarget = QUEUE_STEPS[(idx + step + QUEUE_STEPS.length) % QUEUE_STEPS.length];
      blip(1100);
      await saveGamePref(t, p);
      return;
    }
    case 'adv_delay': {
      const next = p.advanced.lsDelaySecs + step;
      p.advanced.lsDelaySecs = next < 2 ? 15 : next > 15 ? 2 : next;
      blip(1100);
      await saveGamePref(t, p);
      return;
    }
    case 'adv_unlock_mult': {
      p.advanced.lsUnlockMultiplier = p.advanced.lsUnlockMultiplier === 3 ? 2 : 3;
      blip(1100);
      await saveGamePref(t, p);
      return;
    }
    case 'adv_draw_fps': {
      p.advanced.lsDrawFps = !p.advanced.lsDrawFps;
      blip(1100);
      await saveGamePref(t, p);
      return;
    }
    case 'adv_dual_gpu': {
      const opts: Array<number | null> = [null, ...(ov?.hw.gpus.map((g) => g.index) ?? [])];
      const idx = Math.max(0, opts.indexOf(p.advanced.lsDualGpuId ?? null));
      p.advanced.lsDualGpuId = opts[(idx + step + opts.length) % opts.length];
      blip(1100);
      await saveGamePref(t, p);
      return;
    }
    case 'adv_borderless': {
      if ((ov?.scan?.antiCheat.length ?? 0) > 0 || p.advanced.onlineMultiplayer) return;
      p.advanced.lsForceBorderless = !p.advanced.lsForceBorderless;
      blip(1100);
      await saveGamePref(t, p);
      return;
    }
    case 'adv_opti_dll': {
      const idx = Math.max(0, OPTI_DLL_ORDER.indexOf(p.advanced.optiDll));
      p.advanced.optiDll = OPTI_DLL_ORDER[(idx + step + OPTI_DLL_ORDER.length) % OPTI_DLL_ORDER.length];
      blip(1100);
      await saveGamePref(t, p);
      return;
    }
    case 'adv_opti_fg': {
      const idx = Math.max(0, OPTI_FG_ORDER.indexOf(p.advanced.optiFgType));
      p.advanced.optiFgType = OPTI_FG_ORDER[(idx + step + OPTI_FG_ORDER.length) % OPTI_FG_ORDER.length];
      blip(1100);
      await saveGamePref(t, p);
      return;
    }
    case 'adv_opti_hudfix': {
      const idx = Math.max(0, HUDFIX_STEPS.indexOf(p.advanced.optiHudfix ?? null));
      p.advanced.optiHudfix = HUDFIX_STEPS[(idx + step + HUDFIX_STEPS.length) % HUDFIX_STEPS.length];
      blip(1100);
      await saveGamePref(t, p);
      return;
    }
    case 'adv_opti_patcher': {
      p.advanced.optiPatcher = !p.advanced.optiPatcher;
      blip(1100);
      await saveGamePref(t, p);
      return;
    }
    case 'adv_opti_flip': {
      p.advanced.optiDisableFlipMetering = !p.advanced.optiDisableFlipMetering;
      blip(1100);
      await saveGamePref(t, p);
      return;
    }
    case 'adv_online': {
      p.advanced.onlineMultiplayer = !p.advanced.onlineMultiplayer;
      if (p.advanced.onlineMultiplayer) {
        p.advanced.lsForceBorderless = false;
        if (p.engine === 'optiScaler') p.engine = 'losslessScaling';
      }
      blip(1100);
      await saveGamePref(t, p);
      return;
    }
    case 'adv_health': {
      p.advanced.healthMonitor = !p.advanced.healthMonitor;
      blip(1100);
      await saveGamePref(t, p);
      return;
    }
  }
}

/* ------------------------------------------------------------------ */
/* Estado global para Ajustes generales (Settings.svelte · FGY-11)     */
/* ------------------------------------------------------------------ */

export type FgSettingId =
  | 'fg_gpu'
  | 'fg_monitor'
  | 'fg_hags'
  | 'fg_limiter'
  | 'fg_lsexe'
  | 'fg_lstask'
  | 'fg_lsrestore'
  | 'fg_optipkg'
  | 'fg_optipatcher'
  | 'fg_opticompat'
  | 'fg_optiremove'
  | 'fg_refresh';

export const fgGlobal = $state({
  hw: null as HardwareSummary | null,
  preflight: null as PreFlightReport | null,
  packages: null as OptiPackagesStatus | null,
  loading: false,
  loaded: false,
  busy: '' as '' | 'opti' | 'patcher' | 'compat' | 'remove' | 'restore' | 'task',
});

export function isFgSettingId(id: string): id is FgSettingId {
  return id.startsWith('fg_');
}

export function fgSettingHasArrows(id: string): boolean {
  return id === 'fg_lsexe';
}

export function fgSettingsRows(): FgSettingId[] {
  const rows: FgSettingId[] = [
    'fg_gpu',
    'fg_monitor',
    'fg_hags',
    'fg_limiter',
    'fg_lsexe',
    'fg_lstask',
    'fg_lsrestore',
    'fg_optipkg',
    'fg_optipatcher',
    'fg_opticompat',
  ];
  if (fgGlobal.packages?.optiscaler || fgGlobal.packages?.optipatcher) {
    rows.push('fg_optiremove');
  }
  rows.push('fg_refresh');
  return rows;
}

export async function refreshFgGlobal() {
  if (fgGlobal.loading) return;
  fgGlobal.loading = true;
  try {
    const [hw, preflight, packages] = await Promise.all([
      backend.fgHardwareInfo().catch(() => null),
      backend.fgPreflightCheck().catch(() => null),
      backend.fgOptiPackagesStatus().catch(() => null),
    ]);
    fgGlobal.hw = hw;
    fgGlobal.preflight = preflight;
    fgGlobal.packages = packages;
    fgGlobal.loaded = true;
  } finally {
    fgGlobal.loading = false;
  }
}

export function fgGlobalInit() {
  if (!fgGlobal.loaded && !fgGlobal.loading) void refreshFgGlobal();
}

export function fgSettingRow(id: FgSettingId): { l: string; v: string; d: string } {
  const hw = fgGlobal.hw;
  const pf = fgGlobal.preflight;
  const pkg = fgGlobal.packages;

  switch (id) {
    case 'fg_gpu': {
      if (!hw) return { l: 'GPU y VRAM', v: fgGlobal.loading ? 'Leyendo…' : '—', d: 'Inspecciona las tarjetas gráficas DXGI reales del equipo.' };
      const g = hw.primaryGpu;
      const vram = g ? fmtGb(g.dedicatedVramBytes) : '—';
      const dual = hw.dualGpuCapable ? ` · Dual GPU (${hw.gpus.length})` : '';
      return {
        l: 'GPU y VRAM',
        v: g ? `${g.name.replace(/^NVIDIA GeForce |^AMD Radeon /, '')} · ${vram}` : 'No detectada',
        d: `${g ? `${g.name} (${vram} dedicados)` : 'Sin GPU DXGI dedicada'}${dual}. Con ≤ 8 GB en 4K, el visor activa automáticamente Performance Mode en LSFG 3.1 y recomienda Rescate 4K.`,
      };
    }
    case 'fg_monitor': {
      if (!hw) return { l: 'Monitor objetivo', v: fgGlobal.loading ? 'Leyendo…' : '—', d: 'Resolución física, tasa de refresco, VRR y HDR real del monitor donde está el visor.' };
      const m = hw.targetMonitor;
      const flags = [m.vrrSupported ? 'VRR' : 'Sin VRR', m.hdrActive ? 'HDR' : 'SDR'].join(' · ');
      return {
        l: 'Monitor objetivo',
        v: `${m.width}×${m.height} · ${m.refreshHz} Hz · ${flags}`,
        d: `Build de Windows ${hw.windowsBuild}${hw.windowsBuild >= 26100 ? ' (Win11 24H2+)' : ''}, ${hw.monitorCount} pantalla(s). Los límites de FPS (VRR: Hz − 4 / ⌊(Hz − 4)/2⌋) y el Flow Scale (50 % en 4K, 75 % en 1440p, 100 % en 1080p) se calculan automáticamente a partir de este monitor.`,
      };
    }
    case 'fg_hags': {
      const h = hw?.hagsEnabled;
      const v = !hw ? '…' : h === true ? 'Activado' : h === false ? 'Desactivado' : 'Por defecto';
      return {
        l: 'Programación acelerada (HAGS)',
        v,
        d: h === false
          ? 'HAGS está desactivado en Windows (HwSchMode=1). OptiScaler activará automáticamente SpoofHAGS=true en OptiScaler.ini para permitir Frame Gen sin obligarte a cambiar Windows.'
          : 'Estado de Hardware-Accelerated GPU Scheduling en Windows. Si está desactivado, OptiScaler aplica SpoofHAGS automáticamente.',
      };
    }
    case 'fg_limiter': {
      if (!pf) return { l: 'Limitador y overlays', v: fgGlobal.loading ? 'Comprobando…' : '—', d: 'Comprueba el limitador nativo por driver (NVAPI DRS) y overlays activos conflictivos.' };
      const ovCount = pf.overlayConflicts.length;
      const ovNames = pf.overlayConflicts.map((o) => o.name).join(', ');
      return {
        l: 'Limitador y overlays',
        v: ovCount ? `${pf.limiterBackend} · ${ovCount} aviso(s)` : `${pf.limiterBackend} · Limpio`,
        d: ovCount
          ? `Limitador pre-arranque: ${pf.limiterBackend} (sin RTSS ni DLLs propias). Overlays activos que pueden interferir con Lossless Scaling: ${ovNames}.`
          : `Limitador pre-arranque: ${pf.limiterBackend} (sin RTSS ni inyección de DLLs propias). No se detectaron overlays conflictivos abiertos.`,
      };
    }
    case 'fg_lsexe': {
      const ls = pf?.lossless;
      const manual = app.config.losslessExe ?? '';
      const v = !ls
        ? 'Buscando…'
        : !ls.installed
          ? 'No encontrado'
          : (manual ? '' : 'Auto · ') + (ls.hotkeyDisplay ? `Atajo ${ls.hotkeyDisplay}` : 'Detectado');
      const extra: string[] = [];
      if (ls?.install?.exePath) extra.push(`Ruta: ${ls.install.exePath}.`);
      if (ls?.uipiBlocked) extra.push('AVISO UAC/UIPI: Lossless Scaling corre elevado y el visor no; crea la tarea elevada abajo o desactiva StartAsAdmin en Lossless.');
      if (ls?.corruptedBackup?.present) extra.push('Se detectó CorruptedSettingsBackup.xml: puedes restaurar tu backup limpio abajo.');
      return {
        l: 'Lossless Scaling',
        v,
        d: `Detectado automáticamente vía Steam (AppID 993090). Pulsa A para elegir LosslessScaling.exe a mano; ‹ › vuelve a la detección automática. ${extra.join(' ')}`,
      };
    }
    case 'fg_lstask': {
      const ls = pf?.lossless;
      const v = fgGlobal.busy === 'task'
        ? 'Creando…'
        : !ls?.installed
          ? '—'
          : ls.elevatedTaskInstalled
            ? 'Creada'
            : ls.uipiBlocked
              ? 'Recomendada'
              : 'Opcional';
      return {
        l: 'Tarea elevada de Lossless Scaling',
        v,
        d: 'Crea la tarea programada «VisorCapturas_LosslessScaling» para arrancar Lossless Scaling minimizado con permisos elevados sin mostrar aviso UAC en cada partida (solo necesaria si Lossless tiene StartAsAdmin activo).',
      };
    }
    case 'fg_lsrestore': {
      const ls = pf?.lossless;
      const hasBak = ls?.hasRestorableBackup ?? false;
      const dirty = ls?.dirtyTransaction ?? false;
      const corrupted = ls?.corruptedBackup?.present ?? false;
      const v = fgGlobal.busy === 'restore'
        ? 'Restaurando…'
        : !hasBak
          ? '—'
          : dirty || corrupted
            ? 'Backup disponible · Revisar'
            : 'Backup disponible';
      return {
        l: 'Restaurar Settings.xml de Lossless',
        v,
        d: hasBak
          ? 'Cierra amablemente Lossless Scaling si está abierto y restaura tu Settings.xml original guardado antes del parcheo transaccional del visor.'
          : 'Aún no hay ningún respaldo guardado de Settings.xml (se crea automáticamente antes de la primera partida con Lossless Scaling).',
      };
    }
    case 'fg_optipkg': {
      const p = pkg?.optiscaler;
      const v = fgGlobal.busy === 'opti'
        ? 'Descargando…'
        : p
          ? `${p.version} · ${fmtSize(p.sizeBytes)}`
          : 'No descargado';
      return {
        l: 'Paquete OptiScaler',
        v,
        d: p
          ? `Instalado en caché local (${p.assetName}, SHA-256 ${p.sha256.slice(0, 12)}…). Pulsa A para descargar la última release oficial desde GitHub (optiscaler/OptiScaler).`
          : 'Descarga bajo demanda la última release oficial desde GitHub (optiscaler/OptiScaler) verificando SHA-256. No modifica ningún juego hasta que lo instales en su ficha.',
      };
    }
    case 'fg_optipatcher': {
      const p = pkg?.optipatcher;
      const v = fgGlobal.busy === 'patcher'
        ? 'Descargando…'
        : p
          ? `${p.version} · ${fmtSize(p.sizeBytes)}`
          : 'Opcional';
      return {
        l: 'Paquete OptiPatcher (.asi)',
        v,
        d: p
          ? `Instalado en caché local (${p.assetName}, SHA-256 ${p.sha256.slice(0, 12)}…). Pulsa A para actualizar desde GitHub (optiscaler/OptiPatcher).`
          : 'Complemento opcional (optiscaler/OptiPatcher) útil en GPUs AMD/Intel para desbloquear inputs DLSS en juegos que los ocultan.',
      };
    }
    case 'fg_opticompat': {
      const entries = pkg?.compatEntries ?? 0;
      const synced = pkg?.compatUpdatedMs
        ? new Date(pkg.compatUpdatedMs).toLocaleDateString('es-ES', { day: 'numeric', month: 'short' })
        : 'Base local';
      const v = fgGlobal.busy === 'compat' ? 'Sincronizando…' : `${entries} reglas · ${synced}`;
      return {
        l: 'Caché de compatibilidad OptiScaler',
        v,
        d: 'Reglas de DLL recomendada (dxgi/winmm/version), modo FG (OptiFG/Nukem) y HUDfix por título. Pulsa A para sincronizar la caché local.',
      };
    }
    case 'fg_optiremove':
      return {
        l: 'Limpiar caché de paquetes OptiScaler',
        v: fgGlobal.busy === 'remove' ? 'Limpiando…' : '',
        d: 'Elimina las descargas locales de OptiScaler y OptiPatcher en la carpeta de configuración. No desinstala OptiScaler de los juegos donde ya lo hayas desplegado.',
      };
    case 'fg_refresh':
      return {
        l: 'Actualizar diagnóstico de Frame Generation',
        v: fgGlobal.loading ? 'Leyendo…' : '',
        d: 'Vuelve a inspeccionar GPU, monitor, HAGS, Lossless Scaling, NVAPI DRS, overlays abiertos y paquetes locales.',
      };
  }
}

export async function fgSettingAct(id: FgSettingId, dir: number) {
  if (id === 'fg_lsexe') {
    if (dir !== 0) {
      if (app.config.losslessExe) {
        await patchConfig({ losslessExe: '' });
        await refreshFgGlobal();
        toast('Lossless Scaling vuelto a detección automática', 2400);
      }
      blip(1100);
      return;
    }
    const r = await backend.pickFile('exe');
    if (r) {
      await patchConfig({ losslessExe: r });
      await refreshFgGlobal();
      toast('Ruta de LosslessScaling.exe guardada', 2400);
      blip(1320);
    }
    return;
  }

  if (dir !== 0) return;

  if (id === 'fg_refresh') {
    blip(880);
    await refreshFgGlobal();
    toast('Diagnóstico de Frame Generation actualizado', 2200);
    return;
  }

  if (id === 'fg_lstask') {
    if (fgGlobal.busy || !fgGlobal.preflight?.lossless.installed) return;
    fgGlobal.busy = 'task';
    blip(1040);
    try {
      await backend.fgCreateLsTask();
      await refreshFgGlobal();
      toast('Tarea programada elevada creada para Lossless Scaling', 3200);
      blip(1320);
    } catch (e) {
      toastErr('No se pudo crear la tarea programada', e, 4200);
      blip(220);
    } finally {
      fgGlobal.busy = '';
    }
    return;
  }

  if (id === 'fg_lsrestore') {
    if (fgGlobal.busy || !fgGlobal.preflight?.lossless.hasRestorableBackup) return;
    fgGlobal.busy = 'restore';
    blip(1040);
    try {
      const res = await backend.fgLosslessRestoreBackup();
      await refreshFgGlobal();
      toast(res.message, 3600);
      blip(res.restored ? 1320 : 520);
    } catch (e) {
      toastErr('No se pudo restaurar Settings.xml', e, 4200);
      blip(220);
    } finally {
      fgGlobal.busy = '';
    }
    return;
  }

  if (id === 'fg_optipkg' || id === 'fg_optipatcher') {
    if (fgGlobal.busy) return;
    const withPatcher = id === 'fg_optipatcher';
    fgGlobal.busy = withPatcher ? 'patcher' : 'opti';
    blip(1040);
    toast(withPatcher ? 'Descargando OptiScaler + OptiPatcher…' : 'Descargando OptiScaler desde GitHub…', 0);
    try {
      const st = await backend.fgOptiDownloadPackages(withPatcher);
      fgGlobal.packages = st;
      toast(
        withPatcher && st.optipatcher
          ? `OptiScaler ${st.optiscaler?.version ?? ''} y OptiPatcher ${st.optipatcher.version} descargados`
          : `OptiScaler ${st.optiscaler?.version ?? ''} descargado y verificado`,
        3600,
      );
      blip(1320);
    } catch (e) {
      toastErr('No se pudo descargar desde GitHub', e, 4500);
      blip(220);
    } finally {
      fgGlobal.busy = '';
    }
    return;
  }

  if (id === 'fg_opticompat') {
    if (fgGlobal.busy) return;
    fgGlobal.busy = 'compat';
    blip(1040);
    try {
      fgGlobal.packages = await backend.fgOptiSyncCompat();
      toast(`Caché de compatibilidad sincronizada (${fgGlobal.packages.compatEntries} reglas)`, 3000);
      blip(1320);
    } catch (e) {
      toastErr('No se pudo sincronizar la caché de compatibilidad', e, 4000);
      blip(220);
    } finally {
      fgGlobal.busy = '';
    }
    return;
  }

  if (id === 'fg_optiremove') {
    if (fgGlobal.busy) return;
    fgGlobal.busy = 'remove';
    blip(660);
    try {
      fgGlobal.packages = await backend.fgOptiRemovePackages();
      toast('Caché local de paquetes OptiScaler eliminada', 3000);
      blip(1320);
    } catch (e) {
      toastErr('No se pudo limpiar la caché de paquetes', e, 4000);
      blip(220);
    } finally {
      fgGlobal.busy = '';
    }
  }
}
