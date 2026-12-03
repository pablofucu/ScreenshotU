/** Normaliza para buscar: ancho completo y compatibilidad (NFKC), sin acentos y en minúsculas. */
export const normText = (s: string): string =>
  s.normalize('NFKC').normalize('NFD').replace(/[̀-ͯ]/g, '').toLowerCase();

/** ¿El nombre contiene la búsqueda, sin distinguir mayúsculas ni acentos? */
export const nameMatches = (name: string, q: string): boolean => normText(name).includes(normText(q).trim());
