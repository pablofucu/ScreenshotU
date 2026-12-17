<script lang="ts">
  // Diagnóstico profesional: Lecturas en vivo, Salud del mando, Asistente de Feedback,
  // Comprobador XInput, Backups/Restauración/Reset selectivo y Registro de eventos — MDM-14.
  import {
    clearNexusLogs,
    closeDiagnosticsPanel,
    createNexusBackup,
    exportNexusDiagnosticsZip,
    nx,
    queryNexusLogs,
    queueNexusReset,
    refreshDiagnosticsTab,
    restoreNexusBackup,
    runFeedbackWizardTest,
    startHealthTest,
    stopHealthTest,
  } from '../lib/nexus.svelte';
  import { isTauriRuntime, nexusDiagHealthStatus, nexusDiagReadings, nexusDiagXInput } from '../lib/nexus';

  const TABS: Array<{ id: typeof nx.diagnosticsTab; label: string }> = [
    { id: 'readings', label: 'Lecturas en vivo' },
    { id: 'health', label: 'Salud y Feedback' },
    { id: 'xinput', label: 'Comprobador XInput' },
    { id: 'backups', label: 'Backups y Reset' },
    { id: 'logs', label: 'Registro de eventos' },
  ];

  let slot = $state(0);
  let logQuery = $state('');
  let logWarningsOnly = $state(false);
  let logShowDiag = $state(false);

  // Regla «Juego primero»: solo consultamos a 20 Hz mientras esta ventana está abierta en pestaña viva.
  $effect(() => {
    const tab = nx.diagnosticsTab;
    const curSlot = slot;
    if (!nx.diagnosticsOpen || !isTauriRuntime()) return;

    if (tab === 'readings' || tab === 'xinput' || (tab === 'health' && nx.health?.running)) {
      let alive = true;
      let busy = false;
      const id = window.setInterval(async () => {
        if (!alive || busy) return;
        busy = true;
        try {
          if (tab === 'readings') nx.readings = await nexusDiagReadings(curSlot);
          else if (tab === 'xinput') nx.xinput = await nexusDiagXInput();
          else if (tab === 'health') nx.health = await nexusDiagHealthStatus();
        } catch {
          /* ignore transient poll error */
        } finally {
          busy = false;
        }
      }, 60);
      return () => {
        alive = false;
        window.clearInterval(id);
      };
    }
  });

  function switchTab(id: typeof nx.diagnosticsTab) {
    nx.diagnosticsTab = id;
    if (id === 'logs') {
      void queryNexusLogs({ query: logQuery, warningsOnly: logWarningsOnly, showDiagnostics: logShowDiag });
    } else {
      void refreshDiagnosticsTab(slot);
    }
  }

  function applyLogFilter() {
    void queryNexusLogs({ query: logQuery, warningsOnly: logWarningsOnly, showDiagnostics: logShowDiag });
  }

  function stickSvgCoord(val: number): number {
    return 10 + (Math.max(0, Math.min(255, val)) / 255) * 100;
  }

  function formatKb(bytes: number): string {
    return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  }

  const AXIS_LABELS = ['LX', 'LY', 'RX', 'RY', 'L2', 'R2'];
</script>

