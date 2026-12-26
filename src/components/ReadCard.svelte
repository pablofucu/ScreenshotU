<script lang="ts">
  // Ficha de rachas de Inicio, de una cara por categoría (vn, jvn, pc, switch). Rota sola cada 6 s
  // (salvo con el foco encima o un menú abierto), con las activas primero y las que piden algo hoy delante.
  // Se cambia a mano con LB/RB o los puntos.
  import { untrack } from 'svelte';
  import { fly, fade } from 'svelte/transition';
  import { app } from '../lib/store.svelte';
  import { FREE_MAX, GOAL_COL, goalMin, holidayEndDay, isHoliday, type GoalKey, type GoalTrack } from '../lib/readgoals';
  import { createReadRings } from '../lib/readrings.svelte';
  import { fmtGoal, shortDate } from '../lib/readfmt';
  import ReadRings from './ReadRings.svelte';
  import CopeteNieve from './racha/CopeteNieve.svelte';
  import IconoRacha from './racha/IconoRacha.svelte';

  let { left, w }: { left: number; w: number } = $props();

  const ROTATE_MS = 6000;
  const keys = $derived(app.goalKeys);
  const rr = createReadRings({ keys: () => app.goalKeys, size: 22, stroke: 3.5, gap: 1.3, empty: '' });

  const isOn = (t: GoalTrack) => t.streak > 0 || t.owe > 0;
  /** 0: deuda o plazo; 1: falta la meta de hoy (o por encender); 2: hoy ya cuenta. */
  const need = (t: GoalTrack) => (t.urgent || t.owe > 0 ? 0 : !t.done || rr.pending(t) ? 1 : 2);

  // Activas primero (las que piden algo hoy delante, luego la racha más larga); las apagadas al final.
  const order = $derived.by(() => {
    const ts = keys.map((k, i) => ({ k, i, t: rr.tracks.find((x) => x.key === k) }));
    const rank = (x: (typeof ts)[number]) => (x.t && isOn(x.t) ? need(x.t) : 3);
    return ts
      .sort((a, b) => rank(a) - rank(b) || (b.t?.streak ?? 0) - (a.t?.streak ?? 0) || a.i - b.i)
      .map((x) => x.k);
  });
  const onOf = (g: GoalKey) => { const t = rr.tracks.find((x) => x.key === g); return !!t && isOn(t); };

  $effect(() => { app.homeGoalOrder = order; });

  // Al montar Inicio se empieza por la primera del orden.
  untrack(() => { app.homeGoal = order[0] ?? keys[0] ?? ''; });
  $effect(() => {
    if (keys.length && (!app.homeGoal || !keys.includes(app.homeGoal))) app.homeGoal = order[0] ?? keys[0];
  });

  // Rotación: se para con el foco en la ficha o un menú abierto, y vuelve a contar tras cada cambio a mano.
  const paused = $derived(app.focus === 'read' || !!app.overlay);
  $effect(() => {
    void app.homeGoal;
    if (paused || order.length < 2) return;
    const h = setTimeout(() => {
      const i = order.indexOf(app.homeGoal as GoalKey);
      app.homeGoal = order[(i + 1) % order.length];
    }, ROTATE_MS);
    return () => clearTimeout(h);
  });

  const k = $derived(app.homeGoal);
  // Hacia dónde entra la cara nueva: desde la derecha si avanza en el orden, desde la izquierda si vuelve.
  let dir = $state(1);
  let prev = '';
  $effect.pre(() => {
    const cur = k;
    untrack(() => {
      const a = order.indexOf(prev as GoalKey), b = order.indexOf(cur as GoalKey);
      dir = a < 0 || b < 0 || b > a || (a === order.length - 1 && b === 0) ? 1 : -1;
      prev = cur;
    });
  });
  const activeGoal = $derived(k ? (rr.tracks.find((x) => x.key === k)?.goal ?? goalMin(app.config, k)) : 0);
  const isChristmas = $derived(isHoliday(rr.today));
  const xmasEnd = $derived(isChristmas ? shortDate(holidayEndDay(rr.today)) : '');
</script>

{#if k}
  <div class="hsect" style="left:{left}px">
    Rachas
    {#if isChristmas}
      <span class="fest-mini-tag"><IconoRacha name="snow" size={12} strokeWidth={2.3} />Tregua</span>
    {/if}
  </div>
  {#if keys.length > 1}
    <div class="rind" style="right:{1280 - left - w}px">
      <span class="rdots">
        {#each order as g (g)}
          <i class:on={g === k} class:off={!onOf(g)} style="--c:{GOAL_COL[g].c}" data-hact="hgoal:{g}" title={GOAL_COL[g].name}></i>
        {/each}
      </span>
    </div>
  {/if}
  <div class="glass rcard rread fx" class:frosted-rim={isChristmas} class:f={app.focus === 'read'} data-k="read" data-act="read" data-hero="home:read" style="left:{left}px;width:{w}px;--acc:var(--acc)">
    {#if isChristmas}<CopeteNieve variant="card" />{/if}
    <span class="card-glow" aria-hidden="true"></span>
    <div class="face">
      {#key k}
        <div class="rface" in:fly={{ x: 28 * dir, duration: 340, delay: 60 }} out:fade={{ duration: 160 }}><ReadRings keys={[k]} active /></div>
      {/key}
    </div>
  </div>
  <div class="rmeta" style="left:{left + 4}px;width:{w - 4}px">
    {fmtGoal(activeGoal)} al día{#if isChristmas}<span>&nbsp;· </span><span class="ice-note">Tregua navideña hasta el {xmasEnd}</span>{:else}<span>&nbsp;· {FREE_MAX} días libres por semana</span>{/if}
  </div>
{/if}

<style>
  .rface{position:absolute;inset:0;will-change:transform,opacity}
  .rind{position:absolute;z-index:4;top:378px;height:24px;display:flex;align-items:center;gap:10px;contain:layout style}
  .rdots{display:flex;align-items:center;gap:7px}
  .rdots i{display:block;position:relative;width:9px;height:9px;border-radius:var(--r-pill);cursor:pointer;background:var(--c);box-sizing:border-box;transition:width .3s ease}
  .rdots i.off{background:transparent;border:2px solid color-mix(in srgb,var(--c) 70%,var(--ink-3))}
  .rdots i.on{width:26px}
  .fest-mini-tag{display:inline-flex;align-items:center;gap:5px;height:22px;padding:0 9px;border-radius:var(--r-pill);font-size:11px;font-weight:800;color:var(--ice-ink);background:var(--ice-soft);box-shadow:inset 0 0 0 1px color-mix(in srgb,var(--ice) 48%,transparent)}
  .ice-note{color:var(--ice-ink);font-weight:800}
</style>
