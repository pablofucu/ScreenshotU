export interface PlatformCfg {
  id: string;
  name: string;
  folder: string;
  accent: number;
  icon: string;
}
export interface Config {
  root: string | null;
  /** Tema de la interfaz: claro o «Noche ahumada». */
  theme?: 'light' | 'dark';
  /** Juegos fijados arriba en «Jugando» de Mi lista (ids de título). */
  pinned?: string[];
  achievementsCardVariant?: number;
  titlesView: 'grid' | 'carousel';
  /** Cuadrícula de capturas continua o agrupada por días. */
  shotsView: 'grid' | 'days';
  /** Orden inicial de toda lista de capturas (el orden propio de un juego, elegido con Y, manda en ese juego). */
  shotsOrder: 'recent' | 'oldest';
  /** art = del juego (automático), rainbow = arcoíris, fixed = color fijo. */
  accentMode: 'art' | 'rainbow' | 'fixed';
  accentFixed: number;
  sound: boolean;
  /** Vibración háptica en menús, acciones y avisos: 'off' | 'soft' | 'normal'. */
  uiHaptics: 'off' | 'soft' | 'normal';
  /** Avisos puntuales exclusivos en el altavoz del mando (solo USB; nunca por la salida principal). */
  padSpeaker: boolean;
  platforms: PlatformCfg[];
  /** Atajo global de captura ("" = desactivado). */
  captureHotkey: string;
  /** Combinación de mando de captura, `boton+boton` ("off" = desactivada). */
  captureCombo: string;
  /** Botón del ratón que captura: "middle" | "x1" | "x2" ("" = desactivado). */
  captureMouse: string;
  /** Con Magpie: guardar la imagen escalada (lo que se ve) o la original del juego. */
  captureMagpie: 'scaled' | 'source';
  captureSound: boolean;
  /** Miniatura de la captura unos instantes sobre el juego. */
  capturePeek: boolean;
  /** Vibracion corta del mando al capturar con el. */
  captureRumble: boolean;
  /** Capturar solo dentro de un juego (no en el escritorio ni en otras aplicaciones). */
  captureOnlyGames: boolean;
  /** Ruta de Magpie.exe ("" = buscarlo solo). */
  magpieExe: string;
  /** Motor de escalado de Magpie: "sidecar" (VisorMagpie integrado) | "external" (Magpie.exe de respaldo). */
  magpieBackend: 'sidecar' | 'external';
  /** Modo del lector de novelas japonesas: "auto" (1 monitor -> overlay, 2+ -> navegador) | "overlay" | "browser". */
  readerMode: 'auto' | 'overlay' | 'browser';
  /** Mostrar atenuados los juegos ocultos. */
  showHidden: boolean;
  /** Clave de la API de SteamGridDB ("" = sin conexión). */
  sgdbKey: string;
  /** Descargar solos los grafismos que falten. */
  sgdbAuto: boolean;
  /** Credenciales opcionales de Twitch/IGDB para eventos y juegos de consola en el calendario de lanzamientos. */
  igdbClientId?: string;
  igdbClientSecret?: string;
  /** Proveedor de IA para traducción gráfica ("gemini" | "deepseek"). */
  aiProvider?: 'gemini' | 'deepseek';
  /** Clave de Gemini (Google AI Studio) para el gráfico de traducción v2. Solo la usa la app. */
  geminiKey?: string;
  /** Modelo principal de Gemini elegido. */
  geminiModel?: string;
  /** Saltar automáticamente al siguiente modelo de Gemini cuando se agote la cuota gratuita. */
  geminiAutoFallback?: boolean;
  /** Modelos de Gemini descubiertos en vivo para esta clave. */
  geminiModels?: string[];
  /** Clave de DeepSeek (traducir y explicar frases bajo demanda). Solo la usa la app. */
  deepseekKey: string;
  deepseekModel: string;
  /** AnkiConnect: URL, mazo y tipo de nota ("" = el propio, «Visor · Japonés») y campo que recibe cada dato en tipos ajenos ("" = no se envia). */
  ankiUrl: string;
  ankiDeck: string;
  ankiModel: string;
  ankiMap: AnkiMap;
  /** Mazo por defecto para tarjetas de palabra en contexto (`Japonés::Vocabulario`). */
  ankiDeckWords?: string;
  /** Mazo por defecto para tarjetas de frase completa (`Japonés::Frases`). */
  ankiDeckSentences?: string;
  /** Estilo Click Card en palabras: muestra la frase como pista táctil en el anverso. */
  ankiWordHint?: boolean;
  /** Generar el gráfico de traducción v2 en segundo plano al guardar una tarjeta sin traducir. */
  ankiAutoGraph?: boolean;
  /** Volcar la cola local a Anki y sincronizar con AnkiWeb automáticamente al cerrar la novela. */
  ankiSyncOnExit?: boolean;
  /** Diseño de la tarjeta del tipo de nota propio: limpio, escena, cuaderno, contexto. */
  ankiStyle: string;
  /** Abrir Anki minimizado al lanzar una novela japonesa. */
  ankiAutostart: boolean;
  /** Ruta de anki.exe ("" = buscarlo solo). */
  ankiExe: string;
  /** Atajo global que empieza/para la grabacion del audio del juego ("" = desactivado). */
  recordHotkey: string;
  /** Combinación de mando que cambia la salida de audio de Windows ("off" = desactivada). */
  audioCombo: string;
  /** Atajo global que cambia a la siguiente salida de audio ("" = desactivado). */
  audioHotkey: string;
  /** Menú sobre el juego: atajos (teclado, mando, ratón), mantener para forzar el cierre y pausa. */
  overlayHotkey: string;
  overlayCombo: string;
  overlayMouse: string;
  overlayHoldForce: boolean;
  overlayHoldMs: number;
  overlayPause: boolean;
  /** Copia automática de la base de datos al arrancar (cada 7 días, se conservan 5). */
  autoBackup: boolean;
  /** Abrir el visor en el monitor donde está el cursor al arrancar (en vez de en el último usado). */
  openOnCursor: boolean;
  /** Al cerrar el visor, seguir en segundo plano con icono en la bandeja (si no, se sale del todo). */
  keepInTray: boolean;
  /** Copiar las partidas guardadas de un juego al cerrarlo (si cambiaron). */
  savesAuto: boolean;
  /** En un PC cliente, comprobar y sincronizar partidas con el PC principal antes de abrir el juego. */
  savesPrelaunchSync: boolean;
  /** Carpeta de las copias de partidas ("" = la de la configuración). */
  savesDir: string;
  /** Meta diaria de lectura en minutos: novelas visuales y novelas japonesas (anillos de Inicio). */
  goalVn: number;
  goalJvn: number;
  goalPc: number;
  goalSwitch: number;
  /** Historial de metas por clave (`vn`, `jvn`, `pc`, `switch`): `[díaDesde, minutos]` en orden. Un cambio de meta vale desde el día siguiente. */
  goalHist: Record<string, [number, number][]>;
  /** Servidor para la app del móvil (misma red): activado y puerto. `remoteToken` es un resto del código fijo antiguo: ya no se usa. */
  remoteEnabled: boolean;
  remotePort: number;
  remoteToken: string;
  /** Identificador fijo de este PC (lo genera el núcleo): la tablet lo guarda en lugar de la IP. */
  remoteId: string;
  /** Arrancar con Windows en segundo plano (bandeja, sin ventana) para que la tablet conecte siempre. */
  startWithWindows: boolean;
  /** Ocultar el cursor del PC mientras dura un juego lanzado por streaming. */
  streamHideCursor: boolean;
  /** Orden de la lista de juegos por categoría (id de plataforma → orden; ausente = «last»). */
  titlesOrder: Record<string, TitleOrder>;
  /** Tamaño de las portadas: 0 = 5 por fila (por defecto) … 3 = 8 por fila. */
  titlesZoom: number;
  /** Estilo de la pestaña de las colecciones: Aurora o multicolor armonizada. */
  collectionsStyle: 'aurora' | 'multi';
  /** Estilo de movimiento: Cristal elástico (por defecto) o Burbuja. */
  motionStyle: 'cristal' | 'burbuja';
  /** «Mi lista · Juegos parados»: avisar de los juegos en «Jugando» sin jugar desde hace `listStalledDays` días. */
  listStalled: boolean;
  /** Días sin jugar (7 a 180). */
  listStalledDays: number;
  /** Nintendo: minutos mínimos de juego para ofrecer importar un juego de la consola (0 = todos). */
  nintendoMinMinutes: number;
  /** Álbum de la Switch 2: traerlo solo al abrir y cada hora. */
  nintendoAlbumAuto: boolean;
  /** Aviso del servicio externo (nxapi) del álbum aceptado. */
  nintendoAlbumAck: boolean;
  /** Qué hacer con ellos: preguntar, pasarlos a Pendiente o a Abandonado. */
  listStalledAction: 'ask' | 'pending' | 'dropped';
  /** Al lanzar un pendiente desde el visor, pasa a «Jugando». */
  listAutoPlay: boolean;
  /** Estadísticas de juego: contar clics, rueda y distancia del cursor (solo contadores). */
  inputMouse: boolean;
  /** Contar pulsaciones de teclado (solo cuántas, nunca cuáles). Desactivado por defecto. */
  inputKeys: boolean;
  /** No contar el tiempo jugado cuando el dispositivo está suspendido o en reposo. */
  playtimeIgnoreSuspend: boolean;
  /** Minutos sin entrada antes de dejar de contar tiempo jugado (0 = no pausar por inactividad). */
  playtimeIdleMinutes: number;
  /** Modo partida: apartar programas de fondo, detener Wallpaper Engine y dar prioridad al juego. */
  gameMode: GameModeConfig;
  /** Ruta manual de LosslessScaling.exe ("" = detección automática vía Steam AppID 993090). */
  losslessExe?: string;
  /** Ruta manual de PresentMon CLI ("" = detección automática). */
  presentmonExe?: string;
  /** Esquina y densidad recordadas del HUD nativo fijable. */
  hudPrefs?: HudPrefs;
  /** Modo de mando por defecto para Juegos PC cuando un juego está en «Automático». */
  nexusDefaultMode?: 'immersive' | 'native' | 'playstation';
  /** Puente directo de lectura DualSense en `pad.rs` cuando XInput está vacío (Modo nativo / PlayStation). */
  nexusPadBridge?: boolean;
  /** Arranca automáticamente el motor de mandos Nexus al abrir Visor. */
  nexusAutoStart?: boolean;
}

