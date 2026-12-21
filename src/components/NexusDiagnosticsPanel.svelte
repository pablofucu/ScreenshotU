<script lang="ts">
  // Diagnóstico, lecturas en vivo, salud, XInput, backups y registro (Mesa unificada P-39 #1).
  import { ic, SET_ICON } from '../lib/icons';
  import NexusHapticsMonitor from './NexusHapticsMonitor.svelte';
  import {
    clearNexusLogs,
    createNexusBackup,
    exportNexusDiagnosticsZip,
    nx,
    openGlobalOsk,
    queryNexusLogs,
    queueNexusReset,
    refreshDiagnosticsTab,
    restoreNexusBackup,
    runFeedbackWizardTest,
    startHealthTest,
    stopHealthTest,
  } from '../lib/nexus.svelte';
  import { isTauriRuntime, nexusDiagHealthStatus, nexusDiagReadings, nexusDiagXInput } from '../lib/nexus';

  let { embedded: _embedded = false }: { embedded?: boolean } = $props();

  const I = (k: string) => ic(SET_ICON[k] ?? SET_ICON.checks);

  let slot = $state(0);
  let logQuery = $state('');
  let logWarningsOnly = $state(false);
  let logShowDiag = $state(false);

  // Regla «Juego primero»: solo consultamos a ~16 Hz mientras la sección está abierta.
  $effect(() => {
    const curSlot = slot;
    if (!nx.diagnosticsOpen || !isTauriRuntime()) return;
    let alive = true;
    let busy = false;
    const id = window.setInterval(async () => {
      if (!alive || busy) return;
      busy = true;
      try {
        nx.readings = await nexusDiagReadings(curSlot);
        if (nx.health?.running) nx.health = await nexusDiagHealthStatus();
      } catch {
        /* ignore */
      } finally {
        busy = false;
      }
    }, 65);
    return () => {
      alive = false;
      window.clearInterval(id);
    };
  });

  function applyLogFilter() {
    void queryNexusLogs({ query: logQuery, warningsOnly: logWarningsOnly, showDiagnostics: logShowDiag });
  }

  function stickSvgCoord(val: number): number {
    return 10 + (Math.max(0, Math.min(255, val)) / 255) * 80;
  }

  function formatKb(bytes: number): string {
    return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  }

  const r = $derived(nx.readings);
  const h = $derived(nx.health);
  const bk = $derived(nx.backups);
</script>

