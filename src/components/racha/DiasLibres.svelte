<script lang="ts">
  // Mitad izquierda del panel inferior: las dos fichas de días libres cada 7 días,
  // en dos tarjetas claras sin cortes de texto y con mínimo de 13 px.
  import { FREE_MAX, FREE_WINDOW, type GoalTrack } from '../../lib/readgoals';
  import { freeClose, freeDayName } from '../../lib/readfmt';
  import IconoRacha from './IconoRacha.svelte';

  let { track, today }: { track: GoalTrack; today: number } = $props();

  // Solo cuentan las fichas gastadas cuya ventana aún no ha vuelto (en Navidad el plazo queda congelado).
  const used = $derived(track.free.filter((f) => !f.bonus && f.day < today && f.deadline > today));
  const slots = $derived([used[0] ?? null, used[1] ?? null]);
</script>

<div class="bleft">
  <div class="ch">
    <b>Días libres</b>
    <span>
      {#if track.holiday}
        <span class="ice-pill"><IconoRacha name="snow" size={11} strokeWidth={2.3} />Protegidos</span>
      {/if}
      {FREE_MAX} cada {FREE_WINDOW} días
    </span>
  </div>
  <div class="cgrid">
    {#each slots as f, k (k)}
      {#if f}
        <div class="mc glass-in" title="Plazo hasta el {freeClose(f, true)}">
          <div class="coin used" class:paused={f.paused}>
            <IconoRacha name="moon" size={18} />
          </div>
          <div class="txt">
            <strong>Usado {freeDayName(f.day, false)}</strong>
            {#if f.paused}
              <small class="ice-txt">Plazo pausado</small>
            {:else}
              <small>Vuelve {freeDayName(f.deadline, false)}</small>
            {/if}
          </div>
        </div>
      {:else}
        <div class="mc glass-in">
          <div class="coin" class:fest={track.holiday} style="--dl:{k * 0.4}s">
            <IconoRacha
              name="moon"
              size={18}
              stroke="var(--amk)"
              fill="color-mix(in srgb, var(--am) 32%, transparent)"
            />
          </div>
          <div class="txt">
            <strong>Disponible</strong>
            <small>{track.holiday ? 'Protegido en Navidad' : 'Cubre 1 fallo'}</small>
          </div>
        </div>
      {/if}
    {/each}
  </div>
</div>

<style>
  .bleft {
    display: flex;
    flex-direction: column;
    gap: 9px;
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
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }
  .ice-pill {
    padding: 2px 8px;
    border-radius: var(--r-pill);
    font-size: 11px;
    font-weight: 800;
    background: var(--ice-soft);
    color: var(--ice-ink);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--ice) 45%, transparent);
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .ice-txt {
    color: var(--ice-ink) !important;
  }
  .cgrid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
  }
  .mc {
    padding: 10px 12px;
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }
  .txt {
    min-width: 0;
  }
  .mc strong {
    display: block;
    font-size: var(--t-s);
    font-weight: 800;
    line-height: 1.2;
    color: var(--ink);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .mc small {
    display: block;
    margin-top: 2px;
    font-size: var(--t-s);
    font-weight: 500;
    line-height: 1.2;
    color: var(--ink-2);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .coin {
    flex: none;
    width: 34px;
    height: 34px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    color: var(--amk);
    background: radial-gradient(
      circle at 32% 28%,
      color-mix(in srgb, var(--gold-hi) 52%, var(--tint-base)),
      var(--am-soft)
    );
    box-shadow: inset 0 0 0 2px var(--am), 0 6px 14px -8px color-mix(in srgb, var(--am) 80%, transparent);
    animation: bob 3s ease-in-out var(--dl, 0s) infinite;
  }
  .coin.fest {
    box-shadow: inset 0 0 0 2px var(--am), 0 0 0 3px color-mix(in srgb, var(--ice) 26%, transparent), 0 6px 14px -8px color-mix(in srgb, var(--am) 80%, transparent);
  }
  .coin.used {
    background: transparent;
    color: var(--ink-3);
    box-shadow: none;
    border: 2px dashed color-mix(in srgb, var(--ink-3) 55%, transparent);
    box-sizing: border-box;
    animation: none;
  }
  .coin.used.paused {
    border-color: color-mix(in srgb, var(--ice) 58%, var(--ink-3));
  }

  @keyframes bob {
    0%, 100% { transform: translateY(0); }
    50% { transform: translateY(-3.5px); }
  }
  @media (prefers-reduced-motion: reduce) {
    .coin {
      animation: none !important;
    }
  }
</style>