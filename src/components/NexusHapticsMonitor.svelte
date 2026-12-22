<script lang="ts">
  // Monitor en tiempo real de toda la cadena Audio-a-Háptica + Rumble + Transporte BT.
  import { invoke } from '@tauri-apps/api/core';
  import { isTauriRuntime, nexusHapticsTelemetry, nexusStart, nexusStop, type NexusHapticsTelemetry } from '../lib/nexus';
  import { testAudioHaptics, testGripRumble } from '../lib/nexus.svelte';

  let { slot = 0, autoStart = false }: { slot?: number; autoStart?: boolean } = $props();

  let live = $state(false);
  let data = $state<NexusHapticsTelemetry | null>(null);
  let err = $state('');
  let peakInputHold = $state(0);
  let peakOutputHold = $state(0);
  let copied = $state(false);
  let rawBtBusy = $state(false);
  let rawBtMsg = $state('');

  async function testRawBt032() {
    if (rawBtBusy) return;
    rawBtBusy = true;
    const wasLive = live;
    live = false;
    rawBtMsg = 'Parando Nexus para enviar 0x32 directo...';
    try {
      await nexusStop();
      await new Promise((r) => setTimeout(r, 900));
      rawBtMsg = 'Enviando patrón BT 0x32 (izq 150 Hz -> der 150 Hz -> barrido)...';
      await invoke('bt_haptics_test_pattern');
      await new Promise((r) => setTimeout(r, 2200));
      rawBtMsg = 'Patrón 0x32 enviado. Reiniciando Nexus...';
    } catch (e) {
      rawBtMsg = `Error 0x32: ${String(e)}`;
    } finally {
      try { await nexusStart(); } catch { /* ignore */ }
      live = wasLive;
      rawBtBusy = false;
    }
  }

  $effect(() => {
    if (autoStart) live = true;
  });

  $effect(() => {
    const curSlot = slot;
    if (!live || !isTauriRuntime()) return;
    let alive = true;
    let busy = false;
    const poll = async () => {
      if (!alive || busy) return;
      busy = true;
      try {
        const res = await nexusHapticsTelemetry(curSlot);
        if (!alive) return;
        data = res;
        err = '';
        if (res.inputPeak > peakInputHold) peakInputHold = res.inputPeak;
        if (res.outputPeak > peakOutputHold) peakOutputHold = res.outputPeak;
      } catch (e) {
        if (alive) err = String(e);
      } finally {
        busy = false;
      }
    };
    void poll();
    const id = window.setInterval(() => void poll(), 65);
    return () => {
      alive = false;
      window.clearInterval(id);
    };
  });

  function resetPeaks() {
    peakInputHold = 0;
    peakOutputHold = 0;
  }

  function pct(v: number): number {
    return Math.max(0, Math.min(100, Math.round(v * 100)));
  }

  async function copySnapshot() {
    if (!data) return;
    const d = data;
    const text = [
      `[Háptica Mando ${d.slot + 1}] ${d.connected ? `${d.deviceName} (${d.connectionType})` : 'Sin mando'} · motor=${d.engineRunning ? 'ON' : 'OFF'}`,
      `Estado: enabled=${d.enabled} runtime=${d.runtimeOpen} active=${d.active} msg="${d.statusMessage}"`,
      `Perfil: mode=${d.mode} source=${d.source} (${d.sourceDisplayName || '-'}) bass=${d.bassFocus} resp=${d.response} gain=${d.gainPercent}% L/R=${d.leftStrengthPercent}/${d.rightStrengthPercent}% spk=${d.streamToSpeaker}`,
      `WASAPI: ${d.captureSampleRate}Hz ${d.captureChannels}ch | inPeak=${pct(d.inputPeak)}% (hold ${pct(peakInputHold)}%) | pkts=${d.capturedPackets} nonSilent=${d.capturedNonSilentPackets} q=${d.queuedFrames} underruns=${d.underruns}`,
      `DSP: ${d.dspEngine} (rust=${d.nativeDspLoaded}) | outPeak=${pct(d.outputPeak)}% (hold ${pct(peakOutputHold)}%) | lastMag=${d.lastFrameMagnitude}/127 maxMag=${d.maxCapturedMagnitude}/127 | DTX audio=${d.dtxAudioBlocks} flush=${d.dtxZeroFlushBlocks} idle=${d.dtxIdleBlocks}`,
      `Rumble juego: heavy=${d.rumbleHeavy}/255 light=${d.rumbleLight}/255 | carrierMixes=${d.gameCarrierMixes} misses=${d.gameCarrierMisses} deferrals=${d.carrierDeferrals}`,
      `BT/Pacer: ready=${d.bluetoothTransportReady} pacer=${d.btPacerActive} bp=${d.btBackpressured} spkClk=${d.btSpeakerClockActive} | writes=${d.standaloneWrites} fail=${d.standaloneWriteFailures} | rtQ=${d.pacerRealtimePending} rtPres=${d.pacerRealtimePresented} repPres=${d.pacerPresentedReports} repRej=${d.pacerRejectedReports} hidOk=${d.btWriterCompletedReports} hidDrop=${d.btWriterDroppedReports}`,
      `BT status: "${d.lastBtStatus}" | pacerErr: "${d.pacerLastError || 'none'}" | usbFrames=${d.usbFramesQueued}`,
      d.lastTestResult ? `Último test: ${d.lastTestResult}` : '',
    ].filter(Boolean).join('\n');
    try {
      await navigator.clipboard.writeText(text);
      copied = true;
      window.setTimeout(() => { copied = false; }, 1600);
    } catch {
      /* ignore */
    }
  }
