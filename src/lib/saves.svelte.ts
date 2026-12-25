// Partidas guardadas de un juego, a pantalla completa: lista de copias por días a la izquierda; a la derecha la copia
// elegida (miniatura, restaurar, fijar, menú) y la comparación de sus archivos con los de ahora. «Dónde guarda»
// (ubicaciones detectadas con Ludusavi o por el motor, o añadidas a mano) es un cajón que se abre desde la cabecera.
import { IS_TAURI, IS_TABLET, backend } from './backend';
import { installedHere, isClient, localSavesInfo, type LocalSavesSummary } from './clientgames';
import { pickLocalSaveFolder } from './clientsync.svelte';
import { blip } from './sound';
import { CONFIRM_MS } from './confirm';
import { app } from './store.svelte';
import { fmtBytes, popOverlay, pushOverlay, toast, toastErr } from './controller.svelte';
import { fmtAgo } from './format';
import { openOsk } from './osk.svelte';

export interface SaveLoc {
  path: string;
  kind: 'path' | 'registry';
  origin: 'ludusavi' | 'engine' | 'manual';
  label: string;
  /** «AppData › RenPy › DDLC-1454445547». */
  place: string;
  enabled: boolean;
  exists: boolean;
  files: number;
  size: number;
  modifiedMs: number;
}
export interface SaveSuggestion {
  path: string;
  place: string;
  score: number;
  reason: string;
  files: number;
  size: number;
  modifiedMs: number;
  detectedMs: number;
}
export interface SaveCopy {
  file: string;
  createdMs: number;
  kind: 'auto' | 'manual' | 'antes';
  size: number;
  files: number;
  note: string;
  pinned: boolean;
  contentFingerprint?: string | null;
  source?: string;
  appliedMs?: number;
}
export interface CurrentSaveState {
  exists: boolean;
  files: number;
  size: number;
  modifiedMs: number;
  contentFingerprint?: string | null;
  matchedCopyFile?: string | null;
  unsavedChanges: boolean;
  lastAppliedFile?: string | null;
  lastAppliedMs: number;
}
export interface SavesInfo {
  gameId: string;
  name: string;
  matched: string | null;
  engine: string | null;
  locs: SaveLoc[];
  suggestions: SaveSuggestion[];
  hasLastSession: boolean;
  copies: SaveCopy[];
  current?: CurrentSaveState;
  dir: string;
  manifestGames: number;
  hasExe: boolean;
  /** Copias automáticas que se conservan además de las fijadas. */
  keep: number;
}
export interface SavesStatus { games: number; fetchedMs: number; defaultDir: string; busy: boolean }

/** Estado de un archivo de la copia frente a lo que hay ahora. */
export type FileState = 'same' | 'changed' | 'onlyCopy' | 'newNow';
export interface CopyFile { entry: string; loc: number; name: string; size: number; copyMs: number; nowSize: number; nowMs: number; state: FileState; registry: boolean }
export interface CopyFilesInfo { locs: Array<{ path: string; kind: 'path' | 'registry'; place: string }>; files: CopyFile[] }
export type FileFilter = 'all' | FileState;
/** Importar una copia hecha en otro equipo: a qué carpeta de aquí va cada ubicación. */
export interface ImportPlan {
  gameId: string; gameName: string; createdMs: number;
  locs: Array<{ from: string; to: string | null; kind: 'path' | 'registry'; files: number }>;
  newestCopyMs: number; newestLocalMs: number; localNewer: boolean; files: number;
}

/** Filas del cajón «Dónde guarda». */
export type SaveRow =
  | { k: 'download' }
  | { k: 'sug'; i: number }
  | { k: 'loc'; i: number }
  | { k: 'scan' }
  | { k: 'adddir' }
  | { k: 'addfile' }
  | { k: 'import' }
  | { k: 'localdir' };

/** Dónde está el foco: lista de copias, tabla de archivos, menú ⋯ o cajón de ubicaciones. */
export type SavesFocus = 'list' | 'table' | 'menu' | 'locs';
export interface EmulatorTemplate { name: string; path: string; exists: boolean }
export interface VerifyReport { checked: number; ok: number; corrupt: Array<{ file: string; error: string }>; totalBytes: number }

export type MenuId = 'note' | 'pin' | 'export' | 'verify' | 'open' | 'del';

export const sv = $state({
  info: null as SavesInfo | null,
  loading: false,
  busy: '',
  status: null as SavesStatus | null,
  focus: 'list' as SavesFocus,
  /** Copia elegida (índice en `info.copies`). */
  sel: 0,
  cmp: null as CopyFilesInfo | null,
  cmpLoading: false,
  filter: 'all' as FileFilter,
  fileRow: 0,
  menuRow: 0,
  /** Posición del menú con el clic derecho (null = junto al botón ⋯). */
  menuXY: null as [number, number] | null,
  /** Fila del cajón «Dónde guarda». */
  row: 0,
  /** Acción esperando la segunda pulsación: 'all' (restaurar la copia), 'del' o el nombre de un archivo. */
  confirm: '',
  /** Copia de otro equipo elegida, esperando la segunda pulsación para importarla. */
  pendingImport: null as { file: string; plan: ImportPlan } | null,
  /** Eliminar archivos nuevos no presentes en la copia al restaurar. */
  cleanNew: false,
  /** Mostrar también respaldos automáticos «Antes de restaurar» en el historial. */
  showSafety: false,
  /** Resumen local en modo PC cliente (para saber qué partida hay en este PC vs el principal). */
  localSummary: null as LocalSavesSummary | null,
  /** Plantillas rápidas de emuladores para juegos sin ejecutable propio. */
  emulatorTemplates: [] as EmulatorTemplate[],
});

