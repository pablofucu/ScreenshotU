// Cliente tipado del motor C# de mandos (VisorNexusEngine, basado en DS4Windows Nexus v1.0.2).
import { invoke, listen } from './ipc';
import type { UnlistenFn } from '@tauri-apps/api/event';

export interface NexusControllerInfo {
  slot: number;
  displayName: string;
  deviceType: string;
  mac: string;
  connectionType: string;
  battery: number;
  batterySteps?: number;
  batteryBand?: string;
  charging: boolean;
  batteryFull: boolean;
  isExclusive: boolean;
  isDualSense?: boolean;
  activeProfile: string;
  linkedProfile?: string;
  outputType: string;
  lightbarHex: string;
  latencyMs: number;
  pollRateHz?: number;
  feedbackLanes?: string[];
}

export interface NexusOutputSlot {
  index: number;
  attached: boolean;
  reserveStatus: 'Dynamic' | 'Permanent' | string;
  permanentType: string;
  currentType: string;
  inputBound: boolean;
  inputSlot: number;
  inputDisplayName: string;
  xinputIndex: number;
}

export type NexusLightbarMode =
  | 'harmony'
  | 'auto'
  | 'solid'
  | 'breathing'
  | 'rainbow'
  | 'reactive'
  | 'audio'
  | 'input'
  | 'battery'
  | 'macro'
  | 'passthru';

export type NexusHarmonySpread = 'subtle' | 'balanced' | 'wide';
export type NexusLightbarColorSource = 'atmos' | 'custom';
export type NexusPlayerLedMode = 'profile' | 'slot' | 'off';
export type NexusPlayerLedBrightness = 'auto' | 'high' | 'medium' | 'low';
export type NexusMuteLedMode = 'visor' | 'mic' | 'charging_pulse' | 'native' | 'always_off';
export type NexusHomeLedMode = 'visor' | 'flashes_only' | 'breathing' | 'off';
export type NexusMultiPadPolicy = 'sync' | 'wave' | 'per_player';

export interface NexusLightbarRgb {
  r: number;
  g: number;
  b: number;
}

export interface NexusLightbarNightMode {
  enabled: boolean;
  followWindowsNightLight: boolean;
  startHour: number;
  endHour: number;
  maxBrightness: number;
  capFlashes: boolean;
}

export interface NexusLightbarSyncOut {
  enabled: boolean;
  openRgbEnabled: boolean;
  openRgbHost: string;
  openRgbPort: number;
  wledEnabled: boolean;
  wledHost: string;
  wledUdpPort: number;
  dynamicLightingEnabled: boolean;
}

export interface NexusLightbarFlashFilter {
  captures: boolean;
  achievements: boolean;
  battery: boolean;
  system: boolean;
  recording: boolean;
  allowOverPassthru: boolean;
}

export interface NexusLightbarGameOverride {
  mode: string;
  r?: number;
  g?: number;
  b?: number;
  allowFlashes?: boolean;
}

export interface NexusLightbarRuntimeState {
  visorWindowOpen?: boolean;
  quickMenuOpen?: boolean;
  recordingActive?: boolean;
  dndActive?: boolean;
  activeGameId?: string;
  clearActiveGame?: boolean;
  gameOverride?: NexusLightbarGameOverride;
}

export interface NexusLightbarSlotCapabilities {
  rgb: boolean;
  playerLeds: boolean;
  playerLedBrightness: boolean;
  muteLed: boolean;
  homeLed: boolean;
}

export interface NexusLightbarSlotStatus {
  slot: number;
  deviceType: 'dualsense' | 'dualsense_edge' | 'ds4' | 'ds3' | 'switch_pro' | 'joycon_l' | 'joycon_r' | 'switch2' | 'other' | string;
  transport: 'usb' | 'bt' | string;
  battery: number;
  charging: boolean;
  owner: 'visor' | 'passthru' | 'native' | 'dsx' | 'openrgb' | 'override' | string;
  currentHex: string;
  capabilities: NexusLightbarSlotCapabilities;
}

export interface NexusLightbarStatus {
  dndActive: boolean;
  nightModeActive: boolean;
  activeGameId?: string | null;
  slots: NexusLightbarSlotStatus[];
}

export interface NexusTriggerSide {
  mode: 'Feedback' | 'Weapon' | 'Vibration' | string;
  startPercent: number;
  wallPercent: number;
  forcePercent: number;
}

export interface NexusTriggerLab {
  slot: number;
  enabled: boolean;
  linked: boolean;
  leftActive: boolean;
  rightActive: boolean;
  leftGameRumble: boolean;
  rightGameRumble: boolean;
  presetId: string;
  left: NexusTriggerSide;
  right: NexusTriggerSide;
  isDualSenseEdge?: boolean;
}

export interface NexusAudioHaptics {
  slot: number;
  enabled: boolean;
  mode: 'Mix' | 'Replace' | string;
  source: 'SystemAudio' | 'Process' | string;
  autoGameDetection: boolean;
  processId: number;
  gainPercent: number;
  leftStrengthPercent: number;
  rightStrengthPercent: number;
  balance: number;
  bassFocus: 'Low' | 'Balanced' | 'Punchy' | 'Wide' | 'Deep' | string;
  response: string;
  streamToSpeaker: boolean;
  headsetOnly: boolean;
  runtimeMessage?: string;
}

export interface NexusQuickSwitchConfig {
  swipeProfiles: boolean;
  whitelist: string[];
  muteToggleEnabled: boolean;
  muteProfileA: string;
  muteProfileB: string;
}

