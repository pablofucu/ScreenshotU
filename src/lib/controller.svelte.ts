import { captureOrigin, enter, hold, motionOn } from './motion';
import { resetCounts } from './countup';
import { errMessage } from './errtext';
import { tick } from 'svelte';
import { app, SORT_LABEL, SORT_ORDER, TITLE_FILTERS, TITLE_ORDERS, TITLE_ORDER_LABEL, TITLES_TABS, validFilter, type MenuItem, type Overlay, type SortMode, type TitleFilter, type View } from './store.svelte';
import { backend, initBackend, IS_TABLET } from './backend';
import { SPACE_IDS, orderedPlatforms, firstHomePlat } from './sections';
import { canCopyHere, installedHere, isClient, launchLocal, removeLocal, syncNow } from './clientgames';
import { closeConflictModal, conflictModal, conflictModalCmd, copyModalCmd, copying, openConflictModal, openCopyModal, saveSync, syncGameSave } from './clientsync.svelte';
import { clearServer } from './remote/config';
import { blip, sfx } from './sound';
import { haptic, notePadInput, notePointerOrKeyInput } from './haptics';
import { playPadSpeaker } from './padSpeaker';
export { haptic };
import { confirmTwice } from './confirm';
import type { BackendEvent, Config, Library, MagpieMode, Shot, Title, TitlesTab } from './types';
import { fmtDur } from './format';
import { openOsk, oskCmd, oskKeydown } from './osk.svelte';
import { pairCmd } from './pair.svelte';
import { closeWeek, wn } from './weeknew.svelte';
import { useCmd } from './usepc.svelte';
import {
  accentCmd, addCmd, addShotsTo, curTitle, exitSel, formCmd, gdirCmd, hiddenCmd, moveCmd, onFilesDropped,
  openAccentPicker, openAdd, openHidden, openShotMenu, patchTitle, shotMenuAct, toggleHideTitle, toggleSel,
} from './ops.svelte';
import { shotLayout, type ShotLayout } from './shotlayout';
import { tgrid, TZOOM_MAX } from './tgrid';
import { EVO_KINDS, GMETRICS, SERIES_KINDS, addDays, catPerList, finishedYear } from './stats';
import { nintendoCycleMin, nintendoImportCmd, nintendoToggleAccount, nt, openNintendoImport } from './nintendo.svelte';
import { al, albumAccountAct, albumEditKey, albumSyncNow, albumToggleAuto } from './album.svelte';
import { editSgdbKey, openSgdbPicker, openSgdbTitles, sgdbAuto, sgdbCmd, sgdbTitlesCmd, toggleSgdbAuto } from './sgdb.svelte';
import { editIgdbId, editIgdbSecret, ensureReleasesLoaded, ensureWishSelection, handleReleasesCmd, handleWishlistCmd, reconcileWishlistWithLibrary, refreshReleases, relState } from './releases.svelte';
import { AUDIO_COMBO_PRESETS, AUDIO_HOTKEY_PRESETS, COMBO_PRESETS, HOTKEY_PRESETS, MOUSE_PRESETS, OVERLAY_COMBO_PRESETS, OVERLAY_HOTKEY_PRESETS, learnKeydown, learnMouse, onLearnKey, onLearnPad, startLearn } from './learn.svelte';
import { READING_CYCLE, READING_ROWS, isReadingId, readingAct, type ReadingId } from './reading.svelte';
import { checkUpdate, updateAct } from './updater.svelte';
import { CONN_CYCLE, CONN_ROWS, connAct, connView, disarmConnections, isConnId, refreshConnections, wizardCmd, type ConnId } from './connections.svelte';
import { DEVICES_CYCLE, devicesAct, devicesRows, isDevicesId, refreshDevices, type DevicesId } from './devices.svelte';
import { gameModeAct, gameModeHasArrows, gameModeRows, isGameModeId, refreshGameMode, type GameModeId } from './gamemode.svelte';
import { fgGame, fgSettingAct, fgSettingHasArrows, fgSettingsRows, isFgSettingId, loadGameFg, refreshFgGlobal, type FgSettingId } from './framegen.svelte';
import { NEXUS_CYCLE, NEXUS_ROWS, checkNexusResumeOnBoot, isNexusSettingId, nexusSettingAct, nexusWizardCmd, nx, refreshNexusDrivers, type NexusSettingId } from './nexus.svelte';
import { clientMode, invokeLocal } from './ipc';
import { catRank } from './chiptone';
import { openPhrases, phrasesCmd } from './phrases.svelte';
import { gameSetCmd, openGameSettings } from './gameset.svelte';
import { GOAL_TXT, goalMin, goalMinLeft, goalTrack, goalHistOf, groupOf, localDay, EXTRA_MIN_PLAY, type GoalKey } from './readgoals';
import { openSearch, searchCmd } from './search.svelte';
import { listenSaves, openSaves, refreshSavesStatus, savesCmd, scanLibrarySavesFromSettings, updateManifestFromSettings } from './saves.svelte';
import { libraryCmd, loadLibraryInfo, openLibrary } from './library.svelte';
import { addCollCmd, collCmd, collFirst, openCollShots, collFormCmd, collKey, collTab, collValid, loadCollections, openAddColl, openCollForm, pickerCmd, resetColl, setCollFocus } from './coleccion.svelte';
import { makeMoved } from './pointer';
import { createStickFilter, isRustManagedPad, repeatDelay, repeatInterval } from './padfilter';
import { openRelease, rel, releaseCmd } from './release.svelte';
import { achState, achievementsCmd, loadGameAchievements, onRarityUpdated, openAchievementsModal } from './achievements.svelte';
import { autoListConsole, buildBoard, checkStalled, listCmd, listFirst, listHas, listReveal, listTab, onLaunched, togglePin, openStatusBar, resetList, stalledCmd, statusBarCmd } from './milista.svelte';

export const GRID_VIEW_H = 480;
/** Medidas de la cuadrícula de juegos según el tamaño elegido (portadas por fila, filas, página). */
export const titlesGrid = () => tgrid(app.config.titlesZoom);
/** La lista de juegos tiene contenido (pestaña «Todos»). */
const onAllTab = () => app.titlesTab === 'all';
/** Capturas recientes que enseña la ficha de un juego. */
export const DETAIL_SHOTS = 5;
/** Lista de la clasificación: alto visible y posición/alto de cada fila (las 3 primeras, con hero, son más altas). */
/** Entradas del dock de Inicio (Buscar, Añadir, Lanzamientos, Deseados). */
export const DOCK_N = 4;

const screenEl = () => document.getElementById('screen');

/** La vista por días solo tiene sentido con orden por fecha. */
export const daysOn = () => app.config.shotsView === 'days' && (app.sortMode === 'recent' || app.sortMode === 'oldest');
/** Posiciones de la cuadrícula de capturas actual. */
export const curLayout = (): ShotLayout => shotLayout(app.cur.shots, daysOn());
/** Posición de un título en la lista visible (filtrada); la baldosa «Añadir» va al final. */
export const viewPos = (ti: number) => {
  const n = app.platform?.titles.length ?? 0;
  return ti >= n ? app.tview.length : Math.max(0, app.tview.indexOf(ti));
};
/** Título real en una posición de la lista visible (la última es la baldosa «Añadir»). */
const atPos = (pos: number) => app.tview[pos] ?? app.platform?.titles.length ?? 0;

/* ---------- toast ---------- */
let toastT: ReturnType<typeof setTimeout> | undefined;
export function toast(msg: string, ms = 1600) {
  app.toastMsg = msg;
  app.toastOn = true;
  clearTimeout(toastT);
  if (ms > 0) toastT = setTimeout(() => (app.toastOn = false), ms);
}
/** Error en llano: la acción que falló y la causa si se entiende; el error completo, a la consola. */
export function toastErr(action: string, e: unknown, ms = 3600) {
  console.error(action, e);
  haptic.error();
  playPadSpeaker('error');
  toast(errMessage(action, e), ms);
}
export function hideToast() {
  clearTimeout(toastT);
  app.toastOn = false;
}

/* ---------- configuracion ---------- */
/** Cambia y guarda la configuración. Si el núcleo la rechaza (p. ej. un atajo ocupado), avisa, recupera la
 *  que de verdad quedó guardada y devuelve `false`. */
let cfgQueue: Promise<unknown> = Promise.resolve();
let cfgSeq = 0;
const cfgKeyRev: Record<string, number> = {};
const LOCAL_CFG_KEYS = [
  'magpieBackend',
  'magpieExe',
  'captureMagpie',
  'readerMode',
  'aiProvider',
  'geminiKey',
  'geminiModel',
  'geminiAutoFallback',
  'geminiModels',
  'deepseekKey',
  'deepseekModel',
  'captureHotkey',
  'captureCombo',
  'captureMouse',
  'overlayHotkey',
  'overlayCombo',
  'overlayMouse',
  'recordHotkey',
  'audioHotkey',
  'audioCombo',
] as const;
type LocalCfgKey = (typeof LOCAL_CFG_KEYS)[number];
const LOCAL_CFG_SET = new Set<string>(LOCAL_CFG_KEYS);
let hostLocalCfg: Partial<Pick<Config, LocalCfgKey>> = {};

function captureHostLocalCfg(cfg: Config) {
  hostLocalCfg = {
    magpieBackend: cfg.magpieBackend,
    magpieExe: cfg.magpieExe,
    captureMagpie: cfg.captureMagpie,
    readerMode: cfg.readerMode,
    aiProvider: cfg.aiProvider,
    geminiKey: cfg.geminiKey,
    geminiModel: cfg.geminiModel,
    geminiAutoFallback: cfg.geminiAutoFallback,
    geminiModels: cfg.geminiModels,
    deepseekKey: cfg.deepseekKey,
    deepseekModel: cfg.deepseekModel,
    captureHotkey: cfg.captureHotkey,
    captureCombo: cfg.captureCombo,
    captureMouse: cfg.captureMouse,
    overlayHotkey: cfg.overlayHotkey,
    overlayCombo: cfg.overlayCombo,
    overlayMouse: cfg.overlayMouse,
    recordHotkey: cfg.recordHotkey,
    audioHotkey: cfg.audioHotkey,
    audioCombo: cfg.audioCombo,
  };
}

async function overlayLocalSettings() {
  if (!clientMode) return;
  try {
    const localCfg = await invokeLocal<Partial<Config>>('client_local_settings');
    if (localCfg) Object.assign(app.config, localCfg);
  } catch { /* sin ajustes locales todavía */ }
}

export function patchConfig(p: Partial<Config>): Promise<boolean> {
  // El cambio se ve al instante; los guardados van en cola y un error solo revierte claves que nadie más haya vuelto a tocar.
  const rev = ++cfgSeq;
  const keys = Object.keys(p) as Array<keyof Config>;
  for (const k of keys) cfgKeyRev[k] = rev;
  Object.assign(app.config, p);
  const run = cfgQueue.then(async (): Promise<boolean> => {
    try {
      if (clientMode) {
        const localPatch: Partial<Config> = {};
        let hasLocal = false;
        let hasHost = false;
        for (const k of keys) {
          if (LOCAL_CFG_SET.has(k)) {
            (localPatch as Record<string, unknown>)[k] = p[k];
            hasLocal = true;
          } else {
            hasHost = true;
          }
        }
        if (hasLocal) {
          const savedLocal = await invokeLocal<Partial<Config>>('client_save_local_settings', { patch: localPatch });
          if (savedLocal) {
            for (const lk of LOCAL_CFG_KEYS) {
              if (lk in savedLocal && (cfgKeyRev[lk] ?? 0) <= rev) {
                (app.config as unknown as Record<string, unknown>)[lk] = (savedLocal as unknown as Record<string, unknown>)[lk];
              }
            }
          }
        }
        if (hasHost) {
          const snap = $state.snapshot(app.config) as Config;
          await backend.saveConfig({ ...snap, ...hostLocalCfg });
        }
      } else {
        await backend.saveConfig($state.snapshot(app.config) as Config);
      }
      return true;
    } catch (e) {
      toast(errMessage('No se pudo guardar la configuración', e), 3600);
      console.error(e);
      try {
        const fresh = await backend.loadConfig();
        if (clientMode) captureHostLocalCfg(fresh);
        const localFresh = clientMode
          ? await invokeLocal<Partial<Config>>('client_local_settings').catch(() => ({} as Partial<Config>))
          : null;
        for (const k of keys) {
          if (cfgKeyRev[k] === rev) {
            if (clientMode && LOCAL_CFG_SET.has(k) && localFresh && k in localFresh) {
              (app.config as unknown as Record<string, unknown>)[k] = (localFresh as unknown as Record<string, unknown>)[k];
            } else {
              (app.config as unknown as Record<string, unknown>)[k] = (fresh as unknown as Record<string, unknown>)[k];
            }
          }
        }
      } catch { /* */ }
      return false;
    }
  });
  cfgQueue = run;
  return run;
}

/* ---------- foco ---------- */
function validKey(view: View, key: string | undefined): string | undefined {
  if (!key) return undefined;
  const n = parseInt(key.replace(/^\D+/, ''), 10);
  if (view === 'home') {
    if (key === 'welcome') return app.config.root || IS_TABLET ? undefined : key;
    if (/^plat\d+$/.test(key)) return app.config.root && n < app.lib.platforms.length ? key : undefined;
    if (/^space\d+$/.test(key)) return app.config.root && n >= 0 && n < SPACE_IDS.length ? key : undefined;
    // En la tablet no existe «Añadir juego» (dock1): solo funciona en el PC.
    if (/^dock\d+$/.test(key)) return app.config.root && n >= 0 && n < DOCK_N && !(IS_TABLET && n === 1) ? key : undefined;
    if (/^rec\d+$/.test(key)) return app.config.root && n < app.recent.length ? key : undefined;
    if (key === 'read') return app.readCard ? key : undefined;
    if (key === 'audio') return app.audioOutputs.length ? key : undefined;
  } else if (view === 'titles') {
    if (key === 'list-empty') return listTab() && !buildBoard().length ? key : undefined;
    // La baldosa «Añadir juego» es la posición `titles.length`.
    if (/^tit\d+$/.test(key)) {
      if (app.titlesTab === 'coll') return undefined;
      if (listTab()) return listHas(n) ? key : undefined;
      return (!IS_TABLET && n === (app.platform?.titles.length ?? 0)) || app.tview.includes(n) ? key : undefined;
    }
    // «Colecciones»: `cl<estantería>.<portada>` y la baldosa final `cnew`.
    if (/^(cl\d+\.\d+|cnew)$/.test(key)) return app.titlesTab === 'coll' && collValid(key) ? key : undefined;
  } else if (view === 'detail') {
    const t = app.platform?.titles[app.t];
    if (!t) return undefined;
    const playing = !!t.gameId && app.playing?.id === t.gameId;
    if (key === 'play') return t.launchable ? key : undefined;
    if (key === 'dach') return key;
    if (key === 'dcopy') return t.launchable && !playing && isClient() && !IS_TABLET && !t.members && ((!installedHere(t) && canCopyHere(t)) || copying.id === t.id) ? key : undefined;
    if (key === 'dsync') return t.launchable && !playing && isClient() && !IS_TABLET && !t.members && installedHere(t) ? key : undefined;
    if (/^ds\d+$/.test(key)) return n < Math.min(DETAIL_SHOTS, t.shots.length) ? key : undefined;
    if (key === 'dall') return t.shots.length ? key : undefined;
    // Los paneles de horas se enfocan si hay partidas o días de consola (Switch); el de la semana sale con lanzador o con consola.
    const timed = !!t.plays?.length || !!t.console?.days?.length;
    if (key === 'dhrs' || (key === 'dwk' && (t.launchable || !!t.console?.days?.length))) return timed ? key : undefined;
  } else if (view === 'shots') {
    if (/^shot\d+$/.test(key)) return n < app.cur.shots.length ? key : undefined;
  } else if (view === 'stats') {
    if (/^(wk|fn|pn)\d+(?:_\d+)?$/.test(key)) {
      // Al volver de la ficha la pantalla aún no está pintada: si no hay ninguna tarjeta de esa pestaña, se da por buena la clave guardada.
      const el = screenEl(), pre = key.slice(0, 2);
      if (!el?.querySelector(`[data-k^="${pre}"]`)) return key;
      return el.querySelector(`[data-k="${key}"]`) ? key : undefined;
    }
    if (key === 'per' && (app.statsTab === 'week' || app.statsTab === 'days' || app.statsTab === 'fin')) return key;
    if (app.statsTab === 'days' && /^dy\d+$/.test(key)) return n < app.heat.total.length && addDays(app.heat.from, n) <= app.now.getTime() ? key : undefined;
  } else if (view === 'evo') {
    if (/^eb\d+$/.test(key)) return n < app.evo.length ? key : undefined;
  } else if (view === 'gstats') {
    if (app.gsScope === 'cat' && /^gs\d+$/.test(key)) return n < app.gsCat.rows.length ? key : undefined;
    if (app.gsScope === 'cat' && /^gc\d+$/.test(key)) return n < GS_CHIPS ? key : undefined;
    if (app.gsScope === 'title' && /^gt\d+$/.test(key)) return n < 8 ? key : undefined;
  } else if (view === 'achievements') {
    if (/^ah\d+$/.test(key)) {
      const el = screenEl();
      if (!el?.querySelector('[data-k^="ah"]')) return key;
      return el.querySelector(`[data-k="${key}"]`) ? key : undefined;
    }
  }
  return undefined;
}
function defaultKey(view: View): string {
  if (view === 'home') {
    if (!app.config.root) return IS_TABLET ? '' : 'welcome';
    if (!app.lib.platforms.length) return 'space0';
    return validKey('home', 'plat' + app.resolvedHp) ?? ('plat' + firstHomePlat(app.lib.platforms));
  }
  if (view === 'titles') {
    if (app.titlesTab === 'coll') return collFirst();
    return listTab() ? (listFirst() === undefined ? 'list-empty' : 'tit' + listFirst()) : 'tit' + atPos(0);
  }
  if (view === 'detail') {
    const t = app.platform?.titles[app.t];
    return t?.launchable ? 'play' : t?.shots.length ? 'ds0' : 'dach';
  }
  if (view === 'shots') return app.cur.shots.length ? 'shot0' : '';
  if (view === 'stats') {
    if (app.statsTab === 'year') return '';
    if (app.statsTab === 'week') return 'wk0';
    if (app.statsTab === 'fin') { const l = finishedYear(app.lib, app.finYear, app.statsCat).last; return l ? `fn${l.pi}_${l.ti}` : ''; }
    return 'dy' + daysDefault();
  }
  if (view === 'evo') return app.evo.length ? 'eb' + (app.evo.length - 1) : '';
  if (view === 'gstats') return app.gsScope === 'cat' ? (app.gsCat.rows.length ? 'gs0' : 'gc0') : 'gt0';
  if (view === 'achievements') {
    const o = app.achOverview;
    const vis = new Set<string>();
    for (const p of app.lib.platforms) for (const t of p.titles) if (!t.hidden) vis.add(t.gameId ?? t.dir);
    const has = o ? (
      app.achHubTab === 'games' ? o.games.some((g) => vis.has(g.gameId))
        : app.achHubTab === 'recent' ? o.recent.some((g) => vis.has(g.gameId))
          : o.rarest.some((g) => vis.has(g.gameId))
    ) : false;
    return has || screenEl()?.querySelector('[data-k="ah0"]') ? 'ah0' : '';
  }
  return '';
}

/** `mouse`: el foco viene del ratón; no se desplaza la cuadrícula para no mover el contenido bajo el cursor. */
export function setFocus(k: string, mouse = false) {
  if (mouse) notePointerOrKeyInput();
  app.focus = k;
  app.fk[app.view] = k;
  if (app.view === 'home') {
    if (k.startsWith('plat')) { app.hp = +k.slice(4); app.homeSpace = null; }
    else if (k.startsWith('space')) { app.homeSpace = SPACE_IDS[+k.slice(5)] ?? null; }
  } else if (app.view === 'achievements') {
    if (!mouse && k.startsWith('ah')) chipReveal(k);
  } else if (app.view === 'titles') {
    if (k.startsWith('tit')) {
      app.t = +k.slice(3);
      // «Mi lista» y «Terminados»: la estantería y la balda se desplazan para que el juego enfocado se vea (con el ratón no, para no mover lo que hay bajo el cursor).
      if (!mouse && listTab()) listReveal();
    } else if (k.startsWith('cl') || k === 'cnew') {
      setCollFocus(k);
    }
  } else if (app.view === 'stats') {
    // La lista se desplaza para que la fila enfocada se vea entera.
    if (/^(wk|fn)\d+(?:_\d+)?$/.test(k) && !mouse) chipReveal(k);
  } else if (app.view === 'gstats') {
    // La clasificación de la categoría se desplaza para que la fila enfocada se vea entera.
    if (mouse || !/^gs\d+$/.test(k)) return;
    const y = +k.slice(2) * GS_ROW_H;
    if (y < app.goff) app.goff = y;
    else if (y + GS_ROW_H > app.goff + GS_VIEW_H) app.goff = y + GS_ROW_H - GS_VIEW_H;
  } else if (app.view === 'shots') {
    const prevS = app.s;
    const i = +k.slice(4);
    app.s = i;
    if (mouse) return;
    const L = curLayout();
    if (L.y[i] === undefined) return;
    // En la vista por días, la cabecera del día también tiene que verse en su primera fila.
    const head = L.days ? L.heads.find((h) => h.first <= i && i < h.first + h.n) : undefined;
    const top = head && L.y[i] === L.y[head.first] ? head.y : L.y[i];
    let g = app.goff;
    if (top - g < 14) g = Math.max(0, top - 18);
    if (L.y[i] + L.h - g > GRID_VIEW_H - 18) g = L.y[i] + L.h - GRID_VIEW_H + 24;
    app.goff = Math.max(0, Math.min(g, Math.max(0, L.total - GRID_VIEW_H)));
  }
}

/* ---------- navegacion espacial (pos/move del mockup) ---------- */
function pos(e: HTMLElement, root: HTMLElement) {
  const eb = e.getBoundingClientRect();
  const rb = root.getBoundingClientRect();
  // Normaliza a coordenadas lógicas del lienzo 1280×720 para que el escalado 1080p/1440p/4K no infle el `translate: 0 -5px` del foco.
  const sc = rb.width > 0 ? rb.width / 1280 : 1;
  return { x: ((eb.left + eb.right) / 2 - rb.left) / sc, y: ((eb.top + eb.bottom) / 2 - rb.top) / sc };
}

/** Estadísticas con chips (Semana, Terminados, Panorama): desplaza la zona para que el chip enfocado se vea; si entra en una sección, se ve también su título. */
function chipReveal(k: string) {
  const el = screenEl()?.querySelector<HTMLElement>(`[data-k="${k}"]`);
  const pane = el?.closest<HTMLElement>('.cpane');
  if (!el || !pane) return;
  const topIn = (e: HTMLElement) => { let t = 0; for (let p: HTMLElement | null = e; p && p !== pane; p = p.offsetParent as HTMLElement | null) t += p.offsetTop; return t; };
  const H = pane.parentElement!.clientHeight, full = pane.scrollHeight, max = Math.max(0, full - H);
  const top = topIn(el), h = el.offsetHeight;
  const sec = el.closest('.cgrid, .cols, .lanes, .ah-shelf')?.previousElementSibling as HTMLElement | null | undefined;
  const head = sec?.classList.contains('sh') && top - topIn(sec) < 260 ? topIn(sec) - 10 : top - 16;
  let y = app.goff;
  if (head < y) y = head;
  if (top + h + 60 > y + H) y = Math.min(head, top + h + 60 - H);
  app.goff = Math.max(0, Math.min(max, y));
}

/** Pulso háptico suave en el mando para feedback físico en la interfaz (topes, favorita, reset). */
export function rumbleUi(duration = 20, weak = 0.15, strong = 0.0) {
  if (!app.config.captureRumble) return;
  try {
    const pads = navigator.getGamepads ? navigator.getGamepads() : [];
    for (const p of pads) {
      if (!p || !p.connected) continue;
      const act = (p as any).vibrationActuator;
      if (act && typeof act.playEffect === 'function') {
        act.playEffect('dual-rumble', {
          startDelay: 0,
          duration,
          weakMagnitude: weak,
          strongMagnitude: strong,
        }).catch(() => {});
      }
    }
  } catch {}
}

