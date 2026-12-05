<script lang="ts" module>
  import type { Achievement, AchievementSummary } from '../../lib/types';
  /** Juego de muestra para la tarjeta de logros (el que más logros tiene); se pide una vez mientras haya resultado. */
  let achSample: Promise<{ gameId: string; summary: AchievementSummary; list: Achievement[] } | null> | null = null;
</script>

<script lang="ts">
  import { app } from '../../lib/store.svelte';
  import { backend } from '../../lib/backend';
  import { ic, SET_ICON } from '../../lib/icons';
  import { comboButtons, hotkeyKeys, iconOf, monitorPos, previewOf, type Control } from '../../lib/settingsmeta';
  import { fmtDay } from '../../lib/format';
  import AchievementCard from '../AchievementCard.svelte';
  import Thumb from '../Thumb.svelte';
  import PreviewPad from './PreviewPad.svelte';
  import { GOAL_COL, type GoalKey } from '../../lib/readgoals';

  let { id, label, value, desc, ctl }: { id: string; label: string; value: string; desc: string; ctl: Control } = $props();

  const kind = $derived(previewOf(id));
  const I = (k: string) => ic(SET_ICON[k] ?? SET_ICON.sliders);

  /* ---------- datos de muestra de la biblioteca ---------- */
  const titles = $derived.by(() => {
    const plats = app.platform ? [app.platform, ...app.lib.platforms] : app.lib.platforms;
    for (const p of plats) {
      const ts = p.titles.filter((t) => !t.hidden && (t.cover || t.shots.length));
      if (ts.length >= 3) return ts;
    }
    return app.lib.platforms.flatMap((p) => p.titles).filter((t) => t.cover || t.shots.length);
  });
  const covers = $derived(titles.slice(0, 7).map((t) => ({ name: t.name, path: (t.cover ?? t.shots[0]?.path) as string })));
  /** Capturas de muestra: las del juego con más capturas, repartidas en días. */
  const shotSample = $derived.by(() => {
    const t = [...titles].sort((a, b) => b.shots.length - a.shots.length)[0];
    if (!t) return [] as Array<{ day: string; shots: string[] }>;
    const sorted = [...t.shots].sort((a, b) => b.date - a.date);
    const days: Array<{ day: string; key: string; shots: string[] }> = [];
    for (const s of sorted) {
      const key = new Date(s.date).toDateString();
      let d = days.find((x) => x.key === key);
      if (!d) { if (days.length === 3) continue; d = { day: fmtDay(s.date), key, shots: [] }; days.push(d); }
      if (d.shots.length < 4) d.shots.push(s.path);
    }
    if (app.config.shotsOrder === 'oldest') { days.reverse(); for (const d of days) d.shots.reverse(); }
    return days;
  });
  const flatShots = $derived(shotSample.flatMap((d) => d.shots).slice(0, 8));

  /* ---------- tarjeta de logros ---------- */
  let ach = $state<{ gameId: string; summary: AchievementSummary; list: Achievement[] } | null>(null);
  let achTried = $state(false);
  $effect(() => {
    if (kind !== 'achcard') return;
    let dead = false;
    achSample ??= backend.achievementsOverview().then(async (o) => {
      const g = [...o.games].sort((a, b) => b.unlocked - a.unlocked)[0];
      if (!g) return null;
      const [summary, list] = await Promise.all([
        backend.getAchievementsSummary(g.gameId, g.appId),
        backend.getGameAchievements(g.gameId, g.appId).catch(() => [] as Achievement[]),
      ]);
      return summary ? { gameId: g.gameId, summary, list } : null;
    }).catch(() => null);
    void achSample.then((r) => {
      if (!r) achSample = null;
      if (!dead) { ach = r; achTried = true; }
    });
    return () => { dead = true; };
  });
  const achTitle = $derived.by(() => {
    if (!ach) return null;
    for (const p of app.lib.platforms) for (const t of p.titles) if ((t.gameId ?? t.dir) === ach.gameId) return t;
    return null;
  });

  /* ---------- atajos, audio, monitor ---------- */
  const comboId = $derived(id === 'audiocombo' ? app.config.audioCombo : id === 'qmpad' ? app.config.overlayCombo : app.config.captureCombo);
  const mouseId = $derived(id === 'qmmouse' ? app.config.overlayMouse : app.config.captureMouse);
  const keys = $derived(hotkeyKeys(value));
  const mon = $derived(monitorPos(value));
  const dark = $derived(app.config.theme === 'dark');
  const goalCol = $derived(id.startsWith('goal') ? GOAL_COL[id.slice(4) as GoalKey]?.c : undefined);
  const goalMin = $derived(Number(/(\d+)\s*h/.exec(value)?.[1] ?? 0) * 60 + Number(/(\d+)\s*min/.exec(value)?.[1] ?? 0));

  const caption: Record<string, string> = {
    theme: 'Las dos a la vez', achcard: 'Ficha del juego', titles: 'Lista de juegos', shots: 'Capturas de un juego',
    coll: 'Pestaña de una colección', pad: 'Tu mando', keys: 'Tu teclado', mouse: 'Tu ratón', audio: 'Salidas de audio', monitor: 'Tus pantallas', goal: 'Anillo de Inicio',
  };
