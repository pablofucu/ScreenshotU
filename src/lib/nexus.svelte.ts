/* Motor de mandos (DualSense / DS4Windows Nexus):
 * Estado reactivo para la sección «Ajustes › Motor de mandos» y el asistente «Estación DualSense»
 * (Alia5 VIIPER, usbip-win2, HidHide, Reclaim Steam Input, FakerInput, reparación y log redactado). */
import { blip } from './sound';
import { app } from './store.svelte';
import { openSettings, setSection, settingSections, toast, toastErr } from './controller.svelte';
import { IS_TABLET } from './backend';
import {
  isTauriRuntime,
  nexusApplyProfile,
  nexusConfigureSlot,
  nexusControllers,
  nexusDetectDualSense,
  nexusDeviceOptions,
  nexusDisconnectBt,
  nexusGamePadInfo,
  nexusHapticsGet,
  nexusHapticsSet,
  nexusHapticsTest,
  nexusHasPendingCheckpoint,
  nexusLifecycleSelfTest,
  nexusLightbarConfig,
  nexusLightbarFlash,
  nexusLightbarReset,
  nexusLightbarSetAtmos,
  nexusLightbarStatus,
  nexusLinkProfile,
  nexusNativeStatus,
  nexusNintendoCalibrate,
  nexusNintendoJoyconLink,
  nexusNintendoJoyconUnlink,
  nexusNintendoSetConfig,
  nexusNintendoStatus,
  nexusNintendoSwitch2PairBle,
  nexusNetworkOpenGameBar,
  nexusNetworkSetConfig,
  nexusNetworkStatus,
  nexusDiagBackupsCreate,
  nexusDiagBackupsList,
  nexusDiagBackupsRestore,
  nexusDiagExportZip,
  nexusDiagFeedbackTest,
  nexusDiagHealthStart,
  nexusDiagHealthStatus,
  nexusDiagHealthStop,
  nexusDiagLogsClear,
  nexusDiagLogsGet,
  nexusDiagReadings,
  nexusDiagResetQueue,
  nexusDiagXInput,
  nexusProfileEditorClearMapping,
  nexusProfileEditorDeleteSpecialAction,
  nexusProfileEditorGet,
  nexusProfileEditorSaveSpecialAction,
  nexusProfileEditorSetMapping,
  nexusProfileTuningGet,
  nexusProfileTuningSet,
  nexusProfiles,
  nexusQuickSwitchCycle,
  nexusQuickSwitchGet,
  nexusQuickSwitchSet,
  nexusRestart,
  nexusRumble,
  nexusSetDeviceOptions,
  nexusAudioDevices,
  nexusSetGamePad,
  nexusSetLightbarConfig,
  nexusSetPadPrefs,
  nexusSetupInstallCore,
  nexusSetupInstallOptional,
  nexusSetupReadLog,
  nexusSetupReclaimSteam,
  nexusSetupRepairBroker,
  nexusSetupRestartWindows,
  nexusSetupResume,
  nexusSetupSetHidHide,
  nexusSetupStatus,
  nexusSlots,
  nexusStart,
  nexusStatus,
  nexusStop,
  nexusTriggersGet,
  nexusTriggersPreset,
  nexusTriggersSet,
  nexusTriggersTest,
  onNexusControllers,
  onNexusLifecycle,
  onNexusNative,
  onNexusNativeRecovered,
  onNexusSelfTestStep,
  onNexusSetupProgress,
  onNexusStatus,
  onNexusVisorWindowOpen,
  type DefaultPadMode,
  type NativeBtPolicy,
  type NexusAudioHaptics,
  type NexusControlMapping,
  type NexusControllerInfo,
  type NexusDeviceFamilyOptions,
  type NexusDriverSetupStatus,
  type NexusDualSenseCheckResult,
  type NexusAudioDevice,
  type NexusGamePadInfo,
  type NexusGamePadPatch,
  type NexusLifecycleEvent,
  type NexusHarmonySpread,
  type NexusLightbarConfig,
  type NexusLightbarStatus,
  type NexusLightbarFlashFilter,
  type NexusLightbarMode,
  type NexusMuteLedMode,
  type NexusPlayerLedMode,
  type NexusNativeStatus,
  type NexusBackupList,
  type NexusHealthReport,
  type NexusLiveReadings,
  type NexusLogEntry,
  type NexusNetworkConfig,
  type NexusNetworkStatus,
  type NexusNintendoConfig,
  type NexusXInputSlot,
  type NexusNintendoStatus,
  type NexusOutputSlot,
  type NexusProfileEditorState,
  type NexusProfileSummary,
  type NexusProfileTuning,
  type NexusQuickSwitchConfig,
  type NexusSelfTestReport,
  type NexusSelfTestStep,
  type NexusSpecialAction,
  type NexusStatus,
  type NexusTriggerLab,
  type PadMode,
} from './nexus';
import type { Title } from './types';

export type NexusSettingId =
  | 'nx_engine'
  | 'nx_panel'
  | 'nx_wizard'
  | 'nx_lightbar'
  | 'nx_lightbar_flash'
  | 'nx_sensations'
  | 'nx_editor'
  | 'nx_nintendo'
  | 'nx_swipe_profiles'
  | 'nx_osk_global'
  | 'nx_default_mode'
  | 'nx_pad_bridge'
  | 'nx_network'
  | 'nx_diagnostics'
  | 'nx_hidhide'
  | 'nx_reclaim_auto'
  | 'nx_reclaim_now'
  | 'nx_restart'
  | 'nx_selftest'
  | 'nx_repair'
  | 'nx_log';

export const NEXUS_ROWS: NexusSettingId[] = [
  'nx_panel',
  'nx_engine',
  'nx_wizard',
  'nx_lightbar',
  'nx_lightbar_flash',
  'nx_sensations',
  'nx_editor',
  'nx_nintendo',
  'nx_swipe_profiles',
  'nx_osk_global',
  'nx_default_mode',
  'nx_pad_bridge',
  'nx_hidhide',
  'nx_reclaim_auto',
  'nx_reclaim_now',
  'nx_network',
  'nx_diagnostics',
  'nx_restart',
  'nx_selftest',
  'nx_repair',
  'nx_log',
];

export const NEXUS_CYCLE = new Set<NexusSettingId>([
  'nx_engine',
  'nx_swipe_profiles',
  'nx_default_mode',
  'nx_pad_bridge',
  'nx_network',
  'nx_diagnostics',
  'nx_hidhide',
  'nx_reclaim_auto',
]);

export type LightbarSectionTab = 'modes' | 'custom' | 'dualsense' | 'flashes';
export const LIGHTBAR_SECTION_ORDER: LightbarSectionTab[] = ['modes', 'custom', 'dualsense', 'flashes'];

export const LIGHTBAR_MAIN_MODES: NexusLightbarMode[] = [
  'harmony',
  'auto',
  'reactive',
  'rainbow',
  'macro',
  'passthru',
];

export const LIGHTBAR_MODE_ORDER: NexusLightbarMode[] = [
  'harmony',
  'auto',
  'reactive',
  'rainbow',
  'macro',
  'passthru',
  'solid',
  'breathing',
  'battery',
];

export const LIGHTBAR_MODE_LABEL: Record<NexusLightbarMode, string> = {
  harmony: 'Gama del juego',
  auto: 'Color del juego',
  solid: 'Color fijo',
  breathing: 'Respiración',
  rainbow: 'Arcoíris',
  reactive: 'Reactivo',
  audio: 'Reactivo al audio',
  input: 'Reactivo a gatillos',
  battery: 'Por batería',
  macro: 'Secuencia',
  passthru: 'Nativo del juego',
};

export const LIGHTBAR_MODE_DESC: Record<NexusLightbarMode, string> = {
  harmony: 'Fluye suavemente en tonos análogos del color del juego',
  auto: 'Fijo con el color del juego · arcoíris en Inicio',
  solid: 'Color fijo de tu elección',
  breathing: 'Pulso suave calibrado para brillos bajos',
  rainbow: 'Espectro cromático continuo de 360°',
  reactive: 'Pulsa con la vibración y el ritmo de la partida',
  audio: 'Reacciona al audio del sistema',
  input: 'Responde a la presión de los gatillos L2 y R2',
  battery: 'Verde a rojo · pulso al cargar',
  macro: 'Transición fluida entre los colores de tu secuencia',
  passthru: 'Cede el control LED directamente al juego',
};

export interface LightbarSwatch {
  id: string;
  label: string;
  r: number;
  g: number;
  b: number;
  hex: string;
}

export const LIGHTBAR_SWATCHES: LightbarSwatch[] = [
  { id: 'red', label: 'Rojo', r: 232, g: 56, b: 79, hex: '#E8384F' },
  { id: 'orange', label: 'Naranja', r: 242, g: 122, b: 26, hex: '#F27A1A' },
  { id: 'yellow', label: 'Amarillo', r: 242, g: 184, b: 7, hex: '#F2B807' },
  { id: 'green', label: 'Verde', r: 59, g: 181, b: 74, hex: '#3BB54A' },
  { id: 'wiiu', label: 'Azul Wii U', r: 0, g: 160, b: 216, hex: '#00A0D8' },
  { id: 'indigo', label: 'Añil', r: 63, g: 99, b: 224, hex: '#3F63E0' },
  { id: 'violet', label: 'Violeta', r: 154, g: 75, b: 216, hex: '#9A4BD8' },
  { id: 'white', label: 'Blanco', r: 255, g: 255, b: 255, hex: '#FFFFFF' },
];

export interface LightbarMacroPreset {
  id: string;
  label: string;
  steps: { r: number; g: number; b: number; durationMs: number }[];
  swatches: string[];
}

export const LIGHTBAR_MACRO_PRESETS: LightbarMacroPreset[] = [
  {
    id: 'visor',
    label: 'Arcoíris Visor',
    steps: [
      { r: 0, g: 160, b: 216, durationMs: 900 },
      { r: 154, g: 75, b: 216, durationMs: 900 },
      { r: 242, g: 184, b: 7, durationMs: 900 },
    ],
    swatches: ['#00A0D8', '#9A4BD8', '#F2B807'],
  },
  {
    id: 'fire',
    label: 'Fuego y oro',
    steps: [
      { r: 232, g: 56, b: 79, durationMs: 750 },
      { r: 242, g: 122, b: 26, durationMs: 750 },
      { r: 242, g: 184, b: 7, durationMs: 750 },
    ],
    swatches: ['#E8384F', '#F27A1A', '#F2B807'],
  },
  {
    id: 'ocean',
    label: 'Océano',
    steps: [
      { r: 0, g: 160, b: 216, durationMs: 1000 },
      { r: 63, g: 99, b: 224, durationMs: 1000 },
      { r: 59, g: 181, b: 74, durationMs: 1000 },
    ],
    swatches: ['#00A0D8', '#3F63E0', '#3BB54A'],
  },
  {
    id: 'neon',
    label: 'Neón',
    steps: [
      { r: 154, g: 75, b: 216, durationMs: 650 },
      { r: 232, g: 56, b: 79, durationMs: 650 },
      { r: 0, g: 160, b: 216, durationMs: 650 },
    ],
    swatches: ['#9A4BD8', '#E8384F', '#00A0D8'],
  },
];

export interface LightbarFlashPreset {
  kind: string;
  label: string;
  sub: string;
  hex: string;
  pulses: number;
}

export const LIGHTBAR_FLASH_PRESETS: LightbarFlashPreset[] = [
  { kind: 'capture', label: 'Captura', sub: '2 pulsos · celeste', hex: '#00A0D8', pulses: 2 },
  { kind: 'achievement_platinum', label: 'Logro platino', sub: '3 pulsos · oro', hex: '#F2B807', pulses: 3 },
  { kind: 'achievement_legendary', label: 'Logro legendario', sub: '3 pulsos · violeta', hex: '#9A4BD8', pulses: 3 },
  { kind: 'achievement_epic', label: 'Logro ultra raro', sub: '3 pulsos · rojo', hex: '#E8384F', pulses: 3 },
  { kind: 'achievement_rare', label: 'Logro raro', sub: '2 pulsos · naranja', hex: '#F27A1A', pulses: 2 },
  { kind: 'achievement_common', label: 'Logro común', sub: '2 pulsos · azul', hex: '#3F63E0', pulses: 2 },
  { kind: 'battery_low', label: 'Batería baja', sub: '2 pulsos · alerta roja', hex: '#E8384F', pulses: 2 },
  { kind: 'charging', label: 'Cargando', sub: '1 pulso · verde', hex: '#3BB54A', pulses: 1 },
  { kind: 'battery_full', label: 'Batería al 100%', sub: '1 pulso · esmeralda', hex: '#3BB54A', pulses: 1 },
  { kind: 'connected', label: 'Mando conectado', sub: '1 pulso · celeste', hex: '#00A0D8', pulses: 1 },
  { kind: 'game_launch', label: 'Inicio de juego', sub: '1 pulso · violeta', hex: '#9A4BD8', pulses: 1 },
  { kind: 'profile', label: 'Cambio de perfil', sub: '1 pulso · azul', hex: '#00A0D8', pulses: 1 },
];

export const LIGHTBAR_SPEED_STEPS = [0.5, 0.75, 1.0, 1.5, 2.0, 3.0] as const;

export const lightbarSupportsColor = (mode: string) =>
  mode === 'solid' || mode === 'breathing' || mode === 'reactive';

export const lightbarSupportsSpeed = (mode: string) =>
  mode === 'harmony' || mode === 'auto' || mode === 'rainbow' || mode === 'breathing' || mode === 'macro';

export const lightbarNeedsMacro = (mode: string) => mode === 'macro';

export type SensationProfileId = 'native' | 'immersive' | 'shooter' | 'racing' | 'competitive' | 'quiet';
export type HapticIntensityId = 'off' | 'soft' | 'medium' | 'strong';

export interface SensationProfilePreset {
  id: SensationProfileId;
  label: string;
  sub: string;
  icon: string;
  triggerPreset: string;
  hapticsEnabled: boolean;
  gainPercent: number;
  bassFocus: 'Low' | 'Balanced' | 'Deep';
  mode: 'Mix' | 'Replace';
}

export const SENSATION_PROFILES: SensationProfilePreset[] = [
  {
    id: 'native',
    label: 'Nativo del juego',
    sub: 'Cede gatillos y háptica al juego sin interferir',
    icon: 'pad',
    triggerPreset: 'native',
    hapticsEnabled: false,
    gainPercent: 100,
    bassFocus: 'Balanced',
    mode: 'Mix',
  },
  {
    id: 'immersive',
    label: 'Inmersivo',
    sub: 'Pulso en gatillos + Audio Haptics HD equilibrado',
    icon: 'spark',
    triggerPreset: 'rumble',
    hapticsEnabled: true,
    gainPercent: 100,
    bassFocus: 'Balanced',
    mode: 'Mix',
  },
  {
    id: 'shooter',
    label: 'Disparos',
    sub: 'L2 firme + R2 clic de arma + graves profundos',
    icon: 'checks',
    triggerPreset: 'shooter_precision',
    hapticsEnabled: true,
    gainPercent: 120,
    bassFocus: 'Deep',
    mode: 'Mix',
  },
  {
    id: 'racing',
    label: 'Conducción',
    sub: 'Freno progresivo L2 + acelerador R2 + háptica media',
    icon: 'sliders',
    triggerPreset: 'racing',
    hapticsEnabled: true,
    gainPercent: 100,
    bassFocus: 'Balanced',
    mode: 'Mix',
  },
  {
    id: 'competitive',
    label: 'Competitivo',
    sub: 'Gatillos cortos (hair trigger) sin háptica extra',
    icon: 'shield',
    triggerPreset: 'competitive',
    hapticsEnabled: false,
    gainPercent: 100,
    bassFocus: 'Low',
    mode: 'Mix',
  },
  {
    id: 'quiet',
    label: 'Todo apagado',
    sub: 'Gatillos suaves estándar y sin háptica (ahorro)',
    icon: 'power',
    triggerPreset: 'off',
    hapticsEnabled: false,
    gainPercent: 100,
    bassFocus: 'Balanced',
    mode: 'Mix',
  },
];

export interface HapticIntensityOption {
  id: HapticIntensityId;
  label: string;
  enabled: boolean;
  gainPercent: number;
}

export const HAPTIC_INTENSITY_STEPS: HapticIntensityOption[] = [
  { id: 'off', label: 'Apagada', enabled: false, gainPercent: 100 },
  { id: 'soft', label: 'Suave', enabled: true, gainPercent: 65 },
  { id: 'medium', label: 'Media', enabled: true, gainPercent: 100 },
  { id: 'strong', label: 'Fuerte', enabled: true, gainPercent: 145 },
];

export const TRIGGER_PRESET_LABEL: Record<string, string> = {
  native: 'Nativo',
  off: 'Sin efecto',
  rumble: 'Pulso rumble',
  shooter_precision: 'Shooter precisión',
  shooter_auto: 'Shooter auto',
  racing: 'Conducción',
  bow: 'Arco',
  competitive: 'Competitivo',
  custom: 'Personalizado',
};

export function detectHapticIntensity(ah: NexusAudioHaptics | null | undefined): HapticIntensityId {
  if (!ah || !ah.enabled) return 'off';
  if (ah.gainPercent <= 80) return 'soft';
  if (ah.gainPercent <= 125) return 'medium';
  return 'strong';
}

export function detectSensationProfile(
  tl: NexusTriggerLab | null | undefined,
  ah: NexusAudioHaptics | null | undefined,
): SensationProfileId | 'custom' {
  const tp = tl?.enabled ? (tl.presetId || 'off') : 'native';
  const ahOn = !!ah?.enabled;
  if (tp === 'native' && !ahOn) return 'native';
  if (tp === 'off' && !ahOn) return 'quiet';
  if (tp === 'competitive' && !ahOn) return 'competitive';
  if (tp === 'rumble' && ahOn) return 'immersive';
  if (tp === 'shooter_precision' && ahOn) return 'shooter';
  if (tp === 'racing' && ahOn) return 'racing';
  return 'custom';
}

