<script lang="ts">
  // Drivers y Steam Input: VIIPER, usbip-win2, HidHide, Reclaim Steam Input y FakerInput (Mesa unificada P-39 #1).
  import { ic, SET_ICON } from '../lib/icons';
  import {
    activateWizardFocus,
    installOptionalDriver,
    nx,
    openSetupLog,
    repairNexusBroker,
    runPrimaryWizardAction,
    runSteamReclaimNow,
    setHidHideToggle,
  } from '../lib/nexus.svelte';

  let { embedded: _embedded = false }: { embedded?: boolean } = $props();

  const I = (k: string) => ic(SET_ICON[k] ?? SET_ICON.shield);

  const d = $derived(nx.drivers);
  const isBusy = $derived(!!nx.busy && nx.busy !== 'status');

  const totalReadyCount = $derived.by(() => {
    if (!d) return 0;
    return (
      (d.viiperVerified && d.viiperRunning ? 1 : 0) +
      (d.usbipInstalled && d.usbipReady ? 1 : 0) +
      (d.hidHideInstalled ? 1 : 0) +
      (d.fakerInputInstalled ? 1 : 0)
    );
  });

  const ring = $derived.by(() => {
    if (isBusy) {
      return {
        pct: nx.progressPct ?? 45,
        txt: nx.progressPct !== null ? `${nx.progressPct}%` : '...',
        cls: 'acc',
        title: 'Instalación en curso',
        sub: nx.progressStage || 'Verificando firma e instalando componentes.',
      };
    }
    if (!d) {
      return {
        pct: 0,
        txt: '...',
        cls: 'acc',
        title: 'Comprobando drivers',
        sub: 'Leyendo estado de VIIPER, usbip-win2, HidHide y FakerInput.',
      };
    }
    if (d.citrixConflict) {
      return {
        pct: 35,
        txt: '!',
        cls: 'bad',
        title: 'Citrix USB Monitor bloquea VIIPER',
        sub: d.citrixMessage || 'Desactiva el filtro USB de Citrix antes de iniciar el bus virtual.',
      };
    }
    if (d.restartRequired || d.usbipRebootRequired) {
      return {
        pct: 75,
        txt: '1/2',
        cls: 'warn',
        title: 'Falta reiniciar Windows',
        sub: 'Al volver a iniciar sesión, Visor comprobará el driver automáticamente.',
      };
    }
    if (d.ready && d.hidHideInstalled) {
      return {
        pct: Math.round((totalReadyCount / 4) * 100),
        txt: `${totalReadyCount}/4`,
        cls: 'ok',
        title: 'Todo listo para jugar',
        sub: 'VIIPER, usbip-win2 e HidHide están activos para tu mando.',
      };
    }
    if (d.ready) {
      return {
        pct: 75,
        txt: `${totalReadyCount}/4`,
        cls: 'warn',
        title: 'Bus virtual listo · Falta HidHide',
        sub: 'Recomendamos instalar HidHide para que Steam no duplique el mando.',
      };
    }
    return {
      pct: Math.round((totalReadyCount / 4) * 100),
      txt: `${totalReadyCount}/4`,
      cls: 'warn',
      title: 'Faltan los drivers base',
      sub: 'Pulsa «Configurar todo» para instalar Alia5 VIIPER y usbip-win2.',
    };
  });

  const mainLabel = $derived.by(() => {
    if (isBusy) return 'Trabajando...';
    if (!d) return 'Comprobar';
    if (d.citrixConflict) return 'Comprobar de nuevo';
    if (d.restartRequired || d.usbipRebootRequired) {
      return nx.rebootArmed ? 'Confirmar reinicio' : 'Reiniciar Windows';
    }
    if (d.checkpointPending) return 'Reanudar';
    if (!d.ready) return 'Configurar todo';
    if (!d.hidHideInstalled) return 'Instalar HidHide';
    return 'Comprobar';
  });

  const ringOffset = $derived((251.3 * (1 - Math.max(0, Math.min(100, ring.pct)) / 100)).toFixed(1));
</script>

