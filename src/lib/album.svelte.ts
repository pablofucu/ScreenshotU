// Álbum de la Switch 2 (rama ÁDN): aviso del servicio externo, clave de nxapi, cuenta del álbum,
// traer solas y estado. Filas de la sección «Nintendo» de Ajustes.
// Las condiciones de nxapi obligan a avisar y pedir conformidad ANTES de iniciar sesión.
import { IS_TAURI } from './backend';
import { app } from './store.svelte';
import { blip } from './sound';
import { confirmTwice } from './confirm';
import { openOsk } from './osk.svelte';
import { patchConfig, rescan, toast, toastErr } from './controller.svelte';

type Invoke = <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
let inv: Invoke | null = null;
async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!IS_TAURI) return mock(cmd) as T;
  inv ??= (await import('./ipc')).invoke as Invoke;
  return inv<T>(cmd, args);
}

export interface AlbumStatus {
  connected: boolean;
  hasSecret: boolean;
  lastSyncMs: number | null;
  lastError: string;
  lastNew: number;
  videos: number;
  fetched: number;
  waitUntilMs: number | null;
}

/** Navegador sin núcleo: álbum simulado. */
const mockSt: AlbumStatus = { connected: false, hasSecret: false, lastSyncMs: null, lastError: '', lastNew: 0, videos: 0, fetched: 0, waitUntilMs: null };
function mock(cmd: string): unknown {
  if (cmd === 'album_status') return { ...mockSt };
  if (cmd === 'album_set_secret') { mockSt.hasSecret = true; return null; }
  if (cmd === 'nintendo_album_login_start') { setTimeout(() => { mockSt.connected = true; al.busy = false; void albumRefresh(); toast('Cuenta conectada'); }, 400); return null; }
  if (cmd === 'album_logout') { mockSt.connected = false; return null; }
  if (cmd === 'album_sync_now') { setTimeout(() => { mockSt.lastSyncMs = Date.now(); mockSt.lastNew = 2; mockSt.fetched += 2; al.syncing = false; void albumRefresh(); }, 500); return null; }
  return null;
}

export const al = $state({
  st: { ...mockSt } as AlbumStatus,
  /** Inicio de sesión del álbum en curso. */
  busy: false,
  /** «Traer ahora» pedido y sin respuesta. */
  syncing: false,
  /** Desconectar armado («Pulsa A otra vez»). */
  confirm: false,
});

export async function albumRefresh() {
  try { al.st = await call<AlbumStatus>('album_status'); } catch { /* sin núcleo: se queda lo que había */ }
}

let listening = false;
/** Escucha el login del álbum y cada vuelta de sincronización. */
export async function albumInit() {
  void albumRefresh();
  if (listening || !IS_TAURI) return;
  listening = true;
  const { listen } = await import('./ipc');
  void listen<{ ok: boolean; message: string; album: boolean }>('nintendo-login-result', (e) => {
    if (!e.payload.album) return;
    al.busy = false;
    toast(e.payload.ok ? 'Álbum conectado' : e.payload.message, 3200);
    void albumRefresh();
    if (e.payload.ok) void call('album_sync_now');
  });
  void listen<{ new: number; folders: string[]; error: string | null }>('album-synced', (e) => {
    const manual = al.syncing;
    al.syncing = false;
    void albumRefresh();
    if (e.payload.new > 0) {
      toast(e.payload.new === 1 ? 'Una captura nueva del álbum' : `${e.payload.new} capturas nuevas del álbum`, 3200);
      void rescan();
    } else if (manual) toast(e.payload.error ? 'No se pudo traer el álbum' : 'No hay capturas nuevas en el álbum', 3200);
  });
}

const NXAPI_URL = 'github.com/samuelthomas2774/nxapi-znca-api';

/** Aviso obligatorio (condiciones de nxapi), antes de conectar. */
export const ALBUM_NOTICE =
  'Para leer el álbum, el visor usa nxapi-znca-api, un servicio de terceros que no es de Nintendo (' + NXAPI_URL + '). ' +
  'A ese servicio llegan el id_token de tu cuenta de Nintendo, tu id de cuenta, idioma, el token de la app Nintendo Switch Online ' +
  'y todo lo que el visor pide y recibe de esa app (la lista del álbum). Tu contraseña no pasa por él. ' +
  'Pulsa A para aceptarlo y seguir; sin aceptarlo no se envía nada.';

const fmtWhen = (ms: number) => {
  const d = new Date(ms);
  const today = new Date();
  const hm = d.toLocaleTimeString('es-ES', { hour: '2-digit', minute: '2-digit' });
  return d.toDateString() === today.toDateString() ? `hoy a las ${hm}` : `${d.toLocaleDateString('es-ES', { day: 'numeric', month: 'short' })} a las ${hm}`;
};

/* -------- Filas -------- */

