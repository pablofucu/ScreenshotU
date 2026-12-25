<script lang="ts">
  import { onMount } from 'svelte';
  import TopBar from '../components/TopBar.svelte';
  import Hints from '../components/Hints.svelte';
  import { ICON, ic } from '../lib/icons';
  import {
    MONTH_RAINBOW,
    MONTHS_FULL,
    MONTHS_SHORT,
    REL_CATS,
    REL_CAT_KEYS,
    addManualRelease,
    closeness,
    closeReleaseDetail,
    coverSrc,
    currentDiscoverGames,
    daysInMonth,
    daysUntil,
    ensureReleasesLoaded,
    filteredReleases,
    fmtReleaseDate,
    fmtShortDate,
    followCandidate,
    isDirectVideo,
    isFollowed,
    jumpMonth,
    jumpToWishlistFromCalendar,
    loadDiscover,
    openDiscover,
    openReleaseDetail,
    openSelectedDetail,
    openTrailerUrl,
    refreshReleases,
    relState,
    removeRelease,
    sendWishToPending,
    setDiscoverQuery,
    sourceLabel,
    stepMonth,
    storeUrlFor,
    updateRelease,
  } from '../lib/releases.svelte';
  import { openWishlist } from '../lib/controller.svelte';
  import type { ReleaseCat, ReleaseItem } from '../lib/types';

  // Rotación automática suave (R4) para días con varios lanzamientos
  let rotTick = $state(0);
  let hoverPause = $state(false);
  onMount(() => {
    void ensureReleasesLoaded().then(() => {
      // Comprobación automática ligera máx. 1 vez al día (24 h)
      void refreshReleases(false);
    });
    const timer = setInterval(() => {
      if (hoverPause || relState.detailOpen || relState.view !== 'month') return;
      rotTick += 1;
    }, 3400);
    return () => clearInterval(timer);
  });

  const now = $derived(new Date());
  const mcPair = $derived(MONTH_RAINBOW[(relState.month - 1 + 12) % 12] ?? MONTH_RAINBOW[0]);
  const mc = $derived(mcPair[0]);
  const mc2 = $derived(mcPair[1]);

  const allYear = $derived(filteredReleases());
  const mItems = $derived(allYear.filter((x) => x.month === relState.month));
  const noDayItems = $derived(mItems.filter((x) => !x.day));
  const tbaItems = $derived(allYear.filter((x) => !x.month));

  const selected = $derived.by((): ReleaseItem | null => {
    const byId = allYear.find((x) => x.id === relState.selectedId);
    if (byId) return byId;
    return mItems[0] ?? allYear[0] ?? null;
  });

  const selCatMeta = $derived(REL_CATS[selected?.cat ?? 'pc'] ?? REL_CATS.pc);
  const selDl = $derived(selected ? daysUntil(selected.year, selected.month, selected.day, now) : null);
  const selIsRel = $derived(selDl !== null && selDl < 0);
  const selIsToday = $derived(selDl === 0);
  const selProx = $derived(closeness(selDl));

  // Celdas del calendario mensual L–D (35 o 42 según caiga el mes)
  const cells = $derived.by(() => {
    const first = new Date(relState.year, relState.month - 1, 1);
    const startOffset = (first.getDay() + 6) % 7;
    const dim = daysInMonth(relState.year, relState.month);
    const prevDim = daysInMonth(relState.month === 1 ? relState.year - 1 : relState.year, relState.month === 1 ? 12 : relState.month - 1);
    const total = startOffset + dim > 35 ? 42 : 35;
    const out: Array<{
      key: string;
      dayNum: number;
      inMonth: boolean;
      isWk: boolean;
      isToday: boolean;
      isPast: boolean;
      hits: ReleaseItem[];
    }> = [];
    for (let i = 0; i < total; i++) {
      const d = i - startOffset + 1;
      const inMonth = d >= 1 && d <= dim;
      const dayNum = d < 1 ? prevDim + d : d > dim ? d - dim : d;
      const cellDate = new Date(relState.year, relState.month - 1, d);
      const today0 = new Date(now.getFullYear(), now.getMonth(), now.getDate());
      const isToday = inMonth && cellDate.getTime() === today0.getTime();
      const isPast = inMonth && cellDate.getTime() < today0.getTime();
      const hits = inMonth ? mItems.filter((x) => x.day === d) : [];
      out.push({
        key: `${relState.year}-${relState.month}-${i}`,
        dayNum,
        inMonth,
        isWk: i % 7 >= 5,
        isToday,
        isPast,
        hits,
      });
    }
    return out;
  });
  const gridRows = $derived(cells.length > 35 ? 6 : 5);

  const isAwayFromToday = $derived(
    relState.view !== 'month' ||
      relState.month !== now.getMonth() + 1 ||
      relState.year !== now.getFullYear(),
  );
  const nextUpcoming = $derived.by(() => {
    return relState.items
      .map((it) => ({ it, d: daysUntil(it.year, it.month, it.day, now) }))
      .filter((x): x is { it: ReleaseItem; d: number } => x.d !== null && x.d >= 0)
      .sort((a, b) => a.d - b.d)[0] ?? null;
  });

  // Formulario de ajustes oculto tras Start / engranaje en la ficha
  let edCat = $state<ReleaseCat>('pc');
  let edYear = $state(new Date().getFullYear());
  let edMonth = $state(0);
  let edDay = $state(0);
  let edNote = $state('');

  const detailItem = $derived(
    relState.items.find((x) => x.id === relState.detailIds[relState.detailIdx]) ?? null,
  );
  $effect(() => {
    if (relState.detailOpen && detailItem && relState.detailMode === 'cfg') {
      edCat = detailItem.cat;
      edYear = detailItem.year;
      edMonth = detailItem.month ?? 0;
      edDay = detailItem.day ?? 0;
      edNote = detailItem.note;
    }
  });

  const detailMedia = $derived.by(() => {
    if (!detailItem) return [] as Array<{ kind: 'trailer' | 'shot'; url: string; label: string }>;
    const list: Array<{ kind: 'trailer' | 'shot'; url: string; label: string }> = [];
    if (detailItem.trailerUrl) {
      list.push({
        kind: 'trailer',
        url: detailItem.trailerUrl,
        label: detailItem.trailerTitle || 'Tráiler oficial',
      });
    }
    detailItem.screenshots.forEach((s, i) => {
      list.push({ kind: 'shot', url: s, label: `Captura ${i + 1}` });
    });
    return list;
  });
  const activeMedia = $derived(detailMedia[relState.detailMedia] ?? detailMedia[0] ?? null);

  function saveDetailCfg() {
    if (!detailItem) return;
    void updateRelease({
      id: detailItem.id,
      cat: edCat,
      year: edYear,
      month: edMonth > 0 ? edMonth : null,
      day: edMonth > 0 && edDay > 0 ? edDay : null,
      manualDate: true,
      note: edNote,
    }).then(() => {
      relState.detailMode = 'showcase';
    });
  }

  // Alta manual en Descubrir
  let mTitle = $state('');
  let mCat = $state<ReleaseCat>('pc');
  let mYear = $state(new Date().getFullYear());
  let mMonth = $state(0);
  let mDay = $state(0);
  let mNote = $state('');

  function submitManual(e: Event) {
    e.preventDefault();
    void addManualRelease({
      title: mTitle,
      cat: mCat,
      year: mYear,
      month: mMonth > 0 ? mMonth : null,
      day: mMonth > 0 && mDay > 0 ? mDay : null,
      note: mNote,
    }).then(() => {
      mTitle = '';
      mNote = '';
      mMonth = 0;
      mDay = 0;
    });
  }

  // Descubrir y Eventos
  const discGames = $derived(currentDiscoverGames());
  const discSelected = $derived(discGames[relState.discSel] ?? discGames[0] ?? null);
  const discEv = $derived(relState.events.find((e) => e.id === relState.discEvId) ?? relState.events[0] ?? null);

  const crumbs = $derived(
    relState.view === 'discover'
      ? ['Inicio', relState.discoverReturnTo === 'wishlist' ? 'Deseados' : 'Lanzamientos', 'Descubrir']
      : ['Inicio', 'Lanzamientos'],
  );

  const hints = $derived.by((): Array<[string, string, string?]> => {
    if (relState.detailOpen) {
      if (relState.detailMode === 'cfg') {
        return [['A', 'Guardar', 'a'], ['Start', 'Ver ficha', 'menu'], ['B', 'Cerrar', 'b']];
      }
      const list: Array<[string, string, string?]> = [];
      if (detailItem?.trailerUrl) list.push(['X', 'Tráiler', 'x']);
      if (detailMedia.length > 1) list.push(['LB/RB', 'Capturas', 'lb']);
      list.push(['Start', 'Ajustes', 'menu'], ['B', 'Cerrar', 'b']);
      return list;
    }
    if (relState.view === 'discover') {
      const list: Array<[string, string, string?]> = [['A', 'Seguir', 'a']];
      if (discSelected?.trailerUrl) list.push(['X', 'Tráiler', 'x']);
      if (relState.events.length > 1) list.push(['LB/RB', 'Evento', 'lb']);
      list.push(['B', relState.discoverReturnTo === 'wishlist' ? 'Deseados' : 'Calendario', 'b']);
      return list;
    }
    return [
      ['A', 'Ficha', 'a'],
      ['Y', 'Descubrir', 'y'],
      ['View', relState.view === 'year' ? 'Mes' : 'Año', 'view'],
      ['LT/RT', 'Categoría', 'lt'],
      ['LB/RB', 'Mes', 'lb'],
      ['Start', 'Deseados', 'menu'],
      ['B', 'Volver', 'b'],
    ];
  });

  function miniYearDays(mIdx: number) {
    const m = mIdx + 1;
    const first = new Date(relState.year, mIdx, 1);
    const offset = (first.getDay() + 6) % 7;
    const dim = daysInMonth(relState.year, m);
    const hits = allYear.filter((x) => x.month === m);
    const cells: Array<{ d: number; empty: boolean; hit?: ReleaseItem }> = [];
    for (let i = 0; i < 42; i++) {
      const d = i - offset + 1;
      if (d < 1 || d > dim) cells.push({ d: 0, empty: true });
      else cells.push({ d, empty: false, hit: hits.find((x) => x.day === d) });
    }
    return { count: hits.length, cells };
  }

  function coverFallbackStyle(title: string, catColor: string) {
    const h = title.split('').reduce((a, ch) => (a * 31 + ch.charCodeAt(0)) % 360, 0);
    return `background:linear-gradient(145deg,color-mix(in srgb,${catColor} 78%,hsl(${h} 60% 35%)),color-mix(in srgb,${catColor} 32%,hsl(${(h + 45) % 360} 45% 18%)))`;
  }
