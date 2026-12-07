/* Ajustes de «Modo partida» (plan docs/planes/juego-primero.md, parte B):
 * gestión de estado vivo (programas abiertos y ajustes de Windows) y acciones de filas. */
import { backend } from './backend';
import { toast } from './controller.svelte';
import { blip } from './sound';
import { app, DEFAULT_CONFIG } from './store.svelte';
import type { ActionLevel, AppCandidate, GameModeConfig, WindowsGameInfo } from './types';

export type GameModeId =
  | 'gmenabled'
  | 'gmwallpaper'
  | 'gmboost'
  | 'gmrelaunch'
  | 'gmwinmode'
  | 'gmwinquiet'
  | 'gmrefresh'
  | `gmapp:${string}`;

const LEVELS: ActionLevel[] = ['ignore', 'lower', 'pause', 'close'];

const LEVEL_LABEL: Record<ActionLevel, string> = {
  ignore: 'Ignorar',
  lower: 'Bajar',
  pause: 'Pausar',
  close: 'Cerrar',
};

export const gm = $state({
  candidates: [] as AppCandidate[],
  win: null as WindowsGameInfo | null,
  loading: false,
  loaded: false,
});

export function isGameModeId(id: string): id is GameModeId {
  return id.startsWith('gm');
}

export function gameModeHasArrows(id: string): boolean {
  return (
    id === 'gmenabled' ||
    id === 'gmwallpaper' ||
    id === 'gmboost' ||
    id === 'gmrelaunch' ||
    id.startsWith('gmapp:')
  );
}

export function gameModeRows(): GameModeId[] {
  const fixed: GameModeId[] = [
    'gmenabled',
    'gmwallpaper',
    'gmboost',
    'gmrelaunch',
    'gmwinmode',
    'gmwinquiet',
    'gmrefresh',
  ];
  const apps = gm.candidates.slice(0, 24).map((c) => `gmapp:${c.key}` as GameModeId);
  return [...fixed, ...apps];
}

function currentCfg(): GameModeConfig {
  const cur = app.config.gameMode;
  return {
    ...DEFAULT_CONFIG.gameMode,
    ...(cur ?? {}),
    rules: { ...(cur?.rules ?? {}) },
    disabledGames: [...(cur?.disabledGames ?? [])],
  };
}

async function saveCfg(next: GameModeConfig) {
  app.config = { ...app.config, gameMode: next };
  try {
    await backend.saveConfig(app.config);
  } catch (e) {
    toast(`No se pudo guardar Modo partida: ${e}`);
  }
}

export async function refreshGameMode() {
  if (gm.loading) return;
  gm.loading = true;
  try {
    const [candidates, win] = await Promise.all([
      backend.partidaCandidates().catch(() => [] as AppCandidate[]),
      backend.windowsGameInfo().catch(() => null),
    ]);
    gm.candidates = candidates;
    gm.win = win;
    gm.loaded = true;
  } finally {
    gm.loading = false;
  }
}

export function gameModeInit() {
  if (!gm.loaded && !gm.loading) void refreshGameMode();
}

function fmtRam(bytes: number): string {
  if (bytes <= 0) return 'cerrado';
  const mb = bytes / (1024 * 1024);
  if (mb >= 1024) return `${(mb / 1024).toFixed(1).replace('.', ',')} GB`;
  return `${Math.round(mb)} MB`;
}

const yn = (b: boolean) => (b ? 'Sí' : 'No');

