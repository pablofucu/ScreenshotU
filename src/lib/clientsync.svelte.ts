// Descarga local de juegos desde el PC principal y traspaso de partidas en 1 clic (Ola 3).
import { app } from './store.svelte';
import { blip } from './sound';
import { closeOverlay, fmtBytes, pushOverlay, softRefresh, toast, toastErr } from './controller.svelte';
import { fmtAgo } from './format';
import {
  addLocalSavePath, copyCancel, copyDestInfo, copyGame, copyInfo, onLocalGamesChanged, pullSave, pushSave,
  type CopyInfo, type CopyProgressEvent,
} from './clientgames';
import { clientMode, listen } from './ipc';

export const clientSync = $state({
  /** Se incrementa cada vez que cambia el mapa de juegos instalados localmente (para reactividad Svelte). */
  localVer: 0,
});
onLocalGamesChanged(() => { clientSync.localVer++; });

/** Descarga de un juego en curso (una a la vez; sigue viva aunque se cierre el modal). */
export const copying = $state({
  id: '',
  name: '',
  done: 0,
  total: 0,
  filesDone: 0,
  files: 0,
  speedBps: 0,
  etaSecs: null as number | null,
});

export const copyPct = () => (copying.total > 0 ? Math.min(100, Math.floor((copying.done / copying.total) * 100)) : 0);

export function fmtSpeed(bps: number): string {
  if (!bps || bps < 1024) return '';
  if (bps < 1024 * 1024) return `${(bps / 1024).toFixed(0)} KB/s`;
  return `${(bps / (1024 * 1024)).toFixed(1).replace('.', ',')} MB/s`;
}

export function fmtEta(secs: number | null): string {
  if (secs === null || !Number.isFinite(secs) || secs <= 0) return '';
  if (secs < 60) return `~${Math.ceil(secs)} s`;
  const m = Math.floor(secs / 60);
  const s = Math.ceil(secs % 60);
  if (m < 60) return s > 0 ? `~${m} min ${s} s` : `~${m} min`;
  const h = Math.floor(m / 60);
  return `~${h} h ${m % 60} min`;
}

export const copyModal = $state({
  id: '',
  name: '',
  loading: false,
  info: null as CopyInfo | null,
  dest: '',
  destExists: false,
  freeBytes: null as number | null,
  error: '',
  row: 0,
  done: false,
});

let openSeq = 0;

export async function openCopyModal(id: string, name: string) {
  const seq = ++openSeq;
  Object.assign(copyModal, {
    id,
    name,
    loading: copying.id !== id,
    info: copying.id === id ? copyModal.info : null,
    error: '',
    row: 0,
    done: false,
  });
  pushOverlay('copy');
  blip(1320);

  if (copying.id === id) return;
  try {
    const [info, dest] = await Promise.all([copyInfo(id), copyDestInfo()]);
    if (seq !== openSeq) return;
    copyModal.info = info;
    copyModal.dest = dest.dir;
    copyModal.destExists = dest.exists;
    copyModal.freeBytes = dest.freeBytes;
  } catch (e) {
    if (seq !== openSeq) return;
    copyModal.error = e instanceof Error ? e.message : String(e);
    blip(220);
  } finally {
    if (seq === openSeq) copyModal.loading = false;
  }
}

export async function pickCopyDest(): Promise<string | null> {
  const { open } = await import('@tauri-apps/plugin-dialog');
  const sizeTxt = copyModal.info ? ` (${fmtBytes(copyModal.info.total)})` : '';
  const picked = await open({
    directory: true,
    multiple: false,
    defaultPath: copyModal.dest || undefined,
    title: `Dónde instalar «${copyModal.name}»${sizeTxt}`,
  });
  if (typeof picked !== 'string' || !picked) return null;
  const dest = await copyDestInfo(picked);
  copyModal.dest = dest.dir;
  copyModal.destExists = dest.exists;
  copyModal.freeBytes = dest.freeBytes;
  copyModal.error = '';
  return dest.dir;
}

export function cancelCopy() {
  if (!copying.id) return;
  void copyCancel();
  toast('Cancelando la descarga… lo ya copiado se conservará para reanudar', 2800);
  blip(520);
}

let copyStarting = false;

