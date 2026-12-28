/* Ajustes: grupo, icono, control y vista previa de cada fila (lógica pura, sin estado de la app).
 * Lo que hace cada fila sigue en `settingsAct` (controller.svelte.ts); aquí solo se decide cómo se enseña. */

/** Título del grupo de cada fila. Los grupos salen de la fila, no de la sección: así la tablet y el PC cliente,
 * que tienen menos filas, se quedan con los títulos que les tocan sin listas aparte. */
const GROUP: Record<string, string> = {};
const put = (g: string, ids: string[]) => { for (const id of ids) GROUP[id] = g; };
// 1.1 General y apariencia
put('Aspecto', ['theme', 'motion', 'sub_vistas', 'sub_sgdb']);
put('Pantalla', ['fullscreen', 'monitor', 'oncursor']);
put('Audio e interfaz', ['uihaptics', 'padspeaker', 'sound', 'sub_audio', 'audioout']);
// Submenú: Vistas y galerías
put('Vistas y galerías', ['view', 'collstyle', 'shotsview', 'shotsorder']);
// Submenú: Grafismos (SteamGridDB) y Calendario (IGDB opcional)
put('Grafismos · SteamGridDB', ['sgdbkey', 'sgdbauto', 'sgdbnow', 'sgdbgame']);
put('Calendario · IGDB (opcional)', ['igdbid', 'igdbsecret']);
// Submenú: Audio del sistema
put('Audio del sistema', ['audiocombo', 'audiohotkey']);

// 1.2 Biblioteca y actividad
put('Biblioteca', ['root', 'rescan', 'addgame', 'hidden', 'showhidden']);
put('Actividad y seguimiento', ['sub_milista', 'sub_goals', 'sub_input']);
put('Partidas y copias de seguridad', ['sub_saves', 'sub_backup']);
// Submenú: Mi lista
put('Jugando', ['listautoplay']);
put('Juegos parados', ['liststalled', 'liststalleddays', 'liststalledact']);
// Submenú: Metas diarias
put('Metas diarias', ['goalvn', 'goaljvn', 'goalpc', 'goalswitch']);
// Submenú: Tiempo jugado y entrada
put('Tiempo jugado', ['playtime_suspend', 'playtime_idle']);
put('Estadísticas de entrada', ['inputmouse', 'inputkeys']);
// Submenú: Partidas guardadas (Ludusavi)
put('Partidas guardadas', ['savesauto', 'savesprelaunch', 'ludusavi', 'savesscan']);
// Submenú: Copias de seguridad del visor
put('Copias de seguridad', ['autobackup', 'backupmedia', 'backup', 'restore']);

// 1.3 Capturas y menú rápido
put('Menú rápido', ['sub_qm_shortcuts', 'qmpause', 'qmhold']);
put('Capturas de pantalla', ['sub_cap_shortcuts', 'caponly', 'cappeek', 'capsound', 'caprumble']);
// Submenús de atajos
put('Atajos de apertura', ['qmpad', 'qmkey', 'qmmouse']);
put('Atajos de captura', ['combo', 'hotkey', 'mouse']);

// 1.4 Mandos
put('Motor Nexus', ['nx_engine', 'nx_panel', 'nx_default_mode']);
put('Personalización y accesorios', ['sub_nx_light', 'sub_nx_profiles', 'nx_nintendo']);
put('Compatibilidad y red', ['sub_nx_hidhide', 'nx_network']);
put('Instalación y mantenimiento', ['nx_wizard', 'sub_nx_diag']);
// Submenús de Mandos
put('Luz y sensaciones', ['nx_sensations', 'nx_lightbar', 'nx_lightbar_flash']);
put('Perfiles y controles avanzados', ['nx_editor', 'nx_swipe_profiles', 'nx_osk_global']);
put('Ocultación y Steam Input', ['nx_hidhide', 'nx_reclaim_auto', 'nx_reclaim_now', 'nx_pad_bridge']);
put('Diagnóstico y reparación', ['nx_diagnostics', 'nx_selftest', 'nx_restart', 'nx_repair', 'nx_log']);

