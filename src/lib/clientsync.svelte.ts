// Descarga local de juegos desde el PC principal y sincronización unificada de partidas.
import { app } from './store.svelte';
import { blip } from './sound';
import { haptic } from './haptics';
import { playPadSpeaker } from './padSpeaker';
import { closeOverlay, fmtBytes, pushOverlay, softRefresh, toast, toastErr } from './controller.svelte';
import { fmtAgo, fmtElapsedShort } from './format';
import {
  addLocalSavePath, copyCancel, copyDestInfo, copyGame, copyInfo, getSaveSyncStatus, launchLocal, onLocalGamesChanged, syncAllSaves, syncSave,
  type ConflictReason, type CopyInfo, type CopyProgressEvent, type SaveSyncEntry, type SaveSyncStore, type SyncResolution,
} from './clientgames';
import { clientMode, listen, ready } from './ipc';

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
    haptic.done();
    playPadSpeaker('done');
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

export type CopyModalAction = 'start' | 'folder' | 'background' | 'cancel' | 'syncsave' | 'close';

export function copyModalActions(): CopyModalAction[] {
  if (copyModal.loading) return ['close'];
  if (copying.id === copyModal.id) return ['background', 'cancel'];
  if (copyModal.done) {
    const e = saveSync.games[copyModal.id];
    const needsRetry = !!e && (e.dirty || e.status === 'pending' || e.status === 'error' || e.status === 'conflict');
    return needsRetry ? ['syncsave', 'close'] : ['close'];
  }
  if (copyModal.error && !copyModal.info) return ['close'];
  return ['start', 'folder', 'close'];
}