export interface NexusLightbarMacroStep {
  r: number;
  g: number;
  b: number;
  durationMs: number;
}

export interface NexusLightbarConfig {
  mode: NexusLightbarMode | string;
  context?: 'home' | 'app' | string;
  r: number;
  g: number;
  b: number;
  speed?: number;
  brightness?: number;
  harmonySpread?: NexusHarmonySpread | string;
  reactiveColorSource?: NexusLightbarColorSource | string;
  audioColorSource?: NexusLightbarColorSource | string;
  inputAccentRgb?: NexusLightbarRgb;
  macroSmooth?: boolean;
  macroSteps?: NexusLightbarMacroStep[];
  whiteWarmth?: number;
  playerLedMode?: NexusPlayerLedMode | string;
  playerLedBrightness?: NexusPlayerLedBrightness | string;
  muteLedMode?: NexusMuteLedMode | string;
  homeLedMode?: NexusHomeLedMode | string;
  multiPadPolicy?: NexusMultiPadPolicy | string;
  photosensitiveSafe?: boolean;
  visorWindowOpen?: boolean;
  nightMode?: NexusLightbarNightMode;
  flashes?: NexusLightbarFlashFilter;
  syncOut?: NexusLightbarSyncOut;
}

export interface NexusDeviceFamilyOptions {
  dualSenseEnabled: boolean;
  ds4Enabled: boolean;
  switchProEnabled: boolean;
  joyConEnabled: boolean;
  ds3Enabled: boolean;
  sunshineBridgeEnabled: boolean;
  disconnectBtAtStop: boolean;
  quickCharge: boolean;
}

export interface NexusLocalBinaryScan {
  scanned: boolean;
  nativeSdk: boolean;
  sdlHidapi: boolean;
  dsxMod: boolean;
  hidMarker: boolean;
  signals: string[];
}

export interface NexusOnlineDualSenseMeta {
  nativeDualsense: boolean;
  adaptiveTriggers: boolean;
  hapticFeedback: boolean;
  lightBar: boolean;
  wirelessSupport: boolean;
  source: string;
  checkedAtMs: number;
}

export interface NexusDualSenseDetectionReport {
  gameId: string;
  categoryKind?: 'pcGames' | 'switchEmulators' | 'visualNovels' | string;
  layer1: NexusLocalBinaryScan;
  layer2?: NexusOnlineDualSenseMeta | null;
  layer3Override?: PadMode | null;
  nativeSupported: boolean;
  confidence: string;
  summary: string;
}

export interface NexusEffectivePadPlan {
  mode: PadMode;
  profileName: string;
  audioHapticsEnabled: boolean;
  audioHapticsMixPct: number;
  triggersEnabled: boolean;
  gyroDsuEnabled: boolean;
  readingMouseMode: boolean;
  reason: string;
}

export interface NexusDualSenseCheckResult {
  report: NexusDualSenseDetectionReport;
  plan: NexusEffectivePadPlan;
}

export interface NexusProfileSummary {
  name: string;
  path: string;
}

export interface NexusStatus {
  available: boolean;
  sidecarRunning: boolean;
  engineRunning: boolean;
  engineVersion: string;
  binaryPath: string;
  dataDir: string;
  pid: number;
  uptimeMs: number;
  viiperReady: boolean;
  viiperStatus: string;
  controllerCount: number;
  lastError: string | null;
  ipcLatencyMs?: number | null;
  eventPipeConnected?: boolean;
  recoveryCount?: number;
  maxRecoveries?: number;
  recoveryState?: string;
}

export interface NexusLifecycleEvent {
  state: 'recovering' | 'recovered' | 'failed' | string;
  attempt: number;
  maxAttempts: number;
  pid: number;
  message: string;
}

export interface NexusSelfTestStep {
  id: string;
  label: string;
  status: 'pending' | 'run' | 'ok' | 'warn' | 'bad' | string;
  durationMs: number;
  detail: string;
}

export interface NexusSelfTestReport {
  ok: boolean;
  passed: number;
  total: number;
  totalMs: number;
  latencyMs: number | null;
  pid: number;
  steps: NexusSelfTestStep[];
}

export interface NexusDriverSetupStatus {
  viiperInstalled: boolean;
  viiperVerified: boolean;
  viiperVersion: string;
  viiperRunning: boolean;
  viiperPath: string;
  viiperMessage: string;
  usbipInstalled: boolean;
  usbipVersion: string;
  usbipReady: boolean;
  usbipRebootRequired: boolean;
  usbipMessage: string;
  citrixConflict: boolean;
  citrixMessage: string;
  hidHideInstalled: boolean;
  hidHideActive: boolean;
  hidHideWhitelistReady: boolean;
  hidePhysicalEnabled: boolean;
  reclaimSteamInput: boolean;
  steamRunning: boolean;
  fakerInputInstalled: boolean;
  fakerInputVersion: string;
  checkpointPending: boolean;
  restartRequired: boolean;
  checkpointComponent: string;
  checkpointStage: string;
  isAdmin: boolean;
  setupRunning: boolean;
  ready: boolean;
  displayText: string;
  setupLogPath: string;
}

export interface NexusSetupActionResult {
  ok: boolean;
  ready: boolean;
  restartRequired: boolean;
  message: string;
  status: NexusDriverSetupStatus | null;
}

export interface NexusSteamReclaimResult {
  ok: boolean;
  reclaimedCount: number;
  requiresAdmin: boolean;
  steamRunning: boolean;
  message: string;
}

