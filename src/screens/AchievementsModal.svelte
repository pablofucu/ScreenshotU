<script lang="ts">
  // Ficha de logros de un juego (maqueta «Vitrina», docs/maquetas/logros-interfaz/elegida.html): columna con portada,
  // anillo, progreso por rareza y el logro más fácil que falta; a la derecha, la lista agrupada por rareza con la
  // descripción, la rareza (nombre, porcentaje y barra) y la fecha. Arriba/abajo recorren la lista.
  import { app } from '../lib/store.svelte';
  import { untrack } from 'svelte';
  import { backend, decodeImg, thumbNow } from '../lib/backend';
  import {
    achState,
    getFilteredAchievements,
    toggleRevealSecret,
    toggleRevealAllSecrets,
    formatUnlockDate,
    getRankTier,
  } from '../lib/achievements.svelte';
  import type { Achievement } from '../lib/types';
  import Hints from '../components/Hints.svelte';
  import TopBar from '../components/TopBar.svelte';
  import AchMedal from '../components/AchMedal.svelte';
  import { GLYPH } from '../lib/icons';

  // El backend (visor-core) ya envía estos campos; el tipo del frontend aún no los declara.
  type Ach = Achievement & {
    rarityPct?: number | null;
    rarityTier?: number;
    statCurrent?: number | null;
    statMax?: number | null;
  };

  // Niveles de rareza, de más raro (arriba) a más común. Los colores viven en el CSS (--rar-N).
  const TIERS = [
    { k: 'Legendario', range: 'menos del 5 %' },
    { k: 'Ultra raro', range: 'del 5 al 12 %' },
    { k: 'Raro', range: 'del 12 al 25 %' },
    { k: 'Poco común', range: 'del 25 al 50 %' },
    { k: 'Común', range: '50 % o más' },
    { k: 'Sin rareza', range: 'sin porcentaje de Steam' },
  ];
  const NO_DATA = 5;

  function tierOf(a: Ach): number {
    const p = a.rarityPct;
    if (typeof p === 'number') return p < 5 ? 0 : p < 12 ? 1 : p < 25 ? 2 : p < 50 ? 3 : 4;
    return NO_DATA;
  }

  const fmtPct = (p: number) => p.toFixed(1).replace('.', ',') + ' %';

  const summary = $derived(achState.summary);
  const titleObj = $derived.by(() => {
    const id = achState.gameId;
    if (id) {
      for (const p of app.lib.platforms) {
        const found = p.titles.find((t) => t.gameId === id || t.dir === id || t.id === id);
        if (found) return found;
      }
    }
    return app.platform?.titles[app.t] ?? null;
  });

  // Cabecera panorámica: hero del juego con su logo. Sin hero, primera captura (nítida) o portada desenfocada.
  const heroUrl = $derived(titleObj?.hero ? (app.artVer, backend.artUrl(titleObj.hero)) : null);
  const logoUrl = $derived(titleObj?.logo ? (app.artVer, backend.artUrl(titleObj.logo)) : null);
  let heroBad = $state('');
  let logoBad = $state('');
  const showHero = $derived(!!heroUrl && heroBad !== heroUrl);
  const showLogo = $derived(!!logoUrl && logoBad !== logoUrl);
  const fbPath = $derived(titleObj?.shots[0]?.path ?? titleObj?.cover ?? achState.coverPath ?? null);
  const fbBlur = $derived(!titleObj?.shots[0]);
  let fb = $state(untrack(() => (showHero || !fbPath ? '' : (thumbNow(fbPath) ?? ''))));
  $effect(() => {
    const src = showHero ? null : fbPath;
    if (!src) { fb = ''; return; }
    const known = thumbNow(src);
    if (known) { fb = known; return; }
    const ctl = new AbortController();
    backend.thumb(src, ctl.signal).then(async (u) => { await decodeImg(u); if (!ctl.signal.aborted) fb = u; }, () => {});
    return () => ctl.abort();
  });

  const all = $derived(achState.list as Ach[]);
  const total = $derived(summary?.total ?? all.length);
  const unlocked = $derived(summary?.unlocked ?? all.filter((a) => a.earned).length);
  const pct = $derived(total ? Math.round((unlocked / total) * 100) : 0);
  const rank = $derived(getRankTier(pct));
  const complete = $derived(total > 0 && unlocked >= total);

  const filtered = $derived(getFilteredAchievements() as Ach[]);
  // selectedIdx < 0: ningún logro enfocado.
  const selected = $derived(achState.selectedIdx >= 0 ? (filtered[achState.selectedIdx] ?? null) : null);

  const rareOwned = $derived(all.filter((a) => a.earned && tierOf(a) <= 1).length);
  const hiddenLocked = $derived(all.filter((a) => a.hidden && !a.earned));
  const allSecretsRevealed = $derived(
    hiddenLocked.length > 0 && hiddenLocked.every((a) => achState.revealedSecrets.has(a.apiName))
  );
  const hasPct = $derived(all.some((a) => typeof a.rarityPct === 'number'));
  const lastAt = $derived(all.reduce((m, a) => (a.earned && (a.unlockedAt ?? 0) > m ? (a.unlockedAt ?? 0) : m), 0));

  /** `[conseguidos, total]` por nivel; el nivel «sin rareza» solo se enseña si hay alguno. */
  const levels = $derived(
    TIERS.map((t, ti) => {
      const xs = all.filter((a) => tierOf(a) === ti);
      return { ...t, ti, ok: xs.filter((a) => a.earned).length, count: xs.length };
    }).filter((l) => l.ti !== NO_DATA || l.count > 0)
  );

  /** El pendiente con más porcentaje de jugadores (sin contar secretos sin revelar). */
  const easiest = $derived(
    all
      .filter((a) => !a.earned && typeof a.rarityPct === 'number' && !isSecretHidden(a))
      .sort((a, b) => (b.rarityPct ?? 0) - (a.rarityPct ?? 0))[0] ?? null
  );

  // `achState.list` ya llega ordenada por rareza desde `achievements.svelte.ts` conservando la selección.

  const groups = $derived(
    TIERS.map((t, ti) => {
      const items = filtered.map((a, i) => ({ a, i })).filter((x) => tierOf(x.a) === ti);
      const xs = all.filter((a) => tierOf(a) === ti);
      return { ...t, ti, items, ok: xs.filter((a) => a.earned).length, count: xs.length };
    }).filter((g) => g.items.length > 0)
  );

  const lockSvg = `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><rect x="5" y="11" width="14" height="9" rx="2"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/></svg>`;
  const trophySvg = `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M8 4h8v5a4 4 0 0 1-8 0z"/><path d="M8 6H5a3 3 0 0 0 3 4M16 6h3a3 3 0 0 1-3 4M12 13v4M8 20h8M9 17h6"/></svg>`;

  function isSecretHidden(ach: { hidden: boolean; earned: boolean; apiName: string }) {
    return ach.hidden && !ach.earned && !achState.revealedSecrets.has(ach.apiName);
  }

  function frac(a: Ach): number {
    return a.statMax ? Math.min(1, (a.statCurrent ?? 0) / a.statMax) : 0;
  }

  function setTab(tab: 'all' | 'unlocked' | 'locked') {
    achState.tab = tab;
    achState.selectedIdx = -1;
  }

  function clickAch(index: number) {
    achState.selectedIdx = achState.selectedIdx === index ? -1 : index;
  }

  let listEl = $state<HTMLElement | null>(null);

  // Foco del mando: la fila enfocada entra en la zona visible de la lista.
  $effect(() => {
    const idx = achState.selectedIdx;
    void filtered;
    if (idx < 0 || !listEl) return;
    listEl.querySelector<HTMLElement>(`[data-idx="${idx}"]`)?.scrollIntoView({ block: 'nearest' });
  });
