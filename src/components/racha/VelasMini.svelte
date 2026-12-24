<script lang="ts">
  // Mini velas de los últimos 7 días para la tarjeta de Inicio: barras soldadas dentro de
  // cápsula interior sin costuras, llama en días cumplidos y luna en días libres.
  import { dayDate, type WeekDay } from '../../lib/readgoals';

  let { week, goal, pending = false }: { week: WeekDay[]; goal: number; pending?: boolean } = $props();

  const H = 78;
  const WELL_H = H - 4; // inset 2px arriba y abajo
  const MAX_H = WELL_H - 17; // deja hueco arriba para llama o luna
  const DI = ['D', 'L', 'M', 'X', 'J', 'V', 'S'];
  const FLAME_D = 'M12 10.941c2.333 -3.308 .167 -7.823 -1 -8.941c0 3.395 -2.235 5.299 -3.667 6.706c-1.43 1.408 -2.333 3.621 -2.333 5.588c0 3.704 3.134 6.706 7 6.706s7 -3.002 7 -6.706c0 -1.712 -1.232 -4.403 -2.333 -5.588c-2.084 3.353 -3.257 3.353 -4.667 2.235';
  const MOON_D = 'M12 3c.132 0 .263 0 .393 0a7.5 7.5 0 0 0 7.92 12.446a9 9 0 1 1 -8.313 -12.454z';

  interface Layer {
    cls: 'b' | 'x' | 'xu' | 'p' | 'o' | 'f';
    height: number;
    delay: number;
    topCap: boolean;
  }

  const refGoal = $derived(goal > 0 ? goal : (week.find((w) => w.goal > 0)?.goal ?? 0));
  const scale = $derived.by(() => {
    if (refGoal <= 0) return 0;
    let hi = 1.6 * refGoal;
    for (const w of week) hi = Math.max(hi, w.goal || refGoal, w.min + (w.free ? w.free.paid + w.free.owe : 0));
    return MAX_H / hi;
  });
  const goalPx = $derived(refGoal * scale);

  const cols = $derived(week.map((w, i) => {
    const g = w.goal > 0 ? w.goal : refGoal;
    const isLitPreview = w.met && !(w.today && pending);
    const isPausedHol = w.holiday && !isLitPreview && !w.free;
    const raw: Array<{ cls: Layer['cls']; h: number; delay: number }> = [];
    if (scale > 0 && g > 0) {
      const bMin = Math.min(w.min, g);
      const exMin = Math.max(0, w.min - g);
      const usedMin = Math.min(exMin, Math.max(0, w.gave));
      const freeExMin = Math.max(0, exMin - usedMin);
      const festIceMin = isPausedHol ? Math.max(0, g - bMin) : 0;
      raw.push({ cls: 'b', h: bMin * scale, delay: 0.16 + i * 0.045 });
      if (freeExMin > 0) raw.push({ cls: 'x', h: freeExMin * scale, delay: 0.36 + i * 0.045 });
      if (usedMin > 0) raw.push({ cls: 'xu', h: usedMin * scale, delay: 0.44 + i * 0.045 });
      if (w.free) {
        if (w.free.paid > 0) raw.push({ cls: 'p', h: w.free.paid * scale, delay: 0.56 });
        if (w.free.owe > 0) raw.push({ cls: 'o', h: w.free.owe * scale, delay: 0.42 });
      }
      if (festIceMin > 0) raw.push({ cls: 'f', h: festIceMin * scale, delay: 0.34 + i * 0.045 });
    }
    const kept: Array<{ cls: Layer['cls']; h: number; delay: number }> = [];
    let bot = 0;
    for (const r of raw) {
      const h = Math.min(r.h, MAX_H - bot);
      if (h > 0.5) {
        kept.push({ cls: r.cls, h, delay: r.delay });
        bot += h;
      }
    }
    const layers: Layer[] = kept.map((r, idx) => ({
      cls: r.cls,
      height: r.h,
      delay: r.delay,
      topCap: idx === kept.length - 1,
    }));
    const topPx = bot;
    const lit = w.met && !(w.today && pending) && topPx >= 2;
    const moon = !lit && !!w.free;
    const snow = !lit && !moon && isPausedHol;
    const wait = !lit && !moon && !snow && w.today;
    const fd = (1.1 + ((i * 37) % 6) * 0.1).toFixed(2);
    const fdl = (((i * 23) % 10) * 0.1).toFixed(2);
    return {
      w,
      i,
      letter: DI[dayDate(w.day).getUTCDay()],
      layers,
      topPx,
      moonBot: Math.max(topPx, Math.min(MAX_H, w.min * scale)) + 4,
      goalBot: Math.min(MAX_H, g * scale) + 4,
      lit,
      moon,
      snow,
      wait,
      isPausedHol,
      fd,
      fdl,
    };
  }));
