<script lang="ts">
  // Panel de iluminación LED y accesos del mando (Riel lateral Wii U + tarjetas estilo Plaza).
  // Sigue docs/guia-diseno.md: solo tokens de tokens.css, sin hex a mano ni emojis, mando primero.
  import Hints from './Hints.svelte';
  import { ic, SET_ICON } from '../lib/icons';
  import {
    LIGHTBAR_FLASH_PRESETS,
    LIGHTBAR_MACRO_PRESETS,
    LIGHTBAR_MAIN_MODES,
    LIGHTBAR_MODE_DESC,
    LIGHTBAR_MODE_LABEL,
    LIGHTBAR_SPEED_STEPS,
    LIGHTBAR_SWATCHES,
    applyLightbarColor,
    applyLightbarMacro,
    closeLightbarPanel,
    fireLightbarFlashPreset,
    lightbarSupportsSpeed,
    nx,
    resetNexusLightbar,
    setLightbarHarmonySpread,
    setLightbarMuteLedMode,
    setLightbarPlayerLedMode,
    setLightbarTab,
    setNexusLightbarMode,
    stepLightbarBrightness,
    stepLightbarSpeed,
    toggleLightbarFlashFilter,
    toggleLightbarMacroSmooth,
    updateNexusLightbar,
    type LightbarSectionTab,
  } from '../lib/nexus.svelte';
  import type {
    NexusHarmonySpread,
    NexusLightbarFlashFilter,
    NexusLightbarMode,
    NexusMuteLedMode,
    NexusPlayerLedMode,
  } from '../lib/nexus';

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
    allowOverPassthru: true,
    ...(cfg?.flashes ?? {}),
  });

  const engineOn = $derived(nx.engine?.engineRunning === true);
  const firstCtrl = $derived(nx.controllers[0] ?? null);
  const showSpeed = $derived(lightbarSupportsSpeed(mode));
  const showSpread = $derived(mode === 'harmony');
  const isPassthru = $derived(mode === 'passthru');

  const rgbCss = $derived(`rgb(${cfg?.r ?? 0}, ${cfg?.g ?? 160}, ${cfg?.b ?? 216})`);
  const previewStyle = $derived.by(() => {
    const dur = Math.max(0.5, 3.2 / Math.max(0.25, speed));
    const op = isPassthru ? 0.45 : Math.max(0.24, brightness / 100);
    const activeCol = nx.lightbarFlashingHex || rgbCss;
    return `--lb-col:${activeCol};--lb-dur:${dur.toFixed(2)}s;--lb-op:${op.toFixed(2)}`;
  });

  const isRainbowAnim = $derived(
    !nx.lightbarFlashingHex && (mode === 'rainbow' || (mode === 'auto' && (cfg?.context ?? 'home') === 'home')),
  );
  const isHarmonyAnim = $derived(!nx.lightbarFlashingHex && mode === 'harmony');
  const isBreathingAnim = $derived(!nx.lightbarFlashingHex && mode === 'breathing');
  const isFlashAnim = $derived(!!nx.lightbarFlashingHex);

  const brightnessSteps = [10, 20, 30, 40, 50, 60, 70, 80, 90, 100];

  const railItems: { id: LightbarSectionTab; label: string; sub: string; icon: string; tone: string }[] = [
    { id: 'modes', label: 'Modos', sub: 'Líneas y brillo', icon: 'spark', tone: 'blue' },
    { id: 'custom', label: 'Color y Macros', sub: 'Fijo y secuencias', icon: 'palette', tone: 'violet' },
    { id: 'dualsense', label: 'DualSense', sub: 'Mute y perfiles', icon: 'pad', tone: 'green' },
    { id: 'flashes', label: 'Destellos', sub: 'Batería y avisos', icon: 'bolt', tone: 'amber' },
  ];

  const profilePatterns = [
    { id: 0, label: 'Perfil 1', mask: 0x04 },
    { id: 1, label: 'Perfil 2', mask: 0x0a },
    { id: 2, label: 'Perfil 3', mask: 0x15 },
    { id: 3, label: 'Perfil 4', mask: 0x1b },
  ];

  const muteOptions: { id: NexusMuteLedMode; label: string; desc: string }[] = [
    {
      id: 'visor',
      label: 'Control de Visor',
      desc: 'Pulsación corta: abre o minimiza Visor (LED encendido si está abierto). Mantener pulsado: apaga el mando.',
    },
    {
      id: 'native',
      label: 'Nativo (micrófono)',
      desc: 'Comportamiento estándar del botón y LED de silencio de DualSense.',
    },
    {
      id: 'always_off',
      label: 'LED siempre apagado',
      desc: 'Mantiene apagado el punto naranja para evitar reflejos.',
    },
  ];

  const playerLedOptions: { id: NexusPlayerLedMode; label: string; desc: string }[] = [
    {
      id: 'profile',
      label: 'Perfil rápido (touchpad)',
      desc: 'Desliza en el touchpad para cambiar de perfil; los LEDs de abajo indican el perfil activo.',
    },
    {
      id: 'slot',
      label: 'Clásico (Jugador 1)',
      desc: 'Muestra el indicador estándar por número de mando.',
    },
    {
      id: 'off',
      label: 'Apagados',
      desc: 'Mantiene apagados los 5 LEDs inferiores.',
    },
  ];

  const flashToggleItems: { key: keyof NexusLightbarFlashFilter; label: string; sub: string }[] = [
    { key: 'battery', label: 'Batería baja, cargando y 100%', sub: 'Avisos de carga en la barra de luz' },
    { key: 'captures', label: 'Capturas', sub: 'Destello celeste al guardar una captura' },
    { key: 'achievements', label: 'Logros', sub: 'Color según la rareza del logro' },
    { key: 'system', label: 'Sistema', sub: 'Conexión, cambio de perfil e inicio de juego' },
    { key: 'allowOverPassthru', label: 'Permitir sobre Nativo', sub: 'Muestra destellos aunque el juego controle la luz' },
  ];

  const activePlayerMask = $derived.by(() => {
    if (playerLedMode === 'off') return 0x00;
    if (playerLedMode === 'slot') return 0x04;
    return 0x04;
  });

  const activeMuteLit = $derived(muteLedMode === 'visor' && visorWindowOpen);

  function fmtSpeed(v: number): string {
    return `${v.toFixed(v % 1 === 0 ? 0 : (v * 4) % 2 === 0 ? 1 : 2).replace('.', ',')}×`;
  }

  function modeLineClass(m: NexusLightbarMode): string {
    if (m === 'harmony') return 'line-harmony anim';
    if (m === 'auto') return 'line-auto';
    if (m === 'reactive') return 'line-reactive anim';
    if (m === 'rainbow') return 'line-rainbow anim';
    if (m === 'macro') return 'line-macro anim';
    return 'line-passthru';
  }

  const hints = $derived.by((): [string, string, string][] => {
    const list: [string, string, string][] = [['LT/RT', 'Sección', 'rt']];
    if (nx.lightbarTab === 'modes') {
      if (nx.lightbarZone === 'brightness' || nx.lightbarZone === 'speed' || nx.lightbarZone === 'spread') {
        list.push(['←/→', 'Ajustar', 'dpad']);
      } else {
        list.push(['A', 'Aplicar', 'a']);
      }
      list.push(['X', 'Probar destello', 'x'], ['Y', 'Por defecto', 'y']);
    } else if (nx.lightbarTab === 'flashes') {
      list.push(['A', 'Probar destello', 'a'], ['Y', 'Por defecto', 'y']);
    } else {
      list.push(['A', 'Aplicar', 'a'], ['Y', 'Por defecto', 'y']);
    }
    list.push(['B', 'Cerrar', 'b']);
    return list;
  });