<div class="nxm-view">
  <header class="nxm-head">
    <div>
      <h2>Diagnóstico y copias</h2>
      <p>Lecturas en vivo, deriva de sticks, copias de seguridad y registro.</p>
    </div>
    <div class="nxm-chips">
      <select class="nxm-select nxdg-slot" aria-label="Ranura" bind:value={slot} onchange={() => void refreshDiagnosticsTab(slot)}>
        <option value={0}>Mando 1</option>
        <option value={1}>Mando 2</option>
        <option value={2}>Mando 3</option>
        <option value={3}>Mando 4</option>
      </select>
      <button type="button" class="nxm-btn" onclick={() => void createNexusBackup()}>Crear copia</button>
      <button type="button" class="b-main nxdg-cta" onclick={() => void exportNexusDiagnosticsZip()}>Exportar ZIP</button>
    </div>
  </header>

  <div class="nxm-g2">
    <div class="nxm-card">
      <div class="nxm-card-title">
        <h3>Lecturas en vivo · Mando {slot + 1}</h3>
        {#if r?.connected}
          <span class="nxm-tag ok">{r.reportRateHz} Hz · {r.latencyMs} ms</span>
        {:else}
          <span class="nxm-tag">Sin conexión</span>
        {/if}
      </div>

      {#if !r || !r.connected}
        <p class="nxm-muted">Conecta un mando con el motor activo para ver los sticks y gatillos en tiempo real.</p>
      {:else}
        <div class="nxdg-sticks">
          <div class="nxdg-stick">
            <svg viewBox="0 0 100 100" aria-label="Stick izquierdo">
              <circle cx="50" cy="50" r="40" class="nxdg-ring" />
              <circle cx="50" cy="50" r="8" class="nxdg-dz" />
              <line x1="10" y1="50" x2="90" y2="50" class="nxdg-axis" />
              <line x1="50" y1="10" x2="50" y2="90" class="nxdg-axis" />
              <circle cx={stickSvgCoord(r.lx)} cy={stickSvgCoord(r.ly)} r="5" class="nxdg-dot" />
            </svg>
            <span class="nxm-muted">Izq · Deriva {r.leftOffsetPct}%</span>
          </div>
          <div class="nxdg-stick">
            <svg viewBox="0 0 100 100" aria-label="Stick derecho">
              <circle cx="50" cy="50" r="40" class="nxdg-ring" />
              <circle cx="50" cy="50" r="8" class="nxdg-dz" />
              <line x1="10" y1="50" x2="90" y2="50" class="nxdg-axis" />
              <line x1="50" y1="10" x2="50" y2="90" class="nxdg-axis" />
              <circle cx={stickSvgCoord(r.rx)} cy={stickSvgCoord(r.ry)} r="5" class="nxdg-dot" />
            </svg>
            <span class="nxm-muted">Der · Deriva {r.rightOffsetPct}%</span>
          </div>
        </div>
        <div class="nxm-g2-tight">
          <div class="nxm-meter">
            <div class="nxm-field-lbl"><span>L2</span><b>{r.l2}</b></div>
            <div class="nxm-meter-bar"><i style="width:{(r.l2 / 255) * 100}%"></i></div>
          </div>
          <div class="nxm-meter">
            <div class="nxm-field-lbl"><span>R2</span><b>{r.r2}</b></div>
            <div class="nxm-meter-bar"><i style="width:{(r.r2 / 255) * 100}%"></i></div>
          </div>
        </div>
        <div class="nxm-chips nxdg-sensors">
          <span class="nxm-tag">Giro Y:{Math.round(r.gyroYaw)} P:{Math.round(r.gyroPitch)} R:{Math.round(r.gyroRoll)}</span>
          <span class="nxm-tag" class:acc={r.touch1Active || r.touch2Active}>
            Touch: {r.touch1Active ? `(${r.touch1X}, ${r.touch1Y})` : 'Sin toque'}{r.touch2Active ? ` + (${r.touch2X}, ${r.touch2Y})` : ''}
          </span>
        </div>
        {#if r.pressedButtons.length > 0}
          <div class="nxm-chips">
            {#each r.pressedButtons as b (b)}
              <span class="nxm-tag acc">{b}</span>
            {/each}
          </div>
        {/if}
      {/if}
    </div>

    <div class="nxm-card">
      <div class="nxm-card-title">
        <h3>Registro de eventos</h3>
        <div class="nxm-chips">
          <button type="button" class="nxm-btn sm" class:on={logWarningsOnly} onclick={() => { logWarningsOnly = !logWarningsOnly; applyLogFilter(); }}>
            Solo avisos
          </button>
          <button type="button" class="nxm-btn sm" class:on={logShowDiag} onclick={() => { logShowDiag = !logShowDiag; applyLogFilter(); }}>
            Internos
          </button>
          <button type="button" class="nxm-btn sm" onclick={() => void clearNexusLogs()}>Limpiar</button>
        </div>
      </div>
      <input class="nxm-input" type="search" placeholder="Filtrar eventos..." bind:value={logQuery} oninput={applyLogFilter} />
      <div class="nxdg-logbox">
        {#if nx.diagLogs.length === 0}
          <span class="nxm-muted">No hay eventos recientes.</span>
        {:else}
          {#each nx.diagLogs as entry, idx (idx)}
            <div class="nxdg-line" class:warn={entry.warning}>
              <span class="nxdg-time">[{entry.time}]</span> {entry.message}
            </div>
          {/each}
        {/if}
      </div>
    </div>
  </div>

  <NexusHapticsMonitor {slot} />

  <details class="nxm-adv">
    <summary>
      <span>Prueba de salud y canales físicos</span>
      <span class="nxm-sum-sub">{h?.running ? 'Midiendo...' : 'Deriva, vibración, gatillos y luz'}</span>
      <span class="nxm-chev">{@html I('chevR')}</span>
    </summary>
    <div class="nxm-adv-body">
      <div class="nxm-g2">
        <div class="nxm-subbox">
          <div class="nxm-row">
            <strong>Deriva y botones</strong>
            {#if h?.running}
              <button type="button" class="nxm-btn sm acc" onclick={() => void stopHealthTest()}>Detener</button>
            {:else}
              <button type="button" class="nxm-btn sm acc" onclick={() => void startHealthTest(slot)}>Iniciar prueba</button>
            {/if}
          </div>
          <p class="nxm-muted">Deja los sticks en reposo 3 segundos para medir la deriva.</p>
          {#if h}
            <p class="nxm-muted">Muestras: {h.samples} · Tasa: {h.estimatedHz} Hz · Deriva L: {h.leftMean}% · R: {h.rightMean}%</p>
          {/if}
        </div>
        <div class="nxm-subbox">
          <strong>Probar canales</strong>
          <div class="nxm-chips">
            <button type="button" class="nxm-btn sm" onclick={() => void runFeedbackWizardTest('rumble', slot)}>Vibración (3 s)</button>
            <button type="button" class="nxm-btn sm" onclick={() => void runFeedbackWizardTest('audioHaptics', slot)}>Háptica HD (3 s)</button>
            <button type="button" class="nxm-btn sm" onclick={() => void runFeedbackWizardTest('triggers', slot)}>Gatillos (6 s)</button>
            <button type="button" class="nxm-btn sm" onclick={() => void runFeedbackWizardTest('lightbar', slot)}>Luz LED</button>
            <button type="button" class="nxm-btn sm" onclick={() => openGlobalOsk()}>Teclado OSK</button>
          </div>
        </div>
      </div>
    </div>
  </details>

  <details class="nxm-adv">
    <summary>
      <span>Copias de seguridad, XInput y restablecimiento</span>
      <span class="nxm-sum-sub">{bk?.items.length ?? 0} copias guardadas</span>
      <span class="nxm-chev">{@html I('chevR')}</span>
    </summary>
    <div class="nxm-adv-body">
      <div class="nxm-g2">
        <div class="nxm-subbox">
          <div class="nxm-row">
            <strong>Comprobador XInput y copias</strong>
            <button type="button" class="nxm-btn sm" onclick={() => void nexusDiagXInput().then((x) => { nx.xinput = x; }).catch(() => {})}>Leer XInput</button>
          </div>
          {#if nx.xinput.length > 0}
            <div class="nxm-chips">
              {#each nx.xinput as xi (xi.index)}
                <span class="nxm-tag" class:ok={xi.connected}>
                  P{xi.index + 1}: {xi.connected ? (xi.buttonsText || 'Conectado') : 'Libre'}
                </span>
              {/each}
            </div>
          {/if}
          {#if !bk || bk.items.length === 0}
            <p class="nxm-muted">Todavía no hay copias de seguridad guardadas.</p>
          {:else}
            {#each bk.items.slice(0, 5) as item (item.fileName)}
              <div class="nxm-row">
                <span class="nxm-muted">{item.fileName} · {formatKb(item.sizeBytes)}</span>
                <button type="button" class="nxm-btn sm" onclick={() => void restoreNexusBackup(item.fileName)}>Restaurar</button>
              </div>
            {/each}
          {/if}
        </div>
        <div class="nxm-subbox">
          <strong>Restablecimiento selectivo</strong>
          <p class="nxm-muted">Crea primero una copia automática y se aplica al reiniciar el motor.</p>
          <div class="nxm-chips">
            <button type="button" class="nxm-btn sm" onclick={() => void queueNexusReset('appearance')}>Interfaz</button>
            <button type="button" class="nxm-btn sm" onclick={() => void queueNexusReset('profile', nx.editorProfile || 'Default')}>Perfil actual</button>
            <button type="button" class="nxm-btn sm danger" onclick={() => void queueNexusReset('all')}>Reset completo</button>
          </div>
        </div>
      </div>
    </div>
  </details>
</div>

<style>
  .nxdg-cta { height: 40px; font-size: var(--t-m); }
  .nxdg-slot { width: 132px; }
  .nxdg-sticks { display: flex; justify-content: space-around; gap: var(--s-3); padding: var(--s-1) 0; }
  .nxdg-stick { display: flex; flex-direction: column; align-items: center; gap: var(--s-1); }
  .nxdg-stick svg { width: 96px; height: 96px; }
  .nxdg-ring { fill: var(--face); stroke: var(--line-2); stroke-width: 2; }
  .nxdg-dz { fill: none; stroke: var(--v1); stroke-dasharray: 2 2; }
  .nxdg-axis { stroke: var(--line); stroke-width: 1; }
  .nxdg-dot { fill: var(--v1); }
  .nxdg-logbox {
    max-height: 170px; overflow-y: auto; padding: var(--s-3);
    border-radius: var(--r-s); background: var(--face); box-shadow: inset 0 0 0 1px var(--line);
    font: 500 var(--t-s)/1.5 ui-monospace, Consolas, monospace; color: var(--ink-2);
    display: flex; flex-direction: column; gap: 4px;
  }
  .nxdg-line.warn { color: var(--amk); font-weight: 700; }
  .nxdg-time { color: var(--ink-3); }
</style>