/** Posición horizontal normalizada [0, 1] del elemento enfocado respecto al escenario. */
function focusNormX(el?: Element | null): number {
  const target = el ?? screenEl()?.querySelector('.fx.f');
  const stage = document.getElementById('stage');
  if (!target || !stage) return 0.5;
  const tb = target.getBoundingClientRect();
  const sb = stage.getBoundingClientRect();
  if (!sb.width) return 0.5;
  return Math.max(0, Math.min(1, ((tb.left + tb.right) / 2 - sb.left) / sb.width));
}

export function bump(e: Element | null | undefined, dx: number, dy: number) {
  if (!e) return;
  try {
    (e as HTMLElement).animate(
      { translate: ['0 0', `${dx * 8}px ${dy * 8}px`, '0 0'], offset: [0, 0.4, 1] },
      { duration: 180, easing: 'ease-out' },
    );
  } catch {
    /* sin animaciones web */
  }
  sfx.bump(dx);
}

export function move(dx: number, dy: number) {
  if (app.view === 'viewer') {
    if (app.vz.k > 1) { panView(dx, dy); return; }
    if (dx) stepViewer(dx);
    return;
  }
  if (app.view === 'stats' && app.statsTab === 'year') {
    if (dx) yearStep(dx); else bump(screenEl()?.querySelector('.ycard'), 0, dy);
    return;
  }
  // Tira del periodo (Semana, Días y rachas, Terminados): izquierda/derecha cambian de semana o de año.
  if (app.view === 'stats' && app.focus === 'per' && dx) { statsShift(dx); return; }
  const root = screenEl();
  if (!root) return;
  const cur = root.querySelector<HTMLElement>('.fx.f');
  let all = [...root.querySelectorAll<HTMLElement>('.fx')];
  // Terminados › Mes a mes: izquierda/derecha recorren el carril de su categoría sin saltar a otro;
  // arriba/abajo van al carril vecino que tenga portadas (la más cercana en horizontal) antes de salir de la cuadrícula.
  if (cur?.classList.contains('cvf')) {
    const lane = cur.parentElement!.offsetTop, covers = all.filter((e) => e.classList.contains('cvf'));
    if (dx) all = covers.filter((e) => e.parentElement!.offsetTop === lane);
    else {
      const tops = [...new Set(covers.map((e) => e.parentElement!.offsetTop))].filter((t) => (t - lane) * dy > 0).sort((a, b) => (a - b) * dy);
      if (tops.length) all = covers.filter((e) => e.parentElement!.offsetTop === tops[0]);
    }
  }
  if (!cur) {
    if (all[0]) setFocus(all[0].dataset.k!);
    return;
  }
  // Cuadrícula de «Todos» en Títulos: navegación exacta por columnas/filas (evita que la elevación del foco o el salto de página desvíen abajo/arriba a los lados).
  if (app.view === 'titles' && app.config.titlesView === 'grid' && onAllTab() && cur.classList.contains('tcov')) {
    const lastPos = app.tview.length - (IS_TABLET ? 1 : 0);
    if (lastPos >= 0) {
      const curPos = viewPos(app.t);
      if (dy) {
        const cols = titlesGrid().cols;
        const target = curPos + dy * cols;
        if (target >= 0 && target <= lastPos) {
          setFocus('tit' + atPos(target));
          sfx.move(0, dy, focusNormX());
          return;
        }
        if (dy > 0 && Math.floor(curPos / cols) < Math.floor(lastPos / cols)) {
          setFocus('tit' + atPos(lastPos));
          sfx.move(0, dy, focusNormX());
          return;
        }
        bump(cur, 0, dy);
        return;
      }
      if (dx) {
        const np = curPos + dx;
        if (np >= 0 && np <= lastPos) {
          setFocus('tit' + atPos(np));
          sfx.move(dx, 0, focusNormX());
          return;
        }
        bump(cur, dx, 0);
        return;
      }
    }
  }
  const c = pos(cur, root);
  let best: HTMLElement | null = null, bs = 1e9;
  for (const e of all) {
    if (e === cur) continue;
    const p = pos(e, root), vx = p.x - c.x, vy = p.y - c.y;
    const prim = dx ? vx * dx : vy * dy;
    const perp = Math.abs(dx ? vy : vx);
    // Margen > 12 px lógicos para que el `translate: 0 -5px` de `.glass.f` nunca confunda un vecino horizontal con una fila inferior.
    if (prim <= 12) continue;
    if (dy && prim < 24 && perp > prim * 2) continue;
    const s = prim + perp * 2.4;
    if (s < bs) { bs = s; best = e; }
  }
  if (best) { setFocus(best.dataset.k!); sfx.move(dx, dy, focusNormX(best)); return; }
  bump(cur, dx, dy);
}

/* ---------- animaciones ---------- */
export const calm = () => matchMedia('(prefers-reduced-motion: reduce)').matches;

/** «Pulsacion» de la tarjeta al confirmar con A o clic. */
function press(e: Element | null | undefined) {
  if (!e || calm()) return;
  try {
    (e as HTMLElement).animate({ scale: [1, 0.93, 1.02, 1] }, { duration: 130, easing: 'cubic-bezier(.34,1.32,.64,1)' });
  } catch {
    /* sin animaciones web */
  }
}

/** Entrada escalonada de las tarjetas visibles al montar una pantalla (accion de #screen). */
export function intro(root: HTMLElement) {
  if (!app.anim || calm()) return;
  if (motionOn()) { enter(root, app.anim); return; }
  const sr = root.getBoundingClientRect();
  const els = [...root.querySelectorAll<HTMLElement>('.glass.fx')]
    .map((e) => ({ e, r: e.getBoundingClientRect() }))
    .filter(({ r }) => r.bottom > sr.top && r.top < sr.bottom && r.right > sr.left && r.left < sr.right)
    .sort((a, b) => a.r.top - b.r.top || a.r.left - b.r.left);
  els.forEach(({ e }, k) => {
    try {
      e.animate(
        // Sin opacidad: la pantalla ya se funde entera; sumar otro fundido dejaba las tarjetas al 17 % al empezar.
        [{ translate: '0 8px', scale: 0.97 }, { translate: '0 0', scale: 1 }],
        { duration: 300, delay: 20 + Math.min(k, 8) * 18, easing: 'cubic-bezier(.34,1.32,.64,1)', fill: 'backwards' },
      );
    } catch {
      /* sin animaciones web */
    }
  });
}

/** Transicion compartida: el elemento `from` se transforma en el que devuelve `to` tras `update`.
 *  `update` recibe si hay transicion: con ella, la pantalla nueva entra sin animacion propia (anim '') para no
 *  sumar dos fundidos; sin ella, con la suya de siempre. */
function morph(from: HTMLElement | null | undefined, update: (vt: boolean) => void, to: () => HTMLElement | null | undefined) {
  const doc = document as Document & { startViewTransition?: (cb: () => Promise<void>) => { finished: Promise<void> } };
  // En escritorio/TV el motor propio (motion.ts) hace el vuelo compartido FLIP + ondas + abanico sin parpadeo.
  if (motionOn() || !from || !doc.startViewTransition || calm()) { update(false); return; }
  let dest: HTMLElement | null | undefined;
  from.style.viewTransitionName = 'shot';
  const vt = doc.startViewTransition(async () => {
    from.style.viewTransitionName = '';
    update(true);
    await tick();
    dest = to();
    if (dest) dest.style.viewTransitionName = 'shot';
    // En el visor, esperar (poco) a que la imagen a tamano completo este pintada.
    if (app.view === 'viewer') {
      const t0 = performance.now();
      while (!screenEl()?.querySelector('.vframe img') && performance.now() - t0 < 250) await new Promise((r) => setTimeout(r, 16));
    }
  });
  vt.finished.finally(() => {
    from.style.viewTransitionName = '';
    if (dest) dest.style.viewTransitionName = '';
  }).catch(() => {});
}

/* ---------- pantallas ---------- */
let goT = 0;
let lastPlatOrigin = '50% 50%';
function elOrigin(el: Element | null | undefined): string {
  const stage = document.getElementById('stage');
  if (!el || !stage) return '50% 50%';
  const eb = el.getBoundingClientRect();
  const sb = stage.getBoundingClientRect();
  if (!sb.width || !sb.height) return '50% 50%';
  const x = Math.max(0, Math.min(100, (((eb.left + eb.right) / 2 - sb.left) / sb.width) * 100));
  const y = Math.max(0, Math.min(100, (((eb.top + eb.bottom) / 2 - sb.top) / sb.height) * 100));
  return `${x.toFixed(1)}% ${y.toFixed(1)}%`;
}
export function go(v: View, anim: 'fwd' | 'back' | '' = '', origin = '50% 50%') {
  goT = performance.now();
  // Las manchas del fondo se paran mientras dura el cambio de pantalla: menos desenfoques que recalcular.
  if (anim) hold(680);
  captureOrigin(anim);
  app.audioMenu = false;
  app.transOrigin = origin;
  app.view = v;
  app.anim = anim;
  app.animKey++;
  app.goff = 0;
  resetCounts();
  resetZoom();
  app.vbare = v === 'viewer'; app.vinfoMore = false;
  if (v !== 'shots' && v !== 'viewer') { exitSel(); app.collOpen = null; }
  if (v === 'viewer') {
    app.vdir = 0;
    wake();
  } else {
    const k = validKey(v, app.fk[v]) ?? defaultKey(v);
    setFocus(k);
    if ((v === 'achievements' || v === 'stats') && k) {
      const targetKey = app.animKey;
      void tick().then(() => { if (app.animKey === targetKey && app.view === v && app.focus === k) chipReveal(k); });
    }
    if (anim === 'back' && k && !IS_TABLET && !calm()) {
      const targetKey = app.animKey;
      void tick().then(() => requestAnimationFrame(() => {
        if (app.animKey !== targetKey || app.view !== v) return;
        const el = screenEl()?.querySelector<HTMLElement>('.fx.f');
        if (!el || el.classList.contains('hero-hidden')) return;
        el.classList.remove('ret-pulse');
        void el.offsetWidth;
        el.classList.add('ret-pulse');
        setTimeout(() => el.classList.remove('ret-pulse'), 620);
      }));
    }
  }
  if (v === 'shots') backend.prefetch(app.cur.shots.slice(0, 40).map((s) => s.path));
  if (v !== 'viewer') flushRefresh();
}

/* ---------- menus de capturas y de la lista: lista plana de una columna ---------- */
export type MenuGroup = { title: string; items: MenuItem[] };
export function menuLayout(): MenuGroup[][] {
  return [[{ title: '', items: app.menu.items }]];
}

/** Abre la ficha del título i de la plataforma actual. */
export function openTitle(i: number, fromView: typeof app.detailFrom = 'titles') {
  const t = app.platform?.titles[i];
  if (!t) return;
  // La portada enfocada «vuela» hasta su sitio en la ficha (sin vuelo con movimiento reducido).
  const from = screenEl()?.querySelector<HTMLElement>('.fx.f .face, .fx.f .fc');
  morph(from, (vt) => {
    app.detailFrom = fromView;
    app.t = i; app.s = 0; app.albumMode = 'none'; app.sortMode = t.sortMode ?? app.config.shotsOrder;
    delete app.fk.detail;
    go('detail', vt ? '' : 'fwd');
  }, () => screenEl()?.querySelector<HTMLElement>('.dcover .face'));
  backend.prefetch(t.shots.slice(0, DETAIL_SHOTS + 1).map((s) => s.path));
}

/* Paneles apilados: B vuelve al panel que abrió el actual. */
export function pushOverlay(o: typeof app.overlay) {
  const was = app.overlay;
  if (was) app.overlayStack.push(was);
  app.overlay = o;
  if (!was) sfx.modal(true);
}
export function popOverlay() {
  const was = app.overlay;
  app.overlay = app.overlayStack.pop() ?? '';
  if (!app.overlay) {
    if (was) sfx.modal(false);
    flushRefresh();
  }
}
export function closeOverlay() {
  const was = app.overlay;
  app.overlay = '';
  app.overlayStack = [];
  if (was) sfx.modal(false);
  flushRefresh();
}
/** Hay que reescanear en cuanto se cierren los paneles. */
export function markRefresh() { pendingRefresh = true; }

/** Cliente (tablet o PC cliente): vuelve a abrir el stream o cierra el juego del PC principal. */
type CloseResult = 'none' | 'asked' | 'forced' | boolean;
type ResumeHandler = { resume: () => Promise<void>; close: (force: boolean) => Promise<CloseResult>; can?: () => boolean };
let resumeHandler: ResumeHandler | null = null;
export const closePrompt = $state({ force: false });
export function setResumeHandler(h: ResumeHandler | null) { resumeHandler = h; }
/** Cierra el juego en marcha; devuelve `true` si el PC pide forzar el cierre. */
export async function closeRunning(force: boolean): Promise<boolean> {
  if (!resumeHandler) return false;
  const r = await resumeHandler.close(force);
  if (r === 'none') {
    app.playing = null;
    void softRefresh();
    return false;
  }
  return r === true || r === 'asked';
}
export function canResume(gameId?: string | null) {
  return !!resumeHandler && (!resumeHandler.can || resumeHandler.can()) && !!app.playing && (!gameId || app.playing.id === gameId);
}
export async function resumeGame() {
  if (!resumeHandler) return;
  try { await resumeHandler.resume(); } catch (e) { toast(typeof e === 'string' ? e : e instanceof Error ? e.message : 'No se pudo volver a la partida', 3200); }
}
/** Cierre en dos pasos desde un panel con mando (pide forzar si el juego no cerró). */
export async function closeGamePanel(panel: { confirm: boolean }) {
  if (!panel.confirm) {
    closePrompt.force = false;
    confirmTwice(panel);
    return;
  }
  const force = closePrompt.force;
  try {
    const asked = await closeRunning(force);
    if (asked) {
      closePrompt.force = true;
      panel.confirm = false;
      confirmTwice(panel);
      return;
    }
    closePrompt.force = false;
    panel.confirm = false;
    closeOverlay();
    toast(app.playing ? 'Cerrando el juego…' : 'El juego ya se había cerrado');
    blip(1320);
  } catch (e) {
    closePrompt.force = false;
    panel.confirm = false;
    toast(typeof e === 'string' ? e : e instanceof Error ? e.message : 'No se pudo cerrar el juego', 3200);
    blip(220);
  }
}

export async function playTitle(t: Title) {
  if (!t.gameId) return;
  if (app.playing) {
    if (canResume(t.gameId)) { await resumeGame(); return; }
    toast(app.playing.id === t.gameId ? `Ya estás jugando a ${t.name}` : 'Ya hay un juego en marcha', 2200);
    return;
  }
  const finishLaunch = () => {
    if (!app.playing) app.playing = { id: t.gameId!, since: Date.now() };
    onLaunched(t);
    sfx.play();
    toast(backend.isTauri ? `Iniciando ${t.name}…` : `Jugar: ${t.name} (simulado en el navegador)`, 2400);
  };
  try {
    const here = installedHere(t);
    if (here) await launchLocal(t.id); else await backend.launch(t.gameId);
    finishLaunch();
  } catch (e) {
    const raw = e instanceof Error ? e.message : String(e);
    const idx = raw.indexOf('SAVE_CONFLICT:');
    if (idx >= 0) {
      const rest = raw.slice(idx + 'SAVE_CONFLICT:'.length).trim();
      let parsed: Partial<{
        conflictReason: string;
        conflictSide: string;
        newestHostMs: number;
        newestLocalMs: number;
        files: number;
        hostName: string;
        message: string;
      }> | null = null;
      try { parsed = JSON.parse(rest); } catch { parsed = null; }
      const entry = saveSync.games[t.id];
      openConflictModal({
        id: t.id,
        name: t.name,
        fromLaunch: true,
        reason: (parsed?.conflictReason || parsed?.conflictSide || entry?.conflictReason || entry?.conflictSide || 'diverged') as 'local_newer' | 'host_newer' | 'diverged' | '',
        hostMs: parsed?.newestHostMs ?? entry?.hostCreatedMs ?? 0,
        localMs: parsed?.newestLocalMs ?? entry?.dirtySinceMs ?? 0,
        files: parsed?.files ?? 0,
        hostName: parsed?.hostName,
        message: parsed?.message || rest || 'Hay cambios distintos en este PC y en el PC principal.',
        onLaunched: finishLaunch,
      });
      return;
    }
    toastErr('No se pudo iniciar el juego', e, 3600);
  }
}

/** Lanza explícitamente en streaming desde el PC principal aunque el juego esté instalado también en este equipo. */
export async function streamTitle(t: Title) {
  if (!t.gameId) return;
  if (app.playing) {
    if (canResume(t.gameId)) { await resumeGame(); return; }
    toast(app.playing.id === t.gameId ? `Ya estás jugando a ${t.name}` : 'Ya hay un juego en marcha', 2200);
    return;
  }
  try {
    await backend.launch(t.gameId);
    if (!app.playing) app.playing = { id: t.gameId, since: Date.now() };
    onLaunched(t);
    sfx.play();
    toast(`Iniciando ${t.name} en streaming…`, 2400);
  } catch (e) {
    toastErr('No se pudo iniciar el streaming', e, 3600);
  }
}

export async function menuAct(item: MenuItem) {
  if (item === 'audio') { closeOverlay(); void openAudioMenu(); return; }
  if (item === 'play') {
    closeOverlay();
    const t = app.platform?.titles[app.menu.title];
    if (t) void playTitle(t);
    return;
  }
  if (item === 'closegame') {
    void closeGamePanel(app.menu);
    return;
  }
  if (item === 'listopts' || item === 'filter' || item.startsWith('flt:') || item === 'order' || item === 'tsize' || item === 'gstats' || item === 'settings') {
    titlesMenuAct(item);
    return;
  }
  if (item === 'collshots') { closeOverlay(); openCollShots(app.collAt.c); return; }
  if (item === 'colledit') { const sh = app.collShelves[app.collAt.c]; closeOverlay(); if (sh) openCollForm(sh.coll.id); return; }
  if (item === 'pin') { closeOverlay(); togglePin(); return; }
  if (app.menu.kind === 'shots') { await shotMenuAct(item); return; }
  const t = app.platform?.titles[app.menu.title];
  if (!t) { closeOverlay(); return; }
  if (item === 'hide' || item === 'unhide') { await toggleHideTitle(t, item === 'hide'); return; }
  if (item === 'accent') { openAccentPicker(); return; }
  if (item === 'setexe' || item === 'setsteam' || item === 'setdir') { void changeGamePath(t, item); return; }
  if (item === 'status') { openStatusBar(app.menu.title); return; }
  if (item === 'release') { openRelease(app.menu.title); return; }
  if (item === 'addcoll') { const ti = app.menu.title; closeOverlay(); openAddColl(ti); return; }
  if (item === 'sgdb') { void openSgdbPicker(app.p, app.menu.title); return; }
  if (item === 'phrases') { closeOverlay(); void openPhrases(t.gameId, t.name); return; }
  if (item === 'saves' && t.gameId) { void openSaves(t.gameId, t.name); return; }
  if (item === 'addshots') { closeOverlay(); await addShotsTo(t); return; }
  if (item === 'category') {
    // El menú pasa a listar las demás categorías: pulsar A en una mueve el juego (y su carpeta de capturas).
    enterSubmenu(app.config.platforms.filter((p) => p.id !== app.platform?.id).map((p): MenuItem => `cat:${p.id}`), 0);
    blip(1320);
    return;
  }
  if (item.startsWith('cat:')) {
    if (!t.gameId) return;
    const to = item.slice(4);
    const name = app.config.platforms.find((p) => p.id === to)?.name ?? to;
    closeOverlay();
    try {
      await backend.moveGamePlatform(t.gameId, to);
      toast(`«${t.name}» movido a ${name}`);
      leaveGoneGame();
      await softRefresh();
    } catch (e) { toastErr('No se pudo mover el juego', e, 3600); }
    return;
  }
  if (item === 'remove') {
    if (!confirmTwice(app.menu)) return;
    app.overlay = ''; app.overlayStack = [];
    try {
      if (installedHere(t)) {
        await removeLocal(t.id);
        toast(`«${t.name}» quitado de este equipo`);
      } else {
        await backend.removeGame(t.gameId!);
        toast(`«${t.name}» quitado de la lista`);
      }
      leaveGoneGame();
      await softRefresh();
    } catch (e) { toastErr('No se pudo quitar el juego', e, 3200); }
    return;
  }
  closeOverlay();
  if (item === 'reload') {
    backend.bustArt();
    app.artVer++;
    await softRefresh();
    toast('Imágenes recargadas');
  } else if (item === 'folder') {
    try { await backend.openFolder(t.dir); if (!backend.isTauri) toast('Abrir carpeta (simulado en el navegador)'); }
    catch (e) { toastErr('No se pudo abrir la carpeta', e, 3200); }
  }
  blip(1320);
}

/** Cambia el ejecutable, vincula lanzamiento por Steam (desde .exe) o cambia la carpeta de trabajo. */
async function changeGamePath(t: Title, item: 'setexe' | 'setsteam' | 'setdir') {
  closeOverlay();
  try {
    if (item === 'setexe' || item === 'setsteam') {
      const exe = await backend.pickFile('exe');
      if (!exe) return;
      const platform = app.platform?.id ?? 'pc';
      const msg = await backend.setGameLaunch({
        id: t.gameId,
        name: t.name,
        platform,
        folder: t.folder,
        exe,
        viaSteam: item === 'setsteam',
      });
      toast(`«${t.name}» · ${msg}`, 2800);
    } else {
      const dir = await backend.pickFolder('Carpeta de trabajo del juego');
      if (!dir) return;
      await backend.setGamePaths(t.gameId!, undefined, dir);
      toast(`Carpeta de trabajo de «${t.name}» cambiada`);
    }
    await softRefresh();
  } catch (e) { toastErr('No se pudo configurar el lanzamiento del juego', e, 3600); }
}

export const MAGPIE_LABEL: Record<MagpieMode, string> = { off: 'Desactivado', auto: 'Automático', '2x': 'Forzar 2x', '4x': 'Forzar 4x' };
export const MAGPIE_ORDER: MagpieMode[] = ['off', 'auto', '2x', '4x'];

const READER_MODE_ORDER: Array<'auto' | 'overlay' | 'browser'> = ['auto', 'overlay', 'browser'];
const READER_MODE_TOAST: Record<'auto' | 'overlay' | 'browser', string> = {
  auto: 'Lector japonés: Automático (1 monitor overlay · 2 monitores navegador)',
  overlay: 'Lector japonés: Una pantalla (overlay sobre el juego)',
  browser: 'Lector japonés: Doble pantalla (navegador en otro monitor)',
};

/** Alterna el modo del lector japonés (Automático → Una pantalla → Doble pantalla) y lo aplica al vuelo si hay novela abierta. */
export async function cycleReaderMode(dir: -1 | 1 = 1) {
  const cur = (app.config.readerMode || 'auto') as 'auto' | 'overlay' | 'browser';
  const i = Math.max(0, READER_MODE_ORDER.indexOf(cur));
  const next = READER_MODE_ORDER[(i + dir + READER_MODE_ORDER.length) % READER_MODE_ORDER.length];
  await patchConfig({ readerMode: next });
  blip(880);
  toast(READER_MODE_TOAST[next], 2400);
  if (backend.isTauri && app.playing && app.platform?.id === 'jvn') {
    try {
      const { invoke } = await import('./ipc');
      await invoke('reader_overlay_switch_mode', { mode: next });
    } catch { /* sin sesión activa de lectura */ }
  }
}

/** Fija el modo de Magpie (Desactivado, Automático, 2x o 4x). Con el motor integrado se aplica al vuelo si el juego está abierto. */
export async function setMagpie(t: Title, next: MagpieMode) {
  try {
    await backend.setMagpieMode(t.gameId!, next);
    t.magpieMode = next;
    app.magpieTick++;
    if (next !== 'off' && fgGame.gameId === t.gameId) void loadGameFg(t.gameId, true);
    blip(1320);
    if (next !== 'off' && !t.magpieSummary) {
      toast(
        app.config.magpieBackend === 'external'
          ? 'Al lanzarlo se mide la ventana y Magpie se configura solo (pedirá permiso una vez)'
          : 'Al lanzarlo se mide la ventana y VisorMagpie escala el juego al vuelo',
        3600,
      );
    }
  } catch (e) { toastErr('No se pudo cambiar el modo de Magpie', e, 3200); }
}

