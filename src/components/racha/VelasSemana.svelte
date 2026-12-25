<script lang="ts">
  // Gráfico de los últimos 7 días en velas de cristal: carga secuencial por capas dentro de
  // cápsula soldada, línea de meta sin colisiones, detalle al enfocar y animación
  // Llama -> estrella -> luna -> lluvia dorada para la recuperación de días libres.
  import { untrack } from 'svelte';
  import type { GoalTrack } from '../../lib/readgoals';
  import { fmtGoal, fmtMin, freeDayName, freeLeft } from '../../lib/readfmt';
  import IconoRacha from './IconoRacha.svelte';

  const TUBE_H = 212;
  const WELL_H = TUBE_H - 10; // inset 5px arriba y abajo
  const LABEL_OFFSET = 46; // .dlab 38px + margin-top 8px

  interface Layer {
    kind: 'base' | 'extra' | 'gave' | 'free' | 'fest';
    h: number;
    dl: number;
    dur: number;
    topCap: boolean;
  }

  interface Flow {
    from: number;
    to: number;
    amt: number;
  }

  let {
    track,
    pending,
    calm,
    igniteTick = 0,
  }: {
    track: GoalTrack;
    pending: boolean;
    calm: boolean;
    igniteTick?: number;
  } = $props();

  let boxEl: HTMLDivElement | undefined = $state();
  let svgEl: SVGSVGElement | undefined = $state();
  let hoveredIdx = $state<number | null>(null);

  const cap = (s: string) => (s ? s.charAt(0).toUpperCase() + s.slice(1) : '');
  const baseGoal = $derived(Math.max(1, track.goal));

  const maxVal = $derived.by(() => {
    let hi = 1.62 * baseGoal;
    for (const d of track.week) {
      const top = Math.max(d.goal || baseGoal, d.min + (d.free ? d.free.paid + d.free.owe : 0));
      if (top * 1.12 > hi) hi = top * 1.12;
    }
    return hi;
  });

  const K = $derived((WELL_H - 8) / maxVal);
  const goalBottom = $derived(LABEL_OFFSET + 5 + baseGoal * K);

  // Flujos reales dentro de la ventana de 7 días (FIFO como en el motor de metas).
  const flowInfo = $derived.by(() => {
    const week = track.week;
    const rem = week.map((w) => (w.free ? w.free.paid : 0));
    const flows: Flow[] = [];
    const incoming = week.map(() => 0);

    for (let j = 1; j < week.length; j++) {
      if (week[j].today && pending) continue;
      let e = week[j].gave;
      if (e <= 0) continue;
      for (let i = 0; i < j && e > 0; i++) {
        if (!week[i].free || rem[i] <= 0) continue;
        const amt = Math.min(e, rem[i]);
        if (amt > 0.5) {
          flows.push({ from: j, to: i, amt });
          incoming[i] += amt;
          rem[i] -= amt;
          e -= amt;
        }
      }
    }
    return { flows, incoming };
  });
  // Firma estable de los flujos: el efecto de la lluvia dorada solo se repite si cambian de verdad
  // (track se recalcula con app.now cada 20 s aunque no cambie nada).
  const flowSig = $derived(flowInfo.flows.map((f) => `${f.from}>${f.to}:${Math.round(f.amt)}`).join('|'));

  const hasHoliday = $derived(track.week.some((d) => d.holiday));
  const hasFreeOrDebt = $derived(track.open.length > 0 || track.week.some((d) => !!d.free || d.gave > 0));
  const holBand = $derived.by(() => {
    let first = -1;
    let last = -1;
    track.week.forEach((d, idx) => {
      if (d.holiday) {
        if (first < 0) first = idx;
        last = idx;
      }
    });
    if (first < 0) return null;
    const left = Math.max(0, first * 99 - 10);
    const rightEdge = last * 99 + 76 + 10;
    return { left, width: Math.max(86, rightEdge - left) };
  });

  const candles = $derived.by(() => {
    return track.week.map((d, i) => {
      const g = Math.max(1, d.goal || baseGoal);
      const isWaitToday = d.today && pending;
      const effMin = isWaitToday ? Math.min(d.min, g * 0.6) : d.min;
      const baseMin = Math.min(effMin, g);
      const extraTot = isWaitToday ? 0 : Math.max(0, effMin - g);
      const gaveMin = isWaitToday ? 0 : Math.min(d.gave, extraTot);
      const freeExtra = Math.max(0, extraTot - gaveMin);

      const hasFree = !!d.free;
      const paidMin = d.free ? d.free.paid : 0;
      const oweMin = d.free ? d.free.owe : 0;
      const needH = hasFree ? (paidMin + oweMin) * K : 0;
      const paidH = hasFree ? paidMin * K : 0;

      const isPausedHol = d.holiday && (!d.met || isWaitToday) && !hasFree;
      const festIceMin = isPausedHol ? Math.max(0, g - baseMin) : 0;

      // Parte que ya estaba pagada antes de los últimos 7 días (para no ocultar pagos anteriores).
      const inc = flowInfo.incoming[i] ?? 0;
      const prePaid = hasFree ? Math.max(0, paidMin - inc) : 0;
      const initPaidClip = calm || !hasFree || paidMin <= 0 || inc <= 0
        ? 'inset(0% 0 0 0)'
        : `inset(${((1 - prePaid / paidMin) * 100).toFixed(1)}% 0 0 0)`;

      const raw: Array<Omit<Layer, 'topCap'>> = [];
      if (baseMin * K > 0.5) raw.push({ kind: 'base', h: baseMin * K, dl: 80 + i * 48, dur: 430 });
      if (freeExtra * K > 0.5) raw.push({ kind: 'extra', h: freeExtra * K, dl: 330 + i * 48, dur: 320 });
      if (gaveMin * K > 0.5) raw.push({ kind: 'gave', h: gaveMin * K, dl: (freeExtra > 0 ? 460 : 340) + i * 48, dur: 280 });
      if (hasFree && needH > 0.5) raw.push({ kind: 'free', h: needH, dl: 320 + i * 48, dur: 340 });
      if (festIceMin * K > 0.5) raw.push({ kind: 'fest', h: festIceMin * K, dl: 240 + i * 48, dur: 340 });

      const layers: Layer[] = raw.map((l, idx) => ({ ...l, topCap: idx === raw.length - 1 }));
      const totH = layers.reduce((a, l) => a + l.h, 0);
      const finishMs = layers.length ? layers[layers.length - 1].dl + layers[layers.length - 1].dur - 90 : 300;
      const isLit = d.met && !isWaitToday && totH >= 2;
      const isUrgent = !!d.free && !d.free.done && !d.free.paused && d.free.left <= 1;
      const tagDelay = inc > 0 && d.free?.done ? 1500 : finishMs + 80;

      return {
        d,
        i,
        g,
        isWaitToday,
        isPausedHol,
        gaveMin,
        hasFree,
        paidMin,
        paidH,
        prePaid,
        initPaidClip,
        layers,
        totH,
        finishMs,
        isLit,
        isUrgent,
        tagDelay,
        flameBot: Math.min(TUBE_H - 12, 5 + totH + 3),
        moonBot: Math.min(TUBE_H - 14, 5 + Math.max(totH, baseMin * K) + 6),
        waitBot: Math.min(TUBE_H - 16, 5 + Math.max(totH, g * K) + 6),
      };
    });
  });

  const hoveredSummary = $derived.by(() => {
    if (hoveredIdx === null) return null;
    const c = candles[hoveredIdx];
    if (!c) return null;
    const d = c.d;
    const parts: string[] = [`${fmtMin(Math.round(d.min), true)} de ${fmtGoal(c.g)}`];
    if (c.gaveMin > 0) parts.push(`Aporta +${fmtMin(Math.round(c.gaveMin), true)} al día libre`);
    else if (d.min > c.g && !c.isWaitToday) parts.push(`+${fmtMin(Math.round(d.min - c.g), true)} de más`);
    if (d.free) {
      parts.push(
        d.free.done
          ? 'Día libre recuperado'
          : d.free.paused
            ? `Día libre pausado por Navidad · faltan ${fmtMin(Math.round(d.free.owe), true)}`
            : `Faltan ${fmtMin(Math.round(d.free.owe), true)} · ${freeLeft(d.free)}`,
      );
    } else if (d.holiday && c.isLit) {
      parts.push('Meta cumplida en Navidad · suma +1 a la racha');
    } else if (c.isPausedHol) {
      parts.push('Día festivo · racha en pausa (sin gastar libre)');
    } else if (d.broken) {
      parts.push('Racha rota este día');
    }
    return {
      title: d.today ? `Hoy · ${freeDayName(d.day, true)}` : cap(freeDayName(d.day, true)),
      detail: parts.join(' · '),
    };
  });

  function makeSvg<K extends keyof SVGElementTagNameMap>(tag: K, attrs: Record<string, string> = {}) {
    const el = document.createElementNS('http://www.w3.org/2000/svg', tag);
    for (const [k, v] of Object.entries(attrs)) el.setAttribute(k, v);
    return el;
  }

  function stageScale() {
    const stage = boxEl?.closest<HTMLElement>('#stage');
    const w = stage?.getBoundingClientRect().width ?? 1280;
    return w > 0 ? w / 1280 : 1;
  }

  function ptInBox(el: Element, ay = 0.5): [number, number] {
    if (!boxEl) return [0, 0];
    const sc = stageScale();
    const cr = boxEl.getBoundingClientRect();
    const r = el.getBoundingClientRect();
    return [(r.left + r.width / 2 - cr.left) / sc, (r.top + r.height * ay - cr.top) / sc];
  }

  function spawnSpark(x: number, y: number, dx: number, dy: number, size: number, col: string, dur = 440) {
    if (!boxEl || calm) return;
    const sp = document.createElement('i');
    sp.className = 'fx-part';
    sp.style.cssText = `left:${x - size / 2}px;top:${y - size / 2}px;width:${size}px;height:${size}px;border-radius:50%;background:${col};box-shadow:0 0 6px ${col}`;
    boxEl.appendChild(sp);
    sp.animate(
      [
        { transform: 'translate(0, 0) scale(1)', opacity: 0.95 },
        { transform: `translate(${dx}px, ${dy}px) scale(0.15)`, opacity: 0 },
      ],
      { duration: dur, easing: 'cubic-bezier(0.2, 0.8, 0.3, 1)' },
    ).onfinish = () => sp.remove();
  }

  function flashMeniscus(paidEl: HTMLElement, fracFromBottom: number) {
    const mf = paidEl.querySelector<HTMLElement>('.meniscus-flash');
    if (!mf) return;
    mf.style.bottom = `calc(${(fracFromBottom * 100).toFixed(1)}% - 3px)`;
    mf.animate(
      [
        { opacity: 0, transform: 'scaleX(0.4)' },
        { opacity: 1, transform: 'scaleX(1)' },
        { opacity: 0, transform: 'scaleX(0.8)' },
      ],
      { duration: 460, easing: 'ease-out' },
    );
  }

  // Propuesta 4: Llama -> estrella ✦ -> luna que brilla -> lluvia dorada que llena el tubo + arcos en hover.
  $effect(() => {
    void flowSig;
    const flows = untrack(() => flowInfo.flows);
    const isCalm = calm;
    const key = track.key;
    void key;
    if (!boxEl || !svgEl) return;

    let cancelled = false;
    const timers: ReturnType<typeof setTimeout>[] = [];
    const hoverArcs: Array<{ el: SVGPathElement; from: number; to: number }> = [];

    const raf = requestAnimationFrame(() => {
      if (cancelled || !boxEl || !svgEl) return;
      const sc = stageScale();
      const cr = boxEl.getBoundingClientRect();
      svgEl.setAttribute('viewBox', `0 0 ${(cr.width / sc).toFixed(1)} ${(cr.height / sc).toFixed(1)}`);
      svgEl.innerHTML = '';

      // Arcos finos de cristal visibles solo al enfocar días conectados.
      flows.forEach((f, idx) => {
        const a = boxEl?.querySelector(`[data-day="${f.from}"] [data-gave]`);
        const b = boxEl?.querySelector(`[data-paid-for="${f.to}"]`);
        if (!a || !b) return;
        const [x1, y1] = ptInBox(a, 0.5);
        const [x2, y2] = ptInBox(b, 0.5);
        const cx = (x1 + x2) / 2;
        const cy = Math.min(y1, y2) - 56 - idx * 14;
        const hp = makeSvg('path', {
          d: `M${x1.toFixed(1)} ${y1.toFixed(1)} Q${cx.toFixed(1)} ${cy.toFixed(1)} ${x2.toFixed(1)} ${y2.toFixed(1)}`,
          class: 'hover-arc',
          'data-from': String(f.from),
          'data-to': String(f.to),
        });
        svgEl?.appendChild(hp);
        hoverArcs.push({ el: hp, from: f.from, to: f.to });
      });

      if (isCalm || !flows.length) return;

      const list = untrack(() => candles);
      const acc: Record<number, number> = {};
      list.forEach((c) => { acc[c.i] = c.prePaid; });

      flows.forEach((f, idx) => {
        const fromFlame = boxEl?.querySelector(`[data-day="${f.from}"] [data-ic="flame"]`) ?? boxEl?.querySelector(`[data-day="${f.from}"] [data-gave]`);
        const toMoon = boxEl?.querySelector(`[data-day="${f.to}"] [data-ic="moon"]`);
        const moonInner = boxEl?.querySelector<HTMLElement>(`[data-day="${f.to}"] [data-moon-inner]`);
        const paidEl = boxEl?.querySelector<HTMLElement>(`[data-paid-for="${f.to}"]`);
        if (!fromFlame || !toMoon || !paidEl || !svgEl) return;
        const paid: HTMLElement = paidEl;

        const [x1, y1] = ptInBox(fromFlame, 0.5);
        const [x2, y2] = ptInBox(toMoon, 0.5);
        const [, yBar] = ptInBox(paidEl, 0.5);
        const cx = (x1 + x2) / 2;
        const cy = Math.min(y1, y2) - 46 - idx * 14;
        const dPath = `M${x1.toFixed(1)} ${y1.toFixed(1)} Q${cx.toFixed(1)} ${cy.toFixed(1)} ${x2.toFixed(1)} ${y2.toFixed(1)}`;

        const trail = makeSvg('path', {
          d: dPath,
          fill: 'none',
          stroke: 'var(--gold-hi)',
          'stroke-width': '2.4',
          'stroke-linecap': 'round',
          opacity: '0',
          style: 'filter:drop-shadow(0 0 6px var(--gold-mid))',
        });
        const star = makeSvg('path', {
          d: 'M0,-9 L2.2,-2.2 L9,0 L2.2,2.2 L0,9 L-2.2,2.2 L-9,0 L-2.2,-2.2 Z',
          fill: '#fff9db',
          stroke: 'var(--gold-mid)',
          'stroke-width': '1.2',
          opacity: '0',
          style: 'filter:drop-shadow(0 0 8px var(--gold-mid))',
        });
        svgEl.append(trail, star);
        const len = trail.getTotalLength();
        const tail = Math.min(58, len * 0.35);
        const total = parseFloat(paidEl.dataset.totalPaid || '0') || f.amt;

        timers.push(
          setTimeout(() => {
            if (cancelled) return;
            const t0 = performance.now();
            const dur = 560;
            function step(now: number) {
              if (cancelled) return;
              const k = Math.min(1, (now - t0) / dur);
              const e = k < 0.5 ? 2 * k * k : 1 - Math.pow(-2 * k + 2, 2) / 2;
              const dist = e * len;
              const ct = tail * Math.sin(k * Math.PI);
              trail.setAttribute('stroke-dasharray', `${ct.toFixed(1)} ${(len + 20).toFixed(1)}`);
              trail.setAttribute('stroke-dashoffset', `${(ct - dist).toFixed(1)}`);
              trail.setAttribute('opacity', (0.82 * Math.sin(k * Math.PI)).toFixed(2));
              const p = trail.getPointAtLength(dist);
              star.setAttribute(
                'transform',
                `translate(${p.x.toFixed(1)} ${p.y.toFixed(1)}) rotate(${(k * 180).toFixed(0)}) scale(${(0.8 + 0.35 * Math.sin(k * Math.PI)).toFixed(2)})`,
              );
              star.setAttribute('opacity', String(k < 0.1 ? k / 0.1 : k > 0.9 ? (1 - k) / 0.1 : 1));
              if (k < 1) {
                requestAnimationFrame(step);
              } else {
                trail.remove();
                star.remove();
                // La luna brilla, cabecea y suelta lluvia dorada dentro del tubo.
                moonInner?.animate(
                  [
                    { transform: 'scale(1) rotate(0deg)', filter: 'drop-shadow(0 0 4px color-mix(in srgb, var(--am) 40%, transparent))' },
                    { transform: 'scale(1.42) rotate(-14deg)', filter: 'drop-shadow(0 0 14px var(--gold-hi))' },
                    { transform: 'scale(1) rotate(0deg)', filter: 'drop-shadow(0 0 4px color-mix(in srgb, var(--am) 40%, transparent))' },
                  ],
                  { duration: 540, easing: 'cubic-bezier(0.34, 1.32, 0.64, 1)' },
                );
                for (let g = 0; g < 6; g++) {
                  const a = (Math.PI * 2 * g) / 6;
                  spawnSpark(x2, y2, Math.cos(a) * 20, Math.sin(a) * 20, 4, 'var(--gold-hi)', 420);
                }
                for (let r = 0; r < 7; r++) {
                  timers.push(
                    setTimeout(() => {
                      if (cancelled || !boxEl) return;
                      const rx = x2 + (r - 3) * 7.5;
                      const drop = document.createElement('i');
                      drop.className = 'fx-part';
                      drop.style.cssText = `left:${rx}px;top:${y2 + 8}px;width:3px;height:14px;border-radius:99px;background:linear-gradient(180deg,transparent,var(--gold-hi),var(--gold-mid));box-shadow:0 0 6px var(--gold-mid)`;
                      boxEl.appendChild(drop);
                      drop.animate(
                        [
                          { transform: 'translateY(0) scaleY(0.5)', opacity: 0 },
                          { transform: `translateY(${((yBar - y2) * 0.45).toFixed(0)}px) scaleY(1.1)`, opacity: 1 },
                          { transform: `translateY(${Math.max(26, yBar - y2).toFixed(0)}px) scaleY(0.6)`, opacity: 0 },
                        ],
                        { duration: 380, easing: 'ease-in' },
                      ).onfinish = () => drop.remove();
                    }, r * 42),
                  );
                }
                timers.push(
                  setTimeout(() => {
                    if (cancelled) return;
                    acc[f.to] = (acc[f.to] || 0) + f.amt;
                    const frac = Math.min(1, acc[f.to] / total);
                    paid.style.clipPath = `inset(${((1 - frac) * 100).toFixed(1)}% 0 0 0)`;
                    paid.classList.add('hit');
                    flashMeniscus(paid, frac);
                    timers.push(setTimeout(() => paid.classList.remove('hit'), 380));
                  }, 180),
                );
              }
            }
            requestAnimationFrame(step);
          }, 720 + idx * 780),
        );
      });
    });

    return () => {
      cancelled = true;
      cancelAnimationFrame(raf);
      timers.forEach(clearTimeout);
      boxEl?.querySelectorAll('.fx-part').forEach((el) => el.remove());
    };
  });

  // Iluminar los arcos de conexión al pasar el ratón por cualquier día implicado.
  $effect(() => {
    const idx = hoveredIdx;
    svgEl?.querySelectorAll<SVGPathElement>('.hover-arc').forEach((hp) => {
      const active = idx !== null && (Number(hp.dataset.from) === idx || Number(hp.dataset.to) === idx);
      hp.classList.toggle('show', active);
    });
  });

  // Al encender hoy: onda expansiva + chispas de la categoría + ola hacia atrás por la racha.
  let lastTick = 0;
  $effect(() => {
    const t = igniteTick;
    if (!t || t === lastTick || calm || !boxEl) {
      lastTick = t;
      return;
    }
    lastTick = t;
    const list = untrack(() => candles);
    const todayC = list[6];
    const todayIc = boxEl.querySelector('[data-day="6"] [data-ic="flame"]');
    if (todayC && todayC.isLit && todayIc) {
      const [cx, cy] = ptInBox(todayIc, 0.5);
      const rg = document.createElement('span');
      rg.className = 'fx-part shock';
      rg.style.left = `${cx}px`;
      rg.style.top = `${cy}px`;
      boxEl.appendChild(rg);
      rg.animate(
        [{ transform: 'scale(0.4)', opacity: 0.9 }, { transform: 'scale(3.4)', opacity: 0 }],
        { duration: 640, easing: 'cubic-bezier(0.2, 0.8, 0.3, 1)' },
      ).onfinish = () => rg.remove();

      const cols = ['var(--v1)', 'var(--v2)', 'var(--fl-tip)', '#ffffff'];
      for (let i = 0; i < 16; i++) {
        const a = (Math.PI * 2 * i) / 16 + (i % 3) * 0.12;
        const dist = 42 + (i % 4) * 14;
        spawnSpark(cx, cy, Math.cos(a) * dist, Math.sin(a) * dist, 8, cols[i % 4], 700 + (i % 3) * 80);
      }
    }

    let step = 0;
    for (let i = 5; i >= 0; i--) {
      const c = list[i];
      if (!c) break;
      if (c.isLit) {
        const el = boxEl.querySelector<HTMLElement>(`[data-day="${i}"] [data-ic="flame"]`);
        el?.animate(
          [
            { transform: 'translateX(-50%) scale(1)' },
            { transform: 'translateX(-50%) scale(1.4)' },
            { transform: 'translateX(-50%) scale(1)' },
          ],
          { duration: 440, delay: 160 + step * 95, easing: 'ease-out' },
        );
        step++;
      } else if (c.d.free) {
        step++;
      } else {
        break;
      }
    }
  });
