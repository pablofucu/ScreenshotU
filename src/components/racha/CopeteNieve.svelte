<script lang="ts">
  // Copete de nieve esculpido que se apoya sobre el borde superior acrílico de una tarjeta .glass.
  let { variant = 'altar' }: { variant?: 'altar' | 'card' | 'wide' } = $props();

  const uid = `sc_${Math.random().toString(36).slice(2, 8)}`;

  const PATHS: Record<'altar' | 'card' | 'wide', { vb: string; d: string }> = {
    altar: {
      vb: '0 0 332 20',
      d: 'M 4,10 C 20,1 54,0 82,6 C 106,10 132,3 166,2 C 204,1 236,7 264,5 C 292,3 316,2 328,10 C 316,13 302,10 286,13 C 266,17 248,10 226,12 C 194,15 170,19 144,12 C 118,9 92,16 66,12 C 42,9 20,14 4,10 Z',
    },
    card: {
      vb: '0 0 404 20',
      d: 'M 6,10 C 26,1 66,0 104,6 C 142,11 180,2 224,2 C 268,2 308,8 344,4 C 372,2 390,3 398,10 C 384,14 366,10 344,13 C 316,17 290,10 256,12 C 218,15 186,18 154,11 C 116,9 84,15 54,12 C 30,9 16,13 6,10 Z',
    },
    wide: {
      vb: '0 0 802 20',
      d: 'M 8,10 C 34,1 90,0 144,6 C 196,11 262,2 332,3 C 402,4 456,10 520,5 C 588,0 648,3 704,7 C 746,10 778,3 794,10 C 776,14 748,10 714,13 C 668,17 624,10 572,12 C 510,15 462,18 408,11 C 344,8 292,16 232,12 C 174,8 122,16 74,12 C 40,9 20,13 8,10 Z',
    },
  };

  const shape = $derived(PATHS[variant]);
</script>

<div class="snow-cap" aria-hidden="true">
  <svg viewBox={shape.vb} preserveAspectRatio="none">
    <defs>
      <linearGradient id={uid} x1="0" y1="0" x2="0" y2="1">
        <stop offset="0%" stop-color="var(--snow-top)" />
        <stop offset="100%" stop-color="var(--snow-bot)" />
      </linearGradient>
    </defs>
    <path d={shape.d} fill="url(#{uid})" />
  </svg>
</div>

<style>
  .snow-cap {
    position: absolute;
    top: -6px;
    left: 20px;
    right: 20px;
    height: 20px;
    z-index: 8;
    pointer-events: none;
    overflow: visible;
    filter: drop-shadow(0 3px 4px var(--snow-sh));
  }
  .snow-cap svg {
    width: 100%;
    height: 100%;
    display: block;
    overflow: visible;
  }
</style>
