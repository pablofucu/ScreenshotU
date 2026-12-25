<script lang="ts">
  import { onMount } from 'svelte';
  import TopBar from '../components/TopBar.svelte';
  import Hints from '../components/Hints.svelte';
  import { ICON, ic, tileIcon } from '../lib/icons';
  import {
    MONTHS_FULL,
    MONTHS_SHORT,
    REL_CATS,
    WISH_PLATS,
    WISH_PLAT_MAP,
    WISH_SORTS,
    closeness,
    closeReleaseDetail,
    coverSrc,
    cycleWishSort,
    daysUntil,
    ensureReleasesLoaded,
    ensureWishSelection,
    fmtPillDate,
    fmtReleaseDate,
    isDirectVideo,
    isUpcomingRelease,
    jumpToCalendarFromWish,
    nudgeWishItem,
    openDiscover,
    openReleaseDetail,
    openTrailerUrl,
    reconcileWishlistWithLibrary,
    refreshReleases,
    relState,
    removeFromWishlist,
    removeRelease,
    sendWishToPending,
    sourceLabel,
    storeUrlFor,
    toggleWishGrab,
    updateRelease,
    wishlistForPlat,
  } from '../lib/releases.svelte';
  import { openReleases } from '../lib/controller.svelte';
  import type { ReleaseCat, ReleaseItem } from '../lib/types';

  onMount(() => {
    void ensureReleasesLoaded().then(() => {
      ensureWishSelection();
      void reconcileWishlistWithLibrary();
      if (relState.items.length) void refreshReleases(false);
    });
  });

  const now = $derived(new Date());

  const rows = $derived(
    WISH_PLATS.map((p) => ({
      plat: p,
      items: wishlistForPlat(p.id),
    })).filter((r) => r.items.length > 0),
  );

  const selected = $derived.by((): ReleaseItem | null => {
    const byId = relState.items.find((x) => x.inWishlist && x.id === relState.wishSelectedId);
    if (byId) return byId;
    return rows[0]?.items[0] ?? null;
  });

  const activePlat = $derived(WISH_PLAT_MAP[selected?.cat ?? rows[0]?.plat.id ?? 'switch']);
  const selUpcoming = $derived(selected ? isUpcomingRelease(selected, now) : false);
  const sortMeta = $derived(WISH_SORTS.find((s) => s.id === relState.wishSort) ?? WISH_SORTS[0]);
  const isGrabbing = $derived(relState.wishGrabbingId !== null);

  // Limpia el destello de portada recién movida tras su animación.
  $effect(() => {
    const moved = relState.wishJustMovedId;
    if (!moved) return;
    const t = setTimeout(() => {
      if (relState.wishJustMovedId === moved) relState.wishJustMovedId = null;
    }, 520);
    return () => clearTimeout(t);
  });

  // Formulario de ajustes dentro de la ficha (Start / engranaje)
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

  function coverFallbackStyle(title: string, catColor: string) {
    const h = title.split('').reduce((a, ch) => (a * 31 + ch.charCodeAt(0)) % 360, 0);
    return `background:linear-gradient(145deg,color-mix(in srgb,${catColor} 78%,hsl(${h} 60% 35%)),color-mix(in srgb,${catColor} 32%,hsl(${(h + 45) % 360} 45% 18%)))`;
  }

  function scrollIntoRail(node: HTMLElement, active: boolean) {
    if (active) node.scrollIntoView({ behavior: 'smooth', inline: 'nearest', block: 'nearest' });
    return {
      update(nextActive: boolean) {
        if (nextActive) node.scrollIntoView({ behavior: 'smooth', inline: 'nearest', block: 'nearest' });
      },
    };
  }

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
    if (isGrabbing) {
      return [
        ['←/→', 'Mover', 'left'],
        ['A', 'Soltar', 'a'],
        ['B', 'Cancelar', 'b'],
      ];
    }
    return [
      ['A', 'Ficha', 'a'],
      ['X', 'Ordenar', 'x'],
      ['Y', 'Descubrir', 'y'],
      ['View', sortMeta.label, 'view'],
      ['Start', 'Calendario', 'menu'],
      ['B', 'Volver', 'b'],
    ];
  });
</script>

