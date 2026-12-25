// Biblioteca simulada para desarrollo en navegador (sin Tauri). El arte procede del mockup aprobado.
import { hash, rng } from './rng';
import type {
  Achievement, AchievementSummary, AchievementsOverview, ConsoleTime, GameDetection, AccentInfo, AudioOutput, Backend, BackendEvent, Config, FrameGenPref, GameFgOverview, GameSource, HardwareSummary, HiddenEntry, Library, NewReleaseInput, OptiPackagesStatus, PairedDevice, Platform, PreFlightReport, Collection, ReleaseCandidate, ReleaseDate, ReleaseDiscoverResult, ReleaseItem, ReleaseRefreshResult, Shot, SortMode, Swatch, Title, UpdateReleaseInput,
} from './types';
import { normalizeHex } from './oklch';



function scene(ctx: CanvasRenderingContext2D, w: number, h: number, seed: number, hue: number, vn: boolean, hud: boolean){
  const r=rng(seed), night=r()<.3;
  const g=ctx.createLinearGradient(0,0,0,h);
  g.addColorStop(0, night?`hsl(${hue+220},45%,14%)`:`hsl(${hue},68%,${60+r()*14}%)`);
  g.addColorStop(1, night?`hsl(${hue+260},50%,32%)`:`hsl(${hue+35},85%,87%)`);
  ctx.fillStyle=g;ctx.fillRect(0,0,w,h);
  if(night){ctx.fillStyle='rgba(255,255,255,.8)';for(let i=0;i<70;i++){const s=r()*1.6*w/600+.4;ctx.fillRect(r()*w,r()*h*.55,s,s)}}
  const sx=w*(.15+.7*r()), sy=h*(.16+.22*r()), sr=Math.min(w,h)*(.07+.07*r());
  ctx.save();ctx.shadowColor=night?'rgba(255,250,210,.7)':`hsla(${hue+40},100%,95%,.9)`;ctx.shadowBlur=sr*1.6;
  ctx.fillStyle=night?'#f4f1d0':`hsla(${hue+40},100%,95%,.95)`;ctx.beginPath();ctx.arc(sx,sy,sr,0,7);ctx.fill();ctx.restore();
  const city=r()<.3;
  for(let L=0;L<4;L++){
    const base=h*(.46+.14*L);
    ctx.fillStyle=night?`hsl(${hue+230},28%,${24-L*5}%)`:`hsl(${hue+L*14},${30+L*9}%,${62-L*12}%)`;
    ctx.beginPath();ctx.moveTo(0,h);
    if(city&&L===2){let x=0;while(x<w){const bw=w*(.03+.05*r()),bh=h*(.08+.22*r());ctx.lineTo(x,base-bh);ctx.lineTo(x+bw,base-bh);x+=bw}ctx.lineTo(w,h);ctx.fill();
      ctx.fillStyle=night?'rgba(255,220,140,.75)':'rgba(255,255,255,.35)';for(let i=0;i<120;i++){ctx.fillRect(r()*w,base-r()*h*.25,w/260+1,h/180+1)}continue}
    const steps=5+Math.floor(r()*6);
    for(let i=0;i<=steps;i++){const x=w*i/steps, y=base-r()*h*(.12+.08*(3-L));ctx.lineTo(x,y)}
    ctx.lineTo(w,h);ctx.closePath();ctx.fill();
    if(L<2){const fg=ctx.createLinearGradient(0,base-h*.1,0,base+h*.12);fg.addColorStop(0,'rgba(255,255,255,0)');fg.addColorStop(1,night?'rgba(120,130,190,.12)':'rgba(255,255,255,.28)');ctx.fillStyle=fg;ctx.fillRect(0,base-h*.1,w,h*.25)}
  }
  const u=w/640;
  if(vn){
    ctx.fillStyle=`hsla(${hue+180},30%,${night?70:22}%,.82)`;
    const cx=w*(.35+.3*r());ctx.beginPath();ctx.arc(cx,h*.36,h*.12,0,7);ctx.fill();
    ctx.beginPath();ctx.moveTo(cx-h*.26,h);ctx.quadraticCurveTo(cx-h*.24,h*.52,cx,h*.5);ctx.quadraticCurveTo(cx+h*.24,h*.52,cx+h*.26,h);ctx.fill();
    ctx.fillStyle='rgba(18,20,38,.72)';rr(ctx,w*.04,h*.7,w*.92,h*.26,14*u);ctx.fill();ctx.strokeStyle='rgba(255,255,255,.55)';ctx.lineWidth=2*u;ctx.stroke();
    ctx.fillStyle=`hsl(${hue},65%,58%)`;rr(ctx,w*.06,h*.655,w*.18,h*.075,8*u);ctx.fill();
    ctx.fillStyle='rgba(255,255,255,.82)';[.82,.6].forEach((lw,i)=>{rr(ctx,w*.08,h*(.78+i*.075),w*lw*.82*(0.7+r()*.3),h*.03,6*u);ctx.fill()});
  } else if(hud){
    ctx.fillStyle='rgba(0,0,0,.35)';rr(ctx,18*u,16*u,170*u,16*u,8*u);ctx.fill();
    ctx.fillStyle='#E8384F';rr(ctx,20*u,18*u,(80+r()*80)*u,12*u,6*u);ctx.fill();
    ctx.fillStyle='rgba(0,0,0,.35)';rr(ctx,18*u,38*u,120*u,10*u,5*u);ctx.fill();
    ctx.fillStyle='#3BB54A';rr(ctx,19*u,39*u,(40+r()*70)*u,8*u,4*u);ctx.fill();
    ctx.strokeStyle='rgba(255,255,255,.7)';ctx.lineWidth=3*u;ctx.fillStyle='rgba(0,0,0,.3)';ctx.beginPath();ctx.arc(w-58*u,h-58*u,38*u,0,7);ctx.fill();ctx.stroke();
  }
}
function rr(ctx: CanvasRenderingContext2D, x: number, y: number, w: number, h: number, r: number){ctx.beginPath();ctx.moveTo(x+r,y);ctx.arcTo(x+w,y,x+w,y+h,r);ctx.arcTo(x+w,y+h,x,y+h,r);ctx.arcTo(x,y+h,x,y,r);ctx.arcTo(x,y,x+w,y,r);ctx.closePath()}

const MOCK_PLATS = [
  { id: 'pc', name: 'Juegos PC', folder: 'PC', accent: 4, icon: 'pc', vn: false, res: ['2560×1440', '3840×2160', '1920×1080'],
    titles: ['Elden Ring', 'Cyberpunk 2077', 'Hades II', 'Hollow Knight', "Baldur's Gate 3", 'Stardew Valley', 'Celeste', 'Disco Elysium', 'Red Dead Redemption 2', 'The Witcher 3', 'Outer Wilds', 'Sekiro', 'Hi-Fi Rush', 'Balatro'] },
  { id: 'switch', name: 'Juegos Switch', folder: 'Switch', accent: 0, icon: 'switch', vn: false, res: ['1920×1080', '1280×720'],
    titles: ['Zelda: Tears of the Kingdom', 'Super Mario Odyssey', 'Xenoblade Chronicles 3', 'Animal Crossing', 'Metroid Dread', 'Splatoon 3', 'Fire Emblem Engage', 'Kirby y la tierra olvidada'] },
  { id: 'vn', name: 'Novelas visuales', folder: 'Novelas visuales', accent: 6, icon: 'vn', vn: true, res: ['1920×1080', '1280×720'],
    titles: ['Steins;Gate', 'Clannad', 'Danganronpa', 'Doki Doki Literature Club', 'Ace Attorney', 'Fate/stay night', '999', 'Umineko'] },
];

// Juegos añadidos sin capturas todavía.
const EXTRA_PC = ['Hades', 'Vampire Survivors', 'Dave the Diver'];
const NOT_LAUNCHABLE = new Set(['pc|Sekiro', 'pc|Hi-Fi Rush', 'pc|Balatro', 'switch|Splatoon 3', 'vn|Umineko', 'vn|999', 'vn|Fate/stay night']);
// Casos de arte para probar la ficha: sin hero (se usa la portada borrosa) y sin logo (nombre en texto).
const NO_HERO = new Set(['pc|Hollow Knight', 'pc|Hi-Fi Rush', 'vn|Clannad']);
const NO_LOGO = new Set(['pc|Hades II', 'pc|Hi-Fi Rush', 'switch|Metroid Dread']);
const EMULATOR = 'Ryujinx';
const MANUAL = new Set(['Stardew Valley', 'Steins;Gate', 'Clannad']);
const AGO_H: Record<string, number> = { 'Elden Ring': 3, 'Hades II': 30, 'Zelda: Tears of the Kingdom': 27, 'Steins;Gate': 80, Hades: 200 };
const NOW = Date.UTC(2026, 9, 14, 18, 0);
// Años que se retrasan las capturas de algunos juegos, para que las colecciones tengan una línea de tiempo con años distintos.
const YEAR_BACK: Record<string, number> = {
  'Hollow Knight': 9, Celeste: 8, 'Outer Wilds': 7, 'Disco Elysium': 5, 'Metroid Dread': 5, 'Zelda: Tears of the Kingdom': 3,
  "Baldur's Gate 3": 3, 'The Witcher 3': 11, 'Elden Ring': 4, 'Cyberpunk 2077': 6, 'Steins;Gate': 10, Clannad: 12, Danganronpa: 9,
  'Doki Doki Literature Club': 8, 'Ace Attorney': 6, 'Hades II': 1,
};

function gameInfo(pid: string, name: string): { src: GameSource | null } {
  if (NOT_LAUNCHABLE.has(pid + '|' + name)) return { src: null };
  if (pid === 'switch') return { src: 'emulator' };
  if (MANUAL.has(name)) return { src: 'manual' };
  return { src: pid === 'vn' ? null : 'manual' };
}

interface MockTitleMeta { hue: number; vn: boolean }
const meta = new Map<string, MockTitleMeta>(); // "pid|titulo" -> datos de arte

/** Paleta simulada: los tonos con los que `scene()` pinta cielo, horizonte y noche, normalizados como hace el núcleo en Rust. */
function hslHex(h: number, s: number, l: number): string {
  const a = (s / 100) * Math.min(l / 100, 1 - l / 100);
  const f = (n: number) => {
    const k = (n + h / 30) % 12;
    const c = l / 100 - a * Math.max(-1, Math.min(k - 3, 9 - k, 1));
    return Math.round(c * 255).toString(16).padStart(2, '0');
  };
  return `#${f(0)}${f(8)}${f(4)}`;
}
function mockAccent(hue: number): AccentInfo {
  const out: Swatch[] = [];
  const seen: number[] = [];
  for (const h of [hue, hue + 35, hue + 220, hue + 120, hue + 300]) {
    const n = normalizeHex(hslHex(((h % 360) + 360) % 360, 68, 58));
    if (!n) continue;
    const hh = ((h % 360) + 360) % 360;
    if (seen.some((x) => Math.min(Math.abs(x - hh), 360 - Math.abs(x - hh)) < 24)) continue;
    seen.push(hh);
    out.push(n);
  }
  return { accent: out[0], palette: out };
}
/** Juego sin color en su arte: el acento cae al arcoíris. */
const NO_ACCENT = new Set(['pc|Balatro']);