export interface NexusSetupLog {
  path: string;
  exists: boolean;
  content: string;
}

export interface NexusSetupProgress {
  operation?: string;
  stage: string;
  percent?: number | null;
}

export type PadMode = 'auto' | 'native' | 'immersive' | 'playstation' | 'reading';
export type EffectivePadMode = 'immersive' | 'native' | 'playstation' | 'reading';
export type DefaultPadMode = 'immersive' | 'native' | 'playstation';
export type NativeBtPolicy = 'nativeOnly' | 'audioHapticsBt';

export interface NexusNativeStatus {
  active: boolean;
  mode: string;
  gameId: string;
  gameName: string;
  btPolicy: NativeBtPolicy | string;
  releasedSlots: number[];
  hidHideInstalled: boolean;
  hidHideActive: boolean;
  hidHideWasActive: boolean;
  dualSenseConnected: boolean;
  dualSenseModel: string;
  connectionType: 'USB' | 'BT' | 'None' | string;
  recoveredPending: boolean;
  message: string;
}

export interface NexusAudioDevice {
  id: string;
  name: string;
  isDefault: boolean;
  isControllerAudio: boolean;
}

export interface NexusGamePadInfo {
  gameId: string;
  mode: PadMode;
  effectiveMode: EffectivePadMode;
  defaultMode: DefaultPadMode;
  btPolicy: NativeBtPolicy;
  haptics?: boolean | null;
  effectiveHaptics: boolean;
  hapticsGain?: number | null;
  effectiveHapticsGain: number;
  triggers?: boolean | null;
  effectiveTriggers: boolean;
  gyroDsu?: boolean | null;
  effectiveGyroDsu: boolean;
  audioDeviceId?: string | null;
  audioDeviceName?: string | null;
  bridgeEnabled: boolean;
  dualSenseConnected: boolean;
  dualSenseModel: string;
  connectionType: 'USB' | 'BT' | 'None' | string;
  hidHideInstalled: boolean;
  hidHideActive: boolean;
  sidecarRunning: boolean;
  sessionActive: boolean;
  sessionMode: string;
}

export interface QuickMenuPadSummary {
  active: boolean;
  mode: string;
  btPolicy: string;
  bridgeEnabled: boolean;
  sidecarRunning: boolean;
  dualSenseConnected: boolean;
  dualSenseModel: string;
  connectionType: 'USB' | 'BT' | 'None' | string;
  ipcLatencyMs?: number | null;
  recoveryCount?: number;
  maxRecoveries?: number;
  recoveryState?: string;
  engineVersion?: string;
  controllers?: NexusControllerInfo[];
}

export const isTauriRuntime = () =>
  typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

export const nexusStatus = () => invoke<NexusStatus>('nexus_status');
export const nexusStart = () => invoke<NexusStatus>('nexus_start');
export const nexusStop = (immediateUnplug = false) =>
  invoke<NexusStatus>('nexus_stop', { immediateUnplug });
export const nexusRestart = () => invoke<NexusStatus>('nexus_restart');
export const nexusLifecycleSelfTest = () =>
  invoke<NexusSelfTestReport>('nexus_lifecycle_selftest');
export const nexusControllers = () => invoke<NexusControllerInfo[]>('nexus_controllers');
export const nexusDisconnectBt = (slot: number) => invoke<boolean>('nexus_disconnect_bt', { slot });
export const nexusLinkProfile = (slot: number, profile: string) =>
  invoke<boolean>('nexus_link_profile', { slot, profile });
export const nexusSlots = () => invoke<NexusOutputSlot[]>('nexus_slots');
export const nexusConfigureSlot = (opts: {
  index: number;
  reserveStatus?: string;
  permanentType?: string;
  action?: 'plug' | 'unplug' | '';
}) =>
  invoke<NexusOutputSlot[]>('nexus_configure_slot', {
    index: opts.index,
    reserveStatus: opts.reserveStatus ?? null,
    permanentType: opts.permanentType ?? null,
    action: opts.action ?? null,
  });
export const nexusDeviceOptions = () => invoke<NexusDeviceFamilyOptions>('nexus_device_options');
export const nexusSetDeviceOptions = (opts: NexusDeviceFamilyOptions) =>
  invoke<NexusDeviceFamilyOptions>('nexus_set_device_options', { opts });
export const nexusProfiles = () => invoke<NexusProfileSummary[]>('nexus_profiles');
export const nexusCreateProfile = (name: string, preset = 'gamepad') =>
  invoke<NexusProfileSummary[]>('nexus_create_profile', { name, preset });
export const nexusDuplicateProfile = (source: string, target: string) =>
  invoke<NexusProfileSummary[]>('nexus_duplicate_profile', { source, target });
export const nexusRenameProfile = (oldName: string, newName: string) =>
  invoke<NexusProfileSummary[]>('nexus_rename_profile', { oldName, newName });
export const nexusDeleteProfile = (name: string) =>
  invoke<NexusProfileSummary[]>('nexus_delete_profile', { name });
export const nexusDetectDualSense = (gameId: string, forceOnline = false) =>
  invoke<NexusDualSenseCheckResult>('nexus_detect_dualsense', { gameId, forceOnline });
export const nexusApplyProfile = (slot: number, profile: string) =>
  invoke<boolean>('nexus_apply_profile', { slot, profile });
export const nexusRumble = (slot: number, heavy = 160, light = 120, durationMs = 220) =>
  invoke<boolean>('nexus_rumble', { slot, heavy, light, durationMs });
