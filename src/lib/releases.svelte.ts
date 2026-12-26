// Estado reactivo y helpers del Calendario de lanzamientos (Mural de portadas + Descubrir y Eventos).
// Nunca mezcla títulos con las categorías de la biblioteca.
import { backend, IS_TABLET } from './backend';
import { app } from './store.svelte';
import { go, openReleases, openWishlist, patchConfig, softRefresh, toast, toastErr } from './controller.svelte';
import { openOsk } from './osk.svelte';
import { blip } from './sound';
import type {
  NewReleaseInput,
  ReleaseCandidate,
  ReleaseCat,
  ReleaseEvent,
  ReleaseItem,
  UpdateReleaseInput,
} from './types';

export type ReleasesView = 'month' | 'year' | 'tba' | 'discover';
export type CatFilter = 'all' | ReleaseCat;
export type WishSort = 'custom' | 'date' | 'recent';

export const WISH_PLATS: ReadonlyArray<{
  id: ReleaseCat;
  name: string;
  color: string;
  c2: string;
  ink: string;
}> = [
  { id: 'switch', name: 'Switch', color: 'var(--arc-rojo)', c2: 'var(--arc-naranja)', ink: 'color-mix(in srgb, var(--arc-rojo) 82%, black)' },
  { id: 'pc', name: 'PC', color: 'var(--arc-naranja)', c2: 'var(--arc-amarillo)', ink: 'color-mix(in srgb, var(--arc-naranja) 78%, black)' },
  { id: 'vn', name: 'Novelas visuales', color: 'var(--arc-amarillo)', c2: 'var(--arc-naranja)', ink: 'color-mix(in srgb, var(--arc-amarillo) 64%, black)' },
  { id: 'jvn', name: 'Novelas japonesas', color: 'var(--arc-verde)', c2: 'var(--arc-azul)', ink: 'color-mix(in srgb, var(--arc-verde) 66%, black)' },
];
export const WISH_PLAT_MAP = Object.fromEntries(WISH_PLATS.map((p) => [p.id, p])) as Record<ReleaseCat, (typeof WISH_PLATS)[number]>;

export const WISH_SORTS: ReadonlyArray<{ id: WishSort; label: string }> = [
  { id: 'custom', label: 'Mi orden' },
  { id: 'date', label: 'Fecha' },
  { id: 'recent', label: 'Recientes' },
];

export function storeUrlFor(it: { source: string; extId: string }): string | null {
  const id = it.extId.trim();
  if (!id) return null;
  if (it.source === 'steam') return `https://store.steampowered.com/app/${encodeURIComponent(id)}`;
  if (it.source === 'vndb') return `https://vndb.org/${encodeURIComponent(id)}`;
  return null;
}

export function isUpcomingRelease(it: { year: number; month: number | null; day: number | null }, now = new Date()): boolean {
  if (!it.month) return true;
  const d = daysUntil(it.year, it.month, it.day, now);
  return d === null || d > 0;
}

export function fmtPillDate(it: { year: number; month: number | null; day: number | null }): string {
  const yy = String(it.year).slice(-2);
  if (!it.month) return `TBA ${yy}`;
  return `${MONTHS_SHORT[it.month - 1]} ${yy}`;
}

export const MONTHS_SHORT = ['Ene', 'Feb', 'Mar', 'Abr', 'May', 'Jun', 'Jul', 'Ago', 'Sep', 'Oct', 'Nov', 'Dic'];
export const MONTHS_FULL = [
  'Enero', 'Febrero', 'Marzo', 'Abril', 'Mayo', 'Junio',
  'Julio', 'Agosto', 'Septiembre', 'Octubre', 'Noviembre', 'Diciembre',
];

/** Arcoíris puro de 12 pasos (Ene Rojo → Dic Violeta) en armonía con tokens.css. */
export const MONTH_RAINBOW: ReadonlyArray<[string, string]> = [
  ['#E8384F', '#EE5B32'], ['#EE5B32', '#F27A1A'], ['#F27A1A', '#F29B10'], ['#F29B10', '#F2B807'],
  ['#E5B407', '#9AC226'], ['#72BE32', '#3BB54A'], ['#3BB54A', '#19AE84'], ['#16AC96', '#00A0D8'],
  ['#00A0D8', '#1D83DC'], ['#2282DC', '#3F63E0'], ['#3F63E0', '#6C56DC'], ['#7C50DC', '#9A4BD8'],
];

