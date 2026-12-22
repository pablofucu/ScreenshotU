<script lang="ts">
  // Resumen de mandos, ranuras virtuales y familias de hardware (Mesa unificada P-39 #1).
  import { ic, SET_ICON } from '../lib/icons';
  import { app } from '../lib/store.svelte';
  import { nexusSetPadPrefs, type DefaultPadMode } from '../lib/nexus';
  import {
    NEXUS_FAMILY_KEYS,
    applyControllerProfile,
    configureOutputSlot,
    disconnectControllerBt,
    formatBatteryLabel,
    nexusControllerActions,
    nexusNextOutType,
    nexusNextProfile,
    nexusOutLabel,
    nx,
    openGlobalOsk,
    openNexusWizard,
    openProfileEditor,
    pingController,
    refreshNexusPanel,
    saveQuickSwitch,
    toggleLinkProfile,
    toggleNexusEngine,
    toggleSwipeProfiles,
    updateDeviceFamilyOptions,
    type NexusCtrlAction,
  } from '../lib/nexus.svelte';

  let { embedded: _embedded = false }: { embedded?: boolean } = $props();

  const I = (k: string) => ic(SET_ICON[k] ?? SET_ICON.sliders);

  function batteryBars(pct: number): number {
    if (pct >= 88) return 4;
    if (pct >= 62) return 3;
    if (pct >= 36) return 2;
    if (pct >= 12) return 1;
    return 0;
  }

  function actionLabel(act: NexusCtrlAction, linked: boolean): string {
    if (act === 'profile') return 'Cambiar perfil';
    if (act === 'link') return linked ? 'Desvincular MAC' : 'Vincular a MAC';
    if (act === 'ping') return 'Identificar';
    return 'Apagar Bluetooth';
  }

  function runCtrlAction(slot: number, act: NexusCtrlAction) {
    const c = nx.controllers.find((x) => x.slot === slot);
    if (!c) return;
    if (act === 'profile') void applyControllerProfile(c.slot, nexusNextProfile(c.activeProfile));
    else if (act === 'link') void toggleLinkProfile(c);
    else if (act === 'ping') void pingController(c.slot);
    else if (act === 'bt') void disconnectControllerBt(c.slot);
  }

  async function onDefaultModeChange(mode: string) {
    app.config.nexusDefaultMode = mode as DefaultPadMode;
    await nexusSetPadPrefs({ defaultMode: mode as DefaultPadMode }).catch(() => {});
  }

  const attachedCount = $derived(nx.slots.filter((s) => s.attached).length);
  const engineOn = $derived(nx.engine?.engineRunning === true);
  const hidHideReady = $derived(!!nx.drivers?.hidHideInstalled);
  const defaultMode = $derived((app.config.nexusDefaultMode ?? 'immersive') as DefaultPadMode);
  const swipeOn = $derived(nx.quickSwitch?.swipeProfiles ?? true);
  const muteToggleOn = $derived(nx.quickSwitch?.muteToggleEnabled ?? false);
</script>

