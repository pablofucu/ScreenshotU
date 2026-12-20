<script lang="ts">
  // Luz y LEDs del mando (Mesa unificada P-39 #1).
  import { ic, SET_ICON } from '../lib/icons';
  import {
    LIGHTBAR_FLASH_PRESETS,
    LIGHTBAR_MACRO_PRESETS,
    LIGHTBAR_MAIN_MODES,
    LIGHTBAR_MODE_DESC,
    LIGHTBAR_MODE_LABEL,
    LIGHTBAR_SWATCHES,
    applyLightbarColor,
    applyLightbarMacro,
    fireLightbarFlashPreset,
    lightbarSupportsSpeed,
    nx,
    resetNexusLightbar,
    setLightbarHarmonySpread,
    setLightbarMuteLedMode,
    setLightbarPlayerLedMode,
    setNexusLightbarMode,
    toggleLightbarFlashFilter,
    toggleLightbarMacroSmooth,
    updateNexusLightbar,
  } from '../lib/nexus.svelte';
  import type {
    NexusHarmonySpread,
    NexusLightbarFlashFilter,
    NexusLightbarMode,
    NexusMuteLedMode,
    NexusPlayerLedMode,
  } from '../lib/nexus';

  let { embedded: _embedded = false }: { embedded?: boolean } = $props();

  const I = (k: string) => ic(SET_ICON[k] ?? SET_ICON.spark);

  const cfg = $derived(nx.lightbar);
  const mode = $derived((cfg?.mode ?? 'harmony') as NexusLightbarMode);
  const brightness = $derived(Math.round(cfg?.brightness ?? 100));
  const speed = $derived(cfg?.speed ?? 1.0);
  const spread = $derived((cfg?.harmonySpread ?? 'balanced') as NexusHarmonySpread);
  const macroSmooth = $derived(cfg?.macroSmooth !== false);
  const playerLedMode = $derived((cfg?.playerLedMode ?? 'profile') as NexusPlayerLedMode);
  const muteLedMode = $derived((cfg?.muteLedMode ?? 'visor') as NexusMuteLedMode);
  const visorWindowOpen = $derived(cfg?.visorWindowOpen !== false);
  const flashFilter = $derived<NexusLightbarFlashFilter>({
    captures: true,
    achievements: true,
    battery: true,
    system: true,
    recording: true,
    allowOverPassthru: true,
    ...(cfg?.flashes ?? {}),
  });

  const showSpeed = $derived(lightbarSupportsSpeed(mode));
  const showSpread = $derived(mode === 'harmony');
  const isPassthru = $derived(mode === 'passthru');
  const rgbCss = $derived(`rgb(${cfg?.r ?? 0}, ${cfg?.g ?? 160}, ${cfg?.b ?? 216})`);
  const activeCol = $derived(nx.lightbarFlashingHex || rgbCss);
  const activeMuteLit = $derived(muteLedMode === 'visor' && visorWindowOpen);
  const activePlayerLed = $derived(playerLedMode !== 'off');

  const flashToggleItems: { key: keyof NexusLightbarFlashFilter; label: string; sub: string }[] = [
    { key: 'battery', label: 'Batería baja, cargando y 100%', sub: 'Aviso breve al cambiar de estado de carga' },
    { key: 'captures', label: 'Capturas', sub: 'Destello celeste al guardar una captura' },
    { key: 'achievements', label: 'Logros', sub: 'Color según la rareza del logro' },
    { key: 'system', label: 'Sistema', sub: 'Conexión, cambio de perfil e inicio de juego' },
    { key: 'allowOverPassthru', label: 'Mostrar avisos sobre modo Nativo', sub: 'Permite ver alertas aunque el juego controle la luz' },
  ];

  function fmtSpeed(v: number): string {
    return `${v.toFixed(v % 1 === 0 ? 0 : (v * 4) % 2 === 0 ? 1 : 2).replace('.', ',')}×`;
  }

  function modeBarStyle(m: NexusLightbarMode): string {
    if (m === 'rainbow') return 'background:var(--arco)';
    if (m === 'harmony') return `background:linear-gradient(90deg,${rgbCss},var(--arc-anil),var(--arc-violeta))`;
    if (m === 'auto') return `background:linear-gradient(90deg,${rgbCss},var(--arc-azul))`;
    if (m === 'reactive') return 'background:linear-gradient(90deg,var(--arc-amarillo),var(--arc-naranja),var(--arc-rojo))';
    if (m === 'macro') return 'background:linear-gradient(90deg,var(--arc-azul),var(--arc-verde),var(--arc-anil))';
    return 'background:repeating-linear-gradient(90deg,var(--ink-3) 0 8px,transparent 8px 16px)';
  }
</script>

