import { app } from './store.svelte';
import { IS_TAURI } from './backend';
import { invoke } from './ipc';

export type PadSpeakerCue =
  | 'shutter'
  | 'rec_start'
  | 'rec_stop'
  | 'achievement'
  | 'achievement_rare'
  | 'goal'
  | 'phrase_saved'
  | 'done'
  | 'play'
  | 'profile_a'
  | 'profile_b'
  | 'profile_c'
  | 'quickmenu_open'
  | 'quickmenu_close'
  | 'battery_low'
  | 'error'
  | 'test';

/**
 * Reproduce un aviso puntual EXCLUSIVAMENTE por el altavoz integrado del mando (DualSense/DualShock por USB).
 * Si el mando no expone altavoz en Windows (p. ej. Bluetooth o Xbox), no suena nada por la salida principal.
 */
export function playPadSpeaker(cue: PadSpeakerCue, force = false): void {
  if (!force && app.config.padSpeaker === false) return;
  if (!IS_TAURI) return;
  void invoke<boolean>('pad_speaker_cue', { cue, force }).catch(() => {});
}

/** Devuelve el nombre del altavoz del mando en Windows si esta conectado y disponible, o null. */
export async function padSpeakerStatus(): Promise<string | null> {
  if (!IS_TAURI) return null;
  try {
    return await invoke<string | null>('pad_speaker_status');
  } catch {
    return null;
  }
}