<div class="nxm-view">
  <header class="nxm-head">
    <div>
      <h2>Drivers y Steam Input</h2>
      <p>Prepara el bus virtual y evita la doble entrada con Steam.</p>
    </div>
    <div class="nxm-chips">
      <button type="button" class="nxm-btn" disabled={isBusy} onclick={() => void repairNexusBroker()}>Reparar broker</button>
      <button type="button" class="b-main nxdw-cta" disabled={isBusy} onclick={() => runPrimaryWizardAction()}>{mainLabel}</button>
    </div>
  </header>

  {#if d?.citrixConflict}
    <div class="nxm-notice bad">
      <b>Conflicto detectado: Citrix USB Monitor está activo.</b> {ring.sub}
    </div>
  {/if}

  <div class="nxm-card nxdw-ring-card">
    <svg class="nxdw-ring" viewBox="0 0 100 100" aria-hidden="true">
      <circle class="nxdw-track" cx="50" cy="50" r="40" />
      <circle class="nxdw-prog {ring.cls}" cx="50" cy="50" r="40" stroke-dasharray="251.3" stroke-dashoffset={ringOffset} />
      <text class="nxdw-num" x="50" y="50">{ring.txt}</text>
    </svg>
    <div class="nxdw-ring-txt">
      <h3>{ring.title}</h3>
      <p class="nxm-muted">{ring.sub}</p>
      {#if nx.lastError}
        <p class="nxdw-err">{nx.lastError}</p>
      {:else if nx.lastMessage && !isBusy}
        <p class="nxm-muted">{nx.lastMessage}</p>
      {/if}
    </div>
  </div>

  <div class="nxm-g2">
    <div class="nxm-card">
      <div class="nxm-card-title">
        <h3>Alia5 VIIPER</h3>
        <span class="nxm-tag" class:ok={!!d?.viiperRunning} class:bad={!!d?.citrixConflict} class:warn={!!d && !d.citrixConflict && !d.viiperRunning}>
          {d?.citrixConflict ? 'Bloqueado' : d?.viiperRunning ? 'Activo' : d?.viiperVerified ? 'Detenido' : 'Falta'}
        </span>
      </div>
      <p class="nxm-muted">Crea mandos virtuales Xbox 360, DS4 y DualSense en local.</p>
      <div class="nxm-chips">
        <button type="button" class="nxm-btn sm" disabled={isBusy} onclick={() => activateWizardFocus(0)}>
          {d?.viiperRunning ? 'Verificar' : d?.viiperVerified ? 'Arrancar' : 'Instalar'}
        </button>
        <button type="button" class="nxm-btn sm" disabled={isBusy} onclick={() => void repairNexusBroker()}>Reparar</button>
      </div>
    </div>

    <div class="nxm-card">
      <div class="nxm-card-title">
        <h3>usbip-win2</h3>
        <span class="nxm-tag" class:ok={!!d?.usbipReady} class:warn={!!d && !d.usbipReady}>
          {d?.usbipRebootRequired ? 'Reiniciar' : d?.usbipReady ? 'Listo' : d?.usbipInstalled ? 'Reparar' : 'Falta'}
        </span>
      </div>
      <p class="nxm-muted">Driver USB virtual{d?.usbipVersion ? ` v${d.usbipVersion}` : ''} verificado.</p>
      <button type="button" class="nxm-btn sm nxdw-self" disabled={isBusy} onclick={() => activateWizardFocus(1)}>
        {d?.usbipRebootRequired ? 'Reiniciar PC' : d?.usbipReady ? 'Verificar' : 'Instalar'}
      </button>
    </div>

    <div class="nxm-card">
      <div class="nxm-card-title">
        <h3>HidHide</h3>
        <span class="nxm-tag" class:ok={!!d?.hidHideInstalled && !!d?.hidePhysicalEnabled} class:warn={!d?.hidHideInstalled || !d?.hidePhysicalEnabled}>
          {d?.hidHideInstalled ? (d.hidePhysicalEnabled ? 'Activo' : 'Pausado') : 'Recomendado'}
        </span>
      </div>
      <p class="nxm-muted">Oculta el mando físico a los juegos y deja visible solo el virtual.</p>
      <button type="button" class="nxm-btn sm nxdw-self" disabled={isBusy} onclick={() => activateWizardFocus(2)}>
        {d?.hidHideInstalled ? (d.hidePhysicalEnabled ? 'Pausar' : 'Activar') : 'Instalar'}
      </button>
    </div>

    <div class="nxm-card">
      <div class="nxm-card-title">
        <h3>Recuperar de Steam</h3>
        <span class="nxm-tag acc">{(d?.reclaimSteamInput ?? true) ? 'Automático' : 'Manual'}</span>
      </div>
      <p class="nxm-muted">Libera el mando cuando Steam Input lo retiene sin cerrar Steam.</p>
      <div class="nxm-row">
        <button type="button" class="nxm-btn sm" disabled={isBusy || !d?.hidHideInstalled} onclick={() => void runSteamReclaimNow()}>
          {nx.busy === 'reclaim' ? 'Recuperando...' : 'Recuperar ahora'}
        </button>
        <button
          type="button"
          class="nxm-sw"
          class:on={d?.reclaimSteamInput ?? true}
          aria-label="Alternar recuperación automática de Steam"
          onclick={() => void setHidHideToggle({ reclaimSteamInput: !(d?.reclaimSteamInput ?? true) })}
        >
          <i></i>
        </button>
      </div>
    </div>
  </div>

  <details class="nxm-adv">
    <summary>
      <span>Componentes opcionales y registro</span>
      <span class="nxm-sum-sub">FakerInput y registro redactado</span>
      <span class="nxm-chev">{@html I('chevR')}</span>
    </summary>
    <div class="nxm-adv-body">
      <div class="nxm-set-row">
        <div class="nxm-set-txt">
          <b>FakerInput ({d?.fakerInputInstalled ? d.fakerInputVersion || 'Instalado' : 'Opcional'})</b>
          <small>Teclado y ratón a nivel de kernel para juegos con antitrampas y el OSK global.</small>
        </div>
        <button type="button" class="nxm-btn sm" disabled={isBusy} onclick={() => void installOptionalDriver('FakerInput')}>
          {d?.fakerInputInstalled ? 'Reinstalar' : 'Instalar'}
        </button>
      </div>
      <div class="nxm-set-row">
        <div class="nxm-set-txt">
          <b>Registro de instalación</b>
          <small>{nx.logPath || 'setup.log redactado'}</small>
        </div>
        <button type="button" class="nxm-btn sm" onclick={() => void openSetupLog()}>Ver registro</button>
      </div>
      {#if nx.logOpen}
        <pre class="nxdw-log">{nx.logContent}</pre>
      {/if}
    </div>
  </details>
</div>

<style>
  .nxdw-cta { height: 40px; font-size: var(--t-m); }
  .nxdw-self { align-self: flex-start; }
  .nxdw-ring-card { flex-direction: row; align-items: center; gap: var(--s-5); }
  .nxdw-ring { width: 84px; height: 84px; flex: none; }
  .nxdw-track { fill: none; stroke: var(--line-2); stroke-width: 8; }
  .nxdw-prog { fill: none; stroke: var(--v1); stroke-width: 8; stroke-linecap: round; transform: rotate(-90deg); transform-origin: 50% 50%; transition: stroke-dashoffset var(--d-3) var(--e-soft); }
  .nxdw-prog.ok { stroke: var(--ok); }
  .nxdw-prog.warn { stroke: var(--warn); }
  .nxdw-prog.bad { stroke: var(--bad); }
  .nxdw-num { font: 800 var(--t-xl)/1 var(--round); fill: var(--ink); text-anchor: middle; dominant-baseline: central; }
  .nxdw-ring-txt { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: var(--s-1); }
  .nxdw-err { margin: 0; font: 700 var(--t-s)/1.3 var(--round); color: var(--bad-f); }
  :global(#stage[data-theme="dark"]) .nxdw-err { color: color-mix(in srgb, var(--bad) 72%, white); }
  .nxdw-log {
    margin: 0; max-height: 180px; overflow: auto; padding: var(--s-3);
    border-radius: var(--r-s); background: var(--face); box-shadow: inset 0 0 0 1px var(--line);
    font: 500 var(--t-s)/1.45 ui-monospace, Consolas, monospace; color: var(--ink); white-space: pre-wrap;
  }
</style>
