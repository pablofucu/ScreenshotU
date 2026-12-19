// Acciones de usuario añadidas sobre el controlador: asistente «Añadir juego», juegos ocultos, importar y mover
// capturas, selección múltiple y selector de color de acento. Usa las funciones del controlador (toast, refrescos...).
import { app, type FormKind, type MenuItem, type MoveTarget } from './store.svelte';
import { backend, IS_TABLET } from './backend';
import { addLocal, isClient, matchTitle } from './clientgames';
import { blip, sfx } from './sound';
import { confirmTwice } from './confirm';
import { openOsk } from './osk.svelte';
import { RAINBOW } from './icons';
import { accentForHue, hueOf, inkDark } from './oklch';
import {
  back, closeOverlay, go, haptic, leaveGoneGame, markRefresh, popOverlay, pushOverlay, setFocus, softRefresh, toast, toastErr, hideToast,
} from './controller.svelte';
import type { HiddenEntry, NewGame, Shot, Title } from './types';

export const curTitle = (): Title | undefined => app.collTitle ?? app.platform?.titles[app.t];
const isImagePath = (p: string) => /\.(png|jpe?g|webp)$/i.test(p);
const baseName = (p: string) => (p.split(/[\\/]/).pop() ?? '').replace(/\.[^.]+$/, '').replace(/[_]+/g, ' ').trim();
const shortFile = (p: string) => p.split(/[\\/]/).pop() ?? p;

/** Sustituye un título de la biblioteca en memoria (sin volver a escanear). */
export function patchTitle(pi: number, ti: number, patch: Partial<Title>) {
  app.lib = {
    ...app.lib,
    platforms: app.lib.platforms.map((p, i) => (i !== pi ? p : { ...p, titles: p.titles.map((t, j) => (j === ti ? { ...t, ...patch } : t)) })),
  };
}

/* ------------------------------------------------------------------ */
/* Asistente «Añadir juego»                                             */
/* ------------------------------------------------------------------ */
export const ADD_ITEMS = ['exe', 'emu', 'dir', 'captures'] as const;
export type AddItem = (typeof ADD_ITEMS)[number];
let addPlatformHint: string | undefined;

/** `platformId`: plataforma sugerida (la de la lista desde la que se abre). */
export function openAdd(platformId?: string) {
  addPlatformHint = platformId;
  app.addRow = 0;
  pushOverlay('add');
  blip(1320);
}

export function addAct(i: number) {
  const it = ADD_ITEMS[i];
  if (it === 'dir') void openGameDir();
  else openForm(it === 'emu' ? 'emu' : it === 'captures' ? 'captures' : 'exe');
}

export function addCmd(c: string) {
  const n = ADD_ITEMS.length;
  if (c === 'up') { app.addRow = Math.max(0, app.addRow - 1); blip(880); }
  else if (c === 'down') { app.addRow = Math.min(n - 1, app.addRow + 1); blip(880); }
  else if (c === 'a') addAct(app.addRow);
  else if (c === 'b' || c === 'menu') { popOverlay(); blip(520); }
}

/* ---- formulario ---- */
export type FormRow = 'exe' | 'rom' | 'name' | 'args' | 'platform' | 'hero' | 'logo' | 'cover' | 'save';
const ART: FormRow[] = ['hero', 'logo', 'cover'];
export const isArtRow = (r: FormRow) => ART.includes(r);
export function formRows(kind: FormKind = app.form.kind): FormRow[] {
  if (kind === 'emu') return ['exe', 'rom', 'name', 'args', 'platform', ...ART, 'save'];
  if (kind === 'captures') return ['name', 'platform', ...ART, 'save'];
  return ['exe', 'name', 'args', 'platform', ...ART, 'save'];
}

export function openForm(kind: FormKind) {
  const plats = app.config.platforms;
  const hint = addPlatformHint && plats.some((p) => p.id === addPlatformHint) ? addPlatformHint : undefined;
  // Un emulador es de Switch salvo que se añada desde la lista de otra plataforma que no sea la de PC.
  const want = kind === 'emu' ? (hint && hint !== 'pc' ? hint : 'switch') : (hint ?? 'pc');
  app.form = {
    kind, exe: '', rom: '', name: '', args: kind === 'emu' ? '"{rom}"' : '',
    platform: plats.find((p) => p.id === want)?.id ?? plats[0]?.id ?? 'pc', nameTouched: false, hero: '', logo: '', cover: '',
  };
  app.formRow = 0;
  pushOverlay('form');
  blip(1320);
}