</script>

<div class="nxm-card nxhm">
  <div class="nxm-card-title">
    <div>
      <h3>Monitor háptico en tiempo real</h3>
      <p class="nxm-muted">Valores en vivo de captura de audio, DSP, rumble del juego y transporte Bluetooth (~15 Hz).</p>
    </div>
    <div class="nxm-chips">
      <button type="button" class="nxm-btn sm" class:acc={live} onclick={() => { live = !live; }}>
        {live ? 'Pausar monitor' : 'Activar monitor'}
      </button>
      {#if data}
        <button type="button" class="nxm-btn sm" onclick={resetPeaks}>Reset picos</button>
        <button type="button" class="nxm-btn sm" class:on={copied} onclick={() => void copySnapshot()}>
          {copied ? 'Copiado' : 'Copiar datos'}
        </button>
      {/if}
    </div>
  </div>

  {#if !live && !data}
    <p class="nxm-muted">Pulsa «Activar monitor» para inspeccionar en tiempo real dónde se genera o se corta la vibración.</p>
  {:else if err}
    <div class="nxm-notice warn">No se pudo leer la telemetría: {err}</div>
  {:else if data}
    {@const d = data}
    <!-- Cabecera de estado -->
    <div class="nxm-chips nxhm-tags">
      <span class="nxm-tag" class:ok={d.connected}>
        {d.connected ? `${d.deviceName} · ${d.connectionType}` : 'Sin mando'}
      </span>
      <span class="nxm-tag" class:ok={d.active} class:warn={d.enabled && !d.active}>
        {d.active ? 'Háptica activa' : d.enabled ? 'Habilitada (inactiva)' : 'Desactivada'}
      </span>
      <span class="nxm-tag" class:ok={d.nativeDspLoaded} class:warn={!d.nativeDspLoaded && d.runtimeOpen}>
        DSP: {d.dspEngine}
      </span>
      {#if d.connectionType === 'BT'}
        <span class="nxm-tag" class:ok={d.bluetoothTransportReady} class:warn={!d.bluetoothTransportReady}>
          BT {d.bluetoothTransportReady ? 'listo' : 'NO listo'}
        </span>
        <span class="nxm-tag" class:ok={d.btPacerActive}>Pacer {d.btPacerActive ? 'ON' : 'OFF'}</span>
        {#if d.btBackpressured}
          <span class="nxm-tag warn">Backpressure</span>
        {/if}
        {#if d.btSpeakerClockActive}
          <span class="nxm-tag acc">Speaker clock</span>
        {/if}
      {/if}
    </div>

    <div class="nxhm-status-line">{d.statusMessage}</div>

    <!-- Barras en tiempo real -->
    <div class="nxm-g2">
      <div class="nxm-subbox">
        <div class="nxm-meter">
          <div class="nxm-field-lbl">
            <span>1. Audio entrante (WASAPI)</span>
            <b>{pct(d.inputPeak)}% (máx {pct(peakInputHold)}%)</b>
          </div>
          <div class="nxm-meter-bar"><i style="width:{pct(d.inputPeak)}%"></i></div>
        </div>
        <div class="nxhm-kv">
          <span>Fuente</span><b>{d.source} · {d.sourceDisplayName || '—'}</b>
          <span>Formato</span><b>{d.captureSampleRate > 0 ? `${d.captureSampleRate} Hz · ${d.captureChannels} ch` : 'Sin abrir'}</b>
          <span>Paquetes</span><b>{d.capturedPackets} total · {d.capturedNonSilentPackets} con señal</b>
          <span>Cola / Underruns</span><b>{d.queuedFrames} / {d.underruns}</b>
        </div>
      </div>

      <div class="nxm-subbox">
        <div class="nxm-meter">
          <div class="nxm-field-lbl">
            <span>2. Salida DSP (3 kHz i8)</span>
            <b>{pct(d.outputPeak)}% · {d.lastFrameMagnitude}/127 (máx {d.maxCapturedMagnitude})</b>
          </div>
          <div class="nxm-meter-bar"><i style="width:{Math.max(pct(d.outputPeak), Math.round((d.lastFrameMagnitude / 127) * 100))}%"></i></div>
        </div>
        <div class="nxm-g2-tight">
          <div class="nxm-meter">
            <div class="nxm-field-lbl"><span>Rumble Heavy</span><b>{d.rumbleHeavy}</b></div>
            <div class="nxm-meter-bar"><i style="width:{Math.round((d.rumbleHeavy / 255) * 100)}%"></i></div>
          </div>
          <div class="nxm-meter">
            <div class="nxm-field-lbl"><span>Rumble Light</span><b>{d.rumbleLight}</b></div>
            <div class="nxm-meter-bar"><i style="width:{Math.round((d.rumbleLight / 255) * 100)}%"></i></div>
          </div>
        </div>
        <div class="nxhm-kv">
          <span>Ajuste</span><b>{d.mode} · {d.bassFocus} · {d.gainPercent}% (L{d.leftStrengthPercent}/R{d.rightStrengthPercent})</b>
          <span>DTX (Rust)</span><b>Audio {d.dtxAudioBlocks} · Flush {d.dtxZeroFlushBlocks} · Idle {d.dtxIdleBlocks}</b>
        </div>
      </div>
    </div>

    <!-- Transporte BT / USB -->
    <div class="nxm-subbox">
      <div class="nxhm-kv nxhm-kv-wide">
        <span>Escrituras hápticas</span><b>{d.standaloneWrites} ok · {d.standaloneWriteFailures} fallos · {d.carrierDeferrals} diferidos</b>
        <span>Mezcla carrier juego</span><b>{d.gameCarrierMixes} mezclas · {d.gameCarrierMisses} misses</b>
        <span>Pacer BT (3 kHz)</span><b>cola RT {d.pacerRealtimePending} · presentados RT {d.pacerRealtimePresented} · informes {d.pacerPresentedReports} ok / {d.pacerRejectedReports} rej</b>
        <span>Writer HID BT</span><b>completados {d.btWriterCompletedReports} · descartados {d.btWriterDroppedReports}</b>
        <span>Estado BT</span><b>{d.lastBtStatus || '—'}</b>
        {#if d.pacerLastError}
          <span>Último error pacer</span><b class="nxhm-warn-txt">{d.pacerLastError}</b>
        {/if}
        {#if d.connectionType === 'USB'}
          <span>Frames USB</span><b>{d.usbFramesQueued}</b>
        {/if}
      </div>
    </div>

    <!-- Pruebas rápidas A/B -->
    <div class="nxm-chips">
      <button type="button" class="nxm-btn sm acc" onclick={() => void testAudioHaptics()}>Probar señal háptica HD (3 s)</button>
      <button type="button" class="nxm-btn sm" onclick={() => void testGripRumble()}>Probar vibración HID clásica (3 s)</button>
      <button type="button" class="nxm-btn sm" disabled={rawBtBusy} onclick={() => void testRawBt032()}>
        {rawBtBusy ? 'Probando 0x32...' : 'Test directo BT 0x32 (sin Nexus)'}
      </button>
      {#if d.signalPreviewActive}
        <span class="nxm-tag acc">Inyectando tono de prueba...</span>
      {/if}
    </div>
    {#if rawBtMsg}
      <div class="nxhm-status-line">{rawBtMsg}</div>
    {/if}
  {/if}
</div>

<style>
  .nxhm {
    display: flex;
    flex-direction: column;
    gap: var(--s-3);
  }
  .nxhm-tags {
    flex-wrap: wrap;
  }
  .nxhm-status-line {
    font: 600 var(--t-s)/1.4 ui-monospace, Consolas, monospace;
    color: var(--ink-2);
    overflow-wrap: anywhere;
    padding: var(--s-2) var(--s-3);
    border-radius: var(--r-s);
    background: var(--face);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .nxhm-kv {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 4px var(--s-3);
    font-size: var(--t-s);
    color: var(--ink-3);
    margin-top: var(--s-2);
  }
  .nxhm-kv b {
    color: var(--ink-2);
    font-family: ui-monospace, Consolas, monospace;
    font-weight: 600;
    word-break: break-word;
  }
  .nxhm-kv-wide {
    margin-top: 0;
  }
  .nxhm-warn-txt {
    color: var(--amk) !important;
  }
</style>
