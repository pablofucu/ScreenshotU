<script lang="ts">
  // Bloque de hielo acrílico esculpido para la tregua navideña (20 dic – 7 ene).
  // Soporta dos niveles de detalle: 'hero' (Altar de Racha, 7 capas ópticas + paralaje) y 'mini' (ficha de Inicio).
  let {
    num,
    size = 'hero',
    dark = false,
    calm = false,
    mx = 0,
    my = 0,
  }: {
    num: number;
    size?: 'hero' | 'mini';
    dark?: boolean;
    calm?: boolean;
    mx?: number;
    my?: number;
  } = $props();

  const uid = `ice_${Math.random().toString(36).slice(2, 8)}`;
  const FLAME_D =
    'M12 10.941c2.333 -3.308 .167 -7.823 -1 -8.941c0 3.395 -2.235 5.299 -3.667 6.706c-1.43 1.408 -2.333 3.621 -2.333 5.588c0 3.704 3.134 6.706 7 6.706s7 -3.002 7 -6.706c0 -1.712 -1.232 -4.403 -2.333 -5.588c-2.084 3.353 -3.257 3.353 -4.667 2.235';

  const len = $derived(String(num).length);

  // Geometría Hero (Altar)
  const W = $derived(len <= 1 ? 178 : len === 2 ? 228 : 280);
  const H = 118;
  const numFs = $derived(len >= 3 ? 74 : 84);
  const flameSz = $derived(len >= 3 ? 44 : 50);

  const outer = $derived(
    `M 28,12 C 58,10.6 ${(W * 0.48).toFixed(1)},13.8 ${(W * 0.68).toFixed(1)},12.2 C ${(W * 0.84).toFixed(1)},11 ${(W - 38).toFixed(1)},11.2 ${(W - 26).toFixed(1)},13.2 Q ${(W - 18).toFixed(1)},14.6 ${(W - 12.5).toFixed(1)},21.2 L ${(W - 8.5).toFixed(1)},30.5 Q ${(W - 7).toFixed(1)},34.5 ${(W - 7.5).toFixed(1)},41 C ${(W - 7).toFixed(1)},58 ${(W - 8.5).toFixed(1)},74 ${(W - 9).toFixed(1)},83.5 Q ${(W - 9.5).toFixed(1)},91 ${(W - 16).toFixed(1)},96 L ${(W - 26).toFixed(1)},101.2 Q ${(W - 31).toFixed(1)},103.2 ${(W - 38).toFixed(1)},102.8 C ${(W * 0.66).toFixed(1)},101.8 ${(W * 0.35).toFixed(1)},103.8 34,102.4 Q 25,101.8 19,96.5 L 12,88 Q 8.5,83.5 9,76 C 9.5,58 8,42 9.5,31 Q 10,24 15.5,18.5 L 21.5,13.6 Q 24.5,12.2 28,12 Z`,
  );

  const inner = $derived(
    `M 34,21 C 64,20 ${(W * 0.5).toFixed(1)},22 ${(W - 33).toFixed(1)},21.2 L ${(W - 19).toFixed(1)},31.5 L ${(W - 18.5).toFixed(1)},82.5 L ${(W - 31).toFixed(1)},92.2 C ${(W * 0.65).toFixed(1)},91.5 ${(W * 0.35).toFixed(1)},93 34,92 L 20,82 L 19.5,32 Z`,
  );

  const rimStroke = $derived(dark ? 'rgba(186, 230, 253, 0.72)' : 'rgba(2, 132, 199, 0.52)');
  const crackHi = $derived(dark ? 'rgba(235, 248, 255, 0.72)' : 'rgba(255, 255, 255, 0.92)');
  const crackSh = $derived(dark ? 'rgba(14, 165, 233, 0.55)' : 'rgba(2, 114, 182, 0.36)');

  const bubbles = $derived([
    { x: 28, y: 74, rx: 3.1, ry: 2.5 },
    { x: 37, y: 82, rx: 1.8, ry: 1.8 },
    { x: 24, y: 62, rx: 1.5, ry: 2.3 },
    { x: W - 26, y: 39, rx: 2.7, ry: 2.2 },
    { x: W - 34, y: 48, rx: 1.4, ry: 1.4 },
    { x: W - 24, y: 66, rx: 2.1, ry: 2.8 },
    { x: W * 0.56, y: 86, rx: 2.4, ry: 1.7 },
    { x: W * 0.44, y: 24, rx: 1.6, ry: 1.3 },
  ]);

  // Geometría Mini (tarjeta de Inicio)
  const MW = $derived(len <= 1 ? 80 : len === 2 ? 102 : 118);
  const MH = 52;
  const mfs = $derived(len >= 3 ? 30 : 36);
  const mfsz = $derived(len >= 3 ? 17 : 20);
  const miniPath = $derived(
    `M 13,4 L ${MW - 13},4.5 Q ${MW - 7},5.5 ${MW - 4.5},11 L ${MW - 4},38 Q ${MW - 5},45 ${MW - 12},47.5 L 13,47.5 Q 6,46 4.5,39 L 4,12 Q 5.5,5.5 13,4 Z`,
  );
  const miniRim = $derived(dark ? 'rgba(186, 230, 253, 0.7)' : 'rgba(2, 132, 199, 0.5)');