/* ---------- acceso al núcleo (o simulado en el navegador) ---------- */
const MOCK_FILES: Array<[string, number, number]> = [
  ['persistent', 0, 8200], ['1-1-LT1.save', 0, 61000], ['1-2-LT1.save', 0, 60000], ['auto-1-LT1.save', 0, 59000],
  ['quick-1-LT1.save', 0, 61000], ['slot1.sav', 1, 24000], ['slot2.sav', 1, 24000],
];
let mockInfo: SavesInfo | null = null;
const MOCK_INFO = (): SavesInfo => (mockInfo ??= {
  gameId: 'mock', name: 'Juego de ejemplo', matched: 'Juego de ejemplo (carpeta del juego)', engine: "Ren'Py",
  locs: [
    { path: 'C:/Users/yo/AppData/Roaming/RenPy/Ejemplo-1234567', kind: 'path', origin: 'engine', label: "Ren'Py", place: 'AppData › RenPy › Ejemplo-1234567', enabled: true, exists: true, files: 14, size: 812_000, modifiedMs: Date.now() - 36e5 },
    { path: 'D:/Juegos/Ejemplo/game/saves', kind: 'path', origin: 'ludusavi', label: 'Ludusavi · partidas', place: 'Carpeta del juego › game › saves', enabled: true, exists: true, files: 6, size: 240_000, modifiedMs: Date.now() - 864e5 },
    { path: 'HKEY_CURRENT_USER\\Software\\Estudio\\Ejemplo', kind: 'registry', origin: 'ludusavi', label: 'Ludusavi · configuración', place: 'Registro › Estudio › Ejemplo', enabled: false, exists: true, files: 0, size: 0, modifiedMs: 0 },
  ],
  suggestions: [],
  hasLastSession: true,
  copies: [
    { file: 'a.zip', createdMs: Date.now() - 2 * 36e5, kind: 'auto', size: 380_000, files: 7, note: '', pinned: false, contentFingerprint: 'fp-a', source: '', appliedMs: 0 },
    { file: 'a2.zip', createdMs: Date.now() - 5 * 36e5, kind: 'manual', size: 372_000, files: 7, note: 'Antes de elegir el poema', pinned: true, contentFingerprint: 'fp-a2', source: 'Portátil', appliedMs: Date.now() - 18e5 },
    { file: 'b.zip', createdMs: Date.now() - 26 * 36e5, kind: 'auto', size: 375_000, files: 7, note: '', pinned: false, contentFingerprint: 'fp-b', source: '', appliedMs: 0 },
    { file: 'b2.zip', createdMs: Date.now() - 27 * 36e5, kind: 'antes', size: 370_000, files: 7, note: '', pinned: false, contentFingerprint: 'fp-b2', source: '', appliedMs: 0 },
    { file: 'c.zip', createdMs: Date.now() - 3 * 864e5, kind: 'manual', size: 350_000, files: 6, note: 'Ruta de Yuri completada', pinned: true, contentFingerprint: 'fp-c', source: '', appliedMs: 0 },
    { file: 'd.zip', createdMs: Date.now() - 6 * 864e5, kind: 'auto', size: 310_000, files: 6, note: '', pinned: false, contentFingerprint: 'fp-d', source: '', appliedMs: 0 },
  ],
  current: {
    exists: true,
    files: 7,
    size: 372_000,
    modifiedMs: Date.now() - 18e5,
    contentFingerprint: 'fp-a2',
    matchedCopyFile: 'a2.zip',
    unsavedChanges: false,
    lastAppliedFile: 'a2.zip',
    lastAppliedMs: Date.now() - 18e5,
  },
  dir: 'C:/Users/yo/AppData/Roaming/visor/partidas/Juego de ejemplo [abc123]', manifestGames: 22479, hasExe: true, keep: 10,
});
function mockFiles(file: string): CopyFilesInfo {
  const m = MOCK_INFO();
  const isCurrent = m.current?.matchedCopyFile === file;
  const n = m.copies.findIndex((c) => c.file === file);
  const files: CopyFile[] = MOCK_FILES.map(([name, loc, size], j) => {
    const state: FileState = isCurrent ? 'same' : (j + n) % 4 === 0 ? 'changed' : (j + n) % 7 === 3 ? 'onlyCopy' : 'same';
    return { entry: `e${loc}/${name}`, loc, name, size, copyMs: Date.now() - (n + 1) * 864e5, nowSize: state === 'onlyCopy' ? 0 : size + (state === 'changed' ? 300 : 0), nowMs: state === 'onlyCopy' ? 0 : Date.now() - 36e5, state, registry: false };
  });
  if (!isCurrent && n % 2 === 1) files.push({ entry: 'e0/auto-3-LT1.save', loc: 0, name: 'auto-3-LT1.save', size: 0, copyMs: 0, nowSize: 60000, nowMs: Date.now() - 36e5, state: 'newNow', registry: false });
  return { locs: m.locs.slice(0, 2).map((l) => ({ path: l.path, kind: l.kind, place: l.place })), files };
}
async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!IS_TAURI) {
    const m = MOCK_INFO();
    const c = m.copies.find((x) => x.file === args?.file);
    if (cmd === 'saves_info') return structuredClone(m) as T;
    if (cmd === 'saves_status') return { games: 22479, fetchedMs: Date.now() - 864e5, defaultDir: 'C:/…/partidas', busy: false } as T;
    if (cmd === 'saves_backup') {
      const fp = `fp-${Date.now()}`;
      const n: SaveCopy = { file: `m${Date.now()}.zip`, createdMs: Date.now(), kind: 'manual', size: 381_000, files: 7, note: '', pinned: false, contentFingerprint: fp, source: '', appliedMs: 0 };
      m.copies.unshift(n);
      m.current = { exists: true, files: 7, size: 381_000, modifiedMs: n.createdMs, contentFingerprint: fp, matchedCopyFile: n.file, unsavedChanges: false, lastAppliedFile: n.file, lastAppliedMs: n.createdMs };
      return n as T;
    }
    if (cmd === 'saves_restore' && c) {
      c.appliedMs = Date.now();
      m.current = { exists: true, files: c.files, size: c.size, modifiedMs: c.appliedMs, contentFingerprint: c.contentFingerprint ?? null, matchedCopyFile: c.file, unsavedChanges: false, lastAppliedFile: c.file, lastAppliedMs: c.appliedMs };
      return { files: c.files, registry: 0, before: null } as T;
    }
    if (cmd === 'saves_restore_file') return { files: 1, registry: 0, before: null } as T;
    if (cmd === 'saves_copy_files') return mockFiles(String(args?.file)) as T;
    if (cmd === 'saves_set_note' && c) c.note = String(args?.note ?? '').trim();
    if (cmd === 'saves_set_pinned' && c) c.pinned = !!args?.pinned;
    if (cmd === 'saves_delete_copy') m.copies = m.copies.filter((x) => x.file !== args?.file);
    if (cmd === 'saves_scan_last_session') return m.suggestions as T;
    if (cmd === 'saves_scan_library') return { gamesChecked: 12, gamesDetected: 10, newlyBackedUp: 2, gamesWithSuggestions: 1, totalSuggestions: 1 } as T;
    if (cmd === 'saves_accept_suggestion') {
      const p = String(args?.path ?? '');
      m.suggestions = m.suggestions.filter((s) => s.path !== p);
      return null as T;
    }
    if (cmd === 'saves_dismiss_suggestion') {
      const p = String(args?.path ?? '');
      m.suggestions = m.suggestions.filter((s) => s.path !== p);
      return null as T;
    }
    return null as T;
  }
  const { invoke } = await import('./ipc');
  return invoke<T>(cmd, args);
}