export type ActionLevel = 'ignore' | 'lower' | 'pause' | 'close';

export interface GameModeConfig {
  enabled: boolean;
  stopWallpaper: boolean;
  boostGame: boolean;
  relaunchClosed: boolean;
  rules: Record<string, ActionLevel>;
  disabledGames: string[];
}

export interface AppCandidate {
  key: string;
  label: string;
  instances: number;
  memoryBytes: number;
  action: ActionLevel;
  custom: boolean;
  suggestClose: boolean;
}

export interface PartidaStatus {
  active: boolean;
  wallpaperStopped: boolean;
  gameBoosted: boolean;
  loweredApps: number;
  pausedApps: number;
  closedApps: number;
  freedMb: number;
}

export interface WindowsGameInfo {
  gameModeEnabled: boolean | null;
  quietNotifications: boolean;
  wallpaperRunning: boolean;
}

/* ---------- Frame Generation (Lossless Scaling + OptiScaler) ---------- */

export type FgEngine = 'off' | 'auto' | 'optiScaler' | 'losslessScaling';
export type FgMode = 'fg2x' | 'rescue4k' | 'adaptive' | 'unlock30_60';
export type PerfModePref = 'auto' | 'on' | 'off';
export type FpsCapPref = { kind: 'auto' } | { kind: 'off' } | { kind: 'manual'; fps: number };
export type LsCaptureApi = 'auto' | 'dxgi' | 'wgc';
export type OptiDllChoice = 'auto' | 'dxgi' | 'winmm' | 'version';
export type OptiFgType = 'auto' | 'optiFg' | 'nukems' | 'noFg';
export type FgHealthStatus = 'healthy' | 'warning' | 'failed';
export type FgIssueCode =
  | 'f1LsNotActivated'
  | 'f2FgNotEngaged'
  | 'f3OverlayConflict'
  | 'f4GpuSaturated'
  | 'f5VramSpillover'
  | 'f6OptiInactiveOrHookFailed'
  | 'f7VsyncOrCapBypassed';
