//! Supervisor e IPC por Named Pipe del motor C# de mandos (`VisorNexusEngine`, basado en DS4Windows Nexus v1.0.2).
//!
//! Usa dos Named Pipes por sesión (`\\.\pipe\<base>-rpc` para JSON-RPC síncrono y `\\.\pipe\<base>-evt`
//! para notificaciones asíncronas) evitando cualquier bloqueo dúplex de Win32 y sin abrir puertos TCP.
//! Un Job Object de Windows (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`) más `--parent-pid` garantizan que
//! nunca quede un proceso huérfano si Visor se cierra inesperadamente.

use crate::state::AppState;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

const MAX_AUTO_RECOVERIES: u32 = 3;
static SIDECAR_GEN: AtomicU64 = AtomicU64::new(1);

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

static PIPE_SEQ: AtomicU64 = AtomicU64::new(1);
static RPC_ID: AtomicU64 = AtomicU64::new(1);
static MANAGER: OnceLock<Mutex<SidecarState>> = OnceLock::new();
static SPAWN_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

fn manager() -> &'static Mutex<SidecarState> {
    MANAGER.get_or_init(|| Mutex::new(SidecarState::default()))
}

/// Serializa arranques concurrentes de `VisorNexusEngine.exe` sin retener `MANAGER`
/// durante `spawn_sidecar` (que espera hasta 12 s a `ready` + conexión de pipe).
/// Orden de locks estricto: siempre `SPAWN_LOCK` -> `MANAGER`, nunca al revés.
fn spawn_lock() -> &'static Mutex<()> {
    SPAWN_LOCK.get_or_init(|| Mutex::new(()))
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusControllerInfo {
    pub slot: i32,
    pub display_name: String,
    pub device_type: String,
    pub mac: String,
    pub connection_type: String,
    pub battery: i32,
    #[serde(default)]
    pub battery_steps: i32,
    #[serde(default)]
    pub battery_band: String,
    pub charging: bool,
    pub battery_full: bool,
    pub is_exclusive: bool,
    #[serde(default)]
    pub is_dual_sense: bool,
    pub active_profile: String,
    #[serde(default)]
    pub linked_profile: String,
    pub output_type: String,
    pub lightbar_hex: String,
    pub latency_ms: f64,
    #[serde(default)]
    pub poll_rate_hz: f64,
    #[serde(default)]
    pub feedback_lanes: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusOutputSlot {
    pub index: i32,
    pub attached: bool,
    pub reserve_status: String,
    pub permanent_type: String,
    pub current_type: String,
    pub input_bound: bool,
    pub input_slot: i32,
    pub input_display_name: String,
    pub xinput_index: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusTriggerSide {
    pub mode: String,
    pub start_percent: i32,
    pub wall_percent: i32,
    pub force_percent: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusTriggerLab {
    pub slot: i32,
    pub enabled: bool,
    pub linked: bool,
    pub left_active: bool,
    pub right_active: bool,
    pub left_game_rumble: bool,
    pub right_game_rumble: bool,
    pub preset_id: String,
    pub left: NexusTriggerSide,
    pub right: NexusTriggerSide,
    #[serde(default)]
    pub is_dual_sense_edge: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusAudioHaptics {
    pub slot: i32,
    pub enabled: bool,
    pub mode: String,
    pub source: String,
    pub auto_game_detection: bool,
    pub process_id: i32,
    pub gain_percent: i32,
    pub left_strength_percent: i32,
    pub right_strength_percent: i32,
    pub balance: i32,
    pub bass_focus: String,
    pub response: String,
    pub stream_to_speaker: bool,
    pub headset_only: bool,
    #[serde(default)]
    pub runtime_message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusQuickSwitchConfig {
    pub swipe_profiles: bool,
    #[serde(default)]
    pub whitelist: Vec<String>,
    pub mute_toggle_enabled: bool,
    pub mute_profile_a: String,
    pub mute_profile_b: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusLightbarRgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Default for NexusLightbarRgb {
    fn default() -> Self {
        Self { r: 255, g: 60, b: 30 }
    }
}

fn default_macro_duration_ms() -> i32 {
    900
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusLightbarMacroStep {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    #[serde(default = "default_macro_duration_ms")]
    pub duration_ms: i32,
}

fn default_true() -> bool {
    true
}
fn default_mode_harmony() -> String {
    "harmony".to_string()
}
fn default_context_home() -> String {
    "home".to_string()
}
fn default_rgb_g() -> u8 {
    168
}
fn default_rgb_b() -> u8 {
    255
}
fn default_speed() -> f64 {
    1.0
}
fn default_brightness() -> i32 {
    100
}
fn default_harmony_spread() -> String {
    "balanced".to_string()
}
fn default_color_source_atmos() -> String {
    "atmos".to_string()
}
fn default_player_led_mode() -> String {
    "profile".to_string()
}
fn default_player_led_brightness() -> String {
    "auto".to_string()
}
fn default_mute_led_mode() -> String {
    "visor".to_string()
}
fn default_home_led_mode() -> String {
    "visor".to_string()
}
fn default_multi_pad_policy() -> String {
    "sync".to_string()
}
fn default_night_start_hour() -> i32 {
    22
}
fn default_night_end_hour() -> i32 {
    8
}
fn default_night_max_brightness() -> i32 {
    25
}
fn default_openrgb_host() -> String {
    "127.0.0.1".to_string()
}
fn default_openrgb_port() -> i32 {
    6742
}
fn default_wled_port() -> i32 {
    21324
}
fn default_macro_steps() -> Vec<NexusLightbarMacroStep> {
    vec![
        NexusLightbarMacroStep { r: 0, g: 180, b: 255, duration_ms: 900 },
        NexusLightbarMacroStep { r: 168, g: 85, b: 247, duration_ms: 900 },
        NexusLightbarMacroStep { r: 250, g: 204, b: 21, duration_ms: 900 },
    ]
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusLightbarNightMode {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub follow_windows_night_light: bool,
    #[serde(default = "default_night_start_hour")]
    pub start_hour: i32,
    #[serde(default = "default_night_end_hour")]
    pub end_hour: i32,
    #[serde(default = "default_night_max_brightness")]
    pub max_brightness: i32,
    #[serde(default = "default_true")]
    pub cap_flashes: bool,
}

impl Default for NexusLightbarNightMode {
    fn default() -> Self {
        Self {
            enabled: false,
            follow_windows_night_light: false,
            start_hour: 22,
            end_hour: 8,
            max_brightness: 25,
            cap_flashes: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusLightbarSyncOut {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub open_rgb_enabled: bool,
    #[serde(default = "default_openrgb_host")]
    pub open_rgb_host: String,
    #[serde(default = "default_openrgb_port")]
    pub open_rgb_port: i32,
    #[serde(default)]
    pub wled_enabled: bool,
    #[serde(default)]
    pub wled_host: String,
    #[serde(default = "default_wled_port")]
    pub wled_udp_port: i32,
    #[serde(default)]
    pub dynamic_lighting_enabled: bool,
}

impl Default for NexusLightbarSyncOut {
    fn default() -> Self {
        Self {
            enabled: false,
            open_rgb_enabled: false,
            open_rgb_host: default_openrgb_host(),
            open_rgb_port: 6742,
            wled_enabled: false,
            wled_host: String::new(),
            wled_udp_port: 21324,
            dynamic_lighting_enabled: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusLightbarFlashFilter {
    #[serde(default = "default_true")]
    pub captures: bool,
    #[serde(default = "default_true")]
    pub achievements: bool,
    #[serde(default = "default_true")]
    pub battery: bool,
    #[serde(default = "default_true")]
    pub system: bool,
    #[serde(default = "default_true")]
    pub recording: bool,
    #[serde(default = "default_true")]
    pub allow_over_passthru: bool,
}

impl Default for NexusLightbarFlashFilter {
    fn default() -> Self {
        Self {
            captures: true,
            achievements: true,
            battery: true,
            system: true,
            recording: true,
            allow_over_passthru: true,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusLightbarGameOverride {
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub r: Option<u8>,
    #[serde(default)]
    pub g: Option<u8>,
    #[serde(default)]
    pub b: Option<u8>,
    #[serde(default)]
    pub allow_flashes: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusLightbarRuntimeState {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visor_window_open: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quick_menu_open: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recording_active: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dnd_active: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_game_id: Option<String>,
    #[serde(default)]
    pub clear_active_game: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game_override: Option<NexusLightbarGameOverride>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusLightbarSlotCapabilities {
    #[serde(default)]
    pub rgb: bool,
    #[serde(default)]
    pub player_leds: bool,
    #[serde(default)]
    pub player_led_brightness: bool,
    #[serde(default)]
    pub mute_led: bool,
    #[serde(default)]
    pub home_led: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusLightbarSlotStatus {
    pub slot: i32,
    #[serde(default)]
    pub device_type: String,
    #[serde(default)]
    pub transport: String,
    #[serde(default)]
    pub battery: i32,
    #[serde(default)]
    pub charging: bool,
    #[serde(default)]
    pub owner: String,
    #[serde(default)]
    pub current_hex: String,
    #[serde(default)]
    pub capabilities: NexusLightbarSlotCapabilities,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusLightbarStatus {
    #[serde(default)]
    pub dnd_active: bool,
    #[serde(default)]
    pub night_mode_active: bool,
    #[serde(default)]
    pub active_game_id: Option<String>,
    #[serde(default)]
    pub slots: Vec<NexusLightbarSlotStatus>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusLightbarConfig {
    #[serde(default = "default_mode_harmony")]
    pub mode: String,
    #[serde(default = "default_context_home")]
    pub context: String,
    #[serde(default)]
    pub r: u8,
    #[serde(default = "default_rgb_g")]
    pub g: u8,
    #[serde(default = "default_rgb_b")]
    pub b: u8,
    #[serde(default = "default_speed")]
    pub speed: f64,
    #[serde(default = "default_brightness")]
    pub brightness: i32,
    #[serde(default = "default_harmony_spread")]
    pub harmony_spread: String,
    #[serde(default = "default_color_source_atmos")]
    pub reactive_color_source: String,
    #[serde(default = "default_color_source_atmos")]
    pub audio_color_source: String,
    #[serde(default)]
    pub input_accent_rgb: NexusLightbarRgb,
    #[serde(default = "default_true")]
    pub macro_smooth: bool,
    #[serde(default = "default_macro_steps")]
    pub macro_steps: Vec<NexusLightbarMacroStep>,
    #[serde(default)]
    pub white_warmth: i32,
    #[serde(default = "default_player_led_mode")]
    pub player_led_mode: String,
    #[serde(default = "default_player_led_brightness")]
    pub player_led_brightness: String,
    #[serde(default = "default_mute_led_mode")]
    pub mute_led_mode: String,
    #[serde(default = "default_home_led_mode")]
    pub home_led_mode: String,
    #[serde(default = "default_multi_pad_policy")]
    pub multi_pad_policy: String,
    #[serde(default)]
    pub photosensitive_safe: bool,
    #[serde(default = "default_true")]
    pub visor_window_open: bool,
    #[serde(default)]
    pub night_mode: NexusLightbarNightMode,
    #[serde(default)]
    pub flashes: NexusLightbarFlashFilter,
    #[serde(default)]
    pub sync_out: NexusLightbarSyncOut,
}

impl Default for NexusLightbarConfig {
    fn default() -> Self {
        Self {
            mode: default_mode_harmony(),
            context: default_context_home(),
            r: 0,
            g: default_rgb_g(),
            b: default_rgb_b(),
            speed: default_speed(),
            brightness: default_brightness(),
            harmony_spread: default_harmony_spread(),
            reactive_color_source: default_color_source_atmos(),
            audio_color_source: default_color_source_atmos(),
            input_accent_rgb: NexusLightbarRgb::default(),
            macro_smooth: true,
            macro_steps: default_macro_steps(),
            white_warmth: 0,
            player_led_mode: default_player_led_mode(),
            player_led_brightness: default_player_led_brightness(),
            mute_led_mode: default_mute_led_mode(),
            home_led_mode: default_home_led_mode(),
            multi_pad_policy: default_multi_pad_policy(),
            photosensitive_safe: false,
            visor_window_open: true,
            night_mode: NexusLightbarNightMode::default(),
            flashes: NexusLightbarFlashFilter::default(),
            sync_out: NexusLightbarSyncOut::default(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusDeviceFamilyOptions {
    pub dual_sense_enabled: bool,
    pub ds4_enabled: bool,
    pub switch_pro_enabled: bool,
    pub joy_con_enabled: bool,
    pub ds3_enabled: bool,
    pub sunshine_bridge_enabled: bool,
    pub disconnect_bt_at_stop: bool,
    pub quick_charge: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusProfileSummary {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusDriverSetupStatus {
    pub viiper_installed: bool,
    pub viiper_verified: bool,
    pub viiper_version: String,
    pub viiper_running: bool,
    pub viiper_path: String,
    pub viiper_message: String,
    pub usbip_installed: bool,
    pub usbip_version: String,
    pub usbip_ready: bool,
    pub usbip_reboot_required: bool,
    pub usbip_message: String,
    pub citrix_conflict: bool,
    pub citrix_message: String,
    pub hid_hide_installed: bool,
    pub hid_hide_active: bool,
    pub hid_hide_whitelist_ready: bool,
    pub hide_physical_enabled: bool,
    pub reclaim_steam_input: bool,
    pub steam_running: bool,
    pub faker_input_installed: bool,
    pub faker_input_version: String,
    pub checkpoint_pending: bool,
    pub restart_required: bool,
    pub checkpoint_component: String,
    pub checkpoint_stage: String,
    pub is_admin: bool,
    pub setup_running: bool,
    pub ready: bool,
    pub display_text: String,
    pub setup_log_path: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusSetupActionResult {
    pub ok: bool,
    pub ready: bool,
    pub restart_required: bool,
    pub message: String,
    pub status: Option<NexusDriverSetupStatus>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusSteamReclaimResult {
    pub ok: bool,
    pub reclaimed_count: i32,
    pub requires_admin: bool,
    pub steam_running: bool,
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusSetupLog {
    pub path: String,
    pub exists: bool,
    pub content: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusNativeStatus {
    pub active: bool,
    pub mode: String,
    pub game_id: String,
    pub game_name: String,
    pub bt_policy: String,
    pub released_slots: Vec<i32>,
    pub hid_hide_installed: bool,
    pub hid_hide_active: bool,
    pub hid_hide_was_active: bool,
    pub dual_sense_connected: bool,
    pub dual_sense_model: String,
    pub connection_type: String,
    pub recovered_pending: bool,
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusGamePadInfo {
    pub game_id: String,
    pub mode: String,
    pub effective_mode: String,
    pub default_mode: String,
    pub bt_policy: String,
    pub haptics: Option<bool>,
    pub effective_haptics: bool,
    pub haptics_gain: Option<u8>,
    pub effective_haptics_gain: u8,
    pub triggers: Option<bool>,
    pub effective_triggers: bool,
    pub gyro_dsu: Option<bool>,
    pub effective_gyro_dsu: bool,
    pub audio_device_id: Option<String>,
    pub audio_device_name: Option<String>,
    pub bridge_enabled: bool,
    pub dual_sense_connected: bool,
    pub dual_sense_model: String,
    pub connection_type: String,
    pub hid_hide_installed: bool,
    pub hid_hide_active: bool,
    pub sidecar_running: bool,
    pub session_active: bool,
    pub session_mode: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickMenuPadSummary {
    pub active: bool,
    pub mode: String,
    pub bt_policy: String,
    pub bridge_enabled: bool,
    pub sidecar_running: bool,
    pub dual_sense_connected: bool,
    pub dual_sense_model: String,
    pub connection_type: String,
    pub ipc_latency_ms: Option<f64>,
    pub recovery_count: u32,
    pub max_recoveries: u32,
    pub recovery_state: String,
    pub engine_version: String,
    pub controllers: Vec<NexusControllerInfo>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusLifecycleEvent {
    pub state: String,
    pub attempt: u32,
    pub max_attempts: u32,
    pub pid: u32,
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusSelfTestStep {
    pub id: String,
    pub label: String,
    pub status: String,
    pub duration_ms: f64,
    pub detail: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusSelfTestReport {
    pub ok: bool,
    pub passed: u32,
    pub total: u32,
    pub total_ms: u64,
    pub latency_ms: Option<f64>,
    pub pid: u32,
    pub steps: Vec<NexusSelfTestStep>,
}

#[derive(Debug, Clone, Default)]
struct ActivePadSession {
    active: bool,
    game_id: String,
    game_name: String,
    mode: String,
    bt_policy: String,
}

static ACTIVE_PAD_SESSION: OnceLock<Mutex<ActivePadSession>> = OnceLock::new();

fn active_session() -> &'static Mutex<ActivePadSession> {
    ACTIVE_PAD_SESSION.get_or_init(|| Mutex::new(ActivePadSession::default()))
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusStatus {
    pub available: bool,
    pub sidecar_running: bool,
    pub engine_running: bool,
    pub engine_version: String,
    pub binary_path: String,
    pub data_dir: String,
    pub pid: u32,
    pub uptime_ms: u64,
    pub viiper_ready: bool,
    pub viiper_status: String,
    pub controller_count: usize,
    pub last_error: Option<String>,
    pub ipc_latency_ms: Option<f64>,
    pub event_pipe_connected: bool,
    pub recovery_count: u32,
    pub max_recoveries: u32,
    pub recovery_state: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EngineStatusWire {
    engine_version: String,
    pid: u32,
    uptime_ms: u64,
    running: bool,
    data_dir: String,
    viiper_ready: bool,
    viiper_status: String,
    controller_count: usize,
    last_error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RpcEnvelope {
    result: Option<Value>,
    error: Option<RpcErrorWire>,
}

#[derive(Debug, Deserialize)]
struct RpcErrorWire {
    code: i32,
    message: String,
}

#[derive(Debug, Deserialize)]
struct EventWire {
    event: String,
    #[serde(default)]
    data: Value,
}

#[cfg(windows)]
struct JobGuard(windows::Win32::Foundation::HANDLE);

#[cfg(windows)]
unsafe impl Send for JobGuard {}

#[cfg(windows)]
impl Drop for JobGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

struct RpcChannel {
    reader: BufReader<File>,
    writer: BufWriter<File>,
}

impl RpcChannel {
    fn connect(pipe_path: &str, timeout: Duration) -> Result<Self, String> {
        let deadline = Instant::now() + timeout;
        loop {
            match OpenOptions::new().read(true).write(true).open(pipe_path) {
                Ok(file) => {
                    let write_clone = file
                        .try_clone()
                        .map_err(|e| format!("No se pudo clonar el handle del pipe RPC: {e}"))?;
                    return Ok(Self {
                        reader: BufReader::new(file),
                        writer: BufWriter::new(write_clone),
                    });
                }
                Err(e) if Instant::now() < deadline => {
                    let _ = e;
                    std::thread::sleep(Duration::from_millis(40));
                }
                Err(e) => {
                    return Err(format!("No se pudo conectar al pipe RPC ({pipe_path}): {e}"));
                }
            }
        }
    }

    fn call(&mut self, method: &str, params: Option<Value>) -> Result<Value, String> {
        let id = RPC_ID.fetch_add(1, Ordering::Relaxed);
        let req = match params {
            Some(p) => json!({ "id": id, "method": method, "params": p }),
            None => json!({ "id": id, "method": method }),
        };
        let mut line = serde_json::to_string(&req).map_err(|e| e.to_string())?;
        line.push('\n');

        self.writer
            .write_all(line.as_bytes())
            .and_then(|_| self.writer.flush())
            .map_err(|e| format!("Error escribiendo en el sidecar Nexus ({method}): {e}"))?;

        let mut resp_line = String::new();
        let n = self
            .reader
            .read_line(&mut resp_line)
            .map_err(|e| format!("Error leyendo respuesta del sidecar Nexus ({method}): {e}"))?;
        if n == 0 {
            return Err("El sidecar Nexus cerró la conexión inesperadamente.".into());
        }

        let env: RpcEnvelope = serde_json::from_str(resp_line.trim())
            .map_err(|e| format!("Respuesta JSON inválida del sidecar Nexus: {e}"))?;
        if let Some(err) = env.error {
            return Err(format!("Error Nexus [{}]: {}", err.code, err.message));
        }
        Ok(env.result.unwrap_or(Value::Null))
    }
}

struct RunningSidecar {
    gen: u64,
    child: Child,
    binary_path: PathBuf,
    data_dir: PathBuf,
    rpc: Arc<Mutex<RpcChannel>>,
    evt_connected: Arc<AtomicBool>,
    probe_tx: Arc<Mutex<Option<std::sync::mpsc::Sender<String>>>>,
    expected_shutdown: Arc<AtomicBool>,
    #[cfg(windows)]
    _job: Option<JobGuard>,
}

struct SidecarState {
    running: Option<RunningSidecar>,
    cached_controllers: Vec<NexusControllerInfo>,
    last_error: Option<String>,
    last_latency_ms: Option<f64>,
    recovery_count: u32,
    recovery_state: String,
    recovering_now: bool,
    want_engine_running: bool,
}

impl Default for SidecarState {
    fn default() -> Self {
        Self {
            running: None,
            cached_controllers: Vec::new(),
            last_error: None,
            last_latency_ms: None,
            recovery_count: 0,
            recovery_state: "stopped".into(),
            recovering_now: false,
            want_engine_running: false,
        }
    }
}

impl SidecarState {
    fn is_alive(&mut self) -> bool {
        let Some(sc) = self.running.as_mut() else {
            return false;
        };
        match sc.child.try_wait() {
            Ok(None) => true,
            Ok(Some(_)) | Err(_) => {
                self.running = None;
                self.cached_controllers.clear();
                false
            }
        }
    }
}

/// Busca `VisorNexusEngine.exe` en las ubicaciones esperadas (bundle release y compilación local).
pub fn find_sidecar_binary(resource_dir: Option<&Path>) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("nexus").join("VisorNexusEngine.exe"));
            candidates.push(dir.join("VisorNexusEngine.exe"));
        }
    }
    if let Some(res) = resource_dir {
        candidates.push(res.join("nexus").join("VisorNexusEngine.exe"));
    }

    // Rutas de desarrollo desde la raíz del repo o desde `src-tauri/`.
    if let Ok(cwd) = std::env::current_dir() {
        for base in [cwd.as_path(), cwd.parent().unwrap_or(cwd.as_path())] {
            candidates.push(base.join("sidecar/visor-nexus/dist/win-x64/VisorNexusEngine.exe"));
            candidates.push(
                base.join("sidecar/visor-nexus/VisorNexusEngine/bin/Release/net10.0-windows10.0.19041.0/win-x64/publish/VisorNexusEngine.exe"),
            );
            candidates.push(
                base.join("sidecar/visor-nexus/VisorNexusEngine/bin/Debug/net10.0-windows10.0.19041.0/win-x64/VisorNexusEngine.exe"),
            );
        }
    }

    candidates.into_iter().find(|p| p.is_file())
}

#[cfg(windows)]
fn attach_kill_on_close_job(child: &Child) -> Option<JobGuard> {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    unsafe {
        let job = CreateJobObjectW(None, None).ok()?;
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let ok = SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const _,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        );
        if ok.is_err() {
            let _ = windows::Win32::Foundation::CloseHandle(job);
            return None;
        }
        let proc_handle = HANDLE(child.as_raw_handle());
        let _ = AssignProcessToJobObject(job, proc_handle);
        Some(JobGuard(job))
    }
}

fn spawn_sidecar(
    binary: PathBuf,
    data_dir: PathBuf,
    app: Option<AppHandle>,
) -> Result<RunningSidecar, String> {
    let _ = std::fs::create_dir_all(&data_dir);
    let seq = PIPE_SEQ.fetch_add(1, Ordering::Relaxed);
    let my_pid = std::process::id();
    let pipe_base = format!("visor-nexus-{my_pid}-{seq}");

    let mut cmd = Command::new(&binary);
    cmd.args([
        "--pipe",
        &pipe_base,
        "--data-dir",
        &data_dir.to_string_lossy(),
        "--parent-pid",
        &my_pid.to_string(),
    ]);
    if let Ok(exe) = std::env::current_exe() {
        cmd.args(["--resume-exe", &exe.to_string_lossy()]);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("No se pudo lanzar VisorNexusEngine ({}): {e}", binary.display()))?;

    #[cfg(windows)]
    let job = attach_kill_on_close_job(&child);

    // Esperar la línea JSON `{"ready":true,...}` en stdout antes de conectar los Named Pipes.
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "No se pudo leer stdout del sidecar Nexus.".to_string())?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("nexus-ready".into())
        .spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut line = String::new();
            let res = reader.read_line(&mut line).map(|_| line);
            let _ = tx.send(res);
        })
        .map_err(|e| format!("No se pudo iniciar lector de arranque del sidecar: {e}"))?;

    match rx.recv_timeout(Duration::from_secs(12)) {
        Ok(Ok(line)) if line.contains("\"ready\":true") => {}
        Ok(Ok(line)) => {
            let _ = child.kill();
            return Err(format!("Arranque inesperado del sidecar Nexus: {}", line.trim()));
        }
        Ok(Err(e)) => {
            let _ = child.kill();
            return Err(format!("Error leyendo arranque del sidecar Nexus: {e}"));
        }
        Err(_) => {
            let _ = child.kill();
            return Err("Tiempo de espera agotado al arrancar VisorNexusEngine.".into());
        }
    }

    let rpc_pipe = format!(r"\\.\pipe\{pipe_base}-rpc");
    let evt_pipe = format!(r"\\.\pipe\{pipe_base}-evt");

    let rpc = RpcChannel::connect(&rpc_pipe, Duration::from_secs(5))?;
    let rpc = Arc::new(Mutex::new(rpc));

    let gen = SIDECAR_GEN.fetch_add(1, Ordering::Relaxed);
    let evt_connected = Arc::new(AtomicBool::new(false));
    let probe_tx: Arc<Mutex<Option<std::sync::mpsc::Sender<String>>>> = Arc::new(Mutex::new(None));
    let expected_shutdown = Arc::new(AtomicBool::new(false));

    let evt_connected_t = Arc::clone(&evt_connected);
    let probe_tx_t = Arc::clone(&probe_tx);
    let expected_shutdown_t = Arc::clone(&expected_shutdown);
    let data_dir_t = data_dir.clone();

    // Hilo lector del pipe de eventos push (C# -> Rust -> Svelte) + detector de caída inesperada.
    std::thread::Builder::new()
        .name("nexus-events".into())
        .spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(5);
            let file = loop {
                match OpenOptions::new().read(true).open(&evt_pipe) {
                    Ok(f) => break Some(f),
                    Err(_) if Instant::now() < deadline => {
                        std::thread::sleep(Duration::from_millis(40));
                    }
                    Err(_) => break None,
                }
            };
            let Some(file) = file else { return };
            evt_connected_t.store(true, Ordering::Release);
            let mut reader = BufReader::new(file);
            let mut line = String::new();
            let mut battery_warned = false;
            loop {
                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        let trimmed = line.trim();
                        if trimmed.is_empty() {
                            continue;
                        }
                        if let Ok(evt) = serde_json::from_str::<EventWire>(trimmed) {
                            if evt.event == "ipc-probe" {
                                if let Some(tok) = evt.data.get("token").and_then(Value::as_str) {
                                    if let Ok(guard) = probe_tx_t.lock() {
                                        if let Some(ref tx) = *guard {
                                            let _ = tx.send(tok.to_string());
                                        }
                                    }
                                }
                                continue;
                            }
                            if evt.event == "controllers" {
                                if let Ok(list) = serde_json::from_value::<Vec<NexusControllerInfo>>(
                                    evt.data.clone(),
                                ) {
                                    let is_mouse = list.first().is_some_and(|c| is_mouse_profile_name(&c.active_profile));
                                    MOUSE_PROFILE_ACTIVE.store(is_mouse, Ordering::SeqCst);
                                    if let Some(first) = list.first() {
                                        if let Some(ref handle) = app {
                                            // Aviso puntual de batería baja (<= 15%, sin cargar), una vez por ciclo.
                                            if !first.charging && first.battery > 0 && first.battery <= 15 {
                                                if !battery_warned {
                                                    battery_warned = true;
                                                    crate::pad::haptic_battery_low(handle);
                                                    crate::pad_speaker::play_if_enabled(handle, "battery_low");
                                                }
                                            } else if first.charging || first.battery > 20 {
                                                battery_warned = false;
                                            }
                                        }
                                    } else {
                                        battery_warned = false;
                                    }
                                    if let Ok(mut st) = manager().lock() {
                                        st.cached_controllers = list;
                                    }
                                }
                            }
                            if evt.event == "profile-switched" {
                                // El sidecar ya envía un pulso háptico al cambiar de perfil manualmente;
                                // aquí solo reproducimos el aviso opcional por altavoz del mando.
                                if let Some(ref handle) = app {
                                    let prof = evt.data.get("profile").and_then(Value::as_str).unwrap_or("");
                                    let cue = if is_mouse_profile_name(prof) { "profile_b" } else { "profile_a" };
                                    crate::pad_speaker::play_if_enabled(handle, cue);
                                }
                            }
                            if evt.event == "visor-toggle-window" {
                                if let Some(ref handle) = app {
                                    let h = handle.clone();
                                    let _ = handle.run_on_main_thread(move || {
                                        crate::tray::toggle_main_for_mute(&h);
                                    });
                                }
                            }
                            if let Some(ref handle) = app {
                                let tauri_evt = format!("nexus-{}", evt.event);
                                let _ = handle.emit(&tauri_evt, &evt.data);
                            }
                        }
                    }
                }
            }
            evt_connected_t.store(false, Ordering::Release);
            MOUSE_PROFILE_ACTIVE.store(false, Ordering::SeqCst);

            // Si no fue un cierre intencionado y este sidecar seguía siendo el activo,
            // lanzamos autorecuperación silenciosa (hasta 3 intentos con pausa progresiva).
            if !expected_shutdown_t.load(Ordering::Acquire) {
                if let Some(handle) = app {
                    schedule_auto_recovery(handle, data_dir_t, gen);
                }
            }
        })
        .ok();

    Ok(RunningSidecar {
        gen,
        child,
        binary_path: binary,
        data_dir,
        rpc,
        evt_connected,
        probe_tx,
        expected_shutdown,
        #[cfg(windows)]
        _job: job,
    })
}

fn schedule_auto_recovery(app: AppHandle, data_dir: PathBuf, crashed_gen: u64) {
    let should_start = {
        let Ok(mut guard) = manager().lock() else { return };
        let is_same = guard
            .running
            .as_ref()
            .map(|sc| sc.gen == crashed_gen)
            .unwrap_or(false);
        if !is_same || guard.recovering_now {
            return;
        }
        guard.running = None;
        guard.cached_controllers.clear();
        guard.recovering_now = true;
        guard.recovery_state = "recovering".into();
        guard.last_error = Some("El sidecar VisorNexusEngine se cerró inesperadamente.".into());
        true
    };
    if !should_start {
        return;
    }

    let _ = std::thread::Builder::new()
        .name("nexus-recover".into())
        .spawn(move || {
            let backoffs_ms = [350u64, 900, 1800];
            for (idx, delay) in backoffs_ms.iter().enumerate() {
                let attempt = (idx as u32) + 1;
                let _ = app.emit(
                    "nexus-lifecycle",
                    &NexusLifecycleEvent {
                        state: "recovering".into(),
                        attempt,
                        max_attempts: MAX_AUTO_RECOVERIES,
                        pid: 0,
                        message: format!(
                            "Reconectando motor de mandos (intento {attempt} de {MAX_AUTO_RECOVERIES})…"
                        ),
                    },
                );
                std::thread::sleep(Duration::from_millis(*delay));

                let want_engine = manager().lock().map(|g| g.want_engine_running).unwrap_or(false);
                match ensure_running(Some(&app), &data_dir) {
                    Ok((rpc, bp, _)) => {
                        let t0 = Instant::now();
                        let val = {
                            let mut ch = rpc.lock().unwrap();
                            if want_engine {
                                ch.call("engine.start", None)
                            } else {
                                ch.call("engine.status", None)
                            }
                        };
                        let rtt = t0.elapsed().as_secs_f64() * 1000.0;
                        if let Ok(v) = val {
                            // Si quedó un checkpoint nativo sin partida activa, restaurar HidHide.
                            let has_game = active_session().lock().map(|s| s.active).unwrap_or(false);
                            if !has_game && data_dir.join("nexus-native-restore.json").is_file() {
                                if let Ok(mut ch) = rpc.lock() {
                                    let _ = ch.call("native.recover", None);
                                }
                            }
                            let (rec_count, status_opt) = {
                                let mut guard = manager().lock().unwrap();
                                guard.recovering_now = false;
                                guard.recovery_count = (guard.recovery_count + 1).min(MAX_AUTO_RECOVERIES);
                                guard.recovery_state = "recovered".into();
                                guard.last_latency_ms = Some((rtt * 10.0).round() / 10.0);
                                guard.last_error = None;
                                let st = parse_status_with_state(v, &bp, true, &guard).ok();
                                (guard.recovery_count, st)
                            };
                            let pid = status_opt.as_ref().map(|s| s.pid).unwrap_or(0);
                            if let Some(ref st) = status_opt {
                                let _ = app.emit("nexus-status", st);
                            }
                            let _ = app.emit(
                                "nexus-lifecycle",
                                &NexusLifecycleEvent {
                                    state: "recovered".into(),
                                    attempt: rec_count,
                                    max_attempts: MAX_AUTO_RECOVERIES,
                                    pid,
                                    message: format!(
                                        "Motor de mandos recuperado automáticamente (intento {rec_count} de {MAX_AUTO_RECOVERIES})"
                                    ),
                                },
                            );
                            return;
                        }
                    }
                    Err(e) => {
                        if let Ok(mut guard) = manager().lock() {
                            guard.last_error = Some(e);
                        }
                    }
                }
            }

            if let Ok(mut guard) = manager().lock() {
                guard.recovering_now = false;
                guard.recovery_count = MAX_AUTO_RECOVERIES;
                guard.recovery_state = "failed".into();
            }
            let _ = app.emit(
                "nexus-lifecycle",
                &NexusLifecycleEvent {
                    state: "failed".into(),
                    attempt: MAX_AUTO_RECOVERIES,
                    max_attempts: MAX_AUTO_RECOVERIES,
                    pid: 0,
                    message: format!(
                        "El motor de mandos dejó de responder tras {MAX_AUTO_RECOVERIES} intentos"
                    ),
                },
            );
        });
}

fn ensure_running(
    app: Option<&AppHandle>,
    data_dir: &Path,
) -> Result<(Arc<Mutex<RpcChannel>>, PathBuf, PathBuf), String> {
    // Ruta rápida: ya está vivo, sin tocar SPAWN_LOCK.
    {
        let mut guard = manager().lock().unwrap();
        if guard.is_alive() {
            let sc = guard.running.as_ref().unwrap();
            return Ok((
                Arc::clone(&sc.rpc),
                sc.binary_path.clone(),
                sc.data_dir.clone(),
            ));
        }
    }

    // Serializamos solo el arranque del proceso; MANAGER queda libre mientras el sidecar sube.
    let _spawn_guard = spawn_lock().lock().unwrap();
    {
        let mut guard = manager().lock().unwrap();
        if guard.is_alive() {
            let sc = guard.running.as_ref().unwrap();
            return Ok((
                Arc::clone(&sc.rpc),
                sc.binary_path.clone(),
                sc.data_dir.clone(),
            ));
        }
    }

    let res_dir = app.and_then(|a| a.path().resource_dir().ok());
    let binary = find_sidecar_binary(res_dir.as_deref()).ok_or_else(|| {
        "VisorNexusEngine.exe no encontrado. Compila el sidecar con scripts/build-nexus-sidecar.ps1.".to_string()
    })?;

    match spawn_sidecar(binary.clone(), data_dir.to_path_buf(), app.cloned()) {
        Ok(sc) => {
            let rpc = Arc::clone(&sc.rpc);
            let bp = sc.binary_path.clone();
            let dd = sc.data_dir.clone();
            {
                let mut guard = manager().lock().unwrap();
                guard.running = Some(sc);
                guard.last_error = None;
                if guard.recovery_state == "stopped" || guard.recovery_state == "failed" {
                    guard.recovery_state = "ok".into();
                }
            }
            if let Some(a) = app {
                let open = current_main_open(a);
                VISOR_WINDOW_OPEN.store(open, Ordering::SeqCst);
                let _ = a.emit("nexus-visor-window-open", open);
                spawn_visor_window_state_rpc(Arc::clone(&rpc), open);
            }
            spawn_lightbar_config_sync_rpc(Arc::clone(&rpc), dd.clone());
            Ok((rpc, bp, dd))
        }
        Err(e) => {
            if let Ok(mut guard) = manager().lock() {
                guard.last_error = Some(e.clone());
            }
            Err(e)
        }
    }
}

fn rpc_call(
    app: Option<&AppHandle>,
    data_dir: &Path,
    method: &str,
    params: Option<Value>,
) -> Result<Value, String> {
    let (rpc, _, _) = ensure_running(app, data_dir)?;
    let t0 = Instant::now();
    let first = {
        let mut ch = rpc.lock().unwrap();
        ch.call(method, params.clone())
    };
    match first {
        Ok(val) => {
            let rtt = (t0.elapsed().as_secs_f64() * 1000.0 * 10.0).round() / 10.0;
            if let Ok(mut guard) = manager().lock() {
                guard.last_latency_ms = Some(rtt);
            }
            Ok(val)
        }
        Err(err) => {
            // Si el proceso murió a mitad de la llamada, reintentar una vez con sidecar limpio.
            let died = manager().lock().map(|mut g| !g.is_alive()).unwrap_or(false);
            if !died {
                return Err(err);
            }
            let (rpc2, _, _) = ensure_running(app, data_dir)?;
            let t1 = Instant::now();
            let res = rpc2.lock().unwrap().call(method, params);
            if res.is_ok() {
                let rtt = (t1.elapsed().as_secs_f64() * 1000.0 * 10.0).round() / 10.0;
                if let Ok(mut guard) = manager().lock() {
                    guard.last_latency_ms = Some(rtt);
                }
            }
            res
        }
    }
}

fn nexus_data_dir(state: &AppState) -> PathBuf {
    state.config_dir.join("nexus")
}

fn parse_status_with_state(
    val: Value,
    binary: &Path,
    sidecar_running: bool,
    st: &SidecarState,
) -> Result<NexusStatus, String> {
    let wire: EngineStatusWire = serde_json::from_value(val)
        .map_err(|e| format!("Error decodificando estado de Nexus: {e}"))?;
    let evt_ok = st
        .running
        .as_ref()
        .map(|sc| sc.evt_connected.load(Ordering::Acquire))
        .unwrap_or(false);
    Ok(NexusStatus {
        available: true,
        sidecar_running,
        engine_running: wire.running,
        engine_version: wire.engine_version,
        binary_path: binary.to_string_lossy().to_string(),
        data_dir: wire.data_dir,
        pid: wire.pid,
        uptime_ms: wire.uptime_ms,
        viiper_ready: wire.viiper_ready,
        viiper_status: wire.viiper_status,
        controller_count: wire.controller_count,
        last_error: wire.last_error,
        ipc_latency_ms: st.last_latency_ms,
        event_pipe_connected: evt_ok,
        recovery_count: st.recovery_count,
        max_recoveries: MAX_AUTO_RECOVERIES,
        recovery_state: if sidecar_running && st.recovery_state == "stopped" {
            "ok".into()
        } else {
            st.recovery_state.clone()
        },
    })
}

fn parse_status(val: Value, binary: &Path, sidecar_running: bool) -> Result<NexusStatus, String> {
    let guard = manager().lock().unwrap();
    parse_status_with_state(val, binary, sidecar_running, &guard)
}

/// Cierra ordenadamente el sidecar al salir de la aplicación.
pub fn shutdown() {
    let Ok(mut guard) = manager().lock() else { return };
    guard.want_engine_running = false;
    guard.recovery_state = "stopped".into();
    let Some(mut sc) = guard.running.take() else { return };
    sc.expected_shutdown.store(true, Ordering::Release);
    drop(guard);
    stop_sidecar_process(&mut sc);
}

fn stop_sidecar_process(sc: &mut RunningSidecar) -> bool {
    sc.expected_shutdown.store(true, Ordering::Release);
    if let Ok(mut ch) = sc.rpc.lock() {
        let _ = ch.call("engine.shutdown", None);
    }
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        if let Ok(Some(status)) = sc.child.try_wait() {
            return status.success();
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    let _ = sc.child.kill();
    let _ = sc.child.wait();
    false
}

fn nexus_status_blocking(app: &AppHandle, data_dir: &Path) -> NexusStatus {
    let res_dir = app.path().resource_dir().ok();
    let binary = find_sidecar_binary(res_dir.as_deref());

    let mut guard = manager().lock().unwrap();
    let alive = guard.is_alive();
    if alive {
        let sc = guard.running.as_ref().unwrap();
        let rpc = Arc::clone(&sc.rpc);
        let bp = sc.binary_path.clone();
        drop(guard);
        let t0 = Instant::now();
        if let Ok(val) = rpc.lock().unwrap().call("engine.status", None) {
            let rtt = (t0.elapsed().as_secs_f64() * 1000.0 * 10.0).round() / 10.0;
            if let Ok(mut g) = manager().lock() {
                g.last_latency_ms = Some(rtt);
                if let Ok(st) = parse_status_with_state(val, &bp, true, &g) {
                    return st;
                }
            }
        }
        let (rec_count, rec_state) = manager()
            .lock()
            .map(|g| (g.recovery_count, g.recovery_state.clone()))
            .unwrap_or((0, "failed".into()));
        return NexusStatus {
            available: true,
            sidecar_running: false,
            binary_path: bp.to_string_lossy().to_string(),
            data_dir: data_dir.to_string_lossy().to_string(),
            last_error: Some("Sin respuesta del sidecar Nexus.".into()),
            recovery_count: rec_count,
            max_recoveries: MAX_AUTO_RECOVERIES,
            recovery_state: rec_state,
            ..Default::default()
        };
    }

    NexusStatus {
        available: binary.is_some(),
        sidecar_running: false,
        engine_running: false,
        engine_version: "1.0.2".into(),
        binary_path: binary
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default(),
        data_dir: data_dir.to_string_lossy().to_string(),
        last_error: guard.last_error.clone(),
        ipc_latency_ms: guard.last_latency_ms,
        event_pipe_connected: false,
        recovery_count: guard.recovery_count,
        max_recoveries: MAX_AUTO_RECOVERIES,
        recovery_state: guard.recovery_state.clone(),
        ..Default::default()
    }
}

#[tauri::command]
pub async fn nexus_status(app: AppHandle, state: State<'_, AppState>) -> Result<NexusStatus, String> {
    let data_dir = nexus_data_dir(&state);
    Ok(
        tauri::async_runtime::spawn_blocking(move || nexus_status_blocking(&app, &data_dir))
            .await
            .unwrap_or_default(),
    )
}

#[tauri::command]
pub async fn nexus_start(app: AppHandle, state: State<'_, AppState>) -> Result<NexusStatus, String> {
    let data_dir = nexus_data_dir(&state);
    tauri::async_runtime::spawn_blocking(move || {
        let (rpc, bp, _) = ensure_running(Some(&app), &data_dir)?;
        let t0 = Instant::now();
        let val = rpc.lock().unwrap().call("engine.start", None)?;
        let rtt = (t0.elapsed().as_secs_f64() * 1000.0 * 10.0).round() / 10.0;
        let mut guard = manager().lock().unwrap();
        guard.want_engine_running = true;
        guard.recovery_count = 0;
        guard.recovery_state = "ok".into();
        guard.last_latency_ms = Some(rtt);
        guard.last_error = None;
        parse_status_with_state(val, &bp, true, &guard)
    })
    .await
    .map_err(|e| format!("Error interno al arrancar Nexus: {e}"))?
}

#[tauri::command]
pub async fn nexus_stop(
    app: AppHandle,
    state: State<'_, AppState>,
    immediate_unplug: Option<bool>,
) -> Result<NexusStatus, String> {
    let data_dir = nexus_data_dir(&state);
    tauri::async_runtime::spawn_blocking(move || {
        // Orden estricto SPAWN_LOCK -> MANAGER: serializa con un arranque en curso de `ensure_running`.
        let _spawn_guard = spawn_lock().lock().unwrap();
        let mut guard = manager().lock().unwrap();
        guard.want_engine_running = false;
        if guard.running.is_none() {
            drop(guard);
            drop(_spawn_guard);
            return Ok(nexus_status_blocking(&app, &data_dir));
        }
        let sc = guard.running.as_ref().unwrap();
        let rpc = Arc::clone(&sc.rpc);
        let bp = sc.binary_path.clone();
        drop(guard);
        drop(_spawn_guard);
        let val = rpc.lock().unwrap().call(
            "engine.stop",
            Some(json!({ "immediateUnplug": immediate_unplug.unwrap_or(false) })),
        )?;
        parse_status(val, &bp, true)
    })
    .await
    .map_err(|e| format!("Error interno al detener Nexus: {e}"))?
}

#[tauri::command]
pub async fn nexus_restart(app: AppHandle, state: State<'_, AppState>) -> Result<NexusStatus, String> {
    let data_dir = nexus_data_dir(&state);
    tauri::async_runtime::spawn_blocking(move || {
        // Reinicio completo del proceso sidecar (limpia cualquier bloqueo o error previo).
        let (was_engine_running, old_sc) = {
            let mut guard = manager().lock().unwrap();
            let was = guard.want_engine_running;
            guard.recovery_count = 0;
            guard.recovery_state = "ok".into();
            guard.last_error = None;
            (was, guard.running.take())
        };
        if let Some(mut sc) = old_sc {
            stop_sidecar_process(&mut sc);
        }
        let (rpc, bp, _) = ensure_running(Some(&app), &data_dir)?;
        let t0 = Instant::now();
        let val = {
            let mut ch = rpc.lock().unwrap();
            if was_engine_running {
                ch.call("engine.start", None)?
            } else {
                ch.call("engine.status", None)?
            }
        };
        let rtt = (t0.elapsed().as_secs_f64() * 1000.0 * 10.0).round() / 10.0;
        let mut guard = manager().lock().unwrap();
        guard.last_latency_ms = Some(rtt);
        let st = parse_status_with_state(val, &bp, true, &guard)?;
        let _ = app.emit("nexus-status", &st);
        Ok(st)
    })
    .await
    .map_err(|e| format!("Error reiniciando el motor de mandos: {e}"))?
}

/// Suite segura de 5 comprobaciones de ciclo de vida e IPC (~1,5–2 s) invocable desde Ajustes.
#[tauri::command]
pub async fn nexus_lifecycle_selftest(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<NexusSelfTestReport, String> {
    let data_dir = nexus_data_dir(&state);
    tauri::async_runtime::spawn_blocking(move || run_lifecycle_selftest(&app, &data_dir))
        .await
        .map_err(|e| format!("Error ejecutando la comprobación IPC: {e}"))
}

fn emit_step(app: &AppHandle, step: &NexusSelfTestStep) {
    let _ = app.emit("nexus-selftest-step", step);
}

fn run_lifecycle_selftest(app: &AppHandle, data_dir: &Path) -> NexusSelfTestReport {
    let suite_t0 = Instant::now();
    let mut steps = vec![
        NexusSelfTestStep {
            id: "spawn".into(),
            label: "Arranque y enlace de proceso".into(),
            status: "pending".into(),
            duration_ms: 0.0,
            detail: String::new(),
        },
        NexusSelfTestStep {
            id: "ping".into(),
            label: "Ping JSON-RPC y versión".into(),
            status: "pending".into(),
            duration_ms: 0.0,
            detail: String::new(),
        },
        NexusSelfTestStep {
            id: "events".into(),
            label: "Canal de eventos push (-evt)".into(),
            status: "pending".into(),
            duration_ms: 0.0,
            detail: String::new(),
        },
        NexusSelfTestStep {
            id: "restart".into(),
            label: "Reinicio limpio sin huérfanos".into(),
            status: "pending".into(),
            duration_ms: 0.0,
            detail: String::new(),
        },
        NexusSelfTestStep {
            id: "checkpoint".into(),
            label: "Checkpoint HidHide intacto".into(),
            status: "pending".into(),
            duration_ms: 0.0,
            detail: String::new(),
        },
    ];

    let mut avg_latency: Option<f64> = None;
    let mut final_pid: u32 = 0;

    // 1. Arranque y enlace de proceso
    steps[0].status = "run".into();
    emit_step(app, &steps[0]);
    let t0 = Instant::now();
    let ensure_res = ensure_running(Some(app), data_dir);
    steps[0].duration_ms = (t0.elapsed().as_secs_f64() * 1000.0 * 10.0).round() / 10.0;
    let rpc = match ensure_res {
        Ok((rpc, _, _)) => {
            final_pid = manager()
                .lock()
                .ok()
                .and_then(|g| g.running.as_ref().map(|sc| sc.child.id()))
                .unwrap_or(0);
            steps[0].status = "ok".into();
            steps[0].detail = format!("PID {final_pid} · Job Object activo");
            emit_step(app, &steps[0]);
            rpc
        }
        Err(e) => {
            steps[0].status = "bad".into();
            steps[0].detail = e;
            emit_step(app, &steps[0]);
            return finalize_selftest(steps, suite_t0, avg_latency, final_pid);
        }
    };

    // 2. Ping JSON-RPC y versión (3 pings para medir latencia media)
    steps[1].status = "run".into();
    emit_step(app, &steps[1]);
    let mut rtts = Vec::with_capacity(3);
    let mut ping_err: Option<String> = None;
    let mut ver = String::new();
    for _ in 0..3 {
        let pt = Instant::now();
        match rpc.lock().unwrap().call("ping", None) {
            Ok(v) if v.get("pong").and_then(Value::as_bool) == Some(true) => {
                rtts.push(pt.elapsed().as_secs_f64() * 1000.0);
                if ver.is_empty() {
                    ver = v
                        .get("engineVersion")
                        .and_then(Value::as_str)
                        .unwrap_or("1.0.2")
                        .to_string();
                }
            }
            Ok(_) => {
                ping_err = Some("Respuesta ping inesperada".into());
                break;
            }
            Err(e) => {
                ping_err = Some(e);
                break;
            }
        }
    }
    if let Some(e) = ping_err {
        steps[1].status = "bad".into();
        steps[1].detail = e;
    } else {
        let mean = rtts.iter().sum::<f64>() / (rtts.len().max(1) as f64);
        let rounded = (mean * 10.0).round() / 10.0;
        avg_latency = Some(rounded);
        if let Ok(mut g) = manager().lock() {
            g.last_latency_ms = Some(rounded);
        }
        steps[1].status = "ok".into();
        steps[1].duration_ms = rounded;
        steps[1].detail = format!("Nexus {ver} · {rounded:.1} ms");
    }
    emit_step(app, &steps[1]);

    // 3. Canal de eventos push (-evt)
    steps[2].status = "run".into();
    emit_step(app, &steps[2]);
    let t2 = Instant::now();
    let probe_res = probe_event_pipe_active();
    steps[2].duration_ms = (t2.elapsed().as_secs_f64() * 1000.0 * 10.0).round() / 10.0;
    match probe_res {
        Ok(ms) => {
            steps[2].status = "ok".into();
            steps[2].duration_ms = ms;
            steps[2].detail = format!("Evento push recibido en {ms:.1} ms");
        }
        Err(e) => {
            steps[2].status = "bad".into();
            steps[2].detail = e;
        }
    }
    emit_step(app, &steps[2]);

    // 4. Reinicio limpio sin huérfanos (respeta partida activa)
    steps[3].status = "run".into();
    emit_step(app, &steps[3]);
    let t3 = Instant::now();
    let in_game = active_session().lock().map(|s| s.active).unwrap_or(false);
    if in_game {
        // Con partida abierta no matamos el sidecar; comprobamos estado vivo sin interrumpir.
        match rpc.lock().unwrap().call("engine.status", None) {
            Ok(_) => {
                steps[3].status = "ok".into();
                steps[3].duration_ms = (t3.elapsed().as_secs_f64() * 1000.0 * 10.0).round() / 10.0;
                steps[3].detail = "Partida activa · reinicio omitido para no cortar el mando".into();
            }
            Err(e) => {
                steps[3].status = "bad".into();
                steps[3].detail = e;
            }
        }
    } else {
        let (was_engine, old_sc) = {
            let mut g = manager().lock().unwrap();
            let was = g.want_engine_running;
            (was, g.running.take())
        };
        let old_pid = old_sc.as_ref().map(|s| s.child.id()).unwrap_or(0);
        let clean_exit = old_sc.map(|mut s| stop_sidecar_process(&mut s)).unwrap_or(true);
        match ensure_running(Some(app), data_dir) {
            Ok((rpc2, bp2, _)) => {
                let mut ch = rpc2.lock().unwrap();
                let st_res = if was_engine {
                    ch.call("engine.start", None)
                } else {
                    ch.call("engine.status", None)
                };
                match st_res {
                    Ok(v) => {
                        let new_pid = v.get("pid").and_then(Value::as_u64).unwrap_or(0) as u32;
                        final_pid = new_pid;
                        if let Ok(mut g) = manager().lock() {
                            g.recovery_count = 0;
                            g.recovery_state = "ok".into();
                            if let Ok(st) = parse_status_with_state(v, &bp2, true, &g) {
                                let _ = app.emit("nexus-status", &st);
                            }
                        }
                        steps[3].status = if clean_exit { "ok".into() } else { "warn".into() };
                        steps[3].duration_ms = (t3.elapsed().as_secs_f64() * 1000.0 * 10.0).round() / 10.0;
                        steps[3].detail = format!("PID {old_pid} → {new_pid} · salida limpia");
                    }
                    Err(e) => {
                        steps[3].status = "bad".into();
                        steps[3].detail = e;
                    }
                }
            }
            Err(e) => {
                steps[3].status = "bad".into();
                steps[3].detail = e;
            }
        }
    }
    emit_step(app, &steps[3]);

    // 5. Checkpoint HidHide intacto
    steps[4].status = "run".into();
    emit_step(app, &steps[4]);
    let t4 = Instant::now();
    let cp_exists = data_dir.join("nexus-native-restore.json").is_file();
    match rpc_call(Some(app), data_dir, "native.status", None) {
        Ok(v) => {
            steps[4].duration_ms = (t4.elapsed().as_secs_f64() * 1000.0 * 10.0).round() / 10.0;
            let active = v.get("active").and_then(Value::as_bool).unwrap_or(false);
            if cp_exists && !active {
                steps[4].status = "warn".into();
                steps[4].detail = "Checkpoint residual detectado · se restaurará automáticamente".into();
            } else {
                steps[4].status = "ok".into();
                steps[4].detail = if active {
                    "Sesión nativa coherente con checkpoint".into()
                } else {
                    "Sin bloqueos ni checkpoints pendientes".into()
                };
            }
        }
        Err(e) => {
            steps[4].duration_ms = (t4.elapsed().as_secs_f64() * 1000.0 * 10.0).round() / 10.0;
            steps[4].status = "bad".into();
            steps[4].detail = e;
        }
    }
    emit_step(app, &steps[4]);

    finalize_selftest(steps, suite_t0, avg_latency, final_pid)
}

fn finalize_selftest(
    steps: Vec<NexusSelfTestStep>,
    t0: Instant,
    latency_ms: Option<f64>,
    pid: u32,
) -> NexusSelfTestReport {
    let total = steps.len() as u32;
    let passed = steps.iter().filter(|s| s.status == "ok").count() as u32;
    NexusSelfTestReport {
        ok: passed == total,
        passed,
        total,
        total_ms: t0.elapsed().as_millis() as u64,
        latency_ms,
        pid,
        steps,
    }
}

fn probe_event_pipe_active() -> Result<f64, String> {
    let (rpc, probe_tx, evt_connected) = {
        let guard = manager().lock().unwrap();
        let sc = guard
            .running
            .as_ref()
            .ok_or_else(|| "El sidecar Nexus no está en ejecución.".to_string())?;
        (
            Arc::clone(&sc.rpc),
            Arc::clone(&sc.probe_tx),
            Arc::clone(&sc.evt_connected),
        )
    };
    // Esperar brevemente si el hilo -evt acaba de conectar.
    let wait_conn = Instant::now() + Duration::from_secs(2);
    while !evt_connected.load(Ordering::Acquire) && Instant::now() < wait_conn {
        std::thread::sleep(Duration::from_millis(20));
    }
    if !evt_connected.load(Ordering::Acquire) {
        return Err("El canal de eventos (-evt) no está conectado.".into());
    }
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    *probe_tx.lock().unwrap() = Some(tx);
    let token = format!("probe-{}", RPC_ID.fetch_add(1, Ordering::Relaxed));
    let t0 = Instant::now();
    let call_res = rpc
        .lock()
        .unwrap()
        .call("ipc.probeEvent", Some(json!({ "token": token })));
    if let Err(e) = call_res {
        *probe_tx.lock().unwrap() = None;
        return Err(e);
    }
    let res = match rx.recv_timeout(Duration::from_millis(1500)) {
        Ok(got) if got == token => Ok((t0.elapsed().as_secs_f64() * 1000.0 * 10.0).round() / 10.0),
        Ok(other) => Err(format!("Token de evento inesperado: {other}")),
        Err(_) => Err("Tiempo de espera agotado recibiendo evento push (-evt).".into()),
    };
    *probe_tx.lock().unwrap() = None;
    res
}

#[tauri::command]
pub async fn nexus_controllers(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<NexusControllerInfo>, String> {
    let data_dir = nexus_data_dir(&state);
    tauri::async_runtime::spawn_blocking(move || {
        let val = rpc_call(Some(&app), &data_dir, "controllers.list", None)?;
        serde_json::from_value(val).map_err(|e| format!("Error decodificando mandos Nexus: {e}"))
    })
    .await
    .map_err(|e| format!("Error interno leyendo mandos Nexus: {e}"))?
}

#[tauri::command]
pub fn nexus_disconnect_bt(
    app: AppHandle,
    state: State<'_, AppState>,
    slot: i32,
) -> Result<bool, String> {
    let data_dir = nexus_data_dir(&state);
    let val = rpc_call(
        Some(&app),
        &data_dir,
        "controllers.disconnectBt",
        Some(json!({ "slot": slot })),
    )?;
    Ok(val.get("ok").and_then(|v| v.as_bool()).unwrap_or(false))
}

#[tauri::command]
pub fn nexus_link_profile(
    app: AppHandle,
    state: State<'_, AppState>,
    slot: i32,
    profile: String,
) -> Result<bool, String> {
    let data_dir = nexus_data_dir(&state);
    let val = rpc_call(
        Some(&app),
        &data_dir,
        "controllers.linkProfile",
        Some(json!({ "slot": slot, "profile": profile })),
    )?;
    Ok(val.get("ok").and_then(|v| v.as_bool()).unwrap_or(false))
}

#[tauri::command]
pub fn nexus_slots(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<NexusOutputSlot>, String> {
    let data_dir = nexus_data_dir(&state);
    let val = rpc_call(Some(&app), &data_dir, "slots.list", None)?;
    serde_json::from_value(val).map_err(|e| format!("Error decodificando ranuras Nexus: {e}"))
}

#[tauri::command]
pub fn nexus_configure_slot(
    app: AppHandle,
    state: State<'_, AppState>,
    index: i32,
    reserve_status: Option<String>,
    permanent_type: Option<String>,
    action: Option<String>,
) -> Result<Vec<NexusOutputSlot>, String> {
    let data_dir = nexus_data_dir(&state);
    let val = rpc_call(
        Some(&app),
        &data_dir,
        "slots.configure",
        Some(json!({
            "index": index,
            "reserveStatus": reserve_status.unwrap_or_default(),
            "permanentType": permanent_type.unwrap_or_default(),
            "action": action.unwrap_or_default(),
        })),
    )?;
    serde_json::from_value(val).map_err(|e| format!("Error configurando ranura Nexus: {e}"))
}

#[tauri::command]
pub fn nexus_device_options(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<NexusDeviceFamilyOptions, String> {
    let data_dir = nexus_data_dir(&state);
    let val = rpc_call(Some(&app), &data_dir, "devices.options.get", None)?;
    serde_json::from_value(val)
        .map_err(|e| format!("Error leyendo opciones de familias Nexus: {e}"))
}

#[tauri::command]
pub fn nexus_set_device_options(
    app: AppHandle,
    state: State<'_, AppState>,
    opts: NexusDeviceFamilyOptions,
) -> Result<NexusDeviceFamilyOptions, String> {
    let data_dir = nexus_data_dir(&state);
    let params = serde_json::to_value(&opts).map_err(|e| e.to_string())?;
    let val = rpc_call(Some(&app), &data_dir, "devices.options.set", Some(params))?;
    serde_json::from_value(val)
        .map_err(|e| format!("Error guardando opciones de familias Nexus: {e}"))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusDualSenseCheckResult {
    pub report: visor_core::dualsense::DualSenseDetectionReport,
    pub plan: visor_core::dualsense::EffectivePadPlan,
}

#[tauri::command]
pub fn nexus_create_profile(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
    preset: Option<String>,
) -> Result<Vec<NexusProfileSummary>, String> {
    let data_dir = nexus_data_dir(&state);
    let val = rpc_call(
        Some(&app),
        &data_dir,
        "profiles.create",
        Some(json!({ "name": name, "preset": preset.unwrap_or_else(|| "gamepad".into()) })),
    )?;
    serde_json::from_value(val).map_err(|e| format!("Error creando perfil Nexus: {e}"))
}

#[tauri::command]
pub fn nexus_duplicate_profile(
    app: AppHandle,
    state: State<'_, AppState>,
    source: String,
    target: String,
) -> Result<Vec<NexusProfileSummary>, String> {
    let data_dir = nexus_data_dir(&state);
    let val = rpc_call(
        Some(&app),
        &data_dir,
        "profiles.duplicate",
        Some(json!({ "source": source, "target": target })),
    )?;
    serde_json::from_value(val).map_err(|e| format!("Error duplicando perfil Nexus: {e}"))
}

#[tauri::command]
pub fn nexus_rename_profile(
    app: AppHandle,
    state: State<'_, AppState>,
    old_name: String,
    new_name: String,
) -> Result<Vec<NexusProfileSummary>, String> {
    let data_dir = nexus_data_dir(&state);
    let val = rpc_call(
        Some(&app),
        &data_dir,
        "profiles.rename",
        Some(json!({ "oldName": old_name, "newName": new_name })),
    )?;
    serde_json::from_value(val).map_err(|e| format!("Error renombrando perfil Nexus: {e}"))
}

#[tauri::command]
pub fn nexus_delete_profile(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
) -> Result<Vec<NexusProfileSummary>, String> {
    let data_dir = nexus_data_dir(&state);
    let val = rpc_call(
        Some(&app),
        &data_dir,
        "profiles.delete",
        Some(json!({ "name": name })),
    )?;
    serde_json::from_value(val).map_err(|e| format!("Error eliminando perfil Nexus: {e}"))
}

fn fetch_pcgamingwiki_dualsense(game_name: &str) -> Option<visor_core::dualsense::OnlineDualSenseMeta> {
    let clean = game_name.replace('\'', "''");
    let where_clause = format!("_pageName='{}'", clean);
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(5))
        .user_agent("VisorCapturas/2.22")
        .build();
    let resp = agent
        .get("https://www.pcgamingwiki.com/w/api.php")
        .query("action", "cargoquery")
        .query("tables", "Input")
        .query(
            "fields",
            "DualSense_controllers,DualSense_adaptive_trigger_support,DualSense_haptic_feedback_support,DualSense_light_bar_support,DualSense_wireless_support",
        )
        .query("where", &where_clause)
        .query("format", "json")
        .call()
        .ok()?;
    let json: Value = resp.into_json().ok()?;
    let row = json.get("cargoquery")?.as_array()?.first()?.get("title")?;
    let is_true = |k: &str| {
        row.get(k)
            .and_then(|v| v.as_str())
            .map(|s| s.eq_ignore_ascii_case("true") || s.eq_ignore_ascii_case("native") || s.eq_ignore_ascii_case("yes"))
            .unwrap_or(false)
    };
    let native = is_true("DualSense controllers");
    let triggers = is_true("DualSense adaptive trigger support");
    let haptics = is_true("DualSense haptic feedback support");
    let lightbar = is_true("DualSense light bar support");
    let wireless = is_true("DualSense wireless support");
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    Some(visor_core::dualsense::OnlineDualSenseMeta {
        native_dualsense: native || triggers || haptics,
        adaptive_triggers: triggers,
        haptic_feedback: haptics,
        light_bar: lightbar,
        wireless_support: wireless,
        source: "PCGamingWiki".into(),
        checked_at_ms: now_ms,
    })
}

#[tauri::command]
pub async fn nexus_detect_dualsense(
    state: State<'_, AppState>,
    game_id: String,
    force_online: Option<bool>,
) -> Result<NexusDualSenseCheckResult, String> {
    let (game_opt, default_mode, pad_pref, data_dir, plat_name, plat_kind) = {
        let games = state.games.lock().unwrap();
        let g = games.iter().find(|x| x.id == game_id).cloned();
        let cfg = state.config.lock().unwrap();
        let prefs = state.prefs.lock().unwrap();
        let pref = prefs.get(&game_id).and_then(|p| p.pad.clone());
        let (pn, pk) = g
            .as_ref()
            .and_then(|x| cfg.platforms.iter().find(|p| p.id == x.platform))
            .map(|p| (p.name.clone(), p.folder.clone()))
            .unwrap_or_default();
        (g, cfg.nexus_default_mode.clone(), pref, nexus_data_dir(&state), pn, pk)
    };

    let force = force_online.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        let cat_kind = game_opt
            .as_ref()
            .map(|g| visor_core::dualsense::CategoryPadKind::from_platform(&g.platform, &plat_name, &plat_kind))
            .unwrap_or(visor_core::dualsense::CategoryPadKind::PcGames);

        let layer1 = game_opt
            .as_ref()
            .and_then(|g| g.install_dir.as_deref())
            .map(|d| visor_core::dualsense::scan_game_dir_layer1(Path::new(d)))
            .unwrap_or_default();

        let cache_path = data_dir.join("dualsense_cache.json");
        let mut cache = visor_core::dualsense::load_cache(&cache_path);
        let mut layer2 = cache.entries.get(&game_id).cloned();

        if (force || layer2.is_none()) && cat_kind == visor_core::dualsense::CategoryPadKind::PcGames {
            if let Some(ref g) = game_opt {
                if let Some(meta) = fetch_pcgamingwiki_dualsense(&g.name) {
                    cache.entries.insert(game_id.clone(), meta.clone());
                    let _ = visor_core::dualsense::save_cache(&cache_path, &cache);
                    layer2 = Some(meta);
                }
            }
        }

        let report = visor_core::dualsense::build_detection_report(
            &game_id,
            cat_kind,
            layer1,
            layer2,
            pad_pref.as_ref(),
        );
        let plan = visor_core::dualsense::resolve_effective_pad_plan(
            cat_kind,
            pad_pref.as_ref(),
            Some(&report),
            &default_mode,
        );
        Ok(NexusDualSenseCheckResult { report, plan })
    })
    .await
    .map_err(|e| format!("Error en análisis DualSense: {e}"))?
}

#[tauri::command]
pub fn nexus_profiles(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<NexusProfileSummary>, String> {
    let data_dir = nexus_data_dir(&state);
    let val = rpc_call(Some(&app), &data_dir, "profiles.list", None)?;
    serde_json::from_value(val).map_err(|e| format!("Error decodificando perfiles Nexus: {e}"))
}

#[tauri::command]
pub fn nexus_apply_profile(
    app: AppHandle,
    state: State<'_, AppState>,
    slot: i32,
    profile: String,
) -> Result<bool, String> {
    let data_dir = nexus_data_dir(&state);
    let val = rpc_call(
        Some(&app),
        &data_dir,
        "profiles.apply",
        Some(json!({ "slot": slot, "profile": profile })),
    )?;
    Ok(val.get("applied").and_then(Value::as_bool).unwrap_or(false))
}

#[tauri::command]
pub fn nexus_rumble(
    app: AppHandle,
    state: State<'_, AppState>,
    slot: i32,
    heavy: Option<u8>,
    light: Option<u8>,
    duration_ms: Option<u32>,
) -> Result<bool, String> {
    let data_dir = nexus_data_dir(&state);
    let val = rpc_call(
        Some(&app),
        &data_dir,
        "pad.rumble",
        Some(json!({
            "slot": slot,
            "heavy": heavy.unwrap_or(160),
            "light": light.unwrap_or(120),
            "durationMs": duration_ms.unwrap_or(220)
        })),
    )?;
    Ok(val.get("ok").and_then(Value::as_bool).unwrap_or(false))
}

#[tauri::command]
pub fn nexus_lightbar(
    app: AppHandle,
    state: State<'_, AppState>,
    slot: i32,
    r: u8,
    g: u8,
    b: u8,
    ttl_ms: Option<i32>,
) -> Result<bool, String> {
    let data_dir = nexus_data_dir(&state);
    let val = rpc_call(
        Some(&app),
        &data_dir,
        "lightbar.override",
        Some(json!({ "slot": slot, "r": r, "g": g, "b": b, "ttlMs": ttl_ms.unwrap_or(0) })),
    )?;
    Ok(val.get("ok").and_then(Value::as_bool).unwrap_or(false))
}

#[tauri::command]
pub fn nexus_triggers_get(
    app: AppHandle,
    state: State<'_, AppState>,
    slot: Option<i32>,
) -> Result<NexusTriggerLab, String> {
    let data_dir = nexus_data_dir(&state);
    let val = rpc_call(
        Some(&app),
        &data_dir,
        "triggers.get",
        Some(json!({ "slot": slot.unwrap_or(0) })),
    )?;
    serde_json::from_value(val).map_err(|e| format!("Error leyendo Trigger Lab: {e}"))
}

#[tauri::command]
pub fn nexus_triggers_set(
    app: AppHandle,
    state: State<'_, AppState>,
    cfg: NexusTriggerLab,
) -> Result<NexusTriggerLab, String> {
    let data_dir = nexus_data_dir(&state);
    let params = serde_json::to_value(&cfg).map_err(|e| e.to_string())?;
    let val = rpc_call(Some(&app), &data_dir, "triggers.set", Some(params))?;
    serde_json::from_value(val).map_err(|e| format!("Error aplicando Trigger Lab: {e}"))
}

#[tauri::command]
pub fn nexus_triggers_preset(
    app: AppHandle,
    state: State<'_, AppState>,
    slot: Option<i32>,
    preset_id: String,
) -> Result<NexusTriggerLab, String> {
    let data_dir = nexus_data_dir(&state);
    let val = rpc_call(
        Some(&app),
        &data_dir,
        "triggers.preset",
        Some(json!({ "slot": slot.unwrap_or(0), "presetId": preset_id })),
    )?;
    serde_json::from_value(val).map_err(|e| format!("Error aplicando preset de gatillos: {e}"))
}

#[tauri::command]
pub fn nexus_triggers_test(
    app: AppHandle,
    state: State<'_, AppState>,
    slot: Option<i32>,
    duration_ms: Option<i32>,
) -> Result<bool, String> {
    let data_dir = nexus_data_dir(&state);
    let val = rpc_call(
        Some(&app),
        &data_dir,
        "triggers.test",
        Some(json!({ "slot": slot.unwrap_or(0), "durationMs": duration_ms.unwrap_or(6000) })),
    )?;
    Ok(val.get("ok").and_then(Value::as_bool).unwrap_or(false))
}

#[tauri::command]
pub fn nexus_haptics_get(
    app: AppHandle,
    state: State<'_, AppState>,
    slot: Option<i32>,
) -> Result<NexusAudioHaptics, String> {
    let data_dir = nexus_data_dir(&state);
    let val = rpc_call(
        Some(&app),
        &data_dir,
        "haptics.get",
        Some(json!({ "slot": slot.unwrap_or(0) })),
    )?;
    serde_json::from_value(val).map_err(|e| format!("Error leyendo Audio Haptics: {e}"))
}

#[tauri::command]
pub fn nexus_haptics_set(
    app: AppHandle,
    state: State<'_, AppState>,
    cfg: NexusAudioHaptics,
) -> Result<NexusAudioHaptics, String> {
    let data_dir = nexus_data_dir(&state);
    let params = serde_json::to_value(&cfg).map_err(|e| e.to_string())?;
    let val = rpc_call(Some(&app), &data_dir, "haptics.set", Some(params))?;
    serde_json::from_value(val).map_err(|e| format!("Error guardando Audio Haptics: {e}"))
}

#[tauri::command]
pub fn nexus_haptics_test(
    app: AppHandle,
    state: State<'_, AppState>,
    slot: Option<i32>,
    duration_ms: Option<i32>,
) -> Result<bool, String> {
    let data_dir = nexus_data_dir(&state);
    let val = rpc_call(
        Some(&app),
        &data_dir,
        "haptics.test",
        Some(json!({ "slot": slot.unwrap_or(0), "durationMs": duration_ms.unwrap_or(3000) })),
    )?;
    Ok(val.get("ok").and_then(Value::as_bool).unwrap_or(false))
}

#[tauri::command]
pub fn nexus_haptics_telemetry(
    app: AppHandle,
    state: State<'_, AppState>,
    slot: Option<i32>,
) -> Result<Value, String> {
    let data_dir = nexus_data_dir(&state);
    rpc_call(
        Some(&app),
        &data_dir,
        "haptics.telemetry",
        Some(json!({ "slot": slot.unwrap_or(0) })),
    )
}

#[tauri::command]
pub fn nexus_quickswitch_get(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<NexusQuickSwitchConfig, String> {
    let data_dir = nexus_data_dir(&state);
    let val = rpc_call(Some(&app), &data_dir, "quickswitch.get", None)?;
    serde_json::from_value(val).map_err(|e| format!("Error leyendo cambio rápido Nexus: {e}"))
}

#[tauri::command]
pub fn nexus_quickswitch_set(
    app: AppHandle,
    state: State<'_, AppState>,
    cfg: NexusQuickSwitchConfig,
) -> Result<NexusQuickSwitchConfig, String> {
    let data_dir = nexus_data_dir(&state);
    let params = serde_json::to_value(&cfg).map_err(|e| e.to_string())?;
    let val = rpc_call(Some(&app), &data_dir, "quickswitch.set", Some(params))?;
    serde_json::from_value(val).map_err(|e| format!("Error guardando cambio rápido Nexus: {e}"))
}

#[tauri::command]
pub fn nexus_quickswitch_cycle(
    app: AppHandle,
    state: State<'_, AppState>,
    slot: Option<i32>,
    dir: Option<i32>,
) -> Result<Value, String> {
    let data_dir = nexus_data_dir(&state);
    rpc_call(
        Some(&app),
        &data_dir,
        "quickswitch.cycle",
        Some(json!({ "slot": slot.unwrap_or(0), "dir": dir.unwrap_or(1) })),
    )
}

#[cfg(windows)]
fn win32_send_unicode(text: &str) -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE,
    };
    let mut inputs: Vec<INPUT> = Vec::new();
    for unit in text.encode_utf16() {
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: Default::default(),
                    wScan: unit,
                    dwFlags: KEYEVENTF_UNICODE,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: Default::default(),
                    wScan: unit,
                    dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
    }
    if inputs.is_empty() {
        return true;
    }
    let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
    sent as usize == inputs.len()
}

#[cfg(windows)]
fn win32_send_vk(vk: u16, ctrl: bool) -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY,
    };
    let make = |code: u16, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(code),
                wScan: 0,
                dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let mut inputs = Vec::new();
    if ctrl {
        inputs.push(make(0x11, false)); // VK_CONTROL
    }
    inputs.push(make(vk, false));
    inputs.push(make(vk, true));
    if ctrl {
        inputs.push(make(0x11, true));
    }
    let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
    sent as usize == inputs.len()
}

#[tauri::command]
pub fn nexus_osk_inject_text(text: String) -> Result<bool, String> {
    #[cfg(windows)]
    {
        Ok(win32_send_unicode(&text))
    }
    #[cfg(not(windows))]
    {
        let _ = text;
        Ok(false)
    }
}

#[tauri::command]
pub fn nexus_osk_inject_key(
    app: AppHandle,
    state: State<'_, AppState>,
    key: String,
) -> Result<bool, String> {
    let k = key.trim().to_ascii_lowercase();
    if k == "paste" {
        #[cfg(windows)]
        return Ok(win32_send_vk(0x56, true)); // Ctrl+V
    }
    if is_sidecar_alive() {
        let data_dir = nexus_data_dir(&state);
        if let Ok(val) = rpc_call(Some(&app), &data_dir, "kbm.injectKey", Some(json!({ "key": k }))) {
            if val.get("ok").and_then(Value::as_bool).unwrap_or(false) {
                return Ok(true);
            }
        }
    }
    #[cfg(windows)]
    {
        let vk: u16 = match k.as_str() {
            "enter" | "return" => 0x0D,
            "backspace" | "bksp" => 0x08,
            "tab" => 0x09,
            "escape" | "esc" => 0x1B,
            "space" => 0x20,
            "left" => 0x25,
            "up" => 0x26,
            "right" => 0x27,
            "down" => 0x28,
            "delete" | "del" => 0x2E,
            _ => return Ok(false),
        };
        Ok(win32_send_vk(vk, false))
    }
    #[cfg(not(windows))]
    {
        Ok(false)
    }
}

fn lightbar_config_path(data_dir: &Path) -> PathBuf {
    data_dir.join("lightbar-config.json")
}

fn lightbar_game_overrides_path(data_dir: &Path) -> PathBuf {
    data_dir.join("lightbar-game-overrides.json")
}

pub fn load_persisted_lightbar_config(data_dir: &Path) -> NexusLightbarConfig {
    let path = lightbar_config_path(data_dir);
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return NexusLightbarConfig::default();
    };
    serde_json::from_str::<NexusLightbarConfig>(&raw).unwrap_or_default()
}

pub fn save_persisted_lightbar_config(data_dir: &Path, cfg: &NexusLightbarConfig) {
    let _ = std::fs::create_dir_all(data_dir);
    let path = lightbar_config_path(data_dir);
    let tmp = data_dir.join("lightbar-config.json.tmp");
    if let Ok(json_str) = serde_json::to_string_pretty(cfg) {
        if std::fs::write(&tmp, json_str).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

fn load_game_lightbar_override(data_dir: &Path, game_id: &str) -> Option<NexusLightbarGameOverride> {
    let path = lightbar_game_overrides_path(data_dir);
    let raw = std::fs::read_to_string(&path).ok()?;
    let map = serde_json::from_str::<std::collections::HashMap<String, NexusLightbarGameOverride>>(&raw).ok()?;
    map.get(game_id).cloned()
}

fn spawn_lightbar_config_sync_rpc(rpc: Arc<Mutex<RpcChannel>>, data_dir: PathBuf) {
    let _ = std::thread::Builder::new()
        .name("nexus-lightbar-sync".into())
        .spawn(move || {
            let cfg = load_persisted_lightbar_config(&data_dir);
            if let Ok(params) = serde_json::to_value(&cfg) {
                if let Ok(mut ch) = rpc.lock() {
                    let _ = ch.call("lightbar.setConfig", Some(params));
                }
            }
        });
}

#[tauri::command]
pub fn nexus_lightbar_config(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<NexusLightbarConfig, String> {
    let data_dir = nexus_data_dir(&state);
    let val = rpc_call(Some(&app), &data_dir, "lightbar.getConfig", None)?;
    serde_json::from_value(val).map_err(|e| format!("Error leyendo luz Nexus: {e}"))
}

#[tauri::command]
pub fn nexus_set_lightbar_config(
    app: AppHandle,
    state: State<'_, AppState>,
    cfg: NexusLightbarConfig,
) -> Result<NexusLightbarConfig, String> {
    let data_dir = nexus_data_dir(&state);
    save_persisted_lightbar_config(&data_dir, &cfg);
    let params = serde_json::to_value(&cfg).map_err(|e| e.to_string())?;
    let val = rpc_call(Some(&app), &data_dir, "lightbar.setConfig", Some(params))?;
    let applied: NexusLightbarConfig =
        serde_json::from_value(val).map_err(|e| format!("Error aplicando luz Nexus: {e}"))?;
    save_persisted_lightbar_config(&data_dir, &applied);
    Ok(applied)
}

#[tauri::command]
pub fn nexus_lightbar_reset(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<NexusLightbarConfig, String> {
    let data_dir = nexus_data_dir(&state);
    let val = rpc_call(Some(&app), &data_dir, "lightbar.resetConfig", Some(json!({})))?;
    let applied: NexusLightbarConfig =
        serde_json::from_value(val).map_err(|e| format!("Error restableciendo luz Nexus: {e}"))?;
    save_persisted_lightbar_config(&data_dir, &applied);
    Ok(applied)
}

#[tauri::command]
pub async fn nexus_lightbar_set_atmos(
    app: AppHandle,
    state: State<'_, AppState>,
    context: String,
    r: u8,
    g: u8,
    b: u8,
) -> Result<bool, String> {
    let data_dir = nexus_data_dir(&state);
    tauri::async_runtime::spawn_blocking(move || {
        if !is_sidecar_alive() {
            return Ok(false);
        }
        let val = rpc_call(
            Some(&app),
            &data_dir,
            "lightbar.setAtmos",
            Some(json!({ "context": context, "r": r, "g": g, "b": b })),
        )?;
        Ok(val.get("ok").and_then(Value::as_bool).unwrap_or(false))
    })
    .await
    .map_err(|e| format!("Error interno ajustando atmósfera de luz Nexus: {e}"))?
}

#[tauri::command]
pub async fn nexus_lightbar_runtime(
    app: AppHandle,
    state: State<'_, AppState>,
    patch: NexusLightbarRuntimeState,
) -> Result<bool, String> {
    let data_dir = nexus_data_dir(&state);
    tauri::async_runtime::spawn_blocking(move || {
        if !is_sidecar_alive() {
            return Ok(false);
        }
        let params = serde_json::to_value(&patch).map_err(|e| e.to_string())?;
        let val = rpc_call(Some(&app), &data_dir, "lightbar.setRuntimeState", Some(params))?;
        Ok(val.get("ok").and_then(Value::as_bool).unwrap_or(false))
    })
    .await
    .map_err(|e| format!("Error interno actualizando estado de luz Nexus: {e}"))?
}

#[tauri::command]
pub async fn nexus_lightbar_status(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<NexusLightbarStatus, String> {
    let data_dir = nexus_data_dir(&state);
    tauri::async_runtime::spawn_blocking(move || {
        if !is_sidecar_alive() {
            return Ok(NexusLightbarStatus::default());
        }
        let val = rpc_call(Some(&app), &data_dir, "lightbar.getStatus", Some(json!({})))?;
        serde_json::from_value(val).map_err(|e| format!("Error leyendo estado de luz Nexus: {e}"))
    })
    .await
    .map_err(|e| format!("Error interno leyendo estado de luz Nexus: {e}"))?
}

#[tauri::command]
pub fn nexus_lightbar_identify(
    app: AppHandle,
    state: State<'_, AppState>,
    slot: i32,
) -> Result<bool, String> {
    let data_dir = nexus_data_dir(&state);
    let val = rpc_call(
        Some(&app),
        &data_dir,
        "lightbar.identify",
        Some(json!({ "slot": slot })),
    )?;
    Ok(val.get("ok").and_then(Value::as_bool).unwrap_or(false))
}

#[tauri::command]
pub fn nexus_lightbar_meter(
    app: AppHandle,
    state: State<'_, AppState>,
    slot: i32,
    level01: f64,
    duration_ms: Option<i32>,
) -> Result<bool, String> {
    if !is_sidecar_alive() {
        return Ok(false);
    }
    let data_dir = nexus_data_dir(&state);
    let val = rpc_call(
        Some(&app),
        &data_dir,
        "lightbar.showPlayerLedMeter",
        Some(json!({
            "slot": slot,
            "level01": level01,
            "durationMs": duration_ms.unwrap_or(1500),
        })),
    )?;
    Ok(val.get("ok").and_then(Value::as_bool).unwrap_or(false))
}

#[tauri::command]
pub async fn nexus_lightbar_flash(
    app: AppHandle,
    state: State<'_, AppState>,
    kind: String,
    r: Option<u8>,
    g: Option<u8>,
    b: Option<u8>,
    duration_ms: Option<i32>,
    pulses: Option<i32>,
    slot: Option<i32>,
    bypass_filter: Option<bool>,
) -> Result<bool, String> {
    let data_dir = nexus_data_dir(&state);
    tauri::async_runtime::spawn_blocking(move || {
        // No arranca el sidecar si está detenido (0 overhead cuando el motor está apagado).
        if !is_sidecar_alive() {
            return Ok(false);
        }
        let val = rpc_call(
            Some(&app),
            &data_dir,
            "lightbar.flash",
            Some(json!({
                "kind": kind,
                "r": r,
                "g": g,
                "b": b,
                "durationMs": duration_ms.unwrap_or(0),
                "pulses": pulses.unwrap_or(0),
                "slot": slot.unwrap_or(-1),
                "bypassFilter": bypass_filter.unwrap_or(true),
            })),
        )?;
        Ok(val.get("ok").and_then(|v| v.as_bool()).unwrap_or(false))
    })
    .await
    .map_err(|e| format!("Error interno en destello de luz Nexus: {e}"))?
}

/// Helper interno sin bloqueo para disparar destellos desde Rust (capturas, logros, batería).
pub fn is_sidecar_alive() -> bool {
    manager().lock().map(|mut g| g.is_alive()).unwrap_or(false)
}

/// Dispara un destello en la barra de luz del DualSense si el motor Nexus está activo.
/// No arranca el sidecar ni bloquea el hilo llamante (0 overhead cuando está detenido).
pub fn is_sidecar_running() -> bool {
    manager().lock().map(|g| g.running.is_some()).unwrap_or(false)
}

struct FlashJob {
    app: AppHandle,
    kind: &'static str,
}

static FLASH_WORKER: OnceLock<std::sync::mpsc::SyncSender<FlashJob>> = OnceLock::new();

fn flash_worker_tx() -> &'static std::sync::mpsc::SyncSender<FlashJob> {
    FLASH_WORKER.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::sync_channel::<FlashJob>(32);
        let _ = std::thread::Builder::new()
            .name("nexus-lightbar-flash".into())
            .spawn(move || {
                while let Ok(job) = rx.recv() {
                    if !is_sidecar_alive() {
                        continue;
                    }
                    let Some(st) = job.app.try_state::<AppState>() else {
                        continue;
                    };
                    let data_dir = nexus_data_dir(&st);
                    let _ = rpc_call(
                        Some(&job.app),
                        &data_dir,
                        "lightbar.flash",
                        Some(json!({
                            "kind": job.kind,
                            "durationMs": 0,
                            "pulses": 0,
                            "slot": -1,
                            "bypassFilter": false,
                        })),
                    );
                }
            });
        tx
    })
}

pub fn flash_if_running(app: &AppHandle, kind: &'static str) {
    if !is_sidecar_alive() {
        return;
    }
    let _ = flash_worker_tx().try_send(FlashJob {
        app: app.clone(),
        kind,
    });
}

#[tauri::command]
pub fn nexus_lightbar_clear(
    app: AppHandle,
    state: State<'_, AppState>,
    slot: i32,
) -> Result<bool, String> {
    let data_dir = nexus_data_dir(&state);
    let val = rpc_call(
        Some(&app),
        &data_dir,
        "lightbar.clear",
        Some(json!({ "slot": slot })),
    )?;
    Ok(val.get("ok").and_then(Value::as_bool).unwrap_or(false))
}

/// Comprueba en disco (<0.1 ms, sin arrancar el sidecar) si existe un checkpoint
/// pendiente tras un reinicio de Windows por instalación de USBIP/drivers.
#[tauri::command]
pub fn nexus_has_pending_checkpoint() -> bool {
    let Some(appdata) = std::env::var_os("APPDATA") else {
        return false;
    };
    PathBuf::from(appdata)
        .join("DS4WindowsNexus")
        .join("Alia5VIIPER")
        .join("setup-checkpoint.json")
        .is_file()
}

#[tauri::command]
pub async fn nexus_setup_status(
    app: AppHandle,
    state: State<'_, AppState>,
    try_start_server: Option<bool>,
) -> Result<NexusDriverSetupStatus, String> {
    let data_dir = nexus_data_dir(&state);
    let try_start = try_start_server.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        let val = rpc_call(
            Some(&app),
            &data_dir,
            "setup.status",
            Some(json!({ "tryStartServer": try_start })),
        )?;
        serde_json::from_value(val)
            .map_err(|e| format!("Error decodificando estado de drivers Nexus: {e}"))
    })
    .await
    .map_err(|e| format!("Error ejecutando consulta de drivers: {e}"))?
}

#[tauri::command]
pub async fn nexus_setup_install_core(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<NexusSetupActionResult, String> {
    let data_dir = nexus_data_dir(&state);
    tauri::async_runtime::spawn_blocking(move || {
        let val = rpc_call(Some(&app), &data_dir, "setup.installCore", None)?;
        serde_json::from_value(val)
            .map_err(|e| format!("Error decodificando resultado de instalación: {e}"))
    })
    .await
    .map_err(|e| format!("Error ejecutando instalación de drivers: {e}"))?
}

#[tauri::command]
pub async fn nexus_setup_resume(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<NexusSetupActionResult, String> {
    let data_dir = nexus_data_dir(&state);
    tauri::async_runtime::spawn_blocking(move || {
        let val = rpc_call(Some(&app), &data_dir, "setup.resume", None)?;
        serde_json::from_value(val)
            .map_err(|e| format!("Error decodificando resultado de reanudación: {e}"))
    })
    .await
    .map_err(|e| format!("Error reanudando verificación de drivers: {e}"))?
}

#[tauri::command]
pub async fn nexus_setup_install_optional(
    app: AppHandle,
    state: State<'_, AppState>,
    component: String,
) -> Result<NexusSetupActionResult, String> {
    let data_dir = nexus_data_dir(&state);
    tauri::async_runtime::spawn_blocking(move || {
        let val = rpc_call(
            Some(&app),
            &data_dir,
            "setup.installOptional",
            Some(json!({ "component": component })),
        )?;
        serde_json::from_value(val)
            .map_err(|e| format!("Error decodificando instalación opcional: {e}"))
    })
    .await
    .map_err(|e| format!("Error instalando componente opcional: {e}"))?
}

#[tauri::command]
pub async fn nexus_setup_repair_broker(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<NexusSetupActionResult, String> {
    let data_dir = nexus_data_dir(&state);
    tauri::async_runtime::spawn_blocking(move || {
        let val = rpc_call(Some(&app), &data_dir, "setup.repairBroker", None)?;
        serde_json::from_value(val)
            .map_err(|e| format!("Error decodificando reparación de VIIPER: {e}"))
    })
    .await
    .map_err(|e| format!("Error reparando broker VIIPER: {e}"))?
}

#[tauri::command]
pub async fn nexus_setup_set_hidhide(
    app: AppHandle,
    state: State<'_, AppState>,
    hide_physical: Option<bool>,
    reclaim_steam_input: Option<bool>,
) -> Result<NexusDriverSetupStatus, String> {
    let data_dir = nexus_data_dir(&state);
    tauri::async_runtime::spawn_blocking(move || {
        let val = rpc_call(
            Some(&app),
            &data_dir,
            "setup.setHidHide",
            Some(json!({
                "hidePhysical": hide_physical,
                "reclaimSteamInput": reclaim_steam_input
            })),
        )?;
        serde_json::from_value(val)
            .map_err(|e| format!("Error decodificando ajustes de HidHide: {e}"))
    })
    .await
    .map_err(|e| format!("Error actualizando HidHide: {e}"))?
}

#[tauri::command]
pub async fn nexus_setup_reclaim_steam(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<NexusSteamReclaimResult, String> {
    let data_dir = nexus_data_dir(&state);
    tauri::async_runtime::spawn_blocking(move || {
        let val = rpc_call(Some(&app), &data_dir, "setup.reclaimSteam", None)?;
        serde_json::from_value(val)
            .map_err(|e| format!("Error decodificando recuperación de Steam Input: {e}"))
    })
    .await
    .map_err(|e| format!("Error ejecutando Reclaim Steam Input: {e}"))?
}

#[tauri::command]
pub async fn nexus_setup_read_log(
    app: AppHandle,
    state: State<'_, AppState>,
    max_lines: Option<i32>,
) -> Result<NexusSetupLog, String> {
    let data_dir = nexus_data_dir(&state);
    let lines = max_lines.unwrap_or(160);
    tauri::async_runtime::spawn_blocking(move || {
        let val = rpc_call(
            Some(&app),
            &data_dir,
            "setup.readLog",
            Some(json!({ "maxLines": lines })),
        )?;
        serde_json::from_value(val)
            .map_err(|e| format!("Error decodificando registro setup.log: {e}"))
    })
    .await
    .map_err(|e| format!("Error leyendo registro de instalación: {e}"))?
}

#[tauri::command]
pub async fn nexus_setup_restart_windows(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    let data_dir = nexus_data_dir(&state);
    tauri::async_runtime::spawn_blocking(move || {
        let val = rpc_call(Some(&app), &data_dir, "setup.restartWindows", None)?;
        Ok(val.get("restarted").and_then(Value::as_bool).unwrap_or(false))
    })
    .await
    .map_err(|e| format!("Error reiniciando Windows: {e}"))?
}

/// Vibración rápida en el primer mando físico gestionado por el sidecar (usado por `pad.rs` y `QuickMenu`
/// cuando XInput está vacío en Modo nativo directo o salida PlayStation).
pub fn rumble_first_dualsense(heavy: u8, light: u8, duration_ms: u32) -> bool {
    let rpc = {
        let Ok(mut guard) = manager().lock() else { return false };
        if !guard.is_alive() {
            return false;
        }
        guard.running.as_ref().map(|sc| Arc::clone(&sc.rpc))
    };
    let Some(rpc) = rpc else { return false };
    let Ok(mut ch) = rpc.lock() else { return false };
    ch.call(
        "pad.rumble",
        Some(json!({ "slot": 0, "heavy": heavy, "light": light, "durationMs": duration_ms })),
    )
    .ok()
    .and_then(|v| v.get("ok").and_then(Value::as_bool))
    .unwrap_or(false)
}

fn live_dualsense_summary() -> (bool, String, String, bool) {
    let sidecar_running = manager().lock().map(|mut g| g.is_alive()).unwrap_or(false);
    // 1. Preferimos la lista viva del sidecar si está corriendo y ve un DualSense.
    if sidecar_running {
        if let Ok(guard) = manager().lock() {
            if let Some(ds) = guard.cached_controllers.iter().find(|c| {
                c.device_type.to_ascii_lowercase().contains("dualsense")
                    || c.display_name.to_ascii_lowercase().contains("dualsense")
            }) {
                let conn = if ds.connection_type.eq_ignore_ascii_case("bt")
                    || ds.connection_type.to_ascii_lowercase().contains("blue")
                {
                    "BT".to_string()
                } else {
                    "USB".to_string()
                };
                return (true, ds.display_name.clone(), conn, true);
            }
        }
    }
    // 2. Respaldo instantáneo (<1 ms) desde el lector HID compartido de `pad.rs`.
    let hid = crate::pad::dualsense_live();
    if hid.connected {
        return (true, hid.model, hid.connection, sidecar_running);
    }
    (false, String::new(), "None".to_string(), sidecar_running)
}

/// Resumen ligero del estado del mando DualSense / Modo nativo para `QuickMenu` (`TilePad`).
pub fn quickmenu_pad_summary() -> QuickMenuPadSummary {
    let sess = active_session().lock().map(|g| g.clone()).unwrap_or_default();
    let (ds_conn, ds_model, ds_type, sidecar_running) = live_dualsense_summary();
    let (ipc_latency_ms, recovery_count, recovery_state, controllers) = manager()
        .lock()
        .map(|g| {
            (
                g.last_latency_ms,
                g.recovery_count,
                g.recovery_state.clone(),
                g.cached_controllers.clone(),
            )
        })
        .unwrap_or((None, 0, "stopped".into(), Vec::new()));
    QuickMenuPadSummary {
        active: sess.active,
        mode: if sess.active { sess.mode } else { "idle".into() },
        bt_policy: if sess.bt_policy.is_empty() { "nativeOnly".into() } else { sess.bt_policy },
        bridge_enabled: crate::pad::bridge_enabled(),
        sidecar_running,
        dual_sense_connected: ds_conn,
        dual_sense_model: ds_model,
        connection_type: ds_type,
        ipc_latency_ms,
        recovery_count,
        max_recoveries: MAX_AUTO_RECOVERIES,
        recovery_state,
        engine_version: "1.0.2".into(),
        controllers,
    }
}

static VISOR_WINDOW_OPEN: AtomicBool = AtomicBool::new(true);
static MOUSE_PROFILE_ACTIVE: AtomicBool = AtomicBool::new(false);

fn is_mouse_profile_name(name: &str) -> bool {
    name.eq_ignore_ascii_case("Visor-Lectura") || name.eq_ignore_ascii_case("Visor-Lectura-JP")
}

/// `true` cuando el mando principal tiene activo el perfil de ratón/lectura (`Visor-Lectura` o `Visor-Lectura-JP`).
/// En ese estado `pad.rs` desactiva la navegación por mando en la app para evitar que actúen ratón y mando a la vez.
pub fn is_mouse_profile_active() -> bool {
    MOUSE_PROFILE_ACTIVE.load(Ordering::Relaxed)
}

pub fn current_main_open(app: &AppHandle) -> bool {
    if crate::tray::is_hidden() {
        return false;
    }
    app.get_webview_window("main")
        .map(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false))
        .unwrap_or(false)
}

/// Envía `visor.windowState` en un único hilo serializado leyendo siempre el valor más reciente de
/// `VISOR_WINDOW_OPEN`, evitando carreras al mover la ventana entre monitores o alternar pantalla completa.
fn spawn_visor_window_state_rpc(rpc: Arc<Mutex<RpcChannel>>, _open: bool) {
    static TX: OnceLock<std::sync::mpsc::Sender<Arc<Mutex<RpcChannel>>>> = OnceLock::new();
    let tx = TX.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<Arc<Mutex<RpcChannel>>>();
        let _ = std::thread::Builder::new().name("nexus-visor-win".into()).spawn(move || {
            while let Ok(mut cur_rpc) = rx.recv() {
                while let Ok(next_rpc) = rx.try_recv() {
                    cur_rpc = next_rpc;
                }
                let open = VISOR_WINDOW_OPEN.load(Ordering::SeqCst);
                if let Ok(mut ch) = cur_rpc.lock() {
                    let _ = ch.call("visor.windowState", Some(json!({ "open": open })));
                }
            }
        });
        tx
    });
    let _ = tx.send(rpc);
}

/// Sincroniza con `VisorNexusEngine` si la ventana principal de Visor está abierta o minimizada:
/// actualiza el LED de Mute y activa/restaura el modo ratón (`Visor-Lectura`) cuando está minimizada sin juego.
pub fn sync_visor_window_state(app: &AppHandle, open: bool) {
    let prev = VISOR_WINDOW_OPEN.swap(open, Ordering::SeqCst);
    if prev == open {
        return;
    }
    dispatch_visor_window_state(app, open);
}

/// Fuerza el reenvío de `visor.windowState` aunque el booleano local ya coincida (p. ej. tras mover de monitor).
pub fn force_sync_visor_window_state(app: &AppHandle, open: bool) {
    VISOR_WINDOW_OPEN.store(open, Ordering::SeqCst);
    dispatch_visor_window_state(app, open);
}

fn dispatch_visor_window_state(app: &AppHandle, open: bool) {
    let _ = app.emit("nexus-visor-window-open", open);
    // Llamado desde eventos Win32 en el hilo principal: nunca bloquear esperando a MANAGER.
    // Si el sidecar aún está arrancando, `ensure_running` leerá `current_main_open` al terminar.
    let rpc = {
        let Ok(mut guard) = manager().try_lock() else { return };
        if !guard.is_alive() {
            return;
        }
        guard.running.as_ref().map(|sc| Arc::clone(&sc.rpc))
    };
    if let Some(rpc) = rpc {
        spawn_visor_window_state_rpc(rpc, open);
    }
}

/// Aplica el modo de mando configurado para `game` ANTES de lanzar el ejecutable:
/// en Modo nativo directo libera HidHide y desenchufa VIIPER antes de que el juego abra dispositivos HID.
pub fn before_game_launch(app: &AppHandle, game: &visor_core::games::Game) {
    flash_if_running(app, "game_launch");
    let st = app.state::<AppState>();
    let (default_mode, pad_pref, data_dir, plat_name, plat_kind) = {
        let cfg = st.config.lock().unwrap();
        let prefs = st.prefs.lock().unwrap();
        let pref = prefs.get(&game.id).and_then(|p| p.pad.clone());
        let (pn, pk) = cfg
            .platforms
            .iter()
            .find(|p| p.id == game.platform)
            .map(|p| (p.name.clone(), p.folder.clone()))
            .unwrap_or_default();
        (cfg.nexus_default_mode.clone(), pref, nexus_data_dir(&st), pn, pk)
    };
    let cat_kind = visor_core::dualsense::CategoryPadKind::from_platform(&game.platform, &plat_name, &plat_kind);
    let layer1 = game
        .install_dir
        .as_deref()
        .map(|d| visor_core::dualsense::scan_game_dir_layer1(Path::new(d)))
        .unwrap_or_default();
    let cache = visor_core::dualsense::load_cache(&data_dir.join("dualsense_cache.json"));
    let layer2 = cache.entries.get(&game.id).cloned();
    let report = visor_core::dualsense::build_detection_report(&game.id, cat_kind, layer1, layer2, pad_pref.as_ref());
    let plan = visor_core::dualsense::resolve_effective_pad_plan(cat_kind, pad_pref.as_ref(), Some(&report), &default_mode);
    let effective = plan.mode;
    let bt_policy = match pad_pref.as_ref().map(|p| p.bt_policy).unwrap_or_default() {
        visor_core::userdata::NativeBtPolicy::AudioHapticsBt => "audioHapticsBt",
        visor_core::userdata::NativeBtPolicy::NativeOnly => "nativeOnly",
    };

    if let Ok(mut s) = active_session().lock() {
        *s = ActivePadSession {
            active: true,
            game_id: game.id.clone(),
            game_name: game.name.clone(),
            mode: effective.as_str().to_string(),
            bt_policy: bt_policy.to_string(),
        };
    }

    // Solo invocamos al sidecar si está ya corriendo (sin bloquear el lanzamiento del juego).
    let rpc = {
        let Ok(mut guard) = manager().lock() else { return };
        if !guard.is_alive() {
            return;
        }
        guard.running.as_ref().map(|sc| Arc::clone(&sc.rpc))
    };
    let Some(rpc) = rpc else { return };
    let game_override = load_game_lightbar_override(&data_dir, &game.id);
    if let Ok(mut ch) = rpc.lock() {
        let rt_patch = NexusLightbarRuntimeState {
            active_game_id: Some(game.id.clone()),
            game_override,
            ..Default::default()
        };
        if let Ok(rt_params) = serde_json::to_value(&rt_patch) {
            let _ = ch.call("lightbar.setRuntimeState", Some(rt_params));
        }

        let mut enter_params = json!({
            "gameId": game.id,
            "gameName": game.name,
            "mode": effective.as_str(),
            "btPolicy": bt_policy,
            "gyroDsuEnabled": plan.gyro_dsu_enabled,
        });
        if plan.profile_name != "Default" && effective != visor_core::userdata::PadMode::Native {
            enter_params["profileName"] = json!(plan.profile_name);
        }
        if effective != visor_core::userdata::PadMode::Native {
            enter_params["audioHapticsEnabled"] = json!(plan.audio_haptics_enabled);
            enter_params["audioHapticsGain"] = json!(plan.audio_haptics_mix_pct);
            enter_params["triggersEnabled"] = json!(plan.triggers_enabled);
            if let Some(ref dev_id) = pad_pref.as_ref().and_then(|p| p.audio_device_id.clone()) {
                enter_params["audioDeviceId"] = json!(dev_id);
            }
        }
        if let Err(e) = ch.call("native.enter", Some(enter_params)) {
            eprintln!("nexus before_game_launch ({}): {e}", game.name);
        }
    };
}

/// Restaura HidHide y las salidas virtuales al cerrarse la partida (o si falla el arranque del ejecutable).
pub fn on_game_exit(app: &AppHandle) {
    if let Ok(mut s) = active_session().lock() {
        *s = ActivePadSession::default();
    }
    let st = app.state::<AppState>();
    let data_dir = nexus_data_dir(&st);
    let has_cp = data_dir.join("nexus-native-restore.json").is_file();
    let rpc = {
        let Ok(mut guard) = manager().lock() else { return };
        if guard.is_alive() {
            guard.running.as_ref().map(|sc| Arc::clone(&sc.rpc))
        } else {
            None
        }
    };
    if let Some(rpc) = rpc {
        if let Ok(mut ch) = rpc.lock() {
            let _ = ch.call("native.exit", Some(json!({ "force": false })));
            let _ = ch.call(
                "lightbar.setRuntimeState",
                Some(json!({ "clearActiveGame": true })),
            );
        }
    } else if has_cp {
        let app2 = app.clone();
        std::thread::Builder::new()
            .name("nexus-native-exit".into())
            .spawn(move || {
                let _ = rpc_call(Some(&app2), &data_dir, "native.exit", Some(json!({ "force": true })));
            })
            .ok();
    }
}

/// Al arrancar Visor (<0.1 ms en el hilo principal): restaura HidHide si quedó un
/// `nexus-native-restore.json` pendiente tras un cierre inesperado y, si `nexus_auto_start` está
/// activo y el sidecar existe, arranca el motor de mandos automáticamente en segundo plano.
pub fn recover_on_startup(app: &AppHandle) {
    let st = app.state::<AppState>();
    let data_dir = nexus_data_dir(&st);
    let has_native_pending = data_dir.join("nexus-native-restore.json").is_file();
    let auto_start = st.config.lock().map(|c| c.nexus_auto_start).unwrap_or(true);
    let res_dir = app.path().resource_dir().ok();
    let has_binary = find_sidecar_binary(res_dir.as_deref()).is_some();

    if !has_native_pending && !(auto_start && has_binary) {
        return;
    }

    let app2 = app.clone();
    let _ = std::thread::Builder::new()
        .name("nexus-startup".into())
        .spawn(move || {
            if has_native_pending {
                if let Ok(val) = rpc_call(Some(&app2), &data_dir, "native.recover", None) {
                    if let Ok(status) = serde_json::from_value::<NexusNativeStatus>(val) {
                        if status.recovered_pending && !status.message.is_empty() {
                            let _ = app2.emit("nexus-native-recovered", &status);
                        }
                    }
                }
            }

            if !auto_start || !has_binary {
                return;
            }

            // Si ya se arrancó desde otro punto, no duplicar.
            let already_wanted = manager().lock().map(|g| g.want_engine_running).unwrap_or(false);
            if already_wanted {
                return;
            }

            let Ok((rpc, bp, _)) = ensure_running(Some(&app2), &data_dir) else {
                return;
            };
            let t0 = Instant::now();
            let start_res = {
                let mut ch = rpc.lock().unwrap();
                ch.call("engine.start", None)
            };
            match start_res {
                Ok(val) => {
                    let rtt = (t0.elapsed().as_secs_f64() * 1000.0 * 10.0).round() / 10.0;
                    let status_opt = {
                        let mut guard = manager().lock().unwrap();
                        guard.want_engine_running = true;
                        guard.recovery_count = 0;
                        guard.recovery_state = "ok".into();
                        guard.last_latency_ms = Some(rtt);
                        guard.last_error = None;
                        parse_status_with_state(val, &bp, true, &guard).ok()
                    };
                    if let Some(ref st) = status_opt {
                        let _ = app2.emit("nexus-status", st);
                    }
                    // Empujar también la lista inicial de mandos para barra superior y panel.
                    if let Ok(list_val) = rpc.lock().unwrap().call("controllers.list", None) {
                        if let Ok(list) = serde_json::from_value::<Vec<NexusControllerInfo>>(list_val) {
                            let _ = app2.emit("nexus-controllers", &list);
                        }
                    }
                }
                Err(e) => {
                    if let Ok(mut guard) = manager().lock() {
                        guard.last_error = Some(e);
                    }
                }
            }
        });
}

fn build_game_pad_info(app: &AppHandle, state: &AppState, game_id: &str) -> NexusGamePadInfo {
    let (game_opt, default_mode, bridge_enabled, pad_pref, data_dir, plat_name, plat_kind) = {
        let games = state.games.lock().unwrap();
        let g = games.iter().find(|x| x.id == game_id).cloned();
        let cfg = state.config.lock().unwrap();
        let prefs = state.prefs.lock().unwrap();
        let (pn, pk) = g
            .as_ref()
            .and_then(|x| cfg.platforms.iter().find(|p| p.id == x.platform))
            .map(|p| (p.name.clone(), p.folder.clone()))
            .unwrap_or_default();
        (
            g,
            cfg.nexus_default_mode.clone(),
            cfg.nexus_pad_bridge,
            prefs.get(game_id).and_then(|p| p.pad.clone()),
            nexus_data_dir(state),
            pn,
            pk,
        )
    };
    let mode = pad_pref.as_ref().map(|p| p.mode).unwrap_or_default();
    let plan = if let Some(ref g) = game_opt {
        let cat_kind = visor_core::dualsense::CategoryPadKind::from_platform(&g.platform, &plat_name, &plat_kind);
        let layer1 = g
            .install_dir
            .as_deref()
            .map(|d| visor_core::dualsense::scan_game_dir_layer1(Path::new(d)))
            .unwrap_or_default();
        let cache = visor_core::dualsense::load_cache(&data_dir.join("dualsense_cache.json"));
        let layer2 = cache.entries.get(game_id).cloned();
        let report = visor_core::dualsense::build_detection_report(game_id, cat_kind, layer1, layer2, pad_pref.as_ref());
        Some(visor_core::dualsense::resolve_effective_pad_plan(cat_kind, pad_pref.as_ref(), Some(&report), &default_mode))
    } else {
        None
    };
    let effective = plan
        .as_ref()
        .map(|p| p.mode)
        .unwrap_or_else(|| visor_core::userdata::resolve_pad_mode(pad_pref.as_ref(), &default_mode));
    let bt_policy = match pad_pref.as_ref().map(|p| p.bt_policy).unwrap_or_default() {
        visor_core::userdata::NativeBtPolicy::AudioHapticsBt => "audioHapticsBt".to_string(),
        visor_core::userdata::NativeBtPolicy::NativeOnly => "nativeOnly".to_string(),
    };
    let sess = active_session().lock().map(|g| g.clone()).unwrap_or_default();
    let (mut ds_conn, mut ds_model, mut ds_type, sidecar_running) = live_dualsense_summary();
    let mut hh_installed = false;
    let mut hh_active = false;

    if sidecar_running {
        if let Ok(val) = rpc_call(Some(app), &data_dir, "native.status", None) {
            if let Ok(ns) = serde_json::from_value::<NexusNativeStatus>(val) {
                hh_installed = ns.hid_hide_installed;
                hh_active = ns.hid_hide_active;
                if ns.dual_sense_connected {
                    ds_conn = true;
                    ds_model = ns.dual_sense_model;
                    ds_type = ns.connection_type;
                }
            }
        }
    }

    NexusGamePadInfo {
        game_id: game_id.to_string(),
        mode: mode.as_str().to_string(),
        effective_mode: effective.as_str().to_string(),
        default_mode,
        bt_policy,
        haptics: pad_pref.as_ref().and_then(|p| p.haptics),
        effective_haptics: plan.as_ref().map(|p| p.audio_haptics_enabled).unwrap_or(effective != visor_core::userdata::PadMode::Native && effective != visor_core::userdata::PadMode::Reading),
        haptics_gain: pad_pref.as_ref().and_then(|p| p.haptics_gain),
        effective_haptics_gain: plan.as_ref().map(|p| p.audio_haptics_mix_pct).unwrap_or(58),
        triggers: pad_pref.as_ref().and_then(|p| p.triggers),
        effective_triggers: plan.as_ref().map(|p| p.triggers_enabled).unwrap_or(effective == visor_core::userdata::PadMode::Immersive || effective == visor_core::userdata::PadMode::Playstation),
        gyro_dsu: pad_pref.as_ref().and_then(|p| p.gyro_dsu),
        effective_gyro_dsu: plan.as_ref().map(|p| p.gyro_dsu_enabled).unwrap_or(false),
        audio_device_id: pad_pref.as_ref().and_then(|p| p.audio_device_id.clone()),
        audio_device_name: pad_pref.as_ref().and_then(|p| p.audio_device_name.clone()),
        bridge_enabled,
        dual_sense_connected: ds_conn,
        dual_sense_model: ds_model,
        connection_type: ds_type,
        hid_hide_installed: hh_installed,
        hid_hide_active: hh_active,
        sidecar_running,
        session_active: sess.active && sess.game_id == game_id,
        session_mode: if sess.active && sess.game_id == game_id { sess.mode } else { "idle".into() },
    }
}

#[tauri::command]
pub async fn nexus_native_status(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<NexusNativeStatus, String> {
    let data_dir = nexus_data_dir(&state);
    let sidecar_running = manager().lock().map(|mut g| g.is_alive()).unwrap_or(false);
    if !sidecar_running {
        let sess = active_session().lock().map(|g| g.clone()).unwrap_or_default();
        let (ds_conn, ds_model, ds_type, _) = live_dualsense_summary();
        return Ok(NexusNativeStatus {
            active: sess.active,
            mode: if sess.active { sess.mode } else { "idle".into() },
            game_id: sess.game_id,
            game_name: sess.game_name,
            bt_policy: if sess.bt_policy.is_empty() { "nativeOnly".into() } else { sess.bt_policy },
            dual_sense_connected: ds_conn,
            dual_sense_model: ds_model,
            connection_type: ds_type,
            ..Default::default()
        });
    }
    tauri::async_runtime::spawn_blocking(move || {
        let val = rpc_call(Some(&app), &data_dir, "native.status", None)?;
        let mut st: NexusNativeStatus = serde_json::from_value(val)
            .map_err(|e| format!("Error decodificando estado nativo Nexus: {e}"))?;
        if !st.dual_sense_connected {
            let hid = crate::pad::dualsense_live();
            if hid.connected {
                st.dual_sense_connected = true;
                st.dual_sense_model = hid.model;
                st.connection_type = hid.connection;
            }
        }
        Ok(st)
    })
    .await
    .map_err(|e| format!("Error consultando estado nativo: {e}"))?
}

#[tauri::command]
pub async fn nexus_audio_devices(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<Value>, String> {
    let data_dir = nexus_data_dir(&state);
    let sidecar_running = manager().lock().map(|mut g| g.is_alive()).unwrap_or(false);
    if !sidecar_running {
        return Ok(Vec::new());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let val = rpc_call(Some(&app), &data_dir, "audio.devices", None)?;
        Ok(val.as_array().cloned().unwrap_or_default())
    })
    .await
    .map_err(|e| format!("Error listando dispositivos de audio: {e}"))?
}

#[tauri::command]
pub async fn nexus_game_pad_info(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: String,
) -> Result<NexusGamePadInfo, String> {
    let _ = state;
    tauri::async_runtime::spawn_blocking(move || {
        let st = app.state::<AppState>();
        build_game_pad_info(&app, &st, &game_id)
    })
    .await
    .map_err(|e| format!("Error consultando mando del juego: {e}"))
}

fn parse_opt_toggle(raw: Option<&str>, current: Option<bool>) -> Option<bool> {
    match raw.map(str::trim) {
        Some("auto") => None,
        Some("on") | Some("true") => Some(true),
        Some("off") | Some("false") => Some(false),
        _ => current,
    }
}

#[tauri::command]
pub fn nexus_set_game_pad(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: String,
    mode: String,
    bt_policy: Option<String>,
    haptics: Option<String>,
    haptics_gain: Option<i32>,
    triggers: Option<String>,
    gyro_dsu: Option<String>,
    audio_device_id: Option<String>,
    audio_device_name: Option<String>,
) -> Result<NexusGamePadInfo, String> {
    let parsed_mode = visor_core::userdata::PadMode::parse(&mode)
        .ok_or_else(|| format!("Modo de mando desconocido: {mode}"))?;
    let current = state.prefs.lock().unwrap().get(&game_id).and_then(|p| p.pad.clone()).unwrap_or_default();
    let parsed_bt = match bt_policy.as_deref() {
        Some("audioHapticsBt") => visor_core::userdata::NativeBtPolicy::AudioHapticsBt,
        Some("nativeOnly") => visor_core::userdata::NativeBtPolicy::NativeOnly,
        None => current.bt_policy,
        Some(other) => return Err(format!("Política Bluetooth desconocida: {other}")),
    };
    let next_haptics = parse_opt_toggle(haptics.as_deref(), current.haptics);
    let next_gain = match haptics_gain {
        Some(v) if v <= 0 => None,
        Some(v) => Some((v as u8).clamp(25, 200)),
        None => current.haptics_gain,
    };
    let next_triggers = parse_opt_toggle(triggers.as_deref(), current.triggers);
    let next_gyro = parse_opt_toggle(gyro_dsu.as_deref(), current.gyro_dsu);
    let (next_audio_id, next_audio_name) = match audio_device_id {
        Some(ref id) if id.trim().is_empty() => (None, None),
        Some(id) => (Some(id), audio_device_name.filter(|s| !s.trim().is_empty())),
        None => (current.audio_device_id, current.audio_device_name),
    };
    let next = visor_core::userdata::PadPref {
        mode: parsed_mode,
        bt_policy: parsed_bt,
        haptics: next_haptics,
        haptics_gain: next_gain,
        triggers: next_triggers,
        gyro_dsu: next_gyro,
        audio_device_id: next_audio_id,
        audio_device_name: next_audio_name,
    };
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    {
        let mut prefs = state.prefs.lock().unwrap();
        visor_core::userdata::set_pad(&mut prefs, &game_id, Some(next.clone()));
    }
    if state.lib_mode != crate::state::LibMode::Missing {
        let save_val = if next.is_default() { None } else { Some(&next) };
        crate::state::log_db_err(
            "preferencia de mando",
            state.db.with(|c| visor_core::db::data::pad_pref_save(c, &game_id, save_val, now_ms)),
        );
    }
    Ok(build_game_pad_info(&app, &state, &game_id))
}

#[tauri::command]
pub fn nexus_set_pad_prefs(
    state: State<'_, AppState>,
    default_mode: Option<String>,
    pad_bridge: Option<bool>,
) -> Result<Value, String> {
    let (mode, bridge) = {
        let mut c = state.config.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(m) = default_mode {
            let norm = match m.trim().to_ascii_lowercase().as_str() {
                "native" => "native",
                "playstation" | "ps" | "dsx" => "playstation",
                _ => "immersive",
            };
            c.nexus_default_mode = norm.to_string();
        }
        if let Some(b) = pad_bridge {
            c.nexus_pad_bridge = b;
            crate::pad::set_bridge_enabled(b);
        }
        if state.lib_mode != crate::state::LibMode::Missing {
            c.save(&state.config_file()).map_err(|e| e.to_string())?;
        }
        (c.nexus_default_mode.clone(), c.nexus_pad_bridge)
    };
    Ok(json!({ "defaultMode": mode, "padBridge": bridge }))
}

// ───────────────────────────── Fase 3 (MDM-10, MDM-11, MDM-12) ─────────────────────────────

#[tauri::command]
pub fn nexus_profile_editor_get(
    app: AppHandle,
    state: State<'_, AppState>,
    slot: Option<i32>,
    profile: Option<String>,
) -> Result<Value, String> {
    let data_dir = nexus_data_dir(&state);
    rpc_call(
        Some(&app),
        &data_dir,
        "profile.editor.get",
        Some(json!({ "slot": slot.unwrap_or(0), "profile": profile.unwrap_or_default() })),
    )
}

#[tauri::command]
pub fn nexus_profile_editor_set_mapping(
    app: AppHandle,
    state: State<'_, AppState>,
    slot: Option<i32>,
    profile: Option<String>,
    mapping: Value,
    is_shift: Option<bool>,
) -> Result<Value, String> {
    let data_dir = nexus_data_dir(&state);
    rpc_call(
        Some(&app),
        &data_dir,
        "profile.editor.setMapping",
        Some(json!({
            "slot": slot.unwrap_or(0),
            "profile": profile.unwrap_or_default(),
            "mapping": mapping,
            "isShift": is_shift.unwrap_or(false),
        })),
    )
}

#[tauri::command]
pub fn nexus_profile_editor_clear_mapping(
    app: AppHandle,
    state: State<'_, AppState>,
    slot: Option<i32>,
    profile: Option<String>,
    control: String,
    is_shift: Option<bool>,
) -> Result<Value, String> {
    let data_dir = nexus_data_dir(&state);
    rpc_call(
        Some(&app),
        &data_dir,
        "profile.editor.clearMapping",
        Some(json!({
            "slot": slot.unwrap_or(0),
            "profile": profile.unwrap_or_default(),
            "control": control,
            "isShift": is_shift.unwrap_or(false),
        })),
    )
}

#[tauri::command]
pub fn nexus_profile_editor_save_special_action(
    app: AppHandle,
    state: State<'_, AppState>,
    slot: Option<i32>,
    profile: Option<String>,
    action: Value,
) -> Result<Value, String> {
    let data_dir = nexus_data_dir(&state);
    rpc_call(
        Some(&app),
        &data_dir,
        "profile.editor.saveSpecialAction",
        Some(json!({
            "slot": slot.unwrap_or(0),
            "profile": profile.unwrap_or_default(),
            "action": action,
        })),
    )
}

#[tauri::command]
pub fn nexus_profile_editor_delete_special_action(
    app: AppHandle,
    state: State<'_, AppState>,
    slot: Option<i32>,
    profile: Option<String>,
    name: String,
) -> Result<Value, String> {
    let data_dir = nexus_data_dir(&state);
    rpc_call(
        Some(&app),
        &data_dir,
        "profile.editor.deleteSpecialAction",
        Some(json!({
            "slot": slot.unwrap_or(0),
            "profile": profile.unwrap_or_default(),
            "name": name,
        })),
    )
}

#[tauri::command]
pub fn nexus_profile_editor_live_input(
    app: AppHandle,
    state: State<'_, AppState>,
    slot: Option<i32>,
) -> Result<Value, String> {
    if !is_sidecar_alive() {
        return Ok(json!({ "pressed": [] }));
    }
    let data_dir = nexus_data_dir(&state);
    rpc_call(
        Some(&app),
        &data_dir,
        "profile.editor.liveInput",
        Some(json!({ "slot": slot.unwrap_or(0) })),
    )
}

#[tauri::command]
pub fn nexus_profile_tuning_get(
    app: AppHandle,
    state: State<'_, AppState>,
    slot: Option<i32>,
    profile: Option<String>,
) -> Result<Value, String> {
    let data_dir = nexus_data_dir(&state);
    rpc_call(
        Some(&app),
        &data_dir,
        "profile.tuning.get",
        Some(json!({ "slot": slot.unwrap_or(0), "profile": profile.unwrap_or_default() })),
    )
}

#[tauri::command]
pub fn nexus_profile_tuning_set(
    app: AppHandle,
    state: State<'_, AppState>,
    slot: Option<i32>,
    tuning: Value,
) -> Result<Value, String> {
    let data_dir = nexus_data_dir(&state);
    rpc_call(
        Some(&app),
        &data_dir,
        "profile.tuning.set",
        Some(json!({ "slot": slot.unwrap_or(0), "tuning": tuning })),
    )
}

#[tauri::command]
pub fn nexus_nintendo_status(
    app: AppHandle,
    state: State<'_, AppState>,
    slot: Option<i32>,
    profile: Option<String>,
) -> Result<Value, String> {
    let data_dir = nexus_data_dir(&state);
    rpc_call(
        Some(&app),
        &data_dir,
        "nintendo.status",
        Some(json!({ "slot": slot.unwrap_or(0), "profile": profile.unwrap_or_default() })),
    )
}

#[tauri::command]
pub fn nexus_nintendo_set_config(
    app: AppHandle,
    state: State<'_, AppState>,
    slot: Option<i32>,
    config: Value,
) -> Result<Value, String> {
    let data_dir = nexus_data_dir(&state);
    rpc_call(
        Some(&app),
        &data_dir,
        "nintendo.setConfig",
        Some(json!({ "slot": slot.unwrap_or(0), "config": config })),
    )
}

#[tauri::command]
pub fn nexus_nintendo_joycon_link(
    app: AppHandle,
    state: State<'_, AppState>,
    preferred_id: i32,
    other_id: i32,
    is_original: bool,
) -> Result<Value, String> {
    let data_dir = nexus_data_dir(&state);
    rpc_call(
        Some(&app),
        &data_dir,
        "nintendo.joycon.link",
        Some(json!({
            "preferredId": preferred_id,
            "otherId": other_id,
            "isOriginal": is_original,
        })),
    )
}

#[tauri::command]
pub fn nexus_nintendo_joycon_unlink(
    app: AppHandle,
    state: State<'_, AppState>,
    slot: i32,
) -> Result<Value, String> {
    let data_dir = nexus_data_dir(&state);
    rpc_call(
        Some(&app),
        &data_dir,
        "nintendo.joycon.unlink",
        Some(json!({ "slot": slot })),
    )
}

#[tauri::command]
pub fn nexus_nintendo_switch2_pair_ble(
    app: AppHandle,
    state: State<'_, AppState>,
    candidate_id: i32,
) -> Result<Value, String> {
    let data_dir = nexus_data_dir(&state);
    rpc_call(
        Some(&app),
        &data_dir,
        "nintendo.switch2.pairBle",
        Some(json!({ "candidateId": candidate_id })),
    )
}

#[tauri::command]
pub fn nexus_nintendo_calibrate(
    app: AppHandle,
    state: State<'_, AppState>,
    slot: Option<i32>,
    target: String,
) -> Result<Value, String> {
    let data_dir = nexus_data_dir(&state);
    rpc_call(
        Some(&app),
        &data_dir,
        "nintendo.calibrate",
        Some(json!({ "slot": slot.unwrap_or(0), "target": target })),
    )
}

#[tauri::command]
pub fn nexus_network_status(
    app: AppHandle,
    state: State<'_, AppState>,
    slot: Option<i32>,
) -> Result<Value, String> {
    let data_dir = nexus_data_dir(&state);
    rpc_call(
        Some(&app),
        &data_dir,
        "network.status",
        Some(json!({ "slot": slot.unwrap_or(0) })),
    )
}

#[tauri::command]
pub fn nexus_network_set_config(
    app: AppHandle,
    state: State<'_, AppState>,
    slot: Option<i32>,
    config: Value,
) -> Result<Value, String> {
    let data_dir = nexus_data_dir(&state);
    rpc_call(
        Some(&app),
        &data_dir,
        "network.setConfig",
        Some(json!({ "slot": slot.unwrap_or(0), "config": config })),
    )
}

#[tauri::command]
pub fn nexus_network_open_game_bar(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Value, String> {
    let data_dir = nexus_data_dir(&state);
    rpc_call(Some(&app), &data_dir, "network.openGameBar", None)
}

// ── MDM-14: Lecturas en vivo, salud del mando, feedback, XInput, backups y logs ──

#[tauri::command]
pub fn nexus_diag_readings(
    app: AppHandle,
    state: State<'_, AppState>,
    slot: Option<i32>,
) -> Result<Value, String> {
    let data_dir = nexus_data_dir(&state);
    rpc_call(
        Some(&app),
        &data_dir,
        "diag.readings",
        Some(json!({ "slot": slot.unwrap_or(0) })),
    )
}

#[tauri::command]
pub fn nexus_diag_health_start(
    app: AppHandle,
    state: State<'_, AppState>,
    slot: Option<i32>,
) -> Result<Value, String> {
    let data_dir = nexus_data_dir(&state);
    rpc_call(
        Some(&app),
        &data_dir,
        "diag.health.start",
        Some(json!({ "slot": slot.unwrap_or(0) })),
    )
}

#[tauri::command]
pub fn nexus_diag_health_stop(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Value, String> {
    let data_dir = nexus_data_dir(&state);
    rpc_call(Some(&app), &data_dir, "diag.health.stop", None)
}

#[tauri::command]
pub fn nexus_diag_health_status(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Value, String> {
    let data_dir = nexus_data_dir(&state);
    rpc_call(Some(&app), &data_dir, "diag.health.status", None)
}

#[tauri::command]
pub fn nexus_diag_feedback_test(
    app: AppHandle,
    state: State<'_, AppState>,
    slot: Option<i32>,
    kind: String,
) -> Result<Value, String> {
    let data_dir = nexus_data_dir(&state);
    rpc_call(
        Some(&app),
        &data_dir,
        "diag.feedback.test",
        Some(json!({ "slot": slot.unwrap_or(0), "kind": kind })),
    )
}

#[tauri::command]
pub fn nexus_diag_xinput(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Value, String> {
    let data_dir = nexus_data_dir(&state);
    rpc_call(Some(&app), &data_dir, "diag.xinput", None)
}

#[tauri::command]
pub fn nexus_diag_logs_get(
    app: AppHandle,
    state: State<'_, AppState>,
    query: Option<String>,
    warnings_only: Option<bool>,
    show_diagnostics: Option<bool>,
    max_entries: Option<i32>,
) -> Result<Value, String> {
    let data_dir = nexus_data_dir(&state);
    rpc_call(
        Some(&app),
        &data_dir,
        "diag.logs.get",
        Some(json!({
            "query": query.unwrap_or_default(),
            "warningsOnly": warnings_only.unwrap_or(false),
            "showDiagnostics": show_diagnostics.unwrap_or(false),
            "maxEntries": max_entries.unwrap_or(200),
        })),
    )
}

#[tauri::command]
pub fn nexus_diag_logs_clear(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Value, String> {
    let data_dir = nexus_data_dir(&state);
    rpc_call(Some(&app), &data_dir, "diag.logs.clear", None)
}

#[tauri::command]
pub fn nexus_diag_backups_list(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Value, String> {
    let data_dir = nexus_data_dir(&state);
    rpc_call(Some(&app), &data_dir, "diag.backups.list", None)
}

#[tauri::command]
pub fn nexus_diag_backups_create(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Value, String> {
    let data_dir = nexus_data_dir(&state);
    rpc_call(Some(&app), &data_dir, "diag.backups.create", None)
}

#[tauri::command]
pub fn nexus_diag_backups_restore(
    app: AppHandle,
    state: State<'_, AppState>,
    file_name: String,
) -> Result<Value, String> {
    let data_dir = nexus_data_dir(&state);
    rpc_call(
        Some(&app),
        &data_dir,
        "diag.backups.restore",
        Some(json!({ "fileName": file_name })),
    )
}

#[tauri::command]
pub fn nexus_diag_reset_queue(
    app: AppHandle,
    state: State<'_, AppState>,
    scope: String,
    profile: Option<String>,
) -> Result<Value, String> {
    let data_dir = nexus_data_dir(&state);
    rpc_call(
        Some(&app),
        &data_dir,
        "diag.reset.queue",
        Some(json!({ "scope": scope, "profile": profile.unwrap_or_default() })),
    )
}

#[tauri::command]
pub fn nexus_diag_export_zip(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Value, String> {
    let data_dir = nexus_data_dir(&state);
    rpc_call(Some(&app), &data_dir, "diag.exportZip", None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidecar_ipc_roundtrip_if_built() {
        let Some(bin) = find_sidecar_binary(None) else {
            // Si aún no se ha compilado el sidecar C#, la prueba de integración se omite sin fallar.
            return;
        };
        let tmp = std::env::temp_dir().join(format!("visor-nexus-rust-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let mut sc = spawn_sidecar(bin, tmp.clone(), None).expect("spawn VisorNexusEngine");
        {
            let mut ch = sc.rpc.lock().unwrap();
            let pong = ch.call("ping", None).expect("ping");
            assert_eq!(pong.get("pong").and_then(Value::as_bool), Some(true));
            assert_eq!(
                pong.get("engineVersion").and_then(Value::as_str),
                Some("1.0.2")
            );

            let profiles = ch.call("profiles.list", None).expect("profiles.list");
            assert!(profiles.as_array().map(|a| !a.is_empty()).unwrap_or(false));

            let setup = ch
                .call("setup.status", Some(json!({ "tryStartServer": false })))
                .expect("setup.status");
            assert!(setup.get("setupLogPath").and_then(Value::as_str).is_some());
            assert!(setup.get("citrixConflict").and_then(Value::as_bool).is_some());

            let log = ch
                .call("setup.readLog", Some(json!({ "maxLines": 20 })))
                .expect("setup.readLog");
            assert!(log.get("path").and_then(Value::as_str).is_some());

            let native_st = ch.call("native.status", None).expect("native.status");
            assert_eq!(native_st.get("active").and_then(Value::as_bool), Some(false));
            assert_eq!(native_st.get("mode").and_then(Value::as_str), Some("idle"));

            let entered = ch
                .call(
                    "native.enter",
                    Some(json!({
                        "gameId": "steam:2651280",
                        "gameName": "Marvel's Spider-Man 2",
                        "mode": "native",
                        "btPolicy": "nativeOnly"
                    })),
                )
                .expect("native.enter");
            assert_eq!(entered.get("active").and_then(Value::as_bool), Some(true));
            assert_eq!(entered.get("mode").and_then(Value::as_str), Some("native"));
            assert!(tmp.join("nexus-native-restore.json").is_file());

            let exited = ch
                .call("native.exit", Some(json!({ "force": false })))
                .expect("native.exit");
            assert_eq!(exited.get("active").and_then(Value::as_bool), Some(false));
            assert!(!tmp.join("nexus-native-restore.json").is_file());

            // MDM-13: Network servers & integrations roundtrip
            let net = ch
                .call("network.status", Some(json!({ "slot": 0 })))
                .expect("network.status");
            assert!(net.get("config").is_some());
            let mut net_cfg = net.get("config").cloned().unwrap();
            net_cfg["dsuPort"] = json!(26761);
            net_cfg["dsxPort"] = json!(6970);
            net_cfg["dsuSmoothingEnabled"] = json!(true);
            let net_saved = ch
                .call("network.setConfig", Some(json!({ "slot": 0, "config": net_cfg })))
                .expect("network.setConfig");
            assert_eq!(
                net_saved.pointer("/config/dsuPort").and_then(Value::as_i64),
                Some(26761)
            );
            assert_eq!(
                net_saved.pointer("/config/dsxPort").and_then(Value::as_i64),
                Some(6970)
            );

            // MDM-14: Readings, Health, XInput, Backups, Logs & Diagnostics ZIP
            let readings = ch
                .call("diag.readings", Some(json!({ "slot": 0 })))
                .expect("diag.readings");
            assert_eq!(readings.get("slot").and_then(Value::as_i64), Some(0));

            let xinput = ch.call("diag.xinput", None).expect("diag.xinput");
            assert_eq!(xinput.as_array().map(|a| a.len()), Some(4));

            let h_start = ch
                .call("diag.health.start", Some(json!({ "slot": 0 })))
                .expect("diag.health.start");
            assert_eq!(h_start.get("running").and_then(Value::as_bool), Some(true));
            let h_stop = ch.call("diag.health.stop", None).expect("diag.health.stop");
            assert_eq!(h_stop.get("running").and_then(Value::as_bool), Some(false));

            let bk = ch.call("diag.backups.create", None).expect("diag.backups.create");
            assert_eq!(bk.get("ok").and_then(Value::as_bool), Some(true));
            let bk_list = ch.call("diag.backups.list", None).expect("diag.backups.list");
            assert!(bk_list
                .get("items")
                .and_then(Value::as_array)
                .map(|a| !a.is_empty())
                .unwrap_or(false));

            let diag_zip = ch.call("diag.exportZip", None).expect("diag.exportZip");
            assert_eq!(diag_zip.get("ok").and_then(Value::as_bool), Some(true));
            let zip_path = diag_zip.get("path").and_then(Value::as_str).unwrap_or("");
            assert!(std::path::Path::new(zip_path).is_file());

            let _ = ch
                .call("diag.logs.get", Some(json!({ "maxEntries": 50 })))
                .expect("diag.logs.get");

            let _ = ch.call("engine.shutdown", None);
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if let Ok(Some(status)) = sc.child.try_wait() {
                assert!(status.success(), "sidecar exited with {status}");
                let _ = std::fs::remove_dir_all(&tmp);
                return;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        let _ = sc.child.kill();
        let _ = std::fs::remove_dir_all(&tmp);
        panic!("sidecar did not exit cleanly after engine.shutdown");
    }

    #[test]
    fn sidecar_event_pipe_push_and_error_resilience() {
        let Some(bin) = find_sidecar_binary(None) else {
            return;
        };
        let tmp = std::env::temp_dir().join(format!("visor-nexus-evt-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let mut sc = spawn_sidecar(bin, tmp.clone(), None).expect("spawn VisorNexusEngine");

        // 1. Esperar conexión del canal de eventos push (-evt) y verificar entrega real C# -> Rust.
        let deadline = Instant::now() + Duration::from_secs(3);
        while !sc.evt_connected.load(Ordering::Acquire) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(sc.evt_connected.load(Ordering::Acquire), "event pipe (-evt) did not connect");

        let (tx, rx) = std::sync::mpsc::channel::<String>();
        *sc.probe_tx.lock().unwrap() = Some(tx);
        {
            let mut ch = sc.rpc.lock().unwrap();
            let res = ch
                .call("ipc.probeEvent", Some(json!({ "token": "mdm4-push-ok" })))
                .expect("ipc.probeEvent");
            assert_eq!(res.get("emitted").and_then(Value::as_bool), Some(true));
        }
        let got = rx
            .recv_timeout(Duration::from_secs(2))
            .expect("did not receive ipc-probe over -evt pipe");
        assert_eq!(got, "mdm4-push-ok");
        *sc.probe_tx.lock().unwrap() = None;

        // 2. Método desconocido -> error -32601 sin tumbar el sidecar.
        {
            let mut ch = sc.rpc.lock().unwrap();
            let err = ch.call("metodo.inexistente", None).unwrap_err();
            assert!(err.contains("-32601"), "expected -32601, got: {err}");

            // 3. JSON malformado directo por el pipe -> error -32700 sin tumbar el sidecar.
            ch.writer.write_all(b"{json roto\n").unwrap();
            ch.writer.flush().unwrap();
            let mut raw = String::new();
            ch.reader.read_line(&mut raw).unwrap();
            assert!(raw.contains("-32700"), "expected -32700 parse error, got: {raw}");

            // 4. El sidecar sigue respondiendo a ping con normalidad.
            let pong = ch.call("ping", None).expect("ping after errors");
            assert_eq!(pong.get("pong").and_then(Value::as_bool), Some(true));
        }

        assert!(stop_sidecar_process(&mut sc), "clean shutdown failed");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn sidecar_crash_recovery_and_native_checkpoint() {
        let Some(bin) = find_sidecar_binary(None) else {
            return;
        };
        let tmp = std::env::temp_dir().join(format!("visor-nexus-crash-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);

        // 1. Arrancar, entrar en modo nativo (crea checkpoint) y matar el proceso bruscamente.
        let mut sc1 = spawn_sidecar(bin.clone(), tmp.clone(), None).expect("spawn #1");
        let pid1 = sc1.child.id();
        {
            let mut ch = sc1.rpc.lock().unwrap();
            let entered = ch
                .call(
                    "native.enter",
                    Some(json!({
                        "gameId": "steam:crash-test",
                        "gameName": "Crash Test",
                        "mode": "native",
                        "btPolicy": "nativeOnly"
                    })),
                )
                .expect("native.enter");
            assert_eq!(entered.get("active").and_then(Value::as_bool), Some(true));
        }
        assert!(tmp.join("nexus-native-restore.json").is_file());

        // Simular caída abrupta del sidecar.
        sc1.expected_shutdown.store(true, Ordering::Release);
        let _ = sc1.child.kill();
        let _ = sc1.child.wait();
        drop(sc1);

        // 2. Relanzar sidecar fresco sobre el mismo data_dir y recuperar checkpoint pendiente.
        let mut sc2 = spawn_sidecar(bin, tmp.clone(), None).expect("spawn #2 after crash");
        let pid2 = sc2.child.id();
        assert_ne!(pid1, pid2, "respawned sidecar should have a new PID");
        {
            let mut ch = sc2.rpc.lock().unwrap();
            let rec = ch.call("native.recover", None).expect("native.recover");
            assert_eq!(rec.get("recoveredPending").and_then(Value::as_bool), Some(true));
            assert!(!tmp.join("nexus-native-restore.json").is_file());
        }

        assert!(stop_sidecar_process(&mut sc2), "clean shutdown after recovery failed");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[cfg(windows)]
    #[test]
    fn sidecar_job_object_prevents_orphans() {
        let Some(bin) = find_sidecar_binary(None) else {
            return;
        };
        let tmp = std::env::temp_dir().join(format!("visor-nexus-job-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);

        let mut sc = spawn_sidecar(bin, tmp.clone(), None).expect("spawn for job test");
        assert!(sc._job.is_some(), "Windows Job Object should be attached");
        sc.expected_shutdown.store(true, Ordering::Release);

        // Cerrar el handle del Job Object simula la muerte repentina de Visor:
        // Windows debe terminar VisorNexusEngine.exe automáticamente (cero huérfanos).
        drop(sc._job.take());

        let deadline = Instant::now() + Duration::from_secs(3);
        let mut exited = false;
        while Instant::now() < deadline {
            if let Ok(Some(_)) = sc.child.try_wait() {
                exited = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        if !exited {
            let _ = sc.child.kill();
            let _ = sc.child.wait();
        }
        let _ = std::fs::remove_dir_all(&tmp);
        assert!(exited, "Job Object did not terminate sidecar on close");
    }

    #[test]
    fn lightbar_config_empty_json_matches_unified_defaults() {
        let cfg: NexusLightbarConfig = serde_json::from_str("{}").expect("deserialize empty json");
        assert_eq!(cfg.mode, "harmony");
        assert_eq!(cfg.context, "home");
        assert_eq!((cfg.r, cfg.g, cfg.b), (0, 168, 255));
        assert!((cfg.speed - 1.0).abs() < f64::EPSILON);
        assert_eq!(cfg.brightness, 100);
        assert_eq!(cfg.harmony_spread, "balanced");
        assert_eq!(cfg.reactive_color_source, "atmos");
        assert_eq!(cfg.audio_color_source, "atmos");
        assert_eq!(cfg.input_accent_rgb, NexusLightbarRgb { r: 255, g: 60, b: 30 });
        assert!(cfg.macro_smooth);
        assert_eq!(cfg.macro_steps.len(), 3);
        assert_eq!(cfg.white_warmth, 0);
        assert_eq!(cfg.player_led_mode, "profile");
        assert_eq!(cfg.player_led_brightness, "auto");
        assert_eq!(cfg.mute_led_mode, "visor");
        assert_eq!(cfg.home_led_mode, "visor");
        assert_eq!(cfg.multi_pad_policy, "sync");
        assert!(!cfg.photosensitive_safe);
        assert!(cfg.visor_window_open);
        assert!(!cfg.night_mode.enabled);
        assert_eq!(cfg.night_mode.max_brightness, 25);
        assert!(cfg.flashes.recording);
        assert!(cfg.flashes.allow_over_passthru);
        assert!(!cfg.sync_out.enabled);
        assert_eq!(cfg.sync_out.open_rgb_port, 6742);
        assert_eq!(cfg.sync_out.wled_udp_port, 21324);
        assert_eq!(cfg, NexusLightbarConfig::default());
    }

    #[test]
    fn lightbar_config_persistence_roundtrip() {
        let tmp = std::env::temp_dir().join(format!("visor-lightbar-persist-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);

        let mut cfg = NexusLightbarConfig::default();
        cfg.mode = "solid".to_string();
        cfg.r = 220;
        cfg.g = 40;
        cfg.b = 80;
        cfg.brightness = 65;
        cfg.white_warmth = 12;
        cfg.photosensitive_safe = true;
        cfg.night_mode.enabled = true;
        cfg.night_mode.max_brightness = 20;

        save_persisted_lightbar_config(&tmp, &cfg);
        let loaded = load_persisted_lightbar_config(&tmp);
        let _ = std::fs::remove_dir_all(&tmp);

        assert_eq!(loaded, cfg);
    }
}
