// PC «cliente» (multi-PC, fase 2): juegos instalados en este equipo. La biblioteca viene del PC principal; lo que está
// instalado aquí se guarda con el id del título del host, así que casan por `Title.id`. Un título instalado aquí se
// juega aquí (las partidas se suben solas al host); el resto se juega por streaming desde el PC principal.
import { clientMode, invoke, ready } from './ipc';
import { mergePendingShots, type PendingShot } from './pending_shots';
import type { Library, MagpieMode, Title } from './types';

export type { PendingShot };

export interface LocalGame {
  id: string;
  name: string;
  platform: string;
  kind: string;
  exe: string;
  rom: string;
  magpieMode?: string | null;
  magpieSummary?: string | null;
}
export interface Candidate { id: string; name: string; reason: string; score: number }
export interface LocalAdd {
  /** Título del host elegido; null = que el host lo cree en `platform` (nunca se crean categorías). */
  gameId: string | null;
  platform: string;
  name: string;
  kind: 'exe' | 'emulator';
  exe: string;
  args: string;
  rom: string;
  workdir?: string;
}

let local = new Map<string, LocalGame>();
let pendingShotPaths = new Set<string>();
const localHooks = new Set<() => void>();
const notifyLocal = () => { localHooks.forEach((fn) => fn()); };
export const onLocalGamesChanged = (fn: () => void) => { localHooks.add(fn); };

export const isClient = () => !!clientMode;
export const installedHere = (t: Pick<Title, 'id'> | undefined) => !!clientMode && !!t && local.has(t.id);
export const isPendingShotPath = (path: string) => pendingShotPaths.has(path);
/** `true` si el juego puede descargarse del PC principal a este equipo (ejecutable propio; excluye Steam y emuladores). */
export const canCopyHere = (
  t: Pick<Title, 'id' | 'gameId' | 'launchable' | 'source' | 'launcher' | 'members'> | undefined,
) => !!clientMode && !!t && !!t.id && !!t.gameId && !t.members && t.launchable && t.source === 'manual' && !t.launcher;

export async function refreshLocal(): Promise<void> {
  await ready;
  if (!clientMode) return;
  try {
    const list = await invoke<LocalGame[]>('client_local_games');
    local = new Map(list.map((g) => [g.id, g]));
    notifyLocal();
  } catch (e) {
    console.warn('client_local_games', e);
  }
}

/** Marca como jugables los títulos instalados en este equipo (aunque en el host solo sean «capturas»)
 *  y mezcla las capturas locales pendientes (`pending-shots`) para que se vean en la galería incluso sin conexión. */
export async function markLocal(lib: Library | null): Promise<Library | null> {
  if (!lib || !clientMode) return lib;
  const [, pending] = await Promise.all([
    refreshLocal(),
    invoke<PendingShot[]>('client_pending_shots').catch(() => [] as PendingShot[]),
  ]);
  for (const p of lib.platforms) for (const t of p.titles) {
    const g = local.get(t.id);
    if (!g) continue;
    t.launchable = true;
    t.removable = true;
    if (!t.gameId) t.gameId = t.id;
    t.magpieMode = (g.magpieMode ?? 'off') as MagpieMode;
    t.magpieSummary = g.magpieSummary ?? null;
  }
  pendingShotPaths = mergePendingShots(lib, pending);
  return lib;
}

const base = (p: string) => p.split(/[\\/]/).filter(Boolean).pop() ?? '';
const parent = (p: string) => { const s = p.split(/[\\/]/).filter(Boolean); return s.length > 1 ? s[s.length - 2] : ''; };

/** Títulos del host (de esa categoría) que pueden ser el juego que se añade. */
export function matchTitle(platform: string, name: string, main: string): Promise<Candidate[]> {
  return invoke<Candidate[]>('match_title', { platform, name, exeName: base(main), folderName: parent(main) });
}