</script>

<div class="pv">
  <div class="pv-cap">
    {#if kind !== 'plain'}<i class="live"></i>Vista previa · {caption[kind]}{:else}Detalles{/if}
  </div>

  <div class="box" class:plain={kind === 'plain'}>
    {#if kind === 'theme'}
      <div class="themes">
        {#each [['light', 'Claro'], ['dark', 'Noche ahumada']] as [t, n] (t)}
          <div class="tcol" class:on={(t === 'dark') === dark}>
            <div class="mini" data-theme-sample={t}>
              <div class="m-top"><i></i><b></b></div>
              <div class="m-tiles"><span class="acc"></span><span></span><span></span><span></span></div>
              <div class="m-row"><span></span><span></span></div>
            </div>
            <span class="tn">{@html I(t === 'dark' ? 'moon' : 'sun')}{n}</span>
          </div>
        {/each}
      </div>
    {:else if kind === 'achcard'}
      {#if ach}
        <div class="achwrap"><div class="achscale">
          <AchievementCard gameId={ach.gameId} title={achTitle?.name ?? ''} coverPath={achTitle?.cover ?? achTitle?.shots[0]?.path ?? null} summary={ach.summary} list={ach.list} />
        </div></div>
      {:else}
        <div class="empty">{achTried ? 'Aún no hay logros en ningún juego' : 'Cargando un juego con logros…'}</div>
      {/if}
    {:else if kind === 'titles'}
      {#if app.config.titlesView === 'grid'}
        <div class="tgrid">{#each covers.slice(0, 6) as c, k (k)}<div class="cv" class:f={k === 0}><Thumb path={c.path} /></div>{/each}</div>
      {:else}
        <div class="tcar">{#each covers.slice(0, 5) as c, k (k)}<div class="cv c{k}"><Thumb path={c.path} /></div>{/each}</div>
      {/if}
    {:else if kind === 'shots'}
      {#if app.config.shotsView === 'days'}
        <div class="sdays">
          {#each shotSample.slice(0, 2) as d (d.day)}
            <div class="sday">{d.day}</div>
            <div class="srow">{#each d.shots as p (p)}<div class="sh"><Thumb path={p} /></div>{/each}</div>
          {/each}
        </div>
      {:else}
        <div class="sgrid">{#each flatShots as p (p)}<div class="sh"><Thumb path={p} /></div>{/each}</div>
      {/if}
      <span class="badge">{@html I('sort')}{app.config.shotsOrder === 'oldest' ? 'Más antiguas primero' : 'Más recientes primero'}</span>
    {:else if kind === 'coll'}
      <div class="coll {app.config.collectionsStyle === 'multi' ? 'multi' : 'aurora'}">
        <div class="ctab"><b>Favoritos de siempre</b><small>12 juegos</small></div>
        <div class="cbody"><i class="b1"></i><i class="b2"></i><i class="b3"></i>
          {#each covers.slice(0, 4) as c, k (k)}<div class="cv"><Thumb path={c.path} /></div>{/each}
        </div>
      </div>
    {:else if kind === 'pad'}
      <div class="padbox"><PreviewPad buttons={comboButtons(comboId)} /></div>
    {:else if kind === 'keys'}
      <div class="keys">
        {#if keys.length}
          {#each keys as k, i (i)}{#if i}<span class="plus">+</span>{/if}<span class="cap" class:wide={k.length > 3}>{k}</span>{/each}
        {:else}<span class="off">Sin atajo de teclado</span>{/if}
      </div>
    {:else if kind === 'mouse'}
      <svg class="mouse" viewBox="0 0 120 170" aria-hidden="true">
        <path class="mb" d="M60 8c-28 0-46 22-46 52v48c0 32 20 54 46 54s46-22 46-54V60C106 30 88 8 60 8z" />
        <path class="mk" d="M60 8c-28 0-46 22-46 52v6h46z" /><path class="mk" d="M60 8c28 0 46 22 46 52v6H60z" />
        <rect class="mk" class:on={mouseId === 'middle'} x="53" y="24" width="14" height="30" rx="7" />
        <rect class="mk" class:on={mouseId === 'x1'} x="8" y="92" width="10" height="22" rx="4" />
        <rect class="mk" class:on={mouseId === 'x2'} x="8" y="68" width="10" height="22" rx="4" />
      </svg>
    {:else if kind === 'audio'}
      <div class="outs">
        {#each app.audioOutputs.slice(0, 4) as o (o.id)}
          <div class="out" class:on={o.default}>{@html I(/auric|head/i.test(o.name) ? 'headphones' : 'speaker')}<span>{o.name}</span>{#if o.default}{@html I('checks')}{/if}</div>
        {:else}<div class="empty">No se encontraron salidas de audio</div>{/each}
      </div>
    {:else if kind === 'monitor'}
      <div class="mons">
        {#each Array.from({ length: mon.n }, (_, k) => k + 1) as k (k)}
          <div class="mon" class:on={k === mon.cur}><b>{k}</b>{#if k === mon.cur}<small>Aquí se abre</small>{/if}</div>
        {/each}
      </div>
    {:else if kind === 'goal'}
      <div class="goal">
        <svg viewBox="0 0 120 120" aria-hidden="true"><circle class="tr" cx="60" cy="60" r="48" /><circle class="fl" cx="60" cy="60" r="48" style="stroke-dasharray:{goalMin ? 301.6 : 0} 301.6;{goalCol ? `stroke:${goalCol}` : ''}" /></svg>
        <div class="gv"><b>{goalMin ? (goalMin >= 60 && goalMin % 60 === 0 ? `${goalMin / 60} h` : `${goalMin} min`) : 'Sin meta'}</b><small>al día</small></div>
      </div>
    {:else}
      <span class="big">{@html I(iconOf(id))}</span>
    {/if}
  </div>

  <h4>{label}</h4>
  {#if ctl.kind === 'switch'}
    <div class="state" class:on={ctl.on}><i></i>{ctl.on ? 'Activado' : 'Desactivado'}{#if ctl.extra} · {ctl.extra}{/if}</div>
  {:else if value && ctl.kind !== 'seg'}
    <div class="state val">{value}</div>
  {/if}
  <p class="desc">{desc}</p>
</div>

<style>
  .pv { display: flex; flex-direction: column; height: 100%; min-height: 0; }
  .pv-cap { display: flex; align-items: center; gap: var(--s-2); font-size: var(--t-s); font-weight: 800; letter-spacing: .04em; text-transform: uppercase; color: var(--ink-2); }
  .live { width: 8px; height: 8px; border-radius: 50%; background: var(--ok); box-shadow: 0 0 0 3px color-mix(in srgb, var(--ok) 25%, transparent); }
  .box { position: relative; flex: none; height: 256px; margin: var(--s-3) 0 var(--s-4); border-radius: var(--r-m); overflow: hidden; background: var(--glass-in); box-shadow: inset 0 0 0 1px var(--line); display: grid; place-items: center; }
  .box.plain { height: 120px; }
  h4 { margin: 0 0 var(--s-2); font-size: var(--t-xl); font-weight: 800; color: var(--ink); }
  .state { align-self: flex-start; display: flex; align-items: center; gap: var(--s-2); height: 30px; padding: 0 var(--s-3); border-radius: var(--r-pill); background: var(--glass-chip); box-shadow: inset 0 0 0 1px var(--line); font-size: var(--t-m); font-weight: 700; color: var(--ink-2); margin-bottom: var(--s-3); max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .state i { width: 10px; height: 10px; border-radius: 50%; background: var(--ink-3); flex: none; }
  .state.on { color: var(--ink); } .state.on i { background: var(--v1); box-shadow: 0 0 0 3px color-mix(in srgb, var(--v1) 30%, transparent); }
  .state.val { color: var(--f1); font-weight: 800; }
  .desc { margin: 0; font-size: var(--t-m); font-weight: 500; line-height: 1.4; color: var(--ink-2); overflow: hidden; display: -webkit-box; -webkit-line-clamp: 8; line-clamp: 8; -webkit-box-orient: vertical; }
  .empty { font-size: var(--t-m); font-weight: 700; color: var(--ink-2); padding: var(--s-5); text-align: center; }
  .big { width: 64px; height: 64px; border-radius: 20px; display: grid; place-items: center; color: var(--on); background: var(--gv); box-shadow: 0 8px 20px color-mix(in srgb, var(--v1) 35%, transparent); }
  .big :global(svg) { width: 34px; height: 34px; filter: drop-shadow(0 1px 2px rgba(0, 0, 0, .3)); }
  .badge { position: absolute; left: var(--s-3); bottom: var(--s-3); display: flex; align-items: center; gap: 6px; height: 28px; padding: 0 var(--s-3); border-radius: var(--r-pill); background: var(--glass-chip); box-shadow: 0 2px 8px rgba(0, 0, 0, .12); font-size: var(--t-s); font-weight: 800; color: var(--ink); }
  .badge :global(svg), .tn :global(svg), .out :global(svg) { width: var(--i-s); height: var(--i-s); flex: none; }

  /* Tema: una muestra de cada tema, con sus propios tokens */
  .themes { display: flex; gap: var(--s-4); }
  .tcol { display: flex; flex-direction: column; align-items: center; gap: var(--s-2); opacity: .6; transition: opacity var(--d-2), scale var(--d-2) var(--e-bounce); }
  .tcol.on { opacity: 1; scale: 1.06; }
  .mini { width: 176px; height: 108px; border-radius: var(--r-s); background: var(--face); padding: 10px; display: flex; flex-direction: column; gap: 8px; box-shadow: 0 6px 16px rgba(0, 0, 0, .14); }
  .tcol.on .mini { box-shadow: 0 0 0 3px var(--f1), 0 8px 20px color-mix(in srgb, var(--v1) 35%, transparent); }
  .m-top { display: flex; gap: 6px; align-items: center; } .m-top i { width: 14px; height: 14px; border-radius: 4px; background: var(--line-2); } .m-top b { width: 60px; height: 8px; border-radius: 4px; background: var(--panel); }
  .m-tiles { display: flex; gap: 6px; } .m-tiles span { flex: 1; height: 34px; border-radius: 6px; background: var(--panel); box-shadow: inset 0 0 0 1px var(--line); } .m-tiles .acc { background: var(--gf); }
  .m-row { display: flex; gap: 6px; } .m-row span { flex: 1; height: 22px; border-radius: 6px; background: var(--panel); }
  .tn { display: flex; align-items: center; gap: 6px; font-size: var(--t-s); font-weight: 800; color: var(--ink); }

  /* Tarjeta de logros real, escalada; sin clics (abriría la lista de logros) */
  .achwrap { width: 200px; height: 280px; scale: .86; pointer-events: none; }
  .achscale { position: relative; width: 200px; height: 280px; }
  .achscale :global(.dcover) { left: 0; top: 0; }

  /* Títulos y capturas con miniaturas reales */
  .cv, .sh { position: relative; overflow: hidden; border-radius: var(--r-xs); background: var(--line); }
  .cv :global(img), .sh :global(img) { width: 100%; height: 100%; object-fit: cover; display: block; }
  .tgrid { display: grid; grid-template-columns: repeat(3, 84px); gap: var(--s-2); }
  .tgrid .cv { height: 112px; }
  .tgrid .cv.f { box-shadow: 0 0 0 3px var(--f1); }
  .tcar { position: relative; width: 100%; height: 100%; }
  .tcar .cv { position: absolute; top: 50%; left: 50%; width: 96px; height: 136px; translate: -50% -50%; box-shadow: 0 6px 16px rgba(0, 0, 0, .2); }
  .tcar .c0 { scale: 1.2; z-index: 3; box-shadow: 0 0 0 3px var(--f1), 0 10px 24px rgba(0, 0, 0, .25); }
  .tcar .c1 { translate: calc(-50% - 112px) -50%; z-index: 2; } .tcar .c2 { translate: calc(-50% + 112px) -50%; z-index: 2; }
  .tcar .c3 { translate: calc(-50% - 204px) -50%; scale: .85; opacity: .7; } .tcar .c4 { translate: calc(-50% + 204px) -50%; scale: .85; opacity: .7; }
  .sgrid { display: grid; grid-template-columns: repeat(4, 92px); gap: 6px; margin-bottom: 28px; }
  .sgrid .sh, .srow .sh { height: 52px; }
  .sdays { display: flex; flex-direction: column; gap: 4px; width: 386px; margin-bottom: 28px; }
  .sday { font-size: var(--t-s); font-weight: 800; color: var(--ink-2); }
  .srow { display: grid; grid-template-columns: repeat(4, 92px); gap: 6px; }

  /* Colecciones */
  .coll { width: 380px; border-radius: var(--r-s); overflow: hidden; box-shadow: 0 6px 16px rgba(0, 0, 0, .14); }
  .ctab { display: flex; align-items: baseline; gap: var(--s-2); padding: 10px 14px; color: var(--on); background: var(--gf); }
  .ctab b { font-size: var(--t-l); font-weight: 800; } .ctab small { font-size: var(--t-s); font-weight: 700; opacity: .85; }
  .cbody { position: relative; display: grid; grid-template-columns: repeat(4, 1fr); gap: 8px; padding: 12px; overflow: hidden; background: var(--panel); }
  .cbody .cv { height: 104px; position: relative; z-index: 1; }
  .cbody i { position: absolute; width: 180px; height: 180px; border-radius: 50%; filter: blur(30px); opacity: .55; }
  .b1 { left: -40px; top: -60px; background: var(--arc-rojo); } .b2 { right: -30px; top: -20px; background: var(--arc-azul); } .b3 { left: 120px; bottom: -110px; background: var(--arc-amarillo); }
  .coll.multi .ctab { background: linear-gradient(100deg, var(--arc-rojo), var(--arc-violeta) 50%, var(--arc-azul)); }
  .coll.multi .cbody { background: linear-gradient(120deg, color-mix(in srgb, var(--arc-rojo) 22%, var(--tint-base)), color-mix(in srgb, var(--arc-azul) 22%, var(--tint-base))); }
  .coll.multi .cbody i { display: none; }

  /* Atajos */
  .padbox { width: 380px; height: 236px; }
  .keys { display: flex; align-items: center; gap: var(--s-3); }
  .cap { min-width: 72px; height: 72px; padding: 0 var(--s-4); border-radius: var(--r-s); display: grid; place-items: center; font-size: var(--t-xl); font-weight: 800; color: var(--on); background: var(--gf); box-shadow: inset 0 -5px 0 rgba(0, 0, 0, .18), 0 8px 18px color-mix(in srgb, var(--v1) 35%, transparent); }
  .plus { font-size: var(--t-2xl); font-weight: 800; color: var(--ink-3); }
  .off { font-size: var(--t-l); font-weight: 700; color: var(--ink-2); }
  .mouse { height: 210px; }
  .mb { fill: var(--panel); stroke: var(--line-2); stroke-width: 2.5; }
  .mk { fill: var(--glass-in); stroke: var(--line-2); stroke-width: 2; }
  .mk.on { fill: var(--f1); stroke: var(--f2); stroke-width: 3; filter: drop-shadow(0 0 6px color-mix(in srgb, var(--v1) 70%, transparent)); }

  /* Audio y pantallas */
  .outs { display: flex; flex-direction: column; gap: var(--s-2); width: 360px; }
  .out { display: flex; align-items: center; gap: var(--s-2); height: 42px; padding: 0 var(--s-3); border-radius: var(--r-s); background: var(--panel); font-size: var(--t-m); font-weight: 700; color: var(--ink-2); }
  .out span { flex: 1; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .out.on { color: var(--on); background: var(--gf); }
  .mons { display: flex; align-items: flex-end; gap: var(--s-4); }
  .mon { width: 120px; height: 76px; border-radius: var(--r-xs); background: var(--panel); box-shadow: inset 0 0 0 3px var(--line-2); display: flex; flex-direction: column; align-items: center; justify-content: center; position: relative; }
  .mon::after { content: ''; position: absolute; bottom: -14px; width: 34px; height: 10px; border-radius: 0 0 6px 6px; background: var(--line-2); }
  .mon b { font-size: var(--t-xl); font-weight: 800; color: var(--ink-2); }
  .mon.on { background: var(--gf); box-shadow: 0 8px 20px color-mix(in srgb, var(--v1) 35%, transparent); } .mon.on b, .mon.on small { color: var(--on); }
  .mon small { font-size: var(--t-s); font-weight: 700; }

  /* Meta diaria */
  .goal { position: relative; width: 176px; height: 176px; }
  .goal svg { width: 100%; height: 100%; rotate: -90deg; }
  .goal circle { fill: none; stroke-width: 12; stroke-linecap: round; }
  .goal .tr { stroke: var(--line); } .goal .fl { stroke: var(--v1); transition: stroke-dasharray var(--d-3) var(--e-soft); }
  .gv { position: absolute; inset: 0; display: flex; flex-direction: column; align-items: center; justify-content: center; }
  .gv b { font-size: var(--t-2xl); font-weight: 800; color: var(--ink); } .gv small { font-size: var(--t-s); font-weight: 700; color: var(--ink-2); }
</style>
