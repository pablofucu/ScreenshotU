<script lang="ts">
  // Editor nativo de Curvas Bézier en Svelte SVG (usable con mando y ratón) — MDM-11.
  let {
    mode = 0,
    customCurve = '0.25, 0.10, 0.25, 1.00',
    label = 'Curva de respuesta',
    onChange,
  }: {
    mode: number;
    customCurve: string;
    label?: string;
    onChange: (nextMode: number, nextCustomCurve: string) => void;
  } = $props();

  const CURVE_MODES = [
    { id: 0, name: 'Lineal', pts: [0, 0, 1, 1] as const },
    { id: 1, name: 'Precisión', pts: [0.35, 0.05, 0.65, 0.95] as const },
    { id: 2, name: 'Cuadrática', pts: [0.5, 0.0, 0.75, 0.5] as const },
    { id: 3, name: 'Cúbica', pts: [0.65, 0.0, 0.85, 0.35] as const },
    { id: 4, name: 'Ease-Out', pts: [0.15, 0.55, 0.35, 1.0] as const },
    { id: 5, name: 'Bézier SVG', pts: null },
  ];

  function parsePts(raw: string): [number, number, number, number] {
    const parts = (raw || '').split(',').map((s) => Number.parseFloat(s.trim()));
    if (parts.length === 4 && parts.every((n) => Number.isFinite(n))) {
      return [
        Math.max(0, Math.min(1, parts[0])),
        Math.max(0, Math.min(1, parts[1])),
        Math.max(0, Math.min(1, parts[2])),
        Math.max(0, Math.min(1, parts[3])),
      ];
    }
    return [0.25, 0.1, 0.25, 1.0];
  }

  function formatPts(p: [number, number, number, number]): string {
    return p.map((v) => v.toFixed(2)).join(', ');
  }

  let activeHandle = $state<1 | 2>(1);
  let dragging = $state<0 | 1 | 2>(0);
  let svgEl: SVGSVGElement | undefined = $state();

  const pts = $derived.by((): [number, number, number, number] => {
    const preset = CURVE_MODES.find((m) => m.id === mode);
    if (preset && preset.pts) return [...preset.pts] as [number, number, number, number];
    return parsePts(customCurve);
  });

  // Coordinate helpers for 200x200 plot inside 220x220 viewBox (10px padding)
  const PAD = 12;
  const SIZE = 196;
  const toX = (u: number) => PAD + u * SIZE;
  const toY = (v: number) => PAD + (1 - v) * SIZE;

  function emitPts(next: [number, number, number, number]) {
    onChange(5, formatPts(next));
  }

  function updateFromPointer(e: PointerEvent) {
    if (!dragging || !svgEl) return;
    const rect = svgEl.getBoundingClientRect();
    const sx = ((e.clientX - rect.left) / rect.width) * 220;
    const sy = ((e.clientY - rect.top) / rect.height) * 220;
    const u = Math.max(0, Math.min(1, (sx - PAD) / SIZE));
    const v = Math.max(0, Math.min(1, 1 - (sy - PAD) / SIZE));
    const next: [number, number, number, number] = [...pts];
    if (dragging === 1) {
      next[0] = u;
      next[1] = v;
    } else {
      next[2] = u;
      next[3] = v;
    }
    emitPts(next);
  }

  function nudge(dx: number, dy: number) {
    const next: [number, number, number, number] = [...pts];
    const i = activeHandle === 1 ? 0 : 2;
    next[i] = Math.max(0, Math.min(1, Number((next[i] + dx).toFixed(2))));
    next[i + 1] = Math.max(0, Math.min(1, Number((next[i + 1] + dy).toFixed(2))));
    emitPts(next);
  }
</script>

