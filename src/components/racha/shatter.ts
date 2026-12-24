// Física ligera de fractura y deshielo en <canvas> cuando se cumple la meta en un día navideño.

export function triggerIceShatter(canvas: HTMLCanvasElement | undefined | null, dark: boolean) {
  if (!canvas) return;
  const ctx = canvas.getContext('2d');
  if (!ctx) return;

  const W = (canvas.width = 340);
  const H = (canvas.height = 260);
  const cx = W / 2;
  const cy = H / 2;

  const shards: Array<{
    x: number;
    y: number;
    vx: number;
    vy: number;
    rot: number;
    vr: number;
    pts: Array<[number, number]>;
    life: number;
    decay: number;
    tint: string;
  }> = [];

  for (let i = 0; i < 30; i++) {
    const ang = (Math.PI * 2 * i) / 30 + (Math.random() - 0.5) * 0.45;
    const spd = 2.6 + Math.random() * 5.6;
    const sz = 4 + Math.random() * 11;
    const pts: Array<[number, number]> = [];
    const sides = 3 + Math.floor(Math.random() * 2);
    for (let s = 0; s < sides; s++) {
      const a = (Math.PI * 2 * s) / sides + (Math.random() - 0.5) * 0.4;
      const r = sz * (0.65 + Math.random() * 0.45);
      pts.push([Math.cos(a) * r, Math.sin(a) * r]);
    }
    shards.push({
      x: cx + (Math.random() - 0.5) * 140,
      y: cy + (Math.random() - 0.5) * 58,
      vx: Math.cos(ang) * spd,
      vy: Math.sin(ang) * spd - 2.4,
      rot: Math.random() * Math.PI * 2,
      vr: (Math.random() - 0.5) * 0.24,
      pts,
      life: 1,
      decay: 0.018 + Math.random() * 0.014,
      tint: i % 3 === 0 ? '#ffffff' : i % 3 === 1 ? '#bae6fd' : '#38bdf8',
    });
  }

  const motes: Array<{
    x: number;
    y: number;
    vx: number;
    vy: number;
    r: number;
    life: number;
    decay: number;
  }> = [];

  for (let i = 0; i < 22; i++) {
    const ang = Math.random() * Math.PI * 2;
    const spd = 1.2 + Math.random() * 4.2;
    motes.push({
      x: cx + (Math.random() - 0.5) * 160,
      y: cy + (Math.random() - 0.5) * 64,
      vx: Math.cos(ang) * spd,
      vy: Math.sin(ang) * spd - 1.5,
      r: 1.5 + Math.random() * 2.4,
      life: 1,
      decay: 0.022 + Math.random() * 0.018,
    });
  }

  let flash = 0.65;
  function step() {
    if (!ctx) return;
    ctx.clearRect(0, 0, W, H);
    let alive = false;

    if (flash > 0.01) {
      alive = true;
      const grad = ctx.createRadialGradient(cx, cy, 4, cx, cy, 118);
      grad.addColorStop(0, `rgba(255,255,255,${flash})`);
      grad.addColorStop(0.55, `rgba(125,211,252,${flash * 0.5})`);
      grad.addColorStop(1, 'rgba(125,211,252,0)');
      ctx.fillStyle = grad;
      ctx.fillRect(0, 0, W, H);
      flash *= 0.84;
    }

    for (const s of shards) {
      if (s.life <= 0) continue;
      alive = true;
      s.x += s.vx;
      s.y += s.vy;
      s.vy += 0.22;
      s.vx *= 0.985;
      s.rot += s.vr;
      s.life -= s.decay;

      ctx.save();
      ctx.translate(s.x, s.y);
      ctx.rotate(s.rot);
      ctx.globalAlpha = Math.max(0, s.life);
      ctx.beginPath();
      ctx.moveTo(s.pts[0][0], s.pts[0][1]);
      for (let k = 1; k < s.pts.length; k++) ctx.lineTo(s.pts[k][0], s.pts[k][1]);
      ctx.closePath();
      ctx.fillStyle = s.tint;
      ctx.fill();
      ctx.strokeStyle = dark ? 'rgba(255,255,255,0.85)' : 'rgba(2,132,199,0.55)';
      ctx.lineWidth = 1;
      ctx.stroke();
      ctx.restore();
    }

    for (const m of motes) {
      if (m.life <= 0) continue;
      alive = true;
      m.x += m.vx;
      m.y += m.vy;
      m.vy += 0.08;
      m.life -= m.decay;
      ctx.save();
      ctx.globalAlpha = Math.max(0, m.life);
      ctx.fillStyle = '#ffffff';
      ctx.shadowColor = '#38bdf8';
      ctx.shadowBlur = 6;
      ctx.beginPath();
      ctx.arc(m.x, m.y, m.r, 0, Math.PI * 2);
      ctx.fill();
      ctx.restore();
    }

    if (alive) requestAnimationFrame(step);
    else ctx.clearRect(0, 0, W, H);
  }

  requestAnimationFrame(step);
}
