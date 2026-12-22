<script lang="ts">
  // Estadísticas › Semana, como la maqueta «Riel lateral» (docs/maquetas/estadisticas-semana/a.html) sin llamas, velas
  // ni lunas: riel de categorías a la izquierda (LB/RB o clic); a la derecha, un bloque grande con el total y las barras
  // de la semana, y debajo lo más jugado y las metas. Nunca mezcla categorías: «Todas» solo apila cada una con su color.
  import { onMount } from 'svelte';
  import { app } from '../lib/store.svelte';
  import { GOAL_KEYS, goalHistOf, goalMin, type GoalHist, type GoalKey } from '../lib/readgoals';
  import { addDays, fmtHM, weekReview, type WeekBlock } from '../lib/stats';
  import { statsCats } from '../lib/controller.svelte';
  import { catColor, catIcon, catTone } from '../lib/chiptone';
  import { IS_TAURI, backend } from '../lib/backend';
  import type { WeekAch } from '../lib/types';
  import type { ReadStats } from '../lib/novel-types';
  import StatChip from '../components/StatChip.svelte';
  import CIcon from '../components/CIcon.svelte';
  import MiniCover from '../components/MiniCover.svelte';

  const DIAS = 'LMXJVSD';
  const goals = $derived(Object.fromEntries(GOAL_KEYS.filter((k) => goalMin(app.config, k) > 0).map((k) => [k, goalMin(app.config, k)])) as Partial<Record<GoalKey, number>>);
  const hists = $derived(Object.fromEntries(GOAL_KEYS.map((k) => [k, goalHistOf(app.config, k)])) as Partial<Record<GoalKey, GoalHist>>);
  const W = $derived(weekReview(app.lib, app.weekOff, app.favs, app.playing, goals, app.now.getTime(), hists));
  const plat = (pi: number) => app.lib.platforms[pi];
  const parts = (ms: number) => { const m = Math.round(ms / 60000); return m < 60 ? { v: m, u: 'min' } : { v: Math.floor(m / 60), u: `h ${String(m % 60).padStart(2, '0')}` }; };
  const byPi = $derived(new Map(W.blocks.map((b) => [b.pi, b])));

  /* Riel: Todas y cada categoría de la biblioteca, en el mismo orden que LB/RB */
  const rail = $derived(statsCats().map((pi) => {
    if (pi < 0) return { pi, name: 'Todas', icon: 'grid', col: 'var(--acc)', ms: W.ms };
    const p = plat(pi);
    return { pi, name: p.name, icon: catIcon(p.id), col: catColor(p.id), ms: byPi.get(pi)?.ms ?? 0 };
  }));
  const sel = $derived(app.statsCat);
  const blocks = $derived<WeekBlock[]>(sel < 0 ? W.blocks : (byPi.get(sel) ? [byPi.get(sel)!] : []));
  const selCol = $derived(sel < 0 ? 'var(--acc)' : catColor(plat(sel)?.id ?? ''));
  const selName = $derived(sel < 0 ? 'Todo lo jugado y leído' : plat(sel)?.name ?? '');

  /* Total, diferencia con la semana anterior, días activos y media */
  const ms = $derived(sel < 0 ? W.ms : blocks[0]?.ms ?? 0);
  const prevMs = $derived(sel < 0 ? W.prevMs : blocks[0]?.prevMs ?? 0);
  const tot = $derived(parts(ms));
  const diff = $derived(ms - prevMs);
  const perDay = $derived(Array.from({ length: 7 }, (_, i) => blocks.reduce((a, b) => a + b.perDay[i], 0)));
  const activeN = $derived(perDay.filter((v) => v > 0).length);

  /* Barras: cada día apila sus categorías con su color. Con una categoría con meta, una raya blanca marca la meta.
     Un día brilla cuando cumple la meta de todas las categorías elegidas que la tienen. */
  const goalMin1 = $derived(sel >= 0 && blocks[0]?.goal ? (goals[plat(sel).id as GoalKey] ?? 0) : 0);
  const goalMs = $derived(goalMin1 * 60000);
  const barMax = $derived(Math.max(1, goalMs, ...perDay) * 1.08);
  const gBlocks = $derived(blocks.filter((b) => b.goal));
  const bars = $derived(Array.from({ length: 7 }, (_, i) => ({
    ms: perDay[i],
    met: perDay[i] > 0 && gBlocks.length > 0 && gBlocks.every((b) => b.goal!.perDay[i] >= 1),
    segs: blocks.filter((b) => b.perDay[i] > 0).map((b) => ({ col: catColor(plat(b.pi).id), h: (b.perDay[i] / barMax) * 100 })),
  })));
  const thisWk = $derived(app.weekOff === 0 ? 'esta semana' : 'esa semana');
  const todayI = $derived(app.weekOff === 0 ? (app.now.getDay() + 6) % 7 : -1);

  /* Lo más jugado o leído de la selección: nunca mezcla títulos de categorías distintas en un ranking */
  const tops = $derived(
    sel < 0
      ? blocks
          .map((b) => (b.top[0] && Math.round(b.top[0].ms / 60000) >= 1 ? { pi: b.pi, ti: b.top[0].ti, ms: b.top[0].ms, cat: b.name } : null))
          .filter((x): x is { pi: number; ti: number; ms: number; cat: string } => x !== null)
          .slice(0, 4)
      : (blocks[0]?.top ?? [])
          .map((x) => ({ pi: blocks[0].pi, ti: x.ti, ms: x.ms, cat: '' }))
          .filter((x) => Math.round(x.ms / 60000) >= 1)
          .slice(0, 4),
  );
  const kind = $derived(blocks.length && blocks.every((b) => b.kind === 'read') ? 'read' : 'play');

  /* Metas: una fila por categoría con meta, siete círculos (lleno = cumplida, medio = jugado sin llegar) */
  const rows = $derived(gBlocks.map((b) => ({
    pi: b.pi, name: b.name, col: catColor(plat(b.pi).id), met: b.goal!.met,
    days: b.perDay.map((v, i) => (b.goal!.perDay[i] >= 1 ? 'ok' : v > 0 ? 'hf' : '')),
  })));

  /* Logros de la semana, repartidos a su categoría por el juego (los de juegos sin categoría se ignoran) */
  let achs = $state<WeekAch[]>([]);
  const wFrom = $derived(W.range.from), wTo = $derived(W.range.to);
  $effect(() => {
    const from = wFrom, to = wTo;
    let live = true;
    backend.weekAchievements(from, to).then((l) => { if (live) achs = l; }).catch(() => { if (live) achs = []; });
    return () => { live = false; };
  });
  const achBy = $derived.by(() => {
    const where = new Map<string, number>();
    app.lib.platforms.forEach((p, pi) => p.titles.forEach((t) => { if (t.gameId) where.set(t.gameId, pi); }));
    const by = new Map<number, number>();
    for (const a of achs) { const pi = where.get(a.gameId); if (pi !== undefined) by.set(pi, (by.get(pi) ?? 0) + 1); }
    return by;
  });

  /* Terminados y lo demás destacado de la semana, al pie de las metas */
  const MON = ['ene', 'feb', 'mar', 'abr', 'may', 'jun', 'jul', 'ago', 'sep', 'oct', 'nov', 'dic'];
  const sunday = $derived(addDays(W.range.to, -1));
  const dm = (t: number) => { const d = new Date(t); return `${d.getDate()} ${MON[d.getMonth()]}`; };
  const fin = $derived(blocks.flatMap((b) => b.finished.map((ti) => plat(b.pi).titles[ti].name)));
  const tags = $derived.by(() => {
    const out: string[] = [];
    const mil = blocks.flatMap((b) => b.milestones.map((m) => ({ ...m, pi: b.pi }))).sort((a, b) => b.h - a.h)[0];
    if (mil) out.push(`${plat(mil.pi).titles[mil.ti].name} pasa de ${mil.h} h`);
    const ac = blocks.reduce((a, b) => a + (achBy.get(b.pi) ?? 0), 0);
    if (ac) out.push(`${ac} ${ac === 1 ? 'logro' : 'logros'}`);
    const sh = blocks.reduce((a, b) => a + b.shots, 0);
    if (sh) out.push(`${sh} ${sh === 1 ? 'captura' : 'capturas'}`);
    for (const b of blocks) if (b.consoleUntil !== undefined && b.consoleUntil < sunday) out.push(`Datos de Nintendo hasta el ${dm(b.consoleUntil)}`);
    return out.slice(0, 3);
  });

  /* Novelas japonesas: caracteres, velocidad y palabras nuevas de la semana (solo con esa categoría elegida) */
  let rs = $state<ReadStats | null>(null);
  const hasJvn = $derived(app.lib.platforms.some((p) => p.id === 'jvn'));
  onMount(() => {
    if (!hasJvn) return;
    import('../lib/ipc').then(({ invoke }) => invoke<ReadStats>('readstats_get', { gameId: null })).then((s) => (rs = s)).catch(() => {});
  });
  const jp = $derived.by(() => {
    if (!rs || sel < 0 || plat(sel)?.id !== 'jvn') return null;
    const d0 = Math.floor((W.range.from - new Date(W.range.from).getTimezoneOffset() * 60000) / 864e5);
    const wd = rs.days.filter((d) => d.day >= d0 && d.day < d0 + 7);
    // `readstats_get` solo devuelve los últimos 30 días: fuera de esa ventana no mostramos ceros falsos.
    if (!wd.length) return null;
    const chars = wd.reduce((a, d) => a + d.chars, 0), t = wd.reduce((a, d) => a + d.activeMs, 0);
    return { chars, cph: t > 0 ? Math.round(chars / (t / 3600000)) : 0, fresh: wd.reduce((a, d) => a + d.newKnown, 0) };
  });
  const nf = (n: number) => n.toLocaleString('es-ES');
  const tone = $derived(sel < 0 ? 4 : catTone(plat(sel)?.id ?? ''));