function cycleIn<T>(list: T[], cur: T, d: number): T {
  const i = Math.max(0, list.indexOf(cur));
  return list[(i + d + list.length) % list.length];
}

export async function formAct(row: number, dir: number) {
  const id = formRows()[row];
  const f = app.form;
  if (id === 'exe' && dir === 0) {
    const r = await backend.pickFile('exe');
    if (r) { f.exe = r; if (!f.nameTouched && f.kind === 'exe') f.name = baseName(r); }
  } else if (id === 'rom' && dir === 0) {
    const r = await backend.pickFile('rom');
    if (r) { f.rom = r; if (!f.nameTouched) f.name = baseName(r); }
  } else if (id === 'name' && dir === 0) {
    openOsk({ label: 'Nombre del juego', value: f.name, capitalize: true, hint: 'El nombre decide la carpeta de capturas', onDone: (v) => { f.name = v.trim(); f.nameTouched = true; } });
  } else if (id === 'args' && dir === 0) {
    openOsk({ label: 'Argumentos', value: f.args, maxLen: 200, onDone: (v) => { f.args = v; } });
  } else if (id === 'platform') {
    f.platform = cycleIn(app.config.platforms.map((p) => p.id), f.platform, dir || 1);
    blip(880);
  } else if ((id === 'hero' || id === 'logo' || id === 'cover') && dir === 0) {
    const r = await backend.pickFile('image');
    if (r) f[id] = r;
  } else if (id === 'save' && dir === 0) {
    await saveForm();
  }
}

/** X sobre una fila: quita el valor. */
function clearRow(row: number) {
  const f = app.form;
  const id = formRows()[row];
  if (isArtRow(id)) f[id as 'hero' | 'logo' | 'cover'] = '';
  else if (id === 'exe') f.exe = '';
  else if (id === 'rom') f.rom = '';
  else if (id === 'name') { f.name = ''; f.nameTouched = false; }
  else if (id === 'args') f.args = '';
  blip(520);
}

/** Evita que una segunda pulsación de A repita una operación que aún está esperando al núcleo. */
const busyOps = new Set<string>();
async function once(id: string, fn: () => Promise<void>) {
  if (busyOps.has(id)) return;
  busyOps.add(id);
  try { await fn(); } finally { busyOps.delete(id); }
}

const saveForm = () => once('saveForm', saveFormRun);
async function saveFormRun() {
  const f = app.form;
  if ((f.kind === 'exe' || f.kind === 'emu') && !f.exe) { toast(f.kind === 'emu' ? 'Elige primero el emulador' : 'Elige primero el ejecutable'); return; }
  if (f.kind === 'emu' && !f.rom) { toast('Elige la ROM o el juego'); return; }
  if (!f.name.trim()) { toast('Escribe un nombre'); return; }
  if ((f.hero || f.logo || f.cover || f.kind === 'captures') && !app.config.root) { toast('Elige primero la carpeta de la biblioteca', 3200); return; }
  const kind: NewGame['kind'] = f.kind === 'emu' ? 'emulator' : f.kind;
  if (isClient() && (kind === 'exe' || kind === 'emulator')) { await saveLocal(kind, f.name.trim()); return; }
  try {
    const rep = await backend.addGame({
      kind, name: f.name.trim(), exe: f.exe, args: f.args, rom: f.rom, platform: f.platform,
      hero: f.hero, logo: f.logo, cover: f.cover,
    });
    app.overlay = ''; app.overlayStack = [];
    toast(`«${f.name.trim()}» añadido${rep.notes.length ? ' · ' + rep.notes[0] : ''}`, rep.notes.length ? 4200 : 1800);
    await refreshAfterAdd(f.platform, f.name.trim());
  } catch (e) {
    toastErr('No se pudo guardar', e, 3600);
  }
}

let localMatchKey = '';
let localMatchAt = 0;