export type HudCorner = 'topLeft' | 'topRight' | 'bottomLeft' | 'bottomRight';
export type HudDensity = 'compact' | 'full';
export interface HudPrefs { corner: HudCorner; density: HudDensity }
export interface HudState { pinned: boolean; corner: HudCorner; density: HudDensity }
export type LsSessionPhase =
  | 'idle'
  | 'waitingFocus'
  | 'pausedQuickMenu'
  | 'blockedFse'
  | 'blockedUipi'
  | 'triggering'
  | 'active'
  | 'failed'
  | 'stopping';

export interface FgAdvanced {
  lsDelaySecs: number;
  lsFlowScale?: number | null;
  lsCaptureApi: LsCaptureApi;
  lsQueueTarget?: number | null;
  lsUnlockMultiplier: number;
  lsDrawFps: boolean;
  lsDualGpuId?: number | null;
  lsForceBorderless: boolean;
  optiDll: OptiDllChoice;
  optiFgType: OptiFgType;
  optiHudfix?: boolean | null;
  optiPatcher: boolean;
  optiDisableFlipMetering: boolean;
  onlineMultiplayer: boolean;
  healthMonitor: boolean;
}

export interface FrameGenPref {
  engine: FgEngine;
  mode: FgMode;
  performanceMode: PerfModePref;
  fpsCap: FpsCapPref;
  advanced: FgAdvanced;
}

export type GpuVendor = 'nvidia' | 'amd' | 'intel' | 'other';
export interface GpuInfo {
  index: number;
  name: string;
  vendor: GpuVendor;
  vendorId: number;
  dedicatedVramBytes: number;
  luidLow: number;
  luidHigh: number;
}
export interface MonitorInfo {
  device: string;
  width: number;
  height: number;
  refreshHz: number;
  hdrActive: boolean;
  vrrSupported: boolean;
  primary: boolean;
}
export interface HardwareSummary {
  windowsBuild: number;
  hagsEnabled: boolean | null;
  monitorCount: number;
  targetMonitor: MonitorInfo;
  primaryGpu: GpuInfo | null;
  gpus: GpuInfo[];
  dualGpuCapable: boolean;
}

export interface AntiCheatHit { kind: string; matchedPath: string }
export interface GameScanReport {
  installDir: string;
  realExePath?: string | null;
  injectionDir?: string | null;
  engine: 'unrealEngine' | 'unity' | 'generic';
  isGamePass: boolean;
  dx12Hint: boolean;
  upscalers: string[];
  antiCheat: AntiCheatHit[];
  existingDxgiDll: boolean;
}

export type LsScalingChoice = { kind: 'off' } | { kind: 'ls1'; sharpness: number };
export type LsFgMode = { kind: 'fixed'; multiplier: number } | { kind: 'adaptive'; targetFps: number };
export type LsCaptureChoice = 'dxgi' | 'wgc';

export interface LosslessPlan {
  scaling: LsScalingChoice;
  fgMode: LsFgMode;
  flowScale: number;
  performanceMode: boolean;
  queueTarget: number;
  captureApi: LsCaptureChoice;
  gsyncSupport: boolean;
  hdrSupport: boolean;
  multiDisplay: boolean;
  drawFps: boolean;
  preferredGpuId: number;
  dualGpuActive: boolean;
  delaySecs: number;
  forceBorderless: boolean;
  fpsCapBase: number | null;
  capHint: string | null;
  warnings: string[];
}

export interface OptiScalerPlan {
  injectionDir: string | null;
  dllName: string;
  fgType: OptiFgType;
  hudfix: boolean;
  loadAsiPlugins: boolean;
  spoofHags: boolean;
  forceReflex: number;
  disableFlipMetering: boolean;
  framerateLimitFinal: number | null;
  warnings: string[];
}

export type RoutedPlan =
  | { backend: 'disabled' }
  | ({ backend: 'optiScaler' } & OptiScalerPlan)
  | ({ backend: 'losslessScaling' } & LosslessPlan);

export interface OptiScalerFileEntry { relativePath: string; sha256: string }
export interface OptiScalerBackupEntry { relativePath: string; backupPath: string }
export interface OptiScalerManifest {
  targetDir: string;
  optiscalerVersion: string;
  optipatcherVersion?: string | null;
  injectionDllName: string;
  launchArgsAdded: string[];
  files: OptiScalerFileEntry[];
  originalBackups: OptiScalerBackupEntry[];
  installedMs: number;
}

export type OptiInstallState = 'healthy' | 'iniModified' | 'needsRepair' | 'missing';
export interface OptiInstallHealth {
  state: OptiInstallState;
  missingFiles: string[];
  modifiedFiles: string[];
  iniModified: boolean;
  iniIssues: string[];
}

export type CompatStatus = 'verified' | 'knownIssues' | 'incompatible' | 'unknown';
export interface OptiCompatAdvice {
  status: CompatStatus;
  matchedRule?: string | null;
  recommendedDll: OptiDllChoice;
  recommendedFgType: OptiFgType;
  hudfix: boolean;
  needsOptipatcher: boolean;
  notes: string;
  fromCache: boolean;
}

export interface InstalledPackage {
  version: string;
  sha256: string;
  assetName: string;
  dir: string;
  installedMs: number;
  sizeBytes: number;
}

export interface OptiPackagesStatus {
  optiscaler: InstalledPackage | null;
  optipatcher: InstalledPackage | null;
  compatUpdatedMs: number | null;
  compatEntries: number;
  packagesDir: string;
}

export interface OptiDeployOutcome {
  manifest: OptiScalerManifest;
  iniVerified: boolean;
  warnings: string[];
}

export interface UninstallReport {
  removedFiles: string[];
  restoredBackups: string[];
  warnings: string[];
}

export interface FgSessionHealth {
  status: FgHealthStatus;
  engineUsed: FgEngine;
  issues: FgIssueCode[];
  summary?: string | null;
  avgGameFps?: number | null;
  avgOutputFps?: number | null;
  low1pctFps?: number | null;
  peakVramMb?: number | null;
  recordedMs: number;
}

export interface GameFgOverview {
  pref: FrameGenPref;
  scan: GameScanReport | null;
  plan: RoutedPlan;
  manifest: OptiScalerManifest | null;
  installHealth: OptiInstallHealth | null;
  compat: OptiCompatAdvice;
  packages: OptiPackagesStatus;
  hw: HardwareSummary;
  lastHealth: FgSessionHealth | null;
  isEmulator: boolean;
}