// 1.5 Rendimiento e imagen
put('Optimización en partida', ['gmenabled', 'sub_gm_config']);
put('Fluidez y escalado', ['sub_fg', 'sub_magpie']);
// Submenús de Modo partida
put('Al iniciar un juego', ['gmboost', 'gmwallpaper', 'gmrelaunch', 'sub_gm_apps']);
put('Ajustes de Windows', ['gmwinmode', 'gmwinquiet']);
put('Programas en segundo plano', ['gmrefresh']);
// Submenús de Frame Generation
put('Motores', ['sub_fg_ls', 'sub_fg_opti']);
put('Hardware y diagnóstico', ['fg_gpu', 'fg_monitor', 'fg_hags', 'fg_limiter', 'fg_refresh']);
put('Lossless Scaling', ['fg_lsexe', 'fg_lstask', 'fg_lsrestore']);
put('OptiScaler', ['fg_optipkg', 'fg_optipatcher', 'fg_opticompat', 'fg_optiremove']);
// Submenú: Escalado con Magpie
put('Escalado con Magpie', ['magpiebackend', 'magpieexe', 'magpie']);

// 1.6 Lectura e idioma
put('Estudio y repaso', ['readermode', 'phrasesreview', 'audioengine']);
put('Traducción y tarjetas', ['sub_deepseek', 'sub_anki']);
// Submenús de Lectura
put('Traducción con IA', ['aiprovider', 'geminikey', 'geminimodel', 'geminiauto', 'geminirefresh', 'dskey', 'dsmodel']);
put('Conexión y sincronización', ['ankisyncnow', 'ankisyncexit', 'ankitest', 'ankiurl', 'ankiauto', 'ankiexe']);
put('Mazos y plantilla v2', ['ankideckwords', 'ankideck', 'ankiwordhint', 'ankiautograph', 'ankicreate', 'ankimodel', 'ankistyle', 'sub_anki_map']);
put('Asignación de campos', ['map_word', 'map_reading', 'map_meaning', 'map_sentence', 'map_translation', 'map_shot', 'map_audio']);

// 1.7 Conexiones y cuentas
put('Red local y dispositivos', ['connon', 'connname', 'sub_conn_devs', 'sub_conn_net']);
put('Streaming (Apollo y Moonlight)', ['sub_conn_apollo']);
put('Otros equipos', ['pcuse']);
put('Cuentas externas', ['sub_nintendo']);
// Submenús de Conexiones (PC principal)
put('Dispositivos vinculados', ['connadd', 'conndev', 'connrename', 'connrevoke']);
put('Red avanzada', ['connport', 'connaddrs']);
put('Servidor de streaming (Apollo)', ['connapp', 'conncreds', 'conncredsclear', 'conncursor']);
// Submenú: Nintendo Switch
put('Tiempo de juego', ['ntaccount', 'ntmin', 'ntimport']);
put('Álbum de capturas (Switch 2)', ['ntalbum', 'ntalbumkey', 'ntalbumauto', 'ntalbumnow']);
// PC cliente
put('PC principal', ['pcmode', 'pcwake', 'pcsync', 'pcaddr', 'pcunpair']);
put('Streaming (Moonlight)', ['pcstream', 'pcmoon']);
// Tablet
put('PC conectado', ['tabpc', 'tabstate', 'tabdisc']);

// 1.8 Sistema
put('Actualizaciones', ['update']);
put('Windows', ['bgtray', 'bgstart']);
put('Sesión', ['minimize', 'quit']);

export const groupOf = (id: string): string => GROUP[id] ?? (id.startsWith('gmapp:') ? 'Programas en segundo plano' : '');

