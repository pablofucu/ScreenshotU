// Estado reactivo y utilidades para el sistema de logros
import { app } from './store.svelte';
import { backend, IS_TAURI } from './backend';
import { blip } from './sound';
import { closeOverlay, patchConfig, pushOverlay, toast } from './controller.svelte';
import { errMessage } from './errtext';
import type { Achievement, AchievementSummary } from './types';

export const VALID_VARIANTS = [1, 2, 3, 4, 7, 8] as const;
export type AchievementVariant = (typeof VALID_VARIANTS)[number];

export const VARIANT_NAMES: Record<number, string> = {
  1: 'Anillo + último logro',
  2: 'Portada + banda',
  3: 'Mosaico de iconos',
  4: 'Medalla de rango',
  7: 'Contador de horas',
  8: 'Por rareza',
};

export const VARIANT_SHORT_NAMES: Record<number, string> = {
  1: 'Anillo',
  2: 'Banda',
  3: 'Mosaico',
  4: 'Medalla',
  7: 'Contador',
  8: 'Rareza',
};

export function nextVariant(v: number): number {
  const idx = VALID_VARIANTS.indexOf(v as AchievementVariant);
  if (idx === -1) return 1;
  return VALID_VARIANTS[(idx + 1) % VALID_VARIANTS.length];
}

class AchievementsState {
  summary = $state<AchievementSummary | null>(null);
  list = $state<Achievement[]>([]);
  loading = $state(false);
  /** Texto del último fallo al cargar los logros del juego abierto ('' = sin error). */
  error = $state('');
  gameId = $state<string | null>(null);
  gameTitle = $state<string>('');
  coverPath = $state<string | null>(null);

  // Modal interactivo
  tab = $state<'all' | 'unlocked' | 'locked'>('all');
  // -1 = ninguna seleccionada (la tarjeta de detalle está cerrada).
  selectedIdx = $state(-1);
  revealedSecrets = $state<Set<string>>(new Set());
}

export const achState = new AchievementsState();

export function getFilteredAchievements(): Achievement[] {
  if (achState.tab === 'unlocked') {
    return achState.list.filter((a) => a.earned);
  }
  if (achState.tab === 'locked') {
    return achState.list.filter((a) => !a.earned);
  }
  return achState.list;
}

type AchExtra = Achievement & { rarityPct?: number | null; rarityTier?: number };
function rarityOrder(a: AchExtra): number {
  const p = a.rarityPct;
  if (typeof p === 'number') return p < 5 ? 0 : p < 12 ? 1 : p < 25 ? 2 : p < 50 ? 3 : 4;
  return 5;
}
function sortByRarity(list: Achievement[]): Achievement[] {
  return [...list].sort((a, b) => {
    const ax = a as AchExtra, bx = b as AchExtra;
    return rarityOrder(ax) - rarityOrder(bx) || Number(b.earned) - Number(a.earned) || (ax.rarityPct ?? 100) - (bx.rarityPct ?? 100);
  });
}

function applyListPreservingFocus(rawList: Achievement[]) {
  const prevApi = achState.selectedIdx >= 0 ? getFilteredAchievements()[achState.selectedIdx]?.apiName : undefined;
  achState.list = sortByRarity(rawList);
  const nextFiltered = getFilteredAchievements();
  if (prevApi) {
    const idx = nextFiltered.findIndex((a) => a.apiName === prevApi);
    achState.selectedIdx = idx;
  } else if (achState.selectedIdx >= nextFiltered.length) {
    achState.selectedIdx = -1;
  }
}

let loadSeq = 0;

export async function loadGameAchievements(gameId: string, appId?: string) {
  const seq = ++loadSeq;
  const sameGame = achState.gameId === gameId;
  achState.gameId = gameId;
  if (!sameGame) {
    achState.summary = null;
    achState.list = [];
    achState.selectedIdx = -1;
  }
  achState.error = '';
  achState.loading = true;
  try {
    const [summary, list] = await Promise.all([
      backend.getAchievementsSummary(gameId, appId),
      backend.getGameAchievements(gameId, appId),
    ]);
    if (seq === loadSeq && achState.gameId === gameId) {
      achState.summary = summary
        ? { ...summary, variant: app.config.achievementsCardVariant ?? summary.variant }
        : null;
      applyListPreservingFocus(list);
    }
  } catch (err) {
    console.error('Error al cargar logros:', err);
    if (seq === loadSeq && achState.gameId === gameId) achState.error = errMessage('No se pudieron cargar los logros', err);
  } finally {
    if (seq === loadSeq && achState.gameId === gameId) {
      achState.loading = false;
    }
  }
}