</script>

<div class="whead">
  <h3>Últimos 7 días</h3>
  {#if hoveredSummary}
    <div class="fpill">
      <span class="ft">{hoveredSummary.title}</span> · {hoveredSummary.detail}
    </div>
  {:else}
    <div class="legend">
      <span><i class="sw sw-base"></i>Meta</span>
      <span><i class="sw sw-ex"></i>De más</span>
      {#if hasHoliday}
        <span><i class="sw sw-fest"></i>Festivo</span>
      {/if}
      {#if !hasHoliday || hasFreeOrDebt}
        <span><i class="sw sw-paid"></i>Recuperado</span>
        <span><i class="sw sw-owe"></i>{track.holiday ? 'Pausado' : 'Pendiente'}</span>
      {/if}
    </div>
  {/if}
</div>

<div class="cbox" bind:this={boxEl}>
  <svg class="fx-layer" bind:this={svgEl}></svg>
  <div class="cols">
    {#if holBand}
      <div class="hol-band" style="left:{holBand.left}px;width:{holBand.width}px" aria-hidden="true"></div>
    {/if}
    <div class="goal-line" style="bottom:{goalBottom.toFixed(1)}px">
      <span class="goal-pill"><i></i>Meta {fmtGoal(track.goal)}</span>
    </div>

    {#each candles as c (c.d.day)}
      <div
        class="col-wrap"
        data-day={c.i}
        role="group"
        aria-label={c.d.today ? 'Hoy' : freeDayName(c.d.day, true)}
        onmouseenter={() => (hoveredIdx = c.i)}
        onmouseleave={() => { if (hoveredIdx === c.i) hoveredIdx = null; }}
      >
        {#if c.d.free}
          <span
            class="dtag"
            class:ok={c.d.free.done}
            class:paused={!c.d.free.done && c.d.free.paused}
            class:bad={!c.d.free.done && !c.d.free.paused && c.d.free.left <= 1}
            class:warn={!c.d.free.done && !c.d.free.paused && c.d.free.left > 1}
            style="--dl:{c.tagDelay}ms"
          >
            {#if c.d.free.done}
              <IconoRacha name="check" size={12} />Cubierto
            {:else if c.d.free.paused}
              <IconoRacha name="snow" size={12} strokeWidth={2.3} />Pausado
            {:else}
              {cap(freeLeft(c.d.free))}
            {/if}
          </span>
        {:else if c.gaveMin > 0 && !c.isWaitToday}
          <span class="dtag warn" style="--dl:{c.finishMs + 60}ms">
            +{fmtMin(Math.round(c.gaveMin), true)}
          </span>
        {:else if c.d.holiday && c.isLit}
          <span class="dtag lit-hol" style="--dl:{c.finishMs + 60}ms">
            <IconoRacha name="star" size={11} fill="currentColor" strokeWidth={1.8} />+1 Navidad
          </span>
        {:else if c.isPausedHol}
          <span class="dtag fest" style="--dl:{c.finishMs + 60}ms">
            {#if c.d.today}<IconoRacha name="snow" size={11} strokeWidth={2.3} />Tregua{:else}En pausa{/if}
          </span>
        {:else if c.d.broken}
          <span class="dtag bad" style="--dl:{c.finishMs + 60}ms">
            <IconoRacha name="warn" size={12} stroke="var(--on)" />Rota
          </span>
        {/if}

        <div
          class="tube"
          class:is-today={c.d.today}
          class:is-lit={c.isLit}
          class:is-hol={c.d.holiday}
          class:is-fest={c.isPausedHol}
          class:is-free={c.hasFree}
          class:is-urgent={c.isUrgent}
          class:is-broken={c.d.broken}
          data-lit={c.d.today ? '' : undefined}
        >
          {#if c.isPausedHol}
            <svg class="tube-snow" viewBox="0 0 68 13" preserveAspectRatio="none" aria-hidden="true">
              <path d="M 2,8 C 10,1 22,0 34,3 C 46,6 56,1 66,8 C 60,11 52,8 44,10 C 35,12 26,8 17,10 C 10,11 5,10 2,8 Z" fill="var(--snow-top)" />
            </svg>
          {/if}
          <div class="tube-well">
            <div class="bar-stack">
              {#each c.layers as l (l.kind)}
                {#if l.kind === 'free'}
                  <div
                    class="seg seg-free"
                    class:top-cap={l.topCap}
                    style="height:{l.h.toFixed(2)}px;--dl:{l.dl}ms;--dur:{l.dur}ms"
                  >
                    {#if c.paidH > 0.5}
                      <div
                        class="paid-fill"
                        data-paid-for={c.i}
                        data-total-paid={c.paidMin}
                        style="height:{c.paidH.toFixed(2)}px;clip-path:{c.initPaidClip}"
                      >
                        <span class="meniscus-flash"></span>
                      </div>
                    {/if}
                  </div>
                {:else}
                  <div
                    class="seg seg-{l.kind}"
                    class:top-cap={l.topCap}
                    data-gave={l.kind === 'gave' ? '1' : undefined}
                    style="height:{l.h.toFixed(2)}px;--dl:{l.dl}ms;--dur:{l.dur}ms"
                  ></div>
                {/if}
              {/each}
            </div>
          </div>

          {#if c.isLit}
            <span
              class="top-ic pop-in"
              data-ic="flame"
              style="bottom:{c.flameBot.toFixed(1)}px;--ig:{c.d.today && igniteTick > 0 ? 150 : c.finishMs}ms;--fd:{(1.4 + (c.i % 3) * 0.22).toFixed(2)}s;--fdl:{((c.i % 4) * 0.2).toFixed(2)}s"
            >
              <IconoRacha name="flame" size={26} crystal />
            </span>
            {#if !calm}
              <span class="emb" style="left:31px;bottom:{c.flameBot + 18}px;--ex:-9px;--ed:2.0s;--edl:0.15s"></span>
              <span class="emb tip" style="left:42px;bottom:{c.flameBot + 20}px;--ex:8px;--ed:2.3s;--edl:0.85s"></span>
            {/if}
          {:else if c.hasFree}
            <span class="top-ic pop-in" data-ic="moon" style="bottom:{c.moonBot.toFixed(1)}px;--ig:{c.finishMs}ms">
              <span class="moon-bob" data-moon-inner style="--fdl:{(c.i * 0.3).toFixed(1)}s">
                <IconoRacha
                  name="moon"
                  size={23}
                  stroke={c.isUrgent ? 'var(--bad)' : 'var(--am)'}
                  fill={c.isUrgent ? 'color-mix(in srgb, var(--bad) 26%, transparent)' : 'color-mix(in srgb, var(--am) 30%, transparent)'}
                />
              </span>
            </span>
          {:else if c.isPausedHol}
            <span class="top-ic pop-in" style="bottom:{c.waitBot.toFixed(1)}px;--ig:{c.finishMs}ms">
              <span class="moon-bob flake-glow" style="--fdl:{(c.i * 0.35).toFixed(1)}s">
                <IconoRacha name="snow" size={22} strokeWidth={2.1} />
              </span>
            </span>
          {:else if c.d.today}
            <span class="top-ic wait pop-in" style="bottom:{c.waitBot.toFixed(1)}px;--ig:460ms">
              <IconoRacha name="flame" size={26} stroke="var(--v1)" fill="none" />
            </span>
          {/if}
        </div>

        <div class="dlab" class:is-today={c.d.today} class:is-fest={c.isPausedHol}>
          {c.d.today ? 'Hoy' : freeDayName(c.d.day, false)}
          <small>{c.d.min > 0 ? fmtMin(Math.round(c.d.min), true) : c.d.holiday ? 'Festivo' : fmtMin(0, true)}</small>
        </div>
      </div>
    {/each}
  </div>
</div>

<style>
  .whead {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    height: 30px;
    flex: none;
  }
  .whead h3 {
    margin: 0;
    font-size: var(--t-xl);
    font-weight: 800;
    line-height: 1.2;
    color: var(--ink);
  }
  .legend {
    display: flex;
    align-items: center;
    gap: 14px;
    font-size: var(--t-s);
    font-weight: 700;
    color: var(--ink-2);
  }
  .legend span {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    white-space: nowrap;
  }
  .sw {
    width: 12px;
    height: 12px;
    border-radius: 4px;
    display: block;
  }
  .sw-base {
    background: linear-gradient(135deg, var(--v2), var(--v1));
  }
  .sw-ex {
    background: linear-gradient(135deg, color-mix(in srgb, var(--v1) 64%, white), color-mix(in srgb, var(--v1) 44%, white));
  }
  .sw-paid {
    background: linear-gradient(135deg, var(--gold-lo), var(--gold-hi));
  }
  .sw-owe {
    background: var(--hatch);
    box-shadow: inset 0 0 0 1.5px color-mix(in srgb, var(--am) 78%, transparent);
  }
  .sw-fest {
    background: var(--ice-frost), var(--ice-tube);
    box-shadow: inset 0 0 0 1.5px color-mix(in srgb, var(--ice) 72%, transparent);
  }
  .hol-band {
    position: absolute;
    bottom: 0;
    height: 266px;
    border-radius: 26px;
    pointer-events: none;
    z-index: 0;
    background: linear-gradient(180deg, color-mix(in srgb, var(--ice) 10%, transparent), color-mix(in srgb, var(--ice) 4%, transparent));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--ice) 24%, transparent);
  }
  .fpill {
    height: 30px;
    padding: 0 13px;
    border-radius: var(--r-pill);
    display: inline-flex;
    align-items: center;
    gap: 6px;
    background: var(--glass-in);
    box-shadow: inset 0 0 0 1px var(--line-2);
    font-size: var(--t-s);
    font-weight: 700;
    color: var(--ink);
    white-space: nowrap;
  }
  .fpill .ft {
    color: var(--fi);
    font-weight: 800;
  }

  .cbox {
    position: relative;
    flex: 1;
    padding-top: 34px;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
  }
  .cols {
    position: relative;
    padding-right: 120px;
    display: flex;
    justify-content: space-between;
    align-items: flex-end;
  }

  .goal-line {
    position: absolute;
    left: 0;
    right: 0;
    height: 0;
    border-top: 2px dashed color-mix(in srgb, var(--ink-2) 45%, transparent);
    pointer-events: none;
    z-index: 3;
  }
  .goal-pill {
    position: absolute;
    right: 0;
    transform: translateY(-50%);
    height: 24px;
    padding: 0 10px;
    border-radius: var(--r-pill);
    display: inline-flex;
    align-items: center;
    gap: 5px;
    background: var(--face-hi);
    box-shadow: inset 0 0 0 1.5px var(--line-2);
    font-size: var(--t-s);
    font-weight: 800;
    color: var(--ink-2);
    white-space: nowrap;
  }
  .goal-pill i {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--v1);
  }

  .col-wrap {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    cursor: pointer;
    transition: transform var(--d-2) var(--e-bounce);
  }
  .col-wrap:hover {
    transform: scale(1.05) translateY(-3px);
    z-index: 9;
  }
  .col-wrap:hover .tube {
    box-shadow: inset 0 0 0 2px var(--v1), 0 14px 26px -12px color-mix(in srgb, var(--v1) 60%, transparent);
  }

  .tube {
    position: relative;
    width: 76px;
    height: 212px;
    border-radius: 22px;
    background: color-mix(in srgb, var(--ink-3) 9%, var(--tint-base));
    box-shadow: inset 0 0 0 1px var(--line-2), inset 0 10px 18px -12px rgba(20, 30, 50, 0.16);
    overflow: visible;
    transition: box-shadow var(--d-2) var(--e-soft);
  }
  :global(#stage[data-theme='dark']) .tube {
    background: rgba(14, 17, 24, 0.56);
    box-shadow: inset 0 0 0 1px var(--line-2), inset 0 10px 18px -10px rgba(0, 0, 0, 0.55);
  }
  .tube.is-today {
    box-shadow: inset 0 0 0 2.5px var(--v1), 0 0 18px -4px color-mix(in srgb, var(--v1) 42%, transparent);
  }
  .tube.is-today::before {
    content: '';
    position: absolute;
    inset: -5px;
    border-radius: 27px;
    border: 2.5px solid var(--v1);
    pointer-events: none;
    will-change: transform, opacity;
    animation: todayPulse 2.4s ease-in-out infinite;
  }
  .tube.is-today.is-fest {
    box-shadow: inset 0 0 0 2.5px var(--ice), 0 0 18px -4px color-mix(in srgb, var(--ice) 52%, transparent);
  }
  .tube.is-today.is-fest::before {
    border-color: var(--ice);
  }
  .tube.is-fest {
    background: color-mix(in srgb, var(--ice) 9%, var(--tint-base));
    box-shadow: inset 0 0 0 1.8px color-mix(in srgb, var(--ice) 58%, transparent), inset 0 -22px 26px -18px color-mix(in srgb, var(--ice) 32%, transparent);
  }
  :global(#stage[data-theme='dark']) .tube.is-fest {
    background: rgba(14, 28, 42, 0.56);
  }
  .tube.is-lit.is-hol {
    box-shadow: inset 0 0 0 1.5px color-mix(in srgb, var(--v1) 52%, var(--ice)), inset 0 -36px 34px -26px color-mix(in srgb, var(--v1) 42%, transparent);
  }
  .tube-snow {
    position: absolute;
    top: -5px;
    left: 4px;
    right: 4px;
    height: 13px;
    z-index: 5;
    pointer-events: none;
    filter: drop-shadow(0 2px 2px var(--snow-sh));
  }
  .seg-fest {
    background: var(--ice-frost), var(--ice-tube);
    box-shadow: inset 0 2px 0 color-mix(in srgb, var(--ice-hi) 85%, white);
  }
  .flake-glow {
    filter: drop-shadow(0 0 6px color-mix(in srgb, var(--ice) 68%, transparent));
    color: var(--ice-ink);
  }
  :global(#stage[data-theme='dark']) .flake-glow {
    color: var(--ice-hi);
  }
  .dtag.fest {
    background: var(--ice-soft);
    color: var(--ice-ink);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--ice) 55%, transparent);
  }
  .dtag.lit-hol {
    background: color-mix(in srgb, var(--v1) 16%, var(--tint-base));
    color: var(--fi);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--v1) 52%, transparent);
  }
  .dtag.paused {
    background: linear-gradient(90deg, var(--am-soft), var(--ice-soft));
    color: var(--ice-ink);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--ice) 58%, transparent);
  }
  .dlab.is-today.is-fest,
  .dlab.is-today.is-fest small {
    color: var(--ice-ink);
  }
  .tube.is-free {
    box-shadow: inset 0 0 0 2px color-mix(in srgb, var(--am) 76%, transparent);
  }
  .tube.is-urgent,
  .tube.is-broken {
    box-shadow: inset 0 0 0 2px var(--bad), 0 0 16px -4px color-mix(in srgb, var(--bad) 50%, transparent);
  }
  .tube.is-lit {
    box-shadow: inset 0 0 0 1px var(--line-2), inset 0 -36px 34px -26px color-mix(in srgb, var(--v1) 36%, transparent);
  }
  .tube.is-lit.is-today {
    box-shadow:
      inset 0 0 0 2.5px var(--v1),
      inset 0 -36px 34px -26px color-mix(in srgb, var(--v1) 42%, transparent),
      0 0 18px -4px color-mix(in srgb, var(--v1) 46%, transparent);
  }
  .tube::after {
    content: '';
    position: absolute;
    left: 7px;
    top: 8px;
    bottom: 8px;
    width: 8px;
    border-radius: 99px;
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.55), rgba(255, 255, 255, 0.04));
    pointer-events: none;
    z-index: 4;
  }
  :global(#stage[data-theme='dark']) .tube::after {
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.2), transparent);
  }

  /* Cápsula interior soldada: elimina cualquier rendija o salto de radio entre capas */
  .tube-well {
    position: absolute;
    inset: 5px;
    border-radius: 17px;
    overflow: hidden;
    z-index: 2;
  }
  .bar-stack {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    display: flex;
    flex-direction: column-reverse;
  }
  .seg {
    width: 100%;
    flex: none;
    position: relative;
    overflow: hidden;
    animation: pourUp var(--dur, 440ms) var(--e-pour) var(--dl, 0ms) both;
    transition: height 520ms var(--e-pour);
  }
  .seg.top-cap {
    border-radius: 11px 11px 0 0;
  }
  .seg.top-cap::after {
    content: '';
    position: absolute;
    left: 0;
    right: 0;
    top: 0;
    height: 5px;
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.62), transparent);
    pointer-events: none;
    z-index: 3;
  }
  /* Una sola barra: los tramos se suceden sin costuras ni bordes; solo cambia el tono.
     Base = color vivo de la categoría; «de más» = el mismo tono aclarado; recuperado = oro. */
  .seg-base {
    background: linear-gradient(0deg, var(--v2) 0%, var(--v1) 80%);
  }
  .seg-extra {
    background: linear-gradient(0deg, color-mix(in srgb, var(--v1) 64%, white), color-mix(in srgb, var(--v1) 44%, white));
  }
  :global(#stage[data-theme='dark']) .seg-extra {
    background: linear-gradient(0deg, color-mix(in srgb, var(--v1) 62%, var(--tint-base)), color-mix(in srgb, var(--v1) 44%, var(--tint-base)));
  }
  .seg-gave {
    background: linear-gradient(0deg, var(--gold-lo), var(--gold-mid));
  }
  .seg-free {
    background: var(--hatch), color-mix(in srgb, var(--am) 10%, var(--tint-base));
    box-shadow: inset 0 2px 0 color-mix(in srgb, var(--am) 70%, transparent);
  }
  .is-urgent .seg-free {
    background:
      repeating-linear-gradient(-45deg, color-mix(in srgb, var(--bad) 42%, transparent) 0 4px, transparent 4px 8px),
      var(--bad-soft);
    box-shadow: inset 0 2px 0 color-mix(in srgb, var(--bad) 72%, transparent);
  }
  .paid-fill {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    background: linear-gradient(0deg, var(--gold-lo), var(--gold-mid));
    transition: clip-path 500ms var(--e-pour), filter 260ms;
  }
  .paid-fill.hit {
    filter: brightness(1.36);
  }
  .meniscus-flash {
    position: absolute;
    left: 0;
    right: 0;
    height: 6px;
    background: linear-gradient(90deg, transparent, #ffffff 50%, transparent);
    opacity: 0;
    pointer-events: none;
    z-index: 5;
  }

  .top-ic {
    position: absolute;
    left: 50%;
    z-index: 6;
    transform: translateX(-50%);
    pointer-events: none;
    transition: bottom 520ms var(--e-pour);
  }
  .top-ic.pop-in {
    animation: iconPop 440ms var(--e-bounce) var(--ig, 460ms) both;
  }
  .top-ic.wait :global(svg) {
    opacity: 0.5;
    stroke-dasharray: 3 3;
    will-change: transform, opacity;
    animation: waitBreath 2.4s ease-in-out infinite;
  }
  .moon-bob {
    display: block;
    transform-origin: 50% 50%;
    will-change: transform;
    animation: moonBob 3s ease-in-out var(--fdl, 0s) infinite;
    filter: drop-shadow(0 0 4px color-mix(in srgb, var(--am) 45%, transparent));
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
    will-change: transform, opacity;
    animation: embr var(--ed) ease-out var(--edl) infinite;
  }
  .emb.tip {
    background: var(--fl-tip);
    box-shadow: 0 0 6px var(--fl-tip);
  }

  .dtag {
    position: absolute;
    top: -38px;
    left: 50%;
    transform: translateX(-50%);
    height: 22px;
    padding: 0 8px;
    border-radius: var(--r-pill);
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: var(--t-xs);
    font-weight: 800;
    white-space: nowrap;
    z-index: 7;
    animation: tagPop 360ms var(--e-bounce) var(--dl, 520ms) both;
  }
  .dtag.warn {
    background: var(--am-soft);
    color: var(--amk);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--am) 60%, transparent);
  }
  .dtag.ok {
    background: var(--ok-soft);
    color: var(--ok-f);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--ok) 55%, transparent);
  }
  :global(#stage[data-theme='dark']) .dtag.ok {
    color: var(--ok);
  }
  .dtag.bad {
    background: var(--bad-f);
    color: var(--on);
  }

  .dlab {
    height: 38px;
    margin-top: 8px;
    text-align: center;
    font-size: var(--t-m);
    font-weight: 800;
    line-height: 1.15;
    color: var(--ink);
    white-space: nowrap;
  }
  .dlab small {
    display: block;
    margin-top: 2px;
    font-size: var(--t-s);
    font-weight: 700;
    line-height: 1.1;
    color: var(--ink-2);
    font-variant-numeric: tabular-nums;
  }
  .dlab.is-today,
  .dlab.is-today small {
    color: var(--fi);
  }

  .fx-layer {
    position: absolute;
    inset: 0;
    pointer-events: none;
    z-index: 12;
    overflow: visible;
  }
  :global(.fx-layer .hover-arc) {
    fill: none;
    stroke: var(--gold-mid);
    stroke-width: 2.2;
    stroke-linecap: round;
    opacity: 0;
    transition: opacity 220ms var(--e-soft);
    filter: drop-shadow(0 0 5px color-mix(in srgb, var(--am) 55%, transparent));
  }
  :global(.fx-layer .hover-arc.show) {
    opacity: 0.78;
  }
  :global(.cbox .fx-part) {
    position: absolute;
    pointer-events: none;
    z-index: 16;
  }
  :global(.cbox .shock) {
    width: 36px;
    height: 36px;
    margin: -18px 0 0 -18px;
    border-radius: 50%;
    border: 3px solid var(--v1);
  }

  @keyframes pourUp {
    from { clip-path: inset(100% 0 0 0); }
    to { clip-path: inset(0 0 0 0); }
  }
  @keyframes iconPop {
    0% { opacity: 0; transform: translateX(-50%) scale(0.2) translateY(8px); }
    100% { opacity: 1; transform: translateX(-50%) scale(1) translateY(0); }
  }
  @keyframes tagPop {
    from { opacity: 0; transform: translateX(-50%) scale(0.75); }
    to { opacity: 1; transform: translateX(-50%) scale(1); }
  }
  @keyframes moonBob {
    0%, 100% { transform: translateY(0); }
    50% { transform: translateY(-3.5px); }
  }
  @keyframes waitBreath {
    0%, 100% { opacity: 0.35; transform: scale(0.94); }
    50% { opacity: 0.7; transform: scale(1.06); }
  }
  @keyframes embr {
    0% { opacity: 0; transform: translate(0, 0) scale(0.9); }
    22% { opacity: 0.9; }
    100% { opacity: 0; transform: translate(var(--ex), -52px) scale(0.2); }
  }
  @keyframes todayPulse {
    0% { transform: scale(0.92, 0.96); opacity: 0.5; }
    50%, 100% { transform: scale(1.06, 1.03); opacity: 0; }
  }
  @media (prefers-reduced-motion: reduce) {
    .seg,
    .paid-fill,
    .top-ic,
    .dtag,
    .tube.is-today::before,
    .moon-bob,
    .top-ic.wait :global(svg),
    .emb {
      animation: none !important;
      transition: none !important;
    }
  }
</style>