export const nexusTriggersGet = (slot = 0) => invoke<NexusTriggerLab>('nexus_triggers_get', { slot });
export const nexusTriggersSet = (cfg: NexusTriggerLab) =>
  invoke<NexusTriggerLab>('nexus_triggers_set', { cfg });
export const nexusTriggersPreset = (presetId: string, slot = 0) =>
  invoke<NexusTriggerLab>('nexus_triggers_preset', { slot, presetId });
export const nexusTriggersTest = (slot = 0, durationMs = 6000) =>
  invoke<boolean>('nexus_triggers_test', { slot, durationMs });
export const nexusHapticsGet = (slot = 0) => invoke<NexusAudioHaptics>('nexus_haptics_get', { slot });
export const nexusHapticsSet = (cfg: NexusAudioHaptics) =>
  invoke<NexusAudioHaptics>('nexus_haptics_set', { cfg });
export const nexusHapticsTest = (slot = 0, durationMs = 3000) =>
  invoke<boolean>('nexus_haptics_test', { slot, durationMs });

export interface NexusHapticsTelemetry {
  slot: number;
  engineRunning: boolean;
  connected: boolean;
  deviceName: string;
  connectionType: string;
  enabled: boolean;
  runtimeOpen: boolean;
  active: boolean;
  statusMessage: string;
  mode: string;
  source: string;
  sourceDisplayName: string;
  bassFocus: string;
  response: string;
  gainPercent: number;
  leftStrengthPercent: number;
  rightStrengthPercent: number;
  streamToSpeaker: boolean;
  captureSampleRate: number;
  captureChannels: number;
  inputPeak: number;
  outputPeak: number;
  lastFrameMagnitude: number;
  maxCapturedMagnitude: number;
  dspEngine: string;
  nativeDspLoaded: boolean;
  rumbleHeavy: number;
  rumbleLight: number;
  capturedPackets: number;
  capturedNonSilentPackets: number;
  queuedFrames: number;
  underruns: number;
  dtxIdleBlocks: number;
  dtxAudioBlocks: number;
  dtxZeroFlushBlocks: number;
  standaloneWrites: number;
  standaloneWriteFailures: number;
  carrierDeferrals: number;
  gameCarrierMixes: number;
  gameCarrierMisses: number;
  bluetoothTransportReady: boolean;
  btBackpressured: boolean;
  btSpeakerClockActive: boolean;
  btPacerActive: boolean;
  pacerRealtimePending: number;
  pacerRealtimePresented: number;
  pacerPresentedReports: number;
  pacerRejectedReports: number;
  btWriterCompletedReports: number;
  btWriterDroppedReports: number;
  lastBtStatus: string;
  pacerLastError: string;
  signalPreviewActive: boolean;
  usbFramesQueued: number;
  lastTestResult: string;
}

export const nexusHapticsTelemetry = (slot = 0) =>
  invoke<NexusHapticsTelemetry>('nexus_haptics_telemetry', { slot });

export const nexusQuickSwitchGet = () => invoke<NexusQuickSwitchConfig>('nexus_quickswitch_get');
export const nexusQuickSwitchSet = (cfg: NexusQuickSwitchConfig) =>
  invoke<NexusQuickSwitchConfig>('nexus_quickswitch_set', { cfg });
export const nexusQuickSwitchCycle = (slot = 0, dir: -1 | 1 = 1) =>
  invoke<{ ok: boolean; slot: number; profile: string; previous: string }>('nexus_quickswitch_cycle', { slot, dir });
export const nexusOskInjectText = (text: string) =>
  invoke<boolean>('nexus_osk_inject_text', { text });
export const nexusOskInjectKey = (key: string) =>
  invoke<boolean>('nexus_osk_inject_key', { key });

export const nexusLightbar = (slot: number, r: number, g: number, b: number, ttlMs?: number) =>
  invoke<boolean>('nexus_lightbar', { slot, r, g, b, ttlMs: ttlMs ?? null });
export const nexusLightbarClear = (slot: number) =>
  invoke<boolean>('nexus_lightbar_clear', { slot });
export const nexusLightbarConfig = () => invoke<NexusLightbarConfig>('nexus_lightbar_config');
export const nexusSetLightbarConfig = (cfg: NexusLightbarConfig) =>
  invoke<NexusLightbarConfig>('nexus_set_lightbar_config', { cfg });
export const nexusLightbarReset = () => invoke<NexusLightbarConfig>('nexus_lightbar_reset');
export const nexusLightbarSetAtmos = (context: 'home' | 'app', r: number, g: number, b: number) =>
  invoke<boolean>('nexus_lightbar_set_atmos', { context, r, g, b });
export const nexusLightbarRuntime = (patch: NexusLightbarRuntimeState) =>
  invoke<boolean>('nexus_lightbar_runtime', { patch });
export const nexusLightbarStatus = () => invoke<NexusLightbarStatus>('nexus_lightbar_status');
export const nexusLightbarIdentify = (slot: number) =>
  invoke<boolean>('nexus_lightbar_identify', { slot });
export const nexusLightbarMeter = (slot: number, level01: number, durationMs = 1500) =>
  invoke<boolean>('nexus_lightbar_meter', { slot, level01, durationMs });
export const nexusLightbarFlash = (opts: {
  kind: string;
  r?: number;
  g?: number;
  b?: number;
  durationMs?: number;
  pulses?: number;
  slot?: number;
  bypassFilter?: boolean;
}) =>
  invoke<boolean>('nexus_lightbar_flash', {
    kind: opts.kind,
    r: opts.r ?? null,
    g: opts.g ?? null,
    b: opts.b ?? null,
    durationMs: opts.durationMs ?? null,
    pulses: opts.pulses ?? null,
    slot: opts.slot ?? null,
    bypassFilter: opts.bypassFilter ?? null,
  });