export async function cycleCardVariant(gameId?: string) {
  const cur = app.config.achievementsCardVariant ?? achState.summary?.variant ?? 1;
  const nxt = nextVariant(cur);
  if (achState.summary) {
    achState.summary.variant = nxt;
  }
  blip(1200);
  toast(`Diseño de logros: ${VARIANT_NAMES[nxt]}`, 1500);
  await patchConfig({ achievementsCardVariant: nxt }).catch(() => {});
  if (gameId) {
    try {
      await backend.setAchievementsCardVariant(gameId, nxt);
    } catch (err) {
      console.error('Error al guardar preferencia de variante:', err);
    }
  }
}

export async function setCardVariant(gameId: string, variant: number) {
  if (achState.summary) {
    achState.summary.variant = variant;
  }
  blip(1200);
  try {
    await backend.setAchievementsCardVariant(gameId, variant);
  } catch (err) {
    console.error('Error al guardar preferencia de variante:', err);
  }
}

// La rareza de Steam llega en segundo plano: cuando el backend la guarda, se vuelve a leer la lista
// abierta sin tocar la selección.
let rarityListening = false;
const rarityHooks: Array<() => void> = [];
/** Avisa cuando llega rareza nueva de Steam (el centro de logros la usa para releer su resumen). */
export function onRarityUpdated(cb: () => void) {
  rarityHooks.push(cb);
  void listenRarity();
}
async function listenRarity() {
  if (rarityListening || !IS_TAURI) return;
  rarityListening = true;
  try {
    const { listen } = await import('./ipc');
    void listen<{ appId?: string | null }>('achievements-rarity-updated', async (ev) => {
      for (const cb of rarityHooks) cb();
      const gameId = achState.gameId;
      if (!gameId) return;
      if (app.view !== 'detail' && app.overlay !== 'achievements') return;
      const targetAppId = ev.payload?.appId ?? null;
      if (targetAppId && achState.summary?.appId && targetAppId !== achState.summary.appId) return;
      try {
        const [summary, list] = await Promise.all([
          backend.getAchievementsSummary(gameId),
          backend.getGameAchievements(gameId),
        ]);
        if (achState.gameId === gameId) {
          achState.summary = summary
            ? { ...summary, variant: app.config.achievementsCardVariant ?? summary.variant }
            : null;
          applyListPreservingFocus(list);
        }
      } catch (err) {
        console.error('Error al refrescar logros:', err);
      }
    });
  } catch (err) {
    rarityListening = false;
    console.error('Error al escuchar rareza de logros:', err);
  }
}

/** Juego al que pertenecen los secretos revelados: al abrir otro se vuelven a ocultar. */
let secretsGame: string | null = null;

export function openAchievementsModal(gameId: string, titleName: string, cover?: string | null) {
  if (secretsGame !== gameId) { achState.revealedSecrets = new Set(); secretsGame = gameId; }
  achState.gameId = gameId;
  achState.gameTitle = titleName;
  achState.coverPath = cover ?? null;
  achState.tab = 'all';
  achState.selectedIdx = -1;
  pushOverlay('achievements');
  blip(1320);
  void listenRarity();
  void loadGameAchievements(gameId);
}

export function closeAchievementsModal() {
  closeOverlay();
  blip(800);
}

export function toggleRevealSecret(apiName: string) {
  const next = new Set(achState.revealedSecrets);
  if (next.has(apiName)) {
    next.delete(apiName);
    blip(800);
  } else {
    next.add(apiName);
    blip(1400);
    toast('Logro secreto revelado', 1500);
  }
  achState.revealedSecrets = next;
}

