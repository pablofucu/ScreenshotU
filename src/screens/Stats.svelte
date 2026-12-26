<script lang="ts">
  // Mi actividad: Semana, Días y rachas y Terminados (LB/RB), y «Tu año» con Y.
  import { untrack } from 'svelte';
  import { app } from '../lib/store.svelte';
  import { STATS_TABS, YEAR_CARDS, statsCats } from '../lib/controller.svelte';
  import TopBar from '../components/TopBar.svelte';
  import Hints from '../components/Hints.svelte';
  import { tabEnter } from '../lib/motion';
  import Year from './Year.svelte';
  import StatsWeek from './StatsWeek.svelte';
  import StatsFin from './StatsFin.svelte';
  import Dias from './stats/Dias.svelte';

  const VIEW_LABEL = { week: 'Semana', days: 'Días y rachas', fin: 'Terminados', year: 'Tu año jugando' };
  const TABS = STATS_TABS;
  // Pistas de Mi actividad, iguales en las tres pestañas: LB/RB pestaña, LT/RT categoría, cruceta en la tira del periodo, Y «Tu año», B volver.
  const COMMON: Array<[string, string, string]> = [['LB/RB', 'Pestaña', 'rb'], ['LT/RT', 'Categoría', 'rt'], ['Y', 'Tu año', 'y'], ['Start', 'Menú', 'menu'], ['B', 'Volver', 'b']];
  const cats = $derived(statsCats());
  const ci = $derived(cats.indexOf(app.statsCat));
  const catName = $derived(app.statsCat >= 0 && app.lib.platforms[app.statsCat]?.name ? app.lib.platforms[app.statsCat].name : 'Todas las categorías');
  const weekLabel = $derived.by(() => {
    const a = new Date(app.now); a.setHours(0, 0, 0, 0);
    a.setDate(a.getDate() - ((a.getDay() + 6) % 7) + 7 * app.weekOff);
    const b = new Date(a); b.setDate(b.getDate() + 6);
    if (app.weekOff === 0) return 'Esta semana';
    if (app.weekOff === -1) return 'Semana pasada';
    const f = (d: Date) => d.toLocaleDateString('es', { day: 'numeric', month: 'short' }).replace('.', '');
    return `${f(a)} – ${f(b)}`;
  });
  const weekCanOlder = $derived.by(() => {
    const a = new Date(app.now); a.setHours(0, 0, 0, 0);
    a.setDate(a.getDate() - ((a.getDay() + 6) % 7) + 7 * app.weekOff);
    return app.firstActivity > 0 && a.getTime() > app.firstActivity;
  });
  // Si las pestañas no caben, la activa se desplaza hasta verse.
  let vswEl = $state<HTMLElement>();
  let vswSlide = $state({ x: 0, w: 0, ready: false });
  // En el montaje inicial la pantalla ya entra con motion.enter(); tabEnter solo corre al cambiar de pestaña.
  let tabMounted = false;
  function onTabEnter(node: HTMLElement, dir: number) {
    if (!tabMounted) { tabMounted = true; return; }
    tabEnter(node, dir);
  }
  $effect(() => {
    void app.statsTab;
    void app.statsPrev;
    let raf = 0;
    queueMicrotask(() => {
      const on = vswEl?.querySelector<HTMLElement>('.o.gem');
      on?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
      if (!on) return;
      const x = on.offsetLeft, w = on.offsetWidth;
      const wasReady = untrack(() => vswSlide.ready);
      vswSlide = { x, w, ready: wasReady };
      if (!wasReady) raf = requestAnimationFrame(() => { vswSlide = { x, w, ready: true }; });
    });
    return () => cancelAnimationFrame(raf);
  });
</script>

<TopBar crumbs={app.statsTab === 'year' ? ['Inicio', 'Estadísticas', VIEW_LABEL.year] : ['Inicio', 'Estadísticas', 'Mi actividad']} />