</script>

<div class="mt">
  {#each cols as c (c.w.day)}
    <div class="col" class:td={c.w.today} class:fest={c.isPausedHol}>
      <div class="mtb" class:met={c.lit} class:fest={c.isPausedHol} data-lit={c.w.today ? '' : undefined}>
        <div class="mtb-well">
          <div class="mstack">
            {#each c.layers as lay, li (li)}
              <i
                class={lay.cls}
                class:hi={lay.topCap}
                style="height:{lay.height.toFixed(1)}px;--d:{lay.delay.toFixed(2)}s"
              ></i>
            {/each}
          </div>
        </div>
        {#if c.lit}
          <span class="cnd top-ic on flame" style="bottom:{(2 + c.topPx + 3).toFixed(1)}px;--ig:{(c.w.today ? 0.1 : 0.48 + c.i * 0.05).toFixed(2)}s">
            <svg width="12" height="14" viewBox="0 0 24 24" fill="none" stroke-width="2.3" stroke-linecap="round" stroke-linejoin="round" style="--fd:{c.fd}s;--fdl:{c.fdl}s">
              <path d={FLAME_D} />
            </svg>
          </span>
        {:else if c.moon}
          <span class="top-ic moon on" style="bottom:{(2 + c.moonBot).toFixed(1)}px;--ig:{(0.55 + c.i * 0.05).toFixed(2)}s">
            <svg width="11" height="13" viewBox="0 0 24 24" fill="none" stroke-width="2.3" stroke-linecap="round" stroke-linejoin="round" style="--fdl:{c.fdl}s">
              <path d={MOON_D} />
            </svg>
          </span>
        {:else if c.snow}
          <span class="top-ic snow on" style="bottom:{(2 + c.topPx + 3).toFixed(1)}px;--ig:{(0.52 + c.i * 0.05).toFixed(2)}s">
            <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round">
              <path d="M12 2.6v18.8M9.6 5.2L12 7.5l2.4-2.3M9.6 18.8L12 16.5l2.4 2.3" />
              <path d="M12 2.6v18.8M9.6 5.2L12 7.5l2.4-2.3M9.6 18.8L12 16.5l2.4 2.3" transform="rotate(60 12 12)" />
              <path d="M12 2.6v18.8M9.6 5.2L12 7.5l2.4-2.3M9.6 18.8L12 16.5l2.4 2.3" transform="rotate(120 12 12)" />
            </svg>
          </span>
        {:else if c.wait}
          <span class="top-ic wait on" style="bottom:{(2 + c.goalBot).toFixed(1)}px;--ig:0.65s">
            <svg width="12" height="14" viewBox="0 0 24 24" fill="none" stroke-width="2.3" stroke-linecap="round" stroke-linejoin="round">
              <path d={FLAME_D} />
            </svg>
          </span>
        {/if}
      </div>
      <span>{c.letter}</span>
    </div>
  {/each}
  <i class="meta" style="bottom:{(20 + goalPx).toFixed(1)}px"></i>
</div>

<style>
  .mt{position:relative;display:flex;gap:7px;align-items:flex-end;height:100px;padding-top:4px;flex:none}
  .col{display:flex;flex-direction:column;align-items:center;gap:4px}
  .col span{font-size:10px;font-weight:800;line-height:14px;height:14px;color:var(--ink-3)}
  .col.td span{color:var(--ci)}
  .col.td.fest span{color:var(--ice-ink)}
  .mtb{position:relative;width:20px;height:78px;border-radius:7px;background:color-mix(in srgb,var(--ink-3) 14%,transparent);
    overflow:visible;box-shadow:inset 0 0 0 1px var(--line)}
  .mtb.fest{background:color-mix(in srgb,var(--ice) 12%,transparent);box-shadow:inset 0 0 0 1.4px color-mix(in srgb,var(--ice) 62%,transparent)}
  .col.td .mtb{box-shadow:inset 0 0 0 2px var(--c)}
  .col.td.fest .mtb{box-shadow:inset 0 0 0 2px var(--ice)}
  .col.td .mtb::after{content:'';position:absolute;inset:-4px;border-radius:11px;border:2px solid var(--c);pointer-events:none;animation:vpulse 2.2s ease-in-out infinite}
  .col.td.fest .mtb::after{border-color:var(--ice)}
  .mtb.met{box-shadow:inset 0 0 0 1px var(--line),inset 0 -18px 18px -12px color-mix(in srgb,var(--c) 35%,transparent)}
  .col.td .mtb.met{box-shadow:inset 0 0 0 2px var(--c),inset 0 -18px 18px -12px color-mix(in srgb,var(--c) 35%,transparent)}
  .mtb-well{position:absolute;inset:2px;border-radius:5px;overflow:hidden}
  .mstack{position:absolute;left:0;right:0;bottom:0;display:flex;flex-direction:column-reverse}
  .mstack>i{width:100%;flex:none;display:block;transform-origin:bottom;animation:vgrow .48s cubic-bezier(.22,1,.36,1) var(--d) both}
  .mstack>i.hi{border-radius:4px 4px 0 0}
  /* Igual que la pantalla de racha: una barra continua sin costuras; solo cambia el tono de cada tramo. */
  .mstack .b{background:linear-gradient(0deg,var(--c2,var(--c)),var(--c) 80%)}
  .mstack .x{background:linear-gradient(0deg,color-mix(in srgb,var(--c) 64%,white),color-mix(in srgb,var(--c) 44%,white))}
  :global(#stage[data-theme='dark']) .mstack .x{background:linear-gradient(0deg,color-mix(in srgb,var(--c) 62%,var(--tint-base)),color-mix(in srgb,var(--c) 44%,var(--tint-base)))}
  .mstack .xu,.mstack .p{background:linear-gradient(0deg,var(--am),var(--am2,var(--am)))}
  .mstack .o{background:var(--hatch);box-shadow:inset 0 2px 0 color-mix(in srgb,var(--am) 70%,transparent)}
  .mstack .f{background:var(--ice-frost),var(--ice-tube);box-shadow:inset 0 1.5px 0 rgba(255,255,255,.8)}
  .meta{position:absolute;left:-4px;right:-4px;height:0;border-top:2px dashed color-mix(in srgb,var(--ink-2) 55%,transparent);z-index:2;pointer-events:none}
  .top-ic{position:absolute;left:50%;z-index:5;pointer-events:none;transform:translateX(-50%);transform-origin:50% 100%}
  .top-ic svg{display:block;overflow:visible}
  .cnd svg{stroke:var(--c);fill:color-mix(in srgb,var(--c) 18%,transparent);transform-origin:50% 95%;
    animation:vflick var(--fd,1.4s) ease-in-out var(--fdl,0s) infinite;filter:drop-shadow(0 0 4px color-mix(in srgb,var(--c) 65%,transparent))}
  .top-ic.moon svg{stroke:var(--am);fill:color-mix(in srgb,var(--am) 28%,var(--tint-base));
    animation:vbob 3s ease-in-out var(--fdl,0s) infinite;filter:drop-shadow(0 0 4px color-mix(in srgb,var(--am) 55%,transparent))}
  .top-ic.snow{color:var(--ice-ink);filter:drop-shadow(0 0 5px color-mix(in srgb,var(--ice) 68%,transparent))}
  :global(#stage[data-theme='dark']) .top-ic.snow{color:var(--ice-hi)}
  .top-ic.wait svg{stroke:var(--c);fill:none;opacity:.55;stroke-dasharray:3 3;animation:vbreath 2.4s ease-in-out infinite}
  .top-ic.on{animation:vign .42s cubic-bezier(.34,1.32,.64,1) var(--ig,0s) both}
  @keyframes vgrow{from{transform:scaleY(0)}}
  @keyframes vign{0%{opacity:0;transform:translateX(-50%) scale(0)}100%{opacity:1;transform:translateX(-50%) scale(1)}}
  @keyframes vflick{0%,100%{transform:scale(1,1) rotate(0)}25%{transform:scale(.94,1.08) rotate(-4deg)}50%{transform:scale(1.05,.95) rotate(2deg)}75%{transform:scale(.97,1.05) rotate(4deg)}}
  @keyframes vbob{0%,100%{transform:translateY(0)}50%{transform:translateY(-3px)}}
  @keyframes vbreath{0%,100%{opacity:.35;transform:scale(.94)}50%{opacity:.7;transform:scale(1.04)}}
  @keyframes vpulse{0%{transform:scale(.82,.92);opacity:.55}50%,100%{transform:scale(1.16,1.06);opacity:0}}
</style>