function menuCmd(c: string) {
  const n = app.menu.items.length;
  const lay = menuLayout();
  if ((c === 'left' || c === 'right') && lay.length > 1) {
    // Salta a la otra columna, a la fila de la misma posicion (o a la ultima si es mas corta).
    const n0 = lay[0].reduce((s, g) => s + g.items.length, 0);
    const r = app.menu.row;
    const to = c === 'left' ? (r >= n0 ? Math.min(n0 - 1, r - n0) : r) : (r < n0 ? Math.min(n - 1, n0 + r) : r);
    if (to !== r) { app.menu.row = to; app.menu.confirm = false; blip(880); }
    return;
  }
  if (c === 'up') { app.menu.row = Math.max(0, app.menu.row - 1); app.menu.confirm = false; sfx.move(0, -1, 0.5); }
  else if (c === 'down') { app.menu.row = Math.min(n - 1, app.menu.row + 1); app.menu.confirm = false; sfx.move(0, 1, 0.5); }
  else if (c === 'a') void menuAct(app.menu.items[app.menu.row]);
  else if (c === 'b' && app.menu.back?.length) {
    const prev = app.menu.back.pop()!;
    app.menu.items = prev.items; app.menu.row = prev.row; app.menu.confirm = false;
    sfx.back();
    blip(880);
  }
  else if (c === 'b' || c === 'menu') closeOverlay();
}

/** Cambia el menú abierto por un submenú; B vuelve al anterior en la misma fila. */
function enterSubmenu(items: MenuItem[], row: number) {
  // Asignar y luego leer: el array asignado se convierte en proxy y el original se perdería.
  if (!app.menu.back) app.menu.back = [];
  app.menu.back.push({ items: app.menu.items, row: app.menu.row });
  app.menu.items = items;
  app.menu.row = row;
  app.menu.confirm = false;
}

/** Confirma la tarjeta: se «hunde» y la accion se lanza cuando la pulsacion ya se ha visto. */
let pressing = false;
export function activate(act: string | undefined) {
  if (!act || pressing) return;
  const el = screenEl()?.querySelector<HTMLElement>(`[data-act="${act}"]`);
  press(el);
  if (app.selMode || calm()) { runAct(act, el); return; }
  pressing = true;
  const key = app.animKey, ov = app.overlay, osk = app.osk.open, aud = app.audioMenu, tab = app.titlesTab;
  setTimeout(() => {
    pressing = false;
    if (app.animKey === key && app.overlay === ov && app.osk.open === osk && app.audioMenu === aud && app.titlesTab === tab) {
      runAct(act, el);
    }
  }, 60);
}

function runAct(act: string, el: HTMLElement | null | undefined) {
  const [a, b, c] = act.split(':');
  if (a === 'plat') {
    lastPlatOrigin = elOrigin(el);
    app.p = +b; app.hp = +b; app.homeSpace = null; app.t = 0; app.fk.titles = 'tit0'; app.titleFilter = 'all'; app.catalogSearch = ''; app.titlesTab = 'list'; resetList(); resetColl();
    go('titles', 'fwd', lastPlatOrigin);
  } else if (a === 'space') {
    if (b === 'album') openAlbum('all');
    else if (b === 'stats') openStats();
    else if (b === 'logros') openAchievementsHub();
    else return;
  } else if (a === 'ahgame') {
    const pi = +b, ti = +c;
    const t = app.lib.platforms[pi]?.titles[ti];
    if (t) {
      app.p = pi; app.t = ti;
      openAchievementsModal(t.gameId ?? t.dir, t.name, t.cover ?? t.shots[0]?.path);
    }
  } else if (a === 'tit') {
    if (+b >= (app.platform?.titles.length ?? 0)) openAdd(app.platform?.id);
    else openTitle(+b);
  } else if (a === 'cgame') {
    // Portada de una colección (o el hueco de una colección sin juegos, que abre su edición).
    const sh = app.collShelves[+b];
    const ti = sh?.items[+c];
    if (ti !== undefined) openTitle(ti); else if (sh) openCollForm(sh.coll.id);
  } else if (a === 'cnew') {
    openCollForm();
  } else if (a === 'achievements') {
    const t = app.platform?.titles[app.t];
    if (t) openAchievementsModal(t.gameId ?? t.dir, t.name, t.cover ?? t.shots[0]?.path);
  } else if (a === 'play') {
    const t = app.platform?.titles[app.t];
    if (t) void playTitle(t);
    return;
  } else if (a === 'dreader') {
    void cycleReaderMode(1);
    return;
  } else if (a === 'dcopy') {
    const t = app.platform?.titles[app.t];
    if (t?.id) void openCopyModal(t.id, t.name);
    return;
  } else if (a === 'dsync') {
    const t = app.platform?.titles[app.t];
    if (t?.id) void syncGameSave(t.id, t.name);
    return;
  } else if (a === 'dshot') {
    // La fila de la ficha es siempre «más recientes primero»; el visor sigue el orden de la lista.
    const ds = app.platform?.titles[app.t]?.shots[+b];
    app.s = Math.max(0, ds ? app.cur.shots.findIndex((s) => s.path === ds.path) : +b); app.viewerFrom = 'detail';
    morph(el, (vt) => go('viewer', vt ? '' : 'fwd'), () => screenEl()?.querySelector('.vframe'));
  } else if (a === 'dall') {
    app.s = 0; app.fk.shots = 'shot0';
    go('shots', 'fwd');
  } else if (a === 'shot') {
    const sh = app.cur.shots[+b];
    if (!sh) return;
    app.s = +b;
    if (app.selMode) { toggleSel(sh.path); return; }
    app.viewerFrom = 'shots';
    morph(el, (vt) => go('viewer', vt ? '' : 'fwd'), () => screenEl()?.querySelector('.vframe'));
  } else if (a === 'welcome') {
    void openLibrary();
  } else if (a === 'audio') {
    void openAudioMenu();
    return;
  } else if (a === 'dock') {
    dock(+b);
  } else if (a === 'rec') {
    openRecent(+b);
  } else if (a === 'read') {
    openStreak(app.homeGoal || undefined);
  } else if (a === 'sr') {
    // Juego de Mi actividad: su nivel Juego (B vuelve a Mi actividad).
    openGameLevel(+b, +c, 'stats');
  } else if (a === 'gs') {
    // Juego de la clasificación del nivel Categoría: su nivel Juego (B vuelve a la clasificación).
    openGameLevel(+b, +c, 'cat');
  } else if (a === 'gc') {
    // Categoría de Mi actividad: su nivel Categoría (B vuelve a Mi actividad).
    app.p = +b;
    openGameStats('cat', 'stats');
  } else if (a === 'list-catalog') {
    setTitlesTab('all');
  } else if (a === 'status') {
    openStatusBar(app.t);
  } else if (a === 'release') {
    openRelease(app.t);
  } else if (a === 'options') {
    openGameSettings();
  } else if (a === 'phrases') {
    const t = app.platform?.titles[app.t];
    if (t?.gameId) void openPhrases(t.gameId, t.name);
  } else if (a === 'evo') {
    delete app.fk.evo;
    go('evo', 'fwd');
  } else if (a === 'cd' || a === 'dy' || a === 'evo-bar') {
    return;
  }
  sfx.confirm(focusNormX(el));
}

/** «Seguir jugando»: abre la ficha del juego en su plataforma (B vuelve a Inicio). */
function openRecent(i: number) {
  const r = app.recent[i];
  if (!r) return;
  app.p = r.pi;
  app.fk.home = 'rec' + i;
  openTitle(r.ti, 'home');
}

function dock(i: number) {
  if (i === 0) openSearch();
  else if (i === 1) openAdd();
  else if (i === 2) openReleases();
  else if (i === 3) openWishlist();
}

export function openReleases() {
  app.fk.home = 'dock2';
  void ensureReleasesLoaded().then(() => {
    if (relState.items.length) void refreshReleases(false);
  });
  go('releases', 'fwd');
}

export function openWishlist() {
  app.fk.home = 'dock3';
  relState.wishGrabbingId = null;
  void ensureReleasesLoaded().then(() => {
    ensureWishSelection();
    void reconcileWishlistWithLibrary();
    if (relState.items.length) void refreshReleases(false);
  });
  go('wishlist', 'fwd');
}

/* ---------- racha de lectura ---------- */
const goalOf = (k: GoalKey) => goalMin(app.config, k);
const goalKeys = () => app.goalKeys;
/** Anillo (categoría con meta activa) de un juego, si es de una. */
function goalKeyOf(gameId: string): GoalKey | undefined {
  return app.goalKeys.find((k) => app.lib.platforms.some((p) => p.id === k && p.titles.some((t) => t.gameId === gameId)));
}

/** Pantalla «Racha de lectura» (B vuelve a la pantalla desde la que se abrió). */
/** Tarjeta de Inicio desde la que se abrió la racha: al volver se enfoca otra vez. */
let streakHomeFocus = 'read';
export function openStreak(k?: GoalKey) {
  const keys = goalKeys();
  if (!keys.length) return;
  app.streakKey = k && keys.includes(k) ? k : keys.includes(app.streakKey) ? app.streakKey : keys[0];
  app.streakFrom = app.view === 'streak' || app.view === 'viewer' ? 'home' : app.view;
  if (app.view === 'home' && app.focus === 'read') streakHomeFocus = app.focus;
  go('streak', 'fwd');
}
/** Salta a la pestaña de una meta (clic). */
export function pickStreak(k: GoalKey) {
  if (!goalKeys().includes(k) || k === app.streakKey) return;
  app.streakKey = k;
  blip(700);
}
/** Cambia la meta de la ficha de Inicio. */
function setHomeGoal(k: GoalKey) {
  if (!app.goalKeys.includes(k) || k === app.homeGoal) return;
  app.homeGoal = k;
  blip(700);
}
/** LB/RB en Inicio sobre la ficha: la meta siguiente/anterior, con vuelta. */
function stepReadFace(d: number) {
  const ord = app.homeGoalOrder;
  const keys = ord.length === app.goalKeys.length ? ord : app.goalKeys;
  if (keys.length < 2) { bump(screenEl()?.querySelector('.fx.f'), d, 0); return; }
  const i = Math.max(0, keys.indexOf(app.homeGoal || keys[0]));
  setHomeGoal(keys[(i + (d < 0 ? -1 : 1) + keys.length) % keys.length]);
}
/** LB/RB en la racha: el otro anillo. */
function streakSwitch(d: number) {
  const keys = goalKeys();
  const cur = keys.includes(app.streakKey) ? app.streakKey : keys[0];
  const i = (cur ? keys.indexOf(cur) : -1) + d;
  if (i < 0 || i >= keys.length) { bump(screenEl()?.querySelector('.smap'), d, 0); return; }
  app.perDir = d >= 0 ? 1 : -1;
  app.perKey++;
  app.streakKey = keys[i];
  sfx.tab(d);
}

/** Datos que el menú sobre el juego no puede sacar por sí mismo: se quedan en el núcleo para toda la partida. Solo
 *  títulos de la categoría del juego (la racha nunca mezcla categorías). */
function pushQuickmenuContext(gameId: string) {
  const plat = app.lib.platforms.find((p) => p.titles.some((t) => t.gameId === gameId));
  const t = plat?.titles.find((x) => x.gameId === gameId);
  if (!plat || !t) return;
  const key = goalKeyOf(gameId) ?? null;
  backend.quickmenuSetContext({
    gameId,
    key,
    titles: key ? plat.titles.map((x) => ({ gameId: x.gameId, name: x.name, plays: x.plays ?? [] })) : [],
    title: { playSeconds: t.playSeconds, sessions: t.sessions, week: t.week, plays: t.plays ?? [] },
    shots: [...t.shots].sort((a, b) => b.mtime - a.mtime).slice(0, 24).map((s) => ({ path: s.path, at: s.mtime })),
  }).catch((e) => console.error(e));
}

/** Al empezar un juego con meta: pide al núcleo un aviso sobre el juego para cuando se llegue a la meta de hoy o, si ya
 *  está cumplida, para cuando lo leído de más salde todos los días libres abiertos. */
function scheduleGoalNotice(gameId: string) {
  const k = goalKeyOf(gameId);
  if (!k) return;
  const now = Date.now(), goal = goalOf(k), hist = goalHistOf(app.config, k);
  const t = goalTrack(k, goal, app.lib.platforms, null, now, undefined, hist);
  if (t.done) {
    // Meta de hoy ya cumplida y días libres por recuperar: lo de más de esta partida paga la deuda. Solo cuentan las
    // partidas de 10 min o más, así que no antes de esos 10 min; el núcleo admite un único aviso por partida.
    if (t.owe <= 0) return;
    const at = now + Math.max(t.owe, EXTRA_MIN_PLAY) * 60000 + 15000;
    if (localDay(at) !== localDay(now)) return;
    backend.goalNotice(gameId, at, 'Día libre recuperado', t.streak, k, 'Tu racha sigue a salvo').catch((e) => console.error(e));
    return;
  }
  // Con la partida que empieza ya contada: si la anterior de este juego terminó hace menos de 2 min, se unen y el
  // hueco cuenta (como en el anillo); la meta se da por cumplida al llegar a `goal - 0,5` min (minutos redondeados).
  const t2 = goalTrack(k, t.goal, app.lib.platforms, { id: gameId, since: now }, now, undefined, hist);
  // Unos segundos de margen: el núcleo empieza a contar cuando ve el proceso del juego.
  const at = now + goalMinLeft(t2.today, t.goal) * 60000 + 15000;
  if (localDay(at) !== localDay(now)) return;
  const n = t.streak + 1;
  const text = n > 1 ? 'Meta cumplida' : GOAL_TXT[groupOf(k)].notice1;
  const sub = t.owe > 0 ? `Lo que leas de más paga el día libre · faltan ${t.owe} min` : '';
  backend.goalNotice(gameId, at, text, n, k, sub).catch((e) => console.error(e));
}

/** Clasificación del nivel Categoría: alto de una fila y de la zona visible (la lista se desplaza con el foco). */
export const GS_ROW_H = 56;
export const GS_VIEW_H = 392;
/** Chips enfocables del nivel Categoría (seis cifras y las horas del día). */
const GS_CHIPS = 7;
/** Categoría de la que se partió al abrir el nivel Categoría desde la lista (B la restaura). */
let gsP0 = 0;

let gsDbSeq = 0;

function loadGsDb() {
  const seq = ++gsDbSeq;
  app.gsDb = null;
  const id = app.platform?.titles[app.t]?.gameId;
  // Lanzamientos, primer inicio y tiempo interactivo viven en la base: se piden al abrir.
  if (id) backend.gameStats(id).then((d) => { if (seq === gsDbSeq && app.view === 'gstats' && app.gsScope === 'title') app.gsDb = d; }).catch((e) => console.error(e));
}

/** Estadísticas de juego: nivel Juego de un título (Y en Evolución) o nivel Categoría de la categoría abierta
 *  (Start en la lista, o A sobre una categoría de Mi actividad: `from = 'stats'`). */
function openGameStats(scope: 'title' | 'cat', from?: 'stats') {
  app.gsScope = scope;
  app.gsFrom = scope === 'title' ? 'evo' : (from ?? 'titles');
  app.gsPage = 'sum';
  app.gsScale = 'month';
  if (scope === 'cat') { app.gsCatFrom = from ?? 'titles'; app.gsPer = 'all'; gsP0 = app.p; }
  else loadGsDb();
  delete app.fk.gstats;
  go('gstats', 'fwd');
}

/** Nivel Juego de un título de la categoría `pi`: desde Mi actividad o desde la clasificación del nivel Categoría. */
function openGameLevel(pi: number, ti: number, from: 'stats' | 'cat') {
  app.p = pi; app.t = ti;
  app.gsScope = 'title';
  app.gsFrom = from;
  app.gsPage = 'sum';
  app.gsScale = 'month';
  loadGsDb();
  delete app.fk.gstats;
  go('gstats', 'fwd');
}

/** B en el nivel Juego abierto desde la clasificación: vuelve a su fila del nivel Categoría. */
function backToCat() {
  app.gsScope = 'cat';
  app.gsFrom = app.gsCatFrom;
  const i = app.gsCat.rows.findIndex((r) => r.ti === app.t);
  app.fk.gstats = i >= 0 ? 'gs' + i : 'gc0';
  go('gstats', 'back');
}

export function openStats(from: 'home' | 'streak' = 'home') {
  app.statsFrom = from;
  if (from === 'home') { app.fk.home = 'space1'; app.homeSpace = 'stats'; }
  app.yearFrom = 'stats';
  app.weekOff = 0;
  app.yearSel = null; app.yearCard = 0;
  app.daysYear = app.now.getFullYear(); app.statsCat = -1;
  // «Tu año» se abre con Y desde Mi actividad: al volver a entrar se empieza en la pestaña de antes.
  if (app.statsTab === 'year') app.statsTab = app.statsPrev;
  delete app.fk.stats;
  go('stats', 'fwd');
}

/** Desde la pantalla de racha (Y): abre Estadísticas en la pestaña Rachas con la misma meta. */
function openStreakStats() {
  app.statsTab = 'days';
  openStats('streak');
  blip(700);
}

export const YEAR_CARDS = 8;
/** Resumen anual: tarjeta anterior/siguiente (izquierda/derecha, A avanza). */
function yearStep(d: number) {
  const n = app.yearCard + d;
  if (n < 0 || n >= YEAR_CARDS) { bump(screenEl()?.querySelector('.ycard'), d, 0); return; }
  app.yearDir = d > 0 ? 1 : -1;
  app.yearCard = n;
  blip(880);
}
/** LT/RT en el resumen anual: año anterior/siguiente (solo años con partidas). */
function yearShift(d: number) {
  const i = app.years.indexOf(app.yearNow) + d;
  if (i < 0 || i >= app.years.length) { bump(screenEl()?.querySelector('.ycard'), d, 0); return; }
  app.perDir = d >= 0 ? 1 : -1;
  app.perKey++;
  app.yearSel = app.years[i];
  app.yearCard = 0; app.yearDir = d > 0 ? 1 : -1;
  sfx.tab(d);
}

/** Pestañas de Mi actividad (LT/RT). «Tu año jugando» va aparte, con Y. */
export const STATS_TABS = ['week', 'days', 'fin'] as const;

/** LT/RT: pestaña anterior/siguiente de Mi actividad (sin dar la vuelta). */
function cycleStatsTab(d: number) {
  const tabs: readonly string[] = STATS_TABS;
  const i = tabs.indexOf(app.statsTab === 'year' ? app.statsPrev : app.statsTab) + d;
  if (i < 0 || i >= tabs.length) { bump(screenEl()?.querySelector('.sx .vsw .gem'), d, 0); return; }
  setStatsTab(STATS_TABS[i], d);
}

/** Y: abre o cierra «Tu año jugando» y vuelve a la pestaña de antes. */
function toggleStatsTab() {
  if (app.statsTab === 'year') { closeYear(); return; }
  if (app.statsTab === 'week' || app.statsTab === 'days' || app.statsTab === 'fin') app.statsPrev = app.statsTab;
  app.yearFrom = 'stats';
  setStatsTab('year');
}

/** Cierra «Tu año jugando» (Y o B): vuelve a la pestaña de Mi actividad o al nivel Categoría/Juego desde el que se abrió. */
function closeYear() {
  if (app.yearFrom === 'gstats') {
    app.yearFrom = 'stats';
    app.statsTab = app.statsPrev;
    go('gstats', 'back');
    blip(520);
    return;
  }
  setStatsTab(app.statsPrev);
}
/** Y en los niveles Categoría y Juego: abre «Tu año jugando» (Y o B vuelven al nivel). */
function openGsYear() {
  app.yearFrom = 'gstats';
  app.statsTab = 'year';
  app.yearCard = 0; app.yearSel = null;
  delete app.fk.stats;
  go('stats', 'fwd');
  blip(700);
}

/** Pestaña de estadísticas con destino fijo (órdenes «stab:…»). */
export function setStatsTab(t: typeof app.statsTab, dir?: number) {
  if (app.statsTab === t) return;
  const tabs: readonly string[] = STATS_TABS;
  const i0 = tabs.indexOf(app.statsTab === 'year' ? app.statsPrev : app.statsTab);
  const i1 = tabs.indexOf(t);
  const d: 1 | -1 = dir !== undefined ? (dir >= 0 ? 1 : -1) : (i1 >= 0 && i0 >= 0 && i1 < i0 ? -1 : 1);
  app.tabDir = d;
  app.tabKey++;
  app.statsTab = t;
  if (t === 'year') { app.yearCard = 0; app.yearSel = null; }
  app.goff = 0;
  delete app.fk.stats;
  setFocus(defaultKey('stats'));
  sfx.tab(d);
}

/** LB/RB: en el nivel Categoría, otro periodo; en el nivel Juego, otra escala de «Cómo lo has jugado». */
function gsShift(d: number) {
  if (app.gsScope === 'cat') {
    const pers = catPerList(app.lib, app.p), i = pers.indexOf(app.gsPer) + d;
    if (i < 0 || i >= pers.length) { bump(screenEl()?.querySelector('.fx.f'), d, 0); return; }
    app.gsPer = pers[i];
    blip(700);
    return;
  }
  const ks = SERIES_KINDS.map(([k]) => k), i = ks.indexOf(app.gsScale) + d;
  if (i < 0 || i >= ks.length) { bump(screenEl()?.querySelector('.fx.f'), d, 0); return; }
  app.gsScale = ks[i];
  blip(700);
}
/** LT/RT en el nivel Categoría: otra categoría con partidas (sin dar la vuelta: la clasificación nunca mezcla categorías). */
function gsCat(d: number) {
  const ps = app.statsPlats, i = ps.indexOf(app.p) + d;
  if (app.gsScope !== 'cat' || i < 0 || i >= ps.length || ps.indexOf(app.p) < 0) { bump(screenEl()?.querySelector('.fx.f'), d, 0); return; }
  gsGoCat(ps[i]);
}
/** Cambia la categoría del nivel Categoría (LT/RT o clic en su píldora); el periodo se conserva si esa categoría lo tiene. */
function gsGoCat(pi: number) {
  if (app.gsScope !== 'cat' || pi === app.p || !app.statsPlats.includes(pi)) return;
  app.p = pi; app.t = 0; app.goff = 0;
  if (!catPerList(app.lib, pi).includes(app.gsPer)) app.gsPer = 'all';
  setFocus(defaultKey('gstats'));
  blip(700);
}
/** View: en el nivel Categoría cambia la métrica de la clasificación; en el nivel Juego alterna Resumen y Periféricos. */
function gsView() {
  if (app.gsScope === 'title') { app.gsPage = app.gsPage === 'sum' ? 'io' : 'sum'; setFocus('gt0'); blip(700); return; }
  const i = (GMETRICS.findIndex(([k]) => k === app.gsMetric) + 1) % GMETRICS.length;
  app.gsMetric = GMETRICS[i][0];
  app.goff = 0;
  setFocus(defaultKey('gstats'));
  blip(700);
}

