<script lang="ts">
  // Ventana de ajuste y vista previa para guardar una palabra o frase en la cola local de Anki:
  // nunca se bloquea si Anki está cerrado, elige automáticamente Japonés::Vocabulario o Japonés::Frases,
  // soporta pista Click Card en palabras, forma de onda interactiva con recorte/rescate y mando de Xbox.
  import type { AnkiState, AudioInfo, ReaderLine, ShotRef, TranslationGraph, WordInfo } from '../lib/novel-types';
  import { sentenceWithWord } from './render';
  import { ICON, audioUrl, demo, fmtSecs, shotUrl, showReading } from './util';

  export interface SendOpts {
    shotLineId: number | null;
    audio: 'clip' | 'synth' | 'none';
    deck: string;
    model: string;
    wordHint: boolean;
    autoGraph: boolean;
    note: string;
  }

  let {
    line, word, translation, graph = null, anki, shots, audioInfo, hasSynth, audioVer, sending, error, couchMode = false, openTrimmer = false,
    onsend, onclose, onextract, ontrim, onexpand, oninstall, onsynth,
  }: {
    line: ReaderLine;
    word: WordInfo | null;
    translation: string | null;
    graph?: TranslationGraph | null;
    anki: AnkiState | null;
    shots: ShotRef[];
    audioInfo: AudioInfo | null;
    hasSynth: boolean;
    audioVer: number;
    sending: boolean;
    error: string;
    couchMode?: boolean;
    openTrimmer?: boolean;
    onsend: (o: SendOpts) => void;
    onclose: () => void;
    onextract: (force: boolean) => void;
    ontrim: (startMs: number, endMs: number) => void;
    onexpand: () => void;
    oninstall: () => void;
    onsynth: () => void;
  } = $props();

  const DEFAULT_WORDS = 'Japonés::Vocabulario';
  const DEFAULT_SENTENCES = 'Japonés::Frases';

  const thumbs = $derived(shots.slice(0, 3));
  let shotSel = $state<number | null>(null);
  let audio = $state<'clip' | 'synth' | 'none'>('none');
  let userPickedAudio = $state(false);
  let deck = $state('');
  let model = $state('');
  let wordHint = $state(true);
  let autoGraph = $state(true);
  let note = $state('');
  let pvHintOpen = $state(false);
  let ready = false;
  let shotOk = $state<Record<number, boolean>>({});

  // Editor de forma de onda (recorte fino / rescate del búfer)
  let showTrimmer = $state(false);
  let trimmerInit = false;
  $effect.pre(() => {
    if (!trimmerInit) {
      trimmerInit = true;
      showTrimmer = openTrimmer;
    }
  });
  let draftStartMs = $state(0);
  let draftEndMs = $state(0);
  let lastSyncedVer = -1;
  let dragging = $state<'start' | 'end' | null>(null);
  let wfEl = $state<HTMLElement | undefined>();
  let winAudioEl = $state<HTMLAudioElement | undefined>();
  let clipAudioEl = $state<HTMLAudioElement | undefined>();
  let playingWin = $state(false);
  let playheadMs = $state<number | null>(null);

  const deckOptions = $derived.by(() => {
    const dw = anki?.deckWords || DEFAULT_WORDS;
    const ds = anki?.deckSentences || DEFAULT_SENTENCES;
    const base = [dw, ds, ...(anki?.decks ?? [])].filter((d) => !!d?.trim());
    if (deck && !base.includes(deck)) base.unshift(deck);
    return Array.from(new Set(base));
  });

  const modelOptions = $derived.by(() => {
    const base = ['Visor · Japonés', ...(anki?.models ?? [])].filter((m) => !!m?.trim());
    if (model && !base.includes(model)) base.unshift(model);
    return Array.from(new Set(base));
  });

  // Valores iniciales al abrir + disparo automático de extracción del búfer retroactivo.
  $effect.pre(() => {
    if (ready) return;
    ready = true;
    shotSel = shots.find((s) => s.lineId === line.id)?.lineId ?? shots[0]?.lineId ?? null;
    deck = word
      ? (anki?.deckWords || DEFAULT_WORDS)
      : (anki?.deckSentences || anki?.deck || DEFAULT_SENTENCES);
    model = anki?.model || 'Visor · Japonés';
    wordHint = anki?.wordHint ?? true;
    autoGraph = anki?.autoGraph ?? true;
    if (!audioInfo || audioInfo.lineId !== line.id) {
      onextract(false);
    }
  });

  // Cuando llega el análisis del búfer (o un recorte nuevo), sincronizamos selección y tiradores.
  $effect(() => {
    const info = audioInfo;
    if (!info || info.lineId !== line.id) return;
    if (info.audioVer !== lastSyncedVer && info.windowDurMs > 0) {
      lastSyncedVer = info.audioVer;
      draftStartMs = info.trimStartMs;
      draftEndMs = Math.max(info.trimStartMs + 150, info.trimEndMs);
      if (info.verdict === 'manual') {
        audio = 'clip';
        userPickedAudio = true;
      } else if (!userPickedAudio) {
        audio = info.hasClip ? 'clip' : 'none';
      }
    } else if (!userPickedAudio && info.status === 'ready') {
      audio = info.hasClip ? 'clip' : 'none';
    }
  });

  const r = $derived(word?.defs[0]?.reading ?? '');
  const newWords = $derived((line.words ?? []).slice(0, 6));
  const info = $derived(audioInfo && audioInfo.lineId === line.id ? audioInfo : null);
  const busy = $derived(!info || info.status === 'analyzing' || info.status === 'listening');
  const hasClip = $derived(!!info?.hasClip);
  const winDur = $derived(Math.max(1, info?.windowDurMs ?? 0));
  const startPct = $derived(Math.max(0, Math.min(100, (draftStartMs / winDur) * 100)));
  const endPct = $derived(Math.max(startPct, Math.min(100, (draftEndMs / winDur) * 100)));
  const lineStartPct = $derived(Math.max(0, Math.min(100, ((info?.lineStartMs ?? 0) / winDur) * 100)));
  const lineEndPct = $derived(Math.max(lineStartPct, Math.min(100, ((info?.lineEndMs ?? 0) / winDur) * 100)));
  const playheadPct = $derived(playheadMs !== null ? Math.max(0, Math.min(100, (playheadMs / winDur) * 100)) : null);
  const trimDirty = $derived(
    !!info &&
      (Math.abs(draftStartMs - info.trimStartMs) > 25 || Math.abs(draftEndMs - info.trimEndMs) > 25 || !info.hasClip),
  );

  const unvoicedDetail = $derived.by(() => {
    switch (info?.reason) {
      case 'noSpeech': return 'No sonó voz humana durante esta frase.';
      case 'bleedPrev': return 'Solo sonaba el final de la frase anterior.';
      case 'bleedNext': return 'El audio detectado pertenecía a la frase siguiente.';
      case 'mismatch': return 'Solo música o audio que no coincide con el texto.';
      case 'rescue': return 'Arrastra los tiradores en la onda para rescatar un tramo.';
      case 'expired': return 'La frase salió hace más de 3 minutos y salió del búfer.';
      case 'noSession': return 'Sin sesión de captura activa.';
      default: return 'No se detectó doblaje para esta frase.';
    }
  });

  function pickAudio(a: 'clip' | 'synth' | 'none') {
    userPickedAudio = true;
    audio = a;
    if (a === 'synth' && !hasSynth) onsynth();
  }

  function stopWinPreview() {
    if (winAudioEl) winAudioEl.pause();
    playingWin = false;
    playheadMs = null;
  }

  function toggleWinPreview() {
    if (playingWin) {
      stopWinPreview();
      return;
    }
    if (!winAudioEl || demo) return;
    winAudioEl.currentTime = draftStartMs / 1000;
    playingWin = true;
    playheadMs = draftStartMs;
    void winAudioEl.play().catch(() => { playingWin = false; });
  }

  function onWinTimeUpdate() {
    if (!winAudioEl || !playingWin) return;
    const ms = winAudioEl.currentTime * 1000;
    playheadMs = ms;
    if (ms >= draftEndMs) stopWinPreview();
  }

  function msFromPointer(clientX: number): number {
    if (!wfEl || !info?.windowDurMs) return 0;
    const rect = wfEl.getBoundingClientRect();
    const t = Math.max(0, Math.min(1, (clientX - rect.left) / Math.max(1, rect.width)));
    return Math.round(t * info.windowDurMs);
  }

  function startDrag(which: 'start' | 'end', e: PointerEvent) {
    e.stopPropagation();
    dragging = which;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  }

  function moveDrag(e: PointerEvent) {
    if (!dragging) return;
    const ms = msFromPointer(e.clientX);
    if (dragging === 'start') {
      draftStartMs = Math.max(0, Math.min(ms, draftEndMs - 150));
    } else {
      draftEndMs = Math.min(winDur, Math.max(ms, draftStartMs + 150));
    }
  }

  function endDrag() {
    dragging = null;
  }

  function onWfClick(e: MouseEvent) {
    if (dragging) return;
    const ms = msFromPointer(e.clientX);
    if (Math.abs(ms - draftStartMs) <= Math.abs(ms - draftEndMs)) {
      draftStartMs = Math.max(0, Math.min(ms, draftEndMs - 150));
    } else {
      draftEndMs = Math.min(winDur, Math.max(ms, draftStartMs + 150));
    }
  }

  function applyTrim() {
    stopWinPreview();
    ontrim(Math.round(draftStartMs), Math.round(draftEndMs));
  }

  const stepStarts = $derived(info?.stepStartsMs && info.stepStartsMs.length > 1 ? info.stepStartsMs : []);

  function selectFullCompound() {
    if (!info) return;
    draftStartMs = Math.max(0, info.lineStartMs);
    draftEndMs = Math.min(winDur, Math.max(draftStartMs + 250, info.lineEndMs));
  }

  function selectLastStep() {
    if (!info || stepStarts.length < 2) return;
    const last = stepStarts[stepStarts.length - 1];
    draftStartMs = Math.max(0, last - 80);
    draftEndMs = Math.min(winDur, Math.max(draftStartMs + 250, info.lineEndMs));
  }

  const send = () => {
    if (sending || busy) return;
    stopWinPreview();
    onsend({ shotLineId: shotSel, audio, deck, model, wordHint, autoGraph, note });
  };

  /** Navegación directa desde mando de Xbox (puente de Overlay.svelte). */
  export function padAction(action: string) {
    if (action === 'advanceClose' || action === 'trConfirm') {
      send();
    } else if (action === 'close') {
      stopWinPreview();
      onclose();
    } else if (action === 'saveQuick' || action === 'anki') {
      if (clipAudioEl) {
        clipAudioEl.currentTime = 0;
        void clipAudioEl.play().catch(() => {});
      } else if (showTrimmer) {
        toggleWinPreview();
      }
    } else if (action === 'known' || action === 'trWordPickToggle') {
      const order: Array<'clip' | 'synth' | 'none'> = hasClip ? ['clip', 'synth', 'none'] : ['synth', 'none'];
      const next = order[(order.indexOf(audio) + 1) % order.length];
      pickAudio(next);
    } else if ((action === 'scrollUp' || action === 'scrollDown' || action === 'screenMap' || action === 'screenVerbs') && thumbs.length > 1) {
      const idx = thumbs.findIndex((t) => t.lineId === shotSel);
      const step = action === 'scrollDown' || action === 'screenVerbs' ? 1 : -1;
      shotSel = thumbs[(Math.max(0, idx) + step + thumbs.length) % thumbs.length].lineId;
    } else if ((action === 'wordPrev' || action === 'wordNext') && deckOptions.length > 1) {
      const idx = deckOptions.indexOf(deck);
      const step = action === 'wordNext' ? 1 : -1;
      deck = deckOptions[(Math.max(0, idx) + step + deckOptions.length) % deckOptions.length];
    } else if (action === 'translate' || action === 'explain' || action === 'verbsToggle') {
      if (word) wordHint = !wordHint;
      else if (!graph) autoGraph = !autoGraph;
    }
  }