<div class="bz-box">
  <div class="bz-head">
    <strong>{label}</strong>
    <span class="bz-code">{formatPts(pts)}</span>
  </div>

  <div class="bz-modes">
    {#each CURVE_MODES as m (m.id)}
      <button
        type="button"
        class="bz-pill"
        class:on={mode === m.id}
        onclick={() => onChange(m.id, m.pts ? formatPts([...m.pts] as [number, number, number, number]) : formatPts(pts))}
      >
        {m.name}
      </button>
    {/each}
  </div>

  <div class="bz-body">
    <svg
      bind:this={svgEl}
      class="bz-svg"
      viewBox="0 0 220 220"
      role="img"
      aria-label="Editor de curva Bézier"
      onpointermove={updateFromPointer}
      onpointerup={() => (dragging = 0)}
      onpointercancel={() => (dragging = 0)}
      onpointerleave={() => (dragging = 0)}
    >
      <!-- Grid -->
      <rect x={PAD} y={PAD} width={SIZE} height={SIZE} rx="8" class="bz-bg" />
      {#each [0.25, 0.5, 0.75] as g}
        <line x1={toX(g)} y1={PAD} x2={toX(g)} y2={PAD + SIZE} class="bz-grid" />
        <line x1={PAD} y1={toY(g)} x2={PAD + SIZE} y2={toY(g)} class="bz-grid" />
      {/each}
      <!-- Linear reference -->
      <line x1={toX(0)} y1={toY(0)} x2={toX(1)} y2={toY(1)} class="bz-diag" />
      <!-- Control arms -->
      <line x1={toX(0)} y1={toY(0)} x2={toX(pts[0])} y2={toY(pts[1])} class="bz-arm" />
      <line x1={toX(1)} y1={toY(1)} x2={toX(pts[2])} y2={toY(pts[3])} class="bz-arm" />
      <!-- Cubic Bezier curve -->
      <path
        d={`M ${toX(0)} ${toY(0)} C ${toX(pts[0])} ${toY(pts[1])}, ${toX(pts[2])} ${toY(pts[3])}, ${toX(1)} ${toY(1)}`}
        class="bz-curve"
      />
      <!-- P1 handle -->
      <circle
        cx={toX(pts[0])}
        cy={toY(pts[1])}
        r={activeHandle === 1 ? 8 : 6}
        class="bz-pt"
        class:sel={activeHandle === 1}
        role="button"
        tabindex="0"
        aria-label="Punto de control P1"
        onpointerdown={(e) => { activeHandle = 1; dragging = 1; (e.currentTarget as Element).setPointerCapture?.(e.pointerId); }}
        onclick={() => (activeHandle = 1)}
        onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') activeHandle = 1; }}
      />
      <!-- P2 handle -->
      <circle
        cx={toX(pts[2])}
        cy={toY(pts[3])}
        r={activeHandle === 2 ? 8 : 6}
        class="bz-pt"
        class:sel={activeHandle === 2}
        role="button"
        tabindex="0"
        aria-label="Punto de control P2"
        onpointerdown={(e) => { activeHandle = 2; dragging = 2; (e.currentTarget as Element).setPointerCapture?.(e.pointerId); }}
        onclick={() => (activeHandle = 2)}
        onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') activeHandle = 2; }}
      />
    </svg>

    <div class="bz-ctl">
      <div class="bz-row">
        <button type="button" class="bz-pill" class:on={activeHandle === 1} onclick={() => (activeHandle = 1)}>
          P1 ({pts[0].toFixed(2)}, {pts[1].toFixed(2)})
        </button>
        <button type="button" class="bz-pill" class:on={activeHandle === 2} onclick={() => (activeHandle = 2)}>
          P2 ({pts[2].toFixed(2)}, {pts[3].toFixed(2)})
        </button>
      </div>
      <div class="bz-pad" aria-label="Ajuste fino con mando">
        <button type="button" class="bz-step" onclick={() => nudge(0, 0.05)}>+Y</button>
        <div class="bz-pad-mid">
          <button type="button" class="bz-step" onclick={() => nudge(-0.05, 0)}>-X</button>
          <button type="button" class="bz-step" onclick={() => nudge(0.05, 0)}>+X</button>
        </div>
        <button type="button" class="bz-step" onclick={() => nudge(0, -0.05)}>-Y</button>
      </div>
      <small class="bz-tip">Arrastra P1/P2 con ratón o ajústalos con los botones desde el mando.</small>
    </div>
  </div>
</div>

<style>
  .bz-box {
    padding: 12px 14px; border-radius: var(--r-l);
    background: var(--glass-in); border: 1px solid var(--line);
    display: flex; flex-direction: column; gap: 10px;
  }
  .bz-head { display: flex; justify-content: space-between; align-items: center; gap: 8px; font-size: var(--t-s); }
  .bz-code { font-family: monospace; font-size: 12px; color: var(--ink-2); }
  .bz-modes { display: flex; flex-wrap: wrap; gap: 6px; }
  .bz-pill {
    padding: 5px 10px; border-radius: var(--r-pill); border: 1px solid var(--line);
    background: var(--face); color: var(--ink-2); font: 700 12px/1 var(--round); cursor: pointer;
  }
  .bz-pill.on { background: var(--acc); border-color: var(--acc); color: var(--on); }
  .bz-body { display: grid; grid-template-columns: 200px 1fr; gap: 14px; align-items: center; }
  .bz-svg { width: 200px; height: 200px; touch-action: none; user-select: none; }
  .bz-bg { fill: color-mix(in srgb, var(--face) 70%, transparent); stroke: var(--line); stroke-width: 1; }
  .bz-grid { stroke: var(--line); stroke-width: 0.7; stroke-dasharray: 3 3; opacity: 0.65; }
  .bz-diag { stroke: var(--ink-2); stroke-width: 1; stroke-dasharray: 4 4; opacity: 0.45; }
  .bz-arm { stroke: color-mix(in srgb, var(--acc) 55%, var(--ink-2)); stroke-width: 1.5; }
  .bz-curve { fill: none; stroke: var(--acc); stroke-width: 3; stroke-linecap: round; }
  .bz-pt { fill: var(--face); stroke: var(--acc); stroke-width: 2.5; cursor: grab; }
  .bz-pt.sel { fill: var(--acc); stroke: var(--on); }
  .bz-ctl { display: flex; flex-direction: column; gap: 8px; }
  .bz-row { display: flex; flex-wrap: wrap; gap: 6px; }
  .bz-pad { display: flex; flex-direction: column; align-items: center; gap: 4px; width: 112px; }
  .bz-pad-mid { display: flex; gap: 22px; }
  .bz-step {
    min-width: 40px; padding: 5px 8px; border-radius: var(--r-m);
    border: 1px solid var(--line); background: var(--face); color: var(--ink);
    font: 700 12px/1 var(--round); cursor: pointer;
  }
  .bz-tip { color: var(--ink-2); font-size: 11px; line-height: 1.3; }
</style>
