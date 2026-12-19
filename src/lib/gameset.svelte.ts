// «Ajustes del juego»: hoja lateral sobre la ficha con 4 categorías fijas, controles directos y subcategorías.
// Cada fila ejecuta la acción a través de `menuAct`, `fgGameAct`, `padGameAct` o navega a su subcategoría.
import { app, type GameSubList, type GameTab, type MenuItem } from './store.svelte';
import { IS_TABLET } from './backend';
import { blip } from './sound';
import { confirmTwice } from './confirm';
import { ICON } from './icons';
import { canResume, closeGamePanel, closeOverlay, cycleReaderMode, MAGPIE_ORDER, menuAct, pushOverlay, setMagpie, streamTitle } from './controller.svelte';
import { canCopyHere, installedHere, isClient } from './clientgames';
import { copying, openCopyModal, syncPullSave, syncPushSave } from './clientsync.svelte';
import { fgGame, fgGameAct, fgGameRows, loadGameFg, type FgGameRow, type FgGameRowId } from './framegen.svelte';
import { loadGamePad, padGame, padGameAct, padGameRows, type PadGameRow, type PadGameRowId } from './nexus.svelte';
import type { Title } from './types';

export { copying };

export type GameRowId =
  | MenuItem
  | 'fg:engine'
  | 'fg:mode'
  | 'fg:fpscap'
  | 'pad:mode'
  | 'pad:haptics'
  | 'pad:triggers'
  | 'pad:gyro_dsu'
  | 'reader:mode'
  | 'sub:arte'
  | 'sub:fg_ls'
  | 'sub:fg_opti'
  | 'sub:fg_compat'
  | 'sub:pad_adv'
  | 'sub:launch'
  | 'sub:gestion';

export const GAME_TABS: Array<[GameTab, string, string]> = [
  ['fic', 'Ficha', ICON.card],
  ['img', 'Imagen', ICON.fg],
  ['pad', 'Mando', ICON.pad],
  ['dat', 'Datos', ICON.import],
];

/** Texto de ayuda cuando no hay una descripción más concreta de la fila. */
export const TAB_HELP: Record<GameTab, string> = {
  fic: 'Estado, colecciones, fecha y arte de esta ficha.',
  img: 'Frame Generation, escalado Magpie y ajustes avanzados de imagen.',
  pad: 'Modo DualSense, Audio Haptics, gatillos adaptativos y giroscopio.',
  dat: 'Partidas, capturas, lanzamiento y gestión en la biblioteca.',
};

const PAD_INLINE_IDS = new Set<PadGameRowId>(['mode', 'haptics', 'triggers', 'gyro_dsu']);

const canConfigurePcGame = (t: Title | undefined) =>
  !!t && t.launchable && !!t.gameId && !t.members && !IS_TABLET && !isClient();

const hasLaunchOptions = (t: Title | undefined): boolean => {
  if (!t || t.members) return false;
  if (!IS_TABLET && !isClient() && t.source !== 'emulator') return true;
  if (isClient() && !IS_TABLET && t.id && t.gameId) {
    if ((canCopyHere(t) && !installedHere(t)) || copying.id === t.id) return true;
    if (installedHere(t)) return true;
  }
  return false;
};

/** Filas de la subcategoría de Arte e imágenes. */
export const arteSubItems = (): MenuItem[] => ['sgdb', 'accent', 'reload'];

/** Filas de la subcategoría de Lanzamiento y red. */
export function launchSubItems(t: Title | undefined): MenuItem[] {
  if (!t || t.members) return [];
  const manualExe = t.launchable && t.source === 'manual' && !!t.gameId;
  const items: MenuItem[] = [];
  if (!IS_TABLET && !isClient() && t.source !== 'emulator') {
    items.push('setexe', 'setsteam');
    if (manualExe && t.launcher !== 'Steam') items.push('setdir');
  }
  if (isClient() && !IS_TABLET && t.id && t.gameId) {
    if ((canCopyHere(t) && !installedHere(t)) || copying.id === t.id) items.push('copyhere');
    if (installedHere(t)) items.push('streamplay', 'syncpull', 'syncpush');
  }
  return items;
}

/** Filas de la subcategoría de Gestión en la biblioteca. */
export function gestionSubItems(t: Title | undefined): MenuItem[] {
  if (!t) return [];
  const items: MenuItem[] = [];
  if (t.gameId && t.removable && !t.members && app.config.platforms.length > 1) items.push('category');
  items.push(t.hidden ? 'unhide' : 'hide');
  if (t.removable) items.push('remove');
  return items;
}