/** Clic en una métrica de la clasificación de categoría. */
function setGsMetric(k: string) {
  if (app.gsScope !== 'cat' || app.gsMetric === k || !GMETRICS.some(([m]) => m === k)) return;
  app.gsMetric = k as typeof app.gsMetric;
  setFocus(defaultKey('gstats'));
  blip(700);
}
/** Clic en «Resumen» / «Periféricos» de las estadísticas de un juego. */
function setGsPage(p: string) {
  if (app.gsScope !== 'title' || app.gsPage === p || (p !== 'sum' && p !== 'io')) return;
  app.gsPage = p;
  setFocus('gt0');
  blip(700);
}
/** Clic en la escala de la evolución (días / semanas / años). */
function setEvoKind(k: string) {
  if (app.evoKind === k || !EVO_KINDS.some(([m]) => m === k)) return;
  app.evoKind = k as typeof app.evoKind;
  setFocus(defaultKey('evo'));
  blip(700);
}
/** Clic en un juego de la colección (-1 = todos) para filtrar sus capturas. */
function setSaga(f: number) {
  const m = app.collTitle?.members?.length ?? 0;
  if (!app.collTitle || app.isAlbum || app.sagaFilter === f || f < -1 || f >= m) return;
  app.sagaFilter = f; app.sel.clear(); app.s = 0; app.goff = 0;
  setFocus(app.cur.shots.length ? 'shot0' : '');
  blip(700);
}
/** Clic en un punto del resumen anual: salta a esa tarjeta. */
function setYearCard(i: number) {
  if (!(i >= 0 && i < YEAR_CARDS) || i === app.yearCard) return;
  app.yearDir = i > app.yearCard ? 1 : -1;
  app.yearCard = i;
  blip(880);
}
/** Clic en «Inicio» de la cabecera: vuelve al menú principal desde cualquier pantalla. */
function goHome() {
  if (app.view === 'home' || app.overlay || app.osk.open || app.audioMenu) return;
  const fromTitles = app.view === 'titles';
  if (fromTitles) { app.fk.home = 'plat' + app.p; app.homeSpace = null; }
  if (app.view === 'shots' && app.isAlbum) { app.fk.home = 'space0'; app.homeSpace = 'album'; }
  if (app.view === 'stats') { app.fk.home = 'space1'; app.homeSpace = 'stats'; }
  if (app.view === 'achievements') { app.fk.home = 'space2'; app.homeSpace = 'logros'; }
  if (app.view === 'releases') { app.fk.home = 'dock2'; }
  if (app.view === 'wishlist') { app.fk.home = 'dock3'; }
  if (app.selMode) exitSel();
  app.albumMode = 'none'; app.collOpen = null;
  go('home', 'back', fromTitles ? lastPlatOrigin : '50% 50%');
  sfx.back();
}

/* Días y rachas: años con partidas (y el actual), último día elegible y día enfocado al entrar. */
function daysYears(): number[] {
  const ys = new Set(app.years); ys.add(app.now.getFullYear());
  return [...ys].sort((a, b) => a - b);
}
function daysLast(): number {
  const h = app.heat, n = h.total.length;
  const t = Math.round((new Date(app.now).setHours(0, 0, 0, 0) - h.from) / 864e5);
  return Math.max(0, Math.min(n - 1, t));
}
function daysDefault(): number {
  const h = app.heat, last = daysLast();
  if (h.year === app.now.getFullYear()) return last;
  const arr = app.statsCat >= 0 ? h.by.get(app.statsCat) : h.total;
  for (let i = last; arr && i >= 0; i--) if (arr[i] > 0) return i;
  return last;
}
/** Categorías de Mi actividad en el orden del riel: Todas (-1) y luego las de la biblioteca (Switch, PC, novelas… y el resto). */
export function statsCats(): number[] {
  const ps = app.lib.platforms;
  return [-1, ...ps.map((_, i) => i).sort((a, b) => catRank(ps[a].id) - catRank(ps[b].id) || a - b)];
}
/** Pone la categoría de Mi actividad (la comparten Semana, Días y rachas y Terminados). */
function setStatsCat(v: number) {
  if (v === app.statsCat) return;
  app.statsCat = v;
  const k = app.focus;
  if (k !== 'per' && !(app.statsTab === 'days' && k.startsWith('dy'))) setFocus(defaultKey('stats'));
}
/** LB/RB en Semana, Días y rachas y Terminados: categoría anterior/siguiente. */
function cycleStatsCat(d: number) {
  const cats = statsCats(), i = cats.indexOf(app.statsCat) + d;
  if (i < 0 || i >= cats.length) { bump(screenEl()?.querySelector('.fx.f'), d, 0); return; }
  setStatsCat(cats[i]);
  sfx.page(d);
}

/** LB/RB: en Mi actividad, la categoría; en la evolución, la escala. */
function statsKind(d: number) {
  if (app.view === 'stats' && app.statsTab === 'year') { yearShift(d); return; }
  if (app.view === 'stats' && (app.statsTab === 'week' || app.statsTab === 'days' || app.statsTab === 'fin')) { cycleStatsCat(d); return; }
  if (app.view === 'evo') {
    const i = EVO_KINDS.findIndex(([k]) => k === app.evoKind) + d;
    if (i < 0 || i >= EVO_KINDS.length) { bump(screenEl()?.querySelector('.fx.f'), d, 0); return; }
    app.perDir = d >= 0 ? 1 : -1;
    app.perKey++;
    app.evoKind = EVO_KINDS[i][0];
    setFocus(defaultKey('evo'));
  } else { statsShift(d); return; }
  sfx.page(d);
}
/** Periodo anterior/siguiente de la pestaña de Mi actividad. */
function statsShift(d: number) {
  if (app.view === 'stats' && app.statsTab === 'year') { yearShift(d); return; }
  if (app.view === 'evo') { bump(screenEl()?.querySelector('.fx.f'), d, 0); return; }
  if (app.statsTab === 'week') {
    const cur = new Date(app.now); cur.setHours(0, 0, 0, 0);
    cur.setDate(cur.getDate() - ((cur.getDay() + 6) % 7) + 7 * app.weekOff);
    const ok = d < 0 ? app.firstActivity > 0 && cur.getTime() > app.firstActivity : app.weekOff < 0;
    if (!ok) { bump(screenEl()?.querySelector('.fx.f'), d, 0); return; }
    app.perDir = d >= 0 ? 1 : -1; app.perKey++;
    app.weekOff += d; setFocus(app.focus === 'per' ? 'per' : defaultKey('stats')); sfx.page(d); return;
  }
  if (app.statsTab === 'fin') {
    const ys = app.finYearsNav, i = ys.indexOf(app.finYear) + d;
    if (i < 0 || i >= ys.length) { bump(screenEl()?.querySelector('.fx.f'), d, 0); return; }
    app.perDir = d >= 0 ? 1 : -1; app.perKey++;
    app.finYear = ys[i]; setFocus(app.focus === 'per' ? 'per' : defaultKey('stats')); sfx.page(d); return;
  }
  if (app.statsTab === 'days') {
    const ys = daysYears(), i = ys.indexOf(app.daysYear) + d;
    if (i < 0 || i >= ys.length) { bump(screenEl()?.querySelector('.fx.f'), d, 0); return; }
    const k = app.focus.startsWith('dy') ? +app.focus.slice(2) : -1;
    app.perDir = d >= 0 ? 1 : -1; app.perKey++;
    app.daysYear = ys[i];
    if (app.focus !== 'per') setFocus('dy' + (k >= 0 ? Math.min(k, daysLast()) : daysDefault()));
    sfx.page(d); return;
  }
}

function collectAlbumShots(): Shot[] {
  const all = new Map<string, Shot>();
  for (const p of app.lib.platforms) {
    for (const t of p.titles) {
      if (t.hidden) continue;
      for (const s of t.shots) {
        if (!all.has(s.path)) all.set(s.path, { ...s, game: t.name, gid: t.id, platId: p.id });
      }
    }
  }
  return [...all.values()].sort((a, b) => b.date - a.date);
}

function albumFilters(): string[] {
  const plats = orderedPlatforms(app.lib.platforms)
    .filter(({ p }) => p.titles.some((t) => !t.hidden && t.shots.length > 0))
    .map(({ p }) => p.id);
  return ['all', 'favs', ...plats];
}

export function openAlbum(mode: 'all' | 'favs' | string = 'all') {
  const list = collectAlbumShots();
  if (!list.length) {
    toast('Aún no hay capturas en la biblioteca');
    return;
  }
  app.albumSnap = list;
  app.collOpen = null;
  app.albumMode = mode;
  app.sortMode = app.config.shotsOrder;
  app.s = 0;
  app.goff = 0;
  app.fk.shots = 'shot0';
  app.fk.home = 'space0';
  app.homeSpace = 'album';
  go('shots', 'fwd');
}

function setAlbumFilter(mode: string) {
  if (!app.isAlbum || app.albumMode === mode) return;
  app.albumMode = mode;
  app.sel.clear();
  app.s = 0;
  app.goff = 0;
  setFocus(app.cur.shots.length ? 'shot0' : '');
  blip(700);
}

export function openFavs() {
  openAlbum('favs');
}

let achOvSeq = 0;
let achOvRarityHook = false;
export async function refreshAchievementsOverview() {
  // El resumen pide en segundo plano la rareza que falta; al llegar se relee si la vitrina sigue abierta.
  if (!achOvRarityHook) {
    achOvRarityHook = true;
    onRarityUpdated(() => {
      if (app.view === 'achievements' || app.view === 'home') void refreshAchievementsOverview();
    });
  }
  const seq = ++achOvSeq;
  app.achOverviewLoading = true;
  try {
    const res = await backend.achievementsOverview();
    if (seq !== achOvSeq) return;
    app.achOverview = res;
    if (app.view === 'achievements') {
      const k = validKey('achievements', app.focus) ?? defaultKey('achievements');
      if (k !== app.focus) setFocus(k);
    }
  } catch (e) {
    console.error('Error al cargar la vitrina global de logros:', e);
  } finally {
    if (seq === achOvSeq) app.achOverviewLoading = false;
  }
}

export function openAchievementsHub() {
  app.goff = 0;
  app.fk.home = 'space2';
  app.homeSpace = 'logros';
  delete app.fk.achievements;
  void refreshAchievementsOverview();
  go('achievements', 'fwd');
}

const ACH_HUB_TABS: Array<'games' | 'recent' | 'rarest'> = ['games', 'recent', 'rarest'];
function setAchHubTab(tab: 'games' | 'recent' | 'rarest') {
  if (app.view !== 'achievements' || app.achHubTab === tab) return;
  app.achHubTab = tab;
  app.goff = 0;
  delete app.fk.achievements;
  setFocus(defaultKey('achievements'));
  sfx.tab(1);
}

export function back() {
  if (conflictModal.open) { closeConflictModal(); return; }
  if (app.audioMenu) { closeAudioMenu(); return; }
  if (app.osk.open) { oskCmd('b'); return; }
  if (app.overlay) { overlayCmd('b'); return; }
  if (app.view === 'shots' && app.selMode) { exitSel(); toast('Selección terminada'); sfx.back(); return; }
  if (app.view === 'viewer') {
    if (app.vz.k > 1) { resetZoom(); sfx.back(); return; }
    const frame = screenEl()?.querySelector<HTMLElement>('.vframe');
    if (app.viewerFrom === 'detail') {
      const di = app.platform?.titles[app.t]?.shots.findIndex((s) => s.path === app.cur.shots[app.s]?.path) ?? app.s;
      app.fk.detail = di >= 0 && di < DETAIL_SHOTS ? 'ds' + di : 'dall';
      const k = app.fk.detail;
      morph(frame, (vt) => go('detail', vt ? '' : 'back'), () => screenEl()?.querySelector(`[data-k="${k}"]`));
    } else {
      app.fk.shots = 'shot' + app.s;
      const k = app.fk.shots;
      morph(frame, (vt) => go('shots', vt ? '' : 'back'), () => screenEl()?.querySelector(`[data-k="${k}"]`));
    }
  } else if (app.view === 'shots') {
    if (app.isAlbum) {
      app.albumMode = 'none';
      app.fk.home = 'space0';
      app.homeSpace = 'album';
      go('home', 'back');
    } else if (app.collOpen) {
      // De las capturas de una colección se vuelve a su estantería (el foco de la pestaña se conserva).
      app.collOpen = null;
      go('titles', 'back');
    } else {
      app.fk.detail = 'dall';
      go('detail', 'back');
    }
  } else if (app.view === 'detail') {
    const from = screenEl()?.querySelector<HTMLElement>('.dcover .face');
    if (app.detailFrom === 'home') {
      morph(from, (vt) => go('home', vt ? '' : 'back'), () => screenEl()?.querySelector<HTMLElement>('.fx.f .face'));
      sfx.back();
      return;
    }
    if (app.detailFrom === 'achievements') { go('achievements', 'back'); sfx.back(); return; }
    if (app.titlesTab !== 'coll') app.fk.titles = 'tit' + app.t;
    morph(from, (vt) => go('titles', vt ? '' : 'back'), () => screenEl()?.querySelector<HTMLElement>('.fx.f .face, .fx.f .fc'));
  } else if (app.view === 'evo') {
    app.fk.detail = 'dhrs';
    go('detail', 'back');
  } else if (app.view === 'gstats') {
    if (app.gsScope === 'title' && app.gsFrom === 'cat') { backToCat(); sfx.back(); return; }
    if (app.gsFrom === 'evo') go('evo', 'back');
    else if (app.gsFrom === 'stats') go('stats', 'back');
    else { app.p = gsP0; go('titles', 'back'); }
  } else if (app.view === 'stats') {
    if (app.statsTab === 'year') { closeYear(); sfx.back(); return; }
    if (app.statsFrom === 'streak') {
      go('streak', 'back');
    } else {
      app.fk.home = 'space1';
      app.homeSpace = 'stats';
      go('home', 'back');
    }
  } else if (app.view === 'achievements') {
    app.fk.home = 'space2';
    app.homeSpace = 'logros';
    go('home', 'back');
  } else if (app.view === 'releases') {
    if (handleReleasesCmd('b')) return;
    app.fk.home = 'dock2';
    go('home', 'back');
  } else if (app.view === 'wishlist') {
    if (handleWishlistCmd('b')) return;
    app.fk.home = 'dock3';
    go('home', 'back');
  } else if (app.view === 'streak') {
    if (app.streakFrom === 'home') app.fk.home = streakHomeFocus;
    go(app.streakFrom, 'back');
  } else if (app.view === 'titles') {
    app.fk.home = 'plat' + app.p;
    app.homeSpace = null;
    go('home', 'back', lastPlatOrigin);
  } else {
    bump(screenEl()?.querySelector('.fx.f'), 0, 0);
    return;
  }
  sfx.back();
}

export const goBack = back;

export function page(d: number) {
  if (app.view === 'home') { if (app.focus === 'read') stepReadFace(d); return; }
  if (app.view === 'viewer') { stepViewer(d * 10); return; }
  if (app.view === 'achievements') {
    const i = (ACH_HUB_TABS.indexOf(app.achHubTab) + d + ACH_HUB_TABS.length) % ACH_HUB_TABS.length;
    setAchHubTab(ACH_HUB_TABS[i]);
    return;
  }
  if (app.view === 'streak') { streakSwitch(d); return; }
  // LB/RB cambia de pestaña en todas las pantallas que tienen pestañas.
  if (app.view === 'stats' && app.statsTab !== 'year') { cycleStatsTab(d); return; }
  if (app.view === 'stats' || app.view === 'evo') { statsKind(d); return; }
  if (app.view === 'gstats') { gsShift(d); return; }
  if (app.view === 'titles') { cycleTitlesTab(d); return; }
  if (app.view === 'shots' && app.isAlbum) {
    const flts = albumFilters();
    const i = Math.max(0, flts.indexOf(app.albumMode));
    setAlbumFilter(flts[(i + d + flts.length) % flts.length] ?? 'all');
    haptic.tab();
    return;
  }
  if (app.view === 'shots' && !app.isAlbum && app.collTitle) {
    // En una colección LB/RB cambian el filtro por juego (-1 = todos).
    const members = app.collTitle.members ?? [];
    const m = members.length;
    const f = ((app.sagaFilter + 1 + d + (m + 1)) % (m + 1)) - 1;
    app.sagaFilter = f; app.sel.clear(); app.s = 0; app.goff = 0;
    setFocus(app.cur.shots.length ? 'shot0' : '');
    toast(f < 0 ? 'Todos los juegos' : members[f].name);
    sfx.page(d);
    return;
  }
  if (app.view === 'shots') {
    const n = app.cur.shots.length;
    if (n) { setFocus('shot' + Math.max(0, Math.min(n - 1, app.s + d * 12))); sfx.page(d); }
    return;
  }
  move(d, 0);
}

/** Página del Catálogo (LT/RT): una fila de la cuadrícula o cinco de la lista. */
function titlesPage(d: number) {
  const n = app.tview.length;
  if (!n || !onAllTab()) { bump(screenEl()?.querySelector('.fx.f'), d, 0); return; }
  const grid = app.config.titlesView === 'grid';
  const size = titlesGrid().size;
  const cur = viewPos(app.t);
  const np = Math.max(0, Math.min(n - 1, cur + d * (grid ? size : 5)));
  if (np === cur || (grid && Math.floor(np / size) === Math.floor(cur / size))) {
    bump(screenEl()?.querySelector('.fx.f'), d, 0);
    return;
  }
  setFocus('tit' + atPos(np)); sfx.page(d);
}

/** LT/RT: lo secundario de cada pantalla (categoría en Mi actividad y en el nivel Categoría, página en el Catálogo,
 *  día en las capturas por días). Las pestañas van siempre con LB/RB. */
export function trigger(d: number) {
  if (app.view === 'gstats') { gsCat(d); return; }
  if (app.view === 'stats' && app.statsTab !== 'year') { cycleStatsCat(d); return; }
  if (app.view === 'titles') { titlesPage(d); return; }
  if (app.view === 'shots' && daysOn()) {
    const heads = curLayout().heads;
    const k = heads.findIndex((h) => h.first <= app.s && app.s < h.first + h.n);
    // LT en mitad de un día vuelve primero a su principio.
    const nk = d < 0 && heads[k] && app.s > heads[k].first ? k : k + d;
    if (nk < 0 || nk >= heads.length) { bump(screenEl()?.querySelector('.fx.f'), d, 0); return; }
    setFocus('shot' + heads[nk].first);
    sfx.page(d);
    return;
  }
  bump(screenEl()?.querySelector('.fx.f'), d, 0);
}

/** Botón View: alterna la cuadrícula de capturas entre continua y agrupada por días. */
export function toggleShotsView() {
  const v = app.config.shotsView === 'days' ? 'grid' : 'days';
  void patchConfig({ shotsView: v });
  if (app.view === 'shots') {
    app.goff = 0;
    setFocus('shot' + app.s);
    toast(v === 'grid' ? 'Vista: cuadrícula continua' : daysOn() ? 'Vista: agrupada por días' : 'Agrupar por días necesita orden por fecha (Y)', 2200);
  } else {
    toast('Capturas: ' + (v === 'grid' ? 'cuadrícula continua' : 'agrupadas por días'));
  }
  blip(700);
}

/** Start › Opciones de la lista › Orden (o clic en el chip): recorre los órdenes (se recuerda por categoría) conservando el juego enfocado. */
export function cycleTitleOrder() {
  const p = app.platform;
  if (!p || !onAllTab()) { bump(screenEl()?.querySelector('.fx.f'), 0, 0); return; }
  const next = TITLE_ORDERS[(TITLE_ORDERS.indexOf(app.titleOrder) + 1) % TITLE_ORDERS.length];
  const keep = app.t;
  app.orderKey++;
  void patchConfig({ titlesOrder: { ...app.config.titlesOrder, [p.id]: next } });
  if (p.titles.length) setFocus('tit' + (app.tview.includes(keep) ? keep : atPos(0)));
  toast('Orden: ' + TITLE_ORDER_LABEL[next]);
  sfx.tab(1);
}

/** Filtro de la pestaña «Todos» (Start › Filtrar). Se conserva el juego enfocado si sigue visible. */
export function setTitleFilter(f: TitleFilter) {
  const keep = app.t;
  app.titleFilter = validFilter(f);
  app.orderKey++;
  if (app.view === 'titles' && onAllTab()) setFocus('tit' + (app.tview.includes(keep) ? keep : atPos(0)));
  const label = TITLE_FILTERS.find(([k]) => k === app.titleFilter)?.[1] ?? '';
  toast(app.titleFilter === 'all' ? 'Sin filtro' : app.tview.length ? `${label}: ${app.tview.length}` : `${label}: ningún juego`);
  sfx.tab(1);
}

/** Un juego se ha quitado, ocultado o cambiado de categoría: vuelve a donde se abrió la ficha (Inicio, Logros o su lista). */
export function leaveGoneGame() {
  if (app.view === 'detail' && (app.detailFrom === 'home' || app.detailFrom === 'achievements')) { go(app.detailFrom, 'back'); return; }
  app.fk.titles = 'tit' + Math.max(0, app.t - 1);
  app.t = Math.max(0, app.t - 1);
  go('titles', 'back');
}

/** Start en la lista de juegos: menú contextual del juego enfocado + «Opciones de la lista…». */
export function openTitlesMenu(onGame = app.focus.startsWith('tit')) {
  const items: MenuItem[] = [];
  // Solo hay juego si el foco está en uno (no en «Nueva colección», una colección vacía o Mi lista vacía).
  const t = onGame ? app.platform?.titles[app.t] : undefined;
  items.push('listopts');
  if (app.titlesTab === 'coll' && app.collShelves[app.collAt.c]) items.push('collshots', 'colledit');
  if (t) {
    // En Mi lista el estado va arriba: es lo que decide en qué franja está el juego.
    if (app.titlesTab === 'list' && !t.members && t.id) items.push('status');
    if (app.titlesTab === 'list' && t.id && t.status === 'playing') items.push('pin');
    if (t.launchable && (!app.playing || canResume(t.gameId))) items.push('play');
    if (canResume(t.gameId)) items.push('closegame');
    if (app.titlesTab !== 'list' && !t.members && t.id) items.push('status');
    items.push('sgdb', 'addcoll', 'accent');
    if (t.gameId && !t.members) items.push('saves');
    items.push(t.hidden ? 'unhide' : 'hide');
    if (t.removable) items.push('remove');
    if (t.hasFolder && !IS_TABLET && !clientMode) items.push('folder');
  }
  app.menu = { kind: 'titles', title: app.t, row: 0, items, confirm: false };
  pushOverlay('menu');
  blip(1320);
}
function titlesMenuAct(item: MenuItem) {
  if (item === 'listopts') {
    const opts: MenuItem[] = [];
    if (onAllTab() && app.platform?.titles.length) {
      opts.push('filter');
      if ((app.platform?.titles.length ?? 0) > 1) opts.push('order');
      if (app.config.titlesView === 'grid') opts.push('tsize');
    }
    if (app.platform?.titles.some((x) => x.plays?.length || x.playSeconds > 0)) opts.push('gstats');
    if (app.audioOutputs.length) opts.push('audio');
    opts.push('settings');
    enterSubmenu(opts, 0);
    blip(1320);
    return;
  }
  if (item === 'filter') {
    // El menú pasa a listar los filtros, con el activo enfocado.
    enterSubmenu(TITLE_FILTERS.map(([f]): MenuItem => `flt:${f}`), Math.max(0, TITLE_FILTERS.findIndex(([f]) => f === app.titleFilter)));
    blip(1320);
  } else if (item.startsWith('flt:')) {
    closeOverlay();
    setTitleFilter(item.slice(4) as TitleFilter);
  } else if (item === 'order') {
    // A recorre los órdenes; el menú sigue abierto para ver el cambio.
    cycleTitleOrder();
  } else if (item === 'tsize') {
    // A recorre los tamaños (de más grandes a más pequeñas y vuelta); el menú sigue abierto para ver el cambio.
    void patchConfig({ titlesZoom: (app.config.titlesZoom + 1) % (TZOOM_MAX + 1) });
    const keep = app.t;
    setFocus('tit' + (app.tview.includes(keep) ? keep : atPos(0)));
    blip(880);
  } else if (item === 'gstats') {
    closeOverlay();
    openGameStats('cat');
  } else if (item === 'settings') {
    closeOverlay();
    openSettings();
  }
}

/** Cambia de pestaña en la lista de juegos (Todos · Mi lista · Colecciones). */
export function setTitlesTab(tab: TitlesTab, dir?: number) {
  if (app.titlesTab === tab) return;
  const i0 = TITLES_TABS.findIndex(([t]) => t === app.titlesTab);
  const i1 = TITLES_TABS.findIndex(([t]) => t === tab);
  const d: 1 | -1 = dir !== undefined ? (dir >= 0 ? 1 : -1) : (i1 >= 0 && i0 >= 0 && i1 < i0 ? -1 : 1);
  app.tabDir = d;
  app.tabKey++;
  app.titlesTab = tab;
  if (tab === 'coll') {
    const k = collKey();
    if (!collValid(k)) resetColl();
    setFocus(validKey('titles', k) ?? defaultKey('titles'));
  } else {
    if (tab === 'list' || tab === 'fin') resetList();
    setFocus(validKey('titles', 'tit' + app.t) ?? defaultKey('titles'));
  }
  sfx.tab(d);
}