</script>

<div
  class="scrim nxl-scrim"
  role="presentation"
  onclick={(e) => {
    if (e.target === e.currentTarget) closeLightbarPanel();
  }}
>
  <div class="glass modal nxl-win" role="dialog" aria-modal="true" aria-label="Iluminación y accesos del mando">
    <div class="face nxl-face">
      <!-- Barra superior viva -->
      <header class="nxl-top">
        <div class="nxl-title">
          <div class="nxl-ico">{@html I('spark')}</div>
          <div>
            <h2>Iluminación y accesos del mando</h2>
            <p>
              {firstCtrl
                ? `${firstCtrl.displayName} · ${firstCtrl.connectionType === 'BT' ? 'Bluetooth' : 'USB'}`
                : 'Sin mando conectado'} · {engineOn ? 'Motor activo' : 'Motor detenido'}
            </p>
          </div>
        </div>

        <!-- Mini DualSense vivo: barra RGB + 5 LEDs inferiores + LED Mute -->
        <div class="glass-in nxl-live" style={previewStyle}>
          <div class="nxl-pad" aria-hidden="true">
            <div class="nxl-pad-row">
              <span
                class="nxl-led-bar"
                class:rainbow={isRainbowAnim}
                class:harmony={isHarmonyAnim}
                class:breath={isBreathingAnim}
                class:flash={isFlashAnim}
                class:pass={isPassthru}
              ></span>
              <div class="nxl-touchpad">
                {#each [0, 1, 2, 3, 4] as bit (bit)}
                  <span class="nxl-pled" class:on={(activePlayerMask & (1 << bit)) !== 0}></span>
                {/each}
              </div>
              <span
                class="nxl-led-bar"
                class:rainbow={isRainbowAnim}
                class:harmony={isHarmonyAnim}
                class:breath={isBreathingAnim}
                class:flash={isFlashAnim}
                class:pass={isPassthru}
              ></span>
            </div>
            <span class="nxl-mute-led" class:on={activeMuteLit}></span>
          </div>

          <div class="nxl-live-meta">
            <strong>{LIGHTBAR_MODE_LABEL[mode] ?? mode}</strong>
            <small>{isPassthru ? 'Control del juego' : `Brillo ${brightness}% · ${showSpeed ? fmtSpeed(speed) : 'Fija'}`}</small>
          </div>
        </div>
      </header>

      <!-- Cuerpo: Riel lateral Wii U + Contenido -->
      <div class="nxl-grid">
        <nav class="nxl-rail" aria-label="Secciones de iluminación">
          {#each railItems as item (item.id)}
            {@const active = nx.lightbarTab === item.id}
            <button
              type="button"
              class="nxl-rail-btn"
              class:on={active}
              onclick={() => setLightbarTab(item.id)}
            >
              <span class={`nxl-rail-ico tone-${item.tone}`}>{@html I(item.icon)}</span>
              <span class="nxl-rail-txt">
                <b>{item.label}</b>
                <small>{item.sub}</small>
              </span>
            </button>
          {/each}
        </nav>

        <main class="nxl-main">
          {#if nx.lightbarTab === 'modes'}
            <span class="nxl-sec-lbl">Elige el comportamiento de la barra de luz</span>
            <div class="nxl-mode-grid">
              {#each LIGHTBAR_MAIN_MODES as m, i (m)}
                {@const active = mode === m}
                {@const focused = nx.lightbarZone === 'modes' && nx.lightbarModeIdx === i}
                <button
                  type="button"
                  class="glass-in nxl-mode-card"
                  class:on={active}
                  class:f={focused}
                  style={m === 'auto' || m === 'harmony' || m === 'reactive' ? `--card-col:${rgbCss}` : ''}
                  onmouseenter={() => {
                    nx.lightbarZone = 'modes';
                    nx.lightbarModeIdx = i;
                  }}
                  onclick={() => {
                    nx.lightbarZone = 'modes';
                    nx.lightbarModeIdx = i;
                    void setNexusLightbarMode(m);
                  }}
                >
                  <div class={`nxl-color-line ${modeLineClass(m)}`} aria-hidden="true"></div>
                  <div class="nxl-mode-top">
                    <b>{LIGHTBAR_MODE_LABEL[m]}</b>
                    {#if active}<span class="nxl-active-pill">Activo</span>{/if}
                  </div>
                  <small>{LIGHTBAR_MODE_DESC[m]}</small>
                </button>
              {/each}
            </div>

            {#if !isPassthru}
              <div class="glass-in nxl-box">
                <div
                  class="nxl-ctl-row"
                  class:f={nx.lightbarZone === 'brightness'}
                  onmouseenter={() => (nx.lightbarZone = 'brightness')}
                  role="group"
                  aria-label="Brillo"
                >
                  <b>Brillo · {brightness}%</b>
                  <div class="nxl-stepper">
                    <button
                      type="button"
                      class="nxl-step-btn"
                      onclick={() => stepLightbarBrightness(-10)}
                      aria-label="Bajar brillo"
                    >
                      {@html I('chevL')}
                    </button>
                    <div class="nxl-segs">
                      {#each brightnessSteps as st (st)}
                        <button
                          type="button"
                          class="nxl-seg"
                          class:on={brightness >= st}
                          onclick={() => void updateNexusLightbar({ brightness: st })}
                          aria-label={`Brillo ${st}%`}
                        ></button>
                      {/each}
                    </div>
                    <button
                      type="button"
                      class="nxl-step-btn"
                      onclick={() => stepLightbarBrightness(10)}
                      aria-label="Subir brillo"
                    >
                      {@html I('chevR')}
                    </button>
                  </div>
                </div>

                {#if showSpeed}
                  <div
                    class="nxl-ctl-row"
                    class:f={nx.lightbarZone === 'speed'}
                    onmouseenter={() => (nx.lightbarZone = 'speed')}
                    role="group"
                    aria-label="Velocidad"
                  >
                    <b>Velocidad</b>
                    <div class="nxl-chips">
                      {#each LIGHTBAR_SPEED_STEPS as sp (sp)}
                        <button
                          type="button"
                          class="chip"
                          class:on={Math.abs(speed - sp) < 0.08}
                          onclick={() => void updateNexusLightbar({ speed: sp })}
                        >
                          {fmtSpeed(sp)}
                        </button>
                      {/each}
                    </div>
                  </div>
                {/if}

                {#if showSpread}
                  <div
                    class="nxl-ctl-row"
                    class:f={nx.lightbarZone === 'spread'}
                    onmouseenter={() => (nx.lightbarZone = 'spread')}
                    role="group"
                    aria-label="Amplitud de gama"
                  >
                    <b>Amplitud</b>
                    <div class="nxl-chips">
                      {#each [
                        { id: 'subtle', label: 'Sutil' },
                        { id: 'balanced', label: 'Equilibrada' },
                        { id: 'wide', label: 'Amplia' },
                      ] as sp (sp.id)}
                        <button
                          type="button"
                          class="chip"
                          class:on={spread === sp.id}
                          onclick={() => setLightbarHarmonySpread(sp.id as NexusHarmonySpread)}
                        >
                          {sp.label}
                        </button>
                      {/each}
                    </div>
                  </div>
                {/if}
              </div>
            {:else}
              <div class="glass-in nxl-box">
                <b>Modo nativo del juego activo</b>
                <small class="nxl-muted">
                  El juego controla directamente la barra de luz. Puedes elegir en Destellos si los avisos de Visor se muestran encima.
                </small>
              </div>
            {/if}
          {:else if nx.lightbarTab === 'custom'}
            <div class="glass-in nxl-box" class:f={nx.lightbarZone === 'modes'}>
              <span class="nxl-sec-lbl">Color personalizado (Fijo o Respiración)</span>
              <div class="nxl-swatches">
                {#each LIGHTBAR_SWATCHES as sw, i (sw.id)}
                  <button
                    type="button"
                    class="nxl-swatch"
                    class:on={nx.lightbarColorIdx === i && (mode === 'solid' || mode === 'breathing')}
                    style={`--sw:${sw.hex}`}
                    title={sw.label}
                    aria-label={sw.label}
                    onclick={() => applyLightbarColor(i)}
                  ></button>
                {/each}
              </div>
              <div class="nxl-chips">
                <button
                  type="button"
                  class="chip"
                  class:on={mode === 'solid'}
                  onclick={() => void setNexusLightbarMode('solid')}
                >
                  Color fijo
                </button>
                <button
                  type="button"
                  class="chip"
                  class:on={mode === 'breathing'}
                  onclick={() => void setNexusLightbarMode('breathing')}
                >
                  Respiración suave
                </button>
              </div>
            </div>

            <div class="glass-in nxl-box" class:f={nx.lightbarZone === 'color'}>
              <div class="nxl-box-head">
                <span class="nxl-sec-lbl">Secuencias (Macros)</span>
                <button
                  type="button"
                  class="chip"
                  class:on={macroSmooth}
                  onclick={toggleLightbarMacroSmooth}
                >
                  Transición fluida: {macroSmooth ? 'Sí' : 'No'}
                </button>
              </div>
              <div class="nxl-mode-grid">
                {#each LIGHTBAR_MACRO_PRESETS as mp, i (mp.id)}
                  {@const active = mode === 'macro' && nx.lightbarMacroIdx === i}
                  <button
                    type="button"
                    class="glass-in nxl-mode-card compact"
                    class:on={active}
                    onclick={() => applyLightbarMacro(i)}
                  >
                    <div
                      class="nxl-color-line anim"
                      style={`background:linear-gradient(90deg,${mp.swatches.join(',')},${mp.swatches[0]})`}
                      aria-hidden="true"
                    ></div>
                    <div class="nxl-mode-top">
                      <b>{mp.label}</b>
                      {#if active}<span class="nxl-active-pill">Activo</span>{/if}
                    </div>
                  </button>
                {/each}
              </div>
            </div>
          {:else if nx.lightbarTab === 'dualsense'}
            <div class="glass-in nxl-box" class:f={nx.lightbarZone === 'modes'}>
              <span class="nxl-sec-lbl">Botón y LED naranja de Mute</span>
              <div class="nxl-chips">
                {#each muteOptions as opt (opt.id)}
                  <button
                    type="button"
                    class="chip"
                    class:on={muteLedMode === opt.id}
                    onclick={() => setLightbarMuteLedMode(opt.id)}
                  >
                    {opt.label}
                  </button>
                {/each}
              </div>
              <small class="nxl-muted">
                {muteOptions.find((o) => o.id === muteLedMode)?.desc ?? ''}
              </small>
            </div>

            <div class="glass-in nxl-box" class:f={nx.lightbarZone === 'color'}>
              <span class="nxl-sec-lbl">5 LEDs inferiores · Cambio rápido de perfil al deslizar</span>
              <div class="nxl-chips">
                {#each playerLedOptions as opt (opt.id)}
                  <button
                    type="button"
                    class="chip"
                    class:on={playerLedMode === opt.id}
                    onclick={() => setLightbarPlayerLedMode(opt.id)}
                  >
                    {opt.label}
                  </button>
                {/each}
              </div>
              <small class="nxl-muted">
                {playerLedOptions.find((o) => o.id === playerLedMode)?.desc ?? ''}
              </small>

              {#if playerLedMode === 'profile'}
                <div class="nxl-prof-grid" aria-label="Patrones LED de perfil">
                  {#each profilePatterns as p (p.id)}
                    <div class="glass-in nxl-prof-card">
                      <span class="nxl-mini-leds" aria-hidden="true">
                        {#each [0, 1, 2, 3, 4] as bit (bit)}
                          <i class:on={(p.mask & (1 << bit)) !== 0}></i>
                        {/each}
                      </span>
                      <span>{p.label}</span>
                    </div>
                  {/each}
                </div>
              {/if}
            </div>
          {:else}
            <div class="glass-in nxl-box">
              <span class="nxl-sec-lbl">Activar o silenciar destellos de eventos</span>
              <div class="nxl-toggle-grid">
                {#each flashToggleItems as item (item.key)}
                  {@const on = flashFilter[item.key]}
                  <button
                    type="button"
                    class="nxl-toggle"
                    class:on
                    onclick={() => toggleLightbarFlashFilter(item.key)}
                  >
                    <span>
                      <b>{item.label}</b>
                      <small>{item.sub}</small>
                    </span>
                    <span class="nxl-sw-pill" aria-hidden="true"></span>
                  </button>
                {/each}
              </div>
            </div>

            <span class="nxl-sec-lbl">Probar destello en el mando</span>
            <div class="nxl-flashes">
              {#each LIGHTBAR_FLASH_PRESETS as fl, i (fl.kind)}
                {@const focused = nx.lightbarFlashIdx === i}
                <button
                  type="button"
                  class="glass-in nxl-flash-card"
                  class:f={focused}
                  style={`--fl:${fl.hex}`}
                  onmouseenter={() => (nx.lightbarFlashIdx = i)}
                  onclick={() => void fireLightbarFlashPreset(i)}
                >
                  <span class="nxl-fl-dot" aria-hidden="true"></span>
                  <span class="nxl-fl-txt">
                    <b>{fl.label}</b>
                    <small>{fl.sub}</small>
                  </span>
                </button>
              {/each}
            </div>
          {/if}
        </main>
      </div>
    </div>
  </div>

  <Hints list={hints} />
</div>

<style>
  @property --nxl-a {
    syntax: '<angle>';
    inherits: false;
    initial-value: 0deg;
  }

  .nxl-scrim { z-index: 32; }
  .nxl-win {
    position: absolute; left: var(--gut); top: var(--gut); width: 1232px; height: 620px;
    --r: var(--r-l); cursor: default;
  }
  .nxl-face {
    position: relative; height: 100%; display: flex; flex-direction: column;
    background: var(--face-hi); color: var(--ink); overflow: hidden;
  }

  /* Barra superior viva */
  .nxl-top {
    flex: none; padding: var(--s-4) var(--s-5); border-bottom: 1px solid var(--line);
    display: flex; align-items: center; justify-content: space-between; gap: var(--s-4);
  }
  .nxl-title { display: flex; align-items: center; gap: var(--s-3); min-width: 0; }
  .nxl-ico {
    width: 44px; height: 44px; border-radius: var(--r-m); background: var(--gv); color: var(--on);
    display: grid; place-items: center; flex: none;
    box-shadow: inset 0 1px 0 var(--hl-ring);
  }
  .nxl-ico :global(svg) { width: var(--i-l); height: var(--i-l); }
  .nxl-title h2 { margin: 0; font: 800 var(--t-2xl)/1.15 var(--round); color: var(--ink); }
  .nxl-title p { margin: var(--s-1) 0 0; font: 500 var(--t-s)/1.25 var(--round); color: var(--ink-2); }

  /* Mini DualSense vivo */
  .nxl-live {
    flex: none; display: flex; align-items: center; gap: var(--s-4);
    padding: var(--s-2) var(--s-4); border-radius: var(--r-pill);
  }
  .nxl-pad { display: flex; flex-direction: column; align-items: center; gap: var(--s-1); }
  .nxl-pad-row { display: flex; align-items: center; gap: var(--s-2); }
  .nxl-touchpad {
    width: 104px; height: 30px; border-radius: var(--r-s);
    background: color-mix(in srgb, var(--ink) 12%, var(--tint-base));
    box-shadow: inset 0 0 0 1px var(--line);
    display: flex; align-items: flex-end; justify-content: center; gap: var(--s-1); padding-bottom: var(--s-1);
  }
  .nxl-pled {
    width: 5px; height: 5px; border-radius: var(--r-pill);
    background: color-mix(in srgb, var(--ink) 24%, transparent);
    transition: background var(--d-2) var(--e-soft);
  }
  .nxl-pled.on {
    background: var(--v1);
    box-shadow: 0 0 8px color-mix(in srgb, var(--v1) 75%, transparent);
  }
  .nxl-mute-led {
    width: 18px; height: 3px; border-radius: var(--r-pill);
    background: color-mix(in srgb, var(--ink) 22%, transparent);
  }
  .nxl-mute-led.on {
    background: var(--arc-naranja);
    box-shadow: 0 0 8px color-mix(in srgb, var(--arc-naranja) 80%, transparent);
  }
  .nxl-led-bar {
    width: 44px; height: 8px; border-radius: var(--r-pill);
    background: var(--lb-col); opacity: var(--lb-op);
    box-shadow: 0 0 12px 2px color-mix(in srgb, var(--lb-col) 70%, transparent);
    transition: background var(--d-2) var(--e-soft), opacity var(--d-2) var(--e-soft);
  }
  .nxl-led-bar.pass {
    background: repeating-linear-gradient(90deg, var(--ink-3) 0 6px, transparent 6px 12px);
    box-shadow: none;
  }
  .nxl-led-bar.rainbow {
    background: var(--arco); background-size: 200% 100%;
    animation: nxl-flow var(--lb-dur) linear infinite;
  }
  .nxl-led-bar.harmony {
    background: linear-gradient(90deg, var(--lb-col), color-mix(in srgb, var(--lb-col) 60%, var(--arc-anil)), var(--lb-col));
    background-size: 200% 100%;
    animation: nxl-flow var(--lb-dur) linear infinite;
  }
  .nxl-led-bar.breath { animation: nxl-breath var(--lb-dur) ease-in-out infinite; }
  .nxl-led-bar.flash { animation: nxl-flash 420ms ease-in-out 3; }

  .nxl-live-meta { display: flex; flex-direction: column; gap: 2px; min-width: 140px; }
  .nxl-live-meta strong { font: 800 var(--t-m)/1.15 var(--round); color: var(--ink); }
  .nxl-live-meta small { font: 500 var(--t-s)/1.2 var(--round); color: var(--ink-2); }

  /* Cuerpo: Riel lateral Wii U + Contenido */
  .nxl-grid { flex: 1; min-height: 0; display: grid; grid-template-columns: 232px 1fr; }
  .nxl-rail {
    padding: var(--s-4); border-right: 1px solid var(--line);
    display: flex; flex-direction: column; gap: var(--s-2);
  }
  .nxl-rail-btn {
    position: relative; display: flex; align-items: center; gap: var(--s-3);
    padding: var(--s-3); border: 0; border-radius: var(--r-m);
    background: transparent; color: var(--ink); font: inherit; text-align: left; cursor: pointer;
    transition: transform var(--d-2) var(--e-bounce), background var(--d-2) var(--e-soft);
  }
  .nxl-rail-btn:hover { transform: scale(1.03); background: var(--glass-in); }
  .nxl-rail-btn.on {
    background: var(--glass-chip);
    box-shadow: inset 0 1px 0 var(--hl-ring), inset 0 0 0 1px var(--line-2), var(--sh-1);
  }
  .nxl-rail-btn.on::after {
    content: ''; position: absolute; left: 0; top: var(--s-3); bottom: var(--s-3);
    width: 4px; border-radius: var(--r-pill); background: var(--gv);
  }
  .nxl-rail-ico {
    width: 38px; height: 38px; border-radius: var(--r-s); color: var(--on);
    display: grid; place-items: center; flex: none;
    box-shadow: inset 0 1px 0 var(--hl-ring);
  }
  .nxl-rail-ico.tone-blue { background: linear-gradient(135deg, var(--arc-azul), var(--arc-anil)); }
  .nxl-rail-ico.tone-violet { background: linear-gradient(135deg, var(--arc-violeta), var(--arc-rojo)); }
  .nxl-rail-ico.tone-green { background: linear-gradient(135deg, var(--arc-verde), var(--arc-azul)); }
  .nxl-rail-ico.tone-amber { background: linear-gradient(135deg, var(--arc-naranja), var(--arc-amarillo)); }
  .nxl-rail-txt { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .nxl-rail-txt b { font: 800 var(--t-m)/1.15 var(--round); color: var(--ink); }
  .nxl-rail-txt small { font: 500 var(--t-s)/1.15 var(--round); color: var(--ink-2); }

  .nxl-main {
    min-height: 0; overflow-y: auto; padding: var(--s-4) var(--s-5);
    display: flex; flex-direction: column; gap: var(--s-3);
  }
  .nxl-sec-lbl {
    font: 800 var(--t-xs)/1 var(--round); text-transform: uppercase;
    letter-spacing: .06em; color: var(--ink-2);
  }

  /* Tarjetas 2x3 de modos con líneas de color y foco arcoíris giratorio estilo Plaza */
  .nxl-mode-grid { display: grid; grid-template-columns: repeat(2, 1fr); gap: var(--s-3); flex: none; }
  .nxl-mode-card {
    position: relative; text-align: left; padding: var(--s-4); border: 0; font: inherit; color: var(--ink);
    display: flex; flex-direction: column; gap: var(--s-2); cursor: pointer;
    transition: transform var(--d-2) var(--e-bounce), background var(--d-2) var(--e-soft);
  }
  .nxl-mode-card.compact { padding: var(--s-3) var(--s-4); }
  .nxl-mode-card.on {
    background: color-mix(in srgb, var(--f1) 14%, var(--glass-in));
    box-shadow: inset 0 0 0 1.5px color-mix(in srgb, var(--f1) 60%, transparent);
  }
  .nxl-mode-card:hover, .nxl-mode-card.f {
    transform: scale(1.03); z-index: 2;
  }
  .nxl-mode-card:hover::before, .nxl-mode-card.f::before {
    content: ''; position: absolute; inset: -4px; border-radius: calc(var(--r-m) + 4px); padding: 2.5px;
    background: conic-gradient(from var(--nxl-a), var(--arc), var(--arc-rojo));
    -webkit-mask: linear-gradient(var(--tint-base) 0 0) content-box, linear-gradient(var(--tint-base) 0 0);
    mask: linear-gradient(var(--tint-base) 0 0) content-box, linear-gradient(var(--tint-base) 0 0);
    -webkit-mask-composite: xor; mask-composite: exclude;
    animation: nxl-spin 3.5s linear infinite; pointer-events: none;
  }
  .nxl-mode-top { display: flex; align-items: center; justify-content: space-between; gap: var(--s-2); }
  .nxl-mode-card b { font: 800 var(--t-l)/1.15 var(--round); color: var(--ink); }
  .nxl-mode-card small { font: 500 var(--t-s)/1.3 var(--round); color: var(--ink-2); }
  .nxl-active-pill {
    padding: var(--s-1) var(--s-2); border-radius: var(--r-pill);
    background: var(--gf); color: var(--on); font: 800 var(--t-xs)/1 var(--round);
    text-transform: uppercase; letter-spacing: .04em;
  }

  /* Líneas de color luminosas */
  .nxl-color-line {
    height: 8px; border-radius: var(--r-pill); background-size: 200% 100%;
  }
  .nxl-color-line.anim { animation: nxl-flow 4s linear infinite; }
  .line-harmony {
    background: linear-gradient(90deg, var(--card-col, var(--arc-azul)), var(--arc-anil), var(--arc-violeta), var(--card-col, var(--arc-azul)));
  }
  .line-auto { background: linear-gradient(90deg, var(--card-col, var(--arc-azul)), var(--arc-anil)); }
  .line-reactive {
    background: linear-gradient(90deg, var(--card-col, var(--arc-azul)), var(--arc-naranja), var(--arc-rojo), var(--card-col, var(--arc-azul)));
  }
  .line-rainbow { background: var(--arco); }
  .line-macro { background: linear-gradient(90deg, var(--arc-azul), var(--arc-verde), var(--arc-anil), var(--arc-azul)); }
  .line-passthru { background: repeating-linear-gradient(90deg, var(--ink-3) 0 8px, transparent 8px 16px); }

  /* Cajas interiores y controles */
  .nxl-box { padding: var(--s-4); display: flex; flex-direction: column; gap: var(--s-3); flex: none; }
  .nxl-box.f { box-shadow: var(--ring); }
  .nxl-box-head { display: flex; align-items: center; justify-content: space-between; gap: var(--s-3); }
  .nxl-muted { font: 500 var(--t-s)/1.35 var(--round); color: var(--ink-2); }

  .nxl-ctl-row {
    display: flex; align-items: center; justify-content: space-between; gap: var(--s-4);
    padding: var(--s-1) var(--s-2); border-radius: var(--r-s);
  }
  .nxl-ctl-row.f { box-shadow: var(--ring); }
  .nxl-ctl-row b { font: 800 var(--t-m)/1 var(--round); color: var(--ink); min-width: 112px; }

  .nxl-stepper { display: flex; align-items: center; gap: var(--s-2); flex: 1; max-width: 560px; }
  .nxl-step-btn {
    width: 32px; height: 32px; border-radius: var(--r-pill); border: 0; padding: 0; flex: none;
    display: grid; place-items: center; background: var(--glass-chip); color: var(--ink);
    box-shadow: inset 0 0 0 1px var(--line); cursor: pointer;
    transition: transform var(--d-1) var(--e-bounce);
  }
  .nxl-step-btn:hover { transform: scale(1.06); }
  .nxl-step-btn :global(svg) { width: var(--i-s); height: var(--i-s); }

  .nxl-segs { display: grid; grid-template-columns: repeat(10, 1fr); gap: var(--s-1); flex: 1; }
  .nxl-seg {
    height: 14px; border-radius: var(--r-xs); border: 0; padding: 0; cursor: pointer;
    background: var(--line); transition: background var(--d-1) var(--e-soft);
  }
  .nxl-seg.on { background: var(--gv); }

  .nxl-chips { display: flex; align-items: center; gap: var(--s-2); flex-wrap: wrap; }

  .nxl-swatches { display: flex; align-items: center; gap: var(--s-3); flex-wrap: wrap; }
  .nxl-swatch {
    width: 34px; height: 34px; border-radius: var(--r-pill); border: 0; padding: 0; cursor: pointer;
    background: var(--sw); box-shadow: inset 0 1px 0 var(--hl-ring), inset 0 0 0 1px var(--line-2);
    transition: transform var(--d-2) var(--e-bounce);
  }
  .nxl-swatch:hover { transform: scale(1.12); }
  .nxl-swatch.on { transform: scale(1.14); box-shadow: 0 0 0 3px var(--face-hi), 0 0 0 5px var(--f1); }

  /* Patrones 5 LEDs de perfil DualSense */
  .nxl-prof-grid { display: grid; grid-template-columns: repeat(4, 1fr); gap: var(--s-2); }
  .nxl-prof-card {
    padding: var(--s-3); display: flex; flex-direction: column; align-items: center; gap: var(--s-2);
    font: 700 var(--t-s)/1 var(--round); color: var(--ink);
  }
  .nxl-mini-leds { display: flex; gap: var(--s-1); }
  .nxl-mini-leds i {
    width: 7px; height: 7px; border-radius: var(--r-pill); display: block;
    background: var(--line-2);
  }
  .nxl-mini-leds i.on {
    background: var(--v1);
    box-shadow: 0 0 8px color-mix(in srgb, var(--v1) 70%, transparent);
  }

  /* Interruptores de destellos */
  .nxl-toggle-grid { display: grid; grid-template-columns: repeat(2, 1fr); gap: var(--s-2); }
  .nxl-toggle {
    display: flex; align-items: center; justify-content: space-between; gap: var(--s-3);
    padding: var(--s-3); border: 0; border-radius: var(--r-s); text-align: left; cursor: pointer;
    background: var(--glass-chip); color: var(--ink); font: inherit;
    box-shadow: inset 0 0 0 1px var(--line);
    transition: transform var(--d-1) var(--e-bounce), box-shadow var(--d-1);
  }
  .nxl-toggle:hover { box-shadow: var(--ring); }
  .nxl-toggle b { display: block; font: 700 var(--t-s)/1.2 var(--round); color: var(--ink); }
  .nxl-toggle small { display: block; font: 500 var(--t-s)/1.2 var(--round); color: var(--ink-2); }
  .nxl-sw-pill {
    width: 38px; height: 22px; border-radius: var(--r-pill); flex: none;
    background: var(--line-2); position: relative; transition: background var(--d-1) var(--e-soft);
  }
  .nxl-sw-pill::after {
    content: ''; position: absolute; top: 3px; left: 3px; width: 16px; height: 16px;
    border-radius: var(--r-pill); background: var(--on);
    transition: transform var(--d-1) var(--e-soft);
  }
  .nxl-toggle.on .nxl-sw-pill { background: var(--ok-f); }
  .nxl-toggle.on .nxl-sw-pill::after { transform: translateX(16px); }

  /* Rejilla de pruebas de destellos */
  .nxl-flashes { display: grid; grid-template-columns: repeat(3, 1fr); gap: var(--s-2); }
  .nxl-flash-card {
    border: 0; text-align: left; padding: var(--s-3); font: inherit; color: var(--ink);
    display: flex; align-items: center; gap: var(--s-3); cursor: pointer;
    transition: transform var(--d-2) var(--e-bounce), box-shadow var(--d-2) var(--e-soft);
  }
  .nxl-flash-card.f, .nxl-flash-card:hover { transform: scale(1.03); box-shadow: var(--ring); }
  .nxl-fl-dot {
    width: 16px; height: 16px; border-radius: var(--r-pill); flex: none;
    background: var(--fl); box-shadow: 0 0 10px color-mix(in srgb, var(--fl) 75%, transparent);
  }
  .nxl-fl-txt { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .nxl-fl-txt b { font: 800 var(--t-s)/1.2 var(--round); color: var(--ink); }
  .nxl-fl-txt small { font: 500 var(--t-s)/1.2 var(--round); color: var(--ink-2); }

  @keyframes nxl-spin { to { --nxl-a: 360deg; } }
  @keyframes nxl-flow { 0% { background-position: 0% 50%; } 100% { background-position: 200% 50%; } }
  @keyframes nxl-breath { 0%, 100% { opacity: .22; } 50% { opacity: var(--lb-op); } }
  @keyframes nxl-flash { 0%, 100% { opacity: 1; transform: scale(1.06); } 50% { opacity: .18; transform: scale(.96); } }
</style>