export interface LosslessInstall {
  exePath: string;
  source: 'manual' | 'steam' | 'fallback';
  steamAppId?: string | null;
}

export interface CorruptedBackupInfo {
  present: boolean;
  path: string;
  modifiedMs?: number | null;
  sizeBytes: number;
}

export interface LosslessStatus {
  installed: boolean;
  install?: LosslessInstall | null;
  settingsPath?: string | null;
  settingsExists: boolean;
  running: boolean;
  overlayActive: boolean;
  visorElevated: boolean;
  lsElevated: boolean;
  uipiBlocked: boolean;
  elevatedTaskInstalled: boolean;
  dirtyTransaction: boolean;
  hasRestorableBackup: boolean;
  corruptedBackup?: CorruptedBackupInfo | null;
  hotkeyDisplay?: string | null;
}

export interface OverlayConflict {
  id: string;
  name: string;
  process: string;
  severity: 'warning' | 'info';
  advice: string;
}

export interface PreFlightReport {
  lossless: LosslessStatus;
  nvapiAvailable: boolean;
  limiterBackend: string;
  pendingNvapiRestore: boolean;
  overlayConflicts: OverlayConflict[];
  warnings: string[];
}

export interface RestoreOutcome {
  restored: boolean;
  fromBackup: string;
  corruptedBackupDetected: boolean;
  message: string;
}
/** Orden de la lista de juegos: última partida, A–Z o por color de la portada. */
export type TitleOrder = 'last' | 'az' | 'color';
export type TitlesTab = 'list' | 'coll' | 'all' | 'fin';
export interface AnkiMap { word: string; reading: string; meaning: string; sentence: string; translation: string; shot: string; audio: string }
export interface Shot {
  path: string;
  mtime: number;
  date: number;
  width: number;
  height: number;
  /** Tamaño en bytes. */
  size?: number;
  /** En colecciones o en el Álbum global: juego y categoría de origen. */
  game?: string;
  gid?: string;
  platId?: string;
}
/** Saga antigua (la usa la app del móvil); en el escritorio son `Collection`. */
export interface Saga { id: string; name: string; members: string[]; platform?: string | null; color?: number | null }
/** Colección: agrupación virtual de juegos de una sola categoría (no mueve ni copia capturas). `platform` null = saga
 *  antigua aún sin convertir; `color` null = automático, si no el índice en `RAINBOW`. */
export interface Collection { id: string; name: string; members: string[]; platform: string | null; color: number | null }
export interface SagaMember { id: string; name: string; cover: string | null }
/** Un color normalizado (`#rrggbb`) y si el texto encima debe ser oscuro. */
export interface Swatch { color: string; dark: boolean }
export interface AccentInfo { accent: Swatch; palette: Swatch[] }
export type SortMode = 'recent' | 'oldest' | 'favs' | 'name';
export type GameSource = 'manual' | 'emulator';
/** Estado de un juego; `none` = sin estado. */
export type GameStatus = 'none' | 'pending' | 'playing' | 'finished' | 'dropped';
export type MagpieMode = 'off' | 'auto' | '2x' | '4x';
/** App «Juego actual» de Apollo: si se encontró Apollo/Sunshine, si está creada y si apunta a otro visor/puerto. */
export interface StreamAppStatus { found: boolean; path: string; installed: boolean; outdated: boolean }
export interface MagpieStatus { exe: string; backend: 'sidecar' | 'external'; running: boolean; cunny: boolean; externalRunning?: boolean }
/** Cifras de un juego guardadas en la base (no viajan con la biblioteca). `activeMs` solo cuenta las partidas en las que se midió (`measuredMs`). */
export interface GameStatsDb {
  runCount: number;
  firstPlayedMs: number | null;
  activeMs: number;
  measuredMs: number;
  longestActiveMs: number;
  longestActiveAt: number | null;
  /** Entrada de las partidas medidas: totales y picos por minuto (0 = nada medido). */
  clicks: number;
  wheel: number;
  mouseDist: number;
  keys: number;
  pad: number;
  peakCpm: number;
  peakKpm: number;
  peakPpm: number;
}
/** Estado del acceso desde el móvil. `error`: último fallo al abrir el puerto (p. ej. en uso). */
/** Solicitud de emparejamiento pendiente en el PC principal (evento `pair-request` y comando `pair_pending`). */
export interface PairRequestInfo { id: string; name: string; kind: string; digits: string; ip: string; expiresMs: number }
/** Billete de un solo uso: `ticket` para escribirlo, `qr` es el texto del QR v2. */
export interface PairTicketInfo { ticket: string; expiresMs: number; qr: string }
export type ApolloWebState = 'noCredentials' | 'badCredentials' | 'apolloOff' | 'incompatible' | 'ok';
/** Estado de la API web de Apollo; la contraseña guardada nunca vuelve a la interfaz. */
export interface ApolloWebInfo { state: ApolloWebState; hasCredentials: boolean }
export interface RemoteInfo { enabled: boolean; running: boolean; port: number; addresses: string[]; id: string; name?: string; link: string; qr: string; error: string | null }
/** Dispositivo emparejado con este PC (tablet u otro PC); `apolloId` = streaming emparejado. */
export interface PairedDevice { id: string; name: string; kind: string; createdMs: number; lastSeenMs: number; appVersion: string; api: number; revoked: boolean; apolloId: string | null }
/** Tiempo de consola (Nintendo) ya sumado al del juego; solo en fichas de la categoría Switch. */
export interface ConsoleTime {
  seconds: number;
  firstPlayed: number | null;
  lastPlayed: number | null;
  /** `[inicio_del_día_ms, minutos]` de todos los días guardados con tiempo. */
  days: Array<[number, number]>;
  /** De dónde salen la mayoría de los días recientes: `history` o `parental`. */
  source: string;
}