/** Y en la lista de juegos: siempre busca en el Catálogo (desde Mi lista o Colecciones pasa antes a esa pestaña). */
export async function searchTitles() {
  if (app.osk.open) return;
  if (app.titlesTab !== 'all') { setTitlesTab('all', 1); await tick(); }
  const before = app.catalogSearch;
  openOsk({ label: 'Buscar juego', value: before, onChange: setCatalogSearch, onDone: setCatalogSearch, onCancel: () => setCatalogSearch(before) });
}

/** Cambia la búsqueda del Catálogo y recoloca el foco en un juego que siga visible. */
export function setCatalogSearch(v: string) {
  if (v === app.catalogSearch) return;
  const keep = app.t;
  app.catalogSearch = v;
  app.orderKey++;
  if (app.view === 'titles' && onAllTab()) setFocus('tit' + (app.tview.includes(keep) ? keep : atPos(0)));
}

/** LB / RB en la lista de juegos: pasa de pestaña (Mi lista · Colecciones · Catálogo). */
export function cycleTitlesTab(d = 1) {
  const n = TITLES_TABS.length;
  const i = TITLES_TABS.findIndex(([t]) => t === app.titlesTab);
  const [tab] = TITLES_TABS[(((i + d) % n) + n) % n];
  setTitlesTab(tab, d);
}

/** Tamaño de las portadas: `d` > 0 = más grandes, < 0 = más pequeñas (5, 6, 7 u 8 por fila); se guarda en la config. */
export function zoomTitles(d: number, fresh = true) {
  if (app.view !== 'titles' || app.overlay || app.osk.open || app.config.titlesView !== 'grid' || !onAllTab()) return;
  const z = Math.max(0, Math.min(TZOOM_MAX, app.config.titlesZoom - Math.sign(d)));
  if (z === app.config.titlesZoom) {
    if (fresh) toast(d > 0 ? 'Portadas al tamaño máximo' : 'Portadas al tamaño mínimo');
    return;
  }
  void patchConfig({ titlesZoom: z });
  toast(`Portadas: ${tgrid(z).cols} por fila`);
  blip(700);
}

let favBurstT: ReturnType<typeof setTimeout> | undefined;
export function toggleFav() {
  if (app.view !== 'shots' && app.view !== 'viewer') return;
  const shot = app.cur.shots[app.s];
  if (!shot) return;
  const on = !app.favs.has(shot.path);
  if (on) app.favs.add(shot.path); else app.favs.delete(shot.path);
  void backend.setFavorite(shot.path, on);
  toast(on ? 'Añadida a favoritas' : 'Quitada de favoritas');
  sfx.fav(on);
  clearTimeout(favBurstT);
  if (on) {
    app.favBurst = { path: shot.path, n: app.favBurst.n + 1 };
    favBurstT = setTimeout(() => {
      if (app.favBurst.path === shot.path) app.favBurst = { ...app.favBurst, path: '' };
    }, 520);
  } else if (app.favBurst.path === shot.path) {
    app.favBurst = { ...app.favBurst, path: '' };
  }
  if (app.isAlbum && app.albumMode === 'favs' && !on) {
    const n = app.cur.shots.length;
    if (app.view === 'shots') setFocus(n ? 'shot' + Math.min(app.s, n - 1) : '');
    else if (app.view === 'viewer') { if (!n) back(); else app.s = Math.min(app.s, n - 1); }
  }
}

function cycleSort() {
  const path = app.cur.shots[app.s]?.path;
  app.sortMode = SORT_ORDER[(SORT_ORDER.indexOf(app.sortMode) + 1) % SORT_ORDER.length];
  const idx = Math.max(0, app.cur.shots.findIndex((s) => s.path === path));
  app.goff = 0;
  setFocus('shot' + idx);
  toast('Orden: ' + SORT_LABEL[app.sortMode]);
  blip(700);
  // Se recuerda por juego (no en el Álbum ni en una colección, que mezclan varios).
  const t = app.platform?.titles[app.t];
  if (!app.isAlbum && !app.collTitle && t && !t.members) {
    patchTitle(app.p, app.t, { sortMode: app.sortMode });
    backend.setSortPref(t.id, app.sortMode).catch((e) => console.error(e));
  }
}

export function toggleTitlesView() {
  const v = app.config.titlesView === 'grid' ? 'carousel' : 'grid';
  void patchConfig({ titlesView: v });
  toast('Vista: ' + (v === 'grid' ? 'cuadrícula' : 'carrusel'));
  blip(700);
}

/* ---------- visor ---------- */
export function stepViewer(d: number) {
  const n = app.cur.shots.length;
  const ni = Math.max(0, Math.min(n - 1, app.s + d));
  if (ni === app.s) {
    bump(document.querySelector('.vframe'), Math.sign(d), 0);
    return;
  }
  app.vdir = Math.sign(d) || 1;
  app.s = ni;
  sfx.move(Math.sign(d), 0, Math.sign(d) > 0 ? 0.72 : 0.28);
  wake();
}
/* Zoom del visor: `app.vz` = aumento y desplazamiento (px del escenario) de la imagen respecto al centro del marco. */
const ZOOM_MAX = 8;
let lastZoomBump = 0;
export function resetZoom() {
  if (app.vz.k !== 1 || app.vz.x || app.vz.y) {
    app.vz = { k: 1, x: 0, y: 0 };
    rumbleUi(20, 0.15, 0.0);
  }
}
/** Mantiene la imagen ampliada dentro del marco (sin enseñar fondo si ya lo cubre). */
function clampPan() {
  const z = app.vz;
  const box = screenEl()?.querySelector<HTMLElement>('.vzoom');
  const im = box?.querySelector('img');
  if (!box || !im || !im.naturalWidth) return;
  const fw = box.offsetWidth, fh = box.offsetHeight;
  const s = Math.min(fw / im.naturalWidth, fh / im.naturalHeight);
  const mx = Math.max(0, (im.naturalWidth * s * z.k - fw) / 2), my = Math.max(0, (im.naturalHeight * s * z.k - fh) / 2);
  z.x = Math.max(-mx, Math.min(mx, z.x));
  z.y = Math.max(-my, Math.min(my, z.y));
}
/** Multiplica el aumento por `f` manteniendo fijo el punto (px, py) respecto al centro del marco. */
export function zoomView(f: number, px = 0, py = 0) {
  const z = app.vz;
  const k = Math.max(1, Math.min(ZOOM_MAX, z.k * f));
  if (k === z.k) {
    if (z.k >= ZOOM_MAX && f > 1) {
      const now = performance.now();
      if (now - lastZoomBump > 320) { lastZoomBump = now; rumbleUi(18, 0.16, 0); }
    }
    return;
  }
  const r = k / z.k;
  z.x = px - (px - z.x) * r;
  z.y = py - (py - z.y) * r;
  z.k = k;
  if (k < 1.005) { resetZoom(); return; }
  clampPan();
}
/** Mueve la imagen ampliada de forma continua y suave según la inclinación analógica del stick y dt. */
export function panViewContinuous(sx: number, sy: number, dt: number) {
  const z = app.vz;
  const speed = 700;
  z.x -= sx * speed * (dt * 0.001);
  z.y -= sy * speed * (dt * 0.001);
  clampPan();
}
/** Mueve la imagen ampliada; la dirección es hacia dónde se «mira». */
function panView(dx: number, dy: number) {
  const z = app.vz;
  const x0 = z.x, y0 = z.y;
  z.x -= dx * 90;
  z.y -= dy * 90;
  clampPan();
  if (z.x === x0 && z.y === y0) bump(document.querySelector('.vframe'), dx, dy);
  else blip(880);
}
/** Botón View en el visor: alterna «solo imagen». */
export function toggleBare() {
  const el = screenEl()?.querySelector<HTMLElement>('.vframe');
  const a = el?.getBoundingClientRect();
  app.vbare = !app.vbare;
  blip(700);
  if (!el || !a || calm()) return;
  // FLIP: el marco ya está en su sitio nuevo y se anima con translate/scale desde el viejo (antes, left/top/width/height).
  void tick().then(() => {
    const b = el.getBoundingClientRect();
    const k = (document.getElementById('stage')?.getBoundingClientRect().width ?? 1280) / 1280;
    if (!b.width || !b.height || !k) return;
    const from = { translate: `${(a.left - b.left) / k}px ${(a.top - b.top) / k}px`, scale: `${a.width / b.width} ${a.height / b.height}`, transformOrigin: '0 0' };
    try {
      el.animate([from, { translate: '0 0', scale: '1 1', transformOrigin: '0 0' }], { duration: 200, easing: 'cubic-bezier(.2,.8,.3,1)' });
    } catch {
      /* sin animaciones web */
    }
  });
}

export function jumpViewer(i: number) {
  const d = i - app.s;
  if (!d) return;
  app.vdir = Math.sign(d);
  app.s = i;
}

let idleT: ReturnType<typeof setTimeout> | undefined;
export function wake() {
  app.idle = false;
  clearTimeout(idleT);
  if (app.view === 'viewer') idleT = setTimeout(() => (app.idle = true), 2000);
}

/* ---------- ajustes ---------- */
export type SubmenuId =
  | 'sub_vistas' | 'sub_sgdb' | 'sub_audio'
  | 'sub_milista' | 'sub_goals' | 'sub_input' | 'sub_saves' | 'sub_backup'
  | 'sub_qm_shortcuts' | 'sub_cap_shortcuts'
  | 'sub_nx_light' | 'sub_nx_profiles' | 'sub_nx_hidhide' | 'sub_nx_diag'
  | 'sub_gm_config' | 'sub_gm_apps' | 'sub_fg' | 'sub_fg_ls' | 'sub_fg_opti' | 'sub_magpie'
  | 'sub_deepseek' | 'sub_anki' | 'sub_anki_map'
  | 'sub_conn_devs' | 'sub_conn_net' | 'sub_conn_apollo' | 'sub_nintendo';

export type SettingId =
  | 'root' | 'rescan' | 'addgame' | 'hidden' | 'showhidden' | 'view' | 'shotsview' | 'shotsorder' | 'collstyle' | 'uihaptics' | 'padspeaker' | 'sound' | 'fullscreen' | 'monitor' | 'oncursor'
  | 'audioout' | 'audiocombo' | 'audiohotkey' | 'hotkey' | 'combo' | 'mouse' | 'qmkey' | 'qmpad' | 'qmmouse' | 'qmhold' | 'qmpause' | 'magpiebackend' | 'magpie' | 'magpieexe' | 'capsound' | 'cappeek' | 'caponly' | 'caprumble' | 'bgtray' | 'bgstart' | 'minimize' | 'quit'
  | 'sgdbkey' | 'sgdbauto' | 'sgdbnow' | 'sgdbgame' | 'igdbid' | 'igdbsecret'
  | 'ntaccount' | 'ntmin' | 'ntimport'
  | 'ntalbum' | 'ntalbumkey' | 'ntalbumauto' | 'ntalbumnow'
  | 'backup' | 'backupmedia' | 'restore' | 'autobackup'
  | 'savesauto' | 'savesprelaunch' | 'ludusavi' | 'savesscan' | 'playtime_suspend' | 'playtime_idle' | 'inputmouse' | 'inputkeys' | 'update'
  | 'liststalled' | 'liststalleddays' | 'liststalledact' | 'listautoplay' | 'theme' | 'motion'
  | 'tabpc' | 'tabstate' | 'tabdisc'
  | SubmenuId
  | ReadingId | ConnId | DevicesId | GameModeId | FgSettingId | NexusSettingId;

export const SUBMENU_TITLE: Record<SubmenuId, string> = {
  sub_vistas: 'Vistas y galerías',
  sub_sgdb: 'Grafismos (SteamGridDB)',
  sub_audio: 'Audio del sistema',
  sub_milista: 'Mi lista',
  sub_goals: 'Metas diarias',
  sub_input: 'Tiempo jugado y entrada',
  sub_saves: 'Partidas guardadas (Ludusavi)',
  sub_backup: 'Copias de seguridad del visor',
  sub_qm_shortcuts: 'Atajos de apertura',
  sub_cap_shortcuts: 'Atajos de captura',
  sub_nx_light: 'Luz y sensaciones',
  sub_nx_profiles: 'Perfiles y controles avanzados',
  sub_nx_hidhide: 'Ocultación y Steam Input',
  sub_nx_diag: 'Diagnóstico y reparación',
  sub_gm_config: 'Configurar Modo partida',
  sub_gm_apps: 'Programas en segundo plano',
  sub_fg: 'Frame Generation',
  sub_fg_ls: 'Lossless Scaling',
  sub_fg_opti: 'OptiScaler',
  sub_magpie: 'Escalado con Magpie',
  sub_deepseek: 'Traducción con IA',
  sub_anki: 'Anki',
  sub_anki_map: 'Asignación de campos',
  sub_conn_devs: 'Dispositivos vinculados',
  sub_conn_net: 'Red avanzada',
  sub_conn_apollo: 'Servidor de streaming (Apollo)',
  sub_nintendo: 'Nintendo Switch',
};
export const isSubmenuId = (id: string): id is SubmenuId => id in SUBMENU_TITLE;

/** Filas visibles dentro de cada submenú según el estado de la app. */
export function submenuRows(id: SubmenuId): SettingId[] {
  const hasSgdb = !!app.config.sgdbKey;
  const hasDs = !!app.config.deepseekKey;
  const hasGemini = !!app.config.geminiKey;
  const aiProv = app.config.aiProvider || 'gemini';
  const ownAnki = !app.config.ankiModel || app.config.ankiModel === 'Visor · Japonés (propio)';
  const hasDevs = connView.list.some((d) => !d.revoked);
  switch (id) {
    case 'sub_vistas': return ['view', 'collstyle', 'shotsview', 'shotsorder'];
    case 'sub_sgdb': return hasSgdb ? ['sgdbkey', 'sgdbauto', 'sgdbnow', 'sgdbgame', 'igdbid', 'igdbsecret'] : ['sgdbkey', 'sgdbgame', 'igdbid', 'igdbsecret'];
    case 'sub_audio': return ['audioout', 'audiocombo', 'audiohotkey'];
    case 'sub_milista': return app.config.listStalled ? ['listautoplay', 'liststalled', 'liststalleddays', 'liststalledact'] : ['listautoplay', 'liststalled'];
    case 'sub_goals': return ['goalvn', 'goaljvn', 'goalpc', 'goalswitch'];
    case 'sub_input': return ['playtime_suspend', 'playtime_idle', 'inputmouse', 'inputkeys'];
    case 'sub_saves': return ['savesauto', 'savesprelaunch', 'ludusavi', 'savesscan'];
    case 'sub_backup': return ['autobackup', 'backupmedia', 'backup', 'restore'];
    case 'sub_qm_shortcuts': return ['qmpad', 'qmkey', 'qmmouse'];
    case 'sub_cap_shortcuts': return ['combo', 'hotkey', 'mouse'];
    case 'sub_nx_light': return ['nx_sensations', 'nx_lightbar', 'nx_lightbar_flash'];
    case 'sub_nx_profiles': return ['nx_editor', 'nx_swipe_profiles', 'nx_osk_global'];
    case 'sub_nx_hidhide': return ['nx_hidhide', 'nx_reclaim_auto', 'nx_reclaim_now', 'nx_pad_bridge'];
    case 'sub_nx_diag': return ['nx_diagnostics', 'nx_selftest', 'nx_restart', 'nx_repair', 'nx_log'];
    case 'sub_gm_config': return app.config.gameMode?.enabled
      ? ['gmboost', 'gmwallpaper', 'gmrelaunch', 'sub_gm_apps', 'gmwinmode', 'gmwinquiet']
      : ['gmwinmode', 'gmwinquiet'];
    case 'sub_gm_apps': return gameModeRows().filter((r) => r === 'gmrefresh' || r.startsWith('gmapp:'));
    case 'sub_fg': return ['sub_fg_ls', 'sub_fg_opti', 'fg_gpu', 'fg_monitor', 'fg_hags', 'fg_limiter', 'fg_refresh'];
    case 'sub_fg_ls': return ['fg_lsexe', 'fg_lstask', 'fg_lsrestore'];
    case 'sub_fg_opti': return fgSettingsRows().filter((r) => r === 'fg_optipkg' || r === 'fg_optipatcher' || r === 'fg_opticompat' || r === 'fg_optiremove');
    case 'sub_magpie': return ['magpiebackend', 'magpieexe', 'magpie'];
    case 'sub_deepseek':
      // Mostrar siempre ambas claves guardadas independientemente (el proveedor activo va primero).
      if (aiProv === 'deepseek') {
        return [
          'aiprovider',
          'dskey',
          ...(hasDs ? ['dsmodel' as const] : []),
          'geminikey',
          ...(hasGemini ? ['geminimodel' as const, 'geminiauto' as const, 'geminirefresh' as const] : []),
        ];
      }
      return [
        'aiprovider',
        'geminikey',
        ...(hasGemini ? ['geminimodel' as const, 'geminiauto' as const, 'geminirefresh' as const] : []),
        'dskey',
        ...(hasDs ? ['dsmodel' as const] : []),
      ];
    case 'sub_anki': {
      const r: SettingId[] = ['ankisyncnow', 'ankisyncexit', 'ankitest', 'ankiurl', 'ankiauto'];
      if (app.config.ankiSyncOnExit !== false || app.config.ankiAutostart) r.push('ankiexe');
      r.push('ankideckwords', 'ankideck', 'ankiwordhint', 'ankiautograph', 'ankicreate', 'ankimodel');
      if (ownAnki) r.push('ankistyle');
      else r.push('sub_anki_map');
      return r;
    }
    case 'sub_anki_map': return ['map_word', 'map_reading', 'map_meaning', 'map_sentence', 'map_translation', 'map_shot', 'map_audio'];
    case 'sub_conn_devs': return hasDevs ? ['connadd', 'conndev', 'connrename', 'connrevoke'] : ['connadd'];
    case 'sub_conn_net': return ['connport', 'connaddrs'];
    case 'sub_conn_apollo': return connView.web?.hasCredentials ? ['connapp', 'conncreds', 'conncredsclear', 'conncursor'] : ['connapp', 'conncreds', 'conncursor'];
    case 'sub_nintendo': {
      const r: SettingId[] = ['ntaccount'];
      if (nt.connected) r.push('ntmin', 'ntimport');
      r.push('ntalbum');
      if (al.st.connected || al.st.hasSecret || al.busy) r.push('ntalbumkey');
      if (al.st.connected) r.push('ntalbumauto', 'ntalbumnow');
      return r;
    }
  }
}

/** Secciones de Ajustes (LB/RB las recorren). `h1`/`h2` forman el degradado armonizado en el espectro 360°. */
export const SETTING_SECTIONS: Array<{ name: string; rail: string; icon: string; h1: number; h2: number; rows: SettingId[] }> = [
  {
    name: 'General y apariencia',
    rail: 'General',
    icon: 'sliders',
    h1: 19, h2: 36,
    get rows(): SettingId[] {
      return IS_TABLET
        ? ['theme', 'sub_vistas', 'sub_sgdb', 'uihaptics', 'sound', 'audioout']
        : ['theme', 'motion', 'sub_vistas', 'sub_sgdb', 'fullscreen', 'monitor', 'oncursor', 'uihaptics', 'padspeaker', 'sound', 'sub_audio'];
    },
  },
  {
    name: 'Biblioteca y actividad',
    rail: 'Biblioteca',
    icon: 'folder',
    h1: 50, h2: 66,
    get rows(): SettingId[] {
      const r: SettingId[] = [];
      if (!IS_TABLET && !clientMode) r.push('root', 'rescan', 'addgame');
      r.push('hidden');
      if (app.lib.hidden.length > 0) r.push('showhidden');
      r.push('sub_milista', 'sub_goals', 'sub_input', 'sub_saves');
      if (!IS_TABLET && !clientMode) r.push('sub_backup');
      return r;
    },
  },
  {
    name: IS_TABLET ? 'Capturas' : 'Capturas y menú rápido',
    rail: 'Capturas',
    icon: 'camera',
    h1: 78, h2: 94,
    get rows(): SettingId[] {
      return IS_TABLET
        ? ['cappeek', 'capsound', 'caprumble']
        : ['sub_qm_shortcuts', 'qmpause', 'qmhold', 'sub_cap_shortcuts', 'caponly', 'cappeek', 'capsound', 'caprumble'];
    },
  },
  ...(IS_TABLET ? [] : [{
    name: 'Mandos',
    rail: 'Mandos',
    icon: 'pad',
    h1: 145, h2: 168,
    get rows(): SettingId[] {
      const nxOn = nx.engine?.engineRunning === true;
      const r: SettingId[] = ['nx_engine'];
      if (nxOn) r.push('nx_panel', 'nx_default_mode', 'sub_nx_light', 'sub_nx_profiles', 'nx_nintendo');
      r.push('sub_nx_hidhide', 'nx_network', 'nx_wizard', 'sub_nx_diag');
      return r;
    },
  }]),
  ...(IS_TABLET ? [] : [{
    name: 'Rendimiento e imagen',
    rail: 'Rendimiento',
    icon: 'fg',
    h1: 192, h2: 214,
    get rows(): SettingId[] {
      return clientMode
        ? ['sub_magpie']
        : ['gmenabled', 'sub_gm_config', 'sub_fg', 'sub_magpie'];
    },
  }]),
  {
    name: 'Lectura e idioma',
    rail: 'Lectura',
    icon: 'book',
    h1: 232, h2: 254,
    get rows(): SettingId[] {
      return IS_TABLET
        ? ['phrasesreview', 'sub_deepseek']
        : ['readermode', 'phrasesreview', 'audioengine', 'sub_deepseek', 'sub_anki'];
    },
  },
  {
    name: 'Conexiones y cuentas',
    rail: 'Conexiones',
    icon: 'wifi',
    h1: 268, h2: 288,
    get rows(): SettingId[] {
      if (IS_TABLET) return ['tabpc', 'tabstate', 'tabdisc'];
      if (clientMode) return ['pcmode', 'pcwake', 'pcsync', 'pcaddr', 'pcunpair', 'pcstream', 'pcmoon'];
      const r: SettingId[] = ['connon', 'connname'];
      if (connView.info?.enabled) r.push('sub_conn_devs', 'sub_conn_net');
      r.push('sub_conn_apollo', 'pcuse', 'sub_nintendo');
      return r;
    },
  },
  ...(IS_TABLET ? [] : [{
    name: 'Sistema',
    rail: 'Sistema',
    icon: 'info',
    h1: 306, h2: 332,
    rows: ['update', 'bgtray', 'bgstart', 'minimize', 'quit'] as SettingId[],
  }]),
];
/** Filas que cambian de valor con izquierda/derecha (se marcan con ‹ ›). Las demás son acciones: izquierda vuelve al menú. */
export const CYCLE = new Set<SettingId>(['theme', 'motion', 'showhidden', 'view', 'shotsview', 'shotsorder', 'collstyle', 'uihaptics', 'padspeaker', 'sound', 'fullscreen', 'monitor', 'oncursor', 'audioout', 'audiocombo', 'audiohotkey', 'hotkey', 'combo', 'mouse', 'qmkey', 'qmpad', 'qmmouse', 'qmhold', 'qmpause', 'magpiebackend', 'magpie', 'magpieexe', 'capsound', 'cappeek', 'caponly', 'caprumble', 'sgdbauto', 'backupmedia', 'autobackup', 'savesauto', 'savesprelaunch', 'playtime_suspend', 'playtime_idle', 'inputmouse', 'inputkeys', 'liststalled', 'liststalleddays', 'liststalledact', 'listautoplay', 'bgtray', 'bgstart', 'ntmin', 'ntalbumauto']);
export const rowHasArrows = (id: SettingId | undefined) => !!id && (CYCLE.has(id) || READING_CYCLE.has(id as never) || CONN_CYCLE.has(id as never) || DEVICES_CYCLE.has(id as never) || NEXUS_CYCLE.has(id as never) || gameModeHasArrows(id) || fgSettingHasArrows(id));
/** Secciones visibles de Ajustes. */
export const settingSections = () => SETTING_SECTIONS;
/** Zona de foco en Ajustes y pila de submenús abiertos. */
export const setNav = $state({
  zone: 'menu' as 'menu' | 'body',
  subStack: [] as Array<{ id: SubmenuId; title: string; row: number }>,
});
export const secRows = () => {
  const top = setNav.subStack.at(-1);
  return top ? submenuRows(top.id) : (settingSections()[app.setSec]?.rows ?? []);
};
export function openSubmenu(id: SubmenuId) {
  dropRestore();
  setNav.subStack = [...setNav.subStack, { id, title: SUBMENU_TITLE[id], row: app.setRow }];
  app.setRow = 0;
  setNav.zone = 'body';
  blip(1320);
}
export function popSubmenu() {
  if (!setNav.subStack.length) return;
  dropRestore();
  const prev = setNav.subStack.at(-1)!;
  setNav.subStack = setNav.subStack.slice(0, -1);
  app.setRow = prev.row;
  setNav.zone = 'body';
  blip(700);
}


