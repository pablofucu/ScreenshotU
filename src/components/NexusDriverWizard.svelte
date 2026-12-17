<script lang="ts">
  // Asistente «Estación DualSense» (Propuesta 1 aprobada):
  // Diagnóstico e instalación verificada SHA-256 de Alia5 VIIPER, usbip-win2, HidHide,
  // Reclaim Steam Input y FakerInput, con reanudación automática tras reinicio de Windows.
  import Hints from './Hints.svelte';
  import { ic, SET_ICON } from '../lib/icons';
  import {
    activateWizardFocus,
    closeNexusWizard,
    installOptionalDriver,
    nexusSummaryBadge,
    nx,
    openSetupLog,
    repairNexusBroker,
    runPrimaryWizardAction,
    runSteamReclaimNow,
    setHidHideToggle,
  } from '../lib/nexus.svelte';

  const d = $derived(nx.drivers);
  const badge = $derived(nexusSummaryBadge(d));
  const isBusy = $derived(!!nx.busy && nx.busy !== 'status');

  const coreReadyCount = $derived.by(() => {
    if (!d) return 0;
    return (d.viiperVerified && d.viiperRunning ? 1 : 0) + (d.usbipInstalled && d.usbipReady ? 1 : 0);
  });

  const totalReadyCount = $derived.by(() => {
    if (!d) return 0;
    return (
      (d.viiperVerified && d.viiperRunning ? 1 : 0) +
      (d.usbipInstalled && d.usbipReady ? 1 : 0) +
      (d.hidHideInstalled ? 1 : 0) +
      (d.fakerInputInstalled ? 1 : 0)
    );
  });

  const ring = $derived.by(() => {
    if (isBusy) {
      const pct = nx.progressPct ?? 40;
      return {
        pct,
        txt: nx.progressPct !== null ? `${nx.progressPct}%` : '…',
        tone: 'acc' as const,
        title:
          nx.busy === 'core'
            ? 'Instalando drivers base'
            : nx.busy === 'resume'
              ? 'Verificando tras reinicio'
              : nx.busy === 'hidhide'
                ? 'Instalando HidHide'
                : nx.busy === 'faker'
                  ? 'Instalando FakerInput'
                  : nx.busy === 'repair'
                    ? 'Reparando broker VIIPER'
                    : nx.busy === 'reclaim'
                      ? 'Recuperando mando de Steam'
                      : 'Trabajando…',
        sub: nx.progressStage || 'Espera un momento; se verifica la firma SHA-256 antes de ejecutar.',
      };
    }
    if (!d) {
      return {
        pct: 0,
        txt: '…',
        tone: 'acc' as const,
        title: 'Comprobando drivers',
        sub: 'Leyendo estado de VIIPER, usbip-win2, HidHide y FakerInput…',
      };
    }
    if (d.citrixConflict) {
      return {
        pct: 35,
        txt: '!',
        tone: 'bad' as const,
        title: 'Citrix USB Monitor bloquea VIIPER',
        sub: 'Hemos pausado el arranque para proteger Windows de pantallazos.',
      };
    }
    if (d.restartRequired || d.usbipRebootRequired) {
      return {
        pct: 75,
        txt: '1/2',
        tone: 'warn' as const,
        title: 'Falta reiniciar Windows',
        sub: 'Checkpoint guardado. Al iniciar sesión de nuevo, Visor abrirá este asistente para verificar todo.',
      };
    }
    if (d.checkpointPending) {
      return {
        pct: 80,
        txt: '…',
        tone: 'warn' as const,
        title: 'Pendiente de verificar',
        sub: 'Hay una instalación previa lista para comprobar y finalizar.',
      };
    }
    if (d.ready) {
      const n = totalReadyCount;
      return {
        pct: Math.round((n / 4) * 100),
        txt: `${n}/4`,
        tone: 'ok' as const,
        title: 'Motor listo para jugar',
        sub: d.hidHideInstalled
          ? 'VIIPER, usbip-win2 y HidHide están activos y listos para tu DualSense.'
          : 'Bus virtual listo. Recomendamos instalar HidHide para evitar doble entrada con Steam.',
      };
    }
    return {
      pct: Math.round((coreReadyCount / 2) * 100),
      txt: `${coreReadyCount}/2`,
      tone: 'warn' as const,
      title: 'Faltan los drivers base',
      sub: 'Pulsa «Configurar todo» para instalar Alia5 VIIPER y usbip-win2 verificados por SHA-256.',
    };
  });

  const mainLabel = $derived.by(() => {
    if (isBusy) return 'Operación en curso…';
    if (!d) return 'Comprobar';
    if (d.citrixConflict) return 'Comprobar de nuevo';
    if (d.restartRequired || d.usbipRebootRequired) {
      return nx.rebootArmed ? 'Pulsa otra vez para reiniciar' : 'Reiniciar Windows ahora';
    }
    if (d.checkpointPending) return 'Reanudar verificación';
    if (!d.ready) return 'Configurar todo';
    if (!d.hidHideInstalled) return 'Instalar HidHide (recomendado)';
    return 'Comprobar de nuevo';
  });

  const guideSteps = $derived.by((): Array<{ n: string; cls: '' | 'done' | 'cur' | 'warn'; text: string }> => {
    if (!d) {
      return [
        { n: '1', cls: 'cur', text: 'Comprobando Alia5 VIIPER y usbip-win2' },
        { n: '2', cls: '', text: 'Verificando HidHide y Steam Input' },
        { n: '3', cls: '', text: 'Comprobando FakerInput opcional' },
      ];
    }
    if (d.citrixConflict) {
      return [
        { n: '!', cls: 'warn', text: 'Desactiva Citrix USB Monitor en Servicios o Citrix Workspace' },
        { n: '2', cls: 'cur', text: 'Pulsa «Comprobar de nuevo» (Y) para validar el entorno' },
        { n: '3', cls: '', text: 'Arrancaremos el broker VIIPER de forma segura' },
      ];
    }
    if (d.restartRequired || d.usbipRebootRequired) {
      return [
        { n: '✓', cls: 'done', text: 'Alia5 VIIPER verificado en tu carpeta de datos' },
        { n: '!', cls: 'warn', text: 'usbip-win2 instalado: necesita reiniciar Windows' },
        { n: '3', cls: 'cur', text: 'Al volver, Visor verificará el driver automáticamente' },
      ];
    }
    return [
      {
        n: d.viiperVerified ? '✓' : '1',
        cls: d.viiperVerified ? 'done' : nx.busy === 'core' ? 'cur' : '',
        text: d.viiperVerified
          ? `Alia5 VIIPER ${d.viiperVersion || ''} verificado`.trim()
          : 'Descargar y verificar Alia5 VIIPER (SHA-256)',
      },
      {
        n: d.usbipReady ? '✓' : '2',
        cls: d.usbipReady ? 'done' : d.viiperVerified ? 'cur' : '',
        text: d.usbipReady
          ? `Driver usbip-win2 ${d.usbipVersion || ''} operativo`.trim()
          : 'Instalar usbip-win2 v0.9.8.1 (pedirá permiso UAC)',
      },
      {
        n: d.hidHideInstalled ? '✓' : '3',
        cls: d.hidHideInstalled ? 'done' : d.ready ? 'cur' : '',
        text: d.hidHideInstalled
          ? 'HidHide instalado con Visor en lista blanca'
          : 'Instalar HidHide y activar Reclaim Steam Input',
      },
      {
        n: d.ready ? '✓' : '4',
        cls: d.ready ? 'done' : '',
        text: d.ready ? 'Broker local 127.0.0.1:32442 respondiendo' : 'Comprobar el broker local y dejar listo el motor',
      },
    ];
  });

  const ringOffset = $derived((251.3 * (1 - Math.max(0, Math.min(100, ring.pct)) / 100)).toFixed(1));
  const I = (k: string) => ic(SET_ICON[k] ?? SET_ICON.sliders);
