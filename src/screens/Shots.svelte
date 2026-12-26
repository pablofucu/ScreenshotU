<script lang="ts">
  import { app, SORT_LABEL } from '../lib/store.svelte';
  import { ICON, RAINBOW } from '../lib/icons';
  import { orderedPlatforms, sectionRainbowIdx } from '../lib/sections';
  import { fmt, fmtDay, fmtDayShort, fmtDur, fmtMonth, fmtShort, naiveNow, resText, nCapturas } from '../lib/format';
  import { GRID_VIEW_H, curLayout, daysOn } from '../lib/controller.svelte';
  import TopBar from '../components/TopBar.svelte';
  import Hints from '../components/Hints.svelte';
  import Thumb from '../components/Thumb.svelte';

  const T = $derived(app.cur);
  const activeTitle = $derived(app.platform?.titles[app.t]);
  const shots = $derived(T.shots);
  const L = $derived(curLayout());
  // Desplazamiento virtual: solo existen en el DOM las miniaturas (y cabeceras) cercanas a la zona visible.
  const lo = $derived(app.goff - L.h - 60);
  const hi = $derived(app.goff + GRID_VIEW_H + 60);
  const idx = $derived.by(() => {
    const y = L.y;
    const n = y.length;
    if (!n) return [];
    let l = 0, r = n;
    while (l < r) {
      const m = (l + r) >> 1;
      if (y[m] <= lo) l = m + 1;
      else r = m;
    }
    const start = l;
    l = start; r = n;
    while (l < r) {
      const m = (l + r) >> 1;
      if (y[m] < hi) l = m + 1;
      else r = m;
    }
    const end = l;
    const out: number[] = new Array(end - start);
    for (let i = start; i < end; i++) out[i - start] = i;
    return out;
  });
  const heads = $derived.by(() => {
    const h = L.heads;
    const n = h.length;
    if (!n) return [];
    let l = 0, r = n;
    while (l < r) {
      const m = (l + r) >> 1;
      if (h[m].y <= lo) l = m + 1;
      else r = m;
    }
    const start = l;
    l = start; r = n;
    while (l < r) {
      const m = (l + r) >> 1;
      if (h[m].y < hi) l = m + 1;
      else r = m;
    }
    return h.slice(start, l);
  });
  const ratio = $derived(Math.min(1, GRID_VIEW_H / L.total));
  const cur = $derived(shots[app.s]);
  const albumPlats = $derived(orderedPlatforms(app.lib.platforms).filter(({ p }) => p.titles.some((t) => !t.hidden && t.shots.length > 0)));
  const albumPlat = $derived(app.isAlbum && app.albumMode !== 'all' && app.albumMode !== 'favs' ? app.lib.platforms.find((p) => p.id === app.albumMode) : undefined);
  const crumbs = $derived(
    app.isAlbum
      ? (app.albumMode === 'favs' ? ['Inicio', 'Álbum', 'Favoritas'] : albumPlat ? ['Inicio', 'Álbum', albumPlat.name] : ['Inicio', 'Álbum'])
      : ['Inicio', app.platform?.name ?? '', T.name]
  );
  const coverPath = $derived(T.cover ?? shots[0]?.path);
  const title = $derived(!app.isAlbum ? (app.collTitle ?? app.platform?.titles[app.t]) : undefined);
  const members = $derived(title?.members);
  const days = $derived(L.days);
  const wantDays = $derived(app.config.shotsView === 'days');

  // Los filtros de una colección o del Álbum se mantienen centrados al cambiar con el mando.
  let sfEl = $state<HTMLElement>();
  $effect(() => {
    void app.sagaFilter;
    void app.albumMode;
    const on = sfEl?.querySelector<HTMLElement>('.sf.on');
    if (sfEl && on) sfEl.scrollLeft = on.offsetLeft - sfEl.clientWidth / 2 + on.offsetWidth / 2;
  });

  // Minutos jugados ese día (solo de los últimos 7 días, que es lo que guarda la ficha).
  function played(date: number) {
    if (!title || members) return 0;
    const ago = Math.floor(naiveNow() / 864e5) - Math.floor(date / 864e5);
    return ago >= 0 && ago < 7 ? (title.week?.[6 - ago] ?? 0) : 0;
  }

  // Línea de tiempo: una marca por mes (la primera cabecera de cada mes), sin solapar etiquetas.
  const TRACK = 440;
  const months = $derived.by(() => {
    const out: Array<{ y: number; l: string }> = [];
    let last = '', lastY = -99;
    for (const h of L.heads) {
      const l = fmtMonth(h.date);
      if (l === last) continue;
      last = l;
      const y = (h.y / L.total) * TRACK;
      if (y - lastY < 16) continue;
      out.push({ y, l });
      lastY = y;
    }
    return out;
  });
  const knob = $derived(L.total > GRID_VIEW_H ? (app.goff / L.total) * TRACK : 0);
</script>