</script>

<div class="rel-root" style="--mc:{mc};--mc2:{mc2};--fc:{selCatMeta.color};--fc2:{selCatMeta.c2}">
  <div class="rel-wash" aria-hidden="true"></div>
  <TopBar {crumbs} pad />

  {#if relState.view !== 'discover'}
    <div class="cat-bar-top">
      {#each REL_CAT_KEYS as k (k)}
        {@const c = REL_CATS[k]}
        <button
          type="button"
          class="chip"
          class:on={relState.cat === k}
          style="--cc:{c.color}"
          onclick={() => (relState.cat = k)}
        >
          <span class="dot" style="background:{relState.cat === k ? '#fff' : c.color}"></span>
          {c.short}
        </button>
      {/each}
    </div>
  {/if}

  <div class="rel-content">
    {#if relState.view === 'discover'}
      <!-- ==================== PANTALLA COMPLETA DESCUBRIR Y EVENTOS ==================== -->
      <div class="disc-screen">
        <div class="glass disc-bar">
          <div class="face">
            <div class="disc-tabs">
              <button
                type="button"
                class="chip"
                class:on={relState.discTab === 'events'}
                style="--cc:var(--arc-rojo)"
                onclick={() => (relState.discTab = 'events')}
              >Eventos y novedades</button>
              <button
                type="button"
                class="chip"
                class:on={relState.discTab === 'manual'}
                style="--cc:var(--arc-anil)"
                onclick={() => (relState.discTab = 'manual')}
              >Añadir manual</button>
            </div>
            {#if relState.discTab === 'events'}
              <input
                class="disc-search"
                type="search"
                value={relState.discQuery}
                placeholder="Buscar en VNDB, Steam o IGDB..."
                oninput={(e) => setDiscoverQuery((e.currentTarget as HTMLInputElement).value)}
              />
              <button
                type="button"
                class="b-soft pill rel-mini-btn"
                onclick={() => void loadDiscover(true)}
                disabled={relState.discLoading}
              >
                {@html ic('<path d="M20 11a8 8 0 1 0-2.3 5.7M20 4.5V11h-6.5"/>', ' class="ic s"')}
                Actualizar
              </button>
            {/if}
          </div>
        </div>

        {#if relState.discTab === 'manual'}
          <div class="glass disc-manual">
            <div class="face">
              <h2>Añadir lanzamiento manual</h2>
              <p class="disc-sub">Si un juego acaba de anunciarse y aún no aparece en VNDB, Steam ni IGDB, apúntalo aquí. El año basta; mes y día son opcionales.</p>
              <form class="man-form" onsubmit={submitManual}>
                <label class="field span2">
                  <span>Título</span>
                  <input type="text" bind:value={mTitle} placeholder="Ej. Nombre del juego o novela" required />
                </label>
                <label class="field">
                  <span>Categoría</span>
                  <select bind:value={mCat}>
                    <option value="switch">Switch</option>
                    <option value="pc">PC</option>
                    <option value="vn">Novelas visuales</option>
                    <option value="jvn">Novelas japonesas</option>
                  </select>
                </label>
                <label class="field">
                  <span>Año</span>
                  <input type="number" min="1980" max="2100" bind:value={mYear} />
                </label>
                <label class="field">
                  <span>Mes (opcional)</span>
                  <select bind:value={mMonth}>
                    <option value={0}>Sin mes (TBA)</option>
                    {#each MONTHS_FULL as mn, idx}<option value={idx + 1}>{mn}</option>{/each}
                  </select>
                </label>
                <label class="field">
                  <span>Día (opcional)</span>
                  <input type="number" min="0" max="31" bind:value={mDay} disabled={!mMonth} placeholder="0 = sin día fijo" />
                </label>
                <label class="field span2">
                  <span>Nota personal</span>
                  <input type="text" bind:value={mNote} placeholder="Edición física, enlace, comentario..." />
                </label>
                <div class="span2 man-actions">
                  <button type="submit" class="b-main">{relState.discoverReturnTo === 'wishlist' ? 'Guardar en Deseados' : 'Guardar en el calendario'}</button>
                  <button
                    type="button"
                    class="b-soft pill"
                    onclick={() => {
                      if (relState.discoverReturnTo === 'wishlist') {
                        relState.discoverReturnTo = 'releases';
                        relState.view = 'month';
                        openWishlist();
                      } else {
                        relState.view = 'month';
                      }
                    }}
                  >Cancelar</button>
                </div>
              </form>
            </div>
          </div>
        {:else}
          <div class="disc-body">
            <!-- Rail de conferencias / fuentes -->
            <div class="glass ev-rail">
              <div class="face">
                <div class="ev-kicker">Conferencias y fuentes</div>
                {#if relState.discLoading && !relState.events.length}
                  <div class="skel" style="height:56px"></div>
                  <div class="skel" style="height:56px"></div>
                  <div class="skel" style="height:56px"></div>
                {:else}
                  {#each relState.events as ev (ev.id)}
                    <button
                      type="button"
                      class="ev-btn"
                      class:on={!relState.discQuery.trim() && relState.discEvId === ev.id}
                      style="--ec:{ev.color}"
                      onclick={() => {
                        relState.discEvId = ev.id;
                        relState.discQuery = '';
                        relState.discSel = 0;
                        relState.discPlaying = false;
                      }}
                    >
                      <b>{ev.name}</b>
                      <small>{ev.dateLabel} · {ev.games.length} títulos</small>
                    </button>
                  {/each}
                {/if}
                {#if !relState.igdbConfigured}
                  <div class="glass-in igdb-tip">
                    <b>Nintendo Direct / TGA / SGF</b>
                    <small>Añade tu Client ID y Secret gratuitos de Twitch/IGDB en Ajustes › Grafismos para cargar conferencias y exclusivos de Switch.</small>
                  </div>
                {/if}
              </div>
            </div>

            <!-- Rejilla central de portadas 2:3 -->
            <div class="glass disc-grid-panel">
              <div class="face">
                <div class="dg-head">
                  <b>{relState.discQuery.trim() ? `Resultados para «${relState.discQuery.trim()}»` : (discEv?.name ?? 'Novedades')}</b>
                  <small>{relState.discSearching ? 'Buscando…' : `${discGames.length} títulos`}</small>
                </div>
                {#if relState.discError}
                  <div class="empty"><p>{relState.discError}</p></div>
                {:else if relState.discLoading || relState.discSearching}
                  <div class="cover-grid">
                    {#each Array(8) as _}<div class="skel" style="aspect-ratio:2/3"></div>{/each}
                  </div>
                {:else if !discGames.length}
                  <div class="empty">
                    {@html ICON.calendar}
                    <h3>Sin resultados</h3>
                    <p>Prueba otro término de búsqueda o usa «Añadir manual» para apuntarlo por tu cuenta.</p>
                  </div>
                {:else}
                  <div class="cover-grid">
                    {#each discGames as g, idx (`${g.source}-${g.extId}`)}
                      {@const gc = REL_CATS[g.cat] ?? REL_CATS.pc}
                      {@const fol = isFollowed(g.source, g.extId)}
                      <button
                        type="button"
                        class="d-cover"
                        class:f={idx === relState.discSel}
                        style="--cc:{gc.color};--stagger:{idx % 8}"
                        onmouseenter={() => {
                          relState.discSel = idx;
                          relState.discPlaying = false;
                        }}
                        onclick={() => {
                          if (relState.discSel === idx) void followCandidate(g);
                          else {
                            relState.discSel = idx;
                            relState.discPlaying = false;
                          }
                        }}
                      >
                        {#if g.coverUrl}
                          <img class="cov-img" src={g.coverUrl} alt={g.title} loading="lazy" />
                        {:else}
                          <div class="cov-fallback" style={coverFallbackStyle(g.title, gc.color)}></div>
                        {/if}
                        <div class="art-gloss"></div>
                        <div class="d-cover-in">
                          <div class="hit-top">
                            <span class="day-pill">{fmtShortDate(g.year, g.month, g.day)}</span>
                            {#if fol}
                              <span class="chk-dot" aria-label="Seguido">{@html ICON.check}</span>
                            {/if}
                          </div>
                          <div class="hit-title">{g.title}</div>
                        </div>
                      </button>
                    {/each}
                  </div>
                {/if}
              </div>
            </div>

            <!-- Visor derecho de tráiler y botón Seguir -->
            <div class="glass trailer-panel">
              <div class="face">
                {#if discSelected}
                  {@const gc = REL_CATS[discSelected.cat] ?? REL_CATS.pc}
                  {@const fol = isFollowed(discSelected.source, discSelected.extId)}
                  <div class="tr-wrap">
                    <div class="tr-player" style="--fc:{gc.color}">
                      {#if relState.discPlaying && discSelected.trailerUrl && isDirectVideo(discSelected.trailerUrl)}
                        <!-- svelte-ignore a11y_media_has_caption -->
                        <video class="tr-video" src={discSelected.trailerUrl} controls autoplay></video>
                      {:else}
                        {#if discSelected.screenshots[0] || discSelected.coverUrl}
                          <img class="cov-img" src={discSelected.screenshots[0] ?? discSelected.coverUrl ?? ''} alt={discSelected.title} />
                        {:else}
                          <div class="cov-fallback" style={coverFallbackStyle(discSelected.title, gc.color)}></div>
                        {/if}
                        {#if discSelected.trailerUrl}
                          <button
                            type="button"
                            class="tr-play-overlay"
                            onclick={() => {
                              if (isDirectVideo(discSelected.trailerUrl)) relState.discPlaying = true;
                              else void openTrailerUrl(discSelected.trailerUrl);
                            }}
                          >
                            <span class="tr-play-btn">{@html ICON.play}</span>
                            <span class="day-pill">{discSelected.trailerTitle || 'Ver tráiler'}</span>
                          </button>
                        {/if}
                      {/if}
                    </div>
                    <div class="fp-badges">
                      <span class="cat-tag" style="background:{gc.color}">{gc.name}</span>
                      <span class="src-tag">{sourceLabel(discSelected.source)}</span>
                      <span class="src-tag">{fmtReleaseDate(discSelected)}</span>
                    </div>
                    <h2 class="tr-title">{discSelected.title}</h2>
                    <p class="tr-desc">{discSelected.summary || 'Sin descripción disponible en la fuente.'}</p>
                  </div>
                  <button type="button" class="b-main" class:done={fol} onclick={() => void followCandidate(discSelected)}>
                    {fol ? 'Siguiendo en el calendario' : 'Seguir en mi calendario'}
                  </button>
                {:else}
                  <div class="empty"><p>Elige un juego para ver su ficha y tráiler.</p></div>
                {/if}
              </div>
            </div>
          </div>
        {/if}
      </div>
    {:else}
      <!-- ==================== CINTA ARCOÍRIS DE 12 MESES + TBA ==================== -->
      <div class="glass month-ribbon">
        <div class="face">
          <div class="m-badge">
            <button type="button" class="m-arrow" aria-label="Mes anterior" onclick={() => stepMonth(-1)}>
              {@html ICON.chevL}
            </button>
            <div class="m-name">
              <span>{relState.view === 'tba' ? 'Sin fecha' : MONTHS_FULL[relState.month - 1]}</span>
              {relState.year}
            </div>
            <button type="button" class="m-arrow" aria-label="Mes siguiente" onclick={() => stepMonth(1)}>
              {@html ICON.chevR}
            </button>
          </div>
          <div class="rb-months">
            {#each MONTHS_SHORT as mName, idx}
              {@const pair = MONTH_RAINBOW[idx]}
              {@const has = allYear.some((x) => x.month === idx + 1)}
              <button
                type="button"
                class="rbm"
                class:has
                class:on={relState.view === 'month' && relState.month === idx + 1}
                style="--c:{pair[0]};--c2:{pair[1]}"
                onclick={() => jumpMonth(idx + 1)}
              >
                <span>{mName}</span>
                <span class="bar-c"></span>
              </button>
            {/each}
            <span class="rb-sep"></span>
            <button
              type="button"
              class="rbm tba-btn"
              class:has={tbaItems.length > 0}
              class:on={relState.view === 'tba'}
              onclick={() => (relState.view = 'tba')}
            >
              <span>TBA</span>
              <span class="bar-c"></span>
            </button>
          </div>
          <div class="ribbon-acts">
            <button type="button" class="b-soft pill wl-link-btn" onclick={jumpToWishlistFromCalendar}>
              {@html ICON.heart}
              Deseados
            </button>
            <button type="button" class="b-main" onclick={() => openDiscover('releases')}>
              {@html ICON.plus}
              Descubrir
            </button>
          </div>
        </div>
      </div>

      {#if relState.view === 'year'}
        <!-- ==================== MOSAICO ANUAL 12 MESES (View) ==================== -->
        <div class="year-grid">
          {#each MONTHS_FULL as mName, idx}
            {@const pair = MONTH_RAINBOW[idx]}
            {@const info = miniYearDays(idx)}
            <button
              type="button"
              class="mcard"
              class:on={relState.month === idx + 1}
              style="--c:{pair[0]};--c2:{pair[1]};--mi:{idx}"
              onclick={() => jumpMonth(idx + 1)}
            >
              <div class="mcard-h">
                <b>{mName}</b>
                <span>{info.count || '—'}</span>
              </div>
              <div class="mini-cal">
                {#each info.cells as cell}
                  {#if cell.empty}
                    <div class="rel-md is-empty"></div>
                  {:else if cell.hit}
                    <div class="rel-md hit" style="--cc:{REL_CATS[cell.hit.cat].color}">{cell.d}</div>
                  {:else}
                    <div class="rel-md">{cell.d}</div>
                  {/if}
                {/each}
              </div>
            </button>
          {/each}
        </div>
      {:else if relState.view === 'tba'}
        <!-- ==================== PENDIENTES DE FECHA (TBA, COVERS 2:3) ==================== -->
        <div class="glass cal-stage">
          <div class="face tba-face">
            <div class="tba-head">
              <b>Pendientes de fecha ({tbaItems.length})</b>
              <span>Pasarán solos a su mes cuando VNDB, Steam o IGDB publiquen su fecha</span>
            </div>
            {#if !tbaItems.length}
              <div class="empty">
                {@html ICON.calendar}
                <h3>Sin títulos pendientes de fecha</h3>
                <p>Cuando sigas juegos previstos para {relState.year} sin mes confirmado aparecerán aquí.</p>
              </div>
            {:else}
              <div class="tba-grid">
                {#each tbaItems as it, idx (it.id)}
                  {@const gc = REL_CATS[it.cat] ?? REL_CATS.pc}
                  {@const src = coverSrc(it)}
                  <button
                    type="button"
                    class="tba-cover"
                    style="--cc:{gc.color};--stagger:{idx % 8}"
                    onclick={() => openReleaseDetail([it.id], it.id)}
                  >
                    {#if src}
                      <img class="cov-img" src={src} alt={it.title} />
                    {:else}
                      <div class="cov-fallback" style={coverFallbackStyle(it.title, gc.color)}></div>
                    {/if}
                    <div class="art-gloss"></div>
                    <div class="tba-in">
                      <div class="hit-top">
                        <span class="cd-pill" style="background:{gc.color}">{gc.short}</span>
                        <span class="day-pill">TBA</span>
                      </div>
                      <div>
                        <b class="tba-ttl">{it.title}</b>
                        <small class="tba-src">{sourceLabel(it.source)}</small>
                      </div>
                    </div>
                  </button>
                {/each}
              </div>
            {/if}
          </div>
        </div>
      {:else}
        <!-- ==================== MURAL DE PORTADAS MENSUAL + COLUMNA DERECHA DINÁMICA ==================== -->
        <div class="main-split">
          <div class="glass cal-stage">
            <div class="face">
              <div class="dow-row">
                <div class="dow-cell">Lun</div>
                <div class="dow-cell">Mar</div>
                <div class="dow-cell">Mié</div>
                <div class="dow-cell">Jue</div>
                <div class="dow-cell">Vie</div>
                <div class="dow-cell wk">Sáb</div>
                <div class="dow-cell wk">Dom</div>
              </div>
              <div
                class="days-grid"
                class:slide-next={relState.navDir > 0}
                class:slide-prev={relState.navDir < 0}
                style="grid-template-rows:repeat({gridRows},1fr)"
              >
                {#each cells as cell (cell.key)}
                  {#if cell.hits.length}
                    {@const curIdx = cell.hits.length > 1 ? rotTick % cell.hits.length : 0}
                    {@const cur = cell.hits[curIdx]}
                    {@const cc = (REL_CATS[cur.cat] ?? REL_CATS.pc).color}
                    {@const dl = daysUntil(cur.year, cur.month, cur.day, now)}
                    {@const isRel = dl !== null && dl < 0}
                    {@const isLaunchToday = dl === 0}
                    {@const isFocused = cell.hits.some((h) => h.id === selected?.id)}
                    {@const isNew = cell.hits.some((h) => h.id === relState.justAddedId)}
                    <button
                      type="button"
                      class="dcell hit"
                      class:released={isRel}
                      class:launch-today={isLaunchToday}
                      class:f={isFocused}
                      class:just-added={isNew}
                      style="--cc:{cc}"
                      onmouseenter={() => {
                        hoverPause = true;
                        relState.selectedId = cur.id;
                      }}
                      onmouseleave={() => (hoverPause = false)}
                      onclick={() => {
                        relState.selectedId = cur.id;
                        openReleaseDetail(cell.hits.map((h) => h.id), cur.id);
                      }}
                    >
                      <div class="art-stack">
                        {#each cell.hits as h, hi (h.id)}
                          {@const src = coverSrc(h)}
                          <div class="art-slide" class:on={hi === curIdx}>
                            {#if src}
                              <img class="cov-img" src={src} alt={h.title} />
                            {:else}
                              <div class="cov-fallback" style={coverFallbackStyle(h.title, REL_CATS[h.cat].color)}></div>
                            {/if}
                          </div>
                        {/each}
                      </div>
                      <div class="art-gloss"></div>
                      <div class="sheen"></div>
                      {#if isLaunchToday}
                        <svg class="sparkle s1" viewBox="0 0 24 24" fill="var(--warn)"><path d="M12 2l2.4 7.6L22 12l-7.6 2.4L12 22l-2.4-7.6L2 12l7.6-2.4z" /></svg>
                        <svg class="sparkle s2" viewBox="0 0 24 24" fill="#fff"><path d="M12 2l2.4 7.6L22 12l-7.6 2.4L12 22l-2.4-7.6L2 12l7.6-2.4z" /></svg>
                      {/if}
                      <div class="hit-in" class:has-multi={cell.hits.length > 1}>
                        <div class="hit-top">
                          <span class="day-pill">{cell.dayNum}</span>
                          {#if isRel}
                            <span class="chk-dot" aria-label="Disponible">{@html ICON.check}</span>
                          {:else if isLaunchToday}
                            <span class="cd-pill warn">Hoy</span>
                          {:else}
                            <span class="cd-pill" class:warn={!!cur.shiftedAtMs}>{dl} d</span>
                          {/if}
                        </div>
                        <div class="hit-title">{cur.title}</div>
                      </div>
                      {#if cell.hits.length > 1}
                        <div class="seg-bar">
                          {#each cell.hits as h, hi (h.id)}
                            <div
                              class="seg-f"
                              class:done={hi < curIdx}
                              class:active={hi === curIdx}
                              style="--sc:{REL_CATS[h.cat].color}"
                            ><i></i></div>
                          {/each}
                        </div>
                      {/if}
                    </button>
                  {:else if cell.isToday}
                    <div class="dcell today">
                      <div class="today-num">{cell.dayNum}</div>
                      <div class="today-foot"><span class="live-dot"></span><span>Hoy</span></div>
                    </div>
                  {:else}
                    <div class="dcell" class:out={!cell.inMonth} class:past={cell.isPast} class:wk={cell.isWk}>
                      <div class="dnum"><span>{cell.dayNum}</span></div>
                    </div>
                  {/if}
                {/each}
              </div>
            </div>
          </div>

          <!-- Columna derecha dinámica: si no hay «Sin día fijo», el foco se EXPANDE entero -->
          <div class="right-col">
            <div class="glass focus-panel" class:expanded={noDayItems.length === 0}>
              <div class="face">
                {#if selected}
                  {@const sSrc = coverSrc(selected)}
                  <button
                    type="button"
                    class="fp-cover-row"
                    onclick={openSelectedDetail}
                  >
                    <div class="fp-poster">
                      {#if sSrc}
                        <img class="cov-img" src={sSrc} alt={selected.title} />
                      {:else}
                        <div class="cov-fallback" style={coverFallbackStyle(selected.title, selCatMeta.color)}></div>
                      {/if}
                    </div>
                    <div class="fp-meta">
                      <div class="fp-badges">
                        <span class="cat-tag">{selCatMeta.name}</span>
                        <span class="src-tag">{sourceLabel(selected.source)}</span>
                      </div>
                      <h2>{selected.title}</h2>
                      {#if selected.note || selected.summary}
                        <p>{selected.note || selected.summary}</p>
                      {/if}
                    </div>
                  </button>

                  {#if selIsRel}
                    <div class="c4-box">
                      <div class="d1-box">
                        <div class="chk-orb">{@html ICON.check}</div>
                        <div>
                          <b class="d1-title">Disponible</b>
                          <small class="d1-sub">Salió el {fmtReleaseDate(selected)} · {sourceLabel(selected.source)}</small>
                        </div>
                      </div>
                    </div>
                  {:else}
                    {@const bigTxt = selIsToday ? 'Hoy' : selDl === null ? 'Sin fecha' : selected.day ? `${selDl} ${selDl === 1 ? 'día' : 'días'}` : MONTHS_FULL[(selected.month ?? 1) - 1]}
                    {@const rightEnd = selected.month ? (selected.day ? `${selected.day} ${MONTHS_SHORT[selected.month - 1].toLowerCase()}` : MONTHS_SHORT[selected.month - 1]) : 'TBA'}
                    <div class="c4-box">
                      <div class="taco-sheet">
                        <div class="taco-h">{selected.month ? MONTHS_SHORT[selected.month - 1] : 'TBA'}</div>
                        <div class="taco-d">{selected.day ?? '—'}</div>
                      </div>
                      <div class="taco-right">
                        <div class="taco-top-row">
                          <strong>{bigTxt}</strong>
                          <span class="prox-tag">{selProx.label}</span>
                        </div>
                        <div class="prox-wrap">
                          <div class="prox-segs">
                            {#each Array(10) as _, idx}
                              <i class:on={idx < selProx.segs} style="--di:{idx}"></i>
                            {/each}
                          </div>
                          <div class="prox-ends">
                            <span>Hoy</span>
                            {#if selected.prevYear && selected.shiftedAtMs}
                              <span class="shift-inline">
                                <s>{fmtShortDate(selected.prevYear, selected.prevMonth, selected.prevDay)}</s>
                                <span class="arr">→</span>
                                <span>{rightEnd}</span>
                              </span>
                            {:else}
                              <span>Cercanía</span>
                            {/if}
                            <b>{rightEnd}</b>
                          </div>
                        </div>
                      </div>
                    </div>
                  {/if}
                {:else}
                  <div class="empty">
                    {@html ICON.calendar}
                    <h3>Calendario vacío</h3>
                    <p>Pulsa Descubrir para buscar novelas en VNDB o juegos en Steam e IGDB.</p>
                    <button type="button" class="b-main" onclick={() => openDiscover('releases')}>Descubrir juegos</button>
                  </div>
                {/if}
              </div>
            </div>

            {#if noDayItems.length > 0}
              <div class="glass noday-panel">
                <div class="face">
                  <div class="nd-head">
                    <b>Sin día fijo en {MONTHS_FULL[relState.month - 1]}</b>
                    <small>{noDayItems.length} {noDayItems.length === 1 ? 'portada' : 'portadas'}</small>
                  </div>
                  <div class="nd-covers">
                    {#each noDayItems as nd (nd.id)}
                      {@const nc = REL_CATS[nd.cat] ?? REL_CATS.pc}
                      {@const nSrc = coverSrc(nd)}
                      <button
                        type="button"
                        class="nd-cover"
                        class:f={selected?.id === nd.id}
                        style="--cc:{nc.color}"
                        onmouseenter={() => (relState.selectedId = nd.id)}
                        onclick={() => openReleaseDetail([nd.id], nd.id)}
                      >
                        {#if nSrc}
                          <img class="cov-img" src={nSrc} alt={nd.title} />
                        {:else}
                          <div class="cov-fallback" style={coverFallbackStyle(nd.title, nc.color)}></div>
                        {/if}
                        <div class="art-gloss"></div>
                        <div class="nd-cover-in">
                          <span class="nd-cat-dot"></span>
                          <div class="nd-ttl">{nd.title}</div>
                        </div>
                      </button>
                    {/each}
                  </div>
                </div>
              </div>
            {/if}
          </div>
        </div>
      {/if}
    {/if}
  </div>

  <!-- E4 · Atajo rápido «Hoy · Próximo...» cuando te alejas del mes actual -->
  {#if relState.view !== 'discover' && isAwayFromToday}
    <div class="left-dock">
      <button
        type="button"
        class="jump-today pill"
        onclick={() => jumpMonth(now.getMonth() + 1, now.getFullYear())}
      >
        <span class="jump-dot">{@html ICON.calendar}</span>
        <span>
          Hoy
          {#if nextUpcoming}
            · <em>{nextUpcoming.d === 0 ? `Sale hoy: ${nextUpcoming.it.title}` : `Próximo en ${nextUpcoming.d} d`}</em>
          {/if}
        </span>
      </button>
    </div>
  {/if}

  <!-- Modal escaparate (A): Portada + Tráiler + Capturas; Start/engranaje abre ajustes -->
  {#if relState.detailOpen && detailItem}
    {@const dc = REL_CATS[detailItem.cat] ?? REL_CATS.pc}
    {@const dDl = daysUntil(detailItem.year, detailItem.month, detailItem.day, now)}
    {@const dIsRel = dDl !== null && dDl < 0}
    {@const dProx = closeness(dDl)}
    {@const dSrc = coverSrc(detailItem)}
    {@const extUrl = storeUrlFor(detailItem)}
    <div
      class="scrim det-scrim"
      role="presentation"
      style="--fc:{dc.color};--fc2:{dc.c2}"
      onclick={(e) => { if (e.target === e.currentTarget) closeReleaseDetail(); }}
    >
      <div class="glass modal det-modal">
        <div class="face">
          <div class="mhead">
            <h2>{relState.detailMode === 'cfg' ? `Ajustes · ${detailItem.title}` : detailItem.title}</h2>
            <div class="mhead-r">
              <button
                type="button"
                class="icon-pill pill"
                class:on={relState.detailMode === 'cfg'}
                aria-label="Ajustes del lanzamiento"
                onclick={() => {
                  relState.detailMode = relState.detailMode === 'cfg' ? 'showcase' : 'cfg';
                  relState.detailPlaying = false;
                }}
              >{@html ICON.gear}</button>
              <button type="button" class="b-soft pill" onclick={closeReleaseDetail}>Cerrar</button>
            </div>
          </div>

          {#if relState.detailIds.length > 1}
            <div class="day-tabs">
              {#each relState.detailIds as rid, idx (rid)}
                {@const ri = relState.items.find((x) => x.id === rid)}
                {#if ri}
                  <button
                    type="button"
                    class="chip"
                    class:on={idx === relState.detailIdx}
                    style="--cc:{REL_CATS[ri.cat].color}"
                    onclick={() => {
                      relState.detailIdx = idx;
                      relState.detailMedia = 0;
                      relState.detailPlaying = false;
                    }}
                  >{ri.title}</button>
                {/if}
              {/each}
            </div>
          {/if}

          {#if relState.detailMode === 'cfg'}
            <div class="det-cfg">
              <div class="det-edit">
                <label class="field">
                  <span>Categoría</span>
                  <select bind:value={edCat}>
                    <option value="switch">Switch</option>
                    <option value="pc">PC</option>
                    <option value="vn">Novelas visuales</option>
                    <option value="jvn">Novelas japonesas</option>
                  </select>
                </label>
                <label class="field">
                  <span>Año (prioridad sobre BD)</span>
                  <input type="number" min="1980" max="2100" bind:value={edYear} />
                </label>
                <label class="field">
                  <span>Mes (0 = TBA)</span>
                  <select bind:value={edMonth}>
                    <option value={0}>Sin mes (TBA)</option>
                    {#each MONTHS_FULL as mn, idx}<option value={idx + 1}>{mn}</option>{/each}
                  </select>
                </label>
                <label class="field">
                  <span>Día (0 = sin día fijo)</span>
                  <input type="number" min="0" max="31" bind:value={edDay} disabled={!edMonth} />
                </label>
                <label class="field span2">
                  <span>Nota personal</span>
                  <input type="text" bind:value={edNote} placeholder="Comentarios, edición física, enlaces..." />
                </label>
              </div>
              <div class="det-actions">
                <button type="button" class="b-main" onclick={saveDetailCfg}>Guardar cambios</button>
                <button type="button" class="b-soft pill" onclick={() => (relState.detailMode = 'showcase')}>Volver a ficha</button>
                <button type="button" class="b-soft b-danger" style="margin-left:auto" onclick={() => void removeRelease(detailItem.id)}>Quitar del calendario</button>
              </div>
            </div>
          {:else}
            <div class="det-showcase">
              <div class="det-left">
                <div class="det-top-card">
                  <div class="det-poster">
                    {#if dSrc}
                      <img class="cov-img" src={dSrc} alt={detailItem.title} />
                    {:else}
                      <div class="cov-fallback" style={coverFallbackStyle(detailItem.title, dc.color)}></div>
                    {/if}
                  </div>
                  <div class="det-info">
                    <div class="fp-badges">
                      <span class="cat-tag">{dc.name}</span>
                      <span class="src-tag">{sourceLabel(detailItem.source)}</span>
                    </div>
                    <h3>{detailItem.title}</h3>
                    <p>{fmtReleaseDate(detailItem)}</p>
                  </div>
                </div>

                {#if dIsRel}
                  <div class="c4-box">
                    <div class="d1-box">
                      <div class="chk-orb">{@html ICON.check}</div>
                      <div>
                        <b class="d1-title">Disponible</b>
                        <small class="d1-sub">Salió el {fmtReleaseDate(detailItem)}</small>
                      </div>
                    </div>
                  </div>
                {:else}
                  {@const bigTxt = dDl === 0 ? 'Hoy' : dDl === null ? 'Sin fecha' : detailItem.day ? `${dDl} ${dDl === 1 ? 'día' : 'días'}` : MONTHS_FULL[(detailItem.month ?? 1) - 1]}
                  {@const rightEnd = detailItem.month ? (detailItem.day ? `${detailItem.day} ${MONTHS_SHORT[detailItem.month - 1].toLowerCase()}` : MONTHS_SHORT[detailItem.month - 1]) : 'TBA'}
                  <div class="c4-box">
                    <div class="taco-sheet">
                      <div class="taco-h">{detailItem.month ? MONTHS_SHORT[detailItem.month - 1] : 'TBA'}</div>
                      <div class="taco-d">{detailItem.day ?? '—'}</div>
                    </div>
                    <div class="taco-right">
                      <div class="taco-top-row"><strong>{bigTxt}</strong><span class="prox-tag">{dProx.label}</span></div>
                      <div class="prox-wrap">
                        <div class="prox-segs">
                          {#each Array(10) as _, idx}<i class:on={idx < dProx.segs} style="--di:{idx}"></i>{/each}
                        </div>
                        <div class="prox-ends"><span>Hoy</span><span>Cercanía</span><b>{rightEnd}</b></div>
                      </div>
                    </div>
                  </div>
                {/if}

                <div class="det-note-box">
                  <b>Resumen / Nota</b>
                  {detailItem.note || detailItem.summary || 'Sin resumen guardado.'}
                </div>

                <div class="det-wish-acts">
                  {#if detailItem.inWishlist}
                    <button
                      type="button"
                      class="b-main det-pending-btn"
                      onclick={() => void sendWishToPending(detailItem.id)}
                    >
                      {@html ICON.check}
                      Pasar a Pendiente
                    </button>
                  {:else}
                    <button
                      type="button"
                      class="b-soft pill det-sec-btn"
                      onclick={() => void updateRelease({ id: detailItem.id, inWishlist: true })}
                    >
                      {@html ICON.heart}
                      Añadir a Deseados
                    </button>
                  {/if}
                  {#if extUrl}
                    <button
                      type="button"
                      class="b-soft pill det-sec-btn"
                      onclick={() => void openTrailerUrl(extUrl)}
                    >
                      {@html ICON.link}
                      {sourceLabel(detailItem.source)}
                    </button>
                  {/if}
                </div>
              </div>

              <div class="det-media">
                <div class="media-stage">
                  {#if activeMedia?.kind === 'trailer'}
                    {#if relState.detailPlaying && isDirectVideo(activeMedia.url)}
                      <!-- svelte-ignore a11y_media_has_caption -->
                      <video class="tr-video" src={activeMedia.url} controls autoplay></video>
                    {:else}
                      {#if detailItem.screenshots[0] || dSrc}
                        <img class="cov-img" src={detailItem.screenshots[0] ?? dSrc} alt={detailItem.title} />
                      {:else}
                        <div class="cov-fallback" style={coverFallbackStyle(detailItem.title, dc.color)}></div>
                      {/if}
                      <button
                        type="button"
                        class="tr-play-overlay"
                        onclick={() => {
                          if (isDirectVideo(activeMedia.url)) relState.detailPlaying = true;
                          else void openTrailerUrl(activeMedia.url);
                        }}
                      >
                        <span class="tr-play-btn">{@html ICON.play}</span>
                        <span class="day-pill">{activeMedia.label}</span>
                      </button>
                    {/if}
                  {:else if activeMedia?.kind === 'shot'}
                    <img class="cov-img" src={activeMedia.url} alt={activeMedia.label} />
                    <div class="media-caption">{activeMedia.label}</div>
                  {:else if dSrc}
                    <img class="cov-img" src={dSrc} alt={detailItem.title} />
                    <div class="media-caption">Portada oficial</div>
                  {:else}
                    <div class="empty"><p>Sin capturas ni tráiler guardados todavía.</p></div>
                  {/if}
                </div>

                {#if detailMedia.length > 1}
                  <div class="media-thumbs">
                    {#each detailMedia.slice(0, 4) as m, mi}
                      <button
                        type="button"
                        class="mthumb"
                        class:on={relState.detailMedia === mi}
                        onclick={() => {
                          relState.detailMedia = mi;
                          relState.detailPlaying = false;
                        }}
                      >
                        {#if m.kind === 'trailer'}
                          {#if detailItem.screenshots[0] || dSrc}
                            <img class="cov-img" src={detailItem.screenshots[0] ?? dSrc} alt="Tráiler" />
                          {:else}
                            <div class="cov-fallback" style={coverFallbackStyle(detailItem.title, dc.color)}></div>
                          {/if}
                          <span class="mthumb-lbl">Tráiler</span>
                        {:else}
                          <img class="cov-img" src={m.url} alt={m.label} />
                          <span class="mthumb-lbl">{m.label}</span>
                        {/if}
                      </button>
                    {/each}
                  </div>
                {/if}
              </div>
            </div>
          {/if}
        </div>
      </div>
    </div>
  {/if}

  <Hints list={hints} />
</div>

<style>
  .rel-root{position:absolute;inset:0}
  .rel-wash{position:absolute;inset:0;pointer-events:none;z-index:0;transition:background var(--d-3) var(--e-soft);
    background:
      radial-gradient(ellipse 68% 58% at 10% 8%,color-mix(in srgb,var(--mc) 26%,transparent),transparent 70%),
      radial-gradient(ellipse 62% 58% at 92% 14%,color-mix(in srgb,var(--mc2) 22%,transparent),transparent 72%),
      radial-gradient(ellipse 70% 55% at 52% 102%,color-mix(in srgb,var(--fc) 22%,transparent),transparent 70%)}
  .cat-bar-top{position:absolute;left:418px;top:24px;display:flex;gap:var(--s-2);z-index:7}
  .cat-bar-top .chip{height:32px;padding:0 var(--s-3);font-size:var(--t-s)}
  .cat-bar-top .chip .dot{width:8px;height:8px;border-radius:50%;flex:none}
  .cat-bar-top .chip.on{background:var(--cc);color:#fff;box-shadow:inset 0 1px 0 rgba(255,255,255,.45)}

  .rel-content{position:absolute;left:var(--gut);right:var(--gut);top:82px;height:562px;z-index:3;display:flex;flex-direction:column;gap:var(--s-3)}

  /* Cinta arcoíris de 12 meses */
  .month-ribbon{position:relative;height:66px;flex:none;--r:var(--r-l);--bw:8px}
  .month-ribbon .face{display:flex;align-items:center;gap:10px;padding:0 14px;
    background:linear-gradient(100deg,color-mix(in srgb,var(--mc) 18%,var(--panel)),var(--panel) 48%,color-mix(in srgb,var(--mc2) 16%,var(--panel)))}
  .m-badge{display:flex;align-items:center;gap:6px;flex:none}
  .m-arrow{width:32px;height:32px;border-radius:50%;border:0;background:var(--glass-chip);box-shadow:inset 0 0 0 1px var(--line);
    color:var(--ink);display:grid;place-items:center;cursor:pointer;transition:transform var(--d-2) var(--e-bounce)}
  .m-arrow :global(svg){width:16px;height:16px}
  .m-arrow:hover{transform:scale(1.1);box-shadow:var(--ring)}
  .m-name{font:800 22px/1 var(--round);color:var(--ink);min-width:166px;text-align:center}
  .m-name span{color:color-mix(in srgb,var(--mc) 84%,black)}
  :global(#stage[data-theme=dark]) .m-name span{color:var(--mc)}

  .rb-months{display:flex;gap:4px;flex:1;justify-content:center;align-items:center}
  .rbm{height:36px;min-width:44px;padding:0 6px;border:0;border-radius:var(--r-s);cursor:pointer;
    font:800 var(--t-xs)/1 var(--round);color:var(--ink-2);
    background:color-mix(in srgb,var(--c) 11%,var(--glass-in));
    box-shadow:inset 0 0 0 1px color-mix(in srgb,var(--c) 28%,var(--line));
    display:flex;flex-direction:column;align-items:center;justify-content:center;gap:3px;
    transition:transform var(--d-2) var(--e-bounce),background var(--d-2),color var(--d-2)}
  .rbm .bar-c{width:20px;height:4px;border-radius:3px;background:var(--c);opacity:.42}
  .rbm.has .bar-c{opacity:1;box-shadow:0 0 6px var(--c)}
  .rbm.on{background:linear-gradient(135deg,var(--c),color-mix(in srgb,var(--c2,var(--c)) 82%,black));color:#fff;transform:scale(1.1);z-index:2;
    box-shadow:inset 0 1px 0 rgba(255,255,255,.55);text-shadow:0 1px 2px rgba(0,0,0,.22)}
  .rbm.on .bar-c{background:#fff;opacity:.95;box-shadow:none;width:24px}
  .rbm:hover:not(.on){transform:translateY(-2px)}
  .rb-sep{width:1px;height:24px;background:var(--line-2);margin:0 4px}
  .rbm.tba-btn{background:var(--glass-chip);box-shadow:inset 0 0 0 1px var(--line-2);color:var(--ink)}
  .rbm.tba-btn .bar-c{background:var(--ink-3)}
  .rbm.tba-btn.on{background:var(--ink);color:var(--face-hi)}
  .month-ribbon .b-main{height:38px;padding:0 var(--s-4);font-size:var(--t-m)}
  .month-ribbon .b-main :global(svg){width:16px;height:16px}

  /* Split principal */
  .main-split{flex:1;min-height:0;display:grid;grid-template-columns:840px 1fr;gap:var(--s-3)}
  .cal-stage{position:relative;height:100%;flex:1;--r:var(--r-l);--bw:8px}
  .cal-stage .face{display:flex;flex-direction:column;padding:var(--s-3) 14px;gap:var(--s-2)}
  .dow-row{display:grid;grid-template-columns:repeat(7,1fr);gap:var(--s-2)}
  .dow-cell{text-align:center;font:800 var(--t-xs)/1 var(--round);text-transform:uppercase;letter-spacing:.08em;color:var(--ink-2);
    padding:5px 0;border-radius:var(--r-pill);background:color-mix(in srgb,var(--mc) 10%,var(--glass-in))}
  .dow-cell.wk{color:color-mix(in srgb,var(--mc) 84%,black);background:color-mix(in srgb,var(--mc) 18%,var(--glass-in))}
  :global(#stage[data-theme=dark]) .dow-cell.wk{color:var(--mc)}

  .days-grid{flex:1;min-height:0;display:grid;grid-template-columns:repeat(7,1fr);gap:var(--s-2)}
  .days-grid.slide-next{animation:relSlideNext var(--d-3) var(--e-soft)}
  .days-grid.slide-prev{animation:relSlidePrev var(--d-3) var(--e-soft)}
  @keyframes relSlideNext{from{opacity:0;transform:translateX(28px)}to{opacity:1;transform:none}}
  @keyframes relSlidePrev{from{opacity:0;transform:translateX(-28px)}to{opacity:1;transform:none}}

  .dcell{border:0;text-align:left;border-radius:var(--r-m);padding:7px 9px;background:var(--glass-in);box-shadow:inset 0 0 0 1px var(--line);
    display:flex;flex-direction:column;justify-content:space-between;position:relative;overflow:hidden;
    transition:transform var(--d-2) var(--e-bounce),box-shadow var(--d-2)}
  .dcell.out{opacity:.22}
  .dcell.past{opacity:.44}
  .dcell.wk{background:color-mix(in srgb,var(--mc) 6%,var(--glass-in))}
  .dnum{font:800 var(--t-m)/1 var(--round);color:var(--ink-2)}

  .dcell.today{opacity:1;background:linear-gradient(150deg,color-mix(in srgb,var(--mc) 18%,var(--face-hi)),var(--face-hi) 68%);
    box-shadow:inset 0 1.5px 0 rgba(255,255,255,.9),0 0 0 2px var(--mc);animation:relTodayBreath 2.8s ease-in-out infinite}
  @keyframes relTodayBreath{0%,100%{box-shadow:inset 0 1.5px 0 rgba(255,255,255,.9),0 0 0 2px var(--mc)}50%{box-shadow:inset 0 1.5px 0 rgba(255,255,255,.9),0 0 0 2.5px var(--mc),0 0 20px 2px color-mix(in srgb,var(--mc) 40%,transparent)}}
  .today-num{font:800 22px/1 var(--round);color:color-mix(in srgb,var(--mc) 86%,black)}
  :global(#stage[data-theme=dark]) .today-num{color:#fff}
  .today-foot{display:flex;align-items:center;gap:5px;font:800 var(--t-xs)/1 var(--round);text-transform:uppercase;color:color-mix(in srgb,var(--mc) 86%,black)}
  :global(#stage[data-theme=dark]) .today-foot{color:var(--mc)}
  .live-dot{width:7px;height:7px;border-radius:50%;background:var(--mc);animation:relPulse 1.6s ease-out infinite}
  @keyframes relPulse{0%{box-shadow:0 0 0 0 color-mix(in srgb,var(--mc) 75%,transparent)}80%{box-shadow:0 0 0 8px transparent}100%{box-shadow:0 0 0 0 transparent}}

  .dcell.hit{padding:0;cursor:pointer;opacity:1;box-shadow:inset 0 1.5px 0 rgba(255,255,255,.72),0 0 0 2px color-mix(in srgb,var(--cc) 80%,white)}
  .dcell.hit.released{box-shadow:inset 0 1.5px 0 rgba(255,255,255,.72),0 0 0 2.5px var(--ok)}
  .dcell.hit.launch-today{box-shadow:inset 0 1.5px 0 rgba(255,255,255,.88),0 0 0 2.5px var(--warn),0 0 20px 2px color-mix(in srgb,var(--warn) 46%,transparent)}
  .dcell.hit.just-added{animation:relJustAdded 700ms var(--e-bounce)}
  @keyframes relJustAdded{0%{transform:scale(.6)}55%{transform:scale(1.14)}100%{transform:scale(1)}}
  .dcell.hit:hover,.dcell.hit.f{transform:scale(1.08) translateY(-2px);z-index:9;box-shadow:0 0 0 2.5px #fff,0 0 0 5px var(--cc),var(--sh-2)}

  .art-stack{position:absolute;inset:0;z-index:0;overflow:hidden;border-radius:inherit}
  .art-slide{position:absolute;inset:0;opacity:0;transform:scale(1.02);transition:opacity 700ms ease,transform 3.4s linear}
  .art-slide.on{opacity:1;transform:scale(1.12)}
  .cov-img{width:100%;height:100%;object-fit:cover;display:block}
  .cov-fallback{width:100%;height:100%}
  .art-gloss{position:absolute;inset:0;z-index:1;pointer-events:none;
    background:linear-gradient(180deg,rgba(255,255,255,.22) 0%,transparent 36%,rgba(10,14,24,.90) 100%)}
  .sheen{position:absolute;inset:0;z-index:3;pointer-events:none;overflow:hidden;border-radius:inherit}
  .sheen::after{content:'';position:absolute;top:-20%;bottom:-20%;left:-130%;width:60%;transform:skewX(-22deg);background:linear-gradient(90deg,transparent,rgba(255,255,255,.45),transparent)}
  .dcell.hit:hover .sheen::after,.dcell.hit.f .sheen::after{animation:relSheen 680ms var(--e-soft)}
  @keyframes relSheen{from{left:-90%}to{left:145%}}

  .sparkle{position:absolute;width:11px;height:11px;z-index:4;pointer-events:none;animation:relTwinkle 1.8s ease-in-out infinite}
  .sparkle.s1{left:12px;top:30px}
  .sparkle.s2{right:14px;top:34px;animation-delay:.7s}
  @keyframes relTwinkle{0%,100%{transform:scale(.4) rotate(0deg);opacity:.3}50%{transform:scale(1.25) rotate(45deg);opacity:1}}

  .hit-in{position:relative;z-index:2;height:100%;padding:6px 7px 9px;display:flex;flex-direction:column;justify-content:space-between;width:100%}
  .hit-in.has-multi{padding-bottom:13px}
  .hit-top{display:flex;justify-content:space-between;align-items:center;gap:3px;width:100%}
  .day-pill{height:20px;min-width:22px;padding:0 6px;border-radius:var(--r-pill);background:rgba(15,18,28,.78);color:#fff;font:800 var(--t-xs)/20px var(--round);text-align:center}
  .cd-pill{height:20px;padding:0 6px;border-radius:var(--r-pill);background:var(--cc);color:#fff;font:800 var(--t-xs)/20px var(--round);text-shadow:0 1px 1px rgba(0,0,0,.28)}
  .cd-pill.warn{background:var(--warn);color:var(--on-warn);text-shadow:none}
  .chk-dot{width:21px;height:21px;border-radius:50%;background:radial-gradient(120% 100% at 30% 20%,color-mix(in srgb,var(--ok) 65%,#fff),var(--ok) 60%,var(--ok-f));
    color:#fff;display:grid;place-items:center;box-shadow:inset 0 1px 0 rgba(255,255,255,.65)}
  .chk-dot :global(svg){width:13px;height:13px;stroke-width:3}
  .hit-title{font:800 var(--t-xs)/1.15 var(--round);color:#fff;text-shadow:0 1px 4px rgba(0,0,0,.88);display:-webkit-box;-webkit-line-clamp:2;line-clamp:2;-webkit-box-orient:vertical;overflow:hidden}

  .seg-bar{position:absolute;left:7px;right:7px;bottom:5px;z-index:4;display:flex;gap:4px;height:4px}
  .seg-f{flex:1;border-radius:4px;background:color-mix(in srgb,var(--sc) 36%,rgba(255,255,255,.22));overflow:hidden}
  .seg-f i{display:block;height:100%;width:100%;border-radius:4px;background:var(--sc);transform-origin:left;transform:scaleX(0)}
  .seg-f.done i{transform:scaleX(1);opacity:.78}
  .seg-f.active i{animation:relSegFill 3.4s linear forwards}
  @keyframes relSegFill{from{transform:scaleX(0)}to{transform:scaleX(1)}}

  /* Columna derecha dinámica */
  .right-col{display:flex;flex-direction:column;gap:var(--s-3);height:100%;min-height:0}
  .focus-panel{position:relative;flex:0 0 256px;--r:var(--r-l);--bw:8px;transition:flex var(--d-3) var(--e-soft)}
  .focus-panel.expanded{flex:1}
  .focus-panel .face{display:flex;flex-direction:column;justify-content:space-between;padding:14px;gap:var(--s-3);
    background:linear-gradient(155deg,color-mix(in srgb,var(--fc) 18%,var(--panel)),var(--panel) 58%)}
  .fp-cover-row{border:0;background:transparent;text-align:left;padding:0;cursor:pointer;display:grid;grid-template-columns:86px 1fr;gap:var(--s-3);align-items:center}
  .fp-poster{width:86px;aspect-ratio:2/3;border-radius:var(--r-s);overflow:hidden;flex:none;box-shadow:0 0 0 2px color-mix(in srgb,var(--fc) 75%,white),var(--sh-1);transition:transform var(--d-2) var(--e-bounce)}
  .fp-cover-row:hover .fp-poster{transform:scale(1.05)}
  .focus-panel.expanded .fp-cover-row{display:flex;flex-direction:column;align-items:center;text-align:center;flex:1;justify-content:center}
  .focus-panel.expanded .fp-poster{width:152px;border-radius:var(--r-m)}
  .focus-panel.expanded .fp-badges{justify-content:center}
  .fp-meta{min-width:0;display:flex;flex-direction:column;gap:6px}
  .fp-badges{display:flex;align-items:center;gap:6px;flex-wrap:wrap}
  .cat-tag{display:inline-flex;align-items:center;height:22px;padding:0 9px;border-radius:var(--r-pill);font:800 var(--t-xs)/1 var(--round);background:var(--fc);color:#fff;text-shadow:0 1px 1px rgba(0,0,0,.2)}
  .src-tag{display:inline-flex;align-items:center;height:22px;padding:0 9px;border-radius:var(--r-pill);font:700 var(--t-xs)/1 var(--round);background:var(--glass-chip);color:var(--ink-2);box-shadow:inset 0 0 0 1px var(--line)}
  .fp-meta h2{margin:0;font:800 var(--t-xl)/1.12 var(--round);color:var(--ink);display:-webkit-box;-webkit-line-clamp:2;line-clamp:2;-webkit-box-orient:vertical;overflow:hidden}
  .fp-meta p{margin:0;font:500 var(--t-s)/1.3 var(--round);color:var(--ink-2);display:-webkit-box;-webkit-line-clamp:2;line-clamp:2;-webkit-box-orient:vertical;overflow:hidden}

  /* C4 intuitivo + D1 disponible */
  .c4-box{padding:10px var(--s-3);border-radius:var(--r-m);background:var(--glass-in);box-shadow:inset 0 0 0 1px var(--line);display:flex;align-items:center;gap:var(--s-3);min-height:88px}
  .taco-sheet{width:58px;border-radius:var(--r-s);overflow:hidden;background:var(--face-hi);box-shadow:var(--sh-1);text-align:center;flex:none}
  .taco-h{background:var(--fc);color:#fff;font:800 var(--t-xs)/20px var(--round);text-transform:uppercase;text-shadow:0 1px 1px rgba(0,0,0,.22)}
  .taco-d{font:800 24px/36px var(--round);color:var(--ink)}
  .taco-right{flex:1;min-width:0;display:flex;flex-direction:column;gap:5px}
  .taco-top-row{display:flex;align-items:baseline;justify-content:space-between;gap:6px}
  .taco-right strong{font:800 24px/1 var(--round);color:var(--ink)}
  .prox-tag{font:800 var(--t-xs)/1 var(--round);color:var(--ink-2)}
  .prox-wrap{display:flex;flex-direction:column;gap:4px}
  .prox-segs{display:grid;grid-template-columns:repeat(10,1fr);gap:3px;height:7px}
  .prox-segs i{border-radius:3px;background:var(--line-2)}
  .prox-segs i.on{background:linear-gradient(90deg,var(--fc),var(--fc2))}
  .prox-ends{display:flex;justify-content:space-between;align-items:center;font:700 var(--t-xs)/1 var(--round);color:var(--ink-2)}
  .prox-ends b{color:var(--ink)}
  .d1-box{display:flex;align-items:center;gap:var(--s-3);width:100%}
  .chk-orb{width:52px;height:52px;border-radius:50%;display:grid;place-items:center;color:#fff;flex:none;
    background:radial-gradient(120% 100% at 30% 18%,color-mix(in srgb,var(--ok) 65%,#fff),var(--ok) 58%,var(--ok-f));
    box-shadow:inset 0 2px 0 rgba(255,255,255,.72)}
  .chk-orb :global(svg){width:24px;height:24px;stroke-width:3}
  .d1-title{font:800 var(--t-xl)/1.1 var(--round);display:block;color:var(--ink)}
  .d1-sub{font:700 var(--t-s)/1.25 var(--round);color:var(--ink-2)}
  .shift-inline{display:inline-flex;align-items:center;gap:4px;padding:2px 7px;border-radius:var(--r-pill);background:color-mix(in srgb,var(--warn) 24%,var(--face-hi));color:var(--ink);font:800 var(--t-xs)/1 var(--round)}
  .shift-inline s{opacity:.6}

  /* Estantería «Sin día fijo» (portadas 2:3) */
  .noday-panel{position:relative;flex:1;min-height:0;--r:var(--r-l);--bw:8px}
  .noday-panel .face{display:flex;flex-direction:column;padding:10px var(--s-3) var(--s-3);gap:var(--s-2)}
  .nd-head{display:flex;align-items:center;justify-content:space-between}
  .nd-head b{font:800 var(--t-m)/1 var(--round);color:var(--ink);display:flex;align-items:center;gap:7px}
  .nd-head b::before{content:'';width:4px;height:15px;border-radius:3px;background:var(--mc)}
  .nd-head small{font:700 var(--t-xs)/1 var(--round);color:var(--ink-2)}
  .nd-covers{flex:1;min-height:0;display:flex;gap:10px;align-items:center;overflow-x:auto;padding:4px 2px;scrollbar-width:none}
  .nd-cover{height:100%;max-height:166px;aspect-ratio:2/3;flex:none;border:0;padding:0;border-radius:var(--r-s);overflow:hidden;position:relative;cursor:pointer;
    box-shadow:0 0 0 2px color-mix(in srgb,var(--cc) 76%,white);transition:transform var(--d-2) var(--e-bounce)}
  .nd-cover:hover,.nd-cover.f{transform:scale(1.06) translateY(-2px);box-shadow:0 0 0 2.5px #fff,0 0 0 5px var(--cc)}
  .nd-cover-in{position:absolute;inset:0;z-index:2;padding:6px 7px;display:flex;flex-direction:column;justify-content:space-between;text-align:left}
  .nd-cat-dot{width:9px;height:9px;border-radius:50%;background:var(--cc);box-shadow:0 0 0 1.5px rgba(255,255,255,.85);align-self:flex-end}
  .nd-ttl{font:800 var(--t-xs)/1.12 var(--round);color:#fff;text-shadow:0 1px 4px rgba(0,0,0,.9);display:-webkit-box;-webkit-line-clamp:2;line-clamp:2;-webkit-box-orient:vertical;overflow:hidden}

  /* Mosaico anual 12 meses */
  .year-grid{flex:1;min-height:0;display:grid;grid-template-columns:repeat(4,1fr);grid-template-rows:repeat(3,1fr);gap:10px}
  .mcard{border:0;padding:0;border-radius:var(--r-m);overflow:hidden;display:flex;flex-direction:column;cursor:pointer;background:var(--panel);
    box-shadow:0 0 0 1.5px color-mix(in srgb,var(--c) 36%,var(--line)),var(--sh-1);transition:transform var(--d-2) var(--e-bounce);
    animation:relWaveIn 400ms var(--e-bounce) both;animation-delay:calc(var(--mi,0) * 28ms)}
  @keyframes relWaveIn{from{opacity:0;transform:scale(.88) translateY(12px)}to{opacity:1;transform:none}}
  .mcard:hover,.mcard.on{transform:scale(1.04);z-index:5;box-shadow:0 0 0 2.5px #fff,0 0 0 5px var(--c)}
  .mcard-h{height:28px;padding:0 10px;display:flex;align-items:center;justify-content:space-between;color:#fff;background:linear-gradient(110deg,var(--c),var(--c2))}
  .mcard-h b{font:800 var(--t-s)/1 var(--round);text-transform:uppercase}
  .mcard-h span{font:800 var(--t-xs)/1 var(--round);padding:2px 7px;border-radius:var(--r-pill);background:rgba(0,0,0,.24)}
  .mini-cal{flex:1;width:100%;min-height:0;padding:4px 8px 6px;display:grid;grid-template-columns:repeat(7,1fr);grid-template-rows:repeat(6,1fr);gap:2px;align-items:center;justify-items:center;overflow:hidden}
  .rel-md{width:24px;height:16px;border-radius:5px;display:grid;place-items:center;font:700 var(--t-xs)/1 var(--round);color:var(--ink-2)}
  .rel-md.is-empty{opacity:0}
  .rel-md.hit{background:var(--cc);color:#fff;font-weight:800}

  /* TBA covers 2:3 */
  .tba-face{padding:18px;gap:var(--s-3)}
  .tba-head{display:flex;justify-content:space-between;align-items:center}
  .tba-head b{font:800 var(--t-xl)/1 var(--round);color:var(--ink)}
  .tba-head span{font:500 var(--t-s)/1 var(--round);color:var(--ink-2)}
  .tba-grid{flex:1;min-height:0;display:flex;gap:var(--s-4);flex-wrap:wrap;align-content:start;overflow:auto}
  .tba-cover{width:148px;aspect-ratio:2/3;border:0;padding:0;border-radius:var(--r-m);overflow:hidden;position:relative;cursor:pointer;
    box-shadow:0 0 0 2px color-mix(in srgb,var(--cc) 76%,white);transition:transform var(--d-2) var(--e-bounce)}
  .tba-cover:hover{transform:scale(1.05) translateY(-3px)}
  .tba-in{position:absolute;inset:0;z-index:2;padding:10px;display:flex;flex-direction:column;justify-content:space-between;text-align:left;color:#fff}
  .tba-ttl{display:block;font:800 var(--t-m)/1.15 var(--round);text-shadow:0 1px 4px rgba(0,0,0,.85)}
  .tba-src{display:block;font:700 var(--t-xs)/1.2 var(--round);opacity:.9;margin-top:2px}

  /* Atajo E4 */
  .left-dock{position:absolute;left:var(--gut);bottom:calc((var(--band) - 38px)/2);display:flex;gap:10px;z-index:7}
  .jump-today{display:inline-flex;align-items:center;gap:8px;height:38px;padding:0 14px 0 8px;border:0;border-radius:var(--r-pill);cursor:pointer;font:800 var(--t-s)/1 var(--round);color:var(--ink)}
  .jump-dot{width:24px;height:24px;border-radius:50%;display:grid;place-items:center;color:#fff;background:var(--mc)}
  .jump-dot :global(svg){width:14px;height:14px}
  .jump-today em{font-style:normal;color:color-mix(in srgb,var(--mc) 85%,black)}
  :global(#stage[data-theme=dark]) .jump-today em{color:var(--mc)}

  /* Pantalla completa Descubrir y Eventos */
  .disc-screen{flex:1;min-height:0;display:flex;flex-direction:column;gap:var(--s-3)}
  .disc-bar{position:relative;height:60px;flex:none;--r:var(--r-l);--bw:8px}
  .disc-bar .face{display:flex;align-items:center;gap:10px;padding:0 14px}
  .disc-tabs{display:flex;gap:6px}
  .disc-tabs .chip{height:34px;font-size:var(--t-s)}
  .disc-tabs .chip.on{background:var(--cc);color:#fff}
  .disc-search{flex:1;height:38px;padding:0 14px;border:0;border-radius:var(--r-pill);background:var(--glass-in);box-shadow:inset 0 0 0 1px var(--line-2);font:500 var(--t-m)/1 var(--round);color:var(--ink);outline:none}
  .rel-mini-btn{height:36px;padding:0 14px;font-size:var(--t-s)}
  .disc-body{flex:1;min-height:0;display:grid;grid-template-columns:252px 1fr 346px;gap:var(--s-3)}
  .ev-rail,.disc-grid-panel,.trailer-panel,.disc-manual{position:relative;height:100%;--r:var(--r-l);--bw:8px}
  .ev-rail .face{display:flex;flex-direction:column;padding:var(--s-3);gap:8px;overflow:auto}
  .ev-kicker{font:800 var(--t-xs)/1 var(--round);text-transform:uppercase;letter-spacing:.06em;color:var(--ink-2);padding:2px 4px}
  .ev-btn{display:flex;flex-direction:column;gap:4px;padding:10px 12px;border-radius:var(--r-s);border:0;cursor:pointer;text-align:left;background:var(--glass-in);box-shadow:inset 0 0 0 1px var(--line);color:var(--ink);transition:transform var(--d-2) var(--e-bounce)}
  .ev-btn:hover{transform:translateX(2px)}
  .ev-btn.on{background:linear-gradient(120deg,var(--ec),color-mix(in srgb,var(--ec) 72%,black));color:#fff;text-shadow:0 1px 2px rgba(0,0,0,.22)}
  .ev-btn b{font:800 var(--t-m)/1.15 var(--round)}
  .ev-btn small{font:700 var(--t-xs)/1 var(--round);opacity:.85}
  .igdb-tip{margin-top:auto;padding:10px;display:flex;flex-direction:column;gap:4px}
  .igdb-tip b{font:800 var(--t-xs)/1.2 var(--round);color:var(--ink)}
  .igdb-tip small{font:500 var(--t-xs)/1.3 var(--round);color:var(--ink-2)}

  .disc-grid-panel .face{display:flex;flex-direction:column;padding:var(--s-3) 14px;gap:10px}
  .dg-head{display:flex;align-items:center;justify-content:space-between}
  .dg-head b{font:800 var(--t-l)/1 var(--round);color:var(--ink)}
  .dg-head small{font:700 var(--t-xs)/1 var(--round);color:var(--ink-2)}
  .cover-grid{flex:1;min-height:0;display:grid;grid-template-columns:repeat(4,1fr);gap:var(--s-3);overflow:auto;padding:4px 2px;align-content:start}
  .d-cover{aspect-ratio:2/3;border:0;padding:0;border-radius:var(--r-s);overflow:hidden;position:relative;cursor:pointer;box-shadow:0 0 0 2px color-mix(in srgb,var(--cc) 70%,white);transition:transform var(--d-2) var(--e-bounce)}
  .d-cover:hover,.d-cover.f{transform:scale(1.05) translateY(-2px);z-index:5;box-shadow:0 0 0 2.5px #fff,0 0 0 5px var(--cc)}
  .d-cover-in{position:absolute;inset:0;z-index:2;padding:7px;display:flex;flex-direction:column;justify-content:space-between;text-align:left}

  .trailer-panel .face{display:flex;flex-direction:column;padding:var(--s-3);gap:10px;justify-content:space-between}
  .tr-wrap{display:flex;flex-direction:column;gap:10px}
  .tr-player{height:178px;border-radius:var(--r-m);overflow:hidden;position:relative;box-shadow:0 0 0 2px color-mix(in srgb,var(--fc) 68%,white)}
  .tr-video{width:100%;height:100%;object-fit:cover;background:#000}
  .tr-play-overlay{position:absolute;inset:0;z-index:2;border:0;cursor:pointer;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:8px;background:rgba(10,14,24,.36)}
  .tr-play-btn{width:52px;height:52px;border-radius:50%;display:grid;place-items:center;color:#fff;background:rgba(15,18,28,.80);box-shadow:0 0 0 2px rgba(255,255,255,.75)}
  .tr-play-btn :global(svg){width:24px;height:24px}
  .tr-title{margin:0;font:800 var(--t-xl)/1.15 var(--round);color:var(--ink)}
  .tr-desc{margin:0;font:500 var(--t-s)/1.35 var(--round);color:var(--ink-2);display:-webkit-box;-webkit-line-clamp:5;line-clamp:5;-webkit-box-orient:vertical;overflow:hidden}
  .trailer-panel .b-main{width:100%;justify-content:center}
  .b-main.done{background:linear-gradient(115deg,var(--ok),var(--ok-f))}

  .disc-manual .face{padding:var(--s-5);display:flex;flex-direction:column;gap:var(--s-3);align-items:center;justify-content:center}
  .disc-manual h2{margin:0;font:800 var(--t-2xl)/1.2 var(--round);color:var(--ink)}
  .disc-sub{margin:0;max-width:520px;text-align:center;color:var(--ink-2);font:500 var(--t-m)/1.35 var(--round)}
  .man-form{width:100%;max-width:680px;display:grid;grid-template-columns:1fr 1fr;gap:var(--s-3);padding:var(--s-4);border-radius:var(--r-m);background:var(--glass-in);box-shadow:inset 0 0 0 1px var(--line)}
  .man-actions{display:flex;gap:var(--s-3);justify-content:flex-end}

  /* Modal escaparate (A) */
  .det-scrim{display:grid;place-items:center}
  .det-modal{position:relative;width:960px;height:540px}
  .det-modal .face{display:flex;flex-direction:column;padding:18px 22px;gap:var(--s-3)}
  .mhead{display:flex;align-items:center;justify-content:space-between;gap:var(--s-3)}
  .mhead h2{margin:0;font:800 24px/1.15 var(--round);color:var(--ink)}
  .mhead-r{display:flex;align-items:center;gap:var(--s-2)}
  .icon-pill{width:38px;height:38px;border:0;border-radius:50%;display:grid;place-items:center;cursor:pointer;color:var(--ink)}
  .icon-pill :global(svg){width:20px;height:20px}
  .icon-pill.on{background:var(--mc);color:#fff}
  .day-tabs{display:flex;gap:var(--s-2);flex-wrap:wrap}
  .day-tabs .chip.on{background:var(--cc);color:#fff}

  .det-showcase{flex:1;min-height:0;display:grid;grid-template-columns:316px 1fr;gap:18px}
  .det-left{display:flex;flex-direction:column;gap:var(--s-3);justify-content:space-between;min-height:0}
  .det-top-card{display:grid;grid-template-columns:112px 1fr;gap:var(--s-3);align-items:center}
  .det-poster{width:112px;aspect-ratio:2/3;border-radius:var(--r-s);overflow:hidden;box-shadow:0 0 0 2px color-mix(in srgb,var(--fc) 75%,white),var(--sh-1)}
  .det-info{min-width:0;display:flex;flex-direction:column;gap:6px}
  .det-info h3{margin:0;font:800 18px/1.15 var(--round);color:var(--ink)}
  .det-info p{margin:0;font:500 var(--t-s)/1.3 var(--round);color:var(--ink-2)}
  .det-note-box{padding:10px var(--s-3);border-radius:var(--r-s);background:var(--glass-in);box-shadow:inset 0 0 0 1px var(--line);font:500 var(--t-s)/1.35 var(--round);color:var(--ink-2);overflow:auto}
  .det-note-box b{display:block;font:800 var(--t-xs)/1 var(--round);text-transform:uppercase;color:var(--ink);margin-bottom:4px}

  .det-media{display:flex;flex-direction:column;gap:10px;min-height:0}
  .media-stage{flex:1;min-height:0;border-radius:var(--r-m);overflow:hidden;position:relative;background:var(--glass-in);box-shadow:0 0 0 2px color-mix(in srgb,var(--fc) 55%,var(--line))}
  .media-caption{position:absolute;left:12px;bottom:10px;z-index:3;padding:5px 12px;border-radius:var(--r-pill);background:rgba(12,16,26,.76);color:#fff;font:700 var(--t-xs)/1 var(--round)}
  .media-thumbs{display:grid;grid-template-columns:repeat(4,1fr);gap:var(--s-2);height:76px;flex:none}
  .mthumb{border:0;padding:0;border-radius:var(--r-s);overflow:hidden;position:relative;cursor:pointer;background:transparent;box-shadow:0 0 0 1.5px var(--line)}
  .mthumb.on{box-shadow:0 0 0 2.5px #fff,0 0 0 5px var(--fc)}
  .mthumb-lbl{position:absolute;left:6px;bottom:5px;z-index:2;padding:2px 7px;border-radius:var(--r-pill);background:rgba(12,16,26,.78);color:#fff;font:800 var(--t-xs)/1.1 var(--round)}

  .det-cfg{flex:1;display:flex;flex-direction:column;gap:var(--s-3);justify-content:space-between}
  .det-edit{display:grid;grid-template-columns:1fr 1fr;gap:var(--s-3);padding:var(--s-4);border-radius:var(--r-m);background:var(--glass-in);box-shadow:inset 0 0 0 1px var(--line)}
  .field{display:flex;flex-direction:column;gap:5px}
  .field.span2{grid-column:1 / -1}
  .field span{font:800 var(--t-xs)/1 var(--round);text-transform:uppercase;color:var(--ink-2)}
  .field input,.field select{height:40px;padding:0 12px;border:0;border-radius:var(--r-s);background:var(--face-hi);color:var(--ink);box-shadow:inset 0 0 0 1px var(--line-2);font:700 var(--t-m)/1 var(--round);outline:none}
  .det-actions{display:flex;flex-wrap:wrap;gap:10px;align-items:center}
  .b-danger{background:var(--bad-f);color:#fff}
  .ribbon-acts{display:flex;align-items:center;gap:8px;flex:none}
  .wl-link-btn{height:40px;padding:0 13px;display:inline-flex;align-items:center;gap:6px;font-size:var(--t-s)}
  .wl-link-btn :global(svg){width:15px;height:15px;color:var(--arc-violeta)}
  .det-wish-acts{display:flex;flex-wrap:wrap;gap:8px;align-items:center;flex:none}
  .det-pending-btn{flex:1;justify-content:center;height:38px;font-size:var(--t-s);padding:0 14px}
  .det-pending-btn :global(svg){width:15px;height:15px}
  .det-sec-btn{height:34px;padding:0 12px;font-size:var(--t-s);display:inline-flex;align-items:center;gap:6px}
  .det-sec-btn :global(svg){width:14px;height:14px}
</style>
