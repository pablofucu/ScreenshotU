<script lang="ts">
  // Panel detallado de control de grabación de frases y motor neural (usado en Overlay y en Reader).
  import type { AnkiState, AudioEngineStatus, AudioSessionDiag, RecentAudioEvent, ReaderLine } from '../lib/novel-types';
  import { audioUrl, demo, fmtSecs } from './util';

  let {
    diag,
    engine,
    anki,
    currentLine,
    compact = false,
    oninstall,
    onextract,
    onrescue,
    onsync,
    onrefresh,
  }: {
    diag: AudioSessionDiag | null;
    engine: AudioEngineStatus | null;
    anki: AnkiState | null;
    currentLine: ReaderLine | null;
    compact?: boolean;
    oninstall: () => void;
    onextract: (lineId: number, force: boolean) => void;
    onrescue: (lineId: number) => void;
    onsync: () => void;
    onrefresh: () => void;
  } = $props();

  let playingLineId = $state<number | null>(null);
  let player = $state<HTMLAudioElement | null>(null);

  const eng = $derived(diag?.engine ?? engine);
  const ring = $derived(diag?.ring ?? null);
  const recent = $derived<RecentAudioEvent[]>(diag?.recent ?? []);
  const pendingTotal = $derived((anki?.queue?.pending ?? 0) + (anki?.queue?.error ?? 0));

  const ringModeLabel = $derived.by(() => {
    if (!ring || !ring.active) return 'Inactivo';
    if (ring.mode === 'process') return `Proceso PID ${ring.pid}`;
    if (ring.mode === 'default') return 'Salida por defecto';
    if (ring.mode === 'starting') return 'Iniciando WASAPI…';
    if (ring.mode === 'error') return 'Error WASAPI';
    return 'Esperando juego';
  });

  const silentWarning = $derived(
    !!ring && ring.active && ring.bufferedSecs > 4 && ring.packets > 20 && ring.nonSilentPackets === 0,
  );

  // 5 barras de señal en vivo escaladas según `ring.levelPct`
  const meterBars = $derived.by(() => {
    const lvl = ring?.active ? (ring.levelPct ?? 0) : 0;
    const weights = [0.55, 0.85, 1.0, 0.78, 0.48];
    return weights.map((w) => Math.max(14, Math.min(100, Math.round(lvl * w))));
  });

  function verdictMeta(ev: RecentAudioEvent): { label: string; tone: 'ok' | 'info' | 'warn' | 'bad' | 'mut' } {
    if (ev.verdict === 'voiced') {
      const pct = ev.score > 0 ? ` · ${Math.round(ev.score * 100)} %` : '';
      return { label: `Voz${pct} · ${fmtSecs(ev.durationMs)}`, tone: 'ok' };
    }
    if (ev.verdict === 'manual') {
      return { label: `Recorte manual · ${fmtSecs(ev.durationMs)}`, tone: 'info' };
    }
    switch (ev.reason) {
      case 'noEngine': return { label: 'Sin motor neural', tone: 'warn' };
      case 'mismatch': return { label: 'Solo música / BGM', tone: 'mut' };
      case 'bleedPrev': return { label: 'Cola frase anterior', tone: 'mut' };
      case 'bleedNext': return { label: 'Audio frase siguiente', tone: 'mut' };
      case 'noSpeech': return { label: 'Sin doblaje', tone: 'mut' };
      case 'expired': return { label: 'Fuera del búfer', tone: 'mut' };
      case 'noSession': return { label: 'Sin sesión activa', tone: 'bad' };
      default: return { label: 'Sin voz', tone: 'mut' };
    }
  }

  function togglePlay(ev: RecentAudioEvent) {
    if (playingLineId === ev.lineId) {
      player?.pause();
      playingLineId = null;
      return;
    }
    const url = audioUrl(ev.lineId, 'clip', ev.atMs);
    if (!url || demo) return;
    player?.pause();
    const a = new Audio(url);
    player = a;
    playingLineId = ev.lineId;
    a.onended = () => { if (playingLineId === ev.lineId) playingLineId = null; };
    a.onerror = () => { if (playingLineId === ev.lineId) playingLineId = null; };
    void a.play().catch(() => { playingLineId = null; });
  }
</script>