/** Partidas simuladas: rachas de juego por la tarde-noche repartidas en los últimos meses, hasta `last`. */
function mockPlays(r: () => number, played: number, last: number | null): Array<[number, number]> {
  if (played <= 0) return [];
  const out: Array<[number, number]> = [];
  const end = last ?? NOW - Math.floor(r() * 60) * 864e5;
  const span = Math.floor(40 + r() * 200);
  let left = played * 1000;
  for (let d = 0; d < span && left > 0; d++) {
    // Temporadas: unas semanas con mucho juego y otras sin nada.
    if (r() > (Math.sin(d / 9 + played) > 0 ? 0.7 : 0.15)) continue;
    const day = new Date(end - d * 864e5);
    day.setHours(d === 0 ? new Date(end).getHours() : 16 + Math.floor(r() * 6), Math.floor(r() * 60), 0, 0);
    const len = Math.min(left, (20 + Math.floor(r() * 160)) * 60000);
    out.push([day.getTime(), day.getTime() + len]);
    left -= len;
  }
  return out.sort((a, b) => a[0] - b[0]);
}
function weekFromPlays(plays: Array<[number, number]>): number[] {
  const t0 = new Date(NOW); t0.setHours(0, 0, 0, 0);
  return Array.from({ length: 7 }, (_, i) => {
    const a = t0.getTime() - (6 - i) * 864e5, b = a + 864e5;
    return Math.round(plays.reduce((s, p) => s + Math.max(0, Math.min(p[1], b) - Math.max(p[0], a)), 0) / 60000);
  });
}

function mockTitle(p: (typeof MOCK_PLATS)[number], name: string, withShots: boolean): Title {
  const r = rng(hash(p.id + name));
  const n = withShots ? 12 + Math.floor(r() * 44) : 0;
  let d = Date.UTC(2026, 9, 12) - Math.floor(r() * 40) * 864e5 - (YEAR_BACK[name] ?? 0) * 365 * 864e5;
  const shots: Shot[] = [];
  for (let i = 0; i < n; i++) {
    const res = p.res[Math.floor(r() * p.res.length)];
    const [w, h] = res.split('×').map(Number);
    shots.push({ path: `mock://${p.id}/${name}/${i}`, mtime: d, date: d, width: w, height: h });
    d -= Math.floor((0.2 + r() * 4) * 864e5) + Math.floor(r() * 86400) * 1000;
  }
  meta.set(p.id + '|' + name, { hue: Math.floor(r() * 360), vn: p.vn });
  const { src } = gameInfo(p.id, name);
  const ago = AGO_H[name];
  const played = src && ago !== undefined ? 3600 * (5 + Math.floor(r() * 150)) + Math.floor(r() * 3600) : src && r() < 0.5 ? Math.floor(r() * 40 * 3600) : 0;
  const lastPlayed = src && ago !== undefined ? NOW - ago * 3600e3 : null;
  const plays = mockPlays(r, played, lastPlayed);
  // Algo de historia del año anterior (para probar el resumen anual y su comparación).
  if (played > 0 && r() < 0.7) {
    const r2 = rng(hash(p.id + name + 'prev'));
    plays.unshift(...mockPlays(r2, 3600 * (4 + Math.floor(r2() * 60)), Date.UTC(2025, 10, 28 - Math.floor(r2() * 40), 20)));
  }
  const week = weekFromPlays(plays);
  const key = p.id + '|' + name;
  const hue = meta.get(key)!.hue;
  const gid = src ? `mock:${p.id}:${name}` : null;
  const con = consoleMock(key);
  return {
    id: gid ?? `${p.id}/${name.replace(/:/g, ' -').toLowerCase()}`, hidden: false, accentOverride: null, sortMode: null,
    accent: NO_ACCENT.has(key) ? null : mockAccent(hue),
    name, cover: `mock://${p.id}/${name}/cover`, shots,
    hero: NO_HERO.has(key) ? null : `mock://${p.id}/${name}/hero`,
    logo: NO_LOGO.has(key) ? null : `mock://${p.id}/${name}/logo`,
    launcher: src === 'emulator' ? EMULATOR : null,
    sessions: plays.length,
    firstPlayed: plays[0]?.[0] ?? null,
    week, plays,
    folder: name.replace(/:/g, ' -'), dir: `D:\\Capturas\\${p.folder}\\${name.replace(/:/g, ' -')}`, hasFolder: withShots,
    gameId: gid, source: src, launchable: !!src, removable: src === 'manual' || src === 'emulator',
    lastPlayed: lastPlayed ?? plays.at(-1)?.[0] ?? null,
    playSeconds: plays.reduce((a, p) => a + Math.round((p[1] - p[0]) / 1000), 0),
    // Tiempo de la consola ya sumado, como hace el núcleo (`apply_console`): total, sesiones (un día = una) y semana.
    ...(con ? {
      console: con,
      playSeconds: plays.reduce((a, p) => a + Math.round((p[1] - p[0]) / 1000), 0) + con.seconds,
      sessions: plays.length + con.days.length,
      week: week.map((v, i) => v + (con.days.find(([d]) => d === mockDay(6 - i))?.[1] ?? 0)),
      lastPlayed: Math.max(lastPlayed ?? plays.at(-1)?.[0] ?? 0, con.lastPlayed ?? 0),
    } : {}),
  };
}

/** Inicio del día local de hace `n` días. */
function mockDay(n: number): number { const d = new Date(NOW); d.setHours(0, 0, 0, 0); d.setDate(d.getDate() - n); return d.getTime(); }
/** Juego de Switch con tiempo de la consola (cuenta de Nintendo): minutos por día, sin partidas. */
function consoleMock(key: string): ConsoleTime | null {
  if (key !== 'switch|Splatoon 3') return null;
  const days: Array<[number, number]> = [[mockDay(40), 95], [mockDay(12), 60], [mockDay(5), 45], [mockDay(3), 80], [mockDay(1), 35]];
  return { seconds: days.reduce((a, [, m]) => a + m * 60, 0) + 42 * 3600, firstPlayed: mockDay(300), lastPlayed: mockDay(1) + 21 * 3600e3, days, source: 'history' };
}

const byRecent = (a: Title, b: Title) =>
  (b.lastPlayed ?? -Infinity) - (a.lastPlayed ?? -Infinity) ||
  (b.shots[0]?.date ?? -Infinity) - (a.shots[0]?.date ?? -Infinity) ||
  a.name.localeCompare(b.name);

function buildLibrary(): Library {
  const platforms: Platform[] = MOCK_PLATS.map((p) => {
    const titles: Title[] = p.titles.map((name) => mockTitle(p, name, true));
    if (p.id === 'pc') for (const name of EXTRA_PC) titles.push(mockTitle(p, name, false));
    titles.sort(byRecent);
    return { id: p.id, name: p.name, folder: p.folder, accent: p.accent, icon: p.icon, titles };
  });
  return { platforms, hidden: [] };
}

function cv(w: number, h: number) { const c = document.createElement('canvas'); c.width = w; c.height = h; return c; }

function drawCover(pid: string, name: string): string {
  const m = meta.get(pid + '|' + name)!;
  const c = cv(300, 400), x = c.getContext('2d')!;
  scene(x, 300, 400, hash(name) + 7, m.hue, m.vn, false);
  const g = x.createLinearGradient(0, 220, 0, 400); g.addColorStop(0, 'rgba(0,0,0,0)'); g.addColorStop(1, 'rgba(0,0,0,.72)'); x.fillStyle = g; x.fillRect(0, 200, 300, 200);
  x.fillStyle = '#fff'; x.textBaseline = 'alphabetic'; let size = 40; x.font = `800 ${size}px "M PLUS Rounded 1c", sans-serif`;
  const words = name.split(' '); let lines: string[] = [], line = '';
  const wrap = () => { lines = []; line = ''; for (const wd of words) { const t = line ? line + ' ' + wd : wd; if (x.measureText(t).width > 260 && line) { lines.push(line); line = wd; } else line = t; } lines.push(line); };
  wrap(); while ((lines.length > 3 || lines.some((l) => x.measureText(l).width > 264)) && size > 20) { size -= 2; x.font = `800 ${size}px "M PLUS Rounded 1c", sans-serif`; wrap(); }
  x.shadowColor = 'rgba(0,0,0,.5)'; x.shadowBlur = 8;
  lines.forEach((l, i) => x.fillText(l, 20, 380 - (lines.length - 1 - i) * size * 1.08));
  return c.toDataURL('image/jpeg', 0.86);
}

function drawHero(pid: string, name: string): string {
  const m = meta.get(pid + '|' + name)!;
  const c = cv(1280, 413);
  scene(c.getContext('2d')!, 1280, 413, hash(name) + 11, m.hue, m.vn, false);
  return c.toDataURL('image/jpeg', 0.86);
}

/** Logo generado: PNG transparente con el nombre en trazo oscuro y relleno claro (no es arte de ningún juego real). */
function drawLogo(pid: string, name: string): string {
  const m = meta.get(pid + '|' + name)!;
  const c = cv(560, 160), x = c.getContext('2d')!;
  let size = 76; x.font = `italic 800 ${size}px "M PLUS Rounded 1c", sans-serif`;
  while (x.measureText(name).width > 520 && size > 24) { size -= 2; x.font = `italic 800 ${size}px "M PLUS Rounded 1c", sans-serif`; }
  x.textBaseline = 'middle'; x.lineJoin = 'round';
  x.strokeStyle = `hsl(${m.hue},60%,16%)`; x.lineWidth = size * 0.2; x.strokeText(name, 20, 80);
  const g = x.createLinearGradient(0, 40, 0, 120); g.addColorStop(0, '#fff'); g.addColorStop(1, `hsl(${m.hue},80%,82%)`);
  x.fillStyle = g; x.fillText(name, 20, 80);
  return c.toDataURL('image/png');
}

function drawShot(pid: string, name: string, idx: number, big: boolean): string {
  const m = meta.get(pid + '|' + name)!;
  const w = big ? 1280 : 384, h = big ? 720 : 216, c = cv(w, h);
  scene(c.getContext('2d')!, w, h, hash(`${pid}|${name}|${idx}`), m.hue + ((idx * 17) % 50) - 25, m.vn, idx % 3 !== 1);
  return c.toDataURL('image/jpeg', big ? 0.9 : 0.82);
}

function parse(path: string): { pid: string; name: string; idx: number | 'cover' | 'hero' | 'logo' } {
  const [pid, ...rest] = path.slice('mock://'.length).split('/');
  const last = rest.pop()!;
  return { pid, name: rest.join('/'), idx: last === 'cover' || last === 'hero' || last === 'logo' ? last : Number(last) };
}

