import { rng } from './rng';

export interface BlobSpec {
  x: number;
  y: number;
  size: number;
  colorIdx: 0 | 1 | 2;
  delay: number;
}

/** Especificación determinista (semilla 42) de las 9 manchas del fondo a 1/4 de resolución (320×180). */
export function blobSpecs(): BlobSpec[] {
  const r = rng(42);
  const out: BlobSpec[] = [];
  for (let i = 0; i < 9; i++) {
    const size = (180 + r() * 260) / 4;
    const x = (r() * 1180 - 100) / 4;
    const y = (r() * 640 - 100) / 4;
    const delay = r() * 20;
    out.push({ x, y, size, colorIdx: (i % 3) as 0 | 1 | 2, delay });
  }
  return out;
}

/** Fondo del mockup: manchas, iconos fantasma y bokeh en capas con semilla fija (42). */
export function buildBackground(): { blobs: string; ghosts: string; bokeh: string } {
  const r = rng(42);
  let blobs = '';
  let ghosts = '';
  let bokeh = '';
  for (let i = 0; i < 9; i++) {
    const s = (180 + r() * 260) / 4;
    const b = (i % 3) + 1;
    blobs += `<div class="blob" style="left:${((r() * 1180 - 100) / 4).toFixed(2)}px;top:${((r() * 640 - 100) / 4).toFixed(2)}px;width:${s.toFixed(2)}px;height:${s.toFixed(2)}px;--b:var(--b${b});animation-delay:-${(r() * 20).toFixed(1)}s"></div>`;
  }
  for (let i = 0; i < 9; i++) {
    const sc = 0.6 + r() * 0.8;
    const g = i % 2 === 0 ? 'var(--bg1,var(--b1))' : 'var(--bg2,var(--b2))';
    ghosts += `<div class="ghost" style="left:${r() * 1200 - 40}px;top:${r() * 660 - 40}px;opacity:${(0.18 + r() * 0.22).toFixed(2)};transform:scale(${sc.toFixed(2)}) rotate(${(r() * 16 - 8).toFixed(1)}deg);--g:${g}"><i></i></div>`;
  }
  for (let i = 0; i < 14; i++) {
    const s = 10 + r() * 34;
    bokeh += `<div class="bokeh" style="left:${r() * 1280}px;top:${r() * 720}px;width:${s}px;height:${s}px;background:radial-gradient(circle at 35% 35%,rgba(255,255,255,.95),rgba(255,255,255,.25) 60%,rgba(255,255,255,0) 72%);opacity:${(0.5 + r() * 0.5).toFixed(2)}"></div>`;
  }
  return { blobs, ghosts, bokeh };
}