export const isNexusSettingId = (id: string): id is NexusSettingId =>
  (NEXUS_ROWS as string[]).includes(id);

export const PAD_MODE_ORDER: PadMode[] = ['auto', 'native', 'immersive', 'playstation', 'reading'];
export const DEFAULT_PAD_MODE_ORDER: DefaultPadMode[] = ['immersive', 'native', 'playstation'];
export const PAD_MODE_LABEL: Record<PadMode, string> = {
  auto: 'Automático',
  native: 'Nativo directo',
  immersive: 'Inmersivo',
  playstation: 'PlayStation / DSX',
  reading: 'Ratón / Lectura',
};
export const BT_POLICY_LABEL: Record<NativeBtPolicy, string> = {
  nativeOnly: 'Solo nativo BT',
  audioHapticsBt: 'Audio Haptics BT',
};

export type NexusBusyKind =
  | ''
  | 'status'
  | 'core'
  | 'resume'
  | 'hidhide'
  | 'faker'
  | 'repair'
  | 'reclaim'
  | 'engine'
  | 'restart'
  | 'selftest'
  | 'reboot';

/** Orden de foco en «Estación DualSense»:
 *  0 VIIPER · 1 USBIP · 2 HidHide · 3 Reclaim Steam · 4 FakerInput
 *  5 Acción principal · 6 Reparar broker · 7 Ver registro */
export const WIZ_FOCUS_COUNT = 8;

export const nx = $state({
  engine: null as NexusStatus | null,
  drivers: null as NexusDriverSetupStatus | null,
  native: null as NexusNativeStatus | null,
  loading: false,
  busy: '' as NexusBusyKind,
  progressStage: '',
  progressPct: null as number | null,
  lastMessage: '',
  lastError: '',
  wizardOpen: false,
  logOpen: false,
  logPath: '',
  logContent: '',
  rebootArmed: false,
  focus: 5,
  selftest: null as NexusSelfTestReport | null,
  selftestSteps: [] as NexusSelfTestStep[],
  lifecycleNotice: null as NexusLifecycleEvent | null,
  controllers: [] as NexusControllerInfo[],
  profiles: [] as NexusProfileSummary[],
  slots: [] as NexusOutputSlot[],
  deviceOpts: null as NexusDeviceFamilyOptions | null,
  lightbar: {
    mode: 'harmony',
    context: 'home',
    r: 0,
    g: 168,
    b: 255,
    speed: 1.0,
    brightness: 100,
    harmonySpread: 'balanced',
    reactiveColorSource: 'atmos',
    audioColorSource: 'atmos',
    inputAccentRgb: { r: 255, g: 60, b: 30 },
    macroSmooth: true,
    macroSteps: [
      { r: 0, g: 180, b: 255, durationMs: 900 },
      { r: 168, g: 85, b: 247, durationMs: 900 },
      { r: 250, g: 204, b: 21, durationMs: 900 },
    ],
    whiteWarmth: 0,
    playerLedMode: 'profile',
    playerLedBrightness: 'auto',
    muteLedMode: 'visor',
    homeLedMode: 'visor',
    multiPadPolicy: 'sync',
    photosensitiveSafe: false,
    visorWindowOpen: true,
    nightMode: {
      enabled: false,
      followWindowsNightLight: false,
      startHour: 22,
      endHour: 8,
      maxBrightness: 25,
      capFlashes: true,
    },
    flashes: {
      captures: true,
      achievements: true,
      battery: true,
      system: true,
      recording: true,
      allowOverPassthru: true,
    },
    syncOut: {
      enabled: false,
      openRgbEnabled: false,
      openRgbHost: '127.0.0.1',
      openRgbPort: 6742,
      wledEnabled: false,
      wledHost: '',
      wledUdpPort: 21324,
      dynamicLightingEnabled: false,
    },
  } as NexusLightbarConfig,
  lightbarHydrated: false,
  lightbarStatus: null as NexusLightbarStatus | null,
  quickSwitch: { swipeProfiles: true, whitelist: [], muteToggleEnabled: false, muteProfileA: 'Default', muteProfileB: 'Visor-Lectura' } as NexusQuickSwitchConfig,
  triggers: {
    slot: 0,
    enabled: false,
    linked: true,
    leftActive: false,
    rightActive: false,
    leftGameRumble: false,
    rightGameRumble: false,
    presetId: 'off',
    left: { mode: 'Weapon', startPercent: 20, wallPercent: 60, forcePercent: 85 },
    right: { mode: 'Weapon', startPercent: 20, wallPercent: 60, forcePercent: 85 },
  } as NexusTriggerLab,
  haptics: {
    slot: 0,
    enabled: false,
    mode: 'Mix',
    source: 'SystemAudio',
    autoGameDetection: true,
    processId: 0,
    gainPercent: 100,
    leftStrengthPercent: 100,
    rightStrengthPercent: 100,
    balance: 0,
    bassFocus: 'Balanced',
    response: 'Balanced',
    streamToSpeaker: false,
    headsetOnly: false,
    runtimeMessage: '',
  } as NexusAudioHaptics,
  panelOpen: false,
  panelTab: 'controllers' as 'controllers' | 'slots' | 'families',
  panelRow: 0,
  panelCol: 0,
  panelLoading: false,
  lightbarOpen: false,
  lightbarTab: 'modes' as LightbarSectionTab,
  lightbarZone: 'modes' as 'modes' | 'color' | 'brightness' | 'speed' | 'spread',
  lightbarModeIdx: 0,
  lightbarColorIdx: 4,
  lightbarMacroIdx: 0,
  lightbarFlashIdx: 0,
  lightbarFlashingHex: '',
  sensationsOpen: false,
  sensationsLevel: 'simple' as 'simple' | 'advanced',
  sensationsTab: 'triggers' as 'triggers' | 'haptics' | 'tests',
  sensationsSimpleZone: 'profiles' as 'profiles' | 'intensity',
  sensationsProfileIdx: 0,
  sensationsIntensityIdx: 0,
  sensationsTesting: '' as '' | 'combined' | 'triggers' | 'haptics' | 'rumble',
  editorOpen: false,
  editorTab: 'map' as 'map' | 'shift' | 'macros' | 'special' | 'sticks' | 'triggers' | 'touchpad' | 'gyro' | 'advanced',
  editorProfile: 'Default',
  editorState: null as NexusProfileEditorState | null,
  tuning: null as NexusProfileTuning | null,
  nintendoOpen: false,
  nintendoTab: 'devices' as 'devices' | 'ir' | 'motion' | 'rumble',
  nintendo: null as NexusNintendoStatus | null,
  networkOpen: false,
  networkTab: 'dsu' as 'dsu' | 'dsx' | 'streaming' | 'advanced',
  network: null as NexusNetworkStatus | null,
  diagnosticsOpen: false,
  diagnosticsTab: 'readings' as 'readings' | 'health' | 'xinput' | 'backups' | 'logs',
  readings: null as NexusLiveReadings | null,
  health: null as NexusHealthReport | null,
  xinput: [] as NexusXInputSlot[],
  backups: null as NexusBackupList | null,
  diagLogs: [] as NexusLogEntry[],
  globalOskOpen: false,
});

export type PadGameRowId =
  | 'mode'
  | 'haptics'
  | 'haptics_gain'
  | 'audio_device'
  | 'triggers'
  | 'gyro_dsu'
  | 'bt_policy'
  | 'test_haptics'
  | 'detect_ds'
  | 'open_wizard';

export interface PadGameRow {
  id: PadGameRowId;
  l: string;
  s: string;
  v: string;
  kind: 'cycle' | 'chev' | 'action';
  warn?: boolean;
  help: string;
}

export const padGame = $state({
  gameId: '',
  info: null as NexusGamePadInfo | null,
  detect: null as NexusDualSenseCheckResult | null,
  audioDevices: [] as NexusAudioDevice[],
  loading: false,
  tick: 0,
});

let listenersReady = false;
let initialized = false;
let rebootTimer: ReturnType<typeof setTimeout> | undefined;

const yn = (b: boolean) => (b ? 'Sí' : 'No');

function mockDrivers(): NexusDriverSetupStatus {
  return {
    viiperInstalled: false,
    viiperVerified: false,
    viiperVersion: '',
    viiperRunning: false,
    viiperPath: '',
    viiperMessage: 'Vista previa sin Tauri',
    usbipInstalled: false,
    usbipVersion: '',
    usbipReady: false,
    usbipRebootRequired: false,
    usbipMessage: '',
    citrixConflict: false,
    citrixMessage: '',
    hidHideInstalled: false,
    hidHideActive: false,
    hidHideWhitelistReady: false,
    hidePhysicalEnabled: true,
    reclaimSteamInput: true,
    steamRunning: false,
    fakerInputInstalled: false,
    fakerInputVersion: '',
    checkpointPending: false,
    restartRequired: false,
    checkpointComponent: '',
    checkpointStage: '',
    isAdmin: false,
    setupRunning: false,
    ready: false,
    displayText: 'Faltan Alia5 VIIPER y usbip-win2',
    setupLogPath: '',
  };
}

function disarmReboot() {
  if (nx.rebootArmed) {
    clearTimeout(rebootTimer);
    nx.rebootArmed = false;
  }
}

async function ensureListeners() {
  if (listenersReady || !isTauriRuntime()) return;
  listenersReady = true;
  try {
    await onNexusSetupProgress((p) => {
      if (p.stage) nx.progressStage = p.stage;
      if (typeof p.percent === 'number') nx.progressPct = p.percent;
    });
    await onNexusStatus((s) => {
      nx.engine = s;
    });
    await onNexusControllers((list) => {
      nx.controllers = list;
      app.psPad = list.some((c) => /dualsense|dualshock|ps4|ps5|sony|playstation/i.test(c.displayName || ''));
    });
    await onNexusVisorWindowOpen((open) => {
      nx.lightbar = { ...nx.lightbar, visorWindowOpen: open };
    });
    await onNexusNative((s) => {
      nx.native = s;
    });
    await onNexusNativeRecovered((s) => {
      nx.native = s;
      if (s.recoveredPending && s.message) toast(s.message, 3600);
    });
    await onNexusLifecycle((ev) => {
      nx.lifecycleNotice = ev;
      if (ev.state === 'recovered') {
        toast(ev.message || `Motor de mandos recuperado (${ev.attempt}/${ev.maxAttempts})`, 3200);
      } else if (ev.state === 'failed') {
        toast(ev.message || 'El motor de mandos dejó de responder tras 3 intentos', 5000);
        if (nx.engine) {
          nx.engine = { ...nx.engine, sidecarRunning: false, engineRunning: false, recoveryState: 'failed', recoveryCount: ev.attempt };
        }
      }
    });
    await onNexusSelfTestStep((step) => {
      const list = nx.selftestSteps.length ? [...nx.selftestSteps] : defaultSelfTestSteps();
      const idx = list.findIndex((s) => s.id === step.id);
      if (idx >= 0) list[idx] = step;
      else list.push(step);
      nx.selftestSteps = list;
    });
  } catch {
    listenersReady = false;
  }
}

export function nexusSummaryBadge(d: NexusDriverSetupStatus | null): { text: string; tone: '' | 'ok' | 'warn' | 'bad' | 'acc' } {
  if (!d) return { text: nx.loading ? 'Comprobando…' : 'Sin comprobar', tone: '' };
  if (d.citrixConflict) return { text: 'Conflicto Citrix', tone: 'bad' };
  if (d.restartRequired || d.usbipRebootRequired) return { text: 'Reiniciar PC', tone: 'warn' };
  if (d.checkpointPending) return { text: 'Verificar tras reinicio', tone: 'warn' };
  if (d.ready) return { text: 'Todo listo', tone: 'ok' };
  const missing = (!d.viiperVerified ? 1 : 0) + (!d.usbipInstalled || !d.usbipReady ? 1 : 0);
  if (missing > 0) return { text: missing === 1 ? 'Falta 1 esencial' : `Faltan ${missing} esenciales`, tone: 'warn' };
  return { text: 'Broker detenido', tone: 'warn' };
}

export async function refreshNexusDrivers(tryStartServer = false) {
  await ensureListeners();
  if (!isTauriRuntime()) {
    nx.drivers = nx.drivers ?? mockDrivers();
    nx.engine = nx.engine ?? {
      available: false, sidecarRunning: false, engineRunning: false, engineVersion: '1.0.2',
      binaryPath: '', dataDir: '', pid: 0, uptimeMs: 0, viiperReady: false, viiperStatus: 'Modo navegador',
      controllerCount: 0, lastError: null,
    };
    return;
  }
  nx.loading = true;
  nx.lastError = '';
  try {
    const [eng, drv, nat, ctrls, lb] = await Promise.all([
      nexusStatus().catch(() => null),
      nexusSetupStatus(tryStartServer),
      nexusNativeStatus().catch(() => null),
      nexusControllers().catch(() => null),
      nexusLightbarConfig().catch(() => null),
    ]);
    if (eng) nx.engine = eng;
    nx.drivers = drv;
    if (nat) nx.native = nat;
    if (ctrls) {
      nx.controllers = ctrls;
      app.psPad = ctrls.some((c) => /dualsense|dualshock|ps4|ps5|sony|playstation/i.test(c.displayName || ''));
    }
    if (lb) {
      nx.lightbar = lb;
      nx.lightbarHydrated = true;
    }
  } catch (e) {
    nx.lastError = e instanceof Error ? e.message : String(e);
  } finally {
    nx.loading = false;
  }
}

export function nexusInit() {
  if (IS_TABLET) return;
  if (!initialized) {
    initialized = true;
    void refreshNexusDrivers(false);
  }
}

export function openNexusWizard(autoResume = false) {
  closeNexusModals();
  disarmReboot();
  nx.logOpen = false;
  nx.wizardOpen = true;
  nx.focus = 5;
  blip(620);
  if (autoResume) {
    void resumeNexusDrivers();
  } else {
    void refreshNexusDrivers(false);
  }
}

export function closeNexusWizard() {
  if (nx.busy && nx.busy !== 'status') {
    toast('Espera a que termine la operación actual.', 2600);
    return;
  }
  disarmReboot();
  nx.logOpen = false;
  nx.wizardOpen = false;
  blip(420);
}

export async function toggleNexusEngine() {
  if (!isTauriRuntime()) {
    toast('El motor de mandos requiere la app de escritorio.', 2500);
    return;
  }
  if (nx.busy) return;
  nx.busy = 'engine';
  try {
    const running = nx.engine?.engineRunning === true;
    nx.engine = running ? await nexusStop(false) : await nexusStart();
    toast(nx.engine.engineRunning ? 'Motor de mandos en marcha' : 'Motor de mandos detenido', 2200);
    blip(nx.engine.engineRunning ? 680 : 440);
    void refreshNexusDrivers(false);
  } catch (e) {
    toastErr('No se pudo cambiar el estado del motor', e);
  } finally {
    nx.busy = '';
  }
}

export function defaultSelfTestSteps(): NexusSelfTestStep[] {
  return [
    { id: 'spawn', label: 'Arranque y enlace de proceso', status: 'pending', durationMs: 0, detail: '' },
    { id: 'ping', label: 'Ping JSON-RPC y versión', status: 'pending', durationMs: 0, detail: '' },
    { id: 'events', label: 'Canal de eventos push (-evt)', status: 'pending', durationMs: 0, detail: '' },
    { id: 'restart', label: 'Reinicio limpio sin huérfanos', status: 'pending', durationMs: 0, detail: '' },
    { id: 'checkpoint', label: 'Checkpoint HidHide intacto', status: 'pending', durationMs: 0, detail: '' },
  ];
}

export async function restartNexusEngine() {
  if (!isTauriRuntime()) {
    toast('El reinicio del motor requiere la app de escritorio.', 2500);
    return;
  }
  if (nx.busy) return;
  nx.busy = 'restart';
  nx.lastError = '';
  try {
    nx.engine = await nexusRestart();
    nx.lifecycleNotice = null;
    toast(`Motor de mandos reiniciado (PID ${nx.engine.pid})`, 2600);
    blip(700);
    void refreshNexusDrivers(false);
  } catch (e) {
    nx.lastError = e instanceof Error ? e.message : String(e);
    toastErr('No se pudo reiniciar el motor de mandos', e);
  } finally {
    nx.busy = '';
  }
}

export async function runNexusSelfTest() {
  if (nx.busy) return;
  await ensureListeners();
  nx.busy = 'selftest';
  nx.lastError = '';
  nx.selftestSteps = defaultSelfTestSteps();
  blip(620);

  if (!isTauriRuntime()) {
    // Simulación realista para vista previa en navegador.
    const times = [98, 1.4, 3.2, 1320, 2.1];
    for (let i = 0; i < nx.selftestSteps.length; i++) {
      nx.selftestSteps = nx.selftestSteps.map((s, idx) =>
        idx === i ? { ...s, status: 'run' } : s,
      );
      await new Promise((r) => setTimeout(r, 260));
      nx.selftestSteps = nx.selftestSteps.map((s, idx) =>
        idx === i ? { ...s, status: 'ok', durationMs: times[i] } : s,
      );
    }
    nx.selftest = {
      ok: true, passed: 5, total: 5, totalMs: 1425, latencyMs: 1.4, pid: 14820,
      steps: nx.selftestSteps,
    };
    nx.busy = '';
    toast('Comprobación IPC superada (5/5 · 1,4 ms)', 2800);
    blip(760);
    return;
  }

  try {
    const report = await nexusLifecycleSelfTest();
    nx.selftest = report;
    nx.selftestSteps = report.steps;
    const lat = report.latencyMs != null ? ` · ${report.latencyMs.toFixed(1).replace('.', ',')} ms` : '';
    toast(
      report.ok
        ? `Comprobación IPC superada (${report.passed}/${report.total}${lat})`
        : `Comprobación IPC con avisos (${report.passed}/${report.total})`,
      3400,
    );
    blip(report.ok ? 760 : 340);
    void refreshNexusDrivers(false);
  } catch (e) {
    nx.lastError = e instanceof Error ? e.message : String(e);
    toastErr('Error en la comprobación IPC', e);
  } finally {
    nx.busy = '';
  }
}

