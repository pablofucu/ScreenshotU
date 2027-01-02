<script lang="ts">
  import { GLYPH } from '../lib/icons';
  import {
    CARD_FILTERS,
    CARD_FILTER_LABEL,
    FILTERS,
    FILTER_LABEL,
    cardMediaUrl,
    closePhrases,
    deleteQueuedCard,
    installLocalAudioEngine,
    mediaUrl,
    ph,
    phrasesCmd,
    pickCardRow,
    pickRow,
    playAudio,
    playCardAudio,
    readSummary,
    requeueCard,
    setCardFilter,
    setPhraseFilter,
    setPhrasesTab,
    startReview,
    syncCardsNow,
    type CardFilter,
  } from '../lib/phrases.svelte';
  import { lineHtml } from '../reader/render';
  import TranslationGraphView from '../reader/TranslationGraphView.svelte';
  import type { Phrase, QueuedCard, ReaderLine } from '../lib/novel-types';
  import Hints from '../components/Hints.svelte';
  import { makeMoved } from '../lib/pointer';

  const ROW_H = 70;
  const VIS = 5;
  const WAVE_BARS = [18, 32, 24, 58, 84, 94, 68, 76, 44, 88, 96, 72, 60, 66, 90, 80, 48, 34, 22, 16, 26, 54, 74, 62, 38, 24, 16, 12];

  const off = $derived(Math.max(0, Math.min(ph.row - 2, ph.items.length - VIS)));
  const cardOff = $derived(Math.max(0, Math.min(ph.cardRow - 2, ph.cards.length - VIS)));
  const summary = $derived(ph.stats ? readSummary() : null);
  const sel = $derived(ph.items[ph.row]);
  const selCard = $derived(ph.cards[ph.cardRow]);
  const card = $derived(ph.queue[ph.qi]);
  const done = $derived(ph.mode === 'review' && ph.qi >= ph.queue.length);
  const pendingTotal = $derived(ph.cardSummary.pending + ph.cardSummary.error);
  const totalCards = $derived(Math.max(1, ph.cardCounts.all));
  const pctAudio = $derived(Math.round((ph.cardCounts.withAudio / totalCards) * 100));
  const pctNoAudio = $derived(Math.round((ph.cardCounts.noaudio / totalCards) * 100));
  const pctErr = $derived(Math.round((ph.cardCounts.error / totalCards) * 100));
  const engineMissing = $derived(!!ph.engine && !ph.engine.ready && !ph.engine.installing);

  const asLine = (p: Phrase): ReaderLine => ({
    id: 0, at: 0, who: p.who, color: null, text: p.text, toks: p.toks, words: [], grammar: [],
  });
  const cardAsLine = (c: QueuedCard): ReaderLine => ({
    id: 0, at: c.createdAt, who: c.who, color: null, text: c.text, toks: c.toks, words: c.words, grammar: c.grammar,
  });
  const dueNow = (p: Phrase) => p.review.due <= Date.now();
  const fmtDate = (ms: number) =>
    ms > 0 ? new Date(ms).toLocaleDateString('es-ES', { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' }) : '';

  const hints = $derived<Array<[string, string, string?]>>(
    ph.mode === 'review'
      ? done
        ? [['A', 'Volver', 'a']]
        : ph.revealed
          ? [['X', 'Otra vez', 'x'], ['LB', 'Difícil', 'lb'], ['A', 'Bien', 'a'], ['Y', 'Fácil', 'y'], ['RB', 'Audio', 'rb'], ['B', 'Salir', 'b']]
          : [['A', 'Mostrar', 'a'], ['Y', 'Furigana', 'y'], ['RB', 'Audio', 'rb'], ['B', 'Salir', 'b']]
      : ph.tab === 'cards'
        ? [
            ['A', pendingTotal > 0 ? 'Sincronizar' : 'Comprobar Anki', 'a'],
            ['Y', CARD_FILTER_LABEL[ph.cardFilter], 'y'],
            ['LT', 'Oír audio', 'lt'],
            ...(engineMissing ? [['RT', 'Instalar motor', 'rt'] as [string, string, string]] : []),
            ['X', selCard?.status === 'pending' ? 'Borrar' : 'Re-encolar', 'x'],
            ...(ph.items.length > 0 ? [['LB', 'Histórico SRS', 'lb'] as [string, string, string]] : []),
            ['B', 'Atrás', 'b'],
          ]
        : [
            ['A', 'Repasar', 'a'],
            ['X', 'Destacar', 'x'],
            ['Y', FILTER_LABEL[ph.filter], 'y'],
            ['LT', 'Oír audio', 'lt'],
            ['RB', 'Cuaderno', 'rb'],
            ['B', 'Atrás', 'b'],
          ],
  );

  let graphSource = $state<{ line: ReaderLine; prevLine: { who: string | null; text: string } | null; graph: NonNullable<Phrase['graph']> } | null>(null);
  let graphScreen = $state<'map' | 'verbs'>('map');
  const moved = makeMoved();

  function hover(e: MouseEvent, i: number) {
    if (moved(e)) pickRow(i);
  }
  function hoverCard(e: MouseEvent, i: number) {
    if (moved(e)) pickCardRow(i);
  }
  function countForFilter(f: CardFilter): number {
    return ph.cardCounts[f];
  }
  function cardStatusLabel(c: QueuedCard): { label: string; tone: 'ok' | 'bad' | 'info' | 'mut' } {
    if (c.status === 'synced') return { label: 'En Anki', tone: 'ok' };
    if (c.status === 'error') return { label: 'Error', tone: 'bad' };
    if (ph.hostName && !c.hostSyncedMs) return { label: 'Local', tone: 'info' };
    return { label: 'Pendiente', tone: 'mut' };
  }
  function cardAudioLabel(c: QueuedCard): { label: string; tone: 'ok' | 'info' | 'warn' } {
    if (c.kind === 'word') {
      if (c.wordAudio && c.audio) return { label: 'Palabra + frase', tone: 'ok' };
      if (c.wordAudio) return { label: 'Pronunciación', tone: 'ok' };
      if (c.audio) return { label: 'Solo frase', tone: 'info' };
      return { label: 'Sin audio', tone: 'warn' };
    }
    if (c.audio && c.audioKind === 'synth') return { label: 'Sintético', tone: 'info' };
    if (c.audio) return { label: 'Audio MP3', tone: 'ok' };
    return { label: 'Sin audio', tone: 'warn' };
  }
</script>

<div class="scrim" role="presentation" onclick={(e) => { if (e.target === e.currentTarget) closePhrases(); }}>
  <div class="glass modal setpanel phrpanel">
    <div class="face phface">
      {#if ph.mode === 'list'}
        <!-- Cabecera principal -->
        <header class="phhead">
          <div class="phtitle">
            <div class="phbrand">
              <span class="phgem" aria-hidden="true">
                <svg class="ic" viewBox="0 0 24 24">
                  <path d="M4 19.5A2.5 2.5 0 0 1 6.5 17H20" />
                  <path d="M6.5 2H20v20H6.5A2.5 2.5 0 0 1 4 19.5v-15A2.5 2.5 0 0 1 6.5 2z" />
                </svg>
              </span>
              <div>
                <h2>Cuaderno de estudio{#if ph.gameName && ph.gameName !== 'todos los juegos'} · {ph.gameName}{/if}</h2>
                {#if summary}
                  <p class="phread">{summary}</p>
                {:else}
                  <p class="phsub">Palabras y frases guardadas, audio automático y sincronización con AnkiWeb</p>
                {/if}
              </div>
            </div>
          </div>

          <div class="phtabs">
            {#if ph.items.length > 0 || ph.tab === 'phrases'}
              <div class="phseg" role="tablist" aria-label="Secciones del cuaderno">
                <button type="button" class="phseg-btn" class:on={ph.tab === 'cards'} onclick={() => setPhrasesTab('cards')}>
                  Cuaderno <span class="num">{ph.cardCounts.all}</span>
                </button>
                <button type="button" class="phseg-btn" class:on={ph.tab === 'phrases'} onclick={() => setPhrasesTab('phrases')}>
                  Histórico SRS <span class="num">{ph.items.length}</span>
                </button>
              </div>
            {/if}

            {#if ph.tab === 'cards'}
              <button type="button" class="b-main phsync" disabled={ph.syncing} onclick={() => void syncCardsNow()}>
                <svg class="ic s" class:spin-ic={ph.syncing} viewBox="0 0 24 24" aria-hidden="true">
                  <path d="M21 12a9 9 0 1 1-2.64-6.36" />
                  <path d="M21 3v6h-6" />
                </svg>
                {#if ph.syncing}
                  Sincronizando…
                {:else if ph.hostName}
                  {pendingTotal > 0 ? `Subir a ${ph.hostName} (${pendingTotal})` : `Sincronizar con ${ph.hostName}`}
                {:else}
                  {pendingTotal > 0 ? `Sincronizar AnkiWeb (${pendingTotal})` : 'Sincronizar Anki'}
                {/if}
              </button>
            {:else}
              <button type="button" class="b-main phsync" disabled={ph.due === 0} onclick={() => void startReview()}>
                <svg class="ic s" viewBox="0 0 24 24" aria-hidden="true">
                  <polygon points="6 4 20 12 6 20 6 4" />
                </svg>
                {ph.due > 0 ? `Repasar pendientes (${ph.due})` : 'Sin repasos pendientes'}
              </button>
            {/if}
          </div>
        </header>

        <!-- Tira de salud del sistema (3 cápsulas claras) -->
        <section class="health-strip" aria-label="Estado del sistema de grabación y sincronización">
          <!-- 1. Motor neural de este equipo -->
          <div class="hcard glass-in" class:alert={engineMissing}>
            <span class="htile" class:ok={!!ph.engine?.ready} class:warn={!ph.engine?.ready} aria-hidden="true">
              <svg class="ic" viewBox="0 0 24 24">
                <path d="M2 12h3l2-6 4 12 3-8 2 4 2-2h4" />
              </svg>
            </span>
            <div class="hmeta">
              <b>
                {#if !ph.engine}
                  Motor neural · Comprobando…
                {:else if ph.engine.installing}
                  Instalando motor · {ph.engine.progress} %
                {:else if ph.engine.ready}
                  Motor neural listo · {ph.engine.sizeMb} MB
                {:else}
                  Motor neural sin instalar en este PC
                {/if}
              </b>
              <span>
                {#if ph.engine?.installing}
                  {ph.engine.stage || 'Descargando Silero VAD + SenseVoice…'}
                {:else if ph.engine?.ready}
                  Silero VAD v5 + SenseVoice-Small en local
                {:else if ph.engine?.error}
                  {ph.engine.error}
                {:else}
                  Necesario (~167 MB) para capturar voces en este equipo
                {/if}
              </span>
              {#if ph.engine?.installing}
                <div class="hprog"><i style="width:{ph.engine.progress}%"></i></div>
              {/if}
            </div>
            {#if engineMissing}
              <button type="button" class="hbtn warn" onclick={() => void installLocalAudioEngine()}>Instalar</button>
            {:else if ph.engine?.ready}
              <span class="hbadge ok">Listo</span>
            {/if}
          </div>

          <!-- 2. Destino Anki / Puente Multi-PC -->
          <div class="hcard glass-in">
            <span class="htile blue" aria-hidden="true">
              <svg class="ic" viewBox="0 0 24 24">
                <rect x="2" y="4" width="20" height="13" rx="2" />
                <line x1="8" y1="21" x2="16" y2="21" />
                <line x1="12" y1="17" x2="12" y2="21" />
              </svg>
            </span>
            <div class="hmeta">
              <b>{ph.hostName ? `Puente Multi-PC → ${ph.hostName}` : 'Anki Desktop → AnkiWeb'}</b>
              <span>
                {#if ph.hostName}
                  {ph.localUnsyncedCount > 0
                    ? `${ph.localUnsyncedCount} tarjeta(s) en este PC esperando subida`
                    : ph.ankiOk
                      ? `AnkiConnect activo en ${ph.hostName}`
                      : `Las tarjetas suben a ${ph.hostName} y pasan a AnkiWeb`}
                {:else if ph.ankiOk}
                  AnkiConnect conectado · volcado en caliente activo
                {:else}
                  Cola offline · se vuelca y sincroniza sola al cerrar la novela
                {/if}
              </span>
            </div>
            <span class="hbadge" class:ok={ph.ankiOk} class:info={!!ph.hostName && !ph.ankiOk}>
              {ph.ankiOk ? 'Activo' : ph.hostName ? 'Tailscale' : 'En cola'}
            </span>
          </div>

          <!-- 3. Balance de tarjetas y cobertura de audio -->
          <div class="hcard glass-in">
            <span class="htile acc" aria-hidden="true">
              <svg class="ic" viewBox="0 0 24 24">
                <path d="M4 19.5A2.5 2.5 0 0 1 6.5 17H20" />
                <path d="M6.5 2H20v20H6.5A2.5 2.5 0 0 1 4 19.5v-15A2.5 2.5 0 0 1 6.5 2z" />
              </svg>
            </span>
            <div class="hmeta">
              <b>{ph.cardCounts.word} vocabulario · {ph.cardCounts.sentence} frases</b>
              <span>{ph.cardCounts.withAudio} con audio · {ph.cardCounts.noaudio} sin audio · {ph.cardCounts.synced} en Anki</span>
              <div class="covbar" aria-hidden="true">
                {#if ph.cardCounts.all > 0}
                  <i class="ok" style="width:{pctAudio}%"></i>
                  <i class="warn" style="width:{pctNoAudio}%"></i>
                  {#if pctErr > 0}<i class="bad" style="width:{pctErr}%"></i>{/if}
                {/if}
              </div>
            </div>
          </div>
        </section>

        {#if ph.tab === 'cards'}
          <!-- Filtros de cola con contadores -->
          <div class="phfilters" role="toolbar" aria-label="Filtrar tarjetas">
            {#each CARD_FILTERS as f (f)}
              <button type="button" class="chip phchip" class:on={ph.cardFilter === f} onclick={() => setCardFilter(f)}>
                <span>{CARD_FILTER_LABEL[f]}</span>
                <small class="num">{countForFilter(f)}</small>
              </button>
            {/each}
          </div>

          {#if ph.cards.length === 0}
            <div class="empty phempty">
              <svg viewBox="0 0 24 24" aria-hidden="true">
                <path d="M12 2a3 3 0 0 0-3 3v7a3 3 0 0 0 6 0V5a3 3 0 0 0-3-3z" />
                <path d="M19 10v2a7 7 0 0 1-14 0v-2" />
                <line x1="12" y1="19" x2="12" y2="22" />
              </svg>
              <h3>{ph.cardFilter === 'all' ? 'Todavía no hay palabras ni frases en el cuaderno' : 'Ninguna tarjeta coincide con este filtro'}</h3>
              <p>
                {ph.cardFilter === 'all'
                  ? 'Al pulsar F, mando ↓ o «+ Frase» / «+ Palabra» mientras lees una novela japonesa, se guarda aquí con su captura, audio MP3 y gráfico v2.'
                  : 'Cambia el filtro arriba o pulsa Y con el mando para ver el resto de tarjetas.'}
              </p>
            </div>
          {:else}
            <div class="phbody">
              <div class="phlist" style="height:{VIS * ROW_H}px">
                <div class="strack" style="transform:translateY({-cardOff * ROW_H}px)">
                  {#each ph.cards as c, i (c.id)}
                    {@const stInfo = cardStatusLabel(c)}
                    {@const audInfo = cardAudioLabel(c)}
                    {@const thumb = cardMediaUrl(c, c.shot)}
                    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
                    <div class="crow glass-in" class:f={ph.cardRow === i} onmousemove={(e) => hoverCard(e, i)} onclick={() => pickCardRow(i)}>
                      <div class="cthumb">
                        {#if thumb}
                          <img src={thumb} alt="" loading="lazy" />
                        {:else}
                          <svg class="ic s" viewBox="0 0 24 24" aria-hidden="true">
                            <rect x="3" y="5" width="18" height="14" rx="2" />
                            <circle cx="9" cy="10" r="1.5" />
                            <path d="M21 15l-5-5L5 19" />
                          </svg>
                        {/if}
                      </div>
                      <div class="phtx">
                        <b class="jp" lang="ja">
                          {#if c.kind === 'word' && c.wordBase}
                            <span class="cword">{c.wordBase}</span>
                            <span class="csep">·</span>
                          {/if}
                          {c.text}
                        </b>
                        <small>{c.gameName} · {c.translation ?? c.deck}</small>
                      </div>
                      <div class="cbadges">
                        <span class="ctag {audInfo.tone}">{audInfo.label}</span>
                        <span class="ctag {stInfo.tone}">{stInfo.label}</span>
                      </div>
                    </div>
                  {/each}
                </div>
              </div>

              <!-- Inspector detallado derecho -->
              <aside class="phdet glass-in">
                {#if selCard}
                  {@const shot = cardMediaUrl(selCard, selCard.shot)}
                  {@const stInfo = cardStatusLabel(selCard)}
                  {@const hasAnyAudio = !!(selCard.wordAudio || selCard.audio)}
                  {@const isPlayingWord = ph.playingId === `${selCard.id}:w` || ph.playingId === `${selCard.id}:a`}
                  {@const isPlayingSent = ph.playingId === `${selCard.id}:s` || (!selCard.wordAudio && ph.playingId === `${selCard.id}:a`)}
                  {@const isPlaying = isPlayingWord || isPlayingSent || ph.playingId === selCard.id}
                  <div class="det-hero" class:noshot={!shot}>
                    {#if shot}
                      <img src={shot} alt="Captura de la novela" />
                    {/if}
                    <div class="det-hero-bar">
                      <span class="det-pill">{selCard.gameName}{#if selCard.who} · {selCard.who}{/if}</span>
                      <span class="det-pill">{selCard.deck}</span>
                      <span class="det-pill {stInfo.tone}">{stInfo.label}</span>
                    </div>
                  </div>

                  {#if selCard.kind === 'word' && selCard.wordBase}
                    <div class="det-wordbox">
                      <span class="phword jp" lang="ja">{selCard.wordBase}</span>
                      {#if selCard.word?.defs?.[0]?.reading}
                        <span class="phread-kana jp" lang="ja">【{selCard.word.defs[0].reading}】</span>
                      {/if}
                      {#if selCard.wordHint}
                        <span class="ctag info">Click Card</span>
                      {/if}
                      {#if selCard.word?.defs?.[0]?.senses?.[0]?.glosses?.length}
                        <span class="det-gloss">{selCard.word.defs[0].senses[0].glosses.slice(0, 3).join('; ')}</span>
                      {/if}
                    </div>
                  {/if}

                  <p class="phbig jp" lang="ja">{@html lineHtml(cardAsLine(selCard), ph.furi, {})}</p>
                  <p class="phtr">{selCard.translation ?? 'Traducción pendiente de generar en segundo plano.'}</p>

                  <!-- Módulo de audio con onda -->
                  <div class="det-audio" class:missing={!hasAnyAudio}>
                    <div class="det-audio-top">
                      <span class="det-audio-title">
                        {#if selCard.kind === 'word'}
                          {#if selCard.wordAudio && selCard.audio}
                            Pronunciación de palabra + audio de frase
                          {:else if selCard.wordAudio}
                            Pronunciación de la palabra · MP3
                          {:else if selCard.audio}
                            Solo audio de la frase (la palabra se completará al sincronizar)
                          {:else}
                            Sin audio guardado todavía
                          {/if}
                        {:else if selCard.audio}
                          {selCard.audioKind === 'synth' ? 'Voz sintética guardada' : 'Audio del juego · MP3'}
                        {:else}
                          Sin audio capturado
                        {/if}
                      </span>
                      <span class="det-audio-date">{fmtDate(selCard.updatedAt || selCard.createdAt)}</span>
                    </div>
                    {#if hasAnyAudio}
                      <div class="det-wf-row">
                        {#if selCard.wordAudio}
                          <button type="button" class="hbtn" class:playing={isPlayingWord} onclick={() => playCardAudio(selCard, 'word')}>
                            {isPlayingWord ? 'Parar' : 'Oír palabra'}
                          </button>
                        {/if}
                        {#if selCard.audio}
                          <button type="button" class="hbtn" class:playing={isPlayingSent} onclick={() => playCardAudio(selCard, 'sentence')}>
                            {isPlayingSent ? 'Parar' : selCard.wordAudio ? 'Oír frase' : 'Oír'}
                          </button>
                        {/if}
                        <div class="det-wf" class:playing={isPlaying} aria-hidden="true">
                          {#each WAVE_BARS as h, idx}
                            <i class:on={idx > 2 && idx < 25} style="height:{h}%"></i>
                          {/each}
                        </div>
                      </div>
                    {:else}
                      <div class="det-audio-hint">
                        {#if engineMissing}
                          <span>Falta instalar el motor neural en este PC para extraer la voz automáticamente.</span>
                          <button type="button" class="hbtn warn" onclick={() => void installLocalAudioEngine()}>Instalar motor</button>
                        {:else}
                          <span>Esta frase se guardó sin doblaje o antes de instalar el motor neural.</span>
                        {/if}
                      </div>
                    {/if}
                  </div>

                  {#if selCard.lastError}
                    <p class="pherr">Error de sincronización: {selCard.lastError}</p>
                  {/if}
                  {#if selCard.note}
                    <p class="phnote">{selCard.note}</p>
                  {/if}
                  {#if selCard.tags?.length}
                    <div class="cardtags">
                      {#each selCard.tags.slice(0, 5) as tag}
                        <span class="ctag">{tag}</span>
                      {/each}
                    </div>
                  {/if}

                  <div class="cardacts">
                    {#if selCard.graph}
                      <button
                        type="button"
                        class="hbtn primary"
                        onclick={() => {
                          if (!selCard?.graph) return;
                          graphSource = { line: cardAsLine(selCard), prevLine: null, graph: selCard.graph };
                          graphScreen = 'map';
                        }}
                      >
                        Ver gráfico v2
                      </button>
                    {/if}
                    {#if selCard.wordAudio}
                      <button type="button" class="hbtn" onclick={() => playCardAudio(selCard, 'word')}>
                        {isPlayingWord ? 'Parar palabra' : 'Oír palabra'}
                      </button>
                    {/if}
                    {#if selCard.audio}
                      <button type="button" class="hbtn" onclick={() => playCardAudio(selCard, 'sentence')}>
                        {isPlayingSent ? 'Parar frase' : selCard.wordAudio ? 'Oír frase' : 'Oír audio'}
                      </button>
                    {/if}
                    {#if selCard.status !== 'pending'}
                      <button type="button" class="hbtn" onclick={() => void requeueCard(selCard.id)}>Re-encolar</button>
                    {/if}
                    <button type="button" class="hbtn bad" onclick={() => void deleteQueuedCard(selCard.id)}>Borrar</button>
                  </div>
                {/if}
              </aside>
            </div>
          {/if}
        {:else}
          <!-- Pestaña de Glosario y repaso SRS -->
          <div class="phfilters" role="toolbar" aria-label="Filtrar frases del glosario">
            {#each FILTERS as f (f)}
              <button type="button" class="chip phchip" class:on={ph.filter === f} onclick={() => setPhraseFilter(f)}>
                <span>{FILTER_LABEL[f]}</span>
                {#if f === 'due'}<small class="num">{ph.due}</small>{/if}
              </button>
            {/each}
          </div>

          {#if ph.items.length === 0}
            <div class="empty phempty">
              <svg viewBox="0 0 24 24" aria-hidden="true">
                <path d="M4 19.5A2.5 2.5 0 0 1 6.5 17H20" />
                <path d="M6.5 2H20v20H6.5A2.5 2.5 0 0 1 4 19.5v-15A2.5 2.5 0 0 1 6.5 2z" />
              </svg>
              <h3>{ph.filter === 'all' ? 'Aún no hay frases guardadas' : 'Ninguna frase cumple este filtro'}</h3>
              <p>Se añaden desde la lectura al traducir, destacar o guardar en un mazo.</p>
            </div>
          {:else}
            <div class="phbody">
              <div class="phlist" style="height:{VIS * ROW_H}px">
                <div class="strack" style="transform:translateY({-off * ROW_H}px)">
                  {#each ph.items as p, i (p.id)}
                    {@const pShot = p.shot ? mediaUrl(p.shot) : ''}
                    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
                    <div class="crow glass-in" class:f={ph.row === i} onmousemove={(e) => hover(e, i)} onclick={() => pickRow(i)}>
                      <div class="cthumb">
                        {#if pShot}
                          <img src={pShot} alt="" loading="lazy" />
                        {:else}
                          <svg class="ic s" viewBox="0 0 24 24" aria-hidden="true">
                            <path d="M4 19.5A2.5 2.5 0 0 1 6.5 17H20" />
                            <path d="M6.5 2H20v20H6.5A2.5 2.5 0 0 1 4 19.5v-15A2.5 2.5 0 0 1 6.5 2z" />
                          </svg>
                        {/if}
                      </div>
                      <div class="phtx">
                        <b class="jp" lang="ja">{p.who ? `${p.who} · ` : ''}{p.text}</b>
                        <small>{p.gameName} · {p.translation ?? 'Sin traducir'}</small>
                      </div>
                      <div class="cbadges">
                        {#if p.audio || p.synth}<span class="ctag ok">{@html GLYPH.note} Audio</span>{/if}
                        {#if p.starred}<span class="ctag warn">{@html GLYPH.star} Destacada</span>{/if}
                        {#if p.ankiNoteId !== null}<span class="ctag ok">Anki</span>{/if}
                        {#if dueNow(p)}<span class="ctag info">Repasar</span>{/if}
                      </div>
                    </div>
                  {/each}
                </div>
              </div>

              <aside class="phdet glass-in">
                {#if sel}
                  {@const shot = sel.shot ? mediaUrl(sel.shot) : ''}
                  {@const isPlaying = ph.playingId === sel.id}
                  {#if shot}
                    <div class="det-hero">
                      <img src={shot} alt="Captura de la frase" />
                      <div class="det-hero-bar">
                        <span class="det-pill">{sel.gameName}{#if sel.who} · {sel.who}{/if}</span>
                        <span class="det-pill">{dueNow(sel) ? 'Toca repasar' : `Repaso en ${Math.max(1, Math.ceil((sel.review.due - Date.now()) / 864e5))} d`}</span>
                      </div>
                    </div>
                  {/if}
                  <p class="phbig jp" lang="ja">{@html lineHtml(asLine(sel), ph.furi, {})}</p>
                  <p class="phtr">{sel.translation ?? 'Sin traducción guardada.'}</p>
                  {#if sel.note}<p class="phnote">{sel.note}</p>{/if}
                  <p class="phmeta">Vista {sel.seen} {sel.seen === 1 ? 'vez' : 'veces'} · {fmtDate(sel.lastSeenAt)}</p>
                  <div class="cardacts">
                    {#if sel.graph}
                      <button
                        type="button"
                        class="hbtn primary"
                        onclick={() => {
                          if (!sel?.graph) return;
                          graphSource = {
                            line: asLine(sel),
                            prevLine: sel.context.length ? sel.context[sel.context.length - 1] : null,
                            graph: sel.graph,
                          };
                          graphScreen = 'map';
                        }}
                      >
                        Ver gráfico v2
                      </button>
                    {/if}
                    {#if sel.audio || sel.synth}
                      <button type="button" class="hbtn" onclick={() => playAudio(sel)}>
                        {isPlaying ? 'Parar audio' : 'Oír audio'}
                      </button>
                    {/if}
                    <button type="button" class="hbtn" onclick={() => void startReview()}>Repasar</button>
                  </div>
                {/if}
              </aside>
            </div>
          {/if}
        {/if}
      {:else if done}
        <div class="rvdone-box">
          <h2>Repaso terminado</h2>
          <p class="phsub">Has repasado {ph.queue.length} {ph.queue.length === 1 ? 'frase' : 'frases'}. Quedan {ph.due} pendientes.</p>
          <button type="button" class="b-main" onclick={() => phrasesCmd('a')}>Volver al estudio</button>
        </div>
      {:else if card}
        <div class="rvhead">
          <h2>Repaso · {ph.qi + 1} / {ph.queue.length}</h2>
          <span class="ctag info">{card.gameName}{#if card.who} · {card.who}{/if}</span>
        </div>
        <div class="rvcard glass-in">
          {#if card.shot && mediaUrl(card.shot)}
            <img class="rvshot" src={mediaUrl(card.shot)} alt="" />
          {/if}
          <p class="phbig jp" lang="ja">{@html lineHtml(asLine(card), ph.furi, {})}</p>
          {#if ph.revealed}
            <p class="phtr">{card.explanation?.translation ?? card.translation ?? 'Sin traducción guardada.'}</p>
            {#if card.explanation?.literal}<p class="phmeta">{card.explanation.literal}</p>{/if}
            {#if card.explanation?.notes?.length}<p class="phmeta">{card.explanation.notes[0].replace(/\*\*/g, '')}</p>{/if}
          {:else}
            <p class="phmeta">Pulsa A para descubrir la traducción y calificar.</p>
          {/if}
        </div>
      {/if}
    </div>
  </div>
  <Hints list={hints} />
</div>

{#if graphSource}
  <TranslationGraphView
    open={true}
    mode="glossary"
    line={graphSource.line}
    prevLine={graphSource.prevLine}
    graph={graphSource.graph}
    modelUsed={graphSource.graph.model ?? null}
    furigana={ph.furi}
    bind:activeScreen={graphScreen}
    onclose={() => (graphSource = null)}
  />
{/if}

<style>
  .phrpanel { left: 48px; top: 28px; width: 1184px; height: 616px; }
  .phface { display: flex; flex-direction: column; gap: var(--s-3); height: 100%; overflow: hidden; }

  .phhead { display: flex; align-items: center; justify-content: space-between; gap: var(--s-3); flex: none; }
  .phbrand { display: flex; align-items: center; gap: var(--s-3); min-width: 0; }
  .phgem {
    width: 44px; height: 44px; border-radius: 14px; flex: none; display: grid; place-items: center;
    background: var(--gv); color: #fff;
    box-shadow: inset 0 1.5px 0 rgba(255, 255, 255, 0.55), 0 8px 18px -10px color-mix(in srgb, var(--v1) 80%, black);
  }
  .phgem svg { filter: drop-shadow(0 1px 1.5px rgba(0, 0, 0, 0.28)); }
  .phbrand h2 { margin: 0; font: 800 var(--t-2xl)/1.12 var(--round); color: var(--ink); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; max-width: 560px; }
  .phread { margin: 3px 0 0; font: 700 var(--t-s)/1.25 var(--round); color: var(--ok-f); }
  :global(#stage[data-theme=dark]) .phread { color: var(--ok); }
  .phsub { margin: 3px 0 0; font: 500 var(--t-s)/1.25 var(--round); color: var(--ink-2); }

  .phtabs { display: flex; align-items: center; gap: var(--s-2); flex: none; }
  .phseg {
    display: inline-flex; padding: 3px; border-radius: var(--r-pill);
    background: var(--glass-in); box-shadow: inset 0 0 0 1px var(--line);
  }
  .phseg-btn {
    border: 0; height: 34px; padding: 0 var(--s-3); border-radius: var(--r-pill);
    background: transparent; color: var(--ink-2); font: 700 var(--t-s)/1 var(--round);
    display: inline-flex; align-items: center; gap: 6px; cursor: pointer;
    transition: background var(--d-2) var(--e-soft), color var(--d-2) var(--e-soft);
  }
  .phseg-btn.on { background: var(--gf); color: var(--on); box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.4); }
  .phsync { height: 40px; padding: 0 var(--s-4); font-size: var(--t-m); }
  .num { font-variant-numeric: tabular-nums; opacity: 0.85; }
  .spin-ic { animation: phspin 1s linear infinite; }
  @keyframes phspin { to { transform: rotate(360deg); } }

  /* Tira de salud del sistema */
  .health-strip { display: grid; grid-template-columns: 1.08fr 1fr 0.96fr; gap: var(--s-3); flex: none; }
  .hcard {
    padding: 10px 12px; display: flex; align-items: center; gap: 10px; min-width: 0;
  }
  .hcard.alert {
    background: color-mix(in srgb, var(--warn) 14%, var(--glass-in));
    box-shadow: inset 0 1px 0 var(--hl-ring), inset 0 0 0 1.5px color-mix(in srgb, var(--warn) 72%, transparent);
  }
  .htile {
    width: 36px; height: 36px; border-radius: var(--r-s); flex: none; display: grid; place-items: center; color: #fff;
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.45);
  }
  .htile svg { filter: drop-shadow(0 1px 1.5px rgba(0, 0, 0, 0.25)); }
  .htile.ok { background: linear-gradient(135deg, var(--ok), var(--ok-f)); }
  .htile.warn { background: linear-gradient(135deg, color-mix(in srgb, var(--warn) 88%, white), color-mix(in srgb, var(--warn) 78%, black)); color: var(--on-warn); }
  .htile.blue { background: linear-gradient(135deg, var(--arc-azul), var(--arc-anil)); }
  .htile.acc { background: var(--gv); }
  .hmeta { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .hmeta b { font: 800 var(--t-s)/1.2 var(--round); color: var(--ink); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .hmeta span { font: 500 12px/1.25 var(--round); color: var(--ink-2); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .hprog { height: 5px; border-radius: var(--r-pill); background: var(--line); overflow: hidden; margin-top: 3px; }
  .hprog i { display: block; height: 100%; border-radius: var(--r-pill); background: var(--gf); transition: width var(--d-2) ease; }
  .covbar { display: flex; height: 5px; border-radius: var(--r-pill); overflow: hidden; background: var(--line); margin-top: 3px; gap: 1px; }
  .covbar i { display: block; height: 100%; }
  .covbar i.ok { background: var(--ok); }
  .covbar i.warn { background: var(--warn); }
  .covbar i.bad { background: var(--bad); }

  .hbadge {
    flex: none; padding: 4px 10px; border-radius: var(--r-pill);
    font: 800 var(--t-xs)/1 var(--round); background: var(--glass-chip); color: var(--ink-2);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .hbadge.ok { background: color-mix(in srgb, var(--ok) 18%, transparent); color: var(--ok-f); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--ok) 45%, transparent); }
  :global(#stage[data-theme=dark]) .hbadge.ok { color: var(--ok); }
  .hbadge.info { background: color-mix(in srgb, var(--arc-azul) 18%, transparent); color: var(--f1); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--arc-azul) 45%, transparent); }

  .hbtn {
    height: 32px; padding: 0 12px; border: 0; border-radius: var(--r-pill); flex: none;
    background: var(--glass-chip); color: var(--ink); font: 700 var(--t-s)/1 var(--round);
    box-shadow: inset 0 0 0 1px var(--line); cursor: pointer;
    transition: transform var(--d-1) var(--e-bounce), filter var(--d-1) ease;
  }
  .hbtn:hover { transform: scale(1.04); }
  .hbtn.primary, .hbtn.playing { background: var(--gf); color: var(--on); box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.4); }
  .hbtn.warn { background: color-mix(in srgb, var(--warn) 32%, var(--glass-chip)); color: var(--ink); box-shadow: inset 0 0 0 1.5px var(--warn); }
  .hbtn.bad { color: var(--bad); }

  /* Filtros */
  .phfilters { display: flex; align-items: center; gap: var(--s-2); flex: none; flex-wrap: wrap; }
  .phchip { height: 32px; padding: 0 12px; font-size: var(--t-s); }

  /* Cuerpo maestro-detalle */
  .phbody { display: grid; grid-template-columns: 1.04fr 1fr; gap: var(--s-4); flex: 1; min-height: 0; align-items: stretch; }
  .phlist { overflow: hidden; position: relative; padding: 3px; }
  .crow {
    height: 64px; margin: 3px 0; padding: 0 12px 0 8px;
    display: flex; align-items: center; gap: 10px; cursor: pointer;
    transition: transform var(--d-1) var(--e-bounce), box-shadow var(--d-1) ease, background var(--d-1) ease;
  }
  .crow.f {
    background: var(--glass-chip);
    box-shadow: var(--ring);
    transform: translateX(3px);
  }
  .cthumb {
    width: 78px; height: 46px; border-radius: var(--r-s); overflow: hidden; flex: none;
    background: var(--face); box-shadow: inset 0 0 0 1px var(--line);
    display: grid; place-items: center; color: var(--ink-3);
  }
  .cthumb img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .phtx { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .phtx b { font: 700 var(--t-m)/1.2 var(--round); color: var(--ink); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .cword { color: var(--f1); font-weight: 800; }
  .csep { opacity: 0.45; margin: 0 4px; }
  .phtx small { font: 500 12.5px/1.25 var(--round); color: var(--ink-2); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .cbadges { display: flex; flex-direction: column; align-items: flex-end; gap: 4px; flex: none; }

  .ctag {
    display: inline-flex; align-items: center; gap: 4px;
    font: 700 var(--t-xs)/1.1 var(--round); padding: 3px 8px; border-radius: var(--r-pill);
    background: var(--glass-chip); color: var(--ink-2); box-shadow: inset 0 0 0 1px var(--line); white-space: nowrap;
  }
  .ctag.ok { background: color-mix(in srgb, var(--ok) 18%, transparent); color: var(--ok-f); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--ok) 45%, transparent); }
  :global(#stage[data-theme=dark]) .ctag.ok { color: var(--ok); }
  .ctag.warn { background: color-mix(in srgb, var(--warn) 24%, transparent); color: var(--ink); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--warn) 60%, transparent); }
  .ctag.bad { background: color-mix(in srgb, var(--bad) 18%, transparent); color: var(--bad); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--bad) 45%, transparent); }
  .ctag.info { background: color-mix(in srgb, var(--f1) 16%, transparent); color: var(--f1); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--f1) 42%, transparent); }

  /* Inspector derecho */
  .phdet {
    padding: 14px; display: flex; flex-direction: column; gap: 9px;
    overflow-y: auto; overflow-x: hidden; scrollbar-width: none;
  }
  .phdet::-webkit-scrollbar { display: none; }
  .det-hero {
    position: relative; border-radius: var(--r-s); overflow: hidden; height: 128px; flex: none;
    background: linear-gradient(135deg, color-mix(in srgb, var(--f1) 34%, var(--face)), color-mix(in srgb, var(--v1) 18%, var(--face)));
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .det-hero.noshot { height: 48px; }
  .det-hero img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .det-hero::after {
    content: ''; position: absolute; inset: 0; pointer-events: none;
    background: linear-gradient(180deg, transparent 35%, rgba(12, 16, 26, 0.72));
  }
  .det-hero.noshot::after { display: none; }
  .det-hero-bar {
    position: absolute; left: 8px; right: 8px; bottom: 8px; z-index: 2;
    display: flex; align-items: center; gap: 6px; flex-wrap: wrap;
  }
  .det-pill {
    padding: 3px 9px; border-radius: var(--r-pill); font: 700 var(--t-xs)/1.1 var(--round);
    background: rgba(16, 20, 30, 0.74); color: #fff; backdrop-filter: blur(8px);
  }
  .det-hero.noshot .det-pill { background: var(--glass-chip); color: var(--ink); box-shadow: inset 0 0 0 1px var(--line); }
  .det-pill.ok { background: var(--ok-f); color: #fff; }
  .det-pill.bad { background: var(--bad-f); color: #fff; }
  .det-pill.info { background: var(--f1); color: #fff; }

  .det-wordbox { display: flex; align-items: baseline; gap: 8px; flex-wrap: wrap; }
  .phword { font-family: var(--jp, 'Yu Gothic UI', sans-serif); font-size: 26px; font-weight: 800; color: var(--f1); }
  .phread-kana { font-family: var(--jp, 'Yu Gothic UI', sans-serif); font-size: var(--t-m); font-weight: 700; color: var(--ink-2); }
  .det-gloss { font: 500 var(--t-s)/1.3 var(--round); color: var(--ink-2); }

  .phbig { font-family: var(--jp, 'Yu Gothic UI', sans-serif); font-size: 21px; line-height: 1.55; margin: 0; color: var(--ink); font-weight: 700; }
  .phbig :global(rt) { font-size: 0.48em; color: var(--ink-2); }
  .phtr { font: 600 var(--t-m)/1.38 var(--round); margin: 0; color: var(--ink-2); }

  /* Caja de audio en el inspector */
  .det-audio {
    padding: 9px 11px; border-radius: var(--r-s);
    background: var(--glass-chip); box-shadow: inset 0 0 0 1px var(--line);
    display: flex; flex-direction: column; gap: 7px;
  }
  .det-audio.missing {
    background: color-mix(in srgb, var(--warn) 10%, var(--glass-chip));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--warn) 48%, transparent);
  }
  .det-audio-top { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
  .det-audio-title { font: 800 var(--t-s)/1.1 var(--round); color: var(--ink); }
  .det-audio-date { font: 500 var(--t-xs)/1.1 var(--round); color: var(--ink-2); font-variant-numeric: tabular-nums; }
  .det-wf-row { display: flex; align-items: center; gap: 10px; }
  .det-wf { flex: 1; display: flex; align-items: flex-end; gap: 2.5px; height: 28px; }
  .det-wf i { flex: 1; border-radius: 3px; background: color-mix(in srgb, var(--ink-3) 34%, transparent); transition: transform 180ms ease; }
  .det-wf i.on { background: var(--v1); }
  .det-wf.playing i.on { animation: wfpulse 720ms ease-in-out infinite alternate; }
  .det-wf.playing i.on:nth-child(odd) { animation-delay: 160ms; }
  @keyframes wfpulse { from { opacity: 0.55; transform: scaleY(0.75); } to { opacity: 1; transform: scaleY(1); } }
  .det-audio-hint { display: flex; align-items: center; justify-content: space-between; gap: 10px; font: 500 12.5px/1.35 var(--round); color: var(--ink-2); }

  .pherr { font: 700 var(--t-s)/1.35 var(--round); margin: 0; color: var(--bad); }
  .phnote { font: 500 var(--t-s)/1.35 var(--round); margin: 0; padding: 7px 10px; border-radius: var(--r-s); background: var(--glass-chip); color: var(--ink); }
  .phmeta { font: 500 var(--t-s)/1.3 var(--round); margin: 0; color: var(--ink-2); }
  .cardtags { display: flex; flex-wrap: wrap; gap: 5px; }
  .cardacts { display: flex; flex-wrap: wrap; gap: 7px; margin-top: auto; padding-top: 2px; }

  .phempty { flex: 1; justify-content: center; }

  /* Repaso SRS */
  .rvhead { display: flex; align-items: center; justify-content: space-between; gap: var(--s-3); }
  .rvhead h2 { margin: 0; font: 800 var(--t-2xl)/1.15 var(--round); color: var(--ink); }
  .rvcard { flex: 1; padding: var(--s-5); display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 14px; text-align: center; overflow: hidden; }
  .rvshot { width: 100%; max-width: 440px; max-height: 220px; object-fit: cover; border-radius: var(--r-m); box-shadow: var(--sh-1); }
  .rvdone-box { flex: 1; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: var(--s-3); text-align: center; }
  .rvdone-box h2 { margin: 0; font: 800 var(--t-2xl)/1.15 var(--round); }
</style>