export async function startCopyFromModal() {
  if (copyStarting || copying.id) return;
  const id = copyModal.id;
  const name = copyModal.name;
  if (!id) return;
  let dest = copyModal.dest;
  if (!dest || !copyModal.destExists) {
    const picked = await pickCopyDest();
    if (!picked) return;
    dest = picked;
  }
  // La comprobación exacta descontando archivos ya descargados (reanudación) se hace en Rust.
  copyStarting = true;
  copyModal.error = '';
  copyModal.done = false;
  copyModal.row = 0;
  Object.assign(copying, {
    id,
    name,
    done: 0,
    total: copyModal.info?.total ?? 0,
    filesDone: 0,
    files: 0,
    speedBps: 0,
    etaSecs: null,
  });
  const off = await listen<CopyProgressEvent>('client-copy-progress', (ev) => {
    if (ev.payload.id !== id) return;
    copying.done = ev.payload.progress.done;
    copying.total = ev.payload.progress.total;
    copying.filesDone = ev.payload.progress.filesDone;
    copying.files = ev.payload.progress.files;
    copying.speedBps = ev.payload.speedBps ?? 0;
    copying.etaSecs = ev.payload.etaSecs ?? null;
  });
  try {
    await copyGame(id, dest);
    toast(`«${name}» instalado en este equipo`, 3200);
    blip(1320);
    if (copyModal.id === id) {
      copyModal.done = true;
      copyModal.row = 0;
    }
    await softRefresh();
  } catch (e) {
    const msg = e instanceof Error ? e.message : String(e);
    if (msg.includes('cancelada')) {
      toast('Descarga cancelada: lo bajado se reanuda la próxima vez', 3600);
      if (copyModal.id === id) copyModal.error = '';
    } else {
      if (copyModal.id === id) copyModal.error = msg;
      toastErr(`No se pudo descargar «${name}»`, e, 4000);
    }
    blip(220);
  } finally {
    off();
    copyStarting = false;
    Object.assign(copying, { id: '', name: '', done: 0, total: 0, filesDone: 0, files: 0, speedBps: 0, etaSecs: null });
  }
}

export type CopyModalAction = 'start' | 'folder' | 'background' | 'cancel' | 'pullsave' | 'close';

export function copyModalActions(): CopyModalAction[] {
  if (copyModal.loading) return ['close'];
  if (copying.id === copyModal.id) return ['background', 'cancel'];
  if (copyModal.done) return ['pullsave', 'close'];
  if (copyModal.error && !copyModal.info) return ['close'];
  return ['start', 'folder', 'close'];
}

export function runCopyModalAction(act: CopyModalAction) {
  if (act === 'start') { void startCopyFromModal(); return; }
  if (act === 'folder') { void pickCopyDest(); return; }
  if (act === 'background') { closeOverlay(); blip(520); return; }
  if (act === 'cancel') { cancelCopy(); return; }
  if (act === 'pullsave') { void syncPullSave(copyModal.id, copyModal.name); return; }
  if (act === 'close') { closeOverlay(); blip(520); }
}

export function copyModalCmd(c: string) {
  const acts = copyModalActions();
  if (c === 'b' || c === 'menu') {
    closeOverlay();
    blip(520);
    return;
  }
  if (c === 'up' || c === 'left') {
    copyModal.row = (copyModal.row - 1 + acts.length) % acts.length;
    blip(880);
  } else if (c === 'down' || c === 'right') {
    copyModal.row = (copyModal.row + 1) % acts.length;
    blip(880);
  } else if (c === 'a') {
    const act = acts[copyModal.row];
    if (act) runCopyModalAction(act);
  }
}

/* ---------- Traspaso de partidas en 1 clic (Ola 3 · M2) ---------- */

export const saveSync = $state({
  busy: '' as '' | 'pull' | 'push',
  id: '',
  confirmKind: '' as '' | 'pull' | 'push',
  confirmId: '',
  confirmMsg: '',
});

let confirmTimer: ReturnType<typeof setTimeout> | undefined;
function armSyncConfirm(kind: 'pull' | 'push', id: string, msg: string) {
  saveSync.confirmKind = kind;
  saveSync.confirmId = id;
  saveSync.confirmMsg = msg;
  clearTimeout(confirmTimer);
  confirmTimer = setTimeout(() => {
    if (saveSync.confirmKind === kind && saveSync.confirmId === id) {
      saveSync.confirmKind = '';
      saveSync.confirmId = '';
      saveSync.confirmMsg = '';
    }
  }, 6000);
}

