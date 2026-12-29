// Puerta única de la interfaz hacia el núcleo. En el PC principal (y en la tablet, donde `@tauri-apps/api/*` ya son
// los sustitutos de `remote/`) es Tauri tal cual. En un PC «cliente» (emparejado desde Ajustes → Este equipo), lo
// propio de este equipo (ventana, atajos, menú rápido, `client_*`) va a Tauri y todo lo demás al PC principal, por
// la misma vía que usa la tablet (`remote/core.ts`).
import type { EventCallback, UnlistenFn } from '@tauri-apps/api/event';

type Invoke = <T = unknown>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
interface Mod {
  invoke: Invoke;
  convertFileSrc: (path: string, protocol?: string) => string;
  listen: <T>(name: string, cb: EventCallback<T>) => Promise<UnlistenFn>;
}

/** Siempre en este equipo, también en modo cliente. */
const LOCAL = new Set([
  'window_monitor', 'next_monitor', 'exit_app', 'close_main', 'minimize_main', 'hotkey_suspend', 'learn_key', 'learn_pad',
  'open_folder', 'reveal_in_explorer', 'startup_notices', 'releases_open_url',
]);
const isLocal = (cmd: string) =>
  LOCAL.has(cmd) ||
  cmd === 'magpie_status' ||
  cmd === 'ai_list_gemini_models' ||
  cmd === 'novel_open_reader' ||
  cmd === 'novel_reader_url' ||
  cmd === 'novel_yomitan_css' ||
  cmd === 'windows_game_info' ||
  cmd === 'open_windows_setting' ||
  cmd === 'audio_session_diag' ||
  cmd.startsWith('audio_engine_') ||
  cmd.startsWith('client_') ||
  cmd.startsWith('quickmenu_') ||
  cmd.startsWith('nexus_') ||
  cmd.startsWith('th_') ||
  cmd.startsWith('reader_overlay_') ||
  cmd.startsWith('fg_') ||
  cmd.startsWith('partida_');

interface Endpoint { base: string; token: string; hostId: string }
export interface ClientMode { host: string; hostName: string }

let local: Mod | null = null;
let remote: Mod | null = null;
let remoteThumbSrc: ((path: string) => string) | null = null;
let remotePreviewSrc: ((path: string) => string) | null = null;
const endpointChangeHooks = new Set<() => void>();
/** Avisa cuando cambia la dirección activa del PC principal (p. ej. LAN ↔ Tailscale). */
export const onEndpointChanged = (fn: () => void) => { endpointChangeHooks.add(fn); };
/** Datos del PC principal cuando este equipo es cliente (null = este equipo tiene la biblioteca). */
export let clientMode: ClientMode | null = null;
let reprobeFn: ((force: boolean) => Promise<boolean>) | null = null;
/** Re-sondea las direcciones del PC principal (LAN ↔ Tailscale) y devuelve true si cambió. */
export const reprobeClientEndpoint = (force = true) => (reprobeFn ? reprobeFn(force) : Promise.resolve(false));

