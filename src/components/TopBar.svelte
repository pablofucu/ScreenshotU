<script lang="ts">
  import { untrack } from 'svelte';
  import { z } from '../lib/format';
  import { app } from '../lib/store.svelte';
  import { ICON, RAINBOW, SET_ICON, audioKind, audioSvg, ic, tileIcon } from '../lib/icons';
  import { sectionRainbowIdx } from '../lib/sections';
  import { closeAudioMenu, openAudioMenu, toast, toastErr } from '../lib/controller.svelte';
  import { backend, IS_TABLET } from '../lib/backend';
  import { pcView } from '../lib/devices.svelte';
  import { invoke, reprobeClientEndpoint } from '../lib/ipc';
  import { remoteStatus } from '../lib/remote/status.svelte';
  import { refreshSaveSyncAll, saveSync, saveSyncSummary } from '../lib/clientsync.svelte';
  import LogoAnimado from './LogoAnimado.svelte';
  import IconoRacha from './racha/IconoRacha.svelte';
  import { isHoliday, localDay } from '../lib/readgoals';
  import { shortDate } from '../lib/readfmt';
  import { formatBatteryLabel, nx } from '../lib/nexus.svelte';

  // `pad`: el botón de audio entra en la navegación del mando (arriba desde el contenido de la pantalla).
  // `overlay`: la barra vive dentro de un panel superpuesto (sin logo de Inicio, sin vuelo hero ni clic muerto a Inicio).
  let { crumbs, dots = 0, dot = 0, pad = false, avatar = true, overlay = false }: { crumbs: string[]; dots?: number; dot?: number; pad?: boolean; avatar?: boolean; overlay?: boolean } = $props();

  const curOut = $derived(app.audioOutputs.find((o) => o.default));

  // El desplegable está en AudioMenu.svelte (fuera de #screen); aquí solo el botón. Con el mando se abre desde
  // Start › Salida de audio. Escape/B lo cierran por el controlador.
  function toggleMenu() {
    if (app.audioMenu) closeAudioMenu(); else void openAudioMenu();
  }

  // Suspender el PC (dos pulsaciones para evitar accidentes) y, en la tablet, despertarlo con Wake-on-LAN.
  const MAC_KEY = 'visor-pc-mac';
  let armed = $state(false);
  let armT: ReturnType<typeof setTimeout> | undefined;
  const readMac = () => { try { return localStorage.getItem(MAC_KEY) ?? ''; } catch { return ''; } };
  if (IS_TABLET) {
    // Con el PC encendido se guarda su MAC para poder despertarlo luego, cuando esté apagado.
    void backend.pcMac().then((m) => { if (m) try { localStorage.setItem(MAC_KEY, m); } catch { /* sin almacenamiento */ } }).catch(() => {});
  }
  async function suspend() {
    if (!armed) {
      armed = true;
      clearTimeout(armT);
      armT = setTimeout(() => (armed = false), 4000);
      const target = pcView.client && pcView.hostName ? pcView.hostName : 'el PC';
      toast(`Pulsa otra vez para suspender ${target}`, 3000);
      return;
    }
    clearTimeout(armT);
    armed = false;
    const target = pcView.client && pcView.hostName ? pcView.hostName : 'el PC';
    try { await backend.suspendPc(); toast(`Suspendiendo ${target}…`, 3000); } catch (e) { toastErr(`No se pudo suspender ${target}`, e, 3000); }
  }
  const syncSum = $derived(pcView.client ? saveSyncSummary(saveSync.nowMs) : { unsyncedCount: 0, oldestSinceMs: 0, oldestLabel: '' });
  async function reconnectHost() {
    const changed = await reprobeClientEndpoint(true);
    if (remoteStatus.online) void refreshSaveSyncAll();
    const via = pcView.via === 'tailscale' ? 'Tailscale' : 'LAN';
    toast(remoteStatus.online ? `${pcView.hostName || 'PC principal'} · ${via}${changed ? ' (actualizado)' : ''}` : `Sin conexión con ${pcView.hostName || 'el PC principal'}`, 2800);
  }
  async function wakePc() {
    // En un PC cliente la MAC del PC principal la guarda el núcleo al emparejar.
    if (pcView.client) {
      try { await invoke('client_wake'); toast('Despertando el PC principal…', 3000); } catch (e) { toastErr('No se pudo despertar el PC principal', e, 3500); }
      return;
    }
    const mac = readMac();
    const w = (window as unknown as { __VISOR_WAKE__?: (m: string) => Promise<void> }).__VISOR_WAKE__;
    if (!mac) { toast('Aún no se conoce la MAC del PC: conéctate una vez con el PC encendido', 3500); return; }
    try { await w?.(mac); toast('Despertando el PC…', 3000); } catch (e) { toastErr('No se pudo despertar el PC', e, 3000); }
  }

  const DAYS = ['dom', 'lun', 'mar', 'mié', 'jue', 'vie', 'sáb'];
  const todayDay = $derived(localDay(app.now.getTime()));
  const isChristmas = $derived(isHoliday(todayDay));
  const clock = $derived({
    d: `${z(app.now.getDate())}/${z(app.now.getMonth() + 1)}`,
    w: DAYS[app.now.getDay()],
    t: `${z(app.now.getHours())}:${z(app.now.getMinutes())}`,
  });

  let wasPad = untrack(() => app.padConnected);
  let padBounce = $state(false);
  let padT: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const on = app.padConnected;
    if (on && !wasPad) {
      padBounce = true;
      clearTimeout(padT);
      padT = setTimeout(() => { padBounce = false; }, 340);
    }
    wasPad = on;
    return () => clearTimeout(padT);
  });
  const primaryPad = $derived(nx.controllers[0] ?? null);
  const padBars = $derived(
    primaryPad
      ? (primaryPad.battery >= 88 ? 4 : primaryPad.battery >= 62 ? 3 : primaryPad.battery >= 36 ? 2 : primaryPad.battery >= 12 ? 1 : 0)
      : 0,
  );
  const padTitle = $derived(
    primaryPad
      ? `${primaryPad.displayName} (${primaryPad.connectionType === 'BT' ? 'Bluetooth' : 'USB'}) · ${formatBatteryLabel(primaryPad)}`
      : app.padConnected
        ? 'Mando conectado'
        : 'Sin mando',
  );
  // Insignia pequeña heredada del elemento abierto en Inicio (vuela desde la tesela de Inicio hasta aquí).
  const secEmblem = $derived.by(() => {
    if (overlay) {
      if (app.overlay === 'achievements') {
        const c = RAINBOW[sectionRainbowIdx('logros')].c;
        return { hero: null as string | null, icon: tileIcon('logros', 'tb-ov-logros'), c1: c, c2: `color-mix(in srgb, ${c} 76%, #141824)`, stroke: false, label: 'Logros' };
      }
      const p = app.platform;
      if (p) {
        const c = RAINBOW[sectionRainbowIdx(p.id)].c;
        return { hero: null as string | null, icon: tileIcon(p.icon, `tb-ov-cat-${p.id}`), c1: c, c2: `color-mix(in srgb, ${c} 76%, #141824)`, stroke: false, label: p.name };
      }
      return null;
    }
    if (app.view === 'home') return null;
    if (app.view === 'stats') {
      const c = RAINBOW[sectionRainbowIdx('stats')].c;
      return { hero: 'space:stats', icon: tileIcon('statsTile', 'tb-stats'), c1: c, c2: `color-mix(in srgb, ${c} 76%, #141824)`, stroke: false, label: 'Estadísticas' };
    }
    if (app.view === 'achievements') {
      const c = RAINBOW[sectionRainbowIdx('logros')].c;
      return { hero: 'space:logros', icon: tileIcon('logros', 'tb-logros'), c1: c, c2: `color-mix(in srgb, ${c} 76%, #141824)`, stroke: false, label: 'Logros' };
    }
    if (app.view === 'shots' && app.isAlbum) {
      const c = RAINBOW[sectionRainbowIdx('album')].c;
      return { hero: 'space:album', icon: tileIcon('album', 'tb-album'), c1: c, c2: `color-mix(in srgb, ${c} 76%, #141824)`, stroke: false, label: 'Álbum' };
    }
    if (app.view === 'releases') {
      const c = RAINBOW[5].c;
      return { hero: 'dock:2', icon: ICON.calendar, c1: c, c2: `color-mix(in srgb, ${c} 76%, #141824)`, stroke: true, label: 'Lanzamientos' };
    }
    if (app.view === 'wishlist') {
      const c = RAINBOW[6].c;
      return { hero: 'dock:3', icon: ICON.heart, c1: c, c2: `color-mix(in srgb, ${c} 76%, #141824)`, stroke: true, label: 'Deseados' };
    }
    if (app.view === 'streak') {
      const c = RAINBOW[3].c;
      return { hero: 'home:read', icon: ICON.star, c1: c, c2: `color-mix(in srgb, ${c} 76%, #141824)`, stroke: true, label: 'Racha' };
    }
    const p = app.platform;
    if (p) {
      const c = RAINBOW[sectionRainbowIdx(p.id)].c;
      // Solo vuela al entrar/salir directamente desde Inicio (vista de categoría); en subpantallas (ficha, capturas, evolución) queda fija.
      return { hero: app.view === 'titles' ? `cat:${p.id}` : null, icon: tileIcon(p.icon, `tb-cat-${p.id}`), c1: c, c2: `color-mix(in srgb, ${c} 76%, #141824)`, stroke: false, label: p.name };
    }
    return null;
  });