/** Metadatos visuales de las categorías existentes (solo para colorear las etiquetas dentro del calendario). */
export const REL_CATS: Record<CatFilter, { id: CatFilter; name: string; short: string; color: string; c2: string }> = {
  all: { id: 'all', name: 'Todas', short: 'Todas', color: 'var(--arc-azul)', c2: 'var(--arc-anil)' },
  switch: { id: 'switch', name: 'Switch', short: 'Switch', color: 'var(--arc-rojo)', c2: 'var(--arc-naranja)' },
  pc: { id: 'pc', name: 'PC', short: 'PC', color: 'var(--arc-naranja)', c2: 'var(--arc-amarillo)' },
  vn: { id: 'vn', name: 'Novelas visuales', short: 'VN', color: 'var(--arc-amarillo)', c2: 'var(--arc-naranja)' },
  jvn: { id: 'jvn', name: 'Novelas japonesas', short: 'Nov. JP', color: 'var(--arc-verde)', c2: 'var(--arc-azul)' },
};
export const REL_CAT_KEYS: CatFilter[] = ['all', 'switch', 'pc', 'vn', 'jvn'];

export function sourceLabel(src: string): string {
  if (src === 'vndb') return 'VNDB';
  if (src === 'steam') return 'Steam';
  if (src === 'igdb') return 'IGDB';
  return 'Manual';
}

export function daysInMonth(year: number, month: number): number {
  return new Date(year, month, 0).getDate();
}

export function daysUntil(year: number, month: number | null, day: number | null, now = new Date()): number | null {
  if (!month) return null;
  const d = Math.min(day ?? 15, daysInMonth(year, month));
  const target = new Date(year, month - 1, d);
  target.setHours(0, 0, 0, 0);
  const today = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  return Math.round((target.getTime() - today.getTime()) / 86400000);
}

export function fmtReleaseDate(r: { year: number; month: number | null; day: number | null }): string {
  if (r.month && r.day) return `${r.day} ${MONTHS_SHORT[r.month - 1].toLowerCase()} ${r.year}`;
  if (r.month) return `${MONTHS_FULL[r.month - 1]} ${r.year}`;
  return `Sin fecha (${r.year})`;
}

export function fmtShortDate(year: number, month: number | null, day: number | null): string {
  if (month && day) return `${day} ${MONTHS_SHORT[month - 1].toLowerCase()}`;
  if (month) return MONTHS_SHORT[month - 1];
  return `TBA ${year}`;
}

/** Escala intuitiva Hoy → Estreno (0..10 segmentos: menos llena lejos, casi llena cerca). */
export function closeness(dl: number | null): { segs: number; label: string } {
  if (dl === null) return { segs: 1, label: 'Sin fecha aún' };
  if (dl <= 0) return { segs: 10, label: 'Disponible hoy' };
  if (dl <= 7) return { segs: 9, label: 'Recta final' };
  if (dl <= 21) return { segs: 8, label: 'Muy pronto' };
  if (dl <= 45) return { segs: 7, label: 'Este mes / próximo' };
  if (dl <= 90) return { segs: 5, label: 'En un par de meses' };
  if (dl <= 180) return { segs: 3, label: 'A mitad de año' };
  return { segs: 2, label: 'Más adelante' };
}

export function coverSrc(item: { coverLocal?: string | null; coverUrl?: string | null }): string {
  if (item.coverLocal) {
    try {
      return backend.artUrl(item.coverLocal);
    } catch { /* fallback to URL */ }
  }
  return item.coverUrl ?? '';
}

export function isDirectVideo(url: string | null | undefined): boolean {
  if (!url) return false;
  return /\.(mp4|webm)(\?|$)/i.test(url);
}

const initNow = new Date();

class ReleasesState {
  items = $state<ReleaseItem[]>([]);
  loaded = $state(false);
  loading = $state(false);
  refreshing = $state(false);

  view = $state<ReleasesView>('month');
  cat = $state<CatFilter>('all');
  year = $state(initNow.getFullYear());
  month = $state(initNow.getMonth() + 1);
  navDir = $state(0);
  selectedId = $state<number | null>(null);
  justAddedId = $state<number | null>(null);

  // Modal escaparate (A): capturas + tráiler; Start/engranaje abre modo 'cfg'
  detailOpen = $state(false);
  detailIds = $state<number[]>([]);
  detailIdx = $state(0);
  detailMode = $state<'showcase' | 'cfg'>('showcase');
  detailMedia = $state(0);
  detailPlaying = $state(false);

