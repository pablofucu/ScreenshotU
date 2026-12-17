<script lang="ts">
  // Panel de mandos, batería real del firmware, ranuras virtuales (Output Slots) y familias de hardware (PYP-3).
  import Hints from './Hints.svelte';
  import { ic, SET_ICON } from '../lib/icons';
  import {
    NEXUS_FAMILY_KEYS,
    applyControllerProfile,
    closeNexusPanel,
    configureOutputSlot,
    disconnectControllerBt,
    formatBatteryLabel,
    nexusControllerActions,
    nexusNextOutType,
    nexusNextProfile,
    nexusOutLabel,
    nx,
    pingController,
    setNexusPanelTab,
    toggleLinkProfile,
    toggleNexusEngine,
    updateDeviceFamilyOptions,
    type NexusCtrlAction,
  } from '../lib/nexus.svelte';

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
    return 'Apagar BT';
  }

  function runCtrlAction(slot: number, act: NexusCtrlAction) {
    const c = nx.controllers.find((x) => x.slot === slot);
    if (!c) return;
    if (act === 'profile') void applyControllerProfile(c.slot, nexusNextProfile(c.activeProfile));
    else if (act === 'link') void toggleLinkProfile(c);
    else if (act === 'ping') void pingController(c.slot);
    else if (act === 'bt') void disconnectControllerBt(c.slot);
  }

  let bodyEl: HTMLDivElement | undefined = $state();
  $effect(() => {
    void nx.panelTab;
    const row = nx.panelRow;
    if (!bodyEl) return;
    const target = bodyEl.querySelector<HTMLElement>(`[data-nxp-row="${row}"]`);
    target?.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
  });

  const attachedCount = $derived(nx.slots.filter((s) => s.attached).length);
  const engineOn = $derived(nx.engine?.engineRunning === true);
  const hints = $derived.by((): [string, string, string][] => {
    const list: [string, string, string][] = [['LB/RB', 'Pestaña', 'rb']];
    if (nx.panelTab === 'controllers') {
      if (nx.controllers.length > 0) {
        list.push(['A', 'Ejecutar', 'a'], ['X', 'Identificar', 'x']);
      } else if (!engineOn) {
        list.push(['A', 'Activar motor', 'a']);
      }
    } else if (nx.panelTab === 'slots') {
      list.push(['A', 'Cambiar', 'a']);
    } else {
      list.push(['A', 'Activar / Desactivar', 'a']);
    }
    list.push(['Y', 'Actualizar', 'y'], ['B', 'Cerrar', 'b']);
    return list;
  });
</script>