/** Icono (clave de `SET_ICON` en icons.ts) de cada fila. */
const ICONS: Record<string, string> = {
  uihaptics: 'rumble', padspeaker: 'speaker', sound: 'speaker', fullscreen: 'expand', monitor: 'monitor', oncursor: 'cursor',
  audioout: 'headphones', audiocombo: 'pad', audiohotkey: 'key',
  theme: 'sun', motion: 'spark', view: 'grid', shotsview: 'image', shotsorder: 'sort', collstyle: 'layers',
  sgdbkey: 'lock', sgdbauto: 'download', sgdbnow: 'reload', sgdbgame: 'image',
  igdbid: 'key', igdbsecret: 'lock',
  combo: 'pad', mouse: 'mouse', hotkey: 'key', qmkey: 'key', qmpad: 'pad', qmmouse: 'mouse', qmhold: 'clock', qmpause: 'pause',
  capsound: 'speaker', cappeek: 'eye', caprumble: 'rumble', caponly: 'camera', magpiebackend: 'chip', magpieexe: 'folder', magpie: 'expand',
  connname: 'pc', connon: 'wifi', conndev: 'tablet', connrename: 'pencil', connrevoke: 'trash', connadd: 'plus',
  connport: 'plug', connaddrs: 'wifi', connapp: 'play', conncreds: 'lock', conncredsclear: 'trash', conncursor: 'cursor',
  pcuse: 'pc', pcmode: 'wifi', pcaddr: 'plus', pcstream: 'link', pcmoon: 'play', pcsync: 'reload', pcwake: 'power', pcunpair: 'close',
  root: 'folder', rescan: 'reload', addgame: 'plus', hidden: 'eyeOff', showhidden: 'eye',
  savesauto: 'save', savesprelaunch: 'reload', ludusavi: 'download', savesscan: 'search', playtime_suspend: 'clock', playtime_idle: 'clock', inputmouse: 'mouse', inputkeys: 'key',
  backup: 'shield', backupmedia: 'image', restore: 'history', autobackup: 'clock',
  goalvn: 'target', goaljvn: 'target', goalpc: 'target', goalswitch: 'target',
  dskey: 'lock', dsmodel: 'chip', ankiurl: 'link', ankitest: 'checks', ankisyncnow: 'reload', ankisyncexit: 'reload', ankiauto: 'play', ankiexe: 'folder', ankideckwords: 'cards', ankideck: 'cards', ankiwordhint: 'spark', ankiautograph: 'layers',
  ankicreate: 'plus', ankimodel: 'note', ankistyle: 'palette',
  audioengine: 'mic', phrasesreview: 'book', readermode: 'layers',
  liststalled: 'bell', liststalleddays: 'calendar', liststalledact: 'move', listautoplay: 'play',
  ntaccount: 'user', ntmin: 'clock', ntimport: 'download', ntalbum: 'album', ntalbumkey: 'lock', ntalbumauto: 'reload', ntalbumnow: 'download',
  update: 'download', bgtray: 'tray', bgstart: 'power', minimize: 'minimize', quit: 'close',
  tabpc: 'pc', tabstate: 'wifi', tabdisc: 'close',
  gmenabled: 'chip', gmwallpaper: 'image', gmboost: 'power', gmrelaunch: 'history',
  gmwinmode: 'sliders', gmwinquiet: 'bell', gmrefresh: 'reload',
  fg_gpu: 'chip', fg_monitor: 'monitor', fg_hags: 'sliders', fg_limiter: 'shield',
  fg_lsexe: 'folder', fg_lstask: 'lock', fg_lsrestore: 'history',
  fg_optipkg: 'download', fg_optipatcher: 'download', fg_opticompat: 'reload', fg_optiremove: 'trash',
  fg_refresh: 'reload',
  nx_engine: 'power', nx_panel: 'pad', nx_wizard: 'pad', nx_lightbar: 'spark', nx_lightbar_flash: 'spark', nx_sensations: 'sliders', nx_editor: 'sliders', nx_nintendo: 'pad', nx_swipe_profiles: 'pad', nx_osk_global: 'note', nx_default_mode: 'pad', nx_pad_bridge: 'link',
  nx_hidhide: 'shield', nx_network: 'wifi', nx_diagnostics: 'checks',
  nx_reclaim_auto: 'reload', nx_reclaim_now: 'reload', nx_restart: 'reload', nx_selftest: 'checks', nx_repair: 'sliders', nx_log: 'note',
  sub_vistas: 'grid', sub_sgdb: 'image', sub_audio: 'headphones',
  sub_milista: 'list', sub_goals: 'target', sub_input: 'mouse', sub_saves: 'save', sub_backup: 'shield',
  sub_qm_shortcuts: 'pad', sub_cap_shortcuts: 'camera',
  sub_nx_light: 'spark', sub_nx_profiles: 'sliders', sub_nx_hidhide: 'shield', sub_nx_diag: 'checks',
  sub_gm_config: 'sliders', sub_gm_apps: 'layers', sub_fg: 'fg', sub_fg_ls: 'fg', sub_fg_opti: 'download', sub_magpie: 'expand',
  sub_deepseek: 'chip', sub_anki: 'cards', sub_anki_map: 'note',
  aiprovider: 'chip', geminikey: 'key', geminimodel: 'spark', geminiauto: 'reload', geminirefresh: 'reload',
  sub_conn_devs: 'tablet', sub_conn_net: 'plug', sub_conn_apollo: 'play', sub_nintendo: 'console',
};
export const iconOf = (id: string): string => ICONS[id] ?? (id.startsWith('map_') ? 'note' : id.startsWith('gmapp:') ? 'layers' : 'sliders');