  // Pantalla completa Descubrir y Eventos (Y)
  discTab = $state<'events' | 'manual'>('events');
  discoverReturnTo = $state<'releases' | 'wishlist'>('releases');
  events = $state<ReleaseEvent[]>([]);
  igdbConfigured = $state(false);
  discLoading = $state(false);
  discError = $state('');
  discEvId = $state('');
  discQuery = $state('');
  discResults = $state<ReleaseCandidate[]>([]);
  discSearching = $state(false);
  discSel = $state(0);
  discPlaying = $state(false);

  // Lista de deseados (4 vitrinas en filas por plataforma)
  wishSort = $state<WishSort>('custom');
  wishSelectedId = $state<number | null>(null);
  wishGrabbingId = $state<number | null>(null);
  wishJustMovedId = $state<number | null>(null);
}

export const relState = new ReleasesState();

/** Insignia sutil para el dock de Inicio cuando falta <= 7 días para un estreno seguido. */
export function soonestBadge(now = new Date()): string {
  let best: number | null = null;
  for (const it of relState.items) {
    const d = daysUntil(it.year, it.month, it.day, now);
    if (d !== null && d >= 0 && d <= 7 && (best === null || d < best)) best = d;
  }
  if (best === null) return '';
  return best === 0 ? 'Hoy' : `${best} d`;
}

export function filteredReleases(): ReleaseItem[] {
  return relState.items.filter(
    (it) => it.year === relState.year && (relState.cat === 'all' || it.cat === relState.cat),
  );
}

export async function ensureReleasesLoaded() {
  if (!backend.releasesList) {
    relState.loaded = true;
    return;
  }
  if (relState.loading) return;
  relState.loading = true;
  try {
    relState.items = await backend.releasesList();
    relState.loaded = true;
    void reconcileWishlistWithLibrary();
    ensureSelection();
    ensureWishSelection();
  } catch (e) {
    toastErr('No se pudo cargar el calendario', e, 3000);
  } finally {
    relState.loading = false;
  }
}

function ensureSelection() {
  const list = filteredReleases();
  if (!list.length) {
    relState.selectedId = null;
    return;
  }
  if (relState.selectedId && list.some((x) => x.id === relState.selectedId)) return;
  const inMonth = list.find((x) => x.month === relState.month);
  relState.selectedId = (inMonth ?? list[0]).id;
}

export async function refreshReleases(force = false) {
  if (!backend.releasesRefresh || relState.refreshing) return;
  relState.refreshing = true;
  try {
    const res = await backend.releasesRefresh(force);
    relState.items = res.items;
    ensureSelection();
    if (res.shifted.length) {
      toast(`Fecha cambiada en: ${res.shifted.slice(0, 2).join(', ')}${res.shifted.length > 2 ? '…' : ''}`, 4200);
    } else if (force) {
      toast(res.checked ? `Comprobados ${res.checked} lanzamientos: sin cambios` : 'Sin lanzamientos remotos por comprobar', 2600);
    }
  } catch (e) {
    if (force) toastErr('No se pudieron actualizar las fechas', e, 3000);
  } finally {
    relState.refreshing = false;
  }
}

export async function loadDiscover(force = false) {
  if (!backend.releasesDiscover) return;
  if (relState.discLoading) return;
  if (!force && relState.events.length) return;
  relState.discLoading = true;
  relState.discError = '';
  try {
    const res = await backend.releasesDiscover();
    relState.events = res.events;
    relState.igdbConfigured = res.igdbConfigured;
    if (res.events.length && !relState.discEvId) {
      relState.discEvId = res.events[0].id;
    }
    if (!res.events.length && res.errors.length) {
      relState.discError = res.errors.join(' · ');
    }
  } catch (e) {
    relState.discError = e instanceof Error ? e.message : String(e);
  } finally {
    relState.discLoading = false;
  }
}

let searchTimer: ReturnType<typeof setTimeout> | undefined;
export function setDiscoverQuery(q: string) {
  relState.discQuery = q;
  relState.discSel = 0;
  relState.discPlaying = false;
  clearTimeout(searchTimer);
  const trimmed = q.trim();
  if (trimmed.length < 2) {
    relState.discResults = [];
    relState.discSearching = false;
    return;
  }
  searchTimer = setTimeout(() => {
    void runDiscoverSearch(trimmed);
  }, 380);
}

export async function runDiscoverSearch(query: string) {
  if (!backend.releasesSearch) return;
  relState.discSearching = true;
  relState.discError = '';
  try {
    const res = await backend.releasesSearch(query, 'all');
    if (relState.discQuery.trim() === query) {
      relState.discResults = res;
      relState.discSel = 0;
    }
  } catch (e) {
    relState.discError = e instanceof Error ? e.message : String(e);
    relState.discResults = [];
  } finally {
    relState.discSearching = false;
  }
}

