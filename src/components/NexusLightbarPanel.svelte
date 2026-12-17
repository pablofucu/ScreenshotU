<script lang="ts">
  // Panel de barra de luz viva para DualSense y DS4 (PYP-5): modos, color, brillo, velocidad y destellos.
  import Hints from './Hints.svelte';
  import { ic, SET_ICON } from '../lib/icons';
  import {
    LIGHTBAR_FLASH_PRESETS,
    LIGHTBAR_MACRO_PRESETS,
    LIGHTBAR_MODE_DESC,
    LIGHTBAR_MODE_LABEL,
    LIGHTBAR_MODE_ORDER,
    LIGHTBAR_SPEED_STEPS,
    LIGHTBAR_SWATCHES,
    applyLightbarColor,
    applyLightbarMacro,
    closeLightbarPanel,
    fireLightbarFlashPreset,
    lightbarNeedsMacro,
    lightbarSupportsColor,
    lightbarSupportsSpeed,
    nx,
    resetNexusLightbar,
    setLightbarTab,
    setNexusLightbarMode,
    stepLightbarBrightness,
    stepLightbarSpeed,
    updateNexusLightbar,
  } from '../lib/nexus.svelte';
  import type { NexusLightbarMode } from '../lib/nexus';

  const I = (k: string) => ic(SET_ICON[k] ?? SET_ICON.spark);

  const cfg = $derived(nx.lightbar);
  const mode = $derived((cfg?.mode ?? 'auto') as NexusLightbarMode);
  const brightness = $derived(Math.round(cfg?.brightness ?? 100));
  const speed = $derived(cfg?.speed ?? 1.0);
  const engineOn = $derived(nx.engine?.engineRunning === true);
  const firstCtrl = $derived(nx.controllers[0] ?? null);
  const showColor = $derived(lightbarSupportsColor(mode));
  const showMacro = $derived(lightbarNeedsMacro(mode));
  const showSpeed = $derived(lightbarSupportsSpeed(mode));
  const isPassthru = $derived(mode === 'passthru');

  const rgbCss = $derived(`rgb(${cfg?.r ?? 0}, ${cfg?.g ?? 160}, ${cfg?.b ?? 216})`);
  const previewStyle = $derived.by(() => {
    const dur = Math.max(0.45, 3.2 / Math.max(0.25, speed));
    const op = isPassthru ? 0.45 : Math.max(0.22, brightness / 100);
    const activeCol = nx.lightbarFlashingHex || rgbCss;
    return `--lb-col:${activeCol};--lb-dur:${dur.toFixed(2)}s;--lb-op:${op.toFixed(2)}`;
  });

  const isRainbowAnim = $derived(
    !nx.lightbarFlashingHex && (mode === 'rainbow' || (mode === 'auto' && (cfg?.context ?? 'home') === 'home')),
  );
  const isBreathingAnim = $derived(!nx.lightbarFlashingHex && mode === 'breathing');
  const isFlashAnim = $derived(!!nx.lightbarFlashingHex);

  const brightnessSteps = [10, 20, 30, 40, 50, 60, 70, 80, 90, 100];

  function fmtSpeed(v: number): string {
    return `${v.toFixed(v % 1 === 0 ? 0 : v * 4 % 2 === 0 ? 1 : 2).replace('.', ',')}×`;
  }

  const hints = $derived.by((): [string, string, string][] => {
    const list: [string, string, string][] = [['LB/RB', 'Pestaña', 'rb']];
    if (nx.lightbarTab === 'mode') {
      if (nx.lightbarZone === 'brightness' || nx.lightbarZone === 'speed') {
        list.push(['←/→', 'Ajustar', 'dpad']);
      } else {
        list.push(['A', 'Aplicar', 'a']);
      }
      list.push(['X', 'Destello rápido', 'x'], ['Y', 'Por defecto', 'y']);
    } else {
      list.push(['A', 'Probar destello', 'a'], ['Y', 'Por defecto', 'y']);
    }
    list.push(['B', 'Cerrar', 'b']);
    return list;
  });
</script>

