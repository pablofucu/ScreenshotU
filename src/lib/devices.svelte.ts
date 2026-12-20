// Ajustes › Conexiones, parte de «otro PC». En el PC principal: una fila que abre el asistente «Usar la biblioteca de otro PC»
// (`usepc.svelte.ts`). En un PC cliente: con qué PC está conectado, Moonlight, encenderlo y desconectarse. Los dispositivos
// emparejados y el servidor del PC principal están en `connections.svelte.ts`.
import { blip } from './sound';
import { toast, toastErr } from './controller.svelte';
import { openUsePc } from './usepc.svelte';
import { openOsk } from './osk.svelte';
import { clientMode, invoke, onEndpointChanged, ready, reprobeClientEndpoint } from './ipc';
import { lastSyncLabel, remoteStatus } from './remote/status.svelte';
import { saveSync, saveSyncSummary } from './clientsync.svelte';
import type { ClientInfoOut } from './types';

export type DevicesId = 'pcuse' | 'pcmode' | 'pcaddr' | 'pcstream' | 'pcmoon' | 'pcsync' | 'pcwake' | 'pcunpair';
const ALL: DevicesId[] = ['pcuse', 'pcmode', 'pcaddr', 'pcstream', 'pcmoon', 'pcsync', 'pcwake', 'pcunpair'];
export const isDevicesId = (id: string): id is DevicesId => (ALL as string[]).includes(id);
export const DEVICES_CYCLE = new Set<DevicesId>(['pcmoon']);

/** Filas según el modo de este equipo (en modo cliente los dispositivos se gestionan en el PC principal). */
export function devicesRows(): DevicesId[] {
  return clientMode
    ? ['pcmode', 'pcaddr', 'pcstream', 'pcmoon', 'pcsync', 'pcwake', 'pcunpair']
    : ['pcuse'];
}

type ClientInfo = ClientInfoOut;