/** Filas de las subcategorías de Frame Generation (1 solo nivel, sin perder ninguna opción). */
export function fgSubRows(list: 'fg_ls' | 'fg_opti' | 'fg_compat'): FgGameRow[] {
  const base = fgGameRows();
  if (list === 'fg_ls') {
    const extras = base.filter((r) => r.id === 'perf' || r.id === 'switch_ls');
    return [...extras, ...fgGameRows('ls')];
  }
  if (list === 'fg_opti') {
    const actions = base.filter((r) => r.id === 'opti_install' || r.id === 'opti_repair' || r.id === 'opti_uninstall');
    return [...actions, ...fgGameRows('opti')];
  }
  return fgGameRows('compat');
}

/** Filas de la subcategoría avanzada de Mando (háptica fina, Bluetooth y diagnóstico). */
export function padAdvRows(): PadGameRow[] {
  return padGameRows().filter((r) => !PAD_INLINE_IDS.has(r.id));
}

/** Filas principales de cada una de las 4 pestañas. */
export function gameTabItems(t: Title | undefined, tab: GameTab): GameRowId[] {
  if (!t) return [];
  const isNovel = !!t.gameId && (app.platform?.id === 'jvn' || app.platform?.id === 'vn' || app.platform?.icon === 'vn');
  const manualExe = t.launchable && t.source === 'manual' && !!t.gameId;
  const pcGame = canConfigurePcGame(t);
  const items: GameRowId[] = [];

  if (tab === 'fic') {
    if (canResume(t.gameId)) items.push('closegame');
    if (!t.members && t.id) items.push('status', 'addcoll', 'release');
    if (app.platform?.id === 'jvn' && !t.members && !IS_TABLET && !isClient()) items.push('reader:mode');
    items.push('sub:arte');
  } else if (tab === 'img') {
    if (pcGame) {
      void fgGame.tick;
      const fgRows = fgGameRows();
      const fgOn = (fgGame.overview?.pref.engine ?? 'off') !== 'off';
      items.push('fg:engine');
      if (fgRows.some((r) => r.id === 'mode')) items.push('fg:mode');
      if (fgRows.some((r) => r.id === 'fpscap')) items.push('fg:fpscap');
      if (manualExe) items.push('magpie');
      if (fgOn || fgGame.overview?.manifest) {
        items.push('sub:fg_ls');
        if (!(fgGame.overview?.isEmulator ?? false)) items.push('sub:fg_opti');
        items.push('sub:fg_compat');
      }
    } else if (manualExe) {
      items.push('magpie');
    }
  } else if (tab === 'pad') {
    if (pcGame) {
      void padGame.tick;
      const pRows = padGameRows();
      items.push('pad:mode');
      if (pRows.some((r) => r.id === 'haptics')) items.push('pad:haptics');
      if (pRows.some((r) => r.id === 'triggers')) items.push('pad:triggers');
      if (pRows.some((r) => r.id === 'gyro_dsu')) items.push('pad:gyro_dsu');
      items.push('sub:pad_adv');
    }
  } else {
    if (t.gameId && !t.members) items.push('saves');
    if (isNovel) items.push('phrases');
    if (t.hasFolder && !IS_TABLET && !isClient()) items.push('folder');
    if (app.config.root && t.dir && !IS_TABLET && !isClient()) items.push('addshots');
    if (hasLaunchOptions(t)) items.push('sub:launch');
    if (gestionSubItems(t).length > 0) items.push('sub:gestion');
  }

  return items;
}

/** Solo las pestañas que tienen opciones para este juego. */
export const visibleTabs = (t: Title | undefined) =>
  GAME_TABS.filter(([k]) => gameTabItems(t, k).length > 0);

const curTitle = () => app.platform?.titles[app.gameSet.title];
const rowsOf = () => gameTabItems(curTitle(), app.gameSet.tab);

export function openGameSettings() {
  const t = app.platform?.titles[app.t];
  if (!t) return;
  const tab = visibleTabs(t)[0]?.[0] ?? 'fic';
  app.gameSet = { title: app.t, tab, inRows: true, row: 0, list: '', lrow: 0, savedRow: 0, confirm: false };
  if (canConfigurePcGame(t)) {
    void loadGameFg(t.gameId, true);
    void loadGamePad(t.gameId, true);
  }
  pushOverlay('gameset');
  blip(1320);
}

