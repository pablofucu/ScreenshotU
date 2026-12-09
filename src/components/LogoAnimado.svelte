<script lang="ts">
  // Logo de la app (src-tauri/icons/logo.svg) con entrada animada: la baldosa aparece, las cuatro esquinas de
  // captura entran desde fuera y se cierran como un enfoque, y luego saltan la cruceta y los dos botones.
  // Se reproduce cada vez que se monta (al llegar a Inicio). Colores de marca fijos: es el logo, no la interfaz.
</script>

<svg class="logo" viewBox="0 0 1024 1024" aria-label="Visor de capturas" role="img">
  <defs>
    <linearGradient id="lg-bg" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="#FFFFFF" />
      <stop offset="50%" stop-color="#F2F6FB" />
      <stop offset="100%" stop-color="#E3E8F0" />
    </linearGradient>
    <linearGradient id="lg-gloss" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="#FFFFFF" stop-opacity="0.92" />
      <stop offset="100%" stop-color="#FFFFFF" stop-opacity="0.32" />
    </linearGradient>
    <clipPath id="lg-clip">
      <path d="M 332 72 L 692 72 C 860 72 952 164 952 332 L 952 692 C 952 860 860 952 692 952 L 332 952 C 164 952 72 860 72 692 L 72 332 C 72 164 164 72 332 72 Z" />
    </clipPath>
    <filter id="lg-tile" x="-15%" y="-15%" width="130%" height="135%">
      <feDropShadow dx="0" dy="20" stdDeviation="24" flood-color="#4A6B9C" flood-opacity="0.24" />
    </filter>
    <filter id="lg-sym" x="-15%" y="-15%" width="130%" height="135%">
      <feDropShadow dx="0" dy="10" stdDeviation="10" flood-color="#3E5C8A" flood-opacity="0.16" />
    </filter>
  </defs>

  <g class="tile">
    <path filter="url(#lg-tile)" d="M 332 72 L 692 72 C 860 72 952 164 952 332 L 952 692 C 952 860 860 952 692 952 L 332 952 C 164 952 72 860 72 692 L 72 332 C 72 164 164 72 332 72 Z"
      fill="url(#lg-bg)" stroke="#C6D4E7" stroke-width="2.5" stroke-opacity="0.7" />
    <g clip-path="url(#lg-clip)">
      <path d="M 72 72 L 952 72 L 952 390 Q 512 490 72 390 Z" fill="url(#lg-gloss)" />
      <path d="M 332 72 L 692 72 C 860 72 952 164 952 332 L 952 692 C 952 860 860 952 692 952 L 332 952 C 164 952 72 860 72 692 L 72 332 C 72 164 164 72 332 72 Z"
        fill="none" stroke="#FFFFFF" stroke-width="10" stroke-opacity="0.85" />
      <rect class="flash" x="72" y="72" width="880" height="880" fill="#FFFFFF" />
    </g>
  </g>

  <g filter="url(#lg-sym)" fill="none" stroke-width="62" stroke-linecap="round" stroke-linejoin="round">
    <path class="c c1" d="M 235 392 L 235 315 Q 235 279 271 279 L 358 279" stroke="#E8384F" />
    <path class="c c2" d="M 666 279 L 753 279 Q 789 279 789 315 L 789 392" stroke="#F27A1A" />
    <path class="c c3" d="M 789 632 L 789 709 Q 789 745 753 745 L 666 745" stroke="#00A0D8" />
    <path class="c c4" d="M 358 745 L 271 745 Q 235 745 235 709 L 235 632" stroke="#3F63E0" />
    <g class="pad" stroke="none">
      <rect x="306" y="478" width="176" height="68" rx="26" fill="#9A4BD8" />
      <rect x="360" y="424" width="68" height="176" rx="26" fill="#9A4BD8" />
      <circle cx="394" cy="512" r="13" fill="#FFFFFF" fill-opacity="0.28" />
    </g>
    <circle class="b b1" cx="670" cy="466" r="48" fill="#F2B807" stroke="none" />
    <circle class="b b2" cx="580" cy="558" r="48" fill="#3BB54A" stroke="none" />
  </g>
</svg>

<style>
  .logo { position: absolute; left: 17px; top: 7px; width: 70px; height: 70px; overflow: visible; pointer-events: none; }
  .logo * { transform-box: fill-box; transform-origin: center; }
  .tile { animation: lg-tile .5s cubic-bezier(.34, 1.56, .64, 1) backwards; }
  .flash { opacity: 0; animation: lg-flash .5s ease-out 1.05s; }
  /* Cada esquina entra desde su diagonal (--dx/--dy, en unidades del viewBox) y, al final, se cierra un poco: el «clic» del enfoque. */
  .c { --dx: -1; --dy: -1; animation: lg-corner .55s cubic-bezier(.22, 1.3, .36, 1) backwards, lg-snap .3s ease-in-out 1.05s; }
  .c1 { animation-delay: .22s, 1.05s; }
  .c2 { --dx: 1; animation-delay: .3s, 1.05s; }
  .c3 { --dx: 1; --dy: 1; animation-delay: .38s, 1.05s; }
  .c4 { --dy: 1; animation-delay: .46s, 1.05s; }
  .pad { animation: lg-pad .55s cubic-bezier(.34, 1.56, .64, 1) .62s backwards; }
  .b { animation: lg-pop .45s cubic-bezier(.34, 1.8, .64, 1) backwards; }
  .b1 { animation-delay: .78s; }
  .b2 { animation-delay: .86s; }
  @keyframes lg-tile { from { opacity: 0; transform: scale(.4); } to { opacity: 1; transform: none; } }
  @keyframes lg-flash { 0% { opacity: 0; } 25% { opacity: .7; } 100% { opacity: 0; } }
  @keyframes lg-corner { from { opacity: 0; transform: translate(calc(var(--dx) * 90px), calc(var(--dy) * 90px)); } to { opacity: 1; transform: none; } }
  @keyframes lg-snap { 50% { transform: translate(calc(var(--dx) * -22px), calc(var(--dy) * -22px)); } }
  @keyframes lg-pad { from { opacity: 0; transform: scale(0) rotate(-90deg); } to { opacity: 1; transform: none; } }
  @keyframes lg-pop { from { opacity: 0; transform: scale(0); } to { opacity: 1; transform: none; } }
  @media (prefers-reduced-motion: reduce) { .logo * { animation: none !important; } .flash { opacity: 0; } }
</style>
