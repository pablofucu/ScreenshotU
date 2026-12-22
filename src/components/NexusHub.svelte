<script lang="ts">
  // Mesa de control unificada de Mandos (propuesta P-39 #1 aprobada + navegación mando y sofá PYP-11/13).
  // Un solo panel de cristal Wii U con riel lateral de 8 secciones, cierre claro con × y Hints abajo.
  import { onDestroy, onMount, tick } from 'svelte';
  import './nexus.css';
  import { ic, SET_ICON } from '../lib/icons';
  import { blip } from '../lib/sound';
  import {
    nextHubSection,
    pickSpatialTarget,
    stepRangeValue,
    type NavDir,
    type NexusHubSection,
  } from '../lib/nexus-nav';
  import {
    calibrateSwitch2,
    closeDiagnosticsPanel,
    closeNexusModals,
    exportNexusDiagnosticsZip,
    fireLightbarFlashPreset,
    formatBatteryLabel,
    nexusNextProfile,
    nx,
    openDiagnosticsPanel,
    openLightbarPanel,
    openNetworkPanel,
    openNexusPanel,
    openNexusWizard,
    openNintendoPanel,
    openProfileEditor,
    openSensationsLab,
    pingController,
    refreshDiagnosticsTab,
    refreshNetworkPanel,
    refreshNexusDrivers,
    refreshNexusPanel,
    refreshNintendoPanel,
    refreshProfileEditor,
    resetNexusLightbar,
    resetSensations,
    runPrimaryWizardAction,
    setNexusHubHandler,
    testCombinedSensations,
    toggleNexusEngine,
  } from '../lib/nexus.svelte';
  import Hints from './Hints.svelte';
  import NexusControllerPanel from './NexusControllerPanel.svelte';
  import NexusLightbarPanel from './NexusLightbarPanel.svelte';
  import NexusSensationsLab from './NexusSensationsLab.svelte';
  import NexusProfileEditor from './NexusProfileEditor.svelte';
  import NexusNintendoPanel from './NexusNintendoPanel.svelte';
  import NexusDriverWizard from './NexusDriverWizard.svelte';
  import NexusNetworkPanel from './NexusNetworkPanel.svelte';
  import NexusDiagnosticsPanel from './NexusDiagnosticsPanel.svelte';

  type SectionId = NexusHubSection;

  const I = (k: string) => ic(SET_ICON[k] ?? SET_ICON.sliders);

  const PROFILE_SUBTABS: Array<typeof nx.editorTab> = ['map', 'sticks', 'shift', 'macros', 'touchpad'];
  const FOCUS_SELECTOR =
    'button:not(:disabled), select:not(:disabled), input:not(:disabled):not([type="hidden"]), summary, [role="button"]';

  let zone = $state<'rail' | 'body'>('rail');
  let mainEl = $state<HTMLElement | undefined>();
  let padFocusEl: Element | null = null;
  let focusedKind = $state<'button' | 'range' | 'select' | 'summary' | 'input' | ''>('');

  const activeSection = $derived.by((): SectionId => {
    if (nx.lightbarOpen) return 'luz';
    if (nx.sensationsOpen) return 'sensaciones';
    if (nx.editorOpen) return 'perfiles';
    if (nx.nintendoOpen) return 'nintendo';
    if (nx.wizardOpen) return 'drivers';
    if (nx.networkOpen) return 'red';
    if (nx.diagnosticsOpen) return 'diagnostico';
    return 'resumen';
  });

  function clearPadFocus() {
    if (padFocusEl) {
      padFocusEl.classList.remove('nx-pad-f');
      padFocusEl = null;
    }
    focusedKind = '';
  }

  function detectKind(el: Element): typeof focusedKind {
    if (el instanceof HTMLInputElement && el.type === 'range') return 'range';
    if (el instanceof HTMLSelectElement) return 'select';
    if (el instanceof HTMLInputElement) return 'input';
    if (el.tagName.toLowerCase() === 'summary') return 'summary';
    return 'button';
  }

  function setPadFocus(el: Element | null) {
    if (padFocusEl && padFocusEl !== el) {
      padFocusEl.classList.remove('nx-pad-f');
    }
    padFocusEl = el;
    if (el) {
      el.classList.add('nx-pad-f');
      focusedKind = detectKind(el);
      if (el instanceof HTMLElement) {
        el.scrollIntoView({ block: 'nearest', inline: 'nearest' });
      }
    } else {
      focusedKind = '';
    }
  }

  function getBodyControls(): Element[] {
    if (!mainEl) return [];
    const raw = Array.from(mainEl.querySelectorAll(FOCUS_SELECTOR));
    return raw.filter((el) => {
      const r = el.getBoundingClientRect();
      if (r.width <= 0 || r.height <= 0) return false;
      const det = el.closest('details');
      if (det && !det.open && el.tagName.toLowerCase() !== 'summary') return false;
      return true;
    });
  }

  async function focusFirstInBody() {
    await tick();
    const list = getBodyControls();
    if (list.length > 0) {
      zone = 'body';
      setPadFocus(list[0]);
      blip(560);
    }
  }

  function goSection(id: SectionId, keepBodyFocus = false) {
    if (id === activeSection) return;
    clearPadFocus();
    closeNexusModals();
    if (id === 'resumen') openNexusPanel('controllers');
    else if (id === 'luz') openLightbarPanel('modes');
    else if (id === 'sensaciones') openSensationsLab(undefined, 'simple');
    else if (id === 'perfiles') openProfileEditor('map');
    else if (id === 'nintendo') openNintendoPanel('devices');
    else if (id === 'drivers') openNexusWizard(false);
    else if (id === 'red') openNetworkPanel('dsu');
    else if (id === 'diagnostico') openDiagnosticsPanel('readings');
    if (keepBodyFocus) {
      void focusFirstInBody();
    } else {
      zone = 'rail';
    }
  }

  function closeAll() {
    clearPadFocus();
    if (nx.diagnosticsOpen) closeDiagnosticsPanel();
    closeNexusModals();
  }

  function stepFocusedSlider(el: HTMLInputElement, dir: -1 | 1) {
    const cur = Number.parseFloat(el.value || '0');
    const min = el.min !== '' ? Number.parseFloat(el.min) : 0;
    const max = el.max !== '' ? Number.parseFloat(el.max) : 100;
    const step = el.step && el.step !== 'any' ? Number.parseFloat(el.step) : 1;
    const next = stepRangeValue(cur, min, max, step, dir);
    if (next !== cur) {
      el.value = String(next);
      el.dispatchEvent(new Event('input', { bubbles: true }));
      el.dispatchEvent(new Event('change', { bubbles: true }));
      blip(dir > 0 ? 600 : 520);
    }
  }

  function stepFocusedSelect(el: HTMLSelectElement, dir: -1 | 1) {
    const n = el.options.length;
    if (n <= 1) return;
    const nextIdx = (el.selectedIndex + dir + n) % n;
    el.selectedIndex = nextIdx;
    el.dispatchEvent(new Event('change', { bubbles: true }));
    blip(580);
  }

  function activateFocused(el: Element) {
    if (el instanceof HTMLSelectElement) {
      stepFocusedSelect(el, 1);
      return;
    }
    if (el instanceof HTMLInputElement && el.type === 'range') {
      stepFocusedSlider(el, 1);
      return;
    }
    if (el instanceof HTMLInputElement) {
      el.focus();
      blip(560);
      return;
    }
    if (el instanceof HTMLElement) {
      el.click();
    } else {
      el.dispatchEvent(new MouseEvent('click', { bubbles: true }));
    }
    blip(620);
    // Si era un <summary> que abre o cierra opciones, refrescamos foco al volver al siguiente frame.
    if (el.tagName.toLowerCase() === 'summary') {
      void tick().then(() => setPadFocus(el));
    }
  }

  function triggerQuickActionX() {
    if (activeSection === 'resumen') {
      const c = nx.controllers[0];
      if (c) void pingController(c.slot);
      else void toggleNexusEngine();
    } else if (activeSection === 'luz') {
      void fireLightbarFlashPreset(0);
    } else if (activeSection === 'sensaciones') {
      void testCombinedSensations();
    } else if (activeSection === 'perfiles') {
      void refreshProfileEditor(nexusNextProfile(nx.editorProfile));
      blip(600);
    } else if (activeSection === 'nintendo') {
      void calibrateSwitch2('gyro');
    } else if (activeSection === 'drivers') {
      runPrimaryWizardAction();
    } else if (activeSection === 'red') {
      void refreshNetworkPanel();
      blip(540);
    } else if (activeSection === 'diagnostico') {
      void exportNexusDiagnosticsZip();
    }
  }

  function triggerRefreshY() {
    if (activeSection === 'resumen') void refreshNexusPanel();
    else if (activeSection === 'luz') resetNexusLightbar();
    else if (activeSection === 'sensaciones') void resetSensations();
    else if (activeSection === 'perfiles') void refreshProfileEditor(nx.editorProfile);
    else if (activeSection === 'nintendo') void refreshNintendoPanel();
    else if (activeSection === 'drivers') void refreshNexusDrivers(false);
    else if (activeSection === 'red') void refreshNetworkPanel();
    else if (activeSection === 'diagnostico') void refreshDiagnosticsTab();
    blip(520);
  }

  function cycleProfileSubtab(dir: -1 | 1) {
    const curGroupTab: typeof nx.editorTab =
      nx.editorTab === 'triggers' ? 'sticks'
        : nx.editorTab === 'special' ? 'macros'
          : (nx.editorTab === 'gyro' || nx.editorTab === 'advanced') ? 'touchpad'
            : nx.editorTab;
    const idx = Math.max(0, PROFILE_SUBTABS.indexOf(curGroupTab));
    nx.editorTab = PROFILE_SUBTABS[(idx + dir + PROFILE_SUBTABS.length) % PROFILE_SUBTABS.length];
    blip(560);
    if (zone === 'body') void focusFirstInBody();
  }

  function handleHubCmd(c: string): boolean {
    if (c === 'lt' || c === 'rt') {
      goSection(nextHubSection(activeSection, c === 'rt' ? 1 : -1), zone === 'body');
      return true;
    }
    if (c === 'lb' || c === 'rb') {
      if (activeSection === 'perfiles') {
        cycleProfileSubtab(c === 'rb' ? 1 : -1);
      } else {
        goSection(nextHubSection(activeSection, c === 'rb' ? 1 : -1), zone === 'body');
      }
      return true;
    }
    if (c === 'x') {
      triggerQuickActionX();
      return true;
    }
    if (c === 'y') {
      triggerRefreshY();
      return true;
    }
    if (c === 'b') {
      if (zone === 'body') {
        zone = 'rail';
        clearPadFocus();
        blip(460);
      } else {
        closeAll();
      }
      return true;
    }

    if (zone === 'rail') {
      if (c === 'up' || c === 'down') {
        goSection(nextHubSection(activeSection, c === 'down' ? 1 : -1), false);
        return true;
      }
      if (c === 'right' || c === 'a') {
        void focusFirstInBody();
        return true;
      }
      return true;
    }

    // Zona 'body': navegación espacial por controles del panel activo
    const list = getBodyControls();
    if (list.length === 0) {
      zone = 'rail';
      clearPadFocus();
      return true;
    }
    if (!padFocusEl || !list.includes(padFocusEl)) {
      setPadFocus(list[0]);
      if (c !== 'a') return true;
    }
    const cur = padFocusEl!;
    if (c === 'a') {
      activateFocused(cur);
      return true;
    }
    if ((c === 'left' || c === 'right') && cur instanceof HTMLInputElement && cur.type === 'range') {
      stepFocusedSlider(cur, c === 'right' ? 1 : -1);
      return true;
    }
    if ((c === 'left' || c === 'right') && cur instanceof HTMLSelectElement) {
      stepFocusedSelect(cur, c === 'right' ? 1 : -1);
      return true;
    }
    if (c === 'up' || c === 'down' || c === 'left' || c === 'right') {
      const fromRect = cur.getBoundingClientRect();
      const candidates = list
        .map((el, id) => ({ id, el, rect: el.getBoundingClientRect() }))
        .filter((x) => x.el !== cur)
        .map(({ id, rect }) => ({ id, rect }));
      const nextId = pickSpatialTarget(fromRect, candidates, c as NavDir);
      if (nextId >= 0) {
        setPadFocus(list[nextId]);
        blip(500);
      } else if (c === 'left') {
        zone = 'rail';
        clearPadFocus();
        blip(460);
      }
      return true;
    }
    return true;
  }

  onMount(() => {
    setNexusHubHandler(handleHubCmd);
  });
  onDestroy(() => {
    clearPadFocus();
    setNexusHubHandler(null);
  });

  function onKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.stopPropagation();
      closeAll();
    }
  }

  const xHintLabel = $derived.by(() => {
    if (activeSection === 'resumen') return nx.controllers.length ? 'Identificar' : 'Activar motor';
    if (activeSection === 'luz') return 'Destello';
    if (activeSection === 'sensaciones') return 'Probar';
    if (activeSection === 'perfiles') return 'Sig. perfil';
    if (activeSection === 'nintendo') return 'Calibrar giro';
    if (activeSection === 'drivers') return 'Acción drivers';
    if (activeSection === 'diagnostico') return 'Exportar ZIP';
    return 'Actualizar';
  });

  const hintsList = $derived.by((): Array<[string, string, string?]> => {
    const list: Array<[string, string, string?]> = [];
    if (activeSection === 'perfiles') {
      list.push(['LT/RT', 'Sección', 'rt']);
      list.push(['LB/RB', 'Pestaña', 'rb']);
    } else {
      list.push(['LB/RB', 'Sección', 'rb']);
    }
    if (zone === 'body' && (focusedKind === 'range' || focusedKind === 'select')) {
      list.push(['A', 'Cambiar', 'a']);
    } else {
      list.push(['A', zone === 'rail' ? 'Entrar' : 'Elegir', 'a']);
    }
    list.push(['X', xHintLabel, 'x']);
    if (activeSection === 'luz' || activeSection === 'sensaciones') {
      list.push(['Y', 'Restablecer', 'y']);
    } else if (xHintLabel !== 'Actualizar') {
      list.push(['Y', 'Actualizar', 'y']);
    }
    list.push(['B', zone === 'body' ? 'Menú' : 'Cerrar', 'b']);
    return list;
  });

  const engineOn = $derived(nx.engine?.engineRunning === true);
  const firstCtrl = $derived(nx.controllers[0] ?? null);
  const drvCount = $derived.by(() => {
    const d = nx.drivers;
    if (!d) return 0;
    return (
      (d.viiperVerified && d.viiperRunning ? 1 : 0) +
      (d.usbipInstalled && d.usbipReady ? 1 : 0) +
      (d.hidHideInstalled ? 1 : 0) +
      (d.fakerInputInstalled ? 1 : 0)
    );
  });
  const driversReady = $derived(!!nx.drivers?.ready && !!nx.drivers?.hidHideInstalled);

  const liveSummary = $derived.by(() => {
    if (!engineOn) return 'Motor detenido';
    if (!firstCtrl) return 'Sin mandos conectados';
    const conn = firstCtrl.connectionType === 'BT' ? 'BT' : 'USB';
    const hz = firstCtrl.pollRateHz ? ` · ${firstCtrl.pollRateHz} Hz` : '';
    return `${firstCtrl.displayName} · ${conn} · ${formatBatteryLabel(firstCtrl)}${hz}`;
  });
