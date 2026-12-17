// «Ajustes del juego»: hoja lateral sobre la ficha con pestañas (Start, Y, clic derecho o Ajustes).
// Cada fila ejecuta la acción a través de `menuAct`; Magpie, «Mover a otra categoría» y «Quitar» se resuelven aquí.
import { app, type GameSetState, type GameTab, type MenuItem } from './store.svelte';
import { IS_TABLET } from './backend';
import { blip } from './sound';
import { confirmTwice } from './confirm';
import { ICON } from './icons';
import { canResume, closeGamePanel, closeOverlay, MAGPIE_ORDER, menuAct, pushOverlay, setMagpie, streamTitle } from './controller.svelte';
import { canCopyHere, installedHere, isClient } from './clientgames';
import { copying, openCopyModal, syncPullSave, syncPushSave } from './clientsync.svelte';
import { cycleGameFgEngine, fgGame, fgGameAct, fgGameRows, loadGameFg } from './framegen.svelte';
import { cycleGamePadMode, loadGamePad, padGameAct, padGameRows } from './nexus.svelte';
import type { Title } from './types';

export { copying };

export const GAME_TABS: Array<[GameTab, string, string]> = [
  ['fic', 'Ficha', ICON.card],
  ['jug', 'Jugar', ICON.play],
  ['dat', 'Datos y gestión', ICON.import],
];

/** Texto de ayuda cuando no hay una descripción más concreta de la fila. */
export const TAB_HELP: Record<GameTab, string> = {
  fic: 'Estado, colecciones, fecha, imágenes y color de esta ficha.',
  jug: 'Opciones al lanzar el juego desde este equipo.',
  dat: 'Partidas, capturas, lectura y gestión en la biblioteca.',
};