/** PC cliente: el juego se instala aquí y se casa con un título del host de esa misma categoría (o el host lo crea). */
async function saveLocal(kind: 'exe' | 'emulator', name: string) {
  const f = app.form;
  try {
    const cands = await matchTitle(f.platform, name, kind === 'emulator' ? f.rom : f.exe);
    // Steam o ejecutable exacto (≥ 95) se vinculan solos; coincidencia parcial de carpeta/nombre (85-94) pide confirmar.
    const exact = cands.find((c) => c.score >= 95) ?? null;
    const maybe = exact ? null : (cands.find((c) => c.score >= 85) ?? null);
    let hit = exact;
    if (maybe) {
      const key = `${f.platform}|${name}|${maybe.id}`;
      if (localMatchKey !== key || performance.now() - localMatchAt > 6000) {
        localMatchKey = key;
        localMatchAt = performance.now();
        toast(`Coincide con «${maybe.name}» en el PC principal. Pulsa Guardar otra vez para vincularlo`, 5200);
        blip(520);
        return;
      }
      hit = maybe;
      localMatchKey = '';
    }
    await addLocal({ gameId: hit?.id ?? null, platform: f.platform, name: hit?.name ?? name, kind, exe: f.exe, args: f.args, rom: f.rom });
    app.overlay = ''; app.overlayStack = [];
    toast(hit ? `«${hit.name}» instalado en este equipo` : `«${name}» añadido al PC principal e instalado aquí`, 2600);
    await refreshAfterAdd(f.platform, hit?.name ?? name);
  } catch (e) {
    toastErr('No se pudo guardar', e, 3600);
  }
}

/** Reescanea y, si se está en una lista de títulos, deja el foco en el juego recién añadido. */
async function refreshAfterAdd(platformId: string, name: string) {
  markRefresh();
  await softRefresh();
  if (app.view !== 'titles') return;
  const pi = app.lib.platforms.findIndex((p) => p.id === platformId);
  if (pi < 0) return;
  const ti = app.lib.platforms[pi].titles.findIndex((t) => t.name.toLowerCase() === name.toLowerCase());
  if (ti >= 0) { app.p = pi; setFocus('tit' + ti); }
}

let discardAt = 0;
/** Cierra un panel con datos sin guardar solo si se pulsa B dos veces seguidas. */
export function closeOrConfirm(dirty: boolean) {
  if (dirty && performance.now() - discardAt > 3000) {
    discardAt = performance.now();
    toast('Pulsa B otra vez para descartar los cambios');
    return;
  }
  discardAt = 0;
  popOverlay();
  blip(520);
}

export function formCmd(c: string) {
  const n = formRows().length;
  if (c === 'up') { app.formRow = Math.max(0, app.formRow - 1); blip(880); }
  else if (c === 'down') { app.formRow = Math.min(n - 1, app.formRow + 1); blip(880); }
  else if (c === 'left') void formAct(app.formRow, -1);
  else if (c === 'right') void formAct(app.formRow, 1);
  else if (c === 'a') void formAct(app.formRow, 0);
  else if (c === 'x') clearRow(app.formRow);
  else if (c === 'b' || c === 'menu') {
    const f = app.form;
    closeOrConfirm(!!(f.exe || f.rom || f.args || f.hero || f.logo || f.cover || f.nameTouched));
  }
}

/* ---- carpeta con muchos juegos: asistente por subcarpetas ---- */
export type GdirRow = 'exe' | 'name' | 'platform' | 'add' | 'skip' | 'finish';
export const GDIR_ROWS: GdirRow[] = ['exe', 'name', 'platform', 'add', 'skip', 'finish'];

/** Ejecutable elegido de una subcarpeta ('' si no hay). */
export const gdirExe = (it: { exes: string[]; sel: number; custom: string }) => (it.sel >= 0 ? it.exes[it.sel] ?? '' : it.custom);

export async function openGameDir() {
  const dir = await backend.pickFolder('Carpeta con tus juegos (una subcarpeta por juego)');
  if (!dir) return;
  app.gdir = { loading: true, dir, items: [], i: 0, row: 0, added: 0, known: 0, empty: 0 };
  pushOverlay('gdir');
  blip(1320);
  try {
    const r = await backend.scanGamesDir(dir);
    if (!r.candidates.length) {
      if (app.overlay === 'gdir') popOverlay();
      toast(r.known ? 'Todos los juegos de esa carpeta ya estaban añadidos' : 'No he encontrado ejecutables en las subcarpetas', 3600);
      return;
    }
    const plat = app.config.platforms.find((p) => p.id === 'pc')?.id ?? app.config.platforms[0]?.id ?? 'pc';
    app.gdir = {
      loading: false, dir, i: 0, row: 0, added: 0, known: r.known, empty: r.empty,
      items: r.candidates.map((c) => ({ folder: c.folder, exes: c.exes, sel: 0, custom: '', name: c.name, platform: plat })),
    };
  } catch (e) {
    if (app.overlay === 'gdir') popOverlay();
    toastErr('No se pudo abrir la carpeta', e, 3600);
  }
}

