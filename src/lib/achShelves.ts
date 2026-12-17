// Lógica pura de las estanterías adaptativas 5×5 para la tarjeta de logros.
// Agrupa por rareza (0 legendario … 4 común, 5 sin datos), reparte hasta 5 filas
// entre rarezas activas y agrupa en una balda gris las rarezas sin empezar cuando hace falta espacio.

export const TIER_NAMES = [
  'Legendario',
  'Ultra raro',
  'Raro',
  'Poco común',
  'Común',
  'Sin rareza',
] as const;

export const TIER_VARS = [
  'var(--rar-0)',
  'var(--rar-1)',
  'var(--rar-2)',
  'var(--rar-3)',
  'var(--rar-4)',
  'var(--rar-5)',
] as const;

export interface ShelfAchItem {
  id: string;
  name: string;
  tier: number;
  pct: number | null;
  earned: boolean;
  hidden: boolean;
  icon?: string | null;
  iconGray?: string | null;
}

export interface TierShelf {
  type: 'tier';
  tier: number;
  rows: number;
  items: ShelfAchItem[];
  earned: ShelfAchItem[];
  locked: ShelfAchItem[];
  total: number;
}

export interface PoolShelf {
  type: 'pool';
  tiers: number[];
  rows: number;
  items: ShelfAchItem[];
  earned: ShelfAchItem[];
  locked: ShelfAchItem[];
  total: number;
}

export type AdaptiveShelf = TierShelf | PoolShelf;

export function rarityTierOf(pct: number | null | undefined): number {
  if (typeof pct === 'number') {
    return pct < 5 ? 0 : pct < 12 ? 1 : pct < 25 ? 2 : pct < 50 ? 3 : 4;
  }
  return 5;
}

export function fmtRarityPct(pct: number): string {
  return pct.toFixed(1).replace('.', ',') + ' %';
}

const ROW_BUDGET = 5;
const COLS = 5;