/** Filas del cajón «Dónde guarda». */
export function savesRows(): SaveRow[] {
  const i = sv.info;
  if (!i) return [];
  const out: SaveRow[] = [];
  if (!i.manifestGames && i.hasExe) out.push({ k: 'download' });
  (i.suggestions ?? []).forEach((_, n) => out.push({ k: 'sug', i: n }));
  i.locs.forEach((_, n) => out.push({ k: 'loc', i: n }));
  // En la tablet y en un PC cliente no se pueden añadir carpetas ni archivos del PC principal.
  if (!IS_TABLET && !isClient()) {
    if (i.hasLastSession) out.push({ k: 'scan' });
    out.push({ k: 'adddir' }, { k: 'addfile' }, { k: 'import' });
  } else if (!IS_TABLET && isClient()) {
    const t = app.lib.platforms.flatMap((p) => p.titles).find((x) => x.gameId === i.gameId || x.id === i.gameId);
    if (t && installedHere(t)) out.push({ k: 'localdir' });
  }
  return out;
}

/* ---------- textos ---------- */
const WD = ['dom', 'lun', 'mar', 'mié', 'jue', 'vie', 'sáb'];
const MON = ['ene', 'feb', 'mar', 'abr', 'may', 'jun', 'jul', 'ago', 'sep', 'oct', 'nov', 'dic'];
const z = (n: number) => String(n).padStart(2, '0');
/** «Hoy, 14:03», «Ayer, 23:31», «vie 17 oct, 01:31». */
export function when(ms: number): string {
  const d = new Date(ms), now = new Date();
  const ymd = (x: Date) => x.toDateString();
  const day = ymd(d) === ymd(now) ? 'Hoy' : ymd(d) === ymd(new Date(now.getTime() - 864e5)) ? 'Ayer'
    : `${WD[d.getDay()]} ${d.getDate()} ${MON[d.getMonth()]}${d.getFullYear() !== now.getFullYear() ? ' ' + d.getFullYear() : ''}`;
  return `${day}, ${z(d.getHours())}:${z(d.getMinutes())}`;
}
/** «14:03». */
export const hhmm = (ms: number) => { const d = new Date(ms); return `${z(d.getHours())}:${z(d.getMinutes())}`; };
/** «vie 17 oct» (con el año si no es el actual). */
export function dayShort(ms: number): string {
  const d = new Date(ms);
  return `${WD[d.getDay()]} ${d.getDate()} ${MON[d.getMonth()]}${d.getFullYear() !== new Date().getFullYear() ? ' ' + d.getFullYear() : ''}`;
}
/** Cabecera de un día: «Hoy · mar 20 oct», «Ayer · lun 19 oct», «vie 17 oct». */
export function dayLabel(ms: number): string {
  const d = new Date(ms).toDateString(), now = new Date();
  const rel = d === now.toDateString() ? 'Hoy · ' : d === new Date(now.getTime() - 864e5).toDateString() ? 'Ayer · ' : '';
  return rel + dayShort(ms);
}
export const KIND_LABEL: Record<SaveCopy['kind'], string> = { auto: 'Al cerrar el juego', manual: 'Copia manual', antes: 'Respaldo previo' };
export const KIND_SHORT: Record<SaveCopy['kind'], string> = { auto: 'Al cerrar', manual: 'Manual', antes: 'Respaldo previo' };
export const STATE_LABEL: Record<FileState, string> = { same: 'Igual', changed: 'Cambiará', onlyCopy: 'Volverá', newNow: 'Se conserva' };
/** Origen corto de una ubicación: «Ren'Py», «Ludusavi», «A mano». */
export const originLabel = (l: SaveLoc) => (l.origin === 'manual' ? 'A mano' : l.label.split(' · ')[0]);

/** Comprueba si una copia coincide exactamente con la partida activa del equipo principal (o este equipo en local). */
export function isCopyActive(c: SaveCopy | undefined, info = sv.info): boolean {
  if (!c || !info?.current) return false;
  return info.current.matchedCopyFile === c.file;
}

/** En modo PC cliente: comprueba si esta copia coincide por SHA-256 con la partida guardada en este PC cliente. */
export function isCopyLocal(c: SaveCopy | undefined, local = sv.localSummary): boolean {
  if (!c?.contentFingerprint || !local?.contentFingerprint) return false;
  return c.contentFingerprint === local.contentFingerprint;
}

/** Copias visibles en el historial: oculta los respaldos «Antes de restaurar» salvo si el usuario los activa o alguno está aplicado ahora. */
export function visibleCopies(info = sv.info, showSafety = sv.showSafety): SaveCopy[] {
  const all = info?.copies ?? [];
  if (showSafety) return all;
  return all.filter((c) => c.kind !== 'antes' || isCopyActive(c, info) || isCopyLocal(c));
}

/** Número de respaldos automáticos «Antes de restaurar» ocultos en el historial. */
export function hiddenSafetyCount(info = sv.info): number {
  const all = info?.copies ?? [];
  return all.filter((c) => c.kind === 'antes' && !isCopyActive(c, info) && !isCopyLocal(c)).length;
}

/** Copia seleccionada actualmente dentro de `visibleCopies()`. */
export function selectedCopy(): SaveCopy | undefined {
  return visibleCopies()[sv.sel];
}

/** Copia que coincide exactamente con el disco actual (si existe). */
export function activeCopy(info = sv.info): SaveCopy | undefined {
  const f = info?.current?.matchedCopyFile;
  if (!f) return undefined;
  return info?.copies.find((c) => c.file === f);
}

/** Diferencia temporal compacta entre dos instantes (`2 h`, `35 min`, `3 días`). */
export function fmtDelta(diffMs: number): string {
  const abs = Math.abs(diffMs);
  if (abs < 60_000) return 'menos de 1 min';
  const mins = Math.round(abs / 60_000);
  if (mins < 60) return `${mins} min`;
  const hrs = Math.round(mins / 60);
  if (hrs < 48) return `${hrs} h`;
  const days = Math.round(hrs / 24);
  return `${days} ${days === 1 ? 'día' : 'días'}`;
}

export type CopyOrderRelation = 'active' | 'newer' | 'older' | 'unsaved';

/** Relación clara de una copia respecto a la partida aplicada ahora mismo (qué va antes o después). */
export function copyRelation(c: SaveCopy, info = sv.info): { kind: CopyOrderRelation; label: string; detail: string } {
  const cur = info?.current;
  if (isCopyActive(c, info)) {
    const applied = c.appliedMs && c.appliedMs > c.createdMs + 30_000 ? `Aplicada ${when(c.appliedMs).toLowerCase()}` : 'Coincide con el juego ahora';
    return { kind: 'active', label: 'Aplicada ahora', detail: applied };
  }
  if (cur?.unsavedChanges) {
    const refMs = cur.modifiedMs || Date.now();
    const d = c.createdMs < refMs - 60_000 ? `${fmtDelta(refMs - c.createdMs)} antes` : '';
    return { kind: 'unsaved', label: 'Anterior a tu partida actual', detail: d ? `${d} de los cambios sin copiar` : 'Hay cambios sin copiar en el juego' };
  }
  const act = activeCopy(info);
  if (act) {
    if (c.createdMs > act.createdMs + 1000) {
      return { kind: 'newer', label: 'Más reciente que la activa', detail: `${fmtDelta(c.createdMs - act.createdMs)} después de la activa` };
    }
    if (c.createdMs < act.createdMs - 1000) {
      return { kind: 'older', label: 'Anterior a la activa', detail: `${fmtDelta(act.createdMs - c.createdMs)} antes de la activa` };
    }
  }
  return { kind: 'older', label: 'Copia del historial', detail: when(c.createdMs) };
}