export function albumAccountRow() {
  const s = al.st;
  if (!app.config.nintendoAlbumAck) return { l: 'Álbum de la Switch 2', v: 'Lee el aviso', d: ALBUM_NOTICE };
  if (!s.hasSecret) return { l: 'Álbum de la Switch 2', v: 'Falta la clave', d: 'Primero guarda la clave de nxapi (la fila de abajo). Después, A aquí abre el inicio de sesión de Nintendo.' };
  const v = al.busy ? 'Conectando… (A abre otra vez la ventana)' : s.connected && al.confirm ? 'Pulsa A otra vez para desconectar' : s.connected ? 'Conectado' : 'Sin conectar';
  const d = s.connected
    ? 'Las capturas que tu Switch 2 sube al álbum de la app Nintendo Switch Online se bajan a la carpeta de su juego, dentro de Switch, con su fecha: la del juego enlazado o, si no lo está, la ficha o carpeta con el mismo nombre. Nintendo las guarda 30 días. Pulsa A dos veces para desconectar: se borran los permisos de este PC y las capturas ya bajadas se quedan.'
    : 'Pulsa A para iniciar sesión en una ventana propia con la cuenta de la Switch 2. Es un inicio de sesión aparte del historial de juego; tu contraseña no pasa por la app. ' + `Servicio externo: ${NXAPI_URL}.`;
  return { l: 'Álbum de la Switch 2', v, d };
}

export function albumKeyRow() {
  return {
    l: 'Clave de nxapi',
    v: al.st.hasSecret ? 'Guardada' : 'Sin clave',
    d: 'El «shared secret» del cliente screenshotU en nxapi-auth.fancy.org.uk. Pulsa A para escribirla o pegarla con Ctrl+V; se guarda en el Administrador de credenciales de Windows. Vacía la quita.',
  };
}

export function albumAutoRow() {
  return {
    l: 'Traer las capturas solas',
    v: app.config.nintendoAlbumAuto ? 'Sí' : 'No',
    d: 'Una vez al día (al abrir el visor si hace un día de la última vez, o mientras está abierto) mira el álbum y baja solo lo nuevo. El álbum guarda 30 días, así que basta. Con No, solo se trae cuando pulsas «Traer ahora».',
  };
}

export function albumNowRow() {
  const s = al.st;
  let v = '';
  if (al.syncing) v = 'Trayendo…';
  else if (s.waitUntilMs) v = `En pausa hasta las ${new Date(s.waitUntilMs).toLocaleTimeString('es-ES', { hour: '2-digit', minute: '2-digit' })}`;
  else if (s.lastError) v = 'Con avisos';
  else if (s.lastSyncMs) v = `${fmtWhen(s.lastSyncMs)} · ${s.lastNew} nuevas`;
  const parts = [`Baja ya lo nuevo del álbum. Traídas hasta ahora: ${s.fetched}.`];
  if (s.videos) parts.push(`${s.videos === 1 ? 'Un vídeo no se baja' : `${s.videos} vídeos no se bajan`}: la biblioteca solo muestra imágenes.`);
  if (s.lastError) parts.push(`Último aviso: ${s.lastError.replace(/\.$/, '')}.`);
  return { l: 'Traer ahora', v, d: parts.join(' ') };
}

/* -------- Acciones -------- */

export async function albumAccountAct() {
  if (!app.config.nintendoAlbumAck) {
    blip(1320);
    await patchConfig({ nintendoAlbumAck: true });
    toast('Aviso aceptado', 2400);
    return;
  }
  if (!al.st.hasSecret) { albumEditKey(); return; }
  if (al.st.connected && !al.busy) {
    if (!confirmTwice(al)) return;
    al.confirm = false;
    blip(1320);
    try { await call('album_logout'); toast('Álbum desconectado'); }
    catch (e) { toastErr('No se pudo desconectar el álbum', e, 3200); }
    void albumRefresh();
    return;
  }
  blip(1320);
  await albumInit();
  al.busy = true;
  try { await call('nintendo_album_login_start'); }
  catch (e) { al.busy = false; toastErr('No se pudo abrir el inicio de sesión', e, 3200); }
}

export function albumEditKey() {
  openOsk({
    label: 'Clave de nxapi (shared secret)',
    hint: 'nxapi-auth.fancy.org.uk → cliente screenshotU → Shared secret. Puedes pegarla con Ctrl+V.',
    value: '',
    secret: true,
    maxLen: 200,
    onDone: (v) => {
      const key = v.replace(/\s+/g, '');
      void call('album_set_secret', { secret: key })
        .then(() => { toast(key ? 'Clave guardada' : 'Clave quitada'); void albumRefresh(); })
        .catch((e) => toastErr('No se pudo guardar la clave', e, 3200));
    },
  });
}

export function albumToggleAuto() {
  void patchConfig({ nintendoAlbumAuto: !app.config.nintendoAlbumAuto });
  blip(1320);
}

export async function albumSyncNow() {
  if (!app.config.nintendoAlbumAck || !al.st.connected) { toast('Conecta antes el álbum', 2400); return; }
  if (al.syncing) return;
  blip(1320);
  await albumInit();
  al.syncing = true;
  try { await call('album_sync_now'); }
  catch (e) { al.syncing = false; toastErr('No se pudo traer el álbum', e, 3200); }
}
