<script lang="ts">
  // Panel izquierdo (Altar): aura de categoría, llama cristalina con brasas, contador grande,
  // chips de estado, mensaje breve y tarjeta de progreso de hoy.
  import { dayDate, FREE_MAX, GOAL_COL, groupOf, type GoalTrack, type StreakState } from '../../lib/readgoals';
  import { fmtGoal, fmtMin, freeDayName, holidayDayLabel, shortDate } from '../../lib/readfmt';
  import IconoRacha from './IconoRacha.svelte';
  import BloqueHielo from './BloqueHielo.svelte';
  import { triggerIceShatter } from './shatter';

  const MON_L = ['enero', 'febrero', 'marzo', 'abril', 'mayo', 'junio', 'julio', 'agosto', 'septiembre', 'octubre', 'noviembre', 'diciembre'];
  const EMBERS = [
    { left: 22, ex: '-15px', ed: '2.0s', edl: '0s', tip: false },
    { left: 36, ex: '15px', ed: '2.3s', edl: '0.6s', tip: true },
    { left: 29, ex: '-4px', ed: '1.9s', edl: '1.2s', tip: false },
  ];

  let {
    track,
    shownStreak,
    pending,
    today,
    calm,
    dark = false,
    igniteTick = 0,
    mx = 0,
    my = 0,
  }: {
    track: GoalTrack;
    shownStreak: number;
    pending: boolean;
    today: number;
    calm: boolean;
    dark?: boolean;
    igniteTick?: number;
    mx?: number;
    my?: number;
  } = $props();

  const col = $derived(GOAL_COL[track.key]);
  const isPlay = $derived(groupOf(track.key) === 'play');
  const isHoliday = $derived(track.holiday);
  const isLitToday = $derived(track.done && !pending);
  const isFrozen = $derived(isHoliday && !isLitToday);
  const effState: StreakState = $derived(pending && track.state === 'lit' ? 'ok' : track.state);
  const isRecord = $derived(shownStreak > 0 && shownStreak >= track.best && track.owe === 0);

  let shatterEl: HTMLCanvasElement | undefined = $state();
  let lastShatterTick = 0;
  $effect(() => {
    const t = igniteTick;
    if (t > 0 && t !== lastShatterTick && isHoliday && !calm && shatterEl) {
      triggerIceShatter(shatterEl, dark);
    }
    lastShatterTick = t;
  });

  const sinceText = $derived.by(() => {
    const rec = `${track.best} ${track.best === 1 ? 'día' : 'días'}`;
    if (shownStreak > 0) {
      const fromDay = Number.isFinite(track.streakFrom)
        ? track.streakFrom
        : (track.done && !pending ? today : today - 1) - shownStreak + 1;
      const from = dayDate(fromDay);
      return `Desde el ${from.getUTCDate()} de ${MON_L[from.getUTCMonth()]} · Récord: ${rec}`;
    }
    if (track.best > 0) return `Récord: ${rec}`;
    return `Cumple ${fmtGoal(track.goal)} hoy para empezarla`;
  });

  // Escala garantizada dentro del 100 %: .tz nunca puede desbordar el borde derecho.
  const goal = $derived(Math.max(1, track.goal));
  const todayShown = $derived(pending ? Math.min(track.today, goal * 0.6) : track.today);
  const needFree = $derived(track.urgent ? track.urgent.owe : track.open.length ? track.open[0].owe : 0);
  const tzStart = $derived(Math.max(goal, todayShown));
  const barMax = $derived(Math.max(goal, todayShown, tzStart + needFree, 1) * 1.06);
  const pctNum = (v: number) => Math.min(100, Math.max(0, (v / barMax) * 100));
  const pct = (v: number) => `${pctNum(v).toFixed(2)}%`;
  const tzLeftPct = $derived(pctNum(tzStart));
  const tzWidthPct = $derived(Math.max(0, Math.min(100 - tzLeftPct, pctNum(needFree))));

  const gaveToday = $derived(Math.round(track.week[6]?.gave ?? 0));
  const extraToday = $derived(Math.max(0, Math.round(track.today - track.goal)));
  const leftMeta = $derived(Math.max(1, Math.ceil(track.goal - track.today)));
</script>