export function selectTab(tab: GameTab) {
  const g = app.gameSet;
  if (g.tab === tab && !g.list) return;
  g.tab = tab;
  g.inRows = true;
  g.row = 0;
  g.list = '';
  g.lrow = 0;
  g.confirm = false;
}

export function stepTab(dir: -1 | 1) {
  const tabs = visibleTabs(curTitle());
  if (tabs.length <= 1) return;
  const cur = tabs.findIndex(([k]) => k === app.gameSet.tab);
  const next = tabs[(cur + dir + tabs.length) % tabs.length]?.[0];
  if (!next || next === app.gameSet.tab) return;
  selectTab(next);
  blip(700);
}

export function cycleMagpie(dir: -1 | 1) {
  const t = curTitle();
  if (!t?.gameId) return;
  const cur = Math.max(0, MAGPIE_ORDER.indexOf(t.magpieMode ?? 'off'));
  const next = MAGPIE_ORDER[(cur + dir + MAGPIE_ORDER.length) % MAGPIE_ORDER.length];
  void setMagpie(t, next);
}

/** Otras categorías a las que se puede mover el juego. */
export const otherPlatforms = () => app.config.platforms.filter((p) => p.id !== app.platform?.id);

/** Rellena `app.menu` como lo hacía la ficha y delega en `menuAct`. */
function viaMenu(item: MenuItem, confirm = false) {
  app.menu = { kind: 'detail', title: app.gameSet.title, row: 0, items: [], confirm };
  void menuAct(item);
}

export function openSubList(sub: GameSubList) {
  const g = app.gameSet;
  if (!g.list) g.savedRow = g.row;
  g.list = sub;
  g.lrow = 0;
  g.confirm = false;
  const t = curTitle();
  if (t && (sub === 'fg_ls' || sub === 'fg_opti' || sub === 'fg_compat')) void loadGameFg(t.gameId, true);
  if (t && sub === 'pad_adv') void loadGamePad(t.gameId, true);
  blip(1320);
}

export function gameSetBack() {
  const g = app.gameSet;
  g.confirm = false;
  if (g.list === 'category') {
    g.list = 'gestion';
    g.lrow = 0;
    blip(520);
    return;
  }
  if (g.list) {
    g.list = '';
    const maxRow = Math.max(0, rowsOf().length - 1);
    g.row = Math.min(maxRow, g.savedRow ?? g.row);
    blip(520);
    return;
  }
  closeOverlay();
  blip(520);
}

function actMenuItem(item: MenuItem) {
  const g = app.gameSet;
  const t = curTitle();
  if (!t) return;
  if (item === 'category') {
    g.list = 'category';
    g.lrow = 0;
    g.confirm = false;
    blip(1320);
  } else if (item === 'copyhere') {
    closeOverlay();
    void openCopyModal(t.id!, t.name);
  } else if (item === 'streamplay') {
    closeOverlay();
    void streamTitle(t);
  } else if (item === 'syncpull') {
    void syncPullSave(t.id!, t.name);
  } else if (item === 'syncpush') {
    void syncPushSave(t.id!, t.name);
  } else if (item === 'closegame') {
    void closeGamePanel(g);
  } else if (item === 'remove') {
    if (!confirmTwice(g)) return;
    viaMenu('remove', true);
  } else {
    viaMenu(item);
  }
}

export function isInlineCycleRow(item: GameRowId | undefined): boolean {
  return (
    item === 'fg:engine' ||
    item === 'fg:mode' ||
    item === 'fg:fpscap' ||
    item === 'magpie' ||
    item === 'pad:mode' ||
    item === 'pad:haptics' ||
    item === 'pad:triggers' ||
    item === 'pad:gyro_dsu' ||
    item === 'reader:mode'
  );
}

export function gameSetAct(item: GameRowId, dir = 0) {
  const g = app.gameSet;
  const t = curTitle();
  if (!t) return;

  if (item.startsWith('sub:')) {
    openSubList(item.slice(4) as GameSubList);
    return;
  }
  if (item === 'fg:engine' || item === 'fg:mode' || item === 'fg:fpscap') {
    const fgId = item.slice(3) as FgGameRowId;
    void fgGameAct(t, fgId, dir || 1).then(() => {
      const nextLen = rowsOf().length;
      if (g.row >= nextLen) g.row = Math.max(0, nextLen - 1);
    });
    return;
  }
  if (item === 'pad:mode' || item === 'pad:haptics' || item === 'pad:triggers' || item === 'pad:gyro_dsu') {
    const padId = item.slice(4) as PadGameRowId;
    void padGameAct(t, padId, dir || 1).then(() => {
      const nextLen = rowsOf().length;
      if (g.row >= nextLen) g.row = Math.max(0, nextLen - 1);
    });
    return;
  }
  if (item === 'magpie') {
    cycleMagpie(dir < 0 ? -1 : 1);
    return;
  }
  if (item === 'reader:mode') {
    void cycleReaderMode(dir < 0 ? -1 : 1);
    return;
  }

  actMenuItem(item as MenuItem);
}