<TopBar {crumbs} />
<div class="ghead">
  <div class="glass mini" data-hero={!app.isAlbum && !T.isFavs && !app.collOpen && activeTitle ? `shots-all:${activeTitle.gameId ?? activeTitle.dir}` : undefined}>
    <div class="face">
      {#if T.isFavs}<span class="mstar">{@html ICON.starY}</span>{:else if app.isAlbum}<span class="malbum">{@html ICON.album}</span>{:else if coverPath}<Thumb path={coverPath} />{/if}
    </div>
  </div>
  <h3>{T.name}</h3>
  <span class="tag">{nCapturas(shots.length)}</span>
  {#if app.isAlbum}
    <div class="sfilter" bind:this={sfEl}>
      <span class="sf" class:on={app.albumMode === 'all'} data-hact="album:all">Todas</span>
      <span class="sf" class:on={app.albumMode === 'favs'} data-hact="album:favs">Favoritas</span>
      {#each albumPlats as { p } (p.id)}
        <span class="sf" class:on={app.albumMode === p.id} data-hact="album:{p.id}"><i class="sdot" style="background:{RAINBOW[sectionRainbowIdx(p.id)].c}"></i>{p.name}</span>
      {/each}
    </div>
  {:else if members}
    <div class="sfilter" bind:this={sfEl}>
      <span class="sf" class:on={app.sagaFilter < 0} data-hact="saga:-1">Todos</span>
      {#each members as m, k (m.id)}<span class="sf" class:on={app.sagaFilter === k} data-hact="saga:{k}">{m.name}</span>{/each}
    </div>
  {:else}
    <span class="soft">{SORT_LABEL[app.sortMode]}</span>
  {/if}
  {#if wantDays && !days}<span class="soft">Por días: solo con orden por fecha</span>{/if}
  {#if app.selMode}<span class="tag selchip">Selección · {app.sel.size}</span>{/if}
  <span class="date" class:up={app.isAlbum || !!members}>{cur ? [fmt(cur.date), resText(cur.width, cur.height)].filter(Boolean).join(' · ') : ''}</span>
</div>
<div class="gview" class:days>
  <div class="gtrack" style="height:{L.total}px;transform:translateY({-app.goff}px)">
    {#each heads as h (h.first)}
      {@const m = played(h.date)}
      {@const wide = h.cols >= 3}
      <div class="dhead" class:mid={h.x > 68} style="top:{h.y}px;left:{h.x}px;width:{h.cols * 224 - 18}px">{wide ? fmtDay(h.date) : fmtDayShort(h.date)}<span>{wide && m > 0 ? `· jugado ${fmtDur(m * 60)} ` : ''}· {wide ? nCapturas(h.n) : h.n}</span></div>
    {/each}
    {#each idx as i (shots[i].path)}
      <div class="glass shot fx" class:sm={days} class:f={app.focus === 'shot' + i} class:fav={app.favs.has(shots[i].path)} class:checked={app.sel.has(shots[i].path)} data-k="shot{i}" data-act="shot:{i}" data-hero="shot:{shots[i].path}" data-i={i}
        style="left:{L.x[i]}px;top:{L.y[i]}px;width:{L.w}px;height:{L.h}px">
        <div class="face"><Thumb path={shots[i].path} /><span class="star" class:burst={app.favBurst.path === shots[i].path}>{@html ICON.starY}{#if app.favBurst.path === shots[i].path}<svg class="fsparks" viewBox="0 0 40 40" aria-hidden="true"><line x1="20" y1="2" x2="20" y2="8" /><line x1="35.6" y1="11" x2="30.4" y2="14" /><line x1="35.6" y1="29" x2="30.4" y2="26" /><line x1="20" y1="38" x2="20" y2="32" /><line x1="4.4" y1="29" x2="9.6" y2="26" /><line x1="4.4" y1="11" x2="9.6" y2="14" /></svg>{/if}</span>{#if (members || app.isAlbum) && shots[i].game}<span class="gbadge">{shots[i].game}</span>{/if}{#if app.selMode}<span class="chk" class:pop={app.selBurst.path === shots[i].path}>{@html app.sel.has(shots[i].path) ? ICON.check : ''}</span>{/if}</div>
      </div>
    {/each}
  </div>
  {#if shots.length === 0}
    <div class="empty gempty">
      {@html app.albumMode === 'favs' ? ICON.star : ICON.image}
      <h3>{app.albumMode === 'favs' ? 'Aún no hay favoritas' : 'Sin capturas aquí'}</h3>
      <p>{app.albumMode === 'favs' ? 'Marca tus mejores capturas con X para reunirlas en esta vista.' : 'Todavía no hay capturas en esta vista.'}</p>
    </div>
  {/if}
</div>
{#if days}
  <div class="tline" style="height:{TRACK}px">
    <div class="ln"></div>
    {#each months as m (m.l)}<span class="mo" style="top:{m.y}px">{m.l}</span><span class="tk" style="top:{m.y}px"></span>{/each}
    <span class="kn" style="top:{knob}px"></span>
    {#if cur}<span class="kl" style="top:{knob}px">{fmtShort(cur.date)}</span>{/if}
  </div>
{:else}
  <div class="sbar"><i style="height:{440 * ratio}px;top:{L.total > GRID_VIEW_H ? (app.goff / (L.total - GRID_VIEW_H)) * (440 - 440 * ratio) : 0}px"></i></div>
{/if}
<Hints list={[
  ['Start', 'Menú', 'menu'],
  ['View', wantDays ? 'Continua' : 'Por días', 'view'],
  ...(members ? [['LB/RB', 'Juego', 'rb'] as [string, string, string]] : app.isAlbum ? [['LB/RB', 'Filtro', 'rb'] as [string, string, string]] : []),
  ['X', 'Favorita', 'x'],
  ['A', app.selMode ? 'Marcar' : 'Ver', 'a'],
  ['B', app.selMode ? 'Listo' : 'Volver', 'b'],
]} />