{#if isHoliday}
  <div class="frost-corner" aria-hidden="true"></div>
{/if}
<div class="aura" class:sheltered={isFrozen} aria-hidden="true"></div>

<div class="hero" data-g={track.key}>
  <span class="kicker">Racha de {col.name}</span>
  {#if isHoliday}
    <div class="ice-hero-host">
      <canvas class="shatter-canvas" bind:this={shatterEl} width="340" height="260" aria-hidden="true"></canvas>
      {#if isFrozen}
        <BloqueHielo num={shownStreak} size="hero" {dark} {calm} {mx} {my} />
      {:else}
        <div class="anum thaw-pop">
          <span class="flm-wrap">
            {#if !calm}
              {#each EMBERS as e}
                <span
                  class="emb"
                  class:tip={e.tip}
                  style="left:{e.left}px;top:16px;--ex:{e.ex};--ed:{e.ed};--edl:{e.edl}"
                ></span>
              {/each}
            {/if}
            <span class="flm">
              <IconoRacha name="flame" size={60} crystal />
            </span>
          </span>
          <span class="nw"><span class="nn">{shownStreak}</span></span>
        </div>
      {/if}
    </div>
  {:else}
    <div class="anum">
      <span class="flm-wrap">
        {#if !calm}
          {#each EMBERS as e}
            <span
              class="emb"
              class:tip={e.tip}
              style="left:{e.left}px;top:16px;--ex:{e.ex};--ed:{e.ed};--edl:{e.edl}"
            ></span>
          {/each}
        {/if}
        <span class="flm">
          <IconoRacha name="flame" size={62} crystal />
        </span>
      </span>
      <span class="nw"><span class="nn">{shownStreak}</span></span>
    </div>
  {/if}
  <div class="aunit">{shownStreak === 1 ? 'día seguido' : 'días seguidos'}</div>
  <div class="best">{sinceText}</div>

  <div class="chips">
    {#if isHoliday}
      <span class="stchip fest">
        <IconoRacha name="snow" size={14} strokeWidth={2.3} />
        Tregua navideña · hasta el {shortDate(track.holidayEnd)}
      </span>
      {#if isLitToday}
        <span class="stchip lit">
          <IconoRacha name="flame" size={13} stroke="var(--on)" fill="rgba(255,255,255,.24)" />
          Encendida hoy
        </span>
      {:else if track.open.length > 0}
        <span class="stchip warn">
          <IconoRacha name="moon" size={14} />
          Libre pausado
        </span>
      {/if}
    {:else if effState === 'urgent'}
      <span class="stchip bad">
        <IconoRacha name="warn" size={15} stroke="var(--on)" />
        Plazo: {track.urgent && track.urgent.left <= 1 ? 'hoy' : 'mañana'}
      </span>
    {:else if effState === 'tope'}
      <span class="stchip warn">
        <IconoRacha name="lock" size={15} />
        Sin libres hasta el {Number.isFinite(track.tokenBack) ? freeDayName(track.tokenBack, false) : ''}
      </span>
    {:else if effState === 'debt'}
      <span class="stchip warn">
        <IconoRacha name="moon" size={15} />
        Día libre · faltan {fmtMin(track.owe, true)}
      </span>
    {:else if effState === 'lit'}
      <span class="stchip lit">
        <IconoRacha name="flame" size={15} stroke="var(--on)" fill="rgba(255,255,255,.24)" />
        Encendida hoy
      </span>
    {:else}
      <span class="stchip ok">
        <IconoRacha name="check" size={15} stroke="var(--on)" />
        Al día · falta poco
      </span>
    {/if}
    {#if isRecord && !isHoliday}
      <span class="stchip rec">
        <IconoRacha name="star" size={14} stroke="var(--amk)" fill="var(--am)" />
        Récord
      </span>
    {/if}
  </div>
</div>

<div class="msg glass-in">
  <div>
    {#if isHoliday}
      {#if isLitToday}
        ¡Has roto el hielo en <b class="i">Navidad</b>! Cumpliste tu meta de <b>{fmtGoal(track.goal)}</b> y hoy suma <b>+1 día</b> aunque sigas en tregua hasta el <b class="i">{shortDate(track.holidayEnd)}</b>.
      {:else if track.open.length > 0}
        {@const f = track.open[0]}
        Tu día libre del <b class="a">{freeDayName(f.day, true)}</b> está <b class="i">congelado</b> por Navidad: los días de plazo no corren hasta el <b class="i">{shortDate(track.holidayEnd + 1)}</b>. Si {isPlay ? 'juegas' : 'lees'} de más estos días, descuenta igual.
      {:else if pending}
        Meta de hoy alcanzada. Rompiendo el hielo en {col.name}…
      {:else}
        Del <b class="i">20 dic al 7 ene</b> tu racha está congelada y a salvo: no pierdes días ni gastas libres. Si hoy te apetece {isPlay ? 'jugar' : 'leer'} <b>{fmtGoal(track.goal)}</b>, rompe el hielo y suma <b>+1</b>.
      {/if}
    {:else if effState === 'urgent' && track.urgent}
      Te quedan <b class="r">{fmtMin(track.urgent.owe, true)}</b> para cubrir el día libre del <b class="a">{freeDayName(track.urgent.day, true)}</b>. El plazo acaba <b class="r">{track.urgent.left <= 1 ? 'hoy' : 'mañana'}</b>.
    {:else if effState === 'tope'}
      Has usado tus <b class="a">{FREE_MAX} días libres</b>. Si fallas antes del <b>{Number.isFinite(track.tokenBack) ? freeDayName(track.tokenBack, false) : ''}</b> la racha se corta. {#if track.owe > 0}Debes <b class="a">{fmtMin(track.owe, true)}</b> en total.{/if}
    {:else if effState === 'debt' && track.open.length}
      {@const f = track.open[0]}
      El <b class="a">{freeDayName(f.day, true)}</b> usaste un día libre. Recupera <b class="a">{fmtMin(f.owe, true)}</b> hasta el <b>{freeDayName(f.deadline, false)}</b> {isPlay ? 'jugando' : 'leyendo'} por encima de tu meta.
    {:else if effState === 'lit'}
      Hoy ya has cumplido tu meta de <b>{fmtGoal(track.goal)}</b>. Lo que {isPlay ? 'juegues' : 'leas'} de más no se acumula para otros días.
    {:else if pending}
      Meta de hoy alcanzada. Encendiendo la racha de {col.name}…
    {:else}
      Vas al día. Te faltan <b>{fmtMin(leftMeta, true)}</b> hoy para encender la racha y sumar <b>{shownStreak + 1} {shownStreak + 1 === 1 ? 'día' : 'días'}</b>.
    {/if}
  </div>
</div>

<div class="tday glass-in">
  <div class="r1">
    <b class="big">{fmtMin(Math.round(track.today), true)} <small>de {fmtGoal(track.goal)}</small></b>
    <span class="dt" class:fest={isHoliday}>
      {#if isHoliday}
        {holidayDayLabel(today)}
      {:else}
        Hoy · {freeDayName(today, false)}{#if track.nextGoal !== track.goal && track.nextGoal > 0}{' · '}mañana {fmtGoal(track.nextGoal)}{/if}
      {/if}
    </span>
  </div>
  <div class="tbar" class:fest={isHoliday}>
    <div class="tbar-track">
      {#if tzWidthPct > 0.2}
        <i class="tz" style="left:{tzLeftPct.toFixed(2)}%;width:{tzWidthPct.toFixed(2)}%"></i>
      {/if}
      <i class="tf" style="width:{pct(todayShown)}"></i>
    </div>
    <i class="tm" style="left:{pct(goal)}"></i>
  </div>
  <div class="sub">
    {#if isHoliday}
      {#if isLitToday}
        Meta cumplida en Navidad{#if gaveToday > 0}{' · '}<b>+{fmtMin(gaveToday, true)}</b> van al día libre{:else if extraToday > 0}{' · '}<b>+{fmtMin(extraToday, true)}</b> de más hoy{/if}
      {:else if pending}
        Meta de hoy cumplida en Navidad
      {:else if track.open.length > 0}
        Opcional en festivo · <b>{fmtMin(leftMeta, true)}</b> para sumar hoy (deuda en pausa)
      {:else}
        Sin prisa hoy · <b class="i">racha congelada</b> · faltan <b>{fmtMin(leftMeta, true)}</b> si quieres sumar +1
      {/if}
    {:else if track.done && !pending}
      Meta cumplida{#if gaveToday > 0}{' · '}<b>+{fmtMin(gaveToday, true)}</b> van al día libre{:else if track.open.length}{' · '}faltan <b>{fmtMin(track.owe, true)}</b> del día libre{:else if extraToday > 0}{' · '}<b>+{fmtMin(extraToday, true)}</b> de más hoy{/if}
    {:else if pending}
      Meta de hoy cumplida
    {:else}
      Faltan <b>{fmtMin(leftMeta, true)}</b> hoy {#if needFree > 0}y <b>{fmtMin(needFree, true)}</b> del día libre{:else}para encender la racha{/if}
    {/if}
  </div>
</div>

<style>
  .aura {
    position: absolute;
    left: 50%;
    top: 56px;
    width: 300px;
    height: 220px;
    transform: translateX(-50%);
    border-radius: 50%;
    pointer-events: none;
    background: radial-gradient(
      circle,
      color-mix(in srgb, var(--v1) 24%, transparent),
      color-mix(in srgb, var(--v2) 10%, transparent) 48%,
      transparent 74%
    );
  }
  :global(#stage[data-theme='dark']) .aura {
    background: radial-gradient(
      circle,
      color-mix(in srgb, var(--v1) 32%, transparent),
      color-mix(in srgb, var(--v2) 14%, transparent) 50%,
      transparent 74%
    );
  }
  .aura.sheltered {
    background:
      radial-gradient(circle at 40% 45%, color-mix(in srgb, var(--ice) 26%, transparent), transparent 62%),
      radial-gradient(circle at 65% 55%, color-mix(in srgb, var(--v1) 18%, transparent), transparent 68%);
  }
  .ice-hero-host {
    position: relative;
    display: inline-flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    min-height: 120px;
    margin: 2px 0 0;
    perspective: 700px;
  }
  .shatter-canvas {
    position: absolute;
    left: 50%;
    top: 50%;
    width: 340px;
    height: 260px;
    transform: translate(-50%, -50%);
    pointer-events: none;
    z-index: 20;
  }
  .thaw-pop {
    animation: thawPop 420ms var(--e-bounce) both;
  }

  .hero {
    position: relative;
    z-index: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 5px;
    animation: fade var(--d-3) var(--e-soft) both;
  }
  .kicker {
    font-size: var(--t-xs);
    font-weight: 800;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--ink-2);
  }
  .anum {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 10px;
    margin-top: 4px;
  }
  .flm-wrap {
    position: relative;
    display: grid;
    place-items: center;
    width: 62px;
    height: 72px;
    flex: none;
  }
  .flm {
    display: block;
    transform-origin: 50% 85%;
  }
  .emb {
    position: absolute;
    z-index: 5;
    width: 4px;
    height: 4px;
    border-radius: 50%;
    background: var(--v1);
    box-shadow: 0 0 6px var(--v1);
    pointer-events: none;
    opacity: 0;
    animation: embr var(--ed) ease-out var(--edl) infinite;
  }
  .emb.tip {
    background: var(--fl-tip);
    box-shadow: 0 0 6px var(--fl-tip);
  }
  .nw {
    display: inline-block;
    height: 92px;
    overflow: hidden;
    vertical-align: bottom;
  }
  .nn {
    display: block;
    font-size: 92px;
    line-height: 92px;
    font-weight: 800;
    letter-spacing: -0.03em;
    font-variant-numeric: tabular-nums;
    background: var(--r-gf);
    -webkit-background-clip: text;
    background-clip: text;
    color: transparent;
  }
  :global(#stage[data-theme='dark']) .nn {
    background: linear-gradient(125deg, var(--on) 10%, var(--g1) 52%, var(--v1));
    -webkit-background-clip: text;
    background-clip: text;
  }
  .aunit {
    font-size: var(--t-xl);
    font-weight: 800;
    line-height: 1.1;
    color: var(--ink-2);
  }
  .best {
    font-size: var(--t-s);
    font-weight: 500;
    line-height: 1.25;
    color: var(--ink-2);
  }
  .chips {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
    justify-content: center;
    margin-top: 4px;
  }
  .stchip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 32px;
    padding: 0 13px;
    border-radius: var(--r-pill);
    font-size: var(--t-s);
    font-weight: 800;
    white-space: nowrap;
  }
  .stchip.lit {
    background: var(--r-gf);
    color: var(--on);
    box-shadow: 0 6px 14px -8px color-mix(in srgb, var(--f2) 75%, black);
  }
  .stchip.ok {
    background: var(--ok-f);
    color: var(--on);
  }
  .stchip.warn {
    background: var(--am-soft);
    color: var(--amk);
    box-shadow: inset 0 0 0 1.5px color-mix(in srgb, var(--am) 62%, transparent);
  }
  .stchip.bad {
    background: var(--bad-f);
    color: var(--on);
  }
  .stchip.rec {
    background: var(--am-soft);
    color: var(--amk);
    box-shadow: inset 0 0 0 1.5px color-mix(in srgb, var(--am) 70%, transparent);
  }
  .stchip.fest {
    background: var(--ice-soft);
    color: var(--ice-ink);
    box-shadow: inset 0 0 0 1.5px color-mix(in srgb, var(--ice) 62%, transparent);
  }

  .msg {
    position: relative;
    z-index: 1;
    flex: 1;
    padding: 13px 16px;
    display: flex;
    align-items: center;
    font-size: var(--t-m);
    line-height: 1.38;
    font-weight: 500;
    color: var(--ink);
    animation: fade var(--d-3) var(--e-soft) 80ms both;
  }
  .msg b {
    font-weight: 800;
    color: var(--fi);
  }
  .msg b.a {
    color: var(--amk);
  }
  .msg b.r {
    color: var(--badk);
  }
  .msg b.i,
  .sub b.i {
    color: var(--ice-ink);
  }
  .dt.fest {
    color: var(--ice-ink);
  }
  .tbar.fest {
    background: color-mix(in srgb, var(--ice) 14%, color-mix(in srgb, var(--ink-3) 14%, transparent));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--ice) 32%, transparent);
  }

  .tday {
    position: relative;
    z-index: 1;
    flex: none;
    padding: 13px 16px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    animation: fade var(--d-3) var(--e-soft) 140ms both;
  }
  .r1 {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: 8px;
  }
  .big {
    font-size: var(--t-xl);
    font-weight: 800;
    line-height: 1.1;
    color: var(--ink);
    font-variant-numeric: tabular-nums;
  }
  .big small {
    font-size: var(--t-s);
    font-weight: 700;
    color: var(--ink-2);
  }
  .dt {
    font-size: var(--t-s);
    font-weight: 700;
    color: var(--ink-2);
    white-space: nowrap;
  }
  .tbar {
    position: relative;
    height: 14px;
    border-radius: var(--r-pill);
    background: color-mix(in srgb, var(--ink-3) 16%, transparent);
  }
  .tbar-track {
    position: absolute;
    inset: 0;
    border-radius: var(--r-pill);
    overflow: hidden;
  }
  .tf {
    position: absolute;
    left: 0;
    top: 0;
    bottom: 0;
    border-radius: var(--r-pill);
    background: linear-gradient(90deg, var(--v2), var(--v1));
    box-shadow: 0 2px 10px -2px color-mix(in srgb, var(--v1) 60%, transparent);
    transform-origin: 0 50%;
    transition: width 560ms var(--e-pour);
    animation: barin 650ms var(--e-pour) 140ms both;
  }
  .tz {
    position: absolute;
    top: 0;
    bottom: 0;
    border-radius: 0 var(--r-pill) var(--r-pill) 0;
    background: var(--hatch);
    box-shadow: inset 0 0 0 1.5px color-mix(in srgb, var(--am) 68%, transparent);
  }
  .tm {
    position: absolute;
    top: -4px;
    bottom: -4px;
    width: 3px;
    border-radius: 2px;
    background: var(--ink);
    transform: translateX(-50%);
    pointer-events: none;
  }
  .sub {
    font-size: var(--t-s);
    font-weight: 500;
    line-height: 1.3;
    color: var(--ink-2);
  }
  .sub b {
    font-weight: 800;
    color: var(--ink);
  }

  @keyframes fade {
    from { opacity: 0; transform: translateY(6px); }
    to { opacity: 1; transform: none; }
  }
  @keyframes barin {
    from { transform: scaleX(0); }
  }
  @keyframes thawPop {
    0% { transform: scale(0.86); opacity: 0.4; }
    65% { transform: scale(1.06); opacity: 1; }
    100% { transform: scale(1); opacity: 1; }
  }
  @keyframes embr {
    0% { opacity: 0; transform: translate(0, 0) scale(0.9); }
    22% { opacity: 0.9; }
    100% { opacity: 0; transform: translate(var(--ex), -52px) scale(0.2); }
  }
  @media (prefers-reduced-motion: reduce) {
    .hero,
    .msg,
    .tday,
    .tf,
    .emb {
      animation: none !important;
      transition: none !important;
    }
  }
</style>