export async function addLocal(game: LocalAdd): Promise<string> {
  const id = await invoke<string>('client_add_game', { game: { workdir: '', ...game } });
  await refreshLocal();
  return id;
}

export async function removeLocal(id: string, force = false): Promise<void> {
  await invoke('client_remove_game', { id, force });
  local.delete(id);
  notifyLocal();
}

export const launchLocal = (id: string, skipSync = false) => invoke('client_launch', { id, skipSync });
export const syncNow = () => invoke<number>('client_sync').catch(() => 0);

/* Fase 3b / Ola 3: copiar un juego entero del PC principal a este equipo y sincronización unificada de partidas. */
export interface CopyInfo { id: string; name: string; platform: string; folder: string; exe: string; total: number }
export interface CopyDestInfo { dir: string; exists: boolean; freeBytes: number | null }
export interface CopyProgress { done: number; total: number; filesDone: number; files: number }
export interface CopyProgressEvent { id: string; progress: CopyProgress; speedBps?: number; etaSecs?: number | null }
export type SyncResolution = 'push' | 'pull' | 'keep_both' | 'keep_both_pull' | 'keep_both_push';
export type ConflictReason = 'local_newer' | 'host_newer' | 'diverged' | '';

export interface SaveSyncEntry {
  lastSyncedMs: number;
  dirty: boolean;
  dirtySinceMs: number;
  lastAttemptMs: number;
  status: 'pulled' | 'pushed' | 'up_to_date' | 'pending' | 'conflict' | 'error' | 'none' | '';
  conflictSide: ConflictReason;
  conflictReason?: ConflictReason;
  lastError: string;
  hostCreatedMs: number;
  lastFingerprint: string;
  baseContentFp?: string;
  hostContentFp?: string;
  localContentFp?: string;
}
export interface SaveSyncStore {
  hostId: string;
  lastGlobalSyncMs: number;
  games: Record<string, SaveSyncEntry>;
}
export interface SaveSyncResult {
  status: 'pulled' | 'pushed' | 'up_to_date' | 'none' | 'pending' | 'conflict';
  conflictSide: ConflictReason;
  conflictReason?: ConflictReason;
  files: number;
  registry: number;
  newestHostMs: number;
  newestLocalMs: number;
  gameRunning?: boolean;
  hostName: string;
  message: string;
  syncedMs: number;
  dirtySinceMs: number;
}
export interface LocalSavesSummary {
  hasFiles: boolean;
  locs: number;
  files: number;
  modifiedMs: number;
  contentFingerprint?: string | null;
}

export const copyInfo = (id: string) => invoke<CopyInfo>('client_copy_info', { id });
export const copyDestInfo = (dest?: string) => invoke<CopyDestInfo>('client_copy_dest_info', dest ? { dest } : {});
/** Descarga el juego en `dest\<carpeta>` (reanuda lo que hubiera a medias), lo apunta aquí y copia su última partida si existe. */
export async function copyGame(id: string, dest: string): Promise<string> {
  const r = await invoke<string>('client_copy_game', { id, dest });
  await refreshLocal();
  return r;
}
export const copyCancel = () => invoke('client_copy_cancel');
export const syncSave = (id: string, forceOrResolution: boolean | SyncResolution = false) => {
  if (typeof forceOrResolution === 'string') {
    return invoke<SaveSyncResult>('client_sync_save', { id, resolution: forceOrResolution });
  }
  return invoke<SaveSyncResult>('client_sync_save', { id, force: forceOrResolution });
};
export const syncAllSaves = () => invoke<SaveSyncResult[]>('client_sync_all_saves');
export const getSaveSyncStatus = () => invoke<SaveSyncStore>('client_save_sync_status');
export const localSavesInfo = (id: string) => invoke<LocalSavesSummary>('client_local_saves_info', { id });
export const addLocalSavePath = (id: string, path: string) => invoke<void>('client_local_saves_add', { id, path });
export const removeLocalSavePath = (id: string, path: string) => invoke<boolean>('client_local_saves_remove', { id, path });