/** Reparte el alto disponible (hasta 5 filas de 5 iconos) entre las rarezas presentes. */
export function computeAdaptiveShelves(items: ShelfAchItem[]): {
  shelves: AdaptiveShelf[];
  mergedUntouched: boolean;
} {
  interface TierGroup {
    tier: number;
    items: ShelfAchItem[];
    earned: ShelfAchItem[];
    locked: ShelfAchItem[];
    total: number;
    maxRows: number;
    wantRows: number;
    rows: number;
  }

  const groups: TierGroup[] = [];
  for (let t = 0; t < 6; t++) {
    const tierItems = items.filter((a) => a.tier === t);
    if (!tierItems.length) continue;
    const earned = tierItems.filter((a) => a.earned).sort((a, b) => (a.pct ?? 100) - (b.pct ?? 100));
    const locked = tierItems.filter((a) => !a.earned).sort((a, b) => (a.pct ?? 100) - (b.pct ?? 100));
    const maxRows = Math.ceil(tierItems.length / COLS);
    // Filas que necesita una rareza activa para lucir sus conseguidos + al menos 1 gris si quedan.
    const wantRows =
      earned.length > 0
        ? Math.min(maxRows, Math.ceil((earned.length + (locked.length > 0 ? 1 : 0)) / COLS))
        : 1;
    groups.push({ tier: t, items: tierItems, earned, locked, total: tierItems.length, maxRows, wantRows, rows: 1 });
  }

  if (!groups.length) return { shelves: [], mergedUntouched: false };

  const active = groups.filter((g) => g.earned.length > 0);
  const untouched = groups.filter((g) => g.earned.length === 0);

  // 0 % desbloqueado: todas las rarezas presentes como baldas .zero en orden.
  if (active.length === 0) {
    let rowsLeft = Math.max(0, ROW_BUDGET - untouched.length);
    while (rowsLeft > 0) {
      const cand = untouched
        .filter((g) => g.rows < g.maxRows)
        .sort((a, b) => (b.total - b.rows * COLS) - (a.total - a.rows * COLS))[0];
      if (!cand) break;
      cand.rows++;
      rowsLeft--;
    }
    return {
      shelves: untouched.map((g) => ({
        type: 'tier',
        tier: g.tier,
        rows: g.rows,
        items: g.items,
        earned: g.earned,
        locked: g.locked,
        total: g.total,
      })),
      mergedUntouched: false,
    };
  }

  const sumWantActive = active.reduce((s, g) => s + g.wantRows, 0);
  const shouldMergeUntouched = untouched.length >= 2 && sumWantActive + untouched.length > ROW_BUDGET;
  const reservedForUntouched = shouldMergeUntouched ? 1 : untouched.length;
  let rowsLeft = Math.max(0, ROW_BUDGET - reservedForUntouched - active.length);

  // Reparte las filas libres a las rarezas activas con más conseguidos sin mostrar (y luego mayor total).
  while (rowsLeft > 0) {
    const candidates = active.filter((g) => g.rows < g.maxRows);
    if (!candidates.length) break;
    candidates.sort((a, b) => {
      const capA = a.rows * COLS - (a.locked.length > 0 ? 1 : 0);
      const capB = b.rows * COLS - (b.locked.length > 0 ? 1 : 0);
      const unshownEarnedA = Math.max(0, a.earned.length - capA);
      const unshownEarnedB = Math.max(0, b.earned.length - capB);
      if (unshownEarnedB !== unshownEarnedA) return unshownEarnedB - unshownEarnedA;
      return (b.total - b.rows * COLS) - (a.total - a.rows * COLS);
    });
    candidates[0].rows++;
    rowsLeft--;
  }

  if (shouldMergeUntouched) {
    const shelves: AdaptiveShelf[] = active.map((g) => ({
      type: 'tier',
      tier: g.tier,
      rows: g.rows,
      items: g.items,
      earned: g.earned,
      locked: g.locked,
      total: g.total,
    }));
    const poolItems = untouched
      .flatMap((g) => g.locked)
      .sort((a, b) => a.tier - b.tier || (a.pct ?? 100) - (b.pct ?? 100));
    shelves.push({
      type: 'pool',
      tiers: untouched.map((g) => g.tier),
      rows: 1,
      items: poolItems,
      earned: [],
      locked: poolItems,
      total: poolItems.length,
    });
    return { shelves, mergedUntouched: true };
  }

  return {
    shelves: groups.map((g) => ({
      type: 'tier',
      tier: g.tier,
      rows: g.rows,
      items: g.items,
      earned: g.earned,
      locked: g.locked,
      total: g.total,
    })),
    mergedUntouched: false,
  };
}

/** Elige los iconos visibles en una balda garantizando al menos 1-2 grises si quedan pendientes y la visibilidad de `justId`. */
export function pickShelfSlots(
  shelf: AdaptiveShelf,
  justId: string | null = null,
): { showE: ShelfAchItem[]; showL: ShelfAchItem[]; moreN: number } {
  const cap = shelf.rows * COLS;
  const earned = [...shelf.earned];
  const locked = [...shelf.locked];

  if (justId) {
    const idx = earned.findIndex((a) => a.id === justId);
    const lockedReserve = locked.length > 0 ? Math.min(locked.length, shelf.rows === 1 ? 1 : 2) : 0;
    const visibleCap = shelf.total <= cap ? cap : cap - 1 - lockedReserve;
    if (idx >= Math.max(1, visibleCap)) {
      const [it] = earned.splice(idx, 1);
      earned.splice(Math.max(0, visibleCap - 1), 0, it);
    }
  }

  if (shelf.total <= cap) {
    return { showE: earned, showL: locked, moreN: 0 };
  }

  const iconSlots = cap - 1;
  const lockedReserve = locked.length > 0 ? Math.min(locked.length, shelf.rows === 1 ? 1 : 2) : 0;
  const showE = earned.slice(0, Math.max(0, iconSlots - lockedReserve));
  const showL = locked.slice(0, Math.max(0, iconSlots - showE.length));
  const moreN = Math.max(0, shelf.total - (showE.length + showL.length));
  return { showE, showL, moreN };
}