export async function installCoreDrivers() {
  if (!isTauriRuntime()) {
    toast('Instalación disponible solo en Windows (app de escritorio).', 2600);
    return;
  }
  if (nx.busy) return;
  disarmReboot();
  nx.busy = 'core';
  nx.lastError = '';
  nx.progressStage = 'Comprobando versión oficial de Alia5 VIIPER…';
  nx.progressPct = 5;
  try {
    const res = await nexusSetupInstallCore();
    if (res.status) nx.drivers = res.status;
    nx.lastMessage = res.message;
    if (res.restartRequired) {
      toast('usbip-win2 instalado. Reinicia Windows para activarlo.', 4500);
      blip(560);
    } else if (res.ok) {
      toast(res.message || 'VIIPER y usbip-win2 listos', 3200);
      blip(740);
    } else {
      nx.lastError = res.message;
      toast(res.message || 'No se pudo completar la instalación', 4000);
      blip(300);
    }
  } catch (e) {
    nx.lastError = e instanceof Error ? e.message : String(e);
    toastErr('Error en el asistente de drivers', e);
  } finally {
    nx.busy = '';
    nx.progressPct = null;
  }
}

export async function resumeNexusDrivers() {
  if (!isTauriRuntime()) return;
  if (nx.busy) return;
  disarmReboot();
  nx.busy = 'resume';
  nx.lastError = '';
  nx.progressStage = 'Verificando drivers tras el reinicio de Windows…';
  nx.progressPct = 20;
  try {
    const res = await nexusSetupResume();
    if (res.status) nx.drivers = res.status;
    nx.lastMessage = res.message;
    if (res.ready) {
      toast('Verificación completada: motor listo.', 3200);
      blip(760);
    } else {
      toast(res.message || 'Revisa el estado de los drivers', 4000);
      blip(420);
    }
  } catch (e) {
    nx.lastError = e instanceof Error ? e.message : String(e);
    toastErr('Error en el asistente de drivers', e);
  } finally {
    nx.busy = '';
    nx.progressPct = null;
  }
}

export async function installOptionalDriver(component: 'HidHide' | 'FakerInput') {
  if (!isTauriRuntime()) {
    toast('Instalación disponible solo en Windows (app de escritorio).', 2600);
    return;
  }
  if (nx.busy) return;
  disarmReboot();
  nx.busy = component === 'HidHide' ? 'hidhide' : 'faker';
  nx.lastError = '';
  nx.progressStage = `Consultando instalador verificado de ${component}…`;
  nx.progressPct = 5;
  try {
    const res = await nexusSetupInstallOptional(component);
    if (res.status) nx.drivers = res.status;
    nx.lastMessage = res.message;
    toast(res.message || `${component} actualizado`, 3600);
    blip(res.ok ? 720 : 360);
  } catch (e) {
    nx.lastError = e instanceof Error ? e.message : String(e);
    toastErr('Error en el asistente de drivers', e);
  } finally {
    nx.busy = '';
    nx.progressPct = null;
  }
}

export async function repairNexusBroker() {
  if (!isTauriRuntime()) {
    toast('Reparación disponible solo en Windows.', 2400);
    return;
  }
  if (nx.busy) return;
  nx.busy = 'repair';
  nx.lastError = '';
  nx.progressStage = 'Reiniciando y verificando Alia5 VIIPER…';
  nx.progressPct = 25;
  try {
    const res = await nexusSetupRepairBroker();
    if (res.status) nx.drivers = res.status;
    nx.lastMessage = res.message;
    toast(res.message || (res.ok ? 'Broker reparado' : 'No se pudo reparar el broker'), 3600);
    blip(res.ok ? 720 : 320);
  } catch (e) {
    nx.lastError = e instanceof Error ? e.message : String(e);
    toastErr('Error en el asistente de drivers', e);
  } finally {
    nx.busy = '';
    nx.progressPct = null;
  }
}

export async function setHidHideToggle(opts: { hidePhysical?: boolean; reclaimSteamInput?: boolean }) {
  if (!isTauriRuntime()) {
    if (nx.drivers) {
      if (opts.hidePhysical !== undefined) nx.drivers.hidePhysicalEnabled = opts.hidePhysical;
      if (opts.reclaimSteamInput !== undefined) nx.drivers.reclaimSteamInput = opts.reclaimSteamInput;
    }
    blip(560);
    return;
  }
  try {
    nx.drivers = await nexusSetupSetHidHide(opts);
    blip(580);
  } catch (e) {
    toastErr('Error al actualizar HidHide', e);
  }
}

export async function runSteamReclaimNow() {
  if (!isTauriRuntime()) {
    toast('Reclaim Steam Input solo funciona en Windows.', 2400);
    return;
  }
  if (nx.busy) return;
  nx.busy = 'reclaim';
  try {
    const res = await nexusSetupReclaimSteam();
    nx.lastMessage = res.message;
    toast(res.message, 3800);
    blip(res.ok ? 700 : 360);
  } catch (e) {
    toastErr('Error en Reclaim Steam Input', e);
  } finally {
    nx.busy = '';
  }
}

export async function openSetupLog() {
  if (!isTauriRuntime()) {
    nx.logPath = '%APPDATA%\\DS4WindowsNexus\\Alia5VIIPER\\setup.log';
    nx.logContent = 'Modo vista previa en navegador: aquí aparecerán las líneas de setup.log con las claves redactadas.';
    nx.logOpen = true;
    return;
  }
  try {
    const log = await nexusSetupReadLog(180);
    nx.logPath = log.path;
    nx.logContent = log.exists ? (log.content || '(registro vacío)') : 'Todavía no existe setup.log (aún no se ha ejecutado ninguna instalación).';
    nx.logOpen = true;
    blip(560);
  } catch (e) {
    toastErr('No se pudo leer setup.log', e);
  }
}

export async function requestWindowsRestart() {
  if (!isTauriRuntime()) {
    toast('Reinicio de Windows no disponible en modo navegador.', 2500);
    return;
  }
  if (!nx.rebootArmed) {
    nx.rebootArmed = true;
    clearTimeout(rebootTimer);
    rebootTimer = setTimeout(() => { nx.rebootArmed = false; }, 5000);
    toast('Guarda tu trabajo y pulsa otra vez para reiniciar Windows ahora.', 4800);
    blip(500);
    return;
  }
  disarmReboot();
  nx.busy = 'reboot';
  try {
    await nexusSetupRestartWindows();
  } catch (e) {
    nx.busy = '';
    toastErr('No se pudo reiniciar Windows', e);
  }
}

/** Acción principal dinámica de «Estación DualSense» (botón único .b-main y botón X). */
export function runPrimaryWizardAction() {
  if (nx.busy) return;
  const d = nx.drivers;
  if (!d) { void refreshNexusDrivers(false); return; }
  if (d.citrixConflict) { void refreshNexusDrivers(false); return; }
  if (d.restartRequired || d.usbipRebootRequired) { void requestWindowsRestart(); return; }
  if (d.checkpointPending) { void resumeNexusDrivers(); return; }
  if (!d.ready) { void installCoreDrivers(); return; }
  if (!d.hidHideInstalled) { void installOptionalDriver('HidHide'); return; }
  void refreshNexusDrivers(true);
}

/** Comprobación instantánea (<0.1 ms) al arrancar Visor: sincroniza el estado inicial del motor y solo abre el asistente si hay reinicio pendiente. */
export async function checkNexusResumeOnBoot() {
  if (IS_TABLET || !isTauriRuntime()) return;
  await ensureListeners();
  // Sincronizar por si el hilo de arranque automático en Rust terminó antes de montar la vista.
  void nexusStatus()
    .then((st) => {
      if (!st) return;
      nx.engine = st;
      if (st.engineRunning) {
        void nexusControllers()
          .then((list) => {
            if (list) nx.controllers = list;
          })
          .catch(() => {});
      }
    })
    .catch(() => {});
  try {
    const pending = await nexusHasPendingCheckpoint();
    if (!pending) return;
    if (app.overlay !== 'settings') openSettings();
    const idx = settingSections().findIndex((s) => s.name === 'Mandos');
    if (idx >= 0) setSection(idx);
    openNexusWizard(true);
  } catch {
    // Nunca interrumpir el arranque si la comprobación falla.
  }
}

export async function setNexusPadPrefs(opts: { defaultMode?: DefaultPadMode; padBridge?: boolean }) {
  if (opts.defaultMode) app.config.nexusDefaultMode = opts.defaultMode;
  if (typeof opts.padBridge === 'boolean') app.config.nexusPadBridge = opts.padBridge;
  blip(620);
  if (!isTauriRuntime()) return;
  try {
    const res = await nexusSetPadPrefs(opts);
    app.config.nexusDefaultMode = res.defaultMode;
    app.config.nexusPadBridge = res.padBridge;
  } catch (e) {
    toastErr('No se pudo guardar el ajuste de mando', e);
  }
}

function mockGamePadInfo(gameId: string): NexusGamePadInfo {
  const def = (app.config.nexusDefaultMode ?? 'immersive') as DefaultPadMode;
  return {
    gameId,
    mode: 'auto',
    effectiveMode: def,
    defaultMode: def,
    btPolicy: 'nativeOnly',
    haptics: null,
    effectiveHaptics: def !== 'native',
    hapticsGain: null,
    effectiveHapticsGain: 58,
    triggers: null,
    effectiveTriggers: def !== 'native',
    gyroDsu: null,
    effectiveGyroDsu: false,
    audioDeviceId: null,
    audioDeviceName: null,
    bridgeEnabled: app.config.nexusPadBridge ?? true,
    dualSenseConnected: false,
    dualSenseModel: '',
    connectionType: 'None',
    hidHideInstalled: nx.drivers?.hidHideInstalled ?? false,
    hidHideActive: nx.drivers?.hidHideActive ?? false,
    sidecarRunning: nx.engine?.sidecarRunning ?? false,
    sessionActive: false,
    sessionMode: 'idle',
  };
}

export async function loadGamePad(gameId: string | null | undefined, force = false) {
  if (!gameId) {
    padGame.gameId = '';
    padGame.info = null;
    return;
  }
  if (!force && padGame.gameId === gameId && padGame.info) return;
  padGame.gameId = gameId;
  if (!isTauriRuntime()) {
    if (!padGame.info || padGame.info.gameId !== gameId) padGame.info = mockGamePadInfo(gameId);
    padGame.tick++;
    return;
  }
  padGame.loading = true;
  try {
    const [info, audioDevices] = await Promise.all([
      nexusGamePadInfo(gameId),
      nexusAudioDevices().catch(() => [] as NexusAudioDevice[]),
    ]);
    padGame.info = info;
    padGame.audioDevices = audioDevices;
    padGame.tick++;
  } catch {
    padGame.info = padGame.info?.gameId === gameId ? padGame.info : mockGamePadInfo(gameId);
  } finally {
    padGame.loading = false;
  }
}

export function padGameRowSummary(): { value: string; detail: string } {
  const info = padGame.info;
  if (!info) {
    const def = (app.config.nexusDefaultMode ?? 'immersive') as DefaultPadMode;
    return { value: PAD_MODE_LABEL.auto, detail: `Hereda Juegos PC (${PAD_MODE_LABEL[def]})` };
  }
  const value = PAD_MODE_LABEL[info.mode];
  if (info.mode === 'auto') {
    const detail = info.effectiveMode === 'reading'
      ? 'Automático · Ratón / Lectura (novelas y lectura)'
      : `Automático · ${PAD_MODE_LABEL[info.effectiveMode]}`;
    return { value, detail };
  }
  if (info.mode === 'native') {
    const conn = info.dualSenseConnected
      ? (info.connectionType === 'BT' ? 'Bluetooth · sin háptica HD nativa' : 'USB · 100 % nativo')
      : 'Libera el DualSense físico al lanzar y lo restaura al cerrar';
    return { value, detail: conn };
  }
  if (info.mode === 'playstation') {
    return { value, detail: 'Salida virtual DualSense · iconos PS y mods DSX' };
  }
  if (info.mode === 'reading') {
    return { value, detail: 'Perfil Visor-Lectura · ratón/scroll sin háptica ni gatillos' };
  }
  return { value, detail: 'Salida Xbox 360 + motor Nexus sin doble entrada' };
}

const optToggleLabel = (val: boolean | null | undefined, eff: boolean) =>
  val == null ? `Automático (${eff ? 'Sí' : 'No'})` : (val ? 'Activado' : 'Desactivado');

const cycleOptToggle = (cur: boolean | null | undefined, dir: number): 'auto' | 'on' | 'off' => {
  const order: Array<boolean | null> = [null, true, false];
  const idx = order.indexOf(cur ?? null);
  const next = order[(idx + (dir < 0 ? -1 : 1) + order.length) % order.length];
  return next == null ? 'auto' : (next ? 'on' : 'off');
};

const HAPTICS_GAINS = [0, 25, 50, 75, 100, 125, 150, 200] as const;

export function padGameRows(): PadGameRow[] {
  const info = padGame.info ?? mockGamePadInfo(padGame.gameId);
  const eff = info.effectiveMode;
  const modeSub: Record<PadMode, string> = {
    auto: `Detecta categoría y soporte DualSense (ahora: ${PAD_MODE_LABEL[eff]})`,
    native: 'Libera el DualSense físico al lanzar y lo retoma automáticamente al cerrar',
    immersive: 'Máxima compatibilidad PC con emulación Xbox 360 y efectos locales de Nexus',
    playstation: 'Mantiene iconos PlayStation, remapeos y servidor DSX UDP (6969)',
    reading: 'Cursor en stick/touchpad, clics en Cruz/Círculo, scroll en L1/R1, sin háptica ni gatillos',
  };
  const rows: PadGameRow[] = [
    {
      id: 'mode',
      l: 'Modo de mando',
      s: modeSub[info.mode],
      v: PAD_MODE_LABEL[info.mode],
      kind: 'cycle',
      help: 'Pulsa ‹ › para elegir entre Automático, Nativo directo, Inmersivo (Xbox 360 + Nexus), PlayStation / DSX o Ratón / Lectura. Tus combos de Visor siguen activos en todos.',
    },
  ];

  if (eff !== 'native' && eff !== 'reading') {
    const hOn = info.haptics ?? info.effectiveHaptics;
    rows.push({
      id: 'haptics',
      l: 'Vibración háptica (Audio Haptics)',
      s: 'Convierte el sonido del juego en vibración HD en las empuñaduras (USB y Bluetooth)',
      v: optToggleLabel(info.haptics, info.effectiveHaptics),
      kind: 'cycle',
      help: 'Activa o desactiva Audio Haptics para este juego. Si se desconecta o cambia la salida de audio (monitor ↔ tele), Nexus se reengancha automáticamente.',
    });
    if (hOn) {
      rows.push({
        id: 'haptics_gain',
        l: 'Intensidad háptica',
        s: 'Fuerza de la respuesta háptica derivada del audio',
        v: info.hapticsGain == null ? `Automático (${info.effectiveHapticsGain} %)` : `${info.hapticsGain} %`,
        kind: 'cycle',
        help: 'Ajusta la ganancia de Audio Haptics para este juego (25 % a 200 %). En Automático usa 40 % en Switch y 58 % en PC.',
      });
      const devLabel = info.audioDeviceId
        ? (padGame.audioDevices.find((d) => d.id === info.audioDeviceId)?.name || info.audioDeviceName || 'Dispositivo elegido')
        : 'Seguir dispositivo activo';
      rows.push({
        id: 'audio_device',
        l: 'Fuente de audio para háptica',
        s: info.audioDeviceId
          ? 'Dispositivo preferido con respaldo automático si se desconecta'
          : 'Sigue automáticamente la salida activa de Windows (tele, auriculares, altavoces)',
        v: devLabel,
        kind: 'cycle',
        help: 'Elige qué salida de audio escucha Audio Haptics. Si el dispositivo elegido se desconecta o cambia en mitad de la partida, pasa al dispositivo activo y vuelve solo al reconectarse.',
      });
    }
    rows.push(
      {
        id: 'triggers',
        l: 'Gatillos adaptativos (L2 / R2)',
        s: 'Resistencia y efectos dinámicos de Trigger Lab en los gatillos',
        v: optToggleLabel(info.triggers, info.effectiveTriggers),
        kind: 'cycle',
        help: 'Activa o desactiva la resistencia física en L2/R2 de Trigger Lab para este juego. En Switch viene desactivado en Automático para no interferir con gatillos digitales.',
      },
      {
        id: 'gyro_dsu',
        l: 'Giroscopio DSU (emuladores)',
        s: 'Servidor UDP 26760 para apuntado por movimiento en Switch / Cemu',
        v: optToggleLabel(info.gyroDsu, info.effectiveGyroDsu),
        kind: 'cycle',
        help: 'Enciende el servidor DSU de giroscopio al lanzar el juego. Necesario en emuladores como Eden/Ryujinx/Cemu para usar el giroscopio del DualSense.',
      },
    );
  }

  if (info.mode === 'native' || eff === 'native') {
    rows.push({
      id: 'bt_policy',
      l: 'En Bluetooth (modo nativo)',
      s: info.btPolicy === 'audioHapticsBt'
        ? 'Suple la háptica HD por Bluetooth con Audio Haptics del motor Nexus'
        : 'Windows no pasa háptica HD por BT; gatillos y botones PS5 siguen activos',
      v: BT_POLICY_LABEL[info.btPolicy],
      kind: 'cycle',
      help: 'Define qué hacer si juegas este título en Modo nativo directo usando el DualSense por Bluetooth.',
    });
  }

  rows.push({
    id: 'test_haptics',
    l: 'Probar vibración háptica (3 s)',
    s: info.dualSenseConnected
      ? `Envía un pulso háptico de prueba al ${info.dualSenseModel || 'DualSense'} (${info.connectionType})`
      : 'Conecta un DualSense (USB o Bluetooth) para probar la háptica',
    v: 'Probar',
    kind: 'action',
    help: 'Lanza una prueba directa de 3 segundos en las empuñaduras sin abrir el juego. Útil para comprobar al momento que Bluetooth/USB y el audio responden.',
  });

  rows.push({
    id: 'detect_ds',
    l: 'Detector DualSense (3 capas)',
    s: padGame.detect?.report?.summary || 'Analiza DLLs locales (Día 1) y PCGamingWiki para elegir Nativo o Inmersivo',
    v: padGame.detect
      ? (padGame.detect.plan.readingMouseMode ? 'Ratón/Lectura' : padGame.detect.report.nativeSupported ? 'Nativo PS5' : 'Inmersivo')
      : 'Analizar',
    kind: 'chev',
    help: 'Escanea binarios locales (libScePad/SDL/DSX), consulta PCGamingWiki cacheado y aplica el perfil por categoría (Ratón en Novelas, Giroscopio en Switch, DualSense en PC).',
  });

  if (nx.drivers && !nx.drivers.hidHideInstalled && !info.hidHideInstalled) {
    rows.push({
      id: 'open_wizard',
      l: 'Instalar HidHide en Estación DualSense',
      s: 'Recomendado para evitar doble entrada al alternar entre modo nativo e inmersivo',
      v: 'Abrir',
      kind: 'chev',
      warn: true,
      help: 'Abre el asistente de drivers en Ajustes › Motor de mandos para instalar HidHide verificado por SHA-256.',
    });
  }
  return rows;
}

