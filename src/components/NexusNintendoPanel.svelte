<script lang="ts">
  // Ecosistema Nintendo Switch 1 y Switch 2 (Pro 1/2, Joy-Con 1/2, BLE, ratón IR, giroscopio dual, HD Rumble y calibraciones) — MDM-12.
  import {
    calibrateSwitch2,
    closeNintendoPanel,
    linkJoyConPair,
    nx,
    pairSwitch2Ble,
    refreshNintendoPanel,
    saveNintendoConfig,
    unlinkJoyConPair,
  } from '../lib/nexus.svelte';
  import type { NexusNintendoConfig } from '../lib/nexus';

  const TABS: Array<{ id: typeof nx.nintendoTab; label: string }> = [
    { id: 'devices', label: 'Mandos, Joy-Con y BLE' },
    { id: 'ir', label: 'Ratón óptico IR y Sticks' },
    { id: 'motion', label: 'Inclinación, Giro y Calibración' },
    { id: 'rumble', label: 'HD Rumble y Energía' },
  ];

  let selectedLeftId = $state<number | null>(null);
  let selectedRightId = $state<number | null>(null);
  let selectedIsOriginal = $state(false);

  const nt = $derived(nx.nintendo);
  const cfg = $derived(nt?.config);

  const leftCandidates = $derived((nt?.pairCandidates ?? []).filter((c) => c.isLeft));
  const rightCandidates = $derived((nt?.pairCandidates ?? []).filter((c) => !c.isLeft));

  function patchCfg(patch: Partial<NexusNintendoConfig>) {
    if (!cfg) return;
    void saveNintendoConfig({ ...cfg, ...patch });
  }

  function linkSelectedPair() {
    if (selectedLeftId == null || selectedRightId == null) return;
    void linkJoyConPair(selectedLeftId, selectedRightId, selectedIsOriginal);
  }
</script>

