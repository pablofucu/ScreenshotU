// Sustituto de `@tauri-apps/api/core` para la UI de escritorio fuera de Tauri (tablet; mañana, nube).
// `invoke` habla con `POST /api/v1/call`; las lecturas se guardan en IndexedDB para seguir funcionando sin el PC
// y los cambios simples hechos sin conexión van a un buzón (outbox) que se envía en cuanto el servidor vuelve.
import { endpoint, type Endpoint } from './config';
import { isLive, markOffline, markOnline, remoteStatus } from './status.svelte';
import { onServerUp, startEventLoop } from './event';
import { outboxDrops } from './outbox';

export const OFFLINE_MSG = 'Sin conexión con el PC';

/** Revisión del API que habla esta interfaz (el servidor responde 426 si es demasiado vieja). */
const API_REV = '3';

/** Nombre del PC principal cuando esta interfaz es un PC cliente (null = tablet). */
let clientPc: string | null = null;
/** PC cliente: sin conexión no se guarda nada en el buzón (solo lectura) y «Jugar» espera a que abra Moonlight. */
export function setClientPc(name: string | null) { clientPc = name; }

/** Comandos de solo lectura: su último resultado se guarda y se sirve sin conexión. */
const READS = new Set([
  'get_config', 'cached_library', 'scan_library', 'get_favorites', 'get_collections', 'game_stats', 'get_thumb',
  'get_game_achievements', 'get_achievements_summary', 'week_achievements', 'achievements_overview', 'get_achievements_card_variant',
  'saves_info', 'saves_status', 'saves_copy_files', 'readstats_get', 'readstats_live',
  'phrases_list', 'phrases_get', 'phrases_due_count', 'phrases_media_dir', 'novel_get_prefs',
  'sgdb_local', 'sgdb_info', 'magpie_status', 'audio_outputs', 'startup_notices', 'library_info', 'releases_list',
]);
/** Sin caché propia, se responde con la de otro comando (el escaneo completo cae a la última biblioteca guardada). */
const FALLBACK: Record<string, string> = { scan_library: 'cached_library', cached_library: 'scan_library' };
/** Escrituras de estado seguras para guardar en el buzón y reenviar más tarde, en orden. */
const OUTBOX = new Set([
  'set_favorite', 'set_title_status', 'set_pending_order', 'snooze_stalled', 'save_collections', 'set_hidden',
  'set_accent_override', 'set_sort_pref', 'set_release_date', 'save_config', 'saves_set_note', 'saves_set_pinned',
  'phrases_update', 'phrases_grade',
]);

/* ---------- IndexedDB ---------- */
const DB = 'visor-tablet';
let dbp: Promise<IDBDatabase> | null = null;
function db(): Promise<IDBDatabase> {
  return (dbp ??= new Promise((ok, ko) => {
    try {
      const r = indexedDB.open(DB, 1);
      r.onupgradeneeded = () => {
        r.result.createObjectStore('reads', { keyPath: 'key' });
        r.result.createObjectStore('outbox', { autoIncrement: true });
      };
      r.onsuccess = () => ok(r.result);
      r.onerror = () => { dbp = null; ko(r.error); };
    } catch (e) {
      dbp = null;
      ko(e);
    }
  }));
}
function tx<T>(store: string, mode: IDBTransactionMode, f: (s: IDBObjectStore) => IDBRequest<T>): Promise<T | undefined> {
  return db().then((d) => new Promise<T | undefined>((ok) => {
    try {
      const r = f(d.transaction(store, mode).objectStore(store));
      r.onsuccess = () => ok(r.result);
      r.onerror = () => ok(undefined);
    } catch { ok(undefined); }
  }), () => undefined);
}

const readKey = (ep: Endpoint, cmd: string, args: unknown) => `${ep.id ?? ep.base}|${cmd}|${JSON.stringify(args ?? {})}`;
/** Clave de antes (IP:puerto): se sigue leyendo si no hay copia con el id del PC. */
const legacyKey = (ep: Endpoint, cmd: string, args: unknown) => `${ep.base}|${cmd}|${JSON.stringify(args ?? {})}`;
async function cacheGet<T>(key: string, legacy?: string): Promise<{ v: T } | null> {
  const r = (await tx<{ key: string; v: T }>('reads', 'readonly', (s) => s.get(key))) ?? (legacy && legacy !== key ? await tx<{ key: string; v: T }>('reads', 'readonly', (s) => s.get(legacy)) : undefined) ?? null;
  return r ? { v: r.v } : null;
}
const cachePut = (key: string, v: unknown) => tx('reads', 'readwrite', (s) => s.put({ key, v, at: Date.now() }));

