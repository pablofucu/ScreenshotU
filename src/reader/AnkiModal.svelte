<script lang="ts">
  // Ventana de confirmacion para enviar una palabra o la frase a Anki: vista previa anverso/reverso, captura del
  // juego (las 3 ultimas), audio automatico extraido del bufer retroactivo con forma de onda y recorte fino,
  // rescate manual, TTS opcional bajo demanda, mazo y tipo de nota.
  import type { AnkiState, AudioInfo, ReaderLine, ShotRef, WordInfo } from '../lib/novel-types';
  import { sentenceWithWord } from './render';
  import { ICON, audioUrl, demo, fmtSecs, shotUrl, showReading } from './util';

  export interface SendOpts { shotLineId: number | null; audio: 'clip' | 'synth' | 'none'; deck: string; model: string }

  let {
    line, word, translation, anki, shots, audioInfo, hasSynth, audioVer, sending, error,
    onsend, onclose, onextract, ontrim, onexpand, oninstall, onsynth,
  }: {
    line: ReaderLine;
    word: WordInfo | null;
    translation: string | null;
    anki: AnkiState | null;
    shots: ShotRef[];
    audioInfo: AudioInfo | null;
    hasSynth: boolean;
    audioVer: number;
    sending: boolean;
    error: string;
    onsend: (o: SendOpts) => void;
    onclose: () => void;
    onextract: (force: boolean) => void;
    ontrim: (startMs: number, endMs: number) => void;
    onexpand: () => void;
    oninstall: () => void;
    onsynth: () => void;
  } = $props();

  const thumbs = $derived(shots.slice(0, 3));
  let shotSel = $state<number | null>(null);
  let audio = $state<'clip' | 'synth' | 'none'>('none');
  let userPickedAudio = $state(false);
  let deck = $state('');
  let model = $state('');
  let ready = false;
  let shotOk = $state<Record<number, boolean>>({});

  // Editor de forma de onda (recorte fino / rescate del bufer)
  let showTrimmer = $state(false);
  let draftStartMs = $state(0);
  let draftEndMs = $state(0);
  let lastSyncedVer = -1;
  let dragging = $state<'start' | 'end' | null>(null);
  let wfEl = $state<HTMLElement | undefined>();
  let winAudioEl = $state<HTMLAudioElement | undefined>();
  let playingWin = $state(false);
  let playheadMs = $state<number | null>(null);

  // Valores iniciales al abrir + disparo automatico de extraccion del bufer retroactivo.
  $effect.pre(() => {
    if (ready) return;
    ready = true;
    shotSel = shots.find((s) => s.lineId === line.id)?.lineId ?? shots[0]?.lineId ?? null;
    deck = anki?.deck ?? '';
    model = anki?.model ?? '';
    if (!audioInfo || audioInfo.lineId !== line.id) {
      onextract(false);
    }
  });

  // Sincronizar mazo y modelo si Anki contesta tras abrir.
  $effect(() => {
    if (!anki?.ok) return;
    if (!deck) deck = anki.deck;
    if (!model || !anki.models.includes(model)) model = anki.model;
  });

  // Cuando llega el analisis del bufer (o un recorte nuevo), sincronizamos seleccion y tiradores.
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
    if (winAudioEl) {
      winAudioEl.pause();
    }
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
    if (ms >= draftEndMs) {
      stopWinPreview();
    }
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
    // Acerca el tirador mas proximo al punto pulsado.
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

  const send = () => {
    stopWinPreview();
    onsend({ shotLineId: shotSel, audio, deck, model });
  };
</script>

