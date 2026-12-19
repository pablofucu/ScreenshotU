<script lang="ts">
  // Red, emuladores y streaming de mandos (Mesa unificada P-39 #1).
  import { ic, SET_ICON } from '../lib/icons';
  import {
    nx,
    refreshNetworkPanel,
    saveNetworkConfig,
    triggerGameBarTest,
  } from '../lib/nexus.svelte';
  import type { NexusNetworkConfig } from '../lib/nexus';

  let { embedded: _embedded = false }: { embedded?: boolean } = $props();

  const I = (k: string) => ic(SET_ICON[k] ?? SET_ICON.wifi);

  const net = $derived(nx.network);
  const cfg = $derived(net?.config);

  function patchCfg(patch: Partial<NexusNetworkConfig>) {
    if (!cfg) return;
    void saveNetworkConfig({ ...cfg, ...patch });
  }
</script>

<div class="nxm-view">
  <header class="nxm-head">
    <div>
      <h2>Red y emuladores</h2>
      <p>Envío de giroscopio a emuladores, mods de PC y streaming con Moonlight.</p>
    </div>
    <button type="button" class="nxm-btn" onclick={() => void refreshNetworkPanel()}>Actualizar</button>
  </header>

  {#if !net || !cfg}
    <div class="nxm-card"><p class="nxm-muted">Cargando estado de los servidores de red...</p></div>
  {:else}
    <div class="nxm-g2">
      <div class="nxm-card">
        <div class="nxm-card-title">
          <h3>Emuladores (DSU / Cemuhook)</h3>
          <span class="nxm-tag" class:ok={net.dsuRunning}>Puerto {cfg.dsuPort}</span>
        </div>
        <p class="nxm-muted">Envía giroscopio y acelerómetro a Cemu, Dolphin, Ryujinx o Eden.</p>
        <div class="nxm-set-row">
          <div class="nxm-set-txt"><b>Activar servidor DSU</b></div>
          <button type="button" class="nxm-sw" class:on={cfg.dsuEnabled} aria-label="Activar DSU" onclick={() => patchCfg({ dsuEnabled: !cfg.dsuEnabled })}><i></i></button>
        </div>
        <div class="nxm-g2-tight">
          <label class="nxm-field">
            <span class="nxm-field-lbl"><span>Dirección</span></span>
            <input class="nxm-input" type="text" value={cfg.dsuListenAddress} onchange={(e) => patchCfg({ dsuListenAddress: (e.target as HTMLInputElement).value.trim() || '127.0.0.1' })} />
          </label>
          <label class="nxm-field">
            <span class="nxm-field-lbl"><span>Puerto UDP</span></span>
            <input class="nxm-input" type="number" min="1" max="65535" value={cfg.dsuPort} onchange={(e) => patchCfg({ dsuPort: Math.max(1, Math.min(65535, Number((e.target as HTMLInputElement).value) || 26760)) })} />
          </label>
        </div>
        <div class="nxm-set-row">
          <div class="nxm-set-txt"><b>Suavizado de movimiento</b><small>Reduce el temblor fino del pulso</small></div>
          <button type="button" class="nxm-sw" class:on={cfg.dsuSmoothingEnabled} aria-label="Suavizado DSU" onclick={() => patchCfg({ dsuSmoothingEnabled: !cfg.dsuSmoothingEnabled })}><i></i></button>
        </div>
      </div>

      <div class="nxm-card">
        <div class="nxm-card-title">
          <h3>Mods PC (DSX UDP)</h3>
          <span class="nxm-tag" class:ok={net.dsxRunning}>Puerto {cfg.dsxPort}</span>
        </div>
        <p class="nxm-muted">Solo local. Permite que los mods controlen gatillos L2/R2 y la barra de luz.</p>
        <div class="nxm-set-row">
          <div class="nxm-set-txt"><b>Activar servidor DSX</b></div>
          <button type="button" class="nxm-sw" class:on={cfg.dsxEnabled} aria-label="Activar DSX" onclick={() => patchCfg({ dsxEnabled: !cfg.dsxEnabled })}><i></i></button>
        </div>
        <div class="nxm-g2-tight">
          <label class="nxm-field">
            <span class="nxm-field-lbl"><span>Dirección local</span></span>
            <input class="nxm-input" type="text" value={cfg.dsxListenAddress} onchange={(e) => patchCfg({ dsxListenAddress: (e.target as HTMLInputElement).value.trim() || '127.0.0.1' })} />
          </label>
          <label class="nxm-field">
            <span class="nxm-field-lbl"><span>Puerto UDP</span></span>
            <input class="nxm-input" type="number" min="1" max="65535" value={cfg.dsxPort} onchange={(e) => patchCfg({ dsxPort: Math.max(1, Math.min(65535, Number((e.target as HTMLInputElement).value) || 6969)) })} />
          </label>
        </div>
        {#if net.dsxError}
          <div class="nxm-notice bad">{net.dsxError}</div>
        {/if}
      </div>
    </div>

    <div class="nxm-card">
      <div class="nxm-card-title">
        <h3>Streaming (Sunshine / Apollo y Moonlight)</h3>
        <span class="nxm-tag" class:ok={cfg.sunshineBridgeEnabled}>
          {cfg.sunshineBridgeEnabled ? `${net.sunshineActiveDevices} en stream` : 'Apagado'}
        </span>
      </div>
      <p class="nxm-muted">Integra los mandos que llegan desde tu tablet o segundo PC con perfiles, giroscopio y háptica.</p>
      <div class="nxm-set-row">
        <div class="nxm-set-txt"><b>Puente Sunshine / Apollo</b></div>
        <button type="button" class="nxm-sw" class:on={cfg.sunshineBridgeEnabled} aria-label="Puente Sunshine" onclick={() => patchCfg({ sunshineBridgeEnabled: !cfg.sunshineBridgeEnabled })}><i></i></button>
      </div>
      <div class="nxm-set-row">
        <div class="nxm-set-txt"><b>Aceptar mandos de Moonlight</b></div>
        <button type="button" class="nxm-sw" class:on={cfg.useMoonlight} aria-label="Mandos de Moonlight" onclick={() => patchCfg({ useMoonlight: !cfg.useMoonlight })}><i></i></button>
      </div>
      <div class="nxm-set-row">
        <div class="nxm-set-txt"><b>Modo Moonlight avanzado</b><small>Paso extendido de sensores</small></div>
        <button type="button" class="nxm-sw" class:on={cfg.useAdvancedMoonlight} aria-label="Moonlight avanzado" onclick={() => patchCfg({ useAdvancedMoonlight: !cfg.useAdvancedMoonlight })}><i></i></button>
      </div>
    </div>

    <details class="nxm-adv">
      <summary>
        <span>Integraciones opcionales (OSC, OpenRGB, Game Bar y vJoy)</span>
        <span class="nxm-sum-sub">{cfg.oscEnabled || cfg.openRgbEnabled || cfg.gameBarCompatibility ? 'Alguna activa' : 'Desactivadas'}</span>
        <span class="nxm-chev">{@html I('chevR')}</span>
      </summary>
      <div class="nxm-adv-body">
        <div class="nxm-set-row">
          <div class="nxm-set-txt"><b>Servidor OSC (puerto {cfg.oscPort})</b><small>VRChat y control remoto</small></div>
          <button type="button" class="nxm-sw" class:on={cfg.oscEnabled} aria-label="Activar OSC" onclick={() => patchCfg({ oscEnabled: !cfg.oscEnabled })}><i></i></button>
        </div>
        <div class="nxm-set-row">
          <div class="nxm-set-txt"><b>Sincronización OpenRGB (puerto {cfg.openRgbPort})</b><small>Copia la luz con otros periféricos</small></div>
          <button type="button" class="nxm-sw" class:on={cfg.openRgbEnabled} aria-label="Activar OpenRGB" onclick={() => patchCfg({ openRgbEnabled: !cfg.openRgbEnabled })}><i></i></button>
        </div>
        <div class="nxm-set-row">
          <div class="nxm-set-txt"><b>Xbox Game Bar (ranura 1)</b><small>{net.gameBarDiagnostics || 'Compatibilidad estándar'}</small></div>
          <div class="nxm-chips">
            <button type="button" class="nxm-btn sm" onclick={() => void triggerGameBarTest()}>Probar</button>
            <button type="button" class="nxm-sw" class:on={cfg.gameBarCompatibility} aria-label="Xbox Game Bar" onclick={() => patchCfg({ gameBarCompatibility: !cfg.gameBarCompatibility })}><i></i></button>
          </div>
        </div>
        <div class="nxm-set-row">
          <div class="nxm-set-txt"><b>vJoy Feeder</b><small>{net.vjoyStatus}</small></div>
          <span class="nxm-tag" class:ok={net.vjoyAvailable}>{net.vjoyAvailable ? 'Disponible' : 'No instalado'}</span>
        </div>
      </div>
    </details>
  {/if}
</div>