export function gameModeRow(id: GameModeId): { l: string; v: string; d: string } {
  const cfg = currentCfg();
  switch (id) {
    case 'gmenabled':
      return {
        l: 'Activar Modo partida',
        v: yn(cfg.enabled),
        d: 'Al lanzar un juego, aparta los programas de fondo configurados, detiene Wallpaper Engine y da prioridad al juego. Todo se guarda en disco antes de tocar nada y se restaura al terminar (también tras un cierre inesperado). Nunca toca Windows, audio, Discord, Steam, Magpie, HyperHDR ni Apollo/Sunshine.',
      };
    case 'gmwallpaper':
      return {
        l: 'Detener Wallpaper Engine',
        v: yn(cfg.stopWallpaper),
        d: `Ejecuta «wallpaper64.exe -control stop» al empezar la partida y «-control play» al acabar (solo si estaba abierto). Suelta unos 600 MB de RAM y 600 MB de VRAM sin riesgo.${gm.win ? (gm.win.wallpaperRunning ? ' Ahora mismo está en marcha.' : ' Ahora mismo no está abierto.') : ''}`,
      };
    case 'gmboost':
      return {
        l: 'Prioridad del juego',
        v: yn(cfg.boostGame),
        d: 'Sube los procesos del juego a «Por encima de lo normal» (ABOVE_NORMAL) y desactiva el modo eficiencia (EcoQoS) mientras dura la partida. Nunca usa prioridad alta ni tiempo real para no ahogar el audio ni el mando.',
      };
    case 'gmrelaunch':
      return {
        l: 'Reabrir programas cerrados',
        v: yn(cfg.relaunchClosed),
        d: 'Cuando termina la partida, vuelve a abrir los programas que hayas marcado como «Cerrar» (solo si siguen cerrados). Si ya los abriste a mano, no los duplica.',
      };
    case 'gmwinmode': {
      const st = gm.win?.gameModeEnabled;
      const v = st === true ? 'Activado' : st === false ? 'Desactivado' : 'Comprobar';
      return {
        l: 'Modo Juego de Windows',
        v,
        d: 'Ajuste propio de Windows (la app no lo cambia sola). Activarlo evita actualizaciones en segundo plano y mejora los 1 % bajos cuando hay programas abiertos detrás. Pulsa A para abrir Configuración › Juegos › Modo de juego.',
      };
    }
    case 'gmwinquiet': {
      const v = gm.win ? (gm.win.quietNotifications ? 'Silenciadas' : 'Activas') : 'Comprobar';
      return {
        l: 'Notificaciones y No molestar',
        v,
        d: 'Ajuste propio de Windows para evitar avisos sobre el juego (la app solo lee su estado). Pulsa A para abrir Configuración › Sistema › Notificaciones.',
      };
    }
    case 'gmrefresh':
      return {
        l: 'Programas abiertos ahora',
        v: gm.loading ? 'Leyendo…' : `${gm.candidates.length} detectados`,
        d: 'Vuelve a leer los programas abiertos en este equipo ordenados por consumo de RAM. Los intocables (sistema, audio, Discord, Steam, Magpie, HyperHDR, Apollo/Sunshine y el propio visor) no aparecen ni se pueden tocar.',
      };
    default: {
      const key = id.slice('gmapp:'.length);
      const c = gm.candidates.find((x) => x.key === key);
      const level: ActionLevel = cfg.rules[key] ?? c?.action ?? 'ignore';
      const ram = c ? fmtRam(c.memoryBytes) : '';
      const count = c && c.instances > 1 ? ` · ${c.instances} procesos` : '';
      const hint = c?.suggestClose && level !== 'close' ? ' · sugerido: Cerrar' : '';
      return {
        l: c ? `${c.label} (${ram})` : key,
        v: LEVEL_LABEL[level],
        d: `Ejecutable: ${key}${count}${hint}. ‹ › o A cambia qué hacer al empezar una partida: Ignorar (no tocar), Bajar (prioridad baja + EcoQoS), Pausar (suspender y liberar RAM, nunca en apps con audio o voz) o Cerrar (cierre amable WM_CLOSE, nunca matar).`,
      };
    }
  }
}

export function gameModeAct(id: GameModeId, dir: number) {
  const cfg = currentCfg();
  if (id === 'gmenabled') {
    cfg.enabled = !cfg.enabled;
    void saveCfg(cfg);
    blip(1320);
    return;
  }
  if (id === 'gmwallpaper') {
    cfg.stopWallpaper = !cfg.stopWallpaper;
    void saveCfg(cfg);
    blip(1320);
    return;
  }
  if (id === 'gmboost') {
    cfg.boostGame = !cfg.boostGame;
    void saveCfg(cfg);
    blip(1320);
    return;
  }
  if (id === 'gmrelaunch') {
    cfg.relaunchClosed = !cfg.relaunchClosed;
    void saveCfg(cfg);
    blip(1320);
    return;
  }
  if (id === 'gmrefresh' && dir === 0) {
    void refreshGameMode();
    blip(880);
    return;
  }
  if (id === 'gmwinmode' && dir === 0) {
    void backend.openWindowsSetting('ms-settings:gaming-gamemode').catch((e) => toast(String(e)));
    blip(1040);
    return;
  }
  if (id === 'gmwinquiet' && dir === 0) {
    void backend.openWindowsSetting('ms-settings:notifications').catch((e) => toast(String(e)));
    blip(1040);
    return;
  }
  if (id.startsWith('gmapp:')) {
    const key = id.slice('gmapp:'.length);
    const c = gm.candidates.find((x) => x.key === key);
    const cur: ActionLevel = cfg.rules[key] ?? c?.action ?? 'ignore';
    const step = dir < 0 ? -1 : 1;
    const idx = (LEVELS.indexOf(cur) + step + LEVELS.length) % LEVELS.length;
    const next = LEVELS[idx];
    cfg.rules[key] = next;
    if (c) {
      c.action = next;
      c.custom = true;
    }
    void saveCfg(cfg);
    blip(next === 'close' ? 660 : 1100);
  }
}