/** Filas de una pestaña según el tipo de juego y si es PC o tablet. */
export function gameTabItems(t: Title | undefined, tab: GameTab): MenuItem[] {
  if (!t) return [];
  const isNovel = !!t.gameId && (app.platform?.id === 'jvn' || app.platform?.id === 'vn' || app.platform?.icon === 'vn');
  const manualExe = t.launchable && t.source === 'manual' && !!t.gameId;
  const items: MenuItem[] = [];
  if (tab === 'fic') {
    if (!t.members && t.id) items.push('status', 'addcoll', 'release');
    items.push('sgdb', 'accent', 'reload');
  } else if (tab === 'jug') {
    if (canResume(t.gameId)) items.push('closegame');
    if (t.launchable && !!t.gameId && !t.members && !IS_TABLET && !isClient()) items.push('framegen', 'padmode');
    if (manualExe) items.push('magpie');
    if (manualExe && !IS_TABLET && !isClient()) items.push('setexe', 'setdir');
    if (isClient() && !IS_TABLET && t.id && t.gameId && !t.members) {
      if ((canCopyHere(t) && !installedHere(t)) || copying.id === t.id) items.push('copyhere');
      if (installedHere(t)) items.push('streamplay', 'syncpull', 'syncpush');
    }
  } else {
    if (t.gameId && !t.members) items.push('saves');
    if (isNovel) items.push('phrases');
    if (t.hasFolder && !IS_TABLET && !isClient()) items.push('folder');
    if (app.config.root && t.dir && !IS_TABLET && !isClient()) items.push('addshots');
    if (t.gameId && t.removable && !t.members && app.config.platforms.length > 1) items.push('category');
    items.push(t.hidden ? 'unhide' : 'hide');
    if (t.removable) items.push('remove');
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
  app.gameSet = { title: app.t, tab, inRows: true, row: 0, list: '', lrow: 0, confirm: false };
  if (t.launchable && t.gameId && !t.members && !IS_TABLET && !isClient()) {
    void loadGameFg(t.gameId, true);
    void loadGamePad(t.gameId, true);
  }
  pushOverlay('gameset');
  blip(1320);
}

export function selectTab(tab: GameTab) {
  const g = app.gameSet;
  if (g.tab === tab) return;
  g.tab = tab; g.inRows = true; g.row = 0; g.list = ''; g.confirm = false;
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

/** Rellena `app.menu` como lo hacía la ficha y delega en `menuAct`. */
function viaMenu(item: MenuItem, confirm = false) {
  app.menu = { kind: 'detail', title: app.gameSet.title, row: 0, items: [], confirm };
  void menuAct(item);
}

export function gameSetAct(item: MenuItem) {
  const g = app.gameSet;
  const t = curTitle();
  if (!t) return;
  if (item === 'framegen') {
    g.list = 'framegen';
    g.lrow = 0;
    fgGame.advOpen = false;
    void loadGameFg(t.gameId, true);
    blip(1320);
  } else if (item === 'padmode') {
    g.list = 'padmode';
    g.lrow = 0;
    void loadGamePad(t.gameId, true);
    blip(1320);
  } else if (item === 'magpie') {
    g.list = 'magpie';
    g.lrow = Math.max(0, MAGPIE_ORDER.indexOf(t.magpieMode ?? 'off'));
    blip(1320);
  } else if (item === 'category') {
    g.list = 'category'; g.lrow = 0;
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

/** Otras categorías a las que se puede mover el juego. */
export const otherPlatforms = () => app.config.platforms.filter((p) => p.id !== app.platform?.id);

const fgSubOf = (list: GameSetState['list']): 'ls' | 'opti' | 'compat' | undefined =>
  list === 'framegen_ls' ? 'ls' : list === 'framegen_opti' ? 'opti' : list === 'framegen_compat' ? 'compat' : undefined;

export function gameSetListAct(i: number, dir = 0) {
  const g = app.gameSet;
  const t = curTitle();
  if (!t) return;
  if (g.list === 'framegen' || g.list === 'framegen_ls' || g.list === 'framegen_opti' || g.list === 'framegen_compat') {
    const sub = fgSubOf(g.list);
    const rows = fgGameRows(sub);
    const row = rows[i];
    if (!row || row.disabled) return;
    if (dir === 0 && (row.id === 'sub_fg_ls' || row.id === 'sub_fg_opti' || row.id === 'sub_fg_compat')) {
      g.list = row.id === 'sub_fg_ls' ? 'framegen_ls' : row.id === 'sub_fg_opti' ? 'framegen_opti' : 'framegen_compat';
      g.lrow = 0;
      blip(1320);
      return;
    }
    void fgGameAct(t, row.id, dir).then(() => {
      const nextLen = fgGameRows(sub).length;
      if (g.lrow >= nextLen) g.lrow = Math.max(0, nextLen - 1);
    });
  } else if (g.list === 'padmode') {
    const rows = padGameRows();
    const row = rows[i];
    if (!row) return;
    void padGameAct(t, row.id, dir).then(() => {
      const nextLen = padGameRows().length;
      if (g.lrow >= nextLen) g.lrow = Math.max(0, nextLen - 1);
    });
  } else if (g.list === 'magpie') {
    void setMagpie(t, MAGPIE_ORDER[i]);
    g.list = '';
  } else if (g.list === 'category') {
    const p = otherPlatforms()[i];
    if (p) viaMenu(`cat:${p.id}`);
  }
}

export function gameSetCmd(c: string) {
  const g = app.gameSet;
  if (c === 'menu') { closeOverlay(); blip(520); return; }
  if (g.list === 'framegen' || g.list === 'framegen_ls' || g.list === 'framegen_opti' || g.list === 'framegen_compat') {
    const sub = fgSubOf(g.list);
    const rows = fgGameRows(sub);
    const n = rows.length;
    const cur = rows[g.lrow];
    const back = () => { g.list = sub ? 'framegen' : ''; g.lrow = 0; blip(520); };
    if (c === 'up') { g.lrow = Math.max(0, g.lrow - 1); blip(880); }
    else if (c === 'down') { g.lrow = Math.min(Math.max(0, n - 1), g.lrow + 1); blip(880); }
    else if (c === 'left' || c === 'right') {
      const dir = c === 'left' ? -1 : 1;
      if (cur?.kind === 'cycle') gameSetListAct(g.lrow, dir);
      else if (cur?.kind === 'toggle' && dir > 0) gameSetListAct(g.lrow, 0);
      else if (c === 'left') back();
    }
    else if (c === 'a') gameSetListAct(g.lrow, 0);
    else if (c === 'b') back();
    return;
  }
  if (g.list === 'padmode') {
    const rows = padGameRows();
    const n = rows.length;
    const cur = rows[g.lrow];
    if (c === 'up') { g.lrow = Math.max(0, g.lrow - 1); blip(880); }
    else if (c === 'down') { g.lrow = Math.min(Math.max(0, n - 1), g.lrow + 1); blip(880); }
    else if (c === 'left' || c === 'right') {
      const dir = c === 'left' ? -1 : 1;
      if (cur?.kind === 'cycle') gameSetListAct(g.lrow, dir);
      else if (c === 'left') { g.list = ''; blip(520); }
    }
    else if (c === 'a') gameSetListAct(g.lrow, 0);
    else if (c === 'b') { g.list = ''; blip(520); }
    return;
  }
  if (g.list) {
    const n = g.list === 'magpie' ? MAGPIE_ORDER.length : otherPlatforms().length;
    if (c === 'up') { g.lrow = Math.max(0, g.lrow - 1); blip(880); }
    else if (c === 'down') { g.lrow = Math.min(n - 1, g.lrow + 1); blip(880); }
    else if (c === 'a') gameSetListAct(g.lrow);
    else if (c === 'b' || c === 'left') { g.list = ''; blip(520); }
    return;
  }
  const rows = rowsOf();
  if (c === 'lb' || c === 'lt') { stepTab(-1); return; }
  if (c === 'rb' || c === 'rt') { stepTab(1); return; }
  if (c === 'up') { g.row = Math.max(0, g.row - 1); g.confirm = false; blip(880); }
  else if (c === 'down') { g.row = Math.min(rows.length - 1, g.row + 1); g.confirm = false; blip(880); }
  else if (c === 'left' || c === 'right') {
    const dir = c === 'left' ? -1 : 1;
    if (rows[g.row] === 'magpie') cycleMagpie(dir);
    else if (rows[g.row] === 'framegen') cycleGameFgEngine(curTitle(), dir);
    else if (rows[g.row] === 'padmode') void cycleGamePadMode(curTitle(), dir);
    else stepTab(dir);
  }
  else if (c === 'a') { if (rows[g.row]) gameSetAct(rows[g.row]); }
  else if (c === 'b') { closeOverlay(); blip(520); }
}