</script>

<div class="top" class:has-net={pcView.client}>
  {#if pcView.client}
    {@const baseTitle = remoteStatus.online ? `Conectado a ${pcView.hostName} (${pcView.via === 'tailscale' ? 'Tailscale' : 'LAN'} · ${pcView.hostAddr}). Clic para comprobar y sincronizar` : `Sin conexión con ${pcView.hostName}. Clic para reconectar`}
    {@const unsyncTitle = syncSum.unsyncedCount > 0 ? ` · ${syncSum.unsyncedCount} ${syncSum.unsyncedCount === 1 ? 'partida' : 'partidas'} sin sincronizar${syncSum.oldestLabel ? ` desde hace ${syncSum.oldestLabel}` : ''}` : ''}
    <button type="button" class="netpill" class:off={!remoteStatus.online || syncSum.unsyncedCount > 0} title="{baseTitle}{unsyncTitle}" onclick={reconnectHost}>
      <i aria-hidden="true"></i>
      <span>{remoteStatus.online ? `${pcView.hostName || 'Host'} · ${pcView.via === 'tailscale' ? 'Tailscale' : 'LAN'}` : `Sin conexión · ${pcView.hostName || 'Host'}`}{syncSum.unsyncedCount > 0 ? ` · Sin sinc.${syncSum.oldestLabel ? ` ${syncSum.oldestLabel}` : ''}` : ''}</span>
    </button>
  {/if}
  {#if !overlay && app.view === 'home'}
    <!-- Inicio: el logo, con su entrada animada (la racha está en su ficha de Inicio). -->
    <LogoAnimado />
  {:else if avatar && secEmblem && overlay}
    <div
      class="glass sec-emblem static"
      class:is-stroke={secEmblem.stroke}
      aria-hidden="true"
      style="--ep1:{secEmblem.c1};--ep2:{secEmblem.c2}"
    >
      <span class="face">{@html secEmblem.icon}</span>
    </div>
  {:else if avatar && secEmblem}
    <button
      type="button"
      class="glass sec-emblem"
      class:is-stroke={secEmblem.stroke}
      data-hero={secEmblem.hero ?? undefined}
      data-hact="home"
      title="{secEmblem.label} · Volver a Inicio"
      aria-label="{secEmblem.label} · Volver a Inicio"
      style="--ep1:{secEmblem.c1};--ep2:{secEmblem.c2}"
    >
      <span class="face">{@html secEmblem.icon}</span>
    </button>
  {:else if avatar}
    <div class="avatar mini" aria-hidden="true"><div class="face">{@html ICON.person}</div></div>
  {/if}
  <div class="crumb pill" class:withp={dots > 1} class:solo={!avatar && (overlay || app.view !== 'home')}>
    {#if crumbs.length > 1}
      <button type="button" class="cback" data-hact="b" title="Volver (B / clic derecho)" aria-label="Volver">‹</button>
    {/if}
    {#each crumbs as x, i}
      {#if i === crumbs.length - 1}<span class="cur">{x}</span>{:else}<span class:go={!overlay && i === 0 && x === 'Inicio'} data-hact={!overlay && i === 0 && x === 'Inicio' ? 'home' : undefined} title={!overlay && i === 0 && x === 'Inicio' ? 'Ir a Inicio' : undefined}>{x}</span><span class="sep">›</span>{/if}
    {/each}
  </div>
  {#if dots > 1}
    <div class="pagep pill">Página {#key dot}<span class="pop-n">{dot + 1}</span>{/key} de {dots}<i><b style="left:{(dot / dots) * 100}%;width:{100 / dots}%"></b></i></div>
  {/if}
  <div class="clock">
    {#if IS_TABLET || pcView.client}
      <button type="button" class="audbtn" title="Despertar el PC (Wake-on-LAN)" aria-label="Despertar el PC" onclick={wakePc}>
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"><path d="M12 3v7"/><path d="M5.6 7.2a8 8 0 0 0 0 11.3 8 8 0 0 0 12.8 0"/><path d="M18.4 18.5a8 8 0 0 0-3-13.3" stroke-dasharray="1 3.2"/></svg>
      </button>
    {/if}
    {#if !IS_TABLET}
      <button type="button" class="audbtn" title="Minimizar el visor" aria-label="Minimizar el visor" onclick={() => void backend.minimizeMain()}>
        {@html ic(SET_ICON.minimize)}
      </button>
    {/if}
    <button type="button" class="audbtn" class:armed={armed} title={armed ? 'Pulsa otra vez para confirmar' : (pcView.client && pcView.hostName ? `Suspender ${pcView.hostName}` : 'Suspender el PC')} aria-label={pcView.client && pcView.hostName ? `Suspender ${pcView.hostName}` : 'Suspender el PC'} onclick={suspend}>
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linejoin="round"><path d="M20 14.5A8 8 0 1 1 9.5 4a6.5 6.5 0 0 0 10.5 10.5z"/></svg>
    </button>
    {#if app.audioOutputs.length}
      <div class="aud">
        <!-- Con `pad` el clic lo recoge el controlador (.fx › data-act); abierto, el clic lo cierra aquí. -->
        <button type="button" class="audbtn" class:fx={pad} class:f={pad && app.focus === 'audio'} data-k={pad ? 'audio' : undefined} data-act={pad ? 'audio' : undefined}
          class:open={app.audioMenu} title={curOut ? `Salida de audio${pcView.client && pcView.hostName ? ` (${pcView.hostName})` : ''}: ${curOut.short}` : `Salida de audio${pcView.client && pcView.hostName ? ` (${pcView.hostName})` : ''}`} aria-label="Cambiar la salida de audio" aria-expanded={app.audioMenu}
          onclick={() => { if (!pad || app.audioMenu) toggleMenu(); }}>
          {@html audioSvg(audioKind(curOut?.name ?? ''))}
        </button>
      </div>
    {/if}
    {#if isChristmas}
      <span class="fest-date" title="Tregua navideña (20 dic – 7 ene)">
        <IconoRacha name="snow" size={14} strokeWidth={2.2} />
        {shortDate(todayDay)} · Navidad
      </span>
    {:else}
      <span>{clock.d} <small>({clock.w})</small></span>
    {/if}
    <span>{clock.t}</span>
    <span class="batt" class:off={!app.padConnected && !primaryPad} class:pop={padBounce} class:low={!!primaryPad && primaryPad.battery <= 20 && !primaryPad.charging} class:chg={!!primaryPad?.charging} title={padTitle}>
      <svg width="30" height="20" viewBox="0 0 30 20"><rect x="1" y="3" width="28" height="14" rx="7" fill={(app.padConnected || primaryPad) ? 'var(--acc)' : 'var(--ink-3)'} /><circle cx="8" cy="10" r="3" fill="var(--on)" /><circle cx="22" cy="10" r="2" fill="var(--on)" /></svg>
      {#if primaryPad}
        <span class="batt-bars" aria-hidden="true">
          <i class:on={padBars >= 1}></i>
          <i class:on={padBars >= 2}></i>
          <i class:on={padBars >= 3}></i>
          <i class:on={padBars >= 4}></i>
        </span>
        <span class="batt-pct">{primaryPad.batteryBand || `${primaryPad.battery}%`}</span>
        {#if primaryPad.charging}
          <svg class="batt-chg" viewBox="0 0 16 16" width="12" height="12" fill="currentColor" aria-label="Cargando"><path d="M9.5 1 3 9h4.5L6.5 15 13 7H8.5L9.5 1z"/></svg>
        {/if}
      {/if}
    </span>
  </div>
</div>

<style>
  .cback { flex: none; width: 26px; height: 26px; margin: 0 -2px 0 -8px; padding: 0 0 3px; border: none; border-radius: 50%; display: grid; place-items: center; font: 800 var(--t-xl)/1 var(--round); color: var(--ink-2); background: transparent; cursor: pointer; transition: background .15s, color .15s; }
  .cback:hover { background: var(--face); color: var(--acc); }
  .crumb .go { cursor: pointer; transition: color .15s; }
  .crumb .go:hover { color: var(--acc); text-decoration: underline; text-underline-offset: 4px; }
  .avatar.mini { width: 44px; height: 44px; top: 20px; left: 30px; opacity: 0.6; box-shadow: none; }
  .avatar.mini :global(.face) { box-shadow: none; }
  .sec-emblem {
    position: absolute; left: 26px; top: 16px; width: 52px; height: 52px;
    --r: 15px; --bw: 4px; border: 0; padding: var(--bw); cursor: pointer;
    transition: transform var(--d-2) var(--e-bounce), box-shadow var(--d-2) var(--e-soft);
  }
  .sec-emblem.static { cursor: default; }
  .sec-emblem:not(.static):hover { transform: scale(1.08); box-shadow: var(--sh-2); }
  .sec-emblem:not(.static):active { transform: scale(0.95); }
  .sec-emblem .face {
    display: grid; place-items: center; width: 100%; height: 100%;
    border-radius: calc(var(--r) - var(--bw) + 1px); color: var(--on);
    background: linear-gradient(155deg, color-mix(in srgb, var(--ep1) 28%, var(--on)) 0%, var(--ep1) 54%, var(--ep2) 100%);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.55), inset 0 0 0 1px rgba(255, 255, 255, 0.18);
  }
  .sec-emblem :global(svg) { width: 32px; height: 32px; filter: drop-shadow(0 1.5px 2px rgba(0, 0, 0, 0.25)); }
  .sec-emblem.is-stroke :global(svg) { width: 22px; height: 22px; stroke: var(--on); }
  .crumb.solo { left: 30px; }
  .aud { position: relative; display: flex; }
  .audbtn {
    width: 30px; height: 28px; padding: 0; display: grid; place-items: center; cursor: pointer;
    background: transparent; border: 0; border-radius: var(--r-s); color: var(--ink-3); opacity: 0.75;
    transition: opacity 0.15s, color 0.15s, background 0.15s;
  }
  .audbtn.f { box-shadow: inset 0 0 0 2px var(--acc); }
  .audbtn :global(svg) { width: 20px; height: 20px; }
  .audbtn.armed { opacity: 1; color: var(--on); background: var(--bad); }
  .audbtn:hover, .audbtn.open, .audbtn.f { opacity: 1; color: var(--acc); background: var(--glass-in); }
  .batt { display: inline-flex; align-items: center; gap: 5px; }
  .batt-bars { display: inline-flex; align-items: flex-end; gap: 2px; height: 11px; }
  .batt-bars i { width: 3px; height: 100%; border-radius: 1.5px; background: var(--line-2); display: block; }
  .batt-bars i.on { background: var(--ink-2); }
  .batt.low .batt-bars i.on, .batt.low .batt-pct { color: var(--bad); background: var(--bad); }
  .batt.low .batt-pct { background: transparent; }
  .batt.chg .batt-bars i.on { background: var(--ok); }
  .batt.chg .batt-chg { color: var(--ok); }
  .batt-pct { font: 800 12px/1 var(--round); color: var(--ink-2); }
  .top.has-net :global(.clock) { top: 30px; }
  .netpill {
    position: absolute; right: 24px; top: 4px; z-index: 7;
    display: inline-flex; align-items: center; gap: 6px; height: 21px; padding: 0 10px;
    max-width: 400px; overflow: hidden;
    border: 1px solid var(--line); border-radius: 999px; background: var(--glass-chip);
    color: var(--ink-2); font: 700 var(--t-xs)/1 var(--round); cursor: pointer;
    transition: background 0.15s, color 0.15s, border-color 0.15s;
  }
  .netpill span { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .netpill i { width: 6px; height: 6px; border-radius: 50%; background: var(--ok); flex: none; }
  .netpill.off { color: var(--warn); border-color: color-mix(in srgb, var(--warn) 45%, var(--line)); }
  .netpill.off i { background: var(--warn); }
  .netpill:hover { color: var(--ink); background: var(--face); }
  .fest-date {
    display: inline-flex; align-items: center; gap: 5px;
    height: 26px; padding: 0 9px; border-radius: var(--r-pill);
    font-size: var(--t-xs); font-weight: 800; color: var(--ice-ink);
    background: var(--ice-soft);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--ice) 45%, transparent);
    white-space: nowrap;
  }
</style>
