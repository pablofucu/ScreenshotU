// Switch: qué juegos jugados en la consola (cuenta de Nintendo) pasan solos a «Jugando» en Mi lista. Lógica pura.
import type { Title } from './types';

const DAY = 864e5;

/** Último día con minutos de la consola (inicio del día local) o 0. */
export function lastConsoleDay(t: Pick<Title, 'console'>): number {
  let last = 0;
  for (const [d, min] of t.console?.days ?? []) if (min > 0 && d > last) last = d;
  return last;
}

/** Decide qué juegos de Switch pasan a «Jugando»: los que tienen un día de consola nuevo (posterior al último atendido),
 *  reciente (dentro de los días de «juego parado») y están sin estado o en Pendiente. Terminados y abandonados no se tocan.
 *  Devuelve los juegos que cambian y el registro de días atendidos actualizado. */
export function consoleListPicks<T extends Pick<Title, 'id' | 'hidden' | 'members' | 'console' | 'status'>>(titles: T[], seen: Record<string, number>, now: number, stalledDays: number): { pick: T[]; seen: Record<string, number> } {
  const next = { ...seen };
  const pick: T[] = [];
  const cutoff = now - stalledDays * DAY;
  for (const t of titles) {
    if (!t.id || t.hidden || t.members || !t.console) continue;
    const last = lastConsoleDay(t);
    if (!last || last <= (seen[t.id] ?? 0)) continue;
    next[t.id] = last;
    if (last < cutoff) continue;
    const st = t.status ?? 'none';
    if (st === 'none' || st === 'pending') pick.push(t);
  }
  return { pick, seen: next };
}