/** Un juego de la cuenta Nintendo (importación). */
export interface NxItem { nxId: string; name: string; minutes: number; lastPlayed: number | null; imageUrl: string | null; platform: string | null }
/** Ficha o carpeta de la categoría Switch con la que se puede enlazar. */
export interface NxCandidate { gameId: string | null; folder: string; name: string }
export interface NxNewGroup { name: string; items: NxItem[] }
export interface NxLinkItem { item: NxItem; target: NxCandidate }
export interface NxDoubtItem { item: NxItem; options: NxCandidate[] }
export interface NxPreview {
  nuevos: NxNewGroup[];
  enlazados: NxLinkItem[];
  dudosos: NxDoubtItem[];
  /** Sin ficha y por debajo del mínimo: se pueden añadir a mano. */
  excluidos: NxItem[];
  ignorados: NxItem[];
  demos: number;
  minMinutes: number;
}
export type NxChoice =
  | { action: 'create'; nxIds: string[]; name: string }
  | { action: 'link'; nxId: string; gameId: string | null; folder: string | null }
  | { action: 'ignore'; nxId: string };
export interface NxReport { created: Array<{ gameId: string; name: string; nxIds: string[]; imageUrl: string | null }>; linked: number; ignored: number; skipped: string[] }

export interface Title {
  name: string;
  cover: string | null;
  /** Banner 1920x620 (hero.*) de la carpeta. */
  hero: string | null;
  /** Logo transparente (logo.png|webp) de la carpeta. */
  logo: string | null;
  shots: Shot[];
  /** Nombre real de la carpeta bajo la plataforma. */
  folder: string;
  /** Ruta completa de la carpeta de capturas (puede no existir aún). */
  dir: string;
  hasFolder: boolean;
  gameId: string | null;
  source: GameSource | null;
  launchable: boolean;
  /** Entrada manual: se puede quitar de la lista. */
  removable: boolean;
  lastPlayed: number | null;
  playSeconds: number;
  /** El emulador; null en juegos manuales o sin lanzador. */
  launcher: string | null;
  /** Partidas registradas (0 si solo hay tiempo del formato antiguo). */
  sessions: number;
  firstPlayed: number | null;
  /** Minutos jugados por día en los últimos 7 días locales; el último es hoy. */
  week: number[];
  /** Partidas `[inicio, fin]` en ms reales, de la más antigua a la más reciente. */
  plays: Array<[number, number]>;
  /** Id estable (id del lanzador o plataforma/carpeta). */
  id: string;
  /** PCs cliente que lo tienen instalado (multi-PC). */
  installedOn?: Array<{ deviceId: string; name: string }>;
  hidden: boolean;
  /** Acento extraído del hero y la portada (null si no hay arte con color). */
  accent: AccentInfo | null;
  /** Acento manual `#rrggbb`. */
  accentOverride: string | null;
  sortMode: SortMode | null;
  /** Escalado con Magpie al lanzarlo (null = nunca se activó). */
  magpieMode?: MagpieMode | null;
  /** Lo último aplicado: «1280×720 → 2x · CuNNy 8x32». */
  magpieSummary?: string | null;
  /** Estado del juego (null = sin estado) y, si está terminado, cuándo (ms desde epoch). */
  status?: Exclude<GameStatus, 'none'> | null;
  finishedMs?: number | null;
  /** Nota de 1 a 5 (solo terminados), sitio entre los pendientes, cuándo se fijó el estado y «dejarlo» ante el aviso de juego parado. */
  rating?: number | null;
  listPos?: number | null;
  statusMs?: number | null;
  snoozeMs?: number | null;
  /** Fecha de lanzamiento (null = sin poner): a mano o sacada de SteamGridDB (`auto`). */
  release?: ReleaseDate | null;
  /** Solo en la vista de capturas de una colección: los juegos que la forman. */
  members?: SagaMember[];
  /** Tiempo de la consola ya incluido en `playSeconds` (solo Switch, con cuenta de Nintendo). */
  console?: ConsoleTime | null;
}
export interface HiddenEntry { id: string; name: string; platform: string }
/** Fecha de lanzamiento: año siempre; mes (1-12) y día opcionales. `auto` = sacada de SteamGridDB (se puede sustituir sola). */
export interface ReleaseDate { year: number; month?: number | null; day?: number | null; auto?: boolean }
export interface NewGame {
  kind: 'exe' | 'emulator' | 'captures' | 'steam';
  name: string;
  exe: string;
  args: string;
  rom: string;
  platform: string;
  /** Grafismos opcionales: se copian a la carpeta del juego. */
  hero: string;
  logo: string;
  cover: string;
}
export interface AddReport { notes: string[] }
/** Subcarpeta de un directorio de juegos con los ejecutables que contiene (el más probable primero). */
export interface DirCandidate { folder: string; name: string; exes: string[] }
export interface DirScan { candidates: DirCandidate[]; empty: number; known: number }
export interface BackupResult { path: string; size: number; mediaFiles: number }
export interface RestorePreview { dbVersion: number; size: number; hasConfig: boolean; mediaFiles: number }
export interface StartupNotice { kind: 'error' | 'info'; message: string }
export interface ImportReport { copied: string[]; skipped: string[] }
export interface MoveReport { moved: Array<[string, string]>; failed: string[] }
/** `trashed`: rutas que ya no están (mandadas a la Papelera); `failed`: errores legibles. */
export interface TrashReport { trashed: string[]; failed: string[] }
/** Dispositivo de reproducción de Windows. */
export interface AudioOutput { id: string; name: string; short: string; default: boolean }
export interface Achievement {
  appId: string;
  apiName: string;
  displayName: string;
  description: string;
  hidden: boolean;
  icon?: string | null;
  iconGray?: string | null;
  earned: boolean;
  unlockedAt?: number | null;
  source?: string | null;
  evidence?: string | null;
}
/** Logro desbloqueado en un rango (resumen semanal). `unlockedAt` en segundos; `pct`, rareza global si se conoce. */
export interface WeekAch { gameId: string; displayName: string; icon: string | null; unlockedAt: number; pct: number | null }

export interface GameAchOverview {
  gameId: string;
  appId: string;
  total: number;
  unlocked: number;
  rareUnlocked: number;
  lastUnlockedAt: number | null;
  /** `[conseguidos, total]` por nivel de rareza: 0 legendario … 4 común, 5 sin rareza. */
  levels: Array<[number, number]>;
}
export interface GlobalAchItem {
  gameId: string;
  appId: string;
  apiName: string;
  displayName: string;
  description: string;
  icon: string | null;
  unlockedAt: number;
  pct: number | null;
}
export interface AchievementsOverview {
  totalUnlocked: number;
  totalAchievements: number;
  completedGames: number;
  rareUnlocked: number;
  games: GameAchOverview[];
  recent: GlobalAchItem[];
  rarest: GlobalAchItem[];
}