/** Estados de ejemplo para «Mi lista» en el navegador (solo la primera vez; luego manda lo guardado). */
function mockStates(lib: Library): Record<string, { status: string; finishedMs?: number; rating?: number; listPos?: number; statusMs: number }> {
  const out: Record<string, { status: string; finishedMs?: number; rating?: number; listPos?: number; statusMs: number }> = {};
  const idOf = (pid: string, name: string) => lib.platforms.find((p) => p.id === pid)?.titles.find((t) => t.name === name)?.id;
  const put = (pid: string, name: string, v: Omit<(typeof out)[string], 'statusMs'>, ago = 2) => { const id = idOf(pid, name); if (id) out[id] = { ...v, statusMs: NOW - ago * 864e5 }; };
  const d = (y: number, m: number, day: number) => Date.UTC(y, m - 1, day, 12);
  for (const n of ['Elden Ring', 'Hades II', 'Hollow Knight']) put('pc', n, { status: 'playing' });
  ['Disco Elysium', "Baldur's Gate 3", 'Outer Wilds', 'Sekiro'].forEach((n, i) => put('pc', n, { status: 'pending', listPos: i + 1 }));
  put('pc', 'Celeste', { status: 'finished', finishedMs: d(2026, 8, 14), rating: 5 });
  put('pc', 'Stardew Valley', { status: 'finished', finishedMs: d(2026, 3, 2), rating: 4 });
  put('pc', 'Balatro', { status: 'finished', finishedMs: d(2026, 9, 30), rating: 3 });
  put('pc', 'The Witcher 3', { status: 'finished', finishedMs: d(2025, 11, 20), rating: 5 });
  put('pc', 'Red Dead Redemption 2', { status: 'finished', finishedMs: d(2025, 6, 1) });
  put('pc', 'Hi-Fi Rush', { status: 'finished', finishedMs: d(2024, 6, 21), rating: 4 });
  put('pc', 'Dave the Diver', { status: 'finished' });
  put('pc', 'Cyberpunk 2077', { status: 'dropped' });
  // Para ver todas las franjas de «Mi lista»: jugando desde hace 40, 84 y 200 días, y otro abandonado.
  put('pc', 'Sekiro', { status: 'playing' }, 200);
  put('pc', 'Outer Wilds', { status: 'playing' }, 84);
  put('pc', 'Disco Elysium', { status: 'playing' }, 40);
  put('pc', 'Hades', { status: 'dropped' }, 120);
  put('switch', 'Zelda: Tears of the Kingdom', { status: 'playing' });
  put('switch', 'Xenoblade Chronicles 3', { status: 'pending', listPos: 5 });
  put('switch', 'Metroid Dread', { status: 'finished', finishedMs: d(2024, 10, 15), rating: 5 });
  put('switch', 'Animal Crossing', { status: 'finished', finishedMs: d(2024, 3, 20), rating: 3 });
  put('switch', 'Kirby y la tierra olvidada', { status: 'finished', finishedMs: d(2025, 4, 12), rating: 4 });
  put('switch', 'Super Mario Odyssey', { status: 'finished', finishedMs: d(2026, 5, 9), rating: 4 });
  // Varios terminados en el mismo mes y en las tres categorías, para ver Terminados con una biblioteca de verdad.
  put('switch', 'Splatoon 3', { status: 'finished', finishedMs: d(2026, 5, 22), rating: 3 });
  put('switch', 'Fire Emblem Engage', { status: 'finished', finishedMs: d(2026, 8, 3), rating: 4 });
  put('pc', 'Hollow Knight', { status: 'finished', finishedMs: d(2026, 8, 27), rating: 5 });
  put('pc', 'Vampire Survivors', { status: 'finished', finishedMs: d(2026, 8, 9) });
  for (const [n, m, day] of [['Steins;Gate', 2, 10], ['Clannad', 2, 25], ['Danganronpa', 6, 4], ['Doki Doki Literature Club', 6, 7], ['Ace Attorney', 6, 18], ['999', 10, 1]] as const)
    put('vn', n, { status: 'finished', finishedMs: d(2026, m, day), rating: 4 });
  return out;
}

/** Colecciones de ejemplo: dos sagas antiguas sin categoría (una mezcla categorías, para ver cómo se divide) y dos ya convertidas. */
function seedCollections(lib: Library): Collection[] {
  const id = (pid: string, name: string) => lib.platforms.find((p) => p.id === pid)?.titles.find((t) => t.name === name)?.id;
  const ids = (pid: string, names: string[]) => names.map((n) => id(pid, n)).filter((x): x is string => !!x);
  return [
    { id: 's-mezcla', name: 'Aventuras', members: [...ids('pc', ['Hollow Knight', 'Celeste', 'Outer Wilds', 'Disco Elysium']), ...ids('switch', ['Metroid Dread', 'Zelda: Tears of the Kingdom']), 'steam:fuera-de-la-biblioteca'], platform: null, color: null },
    { id: 's-hades', name: 'Hades', members: ids('pc', ['Hades', 'Hades II']), platform: null, color: null },
    { id: 'c-vn', name: 'Novelas clásicas', members: ids('vn', ['Steins;Gate', 'Clannad', 'Danganronpa', 'Doki Doki Literature Club', 'Ace Attorney']), platform: 'vn', color: 3 },
    { id: 'c-rpg', name: 'RPG', members: ids('pc', ["Baldur's Gate 3", 'The Witcher 3', 'Elden Ring', 'Cyberpunk 2077']), platform: 'pc', color: null },
  ];
}

/** Réplica en TypeScript de `visor_core::sagas::convert_legacy` (en el navegador no hay núcleo en Rust). */
function convertLegacy(list: Collection[], platformOf: Record<string, string>): Collection[] {
  const used = new Set(list.map((c) => c.id));
  const out: Collection[] = [];
  for (const s of list) {
    if (s.platform) { out.push(s); continue; }
    const cats: Array<[string, number]> = [];
    for (const m of s.members) {
      const p = platformOf[m];
      if (!p) continue;
      const c = cats.find((x) => x[0] === p);
      if (c) c[1]++; else cats.push([p, 1]);
    }
    if (!cats.length) { out.push(s); continue; }
    cats.sort((a, b) => b[1] - a[1]);
    const main = cats[0][0];
    out.push({ ...s, platform: main, members: s.members.filter((m) => !platformOf[m] || platformOf[m] === main) });
    cats.slice(1).forEach(([plat], n) => {
      let nid = `${s.id}-${n + 2}`;
      while (used.has(nid)) nid += 'x';
      used.add(nid);
      out.push({ id: nid, name: s.name, members: s.members.filter((m) => platformOf[m] === plat), platform: plat, color: s.color });
    });
  }
  return out;
}

const LS = 'visor.mock.config';
let pickN = 0;
function store(): Storage | null { try { return window.localStorage; } catch { return null; } }