export async function cycleGamePadMode(t: Title | undefined, dir: -1 | 1) {
  if (!t?.gameId) return;
  const cur = padGame.info?.gameId === t.gameId ? padGame.info : mockGamePadInfo(t.gameId);
  const idx = Math.max(0, PAD_MODE_ORDER.indexOf(cur.mode));
  const nextMode = PAD_MODE_ORDER[(idx + dir + PAD_MODE_ORDER.length) % PAD_MODE_ORDER.length];
  await saveGamePad(t.gameId, nextMode, { btPolicy: cur.btPolicy });
}

export async function saveGamePad(gameId: string, mode: PadMode, patch: NativeBtPolicy | NexusGamePadPatch) {
  const opts: NexusGamePadPatch = typeof patch === 'string' ? { btPolicy: patch } : patch;
  const cur = padGame.info?.gameId === gameId ? padGame.info : mockGamePadInfo(gameId);
  const effectiveMode = mode === 'auto' ? cur.defaultMode : mode;
  padGame.info = {
    ...cur,
    mode,
    effectiveMode,
    btPolicy: opts.btPolicy ?? cur.btPolicy,
    haptics: opts.haptics ? (opts.haptics === 'auto' ? null : opts.haptics === 'on') : cur.haptics,
    hapticsGain: opts.hapticsGain !== undefined ? (opts.hapticsGain <= 0 ? null : opts.hapticsGain) : cur.hapticsGain,
    triggers: opts.triggers ? (opts.triggers === 'auto' ? null : opts.triggers === 'on') : cur.triggers,
    gyroDsu: opts.gyroDsu ? (opts.gyroDsu === 'auto' ? null : opts.gyroDsu === 'on') : cur.gyroDsu,
    audioDeviceId: opts.audioDeviceId !== undefined ? (opts.audioDeviceId || null) : cur.audioDeviceId,
    audioDeviceName: opts.audioDeviceId !== undefined ? (opts.audioDeviceName || null) : cur.audioDeviceName,
  };
  padGame.tick++;
  blip(640);
  if (!isTauriRuntime()) return;
  try {
    padGame.info = await nexusSetGamePad(gameId, mode, opts);
    padGame.tick++;
  } catch (e) {
    toastErr('No se pudo guardar el modo de mando', e);
  }
}

export async function padGameAct(t: Title | undefined, id: PadGameRowId, dir: number) {
  if (!t?.gameId) return;
  const cur = padGame.info?.gameId === t.gameId ? padGame.info : mockGamePadInfo(t.gameId);
  if (id === 'mode') {
    await cycleGamePadMode(t, dir < 0 ? -1 : 1);
    return;
  }
  if (id === 'haptics') {
    await saveGamePad(t.gameId, cur.mode, { haptics: cycleOptToggle(cur.haptics, dir) });
    return;
  }
  if (id === 'haptics_gain') {
    const curG = cur.hapticsGain ?? 0;
    const idx = Math.max(0, HAPTICS_GAINS.indexOf(curG as (typeof HAPTICS_GAINS)[number]));
    const nextG = HAPTICS_GAINS[(idx + (dir < 0 ? -1 : 1) + HAPTICS_GAINS.length) % HAPTICS_GAINS.length];
    await saveGamePad(t.gameId, cur.mode, { hapticsGain: nextG });
    return;
  }
  if (id === 'audio_device') {
    const devs = padGame.audioDevices.filter((d) => !d.isControllerAudio);
    const options: Array<{ id: string; name: string }> = [
      { id: '', name: 'Seguir dispositivo activo' },
      ...devs.map((d) => ({ id: d.id, name: d.name })),
    ];
    const idx = Math.max(0, options.findIndex((o) => o.id === (cur.audioDeviceId ?? '')));
    const next = options[(idx + (dir < 0 ? -1 : 1) + options.length) % options.length];
    await saveGamePad(t.gameId, cur.mode, { audioDeviceId: next.id, audioDeviceName: next.name });
    return;
  }
  if (id === 'triggers') {
    await saveGamePad(t.gameId, cur.mode, { triggers: cycleOptToggle(cur.triggers, dir) });
    return;
  }
  if (id === 'gyro_dsu') {
    await saveGamePad(t.gameId, cur.mode, { gyroDsu: cycleOptToggle(cur.gyroDsu, dir) });
    return;
  }
  if (id === 'test_haptics') {
    if (!isTauriRuntime()) return;
    try {
      const ok = await nexusHapticsTest(0, 3000);
      toast(ok ? 'Prueba háptica enviada (3 s)' : 'No se pudo enviar la prueba háptica: comprueba que el DualSense está conectado', 2800);
    } catch (e) {
      toastErr('No se pudo probar la vibración háptica', e);
    }
    return;
  }
  if (id === 'detect_ds') {
    if (!isTauriRuntime()) return;
    try {
      padGame.detect = await nexusDetectDualSense(t.gameId, true);
      padGame.tick++;
      toast(padGame.detect.report.summary || 'Análisis DualSense completado', 2800);
    } catch (e) {
      toastErr('No se pudo analizar el soporte DualSense', e);
    }
    return;
  }
  if (id === 'bt_policy') {
    const nextBt: NativeBtPolicy = cur.btPolicy === 'nativeOnly' ? 'audioHapticsBt' : 'nativeOnly';
    await saveGamePad(t.gameId, cur.mode, nextBt);
    return;
  }
  if (id === 'open_wizard') {
    openSettings();
    const idx = settingSections().findIndex((s) => s.name === 'Mandos');
    if (idx >= 0) setSection(idx);
    openNexusWizard(false);
  }
}

/** Fila descriptiva para `Ajustes › Motor de mandos`. */
export function nexusSettingRow(id: NexusSettingId): { l: string; v: string; d: string } {
  const d = nx.drivers;
  const eng = nx.engine;
  switch (id) {
    case 'nx_engine': {
      const running = eng?.engineRunning === true;
      const count = nx.controllers.length || (eng?.controllerCount ?? 0);
      const extra = running
        ? (count > 0 ? `${count} ${count === 1 ? 'mando' : 'mandos'}` : 'En espera')
        : (eng && !eng.available ? 'Motor no instalado' : '');
      return {
        l: 'Motor de mandos activo',
        v: extra ? `${yn(running)} · ${extra}` : yn(running),
        d: 'Se enciende solo al abrir Visor para gestionar tus DualSense, DS4 y Switch, aplicar perfiles por juego y mantener el bus virtual.',
      };
    }
    case 'nx_panel': {
      const n = nx.controllers.length;
      const first = nx.controllers[0];
      const v = first
        ? `${first.displayName} · ${first.batteryBand || `${first.battery} %`}${first.charging ? ' · Cargando' : ''}`
        : n > 0
          ? `${n} conectados`
          : eng?.engineRunning
            ? 'Sin mandos'
            : 'Motor detenido';
      return {
        l: 'Panel de mandos y ranuras',
        v,
        d: 'Mira tus mandos conectados con su batería real, cambia de perfil al vuelo, hazlos vibrar para identificarlos y gestiona las ranuras virtuales.',
      };
    }
    case 'nx_wizard': {
      const b = nexusSummaryBadge(d);
      return {
        l: 'Asistente de drivers',
        v: b.text,
        d: 'Comprueba e instala paso a paso el bus virtual VIIPER, usbip-win2, HidHide y FakerInput con verificación automática.',
      };
    }
    case 'nx_lightbar': {
      const m = (nx.lightbar?.mode ?? 'auto') as NexusLightbarMode;
      const br = Math.round(nx.lightbar?.brightness ?? 100);
      return {
        l: 'Barra de luz',
        v: m === 'passthru' ? LIGHTBAR_MODE_LABEL[m] : `${LIGHTBAR_MODE_LABEL[m] ?? m} · ${br}%`,
        d: 'Elige entre 8 modos de luz, color, brillo, velocidad y destellos en vivo para DualSense y DS4 en USB y Bluetooth.',
      };
    }
    case 'nx_lightbar_flash':
      return {
        l: 'Probar destello de evento',
        v: 'Captura / Logro',
        d: 'Envía un pulso breve al mando. Visor destella al capturar, desbloquear logros por rareza, avisar de batería baja o conectar el cargador.',
      };
    case 'nx_sensations': {
      const prof = detectSensationProfile(nx.triggers, nx.haptics);
      const profLabel = prof === 'custom'
        ? (TRIGGER_PRESET_LABEL[nx.triggers.enabled ? nx.triggers.presetId : 'native'] ?? 'Personalizado')
        : (SENSATION_PROFILES.find((p) => p.id === prof)?.label ?? 'Nativo del juego');
      const hInt = detectHapticIntensity(nx.haptics);
      const hLabel = HAPTIC_INTENSITY_STEPS.find((s) => s.id === hInt)?.label ?? 'Apagada';
      return {
        l: 'Sensaciones (Gatillos y Háptica)',
        v: hInt === 'off' ? profLabel : `${profLabel} · ${hLabel}`,
        d: 'Elige un perfil de sensaciones en 1 toque e intensidad háptica, o abre el Modo avanzado para ajustar L2/R2, Audio Haptics USB/BT y vibración al detalle.',
      };
    }
    case 'nx_editor':
      return {
        l: 'Editor de perfiles, curvas y macros',
        v: nx.editorProfile || 'Default',
        d: 'Mapa visual SVG por modelo, remapeo a mando/teclado/ratón, capas Shift, grabador de macros, acciones especiales, sticks con Curvas Bézier SVG, Flick Stick, touchpad, giroscopio y vibración.',
      };
    case 'nx_nintendo': {
      const cnt = nx.nintendo?.devices.length ?? 0;
      return {
        l: 'Ecosistema Nintendo (Switch 1 y Switch 2)',
        v: cnt > 0 ? `${cnt} conectado${cnt > 1 ? 's' : ''}` : 'Pro 1/2 · Joy-Con 1/2',
        d: 'Emparejamiento BLE Switch 2, unión/separación de Joy-Con 1 y 2, ratón óptico IR sobre escritorio, fusión doble giroscopio con estabilizador de horizonte, HD Rumble y calibraciones.',
      };
    }
    case 'nx_swipe_profiles':
      return {
        l: 'Cambio rápido con panel táctil (2 dedos)',
        v: yn(nx.quickSwitch.swipeProfiles),
        d: 'Deslizar 2 dedos a izquierda o derecha sobre el panel táctil del DualSense cambia de perfil al vuelo con pulso háptico y destello LED.',
      };
    case 'nx_osk_global':
      return {
        l: 'Teclado en pantalla global (OSK)',
        v: 'Abrir',
        d: 'Abre el teclado flotante en español con acentos, símbolos y pegado para escribir con el mando en juegos y Windows vía SendInput / FakerInput.',
      };
    case 'nx_default_mode': {
      const cur = (app.config.nexusDefaultMode ?? 'immersive') as DefaultPadMode;
      return {
        l: 'Modo por defecto (Juegos PC)',
        v: PAD_MODE_LABEL[cur],
        d: 'Modo que se aplica a los juegos configurados en «Automático». Puedes cambiarlo juego a juego desde Ajustes del juego › Jugar › Mando.',
      };
    }
    case 'nx_pad_bridge': {
      const on = app.config.nexusPadBridge ?? true;
      const ds = nx.native?.dualSenseConnected
        ? `${nx.native.dualSenseModel || 'DualSense'} · ${nx.native.connectionType}`
        : '';
      return {
        l: 'Puente directo con Visor (pad.rs)',
        v: ds ? `${yn(on)} · ${ds}` : yn(on),
        d: 'Lee el DualSense en modo compartido cuando no hay XInput (Modo nativo directo o salida PlayStation) para conservar la navegación de Visor, QuickMenu y tus combos sin doble pulsación.',
      };
    }
    case 'nx_network': {
      const net = nx.network;
      const active: string[] = [];
      if (net?.config.dsuEnabled) active.push(`DSU:${net.config.dsuPort}`);
      if (net?.config.dsxEnabled) active.push(`DSX:${net.config.dsxPort}`);
      if (net?.config.sunshineBridgeEnabled) active.push('Sunshine');
      return {
        l: 'Red, emuladores y streaming',
        v: active.length ? active.join(' · ') : 'DSU · DSX · Sunshine',
        d: 'Servidor DSU/Cemuhook UDP (26760) con suavizado OneEuro para emuladores, DSX UDP (6969) para mods de gatillos, puente Sunshine/Moonlight y extras (OSC, OpenRGB, Game Bar, vJoy).',
      };
    }
    case 'nx_diagnostics':
      return {
        l: 'Diagnóstico, lecturas en vivo, XInput y copias',
        v: nx.health?.running ? 'Midiendo salud' : 'Lecturas · Salud · Logs',
        d: 'Lecturas en vivo (sticks, deadzone, Sixaxis, touchpad), prueba de salud y deriva, asistente de Feedback (rumble/háptica/gatillos/luz), comprobador XInput, copias de seguridad, reset selectivo y ZIP redactado.',
      };
    case 'nx_hidhide': {
      const on = d?.hidePhysicalEnabled ?? true;
      const extra = d ? (d.hidHideInstalled ? (d.hidHideWhitelistReady ? 'Lista blanca OK' : 'Instalado') : 'Sin instalar') : '';
      return {
        l: 'Ocultar mandos físicos con HidHide',
        v: extra ? `${yn(on)} · ${extra}` : yn(on),
        d: 'Oculta el DualSense físico a los juegos para evitar doble entrada y deja visible solo el mando virtual. Visor entra automáticamente en la lista blanca de HidHide.',
      };
    }
    case 'nx_reclaim_auto': {
      const on = d?.reclaimSteamInput ?? true;
      return {
        l: 'Reclaim Steam Input automático',
        v: d?.steamRunning ? `${yn(on)} · Steam abierto` : yn(on),
        d: 'Cuando HidHide está activo y Steam ya había atrapado el mando antes de abrir Visor, intenta recuperarlo sin tener que cerrar Steam.',
      };
    }
    case 'nx_reclaim_now':
      return {
        l: 'Recuperar mando de Steam ahora',
        v: nx.busy === 'reclaim' ? 'Recuperando…' : d?.hidHideInstalled ? (d.steamRunning ? 'Steam activo' : 'Listo') : '—',
        d: 'Asegura que Visor esté en la lista blanca de HidHide y reinicia la colección HID de los mandos conectados (puede pedir permiso de Windows) para soltarlos de Steam Input sin cerrar Steam.',
      };
    case 'nx_restart':
      return {
        l: 'Reiniciar motor de mandos',
        v: nx.busy === 'restart' ? 'Reiniciando…' : eng?.sidecarRunning ? `PID ${eng.pid}` : 'Reiniciar',
        d: 'Cierra ordenadamente el sidecar VisorNexusEngine, comprueba que no queden procesos colgados y abre una sesión IPC limpia conservando tu configuración.',
      };
    case 'nx_selftest': {
      const r = nx.selftest;
      const lat = r?.latencyMs != null ? ` · ${r.latencyMs.toFixed(1).replace('.', ',')} ms` : '';
      return {
        l: 'Comprobar ciclo de vida e IPC',
        v: nx.busy === 'selftest'
          ? 'Comprobando…'
          : r
            ? `${r.passed}/${r.total} ${r.ok ? 'OK' : 'Avisos'}${lat}`
            : '5 pruebas',
        d: 'Ejecuta la suite segura en vivo: arranque y Job Object, latencia Ping RPC, entrega por canal de eventos push (-evt), reinicio limpio sin huérfanos y estado del checkpoint HidHide.',
      };
    }
    case 'nx_repair':
      return {
        l: 'Reparar broker VIIPER',
        v: nx.busy === 'repair' ? 'Reparando…' : d?.viiperRunning ? 'Activo' : '1 clic',
        d: 'Detiene cualquier broker atascado, vuelve a comprobar la firma SHA-256 de viiper.exe y reinicia el servidor local en 127.0.0.1:32442.',
      };
    case 'nx_log':
      return {
        l: 'Registro de instalación (redactado)',
        v: 'setup.log',
        d: 'Muestra las últimas líneas de setup.log con cualquier clave de autenticación de VIIPER ocultada automáticamente.',
      };
  }
}