<div class="ast-wrap" class:compact>
  <!-- 1. Estado del motor neural en este PC -->
  <section class="ast-card" class:warn={eng && !eng.ready && !eng.installing}>
    <div class="ast-row">
      <div class="ast-ico" class:ok={!!eng?.ready} class:warn={!eng?.ready}>
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <path d="M12 2a3 3 0 0 0-3 3v7a3 3 0 0 0 6 0V5a3 3 0 0 0-3-3z" />
          <path d="M19 10v2a7 7 0 0 1-14 0v-2" />
          <line x1="12" y1="19" x2="12" y2="22" />
        </svg>
      </div>
      <div class="ast-meta">
        <div class="ast-title">
          {#if !eng}
            Motor neural · Comprobando…
          {:else if eng.installing}
            Instalando motor neural · {eng.progress} %
          {:else if eng.ready}
            Motor neural listo ({eng.sizeMb} MB)
          {:else}
            Motor neural sin instalar en este PC
          {/if}
        </div>
        <div class="ast-sub">
          {#if eng?.installing}
            {eng.stage || 'Descargando Silero VAD + SenseVoice…'}
          {:else if eng?.ready}
            Silero VAD v5 + SenseVoice-Small activos en local
          {:else if eng?.error}
            Error: {eng.error}
          {:else}
            Sin este motor (~167 MB) las frases se guardan sin voz.
          {/if}
        </div>
      </div>
      {#if eng && !eng.ready && !eng.installing}
        <button type="button" class="ast-btn primary" onclick={oninstall}>Instalar</button>
      {/if}
    </div>
    {#if eng?.installing}
      <div class="ast-prog"><i style="width:{eng.progress}%"></i></div>
    {/if}
  </section>

  <!-- 2. Telemetría en vivo del búfer WASAPI -->
  <section class="ast-card" class:bad={ring?.mode === 'error' || silentWarning}>
    <div class="ast-row">
      <div class="ast-meter" class:live={!!ring?.active && (ring.levelPct ?? 0) > 6} aria-hidden="true">
        {#each meterBars as h}
          <i style="height:{h}%"></i>
        {/each}
      </div>
      <div class="ast-meta">
        <div class="ast-title">
          Búfer WASAPI · {ringModeLabel}
        </div>
        <div class="ast-sub">
          {#if ring?.lastError}
            {ring.lastError}
          {:else if silentWarning}
            No llega señal de audio desde este proceso (comprueba el volumen del juego).
          {:else if ring?.active}
            {Math.round(ring.bufferedSecs)} s / 180 s en RAM · {ring.nonSilentPackets.toLocaleString('es-ES')} paquetes con señal · {diag?.timelineLines ?? 0} líneas
          {:else}
            El búfer arranca automáticamente al abrir una novela japonesa.
          {/if}
        </div>
      </div>
      <button type="button" class="ast-btn" onclick={onrefresh} title="Actualizar diagnóstico">Refrescar</button>
    </div>

    <div class="ast-bar-acts">
      {#if currentLine}
        <button type="button" class="ast-btn" onclick={() => onextract(currentLine.id, true)}>
          Analizar frase actual
        </button>
        <button type="button" class="ast-btn" onclick={() => onrescue(currentLine.id)}>
          Abrir onda / rescatar
        </button>
      {/if}
      <button type="button" class="ast-btn" class:primary={pendingTotal > 0} onclick={onsync}>
        {#if anki?.clientHost}
          {pendingTotal > 0 ? `Subir ${pendingTotal} a ${anki.clientHost}` : `Sincronizar con ${anki.clientHost}`}
        {:else}
          {pendingTotal > 0 ? `Sincronizar Anki (${pendingTotal})` : 'Sincronizar Anki'}
        {/if}
      </button>
    </div>
  </section>

  <!-- 3. Historial de las últimas extracciones -->
  <section class="ast-hist">
    <div class="ast-hist-head">
      <span>Últimas extracciones de esta sesión ({recent.length})</span>
      {#if diag?.cachedClips}
        <span class="ast-pill ok">{diag.cachedClips} clips listos</span>
      {/if}
    </div>

    {#if recent.length === 0}
      <div class="ast-empty">
        Todavía no se ha analizado ninguna frase en esta sesión. Al pulsar <b>X</b>, <b>+ Frase</b> o <b>Analizar frase actual</b>, verás aquí el veredicto exacto, lo que oyó SenseVoice y podrás reproducir o recortar el audio.
      </div>
    {:else}
      <div class="ast-list">
        {#each recent as ev (ev.lineId)}
          {@const meta = verdictMeta(ev)}
          <article class="ast-ev">
            <div class="ast-ev-top">
              <span class="ast-pill {meta.tone}">{meta.label}</span>
              <span class="ast-sp"></span>
              {#if ev.hasClip}
                <button type="button" class="ast-mini" class:on={playingLineId === ev.lineId} onclick={() => togglePlay(ev)}>
                  {playingLineId === ev.lineId ? 'Parar' : 'Oír'}
                </button>
              {/if}
              {#if ev.reason === 'noEngine' && !eng?.ready && !eng?.installing}
                <button type="button" class="ast-mini warn" onclick={oninstall}>Instalar motor</button>
              {:else if ev.hasWindow}
                <button type="button" class="ast-mini" onclick={() => onrescue(ev.lineId)}>
                  {ev.hasClip ? 'Recortar' : 'Rescatar onda'}
                </button>
              {/if}
            </div>
            <div class="ast-ev-jp" lang="ja">
              {#if ev.who}<span class="ast-who">{ev.who}</span>{/if}
              <span>{ev.text || `Línea #${ev.lineId}`}</span>
            </div>
            {#if ev.transcript}
              <div class="ast-ev-asr">SenseVoice: {ev.transcript}</div>
            {/if}
          </article>
        {/each}
      </div>
    {/if}
  </section>
</div>

<style>
  .ast-wrap {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .ast-card {
    padding: 11px 12px;
    border-radius: var(--r-s, 12px);
    background: var(--glass-in, rgba(255, 255, 255, 0.08));
    box-shadow: inset 0 1px 0 var(--hl-ring, rgba(255, 255, 255, 0.1)), inset 0 0 0 1px var(--line, rgba(160, 175, 200, 0.24));
    display: flex;
    flex-direction: column;
    gap: 9px;
  }
  .ast-card.warn {
    background: color-mix(in srgb, var(--warn, #f2b807) 14%, var(--glass-in, rgba(255, 255, 255, 0.08)));
    box-shadow: inset 0 0 0 1.5px color-mix(in srgb, var(--warn, #f2b807) 68%, transparent);
  }
  .ast-card.bad {
    background: color-mix(in srgb, var(--bad, #e8384f) 13%, var(--glass-in, rgba(255, 255, 255, 0.08)));
    box-shadow: inset 0 0 0 1.5px color-mix(in srgb, var(--bad, #e8384f) 60%, transparent);
  }
  .ast-row {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }
  .ast-ico {
    width: 34px;
    height: 34px;
    border-radius: 10px;
    display: grid;
    place-items: center;
    flex: none;
    background: var(--glass-chip, rgba(255, 255, 255, 0.15));
    color: var(--ink, #e6e9f0);
  }
  .ast-ico.ok {
    background: linear-gradient(135deg, color-mix(in srgb, var(--ok, #3bb54a) 88%, white), var(--ok-f, #27833a));
    color: #fff;
  }
  .ast-ico.warn {
    background: linear-gradient(135deg, color-mix(in srgb, var(--warn, #f2b807) 85%, white), color-mix(in srgb, var(--warn, #f2b807) 75%, black));
    color: var(--on-warn, #2a2204);
  }
  .ast-ico svg {
    width: 17px;
    height: 17px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .ast-meter {
    width: 34px;
    height: 34px;
    padding: 7px 6px;
    border-radius: 10px;
    flex: none;
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 2px;
    background: var(--glass-chip, rgba(255, 255, 255, 0.12));
    box-shadow: inset 0 0 0 1px var(--line, rgba(160, 175, 200, 0.24));
  }
  .ast-meter i {
    flex: 1;
    border-radius: 2px;
    background: var(--ink-3, #8f98a9);
    transition: height 140ms ease, background 180ms ease;
  }
  .ast-meter.live i {
    background: var(--ok, #3bb54a);
  }
  .ast-meta {
    flex: 1;
    min-width: 0;
  }
  .ast-title {
    font: 800 13px/1.25 var(--round, system-ui, sans-serif);
    color: var(--ink, #e6e9f0);
  }
  .ast-sub {
    margin-top: 2px;
    font: 500 12px/1.35 var(--round, system-ui, sans-serif);
    color: var(--ink-2, #b4bccb);
    word-break: break-word;
  }
  .ast-prog {
    height: 6px;
    border-radius: 999px;
    overflow: hidden;
    background: var(--line, rgba(160, 175, 200, 0.25));
  }
  .ast-prog i {
    display: block;
    height: 100%;
    border-radius: 999px;
    background: var(--gf, linear-gradient(90deg, #4878eb, #2b58c8));
    transition: width 220ms ease;
  }
  .ast-bar-acts {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .ast-btn {
    height: 30px;
    padding: 0 11px;
    border: 0;
    border-radius: 999px;
    background: var(--glass-chip, rgba(255, 255, 255, 0.14));
    color: var(--ink, #e6e9f0);
    font: 700 12px/1 var(--round, system-ui, sans-serif);
    box-shadow: inset 0 0 0 1px var(--line, rgba(160, 175, 200, 0.28));
    cursor: pointer;
    flex: none;
  }
  .ast-btn:hover {
    filter: brightness(1.06);
  }
  .ast-btn.primary {
    background: var(--gf, linear-gradient(180deg, #4878eb, #2b58c8));
    color: var(--on, #fff);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.35);
  }
  .ast-hist {
    display: flex;
    flex-direction: column;
    gap: 7px;
  }
  .ast-hist-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font: 800 12.5px/1.2 var(--round, system-ui, sans-serif);
    color: var(--ink-2, #b4bccb);
    padding: 0 2px;
  }
  .ast-empty {
    padding: 12px;
    border-radius: var(--r-s, 12px);
    background: var(--glass-in, rgba(255, 255, 255, 0.06));
    box-shadow: inset 0 0 0 1px var(--line, rgba(160, 175, 200, 0.2));
    font: 500 12.5px/1.45 var(--round, system-ui, sans-serif);
    color: var(--ink-2, #b4bccb);
  }
  .ast-list {
    display: flex;
    flex-direction: column;
    gap: 7px;
  }
  .ast-ev {
    padding: 9px 11px;
    border-radius: var(--r-s, 12px);
    background: var(--glass-in, rgba(255, 255, 255, 0.06));
    box-shadow: inset 0 0 0 1px var(--line, rgba(160, 175, 200, 0.22));
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .ast-ev-top {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
  .ast-sp {
    flex: 1;
  }
  .ast-pill {
    display: inline-flex;
    align-items: center;
    padding: 3px 8px;
    border-radius: 999px;
    font: 700 11.5px/1.1 var(--round, system-ui, sans-serif);
    background: var(--glass-chip, rgba(255, 255, 255, 0.12));
    color: var(--ink-2, #b4bccb);
    box-shadow: inset 0 0 0 1px var(--line, rgba(160, 175, 200, 0.24));
  }
  .ast-pill.ok {
    background: color-mix(in srgb, var(--ok, #3bb54a) 20%, transparent);
    color: var(--ok-f, #27833a);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--ok, #3bb54a) 50%, transparent);
  }
  :global([data-theme='dark']) .ast-pill.ok,
  :global(.ov-root[data-theme='dark']) .ast-pill.ok {
    color: #79ec89;
  }
  .ast-pill.info {
    background: color-mix(in srgb, var(--f1, #3f63e0) 18%, transparent);
    color: var(--f1, #3f63e0);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--f1, #3f63e0) 45%, transparent);
  }
  .ast-pill.warn {
    background: color-mix(in srgb, var(--warn, #f2b807) 26%, transparent);
    color: var(--ink, #3a414e);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--warn, #f2b807) 68%, transparent);
  }
  .ast-pill.bad {
    background: color-mix(in srgb, var(--bad, #e8384f) 20%, transparent);
    color: var(--bad, #e8384f);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--bad, #e8384f) 50%, transparent);
  }
  .ast-mini {
    height: 24px;
    padding: 0 9px;
    border: 0;
    border-radius: 999px;
    background: var(--glass-chip, rgba(255, 255, 255, 0.14));
    color: var(--ink, #e6e9f0);
    font: 700 11.5px/1 var(--round, system-ui, sans-serif);
    box-shadow: inset 0 0 0 1px var(--line, rgba(160, 175, 200, 0.28));
    cursor: pointer;
  }
  .ast-mini.on {
    background: var(--gf, linear-gradient(180deg, #4878eb, #2b58c8));
    color: #fff;
  }
  .ast-mini.warn {
    background: color-mix(in srgb, var(--warn, #f2b807) 28%, var(--glass-chip, rgba(255, 255, 255, 0.14)));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--warn, #f2b807) 75%, transparent);
  }
  .ast-ev-jp {
    font: 700 13.5px/1.35 var(--round, system-ui, sans-serif);
    color: var(--ink, #e6e9f0);
    display: flex;
    align-items: baseline;
    gap: 6px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .ast-who {
    font-size: 11.5px;
    font-weight: 800;
    color: var(--f1, #628eff);
    flex: none;
  }
  .ast-ev-asr {
    font: 500 11.5px/1.3 var(--round, system-ui, sans-serif);
    color: var(--ink-2, #b4bccb);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