export async function mockBackend(): Promise<Backend> {
  try { await Promise.race([document.fonts.load('800 40px "M PLUS Rounded 1c"'), new Promise((r) => setTimeout(r, 1500))]); } catch {}
  const q = new URLSearchParams(location.search);
  const base: Config = { root: 'mock://biblioteca', achievementsCardVariant: 1, titlesView: 'grid', shotsView: 'grid', shotsOrder: 'recent', accentMode: 'art', accentFixed: 4, sound: false, uiHaptics: 'normal', padSpeaker: true,
    platforms: MOCK_PLATS.map((p) => ({ id: p.id, name: p.name, folder: p.folder, accent: p.accent, icon: p.icon })),
    captureHotkey: 'F12', captureCombo: 'back+rb', captureMouse: '', captureMagpie: 'scaled', captureSound: true, capturePeek: true, captureOnlyGames: true, captureRumble: true, magpieExe: '', magpieBackend: 'sidecar', readerMode: 'auto', showHidden: false,
    sgdbKey: q.has('sgdb') ? 'mock' : '', sgdbAuto: true, aiProvider: 'gemini', geminiKey: '', geminiModel: 'gemini-3.8-flash', geminiAutoFallback: true, geminiModels: [], deepseekKey: '', deepseekModel: 'deepseek-chat',
    ankiUrl: 'http://127.0.0.1:8765', ankiDeck: 'Japonés::Novelas', ankiModel: '', ankiStyle: 'limpio', ankiAutostart: true, ankiExe: '', recordHotkey: 'F9', audioCombo: 'start+rb', audioHotkey: '', overlayHotkey: 'F24', overlayCombo: 'off', overlayMouse: '', overlayHoldForce: true, overlayHoldMs: 1500, overlayPause: true, autoBackup: true, openOnCursor: false, keepInTray: false, savesAuto: true, savesPrelaunchSync: true, savesDir: '', goalVn: 60, goalJvn: 30, goalPc: 60, goalSwitch: 30, goalHist: {}, remoteEnabled: true, remotePort: 8787, remoteToken: '', remoteId: '', startWithWindows: false, streamHideCursor: true, titlesOrder: {}, titlesZoom: 0, collectionsStyle: 'aurora', motionStyle: 'cristal', listStalled: true, listStalledDays: 30, nintendoMinMinutes: 60, nintendoAlbumAuto: false, nintendoAlbumAck: false, listStalledAction: 'ask', listAutoPlay: true, inputMouse: true, inputKeys: false, playtimeIgnoreSuspend: true, playtimeIdleMinutes: 30, gameMode: { enabled: true, stopWallpaper: true, boostGame: true, relaunchClosed: true, rules: {}, disabledGames: [] }, ankiMap: { word: 'Word', reading: 'WordReading', meaning: 'PrimaryDefinition', sentence: 'Sentence', translation: 'SentenceTranslation', shot: 'Picture', audio: 'SentenceAudio' } };
  let cfg: Config = base;
  let mockDeviceName = 'Sobremesa de Pablo';
  const mockRemoteInfo = () => {
    const on = cfg.remoteEnabled;
    return { enabled: on, running: on, port: cfg.remotePort, addresses: on ? ['192.168.1.20', '100.88.14.7'] : [], id: 'mock', name: mockDeviceName, link: '', qr: '', error: null };
  };
  const ago = (h: number) => Date.now() - h * 3600_000;
  const mockDevices: PairedDevice[] = [
    { id: 'd1', name: 'Tablet de Pablo', kind: 'tablet', createdMs: ago(900), lastSeenMs: ago(2), appVersion: '2.0.2', api: 2, revoked: false, apolloId: 'uuid-1' },
    { id: 'd2', name: 'Portátil del salón', kind: 'pc', createdMs: ago(500), lastSeenMs: ago(26), appVersion: '2.0.2', api: 2, revoked: false, apolloId: null },
    { id: 'd3', name: 'Tablet de Lucía', kind: 'tablet', createdMs: ago(2000), lastSeenMs: ago(290), appVersion: '2.0.1', api: 2, revoked: false, apolloId: 'uuid-3' },
  ];
  try { const s = store()?.getItem(LS); if (s) cfg = { ...base, ...JSON.parse(s) }; } catch {}
  if (q.has('empty')) cfg = { ...cfg, root: null };
  if (q.get('view') === 'carousel') cfg = { ...cfg, titlesView: 'carousel' };
  if (q.get('style') === 'multi' || q.get('style') === 'aurora') cfg = { ...cfg, collectionsStyle: q.get('style') as Config['collectionsStyle'] };
  if (q.get('motion') === 'burbuja') cfg = { ...cfg, motionStyle: 'burbuja' };
  const lib = buildLibrary();
  const mockFgPrefs: Record<string, FrameGenPref> = {};
  const mockOptiManifests: Record<string, GameFgOverview['manifest']> = {};
  let mockOptiPackages: OptiPackagesStatus = { optiscaler: null, optipatcher: null, compatUpdatedMs: null, compatEntries: 7, packagesDir: 'C:\\Mock\\packages' };
  const mockHw = (): HardwareSummary => ({
    windowsBuild: 26100,
    hagsEnabled: false,
    monitorCount: 2,
    targetMonitor: { device: '\\\\.\\DISPLAY1', width: 3840, height: 2160, refreshHz: 120, hdrActive: true, vrrSupported: true, primary: true },
    primaryGpu: { index: 0, name: 'NVIDIA GeForce RTX 3070', vendor: 'nvidia', vendorId: 0x10DE, dedicatedVramBytes: 8 * 1024 * 1024 * 1024, luidLow: 1, luidHigh: 0 },
    gpus: [{ index: 0, name: 'NVIDIA GeForce RTX 3070', vendor: 'nvidia', vendorId: 0x10DE, dedicatedVramBytes: 8 * 1024 * 1024 * 1024, luidLow: 1, luidHigh: 0 }],
    dualGpuCapable: false,
  });
  const mockDownloadOpti = (includePatcher = false): OptiPackagesStatus => {
    mockOptiPackages = {
      ...mockOptiPackages,
      optiscaler: { version: 'v0.7.9', sha256: 'e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855', assetName: 'OptiScaler_v0.7.9.zip', dir: 'C:\\Mock\\packages\\optiscaler\\v0.7.9', installedMs: Date.now(), sizeBytes: 4_800_000 },
      optipatcher: includePatcher ? { version: 'v0.3.2', sha256: 'a1b2c3d4', assetName: 'OptiPatcher_v0.3.2.zip', dir: 'C:\\Mock\\packages\\optipatcher\\v0.3.2', installedMs: Date.now(), sizeBytes: 420_000 } : mockOptiPackages.optipatcher,
      compatUpdatedMs: Date.now(),
    };
    return mockOptiPackages;
  };
  const mockInstallOpti = (id: string) => {
    if (!mockOptiPackages.optiscaler) mockDownloadOpti(false);
    const manifest = {
      targetDir: 'C:\\Games\\Mock\\Binaries\\Win64',
      optiscalerVersion: mockOptiPackages.optiscaler!.version,
      optipatcherVersion: null,
      injectionDllName: 'dxgi.dll',
      launchArgsAdded: [],
      files: [{ relativePath: 'dxgi.dll', sha256: 'abc' }, { relativePath: 'OptiScaler.ini', sha256: 'def' }],
      originalBackups: [],
      installedMs: Date.now(),
    };
    mockOptiManifests[id] = manifest;
    return { manifest, iniVerified: true, warnings: [] };
  };
  let mockOuts: AudioOutput[] = [{ id: "a", name: "Altavoces (Realtek Audio)", short: "Altavoces", default: true }, { id: "b", name: "Auriculares (USB Headset)", short: "Auriculares", default: false }, { id: "c", name: "LG ULTRAGEAR (NVIDIA)", short: "LG ULTRAGEAR", default: false }];
  let emit: ((e: BackendEvent) => void) | undefined;
  const cache = new Map<string, string>();
  let favs: string[] = [];
  try { favs = JSON.parse(store()?.getItem('visor.mock.favs') ?? '[]'); } catch {}
  // Datos del usuario (en el navegador, en localStorage): ocultos y preferencias por juego.
  const load = <T,>(k: string, d: T): T => { try { const v = store()?.getItem(k); return v ? JSON.parse(v) : d; } catch { return d; } };
  const save = (k: string, v: unknown) => { try { store()?.setItem(k, JSON.stringify(v)); } catch {} };
  const mockCoverData = (title: string, c1: string, c2: string) => {
    const safe = title.replace(/[<>&]/g, '');
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 300 450"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop stop-color="${c1}"/><stop offset="1" stop-color="${c2}"/></linearGradient></defs><rect width="300" height="450" fill="url(#g)"/><circle cx="220" cy="110" r="88" fill="#fff" opacity=".18"/><circle cx="70" cy="360" r="110" fill="#000" opacity=".12"/><rect x="0" y="300" width="300" height="150" fill="rgba(0,0,0,.38)"/><text x="20" y="405" font-size="26" font-weight="800" font-family="sans-serif" fill="#fff">${safe.slice(0, 18)}</text></svg>`;
    return 'data:image/svg+xml,' + encodeURIComponent(svg);
  };
  const mockShotData = (label: string, c1: string, c2: string) => {
    const safe = label.replace(/[<>&]/g, '');
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 640 360"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop stop-color="${c1}"/><stop offset="1" stop-color="${c2}"/></linearGradient></defs><rect width="640" height="360" fill="url(#g)"/><path d="M0 260 Q160 190 340 245 T640 215 L640 360 L0 360Z" fill="rgba(0,0,0,.22)"/><text x="32" y="325" font-size="24" font-weight="800" font-family="sans-serif" fill="rgba(255,255,255,.92)">${safe}</text></svg>`;
    return 'data:image/svg+xml,' + encodeURIComponent(svg);
  };
  const mockSeedReleases = (): ReleaseItem[] => {
    const now = new Date();
    const y = now.getFullYear();
    const m = now.getMonth() + 1;
    const dToday = now.getDate();
    const maxD = new Date(y, m, 0).getDate();
    const daySoon = Math.min(maxD, dToday + 4);
    const dayPast = Math.max(1, dToday - 2);
    const dayShared = Math.min(maxD, dToday + 12 <= maxD ? dToday + 12 : Math.max(1, dToday - 5));
    const nm = m === 12 ? 1 : m + 1;
    const ny = m === 12 ? y + 1 : y;
    const ts = Date.now();
    return [
      {
        id: 1, title: 'Echoes of Astral', cat: 'pc', year: y, month: m, day: daySoon, manualDate: false,
        prevYear: null, prevMonth: null, prevDay: null, shiftedAtMs: null,
        source: 'steam', extId: 'demo-1',
        coverUrl: mockCoverData('Echoes of Astral', '#E8384F', '#F27A1A'), coverLocal: null,
        screenshots: [mockShotData('Paisaje orbital', '#3F63E0', '#00A0D8'), mockShotData('Combate nocturno', '#9A4BD8', '#E8384F')],
        trailerUrl: null, trailerTitle: 'Tráiler oficial',
        summary: 'Aventura de acción y exploración espacial (datos demo).', note: '', lastCheckedMs: ts, addedMs: ts, inWishlist: true, wishPos: 1,
      },
      {
        id: 2, title: 'Hoshi no Shiori', cat: 'jvn', year: y, month: m, day: dayShared, manualDate: false,
        prevYear: null, prevMonth: null, prevDay: null, shiftedAtMs: null,
        source: 'vndb', extId: 'vdemo-2',
        coverUrl: mockCoverData('Hoshi no Shiori', '#3BB54A', '#00A0D8'), coverLocal: null,
        screenshots: [mockShotData('Capítulo I', '#3BB54A', '#16AC96')],
        trailerUrl: null, trailerTitle: null,
        summary: 'Novela visual japonesa ambientada en un observatorio costero (datos demo).', note: '', lastCheckedMs: ts, addedMs: ts, inWishlist: true, wishPos: 1,
      },
      {
        id: 3, title: 'Crimson Relay', cat: 'switch', year: y, month: m, day: dayShared, manualDate: false,
        prevYear: y, prevMonth: m, prevDay: Math.max(1, dayShared - 6), shiftedAtMs: ts,
        source: 'igdb', extId: 'igdemo-3',
        coverUrl: mockCoverData('Crimson Relay', '#2282DC', '#9A4BD8'), coverLocal: null,
        screenshots: [mockShotData('Circuito alpino', '#E8384F', '#F2B807')],
        trailerUrl: null, trailerTitle: null,
        summary: 'Carreras arcade con cambio de fecha detectado (datos demo).', note: '', lastCheckedMs: ts, addedMs: ts, inWishlist: true, wishPos: 1,
      },
      {
        id: 4, title: 'Garden of Glass', cat: 'vn', year: y, month: m, day: dayPast, manualDate: false,
        prevYear: null, prevMonth: null, prevDay: null, shiftedAtMs: null,
        source: 'vndb', extId: 'vdemo-4',
        coverUrl: mockCoverData('Garden of Glass', '#F2B807', '#F27A1A'), coverLocal: null,
        screenshots: [mockShotData('Invernadero', '#F2B807', '#3BB54A')],
        trailerUrl: null, trailerTitle: null,
        summary: 'Ya disponible este mes (datos demo).', note: '', lastCheckedMs: ts, addedMs: ts, inWishlist: true, wishPos: 1,
      },
      {
        id: 5, title: 'Viento de Otoño', cat: 'switch', year: y, month: m, day: null, manualDate: false,
        prevYear: null, prevMonth: null, prevDay: null, shiftedAtMs: null,
        source: 'manual', extId: 'mdemo-5',
        coverUrl: mockCoverData('Viento de Otoño', '#9A4BD8', '#E8384F'), coverLocal: null,
        screenshots: [], trailerUrl: null, trailerTitle: null,
        summary: 'Previsto para este mes sin día exacto (datos demo).', note: '', lastCheckedMs: null, addedMs: ts, inWishlist: true, wishPos: 2,
      },
      {
        id: 6, title: 'Solstice Drift', cat: 'pc', year: ny, month: nm, day: 18, manualDate: false,
        prevYear: null, prevMonth: null, prevDay: null, shiftedAtMs: null,
        source: 'steam', extId: 'demo-6',
        coverUrl: mockCoverData('Solstice Drift', '#00A0D8', '#3F63E0'), coverLocal: null,
        screenshots: [mockShotData('Bahía polar', '#00A0D8', '#1D83DC')],
        trailerUrl: null, trailerTitle: null,
        summary: 'Próximo lanzamiento en el mes siguiente (datos demo).', note: '', lastCheckedMs: ts, addedMs: ts, inWishlist: true, wishPos: 2,
      },
      {
        id: 7, title: 'Proyecto Aurora', cat: 'switch', year: y, month: null, day: null, manualDate: false,
        prevYear: null, prevMonth: null, prevDay: null, shiftedAtMs: null,
        source: 'manual', extId: 'mdemo-7',
        coverUrl: mockCoverData('Proyecto Aurora', '#EE5B32', '#F2B807'), coverLocal: null,
        screenshots: [], trailerUrl: null, trailerTitle: null,
        summary: 'Sin fecha todavía (TBA, datos demo).', note: '', lastCheckedMs: null, addedMs: ts, inWishlist: true, wishPos: 3,
      },
    ];
  };
  const loadMockReleases = (): ReleaseItem[] => {
    const saved = load<ReleaseItem[] | null>('visor.mock.releases', null);
    if (saved) return saved;
    const seed = mockSeedReleases();
    save('visor.mock.releases', seed);
    return seed;
  };
  const mockDiscoverCatalog = (): ReleaseCandidate[] => {
    const y = new Date().getFullYear();
    const m = new Date().getMonth() + 1;
    const nm = m === 12 ? 1 : m + 1;
    const ny = m === 12 ? y + 1 : y;
    return [
      { title: 'Starlight Crossing', cat: 'switch', year: ny, month: nm, day: 21, source: 'igdb', extId: 'disc-1', coverUrl: mockCoverData('Starlight Crossing', '#E8384F', '#9A4BD8'), screenshots: [mockShotData('Estación celeste', '#E8384F', '#3F63E0')], trailerUrl: null, trailerTitle: 'Nintendo Direct', summary: 'Plataformas 3D entre islas flotantes (demo).' },
      { title: 'Paper Harbor', cat: 'switch', year: y, month: null, day: null, source: 'igdb', extId: 'disc-2', coverUrl: mockCoverData('Paper Harbor', '#00A0D8', '#3BB54A'), screenshots: [mockShotData('Puerto de papel', '#00A0D8', '#F2B807')], trailerUrl: null, trailerTitle: 'Nintendo Direct', summary: 'Aventura tranquila en un archipiélago artesanal (demo).' },
      { title: 'Kiri no Machi', cat: 'jvn', year: ny, month: nm, day: 9, source: 'vndb', extId: 'disc-3', coverUrl: mockCoverData('Kiri no Machi', '#3BB54A', '#00A0D8'), screenshots: [mockShotData('Callejón con niebla', '#16AC96', '#3F63E0')], trailerUrl: null, trailerTitle: null, summary: 'Misterio rural japonés sin traducción oficial aún (demo).' },
      { title: 'Amber Chronicle', cat: 'vn', year: y, month: m, day: null, source: 'vndb', extId: 'disc-4', coverUrl: mockCoverData('Amber Chronicle', '#F2B807', '#EE5B32'), screenshots: [mockShotData('Biblioteca', '#F2B807', '#9A4BD8')], trailerUrl: null, trailerTitle: null, summary: 'Novela visual de fantasía y relojería (demo).' },
      { title: 'Neon Foundry', cat: 'pc', year: ny, month: nm, day: 14, source: 'steam', extId: 'disc-5', coverUrl: mockCoverData('Neon Foundry', '#F27A1A', '#E8384F'), screenshots: [mockShotData('Fábrica', '#F27A1A', '#3F63E0')], trailerUrl: null, trailerTitle: 'Reveal Trailer', summary: 'Roguelike táctico industrial (demo).' },
      { title: 'Frost Lantern', cat: 'pc', year: ny, month: nm, day: 28, source: 'steam', extId: 'disc-6', coverUrl: mockCoverData('Frost Lantern', '#3F63E0', '#00A0D8'), screenshots: [mockShotData('Bosque nevado', '#3F63E0', '#9A4BD8')], trailerUrl: null, trailerTitle: 'Teaser', summary: 'Exploración narrativa en el norte (demo).' },
    ];
  };
  let hidden: HiddenEntry[] = load('visor.mock.hidden', []);
  type MockPref = { accent?: string; sort?: string; status?: string; finishedMs?: number; rating?: number; listPos?: number; statusMs?: number; snoozeMs?: number; release?: ReleaseDate };
  const prefs: Record<string, MockPref> = load('visor.mock.prefs', mockStates(lib));
  // Capturas movidas: la copia nueva se dibuja igual que la original.
  const alias = new Map<string, string>();
  let seq = 5000;
  const allTitles = () => lib.platforms.flatMap((p) => p.titles.map((t) => ({ p, t })));
  const urlFor = (path: string, big: boolean) => {
    const k = (big ? 'B' : 's') + path;
    let u = cache.get(k);
    if (!u) {
      const { pid, name, idx } = parse(alias.get(path) ?? path);
      u = idx === 'cover' ? drawCover(pid, name) : idx === 'hero' ? drawHero(pid, name) : idx === 'logo' ? drawLogo(pid, name) : drawShot(pid, name, idx, big);
      cache.set(k, u);
    }
    return u;
  };

  const mockCardVariants = new Map<string, number>();

  function mockAchIcon(symbol: string, bg1: string, bg2: string): string {
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" width="64" height="64"><defs><radialGradient id="g" cx="30%" cy="30%"><stop offset="0%" stop-color="${bg1}"/><stop offset="100%" stop-color="${bg2}"/></radialGradient></defs><rect width="64" height="64" rx="14" fill="url(#g)"/><text x="32" y="42" font-size="28" text-anchor="middle" fill="#ffffff" font-family="sans-serif">${symbol}</text></svg>`;
    return `data:image/svg+xml;utf8,${encodeURIComponent(svg)}`;
  }
  function mockAchIconGray(symbol: string): string {
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" width="64" height="64"><rect width="64" height="64" rx="14" fill="#2a2d36"/><text x="32" y="42" font-size="28" text-anchor="middle" fill="#666c7a" font-family="sans-serif">${symbol}</text></svg>`;
    return `data:image/svg+xml;utf8,${encodeURIComponent(svg)}`;
  }

  const MOCK_ACHIEVEMENTS: Achievement[] = [
    { appId: 'mock_game', apiName: 'ACH_HEART', displayName: 'Corazón de lumen', description: 'Restaura el núcleo del antiguo faro.', hidden: false, earned: true, unlockedAt: Math.floor(Date.now() / 1000 - 3600), icon: mockAchIcon('❤️', '#ff6b8b', '#c81e43'), iconGray: mockAchIconGray('❤️'), source: 'gse' },
    { appId: 'mock_game', apiName: 'ACH_EYE', displayName: 'Ojo de halcón', description: 'Encuentra todas las atalayas de la costa.', hidden: false, earned: true, unlockedAt: Math.floor(Date.now() / 1000 - 86400), icon: mockAchIcon('👁️', '#4facfe', '#00f2fe'), iconGray: mockAchIconGray('👁️'), source: 'gse' },
    { appId: 'mock_game', apiName: 'ACH_LEAF', displayName: 'Vida tranquila', description: 'Descansa en una aldea pesquera al atardecer.', hidden: false, earned: true, unlockedAt: Math.floor(Date.now() / 1000 - 100000), icon: mockAchIcon('🍃', '#43e97b', '#38f9d7'), iconGray: mockAchIconGray('🍃'), source: 'gse' },
    { appId: 'mock_game', apiName: 'ACH_MOON', displayName: 'Noche en vela', description: 'Sobrevive a la tempestad en alta mar.', hidden: false, earned: true, unlockedAt: Math.floor(Date.now() / 1000 - 172800), icon: mockAchIcon('🌙', '#30cfd0', '#330867'), iconGray: mockAchIconGray('🌙'), source: 'gse' },
    { appId: 'mock_game', apiName: 'ACH_CROWN', displayName: 'Leyenda del sur', description: 'Derrota al coloso sumergido.', hidden: false, earned: true, unlockedAt: Math.floor(Date.now() / 1000 - 200000), icon: mockAchIcon('👑', '#f6d365', '#fda085'), iconGray: mockAchIconGray('👑'), source: 'gse' },
    { appId: 'mock_game', apiName: 'ACH_BELL', displayName: 'Melodía olvidada', description: 'Toca las tres campanas sumergidas.', hidden: false, earned: true, unlockedAt: Math.floor(Date.now() / 1000 - 260000), icon: mockAchIcon('🔔', '#ffd200', '#f7971e'), iconGray: mockAchIconGray('🔔'), source: 'gse' },
    { appId: 'mock_game', apiName: 'ACH_SHIELD', displayName: 'Guardiana del faro', description: 'Protege las ascuas durante una noche.', hidden: false, earned: true, unlockedAt: Math.floor(Date.now() / 1000 - 300000), icon: mockAchIcon('🛡️', '#4481eb', '#04befe'), iconGray: mockAchIconGray('🛡️'), source: 'gse' },
    { appId: 'mock_game', apiName: 'ACH_BOLT', displayName: 'Tormenta perfecta', description: 'Navega en plena tormenta eléctrica sin daños.', hidden: false, earned: true, unlockedAt: Math.floor(Date.now() / 1000 - 350000), icon: mockAchIcon('⚡', '#fbc2eb', '#a6c1ee'), iconGray: mockAchIconGray('⚡'), source: 'gse' },
    { appId: 'mock_game', apiName: 'ACH_GEM', displayName: 'Coleccionista', description: 'Consigue 50 esquirlas de ámbar marino.', hidden: false, earned: true, unlockedAt: Math.floor(Date.now() / 1000 - 400000), icon: mockAchIcon('💎', '#00c6fb', '#005bea'), iconGray: mockAchIconGray('💎'), source: 'gse' },
    { appId: 'mock_game', apiName: 'ACH_FEATHER', displayName: 'Sin rumbo', description: 'Sigue el vuelo de una gaviota solitaria.', hidden: false, earned: true, unlockedAt: Math.floor(Date.now() / 1000 - 500000), icon: mockAchIcon('🪶', '#a8edea', '#fed6e3'), iconGray: mockAchIconGray('🪶'), source: 'gse' },
    { appId: 'mock_game', apiName: 'ACH_FISH', displayName: 'Pesca milagrosa', description: 'Atrapa una especie legendaria del abismo.', hidden: false, earned: true, unlockedAt: Math.floor(Date.now() / 1000 - 600000), icon: mockAchIcon('🐟', '#84fab0', '#8fd3f4'), iconGray: mockAchIconGray('🐟'), source: 'gse' },
    { appId: 'mock_game', apiName: 'ACH_MAP', displayName: 'Cartógrafa', description: 'Dibuja el mapa de cinco archipiélagos.', hidden: false, earned: true, unlockedAt: Math.floor(Date.now() / 1000 - 700000), icon: mockAchIcon('🗺️', '#e0c3fc', '#8ec5fc'), iconGray: mockAchIconGray('🗺️'), source: 'gse' },
    { appId: 'mock_game', apiName: 'ACH_COMPASS', displayName: 'Marinera de agua dulce', description: 'Zarpa por primera vez desde el puerto base.', hidden: false, earned: true, unlockedAt: Math.floor(Date.now() / 1000 - 800000), icon: mockAchIcon('🧭', '#f093fb', '#f5576c'), iconGray: mockAchIconGray('🧭'), source: 'gse' },
    { appId: 'mock_game', apiName: 'ACH_FLAME', displayName: 'Primera luz', description: 'Enciende tu primer candil al inicio del viaje.', hidden: false, earned: true, unlockedAt: Math.floor(Date.now() / 1000 - 900000), icon: mockAchIcon('🔥', '#fa709a', '#fee140'), iconGray: mockAchIconGray('🔥'), source: 'gse' },
    { appId: 'mock_game', apiName: 'ACH_ARCH', displayName: 'Archipiélago completo', description: 'Descubre las 40 islas del gran mar.', hidden: false, earned: false, icon: mockAchIcon('🏝️', '#4facfe', '#00f2fe'), iconGray: mockAchIconGray('🏝️') },
    { appId: 'mock_game', apiName: 'ACH_DEEP', displayName: 'Buceo abisal', description: 'Desciende a la fosa más profunda.', hidden: false, earned: false, icon: mockAchIcon('🌊', '#0ba360', '#3cba92'), iconGray: mockAchIconGray('🌊') },
    { appId: 'mock_game', apiName: 'ACH_ANCIENT', displayName: 'Ecos del pasado', description: 'Descifra todas las inscripciones en piedra.', hidden: false, earned: false, icon: mockAchIcon('📜', '#d299c2', '#fef9d7'), iconGray: mockAchIconGray('📜') },
    { appId: 'mock_game', apiName: 'ACH_SPEED', displayName: 'Viento en popa', description: 'Alcanza la velocidad máxima con viento de cola.', hidden: false, earned: false, icon: mockAchIcon('⛵', '#667eea', '#764ba2'), iconGray: mockAchIconGray('⛵') },
    { appId: 'mock_game', apiName: 'ACH_TREASURE', displayName: 'Cofre del rey', description: 'Abre el cofre cerrado con tres llaves de plata.', hidden: false, earned: false, icon: mockAchIcon('🗝️', '#f12711', '#f5af19'), iconGray: mockAchIconGray('🗝️') },
    { appId: 'mock_game', apiName: 'ACH_STARS', displayName: 'Guía estelar', description: 'Oriéntate de noche únicamente con las constelaciones.', hidden: false, earned: false, icon: mockAchIcon('✨', '#b1f4cf', '#9890e3'), iconGray: mockAchIconGray('✨') },
    { appId: 'mock_game', apiName: 'ACH_SECRET1', displayName: 'Logro secreto', description: 'Continúa jugando para desvelar este logro.', hidden: true, earned: false, icon: mockAchIcon('❓', '#434343', '#000000'), iconGray: mockAchIconGray('❓') },
    { appId: 'mock_game', apiName: 'ACH_SECRET2', displayName: 'Logro secreto', description: 'Continúa jugando para desvelar este logro.', hidden: true, earned: false, icon: mockAchIcon('❓', '#434343', '#000000'), iconGray: mockAchIconGray('❓') },
    { appId: 'mock_game', apiName: 'ACH_SECRET3', displayName: 'Logro secreto', description: 'Continúa jugando para desvelar este logro.', hidden: true, earned: false, icon: mockAchIcon('❓', '#434343', '#000000'), iconGray: mockAchIconGray('❓') },
    { appId: 'mock_game', apiName: 'ACH_MASTER', displayName: 'Dueño del horizonte', description: 'Desbloquea todos los logros del juego.', hidden: true, earned: false, icon: mockAchIcon('🏆', '#f6d365', '#fda085'), iconGray: mockAchIconGray('🏆') },
  ];

  function getMockSummary(gameId: string): AchievementSummary {
    const variant = mockCardVariants.get(gameId) ?? 1;
    const unlocked = MOCK_ACHIEVEMENTS.filter((a) => a.earned).length;
    const total = MOCK_ACHIEVEMENTS.length;
    return {
      appId: 'mock_app_123',
      total,
      unlocked,
      pct: Math.round((unlocked / total) * 100),
      variant,
      lastUnlocked: MOCK_ACHIEVEMENTS[0],
      recent: MOCK_ACHIEVEMENTS.filter((a) => a.earned).slice(0, 5),
      nextTarget: MOCK_ACHIEVEMENTS[14],
      weekUnlocked: [0, 1, 0, 0, 2, 2, 1],
      rarityCounts: [10, 2, 2],
    };
  }
  return {
    isTauri: false,
    async getGameAchievements(gameId: string) {
      const pcts = [62, 48, 71, 33, 3.4, 18, 41, 9.8, 27, 55, 22, 66, 84, 91, 2.1, 7.5, 14, 36, 4.2, 11, 29, 1.6, 6.3, 0.9];
      return MOCK_ACHIEVEMENTS.map((a, i) => ({ ...a, rarityPct: pcts[i % pcts.length] }));
    },
    async getAchievementsSummary(gameId: string) { return getMockSummary(gameId); },
    async weekAchievements(fromMs: number, toMs: number) {
      // Unos logros repartidos por el rango, de los primeros juegos con partidas.
      const games = lib.platforms.flatMap((p) => p.titles).filter((t) => t.gameId).slice(0, 3);
      const pcts = [3.4, 41, 0.9, 18, 62];
      return pcts.map((pct, i) => ({
        gameId: games[i % Math.max(1, games.length)]?.gameId ?? 'mock',
        displayName: MOCK_ACHIEVEMENTS[i].displayName,
        icon: MOCK_ACHIEVEMENTS[i].icon ?? null,
        unlockedAt: Math.floor((toMs - ((i + 1) * (toMs - fromMs)) / 6) / 1000),
        pct,
      }));
    },
    async achievementsOverview(): Promise<AchievementsOverview> {
      // Reparto creíble por rareza: pocos legendarios, muchos comunes; lo conseguido se llena desde los comunes.
      const mockLevels = (total: number, unlocked: number): Array<[number, number]> => {
        const share = [0.12, 0.17, 0.21, 0.25];
        const tot = share.map((w) => Math.round(total * w));
        tot.push(Math.max(0, total - tot.reduce((a, b) => a + b, 0)), 0);
        const got = tot.map(() => 0);
        let left = unlocked;
        for (const lv of [4, 3, 2, 1, 0]) { const n = Math.min(tot[lv], Math.ceil(left * (lv === 0 ? 1 : 0.55))); got[lv] = n; left -= n; }
        for (const lv of [4, 3, 2, 1, 0]) { const n = Math.min(tot[lv] - got[lv], left); got[lv] += n; left -= n; }
        return tot.map((t, i) => [got[i], t] as [number, number]);
      };
      const candidates = lib.platforms
        .flatMap((p) => p.titles.map((t) => ({ p, t })))
        .filter(({ t }) => !t.hidden && t.gameId);
      const pcts = [3.4, 48, 71, 33, 0.9, 18, 41, 9.8, 27, 55, 22, 66, 84, 91];
      const earned = MOCK_ACHIEVEMENTS.filter((a) => a.earned);
      const games = candidates.slice(0, 6).map(({ t }, gi) => {
        const total = MOCK_ACHIEVEMENTS.length;
        const unlocked = gi === 1 ? total : Math.max(4, earned.length - gi * 2);
        return {
          gameId: t.gameId!,
          appId: `mock_app_${gi + 1}`,
          total,
          unlocked,
          rareUnlocked: gi === 0 ? 3 : gi === 1 ? 4 : 1,
          levels: mockLevels(total, unlocked),
          lastUnlockedAt: earned[gi % earned.length]?.unlockedAt ?? Math.floor(Date.now() / 1000 - 3600 * (gi + 1)),
        };
      });
      const items = earned.slice(0, 12).map((a, i) => {
        const g = games[i % Math.max(1, games.length)];
        return {
          gameId: g?.gameId ?? 'mock',
          appId: g?.appId ?? 'mock_app_1',
          apiName: a.apiName,
          displayName: a.displayName,
          description: a.description,
          icon: a.icon ?? null,
          unlockedAt: a.unlockedAt ?? Math.floor(Date.now() / 1000 - 3600 * (i + 1)),
          pct: pcts[i % pcts.length],
        };
      });
      return {
        totalUnlocked: games.reduce((s, g) => s + g.unlocked, 0),
        totalAchievements: games.reduce((s, g) => s + g.total, 0),
        completedGames: games.filter((g) => g.unlocked >= g.total).length,
        rareUnlocked: games.reduce((s, g) => s + g.rareUnlocked, 0),
        games,
        recent: [...items].sort((a, b) => b.unlockedAt - a.unlockedAt),
        rarest: [...items].sort((a, b) => (a.pct ?? 100) - (b.pct ?? 100)),
      };
    },
    async setAchievementsCardVariant(gameId: string, variant: number) { mockCardVariants.set(gameId, variant); },
    async getAchievementsCardVariant(gameId: string) { return mockCardVariants.get(gameId) ?? 1; },
    async detectGameSteamworks() { return { group: 2, dllState: 'emulator', callsSteam: true, steamstub: false, hasSettings: true, appId: 'mock_app_123' }; },
    async loadConfig() { return cfg; },
    async saveConfig(c) { cfg = c; try { store()?.setItem(LS, JSON.stringify(c)); } catch {} },
    async learnPad() {},
    async suspendPc() {},
    async pcMac() { return null; },
    async audioOutputs() { return mockOuts; },
    async setAudioOutput(id) {
      mockOuts = mockOuts.map((o) => ({ ...o, default: o.id === id }));
      emit?.({ type: 'audio-outputs', outputs: mockOuts });
      return mockOuts;
    },
    async hotkeySuspend() {},
    async learnKey() {},
    async quickmenuSetContext() {},
    async pickFolder(title) { return title ? 'D:\Juegos' : 'mock://biblioteca'; },
    async scan() {
      await new Promise((r) => setTimeout(r, 150));
      if (!cfg.root || q.has('nolib')) return { platforms: lib.platforms.map((p) => ({ ...p, titles: [] })), hidden: [] };
      const ids = new Set(hidden.map((h) => h.id));
      const platforms = lib.platforms.map((p) => ({
        ...p,
        titles: p.titles
          .map((t) => ({ ...t, shots: [...t.shots], hidden: ids.has(t.id), accentOverride: prefs[t.id]?.accent ?? null, sortMode: (prefs[t.id]?.sort as SortMode | undefined) ?? null, status: (prefs[t.id]?.status as Title['status']) ?? null, finishedMs: prefs[t.id]?.finishedMs ?? null, rating: prefs[t.id]?.rating ?? null, listPos: prefs[t.id]?.listPos ?? null, statusMs: prefs[t.id]?.statusMs ?? null, snoozeMs: prefs[t.id]?.snoozeMs ?? null, release: prefs[t.id]?.release ?? null }))
          .filter((t) => cfg.showHidden || !t.hidden),
      }));
      return { platforms, hidden: [...hidden] };
    },
    thumb(path, signal) {
      return new Promise((resolve, reject) => {
        setTimeout(() => (signal?.aborted ? reject(new DOMException('cancelado', 'AbortError')) : resolve(urlFor(path, false))), 0);
      });
    },
    fullUrl: (path) => urlFor(path, true),
    previewUrl: (path) => urlFor(path, true),
    artUrl: (path) => urlFor(path, true),
    bustArt() {},
    prefetch() {},
    async getFavorites() { return favs; },
    async setFavorite(path, on) {
      favs = favs.filter((p) => p !== path); if (on) favs.push(path);
      try { store()?.setItem('visor.mock.favs', JSON.stringify(favs)); } catch {}
    },
    async toggleFullscreen() { if (document.fullscreenElement) await document.exitFullscreen(); else await document.documentElement.requestFullscreen?.(); },
    async isFullscreen() { return !!document.fullscreenElement; },
    async windowMonitor() { return '1 de 1 · simulado'; },
    async nextMonitor() { return '1 de 1 · simulado'; },
    async exit() { window.close(); },
    async closeMain() { window.close(); },
    async minimizeMain() {},
    async launch(id) {
      // En el navegador solo se simula: se anuncia el inicio y la salida se simula con __visorEmit.
      const t = lib.platforms.flatMap((p) => p.titles).find((x) => x.gameId === id);
      if (t) emit?.({ type: 'game-started', id, name: t.name });
    },
    async goalNotice(_id, at, text, _days, _key, sub = '') {
      // En el navegador no hay ventana sobre el juego: se deja en la consola.
      setTimeout(() => console.info('[aviso sobre el juego]', text, sub), Math.max(0, at - Date.now()));
    },
    async openFolder() {},
    async addGame(g) {
      await new Promise((r) => setTimeout(r, 60));
      const p = MOCK_PLATS.find((x) => x.id === g.platform) ?? MOCK_PLATS[0];
      const plat = lib.platforms.find((x) => x.id === p.id)!;
      const t = mockTitle(p, g.name, false);
      // Con arte propio se ve; sin él, el juego sale sin hero/logo/portada (como una carpeta vacía).
      Object.assign(t, {
        hero: g.hero ? t.hero : null, logo: g.logo ? t.logo : null, cover: g.cover ? t.cover : null,
        accent: g.hero || g.cover ? t.accent : null, hasFolder: g.kind === 'captures' || !!(g.hero || g.logo || g.cover),
      });
      if (g.kind === 'captures') {
        Object.assign(t, { gameId: null, source: null, launchable: false, removable: true, launcher: null, id: `${p.id}/${g.name.toLowerCase()}`, playSeconds: 0, sessions: 0, week: Array(7).fill(0), plays: [], firstPlayed: null });
      } else {
        const src: GameSource = g.kind === 'emulator' ? 'emulator' : 'manual';
        Object.assign(t, { gameId: `mock:${p.id}:${g.name}`, id: `mock:${p.id}:${g.name}`, source: src, launcher: src === 'emulator' ? EMULATOR : null, launchable: true, removable: true });
      }
      plat.titles.push(t);
      plat.titles.sort(byRecent);
      return { notes: [] };
    },
    async scanGamesDir() {
      await new Promise((r) => setTimeout(r, 200));
      const ex = (f: string, ...n: string[]) => n.map((x) => `D:\Juegos\${f}\${x}`);
      return {
        candidates: [
          { folder: 'Portal 2', name: 'Portal 2', exes: ex('Portal 2', 'portal2.exe', 'bin\SDKLauncher.exe') },
          { folder: 'Left 4 Dead 2', name: 'Left 4 Dead 2', exes: ex('Left 4 Dead 2', 'left4dead2.exe') },
          { folder: 'Rocket League', name: 'Rocket League', exes: ex('Rocket League', 'Binaries\Win64\RocketLeague.exe', 'Launcher.exe') },
        ],
        empty: 1, known: 0,
      };
    },
    async setHidden(e, on) {
      hidden = hidden.filter((h) => h.id !== e.id);
      if (on) hidden.push(e);
      save('visor.mock.hidden', hidden);
    },
    async setAccentOverride(id, color) {
      const p = (prefs[id] ??= {});
      if (color) p.accent = color; else delete p.accent;
      if (!p.accent && !p.sort && !p.status && !p.release) delete prefs[id];
      save('visor.mock.prefs', prefs);
    },
    async setSortPref(id, mode) {
      const p = (prefs[id] ??= {});
      if (mode === 'recent') delete p.sort; else p.sort = mode;
      if (!p.accent && !p.sort && !p.status && !p.release) delete prefs[id];
      save('visor.mock.prefs', prefs);
    },
    async setTitleStatus(id, status, finishedMs, rating) {
      const p = (prefs[id] ??= {});
      const nextPos = Math.max(0, ...Object.values(prefs).map((x) => x.listPos ?? 0)) + 1;
      if (status === 'none') { delete p.status; delete p.finishedMs; delete p.rating; delete p.listPos; delete p.snoozeMs; delete p.statusMs; }
      else {
        if (status === 'finished') {
          if (p.status !== 'finished' || !p.finishedMs) p.finishedMs = Date.now();
          if (finishedMs) p.finishedMs = finishedMs;
          if (rating && rating >= 1 && rating <= 5) p.rating = rating; else delete p.rating;
        } else { delete p.finishedMs; delete p.rating; }
        if (status === 'pending') p.listPos ??= nextPos; else delete p.listPos;
        if (p.status !== status) p.statusMs = Date.now();
        delete p.snoozeMs;
        p.status = status;
      }
      if (!p.accent && !p.sort && !p.status && !p.release) delete prefs[id];
      save('visor.mock.prefs', prefs);
    },
    async gameStats() {
      return { runCount: 0, firstPlayedMs: null, activeMs: 0, measuredMs: 0, longestActiveMs: 0, longestActiveAt: null, clicks: 8420, wheel: 312, mouseDist: 12_400_000, keys: 5230, pad: 0, peakCpm: 140, peakKpm: 310, peakPpm: 0 };
    },
    async setReleaseDate(id, d) {
      const p = (prefs[id] ??= {});
      if (d) {
        if (d.year < 1950 || d.year > 2100) throw new Error(`Año de lanzamiento fuera de rango: ${d.year}`);
        p.release = { year: d.year, month: d.month, day: d.month ? d.day : null, auto: false };
      } else delete p.release;
      if (!p.accent && !p.sort && !p.status && !p.release) delete prefs[id];
      save('visor.mock.prefs', prefs);
    },
    async setPendingOrder(ids) {
      ids.forEach((id, i) => { const p = prefs[id]; if (p?.status === 'pending') p.listPos = i + 1; });
      save('visor.mock.prefs', prefs);
    },
    async snoozeStalled(ids) {
      for (const id of ids) if (prefs[id]?.status) prefs[id].snoozeMs = Date.now();
      save('visor.mock.prefs', prefs);
    },
    async pickSaveZip(name) { return 'C:/Usuarios/Mock/' + name; },
    async pickZip() { return 'C:/Usuarios/Mock/visor-copia-simulada.zip'; },
    async backupCreate(dest, media) { await new Promise((r) => setTimeout(r, 600)); return { path: dest, size: media ? 48_300_000 : 1_250_000, mediaFiles: media ? 312 : 0 }; },
    async restorePrepare() { await new Promise((r) => setTimeout(r, 400)); return { dbVersion: 2, size: 1_250_000, hasConfig: true, mediaFiles: 0 }; },
    async restoreCancel() {},
    async restoreApply() { throw 'Reiniciar solo funciona en la aplicación de escritorio (simulado)'; },
    async startupNotices() {
      return q.has('dbfail') ? [{ kind: 'error' as const, message: 'No se pudo abrir la base de datos (visor.db): archivo bloqueado. Esta sesión funciona en memoria y NO se guardará nada. Cierra el visor y revisa el archivo, o restaura una copia de seguridad.' }] : [];
    },
    async setMagpieMode(id, mode) {
      const t = lib.platforms.flatMap((p) => p.titles).find((x) => x.id === id);
      if (t) t.magpieMode = mode;
    },
    async remoteInfo() { return mockRemoteInfo(); },
    async devicesList() { return mockDevices.map((d) => ({ ...d })); },
    async deviceRename(id, name) { const d = mockDevices.find((x) => x.id === id); if (d) d.name = name; },
    async deviceRevoke(id) { const d = mockDevices.find((x) => x.id === id); if (d) d.revoked = true; },
    async setDeviceName(name) { mockDeviceName = name || 'Sobremesa de Pablo'; return mockRemoteInfo(); },
    async pairPending() { return []; },
    async pairApprove() {},
    async pairReject() {},
    async pairTicketNew() {
      return { ticket: 'K7QM-4XTR', expiresMs: Date.now() + 300000, qr: JSON.stringify({ v: 2, app: 'visor-capturas', id: 'mock', name: mockDeviceName, addrs: ['192.168.1.20:' + cfg.remotePort, '100.88.14.7:' + cfg.remotePort], port: cfg.remotePort, ticket: 'K7QM-4XTR' }) };
    },
    async pairTicketCancel() {},
    async hostAddrs() { return cfg.remoteEnabled ? ['192.168.1.20:' + cfg.remotePort, '100.88.14.7:' + cfg.remotePort] : []; },
    async apolloCredsSet() { return { state: 'ok' as const, hasCredentials: true }; },
    async apolloCredsClear() { return { state: 'noCredentials' as const, hasCredentials: false }; },
    async apolloWebState() { return { state: 'noCredentials' as const, hasCredentials: false }; },
    async streamAppStatus() { return { found: true, path: 'C:\Program Files\Apollo\config\apps.json', installed: false, outdated: false }; },
    async streamAppInstall() { return { found: true, path: 'C:\Program Files\Apollo\config\apps.json', installed: true, outdated: false }; },
    async magpieStatus() {
      const ext = cfg.magpieBackend === 'external';
      return { exe: ext ? (cfg.magpieExe || 'C:\\Magpie\\Magpie.exe (simulado)') : 'C:\\Visor\\magpie\\VisorMagpie.exe (simulado)', backend: ext ? 'external' : 'sidecar', running: true, cunny: true };
    },
    async partidaCandidates() {
      return [
        { key: 'qemu-system-x86_64.exe', label: 'Emulador de Android', instances: 1, memoryBytes: 4500 * 1024 * 1024, action: 'lower', custom: false, suggestClose: true },
        { key: 'brave.exe', label: 'Brave', instances: 12, memoryBytes: 1700 * 1024 * 1024, action: 'lower', custom: false, suggestClose: false },
        { key: 'telegram.exe', label: 'Telegram', instances: 1, memoryBytes: 580 * 1024 * 1024, action: 'pause', custom: false, suggestClose: false },
      ];
    },
    async partidaStatus() { return { active: false, wallpaperStopped: false, gameBoosted: false, loweredApps: 0, pausedApps: 0, closedApps: 0, freedMb: 0 }; },
    async windowsGameInfo() { return { gameModeEnabled: false, quietNotifications: false, wallpaperRunning: true }; },
    async openWindowsSetting() {},
    async fgHardwareInfo(): Promise<HardwareSummary> { return mockHw(); },
    async fgGameOverview(id: string): Promise<GameFgOverview> {
      const stored = mockFgPrefs[id];
      const pref: FrameGenPref = stored ?? {
        engine: 'off',
        mode: 'fg2x',
        performanceMode: 'auto',
        fpsCap: { kind: 'auto' },
        advanced: {
          lsDelaySecs: 5, lsFlowScale: null, lsCaptureApi: 'auto', lsQueueTarget: null,
          lsUnlockMultiplier: 2, lsDrawFps: false, lsDualGpuId: null, lsForceBorderless: false,
          optiDll: 'auto', optiFgType: 'auto', optiHudfix: null, optiPatcher: false,
          optiDisableFlipMetering: false, onlineMultiplayer: false, healthMonitor: true,
        },
      };
      const hw = mockHw();
      const manifest = mockOptiManifests[id] ?? null;
      const plan: GameFgOverview['plan'] = pref.engine === 'off'
        ? { backend: 'disabled' }
        : pref.engine === 'losslessScaling' || pref.mode !== 'fg2x'
          ? {
              backend: 'losslessScaling',
              scaling: pref.mode === 'rescue4k' ? { kind: 'ls1', sharpness: 2 } : { kind: 'off' },
              fgMode: pref.mode === 'adaptive' ? { kind: 'adaptive', targetFps: 117 } : { kind: 'fixed', multiplier: pref.mode === 'unlock30_60' ? pref.advanced.lsUnlockMultiplier : 2 },
              flowScale: pref.advanced.lsFlowScale ?? 50,
              performanceMode: pref.performanceMode === 'on' || (pref.performanceMode === 'auto'),
              queueTarget: pref.advanced.lsQueueTarget ?? (pref.mode === 'adaptive' ? 2 : 1),
              captureApi: pref.advanced.lsCaptureApi === 'wgc' ? 'wgc' : 'dxgi',
              gsyncSupport: true, hdrSupport: true, multiDisplay: true, drawFps: pref.advanced.lsDrawFps,
              preferredGpuId: 0, dualGpuActive: false, delaySecs: pref.advanced.lsDelaySecs,
              forceBorderless: pref.advanced.lsForceBorderless,
              fpsCapBase: pref.fpsCap.kind === 'off' ? null : pref.fpsCap.kind === 'manual' ? pref.fpsCap.fps : (pref.mode === 'adaptive' || pref.mode === 'unlock30_60' ? null : 58),
              capHint: 'Monitor 120 Hz (VRR): limita el juego a 58 FPS para mantener headroom.',
              warnings: [],
            }
          : {
              backend: 'optiScaler',
              injectionDir: 'C:\\Games\\Mock\\Binaries\\Win64',
              dllName: pref.advanced.optiDll === 'auto' ? 'dxgi.dll' : `${pref.advanced.optiDll}.dll`,
              fgType: pref.advanced.optiFgType === 'auto' ? 'optiFg' : pref.advanced.optiFgType,
              hudfix: pref.advanced.optiHudfix ?? true,
              loadAsiPlugins: pref.advanced.optiPatcher,
              spoofHags: true, forceReflex: 2,
              disableFlipMetering: pref.advanced.optiDisableFlipMetering,
              framerateLimitFinal: pref.fpsCap.kind === 'off' ? null : pref.fpsCap.kind === 'manual' ? pref.fpsCap.fps : 116,
              warnings: [],
            };
      return {
        pref,
        scan: {
          installDir: 'C:\\Games\\Mock',
          realExePath: 'C:\\Games\\Mock\\Binaries\\Win64\\Mock-Win64-Shipping.exe',
          injectionDir: 'C:\\Games\\Mock\\Binaries\\Win64',
          engine: 'unrealEngine', isGamePass: false, dx12Hint: true,
          upscalers: ['dlss'], antiCheat: [], existingDxgiDll: false,
        },
        plan,
        manifest,
        installHealth: manifest ? { state: 'healthy', missingFiles: [], modifiedFiles: [], iniModified: false, iniIssues: [] } : null,
        compat: {
          status: 'verified', matchedRule: null, recommendedDll: 'dxgi', recommendedFgType: 'optiFg',
          hudfix: true, needsOptipatcher: false,
          notes: 'Compatible por escáner local (DX12 + DLSS, DLL recomendada: dxgi.dll).',
          fromCache: true,
        },
        packages: mockOptiPackages,
        hw,
        lastHealth: null,
        isEmulator: false,
      };
    },
    async fgSetPref(id: string, pref: FrameGenPref) {
      mockFgPrefs[id] = pref;
      if (pref.engine !== 'off') {
        const t = lib.platforms.flatMap((p) => p.titles).find((x) => x.gameId === id || x.id === id);
        if (t) t.magpieMode = 'off';
      }
    },
    async fgPreflightCheck(): Promise<PreFlightReport> {
      return {
        lossless: {
          installed: true,
          install: { exePath: 'C:\\Program Files (x86)\\Steam\\steamapps\\common\\Lossless Scaling\\LosslessScaling.exe', source: 'steam', steamAppId: '993090' },
          settingsPath: 'C:\\Users\\Mock\\AppData\\Local\\Lossless Scaling\\Settings.xml',
          settingsExists: true, running: false, overlayActive: false, visorElevated: false, lsElevated: false,
          uipiBlocked: false, elevatedTaskInstalled: false, dirtyTransaction: false, hasRestorableBackup: true,
          corruptedBackup: null, hotkeyDisplay: 'Shift+U',
        },
        nvapiAvailable: true,
        limiterBackend: 'NVAPI DRS',
        pendingNvapiRestore: false,
        overlayConflicts: [],
        warnings: [],
      };
    },
    async fgLosslessRestoreBackup() {
      return { restored: true, fromBackup: 'Settings.xml.visor-last-backup', corruptedBackupDetected: false, message: 'Settings.xml restaurado correctamente desde el respaldo.' };
    },
    async fgCreateLsTask() {},
    async fgOptiPackagesStatus(): Promise<OptiPackagesStatus> { return mockOptiPackages; },
    async fgOptiDownloadPackages(includePatcher = false): Promise<OptiPackagesStatus> {
      return mockDownloadOpti(includePatcher);
    },
    async fgOptiSyncCompat(): Promise<OptiPackagesStatus> {
      mockOptiPackages = { ...mockOptiPackages, compatUpdatedMs: Date.now(), compatEntries: 7 };
      return mockOptiPackages;
    },
    async fgOptiRemovePackages(): Promise<OptiPackagesStatus> {
      mockOptiPackages = { ...mockOptiPackages, optiscaler: null, optipatcher: null };
      return mockOptiPackages;
    },
    async fgOptiInstall(id: string) { return mockInstallOpti(id); },
    async fgOptiRepair(id: string) { return mockInstallOpti(id); },
    async fgOptiUninstall(id: string) {
      delete mockOptiManifests[id];
      return { removedFiles: ['dxgi.dll', 'OptiScaler.ini'], restoredBackups: [], warnings: [] };
    },
    async getCollections() { return load<Collection[]>('visor.mock.colls', seedCollections(lib)); },
    async saveCollections(list) {
      const clean = list.filter((c) => c.name.trim() && c.members.length).map((c) => ({ ...c, name: c.name.trim(), color: c.color !== null && c.color >= 0 && c.color < 7 ? c.color : null }));
      save('visor.mock.colls', clean);
      return clean;
    },
    async convertCollections(platforms) {
      const list = load<Collection[]>('visor.mock.colls', seedCollections(lib));
      const out = convertLegacy(list, platforms);
      save('visor.mock.colls', out);
      return out;
    },
    async pickImages() {
      pickN++;
      return [
        `C:\\Users\\Mock\\Pictures\\IMG_20260930_19451${pickN}.jpg`,
        `C:\\Users\\Mock\\Pictures\\Pantalla 2026-10-01 12-30-0${pickN}.png`,
        `C:\\Users\\Mock\\Pictures\\sin fecha ${pickN}.webp`,
      ];
    },
    async importShots(dir, paths, onProgress) {
      const hit = allTitles().find(({ t }) => t.dir === dir);
      if (!hit) throw 'Esa carpeta esta fuera de la biblioteca';
      const { p, t } = hit;
      const copied: string[] = [];
      for (let i = 0; i < paths.length; i++) {
        await new Promise((r) => setTimeout(r, 140));
        const nm = paths[i].split(/[\\/]/).pop()!;
        const d = nm.match(/(20\d{2})[-._]?(\d{2})[-._]?(\d{2})/);
        const date = d ? Date.UTC(+d[1], +d[2] - 1, +d[3], 12, 0, 0) : Date.now();
        const path = `mock://${p.id}/${t.name}/${seq++}`;
        t.shots.push({ path, mtime: date, date, width: 1920, height: 1080 });
        copied.push(path);
        onProgress(i + 1, paths.length);
      }
      t.shots.sort((a, b) => b.date - a.date);
      t.hasFolder = true;
      return { copied, skipped: [] };
    },
    async moveShots(paths, targetDir) {
      await new Promise((r) => setTimeout(r, 80));
      const dst = allTitles().find(({ t }) => t.dir === targetDir);
      if (!dst) throw 'Solo se pueden mover archivos dentro de la biblioteca';
      const moved: Array<[string, string]> = [];
      for (const old of paths) {
        const src = allTitles().find(({ t }) => t.shots.some((s) => s.path === old));
        if (!src || src.t === dst.t) continue;
        const sh = src.t.shots.find((s) => s.path === old)!;
        src.t.shots = src.t.shots.filter((s) => s.path !== old);
        const path = `mock://${dst.p.id}/${dst.t.name}/${seq++}`;
        alias.set(path, alias.get(old) ?? old);
        dst.t.shots.push({ ...sh, path });
        dst.t.hasFolder = true;
        if (favs.includes(old)) favs = favs.map((f) => (f === old ? path : f));
        moved.push([old, path]);
      }
      for (const { t } of allTitles()) t.shots.sort((a, b) => b.date - a.date);
      save('visor.mock.favs', favs);
      return { moved, failed: [] };
    },
    async trashShots(paths) {
      await new Promise((r) => setTimeout(r, 80));
      const dead = new Set(paths);
      for (const { t } of allTitles()) t.shots = t.shots.filter((s) => !dead.has(s.path));
      favs = favs.filter((f) => !dead.has(f));
      save('visor.mock.favs', favs);
      return { trashed: paths, failed: [] };
    },
    async reveal() {},
    onFilesDropped(cb) {
      (window as unknown as { __visorDrop?: (p: string[]) => void }).__visorDrop = cb;
    },
    async removeGame(id) {
      for (const p of lib.platforms) p.titles = p.titles.filter((t) => t.gameId !== id);
    },
    async setGamePaths() {},
    async setGameLaunch({ viaSteam }) { return viaSteam ? 'Lanzamiento por Steam activado' : 'Ejecutable actualizado'; },
    async moveGamePlatform(id, platform) {
      const to = lib.platforms.find((p) => p.id === platform);
      for (const p of lib.platforms) {
        const t = p.titles.find((x) => x.gameId === id);
        if (t && to && p !== to) { p.titles = p.titles.filter((x) => x !== t); to.titles.push(t); }
      }
    },
    async pickFile(kind) {
      if (kind === 'image') return 'C:\\Users\\Mock\\Pictures\\arte.png';
      return kind === 'exe' ? 'C:\\Juegos\\Mi_Juego\\mi_juego.exe' : 'D:\\ROMs\\Super Mario Odyssey.nsp';
    },
    async releasesList(): Promise<ReleaseItem[]> {
      return loadMockReleases();
    },
    async releasesAdd(input: NewReleaseInput): Promise<ReleaseItem> {
      const list = loadMockReleases();
      const existing = list.find((x) => x.source === input.source && x.extId === input.extId && input.source !== 'manual');
      const now = Date.now();
      const item: ReleaseItem = {
        id: existing ? existing.id : Math.max(0, ...list.map((x) => x.id)) + 1,
        title: input.title,
        cat: input.cat,
        year: input.year,
        month: input.month,
        day: input.day,
        manualDate: !!input.manualDate,
        prevYear: existing?.prevYear ?? null,
        prevMonth: existing?.prevMonth ?? null,
        prevDay: existing?.prevDay ?? null,
        shiftedAtMs: existing?.shiftedAtMs ?? null,
        source: input.source,
        extId: input.extId,
        coverUrl: input.coverUrl,
        coverLocal: null,
        screenshots: input.screenshots ?? [],
        trailerUrl: input.trailerUrl ?? null,
        trailerTitle: input.trailerTitle ?? null,
        summary: input.summary ?? '',
        note: input.note ?? '',
        lastCheckedMs: now,
        addedMs: existing?.addedMs ?? now,
        inWishlist: true,
        wishPos: existing?.wishPos ?? (list.filter((x) => x.cat === input.cat && x.inWishlist).length + 1),
      };
      const next = existing ? list.map((x) => (x.id === existing.id ? item : x)) : [...list, item];
      save('visor.mock.releases', next);
      return item;
    },
    async releasesUpdate(input: UpdateReleaseInput): Promise<ReleaseItem | null> {
      const list = loadMockReleases();
      const cur = list.find((x) => x.id === input.id);
      if (!cur) return null;
      const upd: ReleaseItem = {
        ...cur,
        title: input.title ?? cur.title,
        cat: input.cat ?? cur.cat,
        year: input.year ?? cur.year,
        month: input.month !== undefined ? input.month : cur.month,
        day: input.day !== undefined ? input.day : cur.day,
        manualDate: input.manualDate ?? cur.manualDate,
        note: input.note ?? cur.note,
        inWishlist: input.inWishlist ?? cur.inWishlist,
      };
      save('visor.mock.releases', list.map((x) => (x.id === upd.id ? upd : x)));
      return upd;
    },
    async releasesRemove(id: number): Promise<boolean> {
      const list = loadMockReleases();
      const next = list.filter((x) => x.id !== id);
      save('visor.mock.releases', next);
      return next.length !== list.length;
    },
    async releasesSearch(query: string): Promise<ReleaseCandidate[]> {
      const q = query.trim().toLowerCase();
      return mockDiscoverCatalog().filter((g) => g.title.toLowerCase().includes(q) || g.summary.toLowerCase().includes(q));
    },
    async releasesDiscover(): Promise<ReleaseDiscoverResult> {
      const y = new Date().getFullYear();
      const m = new Date().getMonth() + 1;
      const cat = mockDiscoverCatalog();
      return {
        igdbConfigured: false,
        errors: [],
        events: [
          { id: 'mock-direct', name: 'Nintendo Direct (demo)', dateLabel: 'Showcase · demo', source: 'igdb', startTime: null, color: '#E8384F', games: cat.filter((g) => g.cat === 'switch') },
          { id: 'mock-vndb', name: 'Próximas en VNDB', dateLabel: 'Sin clave · Auto', source: 'vndb', startTime: null, color: '#3BB54A', games: cat.filter((g) => g.cat === 'vn' || g.cat === 'jvn') },
          { id: 'mock-steam', name: 'Próximamente Steam', dateLabel: 'Sin clave · Auto', source: 'steam', startTime: null, color: '#F27A1A', games: cat.filter((g) => g.cat === 'pc' && (g.year > y || (g.year === y && (g.month ?? 12) >= m))) },
        ],
      };
    },
    async releasesRefresh(): Promise<ReleaseRefreshResult> {
      return { items: loadMockReleases(), checked: 0, shifted: [] };
    },
    async releasesOpenUrl(url: string) {
      window.open(url, '_blank', 'noopener,noreferrer');
    },
    async releasesReorderWishlist(cat, ids) {
      const list = loadMockReleases();
      const map = new Map(ids.map((id, i) => [id, i + 1]));
      const next = list.map((x) => (x.cat === cat && map.has(x.id) ? { ...x, wishPos: map.get(x.id)! } : x));
      save('visor.mock.releases', next);
      return next;
    },
    async releasesReconcileLibrary() {
      return loadMockReleases();
    },
    async releasesSendToPending(id) {
      const list = loadMockReleases();
      const it = list.find((x) => x.id === id);
      const next = list.map((x) => (x.id === id ? { ...x, inWishlist: false } : x));
      save('visor.mock.releases', next);
      return { titleId: it ? `${it.cat}/${it.title.toLowerCase()}` : '', platformId: it?.cat ?? 'pc', items: next };
    },
    onEvent(cb: (e: BackendEvent) => void) {
      emit = cb;
      // __visorEmit({type:'game-exited', id, name, seconds}) también actualiza las estadísticas simuladas.
      (window as unknown as { __visorEmit?: typeof cb }).__visorEmit = (e) => {
        if (e.type === 'game-exited') {
          for (const p of lib.platforms) for (const t of p.titles) {
            if (t.gameId !== e.id) continue;
            t.playSeconds += e.seconds; t.sessions += 1; t.lastPlayed = Date.now(); t.firstPlayed ??= Date.now();
            t.plays = [...t.plays, [Date.now() - e.seconds * 1000, Date.now()]];
            t.week = [...t.week.slice(0, 6), (t.week[6] ?? 0) + Math.round(e.seconds / 60)];
          }
        }
        cb(e);
      };
    },
  };
}