/** Texto del botón de las filas que hacen algo al pulsar A. */
const ACTION: Record<string, string> = {
  rescan: 'Escanear', addgame: 'Añadir', backup: 'Crear copia', restore: 'Elegir copia', sgdbnow: 'Buscar', sgdbgame: 'Elegir juego',
  connadd: 'Añadir', connrename: 'Renombrar', connrevoke: 'Quitar', conncredsclear: 'Olvidar', connapp: 'Crear',
  pcuse: 'Elegir PC', pcmode: 'Reconectar', pcaddr: 'Añadir', pcstream: 'Emparejar', pcsync: 'Sincronizar', pcwake: 'Encender', pcunpair: 'Desconectar',
  ankitest: 'Probar', ankisyncnow: 'Sincronizar', ankicreate: 'Crear', phrasesreview: 'Abrir', geminirefresh: 'Actualizar',
  ntimport: 'Importar', ntalbumnow: 'Traer', minimize: 'Minimizar', quit: 'Salir', tabdisc: 'Desconectar',
  gmrefresh: 'Actualizar', gmwinmode: 'Abrir', gmwinquiet: 'Abrir',
  fg_lstask: 'Crear tarea', fg_lsrestore: 'Restaurar', fg_optipkg: 'Descargar', fg_optipatcher: 'Descargar',
  fg_opticompat: 'Sincronizar', fg_optiremove: 'Limpiar', fg_refresh: 'Actualizar',
  nx_panel: 'Abrir', nx_wizard: 'Abrir', nx_lightbar: 'Abrir', nx_lightbar_flash: 'Probar', nx_sensations: 'Abrir', nx_editor: 'Abrir', nx_nintendo: 'Abrir', nx_network: 'Abrir', nx_diagnostics: 'Abrir', nx_osk_global: 'Abrir', nx_reclaim_now: 'Ejecutar', nx_restart: 'Reiniciar', nx_selftest: 'Probar ahora', nx_repair: 'Reparar', nx_log: 'Abrir',
};
/** Acciones que cierran, borran o desconectan: van en rojo. */
const DANGER = new Set(['quit', 'tabdisc', 'pcunpair', 'connrevoke', 'conncredsclear', 'fg_optiremove']);
/** Filas que solo informan: no tienen nada que abrir. */
const INFO = new Set(['tabpc', 'tabstate', 'connaddrs', 'fg_gpu', 'fg_monitor', 'fg_hags', 'fg_limiter']);

export type Control =
  | { kind: 'switch'; on: boolean; extra: string }
  | { kind: 'seg' }
  | { kind: 'cycle'; v: string }
  | { kind: 'action'; label: string; v: string; danger: boolean; disabled: boolean }
  | { kind: 'go'; v: string }
  | { kind: 'info'; v: string };

