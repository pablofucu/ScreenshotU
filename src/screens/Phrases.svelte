<script lang="ts">
  import { GLYPH } from '../lib/icons';
  import {
    CARD_FILTER_LABEL,
    FILTER_LABEL,
    closePhrases,
    deleteQueuedCard,
    mediaUrl,
    ph,
    phrasesCmd,
    pickCardRow,
    pickRow,
    playCardAudio,
    readSummary,
    requeueCard,
    setPhrasesTab,
    syncCardsNow,
  } from '../lib/phrases.svelte';
  import { lineHtml } from '../reader/render';
  import TranslationGraphView from '../reader/TranslationGraphView.svelte';
  import type { Phrase, QueuedCard, ReaderLine } from '../lib/novel-types';
  import Hints from '../components/Hints.svelte';
  import { makeMoved } from '../lib/pointer';

  const ROW_H = 74;
  const VIS = 5;
  const off = $derived(Math.max(0, Math.min(ph.row - 2, ph.items.length - VIS)));
  const cardOff = $derived(Math.max(0, Math.min(ph.cardRow - 2, ph.cards.length - VIS)));
  const summary = $derived(ph.stats ? readSummary() : null);
  const sel = $derived(ph.items[ph.row]);
  const selCard = $derived(ph.cards[ph.cardRow]);
  const card = $derived(ph.queue[ph.qi]);
  const done = $derived(ph.mode === 'review' && ph.qi >= ph.queue.length);
  const pendingTotal = $derived(ph.cardSummary.pending + ph.cardSummary.error);
  const asLine = (p: Phrase): ReaderLine => ({ id: 0, at: 0, who: p.who, color: null, text: p.text, toks: p.toks, words: [], grammar: [] });
  const cardAsLine = (c: QueuedCard): ReaderLine => ({ id: 0, at: c.createdAt, who: c.who, color: null, text: c.text, toks: c.toks, words: c.words, grammar: c.grammar });
  const dueNow = (p: Phrase) => p.review.due <= Date.now();
  const hints = $derived<Array<[string, string, string?]>>(
    ph.mode === 'review'
      ? done
        ? [['A', 'Volver', 'a']]
        : ph.revealed
          ? [['X', 'Otra vez', 'x'], ['LB', 'Difícil', 'lb'], ['A', 'Bien', 'a'], ['Y', 'Fácil', 'y'], ['RB', 'Audio', 'rb'], ['B', 'Salir', 'b']]
          : [['A', 'Mostrar', 'a'], ['Y', 'Furigana', 'y'], ['RB', 'Audio', 'rb'], ['B', 'Salir', 'b']]
      : ph.tab === 'cards'
        ? [
            ['A', pendingTotal > 0 ? 'Sincronizar Anki' : 'Comprobar Anki', 'a'],
            ['Y', CARD_FILTER_LABEL[ph.cardFilter], 'y'],
            ['X', selCard?.status === 'pending' ? 'Borrar' : 'Re-encolar', 'x'],
            ['LB', 'Frases', 'lb'],
            ['LT', 'Audio', 'lt'],
            ['B', 'Atrás', 'b'],
          ]
        : [
            ['A', 'Repasar', 'a'],
            ['X', 'Destacar', 'x'],
            ['Y', FILTER_LABEL[ph.filter], 'y'],
            ['RB', 'Cola Anki', 'rb'],
            ['LT', 'Audio', 'lt'],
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
  const statusLabel = (s: QueuedCard['status']) => (s === 'synced' ? 'En Anki' : s === 'error' ? 'Error' : 'Pendiente');
</script>

<div class="scrim" role="presentation" onclick={(e) => { if (e.target === e.currentTarget) closePhrases(); }}>
  <div class="glass modal setpanel phrpanel">
    <div class="face">
      {#if ph.mode === 'list'}
        <div class="phhead">
          <div>
            <h2>Mazos y frases{ph.gameName ? ` · ${ph.gameName}` : ''}</h2>
            {#if summary}<p class="msub phread">Lectura: {summary}</p>{/if}
          </div>
          <div class="phtabs">
            <button type="button" class="b-soft pill" class:on={ph.tab === 'cards'} onclick={() => setPhrasesTab('cards')}>
              Cola Anki ({ph.cardSummary.total}){#if pendingTotal > 0} · {pendingTotal} pend.{/if}
            </button>
            <button type="button" class="b-soft pill" class:on={ph.tab === 'phrases'} onclick={() => setPhrasesTab('phrases')}>
              Frases ({ph.items.length})
            </button>
            {#if ph.tab === 'cards'}
              <button type="button" class="b-acc pill" disabled={ph.syncing} onclick={() => void syncCardsNow()}>
                {ph.syncing ? 'Sincronizando…' : pendingTotal > 0 ? `Sincronizar ahora (${pendingTotal})` : 'Sincronizar Anki'}
              </button>
            {/if}
          </div>
        </div>

        {#if ph.tab === 'cards'}
          <p class="msub">
            {ph.cardSummary.words} vocabulario · {ph.cardSummary.sentences} frases · {pendingTotal} pendientes de subir a AnkiWeb. Filtro: {CARD_FILTER_LABEL[ph.cardFilter]} (Y lo cambia).
          </p>
          {#if ph.cards.length === 0}
            <p class="pickempty">
              {ph.cardFilter === 'all'
                ? 'Aún no hay tarjetas en la cola local. Al pulsar X o «+ Frase» / «+ Palabra» mientras lees, se guardan aquí al instante y se sincronizan solas con AnkiWeb al cerrar la novela.'
                : 'Ninguna tarjeta cumple este filtro (pulsa Y para cambiarlo).'}
            </p>
          {:else}
            <div class="phbody">
              <div class="phlist" style="height:{VIS * ROW_H}px">
                <div class="strack" style="transform:translateY({-cardOff * ROW_H}px)">
                  {#each ph.cards as c, i (c.id)}
                    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
                    <div class="srow phrow" class:f={ph.cardRow === i} onmousemove={(e) => hoverCard(e, i)} onclick={() => pickCardRow(i)}>
                      <span class="phtx">
                        <b class="jp">{c.kind === 'word' && c.wordBase ? c.wordBase : c.text}</b>
                        <small>{c.deck} · {c.translation ?? c.text}</small>
                      </span>
                      <span class="phbd" class:ok={c.status === 'synced'} class:bad={c.status === 'error'}>
                        {#if c.audio}{@html GLYPH.note} {/if}{statusLabel(c.status)}
                      </span>
                    </div>
                  {/each}
                </div>
              </div>
              <div class="phdet">
                {#if selCard}
                  {#if selCard.shot && mediaUrl(selCard.shot)}<img class="phshot" src={mediaUrl(selCard.shot)} alt="" />{/if}
                  <div class="cardtags">
                    <span class="ctag">{selCard.deck}</span>
                    <span class="ctag">{selCard.kind === 'word' ? (selCard.wordHint ? 'Palabra · Click Card' : 'Palabra') : 'Frase'}</span>
                    <span class="ctag" class:ok={selCard.status === 'synced'} class:bad={selCard.status === 'error'}>{statusLabel(selCard.status)}</span>
                  </div>
                  {#if selCard.kind === 'word' && selCard.wordBase}
                    <p class="phword jp" lang="ja">{selCard.wordBase}</p>
                  {/if}
                  <p class="phbig jp" lang="ja">{@html lineHtml(cardAsLine(selCard), ph.furi, {})}</p>
                  <p class="phtr">{selCard.translation ?? 'Traducción pendiente.'}</p>
                  {#if selCard.lastError}<p class="pherr">{selCard.lastError}</p>{/if}
                  {#if selCard.note}<p class="phnote">{selCard.note}</p>{/if}
                  <div class="cardacts">
                    {#if selCard.graph}
                      <button
                        type="button"
                        class="b-soft pill"
                        onclick={() => {
                          if (!selCard?.graph) return;
                          graphSource = { line: cardAsLine(selCard), prevLine: null, graph: selCard.graph };
                          graphScreen = 'map';
                        }}
                      >
                        Ver gráfico v2
                      </button>
                    {/if}
                    {#if selCard.audio}
                      <button type="button" class="b-soft pill" onclick={() => playCardAudio(selCard)}>Oír audio</button>
                    {/if}
                    {#if selCard.status !== 'pending'}
                      <button type="button" class="b-soft pill" onclick={() => void requeueCard(selCard.id)}>Re-encolar</button>
                    {/if}
                    <button type="button" class="b-soft pill" onclick={() => void deleteQueuedCard(selCard.id)}>Borrar</button>
                  </div>
                {/if}
              </div>
            </div>
          {/if}
        {:else}
          <p class="msub">{ph.items.length} {FILTER_LABEL[ph.filter].toLowerCase()} · {ph.due} para repasar. A empieza el repaso; Y cambia el filtro.</p>
          {#if ph.items.length === 0}
            <p class="pickempty">{ph.filter === 'all' ? 'Aún no hay frases guardadas. Se añaden desde la lectura al traducir, destacar o guardar en un mazo.' : 'Ninguna frase cumple este filtro (Y lo cambia).'}</p>
          {:else}
            <div class="phbody">
              <div class="phlist" style="height:{VIS * ROW_H}px">
                <div class="strack" style="transform:translateY({-off * ROW_H}px)">
                  {#each ph.items as p, i (p.id)}
                    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
                    <div class="srow phrow" class:f={ph.row === i} onmousemove={(e) => hover(e, i)} onclick={() => { pickRow(i); phrasesCmd('a'); }}>
                      <span class="phtx"><b class="jp">{p.who ? p.who + ' ' : ''}{p.text}</b><small>{p.translation ?? 'Sin traducir'}</small></span>
                      <span class="phbd">{#if p.starred}{@html GLYPH.star}{/if}{#if p.audio || p.synth}{@html GLYPH.note}{/if}{p.ankiNoteId !== null ? ' Anki' : ''}{dueNow(p) ? ' ·' : ''}</span>
                    </div>
                  {/each}
                </div>
              </div>
              <div class="phdet">
                {#if sel}
                  {#if sel.shot && mediaUrl(sel.shot)}<img class="phshot" src={mediaUrl(sel.shot)} alt="" />{/if}
                  <p class="phbig jp" lang="ja">{@html lineHtml(asLine(sel), ph.furi, {})}</p>
                  <p class="phtr">{sel.translation ?? 'Sin traducción guardada.'}</p>
                  {#if sel.graph}
                    <button
                      type="button"
                      class="b-soft pill"
                      style="align-self:flex-start"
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
                      Abrir gráfico de traducción
                    </button>
                  {/if}
                  {#if sel.note}<p class="phnote">{sel.note}</p>{/if}
                  <p class="phmeta">Vista {sel.seen} {sel.seen === 1 ? 'vez' : 'veces'} · {dueNow(sel) ? 'toca repasar' : 'repaso en ' + Math.max(1, Math.ceil((sel.review.due - Date.now()) / 864e5)) + ' d'}</p>
                {/if}
              </div>
            </div>
          {/if}
        {/if}
      {:else if done}
        <h2>Repaso terminado</h2>
        <p class="msub">Has repasado {ph.queue.length} {ph.queue.length === 1 ? 'frase' : 'frases'}. Quedan {ph.due} pendientes.</p>
      {:else if card}
        <h2>Repaso · {ph.qi + 1} / {ph.queue.length}</h2>
        <p class="msub">{card.gameName}{card.who ? ' · ' + card.who : ''}</p>
        <div class="rvcard">
          {#if card.shot && mediaUrl(card.shot)}<img class="phshot" src={mediaUrl(card.shot)} alt="" />{/if}
          <p class="phbig jp" lang="ja">{@html lineHtml(asLine(card), ph.furi, {})}</p>
          {#if ph.revealed}
            <p class="phtr">{card.explanation?.translation ?? card.translation ?? 'Sin traducción guardada.'}</p>
            {#if card.explanation?.literal}<p class="phmeta">{card.explanation.literal}</p>{/if}
            {#if card.explanation?.notes?.length}<p class="phmeta">{card.explanation.notes[0].replace(/\*\*/g, '')}</p>{/if}
          {:else}
            <p class="phmeta">Pulsa A para ver la traducción.</p>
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
  .phrpanel { left: 90px; top: 40px; width: 1100px; height: 604px; }
  .phhead { display: flex; align-items: flex-start; justify-content: space-between; gap: 14px; flex-wrap: wrap; }
  .phtabs { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .phtabs .on { box-shadow: inset 0 0 0 2px var(--acc); font-weight: 800; }
  .phread { margin-top: 2px; color: var(--ok); }
  .phbody { display: grid; grid-template-columns: 1fr 1fr; gap: 22px; margin-top: 8px; }
  .phlist { overflow: hidden; position: relative; }
  .phrow { height: 68px; margin: 3px 0; }
  .phtx { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .phtx b { font-size: var(--t-xl); font-weight: 700; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .phtx small { font-size: var(--t-s); font-weight: 600; opacity: 0.75; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .phbd { font-size: var(--t-s); font-weight: 800; white-space: nowrap; opacity: 0.85; }
  .phbd.ok { color: var(--ok); }
  .phbd.bad { color: var(--bad); }
  .phdet { display: flex; flex-direction: column; gap: 8px; overflow-y: auto; overflow-x: hidden; scrollbar-width: none; }
  .phdet::-webkit-scrollbar { display: none; }
  .phshot { width: 100%; max-height: 195px; object-fit: cover; border-radius: var(--r-m); box-shadow: 0 0 0 1px var(--line); }
  .cardtags { display: flex; flex-wrap: wrap; gap: 6px; }
  .ctag { font-size: var(--t-s); font-weight: 700; padding: 3px 10px; border-radius: 999px; background: var(--glass-in); color: var(--ink-2); }
  .ctag.ok { color: var(--ok); }
  .ctag.bad { color: var(--bad); }
  .phword { font-family: var(--jp, 'Yu Gothic UI', sans-serif); font-size: 32px; font-weight: 800; margin: 0; color: var(--acc); }
  .phbig { font-family: var(--jp, 'Yu Gothic UI', sans-serif); font-size: 26px; line-height: 1.65; margin: 0; color: var(--ink); }
  .phbig :global(rt) { font-size: 0.45em; color: var(--ink-3); }
  .phtr { font-size: var(--t-l); font-weight: 700; margin: 0; color: var(--ink); }
  .pherr { font-size: var(--t-s); font-weight: 700; margin: 0; color: var(--bad); }
  .phnote { font-size: var(--t-m); margin: 0; padding: 8px 12px; border-radius: var(--r-s); background: var(--glass-in); }
  .phmeta { font-size: var(--t-s); font-weight: 600; margin: 0; color: var(--ink-3); }
  .cardacts { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 4px; }
  .rvcard { flex: 1; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 14px; text-align: center; overflow: hidden; }
  .rvcard .phshot { max-width: 420px; }
</style>