async function refreshMagpieStatus() {
  try { app.magpieStatus = await backend.magpieStatus(); } catch { app.magpieStatus = null; }
}

/** A: elegir Magpie.exe a mano; izquierda/derecha: volver a buscarlo solo. */
async function chooseMagpieExe(dir: number) {
  if (dir !== 0) {
    if (app.config.magpieExe) await patchConfig({ magpieExe: '' });
  } else {
    const r = await backend.pickFile('exe');
    if (!r) return;
    if (!/magpie\.exe$/i.test(r)) { toast('Elige el archivo Magpie.exe', 2600); return; }
    await patchConfig({ magpieExe: r });
  }
  await refreshMagpieStatus();
  blip(1320);
}

/* ---------- copias de seguridad ---------- */
export const fmtBytes = (n: number) => (n >= 1e9 ? `${(n / 1e9).toFixed(1)} GB` : n >= 1e6 ? `${(n / 1e6).toFixed(1)} MB` : `${Math.max(1, Math.round(n / 1e3))} KB`);

/** Descarta una restauración preparada que no se llegó a confirmar. */
export function dropRestore() {
  if (!app.restoreReady) return;
  app.restoreReady = '';
  void backend.restoreCancel().catch(() => {});
}

/** Crea un .zip con la base de datos, la configuración y (según la fila de al lado) los medios del glosario. */
async function createBackup() {
  if (app.backupBusy) return;
  const d = new Date();
  const name = `visor-copia-${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}.zip`;
  let dest: string | null = null;
  app.backupBusy = true; // desde la primera pulsación: un segundo A no abre otro selector
  try { dest = await backend.pickSaveZip(name); } catch (e) { app.backupBusy = false; toastErr('No se pudo elegir dónde guardar la copia', e, 3600); return; }
  if (!dest) { app.backupBusy = false; return; }
  toast('Creando copia de seguridad…', 0);
  try {
    const r = await backend.backupCreate(dest, app.backupMedia);
    toast(`Copia guardada (${fmtBytes(r.size)}${r.mediaFiles ? `, con ${r.mediaFiles} archivos de medios` : ''})`, 4200);
    blip(1320);
  } catch (e) {
    toastErr('No se pudo crear la copia', e, 5200);
  } finally {
    app.backupBusy = false;
  }
}

/** Restaurar: A elige el .zip y lo valida; A otra vez (confirmación) reinicia y lo aplica al arrancar. */
let restoreBusy = false;
async function restoreBackup() {
  if (restoreBusy) return;
  restoreBusy = true;
  try { await restoreBackupRun(); } finally { restoreBusy = false; }
}
async function restoreBackupRun() {
  if (app.restoreReady) {
    toast('Reiniciando para restaurar…', 0);
    try { await backend.restoreApply(); } catch (e) { app.restoreReady = ''; toastErr('No se pudo restaurar la copia', e, 4200); }
    return;
  }
  let zip: string | null = null;
  try { zip = await backend.pickZip(); } catch (e) { toastErr('No se pudo elegir la copia', e, 3600); return; }
  if (!zip) return;
  toast('Comprobando la copia…', 0);
  try {
    const r = await backend.restorePrepare(zip);
    app.restoreReady = `${fmtBytes(r.size)}${r.hasConfig ? ' + ajustes' : ''}${r.mediaFiles ? ` + ${r.mediaFiles} medios` : ''}`;
    toast('Copia válida. Pulsa A otra vez para restaurarla y reiniciar', 4200);
    blip(520);
  } catch (e) {
    toastErr('No se puede usar esa copia', e, 5200);
  }
}

/** Monitor del visor: se lee al abrir Ajustes; A / ‹ › lo pasan al siguiente o al anterior. */
async function refreshMonitor(dir = 0) {
  try { app.monitorLabel = dir ? await backend.nextMonitor(dir) : await backend.windowMonitor(); } catch { app.monitorLabel = ''; }
}

/* ---------- salida de audio ---------- */
export async function refreshAudio() {
  try { app.audioOutputs = await backend.audioOutputs(); } catch { app.audioOutputs = []; }
}

/** Pasa a la salida `dir` posiciones más allá (dando la vuelta) o, con `id`, a esa. */
export async function switchAudio(dir: number, id?: string) {
  if (!id) {
    await refreshAudio();
    const outs = app.audioOutputs;
    if (outs.length < 2) { toast(outs.length ? 'Solo hay una salida de audio' : 'No se encontraron salidas de audio', 2200); return; }
    const cur = Math.max(0, outs.findIndex((o) => o.default));
    id = outs[(cur + dir + outs.length) % outs.length].id;
  }
  try {
    app.audioOutputs = await backend.setAudioOutput(id);
    const now = app.audioOutputs.find((o) => o.default);
    if (now) toast(`Audio: ${now.short}`, 1800);
    blip(1320);
  } catch (e) {
    toastErr('No se pudo cambiar la salida de audio', e, 3600);
  }
}

/* Desplegable de la barra superior: con el mando arriba/abajo eligen, A cambia, B (o Start) cierra. Mientras está
 * abierto se queda con todas las pulsaciones. */
export async function openAudioMenu() {
  await refreshAudio();
  if (!app.audioOutputs.length) { toast('No se encontraron salidas de audio', 2200); return; }
  app.audioRow = Math.max(0, app.audioOutputs.findIndex((o) => o.default));
  app.audioMenu = true;
  sfx.modal(true);
}
export function closeAudioMenu() {
  if (!app.audioMenu) return;
  app.audioMenu = false;
  sfx.modal(false);
}
function audioCmd(c: string) {
  const n = app.audioOutputs.length;
  if (!n) { closeAudioMenu(); return; }
  if (c === 'up' || c === 'down') {
    const r = Math.max(0, Math.min(n - 1, app.audioRow + (c === 'up' ? -1 : 1)));
    if (r === app.audioRow) bump(document.querySelector('.audmenu'), 0, c === 'up' ? -1 : 1);
    else { app.audioRow = r; blip(880); }
  } else if (c === 'a') {
    const o = app.audioOutputs[Math.min(app.audioRow, n - 1)];
    app.audioMenu = false;
    if (o && !o.default) void switchAudio(0, o.id);
    else blip(520);
  } else if (c === 'b' || c === 'menu') closeAudioMenu();
}

export function openSettings() {
  void loadLibraryInfo();
  void refreshMagpieStatus();
  void refreshSavesStatus();
  if (!IS_TABLET && !clientMode) void refreshGameMode();
  if (!IS_TABLET && !clientMode) void refreshFgGlobal();
  if (!IS_TABLET) void refreshNexusDrivers(false);
  void refreshMonitor();
  void refreshAudio();
  if (!IS_TABLET) { void refreshDevices(); void refreshConnections(); }
  app.overlayStack = [];
  app.overlay = 'settings';
  app.setRow = 0;
  app.setSec = 0;
  setNav.subStack = [];
  setNav.zone = 'menu';
  sfx.modal(true);
}
export function closeSettings() {
  dropRestore();
  rowArm.confirm = false;
  rowArm.id = '';
  setNav.subStack = [];
  app.overlay = '';
  flushRefresh();
  sfx.modal(false);
}
/** Tiempos de mantener el atajo del menú para forzar el cierre (0 = no se fuerza). */
const HOLD_CHOICES = [0, 1000, 1500, 2000, 3000];
function cycleIn<T>(list: T[], cur: T, d: number): T {
  const i = Math.max(0, list.indexOf(cur));
  return list[(i + d + list.length) % list.length];
}
export async function toggleFullscreen() {
  try {
    await backend.toggleFullscreen();
    app.fullscreen = await backend.isFullscreen();
  } catch (e) {
    console.error(e);
  }
}
/** Acciones de Ajustes que cierran o desconectan: la primera A arma, la segunda actúa (caduca sola). */
const rowArm = { confirm: false, id: '' };
function armRow(id: string, msg: string): boolean {
  if (rowArm.id !== id) { rowArm.id = id; rowArm.confirm = false; }
  if (confirmTwice(rowArm)) { rowArm.confirm = false; return true; }
  toast(msg, 3000);
  return false;
}

async function quit() {
  if (backend.isTauri) await backend.exit();
  else toast('Salir solo funciona en la aplicación de escritorio');
}

export function setSection(i: number) {
  dropRestore();
  rowArm.confirm = false;
  rowArm.id = '';
  const n = settingSections().length;
  app.setSec = ((i % n) + n) % n;
  app.setRow = 0;
  setNav.subStack = [];
}

export function settingsAct(id: SettingId | undefined, dir: number) {
  // dir: 0 = A / clic, -1 / +1 = izquierda / derecha
  if (id !== 'restore') dropRestore();
  if (id && dir === 0 && isSubmenuId(id)) { openSubmenu(id); return; }
  if (id === 'root' && dir === 0) void openLibrary();
  else if (id === 'rescan' && dir === 0) void rescan();
  else if (id === 'addgame' && dir === 0) openAdd();
  else if (id === 'hidden' && dir === 0) openHidden();
  else if (id === 'showhidden') {
    void patchConfig({ showHidden: !app.config.showHidden }).then(() => { markRefresh(); });
    blip(1320);
  }
  else if (id === 'theme') { void patchConfig({ theme: app.config.theme === 'dark' ? 'light' : 'dark' }); blip(1320); }
  else if (id === 'motion') { void patchConfig({ motionStyle: app.config.motionStyle === 'burbuja' ? 'cristal' : 'burbuja' }); blip(1320); }
  else if (id === 'view') toggleTitlesView();
  else if (id === 'shotsview') toggleShotsView();
  else if (id === 'shotsorder') { void patchConfig({ shotsOrder: app.config.shotsOrder === 'oldest' ? 'recent' : 'oldest' }); blip(1320); }
  else if (id === 'collstyle') { void patchConfig({ collectionsStyle: app.config.collectionsStyle === 'aurora' ? 'multi' : 'aurora' }); blip(1320); }
  else if (id === 'uihaptics') {
    const order = ['off', 'soft', 'normal'] as const;
    const cur = order.indexOf(app.config.uiHaptics ?? 'normal');
    const next = order[(cur + (dir < 0 ? order.length - 1 : 1)) % order.length];
    void patchConfig({ uiHaptics: next });
    if (next !== 'off') haptic.preview();
  }
  else if (id === 'padspeaker') {
    const next = !(app.config.padSpeaker ?? true);
    void patchConfig({ padSpeaker: next });
    haptic.confirm();
    if (next) playPadSpeaker('test', true);
  }
  else if (id === 'sound') { void patchConfig({ sound: !app.config.sound }); blip(1320); }
  else if (id === 'fullscreen') void toggleFullscreen();
  else if (id === 'monitor') { void refreshMonitor(dir || 1); blip(880); }
  else if (id === 'oncursor') { void patchConfig({ openOnCursor: !app.config.openOnCursor }); blip(1320); }
  else if (id === 'bgtray') { void patchConfig({ keepInTray: !app.config.keepInTray }); blip(1320); }
  else if (id === 'bgstart') { void patchConfig({ startWithWindows: !app.config.startWithWindows }); blip(1320); }
  // Botones de captura: A / clic espera el input; izquierda/derecha recorren unos cuantos de serie.
  else if (id === 'audioout') void switchAudio(dir || 1);
  else if (id === 'audiocombo') { if (dir === 0) startLearn('pad', 'audio'); else void patchConfig({ audioCombo: cycleIn(AUDIO_COMBO_PRESETS, app.config.audioCombo, dir) }); }
  else if (id === 'audiohotkey') { if (dir === 0) startLearn('key', 'audio'); else void patchConfig({ audioHotkey: cycleIn(AUDIO_HOTKEY_PRESETS, app.config.audioHotkey, dir) }); }
  else if (id === 'hotkey') { if (dir === 0) startLearn('key'); else void patchConfig({ captureHotkey: cycleIn(HOTKEY_PRESETS, app.config.captureHotkey, dir) }); }
  else if (id === 'combo') { if (dir === 0) startLearn('pad'); else void patchConfig({ captureCombo: cycleIn(COMBO_PRESETS, app.config.captureCombo, dir) }); }
  else if (id === 'mouse') { if (dir === 0) startLearn('mouse'); else void patchConfig({ captureMouse: cycleIn(MOUSE_PRESETS, app.config.captureMouse, dir) }); }
  else if (id === 'magpiebackend') {
    const next = app.config.magpieBackend === 'external' ? 'sidecar' : 'external';
    void patchConfig({ magpieBackend: next }).then(() => refreshMagpieStatus());
    blip(1320);
  }
  else if (id === 'magpie') { void patchConfig({ captureMagpie: app.config.captureMagpie === 'source' ? 'scaled' : 'source' }); blip(1320); }
  else if (id === 'magpieexe') void chooseMagpieExe(dir);
  else if (id === 'qmkey') { if (dir === 0) startLearn('key', 'overlay'); else void patchConfig({ overlayHotkey: cycleIn(OVERLAY_HOTKEY_PRESETS, app.config.overlayHotkey, dir) }); }
  else if (id === 'qmpad') { if (dir === 0) startLearn('pad', 'overlay'); else void patchConfig({ overlayCombo: cycleIn(OVERLAY_COMBO_PRESETS, app.config.overlayCombo, dir) }); }
  else if (id === 'qmmouse') { if (dir === 0) startLearn('mouse', 'overlay'); else void patchConfig({ overlayMouse: cycleIn(MOUSE_PRESETS, app.config.overlayMouse, dir) }); }
  else if (id === 'qmhold') {
    const ms = cycleIn(HOLD_CHOICES, app.config.overlayHoldForce ? app.config.overlayHoldMs : 0, dir || 1);
    void patchConfig(ms ? { overlayHoldForce: true, overlayHoldMs: ms } : { overlayHoldForce: false });
    blip(1320);
  }
  else if (id === 'qmpause') { void patchConfig({ overlayPause: !app.config.overlayPause }); blip(1320); }
  else if (id === 'capsound') { void patchConfig({ captureSound: !app.config.captureSound }); blip(1320); }
  else if (id === 'cappeek') { void patchConfig({ capturePeek: !app.config.capturePeek }); blip(1320); }
  else if (id === 'caponly') { void patchConfig({ captureOnlyGames: !app.config.captureOnlyGames }); blip(1320); }
  else if (id === 'caprumble') { void patchConfig({ captureRumble: !app.config.captureRumble }); blip(1320); }
  else if (id === 'update') void updateAct(dir);
  else if (id === 'tabdisc' && dir === 0) { // vuelve a la pantalla de conexión
    if (!armRow('tabdisc', 'Pulsa A otra vez para desconectar')) return;
    clearServer(); location.reload();
  }
  else if (id === 'minimize' && dir === 0) void backend.minimizeMain();
  else if (id === 'quit' && dir === 0) {
    if (!armRow('quit', 'Pulsa A otra vez para salir de la aplicación')) return;
    void quit();
  }
  else if (id === 'backup' && dir === 0) void createBackup();
  else if (id === 'backupmedia') { app.backupMedia = !app.backupMedia; blip(1320); }
  else if (id === 'restore' && dir === 0) void restoreBackup();
  else if (id === 'autobackup') { void patchConfig({ autoBackup: !app.config.autoBackup }); blip(1320); }
  else if (id === 'playtime_suspend') { void patchConfig({ playtimeIgnoreSuspend: !app.config.playtimeIgnoreSuspend }); blip(1320); }
  else if (id === 'playtime_idle') {
    const opts = [0, 30, 45, 60, 90, 120];
    const cur = opts.includes(app.config.playtimeIdleMinutes) ? app.config.playtimeIdleMinutes : 30;
    void patchConfig({ playtimeIdleMinutes: cycleIn(opts, cur, dir || 1) });
    blip(880);
  }
  else if (id === 'inputmouse') { void patchConfig({ inputMouse: !app.config.inputMouse }); blip(1320); }
  else if (id === 'inputkeys') { void patchConfig({ inputKeys: !app.config.inputKeys }); blip(1320); }
  else if (id === 'savesauto') { void patchConfig({ savesAuto: !app.config.savesAuto }); blip(1320); }
  else if (id === 'savesprelaunch') { void patchConfig({ savesPrelaunchSync: !app.config.savesPrelaunchSync }); blip(1320); }
  else if (id === 'liststalled') { void patchConfig({ listStalled: !app.config.listStalled }); blip(1320); }
  else if (id === 'liststalleddays') {
    // ‹ › de uno en uno (mantener pulsado acelera); A suma una semana y da la vuelta al llegar a 180.
    const d = app.config.listStalledDays;
    void patchConfig({ listStalledDays: dir ? Math.max(7, Math.min(180, d + dir)) : d >= 180 ? 7 : Math.min(180, d + 7) });
    blip(880);
  }
  else if (id === 'liststalledact') { void patchConfig({ listStalledAction: cycleIn(['ask', 'pending', 'dropped'] as Config['listStalledAction'][], app.config.listStalledAction, dir || 1) }); blip(1320); }
  else if (id === 'listautoplay') { void patchConfig({ listAutoPlay: !app.config.listAutoPlay }); blip(1320); }
  else if (id === 'ludusavi' && dir === 0) void updateManifestFromSettings();
  else if (id === 'savesscan' && dir === 0) void scanLibrarySavesFromSettings();
  else if (id === 'sgdbkey' && dir === 0) editSgdbKey();
  else if (id === 'igdbid' && dir === 0) editIgdbId();
  else if (id === 'igdbsecret' && dir === 0) editIgdbSecret();
  else if (id === 'sgdbauto') toggleSgdbAuto();
  else if (id === 'sgdbnow' && dir === 0) void sgdbAuto(true);
  else if (id === 'sgdbgame' && dir === 0) openSgdbTitles();
  else if (id === 'ntaccount' && dir === 0) void nintendoToggleAccount();
  else if (id === 'ntmin') nintendoCycleMin(dir);
  else if (id === 'ntimport' && dir === 0) void openNintendoImport();
  else if (id === 'ntalbum' && dir === 0) void albumAccountAct();
  else if (id === 'ntalbumkey' && dir === 0) albumEditKey();
  else if (id === 'ntalbumauto') albumToggleAuto();
  else if (id === 'ntalbumnow' && dir === 0) void albumSyncNow();
  else if (id && isReadingId(id)) readingAct(id, dir);
  else if (id && isConnId(id)) connAct(id, dir);
  else if (id && isDevicesId(id)) devicesAct(id, dir);
  else if (id && isGameModeId(id)) gameModeAct(id, dir);
  else if (id && isFgSettingId(id)) void fgSettingAct(id, dir);
  else if (id && isNexusSettingId(id)) nexusSettingAct(id, dir);
}

function overlayCmd(c: string) {
  switch (app.overlay) {
    case 'menu': menuCmd(c); return;
    case 'search': searchCmd(c); return;
    case 'gameset': gameSetCmd(c); return;
    case 'form': formCmd(c); return;
    case 'add': addCmd(c); return;
    case 'gdir': gdirCmd(c); return;
    case 'hidden': hiddenCmd(c); return;
    case 'ntimport': nintendoImportCmd(c); return;
    case 'moveto': moveCmd(c); return;
    case 'accent': accentCmd(c); return;
    case 'collform': collFormCmd(c); return;
    case 'picker': pickerCmd(c); return;
    case 'addcoll': addCollCmd(c); return;
    case 'sgdb': sgdbCmd(c); return;
    case 'phrases': phrasesCmd(c); return;
    case 'sgdbtitles': sgdbTitlesCmd(c); return;
    case 'saves': savesCmd(c); return;
    case 'library': libraryCmd(c); return;
    case 'status': statusBarCmd(c); return;
    case 'release': releaseCmd(c); return;
    case 'stalled': stalledCmd(c); return;
    case 'achievements': achievementsCmd(c); return;
    case 'copy': copyModalCmd(c); return;
  }
  // Los asistentes modales de Ajustes se llevan las órdenes mientras están abiertos.
  if (nexusWizardCmd(c)) return;
  if (wizardCmd(c)) return;
  // Menú (izquierda): arriba/abajo cambian de sección, derecha/A entran en la lista.
  // Lista (derecha): arriba/abajo recorren opciones; izquierda cambia el valor o, en acciones, vuelve al menú; B vuelve al menú.
  const rows = secRows();
  if (c === 'up' || c === 'down') dropRestore();
  if (setNav.zone === 'menu') {
    if (c === 'up') setSection(app.setSec - 1);
    else if (c === 'down') setSection(app.setSec + 1);
    else if (c === 'right' || c === 'a') setNav.zone = 'body';
    else if (c === 'lb' || c === 'lt') { setSection(app.setSec - 1); blip(700); }
    else if (c === 'rb' || c === 'rt') { setSection(app.setSec + 1); blip(700); }
    else if (c === 'b' || c === 'menu') closeSettings();
    if (c === 'up' || c === 'down') blip(880);
    return;
  }
  if (c === 'up' || c === 'down') { disarmConnections(); rowArm.confirm = false; rowArm.id = ''; }
  if (c === 'up') {
    if (app.setRow > 0) app.setRow--;
    else if (!setNav.subStack.length && app.setSec > 0) { setSection(app.setSec - 1); app.setRow = secRows().length - 1; }
  } else if (c === 'down') {
    if (app.setRow < rows.length - 1) app.setRow++;
    else if (!setNav.subStack.length && app.setSec < settingSections().length - 1) setSection(app.setSec + 1);
  }
  else if (c === 'lb' || c === 'lt') { setSection(app.setSec - 1); blip(700); }
  else if (c === 'rb' || c === 'rt') { setSection(app.setSec + 1); blip(700); }
  else if (c === 'left') { if (rowHasArrows(rows[app.setRow])) settingsAct(rows[app.setRow], -1); else if (setNav.subStack.length) popSubmenu(); else { dropRestore(); setNav.zone = 'menu'; } }
  else if (c === 'right') settingsAct(rows[app.setRow], 1);
  else if (c === 'a') settingsAct(rows[app.setRow], 0);
  else if (c === 'b') { if (setNav.subStack.length) popSubmenu(); else { dropRestore(); setNav.zone = 'menu'; } }
  else if (c === 'menu') closeSettings();
  if (c === 'up' || c === 'down') blip(880);
}

/* ---------- biblioteca ---------- */
/** Escanea y carga las colecciones (convirtiendo las sagas antiguas la primera vez). */
async function scanLib() {
  const lib = await backend.scan();
  await loadCollections(lib);
  return lib;
}

/** Antes de la biblioteca (o sin encontrarla): el asistente sale solo al arrancar y no se puede cerrar. */
async function libraryGate() {
  const info = await loadLibraryInfo();
  if (info && info.mode !== 'library') await openLibrary();
}