export interface AchievementSummary {
  appId: string;
  total: number;
  unlocked: number;
  pct: number;
  variant: number;
  lastUnlocked?: Achievement | null;
  recent: Achievement[];
  weekUnlocked: number[];
  rarityCounts: [number, number, number];
  nextTarget?: Achievement | null;
}
export interface GameDetection {
  group: number;
  dllState: string;
  callsSteam: boolean;
  steamstub: boolean;
  hasSettings: boolean;
  appId?: string | null;
}
export type BackendEvent =
  | { type: 'audio-outputs'; outputs: AudioOutput[] }
  | { type: 'capture-saved'; name: string }
  | { type: 'capture-error'; message: string }
  | { type: 'pending-shots-synced'; count: number }
  | { type: 'shots-trashed'; paths: string[] }
  | { type: 'learn-pad'; combo: string; connected: boolean; done: boolean }
  | { type: 'main-pad'; connected: boolean; focused: boolean; buttons: number; lx: number; ly: number; rx: number; ry: number }
  | { type: 'learn-key'; key: string }
  | { type: 'game-started'; id: string; name: string }
  | { type: 'game-exited'; id: string; name: string; seconds: number }
  | { type: 'magpie-status'; id: string; message: string; error: boolean }
  | { type: 'achievement-unlocked'; gameId: string; appId: string; achievement: Achievement };
export interface Platform extends PlatformCfg {
  titles: Title[];
}
export interface Library {
  platforms: Platform[];
  /** Juegos ocultos (para la lista de Ajustes). */
  hidden: HiddenEntry[];
}