export function currentDiscoverGames(): ReleaseCandidate[] {
  if (relState.discQuery.trim().length >= 2) return relState.discResults;
  const ev = relState.events.find((e) => e.id === relState.discEvId) ?? relState.events[0];
  return ev?.games ?? [];
}

export function isFollowed(source: string, extId: string): boolean {
  return relState.items.some((it) => it.source === source && it.extId === extId);
}

export async function followCandidate(c: ReleaseCandidate) {
  if (!backend.releasesAdd) return;
  const existing = relState.items.find((it) => it.source === c.source && it.extId === c.extId);
  if (existing) {
    if (!existing.inWishlist && relState.discoverReturnTo === 'wishlist') {
      await updateRelease({ id: existing.id, inWishlist: true });
      relState.wishSelectedId = existing.id;
      return;
    }
    await removeRelease(existing.id);
    return;
  }
  const input: NewReleaseInput = {
    title: c.title,
    cat: c.cat,
    year: c.year,
    month: c.month,
    day: c.day,
    manualDate: false,
    source: c.source,
    extId: c.extId,
    coverUrl: c.coverUrl,
    screenshots: c.screenshots,
    trailerUrl: c.trailerUrl,
    trailerTitle: c.trailerTitle,
    summary: c.summary,
    note: '',
  };
  try {
    const saved = await backend.releasesAdd(input);
    relState.items = [...relState.items.filter((x) => x.id !== saved.id), saved];
    relState.justAddedId = saved.id;
    relState.selectedId = saved.id;
    relState.wishSelectedId = saved.id;
    toast(`«${saved.title}» añadido al ${fmtReleaseDate(saved)}`, 2600);
    blip(1320);
  } catch (e) {
    toastErr('No se pudo añadir el lanzamiento', e, 3000);
  }
}

export async function addManualRelease(input: {
  title: string;
  cat: ReleaseCat;
  year: number;
  month: number | null;
  day: number | null;
  note: string;
}) {
  if (!backend.releasesAdd) return;
  const title = input.title.trim();
  if (!title) {
    toast('Escribe un título', 2000);
    return;
  }
  try {
    const saved = await backend.releasesAdd({
      title,
      cat: input.cat,
      year: input.year,
      month: input.month,
      day: input.day,
      manualDate: true,
      source: 'manual',
      extId: `manual-${Date.now()}`,
      coverUrl: null,
      screenshots: [],
      summary: '',
      note: input.note.trim(),
    });
    relState.items = [...relState.items, saved];
    relState.year = saved.year;
    if (saved.month) relState.month = saved.month;
    relState.selectedId = saved.id;
    relState.wishSelectedId = saved.id;
    relState.justAddedId = saved.id;
    if (relState.discoverReturnTo === 'wishlist') {
      relState.discoverReturnTo = 'releases';
      relState.view = 'month';
      openWishlist();
      toast(`«${saved.title}» añadido a Deseados`, 2600);
    } else {
      relState.view = saved.month ? 'month' : 'tba';
      toast(`«${saved.title}» añadido al calendario`, 2600);
    }
    blip(1320);
  } catch (e) {
    toastErr('No se pudo añadir el título', e, 3000);
  }
}

export async function updateRelease(upd: UpdateReleaseInput) {
  if (!backend.releasesUpdate) return;
  try {
    const saved = await backend.releasesUpdate(upd);
    if (saved) {
      relState.items = relState.items.map((it) => (it.id === saved.id ? saved : it));
      toast(`Cambios guardados en «${saved.title}»`, 2400);
      blip(1320);
    }
  } catch (e) {
    toastErr('No se pudieron guardar los cambios', e, 3000);
  }
}

export async function removeRelease(id: number) {
  if (!backend.releasesRemove) return;
  const name = relState.items.find((x) => x.id === id)?.title ?? 'Lanzamiento';
  try {
    await backend.releasesRemove(id);
    relState.items = relState.items.filter((x) => x.id !== id);
    if (relState.detailOpen) {
      const rest = relState.detailIds.filter((x) => x !== id);
      if (!rest.length) closeReleaseDetail();
      else {
        relState.detailIds = rest;
        relState.detailIdx = Math.min(relState.detailIdx, rest.length - 1);
      }
    }
    ensureSelection();
    ensureWishSelection();
    toast(`«${name}» quitado del calendario`, 2400);
    blip(520);
  } catch (e) {
    toastErr('No se pudo quitar el lanzamiento', e, 3000);
  }
}