const YES_NO = /^(Sí|No)(?: · (.+))?$/;

/** Qué control enseña una fila según su id, su valor de ahora y si cambia con ‹ ›. */
export function controlOf(id: string, v: string, arrows: boolean): Control {
  if (id === 'theme') return { kind: 'seg' };
  const yn = YES_NO.exec(v);
  if (yn) return { kind: 'switch', on: yn[1] === 'Sí', extra: yn[2] ?? '' };
  if (arrows) return { kind: 'cycle', v };
  // «Pulsa otra vez» / «Pulsa A otra vez…»: la primera A ya armó la acción (desconectar, quitar…).
  if (/^Pulsa (?:A )?otra vez/.test(v)) return { kind: 'action', label: 'Pulsa otra vez', v: '', danger: true, disabled: false };
  if (id === 'restore' && v) return { kind: 'action', label: 'Restaurar', v, danger: true, disabled: false };
  if (id === 'update') {
    if (v.startsWith('Error')) return { kind: 'action', label: 'Reintentar', v: 'Error', danger: false, disabled: false };
    return /^(Instalar|Buscar ahora)/.test(v)
      ? { kind: 'action', label: v, v: '', danger: false, disabled: false }
      : { kind: 'info', v };
  }
  if (id === 'connapp') {
    if (v === 'Apollo no encontrado') return { kind: 'action', label: 'Crear', v, danger: false, disabled: true };
    if (v === 'Crear' || v === 'Actualizar') return { kind: 'action', label: v, v: '', danger: false, disabled: false };
  }
  if ((id === 'fg_optipkg' || id === 'fg_optipatcher') && /^v?\d/.test(v)) {
    return { kind: 'action', label: 'Actualizar', v, danger: false, disabled: false };
  }
  if (ACTION[id]) return { kind: 'action', label: ACTION[id], v: v === '—' ? '' : v, danger: DANGER.has(id), disabled: v === '—' };
  if (INFO.has(id)) return { kind: 'info', v };
  return { kind: 'go', v };
}

/** Cómo es la vista previa del panel derecho. */
export type PreviewKind =
  | 'theme' | 'titles' | 'shots' | 'coll'
  | 'pad' | 'keys' | 'mouse' | 'audio' | 'monitor' | 'goal'
  | 'sound' | 'fullscreen' | 'oncursor' | 'sgdb'
  | 'qm_hold' | 'qm_pause' | 'peek' | 'rumble' | 'caponly' | 'magpie'
  | 'gm_main' | 'gm_wall' | 'gm_prio' | 'gm_relaunch' | 'gm_win' | 'gm_app'
  | 'fg_gpu' | 'fg_mon' | 'fg_ls' | 'fg_opti'
  | 'nx_overview' | 'nx_drivers' | 'nx_lightbar' | 'nx_sensations' | 'nx_route' | 'nx_lifecycle'
  | 'conn_net' | 'conn_dev' | 'conn_pair' | 'conn_cursor'
  | 'lib_tree' | 'lib_hidden' | 'lib_saves' | 'lib_backup' | 'lib_input' | 'anki'
  | 'stalled' | 'autoplay' | 'nt_acc' | 'nt_min' | 'nt_album'
  | 'about_upd' | 'about_tray'
  | 'plain';