/** Título limpio de una copia (evita repetir «Desde X» cuando el origen ya se enseña aparte). */
export function copyTitle(c: SaveCopy): string {
  const note = c.note.trim();
  if (note && !(c.source && note.toLowerCase() === `desde ${c.source.toLowerCase()}`)) {
    return note;
  }
  if (c.source) return `Partida de ${c.source}`;
  return KIND_LABEL[c.kind];
}

/** Título corto para la fila de la lista. */
export function copyShortTitle(c: SaveCopy): string {
  const note = c.note.trim();
  if (note && !(c.source && note.toLowerCase() === `desde ${c.source.toLowerCase()}`)) {
    return note;
  }
  if (c.source) return `De ${c.source}`;
  return KIND_SHORT[c.kind];
}

export function toggleSafetyCopies() {
  const curFile = selectedCopy()?.file;
  sv.showSafety = !sv.showSafety;
  const list = visibleCopies();
  const idx = curFile ? list.findIndex((c) => c.file === curFile) : -1;
  sv.sel = idx >= 0 ? idx : Math.max(0, Math.min(sv.sel, list.length - 1));
  disarm();
  loadCmp();
}

/** Resumen de las ubicaciones: de dónde salen las partidas, cuánto ocupan y cuándo cambiaron. */
export function savesSummary(): string {
  const i = sv.info;
  if (!i || sv.loading) return 'Buscando dónde guarda sus partidas…';
  const on = i.locs.filter((l) => l.enabled && l.exists);
  if (!on.length) return i.locs.length ? 'Ninguna ubicación activa: actívalas en «Dónde guarda».' : 'No se sabe dónde guarda sus partidas: añádelas en «Dónde guarda».';
  const src = i.engine ?? (i.matched ? 'Ludusavi' : 'Rutas a mano');
  const size = on.reduce((a, l) => a + l.size, 0);
  const mod = Math.max(...on.map((l) => l.modifiedMs));
  return [src, `${on.length} ${on.length === 1 ? 'ubicación' : 'ubicaciones'}`, fmtBytes(size), mod ? `cambió ${fmtAgo(mod).toLowerCase()}` : '']
    .filter(Boolean).join(' · ');
}

/** Línea de ayuda de la fila enfocada del cajón. */
export function rowHelp(r: SaveRow | undefined): string {
  const i = sv.info;
  if (!i || !r) return '';
  switch (r.k) {
    case 'download': return 'Base libre con dónde guarda sus partidas cada juego (más de 20.000). Se descarga una vez (18 MB) y se actualiza desde Ajustes › Partidas.';
    case 'sug': {
      const s = i.suggestions[r.i];
      if (!s) return '';
      return `${s.reason} · ${s.path} · Pulsa A para añadirla y copiarla en 1 clic, X para descartarla o RB para ignorarla siempre.`;
    }
    case 'scan': return 'Busca carpetas creadas o modificadas durante la última partida registrada de este juego en AppData, Documentos, Saved Games, Steam y la carpeta del juego.';
    case 'loc': {
      const l = i.locs[r.i];
      const extra = l.kind === 'path' && l.exists ? ` · ${l.files} ${l.files === 1 ? 'archivo' : 'archivos'}${l.modifiedMs ? `, cambió ${fmtAgo(l.modifiedMs).toLowerCase()}` : ''}` : l.exists ? '' : ' · ahora no existe';
      return `${l.path}${extra} · ${l.label}`;
    }
    case 'adddir': return 'Si sus partidas están en otro sitio, elige la carpeta.';
    case 'import': {
      const p = sv.confirm === 'import' ? sv.pendingImport?.plan : null;
      if (!p) return 'Un .zip exportado en otro PC: cada carpeta suya va a la de este equipo. Antes se guarda lo que hay aquí.';
      const to = p.locs.filter((l) => l.to).map((l) => l.to).join(' · ');
      return `${p.files} archivos de ${fmtAgo(p.createdMs).toLowerCase()} → ${to || 'el registro'}${p.gameId !== i.gameId ? ` · OJO: es de «${p.gameName}», otro juego` : ''}${p.localNewer ? ' · OJO: lo de aquí es más reciente' : ''}`;
    }
    case 'addfile': return 'Para juegos que guardan en un único archivo.';
    case 'localdir': return 'Si este juego guarda en una ruta especial en este equipo cliente, indícala para sincronizar partidas automáticamente.';
  }
}

/** Entradas del menú ⋯ de la copia elegida. */
export function menuItems(): Array<{ id: MenuId; label: string }> {
  const c = selectedCopy();
  if (!c) return [];
  // Exportar el .zip y abrir en el explorador solo existen en el PC.
  return [
    { id: 'note', label: c.note ? 'Cambiar la nota…' : 'Escribir nota…' },
    { id: 'pin', label: c.pinned ? 'Quitar de fijadas' : 'Fijar' },
    ...(IS_TABLET || isClient() ? [] : [
      { id: 'export' as const, label: 'Exportar .zip…' },
      { id: 'verify' as const, label: 'Verificar copias' },
      { id: 'open' as const, label: 'Abrir en el explorador' },
    ]),
    { id: 'del', label: sv.confirm === 'del' ? '¿Seguro? Otra vez' : 'Borrar copia' },
  ];
}

/** Archivos de la tabla con el filtro aplicado. */
export function visibleFiles(): CopyFile[] {
  const f = sv.cmp?.files ?? [];
  return sv.filter === 'all' ? f : f.filter((x) => x.state === sv.filter);
}

/* ---------- acciones ---------- */
let cmpTimer: ReturnType<typeof setTimeout> | undefined;
let cmpSeq = 0;
/** Carga la comparación de la copia elegida (con un respiro por si se recorre la lista deprisa). */
function loadCmp() {
  clearTimeout(cmpTimer);
  const c = selectedCopy();
  const seq = ++cmpSeq;
  sv.cmp = null;
  if (!c) { sv.cmpLoading = false; return; }
  sv.cmpLoading = true;
  cmpTimer = setTimeout(async () => {
    try {
      const r = await call<CopyFilesInfo>('saves_copy_files', { id: sv.info!.gameId, file: c.file });
      if (seq === cmpSeq) sv.cmp = r;
    } catch (e) {
      if (seq === cmpSeq) toastErr('No se pudo comparar la partida', e, 3200);
    }
    if (seq === cmpSeq) sv.cmpLoading = false;
  }, 140);
}

