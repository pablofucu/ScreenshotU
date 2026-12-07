<script lang="ts">
  // Baldosa y hoja de rendimiento: FPS (base → gen), 1 % bajos, frametime, estado/control de Frame Generation,
  // HUD nativo fijado en esquina y gráficas en vivo de CPU y GPU.
  import type { HudCorner, HudDensity, HudState, PartidaStatus } from '../lib/types';
  import type { PerfState } from './data';

  let {
    perf = null,
    hud = null,
    partida = null,
    paused = false,
    view = 'tile',
    onOpenSheet,
    onToggleHud,
    onChangeHudPrefs,
    onFgToggle,
    onFgRetry,
  }: {
    perf: PerfState | null;
    hud?: HudState | null;
    partida?: PartidaStatus | null;
    paused?: boolean;
    view?: 'tile' | 'sheet';
    onOpenSheet?: () => void;
    onToggleHud?: () => void;
    onChangeHudPrefs?: (corner: HudCorner, density: HudDensity) => void;
    onFgToggle?: () => void;
    onFgRetry?: () => void;
  } = $props();

  const CORNERS: Array<{ id: HudCorner; label: string }> = [
    { id: 'topLeft', label: 'Arriba izq.' },
    { id: 'topRight', label: 'Arriba der.' },
    { id: 'bottomLeft', label: 'Abajo izq.' },
    { id: 'bottomRight', label: 'Abajo der.' },
  ];

  const partidaLine = $derived.by(() => {
    if (!partida?.active) return '';
    const parts: string[] = [];
    if (partida.wallpaperStopped) parts.push('Wallpaper detenido');
    if (partida.pausedApps > 0) parts.push(`${partida.pausedApps} en pausa`);
    if (partida.closedApps > 0) parts.push(`${partida.closedApps} ${partida.closedApps === 1 ? 'cerrado' : 'cerrados'}`);
    if (partida.loweredApps > 0) parts.push(`${partida.loweredApps} en segundo plano`);
    if (partida.freedMb >= 1024) parts.push(`${(partida.freedMb / 1024).toFixed(1).replace('.', ',')} GB libres`);
    else if (partida.freedMb > 0) parts.push(`${partida.freedMb} MB libres`);
    return parts.join(' · ');
  });

  const lastVal = (arr: number[]) => (arr.length > 0 ? Math.round(arr[arr.length - 1]) : 0);
  const avgVal = (arr: number[]) => (arr.length > 0 ? Math.round(arr.reduce((a, b) => a + b, 0) / arr.length) : 0);
  const maxVal = (arr: number[]) => (arr.length > 0 ? Math.round(Math.max(...arr)) : 0);

  const toGb = (v: number) => (v > 1024 ? v / 1_073_741_824 : v);
  const fmtDec = (v: number, digits = 1) => v.toFixed(digits).replace('.', ',');

  const isMultiplying = $derived.by(() => {
    if (!perf || perf.fpsGame == null || perf.fpsOutput == null) return false;
    return perf.fpsGame >= 5 && perf.fpsOutput >= perf.fpsGame * 1.15;
  });

  const fpsHeadline = $derived.by(() => {
    if (!perf) return null;
    if (isMultiplying && perf.fpsGame != null && perf.fpsOutput != null) {
      return `${Math.round(perf.fpsGame)} → ${Math.round(perf.fpsOutput)}`;
    }
    const v = perf.fpsOutput ?? perf.fpsGame;
    return v != null && v >= 1 ? `${Math.round(v)}` : null;
  });

  const fgActiveInfo = $derived(perf?.fg && perf.fg.engine !== 'off' ? perf.fg : null);

  const fgTone = $derived.by((): 'ok' | 'warn' | 'err' | 'idle' => {
    if (!fgActiveInfo) return 'idle';
    if (fgActiveInfo.healthStatus === 'failed') return 'err';
    if (fgActiveInfo.healthStatus === 'warning') return 'warn';
    if (fgActiveInfo.active) return 'ok';
    if (fgActiveInfo.phase === 'blockedFse' || fgActiveInfo.phase === 'blockedUipi' || fgActiveInfo.phase === 'failed') {
      return 'err';
    }
    return 'idle';
  });

  const showTileStrip = $derived(
    fpsHeadline !== null || fgActiveInfo !== null || (hud?.pinned ?? false)
  );

  function makeChartPaths(arr: number[], w: number, h: number) {
    if (!arr || arr.length < 2) {
      return { line: `M0 ${h - 4} L${w} ${h - 4}`, area: `M0 ${h - 4} L${w} ${h - 4} L${w} ${h} L0 ${h} Z` };
    }
    const st = w / (arr.length - 1);
    let d = '';
    arr.forEach((v, i) => {
      const clamped = Math.max(0, Math.min(100, v));
      const y = h - 4 - (clamped / 100) * (h - 8);
      d += (i === 0 ? 'M' : 'L') + (i * st).toFixed(1) + ' ' + y.toFixed(1);
    });
    return {
      line: d,
      area: d + ` L${w} ${h} L0 ${h} Z`,
    };
  }

  const tileChartH = $derived(showTileStrip ? 50 : 72);
  const cpuChartTile = $derived(perf ? makeChartPaths(perf.cpu, 240, tileChartH) : null);
  const gpuChartTile = $derived(perf ? makeChartPaths(perf.gpu, 240, tileChartH) : null);
  const cpuChartSheet = $derived(perf ? makeChartPaths(perf.cpu, 480, 120) : null);
  const gpuChartSheet = $derived(perf ? makeChartPaths(perf.gpu, 480, 120) : null);