<div class="scrim nxl-scrim" role="presentation" onclick={(e) => { if (e.target === e.currentTarget) closeLightbarPanel(); }}>
  <div class="glass modal nxl-win" role="dialog" aria-modal="true" aria-label="Barra de luz">
    <div class="face nxl-face">
      <header class="nxl-head">
        <div class="nxl-title">
          <div class="nxl-ico">{@html I('spark')}</div>
          <div>
            <h2>Barra de luz</h2>
            <p>Modos en vivo, color, brillo, velocidad y destellos de eventos para DualSense y DS4.</p>
          </div>
        </div>
        <div class="nxl-badges">
          <span class="nxl-tag" class:ok={engineOn} class:warn={!engineOn}>
            {engineOn ? 'Motor activo' : 'Motor detenido'}
          </span>
          {#if firstCtrl}
            <span class="nxl-tag acc">
              {firstCtrl.displayName} · {firstCtrl.connectionType === 'BT' ? 'BT' : 'USB'}
            </span>
          {:else}
            <span class="nxl-tag">Sin mando conectado</span>
          {/if}
        </div>
      </header>

      <!-- Vista previa en vivo del tubo LED del mando -->
      <div class="glass-in nxl-hero" style={previewStyle}>
        <div class="nxl-hero-info">
          <span class="nxl-hero-lbl">Estado en vivo</span>
          <strong>{LIGHTBAR_MODE_LABEL[mode] ?? mode}</strong>
          <small>{LIGHTBAR_MODE_DESC[mode] ?? ''}</small>
        </div>

        <div class="nxl-tube-wrap" aria-hidden="true">
          <div class="nxl-pad-shell">
            <span class="nxl-led-bar" class:rainbow={isRainbowAnim} class:breath={isBreathingAnim} class:flash={isFlashAnim} class:pass={isPassthru}></span>
            <span class="nxl-touchpad"></span>
            <span class="nxl-led-bar" class:rainbow={isRainbowAnim} class:breath={isBreathingAnim} class:flash={isFlashAnim} class:pass={isPassthru}></span>
          </div>
          <div class="nxl-glow" class:rainbow={isRainbowAnim} class:breath={isBreathingAnim} class:flash={isFlashAnim} class:pass={isPassthru}></div>
        </div>

        <div class="nxl-hero-stats">
          <div class="nxl-stat">
            <small>Brillo</small>
            <b>{isPassthru ? 'Juego' : `${brightness}%`}</b>
          </div>
          <div class="nxl-stat">
            <small>Velocidad</small>
            <b>{showSpeed ? fmtSpeed(speed) : 'Fija'}</b>
          </div>
        </div>
      </div>

      <div class="nxl-tabs" role="tablist">
        <button
          type="button"
          role="tab"
          class="chip"
          class:on={nx.lightbarTab === 'mode'}
          aria-selected={nx.lightbarTab === 'mode'}
          onclick={() => setLightbarTab('mode')}
        >
          Modo y color
        </button>
        <button
          type="button"
          role="tab"
          class="chip"
          class:on={nx.lightbarTab === 'flashes'}
          aria-selected={nx.lightbarTab === 'flashes'}
          onclick={() => setLightbarTab('flashes')}
        >
          Destellos de eventos <small>{LIGHTBAR_FLASH_PRESETS.length}</small>
        </button>
      </div>

      <div class="nxl-body">
        {#if nx.lightbarTab === 'mode'}
          <div class="nxl-modes">
            {#each LIGHTBAR_MODE_ORDER as m, i (m)}
              {@const active = mode === m}
              {@const focused = nx.lightbarZone === 'modes' && nx.lightbarModeIdx === i}
              <button
                type="button"
                class="glass-in nxl-mode"
                class:on={active}
                class:f={focused}
                onmouseenter={() => { nx.lightbarZone = 'modes'; nx.lightbarModeIdx = i; }}
                onclick={() => {
                  nx.lightbarZone = 'modes';
                  nx.lightbarModeIdx = i;
                  void setNexusLightbarMode(m);
                }}
              >
                <span class="nxl-mode-top">
                  <b>{LIGHTBAR_MODE_LABEL[m]}</b>
                  {#if active}<span class="nxl-dot-on" aria-hidden="true"></span>{/if}
                </span>
                <small>{LIGHTBAR_MODE_DESC[m]}</small>
              </button>
            {/each}
          </div>

          {#if !isPassthru}
            <div class="nxl-controls">
              {#if showColor}
                <div
                  class="glass-in nxl-ctl-row"
                  class:f={nx.lightbarZone === 'color'}
                  onmouseenter={() => (nx.lightbarZone = 'color')}
                  role="group"
                  aria-label="Color de la barra de luz"
                >
                  <div class="nxl-ctl-lbl">
                    <b>Color</b>
                    <small>{LIGHTBAR_SWATCHES[nx.lightbarColorIdx]?.label ?? 'Personalizado'}</small>
                  </div>
                  <div class="nxl-swatches">
                    {#each LIGHTBAR_SWATCHES as sw, i (sw.id)}
                      {@const cur = nx.lightbarColorIdx === i}
                      <button
                        type="button"
                        class="nxl-swatch"
                        class:on={cur}
                        class:f={nx.lightbarZone === 'color' && cur}
                        style="--sw:{sw.hex}"
                        title={sw.label}
                        aria-label={sw.label}
                        onclick={() => { nx.lightbarZone = 'color'; applyLightbarColor(i); }}
                      ></button>
                    {/each}
                  </div>
                </div>
              {:else if showMacro}
                <div
                  class="glass-in nxl-ctl-row"
                  class:f={nx.lightbarZone === 'color'}
                  onmouseenter={() => (nx.lightbarZone = 'color')}
                  role="group"
                  aria-label="Secuencia macro"
                >
                  <div class="nxl-ctl-lbl">
                    <b>Secuencia</b>
                    <small>{LIGHTBAR_MACRO_PRESETS[nx.lightbarMacroIdx]?.label ?? 'Arcoíris Visor'}</small>
                  </div>
                  <div class="nxl-macros">
                    {#each LIGHTBAR_MACRO_PRESETS as mp, i (mp.id)}
                      {@const cur = nx.lightbarMacroIdx === i}
                      <button
                        type="button"
                        class="nxl-macro-btn"
                        class:on={cur}
                        onclick={() => { nx.lightbarZone = 'color'; applyLightbarMacro(i); }}
                      >
                        <span class="nxl-macro-dots" aria-hidden="true">
                          {#each mp.swatches as hex}<i style="background:{hex}"></i>{/each}
                        </span>
                        <span>{mp.label}</span>
                      </button>
                    {/each}
                  </div>
                </div>
              {/if}

              <div
                class="glass-in nxl-ctl-row"
                class:f={nx.lightbarZone === 'brightness'}
                onmouseenter={() => (nx.lightbarZone = 'brightness')}
                role="group"
                aria-label="Brillo de la barra de luz"
              >
                <div class="nxl-ctl-lbl">
                  <b>Brillo</b>
                  <small>{brightness}%</small>
                </div>
                <div class="nxl-stepper">
                  <button type="button" class="nxl-step-btn" onclick={() => { nx.lightbarZone = 'brightness'; stepLightbarBrightness(-10); }} aria-label="Bajar brillo">
                    {@html I('chevL')}
                  </button>
                  <div class="nxl-bars" aria-hidden="true">
                    {#each brightnessSteps as st (st)}
                      <button
                        type="button"
                        class="nxl-seg"
                        class:on={brightness >= st}
                        onclick={() => { nx.lightbarZone = 'brightness'; void updateNexusLightbar({ brightness: st }); }}
                        aria-label={`Brillo ${st}%`}
                      ></button>
                    {/each}
                  </div>
                  <button type="button" class="nxl-step-btn" onclick={() => { nx.lightbarZone = 'brightness'; stepLightbarBrightness(10); }} aria-label="Subir brillo">
                    {@html I('chevR')}
                  </button>
                </div>
              </div>

              {#if showSpeed}
                <div
                  class="glass-in nxl-ctl-row"
                  class:f={nx.lightbarZone === 'speed'}
                  onmouseenter={() => (nx.lightbarZone = 'speed')}
                  role="group"
                  aria-label="Velocidad de animación"
                >
                  <div class="nxl-ctl-lbl">
                    <b>Velocidad</b>
                    <small>{fmtSpeed(speed)}</small>
                  </div>
                  <div class="nxl-speeds">
                    <button type="button" class="nxl-step-btn" onclick={() => { nx.lightbarZone = 'speed'; stepLightbarSpeed(-1); }} aria-label="Más despacio">
                      {@html I('chevL')}
                    </button>
                    {#each LIGHTBAR_SPEED_STEPS as sp (sp)}
                      {@const cur = Math.abs(speed - sp) < 0.08}
                      <button
                        type="button"
                        class="nxl-sp-chip"
                        class:on={cur}
                        onclick={() => { nx.lightbarZone = 'speed'; void updateNexusLightbar({ speed: sp }); }}
                      >
                        {fmtSpeed(sp)}
                      </button>
                    {/each}
                    <button type="button" class="nxl-step-btn" onclick={() => { nx.lightbarZone = 'speed'; stepLightbarSpeed(1); }} aria-label="Más rápido">
                      {@html I('chevR')}
                    </button>
                  </div>
                </div>
              {/if}
            </div>
          {:else}
            <div class="glass-in nxl-pass-note">
              <b>Modo nativo del juego activo</b>
              <small>El juego controla el color y el brillo de la barra de luz directamente. Los destellos de eventos de Visor siguen disponibles en la pestaña Destellos.</small>
            </div>
          {/if}
        {:else}
          <div class="nxl-flashes">
            {#each LIGHTBAR_FLASH_PRESETS as fl, i (fl.kind)}
              {@const focused = nx.lightbarFlashIdx === i}
              <button
                type="button"
                class="glass-in nxl-flash-card"
                class:f={focused}
                style="--fl:{fl.hex}"
                onmouseenter={() => (nx.lightbarFlashIdx = i)}
                onclick={() => void fireLightbarFlashPreset(i)}
              >
                <span class="nxl-fl-dot" aria-hidden="true"></span>
                <span class="nxl-fl-txt">
                  <b>{fl.label}</b>
                  <small>{fl.sub}</small>
                </span>
                <span class="nxl-fl-go">Probar</span>
              </button>
            {/each}
          </div>
        {/if}
      </div>
    </div>
  </div>

  <Hints list={hints} />
</div>

<style>
  .nxl-scrim { z-index: 32; }
  .nxl-win {
    position: absolute; left: 24px; top: 24px; width: 1232px; height: 620px;
    --r: var(--r-l); cursor: default;
  }
  .nxl-face {
    position: relative; height: 100%; padding: var(--s-5);
    display: flex; flex-direction: column; gap: var(--s-3);
    background: var(--face-hi); color: var(--ink);
  }

  .nxl-head { display: flex; align-items: center; justify-content: space-between; gap: var(--s-4); flex: none; }
  .nxl-title { display: flex; align-items: center; gap: var(--s-3); }
  .nxl-ico {
    width: 46px; height: 46px; border-radius: var(--r-m); background: var(--gv); color: var(--on);
    display: grid; place-items: center; flex: none;
    box-shadow: inset 0 1.5px 0 rgba(255, 255, 255, .45);
  }
  .nxl-ico :global(svg) { width: var(--i-l); height: var(--i-l); filter: drop-shadow(0 1px 1.5px rgba(0, 0, 0, .28)); }
  .nxl-title h2 { margin: 0; font: 800 var(--t-2xl)/1.15 var(--round); color: var(--ink); }
  .nxl-title p { margin: 2px 0 0; font: 500 var(--t-s)/1.3 var(--round); color: var(--ink-2); }
  .nxl-badges { display: flex; align-items: center; gap: var(--s-2); flex: none; }

  .nxl-tag {
    display: inline-flex; align-items: center; gap: var(--s-1); height: 26px; padding: 0 var(--s-3);
    border-radius: var(--r-pill); font: 800 var(--t-xs)/1 var(--round); letter-spacing: .04em; text-transform: uppercase;
    background: var(--glass-chip); color: var(--ink-2); box-shadow: inset 0 0 0 1px var(--line); white-space: nowrap;
  }
  .nxl-tag.ok { background: color-mix(in srgb, var(--ok) 18%, var(--tint-base)); color: var(--ok-f); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--ok) 45%, transparent); }
  :global(#stage[data-theme="dark"]) .nxl-tag.ok { color: color-mix(in srgb, var(--ok) 65%, white); }
  .nxl-tag.warn { background: color-mix(in srgb, var(--warn) 24%, var(--tint-base)); color: var(--amk); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--warn) 55%, transparent); }
  .nxl-tag.acc { background: color-mix(in srgb, var(--f1) 14%, var(--tint-base)); color: var(--f1); }
  :global(#stage[data-theme="dark"]) .nxl-tag.acc { color: var(--g1); }

  /* Hero de vista previa en vivo */
  .nxl-hero {
    flex: none; padding: var(--s-3) var(--s-5);
    display: grid; grid-template-columns: 1fr auto auto; align-items: center; gap: var(--s-5);
    position: relative; overflow: hidden;
  }
  .nxl-hero-info { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .nxl-hero-lbl { font: 800 var(--t-xs)/1 var(--round); text-transform: uppercase; letter-spacing: .06em; color: var(--ink-2); }
  .nxl-hero-info strong { font: 800 var(--t-xl)/1.15 var(--round); color: var(--ink); }
  .nxl-hero-info small { font: 500 var(--t-s)/1.25 var(--round); color: var(--ink-2); }

  .nxl-tube-wrap { position: relative; display: flex; align-items: center; justify-content: center; width: 280px; height: 54px; }
  .nxl-pad-shell {
    position: relative; z-index: 1; display: flex; align-items: center; gap: var(--s-2);
    padding: 6px 14px; border-radius: var(--r-pill);
    background: var(--glass-chip); box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .nxl-touchpad {
    width: 112px; height: 34px; border-radius: 10px;
    background: color-mix(in srgb, var(--ink) 8%, var(--tint-base));
    box-shadow: inset 0 1px 3px rgba(0, 0, 0, .14), inset 0 0 0 1px var(--line);
  }
  .nxl-led-bar {
    width: 44px; height: 8px; border-radius: var(--r-pill);
    background: var(--lb-col); opacity: var(--lb-op);
    box-shadow: 0 0 14px 2px color-mix(in srgb, var(--lb-col) 75%, transparent);
    transition: background var(--d-2) var(--e-soft), opacity var(--d-2) var(--e-soft);
  }
  .nxl-led-bar.pass {
    background: repeating-linear-gradient(90deg, var(--ink-3) 0 6px, transparent 6px 12px);
    box-shadow: none;
  }
  .nxl-glow {
    position: absolute; inset: 4px 16px; border-radius: var(--r-pill);
    background: var(--lb-col); opacity: calc(var(--lb-op) * .22); filter: blur(16px);
    pointer-events: none; transition: background var(--d-2) var(--e-soft);
  }
  .nxl-glow.pass { opacity: 0; }
  .nxl-led-bar.rainbow, .nxl-glow.rainbow {
    background: var(--rby);
    background-size: 200% 100%;
    animation: nxl-rb var(--lb-dur) linear infinite;
  }
  .nxl-led-bar.breath, .nxl-glow.breath {
    animation: nxl-breath var(--lb-dur) ease-in-out infinite;
  }
  .nxl-led-bar.flash, .nxl-glow.flash {
    animation: nxl-flash 420ms ease-in-out 3;
  }
  @keyframes nxl-rb { from { background-position: 0% 50%; } to { background-position: 200% 50%; } }
  @keyframes nxl-breath { 0%, 100% { opacity: .16; } 50% { opacity: var(--lb-op); } }
  @keyframes nxl-flash { 0%, 100% { opacity: 1; transform: scale(1.06); } 50% { opacity: .15; transform: scale(.96); } }

  .nxl-hero-stats { display: flex; gap: var(--s-4); }
  .nxl-stat { display: flex; flex-direction: column; align-items: flex-end; gap: 2px; min-width: 72px; }
  .nxl-stat small { font: 800 var(--t-xs)/1 var(--round); text-transform: uppercase; letter-spacing: .05em; color: var(--ink-2); }
  .nxl-stat b { font: 800 var(--t-l)/1.1 var(--round); color: var(--ink); }

  .nxl-tabs {
    display: flex; align-items: center; gap: var(--s-2);
    padding-bottom: var(--s-2); border-bottom: 1px solid var(--line); flex: none;
  }

  .nxl-body {
    flex: 1; min-height: 0; overflow-y: auto;
    display: flex; flex-direction: column; gap: var(--s-3);
    padding: var(--s-1) var(--s-1) var(--s-2);
  }

  /* Rejilla 4x2 de modos */
  .nxl-modes { display: grid; grid-template-columns: repeat(4, 1fr); gap: var(--s-3); flex: none; }
  .nxl-mode {
    text-align: left; padding: var(--s-3) var(--s-4); border: 0; font: inherit; color: var(--ink);
    display: flex; flex-direction: column; gap: var(--s-1); cursor: pointer;
    transition: transform var(--d-2) var(--e-bounce), box-shadow var(--d-2) var(--e-soft), background var(--d-2);
  }
  .nxl-mode.on {
    background: color-mix(in srgb, var(--f1) 14%, var(--glass-in));
    box-shadow: inset 0 0 0 1.5px color-mix(in srgb, var(--f1) 58%, transparent);
  }
  .nxl-mode.f {
    transform: scale(1.03);
    box-shadow: 0 0 0 2.5px var(--ring), var(--sh-2);
  }
  .nxl-mode-top { display: flex; align-items: center; justify-content: space-between; gap: var(--s-2); }
  .nxl-mode b { font: 800 var(--t-m)/1.2 var(--round); color: var(--ink); }
  .nxl-mode small { font: 500 var(--t-s)/1.25 var(--round); color: var(--ink-2); }
  .nxl-dot-on {
    width: 10px; height: 10px; border-radius: 50%; flex: none;
    background: var(--v1); box-shadow: 0 0 8px color-mix(in srgb, var(--v1) 65%, transparent);
  }

  /* Controles inferiores (color/macro, brillo, velocidad) */
  .nxl-controls { display: flex; flex-direction: column; gap: var(--s-2); flex: none; }
  .nxl-ctl-row {
    padding: var(--s-3) var(--s-4);
    display: flex; align-items: center; justify-content: space-between; gap: var(--s-4);
    transition: box-shadow var(--d-2) var(--e-soft), transform var(--d-2) var(--e-bounce);
  }
  .nxl-ctl-row.f {
    box-shadow: 0 0 0 2.5px var(--ring), var(--sh-1);
  }
  .nxl-ctl-lbl { display: flex; flex-direction: column; gap: 2px; min-width: 150px; }
  .nxl-ctl-lbl b { font: 800 var(--t-m)/1.15 var(--round); color: var(--ink); }
  .nxl-ctl-lbl small { font: 700 var(--t-s)/1.2 var(--round); color: var(--f1); }
  :global(#stage[data-theme="dark"]) .nxl-ctl-lbl small { color: var(--g1); }

  .nxl-swatches { display: flex; align-items: center; gap: var(--s-3); flex-wrap: wrap; }
  .nxl-swatch {
    width: 34px; height: 34px; border-radius: 50%; border: 0; padding: 0; cursor: pointer;
    background: var(--sw);
    box-shadow: inset 0 1.5px 0 rgba(255, 255, 255, .45), inset 0 0 0 1px rgba(0, 0, 0, .16), 0 2px 6px rgba(0, 0, 0, .14);
    transition: transform var(--d-2) var(--e-bounce), box-shadow var(--d-2);
  }
  .nxl-swatch.on {
    transform: scale(1.14);
    box-shadow: 0 0 0 3px var(--face-hi), 0 0 0 5.5px var(--f1), 0 4px 12px color-mix(in srgb, var(--sw) 55%, transparent);
  }
  .nxl-swatch:hover { transform: scale(1.12); }

  .nxl-macros { display: flex; align-items: center; gap: var(--s-2); flex-wrap: wrap; }
  .nxl-macro-btn {
    display: inline-flex; align-items: center; gap: var(--s-2); height: 36px; padding: 0 var(--s-3);
    border: 0; border-radius: var(--r-pill); background: var(--glass-chip); color: var(--ink);
    font: 700 var(--t-s)/1 var(--round); cursor: pointer;
    box-shadow: inset 0 0 0 1px var(--line);
    transition: transform var(--d-2) var(--e-bounce), background var(--d-2);
  }
  .nxl-macro-btn.on {
    background: var(--gf); color: var(--on);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, .35);
  }
  .nxl-macro-dots { display: inline-flex; gap: 3px; }
  .nxl-macro-dots i { width: 9px; height: 9px; border-radius: 50%; display: block; box-shadow: 0 0 0 1px rgba(0, 0, 0, .18); }

  .nxl-stepper { display: flex; align-items: center; gap: var(--s-2); flex: 1; max-width: 560px; }
  .nxl-step-btn {
    width: 32px; height: 32px; border-radius: 50%; border: 0; padding: 0; flex: none;
    display: grid; place-items: center; background: var(--glass-chip); color: var(--ink);
    box-shadow: inset 0 0 0 1px var(--line); cursor: pointer;
    transition: transform var(--d-1) var(--e-bounce);
  }
  .nxl-step-btn:hover { transform: scale(1.06); }
  .nxl-step-btn :global(svg) { width: 16px; height: 16px; }

  .nxl-bars { display: grid; grid-template-columns: repeat(10, 1fr); gap: 6px; flex: 1; }
  .nxl-seg {
    height: 14px; border-radius: var(--r-xs); border: 0; padding: 0; cursor: pointer;
    background: var(--line);
    transition: background var(--d-1) var(--e-soft), transform var(--d-1);
  }
  .nxl-seg.on {
    background: var(--gv);
    box-shadow: 0 1px 6px color-mix(in srgb, var(--v1) 40%, transparent);
  }

  .nxl-speeds { display: flex; align-items: center; gap: var(--s-2); }
  .nxl-sp-chip {
    min-width: 54px; height: 32px; padding: 0 var(--s-2); border: 0; border-radius: var(--r-pill);
    background: var(--glass-chip); color: var(--ink-2); font: 700 var(--t-s)/1 var(--round);
    box-shadow: inset 0 0 0 1px var(--line); cursor: pointer;
    transition: background var(--d-1), color var(--d-1), transform var(--d-1);
  }
  .nxl-sp-chip.on { background: var(--gf); color: var(--on); box-shadow: none; }

  .nxl-pass-note {
    padding: var(--s-4); display: flex; flex-direction: column; gap: var(--s-1);
  }
  .nxl-pass-note b { font: 800 var(--t-m)/1.2 var(--round); color: var(--ink); }
  .nxl-pass-note small { font: 500 var(--t-s)/1.35 var(--round); color: var(--ink-2); }

  /* Rejilla 3x3 de destellos */
  .nxl-flashes { display: grid; grid-template-columns: repeat(3, 1fr); gap: var(--s-3); }
  .nxl-flash-card {
    border: 0; text-align: left; padding: var(--s-4); font: inherit; color: var(--ink);
    display: flex; align-items: center; gap: var(--s-3); cursor: pointer;
    transition: transform var(--d-2) var(--e-bounce), box-shadow var(--d-2) var(--e-soft);
  }
  .nxl-flash-card.f {
    transform: scale(1.03);
    box-shadow: 0 0 0 2.5px var(--ring), var(--sh-2);
  }
  .nxl-fl-dot {
    width: 18px; height: 18px; border-radius: 50%; flex: none;
    background: var(--fl);
    box-shadow: 0 0 12px color-mix(in srgb, var(--fl) 75%, transparent), inset 0 1px 0 rgba(255, 255, 255, .45);
  }
  .nxl-fl-txt { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .nxl-fl-txt b { font: 800 var(--t-m)/1.2 var(--round); color: var(--ink); }
  .nxl-fl-txt small { font: 500 var(--t-s)/1.2 var(--round); color: var(--ink-2); }
  .nxl-fl-go {
    flex: none; height: 28px; padding: 0 var(--s-3); border-radius: var(--r-pill);
    display: inline-flex; align-items: center; font: 700 var(--t-s)/1 var(--round);
    background: var(--glass-chip); color: var(--ink-2); box-shadow: inset 0 0 0 1px var(--line);
  }
  .nxl-flash-card.f .nxl-fl-go { background: var(--gf); color: var(--on); box-shadow: none; }
</style>