export function nexusSettingAct(id: NexusSettingId, dir: number) {
  switch (id) {
    case 'nx_engine':
      void toggleNexusEngine();
      return;
    case 'nx_panel':
      openNexusPanel('controllers');
      return;
    case 'nx_wizard':
      openNexusWizard(false);
      return;
    case 'nx_lightbar':
      openLightbarPanel('mode');
      return;
    case 'nx_lightbar_flash':
      void fireLightbarFlashPreset(6); // Platino como prueba rápida
      return;
    case 'nx_sensations':
      openSensationsLab('triggers');
      return;
    case 'nx_editor':
      openProfileEditor('map');
      return;
    case 'nx_nintendo':
      openNintendoPanel('devices');
      return;
    case 'nx_swipe_profiles':
      void toggleSwipeProfiles();
      return;
    case 'nx_osk_global':
      openGlobalOsk();
      return;
    case 'nx_default_mode': {
      const cur = (app.config.nexusDefaultMode ?? 'immersive') as DefaultPadMode;
      const idx = Math.max(0, DEFAULT_PAD_MODE_ORDER.indexOf(cur));
      const step = dir < 0 ? -1 : 1;
      const next = DEFAULT_PAD_MODE_ORDER[(idx + step + DEFAULT_PAD_MODE_ORDER.length) % DEFAULT_PAD_MODE_ORDER.length];
      void setNexusPadPrefs({ defaultMode: next });
      return;
    }
    case 'nx_pad_bridge':
      void setNexusPadPrefs({ padBridge: !(app.config.nexusPadBridge ?? true) });
      return;
    case 'nx_network':
      openNetworkPanel('dsu');
      return;
    case 'nx_diagnostics':
      openDiagnosticsPanel('readings');
      return;
    case 'nx_hidhide':
      if (nx.drivers && !nx.drivers.hidHideInstalled) {
        openNexusWizard(false);
        return;
      }
      void setHidHideToggle({ hidePhysical: !(nx.drivers?.hidePhysicalEnabled ?? true) });
      return;
    case 'nx_reclaim_auto':
      void setHidHideToggle({ reclaimSteamInput: !(nx.drivers?.reclaimSteamInput ?? true) });
      return;
    case 'nx_reclaim_now':
      void runSteamReclaimNow();
      return;
    case 'nx_restart':
      void restartNexusEngine();
      return;
    case 'nx_selftest':
      void runNexusSelfTest();
      return;
    case 'nx_repair':
      void repairNexusBroker();
      return;
    case 'nx_log':
      openNexusWizard(false);
      void openSetupLog();
      return;
  }
}

export function activateWizardFocus(idx = nx.focus) {
  const d = nx.drivers;
  switch (idx) {
    case 0: // Alia5 VIIPER
      if (d?.viiperVerified && d.usbipInstalled && !d.viiperRunning) void repairNexusBroker();
      else void installCoreDrivers();
      return;
    case 1: // usbip-win2
      if (d?.restartRequired || d?.usbipRebootRequired) void requestWindowsRestart();
      else void installCoreDrivers();
      return;
    case 2: // HidHide
      if (!d?.hidHideInstalled) void installOptionalDriver('HidHide');
      else void setHidHideToggle({ hidePhysical: !d.hidePhysicalEnabled });
      return;
    case 3: // Reclaim Steam Input
      if (!d?.hidHideInstalled) void installOptionalDriver('HidHide');
      else void runSteamReclaimNow();
      return;
    case 4: // FakerInput
      void installOptionalDriver('FakerInput');
      return;
    case 5: // Acción principal
      runPrimaryWizardAction();
      return;
    case 6: // Reparar broker
      void repairNexusBroker();
      return;
    case 7: // Ver registro
      void openSetupLog();
      return;
  }
}

let lastLightbarSyncKey = '';
let lightbarFlashTimer: ReturnType<typeof setTimeout> | null = null;

function nearestSwatchIdx(r: number, g: number, b: number): number {
  let best = 4;
  let bestDist = Infinity;
  for (let i = 0; i < LIGHTBAR_SWATCHES.length; i++) {
    const s = LIGHTBAR_SWATCHES[i];
    const d = (s.r - r) ** 2 + (s.g - g) ** 2 + (s.b - b) ** 2;
    if (d < bestDist) {
      bestDist = d;
      best = i;
    }
  }
  return best;
}

export async function updateNexusLightbar(patch: Partial<NexusLightbarConfig>) {
  const next: NexusLightbarConfig = { ...nx.lightbar, ...patch };
  nx.lightbar = next;
  if (patch.mode === 'auto' || patch.mode === 'harmony' || patch.mode === 'reactive') lastLightbarSyncKey = '';
  if (patch.mode) {
    const idx = LIGHTBAR_MAIN_MODES.indexOf(patch.mode as NexusLightbarMode);
    if (idx >= 0) nx.lightbarModeIdx = idx;
  }
  if (!isTauriRuntime()) return;
  try {
    nx.lightbar = await nexusSetLightbarConfig(next);
  } catch (e) {
    toastErr('No se pudo actualizar la barra de luz', e);
  }
}

export function setLightbarHarmonySpread(harmonySpread: NexusHarmonySpread) {
  blip(580);
  void updateNexusLightbar({ harmonySpread });
}

export function setLightbarPlayerLedMode(playerLedMode: NexusPlayerLedMode) {
  blip(580);
  void updateNexusLightbar({ playerLedMode });
}

export function setLightbarMuteLedMode(muteLedMode: NexusMuteLedMode) {
  blip(580);
  void updateNexusLightbar({ muteLedMode });
}

export function toggleLightbarMacroSmooth() {
  blip(580);
  const cur = nx.lightbar?.macroSmooth !== false;
  void updateNexusLightbar({ macroSmooth: !cur });
}

export function toggleLightbarFlashFilter(key: keyof NexusLightbarFlashFilter) {
  blip(580);
  const cur: NexusLightbarFlashFilter = {
    captures: true,
    achievements: true,
    battery: true,
    system: true,
    recording: true,
    allowOverPassthru: true,
    ...(nx.lightbar?.flashes ?? {}),
  };
  void updateNexusLightbar({ flashes: { ...cur, [key]: !cur[key] } });
}

export async function setNexusLightbarMode(mode: NexusLightbarMode) {
  blip(620);
  await updateNexusLightbar({ mode });
}

export function applyLightbarColor(idx: number) {
  const sw = LIGHTBAR_SWATCHES[Math.max(0, Math.min(LIGHTBAR_SWATCHES.length - 1, idx))];
  if (!sw) return;
  nx.lightbarColorIdx = idx;
  blip(600);
  const mode = (nx.lightbar?.mode ?? 'auto') as NexusLightbarMode;
  const nextMode = lightbarSupportsColor(mode) ? mode : 'solid';
  void updateNexusLightbar({ mode: nextMode, r: sw.r, g: sw.g, b: sw.b });
}

export function applyLightbarMacro(idx: number) {
  const preset = LIGHTBAR_MACRO_PRESETS[Math.max(0, Math.min(LIGHTBAR_MACRO_PRESETS.length - 1, idx))];
  if (!preset) return;
  nx.lightbarMacroIdx = idx;
  blip(600);
  void updateNexusLightbar({ mode: 'macro', macroSteps: preset.steps });
}

export function stepLightbarBrightness(delta: number) {
  const cur = Math.round(nx.lightbar?.brightness ?? 100);
  const next = Math.max(10, Math.min(100, Math.round((cur + delta) / 10) * 10));
  if (next === cur) return;
  blip(540 + next);
  void updateNexusLightbar({ brightness: next });
}

export function stepLightbarSpeed(dir: number) {
  const cur = nx.lightbar?.speed ?? 1.0;
  let best = 0;
  let bestDiff = Infinity;
  LIGHTBAR_SPEED_STEPS.forEach((v, i) => {
    const d = Math.abs(v - cur);
    if (d < bestDiff) {
      bestDiff = d;
      best = i;
    }
  });
  const nextIdx = Math.max(0, Math.min(LIGHTBAR_SPEED_STEPS.length - 1, best + (dir < 0 ? -1 : 1)));
  const next = LIGHTBAR_SPEED_STEPS[nextIdx];
  if (next === cur) return;
  blip(560 + nextIdx * 30);
  void updateNexusLightbar({ speed: next });
}

export async function resetNexusLightbar() {
  blip(660);
  nx.lightbarModeIdx = 0;
  nx.lightbarColorIdx = 4;
  nx.lightbarMacroIdx = 0;
  if (!isTauriRuntime()) {
    nx.lightbar = {
      ...nx.lightbar,
      mode: 'harmony',
      r: 0,
      g: 168,
      b: 255,
      brightness: 100,
      speed: 1.0,
      harmonySpread: 'balanced',
      macroSmooth: true,
      macroSteps: [
        { r: 0, g: 180, b: 255, durationMs: 900 },
        { r: 168, g: 85, b: 247, durationMs: 900 },
        { r: 250, g: 204, b: 21, durationMs: 900 },
      ],
      playerLedMode: 'profile',
      muteLedMode: 'visor',
      flashes: { captures: true, achievements: true, battery: true, system: true, recording: true, allowOverPassthru: true },
    };
    toast('Barra de luz restablecida a Gama del juego', 1800);
    return;
  }
  try {
    nx.lightbar = await nexusLightbarReset();
    nx.lightbarHydrated = true;
    lastLightbarSyncKey = '';
    toast('Barra de luz restablecida a Gama del juego', 1800);
  } catch (e) {
    toastErr('No se pudo restablecer la barra de luz', e);
  }
}

export async function fireLightbarFlashPreset(idx: number) {
  const preset = LIGHTBAR_FLASH_PRESETS[Math.max(0, Math.min(LIGHTBAR_FLASH_PRESETS.length - 1, idx))];
  if (!preset) return;
  nx.lightbarFlashIdx = idx;
  nx.lightbarFlashingHex = preset.hex;
  if (lightbarFlashTimer) clearTimeout(lightbarFlashTimer);
  lightbarFlashTimer = setTimeout(() => { nx.lightbarFlashingHex = ''; }, 1350);
  blip(720);
  await triggerNexusFlash(preset.kind);
  toast(`Destello enviado: ${preset.label}`, 1800);
}

export function openLightbarPanel(tab: LightbarSectionTab | 'mode' = 'modes') {
  closeNexusModals();
  nx.lightbarTab = tab === 'mode' ? 'modes' : tab;
  nx.lightbarZone = 'modes';
  const curMode = (nx.lightbar?.mode ?? 'harmony') as NexusLightbarMode;
  nx.lightbarModeIdx = Math.max(0, LIGHTBAR_MAIN_MODES.indexOf(curMode));
  nx.lightbarColorIdx = nearestSwatchIdx(nx.lightbar?.r ?? 0, nx.lightbar?.g ?? 160, nx.lightbar?.b ?? 216);
  nx.lightbarOpen = true;
  blip(620);
  if (isTauriRuntime()) {
    void Promise.all([
      nexusLightbarConfig(),
      nexusLightbarStatus().catch(() => null),
    ]).then(([cfg, st]) => {
      nx.lightbar = cfg;
      nx.lightbarHydrated = true;
      if (st) nx.lightbarStatus = st;
      const idx = LIGHTBAR_MAIN_MODES.indexOf((cfg.mode ?? 'harmony') as NexusLightbarMode);
      if (idx >= 0) nx.lightbarModeIdx = idx;
      nx.lightbarColorIdx = nearestSwatchIdx(cfg.r, cfg.g, cfg.b);
    }).catch(() => {});
  }
}

export function closeLightbarPanel() {
  nx.lightbarOpen = false;
  blip(420);
}

export function setLightbarTab(tab: LightbarSectionTab) {
  if (nx.lightbarTab === tab) return;
  nx.lightbarTab = tab;
  nx.lightbarZone = 'modes';
  blip(560);
}

/** Sincroniza el color atmosférico (`atmos.ts`) con el motor sin mutar `r,g,b` del usuario ni escribir en disco. */
export function syncLightbarAtmos(context: 'home' | 'app', rgb: [number, number, number]) {
  if (!isTauriRuntime() || !nx.engine?.engineRunning || !nx.lightbarHydrated) {
    lastLightbarSyncKey = '';
    return;
  }
  const r = Math.max(0, Math.min(255, Math.round(rgb[0])));
  const g = Math.max(0, Math.min(255, Math.round(rgb[1])));
  const b = Math.max(0, Math.min(255, Math.round(rgb[2])));
  const key = `${context}:${r},${g},${b}`;
  if (key === lastLightbarSyncKey) return;
  lastLightbarSyncKey = key;
  void nexusLightbarSetAtmos(context, r, g, b).catch(() => {});
}

export async function triggerNexusFlash(kind: string, opts?: { r?: number; g?: number; b?: number; durationMs?: number; pulses?: number }) {
  if (!isTauriRuntime() || !nx.engine?.engineRunning) return;
  try {
    await nexusLightbarFlash({ kind, ...opts });
  } catch {
    /* silencioso si el sidecar no responde */
  }
}

function activeSensationsSlot(): number {
  return nx.controllers[0]?.slot ?? 0;
}

export function openSensationsLab(tab?: 'triggers' | 'haptics' | 'tests', level: 'simple' | 'advanced' = 'simple') {
  closeNexusModals();
  nx.sensationsLevel = level;
  nx.sensationsTab = tab ?? 'triggers';
  nx.sensationsSimpleZone = 'profiles';
  const curProf = detectSensationProfile(nx.triggers, nx.haptics);
  const pIdx = SENSATION_PROFILES.findIndex((p) => p.id === curProf);
  nx.sensationsProfileIdx = pIdx >= 0 ? pIdx : 0;
  const curInt = detectHapticIntensity(nx.haptics);
  const iIdx = HAPTIC_INTENSITY_STEPS.findIndex((s) => s.id === curInt);
  nx.sensationsIntensityIdx = iIdx >= 0 ? iIdx : 0;
  nx.sensationsOpen = true;
  blip(640);
  if (isTauriRuntime()) {
    const slot = activeSensationsSlot();
    void Promise.all([
      nexusTriggersGet(slot).then((t) => { nx.triggers = t; }).catch(() => {}),
      nexusHapticsGet(slot).then((h) => { nx.haptics = h; }).catch(() => {}),
    ]).then(() => {
      const p = detectSensationProfile(nx.triggers, nx.haptics);
      const pi = SENSATION_PROFILES.findIndex((x) => x.id === p);
      if (pi >= 0) nx.sensationsProfileIdx = pi;
      const hi = HAPTIC_INTENSITY_STEPS.findIndex((x) => x.id === detectHapticIntensity(nx.haptics));
      if (hi >= 0) nx.sensationsIntensityIdx = hi;
    });
  }
}

export function closeSensationsLab() {
  nx.sensationsOpen = false;
  blip(420);
}

export function setSensationsLevel(level: 'simple' | 'advanced') {
  if (nx.sensationsLevel === level) return;
  nx.sensationsLevel = level;
  blip(560);
}

export function setSensationsAdvTab(tab: 'triggers' | 'haptics' | 'tests') {
  if (nx.sensationsTab === tab) return;
  nx.sensationsTab = tab;
  blip(560);
}

export async function applySensationProfile(profileId: SensationProfileId) {
  const preset = SENSATION_PROFILES.find((p) => p.id === profileId);
  if (!preset) return;
  const idx = SENSATION_PROFILES.indexOf(preset);
  nx.sensationsProfileIdx = idx;
  const slot = activeSensationsSlot();

  const nextHaptics: NexusAudioHaptics = {
    ...nx.haptics,
    slot,
    enabled: preset.hapticsEnabled,
    mode: preset.mode,
    source: 'SystemAudio',
    processId: 0,
    gainPercent: preset.gainPercent,
    bassFocus: preset.bassFocus,
    streamToSpeaker: false,
  };
  nx.triggers = { ...nx.triggers, slot, presetId: preset.triggerPreset, enabled: preset.triggerPreset !== 'native' };
  nx.haptics = nextHaptics;
  const hi = HAPTIC_INTENSITY_STEPS.findIndex((x) => x.id === detectHapticIntensity(nextHaptics));
  if (hi >= 0) nx.sensationsIntensityIdx = hi;
  blip(640);

  if (!isTauriRuntime()) {
    toast(`Perfil aplicado: ${preset.label}`, 1800);
    return;
  }
  try {
    const [tl, ah] = await Promise.all([
      nexusTriggersPreset(preset.triggerPreset, slot),
      nexusHapticsSet(nextHaptics),
    ]);
    nx.triggers = tl;
    nx.haptics = ah;
    toast(`Sensaciones: ${preset.label}`, 1800);
  } catch (e) {
    toastErr('No se pudo aplicar el perfil de sensaciones', e);
  }
}

export async function setHapticIntensity(level: HapticIntensityId) {
  const opt = HAPTIC_INTENSITY_STEPS.find((s) => s.id === level);
  if (!opt) return;
  nx.sensationsIntensityIdx = HAPTIC_INTENSITY_STEPS.indexOf(opt);
  const slot = activeSensationsSlot();
  const next: NexusAudioHaptics = {
    ...nx.haptics,
    slot,
    enabled: opt.enabled,
    gainPercent: opt.enabled ? opt.gainPercent : nx.haptics.gainPercent,
    source: nx.haptics.source || 'SystemAudio',
  };
  blip(580);
  await saveAudioHaptics(next);
}

export async function resetSensations() {
  await applySensationProfile('native');
}

