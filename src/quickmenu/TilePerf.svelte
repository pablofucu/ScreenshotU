<script lang="ts">
  // Baldosa y hoja de rendimiento: FPS (base → generados), 1 % bajos, frametime, CPU, GPU, VRAM y RAM,
  // estado/control de Frame Generation y control del HUD nativo (fijar, densidad, esquina).
  // Un color por métrica: FPS verde, CPU azul, GPU violeta, RAM naranja.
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

  const CORNERS: Array<{ id: HudCorner; label: string; right: boolean }> = [
    { id: 'topLeft', label: 'Arriba izq.', right: false },
    { id: 'topRight', label: 'Arriba der.', right: true },
    { id: 'bottomLeft', label: 'Abajo izq.', right: false },
    { id: 'bottomRight', label: 'Abajo der.', right: true },
  ];

  const fmtDec = (v: number, digits = 1) => v.toFixed(digits).replace('.', ',');
  const toGb = (v: number) => (v > 1024 ? v / 1_073_741_824 : v);
  const lastVal = (arr: number[]) => (arr.length > 0 ? Math.round(arr[arr.length - 1]) : 0);
  const avgVal = (arr: number[]) => (arr.length > 0 ? Math.round(arr.reduce((a, b) => a + b, 0) / arr.length) : 0);
  const maxVal = (arr: number[]) => (arr.length > 0 ? Math.round(Math.max(...arr)) : 0);

  const gbPartida = $derived(
    partida?.active && partida.freedMb >= 1024 ? `+${fmtDec(partida.freedMb / 1024)} GB` : '',
  );

  const partidaLine = $derived.by(() => {
    if (!partida?.active) return '';
    const parts: string[] = [];
    if (partida.wallpaperStopped) parts.push('Wallpaper detenido');
    if (partida.pausedApps > 0) parts.push(`${partida.pausedApps} en pausa`);
    if (partida.closedApps > 0) parts.push(`${partida.closedApps} ${partida.closedApps === 1 ? 'cerrado' : 'cerrados'}`);
    if (partida.loweredApps > 0) parts.push(`${partida.loweredApps} en segundo plano`);
    if (partida.freedMb >= 1024) parts.push(`${fmtDec(partida.freedMb / 1024)} GB libres`);
    else if (partida.freedMb > 0) parts.push(`${partida.freedMb} MB libres`);
    return parts.join(' · ');
  });

  const isMultiplying = $derived.by(() => {
    if (!perf || perf.fpsGame == null || perf.fpsOutput == null) return false;
    return perf.fpsGame >= 5 && perf.fpsOutput >= perf.fpsGame * 1.15;
  });

  const fpsMain = $derived.by(() => {
    if (!perf || paused) return null;
    const v = isMultiplying ? perf.fpsOutput : (perf.fpsOutput ?? perf.fpsGame);
    return v != null && v >= 1 ? Math.round(v) : null;
  });
  const fpsBase = $derived(perf?.fpsGame != null && perf.fpsGame >= 1 ? Math.round(perf.fpsGame) : null);
  const factor = $derived.by(() => {
    if (!perf || !isMultiplying || perf.fpsGame == null || perf.fpsOutput == null) return '1×';
    return perf.fg?.modeLabel || `${fmtDec(perf.fpsOutput / perf.fpsGame)}×`;
  });

  const fgInfo = $derived(perf?.fg && perf.fg.engine !== 'off' ? perf.fg : null);
  const fgTone = $derived.by((): 'ok' | 'warn' | 'err' | 'idle' => {
    if (!fgInfo) return 'idle';
    if (fgInfo.healthStatus === 'failed') return 'err';
    if (fgInfo.healthStatus === 'warning') return 'warn';
    if (fgInfo.active) return 'ok';
    if (fgInfo.phase === 'blockedFse' || fgInfo.phase === 'blockedUipi' || fgInfo.phase === 'failed') return 'err';
    return 'idle';
  });
  const fgLabel = $derived(fgInfo ? `${fgInfo.engineLabel}${fgInfo.active && fgInfo.modeLabel ? ` · ${fgInfo.modeLabel}` : ''}` : '');

  const cpuNow = $derived(perf ? lastVal(perf.cpu) : 0);
  const gpuNow = $derived(perf ? lastVal(perf.gpu) : 0);
  const gpuTempCls = $derived(perf?.gpuTemp != null && perf.gpuTemp >= 85 ? 'hot' : perf?.gpuTemp != null && perf.gpuTemp >= 77 ? 'warm' : '');

  const pct = (used: number | null | undefined, total: number | null | undefined) =>
    used != null && total != null && total > 0 ? Math.min(100, Math.round((toGb(used) / toGb(total)) * 100)) : null;
  const vramPct = $derived(perf ? pct(perf.vramUsed, perf.vramTotal) : null);
  const ramPct = $derived(perf ? pct(perf.ramUsed, perf.ramTotal) : null);
  const vramBudgetPct = $derived(perf ? pct(perf.vramBudget, perf.vramTotal) : null);
  const hasRam = $derived(ramPct !== null);
  const hasVram = $derived(vramPct !== null);

  function chartPaths(arr: number[], w: number, h: number, maxScale = 100) {
    if (!arr || arr.length < 2) {
      return { line: `M0 ${h - 4} L${w} ${h - 4}`, area: `M0 ${h - 4} L${w} ${h - 4} L${w} ${h} L0 ${h} Z` };
    }
    const st = w / (arr.length - 1);
    let d = '';
    arr.forEach((v, i) => {
      const c = Math.max(0, Math.min(maxScale, v));
      const y = h - 4 - (c / maxScale) * (h - 8);
      d += (i === 0 ? 'M' : 'L') + (i * st).toFixed(1) + ' ' + y.toFixed(1);
    });
    return { line: d, area: d + ` L${w} ${h} L0 ${h} Z` };
  }

  const fpsHist = $derived(perf?.fpsHistory ?? []);
  const fpsScale = $derived(Math.max(30, Math.ceil((fpsHist.length ? Math.max(...fpsHist) : 60) * 1.15)));
  const cpuTile = $derived(perf ? chartPaths(perf.cpu, 140, 34) : null);
  const gpuTile = $derived(perf ? chartPaths(perf.gpu, 140, 34) : null);
  const fpsSheet = $derived(chartPaths(fpsHist, 340, 80, fpsScale));
  const cpuSheet = $derived(perf ? chartPaths(perf.cpu, 290, 66) : null);
  const gpuSheet = $derived(perf ? chartPaths(perf.gpu, 290, 66) : null);

  const sessionLine = $derived(
    paused ? 'Juego en pausa · GPU en reposo' : partida?.active ? 'Modo partida activo' : 'Telemetría en vivo',
  );