</script>

<div class="root">
  <TopBar overlay crumbs={['Inicio', app.platform?.name ?? '', achState.gameTitle || 'Detalles', 'Logros']} />

  <aside class="ac-side glass-in">
    <div class="ac-cov">
      {#if showHero}
        <img class="ac-hero" alt="" src={heroUrl} draggable="false" onerror={() => (heroBad = heroUrl ?? '')} />
      {:else if fb}
        <div class="ac-fb" class:blur={fbBlur} style="background-image:url({fb})"></div>
      {/if}
      {#if showLogo}
        <img class="ac-logo" alt={achState.gameTitle || 'Detalles'} src={logoUrl} draggable="false" onerror={() => (logoBad = logoUrl ?? '')} />
      {:else}
        <b>{achState.gameTitle || 'Detalles'}</b>
      {/if}
    </div>

    <div class="ac-sum">
      {#if complete}
        <div class="ac-cup"><AchMedal plat size={56} /></div>
      {:else}
        <div class="ac-ring" style="--p:{pct}">
          <u></u><i></i>
          <span><b>{pct} %</b></span>
        </div>
      {/if}
      <div class="ac-st">
        <b>{unlocked} de {total}</b>
        {#if complete}
          <span class="ac-plat"><AchMedal plat size={14} />Platino</span>
        {:else}
          <span class="ac-rank" style="--c:{rank.color}">{rank.name}</span>
        {/if}
        {#if hasPct}<small>{rareOwned} por debajo del 12 %</small>{/if}
        {#if lastAt}<small>Último: {formatUnlockDate(lastAt).toLowerCase()}</small>{/if}
      </div>
    </div>

    <div class="ac-lv">
      {#each levels as l (l.ti)}
        <div class="ac-lrow" style="--c:var(--rar-{l.ti})">
          <AchMedal level={l.ti} size={18} dim={!l.ok} />
          <span class="ac-ln">{l.k}</span>
          <span class="ac-lb"><i style="width:{l.count ? (l.ok / l.count) * 100 : 0}%"></i></span>
          <span class="ac-lc" class:done={l.count > 0 && l.ok === l.count}>{#if l.count > 0 && l.ok === l.count}{@html GLYPH.check}{/if}{l.ok}/{l.count}</span>
        </div>
      {/each}
    </div>

    {#if complete}
      <div class="ac-easy ac-done">
        <AchMedal plat size={42} />
        <div class="ac-et">
          <small>Juego completado</small>
          <b>Platino conseguido</b>
          <span class="ac-ep">100 % · todos los logros</span>
        </div>
      </div>
    {:else if easiest}
      <div class="ac-easy" style="--c:var(--rar-{tierOf(easiest)})">
        <div class="ac-ico sm off">
          {#if easiest.iconGray ?? easiest.icon}<img src={easiest.iconGray ?? easiest.icon} alt="" />{:else}{@html lockSvg}{/if}
        </div>
        <div class="ac-et">
          <small>El más fácil que te falta</small>
          <b>{easiest.displayName}</b>
          <span class="ac-ep">{@html GLYPH.users}{fmtPct(easiest.rarityPct ?? 0)} de jugadores</span>
        </div>
      </div>
    {/if}
  </aside>

  <section class="ac-main glass-in">
    <nav class="chips">
      <button class="chip" class:on={achState.tab === 'all'} type="button" onclick={() => setTab('all')}>
        Todos <small>{total}</small>
      </button>
      <button class="chip" class:on={achState.tab === 'unlocked'} type="button" onclick={() => setTab('unlocked')}>
        Conseguidos <small>{unlocked}</small>
      </button>
      <button class="chip" class:on={achState.tab === 'locked'} type="button" onclick={() => setTab('locked')}>
        Pendientes <small>{total - unlocked}</small>
      </button>
      {#if hiddenLocked.length > 0}
        <button class="chip" class:on={allSecretsRevealed} type="button" onclick={toggleRevealAllSecrets}>
          {allSecretsRevealed ? 'Ocultar secretos' : 'Revelar secretos'} <small>{hiddenLocked.length}</small>
        </button>
      {/if}
      <span class="ac-ord">De más raro a más común</span>
      <span class="ac-cnt">{selected ? achState.selectedIdx + 1 : 0}/{filtered.length}</span>
    </nav>

    <div class="ac-list rb-list-fade" bind:this={listEl}>
      {#if filtered.length === 0}
        <div class="empty">
          {@html trophySvg}
          {#if achState.loading}
            <h3>Cargando logros…</h3>
            <p>Leyendo los logros de este juego.</p>
          {:else if achState.error}
            <h3>Sin logros por ahora</h3>
            <p>{achState.error}.</p>
          {:else if achState.tab === 'unlocked'}
            <h3>Aún sin logros</h3>
            <p>Todavía no has conseguido ningún logro en este juego.</p>
          {:else if achState.tab === 'locked'}
            <h3>Todo conseguido</h3>
            <p>Has completado el 100 % de los logros.</p>
          {:else}
            <h3>Sin logros</h3>
            <p>No se han encontrado logros registrados para este juego.</p>
          {/if}
        </div>
      {:else}
        {#each groups as g (g.ti)}
          <div class="ac-grp" style="--c:var(--rar-{g.ti})">
            <AchMedal level={g.ti} size={16} />
            <b>{g.k}</b>
            <span>· {g.ok} de {g.count} · {g.range}</span>
          </div>
          {#each g.items as { a, i } (a.apiName)}
            {@const secret = isSecretHidden(a)}
            <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
            <div
              class="ac-row"
              class:f={i === achState.selectedIdx}
              class:got={a.earned}
              style="--c:var(--rar-{g.ti})"
              data-idx={i}
              onclick={() => clickAch(i)}
            >
              <div class="ac-ico" class:off={!a.earned}>
                {#if secret}
                  <b class="ac-qmark">?</b>
                {:else if a.icon}
                  <img src={a.earned ? a.icon : (a.iconGray ?? a.icon)} alt="" />
                {:else}
                  {@html trophySvg}
                {/if}
                {#if !a.earned && !secret}<span class="ac-lk">{@html lockSvg}</span>{/if}
              </div>
              <div class="ac-tx">
                <b><span class="ac-t">{secret ? 'Logro secreto' : a.displayName}</span>{#if a.hidden && !a.earned && !secret}<span class="ac-rev">Secreto revelado</span>{/if}</b>
                <span>{secret ? 'Pulsa X para ver la descripción.' : (a.description || 'Sin descripción')}</span>
              </div>
              <div class="ac-rr">
                {#if a.statMax && !a.earned}
                  <div class="ac-rt"><em>Progreso</em>{a.statCurrent ?? 0}/{a.statMax}</div>
                  <div class="ac-rb prog"><i style="width:{frac(a) * 100}%"></i></div>
                {:else if typeof a.rarityPct === 'number'}
                  <div class="ac-rt"><em>{TIERS[g.ti].k}</em><span class="ac-ppl">{@html GLYPH.users}{fmtPct(a.rarityPct)}</span></div>
                  <div class="ac-rb"><i style="width:{Math.max(3, a.rarityPct)}%"></i></div>
                {:else}
                  <div class="ac-rt"><em class="nd">Sin rareza</em></div>
                {/if}
              </div>
              <div class="ac-dt">
                {#if a.earned}<span class="ac-ok">{@html GLYPH.check}</span>{formatUnlockDate(a.unlockedAt)}{:else}<span class="ac-pend">Pendiente</span>{/if}
              </div>
            </div>
          {/each}
        {/each}
      {/if}
    </div>
  </section>

  <div class="hintband"></div>
  <Hints
    list={[
      ...(selected ? [] : ([['A', 'Seleccionar', 'a']] as [string, string, string][])),
      ['LB/RB', 'Filtro', 'lb'],
      ...(selected?.hidden && !selected.earned
        ? ([['X', isSecretHidden(selected) ? 'Revelar secreto' : 'Ocultar secreto', 'x']] as [string, string, string][])
        : hiddenLocked.length > 0
          ? ([['X', allSecretsRevealed ? 'Ocultar secretos' : 'Revelar secretos', 'x']] as [string, string, string][])
          : []),
      ['B', selected ? 'Quitar selección' : 'Cerrar', 'b'],
    ]}
  />
</div>

<style>
  .root {
    --hint: 64px;
    --mx: var(--s-5);
    --top: 80px;
    --bot: calc(var(--stage-h) - var(--content-end));

    position: absolute;
    inset: 0;
    z-index: 100;
    overflow: hidden;
    user-select: none;
    color: var(--ink);
    font-weight: 500;
    background:
      radial-gradient(120% 90% at 50% 0%, color-mix(in srgb, var(--g1, var(--face)) 16%, var(--face)) 0%, var(--face) 70%),
      var(--face);
  }

  /* Columna de resumen */
  .ac-side {
    position: absolute;
    left: var(--mx);
    top: var(--top);
    bottom: var(--bot);
    width: 340px;
    padding: var(--s-3);
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    gap: var(--s-3);
  }
  .ac-cov {
    position: relative;
    height: 118px;
    flex: none;
    border-radius: var(--r-m);
    overflow: hidden;
    background: linear-gradient(160deg, color-mix(in srgb, var(--g1, var(--acc)) 50%, var(--face)), var(--g2, var(--acc)));
  }
  .ac-hero {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .ac-fb {
    position: absolute;
    inset: 0;
    background-size: cover;
    background-position: center;
  }
  .ac-fb.blur {
    inset: -14px;
    filter: blur(10px) brightness(0.85) saturate(1.15);
  }
  .ac-cov::after {
    content: '';
    position: absolute;
    inset: 0;
    background: linear-gradient(180deg, rgba(15, 20, 30, 0.08) 25%, rgba(15, 20, 30, 0.62));
  }
  .ac-logo {
    position: absolute;
    left: 14px;
    bottom: 10px;
    z-index: 1;
    max-width: calc(100% - 28px);
    max-height: 66px;
    width: auto;
    height: auto;
    object-fit: contain;
    object-position: left bottom;
    filter: drop-shadow(0 2px 8px rgba(0, 0, 0, 0.55));
    pointer-events: none;
  }
  .ac-cov b {
    position: absolute;
    left: 14px;
    right: 14px;
    bottom: 10px;
    z-index: 1;
    color: #fff;
    font-size: var(--t-xl);
    font-weight: 800;
    line-height: 1.1;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    text-shadow: 0 1px 4px rgba(0, 0, 0, 0.45);
  }
  .ac-sum {
    display: flex;
    align-items: center;
    gap: var(--s-3);
  }
  .ac-ring {
    --sz: 92px;
    --th: 10px;
    --mask: radial-gradient(farthest-side, transparent calc(100% - var(--th)), black calc(100% - var(--th) + 1px));
    width: var(--sz);
    height: var(--sz);
    flex: none;
    position: relative;
    border-radius: 50%;
  }
  .ac-ring u,
  .ac-ring i {
    position: absolute;
    inset: 0;
    border-radius: 50%;
    -webkit-mask: var(--mask);
    mask: var(--mask);
  }
  .ac-ring u {
    background: var(--line);
  }
  .ac-ring i {
    background: conic-gradient(var(--rar-4), var(--rar-3), var(--rar-2), var(--rar-1), var(--rar-0) calc(var(--p) * 1%), transparent 0);
  }
  .ac-ring span {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
  }
  .ac-ring b {
    font-size: var(--t-xl);
    font-weight: 800;
  }
  .ac-cup {
    width: 92px;
    height: 92px;
    flex: none;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: radial-gradient(circle at 35% 30%, #fff, color-mix(in srgb, var(--arc-azul) 12%, #fff));
    box-shadow: 0 0 0 4px color-mix(in srgb, var(--arc-azul) 55%, #fff), 0 6px 18px color-mix(in srgb, var(--arc-azul) 40%, transparent);
  }
  .ac-st {
    min-width: 0;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 3px;
  }
  .ac-st > b {
    font-size: var(--t-2xl);
    font-weight: 800;
    line-height: 1.1;
  }
  .ac-st small {
    font-size: var(--t-s);
    font-weight: 700;
    color: var(--ink-2);
  }
  .ac-rank,
  .ac-plat {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 22px;
    padding: 0 9px;
    border-radius: var(--r-pill);
    font-size: var(--t-xs);
    font-weight: 800;
  }
  .ac-rank {
    color: var(--c);
    box-shadow: inset 0 0 0 1.5px color-mix(in srgb, var(--c) 55%, transparent);
  }
  .ac-plat {
    padding-left: 4px;
    color: var(--on);
    background: linear-gradient(135deg, color-mix(in srgb, var(--arc-azul) 55%, #fff), var(--arc-azul));
  }
  .ac-lv {
    display: flex;
    flex-direction: column;
  }
  .ac-lrow {
    display: flex;
    align-items: center;
    gap: 9px;
    height: 32px;
    font-size: var(--t-s);
    font-weight: 800;
  }
  .ac-ln {
    width: 96px;
  }
  .ac-lb {
    flex: 1;
    height: 7px;
    border-radius: var(--r-pill);
    background: color-mix(in srgb, var(--ink-3) 18%, transparent);
    overflow: hidden;
  }
  .ac-lb i {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: var(--c);
  }
  .ac-lc {
    width: 52px;
    display: inline-flex;
    align-items: center;
    justify-content: flex-end;
    gap: 2px;
    color: var(--ink-2);
  }
  .ac-lc.done {
    color: var(--c);
  }
  .ac-easy {
    margin-top: auto;
    display: flex;
    align-items: center;
    gap: var(--s-2);
    padding: 10px 12px;
    border-radius: var(--r-m);
    background: linear-gradient(90deg, color-mix(in srgb, var(--c, var(--ink-3)) 12%, var(--glass-in)), var(--glass-in));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--c, var(--ink-3)) 28%, transparent);
  }
  .ac-easy.ac-done {
    --c: var(--arc-azul);
  }
  .ac-done .ac-et small,
  .ac-done .ac-ep {
    color: color-mix(in srgb, var(--arc-azul) 75%, var(--ink));
  }
  .ac-ep {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: var(--t-xs);
    font-weight: 800;
    color: var(--c, var(--ink-2));
  }
  .ac-et {
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .ac-et small {
    font-size: var(--t-xs);
    font-weight: 700;
    color: var(--ink-2);
  }
  .ac-et b {
    font-size: var(--t-s);
    font-weight: 800;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* Lista */
  .ac-main {
    position: absolute;
    left: calc(var(--mx) + 340px + var(--s-3));
    right: var(--mx);
    top: var(--top);
    bottom: var(--bot);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .chips {
    display: flex;
    align-items: center;
    gap: var(--s-2);
    padding: var(--s-3) var(--s-3) var(--s-2);
    flex: none;
    overflow-x: auto;
    scrollbar-width: none;
  }
  .chips :global(.chip) {
    padding: 0 var(--s-3);
    flex: none;
  }
  .ac-ord {
    margin-left: auto;
    font-size: var(--t-s);
    font-weight: 700;
    color: var(--ink-2);
  }
  .ac-cnt {
    padding: 4px 10px;
    border-radius: var(--r-pill);
    font-size: var(--t-s);
    font-weight: 800;
    color: var(--ink-2);
    background: var(--glass-chip);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .ac-list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    scrollbar-width: none;
    padding: 8px var(--s-3) var(--s-4);
  }
  .ac-grp {
    display: flex;
    align-items: center;
    gap: 7px;
    margin: 10px 4px 6px;
    font-size: var(--t-s);
    font-weight: 800;
    color: var(--ink-2);
  }
  .ac-grp b {
    color: var(--c);
  }
  .ac-grp::after {
    content: '';
    flex: 1;
    height: 1px;
    background: var(--line);
  }
  .ac-row {
    display: flex;
    align-items: center;
    gap: 14px;
    min-height: 66px;
    margin-bottom: 6px;
    padding: 0 14px 0 8px;
    border-radius: var(--r-m);
    background: var(--glass-in);
    box-shadow: inset 0 1px 0 var(--hl-ring), inset 0 0 0 1px var(--line);
    cursor: pointer;
    transition: box-shadow 0.15s;
  }
  .ac-row.f {
    box-shadow: 0 0 0 3px var(--face-hi), 0 0 0 6px var(--f1, var(--acc)), 0 10px 26px color-mix(in srgb, var(--f1, var(--acc)) 30%, transparent);
    background: var(--face-hi);
  }
  .ac-ico {
    position: relative;
    width: 50px;
    height: 50px;
    flex: none;
    border-radius: 13px;
    display: grid;
    place-items: center;
    background: color-mix(in srgb, var(--c) 20%, var(--face-hi));
    color: var(--c);
  }
  .ac-ico img {
    width: 100%;
    height: 100%;
    border-radius: inherit;
    object-fit: cover;
  }
  .ac-ico :global(svg) {
    width: 55%;
    height: 55%;
  }
  .ac-row.got .ac-ico {
    box-shadow: 0 0 0 3px var(--c), 0 3px 8px rgba(40, 50, 80, 0.18);
  }
  .ac-ico.off {
    background: color-mix(in srgb, var(--ink-3) 22%, var(--face-hi));
    color: var(--ink-3);
  }
  .ac-ico.off img {
    filter: grayscale(1);
    opacity: 0.75;
  }
  .ac-ico.sm {
    width: 40px;
    height: 40px;
    border-radius: 11px;
  }
  .ac-qmark {
    font-size: 22px;
    font-weight: 800;
    color: var(--ink-3);
  }
  .ac-lk {
    position: absolute;
    right: -5px;
    bottom: -5px;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: var(--ink-2);
    color: var(--on);
    box-shadow: 0 0 0 2px var(--face-hi);
  }
  .ac-lk :global(svg) {
    width: 12px;
    height: 12px;
  }
  .ac-tx {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .ac-tx b {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: var(--t-m);
    font-weight: 800;
    min-width: 0;
  }
  .ac-t {
    flex: 0 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .ac-rev {
    padding: 1px 8px;
    border-radius: var(--r-pill);
    font-size: var(--t-xs);
    font-weight: 800;
    color: var(--rar-0);
    background: color-mix(in srgb, var(--rar-0) 13%, transparent);
  }
  .ac-row:not(.got) .ac-tx b {
    color: var(--ink-2);
  }
  .ac-tx span {
    font-size: var(--t-s);
    font-weight: 600;
    color: var(--ink-2);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .ac-rr {
    width: 170px;
    flex: none;
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .ac-rt {
    display: flex;
    justify-content: space-between;
    font-size: var(--t-xs);
    font-weight: 800;
  }
  .ac-rt em {
    font-style: normal;
    color: var(--c);
  }
  .ac-rt em.nd {
    color: var(--ink-3);
  }
  .ac-ppl {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--ink-2);
  }
  .ac-rb {
    height: 6px;
    border-radius: var(--r-pill);
    background: color-mix(in srgb, var(--ink-3) 18%, transparent);
    overflow: hidden;
  }
  .ac-rb i {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: var(--c);
  }
  .ac-rb.prog i {
    background: var(--f1, var(--acc));
  }
  .ac-dt {
    width: 150px;
    flex: none;
    white-space: nowrap;
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 6px;
    font-size: var(--t-s);
    font-weight: 800;
  }
  .ac-ok {
    width: 20px;
    height: 20px;
    flex: none;
    border-radius: 50%;
    display: grid;
    place-items: center;
    font-size: 13px;
    color: var(--c);
    background: color-mix(in srgb, var(--c) 16%, transparent);
  }
  .ac-pend {
    padding: 3px 10px;
    border-radius: var(--r-pill);
    font-size: var(--t-xs);
    color: var(--ink-3);
    background: color-mix(in srgb, var(--ink-3) 14%, transparent);
  }

  .empty {
    margin: 60px auto 0;
  }

  .hintband {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: var(--hint);
    z-index: 6;
    pointer-events: none;
    background: linear-gradient(180deg, transparent, color-mix(in srgb, var(--face) 85%, transparent) 45%);
  }
  .root :global(.hints) {
    z-index: 7;
  }
</style>