export interface Backend {
  readonly isTauri: boolean;
  loadConfig(): Promise<Config>;
  saveConfig(c: Config): Promise<void>;
  pickFolder(title?: string): Promise<string | null>;
  scan(): Promise<Library>;
  /** La biblioteca del último escaneo (para pintar al instante al abrir); solo en la app. */
  cachedScan?(): Promise<Library | null>;
  /** URL de la miniatura (480 px) de una imagen. */
  thumb(path: string, signal?: AbortSignal): Promise<string>;
  /** URL de la imagen original (para el visor). */
  fullUrl(path: string): string;
  previewUrl(path: string): string;
  /** URL de un grafismo (hero, logo) sin miniaturizar; cambia al recargar los grafismos. */
  artUrl(path: string): string;
  /** Fuerza a releer los grafismos (nueva URL). */
  bustArt(): void;
  prefetch(paths: string[]): void;
  getFavorites(): Promise<string[]>;
  setFavorite(path: string, on: boolean): Promise<void>;
  toggleFullscreen(): Promise<void>;
  isFullscreen(): Promise<boolean>;
  /** Monitor donde está el visor («1 de 2 · 2560×1440 · principal»). */
  windowMonitor(): Promise<string>;
  /** Pasa el visor al monitor siguiente (1) o anterior (-1); devuelve el nuevo. */
  nextMonitor(dir: number): Promise<string>;
  exit(): Promise<void>;
  /** Cierra el visor: a la bandeja si `keepInTray` está activado, si no, del todo (como `exit`). */
  closeMain(): Promise<void>;
  /** Minimiza el visor a la barra de tareas. */
  minimizeMain(): Promise<void>;
  /** Apaga el PC. */
  suspendPc(): Promise<void>;
  /** MAC del PC (para Wake-on-LAN desde la tablet). */
  pcMac(): Promise<string | null>;
  /** Salidas de audio de Windows (la predeterminada marcada). */
  audioOutputs(): Promise<AudioOutput[]>;
  /** Pone una salida como predeterminada; devuelve la lista actualizada. */
  setAudioOutput(id: string): Promise<AudioOutput[]>;
  /** Empieza (o deja) de esperar una combinación del mando; llegan eventos `learn-pad`. */
  learnPad(on: boolean): Promise<void>;
  /** Suelta el atajo global de captura mientras se elige otro (y lo vuelve a registrar). */
  hotkeySuspend(suspend: boolean): Promise<void>;
  /** Empieza (o deja) de esperar una tecla F1-F24 desde Rust; llegan eventos `learn-key`. */
  learnKey(on: boolean): Promise<void>;
  /** Lanza un juego añadido (ejecutable o emulador). */
  launch(gameId: string): Promise<void>;
  /** Aviso sobre el juego a la hora `at` (ms) si la partida de `gameId` sigue en marcha (meta de lectura cumplida). */
  goalNotice(gameId: string, at: number, text: string, days: number, key: string, sub?: string): Promise<void>;
  openFolder(path: string): Promise<void>;
  addGame(g: NewGame): Promise<AddReport>;
  /** Busca juegos (ejecutables) en las subcarpetas de un directorio. */
  scanGamesDir(dir: string): Promise<DirScan>;
  setHidden(e: HiddenEntry, hidden: boolean): Promise<void>;
  setAccentOverride(id: string, color: string | null): Promise<void>;
  setSortPref(id: string, mode: SortMode): Promise<void>;
  /** Escalado con Magpie de un juego; se aplica al lanzarlo. */
  setMagpieMode(id: string, mode: MagpieMode): Promise<void>;
  /** Estado del juego (`none` lo quita); terminado guarda la fecha (`finishedMs`, hoy por defecto) y la nota (1-5; 0 = sin nota). */
  setTitleStatus(id: string, status: GameStatus, finishedMs?: number | null, rating?: number | null): Promise<void>;
  /** Fecha de lanzamiento puesta a mano (null la quita). */
  setReleaseDate(id: string, date: { year: number; month: number | null; day: number | null } | null): Promise<void>;
  /** Cifras del juego que no viajan con la biblioteca: lanzamientos, primer inicio y tiempo interactivo. */
  gameStats(id: string): Promise<GameStatsDb>;
  /** Orden manual de «Mi lista › Pendientes»: los ids de izquierda a derecha. */
  setPendingOrder(ids: string[]): Promise<void>;
  /** «Dejarlo» ante el aviso de juegos parados: no se vuelve a preguntar hasta que se jueguen otra vez. */
  snoozeStalled(ids: string[]): Promise<void>;
  magpieStatus(): Promise<MagpieStatus>;
  /** Modo partida: lista de programas abiertos (sin intocables) con su RAM y acción efectiva. */
  partidaCandidates(): Promise<AppCandidate[]>;
  /** Estado resumido del Modo partida activo. */
  partidaStatus(): Promise<PartidaStatus>;
  /** Estado de solo lectura de ajustes de Windows relevantes para jugar. */
  windowsGameInfo(): Promise<WindowsGameInfo>;
  /** Abre una página concreta de Configuración de Windows (`ms-settings:...`). */
  openWindowsSetting(uri: string): Promise<void>;
  /** Frame Generation: hardware del monitor objetivo, GPUs, HAGS, VRR y HDR. */
  fgHardwareInfo(): Promise<HardwareSummary>;
  /** Frame Generation: resumen completo por juego (preferencia, escáner, plan, manifiesto, compatibilidad y salud). */
  fgGameOverview(id: string): Promise<GameFgOverview>;
  /** Frame Generation: guarda la preferencia de un juego (excluyente con Magpie). */
  fgSetPref(id: string, pref: FrameGenPref): Promise<void>;
  /** Frame Generation: diagnóstico completo de pre-vuelo (Lossless Scaling, NVAPI, overlays). */
  fgPreflightCheck(): Promise<PreFlightReport>;
  /** Frame Generation: restaura el backup original de Settings.xml de Lossless Scaling. */
  fgLosslessRestoreBackup(): Promise<RestoreOutcome>;
  /** Frame Generation: crea la tarea programada elevada de Lossless Scaling. */
  fgCreateLsTask(): Promise<void>;
  /** OptiScaler: estado de paquetes descargados y caché de compatibilidad. */
  fgOptiPackagesStatus(): Promise<OptiPackagesStatus>;
  /** OptiScaler: descarga desde GitHub la última versión oficial (+ OptiPatcher opcional). */
  fgOptiDownloadPackages(includePatcher?: boolean): Promise<OptiPackagesStatus>;
  /** OptiScaler: sincroniza la caché local de compatibilidad. */
  fgOptiSyncCompat(): Promise<OptiPackagesStatus>;
  /** OptiScaler: borra la caché local de paquetes descargados. */
  fgOptiRemovePackages(): Promise<OptiPackagesStatus>;
  /** OptiScaler: instala el paquete y parchea OptiScaler.ini en el juego. */
  fgOptiInstall(id: string): Promise<OptiDeployOutcome>;
  /** OptiScaler: repara DLLs e INI de OptiScaler en el juego. */
  fgOptiRepair(id: string): Promise<OptiDeployOutcome>;
  /** OptiScaler: desinstalación 1-clic con restauración de DLLs originales. */
  fgOptiUninstall(id: string): Promise<UninstallReport>;
  /** App «Juego actual» en Apollo: si se encuentra, si está creada y si está al día. */
  streamAppStatus(): Promise<StreamAppStatus>;
  /** Crea o actualiza «Juego actual» en Apollo y reinicia su servicio (pide permisos de administrador). */
  streamAppInstall(): Promise<StreamAppStatus>;
  /** Acceso desde el móvil: dirección, código y si el servidor está en marcha. */
  remoteInfo(): Promise<RemoteInfo>;
  /** Dispositivos emparejados (solo en el escritorio del PC principal). */
  devicesList(): Promise<PairedDevice[]>;
  deviceRename(id: string, name: string): Promise<void>;
  /** Quita un dispositivo (y su streaming en Apollo): tendrá que emparejarse otra vez. */
  deviceRevoke(id: string): Promise<void>;
  /** Nombre de este equipo para los demás dispositivos (vacío = el de Windows). */
  setDeviceName(name: string): Promise<RemoteInfo>;
  /** Solicitudes de emparejamiento que esperan aprobación. */
  pairPending(): Promise<PairRequestInfo[]>;
  pairApprove(id: string): Promise<void>;
  pairReject(id: string): Promise<void>;
  /** Billete nuevo (5 minutos) con el texto del QR; sustituye al anterior. */
  pairTicketNew(): Promise<PairTicketInfo>;
  pairTicketCancel(): Promise<void>;
  /** Direcciones `ip:puerto` de este PC (vacío si el servidor no está en marcha). */
  hostAddrs(): Promise<string[]>;
  apolloCredsSet(user: string, pass: string): Promise<ApolloWebInfo>;
  apolloCredsClear(): Promise<ApolloWebInfo>;
  apolloWebState(): Promise<ApolloWebInfo>;
  /** Colecciones guardadas (las sagas antiguas sin categoría vienen con `platform` null). */
  getCollections(): Promise<Collection[]>;
  saveCollections(list: Collection[]): Promise<Collection[]>;
  /** Una vez, con la biblioteca cargada: pasa las sagas antiguas a colecciones de la categoría donde tienen más juegos
   *  (`platforms` = id de juego → id de categoría). Devuelve la lista final. */
  convertCollections(platforms: Record<string, string>): Promise<Collection[]>;
  /** Elige imágenes (png, jpg, jpeg, webp). */
  pickImages(): Promise<string[]>;
  /** Copia imágenes a la carpeta de un juego. */
  importShots(dir: string, paths: string[], onProgress: (done: number, total: number) => void): Promise<ImportReport>;
  /** Mueve capturas a la carpeta de otro juego (dentro de la biblioteca). */
  moveShots(paths: string[], targetDir: string): Promise<MoveReport>;
  /** Manda capturas a la Papelera de Windows (nunca borrado definitivo). */
  trashShots(paths: string[]): Promise<TrashReport>;
  /** Datos de la partida en curso para el menú sobre el juego (así no recorre la biblioteca en mitad del juego). */
  quickmenuSetContext(ctx: unknown): Promise<void>;
  reveal(path: string): Promise<void>;
  /** Archivos soltados sobre la ventana. */
  onFilesDropped(cb: (paths: string[]) => void): void;
  removeGame(gameId: string): Promise<void>;
  /** Pasa un juego añadido a mano a otra categoría (mueve su carpeta de capturas). */
  moveGamePlatform(gameId: string, platform: string): Promise<void>;
  /** Cambia el ejecutable y/o la carpeta de trabajo de un juego .exe añadido a mano (`undefined` = no se toca; "" = la del ejecutable). */
  setGamePaths(gameId: string, exe?: string, workdir?: string): Promise<void>;
  setGameLaunch(opts: { id: string | null; name: string; platform: string; folder: string; exe: string; viaSteam: boolean }): Promise<string>;
  pickFile(kind: 'exe' | 'rom' | 'image'): Promise<string | null>;
  /** Diálogo de guardar: devuelve la ruta elegida o null. */
  pickSaveZip(defaultName: string): Promise<string | null>;
  /** Diálogo de abrir: un .zip de copia de seguridad. */
  pickZip(): Promise<string | null>;
  /** Crea el .zip de copia de seguridad. */
  backupCreate(dest: string, includeMedia: boolean): Promise<BackupResult>;
  /** Extrae y valida un .zip; no cambia nada hasta `restoreApply`. */
  restorePrepare(zip: string): Promise<RestorePreview>;
  restoreCancel(): Promise<void>;
  /** Reinicia la aplicación; al arrancar se sustituyen la base y la configuración. */
  restoreApply(): Promise<void>;
  /** Avisos nacidos al arrancar (p. ej. la base de datos no se pudo abrir). Se entregan una vez. */
  startupNotices(): Promise<StartupNotice[]>;
  /** Archivo de eventos del núcleo */
  getGameAchievements(gameId: string, appId?: string): Promise<Achievement[]>;
  getAchievementsSummary(gameId: string, appId?: string): Promise<AchievementSummary | null>;
  /** Logros desbloqueados entre dos instantes (ms), del más reciente al más antiguo. */
  weekAchievements(fromMs: number, toMs: number): Promise<WeekAch[]>;
  /** Vitrina global de logros: resumen por juego, recientes y más raros (solo BD). */
  achievementsOverview(): Promise<AchievementsOverview>;
  setAchievementsCardVariant(gameId: string, variant: number): Promise<void>;
  getAchievementsCardVariant(gameId: string): Promise<number>;
  detectGameSteamworks(gameDir: string, exePath?: string): Promise<GameDetection>;
  /** Calendario de lanzamientos seguidos (VNDB, Steam, IGDB opcional y manual). */
  releasesList?(): Promise<ReleaseItem[]>;
  releasesAdd?(input: NewReleaseInput): Promise<ReleaseItem>;
  releasesUpdate?(input: UpdateReleaseInput): Promise<ReleaseItem | null>;
  releasesRemove?(id: number): Promise<boolean>;
  releasesSearch?(query: string, source: string): Promise<ReleaseCandidate[]>;
  releasesDiscover?(): Promise<ReleaseDiscoverResult>;
  releasesRefresh?(force: boolean): Promise<ReleaseRefreshResult>;
  releasesOpenUrl?(url: string): Promise<void>;
  releasesReorderWishlist?(cat: ReleaseCat, ids: number[]): Promise<ReleaseItem[]>;
  releasesReconcileLibrary?(steamIds: string[], normNames: string[]): Promise<ReleaseItem[]>;
  releasesSendToPending?(id: number): Promise<SendToPendingResult>;
  onEvent(cb: (e: BackendEvent) => void): void;
}