<div class="nxd-back" role="dialog" aria-modal="true" aria-label="Diagnóstico del motor de mandos">
  <div class="nxd-card glass">
    <header class="nxd-head">
      <div>
        <h2>Diagnóstico, lecturas en vivo y mantenimiento</h2>
        <p>
          Sticks · Sixaxis · Salud y deriva · Pruebas de Feedback · XInput 1.4 · Backups y ZIP redactado
        </p>
      </div>
      <div class="nxd-bar-a">
        <label class="nxd-slot">
          <span>Ranura</span>
          <select class="nxd-sel" bind:value={slot} onchange={() => void refreshDiagnosticsTab(slot)}>
            <option value={0}>Mando 1</option>
            <option value={1}>Mando 2</option>
            <option value={2}>Mando 3</option>
            <option value={3}>Mando 4</option>
          </select>
        </label>
        <button type="button" class="nxd-btn sm" onclick={() => void refreshDiagnosticsTab(slot)}>Actualizar (Y)</button>
        <button type="button" class="nxd-btn" onclick={closeDiagnosticsPanel}>Cerrar (B)</button>
      </div>
    </header>

    <div class="nxd-tabs" role="tablist">
      {#each TABS as t (t.id)}
        <button
          type="button"
          role="tab"
          class="nxd-tab"
          class:on={nx.diagnosticsTab === t.id}
          aria-selected={nx.diagnosticsTab === t.id}
          onclick={() => switchTab(t.id)}
        >
          {t.label}
        </button>
      {/each}
    </div>

    <div class="nxd-body">
      {#if nx.diagnosticsTab === 'readings'}
        {@const r = nx.readings}
        {#if !r || !r.connected}
          <div class="nxd-panel">
            <strong>Sin mando conectado en la ranura {slot + 1}</strong>
            <p class="nxd-muted">
              Conecta un DualSense, DualSense Edge, DS4 o mando Nintendo con el motor en marcha para ver las lecturas en tiempo real.
            </p>
          </div>
        {:else}
          <div class="nxd-2col">
            <div class="nxd-panel">
              <div class="nxd-row">
                <strong>{r.deviceName}</strong>
                <span class="nxd-pill ok">{r.connectionType} · {r.latencyMs} ms ({r.reportRateHz} Hz) · Bat {r.battery}%</span>
              </div>
              <div class="nxd-sticks">
                <div class="nxd-stick-box">
                  <svg viewBox="0 0 120 120" class="nxd-svg" aria-label="Stick izquierdo">
                    <circle cx="60" cy="60" r="50" class="nxd-ring" />
                    <circle cx="60" cy="60" r="8" class="nxd-dz" />
                    <line x1="10" y1="60" x2="110" y2="60" class="nxd-axis" />
                    <line x1="60" y1="10" x2="60" y2="110" class="nxd-axis" />
                    <circle cx={stickSvgCoord(r.lx)} cy={stickSvgCoord(r.ly)} r="5.5" class="nxd-dot" />
                  </svg>
                  <small class="nxd-muted">Stick Izq: ({r.lx}, {r.ly}) · Desvío {r.leftOffsetPct}%</small>
                </div>
                <div class="nxd-stick-box">
                  <svg viewBox="0 0 120 120" class="nxd-svg" aria-label="Stick derecho">
                    <circle cx="60" cy="60" r="50" class="nxd-ring" />
                    <circle cx="60" cy="60" r="8" class="nxd-dz" />
                    <line x1="10" y1="60" x2="110" y2="60" class="nxd-axis" />
                    <line x1="60" y1="10" x2="60" y2="110" class="nxd-axis" />
                    <circle cx={stickSvgCoord(r.rx)} cy={stickSvgCoord(r.ry)} r="5.5" class="nxd-dot" />
                  </svg>
                  <small class="nxd-muted">Stick Der: ({r.rx}, {r.ry}) · Desvío {r.rightOffsetPct}%</small>
                </div>
              </div>
              <div class="nxd-triggers">
                <div class="nxd-trig">
                  <span>L2: {r.l2}</span>
                  <div class="nxd-bar"><div class="nxd-fill" style="width: {(r.l2 / 255) * 100}%"></div></div>
                </div>
                <div class="nxd-trig">
                  <span>R2: {r.r2}</span>
                  <div class="nxd-bar"><div class="nxd-fill" style="width: {(r.r2 / 255) * 100}%"></div></div>
                </div>
              </div>
            </div>

            <div class="nxd-panel">
              <strong>Sixaxis (Giroscopio y Acelerómetro)</strong>
              <div class="nxd-kv-grid">
                <div><span>Gyro Yaw</span><b>{r.gyroYaw}</b></div>
                <div><span>Gyro Pitch</span><b>{r.gyroPitch}</b></div>
                <div><span>Gyro Roll</span><b>{r.gyroRoll}</b></div>
                <div><span>Accel X</span><b>{r.accelX}</b></div>
                <div><span>Accel Y</span><b>{r.accelY}</b></div>
                <div><span>Accel Z</span><b>{r.accelZ}</b></div>
              </div>

              <strong>Panel táctil</strong>
              <p class="nxd-muted">
                Dedo 1: {r.touch1Active ? `Activo (${r.touch1X}, ${r.touch1Y})` : 'Sin contacto'} ·
                Dedo 2: {r.touch2Active ? `Activo (${r.touch2X}, ${r.touch2Y})` : 'Sin contacto'}
              </p>

              <strong>Botones pulsados ahora</strong>
              <div class="nxd-chips">
                {#if r.pressedButtons.length === 0}
                  <span class="nxd-muted">Ninguno</span>
                {:else}
                  {#each r.pressedButtons as b (b)}
                    <span class="nxd-chip">{b}</span>
                  {/each}
                {/if}
              </div>
            </div>
          </div>
        {/if}

      {:else if nx.diagnosticsTab === 'health'}
        {@const h = nx.health}
        <div class="nxd-2col">
          <div class="nxd-panel">
            <div class="nxd-row">
              <strong>Prueba de salud del mando</strong>
              <div class="nxd-bar-a">
                {#if h?.running}
                  <button type="button" class="nxd-btn sm acc" onclick={() => void stopHealthTest()}>Detener captura</button>
                {:else}
                  <button type="button" class="nxd-btn sm acc" onclick={() => void startHealthTest(slot)}>Iniciar captura</button>
                {/if}
              </div>
            </div>
            <p class="nxd-muted">
              Deja los sticks en reposo 3 segundos para medir la deriva en reposo, y luego pulsa todos los botones para comprobar su recorrido.
            </p>
            {#if h}
              <div class="nxd-kv-grid">
                <div><span>Muestras</span><b>{h.samples}</b></div>
                <div><span>Intervalo medio</span><b>{h.meanIntervalMs} ms</b></div>
                <div><span>Pico intervalo</span><b>{h.peakIntervalMs} ms</b></div>
                <div><span>Tasa estimada</span><b>{h.estimatedHz} Hz</b></div>
                <div><span>Deriva L (media/pico)</span><b>{h.leftMean}% / {h.leftPeak}%</b></div>
                <div><span>Deriva R (media/pico)</span><b>{h.rightMean}% / {h.rightPeak}%</b></div>
              </div>
              <small class="nxd-muted">{h.idleSummary}</small>
              <div class="nxd-axes-row">
                {#each AXIS_LABELS as lbl, i (lbl)}
                  <span class="nxd-axis-badge">{lbl}: {h.axisMin[i] ?? 0}..{h.axisMax[i] ?? 0}</span>
                {/each}
              </div>
              <div class="nxd-btn-grid">
                {#each h.buttons as btn (btn.name)}
                  <span class="nxd-btn-chk" class:seen={btn.seen}>{btn.name}</span>
                {/each}
              </div>
            {/if}
          </div>

          <div class="nxd-panel">
            <strong>Asistente de pruebas de Feedback (Ranura {slot + 1})</strong>
            <p class="nxd-muted">
              Comprueba en la mano cada canal físico de tu DualSense por USB o Bluetooth sin abrir ningún juego.
            </p>
            <div class="nxd-test-list">
              <div class="nxd-test-row">
                <div>
                  <b>Vibración HID estándar (3 s)</b>
                  <small class="nxd-muted">Pulso en motores pesado y ligero del mando.</small>
                </div>
                <button type="button" class="nxd-btn sm" onclick={() => void runFeedbackWizardTest('rumble', slot)}>Probar 3 s</button>
              </div>
              <div class="nxd-test-row">
                <div>
                  <b>Audio Haptics USB / Bluetooth (3 s)</b>
                  <small class="nxd-muted">Verifica la portadora háptica del motor de audio.</small>
                </div>
                <button type="button" class="nxd-btn sm" onclick={() => void runFeedbackWizardTest('audioHaptics', slot)}>Probar 3 s</button>
              </div>
              <div class="nxd-test-row">
                <div>
                  <b>Gatillos adaptativos Trigger Lab (6 s)</b>
                  <small class="nxd-muted">Aplica el preset actual de L2/R2 para sentir la resistencia.</small>
                </div>
                <button type="button" class="nxd-btn sm" onclick={() => void runFeedbackWizardTest('triggers', slot)}>Probar 6 s</button>
              </div>
              <div class="nxd-test-row">
                <div>
                  <b>Barra de luz LED (1,5 s)</b>
                  <small class="nxd-muted">Tres destellos cian para confirmar respuesta LED.</small>
                </div>
                <button type="button" class="nxd-btn sm" onclick={() => void runFeedbackWizardTest('lightbar', slot)}>Probar luz</button>
              </div>
            </div>
          </div>
        </div>

      {:else if nx.diagnosticsTab === 'xinput'}
        <div class="nxd-2col">
          {#each (nx.xinput.length ? nx.xinput : [0, 1, 2, 3].map((i) => ({ index: i, connected: false, packetNumber: 0, buttons: 0, buttonsText: 'Sin conectar', leftTrigger: 0, rightTrigger: 0, leftX: 0, leftY: 0, rightX: 0, rightY: 0 }))) as x (x.index)}
            <div class="nxd-panel">
              <div class="nxd-row">
                <strong>XInput #{x.index + 1}</strong>
                <span class="nxd-pill" class:ok={x.connected}>{x.connected ? `Conectado · pkt ${x.packetNumber}` : 'Libre'}</span>
              </div>
              {#if x.connected}
                <div class="nxd-kv-grid">
                  <div><span>LX / LY</span><b>{x.leftX} / {x.leftY}</b></div>
                  <div><span>RX / RY</span><b>{x.rightX} / {x.rightY}</b></div>
                  <div><span>LT / RT</span><b>{x.leftTrigger} / {x.rightTrigger}</b></div>
                </div>
                <small class="nxd-muted">Botones: <b>{x.buttonsText}</b></small>
              {:else}
                <small class="nxd-muted">Sin mando virtual o físico asignado a esta ranura XInput.</small>
              {/if}
            </div>
          {/each}
        </div>

      {:else if nx.diagnosticsTab === 'backups'}
        {@const bk = nx.backups}
        <div class="nxd-2col">
          <div class="nxd-panel">
            <div class="nxd-row">
              <strong>Copias de seguridad del motor</strong>
              <button type="button" class="nxd-btn sm acc" onclick={() => void createNexusBackup()}>Crear copia ahora</button>
            </div>
            {#if bk?.pendingRestore}
              <div class="nxd-notice">Hay una restauración encolada: reinicia el motor Nexus para aplicarla.</div>
            {/if}
            {#if bk?.pendingReset}
              <div class="nxd-notice">Hay un restablecimiento encolado: reinicia el motor Nexus para aplicarlo.</div>
            {/if}
            {#if !bk || bk.items.length === 0}
              <p class="nxd-muted">Todavía no hay copias de seguridad guardadas.</p>
            {:else}
              <div class="nxd-list">
                {#each bk.items as item (item.fileName)}
                  <div class="nxd-row nxd-item">
                    <div>
                      <b>{item.fileName}</b>
                      <small class="nxd-muted">{formatKb(item.sizeBytes)}</small>
                    </div>
                    <button type="button" class="nxd-btn xs" onclick={() => void restoreNexusBackup(item.fileName)}>Encolar restauración</button>
                  </div>
                {/each}
              </div>
            {/if}
          </div>

          <div class="nxd-panel">
            <strong>Reset selectivo y ZIP de diagnóstico redactado</strong>
            <p class="nxd-muted">
              Cualquier restablecimiento crea primero una copia automática y se aplica al reiniciar el motor.
            </p>
            <div class="nxd-bar-a nxd-wrap">
              <button type="button" class="nxd-btn sm" onclick={() => void queueNexusReset('appearance')}>Reset interfaz</button>
              <button type="button" class="nxd-btn sm" onclick={() => void queueNexusReset('profile', nx.editorProfile || 'Default')}>Reset perfil actual</button>
              <button type="button" class="nxd-btn sm danger" onclick={() => void queueNexusReset('all')}>Reset completo</button>
            </div>
            <div class="nxd-subbox">
              <strong>Exportar ZIP de diagnóstico redactado</strong>
              <p class="nxd-muted">
                Genera un archivo ZIP con resumen de sistema, mandos, ajustes de red y errores recientes con rutas, usuarios, MAC e IPs redactadas automáticamente.
              </p>
              <button type="button" class="nxd-btn sm acc" onclick={() => void exportNexusDiagnosticsZip()}>Exportar ZIP redactado</button>
            </div>
          </div>
        </div>

      {:else}
        <div class="nxd-panel">
          <div class="nxd-row nxd-wrap">
            <div class="nxd-bar-a nxd-wrap">
              <input
                type="text"
                class="nxd-in"
                placeholder="Filtrar eventos..."
                bind:value={logQuery}
                oninput={applyLogFilter}
              />
              <label class="nxd-check">
                <input type="checkbox" bind:checked={logWarningsOnly} onchange={applyLogFilter} />
                Solo avisos
              </label>
              <label class="nxd-check">
                <input type="checkbox" bind:checked={logShowDiag} onchange={applyLogFilter} />
                Diagnósticos internos
              </label>
            </div>
            <div class="nxd-bar-a">
              <button type="button" class="nxd-btn sm" onclick={applyLogFilter}>Recargar</button>
              <button type="button" class="nxd-btn sm" onclick={() => void clearNexusLogs()}>Limpiar</button>
            </div>
          </div>
          <div class="nxd-logbox">
            {#if nx.diagLogs.length === 0}
              <p class="nxd-muted">No hay eventos que coincidan con el filtro actual.</p>
            {:else}
              {#each nx.diagLogs as entry, idx (idx)}
                <div class="nxd-logline" class:warn={entry.warning}>
                  <span class="nxd-time">[{entry.time}]</span>
                  <span>{entry.message}</span>
                </div>
              {/each}
            {/if}
          </div>
        </div>
      {/if}
    </div>
  </div>
</div>

<style>
  .nxd-back { position: fixed; inset: 0; z-index: 95; display: flex; align-items: center; justify-content: center; background: color-mix(in srgb, var(--bg) 68%, transparent); padding: 20px; }
  .nxd-card { width: min(1180px, 100%); max-height: 90vh; display: flex; flex-direction: column; gap: 12px; padding: 18px 20px; border-radius: 20px; border: 1px solid var(--bdr); overflow: hidden; }
  .nxd-head { display: flex; justify-content: space-between; align-items: flex-start; gap: 12px; }
  .nxd-head h2 { margin: 0; font-size: 20px; color: var(--ink); }
  .nxd-head p { margin: 3px 0 0; font-size: 12px; color: var(--ink-3); }
  .nxd-tabs { display: flex; flex-wrap: wrap; gap: 6px; }
  .nxd-tab { padding: 7px 12px; border-radius: 10px; border: 1px solid var(--bdr); background: transparent; color: var(--ink-2); font-size: 12px; font-weight: 600; cursor: pointer; }
  .nxd-tab.on { background: color-mix(in srgb, var(--v1) 20%, transparent); border-color: var(--v1); color: var(--ink); }
  .nxd-body { overflow: auto; display: flex; flex-direction: column; gap: 12px; padding-right: 4px; }
  .nxd-2col { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; }
  .nxd-panel { padding: 14px; border-radius: 14px; border: 1px solid var(--bdr); background: color-mix(in srgb, var(--bg) 55%, transparent); display: flex; flex-direction: column; gap: 10px; }
  .nxd-subbox { padding: 12px; border-radius: 12px; border: 1px solid var(--bdr); background: color-mix(in srgb, var(--bg) 42%, transparent); display: flex; flex-direction: column; gap: 8px; }
  .nxd-row { display: flex; justify-content: space-between; align-items: center; gap: 10px; }
  .nxd-bar-a { display: flex; gap: 8px; align-items: center; }
  .nxd-wrap { flex-wrap: wrap; }
  .nxd-slot { display: flex; align-items: center; gap: 6px; font-size: 12px; color: var(--ink-2); }
  .nxd-sel, .nxd-in { padding: 6px 10px; border-radius: 8px; border: 1px solid var(--bdr); background: color-mix(in srgb, var(--bg) 80%, transparent); color: var(--ink); font-size: 12px; }
  .nxd-btn { padding: 7px 14px; border-radius: 10px; border: 1px solid var(--bdr); background: color-mix(in srgb, var(--bg) 70%, transparent); color: var(--ink); font-size: 12px; font-weight: 600; cursor: pointer; }
  .nxd-btn.sm { padding: 6px 11px; }
  .nxd-btn.xs { padding: 4px 9px; font-size: 11px; }
  .nxd-btn.acc { border-color: var(--v1); background: color-mix(in srgb, var(--v1) 20%, transparent); }
  .nxd-btn.danger { border-color: var(--err, #e05d5d); color: var(--ink); }
  .nxd-pill { padding: 3px 9px; border-radius: 999px; font-size: 11px; font-weight: 600; border: 1px solid var(--bdr); color: var(--ink-3); }
  .nxd-pill.ok { border-color: var(--v1); color: var(--ink); background: color-mix(in srgb, var(--v1) 18%, transparent); }
  .nxd-sticks { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 10px; }
  .nxd-stick-box { display: flex; flex-direction: column; align-items: center; gap: 4px; }
  .nxd-svg { width: 120px; height: 120px; }
  .nxd-ring { fill: none; stroke: var(--bdr); stroke-width: 1.5; }
  .nxd-dz { fill: none; stroke: var(--v1); stroke-dasharray: 2 2; stroke-opacity: 0.7; }
  .nxd-axis { stroke: var(--bdr); stroke-width: 1; stroke-opacity: 0.5; }
  .nxd-dot { fill: var(--v1); }
  .nxd-triggers { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 10px; }
  .nxd-trig { display: flex; flex-direction: column; gap: 4px; font-size: 12px; color: var(--ink-2); }
  .nxd-bar { height: 8px; border-radius: 999px; background: color-mix(in srgb, var(--bg) 80%, transparent); border: 1px solid var(--bdr); overflow: hidden; }
  .nxd-fill { height: 100%; background: var(--v1); }
  .nxd-kv-grid { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 8px; }
  .nxd-kv-grid > div { padding: 8px; border-radius: 10px; border: 1px solid var(--bdr); display: flex; flex-direction: column; gap: 2px; }
  .nxd-kv-grid span { font-size: 11px; color: var(--ink-3); }
  .nxd-kv-grid b { font-size: 13px; color: var(--ink); }
  .nxd-chips { display: flex; flex-wrap: wrap; gap: 6px; }
  .nxd-chip { padding: 3px 9px; border-radius: 999px; font-size: 11px; font-weight: 600; background: color-mix(in srgb, var(--v1) 20%, transparent); border: 1px solid var(--v1); color: var(--ink); }
  .nxd-axes-row { display: flex; flex-wrap: wrap; gap: 6px; }
  .nxd-axis-badge { font-size: 11px; padding: 3px 7px; border-radius: 8px; border: 1px solid var(--bdr); color: var(--ink-2); }
  .nxd-btn-grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 4px; }
  .nxd-btn-chk { font-size: 11px; padding: 4px 8px; border-radius: 8px; border: 1px solid var(--bdr); color: var(--ink-3); }
  .nxd-btn-chk.seen { border-color: var(--v1); color: var(--ink); background: color-mix(in srgb, var(--v1) 16%, transparent); font-weight: 600; }
  .nxd-test-list { display: flex; flex-direction: column; gap: 8px; }
  .nxd-test-row { display: flex; justify-content: space-between; align-items: center; gap: 10px; padding: 8px 10px; border-radius: 10px; border: 1px solid var(--bdr); }
  .nxd-test-row b { display: block; font-size: 13px; color: var(--ink); }
  .nxd-list { display: flex; flex-direction: column; gap: 6px; max-height: 280px; overflow: auto; }
  .nxd-item { padding: 8px 10px; border-radius: 10px; border: 1px solid var(--bdr); }
  .nxd-item b { display: block; font-size: 12px; color: var(--ink); }
  .nxd-notice { padding: 8px 10px; border-radius: 10px; border: 1px solid var(--v1); background: color-mix(in srgb, var(--v1) 14%, transparent); font-size: 12px; color: var(--ink); }
  .nxd-check { display: flex; align-items: center; gap: 6px; font-size: 12px; color: var(--ink); cursor: pointer; }
  .nxd-logbox { max-height: 360px; overflow: auto; padding: 10px; border-radius: 10px; border: 1px solid var(--bdr); background: color-mix(in srgb, var(--bg) 75%, transparent); font-family: ui-monospace, Consolas, monospace; font-size: 12px; display: flex; flex-direction: column; gap: 4px; }
  .nxd-logline { color: var(--ink-2); line-height: 1.4; }
  .nxd-logline.warn { color: var(--ink); font-weight: 600; }
  .nxd-time { color: var(--ink-3); margin-right: 6px; }
  .nxd-muted { margin: 0; font-size: 12px; color: var(--ink-3); line-height: 1.45; }
</style>
