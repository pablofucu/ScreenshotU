<script lang="ts">
  // Baldosa y hoja de mando: lista mandos XInput y el DualSense por puente HID/Nexus
  // (Modo nativo directo / PlayStation sin XInput) + modo activo de partida y prueba de vibración.
  import {
    nexusHapticsGet,
    nexusHapticsSet,
    type NexusAudioHaptics,
    type QuickMenuPadSummary,
  } from '../lib/nexus';

  let {
    pads = 0,
    padNexus = null,
    view = 'tile',
    onOpenSheet,
    onRumble,
  }: {
    pads: number;
    padNexus?: QuickMenuPadSummary | null;
    view?: 'tile' | 'sheet';
    onOpenSheet?: () => void;
    onRumble?: (port: number) => void;
  } = $props();

  const ports = [0, 1, 2, 3];
  const connected = $derived(ports.filter((p) => (pads & (1 << p)) !== 0));
  const nexusCtrls = $derived(padNexus?.controllers ?? []);
  const primaryNx = $derived(nexusCtrls[0] ?? null);
  let ah = $state<NexusAudioHaptics | null>(null);
  let ahBusy = $state(false);

  const hapticsProfiles: { id: string; label: string }[] = [
    { id: 'Balanced', label: 'Equilibrado' },
    { id: 'Punchy', label: 'Acción' },
    { id: 'Wide', label: 'Carreras' },
    { id: 'Deep', label: 'Cine' },
  ];

  $effect(() => {
    if (view !== 'sheet' || !padNexus?.sidecarRunning || !primaryNx?.isDualSense) {
      return;
    }
    const slot = primaryNx.slot;
    let alive = true;
    void nexusHapticsGet(slot)
      .then((res) => { if (alive) ah = res; })
      .catch(() => {});
    return () => { alive = false; };
  });

  async function patchHaptics(patch: Partial<NexusAudioHaptics>) {
    if (!ah || ahBusy) return;
    ahBusy = true;
    const next: NexusAudioHaptics = { ...ah, ...patch };
    try {
      ah = await nexusHapticsSet(next);
    } catch {
      ah = next;
    } finally {
      ahBusy = false;
    }
  }

  function nextProfile(cur: string): string {
    const idx = hapticsProfiles.findIndex((p) => p.id === cur);
    return hapticsProfiles[(idx + 1) % hapticsProfiles.length].id;
  }

  function profileLabel(cur: string): string {
    return hapticsProfiles.find((p) => p.id === cur)?.label ?? 'Equilibrado';
  }
  const dsBridge = $derived((!!padNexus?.dualSenseConnected || nexusCtrls.length > 0) && connected.length === 0);
  const hasNexusVirtualXInput = $derived(
    nexusCtrls.some((c) => /x360|xbox/i.test(c.outputType || '')),
  );
  // Si VisorNexusEngine ya muestra el mando físico y su salida virtual X360 en el puerto 0,
  // evitamos duplicar una tarjeta XInput redundante y ocultar puertos vacíos innecesarios.
  const extraXInputPorts = $derived(
    nexusCtrls.length > 0 && hasNexusVirtualXInput
      ? connected.slice(nexusCtrls.length)
      : connected,
  );
  const totalCount = $derived(
    nexusCtrls.length > 0
      ? nexusCtrls.length + extraXInputPorts.length
      : Math.max(connected.length, dsBridge ? 1 : 0),
  );

  function batText(c: { battery: number; batteryBand?: string; charging: boolean; batteryFull: boolean }): string {
    if (c.batteryFull) return '100 %';
    const pct = `${c.battery} %`;
    const base = c.batteryBand ? `${c.batteryBand} · ${pct}` : pct;
    return c.charging ? `${base} · Cargando` : base;
  }

  function batTone(c: { battery: number; charging: boolean; batteryFull: boolean }): '' | 'ok' | 'warn' | 'bad' {
    if (c.charging || c.batteryFull) return 'ok';
    if (c.battery <= 15) return 'bad';
    if (c.battery <= 30) return 'warn';
    return '';
  }

  const modeLabel = $derived.by(() => {
    const m = padNexus?.mode ?? 'idle';
    if (m === 'native') return 'Nativo directo';
    if (m === 'playstation') return 'PlayStation / DSX';
    if (m === 'immersive') return 'Inmersivo';
    if (m === 'reading') return 'Ratón / Lectura';
    return '';
  });

  const connLabel = $derived(
    primaryNx
      ? (primaryNx.connectionType === 'BT' ? 'Bluetooth' : 'USB')
      : padNexus?.dualSenseConnected
        ? (padNexus.connectionType === 'BT' ? 'Bluetooth' : 'USB')
        : '',
  );

  const modeBadge = $derived(
    modeLabel && connLabel ? `${modeLabel} · ${connLabel}` : modeLabel || connLabel,
  );

  const modeNote = $derived.by(() => {
    const m = padNexus?.mode ?? 'idle';
    if (m === 'native') return 'DualSense directo al juego · Visor restaura Nexus al cerrar';
    if (m === 'playstation') return 'Salida virtual DualSense · navegación por puente pad.rs';
    if (m === 'reading') return 'Perfil Visor-Lectura · cursor y scroll sin háptica ni gatillos';
    if (m === 'immersive') return 'Emulación Xbox 360 + Motor Nexus sin doble entrada';
    return padNexus?.sidecarRunning
      ? 'Motor Nexus listo · en reposo fuera de partida'
      : 'Puente de mando disponible';
  });

  const tileSub = $derived.by(() => {
    if (dsBridge) return modeLabel ? `${modeLabel} · puente pad.rs` : 'Puente pad.rs · identificar';
    if (primaryNx) {
      const prof = primaryNx.activeProfile || 'Default';
      return modeLabel ? `${modeLabel} · ${prof}` : `Perfil ${prof} · identificar`;
    }
    return modeLabel ? `${modeLabel} · identificar` : 'Identificar y puertos';
  });

  const ipcStrip = $derived.by(() => {
    if (!padNexus) return null;
    const st = padNexus.recoveryState ?? (padNexus.sidecarRunning ? 'ok' : 'stopped');
    const rec = padNexus.recoveryCount ?? 0;
    const max = padNexus.maxRecoveries ?? 3;
    const lat = padNexus.ipcLatencyMs != null ? `${padNexus.ipcLatencyMs.toFixed(1).replace('.', ',')} ms` : '';
    const ver = padNexus.engineVersion || '1.0.2';
    if (st === 'failed') {
      return {
        tone: 'bad' as const,
        text: 'Sidecar sin respuesta · puente pad.rs sigue activo',
        right: `${rec}/${max}`,
      };
    }
    if (st === 'recovered' || st === 'recovering') {
      return {
        tone: 'warn' as const,
        text: st === 'recovering' ? 'Reconectando motor de mandos…' : 'Sidecar relanzado en segundo plano · mando operativo',
        right: `${rec}/${max}`,
      };
    }
    if (padNexus.sidecarRunning) {
      return {
        tone: 'ok' as const,
        text: `Sidecar VisorNexusEngine ${ver} · doble canal OK`,
        right: lat || '0 caídas',
      };
    }
    return null;
  });