<svelte:window onkeydown={(e) => e.key === 'Escape' && (stopWinPreview(), onclose())} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="veil" onclick={(e) => e.target === e.currentTarget && (stopWinPreview(), onclose())}>
  <div class="modal" role="dialog" aria-label="Enviar a Anki">
    <div class="mh">
      <span class="logo">★</span>
      <span>{word ? `Enviar «${word.base}» a Anki` : 'Enviar la frase a Anki'}</span>
      <span class="sp"></span>
      <button class="ib" onclick={() => { stopWinPreview(); onclose(); }} aria-label="Cerrar">✕</button>
    </div>
    <div class="mgrid">
      <div class="cardpv">
        <div class="side">
          <div class="lbl">Anverso</div>
          {#if word}
            <div class="big jp" lang="ja">{word.base}</div>
            <div class="sent" lang="ja">{@html sentenceWithWord(line, word.tok)}</div>
          {:else}
            <div class="sent" lang="ja" style="font-size:var(--t-2xl)">{@html sentenceWithWord(line, null)}</div>
          {/if}
        </div>
        <div class="side">
          <div class="lbl">Reverso</div>
          <div class="back">
            {#if word}
              <div class="jp" lang="ja" style="font-size:var(--t-xl);font-weight:700">{word.base}{#if showReading(word.base, r)}【{r}】{/if}</div>
              {#if word.defs[0]}
                <ol style="margin:4px 0 0;padding-left:20px">{#each word.defs[0].senses.slice(0, 4) as s}<li>{s.glosses.join('; ')}</li>{/each}</ol>
              {:else}<span class="mut">Sin entrada en el diccionario.</span>{/if}
            {:else}
              <div style="font-weight:700">{translation ?? 'Sin traducción (pídela antes con «Traducción» si la quieres en la tarjeta).'}</div>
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
          <select bind:value={deck} disabled={!anki?.ok}>
            {#each anki?.decks ?? [] as d}<option value={d}>{d}</option>{/each}
            {#if anki && !anki.decks.includes(anki.deck)}<option value={anki.deck}>{anki.deck}</option>{/if}
          </select>
        </label>
        <label class="field">Tipo de nota
          <select bind:value={model} disabled={!anki?.ok}>
            {#each anki?.models ?? [] as m}<option value={m}>{m}</option>{/each}
            {#if anki && !anki.models.includes(anki.model)}<option value={anki.model}>{anki.model}</option>{/if}
          </select>
        </label>

        <div class="field">Audio de la frase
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
              <button class="audico" onclick={() => onextract(true)} title="Volver a analizar el búfer (útil si repetiste la voz en el juego)" aria-label="Re-analizar">
                {@html ICON.refresh}
              </button>
            </div>
            {#if audio === 'clip'}
              <div class="audrow">
                {#if audioUrl(line.id, 'clip', info.audioVer)}
                  <audio controls src={audioUrl(line.id, 'clip', info.audioVer)}></audio>
                {:else}
                  <span>Audio extraído (demo)</span>
                {/if}
              </div>
            {:else if audio === 'synth'}
              <div class="audrow">
                {#if hasSynth}
                  {#if audioUrl(line.id, 'synth', audioVer)}<audio controls src={audioUrl(line.id, 'synth', audioVer)}></audio>{:else}<span>Voz sintética lista (demo)</span>{/if}
                {:else}
                  <span class="spin"></span><span>Generando voz sintética…</span>
                {/if}
              </div>
            {:else}
              <div class="audsub">Se enviará sin audio (la voz detectada no se adjuntará).</div>
            {/if}
          {:else}
            <div class="audhead">
              <span class="audpill mut">Sin voz · no doblada</span>
              <span class="sp"></span>
              <button class="audico" onclick={() => onextract(true)} title="Volver a buscar en el búfer (si acabas de repetir la voz)" aria-label="Re-analizar">
                {@html ICON.refresh}
              </button>
            </div>
            <div class="audsub">{unvoicedDetail}</div>
            {#if audio === 'synth'}
              <div class="audrow">
                {#if hasSynth}
                  {#if audioUrl(line.id, 'synth', audioVer)}<audio controls src={audioUrl(line.id, 'synth', audioVer)}></audio>{:else}<span>Voz sintética lista (demo)</span>{/if}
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
      {#if error}<span class="merr">{error}</span>{:else if anki && !anki.ok}<span class="merr">{anki.error ?? 'Anki no responde. Ábrelo con AnkiConnect instalado.'}</span>{/if}
      <button class="btn" onclick={() => { stopWinPreview(); onclose(); }}>Cancelar</button>
      <button class="btn anki" disabled={sending || !anki?.ok || busy} onclick={send}>
        {#if sending}<span class="spin"></span>Enviando…{:else}Enviar a Anki{/if}
      </button>
    </div>
  </div>
</div>
