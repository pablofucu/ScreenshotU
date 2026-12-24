<script lang="ts">
  // Nieve ambiental ligera en <canvas> (plano trasero o delantero sutil) para la tregua navideña (20 dic – 7 ene).
  let {
    plane = 'back',
    dark = false,
    paused = false,
    height = 720,
  }: {
    plane?: 'back' | 'front';
    dark?: boolean;
    paused?: boolean;
    height?: number;
  } = $props();

  let canvas: HTMLCanvasElement | undefined = $state();

  $effect(() => {
    const el = canvas;
    if (!el) return;
    if (paused) return;
    if (typeof window !== 'undefined' && window.matchMedia('(prefers-reduced-motion: reduce)').matches) return;

    const ctx = el.getContext('2d');
    if (!ctx) return;

    const W = 1280;
    const H = height;
    el.width = W;
    el.height = H;

    const isFront = plane === 'front';
    const count = isFront ? 7 : 28;
    const flakes = Array.from({ length: count }, () => ({
      x: Math.random() * W,
      y: Math.random() * H,
      r: isFront ? 2.4 + Math.random() * 1.8 : 1.5 + Math.random() * 2.1,
      vy: isFront ? 0.34 + Math.random() * 0.36 : 0.22 + Math.random() * 0.32,
      amp: 0.22 + Math.random() * 0.38,
      phase: Math.random() * Math.PI * 2,
      freq: 0.008 + Math.random() * 0.01,
      alpha: isFront ? 0.44 + Math.random() * 0.28 : 0.4 + Math.random() * 0.38,
    }));

    let t = 0;
    let raf = 0;
    let alive = true;

    function loop() {
      if (!alive || !ctx) return;
      ctx.clearRect(0, 0, W, H);
      t++;
      for (const f of flakes) {
        f.y += f.vy;
        f.x += Math.sin(t * f.freq + f.phase) * f.amp;
        if (f.y > H + 10) {
          f.y = -10;
          f.x = Math.random() * W;
        }
        if (f.x < -10) f.x = W + 10;
        if (f.x > W + 10) f.x = -10;

        ctx.save();
        ctx.globalAlpha = dark ? f.alpha * 0.85 : f.alpha;
        ctx.shadowColor = dark ? 'rgba(186,230,253,0.55)' : 'rgba(14,165,233,0.36)';
        ctx.shadowBlur = f.r * 2.2;
        ctx.fillStyle = dark ? '#e0f2fe' : '#ffffff';
        ctx.beginPath();
        ctx.arc(f.x, f.y, f.r, 0, Math.PI * 2);
        ctx.fill();
        ctx.restore();
      }
      raf = requestAnimationFrame(loop);
    }

    raf = requestAnimationFrame(loop);
    return () => {
      alive = false;
      cancelAnimationFrame(raf);
      ctx.clearRect(0, 0, W, H);
    };
  });
</script>

<canvas class="snow-canvas" class:front={plane === 'front'} bind:this={canvas} aria-hidden="true"></canvas>

<style>
  .snow-canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
    z-index: 1;
  }
  .snow-canvas.front {
    z-index: 18;
  }
</style>
