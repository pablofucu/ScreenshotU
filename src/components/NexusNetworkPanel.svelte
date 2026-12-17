<script lang="ts">
  // Servidores de red, emuladores, streaming y extras avanzados (DSU/Cemuhook UDP, DSX UDP mods,
  // Sunshine/Moonlight, OSC, OpenRGB, Xbox Game Bar y vJoy Feeder) — MDM-13.
  import {
    closeNetworkPanel,
    nx,
    refreshNetworkPanel,
    saveNetworkConfig,
    triggerGameBarTest,
  } from '../lib/nexus.svelte';
  import type { NexusNetworkConfig } from '../lib/nexus';

  const TABS: Array<{ id: typeof nx.networkTab; label: string }> = [
    { id: 'dsu', label: 'DSU / Cemuhook (Emuladores)' },
    { id: 'dsx', label: 'DSX UDP (Mods PC)' },
    { id: 'streaming', label: 'Sunshine y Moonlight' },
    { id: 'advanced', label: 'Avanzado (OSC · OpenRGB · Game Bar)' },
  ];

  let showAdvancedExtras = $state(false);

  const net = $derived(nx.network);
  const cfg = $derived(net?.config);

  function patchCfg(patch: Partial<NexusNetworkConfig>) {
    if (!cfg) return;
    void saveNetworkConfig({ ...cfg, ...patch });
  }
</script>