function viaOf(addr: string): '' | 'lan' | 'tailscale' {
  const host = addr.replace(/^https?:\/\//, '').split('/')[0].replace(/:\d+$/, '').toLowerCase();
  if (!host) return '';
  if (host.endsWith('.ts.net')) return 'tailscale';
  const m = host.match(/^100\.(\d+)\.\d+\.\d+$/);
  if (m) {
    const b = Number(m[1]);
    if (b >= 64 && b <= 127) return 'tailscale';
  }
  return 'lan';
}

const dv = $state({
  info: null as ClientInfo | null,
  /** Dos pulsaciones para desconectarse. */
  confirm: '' as '' | 'unpair',
  streamBusy: false,
  syncBusy: false,
  probeBusy: false,
});
/** Para la barra superior: este equipo es cliente de otro PC (estado, nombre, vía LAN/Tailscale y botón de encenderlo). */
export const pcView = $state({
  client: false,
  hostName: '',
  hostAddr: '',
  via: '' as '' | 'lan' | 'tailscale',
});
function syncPcView() {
  pcView.client = !!clientMode;
  if (!clientMode) {
    pcView.hostName = '';
    pcView.hostAddr = '';
    pcView.via = '';
    return;
  }
  pcView.hostName = dv.info?.hostName || clientMode.hostName;
  const addr = clientMode.host.replace(/^https?:\/\//, '');
  pcView.hostAddr = addr;
  pcView.via = viaOf(addr);
}
void ready.then(() => {
  syncPcView();
  onEndpointChanged(() => {
    syncPcView();
    void refreshDevices();
  });
});

let confirmT: ReturnType<typeof setTimeout> | undefined;
/** Desarma «Desconectar» al moverse por Ajustes (como `disarmConnections`). */
export function disarmDevices() { if (dv.confirm) { clearTimeout(confirmT); dv.confirm = ''; } }
function armed(what: 'unpair', msg: string): boolean {
  if (dv.confirm === what) { clearTimeout(confirmT); dv.confirm = ''; return true; }
  dv.confirm = what;
  clearTimeout(confirmT);
  confirmT = setTimeout(() => { dv.confirm = ''; }, 3500);
  toast(msg, 3000);
  blip(520);
  return false;
}

/** Al abrir Ajustes. */
export async function refreshDevices() {
  await ready;
  try { dv.info = await invoke<ClientInfo>('client_info'); } catch { dv.info = null; }
  syncPcView();
}
export function devicesRow(id: DevicesId): { l: string; v: string; d: string } {
  const i = dv.info;
  switch (id) {
    case 'pcuse':
      return { l: 'Usar la biblioteca de otro PC', v: '', d: 'Usa la biblioteca de otro PC de casa desde este equipo: los juegos se abren allí y se juegan aquí con Moonlight. Pulsa A para empezar; el otro PC tendrá que aprobarte con un número de 4 cifras. La biblioteca de este equipo no se toca.' };
    case 'pcmode': {
      const name = i?.hostName || clientMode?.hostName || '…';
      const via = pcView.via === 'tailscale' ? 'Tailscale' : 'LAN';
      const state = dv.probeBusy ? 'Comprobando…' : remoteStatus.online ? `${name} · ${via}` : `${name} · Sin conexión`;
      const sync = lastSyncLabel();
      return {
        l: 'Conectado a',
        v: state,
        d: `Dirección activa: ${pcView.hostAddr || i?.hostAddr || '—'}${sync ? ` · último contacto ${sync}` : ''}. Pulsa A para reconectar o cambiar entre casa y Tailscale al instante.`,
      };
    }
    case 'pcaddr': {
      const addrs = i?.hostAddrs ?? [];
      return {
        l: 'Direcciones del PC principal',
        v: addrs.length ? `${addrs.length} guardadas` : '—',
        d: `${addrs.length ? `Se prueban en paralelo (casa primero, Tailscale después): ${addrs.join(', ')}. ` : ''}Pulsa A para añadir una dirección manual (p. ej. IP o nombre .ts.net de Tailscale).`,
      };
    }
    case 'pcstream':
      return {
        l: 'Emparejar streaming (Moonlight)',
        v: dv.streamBusy ? 'Emparejando…' : '',
        d: 'Vuelve a emparejar Moonlight de este PC con Apollo en el PC principal sin desconectar la biblioteca (útil si instalaste Moonlight después o reinstalaste Apollo).',
      };
    case 'pcmoon':
      return { l: 'Moonlight', v: i?.moonlightFound ? (i.moonlightPath ? 'Elegido' : 'Encontrado') : 'No encontrado', d: `Con él se juega aquí lo que se abre en el PC principal${i?.moonlightFound ? ` (${i.moonlightFound})` : ''}. Pulsa A para elegir Moonlight.exe; ‹ vuelve a buscarlo solo.` };
    case 'pcsync': {
      const sum = saveSyncSummary(saveSync.nowMs);
      const pendingTxt = sum.unsyncedCount > 0
        ? `Sin sinc.${sum.oldestLabel ? ` ${sum.oldestLabel}` : ''}`
        : '';
      return {
        l: 'Sincronizar partidas',
        v: dv.syncBusy ? 'Sincronizando…' : pendingTxt,
        d: `${sum.unsyncedCount > 0 ? `${sum.unsyncedCount} ${sum.unsyncedCount === 1 ? 'partida' : 'partidas'} sin sincronizar${sum.oldestLabel ? ` (desde hace ${sum.oldestLabel})` : ''}. ` : ''}Sincroniza ahora con el PC principal las partidas guardadas, horas jugadas, sesiones de lectura y frases de los juegos instalados aquí.`,
      };
    }
    case 'pcwake':
      return { l: 'Encender el PC principal', v: '', d: 'Lo enciende por la red local (Wake-on-LAN) si está suspendido o apagado y su placa lo permite.' };
    case 'pcunpair':
      return { l: 'Desconectar', v: dv.confirm === 'unpair' ? 'Pulsa otra vez' : '', d: 'Este equipo vuelve a usar su propia biblioteca. En el PC principal deja de salir como dispositivo.' };
  }
}

export function devicesAct(id: DevicesId, dir: number) {
  if (id !== 'pcunpair') dv.confirm = '';
  switch (id) {
    case 'pcuse':
      if (dir === 0) openUsePc();
      return;
    case 'pcmode':
      if (dir !== 0 || dv.probeBusy) return;
      dv.probeBusy = true;
      blip(1320);
      void reprobeClientEndpoint(true)
        .then(async () => {
          await refreshDevices();
          const via = pcView.via === 'tailscale' ? 'Tailscale' : 'LAN';
          toast(remoteStatus.online ? `Conectado con ${pcView.hostName} (${via})` : 'Comprobación terminada', 2800);
        })
        .finally(() => { dv.probeBusy = false; });
      return;
    case 'pcaddr':
      if (dir !== 0) return;
      openOsk({
        label: 'Dirección del PC principal',
        hint: 'IP o nombre de Tailscale, p. ej. 100.x.y.z o pc.tail.ts.net',
        value: '',
        maxLen: 96,
        onDone: (addr) => {
          if (!addr.trim()) return;
          invoke<ClientInfo>('client_add_addr', { addr: addr.trim() })
            .then(async (info) => {
              dv.info = info;
              await reprobeClientEndpoint(true);
              syncPcView();
              toast('Dirección añadida y comprobada', 3000);
              blip(1320);
            })
            .catch((e) => toastErr('No se pudo añadir la dirección', e, 4500));
        },
      });
      return;
    case 'pcstream':
      if (dir !== 0 || dv.streamBusy) return;
      dv.streamBusy = true;
      blip(1320);
      toast('Emparejando Moonlight con Apollo…', 3500);
      invoke('client_stream_pair')
        .then(() => { toast('Streaming emparejado correctamente', 3200); blip(1320); })
        .catch((e) => toastErr('No se pudo emparejar el streaming', e, 4800))
        .finally(() => { dv.streamBusy = false; });
      return;
    case 'pcmoon':
      void pickMoonlight(dir);
      return;
    case 'pcsync':
      if (dir !== 0 || dv.syncBusy) return;
      dv.syncBusy = true;
      blip(1320);
      Promise.all([
        invoke<number>('client_sync'),
        invoke<unknown[]>('client_sync_all_saves').catch(() => []),
      ])
        .then(([n]) => toast(n > 0 ? `${n} ${n === 1 ? 'registro enviado' : 'registros enviados'} al PC principal` : 'Sincronización al día', 3000))
        .catch((e) => toastErr('No se pudo sincronizar con el PC principal', e, 4200))
        .finally(() => { dv.syncBusy = false; });
      return;
    case 'pcwake':
      if (dir !== 0) return;
      invoke('client_wake').then(() => toast('Encendiendo el PC principal…', 3000)).catch((e) => toastErr('No se pudo encender el PC principal', e, 4200));
      return;
    case 'pcunpair':
      if (dir !== 0) return;
      if (!armed('unpair', 'Pulsa otra vez para desconectar este equipo')) return;
      invoke('client_unpair')
        .then(() => { toast('Desconectado: recargando…', 2000); setTimeout(() => location.reload(), 600); })
        .catch((e) => toastErr('No se pudo desconectar este equipo', e, 4200));
      return;
  }
}

async function pickMoonlight(dir: number) {
  let path = '';
  if (dir === 0) {
    const { open } = await import('@tauri-apps/plugin-dialog');
    const p = await open({ title: 'Elige Moonlight.exe', filters: [{ name: 'Moonlight', extensions: ['exe'] }] });
    if (typeof p !== 'string') return;
    path = p;
  } else if (dir > 0) return;
  try { dv.info = await invoke<ClientInfo>('client_set_moonlight', { path }); blip(1320); } catch (e) { toastErr('No se pudo elegir Moonlight', e, 4200); }
}