</script>

{#if size === 'hero'}
  <div class="ice-cube" class:calm style="--iw:{W}px;--nfs:{numFs}px;--mx:{mx.toFixed(3)};--my:{my.toFixed(3)}">
    <div class="ice-caustic" aria-hidden="true"></div>
    {#if !calm}
      <span class="cold-mist" style="left:20%;--mw:44px;--md:4.2s;--mdl:0s;--mx-d:10px" aria-hidden="true"></span>
      <span class="cold-mist" style="left:62%;--mw:54px;--md:4.9s;--mdl:1.4s;--mx-d:-10px" aria-hidden="true"></span>
    {/if}

    <!-- CAPA TRASERA -->
    <svg class="ice-svg-back" viewBox="0 0 {W} {H}" aria-hidden="true">
      <defs>
        <clipPath id="{uid}_clip"><path d={outer} /></clipPath>
        <linearGradient id="{uid}_body" x1="0" y1="0" x2="0.18" y2="1">
          <stop offset="0%" stop-color={dark ? '#e0f2fe' : '#ffffff'} stop-opacity={dark ? 0.28 : 0.78} />
          <stop offset="32%" stop-color={dark ? '#7dd3fc' : '#bae6fd'} stop-opacity={dark ? 0.18 : 0.46} />
          <stop offset="76%" stop-color={dark ? '#0ea5e9' : '#38bdf8'} stop-opacity={dark ? 0.16 : 0.28} />
          <stop offset="100%" stop-color={dark ? '#0369a1' : '#0284c7'} stop-opacity={dark ? 0.34 : 0.32} />
        </linearGradient>
        <radialGradient id="{uid}_warm_sss" cx="27%" cy="56%" r="36%">
          <stop offset="0%" stop-color="var(--v1)" stop-opacity={dark ? 0.42 : 0.32} />
          <stop offset="58%" stop-color="var(--v1)" stop-opacity={dark ? 0.14 : 0.1} />
          <stop offset="100%" stop-color="var(--v1)" stop-opacity="0" />
        </radialGradient>
        <linearGradient id="{uid}_basefrost" x1="0" y1="1" x2="0" y2="0">
          <stop offset="0%" stop-color={dark ? '#bae6fd' : '#ffffff'} stop-opacity="0.42" />
          <stop offset="65%" stop-color={dark ? '#7dd3fc' : '#e0f2fe'} stop-opacity="0.15" />
          <stop offset="100%" stop-color="#ffffff" stop-opacity="0" />
        </linearGradient>
        <filter id="{uid}_softblur" x="-20%" y="-20%" width="140%" height="140%">
          <feGaussianBlur stdDeviation="5.5" />
        </filter>
      </defs>

      <path
        d={outer}
        transform="translate(1.5, 3.5)"
        fill={dark ? 'rgba(2, 132, 199, 0.28)' : 'rgba(2, 132, 199, 0.18)'}
      />

      <g clip-path="url(#{uid}_clip)">
        <rect x="0" y="0" width={W} height={H} fill="url(#{uid}_body)" />
        <rect x="0" y="0" width={W} height={H} fill="url(#{uid}_warm_sss)" />
        <ellipse
          cx={(W * 0.52).toFixed(1)}
          cy="96"
          rx={(W * 0.42).toFixed(1)}
          ry="22"
          fill="url(#{uid}_basefrost)"
          filter="url(#{uid}_softblur)"
        />
        <ellipse
          cx="26"
          cy="28"
          rx="34"
          ry="18"
          fill={dark ? '#e0f2fe' : '#ffffff'}
          opacity="0.23"
          filter="url(#{uid}_softblur)"
        />
        <g class="ice-parallax-back">
          {#each bubbles as b}
            <ellipse
              cx={b.x.toFixed(1)}
              cy={b.y.toFixed(1)}
              rx={b.rx}
              ry={b.ry}
              fill={dark ? 'rgba(224,242,254,0.22)' : 'rgba(255,255,255,0.52)'}
              stroke={dark ? 'rgba(186,230,253,0.45)' : 'rgba(2,132,199,0.28)'}
              stroke-width="0.6"
            />
            <circle
              cx={(b.x - b.rx * 0.35).toFixed(1)}
              cy={(b.y - b.ry * 0.35).toFixed(1)}
              r={Math.max(0.55, b.rx * 0.28).toFixed(2)}
              fill="#ffffff"
              opacity="0.88"
            />
          {/each}
        </g>
      </g>
    </svg>

    <!-- CAPA INTERMEDIA: LLAMA CONGELADA + NÚMERO -->
    <div class="ice-cavity">
      <span class="ice-flame-cell flm">
        <svg
          width={flameSz}
          height={Math.round(flameSz * 1.15)}
          viewBox="0 0 24 24"
          style="display:block;flex:none;overflow:visible"
          aria-hidden="true"
        >
          <defs>
            <clipPath id="{uid}_fclip"><path d={FLAME_D} /></clipPath>
            <linearGradient id="{uid}_fbody" x1="0" y1="1" x2="0" y2="0">
              <stop offset="0%" stop-color="var(--v1)" stop-opacity="0.55" />
              <stop offset="56%" stop-color="var(--v2)" stop-opacity="0.28" />
              <stop offset="100%" stop-color={dark ? '#e0f2fe' : '#ffffff'} stop-opacity="0.72" />
            </linearGradient>
            <linearGradient id="{uid}_fstroke" x1="0" y1="1" x2="0" y2="0">
              <stop offset="0%" stop-color="var(--v1)" />
              <stop offset="68%" stop-color="color-mix(in srgb, var(--v1) 62%, #7dd3fc)" />
              <stop offset="100%" stop-color={dark ? '#e0f2fe' : '#0284c7'} />
            </linearGradient>
          </defs>
          <g clip-path="url(#{uid}_fclip)">
            <rect x="0" y="0" width="24" height="24" fill="url(#{uid}_fbody)" />
            <path d="M0 0 H24 V9.5 Q18 11.5 12 9.2 T0 10 Z" fill={dark ? '#e0f2fe' : '#ffffff'} opacity="0.65" />
            <path
              class="ice-ember-pulse"
              d="M12 12.8 C14.3 15 15.1 16.8 15.1 18.2 C15.1 19.9 13.7 21.1 12 21.1 C10.3 21.1 8.9 19.9 8.9 18.2 C8.9 16.8 9.7 15 12 12.8 Z"
              fill="var(--v1)"
              opacity="0.82"
            />
          </g>
          <path d={FLAME_D} fill="none" stroke="url(#{uid}_fstroke)" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" />
        </svg>
      </span>
      <span class="ice-num nn">{num}</span>
    </div>

    <!-- CAPA FRONTAL -->
    <svg class="ice-svg-front" viewBox="0 0 {W} {H}" aria-hidden="true">
      <defs>
        <clipPath id="{uid}_fclip2"><path d={outer} /></clipPath>
        <linearGradient id="{uid}_glare1" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0%" stop-color="#ffffff" stop-opacity={dark ? 0.36 : 0.62} />
          <stop offset="55%" stop-color="#e0f2fe" stop-opacity={dark ? 0.1 : 0.22} />
          <stop offset="100%" stop-color="#ffffff" stop-opacity="0" />
        </linearGradient>
        <linearGradient id="{uid}_sheen" x1="0" y1="0" x2="1" y2="0.3">
          <stop offset="0%" stop-color="#ffffff" stop-opacity="0" />
          <stop offset="46%" stop-color="#ffffff" stop-opacity={dark ? 0.42 : 0.64} />
          <stop offset="54%" stop-color="#e0f2fe" stop-opacity={dark ? 0.2 : 0.32} />
          <stop offset="100%" stop-color="#ffffff" stop-opacity="0" />
        </linearGradient>
        <linearGradient id="{uid}_snow" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stop-color="#ffffff" />
          <stop offset="100%" stop-color={dark ? '#bae6fd' : '#dbeeff'} />
        </linearGradient>
        <linearGradient id="{uid}_drop" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stop-color={dark ? '#bae6fd' : '#e0f2fe'} stop-opacity="0.88" />
          <stop offset="100%" stop-color={dark ? '#38bdf8' : '#7dd3fc'} stop-opacity="0.72" />
        </linearGradient>
        <linearGradient id="{uid}_bevel_top" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stop-color="#ffffff" stop-opacity={dark ? 0.62 : 0.94} />
          <stop offset="100%" stop-color="#bae6fd" stop-opacity={dark ? 0.08 : 0.16} />
        </linearGradient>
        <linearGradient id="{uid}_bevel_bot" x1="0" y1="1" x2="0" y2="0">
          <stop offset="0%" stop-color={dark ? '#38bdf8' : '#0284c7'} stop-opacity={dark ? 0.44 : 0.34} />
          <stop offset="100%" stop-color="#38bdf8" stop-opacity="0" />
        </linearGradient>
      </defs>

      <g clip-path="url(#{uid}_fclip2)">
        <path d="M 10,10 L {W - 10},10 L {W - 19},22 L 19,22 Z" fill="url(#{uid}_bevel_top)" />
        <path d="M 10,105 L {W - 10},105 L {W - 22},90 L 22,90 Z" fill="url(#{uid}_bevel_bot)" />
        <polygon points="8,16 20,24 20,84 8,92" fill="rgba(255,255,255,{dark ? 0.22 : 0.45})" />
        <polygon points="{W - 8},16 {W - 19},24 {W - 19},84 {W - 8},92" fill="rgba(14,165,233,{dark ? 0.24 : 0.2})" />

        <g class="ice-glint-track">
          <polygon points="18,8 92,8 46,106 -6,106" fill="url(#{uid}_glare1)" />
          <polygon
            points="{(W * 0.56).toFixed(1)},8 {(W * 0.64).toFixed(1)},8 {(W * 0.44).toFixed(1)},106 {(W * 0.38).toFixed(1)},106"
            fill="rgba(255,255,255,{dark ? 0.14 : 0.28})"
          />
        </g>

        {#if !calm}
          <polygon class="ice-sheen-sweep" points="-40,0 56,0 16,118 -80,118" fill="url(#{uid}_sheen)" />
        {/if}

        <path d={inner} fill="none" stroke="rgba(255,255,255,{dark ? 0.28 : 0.62})" stroke-width="1.15" />

        <!-- Grietas cristalinas -->
        <g opacity="0.72" stroke-linecap="round" stroke-linejoin="round" fill="none">
          <path d="M 15,27 L 29,37 L 23,50 M 29,37 L 41,32" stroke={crackSh} stroke-width="1.6" transform="translate(0.9,1.1)" />
          <path d="M 15,27 L 29,37 L 23,50 M 29,37 L 41,32" stroke={crackHi} stroke-width="1.15" />
          <path
            d="M {(W - 14).toFixed(1)},82 L {(W - 29).toFixed(1)},73 L {(W - 23).toFixed(1)},60 M {(W - 29).toFixed(1)},73 L {(W - 44).toFixed(1)},79"
            stroke={crackSh}
            stroke-width="1.5"
            transform="translate(0.9,1)"
          />
          <path
            d="M {(W - 14).toFixed(1)},82 L {(W - 29).toFixed(1)},73 L {(W - 23).toFixed(1)},60 M {(W - 29).toFixed(1)},73 L {(W - 44).toFixed(1)},79"
            stroke={crackHi}
            stroke-width="1.1"
          />
          <path
            d="M {(W - 24).toFixed(1)},16 L {(W - 33).toFixed(1)},26 L {(W - 27).toFixed(1)},33"
            stroke={crackSh}
            stroke-width="1.2"
            transform="translate(0.7,0.8)"
          />
          <path
            d="M {(W - 24).toFixed(1)},16 L {(W - 33).toFixed(1)},26 L {(W - 27).toFixed(1)},33"
            stroke={crackHi}
            stroke-width="0.9"
          />
        </g>

        <path
          d="M 28,13.5 C 58,12.2 {(W * 0.46).toFixed(1)},15 {(W * 0.66).toFixed(1)},13.5"
          fill="none"
          stroke="#ffffff"
          stroke-width="2.2"
          stroke-linecap="round"
          opacity={dark ? 0.72 : 0.96}
        />
      </g>

      <path d={outer} fill="none" stroke={rimStroke} stroke-width="1.7" stroke-linejoin="round" />
      <path
        d="M {(W - 11).toFixed(1)},78 Q {(W - 10).toFixed(1)},90 {(W - 17).toFixed(1)},95.5 L {(W - 27).toFixed(1)},100.8"
        fill="none"
        stroke={dark ? '#bae6fd' : '#ffffff'}
        stroke-width="1.5"
        stroke-linecap="round"
        opacity="0.72"
      />

      <!-- Cresta de nieve superior -->
      <path
        d="M 22,14.5 C 32,7.5 54,6.5 76,10.2 C 92,13 108,8.8 122,12.5 C 110,16 98,14.2 84,16.4 C 66,19 48,14.5 34,17.2 C 26,18.6 20,17.2 22,14.5 Z"
        fill="url(#{uid}_snow)"
        opacity="0.84"
      />

      <!-- Gotas / mini-carámbanos inferiores -->
      <g opacity="0.82">
        <path d="M 38,101.8 C 40,106 41.2,111.5 44,111.5 C 46.8,111.5 47.8,106 50.2,102 Z" fill="url(#{uid}_drop)" stroke={rimStroke} stroke-width="0.9" />
        <ellipse cx="43.2" cy="107.2" rx="1.1" ry="2.2" fill="#ffffff" opacity="0.85" />
        <path
          d="M {(W - 58).toFixed(1)},101.5 C {(W - 56.2).toFixed(1)},105.5 {(W - 55).toFixed(1)},109.2 {(W - 52.8).toFixed(1)},109.2 C {(W - 50.6).toFixed(1)},109.2 {(W - 49.6).toFixed(1)},105.5 {(W - 47.6).toFixed(1)},101.6 Z"
          fill="url(#{uid}_drop)"
          stroke={rimStroke}
          stroke-width="0.9"
        />
        <ellipse cx={(W - 53.5).toFixed(1)} cy="105.8" rx="0.9" ry="1.8" fill="#ffffff" opacity="0.82" />
      </g>

      <!-- Destellos de diamante -->
      <path
        class="ice-star"
        style="--dl:0s"
        d="M 23,7 L 24.5,11.5 L 29,13 L 24.5,14.5 L 23,19 L 21.5,14.5 L 17,13 L 21.5,11.5 Z"
        fill="#ffffff"
        stroke={dark ? '#7dd3fc' : '#0284c7'}
        stroke-width="0.55"
      />
      <path
        class="ice-star"
        style="--dl:1.9s"
        d="M {(W - 14).toFixed(1)},85 L {(W - 12.9).toFixed(1)},88.1 L {(W - 9.8).toFixed(1)},89.2 L {(W - 12.9).toFixed(1)},90.3 L {(W - 14).toFixed(1)},93.4 L {(W - 15.1).toFixed(1)},90.3 L {(W - 18.2).toFixed(1)},89.2 L {(W - 15.1).toFixed(1)},88.1 Z"
        fill="#ffffff"
        stroke={dark ? '#7dd3fc' : '#0284c7'}
        stroke-width="0.5"
      />
    </svg>
  </div>
{:else}
  <!-- MINI BLOQUE DE HIELO (Inicio) -->
  <div class="mini-ice-cube" style="--miw:{MW}px;--mnfs:{mfs}px">
    <svg viewBox="0 0 {MW} {MH}" width={MW} height={MH} class="mini-svg-back" aria-hidden="true">
      <defs>
        <clipPath id="{uid}_mc"><path d={miniPath} /></clipPath>
        <linearGradient id="{uid}_mb" x1="0" y1="0" x2="0.15" y2="1">
          <stop offset="0%" stop-color={dark ? '#e0f2fe' : '#ffffff'} stop-opacity={dark ? 0.28 : 0.8} />
          <stop offset="50%" stop-color={dark ? '#7dd3fc' : '#bae6fd'} stop-opacity={dark ? 0.16 : 0.42} />
          <stop offset="100%" stop-color={dark ? '#0284c7' : '#0ea5e9'} stop-opacity={dark ? 0.3 : 0.28} />
        </linearGradient>
        <radialGradient id="{uid}_msss" cx="24%" cy="54%" r="36%">
          <stop offset="0%" stop-color="var(--c)" stop-opacity={dark ? 0.38 : 0.28} />
          <stop offset="100%" stop-color="var(--c)" stop-opacity="0" />
        </radialGradient>
      </defs>
      <g clip-path="url(#{uid}_mc)">
        <rect x="0" y="0" width={MW} height={MH} fill="url(#{uid}_mb)" />
        <rect x="0" y="0" width={MW} height={MH} fill="url(#{uid}_msss)" />
      </g>
    </svg>

    <div class="mini-ice-inner">
      <svg
        class="flm-mini-svg"
        width={mfsz}
        height={Math.round(mfsz * 1.15)}
        viewBox="0 0 24 24"
        style="display:block;flex:none;overflow:visible"
        aria-hidden="true"
      >
        <defs>
          <clipPath id="{uid}_mfclip"><path d={FLAME_D} /></clipPath>
          <linearGradient id="{uid}_mfbody" x1="0" y1="1" x2="0" y2="0">
            <stop offset="0%" stop-color="var(--c)" stop-opacity="0.55" />
            <stop offset="56%" stop-color="var(--c2, var(--c))" stop-opacity="0.28" />
            <stop offset="100%" stop-color={dark ? '#e0f2fe' : '#ffffff'} stop-opacity="0.72" />
          </linearGradient>
          <linearGradient id="{uid}_mfstroke" x1="0" y1="1" x2="0" y2="0">
            <stop offset="0%" stop-color="var(--c)" />
            <stop offset="68%" stop-color="color-mix(in srgb, var(--c) 62%, #7dd3fc)" />
            <stop offset="100%" stop-color={dark ? '#e0f2fe' : '#0284c7'} />
          </linearGradient>
        </defs>
        <g clip-path="url(#{uid}_mfclip)">
          <rect x="0" y="0" width="24" height="24" fill="url(#{uid}_mfbody)" />
          <path d="M0 0 H24 V9.5 Q18 11.5 12 9.2 T0 10 Z" fill={dark ? '#e0f2fe' : '#ffffff'} opacity="0.65" />
          <path
            d="M12 12.8 C14.3 15 15.1 16.8 15.1 18.2 C15.1 19.9 13.7 21.1 12 21.1 C10.3 21.1 8.9 19.9 8.9 18.2 C8.9 16.8 9.7 15 12 12.8 Z"
            fill="var(--c)"
            opacity="0.82"
          />
        </g>
        <path d={FLAME_D} fill="none" stroke="url(#{uid}_mfstroke)" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" />
      </svg>
      <span class="mini-ice-num rnum">{num}</span>
    </div>

    <svg viewBox="0 0 {MW} {MH}" width={MW} height={MH} class="mini-svg-front" aria-hidden="true">
      <g clip-path="url(#{uid}_mc)">
        <polygon points="8,2 44,2 22,50 -2,50" fill="rgba(255,255,255,{dark ? 0.22 : 0.44})" />
        <path d="M 10,6 L {MW - 18},6" stroke="#ffffff" stroke-width="1.8" stroke-linecap="round" opacity={dark ? 0.65 : 0.92} />
        <path d="M 8,14 L 15,20 L 12,26" fill="none" stroke="#ffffff" stroke-width="0.9" opacity="0.72" stroke-linecap="round" />
        <path d="M {MW - 9},38 L {MW - 17},33" fill="none" stroke="#ffffff" stroke-width="0.9" opacity="0.68" stroke-linecap="round" />
      </g>
      <path d={miniPath} fill="none" stroke={miniRim} stroke-width="1.35" stroke-linejoin="round" />
    </svg>
  </div>
{/if}

<style>
  .ice-cube {
    position: relative;
    width: var(--iw, 228px);
    height: 118px;
    user-select: none;
    transform-style: preserve-3d;
    transform: rotateY(calc(var(--mx, 0) * 5deg)) rotateX(calc(var(--my, 0) * -4deg));
    transition: transform 220ms var(--e-soft);
  }
  .ice-caustic {
    position: absolute;
    left: 50%;
    bottom: -4px;
    width: 88%;
    height: 20px;
    transform: translateX(-50%);
    pointer-events: none;
    z-index: 0;
    border-radius: 50%;
    background:
      radial-gradient(ellipse 52% 55% at 48% 45%, color-mix(in srgb, var(--ice-hi) 72%, transparent), transparent 72%),
      radial-gradient(ellipse 84% 72% at 50% 60%, rgba(2, 114, 182, 0.28), transparent 76%);
    filter: blur(2px);
  }
  :global(#stage[data-theme='dark']) .ice-caustic {
    background:
      radial-gradient(ellipse 50% 55% at 48% 45%, rgba(125, 211, 252, 0.44), transparent 70%),
      radial-gradient(ellipse 88% 72% at 50% 62%, rgba(0, 0, 0, 0.72), transparent 78%);
  }

  .ice-svg-back,
  .ice-svg-front {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    overflow: visible;
    pointer-events: none;
  }
  .ice-svg-back { z-index: 1; }
  .ice-svg-front { z-index: 4; }

  .ice-parallax-back {
    transform: translate(calc(var(--mx, 0) * -4.5px), calc(var(--my, 0) * -3px));
    transition: transform 240ms ease-out;
  }
  .ice-glint-track {
    transform: translateX(calc(var(--mx, 0) * 18px));
    transition: transform 220ms ease-out;
  }
  .ice-sheen-sweep {
    animation: glacierSheen 6.2s ease-in-out infinite;
  }

  .ice-cavity {
    position: absolute;
    inset: 12px 16px 16px 16px;
    z-index: 2;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    pointer-events: none;
  }
  .ice-flame-cell {
    position: relative;
    display: grid;
    place-items: center;
    flex: none;
  }
  .ice-ember-pulse {
    animation: emberRest 3.6s ease-in-out infinite;
  }
  .ice-num {
    display: block;
    font-size: var(--nfs, 84px);
    line-height: 1;
    font-weight: 800;
    letter-spacing: -0.035em;
    font-variant-numeric: tabular-nums;
    background: linear-gradient(
      172deg,
      color-mix(in srgb, #0284c7 34%, var(--ci)) 0%,
      color-mix(in srgb, var(--ci) 84%, #0369a1) 48%,
      var(--ci) 100%
    );
    -webkit-background-clip: text;
    background-clip: text;
    color: transparent;
    filter:
      drop-shadow(0 1px 0 rgba(255, 255, 255, 0.72))
      drop-shadow(0 3px 5px rgba(2, 74, 128, 0.22));
    transform: translate(calc(var(--mx, 0) * -1.8px), calc(var(--my, 0) * -1.2px));
    transition: transform 220ms ease-out;
  }
  :global(#stage[data-theme='dark']) .ice-num {
    background: linear-gradient(
      172deg,
      #ffffff 4%,
      color-mix(in srgb, var(--ice-hi) 68%, var(--g1)) 42%,
      color-mix(in srgb, var(--v1) 76%, #7dd3fc) 100%
    );
    -webkit-background-clip: text;
    background-clip: text;
    filter:
      drop-shadow(0 0 12px rgba(125, 211, 252, 0.35))
      drop-shadow(0 3px 6px rgba(0, 0, 0, 0.45));
  }

  .cold-mist {
    position: absolute;
    bottom: 6px;
    width: var(--mw, 46px);
    height: 16px;
    border-radius: 50%;
    pointer-events: none;
    z-index: 3;
    background: radial-gradient(ellipse at 50% 50%, rgba(255, 255, 255, 0.65), rgba(186, 230, 253, 0.28) 55%, transparent 78%);
    filter: blur(4px);
    opacity: 0;
    animation: coldSink var(--md, 4.6s) ease-in-out var(--mdl, 0s) infinite;
  }
  :global(#stage[data-theme='dark']) .cold-mist {
    background: radial-gradient(ellipse at 50% 50%, rgba(186, 230, 253, 0.32), rgba(56, 189, 248, 0.14) 55%, transparent 78%);
  }

  .ice-star {
    transform-box: fill-box;
    transform-origin: center;
    animation: starGlint 3.8s ease-in-out var(--dl, 0s) infinite;
  }
  .ice-cube.calm .ice-ember-pulse,
  .ice-cube.calm .ice-star {
    animation: none;
  }

  /* Mini bloque para Inicio */
  .mini-ice-cube {
    position: relative;
    width: var(--miw, 102px);
    height: 52px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex: none;
  }
  .mini-svg-back {
    position: absolute;
    inset: 0;
    z-index: 1;
    overflow: visible;
    pointer-events: none;
  }
  .mini-svg-front {
    position: absolute;
    inset: 0;
    z-index: 3;
    overflow: visible;
    pointer-events: none;
  }
  .mini-ice-inner {
    position: relative;
    z-index: 2;
    display: inline-flex;
    align-items: center;
    gap: 3px;
    padding: 0 6px;
  }
  .mini-ice-num {
    display: block;
    font-size: var(--mnfs, 36px);
    line-height: 1;
    font-weight: 800;
    letter-spacing: -0.035em;
    font-variant-numeric: tabular-nums;
    background: linear-gradient(170deg, color-mix(in srgb, #0284c7 36%, var(--ci)), var(--ci));
    -webkit-background-clip: text;
    background-clip: text;
    color: transparent;
    filter: drop-shadow(0 1px 0 rgba(255, 255, 255, 0.72));
  }
  :global(#stage[data-theme='dark']) .mini-ice-num {
    background: linear-gradient(
      170deg,
      #ffffff 8%,
      color-mix(in srgb, var(--ice-hi) 62%, color-mix(in srgb, var(--c) 44%, white)) 48%,
      color-mix(in srgb, var(--c) 76%, #7dd3fc)
    );
    -webkit-background-clip: text;
    background-clip: text;
    filter: drop-shadow(0 0 8px rgba(125, 211, 252, 0.35));
  }

  @keyframes glacierSheen {
    0%, 58% { transform: translateX(-115%); opacity: 0; }
    66% { opacity: 1; }
    92% { transform: translateX(145%); opacity: 0.9; }
    100% { transform: translateX(160%); opacity: 0; }
  }
  @keyframes coldSink {
    0% { opacity: 0; transform: translate(0, 0) scale(0.75); }
    24% { opacity: 0.72; }
    100% { opacity: 0; transform: translate(var(--mx-d, 8px), 24px) scale(1.25); }
  }
  @keyframes starGlint {
    0%, 100% { opacity: 0.35; transform: scale(0.72) rotate(0deg); }
    50% { opacity: 1; transform: scale(1.18) rotate(12deg); }
  }
  @keyframes emberRest {
    0%, 100% { opacity: 0.68; }
    50% { opacity: 1; }
  }
  @media (prefers-reduced-motion: reduce) {
    .ice-sheen-sweep,
    .cold-mist,
    .ice-star,
    .ice-ember-pulse {
      animation: none !important;
    }
  }
</style>