export async function openTrailerUrl(url: string | null) {
  if (!url) {
    toast('Este título no tiene tráiler registrado', 2000);
    return;
  }
  if (isDirectVideo(url)) return;
  if (IS_TABLET) {
    window.open(url, '_blank', 'noopener,noreferrer');
    return;
  }
  try {
    await backend.releasesOpenUrl?.(url);
  } catch (e) {
    toastErr('No se pudo abrir el tráiler', e, 2600);
  }
}

/* ---------- navegación y mando ---------- */

export function jumpMonth(m: number, y?: number) {
  if (y !== undefined) relState.year = y;
  relState.navDir = m > relState.month ? 1 : m < relState.month ? -1 : 0;
  relState.view = 'month';
  relState.month = m;
  const inM = filteredReleases().find((x) => x.month === m);
  if (inM) relState.selectedId = inM.id;
  blip(960);
}

export function stepMonth(delta: number) {
  relState.navDir = delta;
  relState.view = 'month';
  let m = relState.month + delta;
  if (m < 1) { m = 12; relState.year -= 1; }
  else if (m > 12) { m = 1; relState.year += 1; }
  relState.month = m;
  const inM = filteredReleases().find((x) => x.month === m);
  if (inM) relState.selectedId = inM.id;
  blip(880);
}

export function cycleCat(dir = 1) {
  const idx = (REL_CAT_KEYS.indexOf(relState.cat) + dir + REL_CAT_KEYS.length) % REL_CAT_KEYS.length;
  relState.cat = REL_CAT_KEYS[idx];
  ensureSelection();
  blip(1040);
}

export function openDiscover(returnTo: 'releases' | 'wishlist' = 'releases') {
  relState.discoverReturnTo = returnTo;
  relState.view = 'discover';
  relState.discTab = 'events';
  relState.discPlaying = false;
  if (app.view !== 'releases') {
    go('releases', 'fwd');
  }
  void loadDiscover(false);
  blip(1180);
}

/* ---------- Deseados (4 vitrinas por plataforma) ---------- */

export function wishlistForPlat(cat: ReleaseCat): ReleaseItem[] {
  const list = relState.items.filter((it) => it.inWishlist && it.cat === cat);
  if (relState.wishSort === 'custom') {
    return list.sort((a, b) => (a.wishPos ?? 1e9) - (b.wishPos ?? 1e9) || a.id - b.id);
  }
  if (relState.wishSort === 'recent') {
    return list.sort((a, b) => b.addedMs - a.addedMs || b.id - a.id);
  }
  return list.sort((a, b) => {
    const ka = a.year * 10000 + (a.month ?? 13) * 100 + (a.day ?? 32);
    const kb = b.year * 10000 + (b.month ?? 13) * 100 + (b.day ?? 32);
    return ka - kb || a.title.localeCompare(b.title);
  });
}

export function activeWishlistPlats(): ReleaseCat[] {
  const present = WISH_PLATS.map((p) => p.id).filter((id) => relState.items.some((x) => x.inWishlist && x.cat === id));
  return present.length ? present : WISH_PLATS.map((p) => p.id);
}

export function ensureWishSelection() {
  const all = relState.items.filter((x) => x.inWishlist);
  if (!all.length) {
    relState.wishSelectedId = null;
    return;
  }
  if (relState.wishSelectedId && all.some((x) => x.id === relState.wishSelectedId)) return;
  for (const p of WISH_PLATS) {
    const g = wishlistForPlat(p.id);
    if (g.length) {
      relState.wishSelectedId = g[0].id;
      return;
    }
  }
}

export function cycleWishSort() {
  relState.wishGrabbingId = null;
  const idx = WISH_SORTS.findIndex((s) => s.id === relState.wishSort);
  relState.wishSort = WISH_SORTS[(idx + 1) % WISH_SORTS.length].id;
  blip(960);
}

export function toggleWishGrab() {
  if (relState.wishGrabbingId !== null) {
    const id = relState.wishGrabbingId;
    relState.wishGrabbingId = null;
    relState.wishJustMovedId = id;
    toast('Orden personalizado guardado', 1800);
    blip(1220);
    return;
  }
  if (!relState.wishSelectedId) return;
  relState.wishSort = 'custom';
  relState.wishGrabbingId = relState.wishSelectedId;
  blip(1080);
}