<div class="sx">
  {#if app.statsTab === 'year'}
    {@const yi = app.years.indexOf(app.yearNow)}
    <span class="cat">Todas las categorías</span>
    <span class="gl">
      <span class="chev" class:dis={yi <= 0} data-hact="lb">{@render chev(true)}</span>
      {#key app.perKey}<span class="lbl {app.perDir >= 0 ? 'per-r' : 'per-l'}">{app.yearNow}</span>{/key}
      <span class="chev" class:dis={yi < 0 || yi >= app.years.length - 1} data-hact="rb">{@render chev(false)}</span>
    </span>
  {:else if app.statsTab === 'week'}
    {@render perCtl(weekLabel, weekCanOlder, app.weekOff < 0)}
  {:else if app.statsTab === 'fin'}
    {@const fi = app.finYearsNav.indexOf(app.finYear)}
    {@render catCtl()}
    {@render perCtl(String(app.finYear), fi > 0, fi >= 0 && fi < app.finYearsNav.length - 1)}
  {:else}
    {@const ys = app.years.includes(app.now.getFullYear()) ? app.years : [...app.years, app.now.getFullYear()].sort((a, b) => a - b)}
    {@const yi = ys.indexOf(app.daysYear)}
    {@render catCtl()}
    {@render perCtl(String(app.daysYear), yi > 0, yi >= 0 && yi < ys.length - 1)}
  {/if}
  <span class="gl vsw" class:slid={vswSlide.w > 0} bind:this={vswEl}>
    {#if vswSlide.w > 0}<span class="gslide" class:ready={vswSlide.ready} style="transform:translateX({vswSlide.x}px);width:{vswSlide.w}px" aria-hidden="true"></span>{/if}
    {#each TABS as v}
      <span class="o" class:gem={app.statsTab === v || (app.statsTab === 'year' && app.statsPrev === v)} data-hact="stab:{v}">{VIEW_LABEL[v]}</span>
    {/each}
  </span>
</div>

<!-- Categoría (LT/RT), la misma en las tres pestañas de Mi actividad. -->
{#snippet catCtl()}
  <span class="gl catc">
    <span class="chev" class:dis={ci <= 0} data-hact="lt">{@render chev(true)}</span>
    {#key app.statsCat}<span class="lbl pop-in">{catName}</span>{/key}
    <span class="chev" class:dis={ci >= cats.length - 1} data-hact="rt">{@render chev(false)}</span>
  </span>
{/snippet}
<!-- Periodo: se enfoca con la cruceta (arriba) y izquierda/derecha lo cambian. -->
{#snippet perCtl(label: string, older: boolean, newer: boolean)}
  <span class="gl per fx" class:f={app.focus === 'per'} data-k="per">
    <span class="chev" class:dis={!older} data-hact="pshift:-1">{@render chev(true)}</span>
    {#key app.perKey}<span class="lbl {app.perDir >= 0 ? 'per-r' : 'per-l'}">{label}</span>{/key}
    <span class="chev" class:dis={!newer} data-hact="pshift:1">{@render chev(false)}</span>
  </span>
{/snippet}

{#snippet chev(left: boolean)}
  <svg viewBox="0 0 12 12"><path d={left ? 'M7.5 2 3.5 6l4 4' : 'M4.5 2l4 4-4 4'} /></svg>
{/snippet}

{#key app.statsTab}
<div class="tab-stage {app.tabDir >= 0 ? 'tab-r' : 'tab-l'}" use:onTabEnter={app.tabDir}>
{#if app.statsTab === 'week'}
  <StatsWeek />
{:else if app.statsTab === 'fin'}
  <StatsFin />
{:else if app.statsTab === 'year'}
  <Year />
{:else if app.statsTab === 'days'}
  <Dias />
{/if}
</div>
{/key}

{#if app.statsTab === 'week' || app.statsTab === 'fin' || app.statsTab === 'days'}
  <Hints list={COMMON} />
{:else if app.statsTab === 'year'}
  <Hints list={[['A', app.yearCard >= YEAR_CARDS - 1 ? 'Cerrar' : 'Siguiente', 'a'], ['LB/RB', 'Año', 'rb'], ['B', 'Cerrar', 'b']]} />
{/if}

<style>
  /* Las pestañas se compactan y, si aun así no caben, se desplazan (la activa se centra con el efecto de abajo). */
  :global(.sx .vsw) { margin-left: auto; gap: 2px; padding: 4px; cursor: default; min-width: 0; flex-shrink: 1; overflow-x: auto; scrollbar-width: none; }
  :global(.sx .vsw::-webkit-scrollbar) { display: none; }
  /* Tira del periodo enfocada con la cruceta: anillo del acento y un leve rebote. */
  :global(.sx .gl.per) { transition: transform .25s var(--e-bounce), box-shadow .2s; }
  :global(.sx .gl.per.f) { transform: scale(1.05); box-shadow: 0 0 0 3px var(--acc), 0 6px 18px -6px color-mix(in srgb, var(--acc) 60%, transparent); }
  :global(.sx .gl.catc .lbl) { min-width: 210px; }
  :global(.sx .pop-in) { animation: popIn .32s var(--e-bounce) both; }
  @keyframes popIn { from { opacity: 0; transform: scale(.85); } to { opacity: 1; transform: none; } }
  :global(.sx .vsw .o) { display: grid; place-items: center; flex-shrink: 0; padding: 0 11px; height: 36px; border-radius: var(--r-pill); cursor: pointer; white-space: nowrap; font-size: var(--t-m); }
</style>