export function toggleRevealAllSecrets() {
  const hiddenLocked = achState.list.filter((a) => a.hidden && !a.earned);
  if (hiddenLocked.length === 0) return;
  const allShown = hiddenLocked.every((a) => achState.revealedSecrets.has(a.apiName));
  if (allShown) {
    achState.revealedSecrets = new Set();
    blip(800);
    toast('Logros secretos ocultos', 1500);
  } else {
    achState.revealedSecrets = new Set(hiddenLocked.map((a) => a.apiName));
    blip(1400);
    toast('Todos los logros secretos revelados', 1500);
  }
}

export function formatUnlockDate(epoch?: number | null): string {
  if (!epoch) return 'Bloqueado';
  const d = new Date(epoch * 1000);
  const now = new Date();
  const startToday = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  const startDay = new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  const diffDays = Math.round((startToday - startDay) / 86400000);
  if (diffDays === 0) {
    return `Hoy a las ${d.toLocaleTimeString('es-ES', { hour: '2-digit', minute: '2-digit' })}`;
  }
  if (diffDays === 1) {
    return `Ayer a las ${d.toLocaleTimeString('es-ES', { hour: '2-digit', minute: '2-digit' })}`;
  }
  return d.toLocaleDateString('es-ES', { day: 'numeric', month: 'short', year: 'numeric' });
}

export function getRankTier(percentage: number): { name: string; color: string; next: string; nextTarget: number } {
  if (percentage >= 100) return { name: 'Platino', color: '#00A0D8', next: 'Máximo', nextTarget: 100 };
  if (percentage >= 75) return { name: 'Oro', color: '#F2B807', next: 'Platino', nextTarget: 100 };
  if (percentage >= 25) return { name: 'Plata', color: '#8e9aac', next: 'Oro', nextTarget: 75 };
  return { name: 'Bronce', color: '#cd7f32', next: 'Plata', nextTarget: 25 };
}

/** Controlador para navegar el modal de logros con mando o teclado */
export function achievementsCmd(c: string) {
  const filtered = getFilteredAchievements();
  if (c === 'a') {
    // Sin logro enfocado, A lo enfoca (el foco se ve en el medallón y se abre su tarjeta).
    if (achState.selectedIdx < 0 && filtered.length > 0) { achState.selectedIdx = 0; blip(880); }
  } else if (c === 'up') {
    // Con la tarjeta cerrada, el primer movimiento lleva al primer logro y la abre.
    if (achState.selectedIdx > 0) {
      achState.selectedIdx--;
      blip(880);
    } else if (achState.selectedIdx < 0 && filtered.length > 0) {
      achState.selectedIdx = 0;
      blip(880);
    }
  } else if (c === 'down') {
    if (achState.selectedIdx < filtered.length - 1) {
      achState.selectedIdx++;
      blip(880);
    }
  } else if (c === 'lb' || c === 'lt' || c === 'left') {
    if (achState.tab === 'locked') achState.tab = 'unlocked';
    else if (achState.tab === 'unlocked') achState.tab = 'all';
    else achState.tab = 'locked';
    achState.selectedIdx = -1;
    blip(700);
  } else if (c === 'rb' || c === 'rt' || c === 'right') {
    if (achState.tab === 'all') achState.tab = 'unlocked';
    else if (achState.tab === 'unlocked') achState.tab = 'locked';
    else achState.tab = 'all';
    achState.selectedIdx = -1;
    blip(700);
  } else if (c === 'x') {
    const cur = filtered[achState.selectedIdx];
    if (cur && cur.hidden && !cur.earned) {
      toggleRevealSecret(cur.apiName);
    } else {
      toggleRevealAllSecrets();
    }
  } else if (c === 'y') {
    if (achState.gameId) {
      void cycleCardVariant(achState.gameId);
    }
  } else if (c === 'b' && achState.selectedIdx >= 0) {
    // Primera B: cierra la tarjeta; la siguiente cierra el modal.
    achState.selectedIdx = -1;
    blip(800);
  } else if (c === 'b' || c === 'menu') {
    closeAchievementsModal();
  }
}