interface OutItem { base: string; hostId?: string; cmd: string; args: unknown }
const outMatches = (v: OutItem, ep: Endpoint) => (ep.id && v.hostId ? v.hostId === ep.id : v.base === ep.base);
const outAll = () => db().then((d) => new Promise<Array<{ k: IDBValidKey; v: OutItem }>>((ok) => {
  const out: Array<{ k: IDBValidKey; v: OutItem }> = [];
  try {
    const c = d.transaction('outbox').objectStore('outbox').openCursor();
    c.onsuccess = () => { const cur = c.result; if (cur) { out.push({ k: cur.key, v: cur.value }); cur.continue(); } else ok(out); };
    c.onerror = () => ok(out);
  } catch { ok(out); }
})).catch(() => []);
async function refreshPending() {
  const ep = endpoint();
  const all = await outAll();
  remoteStatus.pending = ep ? all.filter((x) => outMatches(x.v, ep)).length : 0;
}

/* ---------- red ---------- */
class NetFail extends Error {}

async function http(ep: Endpoint, path: string, init: RequestInit, ms: number): Promise<Response> {
  const ctl = new AbortController();
  const t = setTimeout(() => ctl.abort(), ms);
  try {
    return await fetch(`${ep.base}${path}`, { ...init, signal: ctl.signal, cache: 'no-store' });
  } catch { throw new NetFail(); } finally { clearTimeout(t); }
}

let probing: Promise<boolean> | null = null;
let probedAt = 0;
/** Comprobación corta de alcance (si el servidor ya está vivo no hace falta) (≈3,5 s): evita que cada lectura espere el tiempo de red entero estando el PC apagado. */
function probe(ep: Endpoint): Promise<boolean> {
  if (probing) return probing;
  if (Date.now() - probedAt < 4000) return Promise.resolve(false);
  probing = http(ep, '/api/v1/hello', {}, 3500).then((r) => r.ok, () => false).then((ok) => {
    probedAt = ok ? 0 : Date.now();
    if (ok) { markOnline(); onUp(); } else markOffline();
    return ok;
  }).finally(() => { probing = null; });
  return probing;
}

let onUnpairedCb: (() => void) | null = null;
/** Gancho ante 401 del servidor (el PC cliente borra el token y abre el aviso de desemparejado). */
export function setOnUnpaired(fn: (() => void) | null) { onUnpairedCb = fn; }

let onNetFailCb: (() => Promise<boolean>) | null = null;
/** Gancho ante fallo de red: el PC cliente puede re-sondear otra dirección (LAN ↔ Tailscale) y devolver `true` si cambió. */
export function setOnNetFail(fn: (() => Promise<boolean>) | null) { onNetFailCb = fn; }

async function callServer(ep: Endpoint, cmd: string, args: unknown, ms: number, onStatus?: (n: number) => void): Promise<unknown> {
  const r = await http(ep, '/api/v1/call', {
    method: 'POST',
    headers: { Authorization: `Bearer ${ep.code}`, 'Content-Type': 'application/json', 'X-Visor-Api': API_REV },
    body: JSON.stringify({ cmd, args: args ?? {} }),
  }, ms);
  markOnline();
  onStatus?.(r.status);
  // 429: el PC bloquea un minuto esta dirección tras 10 intentos con un token que no vale (aunque el de ahora sea bueno).
  if (r.status === 429) throw 'El PC ha bloqueado esta conexión un minuto por demasiados intentos fallidos. Espera y vuelve a probar';
  if (r.status === 401) {
    onUnpairedCb?.();
    throw clientPc
      ? `Este equipo ya no está emparejado con ${clientPc}: vuelve a conectarlo en Ajustes → Conexiones`
      : 'Esta tablet ya no está emparejada con el PC: vuelve a emparejarla';
  }
  if (r.status === 403) throw clientPc ? 'No disponible desde otro PC' : 'No disponible desde la tablet';
  if (r.status === 426) throw 'Actualiza el visor del PC principal';
  const j = await r.json().catch(() => null);
  if (!r.ok || (j && typeof j === 'object' && 'error' in j && (j as { error: unknown }).error)) {
    if (r.ok) onStatus?.(422); // error de aplicación con 200: el PC rechazó el cambio
    throw String((j as { error?: unknown } | null)?.error ?? `Error del PC (${r.status})`);
  }
  return j;
}