</script>

{#if view === 'tile'}
  <div
    class="glass tile t-pad"
    style="--i:5"
    data-f
    data-id="pad"
    onclick={onOpenSheet}
    onkeydown={(e) => { if (e.key === 'Enter') { e.stopPropagation(); onOpenSheet?.(); } }}
    role="button"
    tabindex="0"
  >
    <div class="lbl">
      <svg class="i" viewBox="0 0 24 24"><path d="M7 7h10a5 5 0 0 1 4.8 6.3l-1 3.7a2.6 2.6 0 0 1-4.4 1.1L14 16h-4l-2.4 2.1a2.6 2.6 0 0 1-4.4-1.1l-1-3.7A5 5 0 0 1 7 7z"/><path d="M8 10v4M6 12h4"/><circle cx="16" cy="11" r=".8"/><circle cx="17.5" cy="13" r=".8"/></svg>
      Mando
      <em>{modeBadge || (totalCount > 0 ? `${totalCount} conectado${totalCount > 1 ? 's' : ''}` : 'Sin mandos')}</em>
    </div>
    <div class="pb" style="margin-top:auto">
      <b class="big">
        {#if totalCount === 0}
          0<small> mandos</small>
        {:else if primaryNx}
          {primaryNx.battery}%<small> {primaryNx.displayName}</small>
        {:else if dsBridge}
          {padNexus?.dualSenseModel || 'DualSense'}
        {:else if connected.length === 1}
          P{connected[0] + 1}<small> conectado</small>
        {:else}
          {connected.length}<small> mandos</small>
        {/if}
      </b>
    </div>
    <div class="sub">
      {#if primaryNx?.lightbarHex}
        <span class="pad-lbdot" style="background:{primaryNx.lightbarHex}"></span>
      {:else}
        <svg class="i" viewBox="0 0 24 24"><path d="M7 7h10a5 5 0 0 1 4.8 6.3l-1 3.7a2.6 2.6 0 0 1-4.4 1.1L14 16h-4l-2.4 2.1a2.6 2.6 0 0 1-4.4-1.1l-1-3.7A5 5 0 0 1 7 7z"/><path d="M8 10v4M6 12h4"/><circle cx="16" cy="11" r=".8"/><circle cx="17.5" cy="13" r=".8"/></svg>
      {/if}
      {tileSub}
    </div>
  </div>
{:else}
  <div class="vpad">
    {#if modeBadge}
      <div class="pad-modebar">
        <span class="pad-mpill" class:idle={!padNexus?.active}>{modeBadge}</span>
        <span class="pad-mnote">{modeNote}</span>
      </div>
    {/if}

    {#if nexusCtrls.length > 0}
      {#each nexusCtrls as c (c.slot)}
        <div class="padcard">
          <div class="padart" style={c.lightbarHex ? `box-shadow: inset 0 0 0 2.5px ${c.lightbarHex}, 0 0 18px -4px ${c.lightbarHex}` : undefined}>
            <svg viewBox="0 0 24 24"><path d="M7 7h10a5 5 0 0 1 4.8 6.3l-1 3.7a2.6 2.6 0 0 1-4.4 1.1L14 16h-4l-2.4 2.1a2.6 2.6 0 0 1-4.4-1.1l-1-3.7A5 5 0 0 1 7 7z"/><path d="M8 10v4M6 12h4"/><circle cx="16" cy="11" r=".8"/><circle cx="17.5" cy="13" r=".8"/></svg>
          </div>
          <div class="padinfo">
            <div class="padhead">
              <b class="big2">{c.displayName}</b>
              <span class="pad-chip" data-tone={batTone(c)}>{batText(c)}</span>
            </div>
            <div class="pad-meta">
              <span class="pad-chip">{c.connectionType === 'BT' ? 'Bluetooth' : 'USB'}</span>
              <span class="pad-chip">Perfil {c.activeProfile || 'Default'}</span>
              <span class="pad-chip">{c.outputType || 'Directo'}</span>
              {#if c.pollRateHz}
                <span class="pad-chip">{c.pollRateHz} Hz</span>
              {/if}
            </div>
          </div>
          <div
            class="btn sm"
            data-f
            data-id="pad-rumble-nx-{c.slot}"
            onclick={() => onRumble?.(255)}
            onkeydown={(e) => { if (e.key === 'Enter') { e.stopPropagation(); onRumble?.(255); } }}
            role="button"
            tabindex="0"
          >
            <svg class="i" viewBox="0 0 24 24"><path d="M7 7h10a5 5 0 0 1 4.8 6.3l-1 3.7a2.6 2.6 0 0 1-4.4 1.1L14 16h-4l-2.4 2.1a2.6 2.6 0 0 1-4.4-1.1l-1-3.7A5 5 0 0 1 7 7z"/><path d="M8 10v4M6 12h4"/><circle cx="16" cy="11" r=".8"/><circle cx="17.5" cy="13" r=".8"/></svg>
            Identificar
          </div>
        </div>
      {/each}
    {:else if dsBridge}
      <div class="padcard">
        <div class="padart">
          <svg viewBox="0 0 24 24"><path d="M7 7h10a5 5 0 0 1 4.8 6.3l-1 3.7a2.6 2.6 0 0 1-4.4 1.1L14 16h-4l-2.4 2.1a2.6 2.6 0 0 1-4.4-1.1l-1-3.7A5 5 0 0 1 7 7z"/><path d="M8 10v4M6 12h4"/><circle cx="16" cy="11" r=".8"/><circle cx="17.5" cy="13" r=".8"/></svg>
        </div>
        <div class="padinfo">
          <div class="padhead">
            <b class="big2">{padNexus?.dualSenseModel || 'DualSense'}</b>
            <span class="pad-chip" data-tone="ok">{connLabel || 'USB'}</span>
          </div>
          <div class="pad-meta">
            <span class="pad-chip">{modeLabel || 'Directo'}</span>
            <span class="pad-chip">Puente pad.rs {padNexus?.bridgeEnabled ? 'activo' : 'pausado'}</span>
          </div>
        </div>
        <div
          class="btn sm"
          data-f
          data-id="pad-rumble-ds"
          onclick={() => onRumble?.(255)}
          onkeydown={(e) => { if (e.key === 'Enter') { e.stopPropagation(); onRumble?.(255); } }}
          role="button"
          tabindex="0"
        >
          <svg class="i" viewBox="0 0 24 24"><path d="M7 7h10a5 5 0 0 1 4.8 6.3l-1 3.7a2.6 2.6 0 0 1-4.4 1.1L14 16h-4l-2.4 2.1a2.6 2.6 0 0 1-4.4-1.1l-1-3.7A5 5 0 0 1 7 7z"/><path d="M8 10v4M6 12h4"/><circle cx="16" cy="11" r=".8"/><circle cx="17.5" cy="13" r=".8"/></svg>
          Identificar
        </div>
      </div>
    {/if}

    {#if nexusCtrls.length > 0}
      {#each extraXInputPorts as p}
        <div class="padcard">
          <div class="padart">
            <svg viewBox="0 0 24 24"><path d="M7 7h10a5 5 0 0 1 4.8 6.3l-1 3.7a2.6 2.6 0 0 1-4.4 1.1L14 16h-4l-2.4 2.1a2.6 2.6 0 0 1-4.4-1.1l-1-3.7A5 5 0 0 1 7 7z"/><path d="M8 10v4M6 12h4"/><circle cx="16" cy="11" r=".8"/><circle cx="17.5" cy="13" r=".8"/></svg>
          </div>
          <div class="padinfo">
            <div class="padhead">
              <b class="big2">Mando {p + 1}</b>
              <span class="pad-chip" data-tone="ok">XInput P{p + 1}</span>
            </div>
            <div class="pad-meta">
              <span class="pad-chip">Puerto XInput {p}</span>
              {#if modeLabel}<span class="pad-chip">{modeLabel}</span>{/if}
            </div>
          </div>
          <div
            class="btn sm"
            data-f
            data-id="pad-rumble-{p}"
            onclick={() => onRumble?.(p)}
            onkeydown={(e) => { if (e.key === 'Enter') { e.stopPropagation(); onRumble?.(p); } }}
            role="button"
            tabindex="0"
          >
            <svg class="i" viewBox="0 0 24 24"><path d="M7 7h10a5 5 0 0 1 4.8 6.3l-1 3.7a2.6 2.6 0 0 1-4.4 1.1L14 16h-4l-2.4 2.1a2.6 2.6 0 0 1-4.4-1.1l-1-3.7A5 5 0 0 1 7 7z"/><path d="M8 10v4M6 12h4"/><circle cx="16" cy="11" r=".8"/><circle cx="17.5" cy="13" r=".8"/></svg>
            Identificar
          </div>
        </div>
      {/each}
    {:else}
      {#each ports as p}
        {#if (pads & (1 << p)) !== 0}
          <div class="padcard">
            <div class="padart">
              <svg viewBox="0 0 24 24"><path d="M7 7h10a5 5 0 0 1 4.8 6.3l-1 3.7a2.6 2.6 0 0 1-4.4 1.1L14 16h-4l-2.4 2.1a2.6 2.6 0 0 1-4.4-1.1l-1-3.7A5 5 0 0 1 7 7z"/><path d="M8 10v4M6 12h4"/><circle cx="16" cy="11" r=".8"/><circle cx="17.5" cy="13" r=".8"/></svg>
            </div>
            <div class="padinfo">
              <div class="padhead">
                <b class="big2">Mando {p + 1}</b>
                <span class="pad-chip" data-tone="ok">Conectado</span>
              </div>
              <div class="pad-meta">
                <span class="pad-chip">Puerto XInput {p}</span>
                {#if modeLabel}<span class="pad-chip">{modeLabel}</span>{/if}
              </div>
            </div>
            <div
              class="btn sm"
              data-f
              data-id="pad-rumble-{p}"
              onclick={() => onRumble?.(p)}
              onkeydown={(e) => { if (e.key === 'Enter') { e.stopPropagation(); onRumble?.(p); } }}
              role="button"
              tabindex="0"
            >
              <svg class="i" viewBox="0 0 24 24"><path d="M7 7h10a5 5 0 0 1 4.8 6.3l-1 3.7a2.6 2.6 0 0 1-4.4 1.1L14 16h-4l-2.4 2.1a2.6 2.6 0 0 1-4.4-1.1l-1-3.7A5 5 0 0 1 7 7z"/><path d="M8 10v4M6 12h4"/><circle cx="16" cy="11" r=".8"/><circle cx="17.5" cy="13" r=".8"/></svg>
              Identificar
            </div>
          </div>
        {:else if !dsBridge}
          <div class="row dim">
            <svg class="i" viewBox="0 0 24 24"><path d="M7 7h10a5 5 0 0 1 4.8 6.3l-1 3.7a2.6 2.6 0 0 1-4.4 1.1L14 16h-4l-2.4 2.1a2.6 2.6 0 0 1-4.4-1.1l-1-3.7A5 5 0 0 1 7 7z"/><path d="M8 10v4M6 12h4"/><circle cx="16" cy="11" r=".8"/><circle cx="17.5" cy="13" r=".8"/></svg>
            <span><b>Mando {p + 1}</b><small>Puerto {p} · no conectado</small></span>
          </div>
        {/if}
      {/each}
    {/if}

    {#if ah && primaryNx?.isDualSense && padNexus?.sidecarRunning}
      <div class="padcard">
        <div class="padinfo">
          <div class="padhead">
            <b class="big2">Audio-a-Háptica HD</b>
            <span class="pad-chip" data-tone={ah.enabled ? 'ok' : ''}>{ah.enabled ? 'Activo' : 'Apagado'}</span>
          </div>
          <div class="pad-meta">
            <span class="pad-chip">{ah.mode === 'Mix' ? 'Mezcla + Rumble' : 'Solo audio'}</span>
            <span class="pad-chip">Perfil {profileLabel(ah.bassFocus)}</span>
            <span class="pad-chip">{ah.gainPercent}%</span>
          </div>
        </div>
        <div style="display:flex;gap:8px;flex-wrap:wrap">
          <div
            class="btn sm"
            data-f
            data-id="pad-ah-toggle"
            onclick={() => void patchHaptics({ enabled: !ah!.enabled })}
            onkeydown={(e) => { if (e.key === 'Enter') { e.stopPropagation(); void patchHaptics({ enabled: !ah!.enabled }); } }}
            role="button"
            tabindex="0"
          >
            {ah.enabled ? 'Apagar' : 'Activar'}
          </div>
          <div
            class="btn sm"
            data-f
            data-id="pad-ah-mode"
            onclick={() => void patchHaptics({ mode: ah!.mode === 'Mix' ? 'Replace' : 'Mix' })}
            onkeydown={(e) => { if (e.key === 'Enter') { e.stopPropagation(); void patchHaptics({ mode: ah!.mode === 'Mix' ? 'Replace' : 'Mix' }); } }}
            role="button"
            tabindex="0"
          >
            {ah.mode === 'Mix' ? 'Mezcla' : 'Solo audio'}
          </div>
          <div
            class="btn sm"
            data-f
            data-id="pad-ah-profile"
            onclick={() => void patchHaptics({ bassFocus: nextProfile(ah!.bassFocus) })}
            onkeydown={(e) => { if (e.key === 'Enter') { e.stopPropagation(); void patchHaptics({ bassFocus: nextProfile(ah!.bassFocus) }); } }}
            role="button"
            tabindex="0"
          >
            {profileLabel(ah.bassFocus)}
          </div>
        </div>
      </div>
    {/if}

    {#if ipcStrip}
      <div class="pad-ipcstrip">
        <span class="pad-ipcleft">
          <span class="pad-ipcdot" class:ok={ipcStrip.tone === 'ok'} class:warn={ipcStrip.tone === 'warn'} class:bad={ipcStrip.tone === 'bad'}></span>
          <span>{ipcStrip.text}</span>
        </span>
        <span class="pad-ipcright">{ipcStrip.right}</span>
      </div>
    {/if}
  </div>
{/if}
