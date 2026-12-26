<script lang="ts">
  import { untrack } from 'svelte';
  import { IS_TABLET } from '../lib/backend';
  import { app, coverHue, TITLE_FILTERS, TITLE_ORDER_LABEL, TITLES_TABS, type ListShelf } from '../lib/store.svelte';
  import { ICON, GLYPH, tileIcon } from '../lib/icons';
  import { fmtAgo, fmtDur, fmtShort, nCapturas } from '../lib/format';
  import { calm, setFocus, titlesGrid, viewPos, setTitlesTab, cycleTitleOrder, searchTitles, setCatalogSearch } from '../lib/controller.svelte';
  import { sfx } from '../lib/sound';
  import { titleHex } from '../lib/collections';
  import { hexToRgb, rgbToLch } from '../lib/oklch';
  import TopBar from '../components/TopBar.svelte';
  import Hints from '../components/Hints.svelte';
  import Thumb from '../components/Thumb.svelte';
  import Shelf, { type ShelfItem } from '../components/Shelf.svelte';
  import CollTab from './CollTab.svelte';
  import AmbWash from '../components/AmbWash.svelte';
  import { COLL_GAME_SHOTS } from '../lib/coleccion.svelte';
  import MiListaDual from './MiListaDual.svelte';
  import { buildBoard, computeMonthPositions, finShelfSub, itemLabel, LIST_VIS, SHELF_STEP, shelfSub } from '../lib/milista.svelte';
  import { inkFor } from '../lib/ops.svelte';
  import { tabEnter } from '../lib/motion';

  const P = $derived(app.platform);
  const titles = $derived(P?.titles ?? []);
  const grid = $derived(app.config.titlesView === 'grid');
  // Lista visible (filtrada); la baldosa «Añadir juego» ocupa la posición siguiente a la última.
  const vis = $derived(app.tview);
  // La baldosa «Añadir juego» no existe en la tablet.
  const slots = $derived(vis.length + (IS_TABLET ? 0 : 1));
  // Medidas de la cuadrícula según el tamaño elegido (5 a 8 por fila).
  const G = $derived(titlesGrid());
  const PS = $derived(G.size);
  const pages = $derived(Math.max(1, Math.ceil(slots / PS)));
  const q = $derived(viewPos(app.t));
  const pg = $derived(Math.floor(q / PS));
  // Pestaña de la categoría: Todos, Mi lista o Colecciones.
  const tab = $derived(app.titlesTab);
  const hasListTitles = $derived(buildBoard().length > 0);
  const cur = $derived(titles[app.t]);
  const coverOf = (i: number) => titles[i].cover ?? titles[i].shots[0]?.path ?? null;
  const realAt = (pos: number) => (pos < vis.length ? vis[pos] : titles.length);
  const favCount = $derived(cur ? cur.shots.reduce((n, s) => n + (app.favs.has(s.path) ? 1 : 0), 0) : 0);
  // Filtro activo de «Todos» (Start › Filtrar): solo se enseña como un chip junto al orden.
  const filtered = $derived(app.titleFilter !== 'all');
  const filterName = $derived(TITLE_FILTERS.find(([f]) => f === app.titleFilter)?.[1] ?? '');
  // Color fijo de la categoría para la barra de pestañas en la TopBar.
  type H = [string, string, string];
  const catFill = $derived(app.pairFill(app.secPair(app.p)));

  // Ventana virtual: solo se pintan la página actual y las vecinas (cuadrícula) o ±9 (carrusel).
  const range = $derived(
    grid
      ? [Math.max(0, (pg - 1) * PS), Math.min(slots, (pg + 2) * PS)]
      : [Math.max(0, q - 9), Math.min(slots, q + 10)],
  );
  const idx = $derived(Array.from({ length: Math.max(0, range[1] - range[0]) }, (_, k) => range[0] + k));
  // Las páginas se apilan en vertical (una pantalla de alto cada una), igual que la barra de la derecha.
  const PH = 720;
  // Posición y tamaño de la portada nº `j` de la página `page` (los textos y el marco fino se escalan con el tamaño).
  const cellStyle = (page: number, j: number) =>
    `left:${G.gx + (j % G.cols) * (G.cw + G.gap)}px;top:${page * PH + G.top + Math.floor(j / G.cols) * (G.ch + G.rg)}px;width:${G.cw}px;height:${G.ch}px;--r:${(16 * G.s).toFixed(1)}px;--bw:${(3 * G.s).toFixed(1)}px;--fr:${(13 * G.s).toFixed(1)}px;--ts:${(0.55 + 0.45 * G.s).toFixed(3)}`;

  // Si el juego enfocado de la colección tiene más capturas de las que enseña su ficha, View saca otras al azar.
  const collHasMoreShots = $derived(
    tab === 'coll' &&
      app.collAt.c < app.collShelves.length &&
      (titles[app.collShelves[app.collAt.c].items[app.collAt.i]]?.shots.length ?? 0) > COLL_GAME_SHOTS,
  );

  // Velo de color: tiñe el fondo de cuadraditos con los dos tonos del juego enfocado (al recorrer la lista, el fondo va cambiando de matiz).
  // Si no hay juego enfocado (baldosa «Añadir»), se conserva el último. Por color, el velo sigue la misma vuelta que
  // la interfaz (tono de la portada y el siguiente), así no salta entre portadas vecinas.
  const washTi = $derived(tab === 'coll' ? app.collShelves[app.collAt.c]?.items[app.collAt.i] : cur ? app.t : undefined);
  let wash = $state('');
  $effect(() => {
    if (tab === 'all' && app.titleOrder === 'color') { if (!app.overlay) wash = app.pairStyle(app.atmosTarget); return; }
    const ti = washTi;
    if (ti !== undefined && titles[ti]) wash = app.pipStyle(app.p, ti);
  });

  // Familia de color de un juego (misma regla que «Por color»: tono OKLCH del acento; sin color = Grises).
  const FAMS = ['Rojos', 'Naranjas', 'Amarillos', 'Verdes', 'Turquesas', 'Azules', 'Violetas', 'Rosas', 'Grises'];
  const famOf = (ti: number) => {
    const hex = titles[ti] ? titleHex(titles[ti]) : null;
    const rgb = hex ? hexToRgb(hex) : null;
    if (!rgb) return 8;
    const [, c, h] = rgbToLch(rgb);
    if (c < 0.04) return 8;
    if (h >= 325 || h < 20) return 7;
    return h < 45 ? 0 : h < 85 ? 1 : h < 115 ? 2 : h < 175 ? 3 : h < 225 ? 4 : h < 275 ? 5 : 6;
  };
  // Barra lateral como minimapa: con el orden «Por color», el tono de cada juego (el mismo que ordena la lista) con la
  // misma luz y croma para todos, así el degradado es continuo: empieza en el color de la categoría, da la vuelta
  // siempre hacia delante (interpolado en OKLCH, sin grises de mezcla) y los juegos sin color quedan en gris al fondo.
  // Con otro orden la barra es neutra: los colores saldrían a rayas sin sentido.
  // El tirador (70px) recorre 350px de los 420 de la barra, así que el color de cada posición va en ese tramo.
  const BAR_H = 420, THUMB = 70;
  // El gris lleva el tono del último color para que el paso al gris sea un simple apagado (sin barrer el arcoíris).
  const grey = (h = 255) => `oklch(0.8 0.01 ${h.toFixed(1)})`;
  const barCol = (h: number) => `oklch(0.74 0.14 ${h.toFixed(1)})`;
  const mapGrad = $derived.by(() => {
    const n = vis.length;
    if (n < 2 || app.titleOrder !== 'color') return '';
    const at = (pos: number) => `${(((THUMB / 2 + (pos / Math.max(1, slots - 1)) * (BAR_H - THUMB)) / BAR_H) * 100).toFixed(2)}%`;
    const hues = vis.map((ti) => coverHue(titles[ti]));
    // Los grises van todos detrás: `nc` juegos con color al principio.
    const nc = hues.findIndex((h) => h == null) < 0 ? n : hues.findIndex((h) => h == null);
    if (!nc) return grey();
    // Arriba del todo, el color de la categoría: la vuelta arranca siempre ahí aunque no haya juegos de ese tono.
    const stops: string[] = [`${barCol(app.secPair(app.p).h1)} 0%`];
    const S = Math.min(nc, 56);
    for (let k = 0; k < S; k++) {
      const pos = S < 2 ? 0 : Math.round((k * (nc - 1)) / (S - 1));
      stops.push(`${barCol(hues[pos]!)} ${at(pos)}`);
    }
    if (S < 2) stops.push(`${barCol(hues[0]!)} ${at(Math.max(0, nc - 1))}`);
    if (nc < n) stops.push(`${grey(hues[nc - 1]!)} ${at(nc)}`, `${grey(hues[nc - 1]!)} 100%`);
    return `linear-gradient(180deg in oklch increasing hue,${stops.join(',')})`;
  });
  let barEl = $state<HTMLElement>();
  let hov = $state<{ pos: number; y: number } | null>(null);
  /** Posición de la lista (0..slots-1) a la altura del puntero sobre la barra. */
  const barAt = (e: PointerEvent) => {
    const r = barEl!.getBoundingClientRect();
    const y = Math.min(1, Math.max(0, (e.clientY - r.top) / r.height)) * BAR_H;
    const f = Math.min(1, Math.max(0, (y - THUMB / 2) / (BAR_H - THUMB)));
    return { pos: Math.round(f * Math.max(1, slots - 1)), y };
  };
  const barJump = (pos: number) => { const i = realAt(pos); if (app.focus !== 'tit' + i) setFocus('tit' + i); };
  let lastBarFam = -1;
  const barTick = (pos: number) => {
    if (app.titleOrder !== 'color') return;
    const ti = realAt(pos);
    if (ti >= titles.length) return;
    const f = famOf(ti);
    if (f !== lastBarFam) {
      lastBarFam = f;
      sfx.tick(0.92, 0.88 + f * 0.045);
    }
  };
  const barDown = (e: PointerEvent) => {
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    lastBarFam = -1;
    const a = barAt(e); hov = a; barJump(a.pos); barTick(a.pos);
  };
  const barMove = (e: PointerEvent) => {
    const a = barAt(e); hov = a;
    if (e.buttons & 1) { barJump(a.pos); barTick(a.pos); }
  };
  const hovTi = $derived(hov ? realAt(hov.pos) : -1);
  // Con el orden «Por color»: familias de la primera y la última portada de la página («Verdes–Azules»); el número de página lo da la TopBar.
  const pageFam = $derived.by(() => {
    if (app.titleOrder !== 'color' || !grid || tab !== 'all' || pages < 2) return '';
    const a = pg * PS, b = Math.min(vis.length - 1, a + PS - 1);
    if (a > b) return '';
    const f1 = FAMS[famOf(vis[a])], f2 = FAMS[famOf(vis[b])];
    return f1 === f2 ? f1 : f1 + '–' + f2;
  });

  let tabsEl = $state<HTMLElement>();
  let tabSlide = $state({ x: 0, w: 0, ready: false });
  // En el montaje inicial la pantalla ya entra con motion.enter(); tabEnter solo corre al cambiar de pestaña.
  let tabMounted = false;
  function onTabEnter(node: HTMLElement, dir: number) {
    if (!tabMounted) { tabMounted = true; return; }
    tabEnter(node, dir);
  }
  $effect(() => {
    void tab;
    void app.inputMode;
    let raf = 0;
    queueMicrotask(() => {
      const on = tabsEl?.querySelector<HTMLElement>('.tflt.on');
      if (!on) return;
      const x = on.offsetLeft, w = on.offsetWidth;
      const wasReady = untrack(() => tabSlide.ready);
      tabSlide = { x, w, ready: wasReady };
      if (!wasReady) raf = requestAnimationFrame(() => { tabSlide = { x, w, ready: true }; });
    });
    return () => cancelAnimationFrame(raf);
  });

  let trackEl = $state<HTMLElement>();
  let seenOrder = untrack(() => app.orderKey);
  $effect(() => {
    const ok = app.orderKey;
    if (ok === seenOrder) return;
    seenOrder = ok;
    if (IS_TABLET || calm() || !grid) return;
    queueMicrotask(() => {
      const cards = [...(trackEl?.querySelectorAll<HTMLElement>('.tcov') ?? [])].slice(0, 10);
      cards.forEach((el, k) => {
        try {
          el.animate(
            [{ scale: '0.95', opacity: 0.65 }, { scale: '1', opacity: 1 }],
            { duration: 200, delay: k * 14, easing: 'cubic-bezier(.34,1.32,.64,1)', fill: 'backwards' },
          );
        } catch { /* sin WAAPI */ }
      });
    });
  });