<div class="wl-root" style="--ac:{activePlat.color};--ac2:{activePlat.c2}">
  <div class="wl-wash" aria-hidden="true"></div>
  <TopBar crumbs={['Inicio', 'Deseados']} pad />

  <!-- Conmutador Calendario | Deseados + Orden + Descubrir (encajado entre migas y reloj) -->
  <div class="wl-top-controls">
    <div class="mode-sw pill" role="tablist" aria-label="Espacio de lanzamientos">
      <button
        type="button"
        role="tab"
        aria-selected="false"
        class="ms-btn"
        onclick={() => {
          if (selected) jumpToCalendarFromWish(selected);
          else openReleases();
        }}
      >
        {@html ICON.calendar}
        <span>Calendario</span>
      </button>
      <button type="button" role="tab" aria-selected="true" class="ms-btn on">
        {@html ICON.heart}
        <span>Deseados</span>
      </button>
    </div>

    <button
      type="button"
      class="sort-pill pill"
      class:custom={relState.wishSort === 'custom'}
      title="Cambiar orden dentro de cada plataforma (View)"
      onclick={cycleWishSort}
    >
      {@html ic('<path d="M4 7h12M4 12h9M4 17h6M18 7v10m0 0l-2.5-2.5M18 17l2.5-2.5"/>', ' class="ic s"')}
      <span>{sortMeta.label}</span>
    </button>

    <button type="button" class="b-main wl-add-btn" onclick={() => openDiscover('wishlist')}>
      {@html ICON.plus}
      <span>Descubrir</span>
    </button>
  </div>

  <!-- 4 Vitrinas por plataforma (ancho completo 1232 px) -->
  <div class="wl-content">
    {#if !rows.length}
      <div class="glass wl-empty-wrap">
        <div class="face">
          <div class="empty">
            {@html ICON.heart}
            <h3>Tu lista de deseados está vacía</h3>
            <p>Añade juegos desde Descubrir o desde el calendario de lanzamientos. Al pasar un juego a tu biblioteca se marcará automáticamente como Pendiente.</p>
            <button type="button" class="b-main" onclick={() => openDiscover('wishlist')}>
              {@html ICON.plus}
              Descubrir juegos
            </button>
          </div>
        </div>
      </div>
    {:else}
      <div class="vitrinas" class:compact={rows.length === 4} class:spacious={rows.length <= 2}>
        {#each rows as row, rIdx (row.plat.id)}
          {@const p = row.plat}
          {@const isAct = selected?.cat === p.id}
          <section
            class="glass vitrina"
            class:is-act={isAct}
            class:is-gold={p.id === 'vn'}
            style="--vc:{p.color};--vc2:{p.c2};--vc-ink:{p.ink};--ri:{rIdx}"
            aria-label={p.name}
          >
            <div class="v-glow" aria-hidden="true"></div>
            <div class="face v-face">
              <!-- Columna izquierda: baldosa real con animaciones Wii U de app.css -->
              <button
                type="button"
                class="v-left"
                onclick={() => {
                  if (row.items[0] && selected?.cat !== p.id) {
                    relState.wishGrabbingId = null;
                    relState.wishSelectedId = row.items[0].id;
                  }
                }}
              >
                <div class="v-tile" class:is-act={isAct} class:gold={p.id === 'vn'}>
                  <div class="v-tile-face">{@html tileIcon(p.id, `wl-${p.id}`)}</div>
                </div>
                <div class="v-meta">
                  <b class="v-name">{p.name}</b>
                  <small class="v-count">
                    {row.items.length} {row.items.length === 1 ? 'deseado' : 'deseados'}
                  </small>
                </div>
              </button>

              <!-- Carril horizontal de portadas 2:3 sin recorte vertical -->
              <div class="v-rail">
                {#each row.items as it, idx (it.id)}
                  {@const isFocused = selected?.id === it.id}
                  {@const isGrab = relState.wishGrabbingId === it.id}
                  {@const isMoved = relState.wishJustMovedId === it.id}
                  {@const upcoming = isUpcomingRelease(it, now)}
                  {@const src = coverSrc(it)}
                  <div
                    class="w-slot"
                    class:is-focused={isFocused}
                    class:is-grab={isGrab}
                    use:scrollIntoRail={isFocused}
                  >
                    {#if isGrab && idx > 0}
                      <button
                        type="button"
                        class="nudge-btn left"
                        aria-label="Mover a la izquierda"
                        onclick={(e) => {
                          e.stopPropagation();
                          void nudgeWishItem(it.id, -1);
                        }}
                      >{@html ICON.chevL}</button>
                    {/if}

                    <button
                      type="button"
                      class="w-card"
                      class:f={isFocused}
                      class:grabbing={isGrab}
                      class:just-moved={isMoved}
                      style="--stagger:{idx % 8}"
                      onmouseenter={() => {
                        if (!isGrabbing) relState.wishSelectedId = it.id;
                      }}
                      onclick={() => {
                        if (isGrab) {
                          toggleWishGrab();
                          return;
                        }
                        if (isGrabbing) {
                          relState.wishGrabbingId = null;
                        }
                        relState.wishSelectedId = it.id;
                        openReleaseDetail([it.id], it.id);
                      }}
                    >
                      {#if src}
                        <img class="cov-img" src={src} alt={it.title} loading="lazy" />
                      {:else}
                        <div class="cov-fallback" style={coverFallbackStyle(it.title, p.color)}></div>
                      {/if}
                      <div class="art-gloss"></div>
                      <div class="sheen"></div>

                      <div class="w-top">
                        {#if isGrab}
                          <span class="rank-pill">#{idx + 1}</span>
                        {:else}
                          <span></span>
                        {/if}
                        {#if upcoming}
                          <span class="date-pill">
                            <i class="dp-dot" aria-hidden="true"></i>
                            {fmtPillDate(it)}
                          </span>
                        {/if}
                      </div>

                      <div class="w-foot">
                        <div class="w-ttl">{it.title}</div>
                      </div>
                    </button>

                    {#if isGrab && idx < row.items.length - 1}
                      <button
                        type="button"
                        class="nudge-btn right"
                        aria-label="Mover a la derecha"
                        onclick={(e) => {
                          e.stopPropagation();
                          void nudgeWishItem(it.id, 1);
                        }}
                      >{@html ICON.chevR}</button>
                    {/if}
                  </div>
                {/each}
              </div>
            </div>
          </section>
        {/each}
      </div>
    {/if}
  </div>

  <!-- Píldora viva inferior izquierda -->
  {#if selected}
    <div class="left-dock">
      {#if isGrabbing}
        <button type="button" class="live-pill pill grab-mode" onclick={toggleWishGrab}>
          <span class="lp-ic">{@html ICON.move}</span>
          <span>Reordenando <em>{selected.title}</em> · pulsa para soltar</span>
        </button>
      {:else if selUpcoming}
        <button
          type="button"
          class="live-pill pill"
          onclick={() => jumpToCalendarFromWish(selected)}
        >
          <span class="lp-ic">{@html ICON.calendar}</span>
          <span>Ver en calendario · <em>{fmtReleaseDate(selected)}</em></span>
        </button>
      {:else}
        <button
          type="button"
          class="live-pill pill pending-act"
          onclick={() => void sendWishToPending(selected.id)}
        >
          <span class="lp-ic">{@html ICON.check}</span>
          <span>Pasar a Pendiente · <em>{activePlat.name}</em></span>
        </button>
      {/if}
    </div>
  {/if}

  <!-- Modal escaparate compartido (A): Portada + Tráiler + Capturas + Pasar a Pendiente + Ver en calendario -->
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
                aria-label="Ajustes del título"
                onclick={() => {
                  relState.detailMode = relState.detailMode === 'cfg' ? 'showcase' : 'cfg';
                  relState.detailPlaying = false;
                }}
              >{@html ICON.gear}</button>
              <button type="button" class="b-soft pill" onclick={closeReleaseDetail}>Cerrar</button>
            </div>
          </div>

          {#if relState.detailMode === 'cfg'}
            <div class="det-cfg">
              <div class="det-edit">
                <label class="field">
                  <span>Plataforma</span>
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
                <div class="det-danger-group">
                  <button type="button" class="b-soft pill" onclick={() => void removeFromWishlist(detailItem.id)}>Quitar de Deseados</button>
                  <button type="button" class="b-soft b-danger" onclick={() => void removeRelease(detailItem.id)}>Eliminar de ambos</button>
                </div>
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
                  <button
                    type="button"
                    class="b-main det-pending-btn"
                    onclick={() => void sendWishToPending(detailItem.id)}
                  >
                    {@html ICON.check}
                    Pasar a Pendiente
                  </button>
                  <button
                    type="button"
                    class="b-soft pill det-sec-btn"
                    onclick={() => {
                      closeReleaseDetail();
                      jumpToCalendarFromWish(detailItem);
                    }}
                  >
                    {@html ICON.calendar}
                    Calendario
                  </button>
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
  .wl-root{position:absolute;inset:0}
  .wl-wash{position:absolute;inset:0;pointer-events:none;z-index:0;transition:background var(--d-3) var(--e-soft);
    background:
      radial-gradient(ellipse 68% 58% at 12% 10%,color-mix(in srgb,var(--ac) 24%,transparent),transparent 72%),
      radial-gradient(ellipse 64% 58% at 90% 18%,color-mix(in srgb,var(--ac2) 20%,transparent),transparent 72%),
      radial-gradient(ellipse 72% 52% at 50% 104%,color-mix(in srgb,var(--ac) 16%,transparent),transparent 70%)}

  /* Controles de cabecera entre las migas y el reloj */
  .wl-top-controls{position:absolute;left:358px;top:24px;display:flex;align-items:center;gap:8px;z-index:7}
  .mode-sw{display:inline-flex;align-items:center;gap:3px;height:36px;padding:3px;border-radius:var(--r-pill)}
  .ms-btn{height:30px;padding:0 12px;border:0;border-radius:var(--r-pill);background:transparent;color:var(--ink-2);
    display:inline-flex;align-items:center;gap:6px;font:700 var(--t-s)/1 var(--round);cursor:pointer;
    transition:transform var(--d-2) var(--e-bounce),background var(--d-2) var(--e-soft),color var(--d-2) var(--e-soft)}
  .ms-btn :global(svg){width:14px;height:14px}
  .ms-btn:hover{color:var(--ink)}
  .ms-btn.on{color:var(--on);background:linear-gradient(180deg,color-mix(in srgb,var(--ac) 65%,white),var(--ac));
    box-shadow:inset 0 1px 0 rgba(255,255,255,.55),0 4px 10px -4px color-mix(in srgb,var(--ac) 65%,black);
    text-shadow:0 1px 1px rgba(0,0,0,.22)}
  .sort-pill{height:36px;padding:0 13px;border:0;border-radius:var(--r-pill);display:inline-flex;align-items:center;gap:6px;
    font:700 var(--t-s)/1 var(--round);color:var(--ink);cursor:pointer;
    transition:transform var(--d-2) var(--e-bounce),box-shadow var(--d-2) var(--e-soft)}
  .sort-pill:hover{transform:scale(1.04);box-shadow:var(--ring)}
  .sort-pill.custom{color:color-mix(in srgb,var(--ac) 80%,black)}
  :global(#stage[data-theme=dark]) .sort-pill.custom{color:color-mix(in srgb,var(--ac) 75%,white)}
  .wl-add-btn{height:36px;padding:0 16px;font-size:var(--t-s);border-radius:var(--r-pill)}
  .wl-add-btn :global(svg){width:15px;height:15px}

  /* Área de las 4 vitrinas (1232 × 562 px) */
  .wl-content{position:absolute;left:var(--gut);right:var(--gut);top:82px;height:562px;z-index:3;display:flex;flex-direction:column}
  .wl-empty-wrap{flex:1;position:relative;--r:var(--r-l);--bw:10px}
  .wl-empty-wrap .face{display:grid;place-items:center}

  .vitrinas{flex:1;min-height:0;display:flex;flex-direction:column;gap:10px}
  .vitrina{position:relative;flex:0.87 1 0;min-height:0;--r:24px;--bw:6px;overflow:visible;
    transition:flex 420ms var(--e-bounce),box-shadow var(--d-3) var(--e-soft),transform var(--d-2) var(--e-soft);
    animation:vitrinaIn 360ms var(--e-bounce) calc(var(--ri, 0) * 55ms) both}
  .vitrina.is-act{flex:1.38 1 0;z-index:4}
  .vitrinas.spacious .vitrina{flex:1 1 0}
  .vitrinas.spacious .vitrina.is-act{flex:1.3 1 0}

  .v-glow{position:absolute;inset:0;border-radius:inherit;pointer-events:none;opacity:0;z-index:0;
    transition:opacity var(--d-3) var(--e-soft);
    background:linear-gradient(165deg,rgba(255,255,255,.9) 0%,color-mix(in srgb,var(--vc) 24%,white) 48%,color-mix(in srgb,var(--vc2) 40%,white) 100%);
    box-shadow:inset 0 1.5px 0 rgba(255,255,255,.95),0 0 0 1.5px color-mix(in srgb,var(--vc) 55%,white),0 0 26px -2px color-mix(in srgb,var(--vc) 42%,transparent),0 18px 28px -16px color-mix(in srgb,var(--vc) 55%,black)}
  :global(#stage[data-theme=dark]) .v-glow{
    background:linear-gradient(165deg,color-mix(in srgb,var(--vc) 32%,rgba(44,48,60,.85)) 0%,color-mix(in srgb,var(--vc2) 22%,rgba(26,29,38,.9)) 100%);
    box-shadow:inset 0 1.5px 0 color-mix(in srgb,var(--vc) 60%,white),0 0 0 1.5px color-mix(in srgb,var(--vc) 65%,white),0 0 30px -2px color-mix(in srgb,var(--vc) 55%,transparent),0 20px 30px -16px rgba(0,0,0,.8)}
  .vitrina.is-act > .v-glow{opacity:1}

  .v-face{display:flex;align-items:stretch;gap:0;overflow:visible !important;
    background:linear-gradient(96deg,color-mix(in srgb,var(--vc) 13%,var(--panel)) 0%,var(--panel) 32%,color-mix(in srgb,var(--vc2) 7%,var(--panel)) 100%);
    transition:background var(--d-3) var(--e-soft)}
  .vitrina.is-act .v-face{
    background:linear-gradient(96deg,color-mix(in srgb,var(--vc) 20%,var(--panel)) 0%,color-mix(in srgb,var(--panel) 94%,var(--vc)) 46%,color-mix(in srgb,var(--vc2) 13%,var(--panel)) 100%)}

  /* Columna izquierda de plataforma con baldosa real */
  .v-left{width:184px;flex:none;border:0;background:transparent;padding:0 14px 0 16px;
    display:flex;align-items:center;gap:12px;text-align:left;cursor:pointer;position:relative}
  .v-left::after{content:'';position:absolute;right:0;top:16%;bottom:16%;width:1px;
    background:linear-gradient(180deg,transparent,color-mix(in srgb,var(--vc) 32%,var(--line)),transparent)}

  .v-tile{width:50px;height:50px;flex:none;border-radius:15px;padding:4px;box-sizing:border-box;
    background:linear-gradient(165deg,var(--glass-top),var(--glass-mid) 50%,var(--glass-bot));
    box-shadow:inset 0 1px 0 var(--hl),0 8px 16px -8px color-mix(in srgb,var(--vc) 60%,black);
    transition:width 360ms var(--e-bounce),height 360ms var(--e-bounce),transform 360ms var(--e-bounce),box-shadow var(--d-3) var(--e-soft)}
  .v-tile.is-act{width:62px;height:62px;border-radius:18px;transform:scale(1.04);
    box-shadow:inset 0 1.5px 0 rgba(255,255,255,.95),0 0 0 1.5px color-mix(in srgb,var(--vc) 60%,white),0 10px 22px -8px color-mix(in srgb,var(--vc) 72%,black)}
  .v-tile-face{width:100%;height:100%;border-radius:11px;display:grid;place-items:center;overflow:hidden;
    background:radial-gradient(125% 105% at 28% 12%,color-mix(in srgb,var(--vc) 26%,#ffffff) 0%,var(--vc) 62%,color-mix(in srgb,var(--vc) 76%,black) 100%);
    box-shadow:inset 0 1px 0 rgba(255,255,255,.45)}
  .v-tile.is-act .v-tile-face{border-radius:13px}
  .v-tile.gold .v-tile-face{background:radial-gradient(125% 105% at 28% 12%,#fff099 0%,var(--arc-amarillo) 62%,#b67900 100%)}
  .v-tile :global(svg){width:74%;height:74%;overflow:visible;filter:drop-shadow(0 2px 4px rgba(0,0,0,.22))}
  .v-tile.gold :global(svg){filter:drop-shadow(0 2px 5px rgba(95,55,0,.45))}

  /* Animaciones nativas Wii U de app.css al activar la plataforma */
  .v-tile.is-act :global(.sw-l){animation:swLeftClick 460ms var(--e-bounce)}
  .v-tile.is-act :global(.sw-r){animation:swRightClick 460ms var(--e-bounce)}
  .v-tile.is-act :global(.pc-glare){animation:pcGlareSweep 620ms var(--e-soft)}
  .v-tile.is-act :global(.pc-mon){animation:pcMonWake 420ms var(--e-bounce)}
  .v-tile.is-act :global(.pc-led){animation:pcLedFlash 520ms ease-out}
  .v-tile.is-act :global(.vn-saber){animation:vnPopOut 440ms var(--e-bounce)}
  .v-tile.is-act :global(.vn-line1){animation:vnType1 360ms var(--e-soft)}
  .v-tile.is-act :global(.vn-line2){animation:vnType2 420ms var(--e-soft)}
  .v-tile.is-act :global(.vn-tri){animation:vnTriBob 460ms var(--e-bounce) 120ms}
  .v-tile.is-act :global(.jvn-gear){animation:jvnGearTick 520ms var(--e-bounce)}
  .v-tile.is-act :global(.jvn-kanji){animation:jvnNixieGlow 540ms ease-in-out}
  .v-tile.is-act :global(.jvn-crt-tri){animation:vnTriBob 460ms ease-in-out}

  .v-meta{min-width:0;display:flex;flex-direction:column;gap:3px}
  .v-name{font:800 var(--t-m)/1.12 var(--round);color:var(--ink);transition:color var(--d-2) var(--e-soft)}
  .vitrina.is-act .v-name{color:var(--vc-ink)}
  :global(#stage[data-theme=dark]) .vitrina.is-act .v-name{color:color-mix(in srgb,var(--vc) 76%,white)}
  .v-count{font:700 var(--t-xs)/1 var(--round);color:var(--ink-2)}

  /* Carril horizontal sin recorte vertical */
  .v-rail{flex:1;min-width:0;display:flex;align-items:center;gap:14px;padding:12px 20px;
    overflow-x:auto;overflow-y:visible;scrollbar-width:none}
  .v-rail::-webkit-scrollbar{display:none}

  .w-slot{position:relative;height:100%;aspect-ratio:2/3;flex:none;display:flex;align-items:center;justify-content:center}
  .w-slot.is-focused{z-index:6}
  .w-slot.is-grab{z-index:10}

  .w-card{position:relative;width:100%;height:100%;border:0;padding:0;border-radius:12px;overflow:hidden;cursor:pointer;
    text-align:left;background:var(--face);
    box-shadow:0 4px 10px -4px rgba(20,26,40,.35),inset 0 0 0 1px rgba(255,255,255,.32);
    transition:transform 280ms var(--e-bounce),box-shadow 260ms var(--e-soft),filter 220ms var(--e-soft);
    animation:cardPop 340ms var(--e-bounce) calc(var(--stagger, 0) * 35ms) both}
  .w-card:hover,.w-card.f{transform:translateY(-4px) scale(1.09);
    box-shadow:0 0 0 2.5px #fff,0 0 0 5px var(--vc),0 14px 24px -10px color-mix(in srgb,var(--vc) 75%,black)}
  .w-card.grabbing{transform:translateY(-7px) scale(1.12);animation:grabFloat 1.5s ease-in-out infinite;
    box-shadow:0 0 0 2.5px #fff,0 0 0 5.5px var(--vc),0 20px 30px -10px color-mix(in srgb,var(--vc) 85%,black)}
  .w-card.just-moved{animation:dropSettle 420ms var(--e-bounce)}

  .cov-img,.cov-fallback{position:absolute;inset:0;width:100%;height:100%;object-fit:cover;display:block}
  .art-gloss{position:absolute;inset:0;pointer-events:none;
    background:linear-gradient(180deg,rgba(255,255,255,.26) 0%,transparent 26%,rgba(12,16,26,.12) 56%,rgba(10,14,24,.88) 100%)}
  .sheen{position:absolute;inset:-20%;pointer-events:none;opacity:0;
    background:linear-gradient(115deg,transparent 35%,rgba(255,255,255,.46) 50%,transparent 65%);
    transform:translateX(-110%)}
  .w-card.f .sheen{opacity:1;animation:sheenSweep 760ms var(--e-soft)}

  /* Zona superior de portada: SOLO píldora blanca porcelana con texto en color de plataforma para futuros (sin ticks verdes) */
  .w-top{position:absolute;top:5px;left:5px;right:5px;display:flex;align-items:center;justify-content:space-between;gap:4px;pointer-events:none;z-index:2}
  .date-pill{display:inline-flex;align-items:center;gap:4px;height:18px;padding:0 7px;border-radius:var(--r-pill);
    background:linear-gradient(180deg,#ffffff 0%,#f0f4fa 100%);
    color:var(--vc-ink);
    font:800 10px/1 var(--round);letter-spacing:.01em;font-variant-numeric:tabular-nums;white-space:nowrap;
    box-shadow:0 2px 7px rgba(10,16,28,.32),inset 0 1px 0 #ffffff,0 0 0 1px color-mix(in srgb,var(--vc) 32%,rgba(255,255,255,.9))}
  .dp-dot{width:5px;height:5px;border-radius:50%;background:var(--vc);flex:none}
  .rank-pill{display:inline-flex;align-items:center;justify-content:center;height:18px;padding:0 7px;border-radius:var(--r-pill);
    background:var(--vc);color:#fff;font:800 10px/1 var(--round);font-variant-numeric:tabular-nums;
    box-shadow:0 2px 8px rgba(0,0,0,.35),inset 0 1px 0 rgba(255,255,255,.45)}

  .w-foot{position:absolute;left:6px;right:6px;bottom:5px;z-index:2;pointer-events:none}
  .w-ttl{font:800 11px/1.15 var(--round);color:#fff;text-shadow:0 1px 3px rgba(0,0,0,.85);
    display:-webkit-box;-webkit-line-clamp:2;line-clamp:2;-webkit-box-orient:vertical;overflow:hidden}
  .vitrina.is-act .w-ttl{font-size:12px}

  /* Botones de reordenar izquierda/derecha para ratón */
  .nudge-btn{position:absolute;top:50%;transform:translateY(-50%);z-index:12;width:24px;height:24px;border-radius:50%;border:0;
    background:linear-gradient(180deg,#fff,#eef2f8);color:var(--vc-ink);display:grid;place-items:center;cursor:pointer;
    box-shadow:0 4px 12px rgba(0,0,0,.35),0 0 0 2px var(--vc);transition:transform var(--d-1) var(--e-bounce)}
  .nudge-btn :global(svg){width:14px;height:14px}
  .nudge-btn.left{left:-12px}
  .nudge-btn.right{right:-12px}
  .nudge-btn:hover{transform:translateY(-50%) scale(1.16)}

  /* Píldora viva inferior izquierda */
  .left-dock{position:absolute;left:var(--gut);bottom:calc((var(--band) - 38px) / 2);z-index:8}
  .live-pill{height:38px;padding:0 14px 0 6px;border:0;border-radius:var(--r-pill);display:inline-flex;align-items:center;gap:8px;
    font:700 var(--t-s)/1 var(--round);color:var(--ink);cursor:pointer;
    transition:transform var(--d-2) var(--e-bounce),box-shadow var(--d-2) var(--e-soft)}
  .live-pill:hover{transform:scale(1.04);box-shadow:var(--ring)}
  .live-pill em{font-style:normal;font-weight:800;color:color-mix(in srgb,var(--ac) 82%,black)}
  :global(#stage[data-theme=dark]) .live-pill em{color:color-mix(in srgb,var(--ac) 78%,white)}
  .lp-ic{width:26px;height:26px;border-radius:50%;display:grid;place-items:center;color:#fff;
    background:linear-gradient(180deg,color-mix(in srgb,var(--ac) 50%,white),var(--ac));
    box-shadow:inset 0 1px 0 rgba(255,255,255,.55)}
  .lp-ic :global(svg){width:14px;height:14px}
  .live-pill.pending-act .lp-ic{background:linear-gradient(180deg,color-mix(in srgb,var(--ok-f) 50%,white),var(--ok-f))}
  .live-pill.pending-act em{color:var(--ok-f)}
  :global(#stage[data-theme=dark]) .live-pill.pending-act em{color:var(--ok)}
  .live-pill.grab-mode{box-shadow:0 0 0 2px var(--ac),var(--sh-1)}

  /* Modal escaparate (idéntico al de Releases.svelte + acciones Deseados) */
  .det-scrim{position:absolute;inset:0;z-index:60;background:var(--scrim);display:grid;place-items:center;backdrop-filter:blur(6px)}
  .det-modal{position:relative;width:960px;height:564px;--r:var(--r-l);--bw:10px}
  .det-modal .face{padding:18px 20px;display:flex;flex-direction:column;gap:12px;background:var(--face-hi)}
  .mhead{display:flex;align-items:center;justify-content:space-between;gap:12px;flex:none}
  .mhead h2{margin:0;font:800 var(--t-xl)/1.1 var(--round);color:var(--ink);overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
  .mhead-r{display:flex;align-items:center;gap:8px;flex:none}
  .icon-pill{width:36px;height:36px;border:0;border-radius:50%;display:grid;place-items:center;color:var(--ink-2);cursor:pointer;
    transition:transform var(--d-2) var(--e-bounce),color var(--d-2) var(--e-soft)}
  .icon-pill :global(svg){width:18px;height:18px}
  .icon-pill:hover,.icon-pill.on{color:var(--fc);transform:scale(1.06)}

  .det-showcase{flex:1;min-height:0;display:grid;grid-template-columns:346px 1fr;gap:16px}
  .det-left{display:flex;flex-direction:column;gap:10px;min-height:0}
  .det-top-card{display:flex;gap:12px;align-items:center}
  .det-poster{position:relative;width:82px;height:118px;border-radius:12px;overflow:hidden;flex:none;box-shadow:var(--sh-1)}
  .det-info{min-width:0;display:flex;flex-direction:column;gap:5px}
  .det-info h3{margin:0;font:800 var(--t-l)/1.15 var(--round);color:var(--ink)}
  .det-info p{margin:0;font:700 var(--t-s)/1.2 var(--round);color:var(--ink-2)}
  .fp-badges{display:flex;flex-wrap:wrap;gap:6px;align-items:center}
  .cat-tag{display:inline-flex;align-items:center;height:22px;padding:0 10px;border-radius:var(--r-pill);
    background:var(--fc);color:#fff;font:800 var(--t-xs)/1 var(--round);text-shadow:0 1px 1px rgba(0,0,0,.22)}
  .src-tag{display:inline-flex;align-items:center;height:22px;padding:0 9px;border-radius:var(--r-pill);
    background:var(--glass-in);box-shadow:inset 0 0 0 1px var(--line);color:var(--ink-2);font:700 var(--t-xs)/1 var(--round)}

  .c4-box{display:flex;align-items:center;gap:12px;padding:10px 12px;border-radius:var(--r-m);
    background:var(--glass-in);box-shadow:inset 0 0 0 1px var(--line)}
  .d1-box{display:flex;align-items:center;gap:10px}
  .chk-orb{width:36px;height:36px;border-radius:50%;display:grid;place-items:center;flex:none;color:#fff;
    background:linear-gradient(180deg,color-mix(in srgb,var(--ok-f) 55%,white),var(--ok-f));
    box-shadow:0 4px 12px -4px color-mix(in srgb,var(--ok-f) 75%,black)}
  .chk-orb :global(svg){width:18px;height:18px}
  .d1-title{display:block;font:800 var(--t-m)/1.1 var(--round);color:var(--ok-f)}
  :global(#stage[data-theme=dark]) .d1-title{color:var(--ok)}
  .d1-sub{display:block;margin-top:2px;font:600 var(--t-xs)/1.2 var(--round);color:var(--ink-2)}

  .taco-sheet{width:54px;border-radius:12px;overflow:hidden;flex:none;text-align:center;
    background:var(--panel);box-shadow:0 4px 10px -4px rgba(0,0,0,.25),inset 0 0 0 1px var(--line)}
  .taco-h{background:var(--fc);color:#fff;font:800 10px/18px var(--round);text-transform:uppercase;letter-spacing:.05em}
  .taco-d{font:800 22px/32px var(--round);color:var(--ink);font-variant-numeric:tabular-nums}
  .taco-right{flex:1;min-width:0;display:flex;flex-direction:column;gap:6px}
  .taco-top-row{display:flex;align-items:baseline;justify-content:space-between;gap:8px}
  .taco-top-row strong{font:800 var(--t-l)/1 var(--round);color:var(--ink)}
  .prox-tag{font:700 var(--t-xs)/1 var(--round);color:var(--ink-2)}
  .prox-wrap{display:flex;flex-direction:column;gap:4px}
  .prox-segs{display:grid;grid-template-columns:repeat(10,1fr);gap:3px}
  .prox-segs i{height:6px;border-radius:3px;background:var(--line)}
  .prox-segs i.on{background:linear-gradient(90deg,var(--fc),var(--fc2))}
  .prox-ends{display:flex;justify-content:space-between;font:700 10px/1 var(--round);color:var(--ink-2)}

  .det-note-box{flex:1;min-height:0;overflow:auto;padding:10px 12px;border-radius:var(--r-m);
    background:var(--glass-in);box-shadow:inset 0 0 0 1px var(--line);
    font:500 var(--t-s)/1.4 var(--round);color:var(--ink-2)}
  .det-note-box b{display:block;margin-bottom:4px;font:800 var(--t-xs)/1 var(--round);color:var(--ink);text-transform:uppercase;letter-spacing:.04em}

  .det-wish-acts{display:flex;flex-wrap:wrap;gap:8px;align-items:center;flex:none}
  .det-pending-btn{flex:1 1 100%;justify-content:center;height:40px;font-size:var(--t-m)}
  .det-pending-btn :global(svg){width:17px;height:17px}
  .det-sec-btn{flex:1;justify-content:center;height:34px;padding:0 12px;font-size:var(--t-s);display:inline-flex;align-items:center;gap:6px}
  .det-sec-btn :global(svg){width:14px;height:14px}

  .det-media{display:flex;flex-direction:column;gap:10px;min-height:0}
  .media-stage{position:relative;flex:1;min-height:0;border-radius:var(--r-m);overflow:hidden;background:var(--face);
    box-shadow:var(--sh-1)}
  .tr-video{position:absolute;inset:0;width:100%;height:100%;object-fit:contain;background:#000}
  .tr-play-overlay{position:absolute;inset:0;border:0;background:rgba(10,14,24,.34);display:flex;flex-direction:column;
    align-items:center;justify-content:center;gap:10px;cursor:pointer;transition:background var(--d-2) var(--e-soft)}
  .tr-play-overlay:hover{background:rgba(10,14,24,.18)}
  .tr-play-btn{width:62px;height:62px;border-radius:50%;display:grid;place-items:center;color:#fff;
    background:linear-gradient(180deg,color-mix(in srgb,var(--fc) 55%,white),var(--fc));
    box-shadow:0 10px 24px -6px rgba(0,0,0,.55),inset 0 1.5px 0 rgba(255,255,255,.65);
    transition:transform var(--d-2) var(--e-bounce)}
  .tr-play-btn :global(svg){width:28px;height:28px;margin-left:3px}
  .tr-play-overlay:hover .tr-play-btn{transform:scale(1.1)}
  .day-pill{display:inline-flex;align-items:center;height:24px;padding:0 11px;border-radius:var(--r-pill);
    background:rgba(14,18,28,.76);color:#fff;font:700 var(--t-xs)/1 var(--round);backdrop-filter:blur(8px)}
  .media-caption{position:absolute;left:12px;bottom:10px;padding:4px 10px;border-radius:var(--r-pill);
    background:rgba(14,18,28,.72);color:#fff;font:700 var(--t-xs)/1 var(--round)}
  .media-thumbs{display:grid;grid-template-columns:repeat(4,1fr);gap:8px;height:74px;flex:none}
  .mthumb{position:relative;border:0;padding:0;border-radius:10px;overflow:hidden;cursor:pointer;background:var(--face);
    box-shadow:inset 0 0 0 1px var(--line);transition:transform var(--d-2) var(--e-bounce),box-shadow var(--d-2) var(--e-soft)}
  .mthumb.on{transform:scale(1.04);box-shadow:0 0 0 2.5px var(--fc)}
  .mthumb-lbl{position:absolute;left:4px;right:4px;bottom:4px;padding:2px 6px;border-radius:6px;
    background:rgba(12,16,26,.72);color:#fff;font:700 10px/1.2 var(--round);text-align:center}

  /* Modo ajustes del modal */
  .det-cfg{flex:1;display:flex;flex-direction:column;justify-content:space-between;gap:14px}
  .det-edit{display:grid;grid-template-columns:1fr 1fr;gap:12px}
  .field{display:flex;flex-direction:column;gap:5px}
  .field.span2{grid-column:span 2}
  .field span{font:700 var(--t-xs)/1 var(--round);color:var(--ink-2)}
  .field input,.field select{height:38px;padding:0 12px;border-radius:var(--r-s);border:1px solid var(--line-2);
    background:var(--panel);color:var(--ink);font:600 var(--t-m)/1 var(--round)}
  .det-actions{display:flex;align-items:center;gap:10px;flex-wrap:wrap}
  .det-danger-group{margin-left:auto;display:flex;gap:8px}
  .b-danger{color:var(--bad-f) !important}
  :global(#stage[data-theme=dark]) .b-danger{color:var(--bad) !important}

  @keyframes vitrinaIn{from{opacity:0;transform:translateY(10px) scale(.985)}to{opacity:1;transform:none}}
  @keyframes cardPop{from{opacity:0;transform:scale(.92)}to{opacity:1;transform:none}}
  @keyframes sheenSweep{from{transform:translateX(-110%)}to{transform:translateX(120%)}}
  @keyframes grabFloat{0%,100%{transform:translateY(-7px) scale(1.12)}50%{transform:translateY(-11px) scale(1.135)}}
  @keyframes dropSettle{0%{transform:scale(1.14)}60%{transform:scale(.97)}100%{transform:scale(1.09) translateY(-4px)}}

  @media (prefers-reduced-motion:reduce){
    .vitrina,.w-card,.w-card.grabbing,.w-card.just-moved,.w-card.f .sheen,.v-tile.is-act :global(*){animation:none !important;transition:none !important}
  }
</style>