export const nexusHasPendingCheckpoint = () =>
  isTauriRuntime() ? invoke<boolean>('nexus_has_pending_checkpoint') : Promise.resolve(false);
export const nexusSetupStatus = (tryStartServer = false) =>
  invoke<NexusDriverSetupStatus>('nexus_setup_status', { tryStartServer });
export const nexusSetupInstallCore = () =>
  invoke<NexusSetupActionResult>('nexus_setup_install_core');
export const nexusSetupResume = () =>
  invoke<NexusSetupActionResult>('nexus_setup_resume');
export const nexusSetupInstallOptional = (component: 'HidHide' | 'FakerInput') =>
  invoke<NexusSetupActionResult>('nexus_setup_install_optional', { component });
export const nexusSetupRepairBroker = () =>
  invoke<NexusSetupActionResult>('nexus_setup_repair_broker');
export const nexusSetupSetHidHide = (opts: { hidePhysical?: boolean; reclaimSteamInput?: boolean }) =>
  invoke<NexusDriverSetupStatus>('nexus_setup_set_hidhide', {
    hidePhysical: opts.hidePhysical,
    reclaimSteamInput: opts.reclaimSteamInput,
  });
export const nexusSetupReclaimSteam = () =>
  invoke<NexusSteamReclaimResult>('nexus_setup_reclaim_steam');
export const nexusSetupReadLog = (maxLines = 160) =>
  invoke<NexusSetupLog>('nexus_setup_read_log', { maxLines });
export const nexusSetupRestartWindows = () =>
  invoke<boolean>('nexus_setup_restart_windows');

export const nexusNativeStatus = () => invoke<NexusNativeStatus>('nexus_native_status');
export const nexusGamePadInfo = (gameId: string) =>
  invoke<NexusGamePadInfo>('nexus_game_pad_info', { gameId });
export interface NexusGamePadPatch {
  btPolicy?: NativeBtPolicy;
  haptics?: 'auto' | 'on' | 'off';
  hapticsGain?: number;
  triggers?: 'auto' | 'on' | 'off';
  gyroDsu?: 'auto' | 'on' | 'off';
  audioDeviceId?: string;
  audioDeviceName?: string;
}

export const nexusSetGamePad = (gameId: string, mode: PadMode, patch?: NativeBtPolicy | NexusGamePadPatch) => {
  const opts: NexusGamePadPatch = typeof patch === 'string' ? { btPolicy: patch } : (patch ?? {});
  return invoke<NexusGamePadInfo>('nexus_set_game_pad', {
    gameId,
    mode,
    btPolicy: opts.btPolicy,
    haptics: opts.haptics,
    hapticsGain: opts.hapticsGain,
    triggers: opts.triggers,
    gyroDsu: opts.gyroDsu,
    audioDeviceId: opts.audioDeviceId,
    audioDeviceName: opts.audioDeviceName,
  });
};
export const nexusAudioDevices = () => invoke<NexusAudioDevice[]>('nexus_audio_devices');
export const nexusSetPadPrefs = (opts: { defaultMode?: DefaultPadMode; padBridge?: boolean }) =>
  invoke<{ defaultMode: DefaultPadMode; padBridge: boolean }>('nexus_set_pad_prefs', {
    defaultMode: opts.defaultMode,
    padBridge: opts.padBridge,
  });

export const onNexusStatus = (cb: (s: NexusStatus) => void): Promise<UnlistenFn> =>
  listen<NexusStatus>('nexus-status', (ev) => cb(ev.payload));

export const onNexusControllers = (cb: (list: NexusControllerInfo[]) => void): Promise<UnlistenFn> =>
  listen<NexusControllerInfo[]>('nexus-controllers', (ev) => cb(ev.payload));

export const onNexusSetupProgress = (cb: (p: NexusSetupProgress) => void): Promise<UnlistenFn> =>
  listen<NexusSetupProgress>('nexus-setup', (ev) => cb(ev.payload));

export const onNexusNative = (cb: (s: NexusNativeStatus) => void): Promise<UnlistenFn> =>
  listen<NexusNativeStatus>('nexus-native', (ev) => cb(ev.payload));

export const onNexusNativeRecovered = (cb: (s: NexusNativeStatus) => void): Promise<UnlistenFn> =>
  listen<NexusNativeStatus>('nexus-native-recovered', (ev) => cb(ev.payload));

export const onNexusLifecycle = (cb: (ev: NexusLifecycleEvent) => void): Promise<UnlistenFn> =>
  listen<NexusLifecycleEvent>('nexus-lifecycle', (ev) => cb(ev.payload));

export const onNexusSelfTestStep = (cb: (step: NexusSelfTestStep) => void): Promise<UnlistenFn> =>
  listen<NexusSelfTestStep>('nexus-selftest-step', (ev) => cb(ev.payload));

export const onNexusVisorWindowOpen = (cb: (open: boolean) => void): Promise<UnlistenFn> =>
  listen<boolean>('nexus-visor-window-open', (ev) => cb(ev.payload));

// ───────────────────────────── Fase 3: MDM-10, MDM-11, MDM-12 ─────────────────────────────

