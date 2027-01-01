<script lang="ts">
  // Pantalla de racha: altar izquierdo con contador/estado/progreso de hoy,
  // panel panorámico de los últimos 7 días y barra inferior unificada de días libres y recuperación.
  import { onMount } from 'svelte';
  import { app } from '../lib/store.svelte';
  import { GOAL_COL, goalHistOf, goalMin, goalTrack, type GoalKey, type GoalTrack } from '../lib/readgoals';
  import { createReadRings } from '../lib/readrings.svelte';
  import TopBar from '../components/TopBar.svelte';
  import Hints from '../components/Hints.svelte';
  import IconoRacha from '../components/racha/IconoRacha.svelte';
  import RachaHero from '../components/racha/RachaHero.svelte';
  import VelasSemana from '../components/racha/VelasSemana.svelte';
  import DiasLibres from '../components/racha/DiasLibres.svelte';
  import PorRecuperar from '../components/racha/PorRecuperar.svelte';
  import CopeteNieve from '../components/racha/CopeteNieve.svelte';

  const rr = createReadRings({ size: 22, stroke: 3, gap: 1.3, empty: '' });
  const now = $derived(rr.now);
  const today = $derived(rr.today);
  const keys = $derived(app.goalKeys);

  const selKey = $derived<GoalKey | undefined>(keys.includes(app.streakKey) ? app.streakKey : keys[0]);
  const sel = $derived<GoalTrack | null>(
    selKey ? goalTrack(selKey, goalMin(app.config, selKey), app.lib.platforms, app.playing, now, undefined, goalHistOf(app.config, selKey)) : null,
  );
  const col = $derived(GOAL_COL[sel?.key ?? 'vn']);

  const calm = () => typeof window !== 'undefined' && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  const pending = $derived(sel ? rr.pending(sel) : false);
  const shownStreak = $derived(sel ? rr.shown(sel) : 0);

  let root: HTMLDivElement | undefined = $state();
  let igniteTick = $state(0);
  let litToast = $state<{ streak: number } | null>(null);
  let toastTimer: ReturnType<typeof setTimeout> | undefined;
  let iceMx = $state(0);
  let iceMy = $state(0);

  function onAltarMove(e: MouseEvent) {
    if (!sel?.holiday || sel.done || calm()) return;
    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
    if (!rect.width || !rect.height) return;
    const nx = ((e.clientX - rect.left) / rect.width) * 2 - 1;
    const ny = ((e.clientY - rect.top) / rect.height) * 2 - 1;
    iceMx = Math.max(-1, Math.min(1, nx));
    iceMy = Math.max(-1, Math.min(1, ny));
  }
  function onAltarLeave() {
    iceMx = 0;
    iceMy = 0;
  }

  function showLitToast(streak: number) {
    clearTimeout(toastTimer);
    litToast = { streak };
    toastTimer = setTimeout(() => { litToast = null; }, 2800);
  }

  function light(k: GoalKey) {
    if (!root?.isConnected) return;
    rr.light(k, root, {
      box: '.hero[data-g="{k}"]',
      num: '.nn',
      out: [{ transform: 'translateY(0)', opacity: 1 }, { transform: 'translateY(-100%)', opacity: 0 }],
      outOpts: { duration: 210, easing: 'ease-in', fill: 'forwards' },
      skip: calm,
      enter: (box, num) => {
        num.animate(
          [{ transform: 'translateY(100%)', opacity: 0 }, { transform: 'translateY(-8%)', opacity: 1 }, { transform: 'translateY(0)', opacity: 1 }],
          { duration: 430, easing: 'cubic-bezier(0.34, 1.32, 0.64, 1)' },
        );
        box.querySelector<HTMLElement>('.flm')?.animate(
          [{ transform: 'scale(1)' }, { transform: 'scale(1.36) rotate(-7deg)' }, { transform: 'scale(1)' }],
          { duration: 620, easing: 'ease-out' },
        );
        igniteTick++;
        showLitToast(sel?.key === k ? sel.streak : Number(num.textContent) || 1);
      },
    });
  }

  const scheduled = new Set<string>();
  $effect(() => {
    const t = sel;
    if (!t || !rr.pending(t)) return;
    const id = `${t.key}:${today}`;
    if (scheduled.has(id)) return;
    scheduled.add(id);
    const wait = calm() ? 0 : 900;
    let fired = false;
    const h = setTimeout(() => { fired = true; light(t.key); }, wait);
    rr.timers.push(h);
    return () => {
      if (!fired) {
        clearTimeout(h);
        scheduled.delete(id);
      }
    };
  });

  onMount(() => () => clearTimeout(toastTimer));