</script>

<svelte:window onkeydown={onKeydown} />

<div
  class="scrim nxh-scrim"
  role="presentation"
  onclick={(e) => {
    if (e.target === e.currentTarget) closeAll();
  }}
>
  <div class="glass modal nxh-win" role="dialog" aria-modal="true" aria-label="Mandos">
    <div class="face nxh-face">
      <header class="nxh-top">
        <div class="nxh-brand">
          <div class="nxh-ico">{@html I('pad')}</div>
          <div>
            <h2>Mandos</h2>
            <p>Motor Nexus · DualSense, DS4 y Nintendo Switch</p>
          </div>
        </div>

        <div class="nxh-live" title={liveSummary}>
          <span class="nxh-dot" class:off={!engineOn || !firstCtrl} aria-hidden="true"></span>
          <span>{liveSummary}</span>
        </div>

        <div class="nxh-top-acts">
          <button
            type="button"
            class="nxh-eng-btn"
            onclick={() => void toggleNexusEngine()}
            title={engineOn ? 'Detener motor Nexus' : 'Activar motor Nexus'}
            aria-label={engineOn ? 'Detener motor Nexus' : 'Activar motor Nexus'}
          >
            <span>{engineOn ? 'Activo' : 'Activar'}</span>
            <span class="nxm-sw" class:on={engineOn} aria-hidden="true"><i></i></span>
          </button>

          <button
            type="button"
            class="nxh-close"
            onclick={closeAll}
            title="Cerrar Mandos"
            aria-label="Cerrar"
          >
            {@html I('close')}
          </button>
        </div>
      </header>

      <div class="nxh-grid" role="presentation" onpointerdown={() => clearPadFocus()}>
        <nav class="nxh-rail" class:zfocus={zone === 'rail'} aria-label="Secciones de mandos">
          <span class="nxh-rgrp">Tu mando</span>
          <button type="button" class="nxh-rbtn" class:on={activeSection === 'resumen'} class:f={zone === 'rail' && activeSection === 'resumen'} onclick={() => goSection('resumen')}>
            {@html I('grid')}
            <span>Resumen</span>
            {#if nx.controllers.length > 0}
              <span class="nxh-rbadge">{nx.controllers.length}</span>
            {/if}
          </button>
          <button type="button" class="nxh-rbtn" class:on={activeSection === 'luz'} class:f={zone === 'rail' && activeSection === 'luz'} onclick={() => goSection('luz')}>
            {@html I('spark')}
            <span>Luz y LEDs</span>
          </button>
          <button type="button" class="nxh-rbtn" class:on={activeSection === 'sensaciones'} class:f={zone === 'rail' && activeSection === 'sensaciones'} onclick={() => goSection('sensaciones')}>
            {@html I('rumble')}
            <span>Sensaciones</span>
          </button>
          <button type="button" class="nxh-rbtn" class:on={activeSection === 'perfiles'} class:f={zone === 'rail' && activeSection === 'perfiles'} onclick={() => goSection('perfiles')}>
            {@html I('sliders')}
            <span>Perfiles y mapa</span>
          </button>

          <span class="nxh-rgrp">Avanzado</span>
          <button type="button" class="nxh-rbtn" class:on={activeSection === 'nintendo'} class:f={zone === 'rail' && activeSection === 'nintendo'} onclick={() => goSection('nintendo')}>
            {@html I('console')}
            <span>Nintendo Switch</span>
          </button>
          <button type="button" class="nxh-rbtn" class:on={activeSection === 'drivers'} class:f={zone === 'rail' && activeSection === 'drivers'} onclick={() => goSection('drivers')}>
            {@html I('shield')}
            <span>Drivers y Steam</span>
            {#if nx.drivers}
              <span class="nxh-rbadge" class:warn={!driversReady}>{drvCount}/4</span>
            {/if}
          </button>
          <button type="button" class="nxh-rbtn" class:on={activeSection === 'red'} class:f={zone === 'rail' && activeSection === 'red'} onclick={() => goSection('red')}>
            {@html I('wifi')}
            <span>Red y emuladores</span>
          </button>
          <button type="button" class="nxh-rbtn" class:on={activeSection === 'diagnostico'} class:f={zone === 'rail' && activeSection === 'diagnostico'} onclick={() => goSection('diagnostico')}>
            {@html I('checks')}
            <span>Diagnóstico</span>
          </button>
        </nav>

        <main class="nxh-main" bind:this={mainEl}>
          {#if activeSection === 'resumen'}
            <NexusControllerPanel embedded />
          {:else if activeSection === 'luz'}
            <NexusLightbarPanel embedded />
          {:else if activeSection === 'sensaciones'}
            <NexusSensationsLab embedded />
          {:else if activeSection === 'perfiles'}
            <NexusProfileEditor embedded />
          {:else if activeSection === 'nintendo'}
            <NexusNintendoPanel embedded />
          {:else if activeSection === 'drivers'}
            <NexusDriverWizard embedded />
          {:else if activeSection === 'red'}
            <NexusNetworkPanel embedded />
          {:else}
            <NexusDiagnosticsPanel embedded />
          {/if}
        </main>
      </div>

      <footer class="nxh-foot">
        <Hints list={hintsList} />
      </footer>
    </div>
  </div>
</div>

<style>
  .nxh-scrim {
    z-index: 32;
  }
  .nxh-win {
    position: absolute;
    left: var(--gut);
    top: var(--gut);
    width: 1232px;
    height: 672px;
    --r: var(--r-l);
    cursor: default;
  }
  .nxh-face {
    position: relative;
    height: 100%;
    padding: 0;
    gap: 0;
    display: flex;
    flex-direction: column;
    background: var(--face-hi);
    color: var(--ink);
    overflow: hidden;
  }

  /* Cabecera compacta */
  .nxh-top {
    flex: none;
    display: flex;
    align-items: center;
    gap: var(--s-3);
    padding: var(--s-3) var(--s-5);
    border-bottom: 1px solid var(--line);
    background: color-mix(in srgb, var(--tint-base) 22%, transparent);
  }
  .nxh-brand {
    display: flex;
    align-items: center;
    gap: var(--s-3);
    min-width: 0;
  }
  .nxh-ico {
    width: 40px;
    height: 40px;
    border-radius: var(--r-s);
    background: var(--gv);
    color: var(--on);
    display: grid;
    place-items: center;
    flex: none;
    box-shadow: inset 0 1.5px 0 color-mix(in srgb, white 45%, transparent), 0 6px 14px -4px color-mix(in srgb, var(--v1) 48%, transparent);
  }
  .nxh-ico :global(svg) {
    width: 22px;
    height: 22px;
    filter: drop-shadow(0 1px 1.5px color-mix(in srgb, black 28%, transparent));
  }
  .nxh-brand h2 {
    margin: 0;
    font: 800 var(--t-xl)/1.15 var(--round);
    color: var(--ink);
  }
  .nxh-brand p {
    margin: 0;
    font: 500 var(--t-s)/1.2 var(--round);
    color: var(--ink-2);
  }

  .nxh-live {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: var(--s-2);
    height: 36px;
    padding: 0 var(--s-3);
    max-width: 390px;
    border-radius: var(--r-pill);
    background: var(--glass-chip);
    box-shadow: inset 0 0 0 1px var(--line);
    font: 700 var(--t-s)/1 var(--round);
    color: var(--ink);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .nxh-live span:last-child {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .nxh-dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    flex: none;
    background: var(--ok);
    box-shadow: 0 0 8px color-mix(in srgb, var(--ok) 65%, transparent);
  }
  .nxh-dot.off {
    background: var(--ink-3);
    box-shadow: none;
  }

  .nxh-top-acts {
    display: flex;
    align-items: center;
    gap: var(--s-2);
    flex: none;
  }
  .nxh-eng-btn {
    display: inline-flex;
    align-items: center;
    gap: var(--s-2);
    height: 36px;
    padding: 0 var(--s-1) 0 var(--s-3);
    border: 0;
    border-radius: var(--r-pill);
    background: var(--glass-chip);
    box-shadow: inset 0 0 0 1px var(--line);
    font: 700 var(--t-s)/1 var(--round);
    color: var(--ink-2);
    cursor: pointer;
    transition: background var(--d-1) var(--e-soft), color var(--d-1) var(--e-soft);
  }
  .nxh-eng-btn:hover {
    background: var(--panel);
    color: var(--ink);
  }

  .nxh-close {
    width: 36px;
    height: 36px;
    border: 0;
    border-radius: var(--r-pill);
    background: var(--glass-chip);
    box-shadow: inset 0 0 0 1px var(--line);
    color: var(--ink-2);
    display: grid;
    place-items: center;
    cursor: pointer;
    transition: transform var(--d-2) var(--e-bounce), color var(--d-1) var(--e-soft), background var(--d-1) var(--e-soft);
  }
  .nxh-close:hover {
    color: var(--ink);
    background: var(--panel);
    transform: scale(1.06);
  }
  .nxh-close:active {
    transform: scale(.94);
  }
  .nxh-close :global(svg) {
    width: 18px;
    height: 18px;
  }

  /* Cuerpo: Riel lateral + Workspace */
  .nxh-grid {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 224px 1fr;
  }
  .nxh-rail {
    border-right: 1px solid var(--line);
    padding: var(--s-3);
    display: flex;
    flex-direction: column;
    gap: var(--s-1);
    overflow-y: auto;
    background: color-mix(in srgb, var(--tint-base) 16%, transparent);
  }
  .nxh-rgrp {
    padding: var(--s-3) var(--s-3) var(--s-1);
    font: 800 var(--t-xs)/1 var(--round);
    letter-spacing: .06em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .nxh-rgrp:first-child {
    padding-top: var(--s-1);
  }
  .nxh-rbtn {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--s-3);
    height: 44px;
    padding: 0 var(--s-3);
    border: 0;
    border-radius: var(--r-s);
    background: transparent;
    color: var(--ink-2);
    font: 700 var(--t-m)/1 var(--round);
    cursor: pointer;
    text-align: left;
    width: 100%;
    transition: background var(--d-1) var(--e-soft), color var(--d-1) var(--e-soft), transform var(--d-2) var(--e-bounce);
  }
  .nxh-rbtn :global(svg) {
    width: 18px;
    height: 18px;
    flex: none;
  }
  .nxh-rbtn:hover {
    background: var(--glass-in);
    color: var(--ink);
  }
  .nxh-rbtn.on {
    background: var(--glass-chip);
    color: var(--ink);
    box-shadow: inset 0 1px 0 var(--hl-ring), inset 0 0 0 1px var(--line-2), 0 6px 14px -8px color-mix(in srgb, var(--v1) 40%, transparent);
  }
  .nxh-rbtn.on :global(svg) {
    color: var(--f1);
  }
  :global(#stage[data-theme="dark"]) .nxh-rbtn.on :global(svg) {
    color: var(--g1);
  }
  .nxh-rbtn.on::before {
    content: '';
    position: absolute;
    left: 4px;
    top: 10px;
    bottom: 10px;
    width: 4px;
    border-radius: var(--r-pill);
    background: var(--gv);
  }
  .nxh-rbadge {
    margin-left: auto;
    padding: 2px 8px;
    border-radius: var(--r-pill);
    font: 800 var(--t-xs)/1.2 var(--round);
    background: color-mix(in srgb, var(--v1) 18%, var(--tint-base));
    color: var(--f1);
  }
  :global(#stage[data-theme="dark"]) .nxh-rbadge {
    color: var(--g1);
  }
  .nxh-rbadge.warn {
    background: color-mix(in srgb, var(--warn) 25%, var(--tint-base));
    color: var(--amk);
  }

  .nxh-rbtn.f {
    box-shadow: var(--ring);
    color: var(--ink);
  }
  .nxh-main {
    min-height: 0;
    overflow-y: auto;
    padding: var(--s-5);
    display: flex;
    flex-direction: column;
    gap: var(--s-4);
  }
  .nxh-foot {
    flex: none;
    border-top: 1px solid var(--line);
    padding: var(--s-2) var(--s-4);
    background: color-mix(in srgb, var(--tint-base) 26%, transparent);
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .nxh-foot :global(.hints) {
    position: static;
    transform: none;
    margin: 0;
    padding: 0;
    background: transparent;
    box-shadow: none;
  }
</style>