</script>

{#if view === 'tile'}
  <div
    class="glass tile t-perf"
    style="--i:0"
    data-f
    data-id="perf"
    onclick={onOpenSheet}
    onkeydown={(e) => { if (e.key === 'Enter') { e.stopPropagation(); onOpenSheet?.(); } }}
    role="button"
    tabindex="0"
  >
    <div class="lbl">
      <svg class="i" viewBox="0 0 24 24"><path d="M13 2L4 14h7l-1 8 9-12h-7z"/></svg>
      Rendimiento
      <div class="rp-badges">
        {#if fgInfo}
          <span class="rp-pill {fgTone}"><i class="pf-dot {fgTone}"></i>{fgLabel}</span>
        {/if}
        {#if hud?.pinned}<span class="rp-pill hud">HUD</span>{/if}
        {#if gbPartida}<span class="rp-pill part">{gbPartida}</span>{/if}
      </div>
    </div>

    {#if !perf}
      <div class="ach-empty">Midiendo…</div>
    {:else}
      <div class="rp-tile-body">
        <div class="rp-card rp-fps rp-tfps">
          <div class="rp-tk">
            <span>{isMultiplying ? 'FPS generados' : 'FPS en juego'}</span>
            {#if isMultiplying}<span class="rp-pill ok">{factor}</span>{/if}
          </div>
          <div class="rp-tval num">
            <b>{paused ? '—' : (fpsMain ?? '—')}</b>
            <span>{isMultiplying ? 'gen' : 'FPS'}</span>
          </div>
          <div class="rp-tbase num">
            {#if paused}
              Juego en pausa
            {:else if isMultiplying && fpsBase != null}
              Base <b>{fpsBase} FPS</b> → salida
            {:else}
              Frame Gen inactivo
            {/if}
          </div>
          <div class="rp-tfoot num">
            <span>1 % <b>{!paused && perf.fpsLow1pct != null ? Math.round(perf.fpsLow1pct) : '—'}</b></span>
            <span>{!paused && perf.frametimeMs != null ? `${fmtDec(perf.frametimeMs)} ms` : '—'}</span>
          </div>
        </div>

        <div class="rp-thw">
          <div class="rp-tgraphs">
            <div class="rp-card rp-cpu rp-mini">
              <div class="rp-mini-h">
                <i class="dot"></i><span>CPU</span><b class="num">{cpuNow}%</b>
              </div>
              {#if cpuTile}
                <svg class="ch rp-chart" viewBox="0 0 140 34" preserveAspectRatio="none" style="height:34px">
                  <path class="rp-area" d={cpuTile.area}/>
                  <path class="rp-line" d={cpuTile.line}/>
                </svg>
              {/if}
            </div>
            <div class="rp-card rp-gpu rp-mini">
              <div class="rp-mini-h">
                <i class="dot"></i><span>GPU</span><b class="num">{gpuNow}%</b>
                {#if perf.gpuTemp != null}<small class="num">{perf.gpuTemp} °C</small>{/if}
              </div>
              {#if gpuTile}
                <svg class="ch rp-chart" viewBox="0 0 140 34" preserveAspectRatio="none" style="height:34px">
                  <path class="rp-area" d={gpuTile.area}/>
                  <path class="rp-line" d={gpuTile.line}/>
                </svg>
              {/if}
            </div>
          </div>

          {#if hasVram || hasRam}
            <div class="rp-tmem" class:one={!(hasVram && hasRam)}>
              {#if hasVram && perf.vramUsed != null && perf.vramTotal != null}
                <div class="rp-card rp-gpu rp-mcard">
                  <div class="rp-ml">
                    <span>VRAM</span>
                    <b class="num">{fmtDec(toGb(perf.vramUsed))}<small> / {toGb(perf.vramTotal).toFixed(0)} GB</small></b>
                  </div>
                  <div class="rp-bar"><i style="width:{vramPct}%"></i></div>
                </div>
              {/if}
              {#if hasRam && perf.ramUsed != null && perf.ramTotal != null}
                <div class="rp-card rp-ram rp-mcard">
                  <div class="rp-ml">
                    <span>RAM</span>
                    <b class="num">{fmtDec(toGb(perf.ramUsed))}<small> / {toGb(perf.ramTotal).toFixed(0)} GB</small></b>
                  </div>
                  <div class="rp-bar"><i style="width:{ramPct}%"></i></div>
                </div>
              {/if}
            </div>
          {/if}
        </div>
      </div>
    {/if}
  </div>
{:else}
  {#if !perf}
    <div class="ach-empty" style="font-size:var(--t-l);text-align:center;padding:40px">Midiendo…</div>
  {:else}
    <div class="rp-dash">
      <!-- Telemetría -->
      <div class="rp-left">
        <div class="rp-card rp-fps rp-hero">
          <div class="rp-hero-col">
            <div class="rp-title">
              <i class="pf-dot ok"></i>
              <span>{isMultiplying ? 'FPS · base → generados' : 'FPS en tiempo real'}</span>
              <span class="rp-src">
                {#if perf.telemetrySource === 'etw'}ETW{:else if perf.telemetrySource === 'presentmon'}PresentMon{:else}Sin datos{/if}
              </span>
            </div>
            <div class="rp-readout num">
              {#if paused}
                <span class="idle">PAUSA</span>
              {:else if isMultiplying && fpsBase != null}
                <span class="base">{fpsBase}</span><span class="arrow">→</span><span class="out">{fpsMain ?? '—'}</span><span class="unit">FPS</span>
              {:else}
                <span class="out">{fpsMain ?? '—'}</span><span class="unit">FPS</span>
              {/if}
            </div>
            <div class="rp-kpis num">
              <div class="rp-kpi"><span>1 % bajos</span><b>{!paused && perf.fpsLow1pct != null ? Math.round(perf.fpsLow1pct) : '—'}</b></div>
              <div class="rp-kpi"><span>Frametime</span><b>{!paused && perf.frametimeMs != null ? fmtDec(perf.frametimeMs) : '—'}{#if !paused && perf.frametimeMs != null}<small> ms</small>{/if}</b></div>
              <div class="rp-kpi"><span>Factor</span><b>{factor}</b></div>
            </div>
          </div>
          <div class="rp-chart-col">
            <div class="rp-chart-top">
              <span>Estabilidad de FPS · últimos 2 min</span>
            </div>
            <svg class="ch rp-chart" viewBox="0 0 340 80" preserveAspectRatio="none" style="height:80px">
              <line class="gl" x1="0" x2="340" y1="20" y2="20"/>
              <line class="gl" x1="0" x2="340" y1="40" y2="40"/>
              <line class="gl" x1="0" x2="340" y1="60" y2="60"/>
              <path class="rp-area" d={fpsSheet.area}/>
              <path class="rp-line" d={fpsSheet.line}/>
            </svg>
            <div class="rp-foot num">
              <span>Media: <b>{avgVal(fpsHist)} FPS</b></span>
              <span>Mínimo: <b>{fpsHist.length ? Math.round(Math.min(...fpsHist)) : 0} FPS</b></span>
            </div>
          </div>
        </div>

        <div class="rp-hwrow">
          <div class="rp-card rp-cpu">
            <div class="rp-hw-head">
              <div class="rp-hw-id">
                <div class="lbl"><svg class="i" viewBox="0 0 24 24"><rect x="6" y="6" width="12" height="12" rx="2"/><path d="M9 2v4M15 2v4M9 18v4M15 18v4M2 9h4M2 15h4M18 9h4M18 15h4"/></svg>CPU</div>
                <div class="rp-model">{perf.cpuName} · {perf.cpuThreads} hilos</div>
              </div>
              <div class="rp-hw-val"><b class="rp-big num">{cpuNow}<small>%</small></b></div>
            </div>
            {#if cpuSheet}
              <svg class="ch rp-chart" viewBox="0 0 290 66" preserveAspectRatio="none" style="height:66px">
                <line class="gl" x1="0" x2="290" y1="16" y2="16"/>
                <line class="gl" x1="0" x2="290" y1="33" y2="33"/>
                <line class="gl" x1="0" x2="290" y1="50" y2="50"/>
                <path class="rp-area" d={cpuSheet.area}/>
                <path class="rp-line" d={cpuSheet.line}/>
              </svg>
            {/if}
            <div class="rp-foot num"><span>Media: <b>{avgVal(perf.cpu)} %</b></span><span>Pico: <b>{maxVal(perf.cpu)} %</b></span></div>
          </div>

          <div class="rp-card rp-gpu">
            <div class="rp-hw-head">
              <div class="rp-hw-id">
                <div class="lbl"><svg class="i" viewBox="0 0 24 24"><rect x="3" y="6" width="18" height="12" rx="2"/><circle cx="9" cy="12" r="2.5"/><path d="M15 9.5h3M15 14.5h3"/></svg>GPU</div>
                <div class="rp-model">{perf.gpuName}</div>
              </div>
              <div class="rp-hw-val">
                {#if perf.gpuTemp != null}<span class="rp-temp num {gpuTempCls}">{perf.gpuTemp} °C</span>{/if}
                <b class="rp-big num">{gpuNow}<small>%</small></b>
              </div>
            </div>
            {#if gpuSheet}
              <svg class="ch rp-chart" viewBox="0 0 290 66" preserveAspectRatio="none" style="height:66px">
                <line class="gl" x1="0" x2="290" y1="16" y2="16"/>
                <line class="gl" x1="0" x2="290" y1="33" y2="33"/>
                <line class="gl" x1="0" x2="290" y1="50" y2="50"/>
                <path class="rp-area" d={gpuSheet.area}/>
                <path class="rp-line" d={gpuSheet.line}/>
              </svg>
            {/if}
            <div class="rp-foot num"><span>Media: <b>{avgVal(perf.gpu)} %</b></span><span>Pico: <b>{maxVal(perf.gpu)} %</b></span></div>
          </div>
        </div>

        {#if hasVram || hasRam}
          <div class="rp-memrow" class:one={!(hasVram && hasRam)}>
            {#if hasVram && perf.vramUsed != null && perf.vramTotal != null}
              <div class="rp-card rp-gpu">
                <div class="rp-mem-top">
                  <span class="lbl">VRAM</span>
                  <b class="num">{fmtDec(toGb(perf.vramUsed))} <small>/ {toGb(perf.vramTotal).toFixed(0)} GB ({vramPct} %)</small></b>
                </div>
                <div class="rp-bar big">
                  <i style="width:{vramPct}%"></i>
                  {#if vramBudgetPct !== null}<span class="budget" style="left:{vramBudgetPct}%"></span>{/if}
                </div>
                <div class="rp-foot num">
                  <span>{#if perf.vramBudget != null}Límite DXGI: <b>{fmtDec(toGb(perf.vramBudget))} GB</b>{/if}</span>
                  <span>Libres: <b>{fmtDec(toGb(perf.vramTotal) - toGb(perf.vramUsed))} GB</b></span>
                </div>
              </div>
            {/if}
            {#if hasRam && perf.ramUsed != null && perf.ramTotal != null}
              <div class="rp-card rp-ram">
                <div class="rp-mem-top">
                  <span class="lbl">RAM del sistema</span>
                  <b class="num">{fmtDec(toGb(perf.ramUsed))} <small>/ {toGb(perf.ramTotal).toFixed(0)} GB ({ramPct} %)</small></b>
                </div>
                <div class="rp-bar big"><i style="width:{ramPct}%"></i></div>
                <div class="rp-foot num">
                  <span>{#if gbPartida}Modo partida: <b>{gbPartida}</b>{:else}En uso por el sistema{/if}</span>
                  <span>Libres: <b>{fmtDec(toGb(perf.ramTotal) - toGb(perf.ramUsed))} GB</b></span>
                </div>
              </div>
            {/if}
          </div>
        {/if}
      </div>

      <!-- Controles (todos [data-f], alineados para la cruceta) -->
      <div class="rp-right">
        {#if hud}
          <div class="rp-card rp-hud">
            <div class="lbl">
              <svg class="i" viewBox="0 0 24 24"><rect x="3" y="4" width="18" height="14" rx="2"/><rect x="5.5" y="6.5" width="6" height="4" rx="1"/><path d="M8 20h8"/></svg>
              HUD en juego
              <em>{hud.pinned ? 'Visible' : 'Oculto'}</em>
            </div>

            <div
              class="rp-hud-btn"
              class:on={hud.pinned}
              data-f
              data-id="hud-pin"
              onclick={() => onToggleHud?.()}
              onkeydown={(e) => { if (e.key === 'Enter') { e.stopPropagation(); onToggleHud?.(); } }}
              role="button"
              tabindex="0"
            >
              <span>Fijar HUD sobre el juego</span>
              <i class="rp-tog" class:on={hud.pinned}></i>
            </div>

            <div class="rp-seg" role="group" aria-label="Densidad del HUD">
              <div
                class="rp-segbtn"
                class:on={hud.density === 'compact'}
                data-f
                data-id="hud-dens-compact"
                onclick={() => onChangeHudPrefs?.(hud.corner, 'compact')}
                onkeydown={(e) => { if (e.key === 'Enter') { e.stopPropagation(); onChangeHudPrefs?.(hud.corner, 'compact'); } }}
                role="button"
                tabindex="0"
              >Compacto</div>
              <div
                class="rp-segbtn"
                class:on={hud.density === 'full'}
                data-f
                data-id="hud-dens-full"
                onclick={() => onChangeHudPrefs?.(hud.corner, 'full')}
                onkeydown={(e) => { if (e.key === 'Enter') { e.stopPropagation(); onChangeHudPrefs?.(hud.corner, 'full'); } }}
                role="button"
                tabindex="0"
              >Completo</div>
            </div>

            <div class="rp-monitor" role="group" aria-label="Esquina del HUD">
              {#each CORNERS as c}
                <div
                  class="rp-corner"
                  class:r={c.right}
                  class:on={hud.corner === c.id}
                  data-f
                  data-id={`hud-corner-${c.id}`}
                  onclick={() => onChangeHudPrefs?.(c.id, hud.density)}
                  onkeydown={(e) => { if (e.key === 'Enter') { e.stopPropagation(); onChangeHudPrefs?.(c.id, hud.density); } }}
                  role="button"
                  tabindex="0"
                >
                  {#if !c.right}<i></i>{/if}<span>{c.label}</span>{#if c.right}<i></i>{/if}
                </div>
              {/each}
            </div>

            <div class="rp-note">Solo esta partida · recuerda esquina y densidad</div>
          </div>
        {/if}

        <div class="rp-card rp-fg">
          <div class="rp-fg-head">
            <div class="lbl">
              <svg class="i" viewBox="0 0 24 24"><path d="M13 2L4 14h7l-1 8 9-12h-7z"/></svg>
              Frame Gen
            </div>
            {#if fgInfo}
              <span class="rp-pill {fgTone}"><i class="pf-dot {fgTone}"></i>{fgLabel}</span>
            {:else}
              <span class="rp-pill">Desactivado</span>
            {/if}
          </div>

          {#if fgInfo}
            <div class="rp-fg-desc" class:warn={fgTone === 'warn'} class:err={fgTone === 'err'}>
              {fgInfo.healthSummary || fgInfo.statusText}
            </div>
            <div class="rp-fg-btns">
              {#if fgInfo.canToggle}
                <div
                  class="rp-act {fgInfo.active ? 'danger' : 'primary'}"
                  data-f
                  data-id="fg-toggle"
                  onclick={() => onFgToggle?.()}
                  onkeydown={(e) => { if (e.key === 'Enter') { e.stopPropagation(); onFgToggle?.(); } }}
                  role="button"
                  tabindex="0"
                >
                  <svg class="i" viewBox="0 0 24 24"><path d="M12 3v9"/><path d="M7.05 6.05a7 7 0 1 0 9.9 0"/></svg>
                  {fgInfo.active ? 'Desactivar LS' : 'Activar LS'}
                </div>
              {/if}
              {#if fgInfo.canRetry}
                <div
                  class="rp-act"
                  data-f
                  data-id="fg-retry"
                  onclick={() => onFgRetry?.()}
                  onkeydown={(e) => { if (e.key === 'Enter') { e.stopPropagation(); onFgRetry?.(); } }}
                  role="button"
                  tabindex="0"
                >
                  <svg class="i" viewBox="0 0 24 24"><path d="M21 12a9 9 0 1 1-3-6.7L21 8"/><path d="M21 3v5h-5"/></svg>
                  Reintentar
                </div>
              {/if}
            </div>
          {:else}
            <div class="rp-fg-desc">No hay sesión de Lossless Scaling configurada para este juego.</div>
          {/if}
        </div>

        <div class="rp-card rp-sess">
          <div class="rp-sess-line">
            <i class="pf-dot {paused ? 'warn' : partida?.active ? 'ok' : ''}"></i>
            <span>{sessionLine}</span>
          </div>
          <div class="rp-sess-sub">{partidaLine || 'Muestreo cada 1 s · últimos 2 minutos'}</div>
        </div>
      </div>
    </div>
  {/if}
{/if}
