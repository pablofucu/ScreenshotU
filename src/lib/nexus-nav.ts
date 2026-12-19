// Navegación espacial con mando y ajuste directo de sliders/selects para NexusHub.
// Módulo puro (sin DOM obligatorio en la matemática de rects) para poder probarlo en Node.

export type NavDir = 'up' | 'down' | 'left' | 'right';

export interface NavRect {
  left: number;
  top: number;
  right: number;
  bottom: number;
  width: number;
  height: number;
}

export interface NavCandidate {
  id: number;
  rect: NavRect;
}

/**
 * Elige el siguiente elemento en la dirección indicada usando distancia espacial ponderada.
 * Favorece los elementos alineados en el eje perpendicular y evita saltos lejanos.
 * Devuelve -1 si no hay ningún candidato en esa dirección.
 */
export function pickSpatialTarget(
  from: NavRect,
  candidates: NavCandidate[],
  dir: NavDir,
): number {
  const fx = from.left + from.width / 2;
  const fy = from.top + from.height / 2;
  let bestId = -1;
  let bestScore = Number.POSITIVE_INFINITY;

  for (const c of candidates) {
    const r = c.rect;
    if (r.width <= 0 || r.height <= 0) continue;
    const cx = r.left + r.width / 2;
    const cy = r.top + r.height / 2;
    const dx = cx - fx;
    const dy = cy - fy;

    let primary = 0;
    let secondary = 0;
    let overlap = false;

    if (dir === 'right') {
      if (dx <= 4) continue;
      primary = dx;
      secondary = Math.abs(dy);
      overlap = r.bottom > from.top + 2 && r.top < from.bottom - 2;
    } else if (dir === 'left') {
      if (dx >= -4) continue;
      primary = -dx;
      secondary = Math.abs(dy);
      overlap = r.bottom > from.top + 2 && r.top < from.bottom - 2;
    } else if (dir === 'down') {
      if (dy <= 4) continue;
      primary = dy;
      secondary = Math.abs(dx);
      overlap = r.right > from.left + 2 && r.left < from.right - 2;
    } else {
      if (dy >= -4) continue;
      primary = -dy;
      secondary = Math.abs(dx);
      overlap = r.right > from.left + 2 && r.left < from.right - 2;
    }

    // Si hay solapamiento en el eje transversal, reducimos mucho el peso secundario
    // para que arriba/abajo siga columnas y derecha/izquierda siga filas.
    const weight = overlap ? 0.35 : 2.4;
    const score = primary + secondary * weight;
    if (score < bestScore) {
      bestScore = score;
      bestId = c.id;
    }
  }

  return bestId;
}

/**
 * Calcula el siguiente valor de un slider respetando min, max y step.
 */
export function stepRangeValue(
  current: number,
  min: number,
  max: number,
  step: number,
  dir: -1 | 1,
): number {
  const safeMin = Number.isFinite(min) ? min : 0;
  const safeMax = Number.isFinite(max) ? max : 100;
  const span = Math.max(1, safeMax - safeMin);
  // Si el paso es 1 y el rango es grande (ej. 0..255 o 0..500), avanzamos en saltos cómodos de sofá.
  let delta = Number.isFinite(step) && step > 0 ? step : 1;
  if (delta === 1 && span >= 200) delta = 10;
  else if (delta === 1 && span >= 80) delta = 5;

  const raw = current + dir * delta;
  const clamped = Math.max(safeMin, Math.min(safeMax, raw));
  // Redondea a los decimales del step para evitar 0.30000000000000004.
  const decimals = String(delta).includes('.') ? String(delta).split('.')[1].length : 0;
  return Number(clamped.toFixed(decimals));
}

/**
 * Orden canónico de las 8 secciones de la Mesa de control unificada (NexusHub).
 */
export const NEXUS_HUB_SECTIONS = [
  'resumen',
  'luz',
  'sensaciones',
  'perfiles',
  'nintendo',
  'drivers',
  'red',
  'diagnostico',
] as const;

export type NexusHubSection = (typeof NEXUS_HUB_SECTIONS)[number];

export function nextHubSection(cur: NexusHubSection, dir: -1 | 1): NexusHubSection {
  const idx = NEXUS_HUB_SECTIONS.indexOf(cur);
  const safeIdx = idx >= 0 ? idx : 0;
  return NEXUS_HUB_SECTIONS[(safeIdx + dir + NEXUS_HUB_SECTIONS.length) % NEXUS_HUB_SECTIONS.length];
}