/** Termina el asistente: cierra y refresca la biblioteca si se añadió algo. */
async function finishGameDir() {
  const n = app.gdir.added;
  app.overlay = ''; app.overlayStack = [];
  if (!n) { toast('No se añadió ningún juego'); return; }
  toast(`${n} ${n === 1 ? 'juego añadido' : 'juegos añadidos'}`, 2400);
  markRefresh();
  await softRefresh();
}

const gdirAdd = () => once('gdirAdd', gdirAddRun);
async function gdirAddRun() {
  const g = app.gdir;
  const it = g.items[g.i];
  const exe = gdirExe(it);
  if (!exe) { toast('Elige el ejecutable'); return; }
  if (!it.name.trim()) { toast('Escribe un nombre'); return; }
  try {
    await backend.addGame({ kind: 'exe', name: it.name.trim(), exe, args: '', rom: '', platform: it.platform, hero: '', logo: '', cover: '' });
    g.added++;
    await gdirNext();
  } catch (e) {
    toastErr('No se pudo añadir la carpeta', e, 3600);
  }
}

async function gdirNext() {
  const g = app.gdir;
  if (g.i + 1 >= g.items.length) { await finishGameDir(); return; }
  const prev = g.items[g.i].platform;
  g.i++;
  g.items[g.i].platform = prev; // se arrastra la última plataforma elegida
  g.row = 0;
  blip(1320);
}

export async function gdirAct(row: number, dir: number) {
  const g = app.gdir;
  const it = g.items[g.i];
  if (g.loading || !it) return;
  const id = GDIR_ROWS[row];
  if (id === 'exe') {
    if (dir === 0) {
      const r = await backend.pickFile('exe');
      if (r) { it.custom = r; it.sel = -1; }
    } else {
      // Entre los encontrados y, al final, el elegido a mano (si lo hay).
      const n = it.exes.length + (it.custom ? 1 : 0);
      const cur = it.sel >= 0 ? it.sel : it.exes.length;
      const nx = (cur + dir + n) % n;
      it.sel = nx < it.exes.length ? nx : -1;
      blip(880);
    }
  } else if (id === 'name' && dir === 0) {
    openOsk({ label: 'Nombre del juego', value: it.name, capitalize: true, hint: 'El nombre decide la carpeta de capturas', onDone: (v) => { it.name = v.trim() || it.folder; } });
  } else if (id === 'platform') {
    it.platform = cycleIn(app.config.platforms.map((p) => p.id), it.platform, dir || 1);
    blip(880);
  } else if (id === 'add' && dir === 0) await gdirAdd();
  else if (id === 'skip' && dir === 0) await gdirNext();
  else if (id === 'finish' && dir === 0) await finishGameDir();
}

export function gdirCmd(c: string) {
  const g = app.gdir;
  if (c === 'up') { g.row = Math.max(0, g.row - 1); blip(880); }
  else if (c === 'down') { g.row = Math.min(GDIR_ROWS.length - 1, g.row + 1); blip(880); }
  else if (c === 'left') void gdirAct(g.row, -1);
  else if (c === 'right') void gdirAct(g.row, 1);
  else if (c === 'a') void gdirAct(g.row, 0);
  else if (c === 'x') void gdirAct(GDIR_ROWS.indexOf('skip'), 0);
  else if (c === 'b' || c === 'menu') { if (g.added) void finishGameDir(); else popOverlay(); blip(520); }
}

/* ------------------------------------------------------------------ */
/* Juegos ocultos                                                       */
/* ------------------------------------------------------------------ */
export function openHidden() {
  app.hiddenRow = 0;
  pushOverlay('hidden');
  blip(1320);
}