export async function rescan() {
  app.scanning = true;
  pendingRefresh = false; // este escaneo cubre lo pendiente; lo que llegue durante él se lanza al acabar
  toast('Buscando capturas…', 0);
  try {
    app.lib = await scanLib();
    const titles = app.lib.platforms.reduce((n, p) => n + p.titles.length, 0);
    toast(app.config.root ? `${titles} títulos encontrados` : 'Elige una carpeta para empezar');
    void autoListConsole();
    // calienta las portadas
    const covers = app.lib.platforms.flatMap((p) => p.titles.map((t) => t.cover ?? t.shots[0]?.path)).filter(Boolean) as string[];
    backend.prefetch(covers.slice(0, 300));
  } catch (e) {
    console.error(e);
    toast('Error al escanear la biblioteca');
  } finally {
    app.scanning = false;
  }
  app.fk = {};
  app.albumMode = 'none';
  app.homeSpace = null;
  app.p = 0; app.t = 0; app.s = 0;
  captureOrigin('');
  app.anim = '';
  app.view = 'home';
  app.animKey++;
  app.goff = 0;
  resetCounts();
  setFocus(defaultKey('home'));
  void sgdbAuto();
  void refreshAchievementsOverview();
  flushRefresh();
}

/** Reescanea sin perder el sitio: mantiene plataforma, título y captura seleccionados. */
let pendingRefresh = false;
export function flushRefresh() {
  if (pendingRefresh && !app.overlay && app.view !== 'viewer') void softRefresh();
}
const titleKey = (t: Title | undefined) => (t ? (t.gameId ?? t.dir ?? t.name) : '');

/**
 * Reescaneo suave: una sola pasada a la vez y las peticiones que llegan mientras tanto se juntan
 * en una más al terminar (una ráfaga de capturas no lanza varios escaneos del disco en paralelo).
 *   - con paneles abiertos o en el visor: queda pendiente y `flushRefresh` lo lanza al salir;
 *   - durante un `rescan` completo: queda pendiente y se lanza al acabar.
 * Quien hace `await softRefresh()` espera a una pasada que empezó después de su llamada.
 */
let refreshing: Promise<void> | null = null;
let refreshAgain = false;
export function softRefresh(): Promise<void> {
  if (app.scanning || app.overlay || app.view === 'viewer') { pendingRefresh = true; return refreshing ?? Promise.resolve(); }
  if (refreshing) { refreshAgain = true; return refreshing; }
  refreshing = (async () => {
    do {
      refreshAgain = false;
      pendingRefresh = false;
      await refreshOnce();
    } while (refreshAgain && !app.scanning && !app.overlay && app.view !== 'viewer');
    if (refreshAgain) pendingRefresh = true;
    refreshAgain = false;
  })().finally(() => { refreshing = null; });
  return refreshing;
}

async function refreshOnce() {
  let lib;
  try { lib = await scanLib(); } catch (e) { console.error(e); return; }
  // Lo que está abierto AHORA (el usuario pudo cambiar de categoría o de juego durante el escaneo),
  // resuelto por ids contra la biblioteca que aún está en memoria (a la que apuntan los índices).
  const old = app.lib;
  const pid = old.platforms[app.p]?.id;
  const statsCatId = app.statsCat >= 0 ? old.platforms[app.statsCat]?.id : undefined;
  const tkey = titleKey(old.platforms[app.p]?.titles[app.t]);
  const spath = app.cur.shots[app.s]?.path;
  // Los paneles abiertos sobre un juego guardan su índice en la lista: se reubican por id como `app.t`.
  // (Un escaneo lento, el del arranque, puede acabar con uno de ellos abierto.)
  const oldTitles = old.platforms[app.p]?.titles ?? [];
  const panels: [Overlay, () => number, (i: number) => void][] = [
    ['menu', () => app.menu.title, (i) => { app.menu.title = i; }],
    ['status', () => app.statusBar.title, (i) => { app.statusBar.title = i; }],
    ['release', () => rel.title, (i) => { rel.title = i; }],
    ['addcoll', () => app.addColl.ti, (i) => { app.addColl.ti = i; }],
    ['gameset', () => app.gameSet.title, (i) => { app.gameSet.title = i; }],
  ];
  const panelKeys = panels.map(([, get]) => titleKey(oldTitles[get()]));
  app.lib = lib;
  if (app.isAlbum) app.albumSnap = collectAlbumShots();
  const pi = lib.platforms.findIndex((p) => p.id === pid);
  app.p = pi < 0 ? 0 : pi;
  if (statsCatId !== undefined) {
    app.statsCat = lib.platforms.findIndex((p) => p.id === statsCatId);
  }
  const titles = lib.platforms[app.p]?.titles ?? [];
  const ti = titles.findIndex((t) => titleKey(t) === tkey);
  app.t = ti < 0 ? Math.min(app.t, Math.max(0, titles.length - 1)) : ti;
  if (spath) {
    const si = app.cur.shots.findIndex((s) => s.path === spath);
    app.s = si < 0 ? Math.min(app.s, Math.max(0, app.cur.shots.length - 1)) : si;
  }
  let lost = false;
  panels.forEach(([ov, , set], k) => {
    // El menú de capturas sobre Álbum o Colección no depende del índice de un título concreto.
    if (ov === 'menu' && app.menu.kind === 'shots' && (app.isAlbum || app.collOpen)) return;
    const key = panelKeys[k];
    const j = key ? titles.findIndex((t) => titleKey(t) === key) : -1;
    if (j >= 0) set(j);
    else if (app.overlay === ov || app.overlayStack.includes(ov)) lost = true;
  });
  if (lost) closeOverlay();
  if (ti < 0 && tkey && (app.view === 'detail' || app.view === 'evo' || (app.view === 'gstats' && app.gsScope === 'title') || (app.view === 'shots' && !app.isAlbum && !app.collOpen))) {
    go(titles.length ? 'titles' : 'home');
  } else if (app.view === 'titles') setFocus(validKey('titles', app.titlesTab === 'coll' ? app.focus : 'tit' + app.t) ?? defaultKey('titles'));
  else if (app.view === 'shots') setFocus(validKey('shots', 'shot' + app.s) ?? defaultKey('shots'));
  else if (app.view === 'detail') setFocus(validKey('detail', app.focus) ?? defaultKey('detail'));
  else if (app.view === 'home') setFocus(validKey('home', app.focus) ?? defaultKey('home'));
  if (relState.loaded) void reconcileWishlistWithLibrary();
  else if (app.view === 'stats' || app.view === 'evo' || app.view === 'achievements') setFocus(validKey(app.view, app.focus) ?? defaultKey(app.view));
  const covers = lib.platforms.flatMap((p) => p.titles.map((t) => t.cover ?? t.shots[0]?.path)).filter(Boolean) as string[];
  backend.prefetch(covers.slice(0, 300));
  // Juegos nuevos (añadidos o con su primera captura): sus grafismos de SteamGridDB.
  void sgdbAuto();
  void refreshAchievementsOverview();
  // Switch jugado en la consola: a «Jugando» en Mi lista.
  void autoListConsole();
}

function onBackendEvent(e: BackendEvent) {
  if (e.type === 'capture-saved') {
    toast(`Captura guardada: ${e.name}`, 2200);
    void softRefresh();
  } else if (e.type === 'pending-shots-synced') {
    void softRefresh();
  } else if (e.type === 'capture-error') {
    toast(e.message, 3600);
  } else if (e.type === 'audio-outputs') {
    app.audioOutputs = e.outputs;
  } else if (e.type === 'learn-pad') {
    onLearnPad(e.combo, e.connected, e.done);
  } else if (e.type === 'main-pad') {
    onMainPad(e);
  } else if (e.type === 'learn-key') {
    onLearnKey(e.key);
  } else if (e.type === 'game-started') {
    if (app.playing?.id !== e.id) app.playing = { id: e.id, since: Date.now() };
    syncQuiet();
    scheduleGoalNotice(e.id);
    pushQuickmenuContext(e.id);
  } else if (e.type === 'shots-trashed') {
    void softRefresh();
  } else if (e.type === 'magpie-status') {
    toast(e.message, e.error ? 4200 : 3200);
    if (!e.error && e.message.startsWith('Magpie: ')) {
      const summary = e.message.replace(/^Magpie: /, '');
      for (const p of app.lib.platforms) for (const t of p.titles) if (t.gameId === e.id) t.magpieSummary = summary;
      app.magpieTick++;
    }
  } else if (e.type === 'game-exited') {
    app.playing = null;
    syncQuiet();
    const endedTitle = app.lib.platforms.flatMap((p) => p.titles).find((x) => x.gameId === e.id || x.id === e.id);
    if (isClient() && endedTitle && installedHere(endedTitle)) {
      void syncNow();
    }
    const t = e.seconds >= 60 ? endedTitle : undefined;
    app.gain = t ? { id: e.id, seconds: e.seconds, secs: t.playSeconds, week: [...t.week], day: new Date().toDateString(), at: Date.now() } : null;
    toast(e.seconds >= 60 ? `Has jugado ${fmtDur(e.seconds)} a ${e.name}` : `${e.name} se ha cerrado`, 3200);
    void softRefresh();
  } else if (e.type === 'achievement-unlocked') {
    void refreshAchievementsOverview();
    if (achState.gameId && (app.view === 'detail' || app.overlay === 'achievements')) {
      void loadGameAchievements(achState.gameId);
    }
  }
}

export async function boot() {
  await initBackend();
  backend.onEvent(onBackendEvent);
  void refreshAudio();
  if (!IS_TABLET && !clientMode) backend.onFilesDropped(onFilesDropped); // soltar archivos no existe en la tablet ni en cliente remoto
  void listenSaves();
  const cfg = await backend.loadConfig();
  Object.assign(app.config, cfg);
  if (clientMode) {
    captureHostLocalCfg(cfg);
    await overlayLocalSettings();
  }
  try {
    for (const f of await backend.getFavorites()) app.favs.add(f);
  } catch { /* sin favoritas */ }
  try { app.fullscreen = await backend.isFullscreen(); } catch { /* */ }
  // Con la biblioteca del último escaneo se pinta ya, y el escaneo real (lento en disco duro) va detrás sin bloquear.
  let cached: Library | null = null;
  let fresh: Promise<void> = Promise.resolve();
  try { cached = (await backend.cachedScan?.()) ?? null; } catch (e) { console.error(e); }
  if (cached) {
    await loadCollections(cached);
    app.lib = cached;
    app.view = 'home';
    setFocus(defaultKey('home'));
    app.ready = true;
    void refreshAchievementsOverview();
    void ensureReleasesLoaded().then(() => void reconcileWishlistWithLibrary());
    fresh = softRefresh().catch(() => {});
  } else {
    await rescan();
    app.ready = true;
  }
  void libraryGate();
  void announceStartup().then(async (shown) => {
    if (!shown) await announceDue();
    // Con la biblioteca de la caché, los estados pueden estar desfasados: se espera al escaneo real. Nunca pisa los avisos de arriba.
    await fresh;
    void checkStalled();
  });
  // Comprobación silenciosa de actualizaciones unos segundos después de arrancar (solo en la app, no en el navegador).
  if (backend.isTauri) setTimeout(() => void checkUpdate(true), 8000);
  // Si hubo un reinicio de Windows pendiente tras instalar usbip-win2, reanuda el asistente de drivers automáticamente.
  if (!IS_TABLET) void checkNexusResumeOnBoot();
  setInterval(() => (app.now = new Date()), 20000);
}

/* ---------- entrada ---------- */
/** Aviso de semana nueva: A abre Estadísticas › Semana en la semana pasada; B lo descarta. */
export function openWeekNew() {
  closeWeek();
  app.statsTab = 'week';
  openStats();
  app.weekOff = -1;
}

/** Gancho del mando: con el aviso abierto en Inicio, A/B lo atienden y el resto no llega a la pantalla de debajo. */
function weekNewCmd(c: string): boolean {
  if (!wn.open || app.view !== 'home' || app.overlay || app.osk.open || app.audioMenu) return false;
  if (c === 'a') openWeekNew();
  else if (c === 'b') { closeWeek(); blip(520); }
  return true;
}

const HINT_KEYS = new Set(['a', 'b', 'x', 'y', 'lb', 'rb', 'lt', 'rt', 'view', 'menu']);

export function cmd(c: string) {
  // Mientras Ajustes espera un botón de captura, el mando y el teclado no navegan.
  if (app.learn) return;
  wake();
  app.inputAt = Date.now();
  if (HINT_KEYS.has(c)) app.hintPulse = { key: c, n: app.hintPulse.n + 1 };
  if (pairCmd(c)) return;
  if (conflictModal.open) { conflictModalCmd(c); return; }
  if (weekNewCmd(c)) return;
  if (app.audioMenu) { audioCmd(c); return; }
  if (app.osk.open) { oskCmd(c); return; }
  if (useCmd(c)) return;
  if (app.overlay) { overlayCmd(c); return; }
  if (app.view === 'releases' && c !== 'home' && handleReleasesCmd(c)) return;
  if (app.view === 'wishlist' && c !== 'home' && handleWishlistCmd(c)) return;
  if (listTab() && listCmd(c)) return;
  if (collTab() && collCmd(c)) return;
  if (c.startsWith('goal:')) { pickStreak(c.slice(5) as GoalKey); return; }
  if (c.startsWith('hgoal:')) { setHomeGoal(c.slice(6) as GoalKey); return; }
  if (c.startsWith('fy:')) {
    const ny = Number(c.slice(3));
    app.perDir = ny >= app.finYear ? 1 : -1;
    app.perKey++;
    app.finYear = ny;
    setFocus(defaultKey('stats'));
    sfx.page(app.perDir);
    return;
  }
  if (c.startsWith('pshift:')) { statsShift(+c.slice(7)); return; }
  if (c.startsWith('cat:')) { setStatsCat(+c.slice(4)); blip(700); return; }
  if (c.startsWith('sr:')) { runAct(c, undefined); return; }
  if (c.startsWith('stab:')) { setStatsTab(c.slice(5) as typeof app.statsTab); return; }
  // Píldoras de las pantallas (clic): cada una lleva su destino fijo.
  if (c.startsWith('gm:')) { setGsMetric(c.slice(3)); return; }
  if (c.startsWith('gp:')) { setGsPage(c.slice(3)); return; }
  if (c.startsWith('gcat:')) { gsGoCat(+c.slice(5)); return; }
  if (c.startsWith('ek:')) { setEvoKind(c.slice(3)); return; }
  if (c.startsWith('saga:')) { setSaga(+c.slice(5)); return; }
  if (c.startsWith('album:')) { setAlbumFilter(c.slice(6)); return; }
  if (c.startsWith('ahtab:')) { setAchHubTab(c.slice(6) as 'games' | 'recent' | 'rarest'); return; }
  if (c.startsWith('yc:')) { setYearCard(+c.slice(3)); return; }
  switch (c) {
    case 'left': move(-1, 0); break;
    case 'right': move(1, 0); break;
    case 'up': move(0, -1); break;
    case 'down': move(0, 1); break;
    case 'a':
      // En la última tarjeta del resumen anual, A cierra (como B).
      if (app.view === 'stats' && app.statsTab === 'year') { if (app.yearCard >= YEAR_CARDS - 1) back(); else yearStep(1); }
      else if (app.view !== 'viewer') activate(screenEl()?.querySelector<HTMLElement>('.fx.f')?.dataset.act); break;
    case 'b': back(); break;
    case 'home': goHome(); break;
    case 'lb': page(-1); break;
    case 'rb': page(1); break;
    case 'x':
      if (app.view === 'home' && app.focus.startsWith('rec')) {
        const r = app.recent[+app.focus.slice(3)];
        const t = r && app.lib.platforms[r.pi]?.titles[r.ti];
        if (t?.launchable) void playTitle(t); else bump(screenEl()?.querySelector('.fx.f'), 0, 0);
      } else if (app.view === 'gstats') {
        const t = app.gsScope === 'title' ? app.platform?.titles[app.t] : undefined;
        if (t?.launchable) void playTitle(t); else bump(screenEl()?.querySelector('.fx.f'), 0, 0);
      } else if (app.view === 'detail') {
        const t = app.platform?.titles[app.t];
        if (t?.launchable) void playTitle(t); else bump(screenEl()?.querySelector('.fx.f'), 0, 0);
      } else if (app.view === 'titles') {
        const t = app.platform?.titles[app.t];
        if (app.focus.startsWith('tit') && t?.launchable && app.tview.includes(app.t)) void playTitle(t);
        else if (app.catalogSearch && app.titlesTab === 'all') { setCatalogSearch(''); blip(520); }
        else bump(screenEl()?.querySelector('.fx.f'), 0, 0);
      } else if (app.view === 'achievements') {
        const act = screenEl()?.querySelector<HTMLElement>('.fx.f')?.dataset.act;
        if (act?.startsWith('ahgame:')) {
          const [, pi, ti] = act.split(':');
          app.p = +pi;
          openTitle(+ti, 'achievements');
        } else {
          bump(screenEl()?.querySelector('.fx.f'), 0, 0);
        }
      }
      else toggleFav();
      break;
    case 'lt': trigger(-1); break;
    case 'rt': trigger(1); break;
    // Chip del filtro activo en la barra de pestañas (clic).
    case 'nofilter': if (app.view === 'titles' && app.titleFilter !== 'all') setTitleFilter('all'); break;
    case 'view':
      if (app.view === 'shots') toggleShotsView();
      else if (app.view === 'viewer') toggleBare();
      else if (app.view === 'titles' && app.titlesTab === 'all') toggleTitlesView();
      else if (app.view === 'gstats') gsView();
      break;
    case 'y':
      if (app.view === 'titles') void searchTitles();
      else if (app.view === 'detail') {
        const t = app.platform?.titles[app.t];
        const playing = !!t?.gameId && app.playing?.id === t.gameId;
        if (t?.launchable && !playing && isClient() && !IS_TABLET && t.id && !t.members) {
          if (!installedHere(t) && (canCopyHere(t) || copying.id === t.id)) void openCopyModal(t.id, t.name);
          else if (installedHere(t)) void syncGameSave(t.id, t.name);
          else bump(screenEl()?.querySelector('.fx.f'), 0, 0);
        } else {
          bump(screenEl()?.querySelector('.fx.f'), 0, 0);
        }
      }
      else if (app.view === 'viewer') { app.vinfoMore = !app.vinfoMore; wake(); blip(700); }
      else if (app.view === 'shots') cycleSort();
      else if (app.view === 'stats') toggleStatsTab();
      // Centro de logros sin resumen (falló la carga): Y lo vuelve a pedir.
      else if (app.view === 'achievements' && !app.achOverview && !app.achOverviewLoading) { void refreshAchievementsOverview(); blip(880); }
      else if (app.view === 'streak') openStreakStats();
      else if (app.view === 'evo') openGameStats('title');
      else if (app.view === 'gstats') openGsYear();
      break;
    case 'menu':
      if (app.view === 'shots' || app.view === 'viewer') openShotMenu();
      else if (app.view === 'titles') openTitlesMenu();
      else if (app.view === 'detail') openGameSettings();
      else openSettings();
      break;
  }
}

const KEYS: Record<string, string> = {
  ArrowLeft: 'left', ArrowRight: 'right', ArrowUp: 'up', ArrowDown: 'down',
  Enter: 'a', ' ': 'a', Backspace: 'b', m: 'menu', M: 'menu',
  q: 'lb', Q: 'lb', e: 'rb', E: 'rb', x: 'x', X: 'x', y: 'y', Y: 'y',
  z: 'lt', Z: 'lt', c: 'rt', C: 'rt', v: 'view', V: 'view',
};

export function onKeyDown(e: KeyboardEvent) {
  notePointerOrKeyInput();
  if (learnKeydown(e)) return;
  if (e.key === 'F11') { e.preventDefault(); void toggleFullscreen(); return; }
  if (oskKeydown(e)) return;
  if (e.ctrlKey || e.altKey || e.metaKey) return;
  const tag = (e.target as HTMLElement | null)?.tagName;
  if (tag === 'INPUT' || tag === 'SELECT' || tag === 'TEXTAREA') {
    if (e.key === 'Escape' || (e.key === 'Enter' && tag === 'INPUT' && (e.target as HTMLElement).closest('.tsearch, .gsearch'))) { (e.target as HTMLElement).blur(); e.preventDefault(); }
    else if (e.key === 'ArrowDown' && tag === 'INPUT' && (e.target as HTMLElement).closest('.gsearch')) { (e.target as HTMLElement).blur(); e.preventDefault(); cmd('down'); }
    return;
  }
  if (app.view === 'viewer' && !app.overlay && !app.audioMenu && (e.key === '+' || e.key === '=' || e.key === '-')) {
    e.preventDefault();
    zoomView(e.key === '-' ? 0.8 : 1.25);
    return;
  }
  if (app.view === 'titles' && !app.overlay && !app.audioMenu && (e.key === '+' || e.key === '=' || e.key === '-')) {
    e.preventDefault();
    zoomTitles(e.key === '-' ? -1 : 1);
    return;
  }
  let m = KEYS[e.key];
  if (e.key === 'Escape') m = app.view === 'home' && !app.overlay ? 'menu' : 'b';
  if (!m) return;
  if (app.inputMode !== 'kbd') app.inputMode = 'kbd';
  e.preventDefault();
  // Tecla mantenida: solo repiten las direcciones y los gatillos (como en el mando); A/B no se saltan confirmaciones.
  if (e.repeat && !REPEAT.includes(m)) return;
  cmd(m);
}

const moved = makeMoved();
export function onScreenMove(e: MouseEvent) {
  if (app.view === 'viewer') wake();
  if (!moved(e)) return; // el ratón solo roba el foco si se mueve de verdad
  if (app.audioMenu) return;
  // En el carrusel el foco centra la portada: con el ratón sería un baile bajo el cursor (se navega con la rueda).
  if (app.view === 'titles' && app.config.titlesView !== 'grid') return;
  const f = (e.target as HTMLElement).closest<HTMLElement>('.fx');
  if (f && !f.classList.contains('f')) setFocus(f.dataset.k!, true);
}

/** Zona del visor (0 izquierda, 1 centro, 2 derecha) bajo el cursor. */
function viewerZone(e: MouseEvent) {
  const r = screenEl()?.getBoundingClientRect();
  if (!r || !r.width) return 1;
  const x = (e.clientX - r.left) / r.width;
  return x < 0.3 ? 0 : x > 0.7 ? 2 : 1;
}

export function onScreenClick(e: MouseEvent) {
  const t = e.target as HTMLElement;
  // Con el desplegable de audio abierto, un clic fuera solo lo cierra (no activa lo que haya debajo).
  if (app.audioMenu) { if (!t.closest('.aud')) closeAudioMenu(); return; }
  const f = t.closest<HTMLElement>('.fx');
  const h = t.closest<HTMLElement>('[data-hact]');
  // Una orden dentro de un elemento enfocable (las flechas del periodo en Estadísticas) gana a la del elemento:
  // si no, tocar la flecha solo lo enfocaba y en la tablet no había forma de cambiar de semana.
  if (h?.dataset.hact && (!f || f.contains(h))) { if (f) setFocus(f.dataset.k!); cmd(h.dataset.hact); return; }
  if (f) { setFocus(f.dataset.k!); activate(f.dataset.act); return; }
  const th = t.closest<HTMLElement>('.vthumb');
  if (th) { jumpViewer(+th.dataset.vi!); wake(); return; }
  // Visor: clic en el tercio izquierdo/derecho = anterior/siguiente sin ir a las flechas.
  if (app.view === 'viewer' && app.vz.k === 1 && performance.now() - goT > 400) { const z = viewerZone(e); if (z !== 1) stepViewer(z === 0 ? -1 : 1); }
  wake();
}

/** Doble clic en el centro del visor = favorita. */
export function onScreenDblClick(e: MouseEvent) {
  if (app.overlay || app.osk.open || app.audioMenu || app.view !== 'viewer' || performance.now() - goT < 400) return;
  if ((e.target as HTMLElement).closest('.vthumb,.hint,[data-hact]')) return;
  if (viewerZone(e) === 1) toggleFav();
}

/** Clic derecho: opciones del elemento (capturas/ficha) o, si no hay, volver/cerrar. */
function onContextMenu(e: MouseEvent) {
  e.preventDefault();
  if (IS_TABLET) return; // en la tablet la pulsación larga la decide startTouch
  if (app.osk.open || app.overlay || app.audioMenu) { cmd('b'); return; }
  const f = (e.target as HTMLElement).closest<HTMLElement>('.fx');
  if (f && app.view === 'shots') { setFocus(f.dataset.k!, true); cmd('menu'); return; }
  if (f && app.view === 'titles' && /^(tit|cl)\d/.test(f.dataset.k ?? '')) { setFocus(f.dataset.k!, true); cmd('menu'); return; }
  if (f && app.view === 'detail' && f.dataset.k !== 'play') { setFocus(f.dataset.k!); openGameSettings(); return; }
  cmd('b');
}