/* ---------- invoke ---------- */
let afterLaunch: ((args: unknown, res: unknown) => void | Promise<void>) | null = null;
/** Gancho tras `launch_game` correcto (la tablet abre Moonlight). */
export function setAfterLaunch(fn: ((args: unknown, res: unknown) => void | Promise<void>) | null) { afterLaunch = fn; }

export async function invoke<T = unknown>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  let ep = endpoint();
  if (!ep) throw 'Sin servidor configurado';
  startEventLoop();
  const read = READS.has(cmd);
  const timeoutMs = cmd === 'scan_library' ? 60000 : read ? 12000 : 180000;
  let reachable = isLive() || (await probe(ep));
  if (!reachable && onNetFailCb) {
    if (await onNetFailCb()) {
      ep = endpoint() ?? ep;
      probedAt = 0;
      reachable = await probe(ep);
    }
  }
  if (reachable) {
    for (let attempt = 0; attempt < 2; attempt++) {
      try {
        // «Jugar» en la tablet: el PC espera a la pantalla virtual, que no existe hasta que Artemis conecta.
        const res = await callServer(ep, cmd === 'launch_game' ? 'launch_stream' : cmd, args, timeoutMs);
        if (read) void cachePut(readKey(ep, cmd, args), res);
        if (cmd === 'launch_game' && afterLaunch) {
          if (clientPc) await afterLaunch(args, res); // el error (p. ej. sin Moonlight) llega a quien pulsó «Jugar»
          else void Promise.resolve(afterLaunch(args, res)).catch((e) => console.warn(e));
        }
        return res as T;
      } catch (e) {
        if (!(e instanceof NetFail)) throw e;
        if (attempt === 0 && onNetFailCb && (await onNetFailCb())) {
          ep = endpoint() ?? ep;
          continue;
        }
        markOffline();
        break;
      }
    }
  }
  return offline<T>(ep, cmd, args);
}

async function offline<T>(ep: Endpoint, cmd: string, args: unknown): Promise<T> {
  if (READS.has(cmd)) {
    const hit = (await cacheGet<T>(readKey(ep, cmd, args), legacyKey(ep, cmd, args))) ?? (FALLBACK[cmd] ? await cacheGet<T>(readKey(ep, FALLBACK[cmd], args), legacyKey(ep, FALLBACK[cmd], args)) : null);
    if (hit) return hit.v;
    throw clientPc ? `Sin conexión con ${clientPc}` : OFFLINE_MSG;
  }
  if (clientPc) throw `Sin conexión con ${clientPc}: solo lectura`;
  if (!OUTBOX.has(cmd)) throw OFFLINE_MSG;
  await tx('outbox', 'readwrite', (s) => s.add({ base: ep.base, hostId: ep.id, cmd, args } satisfies OutItem));
  void refreshPending();
  return (await patchLocal(ep, cmd, (args ?? {}) as Record<string, unknown>)) as T;
}

async function patchCachedLib(ep: Endpoint, mutate: (t: Record<string, unknown>) => void, id: string) {
  for (const libCmd of ['cached_library', 'scan_library']) {
    const key = readKey(ep, libCmd, {});
    const hit = await cacheGet<{ platforms?: Array<{ titles?: Array<Record<string, unknown>> }> }>(key, legacyKey(ep, libCmd, {}));
    if (!hit?.v?.platforms) continue;
    let changed = false;
    for (const p of hit.v.platforms) {
      for (const t of p.titles ?? []) {
        if (t.id === id || t.gameId === id) { mutate(t); changed = true; }
      }
    }
    if (changed) await cachePut(key, hit.v);
  }
}