let confirmTimer: ReturnType<typeof setTimeout> | undefined;
/** Primera pulsación de una acción de dos: se arma y caduca a los 3,5 s (o se queda armada hasta mover o B si es `sticky`). */
function arm(key: string, sticky = false) {
  sv.confirm = key;
  blip(520);
  clearTimeout(confirmTimer);
  if (!sticky) confirmTimer = setTimeout(() => { if (sv.confirm === key) sv.confirm = ''; }, CONFIRM_MS);
}
function disarm() { sv.confirm = ''; clearTimeout(confirmTimer); }

async function refreshLocalSummary(gameId: string) {
  if (!IS_TAURI || IS_TABLET || !isClient()) { sv.localSummary = null; return; }
  const t = app.lib.platforms.flatMap((p) => p.titles).find((x) => x.gameId === gameId || x.id === gameId);
  if (!t || !installedHere(t)) { sv.localSummary = null; return; }
  try {
    sv.localSummary = await localSavesInfo(t.id);
  } catch {
    sv.localSummary = null;
  }
}

export async function reloadSaves(preferFile?: string) {
  if (!sv.info) return;
  const keep = preferFile ?? selectedCopy()?.file;
  try {
    const [info] = await Promise.all([
      call<SavesInfo>('saves_info', { id: sv.info.gameId }),
      refreshLocalSummary(sv.info.gameId),
    ]);
    sv.info = info;
  } catch (e) { toastErr('No se pudieron cargar las copias', e, 3200); }
  const vis = visibleCopies();
  const at = keep ? vis.findIndex((c) => c.file === keep) : -1;
  const nextSel = at >= 0 ? at : Math.max(0, Math.min(sv.sel, vis.length - 1));
  const changed = at < 0 || nextSel !== sv.sel;
  sv.sel = nextSel;
  sv.row = Math.max(0, Math.min(sv.row, savesRows().length - 1));
  if (changed) loadCmp();
}

/** Recarga solo la comparación (tras restaurar, cambian los archivos de ahora). */
async function refreshAll(preferFile?: string) {
  await reloadSaves(preferFile);
  loadCmp();
}

let openSeq = 0;

export async function openSaves(gameId: string, name: string) {
  const seq = ++openSeq;
  sv.info = { gameId, name, matched: null, engine: null, locs: [], suggestions: [], hasLastSession: false, copies: [], dir: '', manifestGames: 1, hasExe: false, keep: 10 };
  sv.focus = 'list'; sv.sel = 0; sv.row = 0; sv.fileRow = 0; sv.filter = 'all'; sv.menuXY = null; sv.cmp = null;
  sv.showSafety = false; sv.localSummary = null;
  sv.busy = ''; sv.loading = true; disarm();
  pushOverlay('saves');
  blip(1320);
  try {
    const [info] = await Promise.all([
      call<SavesInfo>('saves_info', { id: gameId }),
      refreshLocalSummary(gameId),
    ]);
    if (seq !== openSeq) return;
    sv.info = info;
    // Selecciona por defecto la copia aplicada ahora mismo si existe, para ver de inmediato cuál está activa.
    const vis = visibleCopies(info, false);
    const activeIdx = info.current?.matchedCopyFile ? vis.findIndex((c) => c.file === info.current!.matchedCopyFile) : -1;
    sv.sel = activeIdx >= 0 ? activeIdx : 0;
    // Sin ubicaciones no hay nada que copiar: se empieza por «Dónde guarda».
    if (!sv.info.locs.length) sv.focus = 'locs';
    // La primera vez, la base de Ludusavi se descarga sola.
    if (!sv.info.manifestGames && sv.info.hasExe) void downloadManifest();
    loadCmp();
  } catch (e) {
    if (seq !== openSeq) return;
    toastErr('No se pudieron abrir las partidas', e, 3200);
    if (app.overlay === 'saves') popOverlay();
  }
  if (seq === openSeq) sv.loading = false;
}

export async function downloadManifest() {
  if (sv.busy) return;
  sv.busy = 'download';
  toast('Descargando la base de Ludusavi…', 0);
  try {
    sv.status = await call<SavesStatus>('saves_update_manifest');
    toast(`Base de Ludusavi lista: ${sv.status.games.toLocaleString('es')} juegos`, 2600);
  } catch (e) { toastErr('No se pudo descargar la lista de juegos', e, 4200); }
  sv.busy = '';
  await reloadSaves();
}

async function pickFile(): Promise<string | null> {
  if (!IS_TAURI) return null;
  const { open } = await import('@tauri-apps/plugin-dialog');
  const r = await open({ multiple: false, directory: false, title: 'Archivo de partida' });
  return typeof r === 'string' ? r : null;
}

/** Fila del cajón «Dónde guarda». */
async function act(r: SaveRow) {
  const i = sv.info;
  if (!i || sv.loading) return;
  try {
    if (r.k === 'download') await downloadManifest();
    else if (r.k === 'sug') {
      const s = i.suggestions[r.i];
      if (!s || sv.busy) return;
      sv.busy = 'accept';
      try {
        const copy = await call<SaveCopy | null>('saves_accept_suggestion', { id: i.gameId, path: s.path });
        blip(1320);
        toast(copy ? `Ubicación añadida y primera copia guardada (${copy.files} archivos)` : 'Ubicación añadida', 3200);
        await refreshAll();
      } finally {
        sv.busy = '';
      }
    } else if (r.k === 'scan') {
      if (sv.busy) return;
      sv.busy = 'scan';
      try {
        const found = await call<SaveSuggestion[]>('saves_scan_last_session', { id: i.gameId });
        await reloadSaves();
        sv.row = 0;
        toast(found.length ? `Detectadas ${found.length} ${found.length === 1 ? 'carpeta posible' : 'carpetas posibles'} en la última partida` : 'No se encontraron carpetas nuevas en la última partida', 3600);
      } finally {
        sv.busy = '';
      }
    } else if (r.k === 'loc') {
      const l = i.locs[r.i];
      await call('saves_set_enabled', { id: i.gameId, path: l.path, kind: l.kind, enabled: !l.enabled });
      l.enabled = !l.enabled; // al momento; la recarga lo confirma
      blip(1320);
      await reloadSaves();
    } else if (r.k === 'import') {
      await importCopy();
    } else if (r.k === 'localdir') {
      await pickLocalSaveFolder(i.gameId, i.name);
    } else {
      const p = r.k === 'adddir' ? await backend.pickFolder('Carpeta de partidas') : await pickFile();
      if (!p) return;
      await call('saves_add', { id: i.gameId, path: p });
      await reloadSaves();
      toast('Ubicación añadida');
    }
  } catch (e) {
    const what = r.k === 'loc' ? 'No se pudo cambiar la ubicación' : r.k === 'import' ? 'No se pudo importar la copia' : r.k === 'download' ? 'No se pudo descargar la lista de juegos' : 'No se pudo añadir la ubicación';
    toastErr(what, e, 4200);
  }
}