const PREVIEW: Record<string, PreviewKind> = {
  // General
  uihaptics: 'rumble', padspeaker: 'sound', sound: 'sound', fullscreen: 'fullscreen', monitor: 'monitor', oncursor: 'oncursor',
  audioout: 'audio', audiocombo: 'pad', audiohotkey: 'keys',
  // Apariencia
  theme: 'theme', motion: 'theme', view: 'titles', shotsview: 'shots', shotsorder: 'shots', collstyle: 'coll',
  sgdbkey: 'sgdb', sgdbauto: 'sgdb', sgdbnow: 'sgdb', sgdbgame: 'sgdb',
  igdbid: 'sgdb', igdbsecret: 'sgdb',
  // Mando
  combo: 'pad', mouse: 'mouse', hotkey: 'keys',
  qmkey: 'keys', qmpad: 'pad', qmmouse: 'mouse', qmhold: 'qm_hold', qmpause: 'qm_pause',
  capsound: 'sound', cappeek: 'peek', caprumble: 'rumble', caponly: 'caponly',
  magpiebackend: 'magpie', magpieexe: 'magpie', magpie: 'magpie',
  // Modo partida
  gmenabled: 'gm_main', gmwallpaper: 'gm_wall', gmboost: 'gm_prio', gmrelaunch: 'gm_relaunch',
  gmwinmode: 'gm_win', gmwinquiet: 'gm_win', gmrefresh: 'gm_win',
  // Frame Gen
  fg_gpu: 'fg_gpu', fg_hags: 'fg_gpu',
  fg_monitor: 'fg_mon', fg_limiter: 'fg_mon',
  fg_lsexe: 'fg_ls', fg_lstask: 'fg_ls', fg_lsrestore: 'fg_ls',
  fg_optipkg: 'fg_opti', fg_optipatcher: 'fg_opti', fg_opticompat: 'fg_opti', fg_optiremove: 'fg_opti', fg_refresh: 'fg_opti',
  // Motor de mandos
  nx_panel: 'nx_overview', nx_engine: 'nx_lifecycle', nx_wizard: 'nx_drivers',
  nx_lightbar: 'nx_lightbar', nx_lightbar_flash: 'nx_lightbar', nx_sensations: 'nx_sensations', nx_editor: 'nx_route', nx_nintendo: 'nx_route', nx_swipe_profiles: 'nx_route', nx_osk_global: 'nx_route',
  nx_default_mode: 'nx_route', nx_pad_bridge: 'nx_route', nx_network: 'nx_lifecycle', nx_diagnostics: 'nx_lifecycle',
  nx_hidhide: 'nx_drivers',
  nx_reclaim_auto: 'nx_drivers', nx_reclaim_now: 'nx_drivers',
  nx_restart: 'nx_lifecycle', nx_selftest: 'nx_lifecycle',
  nx_repair: 'nx_drivers', nx_log: 'nx_drivers',
  // Conexiones
  connname: 'conn_net', connon: 'conn_net', connport: 'conn_net', connaddrs: 'conn_net',
  connapp: 'conn_net', conncreds: 'conn_net', conncredsclear: 'conn_net',
  conndev: 'conn_dev', connrename: 'conn_dev', connrevoke: 'conn_dev',
  connadd: 'conn_pair', conncursor: 'conn_cursor',
  pcuse: 'conn_dev', pcmode: 'conn_dev', pcaddr: 'conn_dev', pcstream: 'conn_dev', pcmoon: 'conn_dev', pcsync: 'conn_dev', pcwake: 'conn_dev', pcunpair: 'conn_dev',
  // Biblioteca
  root: 'lib_tree', addgame: 'lib_tree',
  hidden: 'lib_hidden', showhidden: 'lib_hidden',
  savesauto: 'lib_saves', savesprelaunch: 'lib_saves', ludusavi: 'lib_saves', savesscan: 'lib_saves',
  playtime_suspend: 'lib_input', playtime_idle: 'lib_input', inputmouse: 'lib_input', inputkeys: 'lib_input',
  backup: 'lib_backup', backupmedia: 'lib_backup', restore: 'lib_backup', autobackup: 'lib_backup',
  goalvn: 'goal', goaljvn: 'goal', goalpc: 'goal', goalswitch: 'goal',
  dskey: 'anki', dsmodel: 'anki',
  ankiurl: 'anki', ankitest: 'anki', ankisyncnow: 'anki', ankisyncexit: 'anki', ankiauto: 'anki', ankiexe: 'anki',
  ankideckwords: 'anki', ankideck: 'anki', ankiwordhint: 'anki', ankiautograph: 'anki', ankicreate: 'anki', ankimodel: 'anki', ankistyle: 'anki',
  phrasesreview: 'anki', readermode: 'anki',
  // Mi lista
  liststalled: 'stalled', liststalleddays: 'stalled', liststalledact: 'stalled',
  listautoplay: 'autoplay',
  // Nintendo
  ntaccount: 'nt_acc', ntimport: 'nt_acc', ntmin: 'nt_min',
  ntalbum: 'nt_album', ntalbumkey: 'nt_album', ntalbumauto: 'nt_album', ntalbumnow: 'nt_album',
  // Acerca de
  update: 'about_upd', minimize: 'about_upd', quit: 'about_upd',
  bgtray: 'about_tray', bgstart: 'about_tray',
  tabpc: 'conn_net', tabstate: 'conn_net', tabdisc: 'conn_net',
  // Submenús
  sub_vistas: 'titles', sub_sgdb: 'sgdb', sub_audio: 'audio',
  sub_milista: 'stalled', sub_goals: 'goal', sub_input: 'lib_input', sub_saves: 'lib_saves', sub_backup: 'lib_backup',
  sub_qm_shortcuts: 'pad', sub_cap_shortcuts: 'pad',
  sub_nx_light: 'nx_lightbar', sub_nx_profiles: 'nx_route', sub_nx_hidhide: 'nx_drivers', sub_nx_diag: 'nx_lifecycle',
  sub_gm_config: 'gm_main', sub_gm_apps: 'gm_app', sub_fg: 'fg_gpu', sub_fg_ls: 'fg_ls', sub_fg_opti: 'fg_opti', sub_magpie: 'magpie',
  sub_deepseek: 'anki', sub_anki: 'anki', sub_anki_map: 'anki',
  sub_conn_devs: 'conn_dev', sub_conn_net: 'conn_net', sub_conn_apollo: 'conn_net', sub_nintendo: 'nt_acc',
};
export const previewOf = (id: string): PreviewKind => {
  if (id.startsWith('gmapp:')) return 'gm_app';
  if (id.startsWith('map_')) return 'anki';
  return PREVIEW[id] ?? 'plain';
};