</script>

{#snippet cell(i: number)}
  <div class="face">
    {#if i === titles.length}
      <div class="addin"><span>{@html ICON.plus}</span><b>Añadir juego</b></div>
    {:else}
      {#if coverOf(i)}<Thumb path={coverOf(i)!} />{:else}<div class="noart"><span class="na-wm" aria-hidden="true">{@html tileIcon(P?.icon ?? 'pc', `na${i}`)}</span><span class="na-kicker">{P?.name ?? ''}</span><div class="na-body"><b>{titles[i].name}</b><i class="na-bar" aria-hidden="true"></i></div></div>{/if}{#if titles[i].hidden}<span class="hbadge">{@html ICON.eyeOff}</span>{/if}
    {/if}
  </div>
  <i class="ring"></i><i class="halo"></i>
{/snippet}

<AmbWash style={wash} />
<TopBar crumbs={['Inicio', P?.name ?? '']} />

<div class="ttabs pill" class:slid={tabSlide.w > 0} bind:this={tabsEl} style="--acc:{catFill.c};--f1:{catFill.c};--f2:{catFill.c2};--gf:linear-gradient(115deg,{catFill.c},{catFill.c2})">
  {#if tabSlide.w > 0}<span class="tslide" class:ready={tabSlide.ready} style="transform:translateX({tabSlide.x}px);width:{tabSlide.w}px" aria-hidden="true"></span>{/if}
  {#if !IS_TABLET}<span class="btn {app.inputMode === 'kbd' ? 'sh kbd' : 'sh bu'} tab-sh" data-hact="lb" aria-hidden="true">{app.inputMode === 'ps' ? 'L1' : app.inputMode === 'kbd' ? 'Q' : 'LB'}</span>{/if}
  {#each TITLES_TABS as [f, label]}
    <button type="button" class="tflt" class:on={tab === f} onclick={() => setTitlesTab(f)}>{label}</button>
  {/each}
  {#if !IS_TABLET}<span class="btn {app.inputMode === 'kbd' ? 'sh kbd' : 'sh bu'} tab-sh" data-hact="rb" aria-hidden="true">{app.inputMode === 'ps' ? 'R1' : app.inputMode === 'kbd' ? 'E' : 'RB'}</span>{/if}
</div>

{#key tab}
  <div class="tab-stage {app.tabDir >= 0 ? 'tab-r' : 'tab-l'}" use:onTabEnter={app.tabDir}>
{#if tab === 'list'}
  <MiListaDual />
{:else if tab === 'coll'}
  <CollTab />
{:else if titles.length === 0}
  <div class="glass note-card" style="left:300px;top:170px">
    <div class="face">
      <h2>Aún no hay juegos en {P?.name}</h2>
      <p>Crea una carpeta por juego dentro de <b>{P?.folder}</b> y copia dentro tus capturas (png, jpg, jpeg o webp){#if !IS_TABLET}, o añade un juego con la baldosa de abajo{/if}.</p>
    </div>
  </div>
  {#if !IS_TABLET}
  <div class="glass cover addtile fx" class:f={app.focus === 'tit0'} data-k="tit0" data-act="tit:0" style="left:552px;top:430px">
    <div class="face"><div class="addin"><span>{@html ICON.plus}</span><b>Añadir juego</b></div></div>
  </div>
  {/if}
{:else}
  <div class="catbar">
    {#if grid}
      {#if cur}
        {@const a = app.titleAcc(app.p, app.t)}
        <!-- Dos líneas: el nombre entero arriba y los datos debajo (en una sola fila los chips le quitaban el sitio). -->
        <div class="thead two">
          <h3>{cur.name}</h3>
          <div class="tmeta">
            <span class="tag" style="background:{a.c}">{cur.shots.length ? nCapturas(cur.shots.length) : 'Sin capturas'}</span>
            {#if cur.playSeconds >= 60}<span>Jugado <b>{fmtDur(cur.playSeconds)}</b></span>{/if}
            {#if cur.lastPlayed}<span>Última partida <b>{fmtAgo(cur.lastPlayed).toLowerCase()}</b></span>
            {:else if cur.shots.length}<span>Última captura <b>{fmtShort(cur.shots[0].date)}</b></span>{/if}
            {#if favCount}<span class="tfav">{@html ICON.starY}<b>{favCount}</b></span>{/if}
          </div>
        </div>
      {:else if !vis.length}
        <div class="thead"><h3>Ningún juego</h3><span>{#if app.catalogSearch}que contenga «{app.catalogSearch}» · X borra la búsqueda{:else}con el filtro «{filterName}» · Start › Filtrar{/if}</span></div>
      {:else}
        <div class="thead"><h3>Añadir juego</h3><span>Un ejecutable, un emulador o una carpeta de capturas</span></div>
      {/if}
    {/if}
    <div class="cat-tools">
      {#if titles.length > 1}
        <button type="button" class="tflt tord" onclick={cycleTitleOrder}>{TITLE_ORDER_LABEL[app.titleOrder]}</button>
      {/if}
      {#if filtered}<span class="tflt tchip" data-hact="nofilter" title="Quitar el filtro">{filterName}<small>{vis.length}</small><b aria-label="Quitar el filtro">{@html GLYPH.close}</b></span>{/if}
      <div class="tsearch" class:has-val={Boolean(app.catalogSearch)}>
        <span class="ts-ic">
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.3" stroke-linecap="round" stroke-linejoin="round">
            <circle cx="11" cy="11" r="7"/>
            <line x1="21" y1="21" x2="16.65" y2="16.65"/>
          </svg>
        </span>
        <button type="button" class="ts-txt" onclick={() => void searchTitles()} title="Buscar juego (Y)">{app.catalogSearch ? `Búsqueda: ${app.catalogSearch}` : 'Buscar juego...'}</button>
        {#if app.catalogSearch}
          <button type="button" class="ts-x" onclick={() => setCatalogSearch('')} title="Borrar búsqueda (X)" aria-label="Borrar búsqueda">{@html GLYPH.close}</button>
        {/if}
      </div>
      {#if grid && pages > 1}
        <div class="pagep pill">Pág. {#key pg}<span class="pop-n">{pg + 1}</span>{/key}/{pages}<i><b style="left:{(pg / pages) * 100}%;width:{100 / pages}%"></b></i></div>
      {/if}
    </div>
  </div>
  {#if grid}
    <div class="ttrack" bind:this={trackEl} style="width:1280px;height:{pages * PH}px;transform:translateY({-pg * PH}px)">
      {#each idx as pos (realAt(pos))}
        {@const i = realAt(pos)}
        {@const j = pos % PS}
        <div class="glass cover tcov fx" class:addtile={i === titles.length} class:dim={titles[i]?.hidden} class:f={app.focus === 'tit' + i} data-k="tit{i}" data-act="tit:{i}" data-hero={i < titles.length ? `game:${titles[i].gameId ?? titles[i].dir}` : undefined} data-i={i}
          style="{cellStyle(Math.floor(pos / PS), j)}{i < titles.length ? ';' + app.pipStyle(app.p, i) : ''}">
          {@render cell(i)}
        </div>
      {/each}
    </div>
    {#if tab === 'all' && pages > 1}
      <!-- Barra de desplazamiento vertical (las páginas bajan): por color es un minimapa con los colores de los juegos.
           Clic o arrastre = saltar a ese juego; el ratón encima enseña cuál es. -->
      <div class="sbar rb" bind:this={barEl} style="right:auto;left:1182px;top:162px;height:{BAR_H}px{mapGrad ? ';background:' + mapGrad : ''}">
        {#if app.titleOrder === 'az'}<em style="top:-20px">A</em>{/if}
        <i style="height:{THUMB}px;top:{(q / Math.max(1, slots - 1)) * (BAR_H - THUMB)}px"></i>
        {#if app.titleOrder === 'az'}<em style="bottom:-20px">Z</em>{/if}
        {#if hov}
          <div class="sbub glass-lite" style="top:{hov.y}px">
            {#if hovTi < titles.length}<span class="sdot" style="background:{titleHex(titles[hovTi]) ?? 'var(--ink-3)'}"></span><b>{titles[hovTi].name}</b><small>{FAMS[famOf(hovTi)]}</small>{:else}<b>Añadir juego</b>{/if}
          </div>
        {/if}
        <div class="shit" role="slider" tabindex="-1" aria-label="Saltar a un juego" aria-valuenow={q} aria-valuemin={0} aria-valuemax={slots - 1}
          onpointerdown={barDown} onpointermove={barMove} onpointerleave={() => { hov = null; lastBarFam = -1; }}></div>
      </div>
      {#if pageFam}{#key pageFam}<div class="pgfam pill pop-n">{pageFam}</div>{/key}{/if}
    {/if}
  {:else}
    <div class="cfloor" aria-hidden="true"></div>
    <div class="ctrack" style="transform:translateX({640 - 100 - q * 240}px)">
      {#each idx as pos (realAt(pos))}
        {@const i = realAt(pos)}
        <div class="glass cover ccover fx" class:addtile={i === titles.length} class:dim={titles[i]?.hidden} class:f={app.focus === 'tit' + i} class:c-l={pos < q} class:c-r={pos > q} class:c-far={Math.abs(pos - q) >= 2} data-k="tit{i}" data-act="tit:{i}" data-hero={i < titles.length ? `game:${titles[i].gameId ?? titles[i].dir}` : undefined} data-i={i}
          style="left:{pos * 240}px{i < titles.length ? ';' + app.pipStyle(app.p, i) : ''}">
          {@render cell(i)}
        </div>
      {/each}
    </div>
    {#if cur}
      <div class="cinfo">
        <h3>{cur.name}</h3>
        <p>{cur.shots.length ? `${nCapturas(cur.shots.length)} · última el ${fmtShort(cur.shots[0].date)}` : 'Sin capturas'}{cur.playSeconds >= 60 ? ` · jugado ${fmtDur(cur.playSeconds)}` : ''} · {q + 1} de {vis.length}</p>
      </div>
    {:else if !vis.length}
      <div class="cinfo"><h3>Ningún juego</h3><p>{#if app.catalogSearch}con la búsqueda «{app.catalogSearch}» (X para borrarla, Y para cambiarla){:else}con el filtro «{filterName}» (Start › Filtrar para cambiarlo){/if}</p></div>
    {:else}
      <div class="cinfo"><h3>Añadir juego</h3><p>Un ejecutable, un emulador o una carpeta de capturas</p></div>
    {/if}
  {/if}
{/if}
  </div>
{/key}

<!-- Pistas: solo lo esencial; LB/RB van en las pestañas y el resto (filtro, buscar, páginas, Ajustes) en Menú. -->
{#if tab === 'list'}
  {#if !hasListTitles}
    <Hints list={[
      ['Start', 'Menú', 'menu'],
      ['A', 'Ir al Catálogo', 'a'],
      ['B', 'Volver', 'b'],
    ]} />
  {:else}
    <Hints list={[
      ['Start', 'Menú', 'menu'],
      ...(app.platform?.titles[app.t]?.launchable ? [['X', 'Jugar', 'x'] as H] : []),
      ['A', 'Abrir', 'a'],
      ['B', 'Volver', 'b'],
    ]} />
  {/if}
{:else if tab === 'coll'}
  <Hints list={[
    ['Start', 'Menú', 'menu'],
    ...(app.collAt.c < app.collShelves.length && collHasMoreShots ? [['View', 'Capturas', 'view'] as H] : []),
    ...(app.collAt.c < app.collShelves.length && app.platform?.titles[app.collShelves[app.collAt.c]?.items[app.collAt.i]]?.launchable ? [['X', 'Jugar', 'x'] as H] : []),
    ['A', app.collAt.c >= app.collShelves.length ? 'Nueva colección' : 'Abrir', 'a'],
    ['B', 'Volver', 'b'],
  ]} />
{:else if titles.length === 0}
  <Hints list={[...(IS_TABLET ? [] : [['A', 'Añadir juego', 'a'] as H]), ['B', 'Volver', 'b']]} />
{:else}
  <Hints list={[
    ['Start', 'Menú', 'menu'],
    ['View', 'Vista', 'view'],
    ...(app.focus.startsWith('tit') && cur?.launchable && vis.includes(app.t) ? [['X', 'Jugar', 'x'] as H] : app.catalogSearch ? [['X', 'Limpiar', 'x'] as H] : []),
    ['A', 'Abrir', 'a'],
    ['B', 'Volver', 'b'],
  ]} />
{/if}
  <style>
  button.tflt { border: none; font-family: var(--round); font-size: var(--t-m); font-weight: 800; cursor: pointer; }
  button.tflt.tord { font-family: var(--round); font-size: var(--t-s); font-weight: 800; }
  .tsearch {
    height: 36px;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 0 12px 0 10px;
    margin-left: 0;
    border-radius: var(--r-pill);
    background: var(--glass-chip);
    backdrop-filter: blur(10px);
    box-shadow: inset 0 1px 0 var(--glass-top), 0 0 0 1px var(--line), 0 2px 6px rgba(15, 23, 42, 0.05);
    transition: transform 0.2s cubic-bezier(0.2, 0.8, 0.3, 1);
    color: var(--ink-2);
  }
  .tsearch:hover {
    background: var(--face-hi);
    box-shadow: inset 0 1px 0 var(--glass-top), 0 0 0 1px var(--line-2), 0 3px 8px rgba(15, 23, 42, 0.08);
  }
  .tsearch:focus-within {
    background: var(--face);
    box-shadow: inset 0 1px 0 var(--glass-top), 0 0 0 2px var(--acc), 0 4px 14px color-mix(in srgb,var(--acc) 25%,transparent);
    color: var(--acc);
  }
  .tsearch .ts-ic {
    display: grid;
    place-items: center;
    flex: none;
    transition: color 0.2s;
  }
  .tsearch .ts-ic svg {
    width: 15px;
    height: 15px;
  }
  .tsearch { min-width: 0; flex: 0 1 auto; }
  .tsearch .ts-txt {
    border: none;
    background: transparent;
    font-family: inherit;
    font-size: var(--t-s);
    font-weight: 700;
    color: var(--ink-3);
    max-width: 190px;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-align: left;
    cursor: pointer;
    outline: none;
    padding: 0;
  }
  .tsearch.has-val .ts-txt { color: var(--ink); }
  .tsearch .ts-x {
    border: none;
    background: var(--line);
    color: var(--ink-2);
    border-radius: 50%;
    width: 18px;
    height: 18px;
    font-size: var(--t-xs);
    font-weight: 800;
    cursor: pointer;
    display: grid;
    place-items: center;
    padding: 0;
    flex: none;
    margin-right: -4px;
    transition: background 0.15s, color 0.15s, transform 0.1s;
  }
  .tsearch .ts-x:hover {
    background: var(--bad);
    color: var(--on);
    transform: scale(1.1);
  }

</style>