export async function unhideEntry(e: HiddenEntry) {
  try {
    await backend.setHidden(e, false);
    app.lib = { ...app.lib, hidden: app.lib.hidden.filter((h) => h.id !== e.id) };
    app.hiddenRow = Math.max(0, Math.min(app.hiddenRow, app.lib.hidden.length - 1));
    markRefresh();
    toast(`«${e.name}» vuelve a mostrarse`);
  } catch (err) { toastErr('No se pudo volver a mostrar', err, 3200); }
}

export function hiddenCmd(c: string) {
  const n = app.lib.hidden.length;
  if (c === 'up') { app.hiddenRow = Math.max(0, app.hiddenRow - 1); blip(880); }
  else if (c === 'down') { app.hiddenRow = Math.min(Math.max(0, n - 1), app.hiddenRow + 1); blip(880); }
  else if (c === 'a') { const e = app.lib.hidden[app.hiddenRow]; if (e) void unhideEntry(e); }
  else if (c === 'b' || c === 'menu') { popOverlay(); blip(520); }
}

/** Oculta o vuelve a mostrar el juego abierto (menú de la ficha). */
export async function toggleHideTitle(t: Title, hide: boolean) {
  const pi = app.p;
  try {
    await backend.setHidden({ id: t.id, name: t.name, platform: app.platform.id }, !!hide);
  } catch (e) { toastErr('No se pudo cambiar la visibilidad del título', e, 3200); return; }
  closeOverlay();
  if (!hide) {
    patchTitle(pi, app.t, { hidden: false });
    toast(`«${t.name}» vuelve a mostrarse`);
    markRefresh();
    return;
  }
  if (app.config.showHidden) {
    patchTitle(pi, app.t, { hidden: true });
    toast(`«${t.name}» oculto (se ve atenuado porque «Mostrar ocultos» está activo)`, 3600);
    markRefresh();
    return;
  }
  toast(`«${t.name}» oculto · Ajustes › Juegos ocultos para mostrarlo`, 3800);
  leaveGoneGame();
  markRefresh();
  await softRefresh();
}

/* ------------------------------------------------------------------ */
/* Añadir capturas                                                      */
/* ------------------------------------------------------------------ */
let importing = false;

export async function importInto(t: Title, paths: string[]) {
  if (importing) { toast('Ya se está importando…'); return; }
  if (!t.dir || !app.config.root) { toast('Elige primero la carpeta de la biblioteca', 3200); return; }
  importing = true;
  toast(`Importando 0/${paths.length}…`, 0);
  try {
    const rep = await backend.importShots(t.dir, paths, (d, n) => toast(`Importando ${d}/${n}…`, 0));
    const n = rep.copied.length;
    const sk = rep.skipped.length;
    toast(
      n
        ? `${n} ${n === 1 ? 'captura añadida' : 'capturas añadidas'} a «${t.name}»${sk ? ` · ${sk} omitida${sk === 1 ? '' : 's'}` : ''}`
        : (rep.skipped[0] ?? 'No se añadió ninguna captura'),
      3400,
    );
    if (n) { markRefresh(); await softRefresh(); } else hideToastLater();
  } catch (e) {
    toastErr('No se pudieron importar las capturas', e, 3600);
  } finally {
    importing = false;
  }
}
const hideToastLater = () => setTimeout(hideToast, 3400);

export async function addShotsTo(t: Title | undefined) {
  if (!t) return;
  const paths = await backend.pickImages();
  if (paths.length) await importInto(t, paths);
}

/** Archivos soltados sobre la ventana: se añaden al juego abierto. */
export function onFilesDropped(paths: string[]) {
  if (app.osk.open || app.overlay) return;
  const imgs = paths.filter(isImagePath);
  if (!imgs.length) { toast('Solo se pueden añadir imágenes (png, jpg, jpeg o webp)', 3000); return; }
  const t = curTitle();
  if (t?.members) { toast('Abre un juego (no una colección) para soltar capturas encima', 3000); return; }
  if (!t || app.isAlbum || !['detail', 'shots', 'viewer'].includes(app.view)) { toast('Abre un juego para soltar capturas encima', 3000); return; }
  void importInto(t, imgs);
}