/** Botones de un atajo del mando («start+rb» → ['start', 'rb']); vacío si está desactivado. */
export const comboButtons = (id: string): string[] => (!id || id === 'off' ? [] : id.split('+').filter(Boolean));

/** Teclas de un atajo de teclado («Ctrl+Shift+S» → ['Ctrl', 'Shift', 'S']); vacío si está desactivado. */
export const hotkeyKeys = (k: string): string[] => (!k || k === 'Desactivado' ? [] : k.split('+').map((s) => s.trim()).filter(Boolean));

/** «2 de 3» → { cur: 2, n: 3 }; si no se entiende, una sola pantalla. */
export function monitorPos(label: string): { cur: number; n: number } {
  const m = /(\d+)\s*de\s*(\d+)/.exec(label);
  if (!m) return { cur: 1, n: 1 };
  const n = Math.max(1, Math.min(6, +m[2]));
  return { cur: Math.max(1, Math.min(n, +m[1])), n };
}

/** Posición vertical de cada fila con los títulos de grupo intercalados (en px), y la altura total. */
export function layoutRows(groups: string[], rowH: number, headH: number): { y: number[]; heads: { g: string; y: number }[]; total: number } {
  const y: number[] = [];
  const heads: { g: string; y: number }[] = [];
  let at = 0;
  let prev: string | null = null;
  for (const g of groups) {
    if (g && g !== prev) { heads.push({ g, y: at }); at += headH; }
    prev = g;
    y.push(at);
    at += rowH;
  }
  return { y, heads, total: at };
}

/** Desplazamiento mínimo para que la fila `i` (con su título si es la primera del grupo) quepa en `view` px. */
export function scrollToRow(off: number, rowY: number, rowH: number, headAbove: number, view: number, total: number): number {
  let o = off;
  const top = rowY - headAbove;
  if (top < o) o = top;
  else if (rowY + rowH > o + view) o = rowY + rowH - view;
  return Math.max(0, Math.min(Math.max(0, total - view), o));
}