async function detect() {
  const [core, ev] = await Promise.all([import('@tauri-apps/api/core'), import('@tauri-apps/api/event')]);
  local = { invoke: core.invoke, convertFileSrc: core.convertFileSrc, listen: ev.listen };
  // Fuera de Tauri (tablet, navegador) no hay modo cliente: esos módulos ya son los de `remote/` o no se usan.
  if (!('__TAURI_INTERNALS__' in window)) return;
  let ep: Endpoint | null = null;
  let info: { hostName?: string } = {};
  try {
    ep = await core.invoke<Endpoint | null>('client_endpoint');
    if (ep) info = await core.invoke<{ hostName: string }>('client_info');
  } catch (e) { console.warn('client_endpoint', e); }
  if (!ep) return;
  const [{ setEndpointProvider }, rc, rev, sc, ctrl, store] = await Promise.all([
    import('./remote/config'), import('./remote/core'), import('./remote/event'),
    import('./remote/session_close'), import('./controller.svelte'), import('./store.svelte'),
  ]);
  const name = info.hostName || ep.base.replace(/^https?:\/\//, '');
  setEndpointProvider(() => ({ base: ep!.base, code: ep!.token, name, id: ep!.hostId || undefined }));
  rc.setClientPc(name);
  let unpairedSignaled = false;
  const markUnpaired = () => {
    if (unpairedSignaled) return;
    unpairedSignaled = true;
    void core.invoke('client_mark_unpaired').catch(() => {});
  };
  rc.setOnUnpaired(markUnpaired);
  rev.setOnEventUnpaired(markUnpaired);
  let reprobing: Promise<boolean> | null = null;
  const refreshEp = (force: boolean): Promise<boolean> => {
    if (reprobing) return reprobing;
    reprobing = core.invoke<Endpoint | null>('client_endpoint', { force })
      .then((next) => {
        if (!next) return false;
        const changed = next.base !== ep!.base || next.token !== ep!.token;
        ep = next;
        if (changed) {
          clientMode = { host: ep.base, hostName: name };
          endpointChangeHooks.forEach((fn) => fn());
        }
        return changed;
      })
      .catch(() => false)
      .finally(() => { reprobing = null; });
    return reprobing;
  };
  reprobeFn = refreshEp;
  rc.setOnNetFail(() => refreshEp(true));
  // Con varias direcciones del PC principal (casa y Tailscale) puede cambiar la que contesta.
  setInterval(() => { void refreshEp(false); }, 60_000);
  if (typeof window !== 'undefined') {
    window.addEventListener('online', () => {
      void refreshEp(true).then(() => {
        void core.invoke('client_sync').catch(() => {});
        void core.invoke('client_sync_all_saves').catch(() => {});
      });
    });
  }
  let streamApp = '';
  let localPlayingId: string | null = null;
  // «Jugar» desde aquí: el PC principal lanza el juego y este equipo abre Moonlight con el stream.
  rc.setAfterLaunch(async (_args, res) => {
    const nextApp = (res as { app?: string | null } | null)?.app || '';
    streamApp = nextApp;
    try {
      await core.invoke('client_open_stream', { app: nextApp });
    } catch (e) {
      streamApp = '';
      void rc.invoke('stream_cancel').catch(() => {});
      throw e;
    }
  });
  remote = { invoke: rc.invoke, convertFileSrc: rc.convertFileSrc, listen: rev.listen };
  remoteThumbSrc = rc.thumbSrc;
  remotePreviewSrc = rc.previewSrc;
  clientMode = { host: ep.base, hostName: name };
  const syncRemoteSession = async () => {
    try {
      const r = await fetch(`${ep!.base}/api/v1/session`, { headers: { Authorization: `Bearer ${ep!.token}`, 'X-Visor-Api': '3' } });
      if (r.status === 401) { markUnpaired(); return; }
      if (!r.ok) return;
      const u = sc.remotePlayingFromSession(await r.json());
      if (u.app !== null) streamApp = u.app;
      if (!localPlayingId) {
        if (u.active) {
          store.app.playing = { id: u.id, since: u.since };
        } else if (store.app.playing) {
          store.app.playing = null;
        }
      }
    } catch { /* sin conexión */ }
  };
  void local!.listen<{ id?: string }>('game-started', (ev) => { localPlayingId = ev.payload?.id || '__local__'; });
  void local!.listen('game-exited', () => { localPlayingId = null; });
  // Inmediato (sin retener mientras la ventana esté oculta detrás de Moonlight).
  void rev.listenImmediate('game-exited', () => {
    streamApp = '';
    void core.invoke('client_close_stream').catch(() => {});
  });
  ctrl.setResumeHandler({
    can: () => !localPlayingId,
    resume: async () => { await core.invoke('client_open_stream', { app: streamApp }); },
    close: async (force) => {
      const s = sc.parseCloseStatus(await rc.invoke('close_game', { force }));
      if (s !== 'asked') void core.invoke('client_close_stream').catch(() => {});
      return s;
    },
  });
  void syncRemoteSession();
  if (typeof document !== 'undefined') {
    document.addEventListener('visibilitychange', () => { if (document.visibilityState === 'visible') void syncRemoteSession(); });
  }
}

/** Se resuelve cuando ya se sabe si este equipo es cliente (hay que esperarlo antes de usar `convertFileSrc`). */
export const ready: Promise<void> = (typeof window === 'undefined' ? Promise.resolve() : detect()).catch((e) => {
  console.error('ipc', e);
});

export async function invoke<T = unknown>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  await ready;
  return (remote && !isLocal(cmd) ? remote : local!).invoke<T>(cmd, args);
}

/** Invoca siempre en el backend local de este PC (salvo en tablet/navegador donde no hay Tauri local). */
export async function invokeLocal<T = unknown>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  await ready;
  return (local ?? remote!).invoke<T>(cmd, args);
}

/** URL de un archivo (en modo cliente, del PC principal). Usar tras `await ready`. */
export function convertFileSrc(path: string, protocol?: string): string {
  return (remote ?? local)?.convertFileSrc(path, protocol) ?? path;
}

/** URL de un archivo guardado en el disco LOCAL de este equipo (p. ej. espejo local de miniaturas en modo cliente). */
export function localConvertFileSrc(path: string, protocol?: string): string {
  return local?.convertFileSrc(path, protocol) ?? path;
}

/** URL directa de miniatura (solo en modo cliente remoto; null en local). */
export function remoteThumbUrl(path: string): string | null {
  return remoteThumbSrc ? remoteThumbSrc(path) : null;
}

/** URL de vista previa 1920 px (solo en modo cliente remoto; null en local). */
export function remotePreviewUrl(path: string): string | null {
  return remotePreviewSrc ? remotePreviewSrc(path) : null;
}

/** En modo cliente escucha los eventos de los dos lados (los del juego vienen del PC principal). */
export async function listen<T>(name: string, cb: EventCallback<T>): Promise<UnlistenFn> {
  await ready;
  const offs = await Promise.all([local!.listen<T>(name, cb), ...(remote ? [remote.listen<T>(name, cb)] : [])]);
  return () => { for (const off of offs) off(); };
}