export async function nudgeWishItem(id: number, dir: -1 | 1) {
  const it = relState.items.find((x) => x.id === id);
  if (!it || !it.inWishlist) return;
  const group = wishlistForPlat(it.cat);
  const idx = group.findIndex((x) => x.id === id);
  const target = idx + dir;
  if (target < 0 || target >= group.length) return;
  const reordered = [...group];
  const [moved] = reordered.splice(idx, 1);
  reordered.splice(target, 0, moved);
  const orderedIds = reordered.map((x) => x.id);
  const posMap = new Map(orderedIds.map((rid, i) => [rid, i + 1]));
  relState.items = relState.items.map((x) => (x.cat === it.cat && posMap.has(x.id) ? { ...x, wishPos: posMap.get(x.id)! } : x));
  relState.wishJustMovedId = id;
  blip(dir < 0 ? 860 : 940);
  try {
    if (backend.releasesReorderWishlist) {
      relState.items = await backend.releasesReorderWishlist(it.cat, orderedIds);
    }
  } catch (e) {
    toastErr('No se pudo guardar el orden', e, 2600);
  }
}

export function jumpToCalendarFromWish(it: ReleaseItem) {
  relState.wishGrabbingId = null;
  relState.year = it.year;
  if (it.month) {
    relState.month = it.month;
    relState.view = 'month';
  } else {
    relState.view = 'tba';
  }
  relState.cat = 'all';
  relState.selectedId = it.id;
  openReleases();
}

export function jumpToWishlistFromCalendar() {
  const sel = relState.items.find((x) => x.id === relState.selectedId);
  if (sel?.inWishlist) relState.wishSelectedId = sel.id;
  openWishlist();
}

export async function sendWishToPending(id: number) {
  if (!backend.releasesSendToPending) return;
  const item = relState.items.find((x) => x.id === id);
  try {
    const res = await backend.releasesSendToPending(id);
    relState.items = res.items;
    relState.wishGrabbingId = null;
    if (relState.detailOpen && relState.detailIds.includes(id)) {
      closeReleaseDetail();
    }
    ensureWishSelection();
    const pName = WISH_PLAT_MAP[item?.cat ?? 'pc']?.name ?? 'tu biblioteca';
    toast(`«${item?.title ?? 'Juego'}» pasado a Pendiente en ${pName}`, 2800);
    blip(1360);
    void softRefresh().catch(() => {});
  } catch (e) {
    toastErr('No se pudo pasar a Pendiente', e, 3000);
  }
}

export async function removeFromWishlist(id: number) {
  if (!backend.releasesUpdate) return;
  const item = relState.items.find((x) => x.id === id);
  try {
    const saved = await backend.releasesUpdate({ id, inWishlist: false });
    if (saved) {
      relState.items = relState.items.map((x) => (x.id === saved.id ? saved : x));
    }
    relState.wishGrabbingId = null;
    if (relState.detailOpen && relState.detailIds.includes(id)) {
      closeReleaseDetail();
    }
    ensureWishSelection();
    toast(`«${item?.title ?? 'Título'}» quitado de Deseados`, 2200);
    blip(520);
  } catch (e) {
    toastErr('No se pudo quitar de Deseados', e, 2800);
  }
}

/** Reconcilia automáticamente Deseados contra la biblioteca actual (Steam AppIDs + nombres + IDs externos guardados). */
export async function reconcileWishlistWithLibrary() {
  if (!backend.releasesReconcileLibrary) return;
  const steamIds: string[] = [];
  const normNames: string[] = [];
  for (const p of app.lib.platforms) {
    for (const t of p.titles) {
      if (t.name) normNames.push(t.name);
      if (t.gameId?.startsWith('steam:')) {
        steamIds.push(t.gameId.slice(6));
      }
    }
  }
  try {
    const updated = await backend.releasesReconcileLibrary(steamIds, normNames);
    relState.items = updated;
    ensureWishSelection();
  } catch { /* silencioso en arranque */ }
}

function stepWishHorizontal(dir: -1 | 1) {
  const sel = relState.items.find((x) => x.id === relState.wishSelectedId && x.inWishlist);
  if (!sel) {
    ensureWishSelection();
    return;
  }
  const group = wishlistForPlat(sel.cat);
  if (!group.length) return;
  const idx = group.findIndex((x) => x.id === sel.id);
  const next = group[(idx + dir + group.length) % group.length];
  relState.wishSelectedId = next.id;
  blip(760);
}

function stepWishVertical(dir: -1 | 1) {
  const plats = activeWishlistPlats();
  if (!plats.length) return;
  const sel = relState.items.find((x) => x.id === relState.wishSelectedId && x.inWishlist);
  const curPlatIdx = sel ? plats.indexOf(sel.cat) : -1;
  const curCol = sel ? Math.max(0, wishlistForPlat(sel.cat).findIndex((x) => x.id === sel.id)) : 0;
  for (let step = 1; step <= plats.length; step++) {
    const pIdx = (curPlatIdx + dir * step + plats.length * 2) % plats.length;
    const g = wishlistForPlat(plats[pIdx]);
    if (g.length) {
      relState.wishSelectedId = g[Math.min(curCol, g.length - 1)].id;
      blip(840);
      return;
    }
  }
}