<div class="nxm-view">
  <header class="nxm-head">
    <div>
      <h2>Luz y LEDs</h2>
      <p>Barra RGB, 5 LEDs inferiores del DualSense y destellos de eventos.</p>
    </div>
    <div class="nxm-chips">
      <button type="button" class="nxm-btn" onclick={() => void resetNexusLightbar()}>Por defecto</button>
      <button type="button" class="b-main nxl-cta" onclick={() => void fireLightbarFlashPreset(0)}>Probar destello</button>
    </div>
  </header>

  <!-- DualSense vivo -->
  <div class="nxm-card nxl-stage">
    <div class="nxl-pad" aria-hidden="true">
      <svg viewBox="0 0 220 110">
        <path
          d="M52 20 C34 20 18 42 18 70 C18 96 34 104 48 100 L72 80 L148 80 L172 100 C186 104 202 96 202 70 C202 42 186 20 168 20 Z"
          fill="var(--face)"
          stroke="var(--line-2)"
          stroke-width="2.5"
        />
        <rect x="66" y="24" width="88" height="36" rx="8" fill="color-mix(in srgb,var(--ink) 12%,var(--tint-base))" stroke="var(--line-2)" />
        <rect x="58" y="24" width="6" height="36" rx="3" fill={isPassthru ? 'var(--ink-3)' : activeCol} opacity={isPassthru ? 0.35 : Math.max(0.25, brightness / 100)} />
        <rect x="156" y="24" width="6" height="36" rx="3" fill={isPassthru ? 'var(--ink-3)' : activeCol} opacity={isPassthru ? 0.35 : Math.max(0.25, brightness / 100)} />
        <circle cx="96" cy="54" r="2.2" fill="var(--line-2)" />
        <circle cx="103" cy="54" r="2.2" fill="var(--line-2)" />
        <circle cx="110" cy="54" r="2.5" fill={activePlayerLed ? 'var(--v1)' : 'var(--line-2)'} />
        <circle cx="117" cy="54" r="2.2" fill="var(--line-2)" />
        <circle cx="124" cy="54" r="2.2" fill="var(--line-2)" />
        <rect x="103" y="68" width="14" height="3.5" rx="2" fill={activeMuteLit ? 'var(--arc-naranja)' : 'var(--line-2)'} />
      </svg>
    </div>

    <div class="nxl-stage-body">
      <div class="nxm-row">
        <div>
          <span class="nxm-tag acc">Vista en vivo</span>
          <h3>{LIGHTBAR_MODE_LABEL[mode] ?? mode}</h3>
          <p class="nxm-muted">{LIGHTBAR_MODE_DESC[mode] ?? ''}</p>
        </div>
        <b class="nxl-pct">{isPassthru ? 'Auto' : `${brightness}%`}</b>
      </div>

      {#if !isPassthru}
        <div class="nxm-g2">
          <label class="nxm-field">
            <span class="nxm-field-lbl"><span>Brillo</span><b>{brightness}%</b></span>
            <input
              type="range"
              class="nxm-slider"
              min="10"
              max="100"
              step="5"
              value={brightness}
              oninput={(e) => void updateNexusLightbar({ brightness: Number((e.target as HTMLInputElement).value) })}
            />
          </label>
          {#if showSpeed}
            <label class="nxm-field">
              <span class="nxm-field-lbl"><span>Velocidad</span><b>{fmtSpeed(speed)}</b></span>
              <input
                type="range"
                class="nxm-slider"
                min="0.25"
                max="2.5"
                step="0.25"
                value={speed}
                oninput={(e) => void updateNexusLightbar({ speed: Number((e.target as HTMLInputElement).value) })}
              />
            </label>
          {:else if showSpread}
            <div class="nxm-field">
              <span class="nxm-field-lbl"><span>Amplitud</span></span>
              <div class="nxm-chips">
                {#each [['subtle', 'Sutil'], ['balanced', 'Equilibrada'], ['wide', 'Amplia']] as [id, lbl]}
                  <button type="button" class="chip" class:on={spread === id} onclick={() => setLightbarHarmonySpread(id as NexusHarmonySpread)}>
                    {lbl}
                  </button>
                {/each}
              </div>
            </div>
          {/if}
        </div>
      {/if}
    </div>
  </div>

  <!-- 6 modos principales -->
  <div class="nxm-g3">
    {#each LIGHTBAR_MAIN_MODES as m (m)}
      {@const active = mode === m}
      <button type="button" class="nxm-mode-card" class:on={active} onclick={() => void setNexusLightbarMode(m)}>
        <span class="nxl-bar" style={modeBarStyle(m)} aria-hidden="true"></span>
        <div class="nxm-row">
          <b>{LIGHTBAR_MODE_LABEL[m]}</b>
          {#if active}<span class="nxm-tag acc">Activo</span>{/if}
        </div>
        <small>{LIGHTBAR_MODE_DESC[m]}</small>
      </button>
    {/each}
  </div>

  <div class="nxm-g2">
    <div class="nxm-card">
      <div class="nxm-card-title">
        <h3>Color rápido y secuencias</h3>
        <button type="button" class="nxm-btn sm" class:on={macroSmooth} onclick={toggleLightbarMacroSmooth}>
          Fluida: {macroSmooth ? 'Sí' : 'No'}
        </button>
      </div>
      <div class="nxm-chips">
        {#each LIGHTBAR_SWATCHES as sw, i (sw.id)}
          <button
            type="button"
            class="nxl-swatch"
            class:on={nx.lightbarColorIdx === i && (mode === 'solid' || mode === 'breathing')}
            style="--sw:{sw.hex}"
            title={sw.label}
            aria-label={sw.label}
            onclick={() => applyLightbarColor(i)}
          ></button>
        {/each}
      </div>
      <div class="nxm-chips">
        <button type="button" class="chip" class:on={mode === 'solid'} onclick={() => void setNexusLightbarMode('solid')}>Fijo</button>
        <button type="button" class="chip" class:on={mode === 'breathing'} onclick={() => void setNexusLightbarMode('breathing')}>Respiración</button>
        {#each LIGHTBAR_MACRO_PRESETS as mp, i (mp.id)}
          <button type="button" class="chip" class:on={mode === 'macro' && nx.lightbarMacroIdx === i} onclick={() => applyLightbarMacro(i)}>
            {mp.label}
          </button>
        {/each}
      </div>
    </div>

    <div class="nxm-card">
      <h3>Botón Mute y 5 LEDs inferiores</h3>
      <label class="nxm-field">
        <span class="nxm-field-lbl"><span>Botón y LED de Mute</span></span>
        <select class="nxm-select" value={muteLedMode} onchange={(e) => setLightbarMuteLedMode((e.target as HTMLSelectElement).value as NexusMuteLedMode)}>
          <option value="visor">Control de Visor (LED encendido al abrir)</option>
          <option value="native">Nativo (micrófono)</option>
          <option value="always_off">LED siempre apagado</option>
        </select>
      </label>
      <label class="nxm-field">
        <span class="nxm-field-lbl"><span>5 LEDs bajo el touchpad</span></span>
        <select class="nxm-select" value={playerLedMode} onchange={(e) => setLightbarPlayerLedMode((e.target as HTMLSelectElement).value as NexusPlayerLedMode)}>
          <option value="profile">Indicar perfil rápido (1–4)</option>
          <option value="slot">Clásico (Jugador 1)</option>
          <option value="off">Apagados</option>
        </select>
      </label>
    </div>
  </div>

  <details class="nxm-adv">
    <summary>
      <span>Destellos de eventos</span>
      <span class="nxm-sum-sub">Batería, capturas, logros y pruebas</span>
      <span class="nxm-chev">{@html I('chevR')}</span>
    </summary>
    <div class="nxm-adv-body">
      {#each flashToggleItems as item (item.key)}
        {@const on = flashFilter[item.key]}
        <div class="nxm-set-row">
          <div class="nxm-set-txt">
            <b>{item.label}</b>
            <small>{item.sub}</small>
          </div>
          <button type="button" class="nxm-sw" class:on aria-label={item.label} onclick={() => toggleLightbarFlashFilter(item.key)}>
            <i></i>
          </button>
        </div>
      {/each}
      <div class="nxm-chips nxl-flash-row">
        {#each LIGHTBAR_FLASH_PRESETS as fl, i (fl.kind)}
          <button type="button" class="nxm-btn sm" onclick={() => void fireLightbarFlashPreset(i)}>
            <span class="nxl-dot" style="background:{fl.hex}" aria-hidden="true"></span>
            {fl.label}
          </button>
        {/each}
      </div>
    </div>
  </details>
</div>

<style>
  .nxl-cta { height: 40px; font-size: var(--t-m); }
  .nxl-stage {
    flex-direction: row;
    align-items: center;
    gap: var(--s-5);
    background: linear-gradient(135deg, color-mix(in srgb, var(--v1) 8%, var(--glass-in)), var(--glass-in));
  }
  .nxl-pad { width: 184px; height: 96px; flex: none; display: grid; place-items: center; }
  .nxl-pad svg { width: 184px; height: 96px; }
  .nxl-stage-body { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: var(--s-3); }
  .nxl-stage-body h3 { margin: var(--s-1) 0 2px; font: 800 var(--t-xl)/1.15 var(--round); color: var(--ink); }
  .nxl-pct { font: 800 var(--t-2xl)/1 var(--round); color: var(--ink); }
  .nxl-bar { height: 8px; border-radius: var(--r-pill); width: 100%; }
  .nxl-swatch {
    width: 32px; height: 32px; border-radius: 50%; border: 0; cursor: pointer;
    background: var(--sw);
    box-shadow: inset 0 1px 0 color-mix(in srgb, white 55%, transparent), 0 0 0 1px var(--line-2);
    transition: transform var(--d-2) var(--e-bounce);
  }
  .nxl-swatch:hover { transform: scale(1.12); }
  .nxl-swatch.on { transform: scale(1.14); box-shadow: 0 0 0 3px var(--face-hi), 0 0 0 5px var(--f1); }
  .nxl-flash-row { padding-top: var(--s-2); border-top: 1px solid var(--line); }
  .nxl-dot { width: 10px; height: 10px; border-radius: 50%; flex: none; }
</style>
