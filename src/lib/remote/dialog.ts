// Sustituto de `@tauri-apps/plugin-dialog`: en la tablet no hay diálogos de archivos del PC.
/** Avisa de que el diálogo no existe aquí (import dinámico: evita ciclos con el controlador). */
async function onlyPc(): Promise<null> {
  try { (await import('../controller.svelte')).toast('Esto solo se puede hacer en el PC'); } catch { /* sin aviso */ }
  return null;
}
export async function open(_options?: unknown): Promise<null> { return onlyPc(); }
export async function save(_options?: unknown): Promise<null> { return onlyPc(); }
export async function message(_msg: string, _options?: unknown): Promise<void> { /* nada */ }
export async function ask(_msg: string, _options?: unknown): Promise<boolean> { return false; }
export async function confirm(_msg: string, _options?: unknown): Promise<boolean> { return false; }