export async function applyTriggerPreset(presetId: string) {
  const slot = activeSensationsSlot();
  nx.triggers = { ...nx.triggers, slot, presetId, enabled: presetId !== 'native' };
  blip(620);
  if (!isTauriRuntime()) return;
  try {
    nx.triggers = await nexusTriggersPreset(presetId, slot);
  } catch (e) {
    toastErr('No se pudo aplicar el preset de gatillos', e);
  }
}

export async function saveTriggerLab(cfg: NexusTriggerLab) {
  const slot = activeSensationsSlot();
  const payload = { ...cfg, slot };
  nx.triggers = payload;
  if (!isTauriRuntime()) return;
  try {
    nx.triggers = await nexusTriggersSet(payload);
  } catch (e) {
    toastErr('No se pudo guardar Trigger Lab', e);
  }
}

export async function testTriggerLab(durationMs = 6000) {
  blip(700);
  nx.sensationsTesting = 'triggers';
  setTimeout(() => { if (nx.sensationsTesting === 'triggers') nx.sensationsTesting = ''; }, Math.min(durationMs, 6000));
  if (!isTauriRuntime()) return;
  try {
    const ok = await nexusTriggersTest(activeSensationsSlot(), durationMs);
    toast(ok ? `Prueba de gatillos activa (${Math.round(durationMs / 1000)} s)` : 'Conecta un DualSense para probar los gatillos', 2400);
  } catch (e) {
    toastErr('No se pudo probar Trigger Lab', e);
  }
}

export async function saveAudioHaptics(cfg: NexusAudioHaptics) {
  const slot = activeSensationsSlot();
  const payload = { ...cfg, slot };
  nx.haptics = payload;
  if (!isTauriRuntime()) return;
  try {
    nx.haptics = await nexusHapticsSet(payload);
  } catch (e) {
    toastErr('No se pudo guardar Audio Haptics', e);
  }
}

export async function testAudioHaptics() {
  blip(680);
  nx.sensationsTesting = 'haptics';
  setTimeout(() => { if (nx.sensationsTesting === 'haptics') nx.sensationsTesting = ''; }, 3000);
  if (!isTauriRuntime()) return;
  try {
    const ok = await nexusHapticsTest(activeSensationsSlot(), 3000);
    toast(ok ? 'Barrido de Audio Haptics activo (3 s)' : 'Conecta un mando para probar la háptica', 2200);
  } catch (e) {
    toastErr('No se pudo probar Audio Haptics', e);
  }
}

export async function testGripRumble() {
  blip(660);
  nx.sensationsTesting = 'rumble';
  setTimeout(() => { if (nx.sensationsTesting === 'rumble') nx.sensationsTesting = ''; }, 3000);
  if (!isTauriRuntime()) return;
  try {
    const res = await nexusDiagFeedbackTest('rumble', activeSensationsSlot());
    toast(res.message || (res.ok ? 'Vibración HID activa (3 s)' : 'Conecta un mando para probar la vibración'), 2400);
  } catch (e) {
    toastErr('No se pudo probar la vibración HID', e);
  }
}

export async function fireQuickRumble(heavy: number, light: number, durationMs: number) {
  blip(heavy === 0 && light === 0 ? 400 : 620);
  if (!isTauriRuntime()) return;
  try {
    await nexusRumble(activeSensationsSlot(), heavy, light, durationMs);
  } catch (e) {
    toastErr('No se pudo enviar vibración', e);
  }
}

export async function testCombinedSensations() {
  blip(720);
  nx.sensationsTesting = 'combined';
  setTimeout(() => { if (nx.sensationsTesting === 'combined') nx.sensationsTesting = ''; }, 3500);
  if (!isTauriRuntime()) {
    toast('Prueba combinada de gatillos y háptica', 2200);
    return;
  }
  const slot = activeSensationsSlot();
  try {
    const [tOk, hOk] = await Promise.all([
      nexusTriggersTest(slot, 4000).catch(() => false),
      nx.haptics.enabled
        ? nexusHapticsTest(slot, 3000).catch(() => false)
        : nexusDiagFeedbackTest('rumble', slot).then((r) => !!r.ok).catch(() => false),
    ]);
    if (tOk || hOk) {
      toast('Prueba activa en el mando: aprieta L2/R2 y nota las empuñaduras', 2600);
    } else {
      toast('Conecta un DualSense para probar las sensaciones', 2200);
    }
  } catch (e) {
    toastErr('No se pudo lanzar la prueba combinada', e);
  }
}

let globalOskHandler: ((c: string) => boolean) | null = null;
let nexusHubHandler: ((c: string) => boolean) | null = null;
let oskReturnHub = false;

export function setGlobalOskHandler(fn: ((c: string) => boolean) | null) {
  globalOskHandler = fn;
}

export function setNexusHubHandler(fn: ((c: string) => boolean) | null) {
  nexusHubHandler = fn;
}

export function openGlobalOsk() {
  oskReturnHub =
    nx.panelOpen ||
    nx.lightbarOpen ||
    nx.sensationsOpen ||
    nx.editorOpen ||
    nx.nintendoOpen ||
    nx.wizardOpen ||
    nx.networkOpen ||
    nx.diagnosticsOpen;
  closeNexusModals();
  nx.globalOskOpen = true;
  blip(640);
}

export function closeGlobalOsk() {
  nx.globalOskOpen = false;
  if (oskReturnHub) {
    oskReturnHub = false;
    nx.panelOpen = true;
  }
  blip(420);
}

export async function saveQuickSwitch(patch: Partial<NexusQuickSwitchConfig>) {
  const next: NexusQuickSwitchConfig = { ...nx.quickSwitch, ...patch };
  nx.quickSwitch = next;
  blip(600);
  if (!isTauriRuntime()) return;
  try {
    nx.quickSwitch = await nexusQuickSwitchSet(next);
  } catch (e) {
    toastErr('No se pudo guardar el cambio rápido de perfiles', e);
  }
}

export async function toggleSwipeProfiles() {
  await saveQuickSwitch({ swipeProfiles: !nx.quickSwitch.swipeProfiles });
}

export async function cycleQuickSwitchProfile(slot = 0, dir: -1 | 1 = 1) {
  if (!isTauriRuntime()) {
    const next = nexusNextProfile(nx.editorProfile);
    nx.editorProfile = next;
    toast(`Perfil cambiado a «${next}» (vista previa)`, 2000);
    blip(640);
    return;
  }
  try {
    const r = await nexusQuickSwitchCycle(slot, dir);
    if (r.profile) {
      nx.editorProfile = r.profile;
      toast(`Perfil activo: ${r.profile}`, 2200);
      blip(640);
      void refreshNexusPanel();
    }
  } catch (e) {
    toastErr('No se pudo alternar el perfil rápido', e);
  }
}

export async function refreshQuickSwitch() {
  if (!isTauriRuntime()) return;
  try {
    nx.quickSwitch = await nexusQuickSwitchGet();
  } catch { /* ignore */ }
}

export function formatBatteryLabel(c: NexusControllerInfo): string {
  if (c.batteryFull) return '100% · Completa';
  const base = c.batteryBand ? `${c.batteryBand} (${c.battery}%)` : `${c.battery}%`;
  return c.charging ? `${base} · Cargando` : base;
}

export const NEXUS_OUT_TYPES = [
  { id: 'ViiperX360', label: 'Xbox 360' },
  { id: 'ViiperDS4', label: 'DualShock 4' },
  { id: 'ViiperDualSense', label: 'DualSense' },
  { id: 'ViiperDualSenseEdge', label: 'DualSense Edge' },
] as const;

export function nexusOutLabel(raw: string): string {
  const k = raw.toLowerCase();
  if (k.includes('edge')) return 'DualSense Edge';
  if (k.includes('dualsense')) return 'DualSense';
  if (k.includes('ds4')) return 'DualShock 4';
  if (k.includes('x360')) return 'Xbox 360';
  return raw || 'Sin salida';
}

export function nexusNextOutType(cur: string): string {
  const idx = NEXUS_OUT_TYPES.findIndex((o) => o.id.toLowerCase() === cur.toLowerCase());
  return NEXUS_OUT_TYPES[(idx + 1) % NEXUS_OUT_TYPES.length].id;
}

export function nexusNextProfile(cur: string): string {
  const names = nx.profiles.map((p) => p.name);
  if (!names.length) return 'Default';
  const idx = names.indexOf(cur);
  return names[(idx + 1) % names.length];
}

export type NexusCtrlAction = 'profile' | 'link' | 'ping' | 'bt';

export function nexusControllerActions(c: NexusControllerInfo): NexusCtrlAction[] {
  const list: NexusCtrlAction[] = ['profile'];
  if (c.mac) list.push('link');
  list.push('ping');
  if (c.connectionType === 'BT') list.push('bt');
  return list;
}

export const NEXUS_FAMILY_KEYS: Array<{
  key: keyof NexusDeviceFamilyOptions;
  title: string;
  desc: string;
  icon: string;
  defaultOn: boolean;
}> = [
  {
    key: 'dualSenseEnabled',
    title: 'DualSense y DualSense Edge',
    desc: 'Háptica, gatillos adaptativos, barra de luz viva y batería en 9 escalones.',
    icon: 'pad',
    defaultOn: true,
  },
  {
    key: 'ds4Enabled',
    title: 'DualShock 4 y mandos PS4',
    desc: 'Incluye v1, v2 y mandos compatibles de terceros.',
    icon: 'pad',
    defaultOn: true,
  },
  {
    key: 'switchProEnabled',
    title: 'Nintendo Switch Pro (1 y 2)',
    desc: 'Conexión USB, Bluetooth y BLE con giroscopio y HD Rumble.',
    icon: 'console',
    defaultOn: true,
  },
  {
    key: 'joyConEnabled',
    title: 'Nintendo Joy-Con (1 y 2)',
    desc: 'Unión de par y sensores de movimiento.',
    icon: 'console',
    defaultOn: true,
  },
  {
    key: 'ds3Enabled',
    title: 'DualShock 3 / SIXAXIS',
    desc: 'Requiere el driver DsHidMini o BthPS3.',
    icon: 'pad',
    defaultOn: false,
  },
  {
    key: 'disconnectBtAtStop',
    title: 'Apagar mandos Bluetooth al detener el motor',
    desc: 'Ahorra batería al cerrar Visor o apagar el motor de mandos.',
    icon: 'power',
    defaultOn: false,
  },
  {
    key: 'quickCharge',
    title: 'Carga rápida al conectar por cable',
    desc: 'Desconecta Bluetooth automáticamente al enchufar el USB.',
    icon: 'spark',
    defaultOn: false,
  },
];

export function setNexusPanelTab(tab: 'controllers' | 'slots' | 'families') {
  nx.panelTab = tab;
  nx.panelRow = 0;
  nx.panelCol = 0;
}

export async function refreshNexusPanel() {
  await ensureListeners();
  if (!isTauriRuntime()) return;
  nx.panelLoading = true;
  try {
    const [ctrls, profs, slots, opts] = await Promise.all([
      nexusControllers().catch(() => nx.controllers),
      nexusProfiles().catch(() => nx.profiles),
      nexusSlots().catch(() => nx.slots),
      nexusDeviceOptions().catch(() => nx.deviceOpts),
    ]);
    void refreshQuickSwitch();
    nx.controllers = ctrls;
    nx.profiles = profs;
    nx.slots = slots;
    nx.deviceOpts = opts;
    if (nx.panelTab === 'controllers' && nx.controllers.length > 0) {
      nx.panelRow = Math.min(nx.panelRow, nx.controllers.length - 1);
      const acts = nexusControllerActions(nx.controllers[nx.panelRow]);
      nx.panelCol = Math.min(nx.panelCol, acts.length - 1);
    } else if (nx.panelTab === 'slots' && nx.slots.length > 0) {
      nx.panelRow = Math.min(nx.panelRow, nx.slots.length - 1);
      nx.panelCol = Math.min(nx.panelCol, 2);
    }
  } catch (e) {
    toastErr('No se pudo actualizar el panel de mandos', e);
  } finally {
    nx.panelLoading = false;
  }
}

export function openNexusPanel(tab: 'controllers' | 'slots' | 'families' = 'controllers') {
  closeNexusModals();
  nx.panelTab = tab;
  nx.panelRow = 0;
  nx.panelCol = 0;
  nx.panelOpen = true;
  blip(620);
  void refreshNexusPanel();
}

export function closeNexusPanel() {
  nx.panelOpen = false;
  blip(420);
}

export function activateNexusPanelFocus() {
  if (nx.panelTab === 'controllers') {
    if (nx.controllers.length === 0) {
      if (!nx.engine?.engineRunning) void toggleNexusEngine();
      else void refreshNexusPanel();
      return;
    }
    const c = nx.controllers[nx.panelRow] ?? nx.controllers[0];
    if (!c) return;
    const acts = nexusControllerActions(c);
    const act = acts[nx.panelCol] ?? acts[0];
    if (act === 'profile') void applyControllerProfile(c.slot, nexusNextProfile(c.activeProfile));
    else if (act === 'link') void toggleLinkProfile(c);
    else if (act === 'ping') void pingController(c.slot);
    else if (act === 'bt') void disconnectControllerBt(c.slot);
    return;
  }
  if (nx.panelTab === 'slots') {
    const s = nx.slots[nx.panelRow];
    if (!s) return;
    if (nx.panelCol === 0) {
      void configureOutputSlot(s.index, {
        reserveStatus: s.reserveStatus === 'Permanent' ? 'Dynamic' : 'Permanent',
      });
    } else if (nx.panelCol === 1) {
      void configureOutputSlot(s.index, { permanentType: nexusNextOutType(s.permanentType) });
    } else {
      void configureOutputSlot(s.index, { action: s.attached ? 'unplug' : 'plug' });
    }
    return;
  }
  const item = NEXUS_FAMILY_KEYS[nx.panelRow];
  if (!item) return;
  const cur = nx.deviceOpts?.[item.key] ?? item.defaultOn;
  void updateDeviceFamilyOptions({ [item.key]: !cur });
}

export async function applyControllerProfile(slot: number, profile: string) {
  if (!isTauriRuntime() || !profile) return;
  try {
    await nexusApplyProfile(slot, profile);
    toast(`Perfil «${profile}» aplicado al mando ${slot + 1}`, 2200);
    await refreshNexusPanel();
  } catch (e) {
    toastErr('No se pudo aplicar el perfil', e);
  }
}

export async function toggleLinkProfile(c: NexusControllerInfo) {
  if (!isTauriRuntime() || !c.mac) return;
  const next = c.linkedProfile ? '' : (c.activeProfile || 'Default');
  try {
    await nexusLinkProfile(c.slot, next);
    toast(next ? `Perfil «${next}» vinculado a ${c.displayName}` : `Perfil desvinculado de ${c.displayName}`, 2400);
    await refreshNexusPanel();
  } catch (e) {
    toastErr('No se pudo actualizar el vínculo por MAC', e);
  }
}

export async function disconnectControllerBt(slot: number) {
  if (!isTauriRuntime()) return;
  try {
    await nexusDisconnectBt(slot);
    toast('Mando Bluetooth desconectado', 2200);
    await refreshNexusPanel();
  } catch (e) {
    toastErr('No se pudo desconectar el mando Bluetooth', e);
  }
}

export async function pingController(slot: number) {
  if (!isTauriRuntime()) return;
  try {
    await nexusRumble(slot, 180, 140, 260);
    blip(660);
  } catch (e) {
    toastErr('No se pudo hacer vibrar el mando', e);
  }
}

export async function configureOutputSlot(
  index: number,
  opts: { reserveStatus?: string; permanentType?: string; action?: 'plug' | 'unplug' | '' },
) {
  if (!isTauriRuntime()) return;
  try {
    nx.slots = await nexusConfigureSlot({ index, ...opts });
    blip(600);
  } catch (e) {
    toastErr('No se pudo configurar la ranura virtual', e);
  }
}

export async function updateDeviceFamilyOptions(patch: Partial<NexusDeviceFamilyOptions>) {
  const cur: NexusDeviceFamilyOptions = nx.deviceOpts ?? {
    dualSenseEnabled: true,
    ds4Enabled: true,
    switchProEnabled: true,
    joyConEnabled: true,
    ds3Enabled: false,
    sunshineBridgeEnabled: false,
    disconnectBtAtStop: false,
    quickCharge: false,
  };
  const next = { ...cur, ...patch };
  nx.deviceOpts = next;
  blip(580);
  if (!isTauriRuntime()) return;
  try {
    nx.deviceOpts = await nexusSetDeviceOptions(next);
  } catch (e) {
    toastErr('No se pudieron guardar las opciones de familias', e);
  }
}

