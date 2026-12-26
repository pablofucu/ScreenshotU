<script lang="ts">
  // Pantalla de traducción visual v7 + Diseño A (Schema v2 · 8 colores oficiales en Modo Claro).
  // Reutilizada a pantalla completa en modo 1 pantalla (Overlay), en grande en modo 2 pantallas (Reader) y en Glosario.
  import { onDestroy, tick } from 'svelte';
  import type { GraphBand, GraphChunk, ReaderLine, TranslationGraph } from '../lib/novel-types';
  import {
    analyzeGraphLayout,
    bandColorHex,
    buildFlowSteps,
    buildFuriganaMap,
    colorHex,
    groupBandChunks,
    highlightSourceHtml,
    injectFuriganaHtml,
    renderDiffEsHtml,
    renderWhyHtml,
  } from './translation-graph';

  interface Props {
    open: boolean;
    mode: 'overlay' | 'browser' | 'glossary';
    line: ReaderLine | null;
    prevLine?: { who: string | null; text: string } | null;
    graph: TranslationGraph | null;
    loading?: boolean;
    error?: string;
    modelUsed?: string | null;
    switchedFrom?: string | null;
    furigana?: boolean;
    couchMode?: boolean;
    activeScreen?: 'map' | 'verbs';
    frameEl?: HTMLElement | undefined;
    onclose: () => void;
    onretry?: () => void;
    onscreenchange?: (screen: 'map' | 'verbs') => void;
  }

  let {
    open,
    mode,
    line,
    prevLine = null,
    graph,
    loading = false,
    error = '',
    modelUsed = null,
    switchedFrom = null,
    furigana = true,
    couchMode = false,
    activeScreen = $bindable<'map' | 'verbs'>('map'),
    frameEl = $bindable<HTMLElement | undefined>(undefined),
    onclose,
    onretry,
    onscreenchange,
  }: Props = $props();

  let manualScale = $state<'auto' | 'desktop' | 'tv'>('auto');
  let hoveredBandIdx = $state<number | null>(null);
  let hoverInfo = $state<{ bandIdx: number; chunkId: number } | null>(null);
  let spotlightVerbKey = $state<string | null>(null);
  let spotlightTimer: number | undefined;
  let bandsWrapEl = $state<HTMLElement | undefined>();

  const tvMode = $derived(manualScale === 'tv' || (manualScale === 'auto' && couchMode));
  const furiMap = $derived(buildFuriganaMap(line?.toks));
  const layout = $derived(graph ? analyzeGraphLayout(graph) : null);
  const isSplitMode = $derived(!!layout?.isSplitMode);
  const effectiveScreen = $derived<'map' | 'verbs'>(isSplitMode ? activeScreen : 'map');
  const displayModel = $derived(modelUsed || graph?.model || null);

  function setScreen(next: 'map' | 'verbs', spotlightKey: string | null = null) {
    if (!isSplitMode && next === 'verbs') return;
    activeScreen = next;
    onscreenchange?.(next);
    if (next === 'map') {
      requestAnimationFrame(() => drawAllArcs());
    } else if (spotlightKey) {
      spotlightVerbKey = spotlightKey;
      clearTimeout(spotlightTimer);
      spotlightTimer = window.setTimeout(() => {
        spotlightVerbKey = null;
      }, 1600);
    }
  }

  function toggleScale() {
    manualScale = tvMode ? 'desktop' : 'tv';
    requestAnimationFrame(() => drawAllArcs());
  }

  function relatedChunks(band: GraphBand, chunkId: number): Set<number> {
    const s = new Set<number>([chunkId]);
    for (const c of band.chunks) {
      if (c.id === chunkId && c.target !== null && c.target !== undefined) s.add(c.target);
      if (c.target === chunkId) s.add(c.id);
    }
    return s;
  }

  function isChunkHl(bandIdx: number, chunkId: number): boolean {
    if (!hoverInfo || hoverInfo.bandIdx !== bandIdx || !graph) return false;
    const band = graph.bands[bandIdx];
    if (!band) return false;
    return relatedChunks(band, hoverInfo.chunkId).has(chunkId);
  }

  function updateArcHoverClasses() {
    if (!bandsWrapEl) return;
    bandsWrapEl.querySelectorAll<HTMLElement>('.row-stage').forEach((stage) => {
      const bIdx = Number(stage.dataset.bandIdx);
      const hoveringThis = hoverInfo !== null && hoverInfo.bandIdx === bIdx;
      stage.classList.toggle('is-hovering', hoveringThis);
      stage.querySelectorAll<SVGGElement>('.arc-group').forEach((g) => {
        const from = Number(g.dataset.from);
        const to = Number(g.dataset.to);
        const hl = hoveringThis && hoverInfo !== null && (from === hoverInfo.chunkId || to === hoverInfo.chunkId);
        g.classList.toggle('hl', hl);
      });
    });
  }

  function drawAllArcs() {
    if (!open || !graph || effectiveScreen !== 'map' || !bandsWrapEl) return;
    const baseH = tvMode ? 27 : 24;
    const tierStep = tvMode ? 31 : 27;
    const charW = tvMode ? 7.6 : 6.6;

    bandsWrapEl.querySelectorAll<HTMLElement>('.row-stage').forEach((stage) => {
      const bandIdx = Number(stage.dataset.bandIdx);
      const band = graph.bands[bandIdx];
      if (!band) return;

      const sRow = stage.querySelector<HTMLElement>('.sentence-row');
      const svg = stage.querySelector<SVGSVGElement>('.row-arcs');
      if (!sRow || !svg) return;

      const chunks = band.chunks;
      const posIndex = new Map<number, number>(chunks.map((c, idx) => [c.id, idx]));

      const arcs = chunks
        .filter((c) => c.target !== null && c.target !== undefined && posIndex.has(c.target) && c.target !== c.id)
        .map((c) => ({
          from: c.id,
          to: c.target!,
          fromPos: posIndex.get(c.id)!,
          toPos: posIndex.get(c.target!)!,
          label: c.rel || '',
          color: colorHex(c.arc_color, '#475569'),
          ghost: !!c.omitted,
          span: Math.abs(posIndex.get(c.target!)! - posIndex.get(c.id)!),
          tier: 0,
          _minX: 0,
          _maxX: 0,
        }));

      const incomingMap = new Map<number, typeof arcs>();
      const outgoingSet = new Set<number>();
      for (const a of arcs) {
        if (!incomingMap.has(a.to)) incomingMap.set(a.to, []);
        incomingMap.get(a.to)!.push(a);
        outgoingSet.add(a.from);
      }
      incomingMap.forEach((list) => list.sort((a, b) => b.fromPos - a.fromPos));

      const preStageRect = stage.getBoundingClientRect();
      if (preStageRect.width <= 0) return;

      const preRects = new Map<number, DOMRect>();
      for (const c of chunks) {
        const el = sRow.querySelector<HTMLElement>(`.chunk[data-chunk-id="${c.id}"] [data-anchor="true"]`);
        if (el) preRects.set(c.id, el.getBoundingClientRect());
      }

      const sortedArcs = [...arcs].sort((a, b) => a.span - b.span || a.fromPos - b.fromPos);
      const tiers: Array<typeof arcs> = [];

      for (const arc of sortedArcs) {
        const r1 = preRects.get(arc.from);
        const r2 = preRects.get(arc.to);
        if (!r1 || !r2) continue;

        const cx1 = r1.left - preStageRect.left + r1.width * 0.5;
        const cx2 = r2.left - preStageRect.left + r2.width * 0.5;
        const mid = (cx1 + cx2) / 2;
        const estHalf = (arc.label.length * charW + 20) / 2;

        arc._minX = Math.min(cx1, cx2, mid - estHalf);
        arc._maxX = Math.max(cx1, cx2, mid + estHalf);

        let placedTier = 0;
        while (true) {
          if (!tiers[placedTier]) tiers[placedTier] = [];
          const collides = tiers[placedTier].some(
            (other) => !(arc._maxX + 9 <= other._minX || arc._minX >= other._maxX + 9),
          );
          if (!collides) {
            tiers[placedTier].push(arc);
            arc.tier = placedTier;
            break;
          }
          placedTier++;
        }
      }

      const maxTier = sortedArcs.length ? Math.max(...sortedArcs.map((a) => a.tier)) : -1;
      sRow.style.paddingTop = maxTier >= 0 ? `${baseH + maxTier * tierStep + 22}px` : '12px';

      const stageRect = stage.getBoundingClientRect();
      const anchorRects = new Map<number, DOMRect>();
      for (const c of chunks) {
        const el = sRow.querySelector<HTMLElement>(`.chunk[data-chunk-id="${c.id}"] [data-anchor="true"]`);
        if (el) anchorRects.set(c.id, el.getBoundingClientRect());
      }

      svg.innerHTML = '';
      const ns = 'http://www.w3.org/2000/svg';

      for (const arc of sortedArcs) {
        const fromRect = anchorRects.get(arc.from);
        const toRect = anchorRects.get(arc.to);
        if (!fromRect || !toRect) continue;

        const hasIncomingAtSource = incomingMap.has(arc.from);
        const fromRatio = hasIncomingAtSource ? 0.74 : 0.5;
        const x1 = fromRect.left - stageRect.left + fromRect.width * fromRatio;
        const y1 = fromRect.top - stageRect.top - 3;

        const inList = incomingMap.get(arc.to) || [arc];
        const slotIdx = inList.indexOf(arc);
        const hasOutgoingAtTarget = outgoingSet.has(arc.to);
        const minRatio = hasOutgoingAtTarget ? 0.2 : 0.18;
        const maxRatio = hasOutgoingAtTarget ? 0.56 : 0.82;
        const toRatio =
          inList.length === 1
            ? hasOutgoingAtTarget
              ? 0.35
              : 0.5
            : minRatio + (slotIdx / (inList.length - 1)) * (maxRatio - minRatio);

        const x2 = toRect.left - stageRect.left + toRect.width * toRatio;
        const y2 = toRect.top - stageRect.top - 4;

        const arcHeight = baseH + arc.tier * tierStep;
        const peakY = Math.min(y1, y2) - arcHeight;
        const cy = (peakY - 0.125 * (y1 + y2)) / 0.75;

        const g = document.createElementNS(ns, 'g');
        g.setAttribute('class', 'arc-group');
        g.dataset.from = String(arc.from);
        g.dataset.to = String(arc.to);

        const path = document.createElementNS(ns, 'path');
        path.setAttribute('class', 'arc-path' + (arc.ghost ? ' is-ghost' : ''));
        path.setAttribute(
          'd',
          `M ${x1.toFixed(1)},${y1.toFixed(1)} C ${x1.toFixed(1)},${cy.toFixed(1)} ${x2.toFixed(1)},${cy.toFixed(1)} ${x2.toFixed(1)},${y2.toFixed(1)}`,
        );
        path.setAttribute('stroke', arc.color);
        g.appendChild(path);

        const arrow = document.createElementNS(ns, 'path');
        arrow.setAttribute(
          'd',
          `M ${(x2 - 4).toFixed(1)},${(y2 - 5.5).toFixed(1)} L ${x2.toFixed(1)},${(y2 + 1.5).toFixed(1)} L ${(x2 + 4).toFixed(1)},${(y2 - 5.5).toFixed(1)} Z`,
        );
        arrow.setAttribute('fill', arc.color);
        g.appendChild(arrow);

        if (arc.label) {
          const midX = (x1 + x2) / 2;
          const text = document.createElementNS(ns, 'text');
          text.setAttribute('class', 'arc-pill-text');
          text.setAttribute('x', midX.toFixed(1));
          text.setAttribute('y', peakY.toFixed(1));
          text.setAttribute('fill', arc.color);
          text.textContent = arc.label;
          g.appendChild(text);

          svg.appendChild(g);
          const bbox = text.getBBox();
          const padX = 7;
          const padY = 2.5;

          const rect = document.createElementNS(ns, 'rect');
          rect.setAttribute('class', 'arc-pill-bg');
          rect.setAttribute('x', (bbox.x - padX).toFixed(1));
          rect.setAttribute('y', (bbox.y - padY).toFixed(1));
          rect.setAttribute('width', (bbox.width + padX * 2).toFixed(1));
          rect.setAttribute('height', (bbox.height + padY * 2).toFixed(1));
          rect.setAttribute('stroke', arc.color);
          rect.setAttribute('stroke-opacity', '0.52');
          g.insertBefore(rect, text);
        } else {
          svg.appendChild(g);
        }
      }
    });
    updateArcHoverClasses();
  }

  $effect(() => {
    void open;
    void graph;
    void effectiveScreen;
    void tvMode;
    void furigana;
    if (open && graph && effectiveScreen === 'map') {
      void tick().then(() => {
        requestAnimationFrame(() => drawAllArcs());
      });
    }
  });

  $effect(() => {
    void hoverInfo;
    updateArcHoverClasses();
  });

  $effect(() => {
    if (!bandsWrapEl || typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(() => requestAnimationFrame(() => drawAllArcs()));
    ro.observe(bandsWrapEl);
    return () => ro.disconnect();
  });

  function onLocalKeydown(e: KeyboardEvent) {
    if (!open) return;
    if (e.key === 'Tab' && isSplitMode) {
      e.preventDefault();
      e.stopPropagation();
      setScreen(effectiveScreen === 'map' ? 'verbs' : 'map');
    } else if (e.key === '1' && isSplitMode) {
      setScreen('map');
    } else if (e.key === '2' && isSplitMode) {
      setScreen('verbs');
    }
  }

  function verbKeyFor(bandIdx: number, chunk: GraphChunk): string {
    return `b${bandIdx}-c${chunk.id}`;
  }

  onDestroy(() => {
    clearTimeout(spotlightTimer);
  });
</script>

<svelte:window onkeydown={onLocalKeydown} />

{#snippet chunkView(chunk: GraphChunk, bandIdx: number)}
  {@const clickable = isSplitMode && !!chunk.decomp && chunk.decomp.pieces.length > 0}
  {@const pColor = colorHex(chunk.particle_color, '#059669')}
  <div
    class="chunk"
    class:is-ghost={chunk.omitted}
    class:is-core={chunk.core}
    class:is-clickable={clickable}
    class:hl={isChunkHl(bandIdx, chunk.id)}
    data-chunk-id={chunk.id}
    role="presentation"
    onmouseenter={() => (hoverInfo = { bandIdx, chunkId: chunk.id })}
    onmouseleave={() => (hoverInfo = null)}
  >
    {#if chunk.omitted}
      <div class="ghost-card" data-anchor="true">
        <div class="ghost-banner">◌ No escrito</div>
        <div class="ghost-body">
          <span class="ghost-es">{chunk.omitted_es || '(Omitido)'}</span>
          {#if chunk.jp}<span class="ghost-jp-hint" lang="ja">{chunk.jp}</span>{/if}
        </div>
      </div>
    {:else if chunk.decomp && chunk.decomp.pieces.length > 0}
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <div
        class="chunk-pill"
        data-anchor="true"
        title={clickable ? 'Clic para ver el flujo completo de esta construcción' : undefined}
        onclick={() => clickable && setScreen('verbs', verbKeyFor(bandIdx, chunk))}
      >
        <div class="seg-strip">
          {#each chunk.decomp.pieces as piece, pidx (pidx)}
            <div class="word-seg-col" style="--seg-c:{colorHex(piece.color)}">
              <span class="seg-jp" lang="ja">{@html injectFuriganaHtml(piece.jp, furiMap, furigana)}</span>
              <span class="seg-mini">{piece.mini}</span>
            </div>
          {/each}
        </div>
        {#if chunk.particle}
          <div class="chunk-particle" style="--pc:{pColor}" lang="ja">{chunk.particle}</div>
        {/if}
      </div>
      {#if clickable}
        <span class="verb-jump-hint">ver flujo ↓ →</span>
      {/if}
    {:else}
      <div class="chunk-pill" data-anchor="true" style="--pill-border:{chunk.particle ? pColor : '#cbd5e1'}">
        <div class="chunk-word" style="--c:{colorHex(chunk.color)}" lang="ja">
          {@html injectFuriganaHtml(chunk.jp, furiMap, furigana)}
        </div>
        {#if chunk.particle}
          <div class="chunk-particle" style="--pc:{pColor}" lang="ja">{chunk.particle}</div>
        {/if}
      </div>
      {#if chunk.gloss}<span class="chunk-gloss">{chunk.gloss}</span>{/if}
      {#if chunk.explain}<span class="chunk-explain" style="--pc:{pColor}">{chunk.explain}</span>{/if}
    {/if}
  </div>
{/snippet}

{#snippet designACard(band: GraphBand, chunk: GraphChunk, verbKey: string, showSource: boolean, compact = false)}
  {#if chunk.decomp}
    {@const d = chunk.decomp}
    {@const bc = bandColorHex(band.kind)}
    {@const steps = buildFlowSteps(d)}
    {@const isDense = compact || d.pieces.length >= 5}
    <article
      class="v-card"
      class:is-dense={isDense}
      class:is-spotlight={spotlightVerbKey === verbKey}
      style="--bc:{bc}"
    >
      {#if showSource && band.raw}
        <div class="v-source">
          <span class="sent-badge" style="--bc:{bc};flex-shrink:0">{band.id}</span>
          <span lang="ja">{@html highlightSourceHtml(band.raw, chunk.jp)}</span>
        </div>
      {/if}

      <div class="v-hero">
        <span class="v-hero-word" lang="ja">
          {#each d.pieces as p, pidx (pidx)}
            <span style="color:{colorHex(p.color)}">{p.jp}</span>
          {/each}
        </span>
        {#if d.base_jp || d.base_es}
          <span class="v-base-pill">
            Base: <strong lang="ja">{d.base_jp}</strong>{#if d.base_es} ({d.base_es}){/if}
          </span>
        {/if}
      </div>

      <div class="flow-list">
        {#each steps as step (step.idx)}
          {@const sc = colorHex(step.piece.color)}
          {#if step.idx > 0}
            <div class="flow-connector" style="--sc:{sc}">
              <span class="flow-arrow-stem">↓</span>
              <span class="flow-add-pill" lang="ja">+ {step.piece.jp}</span>
              <span class="flow-add-tag">{step.piece.kind}{#if step.piece.hint} · {step.piece.hint}{/if}</span>
            </div>
          {/if}
          <div class="flow-node" class:is-final-step={step.isFinal} style="--sc:{sc}">
            <div class="flow-node-main">
              <span class="flow-jp" lang="ja">
                {#if step.prevJp}<span class="old">{step.prevJp}</span>{/if}<span class="new">{step.piece.jp}</span>
              </span>
              <span class="flow-eq">→</span>
              <span class="es-diff">{@html renderDiffEsHtml(step.piece.es)}</span>
            </div>
            {#if step.piece.why}
              <div class="step-why">{@html renderWhyHtml(step.piece.why)}</div>
            {/if}
          </div>
        {/each}
      </div>
    </article>
  {/if}
{/snippet}

{#if open}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div
    class="tg-backdrop"
    class:mode-overlay={mode === 'overlay'}
    class:mode-browser={mode === 'browser'}
    class:mode-glossary={mode === 'glossary'}
    class:tv-mode={tvMode}
    onclick={(e) => {
      if (mode !== 'overlay' && e.target === e.currentTarget) onclose();
    }}
  >
    <div class="big-frame" bind:this={frameEl} role="dialog" aria-label="Pantalla de traducción visual">
      <!-- 1. CABECERA SUPERIOR: TRADUCCIÓN | CONTEXTO | SWITCHER Y CONTROLES -->
      <header class="top-bar">
        <div class="top-main">
          <div class="top-es-col">
            <span class="speaker-pill">
              <span class="speaker-dot"></span>
              <span lang="ja">{line?.who || 'Narración'}</span>
            </span>
            <div class="es-full">
              {#if graph && graph.bands.length > 1}
                {#each graph.bands as b, idx (b.id + '-' + idx)}
                  <span
                    class="es-sent"
                    class:hl-band={hoveredBandIdx === idx}
                    style="--bc:{bandColorHex(b.kind)}"
                  >
                    <span class="sent-badge">{b.id}</span>{b.es}
                  </span>{' '}
                {/each}
              {:else if graph}
                <span class="es-sent" style="--bc:{bandColorHex(graph.bands[0]?.kind)}">
                  {graph.translation}
                </span>
              {:else if loading}
                <div class="tg-skel-stack">
                  <div class="tg-skel" style="width:86%;height:18px"></div>
                  <div class="tg-skel" style="width:60%;height:16px"></div>
                </div>
              {:else if error}
                <span class="tg-err-head">{error}</span>
              {:else}
                <span class="tg-muted">Sin traducción cargada todavía.</span>
              {/if}
            </div>
          </div>

          <div class="top-ctx-col">
            {#if graph?.scene}
              <div class="ctx-line"><span class="ctx-tag">Contexto</span><span>{graph.scene}</span></div>
            {:else if loading}
              <div class="tg-skel" style="width:92%;height:14px"></div>
            {:else if line}
              <div class="ctx-line" lang="ja"><span class="ctx-tag">Frase</span><span>{line.text}</span></div>
            {/if}
            {#if prevLine}
              <div class="ctx-prev" lang="ja">
                Antes · [{prevLine.who || 'Narración'}]: «{prevLine.text}»
              </div>
            {/if}
          </div>
        </div>

        <div class="screen-switch-col">
          <div class="switch-top-row">
            {#if isSplitMode && layout}
              <div class="screen-tabs" role="tablist">
                <button
                  type="button"
                  role="tab"
                  class="screen-tab"
                  class:active={effectiveScreen === 'map'}
                  aria-selected={effectiveScreen === 'map'}
                  onclick={() => setScreen('map')}
                >
                  1 · Mapa
                </button>
                <button
                  type="button"
                  role="tab"
                  class="screen-tab"
                  class:active={effectiveScreen === 'verbs'}
                  aria-selected={effectiveScreen === 'verbs'}
                  onclick={() => setScreen('verbs')}
                >
                  2 · Verbos <span class="tab-count">{layout.verbs.length}</span>
                </button>
              </div>
            {/if}

            <div class="frame-actions">
              <button
                type="button"
                class="hdr-btn"
                class:active={tvMode}
                title="Alternar escala Escritorio / Tele XL"
                onclick={toggleScale}
              >
                {tvMode ? 'XL' : 'PC'}
              </button>
              {#if onretry && !loading}
                <button
                  type="button"
                  class="hdr-btn"
                  title="Volver a generar el gráfico con la IA"
                  onclick={onretry}
                >
                  ↻
                </button>
              {/if}
              <button type="button" class="hdr-btn close" title="Cerrar (T rápido / Esc)" onclick={onclose}>
                ✕
              </button>
            </div>
          </div>

          {#if isSplitMode}
            <div class="tab-hint">
              {#if couchMode}
                <span class="kbd">↓</span> o mantén <span class="kbd">↑</span> verbos · <span class="kbd">B</span> cerrar
              {:else}
                Mantén <span class="kbd">T</span> verbos · <span class="kbd">T</span> rápido cerrar
              {/if}
            </div>
          {:else}
            <div class="tab-hint">
              {#if couchMode}
                <span class="kbd">↑</span> o <span class="kbd">B</span> volver al juego
              {:else}
                <span class="kbd">T</span> rápido o <span class="kbd">Esc</span> para volver
              {/if}
            </div>
          {/if}
        </div>
      </header>

      <!-- 2. CUERPO PRINCIPAL -->
      <div class="views-host">
        {#if loading && !graph}
          <div class="tg-state-box">
            {#if line}
              <p class="tg-loading-jp" lang="ja">{line.text}</p>
            {/if}
            <div class="tg-skel-grid">
              <div class="tg-skel" style="width:74%;height:34px"></div>
              <div class="tg-skel-row">
                <div class="tg-skel" style="width:110px;height:52px"></div>
                <div class="tg-skel" style="width:150px;height:52px"></div>
                <div class="tg-skel" style="width:130px;height:52px"></div>
                <div class="tg-skel" style="width:210px;height:52px"></div>
              </div>
              <div class="tg-skel" style="width:52%;height:18px"></div>
            </div>
            <p class="tg-loading-sub">Analizando estructura, partículas y verbos…</p>
          </div>
        {:else if error && !graph}
          <div class="tg-state-box">
            {#if line}
              <p class="tg-loading-jp" lang="ja">{line.text}</p>
            {/if}
            <p class="tg-error-body">{error}</p>
            {#if onretry}
              <button type="button" class="tg-retry-btn" onclick={onretry}>Reintentar</button>
            {/if}
          </div>
        {:else if graph && layout}
          <!-- PANTALLA 1: MAPA (+ Diseño A integrado si es frase única) -->
          <section
            class="view-screen"
            class:is-hidden={effectiveScreen !== 'map'}
            class:layout-side={layout.useSideLayout}
          >
            <div class="bands-wrap" bind:this={bandsWrapEl}>
              {#each graph.bands as band, bandIdx (band.id + '-' + bandIdx)}
                {@const bc = bandColorHex(band.kind)}
                {@const rowNodes = groupBandChunks(band)}
                <div
                  class="sentence-band"
                  style="--bc:{bc}"
                  role="presentation"
                  onmouseenter={() => (hoveredBandIdx = bandIdx)}
                  onmouseleave={() => (hoveredBandIdx = null)}
                >
                  {#if graph.bands.length > 1}
                    <div class="band-id-col">
                      <span class="band-num">{band.id}</span>
                      <span class="band-role">{band.role}</span>
                    </div>
                  {/if}

                  <div class="band-scroll">
                    <div class="row-stage" data-band-idx={bandIdx}>
                      <svg class="row-arcs" aria-hidden="true"></svg>
                      <div class="sentence-row">
                        {#each rowNodes as node, nidx (nidx)}
                          {#if node.type === 'group'}
                            <div class="clause-box" data-kind={node.group.kind}>
                              {#each node.chunks as ch (ch.id)}
                                {@render chunkView(ch, bandIdx)}
                              {/each}
                              <span class="clause-label">{node.group.label}</span>
                            </div>
                          {:else}
                            {@render chunkView(node.chunk, bandIdx)}
                          {/if}
                        {/each}
                      </div>
                    </div>
                  </div>
                </div>
              {/each}
            </div>

            {#if !isSplitMode && (layout.inlineVerbs.length > 0 || layout.quickNotes.length > 0)}
              <div class="inline-short-panel" class:is-multi={layout.inlineVerbs.length > 1}>
                {#if layout.inlineVerbs.length === 1}
                  {@render designACard(layout.inlineVerbs[0].band, layout.inlineVerbs[0].chunk, layout.inlineVerbs[0].key, false)}
                {:else if layout.inlineVerbs.length > 1}
                  <div class="inline-verbs-grid" style="--vcols:{layout.inlineVerbs.length}">
                    {#each layout.inlineVerbs as v (v.key)}
                      {@render designACard(v.band, v.chunk, v.key, false, v.decomp.pieces.length >= 4)}
                    {/each}
                  </div>
                {/if}
                {#if layout.quickNotes.length > 0}
                  <div class="quick-notes-strip inline-notes-strip">
                    {#each layout.quickNotes as item, i (i)}
                      <div class="qnote-card" style="--bc:{bandColorHex(item.band.kind)}">
                        <span>{@html renderWhyHtml(item.note)}</span>
                      </div>
                    {/each}
                  </div>
                {/if}
              </div>
            {/if}
          </section>

          <!-- PANTALLA 2: SOLO VERBOS EN DISEÑO A -->
          {#if isSplitMode}
            <section class="view-screen" class:is-hidden={effectiveScreen !== 'verbs'}>
              <div class="verbs-screen-body">
                <div
                  class="verbs-grid"
                  class:is-single={layout.verbs.length === 1}
                  style="--vcols:{Math.min(3, Math.max(1, layout.verbs.length))}"
                >
                  {#each layout.verbs as v (v.key)}
                    {@render designACard(v.band, v.chunk, v.key, true)}
                  {/each}
                </div>

                {#if layout.quickNotes.length > 0}
                  <div class="quick-notes-strip">
                    {#each layout.quickNotes as item, i (i)}
                      <div class="qnote-card" style="--bc:{bandColorHex(item.band.kind)}">
                        <span class="sent-badge" style="--bc:{bandColorHex(item.band.kind)};flex-shrink:0">
                          {item.band.id}
                        </span>
                        <span>{@html renderWhyHtml(item.note)}</span>
                      </div>
                    {/each}
                  </div>
                {/if}
              </div>
            </section>
          {/if}
        {/if}
      </div>

      <!-- 3. PIE CON LEYENDA OFICIAL DE 8 COLORES + MODELO USADO -->
      <footer class="legend-bar">
        <div class="legend-items">
          <span class="legend-item"><span class="legend-swatch" style="background:var(--c-voice)"></span>Tema (は/が/って) · Poder / recibir</span>
          <span class="legend-item"><span class="legend-swatch" style="background:var(--c-past)"></span>Objetivo (に/を) · Pasado</span>
          <span class="legend-item"><span class="legend-swatch" style="background:var(--c-desire)"></span>Lugar (で) · Deseo / descripción</span>
          <span class="legend-item"><span class="legend-swatch" style="background:var(--c-neg)"></span>Negación</span>
          <span class="legend-item"><span class="legend-swatch" style="background:var(--c-tone)"></span>Causa / contraste / tono</span>
          <span class="legend-item"><span class="legend-swatch" style="background:var(--c-focus)"></span>Límite / cierre</span>
          <span class="legend-item"><span class="legend-swatch dashed"></span>No escrito</span>
        </div>
        <span class="mode-status">
          {#if switchedFrom && displayModel}
            Cambio automático → <strong>{displayModel}</strong>
          {:else if displayModel}
            {displayModel}
          {:else if isSplitMode}
            2 pantallas
          {:else}
            1 pantalla
          {/if}
        </span>
      </footer>
    </div>
  </div>
{/if}

<style>
  .tg-backdrop {
    /* Paleta oficial congelada (siempre Modo Claro para máxima legibilidad a distancia de tele) */
    --page-bg: #e9eef5;
    --card-bg: #ffffff;
    --band-alt: #f7faff;
    --stage-bg: #f5f8fc;
    --border: #d5dfec;
    --border-soft: #e5ebf4;
    --ink: #0f172a;
    --ink-soft: #334155;
    --ink-muted: #5a677d;

    --c-base: #334155;
    --c-voice: #0284c7;
    --c-voice2: #4f46e5;
    --c-desire: #7c3aed;
    --c-neg: #e11d48;
    --c-past: #d97706;
    --c-tone: #ea580c;
    --c-focus: #059669;

    --fs-es: 16px;
    --fs-ctx: 13px;
    --fs-chunk: 20px;
    --fs-particle: 16.5px;
    --fs-rt: 10px;
    --fs-mini: 11px;
    --fs-gloss: 13px;
    --fs-arc: 11.8px;
    --fs-hero: 21px;
    --fs-flow-jp: 16.5px;
    --fs-flow-es: 15px;
    --fs-flow-why: 12.4px;
    --fs-src: 12px;
    --gap-chunk: 12px;

    position: fixed;
    inset: 0;
    z-index: 950;
    display: flex;
    align-items: stretch;
    justify-content: center;
    padding: 10px 14px;
    background: rgba(15, 23, 42, 0.54);
    backdrop-filter: blur(6px);
    color: var(--ink);
    font-family: 'Inter', system-ui, -apple-system, sans-serif;
    pointer-events: auto;
  }

  .tg-backdrop.mode-overlay {
    padding: 8px 10px;
    background: rgba(233, 238, 245, 0.94);
    backdrop-filter: none;
  }

  .tg-backdrop.mode-glossary {
    z-index: 1200;
  }

  .tg-backdrop.tv-mode {
    --fs-es: 19px;
    --fs-ctx: 15.2px;
    --fs-chunk: 24px;
    --fs-particle: 19.5px;
    --fs-rt: 11.5px;
    --fs-mini: 12.5px;
    --fs-gloss: 15px;
    --fs-arc: 13.5px;
    --fs-hero: 24px;
    --fs-flow-jp: 19px;
    --fs-flow-es: 17.5px;
    --fs-flow-why: 14px;
    --fs-src: 13.5px;
    --gap-chunk: 14px;
  }

  .big-frame {
    width: min(1760px, 100%);
    height: 100%;
    min-height: 0;
    background: var(--card-bg);
    border: 1px solid var(--border);
    border-radius: 16px;
    box-shadow: 0 18px 48px rgba(15, 23, 42, 0.2);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  /* 1. CABECERA SUPERIOR */
  .top-bar {
    flex: 0 0 auto;
    display: flex;
    align-items: stretch;
    border-bottom: 1.5px solid var(--border);
    background: #ffffff;
  }

  .top-main {
    flex: 1 1 auto;
    display: grid;
    grid-template-columns: 1.35fr 0.95fr;
    min-width: 0;
  }

  @media (max-width: 1020px) {
    .top-main {
      grid-template-columns: 1fr;
    }
  }

  .top-es-col {
    padding: 10px 16px;
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }

  .speaker-pill {
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 11px;
    border-radius: 999px;
    font-size: 13px;
    font-weight: 800;
    font-family: var(--jp, 'Noto Sans JP', 'Yu Gothic UI', sans-serif);
    background: #fff1f2;
    color: #be123c;
    border: 1px solid #fecdd3;
    white-space: nowrap;
  }

  .speaker-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: #e11d48;
  }

  .es-full {
    font-size: var(--fs-es);
    line-height: 1.44;
    font-weight: 600;
    color: var(--ink);
    min-width: 0;
    flex: 1;
  }

  .es-sent {
    display: inline;
    padding: 1px 4px;
    border-radius: 5px;
    transition: background 0.14s ease;
  }

  .es-sent.hl-band {
    background: color-mix(in srgb, var(--bc) 14%, transparent);
  }

  .sent-badge {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 20px;
    height: 20px;
    padding: 0 5px;
    margin-right: 4px;
    border-radius: 5px;
    font-size: 11.5px;
    font-weight: 800;
    color: #ffffff;
    background: var(--bc);
    vertical-align: 1px;
  }

  .top-ctx-col {
    padding: 9px 15px;
    border-left: 1px solid var(--border-soft);
    background: linear-gradient(90deg, #f0f6ff 0%, #f8fafd 100%);
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 3px;
    min-width: 0;
  }

  .ctx-line {
    font-size: var(--fs-ctx);
    line-height: 1.35;
    color: #1e3a5f;
  }

  .ctx-tag {
    display: inline-block;
    font-size: 10px;
    font-weight: 800;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    padding: 2px 6px;
    border-radius: 5px;
    background: #dbeafe;
    color: #1d4ed8;
    margin-right: 6px;
    vertical-align: 1px;
  }

  .ctx-prev {
    font-size: calc(var(--fs-ctx) - 1.2px);
    color: var(--ink-muted);
    font-family: var(--jp, 'Noto Sans JP', 'Yu Gothic UI', sans-serif);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .screen-switch-col {
    flex: 0 0 auto;
    padding: 8px 14px;
    border-left: 1.5px solid var(--border);
    background: #f8fafc;
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 5px;
  }

  .switch-top-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .screen-tabs {
    display: inline-flex;
    background: #e2e8f0;
    padding: 3px;
    border-radius: 10px;
    gap: 3px;
  }

  .screen-tab {
    appearance: none;
    border: none;
    background: transparent;
    color: var(--ink-soft);
    font-family: inherit;
    font-size: 12.5px;
    font-weight: 700;
    padding: 7px 12px;
    border-radius: 8px;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    white-space: nowrap;
    transition: all 0.15s ease;
  }

  .screen-tab:hover {
    color: var(--ink);
  }

  .screen-tab.active {
    background: #ffffff;
    color: #1d4ed8;
    box-shadow: 0 2px 6px rgba(15, 23, 42, 0.1);
  }

  .tab-count {
    font-size: 11px;
    font-weight: 800;
    padding: 1px 6px;
    border-radius: 999px;
    background: #dbeafe;
    color: #1d4ed8;
  }

  .screen-tab:not(.active) .tab-count {
    background: rgba(15, 23, 42, 0.09);
    color: var(--ink-soft);
  }

  .frame-actions {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }

  .hdr-btn {
    appearance: none;
    border: 1px solid var(--border);
    background: #ffffff;
    color: var(--ink-soft);
    font-family: inherit;
    font-size: 12px;
    font-weight: 800;
    min-width: 30px;
    height: 30px;
    padding: 0 8px;
    border-radius: 8px;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    transition: all 0.14s ease;
  }

  .hdr-btn:hover {
    background: #f1f5f9;
    color: var(--ink);
  }

  .hdr-btn.active {
    background: #eff6ff;
    border-color: #2563eb;
    color: #1d4ed8;
  }

  .hdr-btn.close:hover {
    background: #fff1f2;
    border-color: #fda4af;
    color: #e11d48;
  }

  .tab-hint {
    text-align: center;
    font-size: 10.5px;
    color: var(--ink-muted);
    font-weight: 600;
  }

  .kbd {
    display: inline-block;
    padding: 0 5px;
    border-radius: 4px;
    background: #ffffff;
    border: 1px solid #cbd5e1;
    font-size: 10px;
    font-weight: 700;
    color: var(--ink-soft);
  }

  /* 2. ESTADOS DE CARGA Y ERROR */
  .views-host {
    flex: 1 1 auto;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  .tg-state-box {
    flex: 1 1 auto;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 18px;
    padding: 28px 36px;
    background: var(--stage-bg);
    text-align: center;
  }

  .tg-loading-jp {
    font-family: var(--jp, 'Noto Sans JP', 'Yu Gothic UI', sans-serif);
    font-size: calc(var(--fs-chunk) + 4px);
    font-weight: 700;
    color: var(--ink);
    max-width: 980px;
    line-height: 1.5;
  }

  .tg-loading-sub {
    font-size: 14px;
    font-weight: 600;
    color: var(--ink-muted);
  }

  .tg-skel-stack {
    display: flex;
    flex-direction: column;
    gap: 6px;
    width: 100%;
  }

  .tg-skel-grid {
    width: min(760px, 100%);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 14px;
  }

  .tg-skel-row {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 12px;
  }

  .tg-skel {
    border-radius: 10px;
    background: linear-gradient(90deg, #e2e8f0 25%, #f1f5f9 50%, #e2e8f0 75%);
    background-size: 200% 100%;
    animation: tg-shimmer 1.35s ease-in-out infinite;
  }

  @keyframes tg-shimmer {
    0% { background-position: 200% 0; }
    100% { background-position: -200% 0; }
  }

  .tg-err-head {
    color: #be123c;
    font-weight: 700;
  }

  .tg-muted {
    color: var(--ink-muted);
    font-weight: 500;
  }

  .tg-error-body {
    max-width: 620px;
    padding: 12px 16px;
    border-radius: 12px;
    background: #fff1f2;
    border: 1px solid #fda4af;
    color: #be123c;
    font-size: 14.5px;
    font-weight: 600;
    line-height: 1.45;
  }

  .tg-retry-btn {
    appearance: none;
    border: none;
    background: #2563eb;
    color: #ffffff;
    font-family: inherit;
    font-size: 14px;
    font-weight: 700;
    padding: 9px 20px;
    border-radius: 999px;
    cursor: pointer;
    box-shadow: 0 4px 12px rgba(37, 99, 235, 0.25);
  }

  .tg-retry-btn:hover {
    background: #1d4ed8;
  }

  /* 3. VISTAS MAPA Y VERBOS */
  .view-screen {
    flex: 1 1 auto;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow-y: auto;
  }

  .view-screen.is-hidden {
    display: none;
  }

  .view-screen.layout-side {
    flex-direction: row;
    align-items: stretch;
    overflow: hidden;
  }

  @media (max-width: 1150px) {
    .view-screen.layout-side {
      flex-direction: column;
      overflow-y: auto;
    }
  }

  .view-screen.layout-side .bands-wrap {
    flex: 1.18 1 0;
    min-width: 0;
    min-height: 0;
    overflow-y: auto;
    border-right: 1.5px solid var(--border);
  }

  .view-screen.layout-side .sentence-band {
    padding: 8px 10px 14px 10px;
  }

  @media (max-width: 1440px) {
    .view-screen.layout-side .bands-wrap {
      --fs-chunk: 16.5px;
      --fs-particle: 14px;
      --fs-gloss: 11.8px;
      --fs-mini: 9.8px;
      --gap-chunk: 7px;
    }
    .view-screen.layout-side .seg-jp {
      padding: 4px 4px 3px;
    }
    .view-screen.layout-side .seg-mini {
      padding: 2px 3.5px;
    }
    .view-screen.layout-side .ghost-card {
      min-width: 68px;
    }
  }

  .view-screen.layout-side .inline-short-panel {
    flex: 1 1 0;
    min-width: 0;
    min-height: 0;
    overflow-y: auto;
    border-top: none;
    padding: 10px 14px;
    justify-content: flex-start;
    background: var(--stage-bg);
  }

  .view-screen.layout-side .inline-short-panel > .v-card {
    margin: auto 0;
  }

  .bands-wrap {
    flex: 1 0 auto;
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--stage-bg);
  }

  .sentence-band {
    flex: 1 0 auto;
    min-width: 0;
    width: 100%;
    min-height: 0;
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 8px 18px 18px 14px;
    border-bottom: 1.5px solid var(--border);
    border-left: 5px solid var(--bc);
    background: #ffffff;
  }

  .sentence-band:nth-child(even) {
    background: var(--band-alt);
  }

  .sentence-band:last-child {
    border-bottom: none;
  }

  .band-id-col {
    flex: 0 0 auto;
    width: 96px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    text-align: center;
  }

  .band-num {
    width: 30px;
    height: 30px;
    border-radius: 9px;
    background: var(--bc);
    color: #ffffff;
    font-size: 15px;
    font-weight: 800;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    box-shadow: 0 2px 6px color-mix(in srgb, var(--bc) 32%, transparent);
  }

  .band-role {
    font-size: 11.5px;
    font-weight: 700;
    line-height: 1.2;
    color: var(--bc);
  }

  .band-scroll {
    flex: 1 1 auto;
    min-width: 0;
    overflow-x: auto;
    display: flex;
    align-items: center;
    justify-content: flex-start;
  }

  .row-stage {
    position: relative;
    width: max-content;
    min-width: 100%;
    margin: 0 auto;
    display: flex;
    flex-direction: column;
    align-items: center;
  }

  .row-arcs {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
    overflow: visible;
    z-index: 3;
  }

  .sentence-row {
    position: relative;
    z-index: 2;
    display: flex;
    align-items: flex-start;
    justify-content: center;
    gap: var(--gap-chunk);
    padding-top: 84px;
    padding-bottom: 6px;
  }

  /* Cajas envolventes: desc (Violeta), contrast (Naranja), quote (Azul claro) */
  .clause-box {
    position: relative;
    display: flex;
    align-items: flex-start;
    gap: 9px;
    padding: 7px 10px 24px;
    margin-top: -7px;
    border-radius: 13px;
    background: #f5f3ff;
    border: 1.5px solid #c4b5fd;
  }

  .clause-box[data-kind='contrast'] {
    background: #fff7ed;
    border-color: #fdba74;
  }

  .clause-box[data-kind='quote'] {
    background: #f0f9ff;
    border-color: #7dd3fc;
  }

  .clause-label {
    position: absolute;
    left: 50%;
    bottom: -10px;
    transform: translateX(-50%);
    white-space: nowrap;
    font-size: 11px;
    font-weight: 700;
    padding: 1.5px 10px;
    border-radius: 999px;
    background: #ffffff;
    color: #6d28d9;
    border: 1px solid #c4b5fd;
  }

  .clause-box[data-kind='contrast'] .clause-label {
    color: #c2410c;
    border-color: #fdba74;
  }

  .clause-box[data-kind='quote'] .clause-label {
    color: #0369a1;
    border-color: #7dd3fc;
  }

  /* Bloques */
  .chunk {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    transition: opacity 0.16s ease;
  }

  .chunk-pill {
    display: inline-flex;
    align-items: stretch;
    border-radius: 10px;
    background: #ffffff;
    border: 1.5px solid color-mix(in srgb, var(--pill-border, #cbd5e1) 60%, #cbd5e1);
    box-shadow: 0 3px 9px rgba(15, 23, 42, 0.06);
    overflow: hidden;
    transition: transform 0.14s ease, box-shadow 0.14s ease, border-color 0.14s ease;
  }

  .chunk.is-clickable .chunk-pill {
    cursor: pointer;
    border-color: #94a3b8;
    box-shadow: 0 4px 12px rgba(15, 23, 42, 0.09);
  }

  .chunk.is-clickable .chunk-pill:hover {
    transform: translateY(-2px);
    box-shadow: 0 7px 18px rgba(37, 99, 235, 0.16);
    border-color: #3b82f6;
  }

  .chunk-word {
    padding: 6px 10px 5px;
    font-family: var(--jp, 'Noto Sans JP', 'Yu Gothic UI', sans-serif);
    font-size: var(--fs-chunk);
    font-weight: 700;
    line-height: 1.28;
    color: var(--c, var(--c-base));
    white-space: nowrap;
    display: inline-flex;
    align-items: flex-end;
  }

  .seg-strip {
    display: inline-flex;
    align-items: stretch;
  }

  .word-seg-col {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: flex-end;
    background: color-mix(in srgb, var(--seg-c) 6%, #ffffff);
  }

  .word-seg-col + .word-seg-col {
    border-left: 1px dashed rgba(15, 23, 42, 0.15);
  }

  .seg-jp {
    padding: 5px 7px 4px;
    font-family: var(--jp, 'Noto Sans JP', 'Yu Gothic UI', sans-serif);
    font-size: var(--fs-chunk);
    font-weight: 700;
    line-height: 1.25;
    color: var(--seg-c);
    white-space: nowrap;
  }

  .seg-mini {
    width: 100%;
    text-align: center;
    padding: 2px 6px;
    font-size: var(--fs-mini);
    font-weight: 700;
    color: var(--seg-c);
    background: color-mix(in srgb, var(--seg-c) 12%, #ffffff);
    border-top: 2px solid var(--seg-c);
    white-space: nowrap;
  }

  .verb-jump-hint {
    font-size: 10.5px;
    font-weight: 700;
    color: #2563eb;
    opacity: 0.88;
  }

  .big-frame :global(ruby rt) {
    font-size: var(--fs-rt);
    font-weight: 500;
    color: #64748b;
    user-select: none;
  }

  .chunk-particle {
    padding: 6px 9px 5px;
    display: flex;
    align-items: flex-end;
    font-family: var(--jp, 'Noto Sans JP', 'Yu Gothic UI', sans-serif);
    font-size: var(--fs-particle);
    font-weight: 700;
    color: #ffffff;
    background: var(--pc, var(--c-focus));
    white-space: nowrap;
  }

  /* Omitidos */
  .ghost-card {
    display: flex;
    flex-direction: column;
    align-items: center;
    min-width: 88px;
    border-radius: 10px;
    border: 1.8px dashed #0284c7;
    background: repeating-linear-gradient(
      -45deg,
      #f0f9ff,
      #f0f9ff 5px,
      #ffffff 5px,
      #ffffff 10px
    );
    overflow: hidden;
  }

  .ghost-banner {
    width: 100%;
    text-align: center;
    font-size: 9px;
    font-weight: 800;
    letter-spacing: 0.05em;
    text-transform: uppercase;
    padding: 2px 6px;
    background: #e0f2fe;
    color: #0369a1;
    border-bottom: 1px dashed #7dd3fc;
  }

  .ghost-body {
    padding: 3px 9px 4px;
    display: flex;
    flex-direction: column;
    align-items: center;
  }

  .ghost-es {
    font-size: calc(var(--fs-gloss) + 1.5px);
    font-weight: 800;
    color: #0369a1;
  }

  .ghost-jp-hint {
    font-family: var(--jp, 'Noto Sans JP', 'Yu Gothic UI', sans-serif);
    font-size: 10px;
    color: #64748b;
  }

  .chunk-gloss {
    font-size: var(--fs-gloss);
    font-weight: 700;
    color: var(--ink);
    text-align: center;
    line-height: 1.15;
  }

  .chunk-explain {
    font-size: calc(var(--fs-gloss) - 1.5px);
    color: var(--ink-soft);
    line-height: 1.15;
    font-weight: 600;
  }

  /* Arcos SVG dinámicos */
  .row-stage :global(.arc-group) {
    transition: opacity 0.16s ease;
  }
  .row-stage :global(.arc-path) {
    fill: none;
    stroke-width: 1.9;
    stroke-linecap: round;
  }
  .row-stage :global(.arc-path.is-ghost) {
    stroke-dasharray: 4.5 3.5;
  }
  .row-stage :global(.arc-pill-bg) {
    fill: #ffffff;
    stroke-width: 1.2;
    rx: 8;
    ry: 8;
  }
  .row-stage :global(.arc-pill-text) {
    font-family: 'Inter', system-ui, sans-serif;
    font-size: var(--fs-arc);
    font-weight: 700;
    text-anchor: middle;
    dominant-baseline: central;
  }

  .row-stage:global(.is-hovering) .chunk:not(.hl),
  .row-stage:global(.is-hovering) :global(.arc-group:not(.hl)) {
    opacity: 0.22;
  }

  .row-stage:global(.is-hovering) :global(.arc-group.hl .arc-path) {
    stroke-width: 2.7;
  }

  /* DISEÑO A */
  .inline-short-panel {
    flex: 0 0 auto;
    padding: 12px 24px 14px;
    border-top: 1.5px solid var(--border);
    background: var(--stage-bg);
    display: flex;
    flex-direction: column;
    align-items: center;
  }

  .inline-short-panel.is-multi {
    padding: 8px 16px 10px;
  }

  .inline-short-panel > .v-card {
    width: 100%;
    max-width: 980px;
  }

  .inline-verbs-grid {
    width: 100%;
    max-width: 1520px;
    display: grid;
    grid-template-columns: repeat(var(--vcols, 2), minmax(0, 1fr));
    gap: 14px;
    align-items: stretch;
  }

  .inline-notes-strip {
    width: 100%;
    max-width: 980px;
    margin-top: 8px;
  }

  .inline-short-panel.is-multi .inline-notes-strip {
    max-width: 1520px;
  }

  .verbs-screen-body {
    flex: 1 1 auto;
    min-height: 0;
    padding: 14px 18px;
    background: var(--stage-bg);
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .verbs-grid {
    flex: 1 1 auto;
    display: grid;
    grid-template-columns: repeat(var(--vcols, 3), minmax(0, 1fr));
    gap: 16px;
    align-items: stretch;
  }

  .verbs-grid.is-single {
    width: 100%;
    max-width: 980px;
    margin: 0 auto;
  }

  @media (max-width: 1120px) {
    .verbs-grid,
    .inline-verbs-grid {
      grid-template-columns: 1fr;
    }
  }

  .v-card {
    background: #ffffff;
    border: 1.5px solid var(--border);
    border-top: 5px solid var(--bc);
    border-radius: 15px;
    box-shadow: 0 6px 20px rgba(15, 23, 42, 0.05);
    padding: 12px 15px;
    display: flex;
    flex-direction: column;
    gap: 9px;
    min-width: 0;
    transition: box-shadow 0.25s ease;
  }

  .v-card.is-spotlight {
    box-shadow: 0 0 0 3.5px color-mix(in srgb, var(--bc) 40%, transparent), 0 12px 28px rgba(15, 23, 42, 0.14);
  }

  .v-source {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 9px;
    border-radius: 8px;
    background: color-mix(in srgb, var(--bc) 7%, #f8fafc);
    border: 1px solid color-mix(in srgb, var(--bc) 24%, transparent);
    font-family: var(--jp, 'Noto Sans JP', 'Yu Gothic UI', sans-serif);
    font-size: var(--fs-src);
    color: var(--ink-soft);
    line-height: 1.3;
  }

  .v-source :global(mark) {
    background: color-mix(in srgb, var(--bc) 18%, #ffffff);
    color: var(--ink);
    font-weight: 800;
    padding: 0 5px;
    border-radius: 5px;
  }

  .v-hero {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
    padding-bottom: 7px;
    border-bottom: 1.5px solid var(--border-soft);
  }

  .v-hero-word {
    font-family: var(--jp, 'Noto Sans JP', 'Yu Gothic UI', sans-serif);
    font-size: var(--fs-hero);
    font-weight: 800;
    letter-spacing: 0.02em;
  }

  .v-base-pill {
    font-size: calc(var(--fs-flow-why) - 0.3px);
    font-weight: 600;
    color: var(--ink-soft);
    padding: 2.5px 9px;
    border-radius: 999px;
    background: #f1f5f9;
    border: 1px solid var(--border);
  }

  .v-base-pill strong {
    font-family: var(--jp, 'Noto Sans JP', 'Yu Gothic UI', sans-serif);
    color: var(--ink);
  }

  .flow-list {
    flex: 1 1 auto;
    display: flex;
    flex-direction: column;
    justify-content: center;
  }

  .flow-connector {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 2.5px 0 2.5px 18px;
  }

  .flow-arrow-stem {
    width: 20px;
    text-align: center;
    color: var(--sc);
    font-size: 14px;
    font-weight: 900;
    line-height: 1;
  }

  .flow-add-pill {
    display: inline-flex;
    align-items: center;
    flex-shrink: 0;
    white-space: nowrap;
    padding: 1.5px 9px;
    border-radius: 999px;
    background: var(--sc);
    color: #ffffff;
    font-family: var(--jp, 'Noto Sans JP', 'Yu Gothic UI', sans-serif);
    font-size: calc(var(--fs-flow-why) + 0.3px);
    font-weight: 800;
    box-shadow: 0 2px 5px color-mix(in srgb, var(--sc) 32%, transparent);
  }

  .flow-add-tag {
    font-size: calc(var(--fs-flow-why) - 0.8px);
    font-weight: 700;
    color: var(--sc);
  }

  .flow-node {
    padding: 7px 11px;
    border-radius: 11px;
    background: #f8fafd;
    border: 1.5px solid color-mix(in srgb, var(--sc) 35%, var(--border));
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .flow-node.is-final-step {
    background: color-mix(in srgb, var(--sc) 6%, #ffffff);
    border: 2px solid var(--sc);
    box-shadow: 0 4px 12px color-mix(in srgb, var(--sc) 13%, transparent);
  }

  .flow-node-main {
    display: flex;
    align-items: baseline;
    flex-wrap: wrap;
    gap: 6px 9px;
  }

  .flow-jp {
    font-family: var(--jp, 'Noto Sans JP', 'Yu Gothic UI', sans-serif);
    font-size: var(--fs-flow-jp);
    font-weight: 700;
    white-space: nowrap;
  }

  .flow-jp .old {
    color: #94a3b8;
    font-weight: 600;
  }

  .flow-jp .new {
    color: var(--sc);
    font-weight: 900;
    border-bottom: 2.5px solid var(--sc);
    padding-bottom: 0.5px;
  }

  .flow-eq {
    color: #94a3b8;
    font-weight: 800;
    font-size: 13.5px;
  }

  .es-diff {
    font-size: var(--fs-flow-es);
    font-weight: 600;
    color: #64748b;
    line-height: 1.28;
  }

  .es-diff :global(.hl) {
    color: var(--sc);
    background: color-mix(in srgb, var(--sc) 13%, #ffffff);
    padding: 0.5px 5.5px;
    border-radius: 6px;
    font-weight: 800;
    border-bottom: 2px solid color-mix(in srgb, var(--sc) 55%, transparent);
  }

  .is-final-step .es-diff {
    color: var(--ink);
    font-weight: 700;
  }

  .step-why {
    font-size: var(--fs-flow-why);
    line-height: 1.35;
    color: var(--ink-soft);
  }

  .step-why :global(strong) {
    font-family: var(--jp, 'Noto Sans JP', 'Yu Gothic UI', sans-serif);
    color: var(--ink);
  }

  .v-card.is-dense {
    padding: 8px 13px;
    gap: 5px;
  }
  .v-card.is-dense .v-hero {
    padding-bottom: 5px;
  }
  .v-card.is-dense .flow-connector {
    padding: 1.5px 0 1.5px 14px;
  }
  .v-card.is-dense .flow-node {
    padding: 4.5px 10px;
    gap: 1.5px;
  }

  /* Notas rápidas */
  .quick-notes-strip {
    flex: 0 0 auto;
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
  }

  .qnote-card {
    flex: 1 1 340px;
    padding: 8px 13px;
    border-radius: 10px;
    background: #ffffff;
    border: 1px solid var(--border);
    border-left: 4px solid var(--bc);
    font-size: var(--fs-flow-why);
    line-height: 1.38;
    color: var(--ink-soft);
    display: flex;
    align-items: baseline;
    gap: 8px;
  }

  .qnote-card :global(strong) {
    font-family: var(--jp, 'Noto Sans JP', 'Yu Gothic UI', sans-serif);
    color: var(--ink);
  }

  /* Leyenda */
  .legend-bar {
    flex: 0 0 auto;
    padding: 7px 18px;
    border-top: 1px solid var(--border);
    background: #f3f6fb;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px 14px;
    font-size: 12px;
    color: var(--ink-muted);
  }

  .legend-items {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 13px;
  }

  .legend-item {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    color: var(--ink-soft);
    font-weight: 600;
  }

  .legend-swatch {
    width: 10px;
    height: 10px;
    border-radius: 3px;
  }

  .legend-swatch.dashed {
    background: transparent !important;
    border: 1.6px dashed var(--c-voice);
  }

  .mode-status {
    font-weight: 600;
    color: var(--ink-soft);
  }
</style>
