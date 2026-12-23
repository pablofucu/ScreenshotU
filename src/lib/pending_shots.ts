import type { Library, Shot, Title } from './types';

export const UNCLASSIFIED_GAME_ID = '__unclassified__';

export interface PendingShot {
  gameId: string;
  path: string;
  name: string;
  mtime: number;
  date: number;
  width: number;
  height: number;
  size: number;
}

const baseName = (p: string) => p.split(/[\\/]/).filter(Boolean).pop()?.toLowerCase() ?? '';

function findTargetTitle(lib: Library, gameId: string): Title | undefined {
  if (gameId && gameId !== UNCLASSIFIED_GAME_ID) {
    for (const p of lib.platforms) {
      const hit = p.titles.find((t) => t.id === gameId || t.gameId === gameId);
      if (hit) return hit;
    }
  }
  const pc = lib.platforms.find((p) => p.id === 'pc') ?? lib.platforms[0];
  return pc?.titles.find(
    (t) => t.folder.toLowerCase() === 'sin clasificar' || t.name.toLowerCase() === 'sin clasificar',
  );
}

/**
 * Mezcla capturas locales pendientes (`pending-shots`) en la biblioteca del PC cliente
 * para que aparezcan en la galería incluso sin conexión. No crea categorías nuevas ni duplica
 * capturas ya presentes en el host. Devuelve el conjunto de rutas locales insertadas.
 */
export function mergePendingShots(lib: Library, pending: PendingShot[]): Set<string> {
  const localPaths = new Set<string>();
  if (!pending.length) return localPaths;

  const touched = new Set<Title>();
  for (const ps of pending) {
    if (!ps.path) continue;
    const title = findTargetTitle(lib, ps.gameId);
    if (!title) continue;
    const wantedBase = (ps.name || baseName(ps.path)).toLowerCase();
    const dup = title.shots.some(
      (s) => s.path === ps.path || (wantedBase !== '' && baseName(s.path) === wantedBase && Math.abs(s.date - ps.date) <= 2000),
    );
    if (dup) continue;
    const shot: Shot = {
      path: ps.path,
      mtime: ps.mtime,
      date: ps.date,
      width: ps.width,
      height: ps.height,
      size: ps.size,
    };
    if (!touched.has(title)) {
      title.shots = [...title.shots, shot];
      touched.add(title);
    } else {
      title.shots.push(shot);
    }
    localPaths.add(ps.path);
  }

  for (const t of touched) {
    t.shots.sort((a, b) => b.date - a.date || b.mtime - a.mtime);
  }
  return localPaths;
}