/** Que la interfaz siga coherente mientras el cambio espera: se retoca la copia guardada de lo que lee. */
async function patchLocal(ep: Endpoint, cmd: string, a: Record<string, unknown>): Promise<unknown> {
  if (cmd === 'set_favorite') {
    const key = readKey(ep, 'get_favorites', {});
    const cur = (await cacheGet<string[]>(key, legacyKey(ep, 'get_favorites', {})))?.v ?? [];
    const set = new Set(cur);
    if (a.on) set.add(String(a.path)); else set.delete(String(a.path));
    await cachePut(key, [...set]);
  } else if (cmd === 'save_collections') {
    await cachePut(readKey(ep, 'get_collections', {}), a.collections);
    return a.collections;
  } else if (cmd === 'save_config') {
    await cachePut(readKey(ep, 'get_config', {}), a.config);
  } else if (cmd === 'set_title_status' && typeof a.id === 'string') {
    await patchCachedLib(ep, (t) => { t.status = a.status ?? null; }, a.id);
  } else if (cmd === 'set_hidden' && typeof a.id === 'string') {
    await patchCachedLib(ep, (t) => { t.hidden = !!a.hidden; }, a.id);
  } else if (cmd === 'set_release_date' && typeof a.id === 'string') {
    const rel = typeof a.year === 'number' ? { year: a.year, month: a.month ?? null, day: a.day ?? null } : null;
    await patchCachedLib(ep, (t) => { t.release = rel; }, a.id);
  } else if (cmd === 'set_accent_override' && typeof a.id === 'string') {
    await patchCachedLib(ep, (t) => { t.accentOverride = a.color ?? null; }, a.id);
  } else if (cmd === 'set_sort_pref' && typeof a.id === 'string') {
    await patchCachedLib(ep, (t) => { t.sortPref = a.mode ?? null; }, a.id);
  }
  return null;
}

/* ---------- reenvío del buzón ---------- */
let flushing = false;
async function flush() {
  if (flushing) return;
  const ep = endpoint();
  if (!ep) return;
  flushing = true;
  try {
    for (const { k, v } of await outAll()) {
      if (!outMatches(v, ep)) continue;
      let status = 0;
      try {
        await callServer(ep, v.cmd, v.args, 60000, (n) => { status = n; });
      } catch (e) {
        if (e instanceof NetFail) { markOffline(); break; }
        if (!outboxDrops(status)) { console.warn('Cambio pendiente, se reintentará:', v.cmd, e); break; } // 401/429/5xx…: no es un rechazo del cambio
        console.warn('Cambio descartado por el PC:', v.cmd, e); // validación: no se reintenta
      }
      await tx('outbox', 'readwrite', (s) => s.delete(k));
      await refreshPending();
    }
  } finally {
    flushing = false;
    void refreshPending();
  }
}
function onUp() { void flush(); }
onServerUp(onUp);
void refreshPending().then(() => { const ep = endpoint(); if (remoteStatus.pending && ep) void probe(ep); });

/** Tauri sirve archivos con su protocolo `asset`; aquí cada ruta del PC sale por `/api/v1/asset` (la caché HTTP del WebView los guarda). */
export function convertFileSrc(path: string, _protocol?: string): string {
  const ep = endpoint();
  return ep ? `${ep.base}/api/v1/asset?p=${encodeURIComponent(path)}&k=${encodeURIComponent(ep.code)}` : path;
}

/** Miniatura directa (JPEG 480 px) en 1 sola petición HTTP, sin pasar por `POST /call get_thumb`. */
export function thumbSrc(path: string): string {
  const ep = endpoint();
  return ep ? `${ep.base}/api/v1/thumb?p=${encodeURIComponent(path)}&k=${encodeURIComponent(ep.code)}` : path;
}

/** Vista previa reducida (JPEG 1920 px) para abrir capturas rápido por red / Tailscale. */
export function previewSrc(path: string): string {
  const ep = endpoint();
  return ep ? `${ep.base}/api/v1/preview?p=${encodeURIComponent(path)}&k=${encodeURIComponent(ep.code)}` : path;
}