<div class="nxn-back" role="dialog" aria-modal="true" aria-label="Ecosistema Nintendo Switch 1 y Switch 2">
  <div class="nxn-card glass">
    <header class="nxn-head">
      <div>
        <h2>Ecosistema Nintendo (Switch 1 y Switch 2)</h2>
        <p>
          Switch Pro 1 · Joy-Con 1 · Switch 2 Pro (USB/BLE) · Joy-Con 2 L/R (BLE) · Ratón IR · Fusión dual giro · HD Rumble
        </p>
      </div>
      <div class="nxn-bar-a">
        <button type="button" class="nxn-btn sm" onclick={() => void refreshNintendoPanel()}>Actualizar (Y)</button>
        <button type="button" class="nxn-btn" onclick={closeNintendoPanel}>Cerrar (B)</button>
      </div>
    </header>

    <div class="nxn-tabs" role="tablist">
      {#each TABS as t (t.id)}
        <button
          type="button"
          role="tab"
          class="nxn-tab"
          class:on={nx.nintendoTab === t.id}
          aria-selected={nx.nintendoTab === t.id}
          onclick={() => (nx.nintendoTab = t.id)}
        >
          {t.label}
        </button>
      {/each}
    </div>

    <div class="nxn-body">
      {#if !nt || !cfg}
        <div class="nxn-panel"><p class="nxn-muted">Cargando estado del ecosistema Nintendo…</p></div>
      {:else if nx.nintendoTab === 'devices'}
        <div class="nxn-2col">
          <div class="nxn-panel">
            <strong>Mandos Nintendo conectados ({nt.devices.length})</strong>
            {#if nt.devices.length === 0}
              <p class="nxn-muted">
                No hay mandos Switch 1 ni Switch 2 conectados en este momento. Conecta un Switch Pro 1/2 por USB o Bluetooth/BLE, o un par de Joy-Con 1/2.
              </p>
            {:else}
              {#each nt.devices as d (d.slot)}
                <div class="nxn-row">
                  <div>
                    <b>{d.displayName}</b> <span class="nxn-tag">{d.generation}</span>
                    <small class="nxn-muted">{d.connectionType} · Batería {d.batteryBand || `${d.battery}%`} {d.joined ? '· Par unido' : ''}</small>
                  </div>
                  {#if d.joined}
                    <button type="button" class="nxn-btn xs" onclick={() => void unlinkJoyConPair(d.slot)}>Separar par</button>
                  {/if}
                </div>
              {/each}
            {/if}

            <div class="nxn-subbox">
              <strong>Emparejamiento BLE dedicado (Switch 2)</strong>
              <small class="nxn-muted">
                Estado del escáner BLE: <b>{nt.bleDiscoveryState}</b>
                {nt.bleCanAssociate ? '· Listo para asociar' : '· Pulsa Sync en el Pro 2 o Joy-Con 2'}
              </small>
              {#if nt.bleCandidates.length > 0}
                {#each nt.bleCandidates as bc (bc.id)}
                  <div class="nxn-row">
                    <span><b>{bc.label}</b> ({bc.model})</span>
                    <button type="button" class="nxn-btn xs acc" onclick={() => void pairSwitch2Ble(bc.id)}>Asociar BLE</button>
                  </div>
                {/each}
              {:else}
                <small class="nxn-muted">Sin candidatos Switch 2 anunciándose por BLE ahora mismo.</small>
              {/if}
            </div>
          </div>

          <div class="nxn-panel">
            <strong>Unión de Joy-Con 1 y Joy-Con 2</strong>
            <div class="nxn-bar-a">
              <label class="nxn-check"><input type="checkbox" checked={cfg.switchProEnabled} onchange={(e) => patchCfg({ switchProEnabled: (e.target as HTMLInputElement).checked })} /> Activar Switch Pro 1/2</label>
              <label class="nxn-check"><input type="checkbox" checked={cfg.joyConEnabled} onchange={(e) => patchCfg({ joyConEnabled: (e.target as HTMLInputElement).checked })} /> Activar Joy-Con 1/2</label>
              <label class="nxn-check"><input type="checkbox" checked={cfg.automaticPairing} onchange={(e) => patchCfg({ automaticPairing: (e.target as HTMLInputElement).checked })} /> Emparejamiento automático de pares</label>
            </div>

            {#if leftCandidates.length > 0 && rightCandidates.length > 0}
              <div class="nxn-subbox">
                <strong>Unión manual de Joy-Con sueltos</strong>
                <div class="nxn-bar-a">
                  {#each leftCandidates as c (c.id)}
                    <button type="button" class="nxn-btn xs" class:on={selectedLeftId === c.id} onclick={() => { selectedLeftId = c.id; selectedIsOriginal = c.isOriginal; }}>{c.label}</button>
                  {/each}
                  {#each rightCandidates as c (c.id)}
                    <button type="button" class="nxn-btn xs" class:on={selectedRightId === c.id} onclick={() => { selectedRightId = c.id; selectedIsOriginal = c.isOriginal; }}>{c.label}</button>
                  {/each}
                </div>
                <button type="button" class="nxn-btn sm acc" disabled={selectedLeftId == null || selectedRightId == null} onclick={linkSelectedPair}>
                  Unir par seleccionado
                </button>
              </div>
            {/if}

            <div class="nxn-2col">
              <label class="nxn-field">
                <span>Disposición de botones frontales</span>
                <select class="nxn-select" value={cfg.faceButtonLayout} onchange={(e) => patchCfg({ faceButtonLayout: (e.target as HTMLSelectElement).value })}>
                  <option value="Nintendo">Nintendo (A derecha / B abajo)</option>
                  <option value="Xbox">Xbox (B derecha / A abajo)</option>
                </select>
              </label>
              <label class="nxn-field">
                <span>Agarre Joy-Con individual</span>
                <select class="nxn-select" value={cfg.joyConHoldMode} onchange={(e) => patchCfg({ joyConHoldMode: (e.target as HTMLSelectElement).value })}>
                  <option value="Vertical">Vertical</option>
                  <option value="Horizontal">Horizontal (de lado)</option>
                </select>
              </label>
            </div>
          </div>
        </div>

      {:else if nx.nintendoTab === 'ir'}
        <div class="nxn-panel">
          <div class="nxn-bar">
            <strong>Ratón óptico IR sobre escritorio (Joy-Con 2)</strong>
            <button type="button" class="nxn-btn sm" class:acc={cfg.irMouseEnabled} onclick={() => patchCfg({ irMouseEnabled: !cfg.irMouseEnabled })}>
              {cfg.irMouseEnabled ? 'Ratón IR: Activo' : 'Ratón IR: Apagado'}
            </button>
          </div>
          <p class="nxn-muted">
            Usa el sensor óptico inferior de los Joy-Con 2 al apoyarlos sobre la mesa para mover el cursor, hacer scroll con el stick y activar capa Shift al apoyar.
          </p>
          <div class="nxn-2col">
            <label class="nxn-field">
              <span>Sensor IR origen</span>
              <select class="nxn-select" value={cfg.irMouseSource} onchange={(e) => patchCfg({ irMouseSource: (e.target as HTMLSelectElement).value })}>
                <option value="Both">Ambos Joy-Con 2</option>
                <option value="Left">Solo Joy-Con 2 Izquierdo</option>
                <option value="Right">Solo Joy-Con 2 Derecho</option>
              </select>
            </label>
            <label class="nxn-field">
              <span>Scroll con stick al apoyar</span>
              <select class="nxn-select" value={cfg.irMouseScrollMode} onchange={(e) => patchCfg({ irMouseScrollMode: (e.target as HTMLSelectElement).value })}>
                <option value="Off">Desactivado</option>
                <option value="ActiveStick">Stick del lado apoyado</option>
                <option value="BothSticks">Ambos sticks</option>
              </select>
            </label>
            <label class="nxn-slider"><span>Sensibilidad IR Izquierdo: <b>{cfg.leftIrSensitivity.toFixed(2)}×</b></span><input type="range" min="0.2" max="4" step="0.1" value={cfg.leftIrSensitivity} oninput={(e) => patchCfg({ leftIrSensitivity: Number((e.target as HTMLInputElement).value) })} /></label>
            <label class="nxn-slider"><span>Sensibilidad IR Derecho: <b>{cfg.rightIrSensitivity.toFixed(2)}×</b></span><input type="range" min="0.2" max="4" step="0.1" value={cfg.rightIrSensitivity} oninput={(e) => patchCfg({ rightIrSensitivity: Number((e.target as HTMLInputElement).value) })} /></label>
            <label class="nxn-slider"><span>Stick Izq como puntero: <b>{cfg.leftStickMouseSensitivity.toFixed(2)}×</b></span><input type="range" min="0.2" max="4" step="0.1" value={cfg.leftStickMouseSensitivity} oninput={(e) => patchCfg({ leftStickMouseSensitivity: Number((e.target as HTMLInputElement).value) })} /></label>
            <label class="nxn-slider"><span>Stick Der como puntero: <b>{cfg.rightStickMouseSensitivity.toFixed(2)}×</b></span><input type="range" min="0.2" max="4" step="0.1" value={cfg.rightStickMouseSensitivity} oninput={(e) => patchCfg({ rightStickMouseSensitivity: Number((e.target as HTMLInputElement).value) })} /></label>
          </div>
          <label class="nxn-check">
            <input type="checkbox" checked={cfg.highRateMousePresentation} onchange={(e) => patchCfg({ highRateMousePresentation: (e.target as HTMLInputElement).checked })} />
            Presentación de ratón de alta frecuencia (menos latencia visual en escritorio y juegos)
          </label>
        </div>

      {:else if nx.nintendoTab === 'motion'}
        <div class="nxn-panel">
          <strong>Apuntado por inclinación Switch 2 y fusión doble giroscopio</strong>
          <div class="nxn-bar-a">
            <label class="nxn-check"><input type="checkbox" checked={cfg.dualGyroFusionEnabled} onchange={(e) => patchCfg({ dualGyroFusionEnabled: (e.target as HTMLInputElement).checked })} /> Fusión doble giroscopio</label>
            <label class="nxn-check"><input type="checkbox" checked={cfg.horizonStabilizationEnabled} onchange={(e) => patchCfg({ horizonStabilizationEnabled: (e.target as HTMLInputElement).checked })} /> Estabilizador de horizonte</label>
            <label class="nxn-check"><input type="checkbox" checked={cfg.magnetometerYawAssistEnabled} onchange={(e) => patchCfg({ magnetometerYawAssistEnabled: (e.target as HTMLInputElement).checked })} /> Asistencia de magnetómetro (Yaw)</label>
          </div>
          <div class="nxn-2col">
            <label class="nxn-field">
              <span>Modo giroscopio dual</span>
              <select class="nxn-select" value={cfg.dualGyroMode} onchange={(e) => patchCfg({ dualGyroMode: (e.target as HTMLSelectElement).value })}>
                <option value="Combined">Combinado (promedio)</option>
                <option value="Dominant">Lado dominante</option>
                <option value="LeftOnly">Solo izquierdo</option>
                <option value="RightOnly">Solo derecho</option>
              </select>
            </label>
            <label class="nxn-field">
              <span>Lado dominante</span>
              <select class="nxn-select" value={cfg.dualGyroDominantSide} onchange={(e) => patchCfg({ dualGyroDominantSide: (e.target as HTMLSelectElement).value })}>
                <option value="Right">Derecho</option>
                <option value="Left">Izquierdo</option>
              </select>
            </label>
            <label class="nxn-slider"><span>Deadzone suave giro virtual: <b>{cfg.virtualGyroSoftDeadzone.toFixed(1)}°/s</b></span><input type="range" min="0" max="10" step="0.5" value={cfg.virtualGyroSoftDeadzone} oninput={(e) => patchCfg({ virtualGyroSoftDeadzone: Number((e.target as HTMLInputElement).value) })} /></label>
            <label class="nxn-slider"><span>Sensibilidad Yaw DSU / Cemuhook: <b>{cfg.cemuhookYawSensitivity}%</b></span><input type="range" min="25" max="250" step="5" value={cfg.cemuhookYawSensitivity} oninput={(e) => patchCfg({ cemuhookYawSensitivity: Number((e.target as HTMLInputElement).value) })} /></label>
          </div>

          <div class="nxn-subbox">
            <strong>Calibraciones de sensores Switch 1 / Switch 2</strong>
            <div class="nxn-bar-a">
              <button type="button" class="nxn-btn sm" onclick={() => void calibrateSwitch2('sticks')}>Calibrar sticks</button>
              <button type="button" class="nxn-btn sm" onclick={() => void calibrateSwitch2('gyro')}>Calibrar giroscopio</button>
              <button type="button" class="nxn-btn sm" onclick={() => void calibrateSwitch2('magnetometer')}>Calibrar magnetómetro</button>
            </div>
          </div>
        </div>

      {:else if nx.nintendoTab === 'rumble'}
        <div class="nxn-panel">
          <strong>HD Rumble y gatillos impulso Xbox en Switch 2</strong>
          <div class="nxn-bar-a">
            <label class="nxn-check"><input type="checkbox" checked={cfg.mapXboxImpulseTriggers} onchange={(e) => patchCfg({ mapXboxImpulseTriggers: (e.target as HTMLInputElement).checked })} /> Traducir gatillos impulso Xbox a HD Rumble</label>
            <label class="nxn-check"><input type="checkbox" checked={cfg.xboxImpulseDynamicFrequency} onchange={(e) => patchCfg({ xboxImpulseDynamicFrequency: (e.target as HTMLInputElement).checked })} /> Frecuencia dinámica</label>
            <label class="nxn-check"><input type="checkbox" checked={cfg.xboxBodyRumbleMode} onchange={(e) => patchCfg({ xboxBodyRumbleMode: (e.target as HTMLInputElement).checked })} /> Modo cuerpo completo</label>
            <label class="nxn-check"><input type="checkbox" checked={cfg.connectionHapticEnabled} onchange={(e) => patchCfg({ connectionHapticEnabled: (e.target as HTMLInputElement).checked })} /> Pulso háptico al conectar</label>
          </div>
          <div class="nxn-2col">
            <label class="nxn-slider"><span>Frecuencia impulso: <b>{cfg.xboxImpulseFrequency} Hz</b></span><input type="range" min="40" max="400" step="10" value={cfg.xboxImpulseFrequency} oninput={(e) => patchCfg({ xboxImpulseFrequency: Number((e.target as HTMLInputElement).value) })} /></label>
            <label class="nxn-slider"><span>Fuerza impulso: <b>{cfg.xboxImpulseStrength}%</b></span><input type="range" min="0" max="100" step="5" value={cfg.xboxImpulseStrength} oninput={(e) => patchCfg({ xboxImpulseStrength: Number((e.target as HTMLInputElement).value) })} /></label>
            <label class="nxn-slider"><span>Frecuencia cuerpo: <b>{cfg.xboxBodyRumbleFrequency} Hz</b></span><input type="range" min="40" max="400" step="10" value={cfg.xboxBodyRumbleFrequency} oninput={(e) => patchCfg({ xboxBodyRumbleFrequency: Number((e.target as HTMLInputElement).value) })} /></label>
            <label class="nxn-slider"><span>Retardo rumble: <b>{cfg.rumbleDelayMs} ms</b></span><input type="range" min="0" max="100" step="5" value={cfg.rumbleDelayMs} oninput={(e) => patchCfg({ rumbleDelayMs: Number((e.target as HTMLInputElement).value) })} /></label>
          </div>
        </div>
      {/if}
    </div>
  </div>
</div>

<style>
  .nxn-back {
    position: fixed; inset: 0; z-index: 96;
    display: grid; place-items: center; padding: 24px;
    background: var(--scrim); backdrop-filter: blur(10px);
  }
  .nxn-card {
    width: min(1060px, 95vw); max-height: 88vh;
    display: flex; flex-direction: column; gap: 14px;
    padding: 20px 22px; border-radius: var(--r-xl);
    background: var(--glass); border: 1px solid var(--edge);
    box-shadow: var(--sh-l); color: var(--ink);
  }
  .nxn-head { display: flex; align-items: center; justify-content: space-between; gap: 14px; flex-wrap: wrap; }
  .nxn-head h2 { margin: 0; font: 800 var(--t-xl)/1.15 var(--round); }
  .nxn-head p { margin: 3px 0 0; font-size: var(--t-sm); color: var(--ink-2); }
  .nxn-tabs { display: flex; gap: 8px; flex-wrap: wrap; border-bottom: 1px solid var(--edge); padding-bottom: 10px; }
  .nxn-tab {
    padding: 7px 14px; border-radius: var(--r-pill); border: 1px solid var(--edge);
    background: var(--glass-in); color: var(--ink-2); font: 700 var(--t-sm)/1 var(--round); cursor: pointer;
  }
  .nxn-tab.on { background: var(--acc); color: var(--on); border-color: var(--acc); }
  .nxn-body { overflow-y: auto; flex: 1; display: flex; flex-direction: column; gap: 14px; }
  .nxn-2col { display: grid; grid-template-columns: repeat(auto-fit, minmax(320px, 1fr)); gap: 14px; }
  .nxn-panel {
    padding: 14px 16px; border-radius: var(--r-l);
    background: var(--glass-in); border: 1px solid var(--edge);
    display: flex; flex-direction: column; gap: 12px;
  }
  .nxn-subbox {
    padding: 12px; border-radius: var(--r-m);
    background: color-mix(in srgb, var(--face) 55%, transparent); border: 1px solid var(--edge);
    display: flex; flex-direction: column; gap: 8px;
  }
  .nxn-row {
    display: flex; align-items: center; justify-content: space-between; gap: 10px;
    padding: 9px 12px; border-radius: var(--r-m); background: var(--face); border: 1px solid var(--edge);
    font-size: 13px;
  }
  .nxn-tag {
    display: inline-block; margin-left: 6px; padding: 2px 7px; border-radius: var(--r-pill);
    background: color-mix(in srgb, var(--acc) 18%, var(--face)); color: var(--ink); font-size: 11px; font-weight: 700;
  }
  .nxn-bar { display: flex; align-items: center; justify-content: space-between; flex-wrap: wrap; gap: 10px; }
  .nxn-bar-a { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; }
  .nxn-field { display: flex; flex-direction: column; gap: 4px; font-size: 12px; color: var(--ink-2); }
  .nxn-select {
    padding: 7px 10px; border-radius: var(--r-m); border: 1px solid var(--edge);
    background: var(--face); color: var(--ink); font: 600 13px/1.2 var(--round);
  }
  .nxn-slider { display: flex; flex-direction: column; gap: 4px; font-size: 12px; color: var(--ink-2); }
  .nxn-slider input[type="range"] { width: 100%; accent-color: var(--acc); }
  .nxn-check { display: inline-flex; align-items: center; gap: 6px; font-size: 13px; color: var(--ink); cursor: pointer; }
  .nxn-muted { display: block; color: var(--ink-2); font-size: 12px; margin: 0; }
  .nxn-btn {
    padding: 7px 13px; border-radius: var(--r-m); border: 1px solid var(--edge);
    background: var(--face); color: var(--ink); font: 700 var(--t-sm)/1 var(--round); cursor: pointer;
  }
  .nxn-btn.sm { padding: 6px 10px; font-size: 12px; }
  .nxn-btn.xs { padding: 4px 8px; font-size: 11px; }
  .nxn-btn.on, .nxn-btn.acc { background: var(--acc); border-color: var(--acc); color: var(--on); }
  .nxn-btn:disabled { opacity: 0.45; cursor: not-allowed; }
</style>