export interface NexusControlMapping {
  control: string;
  actionType: 'Default' | 'Button' | 'Key' | 'Macro' | string;
  actionBtn: string;
  actionKey: number;
  actionMacro: number[];
  keyType: number; // DS4KeyType bitflags: 1=ScanCode, 2=Toggle, 4=Unbound, 8=Macro, 16=HoldMacro, 32=RepeatMacro
  extras: string;
  shiftTrigger: number;
  shiftActionType: 'Default' | 'Button' | 'Key' | 'Macro' | string;
  shiftActionBtn: string;
  shiftActionKey: number;
  shiftActionMacro: number[];
  shiftKeyType: number;
  shiftExtras: string;
}

export interface NexusSpecialAction {
  name: string;
  controls: string;
  type:
    | 'Macro'
    | 'Program'
    | 'Profile'
    | 'Key'
    | 'MultiAction'
    | 'BatteryCheck'
    | 'DisconnectBT'
    | 'SASteeringWheelEmulationCalibrate'
    | 'GyroCalibrate'
    | string;
  details: string;
  delayTime: number;
  extras: string;
  enabledInProfile: boolean;
}

export interface NexusProfileEditorState {
  slot: number;
  profileName: string;
  outputType: string;
  mappings: NexusControlMapping[];
  specialActions: NexusSpecialAction[];
  conflicts: string[];
}

export interface NexusStickTuning {
  deadZone: number;
  antiDeadZone: number;
  maxZone: number;
  maxOutput: number;
  maxOutputForce: boolean;
  deadZoneType: 'Radial' | 'Axial' | string;
  verticalScale: number;
  rotation: number;
  fuzz: number;
  squareStick: boolean;
  squareRoundness: number;
  antiSnapback: boolean;
  antiSnapbackDelta: number;
  antiSnapbackTimeout: number;
  outerBindDeadZone: number;
  outerBindInvert: boolean;
  outputMode: 'Controls' | 'FlickStick' | string;
  deltaAccelEnabled: boolean;
  deltaAccelMultiplier: number;
  deltaAccelMinTravel: number;
  deltaAccelMaxTravel: number;
  flickRealWorldCalibration: number;
  flickThreshold: number;
  flickTime: number;
  flickMinAngle: number;
  outCurveMode: number; // 0=Linear, 1=Precision, 2=Quadratic, 3=Cubic, 4=Easeout, 5=Custom
  customCurve: string;
}

export interface NexusTriggerTuning {
  deadZone: number;
  antiDeadZone: number;
  maxZone: number;
  maxOutput: number;
  sensitivity: number;
  outCurveMode: number;
  customCurve: string;
  hipFireMs: number;
  twoStageMode: string;
}

export interface NexusTouchpadTuning {
  outMode: 'Mouse' | 'Controls' | 'MouseJoystick' | 'AbsoluteMouse' | 'Passthru' | string;
  sensitivity: number;
  scrollSensitivity: number;
  tapSensitivity: number;
  doubleTap: boolean;
  trackballEnabled: boolean;
  trackballFriction: number;
  jitterCompensation: boolean;
  invert: number;
  absMaxZoneX: number;
  absMaxZoneY: number;
  absSnapCenter: boolean;
  mouseStickDeadZone: number;
  mouseStickMaxZone: number;
  mouseStickAntiDeadX: number;
  mouseStickAntiDeadY: number;
}

export interface NexusGyroTuning {
  outMode: 'None' | 'Controls' | 'Mouse' | 'MouseJoystick' | 'DirectionalSwipe' | 'Passthru' | string;
  sensitivity: number;
  verticalScale: number;
  invert: number;
  deadZone: number;
  triggerTurns: boolean;
  triggers: string;
  mouseHorizontalAxis: number;
  smoothingEnabled: boolean;
  smoothingMethod: 'None' | 'OneEuro' | 'WeightedAverage' | string;
  oneEuroMinCutoff: number;
  oneEuroBeta: number;
  smoothingWeight: number;
  mouseStickDeadZone: number;
  mouseStickMaxZone: number;
  mouseStickVerticalScale: number;
  swipeDeadZoneX: number;
  swipeDeadZoneY: number;
  swipeDelayTime: number;
  steeringWheelAxis: string;
  steeringWheelRange: number;
}

export interface NexusProfileAdvanced {
  rumbleBoost: number;
  rumbleAutostopTime: number;
  dualSenseRumbleMode: 'Legacy' | 'Accurate' | 'Disabled' | 'Passthru' | string;
  btPollRate: number;
  idleDisconnectTimeout: number;
  debouncingMs: number;
  dinputOnly: boolean;
}

export interface NexusProfileTuning {
  slot: number;
  profileName: string;
  ls: NexusStickTuning;
  rs: NexusStickTuning;
  l2: NexusTriggerTuning;
  r2: NexusTriggerTuning;
  touchpad: NexusTouchpadTuning;
  gyro: NexusGyroTuning;
  advanced: NexusProfileAdvanced;
}

export interface NexusNintendoDevice {
  slot: number;
  displayName: string;
  deviceType: string;
  generation: 'Switch1' | 'Switch2' | string;
  connectionType: string;
  battery: number;
  batteryBand: string;
  joined: boolean;
}

export interface NexusNintendoPairCandidate {
  id: number;
  isOriginal: boolean;
  isLeft: boolean;
  label: string;
  arrivalOrdinal: number;
}

export interface NexusSwitch2BleCandidate {
  id: number;
  label: string;
  model: string;
}