/* ------------------------------------------------------------------ */
/* Selección y menú de capturas                                         */
/* ------------------------------------------------------------------ */
let selBurstT: ReturnType<typeof setTimeout> | undefined;
export function toggleSel(path: string) {
  const on = !app.sel.has(path);
  if (on) app.sel.add(path); else app.sel.delete(path);
  sfx.tick(0.5, on ? 1.15 : 0.85);
  haptic.step();
  clearTimeout(selBurstT);
  if (on) {
    app.selBurst = { path, n: app.selBurst.n + 1 };
    selBurstT = setTimeout(() => {
      if (app.selBurst.path === path) app.selBurst = { ...app.selBurst, path: '' };
    }, 350);
  } else if (app.selBurst.path === path) {
    app.selBurst = { ...app.selBurst, path: '' };
  }
}
export function exitSel() {
  app.selMode = false;
  app.sel.clear();
}
function enterSel() {
  app.selMode = true;
  app.sel.clear();
  toast('Selección: A marca cada captura · Start abre el menú', 3000);
}

export function shotMenuItems(): MenuItem[] {
  const it: MenuItem[] = [];
  if (app.view === 'shots') {
    if (!app.selMode) it.push('select', 'move');
    else { it.push('selall'); if (app.sel.size) it.push('move'); it.push('unselect'); }
  } else it.push('copy', 'move');
  if (!IS_TABLET) it.push('reveal');
  if (!app.isAlbum && !app.collTitle && !IS_TABLET) it.push('addshots');
  // Borrar (a la Papelera): la captura enfocada o, en el modo selección, las marcadas.
  if (app.selMode) { if (app.sel.size) it.push('delsel'); }
  else if (app.cur.shots[app.s]) it.push('delshot');
  if (app.audioOutputs.length) it.push('audio');
  return it;
}

export function openShotMenu() {
  if (!app.cur.shots.length && !curTitle()) return;
  app.menu = { kind: 'shots', title: app.t, row: 0, items: shotMenuItems(), confirm: false };
  pushOverlay('menu');
  blip(1320);
}

/** Acciones del menú de capturas (las de la ficha están en el controlador). */
export async function shotMenuAct(item: MenuItem) {
  const focused = app.cur.shots[app.s];
  if (item === 'select') { closeOverlay(); enterSel(); }
  else if (item === 'unselect') { closeOverlay(); exitSel(); }
  else if (item === 'selall') { closeOverlay(); for (const s of app.cur.shots) app.sel.add(s.path); toast(`${app.sel.size} capturas marcadas`); }
  else if (item === 'move') {
    const paths = app.selMode && app.sel.size ? [...app.sel] : focused ? [focused.path] : [];
    if (paths.length) openMoveTo(paths);
  } else if (item === 'delshot' || item === 'delsel') {
    const paths = item === 'delsel' ? [...app.sel] : focused ? [focused.path] : [];
    if (!paths.length) return;
    // Primera pulsación: confirmar; la segunda las manda a la Papelera.
    if (!confirmTwice(app.menu)) return;
    await trashShots(paths);
  } else if (item === 'copy') {
    closeOverlay();
    if (!focused) return;
    try {
      if (typeof navigator !== 'undefined' && navigator.clipboard) {
        await navigator.clipboard.writeText(focused.path);
        toast('Ruta copiada al portapapeles');
      } else {
        toast('Captura copiada (simulado)');
      }
    } catch {
      toast('Captura copiada');
    }
  } else if (item === 'reveal') {
    closeOverlay();
    if (!focused) return;
    try { await backend.reveal(focused.path); if (!backend.isTauri) toast('Mostrar en el Explorador (simulado en el navegador)'); }
    catch (e) { toastErr('No se pudo mostrar en el Explorador', e, 3200); }
  } else if (item === 'addshots') {
    closeOverlay();
    await addShotsTo(curTitle());
  }
}

/* ------------------------------------------------------------------ */
/* Borrar capturas (a la Papelera de Windows)                           */
/* ------------------------------------------------------------------ */
/** Quita capturas de la biblioteca en memoria, de las favoritas y de la selección, sin reescanear. El foco pasa a la
 *  siguiente que se queda (o a la anterior si era la última). */