/** Botones laterales del ratón: atrás = volver, adelante = siguiente captura en el visor. */
function onMouseButton(e: MouseEvent) {
  if (e.button !== 3 && e.button !== 4) return;
  e.preventDefault();
  if (e.type !== 'mouseup') return;
  if (e.button === 3) cmd('b');
  else if (app.view === 'viewer' && !app.overlay && !app.osk.open) stepViewer(1);
}

/** Rueda: recorre carruseles, páginas, capturas y listas sin llevar el ratón a los bordes. */
let wheelAcc = 0, wheelT = 0, wheelH = false;
let zoomAcc = 0, zoomT = 0;
function onWheel(e: WheelEvent) {
  if (e.defaultPrevented) return;
  const horiz = (e.target as HTMLElement | null)?.closest?.('.its, .rtrack') as HTMLElement | null;
  if (horiz && horiz.scrollWidth > horiz.clientWidth) {
    const delta = e.deltaY || e.deltaX;
    if (delta) { horiz.scrollLeft += delta; e.preventDefault(); return; }
  }
  // Ctrl+rueda en la lista de juegos: tamaño de las portadas (arriba = más grandes).
  if (e.ctrlKey && app.view === 'titles' && !app.overlay && !app.osk.open && !app.audioMenu) {
    e.preventDefault();
    const now = performance.now();
    if (now - zoomT > 250) zoomAcc = 0;
    zoomT = now;
    zoomAcc += e.deltaMode === 1 ? e.deltaY * 40 : e.deltaY;
    if (Math.abs(zoomAcc) < 40) return;
    const d = -Math.sign(zoomAcc);
    zoomAcc = 0;
    zoomTitles(d);
    return;
  }
  if (e.ctrlKey || app.osk.open) return;
  e.preventDefault();
  if (app.audioMenu) { const d = Math.sign(e.deltaY); if (d) cmd(d > 0 ? 'down' : 'up'); return; }
  if (app.view === 'viewer' && !app.overlay) {
    // Acerca/aleja hacia el puntero.
    const fr = screenEl()?.querySelector<HTMLElement>('.vframe');
    if (!fr) return;
    wake();
    const r = fr.getBoundingClientRect(), s = r.width / fr.offsetWidth || 1;
    const dy = e.deltaMode === 1 ? e.deltaY * 40 : e.deltaY;
    zoomView(Math.exp(-dy * 0.002), (e.clientX - r.left - r.width / 2) / s, (e.clientY - r.top - r.height / 2) / s);
    return;
  }
  const now = performance.now();
  if (now - wheelT > 250) wheelAcc = 0;
  wheelT = now;
  const dy = e.deltaMode === 1 ? e.deltaY * 40 : e.deltaY;
  const dx = e.deltaMode === 1 ? e.deltaX * 40 : e.deltaX;
  wheelH = Math.abs(dx) > Math.abs(dy);
  wheelAcc += wheelH ? dx : dy;
  if (Math.abs(wheelAcc) < 40) return;
  const d = Math.sign(wheelAcc);
  wheelAcc = 0;
  if (app.overlay) { cmd(d > 0 ? 'down' : 'up'); return; }
  wake();
  switch (app.view) {
    case 'home': case 'detail': case 'evo': move(d, 0); break;
    case 'gstats': move(0, d); break;
    case 'stats': if (app.statsTab === 'days') move(d, 0); else move(0, d); break;
    case 'titles': {
      // Mi lista y Colecciones son carriles: el gesto horizontal recorre el carril y el vertical cambia de fila.
      const lc = wheelH ? (d > 0 ? 'right' : 'left') : (d > 0 ? 'down' : 'up');
      if (listTab()) { listCmd(lc); break; }
      if (collTab()) { collCmd(lc); break; }
      if (app.config.titlesView === 'grid') { titlesPage(d); break; }
      const np = viewPos(app.t) + d;
      if (np >= 0 && np <= app.tview.length - (IS_TABLET ? 1 : 0)) { setFocus('tit' + atPos(np)); blip(880); }
      break;
    }
    case 'shots': {
      // Desplaza la cuadrícula una fila; el foco no se toca (lo recoge el ratón al moverse).
      const L = curLayout();
      app.goff = Math.max(0, Math.min(app.goff + d * L.rowStep, Math.max(0, L.total - GRID_VIEW_H)));
      break;
    }
    case 'achievements': {
      const vp = screenEl()?.querySelector<HTMLElement>('.cvp');
      const pane = vp?.querySelector<HTMLElement>('.cpane');
      if (vp && pane) {
        const max = Math.max(0, pane.scrollHeight - vp.clientHeight);
        app.goff = Math.max(0, Math.min(max, app.goff + d * 110));
      }
      break;
    }
  }
}

export function startMouse() {
  // En fase de captura: al asignar el botón del ratón, ese clic no debe hacer nada más.
  for (const t of ['mousedown', 'mouseup', 'auxclick'] as const) window.addEventListener(t, (e) => { notePointerOrKeyInput(); learnMouse(e); }, true);
  window.addEventListener('contextmenu', onContextMenu);
  window.addEventListener('mouseup', onMouseButton);
  window.addEventListener('mousedown', onMouseButton);
  window.addEventListener('auxclick', (e) => { if (e.button === 3 || e.button === 4) e.preventDefault(); });
  window.addEventListener('wheel', (e) => { notePointerOrKeyInput(); onWheel(e); }, { passive: false });
  if (IS_TABLET) startTouch();
}

/** Tablet: arrastrar el dedo hace lo mismo que la rueda (carruseles, páginas, listas); en el visor, deslizar a
 *  un lado cambia de captura. Los paneles con desplazamiento propio (Ajustes, Partidas…) se mueven solos. */
// La rueda avanza un paso cada 40 px: con 1/3, un paso cada ~120 px de dedo.
const TOUCH_SLOP = 10, TOUCH_GAIN = 1 / 3, SWIPE_MIN = 70;
function scrollable(el: HTMLElement | null): boolean {
  for (; el && el !== document.body; el = el.parentElement) {
    const s = getComputedStyle(el);
    if (/(auto|scroll)/.test(s.overflowY) && el.scrollHeight > el.clientHeight + 1) return true;
    if (/(auto|scroll)/.test(s.overflowX) && el.scrollWidth > el.clientWidth + 1) return true;
  }
  return false;
}
/** Pulsación larga: el menú de acciones de lo que hay bajo el dedo (portada, captura, juego de la ficha). */
const LONG_MS = 500;
function longPress(t: HTMLElement) {
  if (app.osk.open || app.overlay || app.audioMenu) return false;
  const f = t.closest<HTMLElement>('.fx');
  if (app.view === 'viewer') { cmd('menu'); return true; }
  if (!f) return false;
  if (app.view === 'shots' || app.view === 'titles') { setFocus(f.dataset.k!, true); cmd('menu'); return true; }
  if (app.view === 'detail' && f.dataset.k !== 'play') { setFocus(f.dataset.k!); openGameSettings(); return true; }
  return false;
}
function startTouch() {
  document.body.style.touchAction = 'pan-x pan-y';
  let x0 = 0, y0 = 0, lx = 0, ly = 0, active = false, native = false, dragging = false;
  let lpT: ReturnType<typeof setTimeout> | undefined, lpAt = 0;
  const lpCancel = () => { clearTimeout(lpT); lpT = undefined; };
  // El clic que llega al soltar tras una pulsación larga no debe abrir además lo pulsado.
  window.addEventListener('click', (e) => {
    if (performance.now() - lpAt < 800) { e.stopPropagation(); e.preventDefault(); lpAt = 0; }
  }, true);
  // Visor: dos dedos amplian hacia su punto medio; con la imagen ampliada, un dedo la mueve.
  let pinchD = 0;
  const frame = () => {
    const fr = screenEl()?.querySelector<HTMLElement>('.vframe');
    if (!fr) return null;
    const r = fr.getBoundingClientRect();
    return { r, s: r.width / fr.offsetWidth || 1 };
  };
  const inViewer = () => app.view === 'viewer' && !app.overlay;
  window.addEventListener('touchstart', (e) => {
    lpCancel();
    if (e.touches.length === 2 && inViewer()) {
      const [a, c] = [e.touches[0], e.touches[1]];
      pinchD = Math.hypot(a.clientX - c.clientX, a.clientY - c.clientY);
      active = false;
      return;
    }
    if (e.touches.length !== 1) { active = false; return; }
    const t = e.touches[0];
    x0 = lx = t.clientX; y0 = ly = t.clientY;
    active = true; dragging = false;
    native = scrollable(e.target as HTMLElement | null);
    const tg = e.target as HTMLElement;
    lpT = setTimeout(() => {
      lpT = undefined;
      if (!active || dragging) return;
      if (longPress(tg)) { lpAt = performance.now(); navigator.vibrate?.(12); }
    }, LONG_MS);
  }, { passive: true });
  window.addEventListener('touchmove', (e) => {
    if (pinchD && e.touches.length === 2) {
      e.preventDefault();
      const [a, c] = [e.touches[0], e.touches[1]];
      const d = Math.hypot(a.clientX - c.clientX, a.clientY - c.clientY), g = frame();
      if (g && d > 0) {
        const cx = (a.clientX + c.clientX) / 2, cy = (a.clientY + c.clientY) / 2;
        zoomView(d / pinchD, (cx - g.r.left - g.r.width / 2) / g.s, (cy - g.r.top - g.r.height / 2) / g.s);
        wake();
      }
      pinchD = d;
      return;
    }
    if (!active || e.touches.length !== 1) { lpCancel(); return; }
    const t = e.touches[0];
    if (!dragging && Math.hypot(t.clientX - x0, t.clientY - y0) < TOUCH_SLOP) return;
    lpCancel();
    if (native) return;
    dragging = true;
    e.preventDefault();
    if (inViewer()) {
      // Ampliada: la imagen sigue al dedo. Sin ampliar: el cambio de captura se decide al soltar.
      if (app.vz.k > 1) {
        const g = frame(), s = g?.s ?? 1;
        app.vz.x += (t.clientX - lx) / s; app.vz.y += (t.clientY - ly) / s;
        clampPan(); wake();
      }
      lx = t.clientX; ly = t.clientY;
      return;
    }
    const dx = lx - t.clientX, dy = ly - t.clientY;
    lx = t.clientX; ly = t.clientY;
    e.target?.dispatchEvent(new WheelEvent('wheel', {
      deltaX: dx * TOUCH_GAIN, deltaY: dy * TOUCH_GAIN, clientX: t.clientX, clientY: t.clientY, bubbles: true, cancelable: true,
    }));
  }, { passive: false });
  window.addEventListener('touchend', (e) => {
    lpCancel();
    if (e.touches.length < 2) pinchD = 0;
    if (!active) return;
    active = false;
    if (native || !dragging || !inViewer() || app.vz.k > 1) return;
    const t = e.changedTouches[0];
    const dx = t.clientX - x0, dy = t.clientY - y0;
    if (Math.abs(dx) > SWIPE_MIN && Math.abs(dx) > Math.abs(dy) * 1.5) cmd(dx < 0 ? 'right' : 'left');
  }, { passive: true });
}

/* ---------- mando ---------- */
const held: Record<string, { t0: number; last: number }> = {};
const REPEAT = ['up', 'down', 'left', 'right', 'lb', 'rb', 'lt', 'rt'];

const PAD_KEYS = ['a', 'b', 'x', 'y', 'lb', 'rb', 'lt', 'rt', 'view', 'menu', 'up', 'down', 'left', 'right'] as const;

/** Histéresis de gatillos LT / RT para evitar pulsaciones fantasma por desgaste mecánico. */
const triggerState = { lt: false, rt: false };
/** Filtros de stick con histéresis y bloqueo de rebote (snapback) independientes para WebView2 y Rust. */
const webStick = createStickFilter();
const rustStick = createStickFilter();
/** Estado XInput / DualSense enviado desde Rust (`pad.rs`) para que el mando funcione sin depender de WebView2. */
const rustPad = { connected: false, focused: false, buttons: 0, lx: 0, ly: 0, rx: 0, ry: 0 };

function onMainPad(e: { connected: boolean; focused: boolean; buttons: number; lx: number; ly: number; rx: number; ry: number }) {
  rustPad.connected = e.connected;
  rustPad.focused = e.focused;
  rustPad.buttons = e.buttons;
  rustPad.lx = e.lx;
  rustPad.ly = e.ly;
  rustPad.rx = e.rx;
  rustPad.ry = e.ry;
  if (e.connected && !app.padConnected) app.padConnected = true;
}

/** Estado combinado de todos los mandos conectados: vale cualquiera, aunque se desconecte uno o entre otro. */
function padState(pads: Gamepad[], now: number): Record<string, boolean> {
  const st: Record<string, boolean> = {};
  let maxLtVal = 0, maxRtVal = 0;
  let webLx = 0, webLy = 0;
  for (const p of pads) {
    const vLt = p.buttons[6]?.value ?? (p.buttons[6]?.pressed ? 1 : 0);
    const vRt = p.buttons[7]?.value ?? (p.buttons[7]?.pressed ? 1 : 0);
    if (vLt > maxLtVal) maxLtVal = vLt;
    if (vRt > maxRtVal) maxRtVal = vRt;
    const ax = p.axes || [];
    const x = ax[0] ?? 0, y = ax[1] ?? 0;
    if (x * x + y * y > webLx * webLx + webLy * webLy) { webLx = x; webLy = y; }
  }
  // Histéresis: se activa al superar 0.50 y se desarma solo al bajar de 0.20
  if (maxLtVal >= 0.50) triggerState.lt = true;
  else if (maxLtVal < 0.20) triggerState.lt = false;

  if (maxRtVal >= 0.50) triggerState.rt = true;
  else if (maxRtVal < 0.20) triggerState.rt = false;

  // En el visor con zoom, el stick izquierdo se usa para panorámica analógica continua,
  // por lo que las direcciones digitales de cruceta quedan reservadas a los botones físicos (12-15).
  const inViewerZoom = app.view === 'viewer' && app.vz.k > 1 && !app.overlay && !app.osk.open && !app.learn && !app.audioMenu;

  const wsd = webStick.update(webLx, webLy, pads.length > 0 && !inViewerZoom, now);
  for (const p of pads) {
    const B = (i: number) => !!p.buttons[i]?.pressed;
    const s: Record<string, boolean> = {
      a: B(0), b: B(1), x: B(2), y: B(3), lb: B(4), rb: B(5),
      lt: triggerState.lt, rt: triggerState.rt,
      view: B(8), menu: B(9),
      up: B(12) || wsd.up,
      down: B(13) || wsd.down,
      left: B(14) || wsd.left,
      right: B(15) || wsd.right,
    };
    for (const k of PAD_KEYS) st[k] = st[k] || s[k];
  }
  if (rustPad.connected && rustPad.focused) {
    const b = rustPad.buttons;
    const sd = rustStick.update(rustPad.lx, rustPad.ly, !inViewerZoom, now);
    const s: Record<string, boolean> = {
      a: (b & 0x1000) !== 0, b: (b & 0x2000) !== 0, x: (b & 0x4000) !== 0, y: (b & 0x8000) !== 0,
      lb: (b & 0x0100) !== 0, rb: (b & 0x0200) !== 0,
      lt: (b & 0x10000) !== 0, rt: (b & 0x20000) !== 0,
      view: (b & 0x0020) !== 0, menu: (b & 0x0010) !== 0,
      up: (b & 0x0001) !== 0 || sd.up,
      down: (b & 0x0002) !== 0 || sd.down,
      left: (b & 0x0004) !== 0 || sd.left,
      right: (b & 0x0008) !== 0 || sd.right,
    };
    for (const k of PAD_KEYS) st[k] = st[k] || s[k];
  } else {
    rustStick.reset();
  }
  // Bloqueo ortogonal para cruceta/stick en menús: si llegan vertical y horizontal a la vez (diagonal involuntaria
  // al pulsar rápido abajo/arriba o izq/der), se conserva el eje ya activo y se descarta el perpendicular.
  const hasV = !!(st.up || st.down);
  const hasH = !!(st.left || st.right);
  if (hasV && hasH) {
    const heldH = !!(held.left || held.right);
    const heldV = !!(held.up || held.down);
    if (heldH && !heldV) {
      st.up = false;
      st.down = false;
    } else {
      st.left = false;
      st.right = false;
    }
  }
  return st;
}

/** Desplazamiento analógico del stick izquierdo con zona muerta radial (0.18). */
function leftStick(pads: Gamepad[]): { x: number; y: number } {
  let vx = 0, vy = 0;
  for (const p of pads) {
    const x = p.axes?.[0] ?? 0;
    const y = p.axes?.[1] ?? 0;
    if (x * x + y * y > vx * vx + vy * vy) { vx = x; vy = y; }
  }
  if (rustPad.connected && rustPad.focused) {
    const x = rustPad.lx, y = rustPad.ly;
    if (x * x + y * y > vx * vx + vy * vy) { vx = x; vy = y; }
  }
  const mag = Math.hypot(vx, vy);
  const DEAD = 0.18;
  if (mag < DEAD) return { x: 0, y: 0 };
  const scale = (mag - DEAD) / (1 - DEAD) / mag;
  return { x: vx * scale, y: vy * scale };
}

/** Eje vertical del stick derecho de los mandos conectados (el de mayor recorrido), con zona muerta; -1 = arriba. */
function rightStickY(pads: Gamepad[]): number {
  let v = 0;
  for (const p of pads) {
    const a = p.axes?.[3] ?? 0;
    if (Math.abs(a) > Math.abs(v)) v = a;
  }
  if (rustPad.connected && rustPad.focused && Math.abs(rustPad.ry) > Math.abs(v)) {
    v = rustPad.ry;
  }
  const DEAD = 0.25;
  return Math.abs(v) < DEAD ? 0 : Math.sign(v) * ((Math.abs(v) - DEAD) / (1 - DEAD));
}

let lastPoll = 0;
/** Instante del último paso de tamaño con el stick derecho (0 = suelto). */
let stickZ = 0;
function poll(t: number) {
  const dt = Math.min(64, t - lastPoll);
  lastPoll = t;
  // Se programa el siguiente fotograma antes de nada: un error en un comando no debe parar el mando para siempre.
  // Sin foco (con el juego delante, por ejemplo) no se atiende el mando: basta con mirar cuatro veces por segundo.
  const docFocused = typeof document === 'undefined' || document.hasFocus();
  const hasFocus = docFocused || rustPad.focused;
  if (hasFocus) requestAnimationFrame(poll);
  else setTimeout(() => requestAnimationFrame(poll), 250);
  let pads: Gamepad[] = [];
  try {
    const raw = navigator.getGamepads ? navigator.getGamepads() : null;
    if (raw) {
      for (let i = 0; i < raw.length; i++) {
        const g = raw[i];
        if (g && g.connected && !(rustPad.connected && isRustManagedPad(g.id, g.mapping)) && g.mapping === 'standard') pads.push(g);
      }
    }
  } catch { pads = []; }
  const hasPad = pads.length > 0 || rustPad.connected;
  if (app.padConnected !== hasPad) app.padConnected = hasPad;
  if (!hasPad || !hasFocus) {
    // Sin mandos o sin foco en la ventana se olvida lo pulsado: no se ejecutan comandos en segundo plano.
    for (const k in held) delete held[k];
    triggerState.lt = false;
    triggerState.rt = false;
    webStick.reset();
    rustStick.reset();
    return;
  }
  const st = padState(pads, t);
  // Visor: el stick derecho acerca (arriba) o aleja (abajo) de forma continua.
  if (app.view === 'viewer' && !app.overlay && !app.osk.open && !app.learn && !app.audioMenu) {
    const ay = rightStickY(pads);
    if (ay) zoomView(Math.exp(-ay * dt * 0.0022));
    if (app.vz.k > 1) {
      const ls = leftStick(pads);
      if (ls.x || ls.y) panViewContinuous(ls.x, ls.y, dt);
    }
  }
  // Lista de juegos: el stick derecho cambia el tamaño de las portadas por pasos (arriba = más grandes), con repetición lenta.
  if (app.view === 'titles' && !app.overlay && !app.osk.open && !app.learn && !app.audioMenu) {
    const ay = rightStickY(pads);
    if (!ay) stickZ = 0;
    else if (!stickZ || t - stickZ > 480) { notePadInput(); const first = !stickZ; stickZ = t; zoomTitles(-Math.sign(ay), first); }
  } else stickZ = 0;
  const inMenu = !!(app.overlay || app.audioMenu || app.osk.open);
  const delay = repeatDelay(inMenu);
  const isPsPad = () => app.psPad || pads.some((g) => /dualsense|dualshock|054c|sony|playstation|wireless controller/i.test(g.id));
  for (const k of PAD_KEYS) {
    if (st[k]) {
      notePadInput();
      const padKind = isPsPad() ? 'ps' : 'xbox';
      if (app.inputMode !== padKind) app.inputMode = padKind;
      try {
        if (!held[k]) { held[k] = { t0: t, last: t }; cmd(k); }
        else if (REPEAT.includes(k) && t - held[k].t0 > delay && t - held[k].last > repeatInterval(t - held[k].t0, inMenu)) { held[k].last = t; cmd(k); }
      } catch (e) { console.error(e); }
    } else delete held[k];
  }
}

/** Con una partida en marcha y el visor sin foco (detrás del juego) se paran las animaciones: no hay nadie mirando y
 *  cada fotograma pintado le quita GPU al juego. Al volver al visor siguen donde estaban. */
function syncQuiet() {
  if (typeof document === 'undefined') return;
  document.documentElement.classList.toggle('quieto', !!app.playing && !document.hasFocus());
}

export function startGamepad() {
  requestAnimationFrame(poll);
  window.addEventListener('focus', syncQuiet);
  window.addEventListener('blur', syncQuiet);
  window.addEventListener('gamepadconnected', () => toast('Mando conectado'));
  window.addEventListener('gamepaddisconnected', () => toast('Mando desconectado'));
  window.addEventListener('blur', () => {
    for (const k in held) delete held[k];
    triggerState.lt = false;
    triggerState.rt = false;
    webStick.reset();
    rustStick.reset();
  });
  // Al volver a la ventana se reescanea: así una portada nueva o cambiada a mano actualiza su acento automático.
  // Al volver a la ventana se reescanea, pero como mucho una vez por minuto (la biblioteca puede tener miles de capturas en disco duro).
  let lastFocusScan = 0;
  window.addEventListener('focus', () => {
    // Durante una partida no se lee la biblioteca (está en un disco duro y competiría con el juego): al acabar ya se refresca.
    if (app.playing || app.scanning || Date.now() - lastFocusScan < 60_000) return;
    lastFocusScan = Date.now();
    pendingRefresh = true; flushRefresh();
  });
}


/** Avisos del núcleo al arrancar (base de datos que no se pudo abrir, restauración aplicada). true = se mostró alguno. */
async function announceStartup(): Promise<boolean> {
  try {
    const list = await backend.startupNotices();
    if (!list.length) return false;
    const err = list.find((n) => n.kind === 'error');
    // Un error de la base (nada se guardaría) se deja bastante tiempo; se toca el aviso para quitarlo.
    toast((err ?? list[0]).message, err ? 20000 : 6000);
    if (err) console.error(err.message);
    return true;
  } catch { return false; }
}

/** Al arrancar: si hay frases pendientes de repaso, un aviso (se repasan desde Ajustes › Lectura o la ficha del juego). */
async function announceDue() {
  if (!backend.isTauri) return;
  try {
    const { invoke } = await import('./ipc');
    const n = await invoke<number>('phrases_due_count', { gameId: null });
    if (n > 0) toast(`Tienes ${n} ${n === 1 ? 'frase' : 'frases'} para repasar (Ajustes › Lectura)`, 4200);
  } catch { /* sin glosario todavia */ }
}
