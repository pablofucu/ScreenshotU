<script lang="ts">
  /** Mando dibujado con los botones de un atajo encendidos (ids de `visor_core::capture::PAD_BUTTONS`). */
  let { buttons, rumble = false }: { buttons: string[]; rumble?: boolean } = $props();
  const on = $derived(new Set(buttons));
  const face: Array<[string, number, number, string]> = [['y', 284, 74, 'Y'], ['b', 306, 96, 'B'], ['x', 262, 96, 'X'], ['a', 284, 118, 'A']];
  const dpad: Array<[string, string]> = [['up', 'M139 120h12v14h-12z'], ['down', 'M139 146h12v14h-12z'], ['left', 'M125 134h14v12h-14z'], ['right', 'M151 134h14v12h-14z']];
</script>

<svg class="pad" class:rumble viewBox="-8 0 376 226" aria-hidden="true">
  <!-- Gatillos y botones superiores -->
  <rect class="k" class:on={on.has('lt')} x="56" y="6" width="66" height="18" rx="8" /><text class:on={on.has('lt')} x="89" y="19">LT</text>
  <rect class="k" class:on={on.has('rt')} x="238" y="6" width="66" height="18" rx="8" /><text class:on={on.has('rt')} x="271" y="19">RT</text>
  <rect class="k" class:on={on.has('lb')} x="44" y="30" width="88" height="20" rx="10" /><text class:on={on.has('lb')} x="88" y="44">LB</text>
  <rect class="k" class:on={on.has('rb')} x="228" y="30" width="88" height="20" rx="10" /><text class:on={on.has('rb')} x="272" y="44">RB</text>
  <!-- Cuerpo -->
  <path class="body" d="M92 52h176c46 0 70 27 79 72l12 56c6 31-27 47-50 25l-32-30H83l-32 30c-23 22-56 6-50-25l12-56c9-45 33-72 79-72z" />
  <!-- Palancas -->
  <circle class="cap" cx="100" cy="96" r="13" /><circle class="k" class:on={on.has('l3')} cx="100" cy="96" r="22" /><text class:on={on.has('l3')} x="100" y="100">L3</text>
  <circle class="cap" cx="230" cy="142" r="12" /><circle class="k" class:on={on.has('r3')} cx="230" cy="142" r="20" /><text class:on={on.has('r3')} x="230" y="146">R3</text>
  <!-- Cruceta -->
  <path class="cap" d="M139 120h12v14h14v12h-14v14h-12v-14h-14v-12h14z" />
  {#each dpad as [id, d] (id)}<path class="k dp" class:on={on.has(id)} d={d} />{/each}
  <!-- Centro: View, Xbox, Menú -->
  <circle class="k" class:on={on.has('back')} cx="156" cy="92" r="9" />
  <circle class="k" class:on={on.has('start')} cx="204" cy="92" r="9" />
  <circle class="k" class:on={on.has('guide')} cx="180" cy="68" r="12" />
  <text class="lbl" class:on={on.has('back')} x="156" y="117">View</text>
  <text class="lbl" class:on={on.has('start')} x="204" y="117">Menú</text>
  <text class="lbl" class:on={on.has('guide')} x="180" y="44">Xbox</text>
  <!-- A B X Y -->
  {#each face as [id, cx, cy, t] (id)}
    <circle class="k f-{id}" class:on={on.has(id)} {cx} {cy} r="11" /><text class:on={on.has(id)} x={cx} y={cy + 4}>{t}</text>
  {/each}
  {#if rumble}
    <path class="rwave" d="M18 110c-10 18-10 38 0 56M8 102c-14 22-14 48 0 72M342 110c10 18 10 38 0 56M352 102c14 22 14 48 0 72" />
  {/if}
</svg>

<style>
  .pad { width: 100%; height: 100%; overflow: visible; }
  .pad.rumble { animation: shake .22s linear infinite; }
  .rwave { fill: none; stroke: var(--v1); stroke-width: 4; stroke-linecap: round; animation: rpulse .8s var(--e-soft) infinite alternate; }
  .body { fill: var(--panel); stroke: var(--line-2); stroke-width: 2.5; }
  .cap { fill: var(--line); }
  .k { fill: var(--glass-in); stroke: var(--line-2); stroke-width: 2; transition: fill var(--d-2) var(--e-soft); }
  .k.dp { stroke: none; fill: transparent; }
  .f-a { fill: color-mix(in srgb, var(--ok) 28%, var(--tint-base)); }
  .f-b { fill: color-mix(in srgb, var(--bad) 28%, var(--tint-base)); }
  .f-x { fill: color-mix(in srgb, var(--arc-azul) 28%, var(--tint-base)); }
  .f-y { fill: color-mix(in srgb, var(--warn) 32%, var(--tint-base)); }
  .k.on { fill: var(--f1); stroke: var(--f2); stroke-width: 3; filter: drop-shadow(0 0 6px color-mix(in srgb, var(--v1) 70%, transparent)); will-change: opacity; animation: glow 1.6s var(--e-soft) infinite; }
  text { font: 800 11px var(--round); fill: var(--ink-2); text-anchor: middle; pointer-events: none; }
  text.on { fill: var(--on); }
  text.lbl { fill: var(--ink-3); font-size: 11px; }
  text.lbl.on { fill: var(--f1); font-size: 13px; }
  :global(#stage[data-theme="dark"]) text.lbl.on { fill: var(--g1); }
  @keyframes glow { 50% { opacity: .68; } }
  @keyframes shake { 0%, 100% { transform: translateX(0); } 25% { transform: translateX(-2.5px); } 75% { transform: translateX(2.5px); } }
  @keyframes rpulse { from { opacity: .45; } to { opacity: 1; } }
  @media (prefers-reduced-motion: reduce) { .pad.rumble, .rwave { animation: none; } }
</style>