export interface NexusNintendoConfig {
  slot: number;
  profileName: string;
  switchProEnabled: boolean;
  joyConEnabled: boolean;
  automaticPairing: boolean;
  switchProHomeLed: boolean;
  joyConHomeLed: boolean;
  faceButtonLayout: 'Nintendo' | 'Xbox' | string;
  joyConHoldMode: 'Vertical' | 'Horizontal' | string;
  connectionHapticEnabled: boolean;
  autoDisconnectMode: string;
  autoDisconnectTimeoutSeconds: number;
  irMouseEnabled: boolean;
  irMouseSource: string;
  irMouseScrollMode: string;
  leftIrSensitivity: number;
  rightIrSensitivity: number;
  leftIrThreshold: string;
  rightIrThreshold: string;
  highRateMousePresentation: boolean;
  leftStickMouseSensitivity: number;
  rightStickMouseSensitivity: number;
  dualGyroFusionEnabled: boolean;
  dualGyroMode: string;
  dualGyroDominantSide: string;
  dualGyroActivationMode: string;
  horizonStabilizationEnabled: boolean;
  magnetometerYawAssistEnabled: boolean;
  virtualGyroSoftDeadzone: number;
  cemuhookYawSensitivity: number;
  mapXboxImpulseTriggers: boolean;
  xboxImpulseDynamicFrequency: boolean;
  xboxImpulseFrequency: number;
  xboxImpulseStrength: number;
  xboxBodyRumbleMode: boolean;
  xboxBodyRumbleFrequency: number;
  rumbleDelayMs: number;
}

export interface NexusNintendoStatus {
  bleDiscoveryState: string;
  bleCanAssociate: boolean;
  devices: NexusNintendoDevice[];
  pairCandidates: NexusNintendoPairCandidate[];
  bleCandidates: NexusSwitch2BleCandidate[];
  config: NexusNintendoConfig;
}

export const nexusProfileEditorGet = (slot = 0, profile = '') =>
  invoke<NexusProfileEditorState>('nexus_profile_editor_get', { slot, profile });
export const nexusProfileEditorSetMapping = (
  mapping: NexusControlMapping,
  opts: { slot?: number; profile?: string; isShift?: boolean } = {},
) =>
  invoke<NexusProfileEditorState>('nexus_profile_editor_set_mapping', {
    slot: opts.slot ?? 0,
    profile: opts.profile ?? '',
    mapping,
    isShift: opts.isShift ?? false,
  });
export const nexusProfileEditorClearMapping = (
  control: string,
  opts: { slot?: number; profile?: string; isShift?: boolean } = {},
) =>
  invoke<NexusProfileEditorState>('nexus_profile_editor_clear_mapping', {
    slot: opts.slot ?? 0,
    profile: opts.profile ?? '',
    control,
    isShift: opts.isShift ?? false,
  });
export const nexusProfileEditorSaveSpecialAction = (
  action: NexusSpecialAction,
  opts: { slot?: number; profile?: string } = {},
) =>
  invoke<NexusProfileEditorState>('nexus_profile_editor_save_special_action', {
    slot: opts.slot ?? 0,
    profile: opts.profile ?? '',
    action,
  });
export const nexusProfileEditorDeleteSpecialAction = (
  name: string,
  opts: { slot?: number; profile?: string } = {},
) =>
  invoke<NexusProfileEditorState>('nexus_profile_editor_delete_special_action', {
    slot: opts.slot ?? 0,
    profile: opts.profile ?? '',
    name,
  });
export const nexusProfileEditorLiveInput = (slot = 0) =>
  invoke<{ pressed: string[] }>('nexus_profile_editor_live_input', { slot });

export const nexusProfileTuningGet = (slot = 0, profile = '') =>
  invoke<NexusProfileTuning>('nexus_profile_tuning_get', { slot, profile });
export const nexusProfileTuningSet = (tuning: NexusProfileTuning, slot = 0) =>
  invoke<NexusProfileTuning>('nexus_profile_tuning_set', { slot, tuning });

export const nexusNintendoStatus = (slot = 0, profile = '') =>
  invoke<NexusNintendoStatus>('nexus_nintendo_status', { slot, profile });
export const nexusNintendoSetConfig = (config: NexusNintendoConfig, slot = 0) =>
  invoke<NexusNintendoStatus>('nexus_nintendo_set_config', { slot, config });
export const nexusNintendoJoyconLink = (preferredId: number, otherId: number, isOriginal: boolean) =>
  invoke<{ ok: boolean; message: string }>('nexus_nintendo_joycon_link', {
    preferredId,
    otherId,
    isOriginal,
  });
export const nexusNintendoJoyconUnlink = (slot: number) =>
  invoke<{ ok: boolean; message: string }>('nexus_nintendo_joycon_unlink', { slot });
export const nexusNintendoSwitch2PairBle = (candidateId: number) =>
  invoke<{ ok: boolean; message: string }>('nexus_nintendo_switch2_pair_ble', { candidateId });
export const nexusNintendoCalibrate = (target: 'sticks' | 'gyro' | 'magnetometer', slot = 0) =>
  invoke<{ ok: boolean; message: string }>('nexus_nintendo_calibrate', { slot, target });

// ── MDM-13: Network Servers & Integrations (DSU, DSX, Sunshine/Moonlight, OSC, OpenRGB, Game Bar, vJoy) ──

export interface NexusNetworkConfig {
  slot: number;
  dsuEnabled: boolean;
  dsuPort: number;
  dsuListenAddress: string;
  dsuSmoothingEnabled: boolean;
  dsuSmoothingMinCutoff: number;
  dsuSmoothingBeta: number;
  dsxEnabled: boolean;
  dsxPort: number;
  dsxListenAddress: string;
  sunshineBridgeEnabled: boolean;
  useMoonlight: boolean;
  useAdvancedMoonlight: boolean;
  oscEnabled: boolean;
  oscPort: number;
  openRgbEnabled: boolean;
  openRgbPort: number;
  gameBarCompatibility: boolean;
}