</script>

<!-- `cpane` da a las tarjetas el estilo de los chips de Estadísticas (chips.css); aquí no hay desplazamiento. -->
<div class="wkp cpane">
  <nav class="rail glass">
    <div class="rh">Categoría</div>
    {#each rail as r, i (r.pi)}
      <div class="ri" class:on={r.pi === sel} class:zero={r.ms === 0} style="--c:{r.col};--i:{i}" data-hact="cat:{r.pi}">
        <span class="ic"><CIcon name={r.icon} class="" /></span>
        <span class="tx"><span class="nm">{r.name}</span><span class="tm">{r.ms > 0 ? `${fmtHM(r.ms)} ${thisWk}` : `Nada ${thisWk}`}</span></span>
        <i class="bar"></i>
      </div>
    {/each}
  </nav>

  {#key sel}
  <div class="main" style="--c:{selCol}">
    <StatChip k="wk0" cls="hero" {tone}>
      <div class="sum">
        <div class="k">{selName}</div>
        <div class="tot">{tot.v}<small>{tot.u}</small></div>
        {#if ms > 0 || prevMs > 0}<div class="ln"><b class:up={diff >= 0} class:dn={diff < 0}>{diff >= 0 ? '+' : '−'}{fmtHM(Math.abs(diff))}</b> que la semana {app.weekOff === 0 ? 'pasada' : 'anterior'}</div>{/if}
        <div class="ln mute">{activeN} de 7 días{activeN ? ` · media de ${fmtHM(ms / activeN)}` : ''}</div>
        {#if goalMs}<div class="ln mute">La raya blanca es tu meta de {goalMin1} min</div>{/if}
      </div>
      <div class="chart">
        {#each bars as b, i}
          <div class="col" class:today={i === todayI} style="--i:{i}">
            <div class="tube" class:met={b.met}>
              {#if goalMs}<b class="gt" style="bottom:{(goalMs / barMax) * 100}%"></b>{/if}
              {#each b.segs as s}<i style="--h:{s.h}%;--k:{s.col}"></i>{/each}
            </div>
            <span class="lb">{DIAS[i]}</span>
            <span class="v">{b.ms > 0 ? fmtHM(b.ms) : '—'}</span>
          </div>
        {/each}
      </div>
    </StatChip>

    <StatChip k="wk1" cls="tops" {tone} label={sel < 0 ? 'Lo más activo por categoría' : kind === 'read' ? 'Lo más leído' : 'Lo más jugado'} act={tops[0] ? `sr:${tops[0].pi}:${tops[0].ti}` : undefined}>
      {#if tops.length}
        <div class="tl">
          {#each tops as r, i (r.pi + ':' + r.ti)}
            {@const t = plat(r.pi).titles[r.ti]}
            <div class="t" style="--i:{i}" data-hact="sr:{r.pi}:{r.ti}" title={r.cat ? `${r.cat}: ${t.name}` : t.name}><MiniCover {t} acc={catColor(plat(r.pi).id)} /><b>{t.name}</b><span><i class="dot" style="background:{catColor(plat(r.pi).id)}"></i>{fmtHM(r.ms)}</span></div>
          {/each}
        </div>
      {:else}
        <div class="none">Nada {thisWk}.</div>
      {/if}
    </StatChip>

    <StatChip k="wk2" cls="goals" {tone} label={jp ? 'Lectura en japonés' : 'Metas de la semana'}>
      {#if jp}
        <div class="jp"><div><b>{nf(jp.chars)}</b><span>caracteres</span></div><div><b>{nf(jp.cph)}/h</b><span>velocidad</span></div><div><b>{nf(jp.fresh)}</b><span>palabras nuevas</span></div></div>
      {/if}
      {#if rows.length}
        {#each rows as r, j (r.pi)}
          <div class="mrow" style="--c:{r.col}">
            <b>{r.name}</b>
            <span class="ds">{#each r.days as d, i}<i class={d} style="--i:{i + j * 7}"></i>{/each}</span>
            <span class="mute">{r.met} de 7</span>
          </div>
        {/each}
      {:else if !jp}
        <div class="none">Sin meta diaria en esta categoría.</div>
      {/if}
      {#if fin.length || tags.length}
        <div class="foot">
          {#if fin.length}<div class="fin">Terminado {thisWk}: <b>{fin.join(', ')}</b></div>{/if}
          {#if tags.length}<div class="tags">{#each tags as g}<span>{g}</span>{/each}</div>{/if}
        </div>
      {/if}
    </StatChip>
  </div>
  {/key}
</div>

<style>
  /* Lienzo 1280×720: riel de 248 px y, a su derecha, el bloque grande arriba y dos paneles debajo. */
  .wkp{position:absolute;left:48px;right:48px;top:144px;bottom:76px;padding:0;transition:none;display:grid;grid-template-columns:248px 1fr;gap:var(--s-4)}

  /* Riel de categorías */
  .rail{display:flex;flex-direction:column;gap:6px;padding:12px;border-radius:var(--r-m);overflow-y:auto;scrollbar-width:none;min-height:0}
  .rh{padding:2px 8px 4px;font:800 var(--t-xs)/1 var(--round);letter-spacing:.06em;text-transform:uppercase;color:var(--ink-3)}
  .ri{display:flex;align-items:center;gap:10px;min-height:50px;padding:6px 10px;border-radius:var(--r-s);cursor:pointer;color:var(--ink);
    transition:background .2s,box-shadow .2s,transform .25s var(--e-bounce);animation:railIn .4s var(--e-bounce) both;animation-delay:calc(var(--i)*35ms)}
  .ri:hover{transform:translateX(3px)}
  .ri .ic{display:grid;place-items:center;flex:none;width:34px;height:34px;border-radius:10px;color:#fff;background:var(--c)}
  .ri .ic :global(svg){width:19px;height:19px;filter:drop-shadow(0 1px 1.5px rgba(0,0,0,.3))}
  .ri .tx{display:flex;flex-direction:column;gap:2px;min-width:0}
  .ri .nm{font:700 var(--t-m)/1.15 var(--round);white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .ri .tm{font:600 var(--t-s)/1.1 var(--round);color:var(--ink-2);white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .ri .bar{margin-left:auto;flex:none;width:6px;align-self:stretch;border-radius:3px;background:var(--c);opacity:.25;transition:opacity .2s}
  .ri.zero .ic{opacity:.55}
  .ri.on{background:var(--face-hi);box-shadow:0 0 0 3px var(--c),0 10px 22px -10px var(--c);transform:scale(1.03)}
  .ri.on .bar{opacity:1}
  @keyframes railIn{from{opacity:0;transform:translateX(-14px)}}

  .main{display:grid;grid-template-columns:1fr 1fr;grid-template-rows:244px minmax(0,1fr);gap:var(--s-4);min-height:0}
  .main :global(.st.st){position:relative;height:auto;min-height:0;animation:cardIn .42s var(--e-bounce) both}
  .main :global(.st.f),.main :global(.st:hover){transform:scale(1.018)}
  .main :global(.hero.f),.main :global(.hero:hover){transform:scale(1.012)}
  .main :global(.st:nth-child(2)){animation-delay:80ms}
  .main :global(.st:nth-child(3)){animation-delay:140ms}
  .main :global(.st .face){padding:14px 18px;gap:10px;height:100%;box-sizing:border-box}
  .main :global(.st .face > .x-k){font:800 var(--t-l)/1.2 var(--round);color:var(--ink);letter-spacing:0;text-transform:none}
  .main :global(.hero){grid-column:1/3}
  .main :global(.hero .face){display:grid;grid-template-columns:240px 1fr;gap:24px;align-items:end;padding:18px 22px}
  @keyframes cardIn{from{opacity:0;transform:translateY(12px) scale(.97)}}

  /* Resumen */
  .sum{display:flex;flex-direction:column;gap:4px;align-self:stretch;justify-content:flex-end}
  .k{font:800 var(--t-xs)/1.2 var(--round);letter-spacing:.06em;text-transform:uppercase;color:var(--ink-3)}
  .tot{margin:6px 0 6px;font:900 var(--t-3xl)/1 var(--round);color:var(--ink);letter-spacing:-.02em}
  .tot small{font-size:var(--t-l);font-weight:800;margin-left:4px;color:var(--ink-2)}
  .ln{font:600 var(--t-m)/1.3 var(--round);color:var(--ink)}
  .mute{color:var(--ink-2)}
  .up{color:var(--ok);font-weight:800}
  .dn{color:var(--bad);font-weight:800}

  /* Barras de la semana: un carril redondeado por día con sus categorías apiladas */
  .chart{display:grid;grid-template-columns:repeat(7,1fr);gap:12px;height:100%;min-height:0}
  .col{display:flex;flex-direction:column;align-items:center;justify-content:flex-end;gap:6px;min-height:0}
  .tube{position:relative;width:100%;max-width:50px;flex:1;min-height:0;border-radius:18px;overflow:hidden;display:flex;flex-direction:column-reverse;
    background:color-mix(in srgb,var(--ink-3) 10%,transparent);box-shadow:inset 0 2px 6px rgba(40,50,70,.14);transition:box-shadow .3s}
  .tube i{display:block;flex:none;height:var(--h);background:linear-gradient(0deg,var(--k),color-mix(in srgb,var(--k) 62%,white));
    box-shadow:0 0 12px color-mix(in srgb,var(--k) 60%,transparent),inset 0 1px 0 rgba(255,255,255,.5);
    transform-origin:bottom;animation:grow .7s cubic-bezier(.2,.8,.2,1) both;animation-delay:calc(120ms + var(--i)*70ms)}
  .tube i:last-child{border-radius:12px 12px 0 0}
  .tube.met{box-shadow:inset 0 2px 6px rgba(40,50,70,.12),0 0 16px color-mix(in srgb,var(--c) 55%,transparent)}
  .col.today .tube{box-shadow:inset 0 0 0 2px var(--c),inset 0 2px 6px rgba(40,50,70,.12)}
  .gt{position:absolute;left:4px;right:4px;height:3px;margin-bottom:-1px;border-radius:2px;background:#fff;z-index:2;
    box-shadow:0 0 0 1px var(--c),0 0 8px var(--c);animation:fade .5s ease .8s both}
  .lb{font:700 var(--t-s)/1.3 var(--round);color:var(--ink-3);padding:0 9px;border-radius:var(--r-pill)}
  .col.today .lb{color:#fff;text-shadow:0 1px 2px rgba(0,0,0,.35);background:var(--c);box-shadow:0 0 10px color-mix(in srgb,var(--c) 60%,transparent)}
  .v{height:14px;font:800 var(--t-xs)/1 var(--round);color:var(--ink-2);white-space:nowrap}
  @keyframes grow{from{transform:scaleY(0)}}
  @keyframes fade{from{opacity:0}}

  /* Lo más jugado: portadas en fila */
  .tl{display:flex;gap:14px;min-height:0}
  .t{display:flex;flex-direction:column;gap:5px;flex:none;width:84px;cursor:pointer;animation:cardIn .4s var(--e-bounce) both;animation-delay:calc(180ms + var(--i)*60ms)}
  .t :global(.mcov){flex:none;width:68px;height:100px;border-radius:var(--r-s);box-shadow:0 6px 14px -6px rgba(20,26,36,.45)}
  .t > b{font:700 var(--t-s)/1.2 var(--round);color:var(--ink);max-height:2.4em;overflow:hidden;display:-webkit-box;-webkit-line-clamp:2;line-clamp:2;-webkit-box-orient:vertical}
  .t > span:last-child{display:flex;align-items:center;gap:5px;font:600 var(--t-s)/1 var(--round);color:var(--ink-2)}
  .dot{width:10px;height:10px;border-radius:50%;flex:none}
  .none{font:600 var(--t-m)/1.4 var(--round);color:var(--ink-2)}

  /* Metas: siete círculos por categoría */
  .mrow{display:grid;grid-template-columns:minmax(0,1fr) auto auto;align-items:center;gap:12px;font:700 var(--t-m)/1.2 var(--round);color:var(--ink)}
  .mrow > b{white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .mrow .mute{font-weight:600;font-size:var(--t-s)}
  .ds{display:flex;gap:6px}
  .ds i{display:block;width:22px;height:22px;border-radius:50%;box-sizing:border-box;border:3px solid var(--c);opacity:.35;
    animation:pop .35s var(--e-bounce) both;animation-delay:calc(160ms + var(--i)*18ms)}
  .ds i.ok{background:var(--c);opacity:1}
  .ds i.hf{opacity:.75;background:linear-gradient(to top,var(--c) 50%,transparent 50%)}
  @keyframes pop{from{transform:scale(.4);opacity:0}}
  .jp{display:grid;grid-template-columns:repeat(3,1fr);gap:10px}
  .jp div{padding:10px;border-radius:var(--r-s);background:color-mix(in srgb,var(--c) 16%,transparent)}
  .jp b{display:block;font:800 var(--t-xl)/1.1 var(--round);color:var(--ink)}
  .jp span{font:600 var(--t-s)/1.2 var(--round);color:var(--ink-2)}
  .foot{margin-top:auto;display:flex;flex-direction:column;gap:6px}
  .fin{font:600 var(--t-m)/1.3 var(--round);color:var(--ink);white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .tags{display:flex;flex-wrap:wrap;gap:5px}
  .tags span{padding:3px 9px;border-radius:var(--r-pill);font:600 var(--t-xs)/1.3 var(--round);color:var(--ink-2);background:color-mix(in srgb,var(--ink) 7%,transparent)}
</style>
