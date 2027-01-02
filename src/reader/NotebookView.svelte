<script lang="ts">
  // Cuaderno de estudio unificado (Propuesta 1 · Palabras + Frases):
  // se usa como ventana modal en 1 pantalla (Overlay) y como pestaña integrada en 2 pantallas (Reader).
  import { onMount } from 'svelte';
  import type {
    AnkiState,
    AudioEngineStatus,
    QueuedCard,
    QueueSummary,
    ReaderLine,
  } from '../lib/novel-types';
  import { lineHtml } from './render';
  import { demo, mediaUrl, showReading } from './util';
  import { demoShot } from './demo';
  import TranslationGraphView from './TranslationGraphView.svelte';

  let {
    mode = 'modal',
    cards = [],
    summary = null,
    allSummary = null,
    scopeAll = false,
    anki = null,
    audioEngine = null,
    furigana = true,
    couchMode = false,
    onclose,
    onrefresh,
    onsync,
    ondelete,
    onrequeue,
  }: {
    mode?: 'modal' | 'embedded';
    cards: QueuedCard[];
    summary: QueueSummary | null;
    allSummary?: QueueSummary | null;
    scopeAll?: boolean;
    anki: AnkiState | null;
    audioEngine: AudioEngineStatus | null;
    furigana: boolean;
    couchMode?: boolean;
    onclose?: () => void;
    onrefresh: (scopeAll: boolean) => void;
    onsync: () => void;
    ondelete: (id: string) => void;
    onrequeue: (id: string) => void;
  } = $props();

  type KindFilter = 'all' | 'word' | 'sentence';
  const FILTERS: KindFilter[] = ['all', 'word', 'sentence'];

  let kindFilter = $state<KindFilter>('all');
  let query = $state('');
  let selId = $state<string | null>(null);
  let confirmDelId = $state<string | null>(null);
  let graphCard = $state<QueuedCard | null>(null);
  let graphScreen = $state<'map' | 'verbs'>('map');
  let audioEl = $state<HTMLAudioElement | undefined>();
  let wordAudioEl = $state<HTMLAudioElement | undefined>();

  onMount(() => {
    onrefresh(scopeAll);
  });

  const counts = $derived.by(() => {
    let word = 0;
    let sentence = 0;
    for (const c of cards) {
      if (c.kind === 'word') word++;
      else sentence++;
    }
    return { all: cards.length, word, sentence };
  });

  const filtered = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return cards.filter((c) => {
      if (kindFilter !== 'all' && c.kind !== kindFilter) return false;
      if (!q) return true;
      return (
        c.text.toLowerCase().includes(q) ||
        (c.wordBase?.toLowerCase().includes(q) ?? false) ||
        (c.translation?.toLowerCase().includes(q) ?? false) ||
        (c.who?.toLowerCase().includes(q) ?? false) ||
        c.gameName.toLowerCase().includes(q) ||
        c.note.toLowerCase().includes(q)
      );
    });
  });

  $effect(() => {
    if (!filtered.length) {
      selId = null;
      return;
    }
    if (!selId || !filtered.some((c) => c.id === selId)) {
      selId = filtered[0].id;
    }
  });

  const sel = $derived(filtered.find((c) => c.id === selId) ?? filtered[0] ?? null);
  const pendingTotal = $derived((anki?.queue?.pending ?? summary?.pending ?? 0) + (anki?.queue?.error ?? summary?.error ?? 0));

  function cardAsLine(c: QueuedCard): ReaderLine {
    return {
      id: 0,
      at: c.createdAt,
      who: c.who,
      color: null,
      text: c.text,
      toks: c.toks,
      words: c.words,
      grammar: c.grammar,
    };
  }

  function shotSrc(c: QueuedCard): string {
    if (demo) return demoShot(1);
    return c.shot ? mediaUrl(c.shot) : '';
  }

  function audioSrc(c: QueuedCard): string {
    if (demo || !c.audio) return '';
    return mediaUrl(c.audio);
  }

  function wordAudioSrc(c: QueuedCard): string {
    if (demo || !c.wordAudio) return '';
    return mediaUrl(c.wordAudio);
  }

  function statusInfo(c: QueuedCard): { label: string; cls: 'ok' | 'bad' | 'info' } {
    if (c.status === 'synced') return { label: 'En Anki', cls: 'ok' };
    if (c.status === 'error') return { label: 'Error', cls: 'bad' };
    return { label: 'Pendiente', cls: 'info' };
  }

  function audioLabel(c: QueuedCard): string {
    if (c.kind === 'word') {
      if (c.wordAudio && c.audio) return 'Palabra + frase';
      if (c.wordAudio) return 'Pronunciación';
      if (c.audio) return 'Solo frase';
      return 'Sin audio';
    }
    if (c.audio && c.audioKind === 'synth') return 'Voz sintética';
    if (c.audio) return 'Audio MP3';
    return 'Sin audio';
  }

  function playSelWordAudio() {
    if (!wordAudioEl) return;
    audioEl?.pause();
    wordAudioEl.currentTime = 0;
    void wordAudioEl.play().catch(() => {});
  }

  function playSelAudio() {
    if (wordAudioEl && !audioEl) {
      playSelWordAudio();
      return;
    }
    if (!audioEl) return;
    wordAudioEl?.pause();
    audioEl.currentTime = 0;
    void audioEl.play().catch(() => {});
  }

  function pick(id: string) {
    selId = id;
    confirmDelId = null;
  }

  function removeCard(id: string) {
    if (confirmDelId !== id) {
      confirmDelId = id;
      return;
    }
    confirmDelId = null;
    ondelete(id);
  }

  function stepSelection(delta: number) {
    if (!filtered.length) return;
    const idx = Math.max(0, filtered.findIndex((c) => c.id === selId));
    const next = (idx + delta + filtered.length) % filtered.length;
    pick(filtered[next].id);
  }

  function stepFilter(delta: number) {
    const idx = FILTERS.indexOf(kindFilter);
    kindFilter = FILTERS[(idx + delta + FILTERS.length) % FILTERS.length];
    confirmDelId = null;
  }

  export function padAction(action: string) {
    if (graphCard) {
      if (action === 'close') {
        graphCard = null;
      } else if (action === 'verbsToggle' || action === 'verbsHoldStart' || action === 'screenVerbs') {
        graphScreen = graphScreen === 'map' ? 'verbs' : 'map';
      } else if (action === 'verbsHoldEnd' || action === 'screenMap') {
        graphScreen = 'map';
      }
      return;
    }
    if (action === 'close') {
      onclose?.();
    } else if (action === 'wordPrev') {
      stepFilter(-1);
    } else if (action === 'wordNext') {
      stepFilter(1);
    } else if (action === 'scrollUp' || action === 'translate') {
      stepSelection(-1);
    } else if (action === 'scrollDown' || action === 'explain') {
      stepSelection(1);
    } else if (action === 'advanceClose' || action === 'trConfirm') {
      if (sel?.wordAudio) playSelWordAudio();
      else if (sel?.audio) playSelAudio();
      else if (sel?.graph) {
        graphCard = sel;
        graphScreen = 'map';
      }
    } else if (action === 'known') {
      if (sel?.graph) {
        graphCard = sel;
        graphScreen = 'map';
      }
    } else if (action === 'saveQuick' || action === 'anki') {
      onsync();
    }
  }

  function onKey(e: KeyboardEvent) {
    if (mode !== 'modal') return;
    const t = e.target as HTMLElement | null;
    if (e.key === 'Escape') {
      if (graphCard) {
        graphCard = null;
        e.stopPropagation();
        return;
      }
      if (t && (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA')) {
        t.blur();
        e.stopPropagation();
        return;
      }
      onclose?.();
      e.stopPropagation();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

{#snippet bodyContent()}
  <header class="nb-head">
    {#if mode === 'modal'}
      <span class="nb-gem" aria-hidden="true">
        <svg class="nb-ic" viewBox="0 0 24 24">
          <path d="M4 19.5A2.5 2.5 0 0 1 6.5 17H20" />
          <path d="M6.5 2H20v20H6.5A2.5 2.5 0 0 1 4 19.5v-15A2.5 2.5 0 0 1 6.5 2z" />
        </svg>
      </span>
      <h3>Cuaderno de estudio</h3>
    {/if}

    <div class="nb-seg" role="tablist" aria-label="Filtrar tarjetas">
      <button type="button" role="tab" aria-selected={kindFilter === 'all'} class:on={kindFilter === 'all'} onclick={() => (kindFilter = 'all')}>
        Todo ({counts.all})
      </button>
      <button type="button" role="tab" aria-selected={kindFilter === 'word'} class:on={kindFilter === 'word'} onclick={() => (kindFilter = 'word')}>
        Palabras ({counts.word})
      </button>
      <button type="button" role="tab" aria-selected={kindFilter === 'sentence'} class:on={kindFilter === 'sentence'} onclick={() => (kindFilter = 'sentence')}>
        Frases ({counts.sentence})
      </button>
    </div>

    {#if allSummary && allSummary.total > (summary?.total ?? 0)}
      <button
        type="button"
        class="nb-btn"
        class:active={scopeAll}
        onclick={() => onrefresh(!scopeAll)}
        title="Ver tarjetas solo de esta novela o de todas las novelas"
      >
        {scopeAll ? `Todas (${allSummary.total})` : 'Esta novela'}
      </button>
    {/if}

    <input
      class="nb-search"
      type="search"
      placeholder="Buscar palabra, frase o traducción…"
      bind:value={query}
    />

    <span class="nb-sp"></span>

    <span class="nb-status" class:ok={!!anki?.ok || pendingTotal === 0} class:warn={!!audioEngine && !audioEngine.ready}>
      <i class="nb-dot"></i>
      {#if anki?.clientHost}
        Vía {anki.clientHost}
      {:else if anki?.ok}
        Anki listo
      {:else}
        Cola local
      {/if}
      {#if audioEngine}
        · {audioEngine.ready ? 'Motor neural activo' : audioEngine.installing ? `Motor ${audioEngine.progress}%` : 'Sin motor audio'}
      {/if}
    </span>

    <button type="button" class="nb-btn primary" disabled={anki?.syncing} onclick={onsync}>
      <svg class="nb-ic s" viewBox="0 0 24 24" aria-hidden="true">
        <path d="M21 12a9 9 0 1 1-2.64-6.36" />
        <path d="M21 3v6h-6" />
      </svg>
      {anki?.syncing ? 'Sincronizando…' : pendingTotal > 0 ? `Sincronizar (${pendingTotal})` : 'Sincronizar'}
    </button>

    {#if mode === 'modal' && onclose}
      <button type="button" class="nb-btn" onclick={onclose} aria-label="Cerrar cuaderno">Cerrar (B)</button>
    {/if}
  </header>

  <div class="nb-grid">
    <div class="nb-list">
      {#each filtered as c (c.id)}
        {@const st = statusInfo(c)}
        {@const thumb = shotSrc(c)}
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
        <div class="nb-row" class:on={sel?.id === c.id} onclick={() => pick(c.id)}>
          <div class="nb-thumb">
            {#if thumb}
              <img src={thumb} alt="" loading="lazy" />
            {:else}
              <svg class="nb-ic s" viewBox="0 0 24 24" aria-hidden="true">
                <rect x="3" y="5" width="18" height="14" rx="2" />
                <circle cx="9" cy="10" r="1.5" />
                <path d="M21 15l-5-5L5 19" />
              </svg>
            {/if}
          </div>
          <div class="nb-row-tx">
            <b lang="ja">
              {#if c.kind === 'word' && c.wordBase}
                <span class="nb-word">{c.wordBase}</span>
                <span class="nb-sep">·</span>
              {/if}
              {c.text}
            </b>
            <small>{c.gameName} · {c.translation ?? c.deck}</small>
          </div>
          <div class="nb-row-tags">
            {#if c.wordAudio || c.audio}
              <span class="nb-tag ok" title={audioLabel(c)}>
                <svg class="nb-ic xs" viewBox="0 0 24 24" aria-hidden="true">
                  <polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5" />
                  <path d="M15.54 8.46a5 5 0 0 1 0 7.07" />
                </svg>
              </span>
            {/if}
            <span class="nb-tag {st.cls}">{st.label}</span>
          </div>
        </div>
      {:else}
        <div class="nb-empty">
          <svg class="nb-ic lg" viewBox="0 0 24 24" aria-hidden="true">
            <path d="M4 19.5A2.5 2.5 0 0 1 6.5 17H20" />
            <path d="M6.5 2H20v20H6.5A2.5 2.5 0 0 1 4 19.5v-15A2.5 2.5 0 0 1 6.5 2z" />
          </svg>
          <strong>{query ? 'Ninguna tarjeta coincide con la búsqueda' : 'Todavía no hay tarjetas guardadas'}</strong>
          <span>
            {query
              ? 'Prueba con otra palabra o cambia el filtro de arriba.'
              : 'Guarda una frase con + Frase (F / mando ↓) o una palabra desde el diccionario: aparecerán aquí listas para Anki.'}
          </span>
        </div>
      {/each}
    </div>

    <aside class="nb-det">
      {#if sel}
        {@const st = statusInfo(sel)}
        {@const hero = shotSrc(sel)}
        {@const aud = audioSrc(sel)}
        {@const waud = wordAudioSrc(sel)}
        <div class="nb-hero" class:nohero={!hero}>
          {#if hero}
            <img src={hero} alt="Captura de la escena" />
          {/if}
          <div class="nb-hero-bar">
            <span class="nb-pill-dark">{sel.gameName}{#if sel.who} · {sel.who}{/if}</span>
            <span class="nb-pill-dark">{sel.deck}</span>
            <span class="nb-pill-dark">{audioLabel(sel)}</span>
            <span class="nb-pill-dark {st.cls}">{st.label}</span>
          </div>
        </div>

        {#if sel.kind === 'word' && sel.wordBase}
          {@const d0 = sel.word?.defs?.[0]}
          <div class="nb-whead">
            <strong class="nb-wterm" lang="ja">{sel.wordBase}</strong>
            {#if d0?.reading && showReading(sel.wordBase, d0.reading)}
              <span class="nb-wread" lang="ja">【{d0.reading}】</span>
            {/if}
            {#if d0?.senses?.[0]}
              <span class="nb-wgloss">{d0.senses.slice(0, 2).map((s) => s.glosses.slice(0, 2).join(', ')).join(' · ')}</span>
            {/if}
          </div>
        {/if}

        <p class="nb-jp" lang="ja">{@html lineHtml(cardAsLine(sel), furigana, {})}</p>

        <p class="nb-tr">
          {sel.translation ?? 'Traducción y gráfico v2 pendientes de generar en segundo plano.'}
        </p>

        {#if sel.note}
          <div class="nb-note">Nota: {sel.note}</div>
        {/if}

        {#if sel.status === 'error' && sel.lastError}
          <div class="nb-err">{sel.lastError}</div>
        {/if}

        {#if waud}
          <div class="nb-aud">
            <audio bind:this={wordAudioEl} controls src={waud}></audio>
          </div>
        {/if}

        {#if aud}
          <div class="nb-aud">
            <audio bind:this={audioEl} controls src={aud}></audio>
          </div>
        {/if}

        <div class="nb-acts">
          {#if waud}
            <button type="button" class="nb-btn primary" onclick={playSelWordAudio}>
              <svg class="nb-ic s" viewBox="0 0 24 24" aria-hidden="true">
                <polygon points="6 4 20 12 6 20 6 4" />
              </svg>
              Oír palabra
            </button>
          {/if}
          {#if aud}
            <button type="button" class="nb-btn" class:primary={!waud} onclick={playSelAudio}>
              <svg class="nb-ic s" viewBox="0 0 24 24" aria-hidden="true">
                <polygon points="6 4 20 12 6 20 6 4" />
              </svg>
              {waud ? 'Oír frase' : 'Oír audio'}
            </button>
          {/if}
          {#if sel.graph}
            <button type="button" class="nb-btn" onclick={() => { graphCard = sel; graphScreen = 'map'; }}>
              Ver gráfico v2
            </button>
          {/if}
          {#if sel.status !== 'pending'}
            <button type="button" class="nb-btn" onclick={() => onrequeue(sel.id)}>
              Re-encolar
            </button>
          {/if}
          <span class="nb-sp"></span>
          <button type="button" class="nb-btn bad" onclick={() => removeCard(sel.id)}>
            {confirmDelId === sel.id ? 'Confirmar borrado' : 'Borrar'}
          </button>
        </div>
      {:else}
        <div class="nb-empty">
          <strong>Selecciona una palabra o frase</strong>
          <span>Aquí verás su captura, audio MP3, traducción y gráfico v2.</span>
        </div>
      {/if}
    </aside>
  </div>

  {#if couchMode && mode === 'modal'}
    <footer class="nb-foot-hints" aria-hidden="true">
      <span><b>←→</b> Filtro</span>
      <span><b>LB/LT</b> Subir/Bajar</span>
      <span><b>A</b> Oír audio</span>
      <span><b>Y</b> Gráfico v2</span>
      <span><b>X</b> Sincronizar</span>
      <span><b>B</b> Cerrar</span>
    </footer>
  {/if}
{/snippet}

{#if mode === 'modal'}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="nb-veil" onclick={(e) => e.target === e.currentTarget && onclose?.()}>
    <div class="nb-win" role="dialog" aria-label="Cuaderno de estudio">
      {@render bodyContent()}
    </div>
  </div>
{:else}
  <section class="nb-embedded" aria-label="Cuaderno de estudio">
    {@render bodyContent()}
  </section>
{/if}

{#if graphCard && graphCard.graph}
  <TranslationGraphView
    open={true}
    mode="glossary"
    line={cardAsLine(graphCard)}
    prevLine={null}
    graph={graphCard.graph}
    modelUsed={graphCard.graph.model ?? null}
    {furigana}
    {couchMode}
    bind:activeScreen={graphScreen}
    onclose={() => (graphCard = null)}
  />
{/if}

<style>
  .nb-veil {
    position: fixed;
    inset: 0;
    z-index: 140;
    background: var(--scrim);
    backdrop-filter: blur(6px);
    -webkit-backdrop-filter: blur(6px);
    display: grid;
    place-items: center;
    padding: var(--s-4);
  }
  .nb-win {
    width: min(1080px, 100%);
    height: min(620px, 92vh);
    border-radius: var(--r-l);
    padding: var(--s-4) var(--s-5);
    background: var(--rd-modal, var(--panel));
    backdrop-filter: blur(18px) saturate(1.4);
    -webkit-backdrop-filter: blur(18px) saturate(1.4);
    box-shadow: inset 0 1.5px 0 var(--hl), 0 0 0 1px var(--line-2), var(--sh-3);
    display: flex;
    flex-direction: column;
    gap: var(--s-3);
    overflow: hidden;
    color: var(--ink);
  }
  .nb-embedded {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: var(--s-3);
    padding: var(--s-4);
    border-radius: var(--r-l);
    background: var(--rd-modal, var(--panel));
    box-shadow: inset 0 1.5px 0 var(--hl), 0 0 0 1px var(--line-2), var(--sh-1);
    overflow: hidden;
    color: var(--ink);
  }
  .nb-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--s-2);
    flex: none;
  }
  .nb-gem {
    width: 32px;
    height: 32px;
    border-radius: var(--r-s);
    background: var(--gv);
    color: var(--on);
    display: grid;
    place-items: center;
    flex: none;
    box-shadow: inset 0 1px 0 color-mix(in srgb, var(--on) 45%, transparent);
  }
  .nb-head h3 {
    margin: 0;
    font: 800 var(--t-xl)/1.15 var(--round);
    color: var(--ink);
  }
  .nb-sp {
    flex: 1;
  }
  .nb-ic {
    width: 18px;
    height: 18px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
    flex: none;
  }
  .nb-ic.s {
    width: 15px;
    height: 15px;
  }
  .nb-ic.xs {
    width: 13px;
    height: 13px;
  }
  .nb-ic.lg {
    width: 44px;
    height: 44px;
    color: var(--ink-3);
  }
  .nb-seg {
    display: inline-flex;
    padding: 3px;
    border-radius: var(--r-pill);
    background: var(--glass-in);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .nb-seg button {
    border: 0;
    background: transparent;
    color: var(--ink-2);
    font: 700 var(--t-s)/1 var(--round);
    padding: 7px 12px;
    border-radius: var(--r-pill);
    cursor: pointer;
    transition: background var(--d-1), color var(--d-1);
  }
  .nb-seg button.on {
    background: var(--gf);
    color: var(--on);
  }
  .nb-search {
    min-width: 180px;
    flex: 0 1 240px;
    height: 34px;
    padding: 0 14px;
    border: 0;
    border-radius: var(--r-pill);
    background: var(--glass-in);
    color: var(--ink);
    font: 500 var(--t-s)/1 var(--round);
    box-shadow: inset 0 0 0 1px var(--line-2);
    outline: none;
  }
  .nb-search:focus {
    box-shadow: inset 0 0 0 1.5px var(--f1);
  }
  .nb-status {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 6px 11px;
    border-radius: var(--r-pill);
    background: var(--glass-in);
    box-shadow: inset 0 0 0 1px var(--line-2);
    font: 700 var(--t-xs)/1 var(--round);
    color: var(--ink-2);
    white-space: nowrap;
  }
  .nb-status.ok {
    background: color-mix(in srgb, var(--ok) 14%, var(--glass-in));
    color: var(--ok-f);
  }
  .nb-status.warn {
    background: color-mix(in srgb, var(--warn) 18%, var(--glass-in));
    color: var(--ink);
  }
  .nb-dot {
    width: 7px;
    height: 7px;
    border-radius: var(--r-pill);
    background: var(--ok);
    display: inline-block;
  }
  .nb-status.warn .nb-dot {
    background: var(--warn);
  }
  .nb-btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 34px;
    padding: 0 13px;
    border: 0;
    border-radius: var(--r-pill);
    background: var(--glass-chip);
    color: var(--ink);
    font: 700 var(--t-s)/1 var(--round);
    cursor: pointer;
    box-shadow: inset 0 0 0 1px var(--line-2);
    transition: transform var(--d-1) var(--e-bounce), background var(--d-1);
    white-space: nowrap;
  }
  .nb-btn:hover:not(:disabled) {
    transform: scale(1.03);
  }
  .nb-btn:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .nb-btn.primary {
    background: var(--gf);
    color: var(--on);
    box-shadow: inset 0 1px 0 color-mix(in srgb, var(--on) 40%, transparent);
  }
  .nb-btn.active {
    background: color-mix(in srgb, var(--f1) 18%, var(--glass-chip));
    color: var(--f1);
    box-shadow: inset 0 0 0 1.5px var(--f1);
  }
  .nb-btn.bad {
    color: var(--bad-f);
  }

  .nb-grid {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(290px, 1fr) minmax(320px, 1.08fr);
    gap: var(--s-4);
  }
  @media (max-width: 820px) {
    .nb-grid {
      grid-template-columns: 1fr;
    }
  }
  .nb-list {
    display: flex;
    flex-direction: column;
    gap: var(--s-2);
    overflow-y: auto;
    padding-right: 4px;
    scrollbar-width: thin;
  }
  .nb-row {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 9px 10px;
    border-radius: var(--r-m);
    cursor: pointer;
    background: var(--glass-in);
    box-shadow: inset 0 0 0 1px var(--line);
    transition: transform var(--d-1) var(--e-soft), box-shadow var(--d-1);
  }
  .nb-row:hover {
    background: var(--glass-chip);
  }
  .nb-row.on {
    background: var(--glass-chip);
    box-shadow: inset 0 0 0 2px var(--f1);
    transform: translateX(2px);
  }
  .nb-thumb {
    width: 64px;
    height: 38px;
    border-radius: var(--r-xs);
    overflow: hidden;
    flex: none;
    background: var(--face);
    display: grid;
    place-items: center;
    color: var(--ink-3);
  }
  .nb-thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .nb-row-tx {
    flex: 1;
    min-width: 0;
  }
  .nb-row-tx b {
    display: block;
    font-family: var(--jp);
    font-size: var(--t-m);
    font-weight: 700;
    color: var(--ink);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .nb-word {
    color: var(--f1);
    font-weight: 800;
  }
  .nb-sep {
    color: var(--ink-3);
    margin: 0 4px;
  }
  .nb-row-tx small {
    display: block;
    font-size: var(--t-s);
    color: var(--ink-2);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    margin-top: 2px;
  }
  .nb-row-tags {
    display: flex;
    align-items: center;
    gap: 5px;
    flex: none;
  }
  .nb-tag {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 4px 8px;
    border-radius: var(--r-pill);
    font: 800 var(--t-xs)/1 var(--round);
    background: var(--glass-in);
    color: var(--ink-2);
  }
  .nb-tag.ok {
    background: color-mix(in srgb, var(--ok) 18%, transparent);
    color: var(--ok-f);
  }
  .nb-tag.info {
    background: color-mix(in srgb, var(--f1) 16%, transparent);
    color: var(--f1);
  }
  .nb-tag.bad {
    background: color-mix(in srgb, var(--bad) 18%, transparent);
    color: var(--bad-f);
  }

  .nb-det {
    padding: var(--s-4);
    border-radius: var(--r-m);
    background: var(--glass-in);
    box-shadow: inset 0 0 0 1px var(--line-2);
    display: flex;
    flex-direction: column;
    gap: 10px;
    overflow-y: auto;
    scrollbar-width: thin;
  }
  .nb-hero {
    position: relative;
    height: 126px;
    border-radius: var(--r-s);
    overflow: hidden;
    flex: none;
    background: var(--face);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .nb-hero.nohero {
    height: 54px;
    background: color-mix(in srgb, var(--f1) 10%, var(--face));
  }
  .nb-hero img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .nb-hero-bar {
    position: absolute;
    left: 8px;
    right: 8px;
    bottom: 8px;
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .nb-pill-dark {
    padding: 4px 9px;
    border-radius: var(--r-pill);
    background: color-mix(in srgb, var(--scrim) 84%, black);
    color: var(--on);
    font: 700 var(--t-xs)/1.1 var(--round);
  }
  .nb-pill-dark.ok {
    background: var(--ok-f);
  }
  .nb-pill-dark.bad {
    background: var(--bad-f);
  }
  .nb-whead {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 8px;
  }
  .nb-wterm {
    font-family: var(--jp);
    font-size: var(--t-2xl);
    font-weight: 800;
    color: var(--f1);
  }
  .nb-wread {
    font-family: var(--jp);
    font-size: var(--t-m);
    font-weight: 700;
    color: var(--ink-2);
  }
  .nb-wgloss {
    font-size: var(--t-s);
    color: var(--ink-2);
    font-weight: 500;
  }
  .nb-jp {
    margin: 0;
    font-family: var(--jp);
    font-size: var(--t-xl);
    font-weight: 700;
    line-height: 1.65;
    color: var(--ink);
  }
  .nb-jp :global(rt) {
    font-family: var(--round);
    font-size: 0.48em;
    color: var(--ink-2);
  }
  .nb-tr {
    margin: 0;
    font-size: var(--t-m);
    font-weight: 500;
    line-height: 1.45;
    color: var(--ink-2);
  }
  .nb-note {
    padding: 8px 12px;
    border-radius: var(--r-s);
    background: var(--glass-chip);
    font-size: var(--t-s);
    color: var(--ink);
  }
  .nb-err {
    padding: 8px 12px;
    border-radius: var(--r-s);
    background: color-mix(in srgb, var(--bad) 14%, transparent);
    color: var(--bad-f);
    font-size: var(--t-s);
    font-weight: 700;
  }
  .nb-aud audio {
    width: 100%;
    height: 36px;
  }
  .nb-acts {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    margin-top: auto;
    padding-top: 6px;
    border-top: 1px solid var(--line);
  }
  .nb-empty {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    text-align: center;
    gap: 8px;
    padding: var(--s-5);
    color: var(--ink-2);
  }
  .nb-empty strong {
    font: 800 var(--t-l)/1.2 var(--round);
    color: var(--ink);
  }
  .nb-empty span {
    font: 500 var(--t-s)/1.45 var(--round);
    max-width: 360px;
  }
  .nb-foot-hints {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 12px;
    padding-top: 8px;
    border-top: 1px solid var(--line);
    font: 700 var(--t-s)/1.1 var(--round);
    color: var(--ink-2);
    flex: none;
  }
  .nb-foot-hints b {
    display: inline-block;
    padding: 2px 8px;
    margin-right: 4px;
    border-radius: var(--r-pill);
    background: var(--glass-chip);
    box-shadow: inset 0 0 0 1px var(--line-2);
    color: var(--ink);
    font-size: var(--t-xs);
  }
  :global([data-theme='dark']) .nb-status.ok,
  :global([data-theme='dark']) .nb-tag.ok {
    color: var(--ok);
  }
  :global([data-theme='dark']) .nb-tag.bad,
  :global([data-theme='dark']) .nb-btn.bad,
  :global([data-theme='dark']) .nb-err {
    color: var(--bad);
  }
  :global([data-theme='dark']) .nb-tag.info,
  :global([data-theme='dark']) .nb-word,
  :global([data-theme='dark']) .nb-wterm {
    color: var(--v1);
  }
</style>