async function pickZip(): Promise<string | null> {
  if (!IS_TAURI) return null;
  const { open } = await import('@tauri-apps/plugin-dialog');
  const r = await open({ multiple: false, directory: false, title: 'Copia de partidas de otro equipo', filters: [{ name: 'Copia de partidas (.zip)', extensions: ['zip'] }] });
  return typeof r === 'string' ? r : null;
}

/** Importar una copia de otro PC: la primera pulsación elige el .zip y enseña a dónde va; la segunda la restaura. */
async function importCopy() {
  const i = sv.info;
  if (!i || sv.busy) return;
  const pend = sv.confirm === 'import' ? sv.pendingImport : null;
  if (!pend) {
    if (!IS_TAURI) { toast('Importar copia (simulado en el navegador)'); return; }
    const file = await pickZip();
    if (!file) return;
    const plan = await call<ImportPlan>('saves_import_preview', { id: i.gameId, file });
    if (!plan.files) { toast('Ninguna carpeta de esa copia casa con las de este juego aquí. Añade la carpeta y vuelve a probar', 4800); return; }
    sv.pendingImport = { file, plan };
    arm('import', true);
    const other = plan.gameId !== i.gameId ? ` Es de «${plan.gameName}».` : '';
    toast(`${plan.localNewer ? 'Lo de aquí es más reciente que la copia. ' : ''}${other}Pulsa otra vez para importar (B o moverte cancela)`, 7000);
    return;
  }
  disarm();
  sv.pendingImport = null;
  sv.busy = 'restore';
  toast('Importando…', 0);
  try {
    const rep = await call<{ files: number; registry: number }>('saves_import', { id: i.gameId, file: pend.file });
    toast(`Importados ${rep.files} archivos${rep.registry ? ` y ${rep.registry} claves del registro` : ''}. Lo que había quedó en otra copia`, 4200);
  } catch (e) { toastErr('No se pudo importar la copia', e, 4200); }
  sv.busy = '';
  await refreshAll();
}

/** Copia manual ahora. */
export async function backupNow() {
  const i = sv.info;
  if (!i || sv.loading || sv.busy) return;
  sv.busy = 'backup';
  try {
    const c = await call<SaveCopy>('saves_backup', { id: i.gameId });
    toast(`Copia guardada (${c.files} archivos, ${fmtBytes(c.size)})`, 3200);
    sv.fileRow = 0; sv.filter = 'all';
    await refreshAll(c.file);
  } catch (e) { toastErr('No se pudo guardar la copia', e, 4200); }
  sv.busy = '';
}

/** Restaurar la copia elegida: dos pulsaciones. */
export async function restoreCopy() {
  const i = sv.info, c = selectedCopy();
  if (!i || !c || sv.busy || sv.loading) return;
  if (isCopyActive(c, i) && !sv.cleanNew) {
    toast('Esta copia ya es la partida aplicada ahora', 2400);
    blip(520);
    return;
  }
  if (sv.confirm !== 'all') { arm('all'); return; }
  disarm();
  sv.busy = 'restore';
  toast('Restaurando…', 0);
  try {
    const rep = await call<{ files: number; registry: number; before?: SaveCopy | null }>('saves_restore', { id: i.gameId, file: c.file, cleanNew: sv.cleanNew });
    const extra = rep.before ? '. Tus cambios previos quedaron en un respaldo' : '';
    toast(`Aplicada: ${rep.files} archivos${rep.registry ? ` y ${rep.registry} claves` : ''}${extra}`, 4200);
    await refreshAll(c.file);
  } catch (e) { toastErr('No se pudo restaurar la copia', e, 4200); }
  sv.busy = '';
}

/** Restaurar un solo archivo de la copia: dos pulsaciones. */
export async function restoreFile(f: CopyFile) {
  const i = sv.info, c = selectedCopy();
  if (!i || !c || sv.busy || sv.loading) return;
  if (f.state === 'newNow') { toast('Ese archivo no está en la copia'); return; }
  if (sv.confirm !== f.entry) { arm(f.entry); return; }
  disarm();
  sv.busy = 'restore';
  toast('Restaurando…', 0);
  try {
    const rep = await call<{ before?: SaveCopy | null }>('saves_restore_file', { id: i.gameId, file: c.file, entry: f.entry });
    toast(`Restaurado ${f.name}${rep?.before ? '. Tus cambios previos quedaron en un respaldo' : ''}`, 4200);
  } catch (e) { toastErr('No se pudo restaurar el archivo', e, 4200); }
  sv.busy = '';
  await refreshAll(c.file);
}

export async function togglePin() {
  const i = sv.info, c = selectedCopy();
  if (!i || !c) return;
  try {
    await call('saves_set_pinned', { id: i.gameId, file: c.file, pinned: !c.pinned });
    toast(c.pinned ? 'Copia sin fijar' : 'Copia fijada: no se borrará al rotar', 2400);
    blip(1320);
    await reloadSaves(c.file);
  } catch (e) { toastErr('No se pudo fijar la copia', e, 3200); }
}

function editNote() {
  const i = sv.info, c = selectedCopy();
  if (!i || !c) return;
  const file = c.file;
  openOsk({
    label: 'Nota de la copia', value: c.note, maxLen: 80, capitalize: true, hint: 'Para reconocerla luego («antes del final», «ruta de Yuri»)',
    onDone: async (v) => {
      try { await call('saves_set_note', { id: i.gameId, file, note: v }); await reloadSaves(file); } catch (e) { toastErr('No se pudo guardar la nota', e, 3200); }
    },
  });
}

async function exportCopy() {
  const i = sv.info, c = selectedCopy();
  if (!i || !c) return;
  if (!IS_TAURI) { toast('Exportar .zip (simulado en el navegador)'); return; }
  try {
    const base = c.file.split(/[\\/]/).pop() ?? 'copia.zip';
    const dest = await backend.pickSaveZip(base);
    if (!dest) return;
    await call('saves_export_copy', { id: i.gameId, file: c.file, dest });
    toast('Copia exportada');
  } catch (e) { toastErr('No se pudo exportar la copia', e, 3200); }
}

async function openCopy() {
  const c = selectedCopy();
  if (!c) return;
  try {
    if (IS_TAURI) await backend.reveal(c.file);
    else toast('Abrir en el explorador (simulado en el navegador)');
  } catch (e) { toastErr('No se pudo abrir la carpeta', e, 3200); }
}