</script>

<svelte:window onkeydown={(e) => {
  if (e.key === 'Escape') {
    e.preventDefault();
    e.stopPropagation();
    stopWinPreview();
    onclose();
  }
}} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="veil anki-veil" onclick={(e) => e.target === e.currentTarget && (stopWinPreview(), onclose())}>
  <div class="modal" role="dialog" aria-label="Guardar tarjeta de Anki">
    <div class="mh">
      <span class="logo">★</span>
      <span>{word ? `Guardar «${word.base}» en Vocabulario` : 'Guardar frase en Frases'}</span>
      <span class="sp"></span>
      <button class="ib" onclick={() => { stopWinPreview(); onclose(); }} aria-label="Cerrar">✕</button>
    </div>
    <div class="mgrid">
      <div class="cardpv">
        <div class="side">
          <div class="lbl">Anverso {word && wordHint ? '· Click Card' : ''}</div>
          {#if word}
            <div class="big jp" lang="ja">{word.base}</div>
            <div style="margin-top:4px"><span class="audpill ok">Pronunciación de la palabra</span></div>
            {#if wordHint}
              <button type="button" class="audlnk" style="margin-top:6px" onclick={() => (pvHintOpen = !pvHintOpen)}>
                {pvHintOpen ? 'Ocultar frase' : 'Ver frase de pista'}
              </button>
              {#if pvHintOpen}
                <div class="sent" lang="ja" style="margin-top:6px">{@html sentenceWithWord(line, word.tok)}</div>
                {#if audio !== 'none'}
                  <div style="margin-top:4px"><span class="audpill mut">♪ Botón para oír la frase</span></div>
                {/if}
              {/if}
            {:else}
              <div class="sent" lang="ja">{@html sentenceWithWord(line, word.tok)}</div>
            {/if}
          {:else}
            <div class="sent" lang="ja" style="font-size:var(--t-2xl)">{@html sentenceWithWord(line, null)}</div>
          {/if}
        </div>
        <div class="side">
          <div class="lbl">Reverso {word ? '· repite palabra' : ''}{graph ? ' · Gráfico v2' : autoGraph ? ' · Gráfico v2 en cola' : ''}</div>
          <div class="back">
            {#if word}
              <div class="jp" lang="ja" style="font-size:var(--t-xl);font-weight:700">{word.base}{#if showReading(word.base, r)}【{r}】{/if}</div>
              {#if word.defs[0]}
                <ol style="margin:4px 0 0;padding-left:20px">{#each word.defs[0].senses.slice(0, 4) as s}<li>{s.glosses.join('; ')}</li>{/each}</ol>
              {:else}<span class="mut">Sin entrada en el diccionario.</span>{/if}
            {:else}
              <div style="font-weight:700">{graph?.translation ?? translation ?? (autoGraph ? 'Se generará traducción y gráfico v2 en segundo plano.' : 'Sin traducción guardada.')}</div>
              {#if graph?.scene}<div class="mut" style="font-size:var(--t-s);margin-top:4px">{graph.scene}</div>{/if}
              <div class="mut" style="font-size:var(--t-s);margin-top:4px">
                {#each newWords as w}<span class="jp" lang="ja">{w.base}【{w.defs[0]?.reading ?? ''}】</span> {w.defs[0]?.senses[0]?.glosses[0] ?? ''} · {/each}
              </div>
            {/if}
          </div>
          {#if shotSel !== null && shotOk[shotSel] !== false}{@const sid = shotSel}<div class="shot" style="margin-top:10px"><img src={shotUrl(sid)} alt="" onerror={() => (shotOk[sid] = false)} /><span class="badge">Captura</span></div>{/if}
        </div>
      </div>

      <div>
        <div class="lbl">Captura del juego</div>
        <div class="shot">
          {#if shotSel !== null && shotOk[shotSel] !== false}{@const sid = shotSel}<img src={shotUrl(sid)} alt="Captura del juego" onerror={() => (shotOk[sid] = false)} />{:else}<span class="noshot">Sin captura</span>{/if}
        </div>
        {#if thumbs.length}
          <div class="thumbs">
            {#each thumbs as s (s.lineId)}
              <button class:on={shotSel === s.lineId} title={`Hace ${Math.max(1, Math.round((Date.now() - s.at) / 1000))} s`} onclick={() => (shotSel = s.lineId)} aria-label="Elegir captura">
                <img src={shotUrl(s.lineId)} alt="" />
              </button>
            {/each}
          </div>
        {/if}

        <label class="field">Mazo
          <select bind:value={deck}>
            {#each deckOptions as d}<option value={d}>{d}</option>{/each}
          </select>
        </label>
        <label class="field">Tipo de nota
          <select bind:value={model}>
            {#each modelOptions as m}<option value={m}>{m}</option>{/each}
          </select>
        </label>

        <div class="field" style="display:flex;flex-wrap:wrap;gap:10px;align-items:center">
          {#if word}
            <label style="display:inline-flex;align-items:center;gap:6px;font-size:12.5px;cursor:pointer">
              <input type="checkbox" bind:checked={wordHint} />
              <span>Pista de frase (Click Card)</span>
            </label>
          {/if}
          {#if !graph}
            <label style="display:inline-flex;align-items:center;gap:6px;font-size:12.5px;cursor:pointer">
              <input type="checkbox" bind:checked={autoGraph} />
              <span>Generar gráfico v2</span>
            </label>
          {:else}
            <span class="audpill ok">Gráfico v2 incluido</span>
          {/if}
        </div>

        <label class="field">Nota personal (opcional)
          <input type="text" placeholder="Matiz, recordatorio…" bind:value={note} />
        </label>

        <div class="field">{word ? 'Audio de la frase (pista opcional)' : 'Audio de la frase'}
          {#if word}
            <div class="audsub" style="margin-top:2px">La pronunciación propia de «{word.base}» se añade automáticamente y suena al frente y al revelar.</div>
          {/if}
          <div class="audsel">
            <div class="seg">
              <button class:on={audio === 'clip'} disabled={!hasClip} onclick={() => pickAudio('clip')}>Voz</button>
              <button class:on={audio === 'none'} onclick={() => pickAudio('none')}>Sin audio</button>
              <button class:on={audio === 'synth'} onclick={() => pickAudio('synth')}>Sintético</button>
            </div>
          </div>
        </div>

        <div class="audbox">
          {#if busy}
            <div class="audstate">
              <span class="spin"></span>
              <span>{info?.status === 'listening' ? 'Escuchando el final de la frase…' : 'Buscando la voz en el búfer…'}</span>
            </div>
          {:else if info?.status === 'noEngine'}
            <div class="audhead">
              <span class="audpill warn">Motor sin instalar</span>
              <span class="sp"></span>
              {#if info.hasWindow}
                <button class="audlnk" onclick={() => (showTrimmer = !showTrimmer)}>{showTrimmer ? 'Ocultar onda' : 'Recorte manual'}</button>
              {/if}
            </div>
            {#if info.engine.installing}
              <div class="audsub">{info.engine.stage || 'Descargando…'} ({info.engine.progress} %)</div>
              <div class="audprog"><i style="width:{info.engine.progress}%"></i></div>
            {:else}
              <div class="audsub">Instala Silero VAD + SenseVoice (~167 MB, una sola vez) para detectar y recortar la voz automáticamente.</div>
              <button class="btn anki auddl" onclick={oninstall}>{@html ICON.download}Instalar motor neural</button>
            {/if}
          {:else if info?.status === 'error'}
            <div class="audhead">
              <span class="audpill bad">Error de audio</span>
              <span class="sp"></span>
              <button class="audlnk" onclick={() => onextract(true)}>Reintentar</button>
            </div>
            <div class="audsub">{info.error ?? 'No se pudo analizar el audio.'}</div>
          {:else if info?.verdict === 'voiced' || info?.verdict === 'manual'}
            <div class="audhead">
              <span class="audpill" class:ok={info.verdict === 'voiced'} class:man={info.verdict === 'manual'}>
                {#if info.verdict === 'manual'}
                  Recorte manual · {fmtSecs(info.durationMs)}
                {:else if info.confidence === 'high'}
                  Voz · {Math.round(info.score * 100)} % · {fmtSecs(info.durationMs)}
                {:else}
                  Voz corta · {fmtSecs(info.durationMs)}
                {/if}
              </span>
              <span class="sp"></span>
              {#if info.hasWindow}
                <button class="audlnk" onclick={() => (showTrimmer = !showTrimmer)} title="Ajustar inicio y fin sobre la forma de onda">
                  {@html ICON.scissors}{showTrimmer ? 'Ocultar' : 'Ajustar'}
                </button>
              {/if}
              <button class="audico" onclick={() => onextract(true)} title="Volver a analizar el búfer" aria-label="Re-analizar">
                {@html ICON.refresh}
              </button>
            </div>
            {#if audio === 'clip'}
              <div class="audrow">
                {#if audioUrl(line.id, 'clip', info.audioVer)}
                  <audio bind:this={clipAudioEl} controls src={audioUrl(line.id, 'clip', info.audioVer)}></audio>
                {:else}
                  <span>Audio extraído (demo)</span>
                {/if}
              </div>
            {:else if audio === 'synth'}
              <div class="audrow">
                {#if hasSynth}
                  {#if audioUrl(line.id, 'synth', audioVer)}<audio bind:this={clipAudioEl} controls src={audioUrl(line.id, 'synth', audioVer)}></audio>{:else}<span>Voz sintética lista (demo)</span>{/if}
                {:else}
                  <span class="spin"></span><span>Generando voz sintética…</span>
                {/if}
              </div>
            {:else}
              <div class="audsub">Se guardará sin audio.</div>
            {/if}
          {:else}
            <div class="audhead">
              <span class="audpill mut">Sin voz · no doblada</span>
              <span class="sp"></span>
              <button class="audico" onclick={() => onextract(true)} title="Volver a buscar en el búfer" aria-label="Re-analizar">
                {@html ICON.refresh}
              </button>
            </div>
            <div class="audsub">{unvoicedDetail}</div>
            {#if audio === 'synth'}
              <div class="audrow">
                {#if hasSynth}
                  {#if audioUrl(line.id, 'synth', audioVer)}<audio bind:this={clipAudioEl} controls src={audioUrl(line.id, 'synth', audioVer)}></audio>{:else}<span>Voz sintética lista (demo)</span>{/if}
                {:else}
                  <span class="spin"></span><span>Generando voz sintética…</span>
                {/if}
              </div>
            {:else if info?.hasWindow}
              <div class="audacts">
                <button class="audlnk" onclick={() => (showTrimmer = !showTrimmer)}>
                  {@html ICON.wave}{showTrimmer ? 'Ocultar búfer' : 'Rescatar del búfer'}
                </button>
                <button class="audlnk" onclick={() => pickAudio('synth')}>Usar voz sintética</button>
              </div>
            {/if}
          {/if}

          {#if showTrimmer && info?.hasWindow && info.peaks.length > 0}
            <div class="audtrim">
              {#if stepStarts.length > 1}
                <div class="audtrimbar">
                  <span class="audpill ok">Compuesta · {stepStarts.length} partes</span>
                  <span class="sp"></span>
                  <button type="button" class="audlnk" onclick={selectFullCompound}>Completa (1–{stepStarts.length})</button>
                  <button type="button" class="audlnk" onclick={selectLastStep}>Solo última</button>
                </div>
              {/if}
              <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
              <div
                class="audwf"
                bind:this={wfEl}
                onclick={onWfClick}
                onpointermove={moveDrag}
                onpointerup={endDrag}
                onpointercancel={endDrag}
              >
                <div class="audlineband" style="left:{lineStartPct}%;width:{Math.max(1, lineEndPct - lineStartPct)}%" title="Ventana temporal de la frase"></div>
                <div class="audbars">
                  {#each info.peaks as p, idx}
                    {@const pct = (idx / info.peaks.length) * 100}
                    <i class:in={pct >= startPct && pct <= endPct} style="height:{Math.max(8, p)}%"></i>
                  {/each}
                </div>
                <div class="audselbox" style="left:{startPct}%;width:{Math.max(1, endPct - startPct)}%"></div>
                {#if playheadPct !== null}
                  <div class="audheadbar" style="left:{playheadPct}%"></div>
                {/if}
                <button
                  type="button"
                  class="audhandle a"
                  style="left:{startPct}%"
                  onpointerdown={(e) => startDrag('start', e)}
                  aria-label="Inicio del recorte"
                ></button>
                <button
                  type="button"
                  class="audhandle b"
                  style="left:{endPct}%"
                  onpointerdown={(e) => startDrag('end', e)}
                  aria-label="Fin del recorte"
                ></button>
              </div>
              {#if !demo && audioUrl(line.id, 'win', info.audioVer)}
                <audio
                  bind:this={winAudioEl}
                  src={audioUrl(line.id, 'win', info.audioVer)}
                  ontimeupdate={onWinTimeUpdate}
                  onended={stopWinPreview}
                  preload="none"
                  style="display:none"
                ></audio>
              {/if}
              <div class="audtrimbar">
                <button type="button" class="audlnk" onclick={toggleWinPreview} disabled={demo}>
                  {@html playingWin ? ICON.stop : ICON.play}{playingWin ? 'Parar' : 'Probar'}
                </button>
                <span class="audtime">{fmtSecs(draftStartMs)}–{fmtSecs(draftEndMs)} ({fmtSecs(draftEndMs - draftStartMs)})</span>
                <span class="sp"></span>
                <button type="button" class="audlnk" onclick={() => { stopWinPreview(); onexpand(); }} title="Ampliar ±4 s alrededor de la frase en el búfer">±4 s</button>
                <button type="button" class="audapply" disabled={!trimDirty} onclick={applyTrim}>Aplicar</button>
              </div>
            </div>
          {/if}
        </div>
      </div>
    </div>
    <div class="mf">
      {#if error}
        <span class="merr">{error}</span>
      {:else if couchMode}
        <span class="mut" style="font-size:12px"><b>A</b> Guardar · <b>X</b> Oír · <b>Y</b> Audio · <b>LB/LT</b> Captura · <b>←→</b> Mazo · <b>B</b> Cerrar</span>
      {:else if anki?.clientHost}
        <span class="mut" style="font-size:12px">Se guardará y enviará a {anki.clientHost} para sincronizar con AnkiWeb</span>
      {:else if anki?.ok}
        <span class="mut" style="font-size:12px">Anki conectado · se enviará al instante y sincronizará con AnkiWeb</span>
      {:else}
        <span class="mut" style="font-size:12px">Anki cerrado · se guarda en la cola local y se sincronizará sola al cerrar la novela</span>
      {/if}
      <button class="btn" onclick={() => { stopWinPreview(); onclose(); }}>Cancelar</button>
      <button class="btn anki" disabled={sending || busy} onclick={send}>
        {#if sending}<span class="spin"></span>Guardando…{:else}{anki?.ok ? 'Guardar y enviar' : 'Guardar en cola'}{/if}
      </button>
    </div>
  </div>
</div>