<div class="scrim nxp-scrim" role="presentation" onclick={(e) => { if (e.target === e.currentTarget) closeNexusPanel(); }}>
  <div class="glass modal nxp-win" role="dialog" aria-modal="true" aria-label="Panel de mandos y ranuras">
    <div class="face nxp-face">
      <header class="nxp-head">
        <div class="nxp-title">
          <div class="nxp-ico">{@html I('pad')}</div>
          <div>
            <h2>Panel de mandos</h2>
            <p>Batería real del firmware, perfiles por mando, ranuras virtuales y familias activas.</p>
          </div>
        </div>
        <div class="nxp-badges">
          <span class="nxp-tag" class:ok={engineOn} class:warn={!engineOn}>
            {engineOn ? 'Motor activo' : 'Motor detenido'}
          </span>
          <span class="nxp-tag acc">
            {nx.controllers.length} {nx.controllers.length === 1 ? 'mando' : 'mandos'}
          </span>
        </div>
      </header>

      <div class="nxp-tabs" role="tablist">
        <button
          type="button"
          role="tab"
          class="chip"
          class:on={nx.panelTab === 'controllers'}
          aria-selected={nx.panelTab === 'controllers'}
          onclick={() => setNexusPanelTab('controllers')}
        >
          Mandos <small>{nx.controllers.length}</small>
        </button>
        <button
          type="button"
          role="tab"
          class="chip"
          class:on={nx.panelTab === 'slots'}
          aria-selected={nx.panelTab === 'slots'}
          onclick={() => setNexusPanelTab('slots')}
        >
          Ranuras virtuales <small>{attachedCount}/{nx.slots.length || 8}</small>
        </button>
        <button
          type="button"
          role="tab"
          class="chip"
          class:on={nx.panelTab === 'families'}
          aria-selected={nx.panelTab === 'families'}
          onclick={() => setNexusPanelTab('families')}
        >
          Familias y energía
        </button>
      </div>

      <div class="nxp-body" bind:this={bodyEl}>
        {#if nx.panelTab === 'controllers'}
          {#if nx.panelLoading && nx.controllers.length === 0}
            <div class="nxp-skel-list">
              <div class="skel nxp-sk-card"></div>
              <div class="skel nxp-sk-card"></div>
            </div>
          {:else if nx.controllers.length === 0}
            <div class="empty nxp-empty">
              {@html I('pad')}
              <h3>Sin mandos conectados</h3>
              <p>
                {engineOn
                  ? 'Conecta tu DualSense, DualSense Edge, DS4 o Switch por USB o Bluetooth para verlo aquí al instante.'
                  : 'El motor de mandos está detenido. Actívalo para detectar tus mandos y leer su batería real.'}
              </p>
              {#if !engineOn}
                <button type="button" class="b-main f" onclick={() => void toggleNexusEngine()}>
                  Activar motor de mandos
                </button>
              {/if}
            </div>
          {:else}
            <div class="nxp-list">
              {#each nx.controllers as c, i (c.slot)}
                {@const bars = batteryBars(c.battery)}
                {@const acts = nexusControllerActions(c)}
                {@const rowFoc = nx.panelRow === i}
                <article
                  class="glass-in nxp-item"
                  class:cur={rowFoc}
                  data-nxp-row={i}
                  style="--pad-light:{c.lightbarHex || 'var(--v1)'}"
                  onmouseenter={() => {
                    nx.panelRow = i;
                    nx.panelCol = Math.min(nx.panelCol, acts.length - 1);
                  }}
                >
                  <div class="nxp-light" aria-hidden="true"></div>

                  <div class="nxp-card-top">
                    <div class="nxp-pad-ico">{@html I('pad')}</div>
                    <div class="nxp-id">
                      <div class="nxp-row1">
                        <strong>{c.displayName}</strong>
                        <span class="nxp-tag">{c.connectionType === 'BT' ? 'Bluetooth' : 'USB'}</span>
                        <span class="nxp-tag acc">Ranura {c.slot + 1} · {nexusOutLabel(c.outputType)}</span>
                        {#if c.pollRateHz}
                          <span class="nxp-tag">{c.pollRateHz} Hz · {c.latencyMs.toFixed(1).replace('.', ',')} ms</span>
                        {/if}
                      </div>
                      <div class="nxp-row2">
                        <span class="nxp-bat" class:low={c.battery <= 20 && !c.charging} class:chg={c.charging}>
                          <span class="nxp-bars" aria-hidden="true">
                            <i class:on={bars >= 1}></i>
                            <i class:on={bars >= 2}></i>
                            <i class:on={bars >= 3}></i>
                            <i class:on={bars >= 4}></i>
                          </span>
                          <span>{formatBatteryLabel(c)}</span>
                        </span>
                        <span class="nxp-meta">
                          Perfil: <b>{c.activeProfile || 'Default'}</b>
                          {#if c.linkedProfile}
                            <span class="nxp-linked">Vinculado a MAC</span>
                          {/if}
                        </span>
                        {#if c.feedbackLanes?.length}
                          <span class="nxp-meta">Efectos: {c.feedbackLanes.join(' · ')}</span>
                        {/if}
                      </div>
                    </div>
                  </div>

                  <div class="nxp-ctrls">
                    {#each acts as act, j (act)}
                      <button
                        type="button"
                        class="nxp-act"
                        class:f={rowFoc && nx.panelCol === j}
                        class:on={act === 'link' && !!c.linkedProfile}
                        class:danger={act === 'bt'}
                        onmouseenter={() => {
                          nx.panelRow = i;
                          nx.panelCol = j;
                        }}
                        onclick={() => {
                          nx.panelRow = i;
                          nx.panelCol = j;
                          runCtrlAction(c.slot, act);
                        }}
                      >
                        {actionLabel(act, !!c.linkedProfile)}
                      </button>
                    {/each}
                  </div>
                </article>
              {/each}
            </div>
          {/if}
        {:else if nx.panelTab === 'slots'}
          {#if nx.slots.length === 0}
            <div class="empty nxp-empty">
              {@html I('plug')}
              <h3>Sin ranuras virtuales disponibles</h3>
              <p>Activa el motor de mandos y comprueba el bus virtual VIIPER en el asistente de drivers.</p>
            </div>
          {:else}
            <div class="nxp-grid">
              {#each nx.slots as s, i (s.index)}
                {@const rowFoc = nx.panelRow === i}
                <article
                  class="glass-in nxp-slot"
                  class:att={s.attached}
                  class:cur={rowFoc}
                  data-nxp-row={i}
                  onmouseenter={() => {
                    nx.panelRow = i;
                  }}
                >
                  <div class="nxp-slot-h">
                    <strong>Ranura {s.index + 1}</strong>
                    <span class="nxp-tag" class:ok={s.attached}>{s.attached ? nexusOutLabel(s.currentType) : 'Libre'}</span>
                    {#if s.xinputIndex >= 0}
                      <span class="nxp-tag acc">XInput P{s.xinputIndex + 1}</span>
                    {/if}
                  </div>
                  <div class="nxp-slot-m">
                    <span>Reserva: <b>{s.reserveStatus === 'Permanent' ? 'Permanente' : 'Dinámica'}</b></span>
                    <span>Salida fija: <b>{nexusOutLabel(s.permanentType)}</b></span>
                    {#if s.inputBound}
                      <span>Entrada: <b>{s.inputDisplayName || `Mando ${s.inputSlot + 1}`}</b></span>
                    {/if}
                  </div>
                  <div class="nxp-slot-a">
                    <button
                      type="button"
                      class="nxp-act"
                      class:f={rowFoc && nx.panelCol === 0}
                      onmouseenter={() => { nx.panelRow = i; nx.panelCol = 0; }}
                      onclick={() => {
                        nx.panelRow = i; nx.panelCol = 0;
                        void configureOutputSlot(s.index, {
                          reserveStatus: s.reserveStatus === 'Permanent' ? 'Dynamic' : 'Permanent',
                        });
                      }}
                    >
                      {s.reserveStatus === 'Permanent' ? 'Pasar a dinámica' : 'Fijar permanente'}
                    </button>
                    <button
                      type="button"
                      class="nxp-act"
                      class:f={rowFoc && nx.panelCol === 1}
                      onmouseenter={() => { nx.panelRow = i; nx.panelCol = 1; }}
                      onclick={() => {
                        nx.panelRow = i; nx.panelCol = 1;
                        void configureOutputSlot(s.index, { permanentType: nexusNextOutType(s.permanentType) });
                      }}
                    >
                      Salida: {nexusOutLabel(s.permanentType)}
                    </button>
                    <button
                      type="button"
                      class="nxp-act"
                      class:f={rowFoc && nx.panelCol === 2}
                      class:danger={s.attached}
                      onmouseenter={() => { nx.panelRow = i; nx.panelCol = 2; }}
                      onclick={() => {
                        nx.panelRow = i; nx.panelCol = 2;
                        void configureOutputSlot(s.index, { action: s.attached ? 'unplug' : 'plug' });
                      }}
                    >
                      {s.attached ? 'Desconectar' : 'Conectar'}
                    </button>
                  </div>
                </article>
              {/each}
            </div>
          {/if}
        {:else}
          <div class="nxp-fam">
            {#each NEXUS_FAMILY_KEYS as item, i (item.key)}
              {@const on = nx.deviceOpts?.[item.key] ?? item.defaultOn}
              <button
                type="button"
                class="glass-in nxp-fam-row"
                class:f={nx.panelRow === i}
                data-nxp-row={i}
                onmouseenter={() => (nx.panelRow = i)}
                onclick={() => {
                  nx.panelRow = i;
                  void updateDeviceFamilyOptions({ [item.key]: !on });
                }}
              >
                <span class="nxp-fam-ico">{@html I(item.icon)}</span>
                <span class="nxp-fam-txt">
                  <b>{item.title}</b>
                  <small>{item.desc}</small>
                </span>
                <span class="nxp-sw" class:on aria-hidden="true"><i></i></span>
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
  .nxp-scrim { z-index: 32; }
  .nxp-win {
    position: absolute; left: 24px; top: 24px; width: 1232px; height: 620px;
    --r: var(--r-l); cursor: default;
  }
  .nxp-face {
    position: relative; height: 100%; padding: var(--s-5);
    display: flex; flex-direction: column; gap: var(--s-4);
    background: var(--face-hi); color: var(--ink);
  }

  .nxp-head { display: flex; align-items: center; justify-content: space-between; gap: var(--s-4); }
  .nxp-title { display: flex; align-items: center; gap: var(--s-3); }
  .nxp-ico {
    width: 46px; height: 46px; border-radius: var(--r-m); background: var(--gv); color: var(--on);
    display: grid; place-items: center; flex: none;
    box-shadow: inset 0 1.5px 0 rgba(255, 255, 255, .45);
  }
  .nxp-ico :global(svg) { width: var(--i-l); height: var(--i-l); filter: drop-shadow(0 1px 1.5px rgba(0, 0, 0, .28)); }
  .nxp-title h2 { margin: 0; font: 800 var(--t-2xl)/1.15 var(--round); color: var(--ink); }
  .nxp-title p { margin: 2px 0 0; font: 500 var(--t-s)/1.3 var(--round); color: var(--ink-2); }
  .nxp-badges { display: flex; align-items: center; gap: var(--s-2); flex: none; }

  .nxp-tag {
    display: inline-flex; align-items: center; gap: var(--s-1); height: 26px; padding: 0 var(--s-3);
    border-radius: var(--r-pill); font: 800 var(--t-xs)/1 var(--round); letter-spacing: .04em; text-transform: uppercase;
    background: var(--glass-chip); color: var(--ink-2); box-shadow: inset 0 0 0 1px var(--line); white-space: nowrap;
  }
  .nxp-tag.ok { background: color-mix(in srgb, var(--ok) 18%, var(--tint-base)); color: var(--ok-f); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--ok) 45%, transparent); }
  :global(#stage[data-theme="dark"]) .nxp-tag.ok { color: color-mix(in srgb, var(--ok) 65%, white); }
  .nxp-tag.warn { background: color-mix(in srgb, var(--warn) 24%, var(--tint-base)); color: var(--amk); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--warn) 55%, transparent); }
  .nxp-tag.acc { background: color-mix(in srgb, var(--f1) 14%, var(--tint-base)); color: var(--f1); }
  :global(#stage[data-theme="dark"]) .nxp-tag.acc { color: var(--g1); }

  .nxp-tabs {
    display: flex; align-items: center; gap: var(--s-2);
    padding-bottom: var(--s-3); border-bottom: 1px solid var(--line); flex: none;
  }

  .nxp-body {
    flex: 1; min-height: 0; overflow-y: auto;
    padding: var(--s-1) var(--s-2) var(--s-2) var(--s-1);
  }

  .nxp-skel-list { display: flex; flex-direction: column; gap: var(--s-3); }
  .nxp-sk-card { height: 132px; }

  .nxp-empty { height: 100%; justify-content: center; }

  /* Lista de mandos conectados */
  .nxp-list { display: flex; flex-direction: column; gap: var(--s-3); }
  .nxp-item {
    position: relative; overflow: hidden; padding: var(--s-4) var(--s-5);
    display: flex; flex-direction: column; gap: var(--s-3);
    transition: box-shadow var(--d-2) var(--e-soft);
  }
  .nxp-item.cur {
    box-shadow: inset 0 1px 0 var(--hl-ring), inset 0 0 0 1px color-mix(in srgb, var(--f1) 50%, var(--line));
  }
  .nxp-light {
    position: absolute; left: 0; top: 0; bottom: 0; width: 6px;
    background: var(--pad-light);
    box-shadow: 0 0 18px 2px color-mix(in srgb, var(--pad-light) 65%, transparent);
  }
  .nxp-card-top { display: flex; align-items: center; gap: var(--s-4); padding-left: var(--s-2); }
  .nxp-pad-ico {
    width: 48px; height: 48px; border-radius: var(--r-s); flex: none;
    display: grid; place-items: center;
    background: color-mix(in srgb, var(--v1) 16%, var(--tint-base)); color: var(--f1);
  }
  :global(#stage[data-theme="dark"]) .nxp-pad-ico { color: var(--g1); }
  .nxp-pad-ico :global(svg) { width: var(--i-l); height: var(--i-l); }
  .nxp-id { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: var(--s-2); }
  .nxp-row1, .nxp-row2 { display: flex; flex-wrap: wrap; align-items: center; gap: var(--s-2); }
  .nxp-row1 strong { font: 800 var(--t-xl)/1.15 var(--round); color: var(--ink); }

  .nxp-bat { display: inline-flex; align-items: center; gap: var(--s-2); font: 700 var(--t-m)/1 var(--round); color: var(--ink); }
  .nxp-bat.low { color: var(--bad); }
  .nxp-bat.chg { color: var(--ok); }
  .nxp-bars { display: inline-flex; gap: 3px; align-items: flex-end; height: 14px; }
  .nxp-bars i { width: 4px; height: 100%; border-radius: 2px; background: var(--line-2); display: block; }
  .nxp-bars i.on { background: currentColor; }
  .nxp-meta { font: 500 var(--t-s)/1.2 var(--round); color: var(--ink-2); display: inline-flex; align-items: center; gap: var(--s-1); }
  .nxp-meta b { color: var(--ink); font-weight: 700; }
  .nxp-linked {
    padding: 2px var(--s-2); border-radius: var(--r-pill); font: 800 var(--t-xs)/1.1 var(--round);
    background: color-mix(in srgb, var(--f1) 14%, var(--tint-base)); color: var(--f1);
  }
  :global(#stage[data-theme="dark"]) .nxp-linked { color: var(--g1); }

  .nxp-ctrls {
    display: flex; flex-wrap: wrap; align-items: center; gap: var(--s-2);
    padding: var(--s-2) 0 0 var(--s-2); border-top: 1px solid var(--line);
  }

  .nxp-act {
    height: 36px; padding: 0 var(--s-4); border: 0; border-radius: var(--r-pill);
    background: var(--glass-chip); color: var(--ink);
    box-shadow: inset 0 0 0 1px var(--line);
    font: 700 var(--t-s)/1 var(--round); cursor: pointer; white-space: nowrap;
    transition: transform var(--d-2) var(--e-bounce), box-shadow var(--d-2) var(--e-soft), background var(--d-1) var(--e-soft);
  }
  .nxp-act.on {
    background: color-mix(in srgb, var(--f1) 16%, var(--tint-base)); color: var(--f1);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--f1) 45%, transparent);
  }
  :global(#stage[data-theme="dark"]) .nxp-act.on { color: var(--g1); }
  .nxp-act.danger { color: var(--bad-f); }
  :global(#stage[data-theme="dark"]) .nxp-act.danger { color: color-mix(in srgb, var(--bad) 70%, white); }
  .nxp-act.f, .nxp-act:hover { transform: scale(1.06); box-shadow: var(--ring); z-index: 2; }
  .nxp-act:active { transform: scale(.97); transition-duration: var(--d-1); }

  /* Ranuras virtuales */
  .nxp-grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: var(--s-3); }
  .nxp-slot {
    padding: var(--s-4); display: flex; flex-direction: column; gap: var(--s-3);
    transition: box-shadow var(--d-2) var(--e-soft);
  }
  .nxp-slot.att { box-shadow: inset 0 1px 0 var(--hl-ring), inset 0 0 0 1px color-mix(in srgb, var(--ok) 40%, var(--line)); }
  .nxp-slot.cur { box-shadow: inset 0 1px 0 var(--hl-ring), inset 0 0 0 1px color-mix(in srgb, var(--f1) 55%, var(--line)); }
  .nxp-slot-h, .nxp-slot-m, .nxp-slot-a { display: flex; flex-wrap: wrap; align-items: center; gap: var(--s-2); }
  .nxp-slot-h strong { font: 800 var(--t-l)/1.2 var(--round); color: var(--ink); }
  .nxp-slot-m { font: 500 var(--t-s)/1.3 var(--round); color: var(--ink-2); }
  .nxp-slot-m b { color: var(--ink); font-weight: 700; }

  /* Familias y energía */
  .nxp-fam { display: flex; flex-direction: column; gap: var(--s-2); }
  .nxp-fam-row {
    width: 100%; border: 0; padding: var(--s-3) var(--s-4);
    display: flex; align-items: center; gap: var(--s-3);
    color: var(--ink); font: inherit; text-align: left; cursor: pointer;
    transition: transform var(--d-2) var(--e-bounce), box-shadow var(--d-2) var(--e-soft);
  }
  .nxp-fam-row.f, .nxp-fam-row:hover { transform: scale(1.015); box-shadow: var(--ring), inset 0 1px 0 var(--hl-ring); z-index: 2; }
  .nxp-fam-row:active { transform: scale(.985); transition-duration: var(--d-1); }
  .nxp-fam-ico {
    width: 38px; height: 38px; border-radius: var(--r-s); flex: none;
    display: grid; place-items: center;
    background: color-mix(in srgb, var(--v1) 16%, var(--tint-base)); color: var(--f1);
  }
  :global(#stage[data-theme="dark"]) .nxp-fam-ico { color: var(--g1); }
  .nxp-fam-ico :global(svg) { width: var(--i-m); height: var(--i-m); }
  .nxp-fam-txt { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .nxp-fam-txt b { font: 700 var(--t-l)/1.2 var(--round); color: var(--ink); }
  .nxp-fam-txt small { font: 500 var(--t-s)/1.3 var(--round); color: var(--ink-2); }

  .nxp-sw {
    width: 44px; height: 26px; border-radius: var(--r-pill); background: var(--line-2);
    position: relative; flex: none; transition: background var(--d-2) var(--e-soft);
  }
  .nxp-sw i {
    position: absolute; top: 3px; left: 3px; width: 20px; height: 20px; border-radius: 50%;
    background: var(--tint-base); box-shadow: 0 1px 3px rgba(0, 0, 0, .28);
    transition: translate var(--d-2) var(--e-bounce);
  }
  .nxp-sw.on { background: var(--gf); }
  .nxp-sw.on i { translate: 18px 0; background: var(--on); }
</style>
