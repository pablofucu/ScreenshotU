<script lang="ts">
  // Medalla de rareza de logros (nivel 0 legendario … 4 común, 5 sin rareza) o copa de platino (juego al 100 %).
  // Colores de la guía: `--rar-N` para la rareza. Cada nivel lleva su emblema (corona, estrella de seis puntas,
  // estrella, rombo, círculo) para distinguirse también sin color. La copa de platino es el dibujo de la persona
  // (5-dic), en azul plateado como «Platino» en la app (§3.4).
  let { level = 0, plat = false, size = 24, dim = false }: { level?: number; plat?: boolean; size?: number; dim?: boolean } = $props();
  const id = $props.id();
</script>

{#if plat}
  <svg class="achc" viewBox="0 0 48 48" width={size} height={size} aria-hidden="true">
    <defs>
      <linearGradient id="{id}g" x1="0" y1="0" x2="1" y2="1">
        <stop offset="0" stop-color="#e8f4fd" />
        <stop offset=".32" stop-color="#9ad0ef" />
        <stop offset=".66" stop-color="#3498d6" />
        <stop offset="1" stop-color="#0a69ad" />
      </linearGradient>
      <linearGradient id="{id}b" x1="0" y1="0" x2="1" y2="0">
        <stop offset="0" stop-color="#68b6e2" />
        <stop offset=".3" stop-color="#d4ebfa" />
        <stop offset=".68" stop-color="#288ecc" />
        <stop offset="1" stop-color="#0a65a6" />
      </linearGradient>
    </defs>
    <path
      d="M7 16.8 L8.4 16.4 C11.4 20.4 13 24.5 15.5 24.5 C18.2 24.5 19.8 15.5 24 11.2 C28.2 15.5 29.8 24.5 32.5 24.5 C35 24.5 36.6 20.4 39.6 16.4 L41 16.8 L37.5 36 H10.5 Z"
      fill="url(#{id}g)"
      stroke="#fff"
      stroke-width="1.5"
      stroke-linejoin="round"
    />
    <path d="M24 11.2 C28.2 15.5 29.8 24.5 32.5 24.5 C35 24.5 36.6 20.4 39.6 16.4 L41 16.8 L37.5 36 H24 Z" fill="#074f82" opacity=".15" />
    <circle cx="24" cy="9.6" r="3.3" fill="url(#{id}g)" stroke="#fff" stroke-width="1.2" />
    <circle cx="7.5" cy="15.2" r="2.9" fill="url(#{id}g)" stroke="#fff" stroke-width="1.2" />
    <circle cx="40.5" cy="15.2" r="2.9" fill="url(#{id}g)" stroke="#fff" stroke-width="1.2" />
    <rect x="9.5" y="34.5" width="29" height="6.5" rx="3.25" fill="url(#{id}b)" stroke="#fff" stroke-width="1.3" />
    <path d="M24 19.8 Q25.4 24.2 29.4 25.8 Q25.4 27.4 24 31.8 Q22.6 27.4 18.6 25.8 Q22.6 24.2 24 19.8 Z" fill="#fff" />
  </svg>
{:else}
  <svg class="achm" class:dim viewBox="0 0 64 78" width={size} height={(size * 78) / 64} style="--c:var(--rar-{level})" aria-hidden="true">
    <defs>
      <linearGradient id="{id}a" x1="0" y1="0" x2="1" y2="1">
        <stop offset="0" class="am-s0" />
        <stop offset=".55" class="am-s1" />
        <stop offset="1" class="am-s1" />
      </linearGradient>
      <radialGradient id="{id}h" cx="35%" cy="28%" r="65%">
        <stop offset="0" stop-color="#fff" stop-opacity=".55" />
        <stop offset="1" stop-color="#fff" stop-opacity="0" />
      </radialGradient>
    </defs>
    <path class="am-rib am-a" d="M17 2h12l7 23H24z" />
    <path class="am-rib am-b" d="M35 2h12l-7 23H28z" />
    <circle cx="32" cy="48" r="26" fill="url(#{id}a)" />
    <circle class="am-edge" cx="32" cy="48" r="25" />
    <circle class="am-inner" class:am-dash={level === 0} cx="32" cy="48" r="20.5" />
    <circle cx="32" cy="48" r="25" fill="url(#{id}h)" />
    {#if level === 0}
      <path class="am-em" d="M21 53l2.2-11 4.8 4.4L32 39l4 7.4 4.8-4.4L43 53z" />
    {:else if level === 1}
      <path class="am-em" d="M32 35l3.2 6.8 7.5 1.2-4.8 5.5 1.1 7.5L32 52.5 25 56l1.1-7.5-4.8-5.5 7.5-1.2z" />
    {:else if level === 2}
      <path class="am-em" d="M32 36l3.8 7.7 8.5 1.2-6.1 6 1.4 8.5L32 55.4l-7.6 4 1.4-8.5-6.1-6 8.5-1.2z" />
    {:else if level === 3}
      <path class="am-em" d="M32 36l10 12-10 12-10-12z" />
      <path class="am-core" d="M32 41l5 7-5 7-5-7z" />
    {:else if level === 4}
      <circle class="am-em" cx="32" cy="48" r="8.5" />
      <circle class="am-core" cx="32" cy="48" r="4" />
    {:else}
      <rect class="am-em" x="24" y="45.5" width="16" height="5" rx="2.5" />
    {/if}
  </svg>
{/if}

<style>
  svg {
    flex: none;
    display: block;
  }
  .achm {
    filter: drop-shadow(0 2px 3px rgba(35, 45, 75, 0.16));
  }
  .achm.dim {
    opacity: 0.32;
  }
  .achc {
    filter: drop-shadow(0 2px 4px rgba(10, 105, 173, 0.28));
  }
  .am-s0 {
    stop-color: color-mix(in srgb, var(--c) 55%, #fff);
  }
  .am-s1 {
    stop-color: var(--c);
  }
  .am-rib {
    fill: var(--c);
  }
  .am-rib.am-a {
    opacity: 0.52;
  }
  .am-rib.am-b {
    opacity: 0.82;
  }
  .am-edge {
    fill: none;
    stroke: #fff;
    stroke-opacity: 0.65;
    stroke-width: 2;
  }
  .am-inner {
    fill: none;
    stroke: #fff;
    stroke-opacity: 0.35;
    stroke-width: 1.4;
  }
  .am-inner.am-dash {
    stroke-dasharray: 3 2.5;
  }
  .am-em {
    fill: #fff;
  }
  .am-core {
    fill: var(--c);
    opacity: 0.4;
  }
</style>