function forgetShots(gone: string[]) {
  const dead = new Set(gone);
  const list = app.cur.shots;
  let keep: string | undefined;
  for (let i = app.s; i < list.length && !keep; i++) if (!dead.has(list[i].path)) keep = list[i].path;
  for (let i = app.s - 1; i >= 0 && !keep; i--) if (!dead.has(list[i].path)) keep = list[i].path;
  app.lib = {
    ...app.lib,
    platforms: app.lib.platforms.map((p) => ({
      ...p,
      titles: p.titles.map((t) => (t.shots.some((s) => dead.has(s.path)) ? { ...t, shots: t.shots.filter((s) => !dead.has(s.path)) } : t)),
    })),
  };
  for (const p of gone) { app.favs.delete(p); app.sel.delete(p); }
  if (app.isAlbum) app.albumSnap = app.albumSnap.filter((s) => !dead.has(s.path));
  const now = app.cur.shots;
  const i = keep ? now.findIndex((s) => s.path === keep) : -1;
  if (app.view === 'viewer') {
    if (!now.length) { back(); return; }
    app.vdir = 1;
    app.s = Math.max(0, i);
  } else if (app.view === 'shots') {
    setFocus(now.length ? 'shot' + Math.max(0, i) : '');
  } else {
    app.s = Math.max(0, Math.min(app.s, now.length - 1));
  }
}

/** Manda capturas a la Papelera (el núcleo quita también favoritas y catálogo) y las olvida en la interfaz. */
async function trashShots(paths: string[]) {
  app.overlay = ''; app.overlayStack = [];
  try {
    const rep = await backend.trashShots(paths);
    if (rep.trashed.length) forgetShots(rep.trashed);
    if (app.selMode) exitSel();
    const n = rep.trashed.length;
    toast(
      n
        ? `${n} ${n === 1 ? 'captura enviada' : 'capturas enviadas'} a la Papelera${rep.failed.length ? ` · ${rep.failed.length} con error` : ''}`
        : (rep.failed[0] ?? 'No se borró nada'),
      3200,
    );
    if (n) blip(520);
  } catch (e) {
    toastErr('No se pudieron borrar las capturas', e, 3600);
  }
}

/* ------------------------------------------------------------------ */
/* Mover capturas a otro juego                                          */
/* ------------------------------------------------------------------ */
export function openMoveTo(paths: string[]) {
  const cur = curTitle();
  const exclude = new Set<string>();
  if (!app.isAlbum && cur?.dir) exclude.add(cur.dir);
  const targets: MoveTarget[] = [];
  // Solo la categoría de las capturas: nunca se mezclan categorías.
  let from = app.p;
  if (app.isAlbum) {
    const plats = new Set<number>();
    for (const path of paths) {
      for (let pi = 0; pi < app.lib.platforms.length; pi++) {
        const hit = app.lib.platforms[pi].titles.find((t) => t.shots.some((s) => s.path === path));
        if (hit) {
          plats.add(pi);
          if (hit.dir) exclude.add(hit.dir);
          break;
        }
      }
    }
    if (plats.size > 1) { toast('No se pueden mover a la vez capturas de categorías distintas'); return; }
    if (plats.size === 1) from = [...plats][0];
  }
  for (const pi of [from]) {
    const p = app.lib.platforms[pi];
    if (!p) continue;
    for (const t of p.titles) {
      if (!t.dir || exclude.has(t.dir) || t.hidden) continue;
      targets.push({ id: t.id, name: t.name, platform: p.id, platformName: p.name, dir: t.dir });
    }
  }
  if (!targets.length) { toast('No hay otro juego al que mover'); return; }
  app.moveTo = { paths, targets, row: 0, confirm: false };
  pushOverlay('moveto');
  blip(1320);
}

const doMove = () => once('doMove', doMoveRun);
async function doMoveRun() {
  const m = app.moveTo;
  const tg = m.targets[m.row];
  if (!tg) return;
  const fromViewer = app.view === 'viewer';
  try {
    const rep = await backend.moveShots(m.paths, tg.dir);
    for (const [o, n] of rep.moved) if (app.favs.has(o)) { app.favs.delete(o); app.favs.add(n); }
    app.overlay = ''; app.overlayStack = [];
    exitSel();
    const n = rep.moved.length;
    toast(
      n
        ? `${n} ${n === 1 ? 'captura movida' : 'capturas movidas'} a «${tg.name}»${rep.failed.length ? ` · ${rep.failed.length} con error` : ''}`
        : (rep.failed[0] ?? 'No se movió nada'),
      3600,
    );
    if (n) {
      if (fromViewer) back();
      markRefresh();
      await softRefresh();
    }
  } catch (e) {
    toastErr('No se pudieron mover las capturas', e, 3600);
  }
}