export function handleWishlistCmd(c: string): boolean {
  if (app.view !== 'wishlist') return false;

  if (relState.detailOpen) {
    return handleDetailModalCmd(c);
  }

  if (relState.wishGrabbingId !== null) {
    if (c === 'left') { void nudgeWishItem(relState.wishGrabbingId, -1); return true; }
    if (c === 'right') { void nudgeWishItem(relState.wishGrabbingId, 1); return true; }
    if (c === 'x' || c === 'a' || c === 'b') { toggleWishGrab(); return true; }
    return true;
  }

  if (c === 'left') { stepWishHorizontal(-1); return true; }
  if (c === 'right') { stepWishHorizontal(1); return true; }
  if (c === 'up') { stepWishVertical(-1); return true; }
  if (c === 'down') { stepWishVertical(1); return true; }
  if (c === 'a' && relState.wishSelectedId) { openReleaseDetail([relState.wishSelectedId], relState.wishSelectedId); return true; }
  if (c === 'x') { toggleWishGrab(); return true; }
  if (c === 'y') { openDiscover('wishlist'); return true; }
  if (c === 'view') { cycleWishSort(); return true; }
  if (c === 'menu') {
    const sel = relState.items.find((x) => x.id === relState.wishSelectedId);
    if (sel) jumpToCalendarFromWish(sel);
    else openReleases();
    return true;
  }
  return false;
}

function handleDetailModalCmd(c: string): boolean {
  const it = relState.items.find((x) => x.id === relState.detailIds[relState.detailIdx]);
  const mediaCount = (it?.trailerUrl ? 1 : 0) + (it?.screenshots.length ?? 0);
  if (c === 'b') { closeReleaseDetail(); return true; }
  if (c === 'menu') { relState.detailMode = relState.detailMode === 'cfg' ? 'showcase' : 'cfg'; relState.detailPlaying = false; blip(960); return true; }
  if (relState.detailMode === 'showcase') {
    if (c === 'x' && it?.trailerUrl) {
      if (isDirectVideo(it.trailerUrl)) { relState.detailMedia = 0; relState.detailPlaying = !relState.detailPlaying; }
      else void openTrailerUrl(it.trailerUrl);
      return true;
    }
    if ((c === 'lb' || c === 'left') && mediaCount > 1) {
      relState.detailPlaying = false;
      relState.detailMedia = (relState.detailMedia - 1 + mediaCount) % mediaCount;
      blip(760); return true;
    }
    if ((c === 'rb' || c === 'right') && mediaCount > 1) {
      relState.detailPlaying = false;
      relState.detailMedia = (relState.detailMedia + 1) % mediaCount;
      blip(760); return true;
    }
    if ((c === 'lt' || c === 'rt') && relState.detailIds.length > 1) {
      const d = c === 'lt' ? -1 : 1;
      relState.detailIdx = (relState.detailIdx + d + relState.detailIds.length) % relState.detailIds.length;
      relState.detailMedia = 0; relState.detailPlaying = false;
      blip(880); return true;
    }
  }
  return true;
}

export function openReleaseDetail(ids: number[], activeId: number) {
  relState.detailIds = ids;
  relState.detailIdx = Math.max(0, ids.indexOf(activeId));
  relState.detailMode = 'showcase';
  relState.detailMedia = 0;
  relState.detailPlaying = false;
  relState.detailOpen = true;
  blip(1180);
}

export function closeReleaseDetail() {
  relState.detailOpen = false;
  relState.detailPlaying = false;
  blip(520);
}

export function openSelectedDetail() {
  const sel = relState.items.find((x) => x.id === relState.selectedId);
  if (!sel) return;
  const sameDay =
    sel.month && sel.day
      ? filteredReleases()
          .filter((x) => x.year === sel.year && x.month === sel.month && x.day === sel.day)
          .map((x) => x.id)
      : [sel.id];
  openReleaseDetail(sameDay.length ? sameDay : [sel.id], sel.id);
}

export function stepSelected(dir: number) {
  const list = filteredReleases().filter((x) =>
    relState.view === 'tba' ? !x.month : x.month === relState.month,
  );
  if (!list.length) return;
  const idx = list.findIndex((x) => x.id === relState.selectedId);
  const next = list[(idx + dir + list.length) % list.length];
  relState.selectedId = next.id;
  blip(760);
}

