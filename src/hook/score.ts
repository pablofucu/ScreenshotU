import type { ThreadInfo } from '../lib/novel-types';

export type Reco = { score: number; level: 'good' | 'maybe' | 'name' | 'bad' | 'none'; label: string; why: string };

const KANA = /[぀-ヿㇰ-ㇿ]/;
const KANJI = /[㐀-䶿一-鿿]/;
const SENT_PUNCT = /[。、「」『』！]/;

/** Comprueba si un texto corto sin puntuacion de frase parece un nombre de personaje de un hilo de nombre. */
function looksLikeName(raw: string): boolean {
  const s = raw.trim().replace(/^[【「『［\[＜≪]+|[】」』］\]＞≫]+$/g, '').trim();
  if (!s || SENT_PUNCT.test(s)) return false;
  const chars = [...s.replace(/\s+/g, '')];
  if (chars.length < 1 || chars.length > 10) return false;
  if (chars.every(c => c === '？' || c === '?')) return true;
  const jp = chars.filter(c => KANA.test(c) || KANJI.test(c) || c === '・' || c === 'ー').length;
  return jp / chars.length >= 0.7;
}

/** Puntúa un hilo según su último texto: japonés «normal», sin duplicados tipo 明明日日 ni líneas de 1-2 caracteres. */
export function recommend(t: ThreadInfo): Reco {
  const raw = t.last ?? '';
  const s = raw.replace(/\s+/g, '');
  if (!s) return { score: 0, level: 'none', label: 'Sin texto', why: 'Todavía no ha enviado texto.' };
  const chars = [...s];
  const n = chars.length;
  const jp = chars.filter(c => KANA.test(c) || KANJI.test(c)).length;
  const kana = chars.filter(c => KANA.test(c)).length;
  let score = (jp / n) * 70;
  if (kana > 0 && kana < n) score += 10; // mezcla kana + kanji: típico de prosa
  if (n >= 8) score += 10;
  if (t.lines >= 3) score += 5;
  const notes: string[] = [];
  if (n <= 2) { score -= 45; notes.push('líneas muy cortas'); }
  if (n >= 4) {
    let pairs = 0;
    for (let i = 0; i + 1 < n; i += 2) if (chars[i] === chars[i + 1]) pairs++;
    let adj = 0;
    for (let i = 0; i + 1 < n; i++) if (chars[i] === chars[i + 1]) adj++;
    if (pairs / Math.floor(n / 2) > 0.5 || adj / (n - 1) > 0.4) { score -= 55; notes.push('caracteres duplicados'); }
  }
  if (jp / n < 0.4) notes.push('poco japonés');
  score = Math.max(0, Math.min(100, Math.round(score)));
  if (looksLikeName(raw) && n <= 8 && score < 75 && !notes.includes('caracteres duplicados')) {
    return { score, level: 'name', label: 'Posible nombre', why: 'Texto corto sin puntuación de frase; puede ser el hilo de nombre.' };
  }
  if (score >= 70) return { score, level: 'good', label: 'Recomendado', why: 'Texto japonés limpio.' };
  if (score >= 40) return { score, level: 'maybe', label: 'Posible', why: notes.join(', ') || 'Puede servir.' };
  return { score, level: 'bad', label: 'Poco útil', why: notes.join(', ') || 'No parece diálogo.' };
}
