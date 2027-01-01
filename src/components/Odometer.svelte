<script lang="ts">
  // Contador con dígitos rodantes (inspirado en React Bits Counter), adaptado a Svelte 5 y tokens.
  // En movimiento reducido o cuando no hay dígitos, muestra el valor al instante sin transición.
  import { onMount } from 'svelte';

  let {
    value,
    pad = 0,
    delay = 55,
    gradient = '',
  }: {
    value: number | string;
    pad?: number;
    delay?: number;
    gradient?: string;
  } = $props();

  const text = $derived.by(() => {
    const s = String(value);
    return pad > 0 && /^\d+$/.test(s) ? s.padStart(pad, '0') : s;
  });

  const chars = $derived([...text]);
  const DIGITS = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];

  let mounted = $state(false);
  const reduced = () =>
    typeof window !== 'undefined' && window.matchMedia('(prefers-reduced-motion: reduce)').matches;

  onMount(() => {
    if (reduced()) {
      mounted = true;
      return;
    }
    let f1 = 0;
    let f2 = 0;
    f1 = requestAnimationFrame(() => {
      f2 = requestAnimationFrame(() => {
        mounted = true;
      });
    });
    return () => {
      cancelAnimationFrame(f1);
      cancelAnimationFrame(f2);
    };
  });
</script>

<span class="rb-odo" aria-label={text}>
  {#each chars as ch, i (i)}
    {#if ch >= '0' && ch <= '9'}
      {@const d = Number(ch)}
      <span class="rb-odo-col" aria-hidden="true">
        <span
          class="rb-odo-strip"
          style="transform:translateY({mounted ? -d * 1.05 : 0}em);transition-delay:{i * delay}ms"
        >
          {#each DIGITS as n}
            <span
              class:grad={!!gradient}
              style={gradient ? `background-image:${gradient}` : undefined}
            >{n}</span>
          {/each}
        </span>
      </span>
    {:else}
      <span
        class="rb-odo-sep"
        class:grad={!!gradient}
        style={gradient ? `background-image:${gradient}` : undefined}
        aria-hidden="true"
      >{ch}</span>
    {/if}
  {/each}
</span>

<style>
  .rb-odo {
    display: inline-flex;
    align-items: baseline;
    vertical-align: bottom;
    font-variant-numeric: tabular-nums;
  }
  .rb-odo-col {
    display: inline-block;
    height: 1.05em;
    overflow: hidden;
    position: relative;
  }
  .rb-odo-strip {
    display: flex;
    flex-direction: column;
    transition: transform 680ms var(--e-bounce);
    will-change: transform;
  }
  .rb-odo-strip > span,
  .rb-odo-sep {
    height: 1.05em;
    line-height: 1.05em;
    display: block;
    text-align: center;
  }
  .grad {
    background-clip: text;
    -webkit-background-clip: text;
    color: transparent;
    -webkit-text-fill-color: transparent;
  }
  @media (prefers-reduced-motion: reduce) {
    .rb-odo-strip {
      transition: none;
    }
  }
</style>