export function runCopyModalAction(act: CopyModalAction) {
  if (act === 'start') { void startCopyFromModal(); return; }
  if (act === 'folder') { void pickCopyDest(); return; }
  if (act === 'background') { closeOverlay(); blip(520); return; }
  if (act === 'cancel') { cancelCopy(); return; }
  if (act === 'syncsave') { void syncGameSave(copyModal.id, copyModal.name); return; }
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

/* ---------- Sincronización unificada de partidas ---------- */

export const saveSync = $state({
  busy: false,
  id: '',
  confirmId: '',
  confirmSide: '' as ConflictReason,
  confirmMsg: '',
  lastGlobalSyncMs: 0,
  games: {} as Record<string, SaveSyncEntry>,
  nowMs: Date.now(),
});

let statusInit = false;
function applyStore(s: SaveSyncStore | null | undefined) {
  if (!s) return;
  saveSync.lastGlobalSyncMs = s.lastGlobalSyncMs ?? 0;
  saveSync.games = s.games ?? {};
}

export type ConflictModalAction = 'play_local' | 'push' | 'pull' | 'keep_both_push' | 'keep_both_pull' | 'cancel';

let conflictOnLaunched: (() => void) | null = null;

export const conflictModal = $state({
  open: false,
  id: '',
  name: '',
  fromLaunch: false,
  reason: '' as ConflictReason,
  hostMs: 0,
  localMs: 0,
  files: 0,
  message: '',
  hostName: 'PC principal',
  row: 0,
});

export function openConflictModal(opts: {
  id: string;
  name: string;
  fromLaunch?: boolean;
  reason?: ConflictReason;
  hostMs?: number;
  localMs?: number;
  files?: number;
  message?: string;
  hostName?: string;
  onLaunched?: () => void;
}) {
  conflictOnLaunched = opts.onLaunched ?? null;
  Object.assign(conflictModal, {
    open: true,
    id: opts.id,
    name: opts.name,
    fromLaunch: !!opts.fromLaunch,
    reason: opts.reason ?? 'diverged',
    hostMs: opts.hostMs ?? 0,
    localMs: opts.localMs ?? 0,
    files: opts.files ?? 0,
    message: opts.message ?? 'Hay cambios distintos en este PC y en el PC principal.',
    hostName: opts.hostName || clientMode?.hostName || 'PC principal',
    row: 0,
  });
  blip(520);
}

export function closeConflictModal() {
  conflictModal.open = false;
  conflictOnLaunched = null;
}

export function conflictModalActions(): ConflictModalAction[] {
  return conflictModal.fromLaunch
    ? ['play_local', 'push', 'pull', 'keep_both_push', 'keep_both_pull', 'cancel']
    : ['push', 'pull', 'keep_both_push', 'keep_both_pull', 'cancel'];
}

export async function pickConflictResolution(resolution: SyncResolution): Promise<boolean> {
  const { id, name, fromLaunch } = conflictModal;
  const onDone = conflictOnLaunched;
  if (!id) return false;
  closeConflictModal();
  const ok = await resolveGameSaveConflict(id, name, resolution);
  if (ok && fromLaunch) {
    try {
      await launchLocal(id, true);
      onDone?.();
    } catch (e) {
      toastErr(`No se pudo iniciar «${name}»`, e, 3600);
    }
  }
  return ok;
}

export async function playAnywayWithoutSync(): Promise<void> {
  const { id, name } = conflictModal;
  const onDone = conflictOnLaunched;
  closeConflictModal();
  if (!id) return;
  try {
    await launchLocal(id, true);
    onDone?.();
  } catch (e) {
    toastErr(`No se pudo iniciar «${name}»`, e, 3600);
  }
}

export function runConflictModalAction(act: ConflictModalAction) {
  if (act === 'play_local') { void playAnywayWithoutSync(); return; }
  if (act === 'cancel') { closeConflictModal(); blip(520); return; }
  void pickConflictResolution(act);
}

export function conflictModalCmd(c: string) {
  const acts = conflictModalActions();
  if (c === 'b' || c === 'menu') {
    closeConflictModal();
    blip(520);
    return;
  }
  if (c === 'up' || c === 'left') {
    conflictModal.row = (conflictModal.row - 1 + acts.length) % acts.length;
    blip(880);
  } else if (c === 'down' || c === 'right') {
    conflictModal.row = (conflictModal.row + 1) % acts.length;
    blip(880);
  } else if (c === 'a') {
    const act = acts[conflictModal.row];
    if (act) runConflictModalAction(act);
  }
}

/** Carga el estado persistido de sincronización y escucha actualizaciones en vivo del núcleo. */
export async function initSaveSyncStatus() {
  if (statusInit) return;
  statusInit = true;
  await ready;
  if (!clientMode) return;
  setInterval(() => { saveSync.nowMs = Date.now(); }, 30_000);
  try {
    applyStore(await getSaveSyncStatus());
  } catch (e) {
    console.warn('client_save_sync_status', e);
  }
  try {
    await listen<SaveSyncStore>('client-save-sync', (ev) => {
      applyStore(ev.payload);
      saveSync.nowMs = Date.now();
    });
  } catch (e) {
    console.warn('listen client-save-sync', e);
  }
  try {
    await listen<{ id: string; phase: string; message: string }>('saves-sync-progress', (ev) => {
      const { phase, message } = ev.payload;
      if (phase === 'checking' || phase === 'pulling') {
        if (message) toast(message, 0);
      } else if (phase === 'done' && message) {
        toast(message, 2800);
      }
    });
  } catch (e) {
    console.warn('listen saves-sync-progress', e);
  }
}
void initSaveSyncStatus();

export interface GameSyncView {
  pending: boolean;
  conflict: boolean;
  sinceMs: number;
  elapsed: string;
  label: string;
  shortLabel: string;
  detail: string;
}

/** Resumen legible del estado de sincronización de un juego en la librería secundaria. */
export function saveSyncView(id: string | undefined, nowMs = saveSync.nowMs): GameSyncView {
  const host = clientMode?.hostName ?? 'PC principal';
  if (!id) {
    return { pending: false, conflict: false, sinceMs: 0, elapsed: '', label: 'Sincronizar', shortLabel: '', detail: `Sincroniza con ${host}` };
  }
  const e = saveSync.games[id];
  if (saveSync.busy && saveSync.id === id) {
    return { pending: false, conflict: false, sinceMs: 0, elapsed: '', label: 'Sincronizando…', shortLabel: '…', detail: `Sincronizando partida con ${host}…` };
  }
  if (saveSync.confirmId === id) {
    return { pending: true, conflict: true, sinceMs: e?.dirtySinceMs || 0, elapsed: '', label: '¿Sobrescribir?', shortLabel: 'Conflicto', detail: saveSync.confirmMsg || 'Pulsa otra vez para resolver el conflicto' };
  }
  if (!e || e.status === 'none' || (!e.dirty && !e.lastSyncedMs && !e.lastError)) {
    return { pending: false, conflict: false, sinceMs: 0, elapsed: '', label: 'Sincronizar', shortLabel: '', detail: `Sincronización automática con ${host}` };
  }
  if (e.dirty || e.status === 'pending' || e.status === 'conflict' || e.status === 'error') {
    const sinceMs = e.dirtySinceMs || e.lastAttemptMs || e.lastSyncedMs;
    const elapsed = sinceMs > 0 ? fmtElapsedShort(sinceMs, nowMs) : '';
    const conflict = e.status === 'conflict';
    const label = conflict
      ? (elapsed ? `Conflicto · ${elapsed}` : 'Conflicto')
      : (elapsed ? `Sin sincronizar · ${elapsed}` : 'Sin sincronizar');
    const detail = e.lastError || (conflict ? `Hay cambios distintos en este equipo y en ${host}` : `Pendiente de sincronizar con ${host}`);
    return { pending: true, conflict, sinceMs, elapsed, label, shortLabel: elapsed || 'Pendiente', detail };
  }
  const ago = e.lastSyncedMs > 0 ? fmtAgo(e.lastSyncedMs).toLowerCase() : '';
  return {
    pending: false,
    conflict: false,
    sinceMs: 0,
    elapsed: '',
    label: 'Sincronizada',
    shortLabel: ago,
    detail: ago ? `Sincronizada con ${host} (${ago})` : `Al día con ${host}`,
  };
}

/** Resumen global para la barra superior y Ajustes › Conexiones. */
export function saveSyncSummary(nowMs = saveSync.nowMs): { unsyncedCount: number; oldestSinceMs: number; oldestLabel: string } {
  let count = 0;
  let oldest = 0;
  for (const e of Object.values(saveSync.games)) {
    if (!e || (!e.dirty && e.status !== 'pending' && e.status !== 'conflict' && e.status !== 'error')) continue;
    count++;
    const since = e.dirtySinceMs || e.lastAttemptMs || e.lastSyncedMs;
    if (since > 0 && (oldest === 0 || since < oldest)) oldest = since;
  }
  return {
    unsyncedCount: count,
    oldestSinceMs: oldest,
    oldestLabel: oldest > 0 ? fmtElapsedShort(oldest, nowMs) : '',
  };
}

/** Lanza la sincronización automática de todos los juegos instalados (p. ej. al reconectar). */
export async function refreshSaveSyncAll(): Promise<void> {
  if (!clientMode) return;
  try {
    await syncAllSaves();
  } catch (e) {
    console.warn('client_sync_all_saves', e);
  }
}

let confirmTimer: ReturnType<typeof setTimeout> | undefined;
function armSyncConfirm(side: ConflictReason, id: string, msg: string) {
  saveSync.confirmSide = side;
  saveSync.confirmId = id;
  saveSync.confirmMsg = msg;
  clearTimeout(confirmTimer);
  confirmTimer = setTimeout(() => {
    if (saveSync.confirmId === id) {
      saveSync.confirmSide = '';
      saveSync.confirmId = '';
      saveSync.confirmMsg = '';
    }
  }, 6000);
}

function clearSyncConfirm() {
  saveSync.confirmSide = '';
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

/** Sincroniza de forma unificada la partida de un juego con el PC principal. */
export async function syncGameSave(id: string, name: string, resolution?: SyncResolution): Promise<boolean> {
  if (saveSync.busy) return false;
  const force = !resolution && saveSync.confirmId === id && !!saveSync.confirmSide && saveSync.confirmSide !== 'diverged';
  clearSyncConfirm();
  saveSync.busy = true;
  saveSync.id = id;
  const host = clientMode?.hostName ?? 'PC principal';
  toast(`Sincronizando partida de «${name}» con ${host}…`, 0);
  try {
    const r = resolution ? await syncSave(id, resolution) : await syncSave(id, force);
    if (r.status === 'conflict') {
      const dates = fmtConflictDates(r.newestHostMs, r.newestLocalMs, host);
      const side: ConflictReason = r.conflictReason || r.conflictSide || 'diverged';
      armSyncConfirm(side, id, `${r.message}${dates}`);
      openConflictModal({
        id,
        name,
        reason: side,
        hostMs: r.newestHostMs,
        localMs: r.newestLocalMs,
        files: r.files,
        message: r.message,
      });
      toast(`${r.message}${dates}`, 4200);
      blip(520);
      return false;
    }
    toast(r.message || `Partida de «${name}» sincronizada`, r.gameRunning || r.status === 'pending' ? 4800 : 3200);
    blip(r.status === 'pending' ? 520 : 1320);
    return r.status !== 'pending';
  } catch (e) {
    toastErr(`No se pudo sincronizar la partida de «${name}»`, e, 4200);
    blip(220);
    return false;
  } finally {
    saveSync.busy = false;
    saveSync.id = '';
  }
}

/** Resuelve explícitamente un conflicto de sincronización eligiendo dirección o conservando ambas copias. */
export function resolveGameSaveConflict(id: string, name: string, resolution: SyncResolution): Promise<boolean> {
  return syncGameSave(id, name, resolution);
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