/* ---------- Calendario de lanzamientos ---------- */
export type ReleaseSource = 'vndb' | 'steam' | 'igdb' | 'manual';
export type ReleaseCat = 'switch' | 'pc' | 'vn' | 'jvn';

export interface ReleaseItem {
  id: number;
  title: string;
  cat: ReleaseCat;
  year: number;
  month: number | null;
  day: number | null;
  manualDate: boolean;
  prevYear: number | null;
  prevMonth: number | null;
  prevDay: number | null;
  shiftedAtMs: number | null;
  source: ReleaseSource;
  extId: string;
  coverUrl: string | null;
  coverLocal: string | null;
  screenshots: string[];
  trailerUrl: string | null;
  trailerTitle: string | null;
  summary: string;
  note: string;
  lastCheckedMs: number | null;
  addedMs: number;
  inWishlist: boolean;
  wishPos: number | null;
}

export interface ReleaseCandidate {
  title: string;
  cat: ReleaseCat;
  year: number;
  month: number | null;
  day: number | null;
  source: ReleaseSource;
  extId: string;
  coverUrl: string | null;
  screenshots: string[];
  trailerUrl: string | null;
  trailerTitle: string | null;
  summary: string;
}

export interface ReleaseEvent {
  id: string;
  name: string;
  dateLabel: string;
  source: 'igdb' | 'vndb' | 'steam';
  startTime: number | null;
  color: string;
  games: ReleaseCandidate[];
}

export interface NewReleaseInput {
  title: string;
  cat: ReleaseCat;
  year: number;
  month: number | null;
  day: number | null;
  manualDate?: boolean;
  source: ReleaseSource;
  extId: string;
  coverUrl: string | null;
  coverLocal?: string | null;
  screenshots?: string[];
  trailerUrl?: string | null;
  trailerTitle?: string | null;
  summary?: string;
  note?: string;
}

export interface UpdateReleaseInput {
  id: number;
  title?: string;
  cat?: ReleaseCat;
  year?: number;
  month?: number | null;
  day?: number | null;
  manualDate?: boolean;
  note?: string;
  inWishlist?: boolean;
}

export interface SendToPendingResult {
  titleId: string;
  platformId: string;
  items: ReleaseItem[];
}

export interface ReleaseDiscoverResult {
  events: ReleaseEvent[];
  igdbConfigured: boolean;
  errors: string[];
}

export interface ReleaseRefreshResult {
  items: ReleaseItem[];
  checked: number;
  shifted: string[];
}

/* Emparejamiento del PC cliente (comandos `client_pair_*` de Tauri; se llaman con `invoke`, no son del Backend). */

/** `client_pair_request(addr)`: el numero de 4 cifras sale igual en los dos PCs. */
export interface PairRequestOut { requestId: string; digits: string; expiresMs: number; hostName: string }

/** `client_pair_wait(addr, requestId)`: con `pending` hay que volver a llamar; `approved` ya ha guardado la conexion. */
export interface PairWaitOut { status: 'pending' | 'approved' | 'rejected' | 'expired'; info: ClientInfoOut | null }

/** Evento `client-unpaired`: el PC principal ya no reconoce a este equipo (token borrado). */
export interface ClientUnpairedEvent { hostName: string; hostId: string }

/** Forma de `client_info`. */
export interface ClientInfoOut {
  mode: 'host' | 'client'; hostId: string; hostName: string; hostAddr: string; hostAddrs: string[]; hostMac: string;
  deviceId: string; deviceName: string; moonlightPath: string; moonlightFound: string; suggestedName: string;
}