function defaultProfileTuning(profileName = 'Default'): NexusProfileTuning {
  const defStick = () => ({
    deadZone: 10, antiDeadZone: 20, maxZone: 100, maxOutput: 100, maxOutputForce: false,
    deadZoneType: 'Radial', verticalScale: 100, rotation: 0, fuzz: 0,
    squareStick: false, squareRoundness: 5, antiSnapback: false, antiSnapbackDelta: 135, antiSnapbackTimeout: 50,
    outerBindDeadZone: 75, outerBindInvert: false, outputMode: 'Controls',
    deltaAccelEnabled: false, deltaAccelMultiplier: 4, deltaAccelMinTravel: 0.2, deltaAccelMaxTravel: 0.2,
    flickRealWorldCalibration: 5.3, flickThreshold: 0.9, flickTime: 0.1, flickMinAngle: 0,
    outCurveMode: 0, customCurve: '0.25, 0.10, 0.25, 1.00',
  });
  const defTrig = () => ({
    deadZone: 0, antiDeadZone: 0, maxZone: 100, maxOutput: 100, sensitivity: 1,
    outCurveMode: 0, customCurve: '0.25, 0.10, 0.25, 1.00', hipFireMs: 100, twoStageMode: 'Disabled',
  });
  return {
    slot: 0,
    profileName,
    ls: defStick(),
    rs: defStick(),
    l2: defTrig(),
    r2: defTrig(),
    touchpad: {
      outMode: 'Mouse', sensitivity: 100, scrollSensitivity: 0, tapSensitivity: 0, doubleTap: false,
      trackballEnabled: false, trackballFriction: 10, jitterCompensation: true, invert: 0,
      absMaxZoneX: 90, absMaxZoneY: 90, absSnapCenter: false,
      mouseStickDeadZone: 10, mouseStickMaxZone: 100, mouseStickAntiDeadX: 0.4, mouseStickAntiDeadY: 0.4,
    },
    gyro: {
      outMode: 'Controls', sensitivity: 100, verticalScale: 100, invert: 0, deadZone: 10,
      triggerTurns: true, triggers: '-1', mouseHorizontalAxis: 0,
      smoothingEnabled: false, smoothingMethod: 'OneEuro', oneEuroMinCutoff: 1.0, oneEuroBeta: 0.7, smoothingWeight: 0.5,
      mouseStickDeadZone: 30, mouseStickMaxZone: 830, mouseStickVerticalScale: 100,
      swipeDeadZoneX: 80, swipeDeadZoneY: 80, swipeDelayTime: 0,
      steeringWheelAxis: 'None', steeringWheelRange: 360,
    },
    advanced: {
      rumbleBoost: 100, rumbleAutostopTime: 0, dualSenseRumbleMode: 'Accurate',
      btPollRate: 4, idleDisconnectTimeout: 0, debouncingMs: 0, dinputOnly: false,
    },
  };
}

function defaultNintendoStatus(profileName = 'Default'): NexusNintendoStatus {
  return {
    bleDiscoveryState: 'Stopped',
    bleCanAssociate: false,
    devices: [],
    pairCandidates: [],
    bleCandidates: [],
    config: {
      slot: 0, profileName,
      switchProEnabled: true, joyConEnabled: true, automaticPairing: true,
      switchProHomeLed: true, joyConHomeLed: true,
      faceButtonLayout: 'Nintendo', joyConHoldMode: 'Vertical',
      connectionHapticEnabled: true, autoDisconnectMode: 'Off', autoDisconnectTimeoutSeconds: 0,
      irMouseEnabled: false, irMouseSource: 'Both', irMouseScrollMode: 'Vertical',
      leftIrSensitivity: 1.0, rightIrSensitivity: 1.0, leftIrThreshold: 'Medium', rightIrThreshold: 'Medium',
      highRateMousePresentation: true, leftStickMouseSensitivity: 1.0, rightStickMouseSensitivity: 1.0,
      dualGyroFusionEnabled: true, dualGyroMode: 'SwitchDominantSide', dualGyroDominantSide: 'Right', dualGyroActivationMode: 'Always',
      horizonStabilizationEnabled: true, magnetometerYawAssistEnabled: false,
      virtualGyroSoftDeadzone: 0, cemuhookYawSensitivity: 100,
      mapXboxImpulseTriggers: true, xboxImpulseDynamicFrequency: true, xboxImpulseFrequency: 160, xboxImpulseStrength: 80,
      xboxBodyRumbleMode: false, xboxBodyRumbleFrequency: 160, rumbleDelayMs: 0,
    },
  };
}

export function closeNexusModals() {
  nx.wizardOpen = false;
  nx.panelOpen = false;
  nx.lightbarOpen = false;
  nx.sensationsOpen = false;
  nx.globalOskOpen = false;
  nx.editorOpen = false;
  nx.nintendoOpen = false;
  nx.networkOpen = false;
  nx.diagnosticsOpen = false;
}

export function openProfileEditor(tab: typeof nx.editorTab = 'map', profile?: string) {
  closeNexusModals();
  if (profile) nx.editorProfile = profile;
  else if (nx.controllers[0]?.activeProfile) nx.editorProfile = nx.controllers[0].activeProfile;
  nx.editorTab = tab;
  nx.editorOpen = true;
  blip(620);
  void refreshProfileEditor(nx.editorProfile);
}

export function closeProfileEditor() {
  nx.editorOpen = false;
  blip(420);
}

export async function refreshProfileEditor(profile = nx.editorProfile, slot = 0) {
  nx.editorProfile = profile || 'Default';
  if (!isTauriRuntime()) {
    nx.editorState = nx.editorState ?? {
      slot, profileName: nx.editorProfile, outputType: 'Xbox 360',
      mappings: [], specialActions: [], conflicts: [],
    };
    nx.tuning = nx.tuning ?? defaultProfileTuning(nx.editorProfile);
    return;
  }
  try {
    const [ed, tun, profs] = await Promise.all([
      nexusProfileEditorGet(slot, nx.editorProfile),
      nexusProfileTuningGet(slot, nx.editorProfile),
      nexusProfiles().catch(() => null),
    ]);
    nx.editorState = ed;
    nx.tuning = tun;
    if (profs) nx.profiles = profs;
    void refreshQuickSwitch();
  } catch (e) {
    toastErr('No se pudo cargar el editor de perfiles', e);
  }
}

export async function saveControlMapping(mapping: NexusControlMapping, isShift = false, slot = 0) {
  if (!isTauriRuntime()) {
    if (nx.editorState) {
      const idx = nx.editorState.mappings.findIndex((m) => m.control === mapping.control);
      const next = [...nx.editorState.mappings];
      if (idx >= 0) next[idx] = mapping;
      else next.push(mapping);
      nx.editorState = { ...nx.editorState, mappings: next };
    }
    return;
  }
  try {
    nx.editorState = await nexusProfileEditorSetMapping(mapping, { slot, profile: nx.editorProfile, isShift });
    blip(620);
  } catch (e) {
    toastErr('No se pudo guardar el remapeo', e);
  }
}

export async function clearControlMapping(control: string, isShift = false, slot = 0) {
  if (!isTauriRuntime()) return;
  try {
    nx.editorState = await nexusProfileEditorClearMapping(control, { slot, profile: nx.editorProfile, isShift });
    blip(460);
  } catch (e) {
    toastErr('No se pudo restablecer el control', e);
  }
}

export async function saveSpecialAction(action: NexusSpecialAction, slot = 0) {
  if (!isTauriRuntime()) {
    if (nx.editorState) {
      const next = nx.editorState.specialActions.filter((a) => a.name !== action.name);
      next.push(action);
      nx.editorState = { ...nx.editorState, specialActions: next };
    }
    return;
  }
  try {
    nx.editorState = await nexusProfileEditorSaveSpecialAction(action, { slot, profile: nx.editorProfile });
    toast(`Acción especial «${action.name}» guardada`, 2200);
    blip(640);
  } catch (e) {
    toastErr('No se pudo guardar la acción especial', e);
  }
}

export async function deleteSpecialAction(name: string, slot = 0) {
  if (!isTauriRuntime()) {
    if (nx.editorState) {
      nx.editorState = {
        ...nx.editorState,
        specialActions: nx.editorState.specialActions.filter((a) => a.name !== name),
      };
    }
    return;
  }
  try {
    nx.editorState = await nexusProfileEditorDeleteSpecialAction(name, { slot, profile: nx.editorProfile });
    toast(`Acción «${name}» eliminada`, 2000);
    blip(440);
  } catch (e) {
    toastErr('No se pudo eliminar la acción especial', e);
  }
}

export async function saveProfileTuning(next: NexusProfileTuning, slot = 0) {
  nx.tuning = next;
  if (!isTauriRuntime()) return;
  try {
    nx.tuning = await nexusProfileTuningSet(next, slot);
  } catch (e) {
    toastErr('No se pudieron guardar los ajustes del perfil', e);
  }
}

export function openNintendoPanel(tab: typeof nx.nintendoTab = 'devices') {
  closeNexusModals();
  nx.nintendoTab = tab;
  nx.nintendoOpen = true;
  blip(620);
  void refreshNintendoPanel();
}

export function closeNintendoPanel() {
  nx.nintendoOpen = false;
  blip(420);
}

export async function refreshNintendoPanel(slot = 0) {
  if (!isTauriRuntime()) {
    nx.nintendo = nx.nintendo ?? defaultNintendoStatus(nx.editorProfile);
    return;
  }
  try {
    nx.nintendo = await nexusNintendoStatus(slot, nx.editorProfile);
  } catch (e) {
    toastErr('No se pudo consultar el ecosistema Nintendo', e);
  }
}

export async function saveNintendoConfig(next: NexusNintendoConfig, slot = 0) {
  if (nx.nintendo) nx.nintendo = { ...nx.nintendo, config: next };
  if (!isTauriRuntime()) return;
  try {
    nx.nintendo = await nexusNintendoSetConfig(next, slot);
    blip(580);
  } catch (e) {
    toastErr('No se pudieron guardar las opciones Nintendo', e);
  }
}

export async function linkJoyConPair(preferredId: number, otherId: number, isOriginal: boolean) {
  if (!isTauriRuntime()) return;
  try {
    const r = await nexusNintendoJoyconLink(preferredId, otherId, isOriginal);
    toast(r.message, 2600);
    await refreshNintendoPanel();
  } catch (e) {
    toastErr('No se pudieron unir los Joy-Con', e);
  }
}

export async function unlinkJoyConPair(slot: number) {
  if (!isTauriRuntime()) return;
  try {
    const r = await nexusNintendoJoyconUnlink(slot);
    toast(r.message, 2400);
    await refreshNintendoPanel();
  } catch (e) {
    toastErr('No se pudo separar el par Joy-Con', e);
  }
}

export async function pairSwitch2Ble(candidateId: number) {
  if (!isTauriRuntime()) return;
  try {
    const r = await nexusNintendoSwitch2PairBle(candidateId);
    toast(r.message, 2800);
    await refreshNintendoPanel();
  } catch (e) {
    toastErr('No se pudo asociar Switch 2 por BLE', e);
  }
}

export async function calibrateSwitch2(target: 'sticks' | 'gyro' | 'magnetometer', slot = 0) {
  if (!isTauriRuntime()) {
    toast(`Calibración de ${target} iniciada (vista previa)`, 2200);
    return;
  }
  try {
    const r = await nexusNintendoCalibrate(target, slot);
    toast(r.message, 3200);
    blip(640);
  } catch (e) {
    toastErr('No se pudo iniciar la calibración', e);
  }
}

function defaultNetworkStatus(): NexusNetworkStatus {
  return {
    config: {
      slot: 0,
      dsuEnabled: false,
      dsuPort: 26760,
      dsuListenAddress: '127.0.0.1',
      dsuSmoothingEnabled: false,
      dsuSmoothingMinCutoff: 0.4,
      dsuSmoothingBeta: 0.2,
      dsxEnabled: false,
      dsxPort: 6969,
      dsxListenAddress: '127.0.0.1',
      sunshineBridgeEnabled: false,
      useMoonlight: false,
      useAdvancedMoonlight: false,
      oscEnabled: false,
      oscPort: 9000,
      openRgbEnabled: false,
      openRgbPort: 6743,
      gameBarCompatibility: false,
    },
    engineRunning: false,
    dsuRunning: false,
    dsxRunning: false,
    dsxError: '',
    sunshineActiveDevices: 0,
    oscRunning: false,
    openRgbRunning: false,
    gameBarDiagnostics: 'Vista previa sin motor activo',
    vjoyAvailable: false,
    vjoyStatus: 'vJoy no instalado (opcional)',
  };
}

export function openNetworkPanel(tab: typeof nx.networkTab = 'dsu') {
  closeNexusModals();
  nx.networkTab = tab;
  nx.networkOpen = true;
  blip(620);
  void refreshNetworkPanel();
}

export function closeNetworkPanel() {
  nx.networkOpen = false;
  blip(420);
}

export async function refreshNetworkPanel(slot = 0) {
  if (!isTauriRuntime()) {
    nx.network = nx.network ?? defaultNetworkStatus();
    return;
  }
  try {
    nx.network = await nexusNetworkStatus(slot);
  } catch (e) {
    toastErr('No se pudo consultar el estado de servidores de red', e);
  }
}

export async function saveNetworkConfig(next: NexusNetworkConfig, slot = 0) {
  if (nx.network) nx.network = { ...nx.network, config: next };
  if (!isTauriRuntime()) return;
  try {
    nx.network = await nexusNetworkSetConfig(next, slot);
    blip(580);
  } catch (e) {
    toastErr('No se pudo guardar la configuración de red', e);
  }
}

export async function triggerGameBarTest() {
  if (!isTauriRuntime()) {
    toast('Prueba de Xbox Game Bar (vista previa)', 2000);
    return;
  }
  try {
    const r = await nexusNetworkOpenGameBar();
    toast(r.result || 'Orden enviada a Xbox Game Bar', 2600);
    await refreshNetworkPanel();
  } catch (e) {
    toastErr('No se pudo abrir Xbox Game Bar', e);
  }
}

export function openDiagnosticsPanel(tab: typeof nx.diagnosticsTab = 'readings') {
  closeNexusModals();
  nx.diagnosticsTab = tab;
  nx.diagnosticsOpen = true;
  blip(620);
  void refreshDiagnosticsTab();
}

export function closeDiagnosticsPanel() {
  nx.diagnosticsOpen = false;
  if (nx.health?.running && isTauriRuntime()) {
    void nexusDiagHealthStop().then((h) => { nx.health = h; }).catch(() => {});
  }
  blip(420);
}

export async function refreshDiagnosticsTab(slot = 0) {
  if (!isTauriRuntime()) {
    nx.xinput = nx.xinput.length
      ? nx.xinput
      : [0, 1, 2, 3].map((index) => ({
          index,
          connected: false,
          packetNumber: 0,
          buttons: 0,
          buttonsText: '',
          leftTrigger: 0,
          rightTrigger: 0,
          leftX: 0,
          leftY: 0,
          rightX: 0,
          rightY: 0,
        }));
    return;
  }
  try {
    const [readings, health, xinput, backups, logs] = await Promise.all([
      nexusDiagReadings(slot).catch(() => nx.readings),
      nexusDiagHealthStatus().catch(() => nx.health),
      nexusDiagXInput().catch(() => nx.xinput),
      nexusDiagBackupsList().catch(() => nx.backups),
      nexusDiagLogsGet().catch(() => nx.diagLogs),
    ]);
    nx.readings = readings;
    nx.health = health;
    nx.xinput = xinput;
    nx.backups = backups;
    nx.diagLogs = logs;
  } catch (e) {
    toastErr('No se pudo actualizar el diagnóstico', e);
  }
}

export async function startHealthTest(slot = 0) {
  if (!isTauriRuntime()) return;
  try {
    nx.health = await nexusDiagHealthStart(slot);
    blip(620);
  } catch (e) {
    toastErr('No se pudo iniciar la prueba de salud', e);
  }
}

export async function stopHealthTest() {
  if (!isTauriRuntime()) return;
  try {
    nx.health = await nexusDiagHealthStop();
    blip(460);
  } catch (e) {
    toastErr('No se pudo detener la prueba de salud', e);
  }
}

export async function runFeedbackWizardTest(
  kind: 'rumble' | 'audioHaptics' | 'triggers' | 'lightbar',
  slot = 0,
) {
  if (!isTauriRuntime()) {
    toast(`Prueba de feedback (${kind}) en vista previa`, 2000);
    return;
  }
  try {
    const r = await nexusDiagFeedbackTest(kind, slot);
    toast(r.message, 2800);
    blip(640);
  } catch (e) {
    toastErr('Error al ejecutar la prueba de feedback', e);
  }
}

export async function createNexusBackup() {
  if (!isTauriRuntime()) return;
  try {
    const r = await nexusDiagBackupsCreate();
    toast(r.message, 2800);
    nx.backups = await nexusDiagBackupsList();
  } catch (e) {
    toastErr('No se pudo crear la copia de seguridad', e);
  }
}

export async function restoreNexusBackup(fileName: string) {
  if (!isTauriRuntime()) return;
  try {
    const r = await nexusDiagBackupsRestore(fileName);
    toast(r.message, 3400);
    nx.backups = await nexusDiagBackupsList();
  } catch (e) {
    toastErr('No se pudo encolar la restauración', e);
  }
}

export async function queueNexusReset(scope: 'appearance' | 'profile' | 'all', profile = '') {
  if (!isTauriRuntime()) return;
  try {
    const r = await nexusDiagResetQueue(scope, profile);
    toast(r.message, 3400);
    nx.backups = await nexusDiagBackupsList();
  } catch (e) {
    toastErr('No se pudo encolar el restablecimiento', e);
  }
}

export async function exportNexusDiagnosticsZip() {
  if (!isTauriRuntime()) return;
  try {
    const r = await nexusDiagExportZip();
    toast(`${r.message}`, 3600);
  } catch (e) {
    toastErr('No se pudo exportar el ZIP de diagnóstico', e);
  }
}

export async function queryNexusLogs(opts: { query?: string; warningsOnly?: boolean; showDiagnostics?: boolean }) {
  if (!isTauriRuntime()) return;
  try {
    nx.diagLogs = await nexusDiagLogsGet(opts);
  } catch (e) {
    toastErr('No se pudieron cargar los logs', e);
  }
}

export async function clearNexusLogs() {
  if (!isTauriRuntime()) return;
  try {
    await nexusDiagLogsClear();
    nx.diagLogs = [];
    toast('Registro de eventos limpiado', 1800);
  } catch (e) {
    toastErr('No se pudo limpiar el registro', e);
  }
}