<div class="nxnet-back" role="dialog" aria-modal="true" aria-label="Servidores de red, emuladores y streaming">
  <div class="nxnet-card glass">
    <header class="nxnet-head">
      <div>
        <h2>Servidores de red, emuladores y streaming</h2>
        <p>
          DSU / Cemuhook UDP (26760) · DSX UDP mods (6969) · Puente Sunshine / Moonlight · Integraciones avanzadas
        </p>
      </div>
      <div class="nxnet-bar-a">
        <button type="button" class="nxnet-btn sm" onclick={() => void refreshNetworkPanel()}>Actualizar (Y)</button>
        <button type="button" class="nxnet-btn" onclick={closeNetworkPanel}>Cerrar (B)</button>
      </div>
    </header>

    <div class="nxnet-tabs" role="tablist">
      {#each TABS as t (t.id)}
        <button
          type="button"
          role="tab"
          class="nxnet-tab"
          class:on={nx.networkTab === t.id}
          aria-selected={nx.networkTab === t.id}
          onclick={() => (nx.networkTab = t.id)}
        >
          {t.label}
        </button>
      {/each}
    </div>

    <div class="nxnet-body">
      {#if !net || !cfg}
        <div class="nxnet-panel"><p class="nxnet-muted">Cargando estado de los servidores de red…</p></div>
      {:else if nx.networkTab === 'dsu'}
        <div class="nxnet-2col">
          <div class="nxnet-panel">
            <div class="nxnet-row">
              <strong>Servidor DSU / Cemuhook UDP</strong>
              <span class="nxnet-pill" class:ok={net.dsuRunning}>
                {net.dsuRunning ? `Activo (${cfg.dsuListenAddress}:${cfg.dsuPort})` : 'Detenido'}
              </span>
            </div>
            <p class="nxnet-muted">
              Envía giroscopio y acelerómetro del DualSense, DS4 o Switch a emuladores (Cemu, Dolphin, Ryujinx, Eden, Citra, Yuzu) con mínima latencia.
            </p>
            <label class="nxnet-check">
              <input
                type="checkbox"
                checked={cfg.dsuEnabled}
                onchange={(e) => patchCfg({ dsuEnabled: (e.target as HTMLInputElement).checked })}
              />
              Activar servidor UDP DSU / Cemuhook
            </label>
            <div class="nxnet-grid2">
              <label class="nxnet-field">
                <span>Dirección de escucha</span>
                <input
                  type="text"
                  class="nxnet-in"
                  value={cfg.dsuListenAddress}
                  onchange={(e) => patchCfg({ dsuListenAddress: (e.target as HTMLInputElement).value.trim() || '127.0.0.1' })}
                />
              </label>
              <label class="nxnet-field">
                <span>Puerto UDP</span>
                <input
                  type="number"
                  min="1"
                  max="65535"
                  class="nxnet-in"
                  value={cfg.dsuPort}
                  onchange={(e) => patchCfg({ dsuPort: Math.max(1, Math.min(65535, Number((e.target as HTMLInputElement).value) || 26760)) })}
                />
              </label>
            </div>
          </div>

          <div class="nxnet-panel">
            <strong>Suavizado de movimiento (OneEuroFilter)</strong>
            <p class="nxnet-muted">
              Reduce el temblor fino del pulso al apuntar con giroscopio en emuladores sin añadir retardo perceptible en giros rápidos.
            </p>
            <label class="nxnet-check">
              <input
                type="checkbox"
                checked={cfg.dsuSmoothingEnabled}
                onchange={(e) => patchCfg({ dsuSmoothingEnabled: (e.target as HTMLInputElement).checked })}
              />
              Activar filtro OneEuro en DSU
            </label>
            <label class="nxnet-slider">
              <span>Corte mínimo (MinCutoff): <b>{cfg.dsuSmoothingMinCutoff.toFixed(2)}</b></span>
              <input
                type="range"
                min="0.05"
                max="5"
                step="0.05"
                value={cfg.dsuSmoothingMinCutoff}
                onchange={(e) => patchCfg({ dsuSmoothingMinCutoff: Number((e.target as HTMLInputElement).value) })}
              />
            </label>
            <label class="nxnet-slider">
              <span>Respuesta rápida (Beta): <b>{cfg.dsuSmoothingBeta.toFixed(2)}</b></span>
              <input
                type="range"
                min="0"
                max="2"
                step="0.05"
                value={cfg.dsuSmoothingBeta}
                onchange={(e) => patchCfg({ dsuSmoothingBeta: Number((e.target as HTMLInputElement).value) })}
              />
            </label>
          </div>
        </div>
      {:else if nx.networkTab === 'dsx'}
        <div class="nxnet-2col">
          <div class="nxnet-panel">
            <div class="nxnet-row">
              <strong>Servidor DSX UDP (Mods de gatillos y luz)</strong>
              <span class="nxnet-pill" class:ok={net.dsxRunning}>
                {net.dsxRunning ? `Escuchando (${cfg.dsxListenAddress}:${cfg.dsxPort})` : 'Detenido'}
              </span>
            </div>
            <p class="nxnet-muted">
              Compatible con el protocolo local DSX v2/v3 para mods de gatillos adaptativos y barra de luz en juegos de PC (solo loopback 127.0.0.1 o ::1 por seguridad).
            </p>
            <label class="nxnet-check">
              <input
                type="checkbox"
                checked={cfg.dsxEnabled}
                onchange={(e) => patchCfg({ dsxEnabled: (e.target as HTMLInputElement).checked })}
              />
              Activar servidor DSX UDP para mods locales
            </label>
            <div class="nxnet-grid2">
              <label class="nxnet-field">
                <span>Dirección local (loopback)</span>
                <input
                  type="text"
                  class="nxnet-in"
                  value={cfg.dsxListenAddress}
                  onchange={(e) => patchCfg({ dsxListenAddress: (e.target as HTMLInputElement).value.trim() || '127.0.0.1' })}
                />
              </label>
              <label class="nxnet-field">
                <span>Puerto UDP DSX</span>
                <input
                  type="number"
                  min="1"
                  max="65535"
                  class="nxnet-in"
                  value={cfg.dsxPort}
                  onchange={(e) => patchCfg({ dsxPort: Math.max(1, Math.min(65535, Number((e.target as HTMLInputElement).value) || 6969)) })}
                />
              </label>
            </div>
            {#if net.dsxError}
              <div class="nxnet-warn">Error DSX: {net.dsxError}</div>
            {/if}
          </div>

          <div class="nxnet-panel">
            <strong>Cómo usarlo con juegos PC</strong>
            <p class="nxnet-muted">
              1. En <b>Ajustes del juego › Jugar › Mando</b>, selecciona el modo <b>PlayStation / Mods DSX</b> o mantén el modo Inmersivo con el servidor DSX activo.
            </p>
            <p class="nxnet-muted">
              2. Los mods que envían paquetes UDP al puerto <b>{cfg.dsxPort}</b> controlarán directamente la resistencia de L2/R2, la barra LED y el indicador del botón Mute.
            </p>
          </div>
        </div>
      {:else if nx.networkTab === 'streaming'}
        <div class="nxnet-2col">
          <div class="nxnet-panel">
            <div class="nxnet-row">
              <strong>Puente Sunshine / Apollo y Moonlight</strong>
              <span class="nxnet-pill" class:ok={cfg.sunshineBridgeEnabled}>
                {cfg.sunshineBridgeEnabled ? `${net.sunshineActiveDevices} mando(s) en stream` : 'Apagado'}
              </span>
            </div>
            <p class="nxnet-muted">
              Integra los mandos que llegan desde tu tablet (Artemis/Moonlight) o segundo PC en red local / Tailscale directamente en el motor Nexus con perfiles, giroscopio y háptica.
            </p>
            <label class="nxnet-check">
              <input
                type="checkbox"
                checked={cfg.sunshineBridgeEnabled}
                onchange={(e) => patchCfg({ sunshineBridgeEnabled: (e.target as HTMLInputElement).checked })}
              />
              Activar puente de mandos Sunshine / Apollo
            </label>
            <label class="nxnet-check">
              <input
                type="checkbox"
                checked={cfg.useMoonlight}
                onchange={(e) => patchCfg({ useMoonlight: (e.target as HTMLInputElement).checked })}
              />
              Aceptar mandos virtuales de sesión Moonlight
            </label>
            <label class="nxnet-check">
              <input
                type="checkbox"
                checked={cfg.useAdvancedMoonlight}
                onchange={(e) => patchCfg({ useAdvancedMoonlight: (e.target as HTMLInputElement).checked })}
              />
              Modo Moonlight avanzado (paso extendido de sensores)
            </label>
          </div>

          <div class="nxnet-panel">
            <strong>Convivencia con Apollo y Multi-PC</strong>
            <p class="nxnet-muted">
              Cuando juegas desde la POCO Pad o un PC cliente, el puente Sunshine evita duplicar mandos virtuales y aplica el perfil del juego automáticamente.
            </p>
            <p class="nxnet-muted">
              Estado del motor: <b>{net.engineRunning ? 'En marcha' : 'Detenido'}</b>. Si el motor está parado, los cambios se guardan y se activarán al iniciar.
            </p>
          </div>
        </div>
      {:else}
        <div class="nxnet-panel">
          <div class="nxnet-row">
            <div>
              <strong>Integraciones opcionales (OSC, OpenRGB, Xbox Game Bar y vJoy)</strong>
              <p class="nxnet-muted">
                Opciones para usos especializados; mantenlas desactivadas si no las necesitas.
              </p>
            </div>
            <button
              type="button"
              class="nxnet-btn sm"
              onclick={() => (showAdvancedExtras = !showAdvancedExtras)}
            >
              {showAdvancedExtras ? 'Ocultar extras' : 'Mostrar extras avanzados'}
            </button>
          </div>

          {#if showAdvancedExtras}
            <div class="nxnet-2col nxnet-mt">
              <div class="nxnet-subbox">
                <div class="nxnet-row">
                  <strong>Servidor OSC (VRChat / control remoto)</strong>
                  <span class="nxnet-pill" class:ok={net.oscRunning}>{net.oscRunning ? 'Activo' : 'Detenido'}</span>
                </div>
                <label class="nxnet-check">
                  <input
                    type="checkbox"
                    checked={cfg.oscEnabled}
                    onchange={(e) => patchCfg({ oscEnabled: (e.target as HTMLInputElement).checked })}
                  />
                  Activar servidor OSC
                </label>
                <label class="nxnet-field">
                  <span>Puerto OSC</span>
                  <input
                    type="number"
                    min="1"
                    max="65535"
                    class="nxnet-in"
                    value={cfg.oscPort}
                    onchange={(e) => patchCfg({ oscPort: Math.max(1, Math.min(65535, Number((e.target as HTMLInputElement).value) || 9000)) })}
                  />
                </label>
              </div>

              <div class="nxnet-subbox">
                <div class="nxnet-row">
                  <strong>Servidor OpenRGB (sincronización LED externa)</strong>
                  <span class="nxnet-pill" class:ok={net.openRgbRunning}>{net.openRgbRunning ? 'Activo' : 'Detenido'}</span>
                </div>
                <label class="nxnet-check">
                  <input
                    type="checkbox"
                    checked={cfg.openRgbEnabled}
                    onchange={(e) => patchCfg({ openRgbEnabled: (e.target as HTMLInputElement).checked })}
                  />
                  Sincronizar barra de luz con OpenRGB
                </label>
                <label class="nxnet-field">
                  <span>Puerto OpenRGB</span>
                  <input
                    type="number"
                    min="1"
                    max="65535"
                    class="nxnet-in"
                    value={cfg.openRgbPort}
                    onchange={(e) => patchCfg({ openRgbPort: Math.max(1, Math.min(65535, Number((e.target as HTMLInputElement).value) || 6743)) })}
                  />
                </label>
              </div>

              <div class="nxnet-subbox">
                <div class="nxnet-row">
                  <strong>Xbox Game Bar</strong>
                  <button type="button" class="nxnet-btn xs" onclick={() => void triggerGameBarTest()}>Abrir Game Bar</button>
                </div>
                <label class="nxnet-check">
                  <input
                    type="checkbox"
                    checked={cfg.gameBarCompatibility}
                    onchange={(e) => patchCfg({ gameBarCompatibility: (e.target as HTMLInputElement).checked })}
                  />
                  Compatibilidad de mando con Xbox Game Bar (ranura 1)
                </label>
                {#if net.gameBarDiagnostics}
                  <small class="nxnet-muted">{net.gameBarDiagnostics}</small>
                {/if}
              </div>

              <div class="nxnet-subbox">
                <div class="nxnet-row">
                  <strong>vJoy Feeder (ejes virtuales extra)</strong>
                  <span class="nxnet-pill" class:ok={net.vjoyAvailable}>
                    {net.vjoyAvailable ? 'Disponible' : 'No instalado'}
                  </span>
                </div>
                <small class="nxnet-muted">{net.vjoyStatus}</small>
              </div>
            </div>
          {/if}
        </div>
      {/if}
    </div>
  </div>
</div>

<style>
  .nxnet-back { position: fixed; inset: 0; z-index: 95; display: flex; align-items: center; justify-content: center; background: color-mix(in srgb, var(--bg) 68%, transparent); padding: 20px; }
  .nxnet-card { width: min(1160px, 100%); max-height: 90vh; display: flex; flex-direction: column; gap: 12px; padding: 18px 20px; border-radius: 20px; border: 1px solid var(--bdr); overflow: hidden; }
  .nxnet-head { display: flex; justify-content: space-between; align-items: flex-start; gap: 12px; }
  .nxnet-head h2 { margin: 0; font-size: 20px; color: var(--ink); }
  .nxnet-head p { margin: 3px 0 0; font-size: 12px; color: var(--ink-3); }
  .nxnet-tabs { display: flex; flex-wrap: wrap; gap: 6px; }
  .nxnet-tab { padding: 7px 12px; border-radius: 10px; border: 1px solid var(--bdr); background: transparent; color: var(--ink-2); font-size: 12px; font-weight: 600; cursor: pointer; }
  .nxnet-tab.on { background: color-mix(in srgb, var(--v1) 20%, transparent); border-color: var(--v1); color: var(--ink); }
  .nxnet-body { overflow: auto; display: flex; flex-direction: column; gap: 12px; padding-right: 4px; }
  .nxnet-2col { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; }
  .nxnet-grid2 { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 10px; }
  .nxnet-panel { padding: 14px; border-radius: 14px; border: 1px solid var(--bdr); background: color-mix(in srgb, var(--bg) 55%, transparent); display: flex; flex-direction: column; gap: 10px; }
  .nxnet-subbox { padding: 12px; border-radius: 12px; border: 1px solid var(--bdr); background: color-mix(in srgb, var(--bg) 42%, transparent); display: flex; flex-direction: column; gap: 8px; }
  .nxnet-row { display: flex; justify-content: space-between; align-items: center; gap: 10px; }
  .nxnet-bar-a { display: flex; gap: 8px; align-items: center; }
  .nxnet-btn { padding: 7px 14px; border-radius: 10px; border: 1px solid var(--bdr); background: color-mix(in srgb, var(--bg) 70%, transparent); color: var(--ink); font-size: 12px; font-weight: 600; cursor: pointer; }
  .nxnet-btn.sm { padding: 6px 11px; }
  .nxnet-btn.xs { padding: 4px 9px; font-size: 11px; }
  .nxnet-pill { padding: 3px 9px; border-radius: 999px; font-size: 11px; font-weight: 600; border: 1px solid var(--bdr); color: var(--ink-3); }
  .nxnet-pill.ok { border-color: var(--v1); color: var(--ink); background: color-mix(in srgb, var(--v1) 18%, transparent); }
  .nxnet-check { display: flex; align-items: center; gap: 8px; font-size: 13px; color: var(--ink); cursor: pointer; }
  .nxnet-field { display: flex; flex-direction: column; gap: 4px; font-size: 12px; color: var(--ink-2); }
  .nxnet-in { padding: 6px 10px; border-radius: 8px; border: 1px solid var(--bdr); background: color-mix(in srgb, var(--bg) 80%, transparent); color: var(--ink); font-size: 13px; }
  .nxnet-slider { display: flex; flex-direction: column; gap: 4px; font-size: 12px; color: var(--ink-2); }
  .nxnet-muted { margin: 0; font-size: 12px; color: var(--ink-3); line-height: 1.45; }
  .nxnet-warn { padding: 8px 10px; border-radius: 10px; border: 1px solid var(--err, #e05d5d); color: var(--ink); font-size: 12px; }
  .nxnet-mt { margin-top: 6px; }
</style>