</script>

<div class="scrim nx-scrim" role="presentation" onclick={(e) => { if (e.target === e.currentTarget) closeNexusWizard(); }}>
  <section class="glass modal nx-wiz" aria-label="Asistente de drivers y mandos">
    <div class="face nx-face">
      <header class="nx-head">
        <div class="nx-title">
          <div class="nx-ico">{@html I('pad')}</div>
          <div>
            <h2>Asistente de drivers y mandos</h2>
            <p>Prepara el bus virtual para DualSense, evita la doble entrada con Steam y activa funciones avanzadas.</p>
          </div>
        </div>
        <div class="nx-badges">
          <span class="nx-tag acc">SHA-256 verificado</span>
          <span class="nx-tag {badge.tone}">{badge.text}</span>
        </div>
      </header>

      {#if nx.loading && !d}
        <div class="nx-skel-grid">
          <div class="skel nx-sk-left"></div>
          <div class="skel nx-sk-right"></div>
        </div>
      {:else}
        <div class="nx-grid">
          <!-- Columna izquierda: 3 niveles -->
          <div class="nx-levels">
            {#if d?.citrixConflict}
              <div class="nx-alert-bad">
                <svg class="ic" viewBox="0 0 24 24"><path d="M10.29 3.86 1.82 18a2 2 0 0 0 1.71 3h16.94a2 2 0 0 0 1.71-3L13.71 3.86a2 2 0 0 0-3.42 0Z" /><path d="M12 9v4M12 17h.01" /></svg>
                <div>
                  <b>Conflicto detectado: Citrix USB Monitor está activo</b>
                  <p>{d.citrixMessage || 'Puede provocar pantallazos al crear mandos virtuales. Desactiva el filtro USB de Citrix antes de iniciar VIIPER.'}</p>
                </div>
              </div>
            {/if}

            <div class="nx-lvl-head">
              <span>1 · Esencial · Bus virtual</span>
              <span>Obligatorio para emular mandos</span>
            </div>
            <div class="nx-cards-2">
              <button
                type="button"
                class="glass-in nx-drv"
                class:f={nx.focus === 0}
                disabled={isBusy}
                onmouseenter={() => (nx.focus = 0)}
                onclick={() => activateWizardFocus(0)}
              >
                <div class="nx-drv-top">
                  <span class="nx-drv-name">
                    <span class="nx-dot-ico">{@html I('chip')}</span>
                    Alia5 VIIPER
                  </span>
                  <span class="nx-tag" class:ok={!!d?.viiperRunning} class:bad={!!d?.citrixConflict} class:warn={!!d && !d.citrixConflict && !d.viiperRunning}>
                    {d?.citrixConflict ? 'Bloqueado' : d?.viiperRunning ? 'Listo' : d?.viiperVerified ? 'Detenido' : 'Falta'}
                  </span>
                </div>
                <p class="nx-drv-desc">Servidor local que crea mandos virtuales Xbox 360, DS4 y DualSense sin tocar Windows.</p>
                <div class="nx-drv-foot">
                  <span class="nx-meta">
                    {d?.viiperVersion ? `${d.viiperVersion} · ` : ''}{d?.viiperRunning ? 'Puerto 32442 OK' : d?.viiperVerified ? 'Verificado' : 'GitHub SHA-256'}
                  </span>
                  <span class="nx-act">
                    {d?.viiperRunning ? 'Verificar' : d?.viiperVerified ? 'Arrancar' : 'Instalar'}
                  </span>
                </div>
              </button>

              <button
                type="button"
                class="glass-in nx-drv"
                class:f={nx.focus === 1}
                disabled={isBusy}
                onmouseenter={() => (nx.focus = 1)}
                onclick={() => activateWizardFocus(1)}
              >
                <div class="nx-drv-top">
                  <span class="nx-drv-name">
                    <span class="nx-dot-ico">{@html I('plug')}</span>
                    usbip-win2
                  </span>
                  <span class="nx-tag" class:ok={!!d?.usbipReady} class:warn={!!d && !d.usbipReady}>
                    {d?.usbipRebootRequired ? 'Reiniciar' : d?.usbipReady ? 'Listo' : d?.usbipInstalled ? 'Reparar' : 'Falta'}
                  </span>
                </div>
                <p class="nx-drv-desc">Driver USB virtual (v0.9.8.1+). Pide permiso de Windows y puede requerir un reinicio.</p>
                <div class="nx-drv-foot">
                  <span class="nx-meta">
                    {d?.usbipVersion ? `v${d.usbipVersion}` : 'Driver del kernel · UAC'}
                  </span>
                  <span class="nx-act">
                    {d?.usbipRebootRequired ? 'Reiniciar PC' : d?.usbipReady ? 'Verificar' : 'Instalar'}
                  </span>
                </div>
              </button>
            </div>

            <div class="nx-lvl-head">
              <span>2 · Recomendado · Sin doble entrada con Steam</span>
              <span>Clave para DualSense</span>
            </div>
            <div class="glass-in nx-drv-wide">
              <button
                type="button"
                class="nx-wide-main"
                class:f={nx.focus === 2}
                disabled={isBusy}
                onmouseenter={() => (nx.focus = 2)}
                onclick={() => activateWizardFocus(2)}
              >
                <div class="nx-drv-top">
                  <span class="nx-drv-name">
                    <span class="nx-dot-ico">{@html I('shield')}</span>
                    HidHide
                  </span>
                  <span class="nx-tag" class:ok={!!d?.hidHideInstalled && !!d?.hidePhysicalEnabled} class:acc={!d?.hidHideInstalled} class:warn={!!d?.hidHideInstalled && !d?.hidePhysicalEnabled}>
                    {d?.hidHideInstalled ? (d.hidePhysicalEnabled ? 'Activo' : 'Pausado') : 'Recomendado'}
                  </span>
                </div>
                <p class="nx-drv-desc">Oculta el mando físico a los juegos y deja visible solo el virtual. Visor entra solo en su lista blanca.</p>
                <div class="nx-drv-foot">
                  <span class="nx-meta">
                    {d?.hidHideInstalled ? (d.hidHideWhitelistReady ? 'Visor en lista blanca' : 'Instalado') : 'Evita doble mando con Steam'}
                  </span>
                  <span class="nx-act">
                    {d?.hidHideInstalled ? (d.hidePhysicalEnabled ? 'Pausar' : 'Activar') : 'Instalar'}
                  </span>
                </div>
              </button>

              <div class="nx-steam-box" class:f={nx.focus === 3} onmouseenter={() => (nx.focus = 3)} role="presentation">
                <div class="nx-steam-row">
                  <b>Reclaim Steam Input</b>
                  <button
                    type="button"
                    class="nx-sw"
                    class:on={d?.reclaimSteamInput ?? true}
                    aria-label="Alternar Reclaim Steam Input automático"
                    onclick={(e) => {
                      e.stopPropagation();
                      void setHidHideToggle({ reclaimSteamInput: !(d?.reclaimSteamInput ?? true) });
                    }}
                  >
                    <i></i>
                  </button>
                </div>
                <p class="nx-drv-desc">
                  {d?.steamRunning ? 'Steam está abierto: recupera el mando sin cerrarlo.' : 'Recupera el mando cuando Steam lo atrapa, sin cerrar Steam.'}
                </p>
                <div class="nx-steam-foot">
                  <button
                    type="button"
                    class="nx-act-btn"
                    disabled={isBusy || !d?.hidHideInstalled}
                    onclick={() => void runSteamReclaimNow()}
                  >
                    {nx.busy === 'reclaim' ? 'Recuperando…' : 'Recuperar ahora'}
                  </button>
                </div>
              </div>
            </div>

            <div class="nx-lvl-head">
              <span>3 · Opcional avanzado</span>
              <span>Solo para antitrampas y teclado en pantalla</span>
            </div>
            <button
              type="button"
              class="glass-in nx-drv nx-drv-row"
              class:f={nx.focus === 4}
              disabled={isBusy}
              onmouseenter={() => (nx.focus = 4)}
              onclick={() => void installOptionalDriver('FakerInput')}
            >
              <span class="nx-dot-ico">{@html I('key')}</span>
              <div class="nx-drv-row-mid">
                <div class="nx-drv-top">
                  <span class="nx-drv-name">FakerInput</span>
                  <span class="nx-tag" class:ok={!!d?.fakerInputInstalled}>
                    {d?.fakerInputInstalled ? (d.fakerInputVersion || 'Instalado') : 'Opcional'}
                  </span>
                </div>
                <p class="nx-drv-desc">Teclado y ratón a nivel de kernel para juegos con antitrampas y el futuro teclado en pantalla global.</p>
              </div>
              <span class="nx-act">{d?.fakerInputInstalled ? 'Reinstalar' : 'Instalar'}</span>
            </button>
          </div>

          <!-- Columna derecha: Estación viva de estado + pasos guiados -->
          <aside class="glass-in nx-station">
            <div class="nx-ring-box">
              <svg class="nx-ring-svg" viewBox="0 0 100 100" aria-hidden="true">
                <circle class="nx-ring-track" cx="50" cy="50" r="40" />
                <circle
                  class="nx-ring-prog {ring.tone}"
                  cx="50"
                  cy="50"
                  r="40"
                  stroke-dasharray="251.3"
                  stroke-dashoffset={ringOffset}
                />
                <text class="nx-ring-num" x="50" y="50">{ring.txt}</text>
              </svg>
              <div class="nx-st-txt">
                <h3>{ring.title}</h3>
                <p>{ring.sub}</p>
              </div>
            </div>

            <div class="nx-guide">
              <h4>
                {@html I('clock')}
                <span>{isBusy ? 'Instalación en curso' : 'Plan de instalación guiada'}</span>
              </h4>
              {#if isBusy || (d?.restartRequired || d?.usbipRebootRequired)}
                <div class="nx-pbar"><i style="width:{isBusy ? (nx.progressPct ?? 35) : 75}%"></i></div>
              {/if}
              <ul class="nx-glist">
                {#each guideSteps as step (step.text)}
                  <li>
                    <span class="nx-step-dot {step.cls}">{step.n}</span>
                    <span>{step.text}</span>
                  </li>
                {/each}
              </ul>
              {#if nx.lastError}
                <div class="nx-err">{nx.lastError}</div>
              {:else if nx.lastMessage && !isBusy}
                <div class="nx-note">{nx.lastMessage}</div>
              {/if}
            </div>

            <div class="nx-actions">
              <button
                type="button"
                class="b-main nx-cta"
                class:f={nx.focus === 5}
                disabled={isBusy}
                onmouseenter={() => (nx.focus = 5)}
                onclick={() => runPrimaryWizardAction()}
              >
                {mainLabel}
              </button>
              <div class="nx-sec-row">
                <button
                  type="button"
                  class="b-soft pill nx-sbtn"
                  class:f={nx.focus === 6}
                  disabled={isBusy}
                  onmouseenter={() => (nx.focus = 6)}
                  onclick={() => void repairNexusBroker()}
                >
                  {@html I('sliders')}
                  <span>Reparar broker</span>
                </button>
                <button
                  type="button"
                  class="b-soft pill nx-sbtn"
                  class:f={nx.focus === 7}
                  onmouseenter={() => (nx.focus = 7)}
                  onclick={() => void openSetupLog()}
                >
                  {@html I('note')}
                  <span>Ver registro</span>
                </button>
              </div>
            </div>
          </aside>
        </div>
      {/if}

      {#if nx.logOpen}
        <div class="nx-log-overlay" role="dialog" aria-label="Registro de instalación redactado">
          <div class="glass-in nx-log-box">
            <div class="nx-log-head">
              <div>
                <h3>Registro de instalación (redactado)</h3>
                <p>{nx.logPath || 'setup.log'}</p>
              </div>
              <button type="button" class="b-soft pill" onclick={() => (nx.logOpen = false)}>Cerrar</button>
            </div>
            <pre class="nx-log-pre">{nx.logContent}</pre>
          </div>
        </div>
      {/if}
    </div>
  </section>

  {#if nx.logOpen}
    <Hints list={[['B', 'Cerrar registro', 'b']]} />
  {:else}
    <Hints
      list={[
        ['A', 'Instalar / Activar', 'a'],
        ['X', mainLabel, 'x'],
        ['Y', 'Comprobar', 'y'],
        ['B', 'Cerrar', 'b'],
      ]}
    />
  {/if}
</div>

<style>
  .nx-scrim { z-index: 32; }
  .nx-wiz {
    position: absolute; left: 24px; top: 24px; width: 1232px; height: 620px;
    --r: var(--r-l); cursor: default;
  }
  .nx-face {
    position: relative; height: 100%; padding: var(--s-5);
    display: flex; flex-direction: column; gap: var(--s-4);
    background: var(--face-hi); color: var(--ink);
  }
  .nx-head { display: flex; align-items: center; justify-content: space-between; gap: var(--s-4); }
  .nx-title { display: flex; align-items: center; gap: var(--s-3); }
  .nx-ico {
    width: 46px; height: 46px; border-radius: var(--r-m); background: var(--gv); color: var(--on);
    display: grid; place-items: center; flex: none;
    box-shadow: inset 0 1.5px 0 rgba(255, 255, 255, .45);
  }
  .nx-ico :global(svg) { width: var(--i-l); height: var(--i-l); filter: drop-shadow(0 1px 1.5px rgba(0, 0, 0, .28)); }
  .nx-title h2 { margin: 0; font: 800 var(--t-2xl)/1.15 var(--round); color: var(--ink); }
  .nx-title p { margin: 2px 0 0; font: 500 var(--t-s)/1.3 var(--round); color: var(--ink-2); }
  .nx-badges { display: flex; align-items: center; gap: var(--s-2); flex: none; }

  .nx-tag {
    display: inline-flex; align-items: center; gap: var(--s-1); height: 26px; padding: 0 var(--s-3);
    border-radius: var(--r-pill); font: 800 var(--t-xs)/1 var(--round); letter-spacing: .04em; text-transform: uppercase;
    background: var(--glass-chip); color: var(--ink-2); box-shadow: inset 0 0 0 1px var(--line); white-space: nowrap;
  }
  .nx-tag.ok { background: color-mix(in srgb, var(--ok) 18%, var(--tint-base)); color: var(--ok-f); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--ok) 45%, transparent); }
  :global(#stage[data-theme="dark"]) .nx-tag.ok { color: color-mix(in srgb, var(--ok) 65%, white); }
  .nx-tag.warn { background: color-mix(in srgb, var(--warn) 24%, var(--tint-base)); color: var(--amk); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--warn) 55%, transparent); }
  .nx-tag.bad { background: color-mix(in srgb, var(--bad) 18%, var(--tint-base)); color: var(--bad-f); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--bad) 45%, transparent); }
  :global(#stage[data-theme="dark"]) .nx-tag.bad { color: color-mix(in srgb, var(--bad) 65%, white); }
  .nx-tag.acc { background: color-mix(in srgb, var(--f1) 14%, var(--tint-base)); color: var(--f1); }
  :global(#stage[data-theme="dark"]) .nx-tag.acc { color: var(--g1); }

  .nx-skel-grid { flex: 1; display: grid; grid-template-columns: 1.55fr 1fr; gap: var(--s-4); }
  .nx-sk-left, .nx-sk-right { height: 100%; }

  .nx-grid { flex: 1; min-height: 0; display: grid; grid-template-columns: 1.55fr 1fr; gap: var(--s-4); }
  .nx-levels { display: flex; flex-direction: column; gap: var(--s-3); min-height: 0; }
  .nx-lvl-head {
    display: flex; align-items: center; justify-content: space-between; padding: 0 var(--s-1);
    font: 800 var(--t-xs)/1 var(--round); letter-spacing: .07em; text-transform: uppercase; color: var(--ink-2);
  }
  .nx-cards-2 { display: grid; grid-template-columns: 1fr 1fr; gap: var(--s-3); }

  .nx-alert-bad {
    padding: var(--s-3) var(--s-4); border-radius: var(--r-m); display: flex; align-items: flex-start; gap: var(--s-3);
    background: color-mix(in srgb, var(--bad) 14%, var(--tint-base));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--bad) 45%, transparent);
  }
  .nx-alert-bad svg { color: var(--bad); flex: none; margin-top: 2px; }
  .nx-alert-bad b { display: block; font: 800 var(--t-m)/1.2 var(--round); color: var(--bad-f); }
  :global(#stage[data-theme="dark"]) .nx-alert-bad b { color: color-mix(in srgb, var(--bad) 65%, white); }
  .nx-alert-bad p { margin: 2px 0 0; font: 500 var(--t-s)/1.35 var(--round); color: var(--ink); }

  .nx-drv {
    padding: var(--s-3) var(--s-4); display: flex; flex-direction: column; gap: var(--s-2);
    border: 0; color: inherit; font: inherit; text-align: left; cursor: pointer;
    transition: transform var(--d-2) var(--e-bounce), box-shadow var(--d-2) var(--e-soft);
  }
  .nx-drv.f, .nx-drv:hover { transform: scale(1.02); box-shadow: var(--ring), inset 0 1px 0 var(--hl-ring); z-index: 2; }
  .nx-drv:disabled { opacity: .6; cursor: default; }
  .nx-drv-top { display: flex; align-items: center; justify-content: space-between; gap: var(--s-2); }
  .nx-drv-name { display: flex; align-items: center; gap: var(--s-2); font: 800 var(--t-l)/1.2 var(--round); color: var(--ink); }
  .nx-dot-ico {
    width: 34px; height: 34px; border-radius: var(--r-s); display: grid; place-items: center; flex: none;
    background: color-mix(in srgb, var(--v1) 16%, var(--tint-base)); color: var(--f1);
  }
  :global(#stage[data-theme="dark"]) .nx-dot-ico { color: var(--g1); }
  .nx-dot-ico :global(svg) { width: var(--i-m); height: var(--i-m); }
  .nx-drv-desc { margin: 0; font: 500 var(--t-s)/1.35 var(--round); color: var(--ink-2); }
  .nx-drv-foot { display: flex; align-items: center; justify-content: space-between; gap: var(--s-2); margin-top: auto; padding-top: 2px; }
  .nx-meta { font: 700 var(--t-s)/1 var(--round); color: var(--ink-2); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .nx-act, .nx-act-btn {
    height: 30px; padding: 0 var(--s-3); border-radius: var(--r-pill); display: inline-flex; align-items: center;
    font: 700 var(--t-s)/1 var(--round); color: var(--f1); background: color-mix(in srgb, var(--f1) 12%, var(--tint-base));
    border: 0; white-space: nowrap; flex: none;
  }
  :global(#stage[data-theme="dark"]) .nx-act,
  :global(#stage[data-theme="dark"]) .nx-act-btn { color: var(--g1); }
  .nx-act-btn { cursor: pointer; }
  .nx-act-btn:disabled { opacity: .45; cursor: default; }

  .nx-drv-wide {
    padding: var(--s-3) var(--s-4); display: grid; grid-template-columns: 1.25fr 1fr; gap: var(--s-3); align-items: stretch;
  }
  .nx-wide-main {
    display: flex; flex-direction: column; gap: var(--s-2); padding: var(--s-2); margin: calc(var(--s-2) * -1);
    border: 0; border-radius: var(--r-m); background: transparent; color: inherit; font: inherit; text-align: left; cursor: pointer;
    transition: transform var(--d-2) var(--e-bounce), box-shadow var(--d-2) var(--e-soft);
  }
  .nx-wide-main.f, .nx-wide-main:hover { transform: scale(1.02); box-shadow: var(--ring); }

  .nx-steam-box {
    padding: var(--s-3); border-radius: var(--r-s);
    background: color-mix(in srgb, var(--f1) 8%, var(--tint-base));
    box-shadow: inset 0 0 0 1px var(--line);
    display: flex; flex-direction: column; gap: var(--s-2);
    transition: transform var(--d-2) var(--e-bounce), box-shadow var(--d-2) var(--e-soft);
  }
  .nx-steam-box.f { transform: scale(1.02); box-shadow: var(--ring); }
  .nx-steam-row { display: flex; align-items: center; justify-content: space-between; gap: var(--s-2); }
  .nx-steam-row b { font: 800 var(--t-m)/1.2 var(--round); color: var(--ink); }
  .nx-steam-foot { display: flex; justify-content: flex-end; margin-top: auto; }
  .nx-sw {
    width: 44px; height: 26px; border: 0; border-radius: var(--r-pill); background: var(--line-2);
    position: relative; cursor: pointer; flex: none; padding: 0;
  }
  .nx-sw i {
    position: absolute; top: 3px; left: 3px; width: 20px; height: 20px; border-radius: 50%;
    background: var(--tint-base); box-shadow: 0 1px 3px rgba(0, 0, 0, .28);
    transition: translate var(--d-2) var(--e-bounce);
  }
  .nx-sw.on { background: var(--gf); }
  .nx-sw.on i { translate: 18px 0; background: var(--on); }

  .nx-drv-row { flex-direction: row; align-items: center; gap: var(--s-3); }
  .nx-drv-row-mid { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: var(--s-1); }

  /* Estación derecha */
  .nx-station { padding: var(--s-5); display: flex; flex-direction: column; gap: var(--s-4); min-height: 0; }
  .nx-ring-box { display: flex; align-items: center; gap: var(--s-4); }
  .nx-ring-svg { width: 88px; height: 88px; flex: none; }
  .nx-ring-track { fill: none; stroke: var(--line-2); stroke-width: 9; }
  .nx-ring-prog {
    fill: none; stroke: var(--v1); stroke-width: 9; stroke-linecap: round;
    transform: rotate(-90deg); transform-origin: 50% 50%;
    filter: drop-shadow(0 2px 6px color-mix(in srgb, var(--v1) 50%, transparent));
    transition: stroke-dashoffset var(--d-3) var(--e-soft);
  }
  .nx-ring-prog.warn { stroke: var(--warn); filter: drop-shadow(0 2px 6px color-mix(in srgb, var(--warn) 50%, transparent)); }
  .nx-ring-prog.bad { stroke: var(--bad); filter: drop-shadow(0 2px 6px color-mix(in srgb, var(--bad) 50%, transparent)); }
  .nx-ring-prog.ok { stroke: var(--ok); filter: drop-shadow(0 2px 6px color-mix(in srgb, var(--ok) 45%, transparent)); }
  .nx-ring-num { font: 800 var(--t-xl)/1 var(--round); fill: var(--ink); text-anchor: middle; dominant-baseline: central; }
  .nx-st-txt h3 { margin: 0; font: 800 var(--t-xl)/1.2 var(--round); color: var(--ink); }
  .nx-st-txt p { margin: var(--s-1) 0 0; font: 500 var(--t-s)/1.35 var(--round); color: var(--ink-2); }

  .nx-guide {
    flex: 1; min-height: 0; padding: var(--s-4); border-radius: var(--r-m);
    background: color-mix(in srgb, var(--tint-base) 52%, transparent);
    box-shadow: inset 0 0 0 1px var(--line);
    display: flex; flex-direction: column; gap: var(--s-3); overflow: hidden;
  }
  .nx-guide h4 { margin: 0; display: flex; align-items: center; gap: var(--s-2); font: 800 var(--t-m)/1.2 var(--round); color: var(--ink); }
  .nx-guide h4 :global(svg) { width: var(--i-s); height: var(--i-s); color: var(--f1); }
  .nx-pbar { height: 10px; border-radius: var(--r-pill); background: var(--line-2); overflow: hidden; flex: none; }
  .nx-pbar i { display: block; height: 100%; border-radius: var(--r-pill); background: var(--gv); transition: width var(--d-3) var(--e-soft); }
  .nx-glist { margin: 0; padding: 0; list-style: none; display: flex; flex-direction: column; gap: var(--s-2); }
  .nx-glist li { display: flex; align-items: center; gap: var(--s-3); font: 500 var(--t-s)/1.35 var(--round); color: var(--ink-2); }
  .nx-step-dot {
    width: 22px; height: 22px; border-radius: 50%; display: grid; place-items: center; flex: none;
    font: 800 var(--t-xs)/1 var(--round); background: var(--line-2); color: var(--ink);
  }
  .nx-step-dot.done { background: var(--ok-f); color: var(--on); }
  .nx-step-dot.cur { background: var(--f1); color: var(--on); }
  .nx-step-dot.warn { background: var(--warn); color: var(--ink); }
  .nx-err {
    margin-top: auto; padding: var(--s-2) var(--s-3); border-radius: var(--r-s);
    background: color-mix(in srgb, var(--bad) 14%, var(--tint-base));
    color: var(--bad-f); font: 700 var(--t-s)/1.3 var(--round);
  }
  :global(#stage[data-theme="dark"]) .nx-err { color: color-mix(in srgb, var(--bad) 65%, white); }
  .nx-note {
    margin-top: auto; padding: var(--s-2) var(--s-3); border-radius: var(--r-s);
    background: color-mix(in srgb, var(--v1) 12%, var(--tint-base));
    color: var(--ink); font: 500 var(--t-s)/1.3 var(--round);
  }

  .nx-actions { display: flex; flex-direction: column; gap: var(--s-2); margin-top: auto; }
  .nx-cta { width: 100%; justify-content: center; }
  .nx-sec-row { display: grid; grid-template-columns: 1fr 1fr; gap: var(--s-2); }
  .nx-sbtn { width: 100%; height: 40px; padding: 0 var(--s-3); justify-content: center; font-size: var(--t-m); }
  .nx-sbtn :global(svg) { width: var(--i-s); height: var(--i-s); }

  /* Submodal de registro redactado */
  .nx-log-overlay {
    position: absolute; inset: 0; z-index: 10; padding: var(--s-5);
    background: var(--scrim); border-radius: var(--r-l);
    display: flex; align-items: stretch; justify-content: stretch;
  }
  .nx-log-box {
    flex: 1; padding: var(--s-5); background: var(--face-hi);
    display: flex; flex-direction: column; gap: var(--s-3); min-height: 0;
  }
  .nx-log-head { display: flex; align-items: center; justify-content: space-between; gap: var(--s-4); }
  .nx-log-head h3 { margin: 0; font: 800 var(--t-xl)/1.2 var(--round); color: var(--ink); }
  .nx-log-head p { margin: 2px 0 0; font: 500 var(--t-s)/1.3 var(--round); color: var(--ink-2); }
  .nx-log-pre {
    flex: 1; margin: 0; padding: var(--s-4); border-radius: var(--r-s); overflow: auto;
    background: var(--glass-in); box-shadow: inset 0 0 0 1px var(--line);
    font: 500 var(--t-s)/1.45 ui-monospace, Consolas, monospace; color: var(--ink); white-space: pre-wrap; word-break: break-word;
  }
</style>
