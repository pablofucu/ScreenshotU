<script module lang="ts">
  let seq = 0;
</script>

<script lang="ts">
  // Iconos de trazo para la pantalla de racha (rejilla 24, extremos redondos, sin emojis).
  // Con crystal={true} la llama usa degradado armonizado de la categoría y corazón nacarado (sin amarillo).
  export type RachaIcon = 'flame' | 'moon' | 'check' | 'clock' | 'warn' | 'lock' | 'back' | 'star';

  let {
    name,
    size = 20,
    stroke = 'currentColor',
    fill = 'none',
    strokeWidth = 2.2,
    crystal = false,
    cls = '',
  }: {
    name: RachaIcon;
    size?: number;
    stroke?: string;
    fill?: string;
    strokeWidth?: number;
    crystal?: boolean;
    cls?: string;
  } = $props();

  const uid = `fl_${++seq}`;
</script>

{#if name === 'flame' && crystal}
  <svg
    class="ico flame-svg {cls}"
    width={size}
    height={Math.round(size * 1.16)}
    viewBox="0 0 24 24"
    aria-hidden="true"
  >
    <defs>
      <linearGradient id={uid} x1="0" y1="1" x2="0" y2="0">
        <stop offset="0%" stop-color="var(--v2, var(--c2))" />
        <stop offset="56%" stop-color="var(--v1, var(--c))" />
        <stop offset="100%" stop-color="var(--fl-tip, color-mix(in srgb, var(--c) 48%, white))" />
      </linearGradient>
      <linearGradient id="{uid}_c" x1="0" y1="1" x2="0" y2="0">
        <stop offset="0%" stop-color="var(--fl-tip, color-mix(in srgb, var(--c) 48%, white))" stop-opacity="0.65" />
        <stop offset="100%" stop-color="var(--fl-core, color-mix(in srgb, var(--c) 8%, white))" stop-opacity="0.96" />
      </linearGradient>
    </defs>
    <path
      class="fl-outer"
      d="M12 10.941c2.333 -3.308 .167 -7.823 -1 -8.941c0 3.395 -2.235 5.299 -3.667 6.706c-1.43 1.408 -2.333 3.621 -2.333 5.588c0 3.704 3.134 6.706 7 6.706s7 -3.002 7 -6.706c0 -1.712 -1.232 -4.403 -2.333 -5.588c-2.084 3.353 -3.257 3.353 -4.667 2.235"
      fill="url(#{uid})"
      fill-opacity="0.24"
      stroke="url(#{uid})"
      stroke-width={strokeWidth}
      stroke-linecap="round"
      stroke-linejoin="round"
    />
    <path
      class="fl-core"
      d="M12 13.9c0.9 -1.2 0.4 -2.8 -0.3 -3.6c-0.2 1.3 -1.1 2.1 -1.7 2.8c-0.6 0.7 -0.9 1.5 -0.9 2.4c0 1.6 1.3 2.9 2.9 2.9s2.9 -1.3 2.9 -2.9c0 -0.9 -0.5 -1.9 -1.1 -2.5c-0.6 1.1 -1.1 1.2 -1.8 0.9z"
      fill="url(#{uid}_c)"
    />
  </svg>
{:else}
  <svg
    class="ico {cls}"
    width={size}
    height={name === 'flame' ? Math.round(size * 1.16) : size}
    viewBox="0 0 24 24"
    {fill}
    {stroke}
    stroke-width={strokeWidth}
    stroke-linecap="round"
    stroke-linejoin="round"
    aria-hidden="true"
  >
    {#if name === 'flame'}
      <path d="M12 10.941c2.333 -3.308 .167 -7.823 -1 -8.941c0 3.395 -2.235 5.299 -3.667 6.706c-1.43 1.408 -2.333 3.621 -2.333 5.588c0 3.704 3.134 6.706 7 6.706s7 -3.002 7 -6.706c0 -1.712 -1.232 -4.403 -2.333 -5.588c-2.084 3.353 -3.257 3.353 -4.667 2.235" />
    {:else if name === 'moon'}
      <path d="M12 3c.132 0 .263 0 .393 0a7.5 7.5 0 0 0 7.92 12.446a9 9 0 1 1 -8.313 -12.454z" />
    {:else if name === 'check'}
      <path d="M5 12.5l4.5 4.5l9.5 -10" />
    {:else if name === 'clock'}
      <circle cx="12" cy="12" r="9" /><path d="M12 7v5l3 3" />
    {:else if name === 'warn'}
      <path d="M10.363 3.591l-8.106 13.534a1.914 1.914 0 0 0 1.636 2.871h16.214a1.914 1.914 0 0 0 1.636 -2.87l-8.106 -13.536a1.914 1.914 0 0 0 -3.274 0z" /><path d="M12 9v4M12 16.5h.01" />
    {:else if name === 'lock'}
      <rect x="5" y="11" width="14" height="10" rx="2" /><path d="M8 11v-4a4 4 0 1 1 8 0v4" />
    {:else if name === 'back'}
      <path d="M9 14l-4 -4l4 -4" /><path d="M5 10h11a4 4 0 1 1 0 8h-1" />
    {:else if name === 'star'}
      <path d="M12 3.5l2.5 5.2l5.7 .8l-4.1 4l1 5.7l-5.1 -2.7l-5.1 2.7l1 -5.7l-4.1 -4l5.7 -.8z" />
    {/if}
  </svg>
{/if}

<style>
  .ico {
    display: block;
    flex: none;
    overflow: visible;
  }
  .flame-svg {
    filter: drop-shadow(0 2px 6px color-mix(in srgb, var(--v1, var(--c)) 46%, transparent));
  }
  .fl-outer {
    transform-origin: 12px 21px;
    animation: flameSway var(--fd, 1.8s) ease-in-out var(--fdl, 0s) infinite;
    will-change: transform;
  }
  .fl-core {
    transform-origin: 12px 20px;
    animation: corePulse var(--fd, 1.8s) ease-in-out var(--fdl, 0s) infinite;
    will-change: transform;
  }
  @keyframes flameSway {
    0%, 100% { transform: scale(1, 1) rotate(0deg); }
    25% { transform: scale(0.95, 1.07) rotate(-3.5deg); }
    55% { transform: scale(1.04, 0.96) rotate(2.5deg); }
    80% { transform: scale(0.98, 1.04) rotate(3deg); }
  }
  @keyframes corePulse {
    0%, 100% { transform: scale(1, 1); opacity: 0.88; }
    50% { transform: scale(0.88, 1.12); opacity: 1; }
  }
  @media (prefers-reduced-motion: reduce) {
    .fl-outer,
    .fl-core {
      animation: none !important;
    }
  }
</style>