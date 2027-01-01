<script lang="ts">
  import { untrack } from 'svelte';
  import { ICON } from '../lib/icons';
  import {
    achState,
    openAchievementsModal,
  } from '../lib/achievements.svelte';
  import {
    computeAdaptiveShelves,
    fmtRarityPct,
    pickShelfSlots,
    rarityTierOf,
    TIER_NAMES,
    TIER_VARS,
    type AdaptiveShelf,
    type ShelfAchItem,
  } from '../lib/achShelves';
  import type { Achievement, AchievementSummary } from '../lib/types';
  import AchMedal from './AchMedal.svelte';
  import Thumb from './Thumb.svelte';

  type Ach = Achievement & { rarityPct?: number | null; rarityTier?: number };

  interface Props {
    gameId: string;
    title: string;
    coverPath?: string | null;
    summary?: AchievementSummary | null;
    list?: Achievement[] | null;
    focused?: boolean;
  }

  const { gameId, title, coverPath, summary, list: listProp = null, focused }: Props = $props();
  const ownList = $derived((listProp ?? (achState.gameId === gameId ? achState.list : [])) as Ach[]);

  const total = $derived(summary?.total || ownList.length);
  const unlocked = $derived(
    ownList.length > 0 ? ownList.filter((a) => a.earned).length : (summary?.unlocked ?? 0),
  );
  const pct = $derived(
    total > 0 ? Math.round((unlocked / total) * 100) : (summary?.pct ?? 0),
  );
  const isPlat = $derived(total > 0 && unlocked >= total);
  const isZeroAll = $derived(unlocked === 0);

  const shelfItems = $derived.by((): ShelfAchItem[] => {
    if (ownList.length > 0) {
      return ownList.map((a) => ({
        id: a.apiName,
        name: a.displayName,
        tier: rarityTierOf(a.rarityPct),
        pct: typeof a.rarityPct === 'number' ? a.rarityPct : null,
        earned: a.earned,
        hidden: a.hidden,
        icon: a.icon,
        iconGray: a.iconGray,
      }));
    }
    if (total <= 0) return [];
    return Array.from({ length: total }, (_, i) => ({
      id: `_p${i}`,
      name: '',
      tier: 4,
      pct: null,
      earned: i < unlocked,
      hidden: false,
      icon: null,
      iconGray: null,
    }));
  });

  const rarestEarnedTier = $derived.by(() => {
    let min = 6;
    for (const item of shelfItems) {
      if (item.earned && item.tier < min) min = item.tier;
    }
    return min < 6 ? min : null;
  });

  const topRar = $derived(
    isPlat
      ? 'var(--arc-azul)'
      : rarestEarnedTier !== null
        ? TIER_VARS[rarestEarnedTier]
        : 'var(--ink-3)',
  );

  const plan = $derived(computeAdaptiveShelves(shelfItems));

  // Seguimiento de entrada y desbloqueos en vivo dentro del mismo juego.
  let faceEl = $state<HTMLElement | null>(null);
  let mx = $state(50);
  let my = $state(30);
  let animIn = $state(false);
  let justId = $state<string | null>(null);
  let justTier = $state<number | null>(null);
  let bornTier = $state<number | null>(null);
  let grewTier = $state<number | null>(null);
  let justFullTier = $state<number | null>(null);
  let justPlat = $state(false);
  let sparks = $state<Array<{ id: number; x: number; y: number; dx: number; dy: number; sc: string }>>([]);

  let prevGameId = '';
  let prevRealIds = new Set<string>();
  let prevEarnedIds = new Set<string>();
  let prevRowsByTier = new Map<number, { rows: number; earned: number }>();
  let prevFullTiers = new Set<number>();
  let prevPlat = false;
  let sparkSeq = 0;
  let burstTimer: ReturnType<typeof setTimeout> | undefined;

  function triggerSparks(itemId: string, colorVar: string, count: number) {
    if (!faceEl) return;
    const target = faceEl.querySelector<HTMLElement>(`[data-ach-id="${CSS.escape(itemId)}"]`);
    if (!target) return;
    const fRect = faceEl.getBoundingClientRect();
    const tRect = target.getBoundingClientRect();
    if (!fRect.width || !fRect.height) return;
    const sx = faceEl.offsetWidth / fRect.width;
    const sy = faceEl.offsetHeight / fRect.height;
    const cx = (tRect.left + tRect.width / 2 - fRect.left) * sx;
    const cy = (tRect.top + tRect.height / 2 - fRect.top) * sy;

    const created: typeof sparks = [];
    for (let i = 0; i < count; i++) {
      const ang = (Math.PI * 2 * i) / count + (Math.random() - 0.5) * 0.4;
      const dist = 18 + Math.random() * 25;
      created.push({
        id: ++sparkSeq,
        x: cx,
        y: cy,
        dx: Math.cos(ang) * dist,
        dy: Math.sin(ang) * dist,
        sc: i % 3 === 0 ? 'var(--on)' : colorVar,
      });
    }
    sparks = created;
    setTimeout(() => {
      const ids = new Set(created.map((s) => s.id));
      sparks = sparks.filter((s) => !ids.has(s.id));
    }, 720);
  }

  $effect(() => {
    const gid = gameId;
    const items = shelfItems;
    const real = ownList.length > 0;
    const curPlan = plan;
    const curPlat = isPlat;

    untrack(() => {
      if (gid !== prevGameId) {
        prevGameId = gid;
        prevRealIds = new Set();
        prevEarnedIds = new Set();
        prevRowsByTier = new Map();
        prevFullTiers = new Set();
        prevPlat = false;
        justId = null;
        justTier = null;
        bornTier = null;
        grewTier = null;
        justFullTier = null;
        justPlat = false;
        animIn = items.length > 0;
      }

      if (!real) {
        if (items.length > 0 && prevRowsByTier.size === 0) animIn = true;
        return;
      }

      const curRealIds = new Set(items.map((a) => a.id));
      const curEarned = items.filter((a) => a.earned);
      const curEarnedIds = new Set(curEarned.map((a) => a.id));

      // Primera carga real del juego: entrada escalonada.
      if (prevRealIds.size === 0) {
        prevRealIds = curRealIds;
        prevEarnedIds = curEarnedIds;
        for (const s of curPlan.shelves) {
          if (s.type === 'tier') {
            prevRowsByTier.set(s.tier, { rows: s.rows, earned: s.earned.length });
            if (s.locked.length === 0) prevFullTiers.add(s.tier);
          }
        }
        prevPlat = curPlat;
        animIn = items.length > 0;
        return;
      }

      // Comprobar si algún logro pasó de bloqueado a conseguido en el mismo juego.
      const unlockedItem = curEarned.find((a) => prevRealIds.has(a.id) && !prevEarnedIds.has(a.id));
      if (unlockedItem) {
        animIn = false;
        const t = unlockedItem.tier;
        const prevInfo = prevRowsByTier.get(t);
        const newShelf = curPlan.shelves.find((s) => s.type === 'tier' && s.tier === t);
        const nowFull = newShelf?.type === 'tier' && newShelf.locked.length === 0;

        justId = unlockedItem.id;
        justTier = t;
        bornTier = !prevInfo || prevInfo.earned === 0 ? t : null;
        grewTier = prevInfo && prevInfo.earned > 0 && newShelf && newShelf.rows > prevInfo.rows ? t : null;
        justFullTier = !prevFullTiers.has(t) && nowFull ? t : null;
        justPlat = !prevPlat && curPlat;

        clearTimeout(burstTimer);
        queueMicrotask(() => {
          triggerSparks(
            unlockedItem.id,
            justPlat ? 'var(--arc-azul)' : TIER_VARS[t],
            justPlat ? 16 : 10,
          );
        });
        burstTimer = setTimeout(() => {
          justId = null;
          justTier = null;
          bornTier = null;
          grewTier = null;
          justFullTier = null;
          justPlat = false;
        }, 1200);
      }

      prevRealIds = curRealIds;
      prevEarnedIds = curEarnedIds;
      prevRowsByTier = new Map();
      prevFullTiers = new Set();
      for (const s of curPlan.shelves) {
        if (s.type === 'tier') {
          prevRowsByTier.set(s.tier, { rows: s.rows, earned: s.earned.length });
          if (s.locked.length === 0) prevFullTiers.add(s.tier);
        }
      }
      prevPlat = curPlat;
    });
  });

  const bumpColor = $derived(justTier !== null ? TIER_VARS[justTier] : 'var(--f1)');

  function itemTitle(a: ShelfAchItem): string {
    if (!a.name) return a.earned ? 'Logro conseguido' : 'Logro pendiente';
    if (!a.earned && a.hidden) return `Logro secreto · ${TIER_NAMES[a.tier]}`;
    const pctPart = a.pct !== null ? ` · ${fmtRarityPct(a.pct)}` : '';
    const statePart = a.earned ? 'Conseguido' : 'Pendiente';
    return `${a.name} · ${TIER_NAMES[a.tier]}${pctPart} · ${statePart}`;
  }

  function moreTitle(sh: AdaptiveShelf, n: number): string {
    if (sh.type === 'pool') return `${n} logros pendientes más en rarezas sin desbloquear`;
    return `${n} logros más en ${TIER_NAMES[sh.tier]}`;
  }

  function onPointerMove(e: PointerEvent) {
    const el = e.currentTarget as HTMLElement;
    const r = el.getBoundingClientRect();
    if (!r.width || !r.height) return;
    mx = ((e.clientX - r.left) / r.width) * 100;
    my = ((e.clientY - r.top) / r.height) * 100;
  }

  function onCardClick() {
    openAchievementsModal(gameId, title, coverPath);
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div
  class="glass dcover fx ach-card"
  class:f={focused}
  data-k="dach"
  data-act="achievements"
  role="button"
  tabindex="-1"
  style="--mx:{mx.toFixed(1)}%;--my:{my.toFixed(1)}%"
  onpointermove={onPointerMove}
  onclick={onCardClick}
  title="Ver lista de logros (A)"
>
  {#if isPlat}
    <span class="rb-star-ring" aria-hidden="true" style="--v1:var(--arc-azul);--v2:var(--arc-anil)"></span>
  {/if}
  <div class="face" bind:this={faceEl}>
    {#if (!summary && ownList.length === 0) || total === 0}
      <!-- Sin logros: portada normal -->
      {#if coverPath}
        <Thumb path={coverPath} />
      {:else}
        <div class="noart"><b>{title}</b></div>
      {/if}
    {:else}
      <div
        class="fc p5x5"
        class:is-plat={isPlat}
        class:is-zero-all={isZeroAll}
        class:just-plat={justPlat}
        class:anim-in={animIn}
        style="--top-rar:{topRar}"
      >
        <div class="glare"></div>
        <div class="sheen-layer"></div>

        <div class="hd">
          <div class="cnt">
            {@html ICON.trophy}
            <b class:tick-pop={!!justId} style="--c-bump:{bumpColor}">{unlocked}</b>
            <small>/{total}</small>
          </div>
          {#if isPlat}
            <span class="plat-chip">
              <AchMedal plat size={14} />
              <span class="rb-shiny">100 %</span>
            </span>
          {:else}
            <span class="pct-tag">
              <span class:tick-pop={!!justId} style="--c-bump:{bumpColor}">{pct} %</span>
            </span>
          {/if}
        </div>

        <div class="shelves">
          {#each plan.shelves as sh, rowIdx (sh.type === 'pool' ? 'pool' : `t${sh.tier}`)}
            {@const slots = pickShelfSlots(sh, justId)}
            {#if sh.type === 'pool'}
              <div
                class="shelf pool"
                style="--rows:{sh.rows};--i:{rowIdx};--pool-grad:linear-gradient(180deg,{sh.tiers.map((t) => TIER_VARS[t]).join(', ')})"
              >
                <div class="s-grid">
                  {#each slots.showL as a, j (a.id)}
                    <div
                      class="s-ico lk"
                      style="--j:{j};--ic:{TIER_VARS[a.tier]}"
                      data-ach-id={a.id}
                      title={itemTitle(a)}
                    >
                      {#if a.hidden}
                        <span class="sec">?</span>
                      {:else if a.iconGray || a.icon}
                        <img class="art" src={a.iconGray ?? a.icon} alt="" draggable="false" />
                      {:else}
                        <span class="art ico-fb">{@html ICON.trophy}</span>
                      {/if}
                      <span class="lk-dot"></span>
                    </div>
                  {/each}
                  {#if slots.moreN > 0}
                    <span class="s-more" style="--j:{slots.showL.length}" title={moreTitle(sh, slots.moreN)}>
                      +{slots.moreN}
                    </span>
                  {/if}
                </div>
              </div>
            {:else}
              {@const full = sh.locked.length === 0}
              {@const zero = sh.earned.length === 0}
              <div
                class="shelf"
                class:full
                class:zero
                class:just-born={bornTier === sh.tier}
                class:just-grew={grewTier === sh.tier}
                class:just-full={justFullTier === sh.tier}
                style="--c:{TIER_VARS[sh.tier]};--rows:{sh.rows};--i:{rowIdx}"
              >
                <div class="shelf-flash"></div>
                <div class="s-grid">
                  {#each slots.showE as a, j (a.id)}
                    <div
                      class="s-ico ok"
                      class:just-unlocked={a.id === justId}
                      style="--j:{j};--ic:{TIER_VARS[a.tier]}"
                      data-ach-id={a.id}
                      title={itemTitle(a)}
                    >
                      {#if a.icon}
                        <img src={a.icon} alt="" draggable="false" />
                      {:else}
                        <span class="ico-fb">{@html ICON.trophy}</span>
                      {/if}
                    </div>
                  {/each}
                  {#each slots.showL as a, j (a.id)}
                    <div
                      class="s-ico lk"
                      style="--j:{slots.showE.length + j};--ic:{TIER_VARS[a.tier]}"
                      data-ach-id={a.id}
                      title={itemTitle(a)}
                    >
                      {#if a.hidden}
                        <span class="sec">?</span>
                      {:else if a.iconGray || a.icon}
                        <img class="art" src={a.iconGray ?? a.icon} alt="" draggable="false" />
                      {:else}
                        <span class="art ico-fb">{@html ICON.trophy}</span>
                      {/if}
                      <span class="lk-dot"></span>
                    </div>
                  {/each}
                  {#if slots.moreN > 0}
                    <span
                      class="s-more"
                      style="--j:{slots.showE.length + slots.showL.length}"
                      title={moreTitle(sh, slots.moreN)}
                    >
                      +{slots.moreN}
                    </span>
                  {/if}
                </div>
              </div>
            {/if}
          {/each}
        </div>
      </div>
    {/if}

    {#each sparks as sp (sp.id)}
      <span
        class="spark"
        style="left:{sp.x.toFixed(1)}px;top:{sp.y.toFixed(1)}px;--dx:{sp.dx.toFixed(1)}px;--dy:{sp.dy.toFixed(1)}px;--sc:{sp.sc}"
      ></span>
    {/each}
  </div>
</div>

<style>
  .ach-card {
    --lk-bg: color-mix(in srgb, var(--scrim) 15%, transparent);
    --lk-in: color-mix(in srgb, var(--scrim) 40%, transparent);
    cursor: pointer;
    user-select: none;
  }
  :global(#stage[data-theme='dark']) .ach-card {
    --lk-bg: color-mix(in srgb, var(--scrim) 60%, transparent);
    --lk-in: color-mix(in srgb, var(--scrim) 90%, transparent);
  }

  .fc {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .fc > * {
    position: relative;
    z-index: 2;
  }

  /* Brillo especular + barrido Platino/Foco */
  .glare {
    position: absolute;
    inset: 0;
    pointer-events: none;
    z-index: 8;
    opacity: 0;
    background: radial-gradient(circle 125px at var(--mx, 50%) var(--my, 30%), rgba(255, 255, 255, 0.32), transparent 70%);
    transition: opacity var(--d-2) var(--e-soft);
  }
  .ach-card:hover .glare {
    opacity: 1;
  }
  :global(#stage[data-theme='dark']) .glare {
    background: radial-gradient(circle 125px at var(--mx, 50%) var(--my, 30%), rgba(255, 255, 255, 0.16), transparent 70%);
  }

  .sheen-layer {
    position: absolute;
    inset: -20%;
    pointer-events: none;
    z-index: 9;
    opacity: 0;
    background: linear-gradient(
      112deg,
      transparent 35%,
      color-mix(in srgb, var(--on) 46%, transparent) 48%,
      color-mix(in srgb, color-mix(in srgb, var(--arc-azul) 35%, var(--on)) 30%, transparent) 53%,
      transparent 65%
    );
    transform: translateX(-120%);
  }
  .fc.is-plat .sheen-layer {
    opacity: 1;
    animation: platSheen 5.6s cubic-bezier(0.4, 0, 0.2, 1) infinite;
  }
  .fc.just-plat .sheen-layer {
    opacity: 1;
    animation: sweepOnce 880ms var(--e-soft) both, platSheen 5.6s cubic-bezier(0.4, 0, 0.2, 1) 1.1s infinite;
  }
  .ach-card.f .fc:not(.is-plat) .sheen-layer {
    opacity: 0.72;
    animation: sweepOnce 820ms var(--e-soft) 1;
  }
  @keyframes platSheen {
    0%, 62% { transform: translateX(-120%); }
    82%, 100% { transform: translateX(120%); }
  }
  @keyframes sweepOnce {
    0% { transform: translateX(-120%); }
    100% { transform: translateX(120%); }
  }

  /* Estanterías 5×5 adaptativas */
  .p5x5 {
    padding: var(--s-2);
    gap: var(--s-2);
    color: var(--ink);
    background:
      radial-gradient(135% 56% at 22% 0%, color-mix(in srgb, var(--top-rar, var(--v1)) 19%, transparent), transparent 66%),
      linear-gradient(180deg, var(--face-hi) 0%, var(--face) 100%);
    transition: background var(--d-3) var(--e-soft);
  }
  .p5x5.is-zero-all {
    background: linear-gradient(180deg, var(--face-hi) 0%, var(--face) 100%);
  }
  .p5x5.is-plat {
    background:
      radial-gradient(140% 62% at 50% 0%, color-mix(in srgb, var(--arc-azul) 34%, transparent), transparent 68%),
      radial-gradient(110% 45% at 50% 100%, color-mix(in srgb, var(--arc-azul) 18%, transparent), transparent 70%),
      linear-gradient(180deg, var(--face-hi) 0%, var(--face) 100%);
  }

  /* Cabecera: Total + Porcentaje */
  .p5x5 .hd {
    display: flex;
    align-items: center;
    justify-content: space-between;
    height: 22px;
    padding: 0 2px;
    flex: none;
  }
  .p5x5 .cnt {
    display: flex;
    align-items: baseline;
    gap: 2px;
    line-height: 1;
  }
  .p5x5 .cnt :global(svg) {
    width: var(--i-s);
    height: var(--i-s);
    color: var(--top-rar, var(--f1));
    align-self: center;
    margin-right: 2px;
    flex: none;
    filter: drop-shadow(0 1px 2px color-mix(in srgb, var(--top-rar, var(--f1)) 38%, transparent));
    transition: color var(--d-3) var(--e-soft);
  }
  .p5x5.is-zero-all .cnt :global(svg) {
    color: var(--ink-3);
    filter: none;
  }
  .p5x5.is-plat .cnt :global(svg) {
    color: var(--arc-azul);
  }
  .p5x5 .cnt b {
    font-size: var(--t-xl);
    font-weight: 800;
    letter-spacing: -0.02em;
    font-variant-numeric: tabular-nums;
  }
  .p5x5 .cnt small {
    font-size: var(--t-s);
    font-weight: 700;
    color: var(--ink-2);
    font-variant-numeric: tabular-nums;
  }

  .plat-chip {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    height: 20px;
    padding: 0 7px 0 4px;
    border-radius: var(--r-pill);
    font-size: var(--t-xs);
    font-weight: 800;
    color: var(--on);
    white-space: nowrap;
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--arc-azul) 55%, var(--on)),
      color-mix(in srgb, var(--arc-azul) 82%, black)
    );
    box-shadow:
      inset 0 1px 0 rgba(255, 255, 255, 0.65),
      0 2px 8px color-mix(in srgb, var(--arc-azul) 45%, transparent);
  }
  .plat-chip :global(svg) {
    animation: crownFloat 2.8s ease-in-out infinite;
  }
  @keyframes crownFloat {
    0%, 100% { transform: translateY(0) rotate(0); }
    50% { transform: translateY(-1px) rotate(-4deg); }
  }

  .pct-tag {
    display: inline-flex;
    align-items: center;
    height: 20px;
    padding: 0 var(--s-2);
    border-radius: var(--r-pill);
    font-size: var(--t-xs);
    font-weight: 800;
    color: var(--f1);
    white-space: nowrap;
    background: color-mix(in srgb, var(--f1) 12%, var(--glass-chip));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--f1) 24%, transparent);
    font-variant-numeric: tabular-nums;
  }
  .p5x5.is-zero-all .pct-tag {
    color: var(--ink-3);
    background: var(--glass-in);
    box-shadow: inset 0 0 0 1px var(--line);
  }

  /* Cuerpo: estanterías adaptativas en 5 columnas */
  .p5x5 .shelves {
    flex: 1;
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: var(--s-1);
    min-height: 0;
  }
  .p5x5 .shelf {
    flex: var(--rows, 1) 1 0;
    min-height: 0;
    max-height: calc(var(--rows, 1) * 40px + (var(--rows, 1) - 1) * var(--s-1));
    border-radius: var(--r-s);
    padding: var(--s-1) var(--s-1) var(--s-1) var(--s-2);
    position: relative;
    overflow: hidden;
    display: flex;
    align-items: center;
    background: linear-gradient(90deg, color-mix(in srgb, var(--c) 15%, var(--glass-in)) 0%, var(--glass-in) 82%);
    box-shadow: inset 0 1px 0 var(--hl-ring), inset 0 0 0 1px color-mix(in srgb, var(--c) 24%, var(--line));
    transition:
      transform var(--d-2) var(--e-bounce),
      box-shadow var(--d-2) var(--e-soft),
      background var(--d-3) var(--e-soft);
  }
  .p5x5 .shelf:hover {
    transform: translateX(1.5px);
    box-shadow:
      inset 0 1px 0 var(--hl),
      inset 0 0 0 1px color-mix(in srgb, var(--c) 50%, var(--line)),
      0 4px 12px -6px color-mix(in srgb, var(--c) 45%, transparent);
  }
  .p5x5 .shelf::before {
    content: '';
    position: absolute;
    left: 0;
    top: var(--s-1);
    bottom: var(--s-1);
    width: 3.5px;
    border-radius: 0 var(--r-xs) var(--r-xs) 0;
    background: var(--c);
    z-index: 3;
    box-shadow: 0 0 8px color-mix(in srgb, var(--c) 45%, transparent);
    transition: opacity var(--d-3), width var(--d-2);
  }
  .p5x5 .shelf:hover::before {
    width: 4.5px;
  }

  .p5x5 .shelf.zero {
    background: color-mix(in srgb, var(--glass-in) 68%, transparent);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .p5x5 .shelf.zero::before {
    opacity: 0.36;
    box-shadow: none;
  }

  .p5x5 .shelf.pool {
    background: color-mix(in srgb, var(--glass-in) 64%, transparent);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .p5x5 .shelf.pool::before {
    background: var(--pool-grad, var(--line-2));
    opacity: 0.58;
    box-shadow: none;
  }

  .p5x5 .shelf.full {
    background: linear-gradient(
      90deg,
      color-mix(in srgb, var(--c) 26%, var(--glass-in)) 0%,
      color-mix(in srgb, var(--c) 12%, var(--glass-in)) 100%
    );
    box-shadow:
      inset 0 1px 0 rgba(255, 255, 255, 0.68),
      inset 0 0 0 1px color-mix(in srgb, var(--c) 50%, var(--line));
  }
  :global(#stage[data-theme='dark']) .p5x5 .shelf.full {
    box-shadow:
      inset 0 1px 0 rgba(255, 255, 255, 0.16),
      inset 0 0 0 1px color-mix(in srgb, var(--c) 58%, var(--line));
  }
  .ach-card.f .p5x5 .shelf.full {
    box-shadow:
      inset 0 1px 0 rgba(255, 255, 255, 0.8),
      inset 0 0 0 1px color-mix(in srgb, var(--c) 68%, var(--line)),
      0 0 10px -3px color-mix(in srgb, var(--c) 48%, transparent);
  }

  .shelf-flash {
    position: absolute;
    inset: 0;
    z-index: 4;
    pointer-events: none;
    opacity: 0;
    background: linear-gradient(
      105deg,
      transparent 20%,
      rgba(255, 255, 255, 0.78) 48%,
      color-mix(in srgb, var(--c, white) 55%, white) 56%,
      transparent 78%
    );
    transform: translateX(-110%);
  }
  .shelf.just-full .shelf-flash,
  .shelf.just-born .shelf-flash {
    opacity: 1;
    animation: shelfSweep 760ms var(--e-soft) both;
  }
  @keyframes shelfSweep {
    0% { transform: translateX(-110%); }
    100% { transform: translateX(120%); }
  }

  .shelf.just-born {
    animation: shelfBorn 480ms var(--e-bounce) both;
  }
  @keyframes shelfBorn {
    0% { opacity: 0; transform: scaleY(0.55) translateX(-10px); }
    100% { opacity: 1; transform: none; }
  }
  .shelf.just-grew {
    animation: shelfGrew 420ms var(--e-bounce) both;
  }
  @keyframes shelfGrew {
    0% { transform: scale(0.96); }
    55% { transform: scale(1.02); }
    100% { transform: scale(1); }
  }

  /* Rejilla 5 columnas */
  .p5x5 .s-grid {
    display: grid;
    grid-template-columns: repeat(5, 1fr);
    gap: var(--s-1);
    width: 100%;
    align-content: center;
    position: relative;
    z-index: 2;
  }
  .p5x5 .s-ico {
    width: 100%;
    aspect-ratio: 1;
    border-radius: var(--r-xs);
    overflow: hidden;
    position: relative;
    display: grid;
    place-items: center;
    transition: transform var(--d-2) var(--e-bounce), box-shadow var(--d-2) var(--e-soft);
  }
  .p5x5 .s-ico:hover {
    transform: scale(1.14) translateY(-1.5px);
    z-index: 6;
  }
  .p5x5 .s-ico.ok {
    box-shadow:
      0 0 0 1.5px var(--ic, var(--c)),
      0 3px 7px -2px color-mix(in srgb, var(--ic, var(--c)) 55%, rgba(0, 0, 0, 0.35));
  }
  .p5x5 .s-ico.ok::after {
    content: '';
    position: absolute;
    inset: 0;
    z-index: 1;
    border-radius: inherit;
    pointer-events: none;
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.32) 0%, transparent 48%);
  }
  .p5x5 .s-ico .ico-fb {
    width: 62%;
    height: 62%;
    display: grid;
    place-items: center;
    color: var(--ic, var(--c));
  }
  .p5x5 .s-ico .ico-fb :global(svg) {
    width: 100%;
    height: 100%;
    display: block;
  }

  /* Bloqueado: hueco tallado en cristal con punto de su rareza */
  .p5x5 .s-ico.lk {
    background: var(--lk-bg);
    box-shadow: inset 0 1.5px 3px var(--lk-in), inset 0 0 0 1px var(--line);
  }
  .p5x5 .s-ico.lk:hover {
    box-shadow:
      inset 0 1px 2px var(--lk-in),
      0 0 0 1.6px color-mix(in srgb, var(--ic, var(--c)) 72%, var(--line));
  }
  .p5x5 .s-ico.lk .art {
    width: 100%;
    height: 100%;
    opacity: 0.35;
    filter: grayscale(1) contrast(0.96);
    transition: opacity var(--d-2);
  }
  .p5x5 .s-ico.lk .art.ico-fb {
    width: 60%;
    height: 60%;
    color: var(--ink-2);
  }
  .p5x5 .s-ico.lk:hover .art {
    opacity: 0.6;
  }
  .p5x5 .s-ico.lk .sec {
    font-size: var(--t-s);
    font-weight: 800;
    color: var(--ink-2);
  }
  .p5x5 .s-ico.lk .lk-dot {
    position: absolute;
    right: 2.5px;
    bottom: 2.5px;
    width: 5.5px;
    height: 5.5px;
    border-radius: 50%;
    background: var(--ic, var(--c));
    opacity: 0.78;
    box-shadow: 0 0 0 1.2px var(--face-hi);
  }

  /* Casilla "+N" cuadrada y alineada a la rejilla 5×5 */
  .p5x5 .s-more {
    width: 100%;
    aspect-ratio: 1;
    border-radius: var(--r-xs);
    display: grid;
    place-items: center;
    font-size: var(--t-xs);
    font-weight: 800;
    color: var(--ink-2);
    letter-spacing: -0.03em;
    background: var(--glass-chip);
    box-shadow: inset 0 1px 0 var(--hl-ring), inset 0 0 0 1px var(--line);
  }
  .p5x5 .shelf.full .s-more {
    color: var(--c);
    background: color-mix(in srgb, var(--c) 16%, var(--glass-chip));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--c) 38%, transparent);
  }

  /* Entrada escalonada + pop de desbloqueo + partículas */
  .anim-in .shelf {
    animation: shelfIn 420ms var(--e-bounce) calc(var(--i, 0) * 52ms) both;
  }
  .anim-in .s-ico,
  .anim-in .s-more {
    animation: icoIn 330ms var(--e-bounce) calc(var(--i, 0) * 52ms + var(--j, 0) * 20ms + 75ms) both;
  }
  @keyframes shelfIn {
    0% { opacity: 0; transform: translateX(-12px) scale(0.96); }
    100% { opacity: 1; transform: none; }
  }
  @keyframes icoIn {
    0% { opacity: 0; transform: scale(0.52); }
    100% { opacity: 1; transform: scale(1); }
  }

  .s-ico.just-unlocked {
    animation: unlockPop 620ms var(--e-bounce) both;
    z-index: 7;
  }
  .s-ico.just-unlocked::before {
    content: '';
    position: absolute;
    inset: -4px;
    border-radius: var(--r-s);
    pointer-events: none;
    border: 2px solid var(--ic, var(--c));
    animation: unlockRing 680ms var(--e-soft) both;
  }
  @keyframes unlockPop {
    0% { transform: scale(0.45) rotate(-14deg); filter: brightness(1.9); }
    48% { transform: scale(1.24) rotate(5deg); filter: brightness(1.35); }
    100% { transform: scale(1) rotate(0); filter: none; }
  }
  @keyframes unlockRing {
    0% { opacity: 1; transform: scale(0.75); }
    100% { opacity: 0; transform: scale(1.65); }
  }

  .tick-pop {
    display: inline-block;
    animation: tickPop 420ms var(--e-bounce);
  }
  @keyframes tickPop {
    0% { transform: scale(1) translateY(0); }
    38% { transform: scale(1.26) translateY(-2px); color: var(--c-bump, var(--f1)); }
    100% { transform: scale(1) translateY(0); }
  }

  .spark {
    position: absolute;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    pointer-events: none;
    z-index: 25;
    background: var(--sc, var(--on));
    box-shadow: 0 0 8px var(--sc, var(--on));
    animation: sparkFly 680ms var(--e-soft) forwards;
  }
  @keyframes sparkFly {
    0% { opacity: 1; transform: translate(-50%, -50%) scale(1.15); }
    100% { opacity: 0; transform: translate(calc(-50% + var(--dx)), calc(-50% + var(--dy))) scale(0); }
  }

  /* Tablet: sin animaciones en bucle para cuidar la GPU móvil */
  :global(.tablet) .sheen-layer,
  :global(.tablet) .plat-chip :global(svg) {
    animation: none !important;
  }

  @media (prefers-reduced-motion: reduce) {
    .sheen-layer,
    .plat-chip :global(svg),
    .anim-in .shelf,
    .anim-in .s-ico,
    .anim-in .s-more,
    .s-ico.just-unlocked,
    .s-ico.just-unlocked::before,
    .tick-pop,
    .spark,
    .shelf-flash,
    .shelf.just-born,
    .shelf.just-grew {
      animation: none !important;
      transition-duration: 1ms !important;
    }
  }
</style>
