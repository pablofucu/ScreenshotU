<script lang="ts">
  // Medalla de rareza de logros (nivel 0 legendario … 4 común, 5 sin rareza) o copa de platino (juego al 100 %).
  // Colores de la guía: `--rar-N` para la rareza; el platino es azul plateado, como «Platino» en la app (§3.4).
  let { level = 0, plat = false, size = 24, dim = false }: { level?: number; plat?: boolean; size?: number; dim?: boolean } = $props();
</script>

{#if plat}
  <svg class="achc" viewBox="0 0 48 52" width={size} height={(size * 52) / 48} aria-hidden="true">
    <path class="am-handle" d="M10 6H4a6 6 0 0 0 7 9M38 6h6a6 6 0 0 1-7 9" />
    <path class="am-body" d="M10 3h28v11c0 9-6.3 15-14 15S10 23 10 14z" />
    <path class="am-star" d="M24 9l2.6 5.3 5.8.8-4.2 4.1 1 5.8L24 22.3 18.8 25l1-5.8-4.2-4.1 5.8-.8z" />
    <path class="am-stem" d="M21 29h6l1.5 8h-9z" />
    <rect class="am-body" x="13" y="37" width="22" height="7" rx="3" />
    <rect class="am-foot" x="16" y="45" width="16" height="4" rx="2" />
    <path class="am-shine" d="M14 6c0 6 1 10 4 13" />
  </svg>
{:else}
  <svg class="achm" class:dim viewBox="0 0 64 78" width={size} height={(size * 78) / 64} style="--c:var(--rar-{level})" aria-hidden="true">
    <path class="am-rib am-a" d="M18 2h12l6 22H24z" />
    <path class="am-rib am-b" d="M34 2h12l-6 22H28z" />
    <circle class="am-disc" cx="32" cy="48" r="26" />
    <circle class="am-in" cx="32" cy="48" r="20" />
    <path class="am-star" d="M32 34l4.2 8.6 9.4 1.4-6.8 6.6 1.6 9.4L32 55.6 23.6 60l1.6-9.4-6.8-6.6 9.4-1.4z" />
    <ellipse class="am-gloss" cx="24" cy="36" rx="9" ry="4" transform="rotate(-30 24 36)" />
  </svg>
{/if}

<style>
  svg {
    flex: none;
    display: block;
  }
  .achm.dim {
    opacity: 0.3;
  }
  .am-rib {
    fill: var(--c);
  }
  .am-rib.am-a {
    opacity: 0.55;
  }
  .am-rib.am-b {
    opacity: 0.8;
  }
  .am-disc {
    fill: var(--c);
    stroke: rgba(255, 255, 255, 0.5);
    stroke-width: 2;
  }
  .am-in {
    fill: #fff;
    opacity: 0.28;
  }
  .am-star {
    fill: #fff;
  }
  .am-gloss {
    fill: #fff;
    opacity: 0.35;
  }
  .achc .am-body {
    fill: color-mix(in srgb, var(--arc-azul) 45%, #e8f1fa);
    stroke: #fff;
    stroke-width: 1.4;
  }
  .achc .am-handle {
    fill: none;
    stroke: color-mix(in srgb, var(--arc-azul) 60%, #8aa4bd);
    stroke-width: 3.2;
    stroke-linecap: round;
  }
  .achc .am-stem,
  .achc .am-foot {
    fill: color-mix(in srgb, var(--arc-azul) 55%, #8aa4bd);
  }
  .achc .am-shine {
    fill: none;
    stroke: #fff;
    stroke-opacity: 0.85;
    stroke-width: 2;
    stroke-linecap: round;
  }
</style>
