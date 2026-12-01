<script lang="ts">
  // Mitad derecha del panel inferior: deuda pendiente de días libres abiertos o estado al día.
  import { groupOf, type GoalTrack } from '../../lib/readgoals';
  import { fmtMin, freeDayName, freeLeft } from '../../lib/readfmt';
  import IconoRacha from './IconoRacha.svelte';

  let { track }: { track: GoalTrack } = $props();

  const isPlay = $derived(groupOf(track.key) === 'play');
  const totPaid = $derived(track.open.reduce((a, q) => a + q.paid, 0));
  const totNeed = $derived(track.open.reduce((a, q) => a + q.need, 0));
  const pct = $derived(totNeed > 0 ? Math.min(100, Math.max(0, (totPaid / totNeed) * 100)).toFixed(1) : '0');
  const urgent = $derived(track.open.length > 0 && track.open[0].left <= 2);
</script>

<div class="bright">
  {#if track.open.length > 0}
    <div class="ch">
      <b>Por recuperar</b>
      <span>{track.open.length > 1 ? `${track.open.length} días libres` : `Del ${freeDayName(track.open[0].day, true)}`}</span>
    </div>
    <div class="otop">
      <span class="big" class:bad={urgent}>{fmtMin(track.owe, true)}</span>
      <span class="ratio">Llevas <b>{fmtMin(totPaid, true)}</b> de {fmtMin(totNeed, true)}</span>
    </div>
    <div class="obar" class:urgent>
      <i style="width:{pct}%"></i>
    </div>
    <div class="foot">
      Plazo:
      {#each track.open as q, idx (q.day)}
        {idx > 0 ? ' · ' : ''}<b>{freeDayName(q.deadline, false)}</b> ({freeLeft(q)})
      {/each}
    </div>
  {:else}
    <div class="ch">
      <b>Por recuperar</b>
      <span>Al día</span>
    </div>
    <div class="okrow">
      <span class="okc">
        <IconoRacha name="check" size={20} stroke="var(--on)" />
      </span>
      <div>
        <strong>Nada pendiente</strong>
        <small>Lo que {isPlay ? 'juegues' : 'leas'} de más solo sirve para cubrir días libres.</small>
      </div>
    </div>
  {/if}
</div>

<style>
  .bright {
    display: flex;
    flex-direction: column;
    gap: 7px;
    min-width: 0;
  }
  .ch {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: 8px;
  }
  .ch b {
    font-size: var(--t-l);
    font-weight: 800;
    line-height: 1.2;
    color: var(--ink);
  }
  .ch span {
    font-size: var(--t-s);
    font-weight: 700;
    line-height: 1.2;
    color: var(--ink-2);
    white-space: nowrap;
  }
  .otop {
    display: flex;
    align-items: baseline;
    gap: 10px;
    line-height: 1;
  }
  .big {
    font-size: 30px;
    font-weight: 800;
    color: var(--amk);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .big.bad {
    color: var(--badk);
  }
  .ratio {
    font-size: var(--t-s);
    font-weight: 500;
    color: var(--ink-2);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .ratio b {
    font-weight: 800;
    color: var(--ink);
  }
  .obar {
    position: relative;
    height: 12px;
    border-radius: var(--r-pill);
    background: var(--hatch), color-mix(in srgb, var(--am) 10%, var(--tint-base));
    box-shadow: inset 0 0 0 1.5px color-mix(in srgb, var(--am) 72%, transparent);
    overflow: hidden;
  }
  .obar.urgent {
    background:
      repeating-linear-gradient(-45deg, color-mix(in srgb, var(--bad) 42%, transparent) 0 4px, transparent 4px 8px),
      var(--bad-soft);
    box-shadow: inset 0 0 0 1.5px var(--bad);
  }
  .obar i {
    position: absolute;
    left: 0;
    top: 0;
    bottom: 0;
    border-radius: var(--r-pill);
    background: linear-gradient(90deg, var(--gold-lo), var(--gold-mid), var(--gold-hi));
    transform-origin: 0 50%;
    animation: barin 720ms var(--e-pour) 280ms both;
  }
  .foot {
    font-size: var(--t-s);
    font-weight: 500;
    line-height: 1.25;
    color: var(--ink-2);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .foot b {
    font-weight: 800;
    color: var(--ink);
  }
  .okrow {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-top: 2px;
  }
  .okc {
    width: 40px;
    height: 40px;
    border-radius: 50%;
    flex: none;
    display: grid;
    place-items: center;
    background: linear-gradient(135deg, var(--ok), var(--ok-f));
    color: var(--on);
  }
  .okrow strong {
    display: block;
    font-size: var(--t-l);
    font-weight: 800;
    line-height: 1.2;
    color: var(--ink);
  }
  .okrow small {
    display: block;
    margin-top: 2px;
    font-size: var(--t-s);
    font-weight: 500;
    line-height: 1.25;
    color: var(--ink-2);
  }

  @keyframes barin {
    from { transform: scaleX(0); }
  }
  @media (prefers-reduced-motion: reduce) {
    .obar i {
      animation: none !important;
    }
  }
</style>