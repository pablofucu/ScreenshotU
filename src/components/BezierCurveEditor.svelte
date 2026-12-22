<script lang="ts">
  // Editor SVG de curvas Bézier arrastrable con el ratón (Mesa unificada P-39 #1).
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
    { id: 4, name: 'Suave', pts: [0.15, 0.55, 0.35, 1.0] as const },
    { id: 5, name: 'Libre', pts: null },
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

  const PAD = 14;
  const SIZE = 192;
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
  function patchPt(idx: 0 | 1 | 2 | 3, val: number) {
    const next: [number, number, number, number] = [...pts];
    next[idx] = Math.max(0, Math.min(1, Number(val.toFixed(2))));
    emitPts(next);
  }
</script>

<div class="nxm-card bz-card">
  <div class="nxm-row">
    <strong>{label}</strong>
    <span class="nxm-tag acc">Ratón o mando</span>
  </div>

  <div class="nxm-chips">
    {#each CURVE_MODES as m (m.id)}
      <button
        type="button"
        class="chip"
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
      <rect x={PAD} y={PAD} width={SIZE} height={SIZE} rx="12" class="bz-bg" />
      {#each [0.25, 0.5, 0.75] as g}
        <line x1={toX(g)} y1={PAD} x2={toX(g)} y2={PAD + SIZE} class="bz-grid" />
        <line x1={PAD} y1={toY(g)} x2={PAD + SIZE} y2={toY(g)} class="bz-grid" />
      {/each}
      <line x1={toX(0)} y1={toY(0)} x2={toX(1)} y2={toY(1)} class="bz-diag" />
      <line x1={toX(0)} y1={toY(0)} x2={toX(pts[0])} y2={toY(pts[1])} class="bz-arm" />
      <line x1={toX(1)} y1={toY(1)} x2={toX(pts[2])} y2={toY(pts[3])} class="bz-arm" />
      <path
        d={`M ${toX(0)} ${toY(0)} C ${toX(pts[0])} ${toY(pts[1])}, ${toX(pts[2])} ${toY(pts[3])}, ${toX(1)} ${toY(1)}`}
        class="bz-curve"
      />
      <circle
        cx={toX(pts[0])}
        cy={toY(pts[1])}
        r={activeHandle === 1 ? 9 : 7}
        class="bz-pt p1"
        role="button"
        tabindex="0"
        aria-label="Punto de control P1"
        onpointerdown={(e) => { activeHandle = 1; dragging = 1; (e.currentTarget as Element).setPointerCapture?.(e.pointerId); }}
        onclick={() => (activeHandle = 1)}
        onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') activeHandle = 1; }}
      />
      <circle
        cx={toX(pts[2])}
        cy={toY(pts[3])}
        r={activeHandle === 2 ? 9 : 7}
        class="bz-pt p2"
        role="button"
        tabindex="0"
        aria-label="Punto de control P2"
        onpointerdown={(e) => { activeHandle = 2; dragging = 2; (e.currentTarget as Element).setPointerCapture?.(e.pointerId); }}
        onclick={() => (activeHandle = 2)}
        onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') activeHandle = 2; }}
      />
    </svg>

    <div class="nxm-stack">
      <div class="nxm-subbox">
        <span class="nxm-sec-lbl">Punto 1 ({pts[0].toFixed(2)} · {pts[1].toFixed(2)})</span>
        <div class="nxm-g2-tight">
          <label class="nxm-field">
            <span class="nxm-field-lbl"><span>P1 X</span><b>{pts[0].toFixed(2)}</b></span>
            <input type="range" class="nxm-slider" min="0" max="1" step="0.05" value={pts[0]} oninput={(e) => patchPt(0, Number((e.target as HTMLInputElement).value))} />
          </label>
          <label class="nxm-field">
            <span class="nxm-field-lbl"><span>P1 Y</span><b>{pts[1].toFixed(2)}</b></span>
            <input type="range" class="nxm-slider" min="0" max="1" step="0.05" value={pts[1]} oninput={(e) => patchPt(1, Number((e.target as HTMLInputElement).value))} />
          </label>
        </div>
      </div>
      <div class="nxm-subbox">
        <span class="nxm-sec-lbl">Punto 2 ({pts[2].toFixed(2)} · {pts[3].toFixed(2)})</span>
        <div class="nxm-g2-tight">
          <label class="nxm-field">
            <span class="nxm-field-lbl"><span>P2 X</span><b>{pts[2].toFixed(2)}</b></span>
            <input type="range" class="nxm-slider" min="0" max="1" step="0.05" value={pts[2]} oninput={(e) => patchPt(2, Number((e.target as HTMLInputElement).value))} />
          </label>
          <label class="nxm-field">
            <span class="nxm-field-lbl"><span>P2 Y</span><b>{pts[3].toFixed(2)}</b></span>
            <input type="range" class="nxm-slider" min="0" max="1" step="0.05" value={pts[3]} oninput={(e) => patchPt(3, Number((e.target as HTMLInputElement).value))} />
          </label>
        </div>
      </div>
      <p class="nxm-muted">Arrastra P1/P2 con el ratón o ajusta los deslizadores con el mando.</p>
    </div>
  </div>
</div>

<style>
  .bz-card { gap: var(--s-3); }
  .bz-body { display: grid; grid-template-columns: 1fr; justify-items: center; gap: var(--s-3); align-items: center; }
  .bz-svg { width: 204px; height: 204px; touch-action: none; user-select: none; cursor: crosshair; }
  .bz-bg { fill: var(--face); stroke: var(--line); stroke-width: 1; }
  .bz-grid { stroke: var(--line); stroke-width: 1; stroke-dasharray: 4 4; }
  .bz-diag { stroke: var(--ink-3); stroke-width: 1; stroke-dasharray: 4 4; opacity: .55; }
  .bz-arm { stroke: var(--v1); stroke-width: 1.5; opacity: .75; }
  .bz-curve { fill: none; stroke: var(--v1); stroke-width: 3.5; stroke-linecap: round; }
  .bz-pt { stroke: var(--on); stroke-width: 2.5; cursor: grab; }
  .bz-pt.p1 { fill: var(--f1); }
  .bz-pt.p2 { fill: var(--f2); }
</style>