function clearSyncConfirm() {
  saveSync.confirmKind = '';
  saveSync.confirmId = '';
  saveSync.confirmMsg = '';
  clearTimeout(confirmTimer);
}

function fmtConflictDates(hostMs: number, localMs: number, hostName: string): string {
  const parts: string[] = [];
  if (localMs > 0) parts.push(`este PC: ${fmtAgo(localMs).toLowerCase()}`);
  if (hostMs > 0) parts.push(`${hostName}: ${fmtAgo(hostMs).toLowerCase()}`);
  return parts.length ? ` (${parts.join(' · ')})` : '';
}

/** Trae la última partida del PC principal a este equipo (con confirmación si lo local es más reciente). */
export async function syncPullSave(id: string, name: string): Promise<boolean> {
  if (saveSync.busy) return false;
  const force = saveSync.confirmKind === 'pull' && saveSync.confirmId === id;
  clearSyncConfirm();
  saveSync.busy = 'pull';
  saveSync.id = id;
  const host = clientMode?.hostName ?? 'PC principal';
  toast(`Trayendo partida de «${name}» desde ${host}…`, 0);
  try {
    const r = await pullSave(id, force);
    if (r.status === 'local_newer') {
      const dates = fmtConflictDates(r.newestHostMs, r.newestLocalMs, host);
      armSyncConfirm('pull', id, `${r.message}${dates}`);
      toast(`${r.message}${dates}. Pulsa «Traer partida» otra vez para sobrescribir (se guarda copia previa).`, 6200);
      blip(520);
      return false;
    }
    toast(r.message || `Partida de «${name}» aplicada en este equipo (${r.files} archivos)`, 3400);
    blip(1320);
    return true;
  } catch (e) {
    toastErr(`No se pudo traer la partida de «${name}»`, e, 4200);
    blip(220);
    return false;
  } finally {
    saveSync.busy = '';
    saveSync.id = '';
  }
}

/** Sube la partida actual de este equipo al PC principal y la aplica allí (con confirmación si el host es más reciente). */
export async function syncPushSave(id: string, name: string): Promise<boolean> {
  if (saveSync.busy) return false;
  const force = saveSync.confirmKind === 'push' && saveSync.confirmId === id;
  clearSyncConfirm();
  saveSync.busy = 'push';
  saveSync.id = id;
  const host = clientMode?.hostName ?? 'PC principal';
  toast(`Subiendo partida de «${name}» a ${host}…`, 0);
  try {
    const r = await pushSave(id, force);
    if (r.status === 'host_newer') {
      const dates = fmtConflictDates(r.newestHostMs, r.newestLocalMs, host);
      armSyncConfirm('push', id, `${r.message}${dates}`);
      toast(`${r.message}${dates}. Pulsa «Subir partida» otra vez para aplicarla allí (se guarda copia previa).`, 6400);
      blip(520);
      return false;
    }
    toast(r.message, r.gameRunning ? 4800 : 3400);
    blip(r.gameRunning ? 520 : 1320);
    return true;
  } catch (e) {
    toastErr(`No se pudo subir la partida de «${name}»`, e, 4200);
    blip(220);
    return false;
  } finally {
    saveSync.busy = '';
    saveSync.id = '';
  }
}

/** Permite añadir manualmente una carpeta local de partidas para un juego instalado en el PC cliente. */
export async function pickLocalSaveFolder(id: string, name: string): Promise<boolean> {
  const { open } = await import('@tauri-apps/plugin-dialog');
  const picked = await open({ directory: true, multiple: false, title: `Carpeta local de partidas de «${name}»` });
  if (typeof picked !== 'string' || !picked) return false;
  try {
    await addLocalSavePath(id, picked);
    toast('Carpeta local de partidas añadida para este equipo', 2800);
    blip(1320);
    return true;
  } catch (e) {
    toastErr('No se pudo añadir la carpeta local', e, 3600);
    blip(220);
    return false;
  }
}

export function isCopyModalOpen() {
  return app.overlay === 'copy';
}