export function gameSetListAct(i: number, dir = 0) {
  const g = app.gameSet;
  const t = curTitle();
  if (!t) return;

  if (g.list === 'fg_ls' || g.list === 'fg_opti' || g.list === 'fg_compat') {
    const rows = fgSubRows(g.list);
    const row = rows[i];
    if (!row || row.disabled) return;
    void fgGameAct(t, row.id, dir).then(() => {
      const nextLen = fgSubRows(g.list as 'fg_ls' | 'fg_opti' | 'fg_compat').length;
      if (g.lrow >= nextLen) g.lrow = Math.max(0, nextLen - 1);
    });
  } else if (g.list === 'pad_adv') {
    const rows = padAdvRows();
    const row = rows[i];
    if (!row) return;
    void padGameAct(t, row.id, dir).then(() => {
      const nextLen = padAdvRows().length;
      if (g.lrow >= nextLen) g.lrow = Math.max(0, nextLen - 1);
    });
  } else if (g.list === 'arte') {
    const it = arteSubItems()[i];
    if (it) actMenuItem(it);
  } else if (g.list === 'launch') {
    const it = launchSubItems(t)[i];
    if (it) actMenuItem(it);
  } else if (g.list === 'gestion') {
    const it = gestionSubItems(t)[i];
    if (it) actMenuItem(it);
  } else if (g.list === 'category') {
    const p = otherPlatforms()[i];
    if (p) viaMenu(`cat:${p.id}`);
  }
}

function subListCount(): number {
  const g = app.gameSet;
  const t = curTitle();
  if (g.list === 'fg_ls' || g.list === 'fg_opti' || g.list === 'fg_compat') return fgSubRows(g.list).length;
  if (g.list === 'pad_adv') return padAdvRows().length;
  if (g.list === 'arte') return arteSubItems().length;
  if (g.list === 'launch') return launchSubItems(t).length;
  if (g.list === 'gestion') return gestionSubItems(t).length;
  if (g.list === 'category') return otherPlatforms().length;
  return 0;
}

export function gameSetCmd(c: string) {
  const g = app.gameSet;
  if (c === 'menu') { closeOverlay(); blip(520); return; }

  if (g.list) {
    const n = subListCount();
    if (c === 'up') { g.lrow = Math.max(0, g.lrow - 1); g.confirm = false; blip(880); }
    else if (c === 'down') { g.lrow = Math.min(Math.max(0, n - 1), g.lrow + 1); g.confirm = false; blip(880); }
    else if (c === 'left' || c === 'right') {
      const dir = c === 'left' ? -1 : 1;
      if (g.list === 'fg_ls' || g.list === 'fg_opti' || g.list === 'fg_compat') {
        const cur = fgSubRows(g.list)[g.lrow];
        if (cur?.kind === 'cycle') gameSetListAct(g.lrow, dir);
      } else if (g.list === 'pad_adv') {
        const cur = padAdvRows()[g.lrow];
        if (cur?.kind === 'cycle') gameSetListAct(g.lrow, dir);
      }
    }
    else if (c === 'a') gameSetListAct(g.lrow, 0);
    else if (c === 'b') gameSetBack();
    return;
  }

  const rows = rowsOf();
  if (c === 'lb' || c === 'lt') { stepTab(-1); return; }
  if (c === 'rb' || c === 'rt') { stepTab(1); return; }
  if (c === 'up') { g.row = Math.max(0, g.row - 1); g.confirm = false; blip(880); }
  else if (c === 'down') { g.row = Math.min(Math.max(0, rows.length - 1), g.row + 1); g.confirm = false; blip(880); }
  else if (c === 'left' || c === 'right') {
    const dir = c === 'left' ? -1 : 1;
    const cur = rows[g.row];
    if (isInlineCycleRow(cur)) gameSetAct(cur, dir);
    else stepTab(dir);
  }
  else if (c === 'a') { if (rows[g.row]) gameSetAct(rows[g.row], 0); }
  else if (c === 'b') gameSetBack();
}