async function deleteCopy() {
  const i = sv.info, c = selectedCopy();
  if (!i || !c) return;
  if (sv.confirm !== 'del') { arm('del'); return; }
  disarm();
  closeMenu();
  const visLen = visibleCopies().length;
  try {
    await call('saves_delete_copy', { id: i.gameId, file: c.file });
    toast('Copia borrada');
    sv.sel = Math.max(0, sv.sel - (sv.sel >= visLen - 1 ? 1 : 0));
    await refreshAll();
  } catch (e) { toastErr('No se pudo borrar la copia', e, 3200); }
}

async function verifyCopies() {
  const i = sv.info;
  if (!i) return;
  toast('Verificando integridad de las copias…', 0);
  try {
    const rep = await call<VerifyReport>('saves_verify', { id: i.gameId });
    if (rep.corrupt.length) {
      toast(`${rep.corrupt.length} de ${rep.checked} copias presentan errores (${fmtBytes(rep.totalBytes)})`, 5200);
      blip(220);
    } else {
      toast(`${rep.ok} ${rep.ok === 1 ? 'copia verificada' : 'copias verificadas'} sin errores (${fmtBytes(rep.totalBytes)})`, 3600);
      blip(1320);
    }
  } catch (e) { toastErr('No se pudieron verificar las copias', e, 3600); }
}

/** Ejecuta una entrada del menú ⋯. */
export function runMenu(id: MenuId) {
  if (id === 'del') { void deleteCopy(); return; }
  closeMenu();
  if (id === 'note') editNote();
  else if (id === 'pin') void togglePin();
  else if (id === 'export') void exportCopy();
  else if (id === 'verify') void verifyCopies();
  else if (id === 'open') void openCopy();
}

export function openMenu(xy: [number, number] | null = null) {
  if (!selectedCopy()) return;
  disarm();
  sv.menuXY = xy; sv.menuRow = 0; sv.focus = 'menu';
  blip(880);
}
export function closeMenu() {
  if (sv.focus === 'menu') sv.focus = 'list';
  if (sv.confirm === 'del') disarm();
}

/** X: quita una ubicación añadida a mano, o descarta una sugerencia detectada. */
async function removeManual(r: SaveRow) {
  const i = sv.info;
  if (!i) return;
  if (r.k === 'sug') {
    await dismissSuggestion(r.i, false);
    return;
  }
  if (r.k !== 'loc' || i.locs[r.i].origin !== 'manual') return;
  const key = `rm:${i.locs[r.i].path}`;
  if (sv.confirm !== key) { arm(key); toast('Pulsa X otra vez para quitar esta ubicación', CONFIRM_MS); return; }
  disarm();
  try {
    await call('saves_remove', { id: i.gameId, path: i.locs[r.i].path });
    toast('Ubicación quitada');
    await reloadSaves();
  } catch (e) { toastErr('No se pudo quitar la ubicación', e, 3200); }
}

/** Descarta una sugerencia (solo para este juego, o globalmente para todos si `global = true`). */
export async function dismissSuggestion(index: number, global: boolean) {
  const i = sv.info;
  const s = i?.suggestions[index];
  if (!i || !s || sv.busy) return;
  try {
    await call('saves_dismiss_suggestion', { id: i.gameId, path: s.path, global });
    blip(520);
    toast(global ? 'Carpeta ignorada para todos los juegos' : 'Sugerencia descartada', 2400);
    await reloadSaves();
  } catch (e) { toastErr('No se pudo descartar la sugerencia', e, 3200); }
}

