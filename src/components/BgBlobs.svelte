<script lang="ts">
  // Dibuja las 9 manchas de fondo en un único <canvas> a 1/4 de resolución (320×180 = 225 KB):
  // sustituye 18 capas DOM animadas + doble búfer dentro de scale(4), evitando el límite de capas
  // de WebView2 en 4K (128+ capas) y el salto de color al cambiar de foco rápido.
  import { onMount, untrack } from 'svelte';
  import { blobSpecs } from '../lib/bg';
  import { bl, lerpH } from '../lib/atmos';
  import { IS_TABLET } from '../lib/backend';

  let {
    h1,
    h2,
    dur = 700,
    dark = false,
    paused = false,
  }: {
    h1: number;
    h2: number;
    dur?: number;
    dark?: boolean;
    paused?: boolean;
  } = $props();

  const W = 320;
  const H = 180;
  const SPECS = blobSpecs();
  // Ruido determinista ligero (sin animación) para eliminar banding de gradientes en teles 4K/OLED.
  const DITHER = new Int8Array(W * H);
  for (let i = 0; i < DITHER.length; i++) {
    const x = i % W;
    const y = (i / W) | 0;
    DITHER[i] = (((x * 37 + y * 17) ^ (x * y)) & 7) - 3;
  }

  let canvas: HTMLCanvasElement | undefined;
  let cachedCtx: CanvasRenderingContext2D | null = null;
  let curH1 = untrack(() => h1);
  let curH2 = untrack(() => h2);
  let fromH1 = curH1;
  let fromH2 = curH2;
  let toH1 = curH1;
  let toH2 = curH2;
  let trStart = 0;
  let trDur = 0;
  let lastDraw = 0;
  let rafId = 0;

  function hexToRgb(hex: string): [number, number, number] {
    const n = parseInt(hex.slice(1), 16);
    return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
  }

  function renderFrame(now: number) {
    if (!canvas) return;
    if (!cachedCtx) cachedCtx = canvas.getContext('2d', { willReadFrequently: !IS_TABLET });
    const ctx = cachedCtx;
    if (!ctx) return;

    if (trDur > 0) {
      const p = Math.min(1, (now - trStart) / trDur);
      const ease = 1 - Math.pow(1 - p, 3);
      curH1 = lerpH(fromH1, toH1, ease);
      curH2 = lerpH(fromH2, toH2, ease);
      if (p >= 1) {
        curH1 = toH1;
        curH2 = toH2;
        trDur = 0;
      }
    } else {
      curH1 = toH1;
      curH2 = toH2;
    }

    const mid = lerpH(curH1, curH2, 0.5);
    const cols: [number, number, number][] = [
      hexToRgb(bl(curH1)),
      hexToRgb(bl(curH2)),
      hexToRgb(bl(mid)),
    ];
    const alpha = dark ? 0.38 : 0.55;
    const reduced = IS_TABLET || (typeof window !== 'undefined' && window.matchMedia('(prefers-reduced-motion: reduce)').matches);
    const tSec = reduced ? 0 : now * 0.001;

    ctx.clearRect(0, 0, W, H);
    for (let i = 0; i < SPECS.length; i++) {
      const sp = SPECS[i];
      const [r, g, b] = cols[sp.colorIdx];
      let ease = 0;
      if (!reduced) {
        const cyc = ((tSec + sp.delay) % 52) / 26;
        const u = cyc <= 1 ? cyc : 2 - cyc;
        ease = 0.5 - 0.5 * Math.cos(Math.PI * u);
      }
      const cx = sp.x + sp.size * 0.5 + 15 * ease;
      const cy = sp.y + sp.size * 0.5 - 7.5 * ease;
      const rad = sp.size * 0.5 * (1 + 0.15 * ease);
      const grad = ctx.createRadialGradient(cx, cy, 0, cx, cy, rad);
      grad.addColorStop(0, `rgba(${r},${g},${b},${alpha})`);
      grad.addColorStop(0.5, `rgba(${r},${g},${b},${(alpha * 0.45).toFixed(3)})`);
      grad.addColorStop(1, `rgba(${r},${g},${b},0)`);
      ctx.fillStyle = grad;
      ctx.beginPath();
      ctx.arc(cx, cy, rad, 0, Math.PI * 2);
      ctx.fill();
    }
    if (!IS_TABLET) {
      const img = ctx.getImageData(0, 0, W, H);
      const data = img.data;
      const amp = dark ? 3 : 2;
      for (let i = 0, p = 0; i < DITHER.length; i++, p += 4) {
        if (data[p + 3] < 6) continue;
        const n = DITHER[i] * amp;
        const r = data[p] + n;
        const g = data[p + 1] + n;
        const b = data[p + 2] + n;
        data[p] = r < 0 ? 0 : r > 255 ? 255 : r;
        data[p + 1] = g < 0 ? 0 : g > 255 ? 255 : g;
        data[p + 2] = b < 0 ? 0 : b > 255 ? 255 : b;
      }
      ctx.putImageData(img, 0, 0);
    }
  }

  function isQuiet(): boolean {
    if (paused || IS_TABLET) return true;
    if (typeof document !== 'undefined') {
      if (document.hidden || document.documentElement.classList.contains('quieto')) return true;
      const st = document.getElementById('stage');
      if (st?.classList.contains('moving')) return true;
    }
    if (typeof window !== 'undefined' && window.matchMedia('(prefers-reduced-motion: reduce)').matches) return true;
    return false;
  }

  function tick(now: number) {
    rafId = 0;
    const transitioning = trDur > 0;
    const quiet = isQuiet();
    if (quiet && !transitioning) {
      return;
    }
    // En deriva tranquila (ciclo de 26 s), ~30 fps son indistinguibles y reducen a la mitad las subidas a GPU;
    // durante transiciones de color va a 60 fps completos.
    if (transitioning || now - lastDraw >= 32) {
      lastDraw = now;
      renderFrame(now);
    }
    if (!isQuiet() || trDur > 0) {
      rafId = requestAnimationFrame(tick);
    }
  }

  function kick(immediate = false) {
    if (immediate) renderFrame(performance.now());
    if (!rafId && (!isQuiet() || trDur > 0)) {
      rafId = requestAnimationFrame(tick);
    }
  }

  $effect(() => {
    const nh1 = h1;
    const nh2 = h2;
    const nd = dur;
    if (nh1 === toH1 && nh2 === toH2) return;
    fromH1 = curH1;
    fromH2 = curH2;
    toH1 = nh1;
    toH2 = nh2;
    if (nd <= 0 || isQuiet()) {
      curH1 = nh1;
      curH2 = nh2;
      trDur = 0;
      kick(true);
    } else {
      trStart = performance.now();
      trDur = nd;
      kick(false);
    }
  });

  $effect(() => {
    void dark;
    void paused;
    kick(true);
  });

  onMount(() => {
    kick(true);
    const onVis = () => { if (!document.hidden) kick(true); };
    const mo = new MutationObserver(() => kick(false));
    mo.observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });
    const stage = document.getElementById('stage');
    if (stage) mo.observe(stage, { attributes: true, attributeFilter: ['class'] });
    document.addEventListener('visibilitychange', onVis);
    return () => {
      if (rafId) cancelAnimationFrame(rafId);
      mo.disconnect();
      document.removeEventListener('visibilitychange', onVis);
    };
  });
</script>

<canvas bind:this={canvas} class="bg-blobs-canvas" width={W} height={H} aria-hidden="true"></canvas>