/* ---------- Ajustes IGDB (opcional) ---------- */

export function igdbIdLabel(): string {
  const k = app.config.igdbClientId?.trim() ?? '';
  return k ? `••••${k.slice(-4)}` : 'Sin clave';
}

export function igdbSecretLabel(): string {
  const k = app.config.igdbClientSecret?.trim() ?? '';
  return k ? `••••${k.slice(-4)}` : 'Sin clave';
}

export function editIgdbId() {
  openOsk({
    label: 'Twitch Client ID (IGDB)',
    hint: 'dev.twitch.tv/console → Apps. Opcional: habilita conferencias y juegos de consola en Descubrir.',
    value: app.config.igdbClientId ?? '',
    maxLen: 64,
    onDone: (v) => {
      const val = v.replace(/\s+/g, '');
      void patchConfig({ igdbClientId: val }).then(() => {
        relState.events = [];
        toast(val ? 'Client ID de IGDB guardado' : 'Client ID quitado');
      });
    },
  });
}

export function editIgdbSecret() {
  openOsk({
    label: 'Twitch Client Secret (IGDB)',
    hint: 'Se genera junto al Client ID en dev.twitch.tv/console. Puedes pegarlo con Ctrl+V.',
    value: app.config.igdbClientSecret ?? '',
    maxLen: 64,
    onDone: (v) => {
      const val = v.replace(/\s+/g, '');
      void patchConfig({ igdbClientSecret: val }).then(() => {
        relState.events = [];
        toast(val ? 'Client Secret de IGDB guardado' : 'Client Secret quitado');
      });
    },
  });
}

/** Atiende las órdenes del mando/teclado cuando `app.view === 'releases'`. Devuelve `true` si se consumió. */
export function handleReleasesCmd(c: string): boolean {
  if (app.view !== 'releases') return false;

  if (relState.detailOpen) {
    return handleDetailModalCmd(c);
  }

  if (relState.view === 'discover') {
    if (c === 'b') {
      relState.discPlaying = false;
      if (relState.discoverReturnTo === 'wishlist') {
        relState.discoverReturnTo = 'releases';
        relState.view = 'month';
        openWishlist();
        return true;
      }
      relState.view = 'month';
      blip(520);
      return true;
    }
    const games = currentDiscoverGames();
    if (c === 'left' && games.length) { relState.discSel = (relState.discSel - 1 + games.length) % games.length; relState.discPlaying = false; blip(760); return true; }
    if (c === 'right' && games.length) { relState.discSel = (relState.discSel + 1) % games.length; relState.discPlaying = false; blip(760); return true; }
    if (c === 'up' && games.length) { relState.discSel = Math.max(0, relState.discSel - 4); relState.discPlaying = false; blip(760); return true; }
    if (c === 'down' && games.length) { relState.discSel = Math.min(games.length - 1, relState.discSel + 4); relState.discPlaying = false; blip(760); return true; }
    if (c === 'a' && games[relState.discSel]) { void followCandidate(games[relState.discSel]); return true; }
    if (c === 'x' && games[relState.discSel]?.trailerUrl) {
      const g = games[relState.discSel];
      if (isDirectVideo(g.trailerUrl)) relState.discPlaying = !relState.discPlaying;
      else void openTrailerUrl(g.trailerUrl);
      return true;
    }
    if (c === 'lb' || c === 'rb') {
      if (relState.events.length > 1 && !relState.discQuery.trim()) {
        const cur = relState.events.findIndex((e) => e.id === relState.discEvId);
        const next = relState.events[(cur + (c === 'lb' ? -1 : 1) + relState.events.length) % relState.events.length];
        relState.discEvId = next.id; relState.discSel = 0; relState.discPlaying = false; blip(880);
      }
      return true;
    }
    return true;
  }

  if (c === 'y') { openDiscover('releases'); return true; }
  if (c === 'menu') { jumpToWishlistFromCalendar(); return true; }
  if (c === 'view') { relState.view = relState.view === 'year' ? 'month' : 'year'; blip(960); return true; }
  if (c === 'lt') { cycleCat(-1); return true; }
  if (c === 'rt') { cycleCat(1); return true; }
  if (c === 'lb') { stepMonth(-1); return true; }
  if (c === 'rb') { stepMonth(1); return true; }
  if (c === 'left') { stepSelected(-1); return true; }
  if (c === 'right') { stepSelected(1); return true; }
  if (c === 'a') { openSelectedDetail(); return true; }
  if (c === 'x') { void refreshReleases(true); return true; }
  return false;
}