/** Y en el cajón: abre la ubicación enfocada (o la carpeta de copias). */
async function reveal(r: SaveRow | undefined) {
  const i = sv.info;
  if (!i) return;
  try {
    if (r?.k === 'sug') {
      const s = i.suggestions[r.i];
      if (s) await backend.reveal(s.path.replace(/\//g, '\\'));
    } else if (r?.k === 'loc') {
      const l = i.locs[r.i];
      if (l.kind === 'registry') { toast('Es una clave del registro: ábrela con regedit', 2600); return; }
      // Con comodines se abre la parte fija de la ruta.
      const fixed = l.path.split(/[\\/]/).filter((c, n, a) => !a.slice(0, n + 1).some((x) => /[*?]/.test(x))).join('\\');
      await backend.reveal(fixed);
    } else if (IS_TAURI) {
      const { invoke } = await import('./ipc');
      await invoke('saves_open_dir', { id: i.gameId });
    } else toast('Abrir carpeta (simulado en el navegador)');
  } catch (e) { toastErr('No se pudo mostrar en el Explorador', e, 3200); }
}

/** Elige una copia de la lista visible. */
export function selectCopy(n: number) {
  const max = Math.max(0, visibleCopies().length - 1);
  n = Math.max(0, Math.min(max, n));
  if (n === sv.sel) return;
  sv.sel = n; sv.fileRow = 0; sv.filter = 'all';
  disarm();
  loadCmp();
}

export function setFilter(f: FileFilter) {
  sv.filter = f; sv.fileRow = 0; disarm();
}

export function pickRow(n: number) { sv.row = n; }

export function openLocs() {
  if (sv.focus === 'locs') return;
  disarm();
  sv.focus = 'locs'; sv.row = 0;
  blip(880);
  if (sv.info && !sv.info.hasExe && IS_TAURI && !IS_TABLET) {
    void call<EmulatorTemplate[]>('saves_emulator_templates').then((list) => {
      sv.emulatorTemplates = list ?? [];
    }).catch(() => {});
  }
}

/** Añade rápidamente una ruta de plantilla de emulador en «Dónde guarda». */
export async function addEmulatorTemplate(tpl: EmulatorTemplate) {
  const i = sv.info;
  if (!i) return;
  if (!tpl.exists) {
    toast(`No existe ${tpl.path} en este equipo`, 3200);
    blip(220);
    return;
  }
  try {
    await call('saves_add', { id: i.gameId, path: tpl.path });
    toast(`Añadida carpeta de ${tpl.name}`, 2800);
    blip(1320);
    await reloadSaves();
  } catch (e) { toastErr(`No se pudo añadir ${tpl.name}`, e, 3600); }
}
export function closeLocs() { if (sv.focus === 'locs') sv.focus = 'list'; disarm(); }

export function focusTable() {
  if (!visibleFiles().length) { blip(220); return; }
  sv.focus = 'table'; sv.fileRow = Math.min(sv.fileRow, visibleFiles().length - 1);
  disarm();
}

/** Clic en una fila del cajón. */
export function locsClick(n: number) { sv.row = n; const r = savesRows()[n]; if (r) void act(r); }

export function savesCmd(c: string) {
  const copy = selectedCopy();
  if (sv.focus === 'locs') {
    const rows = savesRows();
    const r = rows[sv.row];
    if (c === 'up') { sv.row = Math.max(0, sv.row - 1); disarm(); blip(880); }
    else if (c === 'down') { sv.row = Math.min(rows.length - 1, sv.row + 1); disarm(); blip(880); }
    else if (c === 'a' && r) void act(r);
    else if (c === 'x' && r) void removeManual(r);
    else if (c === 'rb' && r?.k === 'sug') void dismissSuggestion(r.i, true);
    else if (c === 'y' && !IS_TABLET && !isClient()) void reveal(r);
    else if (c === 'b' || c === 'lb' || c === 'left') { closeLocs(); blip(520); }
    return;
  }
  if (sv.focus === 'menu') {
    const items = menuItems();
    if (c === 'up') { sv.menuRow = Math.max(0, sv.menuRow - 1); disarm(); blip(880); }
    else if (c === 'down') { sv.menuRow = Math.min(items.length - 1, sv.menuRow + 1); disarm(); blip(880); }
    else if (c === 'a' && items[sv.menuRow]) runMenu(items[sv.menuRow].id);
    else if (c === 'b' || c === 'y' || c === 'left') { closeMenu(); blip(520); }
    return;
  }
  if (sv.focus === 'table') {
    const rows = visibleFiles();
    const f = rows[sv.fileRow];
    if (c === 'up') { sv.fileRow = Math.max(0, sv.fileRow - 1); disarm(); blip(880); }
    else if (c === 'down') { sv.fileRow = Math.min(rows.length - 1, sv.fileRow + 1); disarm(); blip(880); }
    else if (c === 'left' || c === 'b') { sv.focus = 'list'; disarm(); blip(520); }
    else if (c === 'lb') setFilter((['all', 'changed', 'onlyCopy', 'newNow', 'same'] as FileFilter[])[(['all', 'changed', 'onlyCopy', 'newNow', 'same'].indexOf(sv.filter) + 4) % 5]);
    else if (c === 'rb') setFilter((['all', 'changed', 'onlyCopy', 'newNow', 'same'] as FileFilter[])[(['all', 'changed', 'onlyCopy', 'newNow', 'same'].indexOf(sv.filter) + 1) % 5]);
    else if (c === 'a' && f) void restoreFile(f);
    else if (c === 'x') void togglePin();
    else if (c === 'y') openMenu();
    return;
  }
  // Lista de copias
  if (c === 'up') { selectCopy(sv.sel - 1); blip(880); }
  else if (c === 'down') { selectCopy(sv.sel + 1); blip(880); }
  else if (c === 'right') focusTable();
  else if (c === 'a') { if (copy) void restoreCopy(); else void backupNow(); }
  else if (c === 'x') void togglePin();
  else if (c === 'y') openMenu();
  else if (c === 'lb' || c === 'lt') openLocs();
  else if (c === 'rb' || c === 'rt') void backupNow();
  else if (c === 'b') { disarm(); popOverlay(); blip(520); }
}

/* ---------- Ajustes › Partidas ---------- */
export async function refreshSavesStatus() {
  try { sv.status = await call<SavesStatus>('saves_status'); } catch { sv.status = null; }
}
export function ludusaviLabel(): string {
  const s = sv.status;
  if (sv.busy === 'download') return 'Descargando…';
  if (!s || !s.games) return 'Sin descargar';
  return `${s.games.toLocaleString('es')} juegos · ${fmtAgo(s.fetchedMs).toLowerCase()}`;
}
export async function updateManifestFromSettings() {
  if (sv.busy) return;
  sv.busy = 'download';
  toast('Actualizando la base de Ludusavi…', 0);
  try {
    sv.status = await call<SavesStatus>('saves_update_manifest');
    toast(`Base de Ludusavi al día: ${sv.status.games.toLocaleString('es')} juegos`, 2600);
  } catch (e) { toastErr('No se pudo actualizar la lista de juegos', e, 4200); }
  sv.busy = '';
}

export interface LibrarySavesScanReport {
  gamesChecked: number;
  gamesDetected: number;
  newlyBackedUp: number;
  gamesWithSuggestions: number;
  totalSuggestions: number;
}
export function libraryScanLabel(): string {
  return sv.busy === 'libscan' ? 'Analizando…' : 'Ahora';
}
export async function scanLibrarySavesFromSettings() {
  if (sv.busy) return;
  sv.busy = 'libscan';
  toast('Analizando partidas en toda la biblioteca…', 0);
  try {
    const rep = await call<LibrarySavesScanReport>('saves_scan_library', { backupMissing: app.config.savesAuto });
    const parts = [`${rep.gamesDetected}/${rep.gamesChecked} detectados`];
    if (rep.newlyBackedUp) parts.push(`${rep.newlyBackedUp} ${rep.newlyBackedUp === 1 ? 'copia nueva' : 'copias nuevas'}`);
    if (rep.gamesWithSuggestions) parts.push(`${rep.gamesWithSuggestions} con sugerencias`);
    toast(`Biblioteca analizada: ${parts.join(' · ')}`, 4800);
  } catch (e) { toastErr('No se pudo analizar la biblioteca', e, 4200); }
  sv.busy = '';
}

/** Avisos de la copia automática y sugerencias detectadas al cerrar un juego. */
export async function listenSaves() {
  if (!IS_TAURI) return;
  const { listen } = await import('./ipc');
  // Llega justo después del aviso de «Has jugado…»: se deja leer ese primero.
  void listen<{ message: string; error: boolean }>('saves-copied', (e) =>
    setTimeout(() => toast(e.payload.message, e.payload.error ? 5200 : 2600), 3400));
  void listen<{ id: string; name: string; count: number; topPlace: string }>('saves-suggested', (e) => {
    const { name, count, topPlace } = e.payload;
    const msg = count === 1
      ? `Posibles partidas de ${name} en ${topPlace}. Revísalo en Partidas › Dónde guarda.`
      : `Detectadas ${count} posibles carpetas de partidas de ${name}. Revísalas en Partidas › Dónde guarda.`;
    setTimeout(() => toast(msg, 5200), 3600);
  });
  void listen<LibrarySavesScanReport>('saves-library-scan', (e) => {
    const r = e.payload;
    const parts: string[] = [];
    if (r.newlyBackedUp) parts.push(`${r.newlyBackedUp} ${r.newlyBackedUp === 1 ? 'copia inicial creada' : 'copias iniciales creadas'}`);
    if (r.gamesWithSuggestions) parts.push(`sugerencias nuevas para ${r.gamesWithSuggestions} ${r.gamesWithSuggestions === 1 ? 'juego' : 'juegos'}`);
    if (parts.length) toast(`Partidas de la biblioteca: ${parts.join(' · ')}`, 4800);
  });
}