<div class="nxm-view">
  <header class="nxm-head">
    <div>
      <h2>Resumen de mandos</h2>
      <p>Todo lo conectado y los ajustes diarios en una sola vista.</p>
    </div>
    <div class="nxm-chips">
      <button type="button" class="nxm-btn" onclick={() => void refreshNexusPanel()}>Actualizar</button>
      <button type="button" class="b-main nxc-cta" onclick={() => openProfileEditor('map')}>Editar perfil activo</button>
    </div>
  </header>

  {#if nx.panelLoading && nx.controllers.length === 0}
    <div class="skel nxc-sk"></div>
  {:else if nx.controllers.length === 0}
    <div class="nxm-card empty nxc-empty">
      {@html I('pad')}
      <h3>Sin mandos conectados</h3>
      <p>
        {engineOn
          ? 'Conecta tu DualSense, DualSense Edge, DS4 o Switch por USB o Bluetooth para verlo aquí al instante.'
          : 'El motor de mandos está detenido. Actívalo para detectar tus mandos y leer su batería real.'}
      </p>
      {#if !engineOn}
        <button type="button" class="b-main" onclick={() => void toggleNexusEngine()}>
          Activar motor
        </button>
      {/if}
    </div>
  {:else}
    <div class="nxm-stack">
      {#each nx.controllers as c, i (c.slot)}
        {@const bars = batteryBars(c.battery)}
        {@const acts = nexusControllerActions(c)}
        {@const primaryActs = acts.filter((a) => a !== 'bt')}
        {@const hasBt = acts.includes('bt')}
        <article
          class="nxm-card nxc-pad"
          class:cur={nx.panelRow === i}
          style="--pad-col:{c.lightbarHex || 'var(--v1)'}"
        >
          <span class="nxc-strip" aria-hidden="true"></span>
          <div class="nxc-top">
            <div class="nxc-ico">{@html I('pad')}</div>
            <div class="nxc-id">
              <div class="nxm-chips">
                <strong>{c.displayName}</strong>
                <span class="nxm-tag ok">{c.connectionType === 'BT' ? 'Bluetooth' : 'USB'}</span>
                <span class="nxm-tag acc">Ranura {c.slot + 1} · {nexusOutLabel(c.outputType)}</span>
                {#if c.pollRateHz}
                  <span class="nxm-tag">{c.pollRateHz} Hz · {c.latencyMs.toFixed(1).replace('.', ',')} ms</span>
                {/if}
              </div>
              <div class="nxm-chips">
                <span class="nxc-bat" class:low={c.battery <= 20 && !c.charging} class:chg={c.charging}>
                  <span class="nxc-bars" aria-hidden="true">
                    <i class:on={bars >= 1}></i>
                    <i class:on={bars >= 2}></i>
                    <i class:on={bars >= 3}></i>
                    <i class:on={bars >= 4}></i>
                  </span>
                  <span>{formatBatteryLabel(c)}</span>
                </span>
                <span class="nxm-muted">Perfil: <b class="nxc-ink">{c.activeProfile || 'Default'}</b></span>
                {#if c.linkedProfile}
                  <span class="nxm-tag acc">Vinculado a MAC</span>
                {/if}
              </div>
            </div>
          </div>

          <div class="nxm-row nxc-acts">
            <div class="nxm-chips">
              {#each primaryActs as act (act)}
                <button
                  type="button"
                  class="nxm-btn"
                  class:on={act === 'link' && !!c.linkedProfile}
                  onclick={() => runCtrlAction(c.slot, act)}
                >
                  {actionLabel(act, !!c.linkedProfile)}
                </button>
              {/each}
            </div>
            {#if hasBt}
              <button type="button" class="nxm-btn danger" onclick={() => runCtrlAction(c.slot, 'bt')}>
                Apagar Bluetooth
              </button>
            {/if}
          </div>
        </article>
      {/each}
    </div>
  {/if}

  <div class="nxm-g3">
    <div class="nxm-card">
      <div class="nxm-field">
        <span class="nxm-field-lbl"><span>Modo de salida por defecto</span></span>
        <select class="nxm-select" value={defaultMode} onchange={(e) => void onDefaultModeChange((e.target as HTMLSelectElement).value)}>
          <option value="immersive">Inmersivo (DualSense + Xbox)</option>
          <option value="native">Nativo directo (USB / BT)</option>
          <option value="playstation">PlayStation / Mods DSX</option>
        </select>
      </div>
      <p class="nxm-muted">Puedes cambiarlo para cada juego en su propia ficha.</p>
    </div>

    <div class="nxm-card">
      <div class="nxm-set-row">
        <div class="nxm-set-txt">
          <b>Cambio rápido con touchpad</b>
          <small>Desliza para alternar entre perfiles</small>
        </div>
        <button type="button" class="nxm-sw" class:on={swipeOn} aria-label="Alternar cambio rápido con touchpad" onclick={() => void toggleSwipeProfiles()}>
          <i></i>
        </button>
      </div>
      <div class="nxm-set-row">
        <div class="nxm-set-txt">
          <b>Botón Mute cambia de perfil</b>
          <small>{nx.quickSwitch.muteProfileA || 'Default'} ↔ {nx.quickSwitch.muteProfileB || 'Visor-Lectura'}</small>
        </div>
        <button type="button" class="nxm-sw" class:on={muteToggleOn} aria-label="Alternar cambio de perfil con botón Mute" onclick={() => void saveQuickSwitch({ muteToggleEnabled: !muteToggleOn })}>
          <i></i>
        </button>
      </div>
      <div class="nxm-set-row">
        <div class="nxm-set-txt">
          <b>Teclado en pantalla</b>
          <small>Abre el teclado global</small>
        </div>
        <button type="button" class="nxm-btn sm" onclick={() => openGlobalOsk()}>Abrir</button>
      </div>
    </div>

    <div class="nxm-card">
      <div class="nxm-card-title">
        <h3>Estado rápido</h3>
        <span class="nxm-tag" class:ok={hidHideReady} class:warn={!hidHideReady}>
          {hidHideReady ? 'HidHide listo' : 'HidHide falta'}
        </span>
      </div>
      <p class="nxm-muted">
        {hidHideReady
          ? 'Bus virtual y ocultación activos para evitar doble mando con Steam.'
          : 'Instala HidHide para evitar doble entrada con Steam Input.'}
      </p>
      <button type="button" class="nxm-btn sm nxc-self" onclick={() => openNexusWizard(false)}>
        Ir a Drivers y Steam
      </button>
    </div>
  </div>

  <details class="nxm-adv">
    <summary>
      <span>Ranuras virtuales (1–{nx.slots.length || 8})</span>
      <span class="nxm-sum-sub">{attachedCount} conectadas · {Math.max(0, (nx.slots.length || 8) - attachedCount)} libres</span>
      <span class="nxm-chev">{@html I('chevR')}</span>
    </summary>
    <div class="nxm-adv-body">
      {#if nx.slots.length === 0}
        <p class="nxm-muted">Activa el motor de mandos para ver y gestionar las ranuras virtuales.</p>
      {:else}
        <div class="nxm-g2-tight">
          {#each nx.slots as s (s.index)}
            <div class="nxm-subbox">
              <div class="nxm-row">
                <strong>Ranura {s.index + 1}</strong>
                <div class="nxm-chips">
                  <span class="nxm-tag" class:ok={s.attached}>{s.attached ? nexusOutLabel(s.currentType) : 'Libre'}</span>
                  {#if s.xinputIndex >= 0}
                    <span class="nxm-tag acc">P{s.xinputIndex + 1}</span>
                  {/if}
                </div>
              </div>
              <p class="nxm-muted">
                {s.reserveStatus === 'Permanent' ? 'Permanente' : 'Dinámica'} · {nexusOutLabel(s.permanentType)}
                {#if s.inputBound} · {s.inputDisplayName || `Mando ${s.inputSlot + 1}`}{/if}
              </p>
              <div class="nxm-chips">
                <button
                  type="button"
                  class="nxm-btn sm"
                  onclick={() => void configureOutputSlot(s.index, { reserveStatus: s.reserveStatus === 'Permanent' ? 'Dynamic' : 'Permanent' })}
                >
                  {s.reserveStatus === 'Permanent' ? 'Dinámica' : 'Fijar'}
                </button>
                <button
                  type="button"
                  class="nxm-btn sm"
                  onclick={() => void configureOutputSlot(s.index, { permanentType: nexusNextOutType(s.permanentType) })}
                >
                  {nexusOutLabel(s.permanentType)}
                </button>
                <button
                  type="button"
                  class="nxm-btn sm"
                  class:danger={s.attached}
                  onclick={() => void configureOutputSlot(s.index, { action: s.attached ? 'unplug' : 'plug' })}
                >
                  {s.attached ? 'Desconectar' : 'Conectar'}
                </button>
              </div>
            </div>
          {/each}
        </div>
      {/if}
    </div>
  </details>

  <details class="nxm-adv">
    <summary>
      <span>Familias de hardware y energía</span>
      <span class="nxm-sum-sub">DualSense, DS4, Nintendo y reposo</span>
      <span class="nxm-chev">{@html I('chevR')}</span>
    </summary>
    <div class="nxm-adv-body">
      {#each NEXUS_FAMILY_KEYS as item (item.key)}
        {@const on = nx.deviceOpts?.[item.key] ?? item.defaultOn}
        <div class="nxm-set-row">
          <div class="nxm-set-txt">
            <b>{item.title}</b>
            <small>{item.desc}</small>
          </div>
          <button
            type="button"
            class="nxm-sw"
            class:on
            aria-label={item.title}
            onclick={() => void updateDeviceFamilyOptions({ [item.key]: !on })}
          >
            <i></i>
          </button>
        </div>
      {/each}
    </div>
  </details>
</div>

<style>
  .nxc-cta { height: 40px; font-size: var(--t-m); }
  .nxc-sk { height: 148px; }
  .nxc-empty { padding: var(--s-6); }
  .nxc-self { align-self: flex-start; }
  .nxc-ink { color: var(--ink); font-weight: 700; }

  .nxc-pad { position: relative; flex: none; padding-left: var(--s-5); }
  .nxc-strip {
    position: absolute; left: 0; top: 0; bottom: 0; width: 6px;
    border-radius: var(--r-m) 0 0 var(--r-m);
    background: var(--pad-col);
    box-shadow: 0 0 16px color-mix(in srgb, var(--pad-col) 65%, transparent);
  }
  .nxc-top { display: flex; align-items: center; gap: var(--s-4); }
  .nxc-ico {
    width: 52px; height: 52px; border-radius: var(--r-s); flex: none;
    display: grid; place-items: center;
    background: color-mix(in srgb, var(--v1) 18%, var(--tint-base)); color: var(--f1);
  }
  :global(#stage[data-theme="dark"]) .nxc-ico { color: var(--g1); }
  .nxc-ico :global(svg) { width: var(--i-l); height: var(--i-l); }
  .nxc-id { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: var(--s-2); }
  .nxc-id strong { font: 800 var(--t-xl)/1.15 var(--round); color: var(--ink); }

  .nxc-bat { display: inline-flex; align-items: center; gap: var(--s-2); font: 700 var(--t-s)/1 var(--round); color: var(--ink); }
  .nxc-bat.low { color: var(--bad-f); }
  .nxc-bat.chg { color: var(--ok-f); }
  :global(#stage[data-theme="dark"]) .nxc-bat.low { color: color-mix(in srgb, var(--bad) 76%, white); }
  :global(#stage[data-theme="dark"]) .nxc-bat.chg { color: color-mix(in srgb, var(--ok) 76%, white); }
  .nxc-bars { display: inline-flex; gap: 3px; align-items: flex-end; height: 14px; }
  .nxc-bars i { width: 4px; border-radius: 2px; background: var(--line-2); display: block; }
  .nxc-bars i:nth-child(1) { height: 5px; }
  .nxc-bars i:nth-child(2) { height: 8px; }
  .nxc-bars i:nth-child(3) { height: 11px; }
  .nxc-bars i:nth-child(4) { height: 14px; }
  .nxc-bars i.on { background: currentColor; }

  .nxc-acts { padding-top: var(--s-3); border-top: 1px solid var(--line); }
</style>