</script>

<TopBar crumbs={['Inicio', sel ? `Racha · ${col.full}` : 'Racha']} />

{#if sel}
  <div
    class="streak"
    bind:this={root}
    style="--c:{col.c};--c2:{col.edge};--ci:{col.ink};--c-fill:{col.ink}"
  >
    {#if keys.length > 1}
      <div class="cats pill">
        {#each keys as k (k)}
          {@const c = GOAL_COL[k]}
          <span
            class="t"
            class:on={k === sel.key}
            style="--tc:{c.c};--tci:{c.ink};--tc2:{c.edge}"
            data-hact={k === sel.key ? '' : 'goal:' + k}
          >
            <i style="background:{c.c}"></i>{c.tab}
          </span>
        {/each}
      </div>
    {/if}

    <div class="zone">
      {#key sel.key}
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div
          class="glass altar"
          class:frosted-rim={sel.holiday}
          onmousemove={onAltarMove}
          onmouseleave={onAltarLeave}
        >
          {#if sel.holiday}<CopeteNieve variant="altar" />{/if}
          {#if sel.done && !sel.holiday}<span class="rb-star-ring" aria-hidden="true"></span>{/if}
          <div class="face altar-f">
            <RachaHero
              track={sel}
              {shownStreak}
              {pending}
              {today}
              calm={calm()}
              dark={app.config.theme === 'dark'}
              {igniteTick}
              mx={iceMx}
              my={iceMy}
            />
          </div>
        </div>

        <div class="glass week" class:frosted-rim={sel.holiday}>
          {#if sel.holiday}<CopeteNieve variant="wide" />{/if}
          <div class="face week-f">
            {#if sel.holiday}<div class="frost-corner" aria-hidden="true"></div>{/if}
            <VelasSemana track={sel} {pending} calm={calm()} {igniteTick} />
          </div>
        </div>

        <div class="glass bank" class:frosted-rim={sel.holiday}>
          <div class="face bank-f">
            {#if sel.holiday}<div class="frost-corner" aria-hidden="true"></div>{/if}
            <DiasLibres track={sel} {today} />
            <div class="bdiv" aria-hidden="true"></div>
            <PorRecuperar track={sel} />
          </div>
        </div>
      {/key}
    </div>

    {#if litToast}
      <div class="ltoast pill" role="status">
        <span class="ti"><IconoRacha name="flame" size={18} stroke="var(--on)" fill="rgba(255,255,255,.26)" /></span>
        Racha encendida · {litToast.streak} {litToast.streak === 1 ? 'día' : 'días'}
      </div>
    {/if}
  </div>

  <Hints
    list={[
      ...(keys.length > 1 ? [['LB/RB', 'Categoría', 'lb'] as [string, string, string]] : []),
      ['Y', 'Historial', 'y'],
      ['B', 'Volver', 'b'],
    ]}
  />
{:else}
  <div class="stnone">No hay metas diarias en la biblioteca.</div>
  <Hints list={[['B', 'Volver', 'b']]} />
{/if}

<style>
  .streak {
    position: absolute;
    inset: 0;
    /* Pareja viva (guía 3.2): el color puro de la categoría y su vecino cálido a la misma luz, sin oscurecer.
       El tono «edge» de GOAL_COL es para texto; aquí apagaba barras, cifra y llama. */
    --v1: var(--c);
    --v2: oklch(from var(--c) l c calc(h - 12));
    --f1: var(--ci);
    --f2: color-mix(in srgb, var(--ci) 72%, var(--c2));
    --fi: var(--ci);
    --g1: color-mix(in srgb, var(--c) 44%, white);
    --fl-tip: color-mix(in srgb, var(--c) 48%, white);
    --r-gv: linear-gradient(115deg, var(--v1), var(--v2));
    --r-gf: linear-gradient(115deg, var(--f1), var(--f2));
    --am: var(--warn);
    --gold-lo: var(--warn);
    --gold-mid: color-mix(in srgb, var(--warn) 72%, #fde047);
    --gold-hi: color-mix(in srgb, var(--warn) 40%, white);
    --amk: color-mix(in srgb, var(--warn) 58%, black);
    --am-soft: color-mix(in srgb, var(--warn) 16%, var(--tint-base));
    --ok-soft: color-mix(in srgb, var(--ok) 15%, var(--tint-base));
    --badk: var(--bad-f);
    --bad-soft: color-mix(in srgb, var(--bad) 14%, var(--tint-base));
    --hatch: repeating-linear-gradient(-45deg, color-mix(in srgb, var(--warn) 36%, transparent) 0 4px, transparent 4px 8px);
    --e-pour: cubic-bezier(0.22, 1, 0.36, 1);
  }
  :global(#stage[data-theme='dark']) .streak {
    --fi: color-mix(in srgb, var(--v1) 74%, white);
    --amk: color-mix(in srgb, var(--warn) 76%, white);
    --am-soft: color-mix(in srgb, var(--warn) 22%, var(--tint-base));
    --ok-soft: color-mix(in srgb, var(--ok) 20%, var(--tint-base));
    --badk: color-mix(in srgb, var(--bad) 65%, white);
    --bad-soft: color-mix(in srgb, var(--bad) 22%, var(--tint-base));
    --hatch: repeating-linear-gradient(-45deg, color-mix(in srgb, var(--warn) 42%, transparent) 0 4px, transparent 4px 8px);
  }

  /* Limita la miga cuando la categoría es larga ("Novelas visuales") para no chocar con .cats */
  .streak :global(.crumb) {
    max-width: 300px;
  }
  /* Pestañas de categoría centradas en la barra superior, sin chocar con migas ni reloj */
  .cats {
    position: absolute;
    left: 50%;
    top: 18px;
    transform: translateX(-50%);
    max-width: 390px;
    overflow-x: auto;
    scrollbar-width: none;
    display: flex;
    gap: 4px;
    padding: 4px;
    height: 44px;
    border-radius: var(--r-pill);
    box-sizing: border-box;
    align-items: center;
    z-index: 6;
  }
  .cats .t {
    height: 36px;
    padding: 0 10px;
    border-radius: var(--r-pill);
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: var(--t-s);
    font-weight: 700;
    color: var(--ink-2);
    cursor: pointer;
    white-space: nowrap;
    flex: none;
    transition: transform var(--d-2) var(--e-bounce), background var(--d-2) var(--e-soft), color var(--d-2) var(--e-soft);
  }
  .cats .t:hover:not(.on) {
    color: var(--ink);
    background: var(--glass-in);
  }
  .cats .t i {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    flex: none;
  }
  .cats .t.on {
    background: linear-gradient(115deg, var(--tci), color-mix(in srgb, var(--tci) 72%, var(--tc2)));
    color: var(--on);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.5), 0 0 0 1px color-mix(in srgb, var(--tc2) 55%, white);
    cursor: default;
  }
  .cats .t.on i {
    background: var(--on) !important;
  }

  /* Zona de contenido estricta: x 24..1256 · y 88..644 (guía §10) */
  .zone {
    position: absolute;
    left: var(--gut, 24px);
    top: 88px;
    width: 1232px;
    height: calc(var(--content-end, 644px) - 88px);
  }
  .altar,
  .week,
  .bank {
    cursor: default;
  }
  .altar > .face,
  .week > .face,
  .bank > .face {
    background: linear-gradient(180deg, var(--face-hi), var(--face));
  }

  .altar {
    left: 0;
    top: 0;
    width: 372px;
    height: 100%;
  }
  .altar-f {
    padding: 22px 22px 18px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    box-sizing: border-box;
  }

  .week {
    left: 390px;
    top: 0;
    width: 842px;
    height: calc(100% - 166px);
  }
  .week-f {
    padding: 18px 24px 16px;
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
  }

  .bank {
    left: 390px;
    bottom: 0;
    width: 842px;
    height: 150px;
  }
  .bank-f {
    padding: 14px 22px;
    display: grid;
    grid-template-columns: 394px 1px 1fr;
    gap: 0 20px;
    align-items: center;
    box-sizing: border-box;
  }
  .bdiv {
    background: var(--line);
    height: 92px;
  }

  .ltoast {
    position: absolute;
    left: 50%;
    top: 96px;
    z-index: 20;
    transform: translateX(-50%);
    display: flex;
    align-items: center;
    gap: 10px;
    height: 46px;
    padding: 0 22px 0 7px;
    border-radius: var(--r-pill);
    font-size: var(--t-l);
    font-weight: 800;
    color: var(--ink);
    pointer-events: none;
    box-shadow: var(--sh-3);
    animation: ltoast 2.8s var(--e-soft) both;
  }
  .ltoast .ti {
    width: 34px;
    height: 34px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: var(--r-gf);
  }

  @keyframes ltoast {
    0% { opacity: 0; transform: translate(-50%, -14px) scale(0.92); }
    14%, 84% { opacity: 1; transform: translate(-50%, 0) scale(1); }
    100% { opacity: 0; transform: translate(-50%, -8px) scale(0.97); }
  }
  @media (prefers-reduced-motion: reduce) {
    .ltoast {
      animation: none;
    }
  }
</style>