export function moveCmd(c: string) {
  const m = app.moveTo;
  const n = m.targets.length;
  if (c === 'up') { m.row = Math.max(0, m.row - 1); m.confirm = false; blip(880); }
  else if (c === 'down') { m.row = Math.min(n - 1, m.row + 1); m.confirm = false; blip(880); }
  else if (c === 'lb') { m.row = Math.max(0, m.row - 6); m.confirm = false; blip(700); }
  else if (c === 'rb') { m.row = Math.min(n - 1, m.row + 6); m.confirm = false; blip(700); }
  else if (c === 'a') {
    if (confirmTwice(m)) void doMove();
  } else if (c === 'b' || c === 'menu') { popOverlay(); blip(520); }
}

/* ------------------------------------------------------------------ */
/* Color de acento de un juego                                          */
/* ------------------------------------------------------------------ */
/** Filas disponibles del selector: 0 automático, 1 paleta del arte (si hay), 2 arcoíris, 3 tono. */
export function accentRows(): number[] {
  return app.accentPick.palette.length ? [0, 1, 2, 3] : [0, 2, 3];
}
export function accentRowLen(row: number): number {
  return row === 1 ? app.accentPick.palette.length : row === 2 ? RAINBOW.length : 1;
}
export function accentPickColor(): string | null {
  const a = app.accentPick;
  if (a.row === 0) return null;
  if (a.row === 1) return a.palette[a.col]?.color ?? null;
  if (a.row === 2) return RAINBOW[a.col].c;
  return accentForHue(a.hue).color;
}
function preview() { app.accentPreview = app.accentPick.row === 0 ? 'auto' : accentPickColor(); }

export function openAccentPicker() {
  const t = curTitle();
  if (!t) return;
  const palette = t.accent?.palette ?? [];
  const ov = t.accentOverride;
  const hue = ov ? hueOf(ov) : t.accent ? hueOf(t.accent.accent.color) : 220;
  let row = 0, col = 0;
  if (ov) {
    const ip = palette.findIndex((s) => s.color.toLowerCase() === ov.toLowerCase());
    const ir = RAINBOW.findIndex((s) => s.c.toLowerCase() === ov.toLowerCase());
    if (ip >= 0) { row = 1; col = ip; } else if (ir >= 0) { row = 2; col = ir; } else row = 3;
  }
  app.accentPick = { title: app.t, row, col, hue, palette };
  pushOverlay('accent');
  preview();
  blip(1320);
}

export function accentFocus(row: number, col = 0) {
  const a = app.accentPick;
  a.row = row; a.col = Math.min(col, accentRowLen(row) - 1);
  preview();
}

export function cancelAccent() {
  app.accentPreview = null;
  popOverlay();
  blip(520);
}

export async function applyAccent() {
  const t = curTitle();
  const color = accentPickColor();
  if (!t) return;
  try {
    await backend.setAccentOverride(t.id, color);
  } catch (e) { toastErr('No se pudo cambiar el color de acento', e, 3200); return; }
  patchTitle(app.p, app.t, { accentOverride: color });
  app.accentPreview = null;
  closeOverlay();
  toast(color ? 'Color de acento fijado' : 'Color de acento: automático');
  blip(1320);
}

export function accentCmd(c: string) {
  const a = app.accentPick;
  const rows = accentRows();
  if (c === 'up' || c === 'down') {
    const i = rows.indexOf(a.row) + (c === 'up' ? -1 : 1);
    if (i < 0 || i >= rows.length) { blip(220); return; }
    accentFocus(rows[i], a.col);
    blip(880);
  } else if (c === 'left' || c === 'right') {
    const d = c === 'left' ? -1 : 1;
    if (a.row === 3) { a.hue = (a.hue + d * 4 + 360) % 360; preview(); }
    else if (a.row === 0) blip(220);
    else {
      const n = accentRowLen(a.row);
      const nc = a.col + d;
      if (nc < 0 || nc >= n) { blip(220); return; }
      a.col = nc; preview(); blip(880);
    }
  } else if (c === 'a') void applyAccent();
  else if (c === 'b' || c === 'menu') cancelAccent();
}

/** Texto de tinta para un color elegido (se usa en el selector). */
export const inkFor = (_hex: string) => '#fff';
export const fileLabel = (p: string) => (p ? shortFile(p) : '');
export type { Shot };
