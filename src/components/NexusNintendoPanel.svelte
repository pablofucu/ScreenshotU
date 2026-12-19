<script lang="ts">
  // Ecosistema Nintendo Switch 1 y Switch 2 (Mesa unificada P-39 #1).
  import { ic, SET_ICON } from '../lib/icons';
  import {
    calibrateSwitch2,
    linkJoyConPair,
    nx,
    pairSwitch2Ble,
    refreshNintendoPanel,
    saveNintendoConfig,
    unlinkJoyConPair,
  } from '../lib/nexus.svelte';
  import type { NexusNintendoConfig } from '../lib/nexus';

  let { embedded: _embedded = false }: { embedded?: boolean } = $props();

  const I = (k: string) => ic(SET_ICON[k] ?? SET_ICON.sliders);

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

<div class="nxm-view">
  <header class="nxm-head">
    <div>
      <h2>Nintendo Switch</h2>
      <p>Switch Pro 1/2, Joy-Con 1/2, emparejamiento BLE, ratón IR y HD Rumble.</p>
    </div>
    <button type="button" class="nxm-btn" onclick={() => void refreshNintendoPanel()}>Actualizar</button>
  </header>

  {#if !nt || !cfg}
    <div class="nxm-card"><p class="nxm-muted">Cargando estado de mandos Nintendo...</p></div>
  {:else}
    <div class="nxm-g2">
      <div class="nxm-card">
        <div class="nxm-card-title">
          <h3>Mandos y emparejamiento</h3>
          <span class="nxm-tag" class:ok={nt.devices.length > 0}>{nt.devices.length} conectados</span>
        </div>

        {#if nt.devices.length === 0}
          <p class="nxm-muted">
            No hay mandos Switch 1 ni Switch 2 conectados ahora mismo. Conecta por USB o pulsa Sync para asociar por Bluetooth.
          </p>
        {:else}
          <div class="nxm-stack">
            {#each nt.devices as d (d.slot)}
              <div class="nxm-subbox">
                <div class="nxm-row">
                  <strong>{d.displayName}</strong>
                  <span class="nxm-tag acc">{d.generation}</span>
                </div>
                <p class="nxm-muted">{d.connectionType} · Batería {d.batteryBand || `${d.battery}%`} {d.joined ? '· Par unido' : ''}</p>
                {#if d.joined}
                  <button type="button" class="nxm-btn sm nxn-self" onclick={() => void unlinkJoyConPair(d.slot)}>Separar par</button>
                {/if}
              </div>
            {/each}
          </div>
        {/if}

        <div class="nxm-set-row">
          <div class="nxm-set-txt"><b>Switch Pro 1 y 2</b></div>
          <button type="button" class="nxm-sw" class:on={cfg.switchProEnabled} aria-label="Activar Switch Pro" onclick={() => patchCfg({ switchProEnabled: !cfg.switchProEnabled })}><i></i></button>
        </div>
        <div class="nxm-set-row">
          <div class="nxm-set-txt"><b>Joy-Con 1 y 2</b><small>Une automáticamente pares izquierdo y derecho</small></div>
          <button type="button" class="nxm-sw" class:on={cfg.joyConEnabled} aria-label="Activar Joy-Con" onclick={() => patchCfg({ joyConEnabled: !cfg.joyConEnabled })}><i></i></button>
        </div>
        <label class="nxm-field">
          <span class="nxm-field-lbl"><span>Orden de botones frontales</span></span>
          <select class="nxm-select" value={cfg.faceButtonLayout} onchange={(e) => patchCfg({ faceButtonLayout: (e.target as HTMLSelectElement).value })}>
            <option value="Nintendo">Nintendo (A derecha, B abajo)</option>
            <option value="Xbox">Xbox (B derecha, A abajo)</option>
          </select>
        </label>
        <label class="nxm-field">
          <span class="nxm-field-lbl"><span>Agarre Joy-Con individual</span></span>
          <select class="nxm-select" value={cfg.joyConHoldMode} onchange={(e) => patchCfg({ joyConHoldMode: (e.target as HTMLSelectElement).value })}>
            <option value="Vertical">Vertical</option>
            <option value="Horizontal">Horizontal (de lado)</option>
          </select>
        </label>

        {#if nt.bleCandidates.length > 0}
          <div class="nxm-subbox">
            <strong>Asociar Switch 2 por BLE</strong>
            {#each nt.bleCandidates as bc (bc.id)}
              <div class="nxm-row">
                <span>{bc.label} ({bc.model})</span>
                <button type="button" class="nxm-btn sm acc" onclick={() => void pairSwitch2Ble(bc.id)}>Asociar</button>
              </div>
            {/each}
          </div>
        {/if}

        {#if leftCandidates.length > 0 && rightCandidates.length > 0}
          <div class="nxm-subbox">
            <strong>Unión manual de Joy-Con</strong>
            <div class="nxm-chips">
              {#each leftCandidates as c (c.id)}
                <button type="button" class="chip" class:on={selectedLeftId === c.id} onclick={() => { selectedLeftId = c.id; selectedIsOriginal = c.isOriginal; }}>{c.label}</button>
              {/each}
              {#each rightCandidates as c (c.id)}
                <button type="button" class="chip" class:on={selectedRightId === c.id} onclick={() => { selectedRightId = c.id; selectedIsOriginal = c.isOriginal; }}>{c.label}</button>
              {/each}
            </div>
            <button type="button" class="nxm-btn sm acc nxn-self" disabled={selectedLeftId == null || selectedRightId == null} onclick={linkSelectedPair}>
              Unir par
            </button>
          </div>
        {/if}
      </div>

      <div class="nxm-card">
        <h3>Sensores y HD Rumble</h3>
        <div class="nxm-set-row">
          <div class="nxm-set-txt"><b>Ratón óptico IR (Joy-Con 2)</b><small>Usa el sensor sobre la mesa como cursor</small></div>
          <button type="button" class="nxm-sw" class:on={cfg.irMouseEnabled} aria-label="Activar ratón IR" onclick={() => patchCfg({ irMouseEnabled: !cfg.irMouseEnabled })}><i></i></button>
        </div>
        <div class="nxm-set-row">
          <div class="nxm-set-txt"><b>Fusión de doble giroscopio</b></div>
          <button type="button" class="nxm-sw" class:on={cfg.dualGyroFusionEnabled} aria-label="Doble giroscopio" onclick={() => patchCfg({ dualGyroFusionEnabled: !cfg.dualGyroFusionEnabled })}><i></i></button>
        </div>
        <div class="nxm-set-row">
          <div class="nxm-set-txt"><b>Gatillos impulso Xbox → HD Rumble</b></div>
          <button type="button" class="nxm-sw" class:on={cfg.mapXboxImpulseTriggers} aria-label="HD Rumble impulso" onclick={() => patchCfg({ mapXboxImpulseTriggers: !cfg.mapXboxImpulseTriggers })}><i></i></button>
        </div>
        <div class="nxm-set-row">
          <div class="nxm-set-txt"><b>Pulso háptico al conectar</b></div>
          <button type="button" class="nxm-sw" class:on={cfg.connectionHapticEnabled} aria-label="Pulso al conectar" onclick={() => patchCfg({ connectionHapticEnabled: !cfg.connectionHapticEnabled })}><i></i></button>
        </div>
        <div class="nxm-chips nxn-cal">
          <button type="button" class="nxm-btn sm" onclick={() => void calibrateSwitch2('sticks')}>Calibrar sticks</button>
          <button type="button" class="nxm-btn sm" onclick={() => void calibrateSwitch2('gyro')}>Calibrar giroscopio</button>
          <button type="button" class="nxm-btn sm" onclick={() => void calibrateSwitch2('magnetometer')}>Calibrar brújula</button>
        </div>
      </div>
    </div>

    <details class="nxm-adv">
      <summary>
        <span>Sensibilidad IR, giroscopio y frecuencia HD Rumble</span>
        <span class="nxm-sum-sub">Ajustes finos Switch 2</span>
        <span class="nxm-chev">{@html I('chevR')}</span>
      </summary>
      <div class="nxm-adv-body">
        <div class="nxm-g2">
          <label class="nxm-field"><span class="nxm-field-lbl"><span>Sensibilidad IR izquierdo</span><b>{cfg.leftIrSensitivity.toFixed(1)}×</b></span><input type="range" class="nxm-slider" min="0.2" max="4" step="0.1" value={cfg.leftIrSensitivity} oninput={(e) => patchCfg({ leftIrSensitivity: Number((e.target as HTMLInputElement).value) })} /></label>
          <label class="nxm-field"><span class="nxm-field-lbl"><span>Sensibilidad IR derecho</span><b>{cfg.rightIrSensitivity.toFixed(1)}×</b></span><input type="range" class="nxm-slider" min="0.2" max="4" step="0.1" value={cfg.rightIrSensitivity} oninput={(e) => patchCfg({ rightIrSensitivity: Number((e.target as HTMLInputElement).value) })} /></label>
          <label class="nxm-field"><span class="nxm-field-lbl"><span>Frecuencia impulso HD</span><b>{cfg.xboxImpulseFrequency} Hz</b></span><input type="range" class="nxm-slider" min="40" max="400" step="10" value={cfg.xboxImpulseFrequency} oninput={(e) => patchCfg({ xboxImpulseFrequency: Number((e.target as HTMLInputElement).value) })} /></label>
          <label class="nxm-field"><span class="nxm-field-lbl"><span>Fuerza impulso HD</span><b>{cfg.xboxImpulseStrength}%</b></span><input type="range" class="nxm-slider" min="0" max="100" step="5" value={cfg.xboxImpulseStrength} oninput={(e) => patchCfg({ xboxImpulseStrength: Number((e.target as HTMLInputElement).value) })} /></label>
        </div>
      </div>
    </details>
  {/if}
</div>

<style>
  .nxn-self { align-self: flex-start; }
  .nxn-cal { padding-top: var(--s-2); }
</style>