export interface NexusNetworkStatus {
  config: NexusNetworkConfig;
  engineRunning: boolean;
  dsuRunning: boolean;
  dsxRunning: boolean;
  dsxError: string;
  sunshineActiveDevices: number;
  oscRunning: boolean;
  openRgbRunning: boolean;
  gameBarDiagnostics: string;
  vjoyAvailable: boolean;
  vjoyStatus: string;
}

export const nexusNetworkStatus = (slot = 0) =>
  invoke<NexusNetworkStatus>('nexus_network_status', { slot });
export const nexusNetworkSetConfig = (config: NexusNetworkConfig, slot = 0) =>
  invoke<NexusNetworkStatus>('nexus_network_set_config', { slot, config });
export const nexusNetworkOpenGameBar = () =>
  invoke<{ ok: boolean; result: string; diagnostics: string }>('nexus_network_open_game_bar');

// ── MDM-14: Live Readings, Health, Feedback Wizard, XInput, Backups & Logs ──

export interface NexusLiveReadings {
  slot: number;
  connected: boolean;
  deviceName: string;
  connectionType: string;
  battery: number;
  latencyMs: number;
  reportRateHz: number;
  lx: number;
  ly: number;
  rx: number;
  ry: number;
  leftOffsetPct: number;
  rightOffsetPct: number;
  l2: number;
  r2: number;
  gyroYaw: number;
  gyroPitch: number;
  gyroRoll: number;
  accelX: number;
  accelY: number;
  accelZ: number;
  touch1Active: boolean;
  touch1X: number;
  touch1Y: number;
  touch2Active: boolean;
  touch2X: number;
  touch2Y: number;
  pressedButtons: string[];
}

export interface NexusHealthButton {
  name: string;
  seen: boolean;
}

export interface NexusHealthReport {
  running: boolean;
  slot: number;
  samples: number;
  leftMean: number;
  leftPeak: number;
  rightMean: number;
  rightPeak: number;
  meanIntervalMs: number;
  peakIntervalMs: number;
  estimatedHz: number;
  axisMin: number[];
  axisMax: number[];
  buttons: NexusHealthButton[];
  idleSummary: string;
}

export interface NexusXInputSlot {
  index: number;
  connected: boolean;
  packetNumber: number;
  buttons: number;
  buttonsText: string;
  leftTrigger: number;
  rightTrigger: number;
  leftX: number;
  leftY: number;
  rightX: number;
  rightY: number;
}

export interface NexusLogEntry {
  timestampMs: number;
  time: string;
  level: string;
  warning: boolean;
  message: string;
}

export interface NexusBackupEntry {
  fileName: string;
  path: string;
  sizeBytes: number;
  modifiedMs: number;
}

export interface NexusBackupList {
  backupsDir: string;
  pendingRestore: boolean;
  pendingReset: boolean;
  items: NexusBackupEntry[];
}

export const nexusDiagReadings = (slot = 0) =>
  invoke<NexusLiveReadings>('nexus_diag_readings', { slot });
export const nexusDiagHealthStart = (slot = 0) =>
  invoke<NexusHealthReport>('nexus_diag_health_start', { slot });
export const nexusDiagHealthStop = () =>
  invoke<NexusHealthReport>('nexus_diag_health_stop');
export const nexusDiagHealthStatus = () =>
  invoke<NexusHealthReport>('nexus_diag_health_status');
export const nexusDiagFeedbackTest = (
  kind: 'rumble' | 'audioHaptics' | 'triggers' | 'lightbar',
  slot = 0,
) =>
  invoke<{ ok: boolean; kind: string; slot: number; message: string }>('nexus_diag_feedback_test', {
    slot,
    kind,
  });
export const nexusDiagXInput = () =>
  invoke<NexusXInputSlot[]>('nexus_diag_xinput');
export const nexusDiagLogsGet = (
  opts: { query?: string; warningsOnly?: boolean; showDiagnostics?: boolean; maxEntries?: number } = {},
) =>
  invoke<NexusLogEntry[]>('nexus_diag_logs_get', {
    query: opts.query ?? '',
    warningsOnly: opts.warningsOnly ?? false,
    showDiagnostics: opts.showDiagnostics ?? false,
    maxEntries: opts.maxEntries ?? 200,
  });
export const nexusDiagLogsClear = () =>
  invoke<{ ok: boolean }>('nexus_diag_logs_clear');
export const nexusDiagBackupsList = () =>
  invoke<NexusBackupList>('nexus_diag_backups_list');
export const nexusDiagBackupsCreate = () =>
  invoke<{ ok: boolean; fileName: string; path: string; sizeBytes: number; message: string }>(
    'nexus_diag_backups_create',
  );
export const nexusDiagBackupsRestore = (fileName: string) =>
  invoke<{ ok: boolean; fileName: string; message: string }>('nexus_diag_backups_restore', {
    fileName,
  });
export const nexusDiagResetQueue = (scope: 'appearance' | 'profile' | 'all', profile = '') =>
  invoke<{ ok: boolean; scope: string; message: string }>('nexus_diag_reset_queue', {
    scope,
    profile,
  });
export const nexusDiagExportZip = () =>
  invoke<{ ok: boolean; fileName: string; path: string; message: string }>('nexus_diag_export_zip');