/** Control del mando dentro de «Estación DualSense» o el panel de mandos. Devuelve true si consumió la orden. */
export function nexusWizardCmd(c: string): boolean {
  if (nx.globalOskOpen) {
    if (globalOskHandler) return globalOskHandler(c);
    if (c === 'b') { closeGlobalOsk(); return true; }
    return true;
  }
  const hubOpen =
    nx.panelOpen ||
    nx.lightbarOpen ||
    nx.sensationsOpen ||
    nx.editorOpen ||
    nx.nintendoOpen ||
    nx.wizardOpen ||
    nx.networkOpen ||
    nx.diagnosticsOpen;
  if (hubOpen && nexusHubHandler) {
    return nexusHubHandler(c);
  }
  if (nx.editorOpen) {
    const tabs: Array<typeof nx.editorTab> = [
      'map', 'shift', 'macros', 'special', 'sticks', 'triggers', 'touchpad', 'gyro', 'advanced',
    ];
    if (c === 'b') { closeProfileEditor(); return true; }
    if (c === 'lb' || c === 'rb') {
      const idx = tabs.indexOf(nx.editorTab);
      nx.editorTab = tabs[(idx + (c === 'rb' ? 1 : -1) + tabs.length) % tabs.length];
      blip(560);
      return true;
    }
    return true;
  }
  if (nx.diagnosticsOpen) {
    const tabs: Array<typeof nx.diagnosticsTab> = ['readings', 'health', 'xinput', 'backups', 'logs'];
    if (c === 'b') { closeDiagnosticsPanel(); return true; }
    if (c === 'y') { void refreshDiagnosticsTab(); blip(520); return true; }
    if (c === 'lb' || c === 'rb') {
      const idx = tabs.indexOf(nx.diagnosticsTab);
      nx.diagnosticsTab = tabs[(idx + (c === 'rb' ? 1 : -1) + tabs.length) % tabs.length];
      blip(560);
      void refreshDiagnosticsTab();
      return true;
    }
    return true;
  }
  if (nx.networkOpen) {
    const tabs: Array<typeof nx.networkTab> = ['dsu', 'dsx', 'streaming', 'advanced'];
    if (c === 'b') { closeNetworkPanel(); return true; }
    if (c === 'y') { void refreshNetworkPanel(); blip(520); return true; }
    if (c === 'lb' || c === 'rb') {
      const idx = tabs.indexOf(nx.networkTab);
      nx.networkTab = tabs[(idx + (c === 'rb' ? 1 : -1) + tabs.length) % tabs.length];
      blip(560);
      return true;
    }
    return true;
  }
  if (nx.nintendoOpen) {
    const tabs: Array<typeof nx.nintendoTab> = ['devices', 'ir', 'motion', 'rumble'];
    if (c === 'b') { closeNintendoPanel(); return true; }
    if (c === 'y') { void refreshNintendoPanel(); blip(520); return true; }
    if (c === 'lb' || c === 'rb') {
      const idx = tabs.indexOf(nx.nintendoTab);
      nx.nintendoTab = tabs[(idx + (c === 'rb' ? 1 : -1) + tabs.length) % tabs.length];
      blip(560);
      return true;
    }
    return true;
  }
  if (nx.lightbarOpen) {
    if (c === 'b') { closeLightbarPanel(); return true; }
    if (c === 'lb' || c === 'rb' || c === 'lt' || c === 'rt') {
      const idx = LIGHTBAR_SECTION_ORDER.indexOf(nx.lightbarTab);
      const dir = (c === 'rb' || c === 'rt') ? 1 : -1;
      setLightbarTab(LIGHTBAR_SECTION_ORDER[(idx + dir + LIGHTBAR_SECTION_ORDER.length) % LIGHTBAR_SECTION_ORDER.length]);
      return true;
    }
    if (c === 'y') {
      resetNexusLightbar();
      return true;
    }
    if (nx.lightbarTab === 'flashes') {
      const n = LIGHTBAR_FLASH_PRESETS.length;
      if (c === 'a' || c === 'x') {
        void fireLightbarFlashPreset(nx.lightbarFlashIdx);
        return true;
      }
      if (c === 'left' && nx.lightbarFlashIdx > 0) { nx.lightbarFlashIdx -= 1; blip(500); }
      else if (c === 'right' && nx.lightbarFlashIdx < n - 1) { nx.lightbarFlashIdx += 1; blip(500); }
      else if (c === 'up' && nx.lightbarFlashIdx >= 3) { nx.lightbarFlashIdx -= 3; blip(500); }
      else if (c === 'down' && nx.lightbarFlashIdx + 3 < n) { nx.lightbarFlashIdx += 3; blip(500); }
      return true;
    }
    if (nx.lightbarTab === 'custom') {
      if (c === 'x') { void fireLightbarFlashPreset(0); return true; }
      if (nx.lightbarZone === 'modes') {
        if (c === 'left' && nx.lightbarColorIdx > 0) applyLightbarColor(nx.lightbarColorIdx - 1);
        else if (c === 'right' && nx.lightbarColorIdx < LIGHTBAR_SWATCHES.length - 1) applyLightbarColor(nx.lightbarColorIdx + 1);
        else if (c === 'a') applyLightbarColor(nx.lightbarColorIdx);
        else if (c === 'down') { nx.lightbarZone = 'color'; blip(500); }
        return true;
      }
      if (c === 'left' && nx.lightbarMacroIdx > 0) applyLightbarMacro(nx.lightbarMacroIdx - 1);
      else if (c === 'right' && nx.lightbarMacroIdx < LIGHTBAR_MACRO_PRESETS.length - 1) applyLightbarMacro(nx.lightbarMacroIdx + 1);
      else if (c === 'a') applyLightbarMacro(nx.lightbarMacroIdx);
      else if (c === 'up') { nx.lightbarZone = 'modes'; blip(500); }
      return true;
    }
    if (nx.lightbarTab === 'dualsense') {
      const muteOpts: NexusMuteLedMode[] = ['visor', 'native', 'always_off'];
      const pledOpts: NexusPlayerLedMode[] = ['profile', 'slot', 'off'];
      const curMute = (nx.lightbar?.muteLedMode ?? 'visor') as NexusMuteLedMode;
      const curPled = (nx.lightbar?.playerLedMode ?? 'profile') as NexusPlayerLedMode;
      if (nx.lightbarZone === 'modes') {
        const mi = Math.max(0, muteOpts.indexOf(curMute));
        if (c === 'left' && mi > 0) setLightbarMuteLedMode(muteOpts[mi - 1]);
        else if (c === 'right' && mi < muteOpts.length - 1) setLightbarMuteLedMode(muteOpts[mi + 1]);
        else if (c === 'down') { nx.lightbarZone = 'color'; blip(500); }
        return true;
      }
      const pi = Math.max(0, pledOpts.indexOf(curPled));
      if (c === 'left' && pi > 0) setLightbarPlayerLedMode(pledOpts[pi - 1]);
      else if (c === 'right' && pi < pledOpts.length - 1) setLightbarPlayerLedMode(pledOpts[pi + 1]);
      else if (c === 'up') { nx.lightbarZone = 'modes'; blip(500); }
      return true;
    }
    // Pestaña 'modes': rejilla 2×3 de modos principales + brillo, velocidad y amplitud (harmony).
    const curMode = (nx.lightbar?.mode ?? 'harmony') as NexusLightbarMode;
    const hasSpeed = lightbarSupportsSpeed(curMode);
    const hasSpread = curMode === 'harmony';
    const isPassthru = curMode === 'passthru';

    if (c === 'x') {
      void fireLightbarFlashPreset(0);
      return true;
    }
    if (nx.lightbarZone === 'modes') {
      if (c === 'a') {
        const m = LIGHTBAR_MAIN_MODES[nx.lightbarModeIdx];
        if (m) void setNexusLightbarMode(m);
        return true;
      }
      if (c === 'left' && nx.lightbarModeIdx % 2 > 0) { nx.lightbarModeIdx -= 1; blip(500); }
      else if (c === 'right' && nx.lightbarModeIdx % 2 === 0 && nx.lightbarModeIdx + 1 < LIGHTBAR_MAIN_MODES.length) { nx.lightbarModeIdx += 1; blip(500); }
      else if (c === 'up' && nx.lightbarModeIdx >= 2) { nx.lightbarModeIdx -= 2; blip(500); }
      else if (c === 'down') {
        if (nx.lightbarModeIdx + 2 < LIGHTBAR_MAIN_MODES.length) {
          nx.lightbarModeIdx += 2;
          blip(500);
        } else if (!isPassthru) {
          nx.lightbarZone = 'brightness';
          blip(520);
        }
      }
      return true;
    }
    if (nx.lightbarZone === 'brightness') {
      if (c === 'left') stepLightbarBrightness(-10);
      else if (c === 'right') stepLightbarBrightness(10);
      else if (c === 'up') { nx.lightbarZone = 'modes'; blip(500); }
      else if (c === 'down' && hasSpeed) { nx.lightbarZone = 'speed'; blip(500); }
      else if (c === 'down' && hasSpread) { nx.lightbarZone = 'spread'; blip(500); }
      return true;
    }
    if (nx.lightbarZone === 'speed') {
      if (c === 'left') stepLightbarSpeed(-1);
      else if (c === 'right') stepLightbarSpeed(1);
      else if (c === 'up') { nx.lightbarZone = 'brightness'; blip(500); }
      else if (c === 'down' && hasSpread) { nx.lightbarZone = 'spread'; blip(500); }
      return true;
    }
    if (nx.lightbarZone === 'spread') {
      const spreads: NexusHarmonySpread[] = ['subtle', 'balanced', 'wide'];
      const si = Math.max(0, spreads.indexOf((nx.lightbar?.harmonySpread ?? 'balanced') as NexusHarmonySpread));
      if (c === 'left' && si > 0) setLightbarHarmonySpread(spreads[si - 1]);
      else if (c === 'right' && si < spreads.length - 1) setLightbarHarmonySpread(spreads[si + 1]);
      else if (c === 'up') { nx.lightbarZone = hasSpeed ? 'speed' : 'brightness'; blip(500); }
      return true;
    }
    return true;
  }
  if (nx.sensationsOpen) {
    if (c === 'b') {
      if (nx.sensationsLevel === 'advanced') {
        setSensationsLevel('simple');
      } else {
        closeSensationsLab();
      }
      return true;
    }
    if (c === 'y') {
      void resetSensations();
      return true;
    }
    if (c === 'x') {
      if (nx.sensationsLevel === 'simple') {
        void testCombinedSensations();
      } else if (nx.sensationsTab === 'triggers') {
        void testTriggerLab(6000);
      } else if (nx.sensationsTab === 'haptics') {
        void testAudioHaptics();
      } else {
        void testGripRumble();
      }
      return true;
    }
    if (c === 'lb' || c === 'rb') {
      if (nx.sensationsLevel === 'simple') {
        setSensationsLevel('advanced');
      } else {
        const tabs: Array<'triggers' | 'haptics' | 'tests'> = ['triggers', 'haptics', 'tests'];
        const next = tabs[(tabs.indexOf(nx.sensationsTab) + (c === 'rb' ? 1 : -1) + tabs.length) % tabs.length];
        setSensationsAdvTab(next);
      }
      return true;
    }
    if (nx.sensationsLevel === 'simple') {
      if (nx.sensationsSimpleZone === 'profiles') {
        if (c === 'a') {
          const p = SENSATION_PROFILES[nx.sensationsProfileIdx];
          if (p) void applySensationProfile(p.id);
          return true;
        }
        if (c === 'left' && nx.sensationsProfileIdx % 3 > 0) { nx.sensationsProfileIdx -= 1; blip(500); }
        else if (c === 'right' && nx.sensationsProfileIdx % 3 < 2 && nx.sensationsProfileIdx + 1 < SENSATION_PROFILES.length) { nx.sensationsProfileIdx += 1; blip(500); }
        else if (c === 'up' && nx.sensationsProfileIdx >= 3) { nx.sensationsProfileIdx -= 3; blip(500); }
        else if (c === 'down') {
          if (nx.sensationsProfileIdx < 3) {
            nx.sensationsProfileIdx += 3;
            blip(500);
          } else {
            nx.sensationsSimpleZone = 'intensity';
            blip(520);
          }
        }
        return true;
      }
      if (nx.sensationsSimpleZone === 'intensity') {
        if (c === 'left' && nx.sensationsIntensityIdx > 0) {
          const opt = HAPTIC_INTENSITY_STEPS[nx.sensationsIntensityIdx - 1];
          if (opt) void setHapticIntensity(opt.id);
        } else if (c === 'right' && nx.sensationsIntensityIdx < HAPTIC_INTENSITY_STEPS.length - 1) {
          const opt = HAPTIC_INTENSITY_STEPS[nx.sensationsIntensityIdx + 1];
          if (opt) void setHapticIntensity(opt.id);
        } else if (c === 'a') {
          const opt = HAPTIC_INTENSITY_STEPS[nx.sensationsIntensityIdx];
          if (opt) void setHapticIntensity(opt.id);
        } else if (c === 'up') {
          nx.sensationsSimpleZone = 'profiles';
          blip(500);
        }
        return true;
      }
    }
    return true;
  }
  if (nx.globalOskOpen) {
    if (globalOskHandler) return globalOskHandler(c);
    if (c === 'b') { closeGlobalOsk(); return true; }
    return true;
  }
  if (nx.panelOpen) {
    const tabs: Array<'controllers' | 'slots' | 'families'> = ['controllers', 'slots', 'families'];
    if (c === 'b') { closeNexusPanel(); return true; }
    if (c === 'y') { void refreshNexusPanel(); blip(520); return true; }
    if (c === 'lb' || c === 'rb') {
      const idx = tabs.indexOf(nx.panelTab);
      setNexusPanelTab(tabs[(idx + (c === 'rb' ? 1 : -1) + tabs.length) % tabs.length]);
      blip(560);
      return true;
    }
    if (c === 'a') {
      activateNexusPanelFocus();
      return true;
    }
    if (c === 'x' && nx.panelTab === 'controllers') {
      const ctrl = nx.controllers[nx.panelRow] ?? nx.controllers[0];
      if (ctrl) void pingController(ctrl.slot);
      return true;
    }
    if (nx.panelTab === 'controllers') {
      const n = nx.controllers.length;
      if (n > 0) {
        const cur = nx.controllers[nx.panelRow] ?? nx.controllers[0];
        const acts = nexusControllerActions(cur);
        if (c === 'up' && nx.panelRow > 0) {
          nx.panelRow -= 1;
          nx.panelCol = Math.min(nx.panelCol, nexusControllerActions(nx.controllers[nx.panelRow]).length - 1);
          blip(500);
        } else if (c === 'down' && nx.panelRow < n - 1) {
          nx.panelRow += 1;
          nx.panelCol = Math.min(nx.panelCol, nexusControllerActions(nx.controllers[nx.panelRow]).length - 1);
          blip(500);
        } else if (c === 'left' && nx.panelCol > 0) {
          nx.panelCol -= 1;
          blip(500);
        } else if (c === 'right' && nx.panelCol < acts.length - 1) {
          nx.panelCol += 1;
          blip(500);
        }
      }
      return true;
    }
    if (nx.panelTab === 'slots') {
      const n = nx.slots.length;
      if (n > 0) {
        if (c === 'up' && nx.panelRow >= 2) {
          nx.panelRow -= 2;
          blip(500);
        } else if (c === 'down' && nx.panelRow + 2 < n) {
          nx.panelRow += 2;
          blip(500);
        } else if (c === 'left') {
          if (nx.panelCol > 0) {
            nx.panelCol -= 1;
            blip(500);
          } else if (nx.panelRow % 2 === 1) {
            nx.panelRow -= 1;
            nx.panelCol = 2;
            blip(500);
          }
        } else if (c === 'right') {
          if (nx.panelCol < 2) {
            nx.panelCol += 1;
            blip(500);
          } else if (nx.panelRow % 2 === 0 && nx.panelRow + 1 < n) {
            nx.panelRow += 1;
            nx.panelCol = 0;
            blip(500);
          }
        }
      }
      return true;
    }
    if (nx.panelTab === 'families') {
      const n = NEXUS_FAMILY_KEYS.length;
      if (c === 'up' && nx.panelRow > 0) {
        nx.panelRow -= 1;
        blip(500);
      } else if (c === 'down' && nx.panelRow < n - 1) {
        nx.panelRow += 1;
        blip(500);
      } else if (c === 'left' || c === 'right') {
        activateNexusPanelFocus();
      }
      return true;
    }
    return true;
  }
  if (!nx.wizardOpen) return false;
  if (nx.logOpen) {
    if (c === 'b' || c === 'a') { nx.logOpen = false; blip(420); }
    return true;
  }
  if (c === 'b') { closeNexusWizard(); return true; }
  if (c === 'y') { void refreshNexusDrivers(false); blip(520); return true; }
  if (c === 'x') { runPrimaryWizardAction(); return true; }
  if (c === 'a') { activateWizardFocus(nx.focus); return true; }

  const cur = nx.focus;
  if (c === 'right') {
    if (cur === 0) nx.focus = 1;
    else if (cur === 1) nx.focus = 5;
    else if (cur === 2) nx.focus = 3;
    else if (cur === 3 || cur === 4) nx.focus = 5;
    else if (cur === 6) nx.focus = 7;
    blip(500);
    return true;
  }
  if (c === 'left') {
    if (cur === 1) nx.focus = 0;
    else if (cur === 3) nx.focus = 2;
    else if (cur === 5) nx.focus = 1;
    else if (cur === 6) nx.focus = 4;
    else if (cur === 7) nx.focus = 6;
    blip(500);
    return true;
  }
  if (c === 'down') {
    if (cur === 0) nx.focus = 2;
    else if (cur === 1) nx.focus = 3;
    else if (cur === 2 || cur === 3) nx.focus = 4;
    else if (cur === 5) nx.focus = 6;
    blip(500);
    return true;
  }
  if (c === 'up') {
    if (cur === 2) nx.focus = 0;
    else if (cur === 3) nx.focus = 1;
    else if (cur === 4) nx.focus = 2;
    else if (cur === 6 || cur === 7) nx.focus = 5;
    blip(500);
    return true;
  }
  return true;
}