</script>

{#if view === 'tile'}
  <div
    class="glass tile t-perf"
    style="--i:0"
    data-f
    data-id="perf"
    onclick={onOpenSheet}
    onkeydown={(e) => { if (e.key === 'Enter') onOpenSheet?.(); }}
    role="button"
    tabindex="0"
  >
    <div class="lbl">
      <svg class="i" viewBox="0 0 24 24"><path d="M13 2L4 14h7l-1 8 9-12h-7z"/></svg>
      Rendimiento
      <em>{partidaLine || 'en vivo'}</em>
    </div>
    {#if !perf}
      <div class="ach-empty">Midiendo…</div>
    {:else}
      {#if showTileStrip}
        <div class="pf-strip">
          <div class="pf-fps-mini">
            <b>{fpsHeadline ?? '—'}</b>
            <span>FPS</span>
            {#if perf.frametimeMs != null}
              <small>{fmtDec(perf.frametimeMs)} ms</small>
            {/if}
            {#if perf.fpsLow1pct != null}
              <small>1 % {Math.round(perf.fpsLow1pct)}</small>
            {/if}
          </div>
          <div class="pf-tags">
            {#if fgActiveInfo}
              <span class="pf-pill {fgTone}">
                <i class="pf-dot {fgTone}"></i>
                {fgActiveInfo.engineLabel}{fgActiveInfo.modeLabel ? ` · ${fgActiveInfo.modeLabel}` : ''}
              </span>
            {/if}
            {#if hud?.pinned}
              <span class="pf-pill hud">HUD</span>
            {/if}
          </div>
        </div>
      {/if}
      <div class="pp">
        <div>
          <div class="pv">
            <span>CPU</span>
            <b>{lastVal(perf.cpu)}</b>%
            <em>{perf.cpuName.split(' ')[0] || 'CPU'}</em>
          </div>
          {#if cpuChartTile}
            <svg class="ch" viewBox="0 0 240 {tileChartH}" preserveAspectRatio="none" style="height:{tileChartH}px">
              <defs>
                <linearGradient id="c_t_cpu_g" x1="0" y1="0" x2="1" y2="0">
                  <stop offset="0%" style="stop-color:var(--arc-rojo)"/>
                  <stop offset="17%" style="stop-color:var(--arc-naranja)"/>
                  <stop offset="33%" style="stop-color:var(--arc-amarillo)"/>
                  <stop offset="50%" style="stop-color:var(--arc-verde)"/>
                  <stop offset="67%" style="stop-color:var(--arc-azul)"/>
                  <stop offset="83%" style="stop-color:var(--arc-anil)"/>
                  <stop offset="100%" style="stop-color:var(--arc-violeta)"/>
                </linearGradient>
              </defs>
              <path class="af" fill="url(#c_t_cpu_g)" fill-opacity="0.18" d={cpuChartTile.area}/>
              <path class="ln" stroke="url(#c_t_cpu_g)" d={cpuChartTile.line}/>
            </svg>
          {/if}
        </div>
        <div>
          <div class="pv">
            <span>GPU</span>
            <b>{lastVal(perf.gpu)}</b>%
            <em>{perf.gpuTemp != null ? `${perf.gpuTemp} °C` : 'GPU'}</em>
          </div>
          {#if gpuChartTile}
            <svg class="ch" viewBox="0 0 240 {tileChartH}" preserveAspectRatio="none" style="height:{tileChartH}px">
              <defs>
                <linearGradient id="c_t_gpu_g" x1="0" y1="0" x2="1" y2="0">
                  <stop offset="0%" style="stop-color:var(--arc-rojo)"/>
                  <stop offset="17%" style="stop-color:var(--arc-naranja)"/>
                  <stop offset="33%" style="stop-color:var(--arc-amarillo)"/>
                  <stop offset="50%" style="stop-color:var(--arc-verde)"/>
                  <stop offset="67%" style="stop-color:var(--arc-azul)"/>
                  <stop offset="83%" style="stop-color:var(--arc-anil)"/>
                  <stop offset="100%" style="stop-color:var(--arc-violeta)"/>
                </linearGradient>
              </defs>
              <path class="af" fill="url(#c_t_gpu_g)" fill-opacity="0.18" d={gpuChartTile.area}/>
              <path class="ln" stroke="url(#c_t_gpu_g)" d={gpuChartTile.line}/>
            </svg>
          {/if}
        </div>
      </div>
    {/if}
  </div>
{:else}
  {#if !perf}
    <div class="ach-empty" style="font-size:var(--t-l);text-align:center;padding:40px">Midiendo…</div>
  {:else}
    <div class="vperf">
      <!-- Telemetría FPS en tiempo real -->
      <div class="pblk pblk-wide">
        <div class="pf-metrics">
          <div class="pf-stat">
            <span class="pf-k">{isMultiplying ? 'FPS (base → gen)' : 'FPS'}</span>
            <b class="pf-v">{fpsHeadline ?? '—'}</b>
            <small class="pf-s">
              {#if perf.telemetrySource === 'etw'}
                ETW nativo
              {:else if perf.telemetrySource === 'presentmon'}
                PresentMon
              {:else}
                Sin datos todavía
              {/if}
            </small>
          </div>
          <div class="pf-stat">
            <span class="pf-k">1 % bajos</span>
            <b class="pf-v">{perf.fpsLow1pct != null ? Math.round(perf.fpsLow1pct) : '—'}</b>
            <small class="pf-s">estabilidad</small>
          </div>
          <div class="pf-stat">
            <span class="pf-k">Frametime</span>
            <b class="pf-v">{perf.frametimeMs != null ? `${fmtDec(perf.frametimeMs)}` : '—'}<small> ms</small></b>
            <small class="pf-s">entre fotogramas</small>
          </div>
          <div class="pf-stat">
            <span class="pf-k">VRAM</span>
            <b class="pf-v">
              {#if perf.vramUsed != null && perf.vramTotal != null}
                {fmtDec(toGb(perf.vramUsed))}<small> / {toGb(perf.vramTotal).toFixed(0)} GB</small>
              {:else}
                —
              {/if}
            </b>
            <small class="pf-s">
              {#if perf.gpuTemp != null}{perf.gpuTemp} °C{/if}
              {#if perf.gpuTemp != null && perf.vramBudget != null} · {/if}
              {#if perf.vramBudget != null}Límite {fmtDec(toGb(perf.vramBudget))} GB{/if}
            </small>
          </div>
        </div>

        {#if fgActiveInfo}
          <div class="pf-fg-bar">
            <div class="pf-fg-info">
              <span class="pf-pill {fgTone}">
                <i class="pf-dot {fgTone}"></i>
                {fgActiveInfo.engineLabel}
              </span>
              <span class="pf-fg-status">{fgActiveInfo.statusText}</span>
              {#if fgActiveInfo.healthSummary}
                <span class="pf-fg-warn">{fgActiveInfo.healthSummary}</span>
              {/if}
            </div>
            <div class="pf-fg-actions">
              {#if fgActiveInfo.canToggle}
                <div
                  class="btn sm"
                  data-f
                  data-id="fg-toggle"
                  onclick={() => onFgToggle?.()}
                  onkeydown={(e) => { if (e.key === 'Enter') onFgToggle?.(); }}
                  role="button"
                  tabindex="0"
                >
                  <svg class="i" viewBox="0 0 24 24"><path d="M12 3v9"/><path d="M7.05 6.05a7 7 0 1 0 9.9 0"/></svg>
                  {fgActiveInfo.active ? 'Desactivar LS' : 'Activar LS'}
                </div>
              {/if}
              {#if fgActiveInfo.canRetry}
                <div
                  class="btn sm"
                  data-f
                  data-id="fg-retry"
                  onclick={() => onFgRetry?.()}
                  onkeydown={(e) => { if (e.key === 'Enter') onFgRetry?.(); }}
                  role="button"
                  tabindex="0"
                >
                  <svg class="i" viewBox="0 0 24 24"><path d="M21 12a9 9 0 1 1-3-6.7L21 8"/><path d="M21 3v5h-5"/></svg>
                  Reintentar
                </div>
              {/if}
            </div>
          </div>
        {/if}

        <!-- HUD nativo fijado en esquina -->
        {#if hud}
          <div class="pf-hud-bar">
            <div class="pf-hud-head">
              <div
                class="btn sm pf-hud-pin"
                class:on={hud.pinned}
                data-f
                data-id="hud-pin"
                onclick={() => onToggleHud?.()}
                onkeydown={(e) => { if (e.key === 'Enter') onToggleHud?.(); }}
                role="button"
                tabindex="0"
              >
                <svg class="i" viewBox="0 0 24 24"><rect x="3" y="4" width="18" height="14" rx="2"/><rect x="5.5" y="6.5" width="6" height="4" rx="1"/><path d="M8 20h8"/></svg>
                {hud.pinned ? 'Quitar HUD de pantalla' : 'Fijar HUD en pantalla'}
              </div>

              <div class="pf-hud-group" role="group" aria-label="Densidad del HUD">
                <div
                  class="qchip"
                  class:on={hud.density === 'compact'}
                  data-f
                  data-id="hud-dens-compact"
                  onclick={() => onChangeHudPrefs?.(hud.corner, 'compact')}
                  onkeydown={(e) => { if (e.key === 'Enter') onChangeHudPrefs?.(hud.corner, 'compact'); }}
                  role="button"
                  tabindex="0"
                >
                  Compacto
                </div>
                <div
                  class="qchip"
                  class:on={hud.density === 'full'}
                  data-f
                  data-id="hud-dens-full"
                  onclick={() => onChangeHudPrefs?.(hud.corner, 'full')}
                  onkeydown={(e) => { if (e.key === 'Enter') onChangeHudPrefs?.(hud.corner, 'full'); }}
                  role="button"
                  tabindex="0"
                >
                  Completo
                </div>
              </div>
            </div>

            <div class="pf-hud-corners" role="group" aria-label="Esquina del HUD">
              {#each CORNERS as c}
                <div
                  class="qchip"
                  class:on={hud.corner === c.id}
                  data-f
                  data-id={`hud-corner-${c.id}`}
                  onclick={() => onChangeHudPrefs?.(c.id, hud.density)}
                  onkeydown={(e) => { if (e.key === 'Enter') onChangeHudPrefs?.(c.id, hud.density); }}
                  role="button"
                  tabindex="0"
                >
                  {c.label}
                </div>
              {/each}
              <span class="pf-hud-note">Solo esta partida · recuerda esquina y densidad</span>
            </div>
          </div>
        {/if}
      </div>

      <div class="pblk">
        <div class="phead">
          <span class="lbl"><svg class="i" viewBox="0 0 24 24"><rect x="6" y="6" width="12" height="12" rx="2"/><path d="M9 2v4M15 2v4M9 18v4M15 18v4M2 9h4M2 15h4M18 9h4M18 15h4"/></svg>CPU</span>
          <span class="sub">{perf.cpuName} · {perf.cpuThreads} hilos</span>
          <b class="pbig">{lastVal(perf.cpu)}<small>%</small></b>
        </div>
        {#if cpuChartSheet}
          <svg class="ch" viewBox="0 0 480 120" preserveAspectRatio="none" style="height:120px">
            <defs>
              <linearGradient id="c_s_cpu_g" x1="0" y1="0" x2="1" y2="0">
                <stop offset="0%" style="stop-color:var(--arc-rojo)"/>
                <stop offset="17%" style="stop-color:var(--arc-naranja)"/>
                <stop offset="33%" style="stop-color:var(--arc-amarillo)"/>
                <stop offset="50%" style="stop-color:var(--arc-verde)"/>
                <stop offset="67%" style="stop-color:var(--arc-azul)"/>
                <stop offset="83%" style="stop-color:var(--arc-anil)"/>
                <stop offset="100%" style="stop-color:var(--arc-violeta)"/>
              </linearGradient>
            </defs>
            <line class="gl" x1="0" x2="480" y1="30" y2="30"/>
            <line class="gl" x1="0" x2="480" y1="60" y2="60"/>
            <line class="gl" x1="0" x2="480" y1="90" y2="90"/>
            <path class="af" fill="url(#c_s_cpu_g)" fill-opacity="0.22" d={cpuChartSheet.area}/>
            <path class="ln" stroke="url(#c_s_cpu_g)" d={cpuChartSheet.line}/>
          </svg>
        {/if}
        <div class="pfoot">Media: <b>{avgVal(perf.cpu)} %</b> · Pico: <b>{maxVal(perf.cpu)} %</b></div>
      </div>

      <div class="pblk">
        <div class="phead">
          <span class="lbl"><svg class="i" viewBox="0 0 24 24"><path d="M13 2L4 14h7l-1 8 9-12h-7z"/></svg>GPU</span>
          <span class="sub">{perf.gpuName}</span>
          <b class="pbig">{lastVal(perf.gpu)}<small>%</small></b>
        </div>
        {#if gpuChartSheet}
          <svg class="ch" viewBox="0 0 480 120" preserveAspectRatio="none" style="height:120px">
            <defs>
              <linearGradient id="c_s_gpu_g" x1="0" y1="0" x2="1" y2="0">
                <stop offset="0%" style="stop-color:var(--arc-rojo)"/>
                <stop offset="17%" style="stop-color:var(--arc-naranja)"/>
                <stop offset="33%" style="stop-color:var(--arc-amarillo)"/>
                <stop offset="50%" style="stop-color:var(--arc-verde)"/>
                <stop offset="67%" style="stop-color:var(--arc-azul)"/>
                <stop offset="83%" style="stop-color:var(--arc-anil)"/>
                <stop offset="100%" style="stop-color:var(--arc-violeta)"/>
              </linearGradient>
            </defs>
            <line class="gl" x1="0" x2="480" y1="30" y2="30"/>
            <line class="gl" x1="0" x2="480" y1="60" y2="60"/>
            <line class="gl" x1="0" x2="480" y1="90" y2="90"/>
            <path class="af" fill="url(#c_s_gpu_g)" fill-opacity="0.22" d={gpuChartSheet.area}/>
            <path class="ln" stroke="url(#c_s_gpu_g)" d={gpuChartSheet.line}/>
          </svg>
        {/if}
        <div class="pfoot">
          {#if perf.gpuTemp != null}<b>{perf.gpuTemp} °C</b> · {/if}
          {#if perf.vramUsed != null && perf.vramTotal != null}VRAM <b>{fmtDec(toGb(perf.vramUsed))} / {toGb(perf.vramTotal).toFixed(0)} GB</b> · {/if}
          Media: <b>{avgVal(perf.gpu)} %</b>
        </div>
      </div>

      <div class="sub">
        Últimos 2 minutos
        {#if paused}
          · Con el juego en pausa el uso de GPU cae casi al 0 %
        {/if}
        {#if partidaLine}
          · Modo partida: {partidaLine}
        {/if}
      </div>
    </div>
  {/if}
{/if}
