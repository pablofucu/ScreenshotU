// Errores para las notificaciones: un texto llano en vez del error en bruto («Error: os error 32…»).
// El detalle técnico va a la consola (registro); en pantalla, la acción que falló y, si se entiende, la causa.

/** Causas conocidas del sistema y de la red, en llano. */
const KNOWN: Array<[RegExp, string]> = [
  [/os error 5\b|access is denied|acceso denegado|permission denied/i, 'no hay permiso para tocar ese archivo'],
  [/os error 32\b|being used by another process|está siendo utilizado/i, 'el archivo está abierto en otro programa'],
  [/os error (2|3)\b|cannot find the (file|path)|no such file|no se puede encontrar|not found/i, 'no se encuentra el archivo o la carpeta'],
  [/os error 112\b|not enough space|no space left|espacio suficiente/i, 'no queda espacio en el disco'],
  [/timed? ?out|tiempo de espera|os error 10060\b/i, 'no respondió a tiempo'],
  [/failed to fetch|network|connection (refused|reset)|dns|unreachable|tcp connect error|os error (10061|10051|10065|10054)\b/i, 'no hay conexión'],
  [/invalid zip|zip archive|invalid archive/i, 'el .zip no es válido'],
];

/** Lo que dice el error, en una línea corta y sin prefijos técnicos; '' si no aporta nada legible. */
export function errText(e: unknown): string {
  const raw = e instanceof Error ? e.message : typeof e === 'string' ? e : (e as { message?: unknown })?.message != null ? String((e as { message: unknown }).message) : String(e ?? '');
  for (const [re, txt] of KNOWN) if (re.test(raw)) return txt;
  let s = raw.split(/\r?\n/)[0].replace(/^(Uncaught\s+)?(\w*Error|Error|error):\s*/, '').replace(/\s*\(os error \d+\)\s*$/i, '').trim();
  // Lo técnico (rutas de código, trazas, JSON, nombres internos) no se enseña.
  if (!s || s === '[object Object]' || s === 'undefined' || s.length > 110 || /[{}<>]|\bat\s+\S+:\d+|::|0x[0-9a-f]+/i.test(s)) return '';
  return s.charAt(0).toLowerCase() + s.slice(1).replace(/\.$/, '');
}

/** «No se pudo guardar la copia: no queda espacio en el disco» (o solo la acción si la causa no es legible). */
export function errMessage(action: string, e: unknown): string {
  const why = errText(e);
  return why ? `${action}: ${why}` : action;
}
