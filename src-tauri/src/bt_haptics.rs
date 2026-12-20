//! Transporte Bluetooth HID `0x32` nativo para DualSense / DualSense Edge en Windows
//! (Modo nativo sin `VisorNexusEngine`).
//!
//! Regla de convivencia estricta: si `VisorNexusEngine` está en marcha, este módulo NO abre
//! escritura HID para evitar colisiones con el canal `0x36` del sidecar.

use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use visor_haptics::{preset_config, HapticsConfig};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BtHapticsStatus {
    pub running: bool,
    pub blocked_by_nexus: bool,
    pub target_pid: u32,
    pub preset_id: u32,
    pub packets_sent: u32,
    pub packets_skipped_dtx: u32,
    pub write_stalls: u32,
    pub last_error: Option<String>,
}

struct ActiveRunner {
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
    target_pid: u32,
    preset_id: u32,
    packets_sent: Arc<AtomicU32>,
    packets_skipped: Arc<AtomicU32>,
    write_stalls: Arc<AtomicU32>,
    last_error: Arc<Mutex<Option<String>>>,
}

static RUNNER: Mutex<Option<ActiveRunner>> = Mutex::new(None);

#[cfg(windows)]
mod win {
    use std::collections::VecDeque;
    use std::f64::consts::TAU;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};
    use visor_haptics::bt_protocol::{
        build_arm_report_31, build_haptics_report_32, pacer_target_ticks, DUALSENSE_EDGE_PID,
        DUALSENSE_PID, DUALSENSE_VID, WIN_BT_OUTPUT_REPORT_LEN,
    };
    use visor_haptics::{DtxAction, HapticsConfig, HapticsEngine, BLOCK_48K, PACKET_BYTES};
    use wasapi::{
        initialize_mta, AudioClient, DeviceEnumerator, Direction, SampleType, StreamMode,
        WaveFormat,
    };
    use windows::core::PCWSTR;
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        CM_Get_Device_Interface_ListW, CM_Get_Device_Interface_List_SizeW,
        CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CR_SUCCESS,
    };
    use windows::Win32::Devices::HumanInterfaceDevice::{
        HidD_FreePreparsedData, HidD_GetAttributes, HidD_GetFeature, HidD_GetHidGuid,
        HidD_GetPreparsedData, HidP_GetCaps, HIDD_ATTRIBUTES, HIDP_CAPS, HIDP_STATUS_SUCCESS,
        PHIDP_PREPARSED_DATA,
    };
    use windows::Win32::Foundation::{
        CloseHandle, ERROR_IO_PENDING, GENERIC_READ, GENERIC_WRITE, HANDLE, WAIT_OBJECT_0,
    };
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, WriteFile, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE,
        OPEN_EXISTING,
    };
    use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
    use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
    use windows::Win32::System::Threading::{
        CreateEventW, CreateWaitableTimerExW, SetWaitableTimerEx, WaitForSingleObject,
        CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS,
    };

    struct BtDualSense {
        handle: HANDLE,
        out_len: usize,
        feat_len: usize,
        write_event: HANDLE,
        seq4: u8,
        pkt_counter: u8,
        queue_depth: u8,
    }

    impl Drop for BtDualSense {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.write_event);
                let _ = CloseHandle(self.handle);
            }
        }
    }

    impl BtDualSense {
        fn open_first() -> Result<Self, String> {
            unsafe {
                let guid = HidD_GetHidGuid();
                let mut len = 0u32;
                if CM_Get_Device_Interface_List_SizeW(
                    &mut len,
                    &guid,
                    PCWSTR::null(),
                    CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
                ) != CR_SUCCESS
                    || len < 2
                {
                    return Err("No se encontraron interfaces HID.".into());
                }
                let mut buf = vec![0u16; len as usize];
                if CM_Get_Device_Interface_ListW(
                    &guid,
                    PCWSTR::null(),
                    &mut buf,
                    CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
                ) != CR_SUCCESS
                {
                    return Err("No se pudo enumerar HID.".into());
                }

                for slice in buf.split(|c| *c == 0).filter(|p| !p.is_empty()) {
                    let mut wide = slice.to_vec();
                    wide.push(0);
                    let Ok(h) = CreateFileW(
                        PCWSTR(wide.as_ptr()),
                        (GENERIC_READ | GENERIC_WRITE).0,
                        FILE_SHARE_READ | FILE_SHARE_WRITE,
                        None,
                        OPEN_EXISTING,
                        FILE_FLAG_OVERLAPPED,
                        None,
                    ) else {
                        continue;
                    };

                    let mut attr = HIDD_ATTRIBUTES {
                        Size: std::mem::size_of::<HIDD_ATTRIBUTES>() as u32,
                        ..Default::default()
                    };
                    if !HidD_GetAttributes(h, &mut attr)
                        || attr.VendorID != DUALSENSE_VID
                        || (attr.ProductID != DUALSENSE_PID
                            && attr.ProductID != DUALSENSE_EDGE_PID)
                    {
                        let _ = CloseHandle(h);
                        continue;
                    }

                    let mut preparsed = PHIDP_PREPARSED_DATA::default();
                    let mut caps = HIDP_CAPS::default();
                    let is_bt = if HidD_GetPreparsedData(h, &mut preparsed) {
                        let ok = HidP_GetCaps(preparsed, &mut caps) == HIDP_STATUS_SUCCESS;
                        let _ = HidD_FreePreparsedData(preparsed);
                        ok && caps.InputReportByteLength >= 78 && caps.OutputReportByteLength >= 78
                    } else {
                        false
                    };

                    if !is_bt {
                        let _ = CloseHandle(h);
                        continue;
                    }

                    let write_event = CreateEventW(None, true, false, PCWSTR::null())
                        .map_err(|e| format!("CreateEventW: {e}"))?;

                    let mut dev = Self {
                        handle: h,
                        out_len: (caps.OutputReportByteLength as usize)
                            .max(WIN_BT_OUTPUT_REPORT_LEN),
                        feat_len: (caps.FeatureReportByteLength as usize).max(64),
                        write_event,
                        seq4: 0,
                        pkt_counter: 0,
                        queue_depth: 0x10,
                    };
                    dev.handshake_and_arm()?;
                    return Ok(dev);
                }
            }
            Err("No se encontró ningún DualSense conectado por Bluetooth.".into())
        }

        /// Handshake obligatorio Feature Report `0x05` + Armado Report `0x31`.
        fn handshake_and_arm(&mut self) -> Result<(), String> {
            unsafe {
                let mut feat = vec![0u8; self.feat_len];
                feat[0] = 0x05;
                if !HidD_GetFeature(self.handle, feat.as_mut_ptr() as *mut _, feat.len() as u32) {
                    return Err("Falló handshake Feature Report 0x05.".into());
                }
            }
            let mut r31 = vec![0u8; self.out_len];
            build_arm_report_31(&mut r31, self.seq4);
            self.seq4 = self.seq4.wrapping_add(1) & 0x0F;
            self.write_overlapped(&r31, 15)?;
            Ok(())
        }

        fn send_haptics_32(&mut self, pcm: &[i8; PACKET_BYTES]) -> Result<(), String> {
            let mut r32 = vec![0u8; self.out_len];
            build_haptics_report_32(
                &mut r32,
                self.seq4,
                self.pkt_counter,
                self.queue_depth,
                pcm,
            );
            self.seq4 = self.seq4.wrapping_add(1) & 0x0F;
            self.pkt_counter = self.pkt_counter.wrapping_add(1);
            self.write_overlapped(&r32, 8)
        }

        /// Escritura `OVERLAPPED` con timeout anti-congestión (`CancelIoEx` si vence).
        fn write_overlapped(&self, data: &[u8], timeout_ms: u32) -> Result<(), String> {
            unsafe {
                let mut ov = OVERLAPPED {
                    hEvent: self.write_event,
                    ..Default::default()
                };
                let mut written = 0u32;
                let res = WriteFile(self.handle, Some(data), Some(&mut written), Some(&mut ov));
                if let Err(e) = res {
                    if e.code() != ERROR_IO_PENDING.to_hresult() {
                        return Err(format!("WriteFile HID BT: {e}"));
                    }
                    let wait = WaitForSingleObject(self.write_event, timeout_ms);
                    if wait != WAIT_OBJECT_0 {
                        let _ = CancelIoEx(self.handle, Some(&ov));
                        return Err("stall".into());
                    }
                    GetOverlappedResult(self.handle, &ov, &mut written, false)
                        .map_err(|err| format!("GetOverlappedResult: {err}"))?;
                }
                Ok(())
            }
        }
    }

    struct HighResTimer(HANDLE);
    impl HighResTimer {
        fn new() -> Result<Self, String> {
            unsafe {
                let h = CreateWaitableTimerExW(
                    None,
                    PCWSTR::null(),
                    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                    TIMER_ALL_ACCESS.0,
                )
                .map_err(|e| format!("CreateWaitableTimerExW: {e}"))?;
                Ok(Self(h))
            }
        }

        fn wait_until_ticks(&self, target: i64, freq: i64) {
            unsafe {
                let mut now = 0i64;
                let _ = QueryPerformanceCounter(&mut now);
                let rem = target - now;
                let spin_margin = (freq * 400) / 1_000_000;
                if rem > spin_margin {
                    let due = -(((rem - spin_margin) as i128 * 10_000_000i128) / freq as i128)
                        as i64;
                    let _ = SetWaitableTimerEx(self.0, &due, 0, None, None, None, 0);
                    let _ = WaitForSingleObject(self.0, 50);
                }
                loop {
                    let _ = QueryPerformanceCounter(&mut now);
                    if now >= target {
                        break;
                    }
                    std::hint::spin_loop();
                }
            }
        }
    }
    impl Drop for HighResTimer {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }

    fn qpc_now() -> i64 {
        let mut t = 0i64;
        unsafe {
            let _ = QueryPerformanceCounter(&mut t);
        }
        t
    }

    fn qpc_freq() -> i64 {
        let mut f = 1i64;
        unsafe {
            let _ = QueryPerformanceFrequency(&mut f);
        }
        f.max(1)
    }

    /// Patrón de prueba directo por Bluetooth `0x32` (L 150 Hz -> R 150 Hz -> barrido 45..250 Hz).
    pub fn run_test_pattern() -> Result<(), String> {
        let mut dev = BtDualSense::open_first()?;
        let timer = HighResTimer::new()?;
        let freq = qpc_freq();
        let t0 = qpc_now();

        // 150 paquetes ~= 1.6 s (50 izq, 50 der, 50 barrido)
        let mut phase = 0.0_f64;
        for pkt_idx in 1u64..=150 {
            let target = pacer_target_ticks(t0, pkt_idx, freq);
            timer.wait_until_ticks(target, freq);

            let mut pcm = [0i8; PACKET_BYTES];
            let f_hz = if pkt_idx <= 100 {
                150.0
            } else {
                45.0 + ((pkt_idx - 100) as f64 / 50.0) * 205.0
            };
            for k in 0..32 {
                let s = (0.45 * phase.sin() * 127.0).round().clamp(-127.0, 127.0) as i8;
                phase += TAU * f_hz / 3000.0;
                if pkt_idx <= 50 {
                    pcm[k * 2] = s;
                } else if pkt_idx <= 100 {
                    pcm[k * 2 + 1] = s;
                } else {
                    pcm[k * 2] = s;
                    pcm[k * 2 + 1] = s;
                }
            }
            let _ = dev.send_haptics_32(&pcm);
        }
        // 2 paquetes zero-flush al acabar
        let zeros = [0i8; PACKET_BYTES];
        for extra in 151u64..=152 {
            timer.wait_until_ticks(pacer_target_ticks(t0, extra, freq), freq);
            let _ = dev.send_haptics_32(&zeros);
        }
        Ok(())
    }

    /// Hilo principal de streaming nativo WASAPI Process Loopback -> DSP Rust -> BT HID `0x32`.
    pub fn run_loop(
        target_pid: u32,
        cfg: HapticsConfig,
        stop: Arc<AtomicBool>,
        packets_sent: Arc<AtomicU32>,
        packets_skipped: Arc<AtomicU32>,
        write_stalls: Arc<AtomicU32>,
        last_error: Arc<Mutex<Option<String>>>,
    ) {
        let _ = initialize_mta();
        let set_err = |msg: String| {
            if let Ok(mut g) = last_error.lock() {
                *g = Some(msg);
            }
        };

        let mut dev = match BtDualSense::open_first() {
            Ok(d) => d,
            Err(e) => {
                set_err(e);
                return;
            }
        };
        let timer = match HighResTimer::new() {
            Ok(t) => t,
            Err(e) => {
                set_err(e);
                return;
            }
        };

        let fmt = WaveFormat::new(32, 32, &SampleType::Float, 48_000, 2, None);
        let mode = StreamMode::EventsShared {
            autoconvert: true,
            buffer_duration_hns: 100_000, // 10 ms
        };

        let mut client: Option<AudioClient> = if target_pid != 0 {
            AudioClient::new_application_loopback_client(target_pid, true)
                .and_then(|mut c| {
                    c.initialize_client(&fmt, &Direction::Capture, &mode)?;
                    Ok(c)
                })
                .ok()
        } else {
            None
        };
        if client.is_none() {
            client = match DeviceEnumerator::new()
                .and_then(|en| en.get_default_device(&Direction::Render))
                .and_then(|d| d.get_iaudioclient())
                .and_then(|mut c| {
                    c.initialize_client(&fmt, &Direction::Capture, &mode)?;
                    Ok(c)
                }) {
                Ok(c) => Some(c),
                Err(e) => {
                    set_err(format!("WASAPI captura: {e}"));
                    return;
                }
            };
        }
        let client = client.unwrap();
        let cap = match client.get_audiocaptureclient() {
            Ok(c) => c,
            Err(e) => {
                set_err(format!("WASAPI capture client: {e}"));
                return;
            }
        };
        if let Err(e) = client.start_stream() {
            set_err(format!("WASAPI start: {e}"));
            return;
        }

        let mut engine = HapticsEngine::new(cfg);
        let mut raw_bytes: VecDeque<u8> = VecDeque::with_capacity(48_000 * 8);
        let mut in_l = [0.0_f32; BLOCK_48K];
        let mut in_r = [0.0_f32; BLOCK_48K];
        let mut pcm_out = [0i8; PACKET_BYTES];

        let freq = qpc_freq();
        let mut t0 = qpc_now();
        let mut pkt_idx = 0u64;
        let mut recent_stalls = 0u32;

        while !stop.load(Ordering::Relaxed) {
            // Si VisorNexusEngine arranca mientras corremos, cedemos inmediatamente el mando.
            if crate::nexus::is_sidecar_running() {
                set_err("Pausado automáticamente: VisorNexusEngine tomó el control del mando.".into());
                break;
            }

            pkt_idx += 1;
            let target = pacer_target_ticks(t0, pkt_idx, freq);
            timer.wait_until_ticks(target, freq);

            // Re-anclaje Freshness-First si el SO congeló el hilo > 35 ms
            let now = qpc_now();
            if now - target > (freq * 35) / 1000 {
                t0 = now;
                pkt_idx = 0;
                raw_bytes.clear();
            }

            // Drenar lo disponible de WASAPI sin bloquear
            while let Ok(Some(frames)) = cap.get_next_packet_size() {
                if frames == 0 {
                    break;
                }
                if cap.read_from_device_to_deque(&mut raw_bytes).is_err() {
                    break;
                }
            }

            // Política Freshness-First: si se acumulan > 4 bloques (~42 ms), descartar lo viejo
            let block_bytes = BLOCK_48K * 8; // 2 canales * f32 (4 bytes)
            while raw_bytes.len() > block_bytes * 4 {
                raw_bytes.drain(..block_bytes);
            }

            if raw_bytes.len() >= block_bytes {
                for i in 0..BLOCK_48K {
                    let fl = f32::from_le_bytes([
                        raw_bytes.pop_front().unwrap_or(0),
                        raw_bytes.pop_front().unwrap_or(0),
                        raw_bytes.pop_front().unwrap_or(0),
                        raw_bytes.pop_front().unwrap_or(0),
                    ]);
                    let fr = f32::from_le_bytes([
                        raw_bytes.pop_front().unwrap_or(0),
                        raw_bytes.pop_front().unwrap_or(0),
                        raw_bytes.pop_front().unwrap_or(0),
                        raw_bytes.pop_front().unwrap_or(0),
                    ]);
                    in_l[i] = fl;
                    in_r[i] = fr;
                }
            } else {
                in_l.fill(0.0);
                in_r.fill(0.0);
            }

            let action = engine.process_block_48k(&in_l, &in_r, None, &mut pcm_out);
            match action {
                DtxAction::Idle => {
                    packets_skipped.fetch_add(1, Ordering::Relaxed);
                }
                DtxAction::SendAudio | DtxAction::SendZeroFlush => {
                    match dev.send_haptics_32(&pcm_out) {
                        Ok(()) => {
                            packets_sent.fetch_add(1, Ordering::Relaxed);
                        }
                        Err(e) if e == "stall" => {
                            write_stalls.fetch_add(1, Ordering::Relaxed);
                            recent_stalls += 1;
                            if recent_stalls >= 3 && dev.queue_depth < 0x30 {
                                dev.queue_depth = (dev.queue_depth + 0x10).min(0x30);
                                recent_stalls = 0;
                            }
                        }
                        Err(e) => {
                            set_err(e);
                            break;
                        }
                    }
                }
            }
        }

        // Zero-flush final al parar
        let zeros = [0i8; PACKET_BYTES];
        let _ = dev.send_haptics_32(&zeros);
        let _ = client.stop_stream();
    }
}

#[cfg(not(windows))]
mod win {
    use std::sync::atomic::{AtomicBool, AtomicU32};
    use std::sync::{Arc, Mutex};
    use visor_haptics::HapticsConfig;

    pub fn run_test_pattern() -> Result<(), String> {
        Err("Solo disponible en Windows.".into())
    }

    pub fn run_loop(
        _target_pid: u32,
        _cfg: HapticsConfig,
        _stop: Arc<AtomicBool>,
        _packets_sent: Arc<AtomicU32>,
        _packets_skipped: Arc<AtomicU32>,
        _write_stalls: Arc<AtomicU32>,
        last_error: Arc<Mutex<Option<String>>>,
    ) {
        if let Ok(mut g) = last_error.lock() {
            *g = Some("Solo disponible en Windows.".into());
        }
    }
}

pub fn stop_internal() {
    let mut guard = RUNNER.lock().unwrap();
    if let Some(mut r) = guard.take() {
        r.stop.store(true, Ordering::SeqCst);
        if let Some(j) = r.join.take() {
            let _ = j.join();
        }
    }
}

#[tauri::command]
pub fn bt_haptics_status() -> BtHapticsStatus {
    let blocked = crate::nexus::is_sidecar_running();
    let guard = RUNNER.lock().unwrap();
    if let Some(r) = guard.as_ref() {
        BtHapticsStatus {
            running: !r.stop.load(Ordering::Relaxed),
            blocked_by_nexus: blocked,
            target_pid: r.target_pid,
            preset_id: r.preset_id,
            packets_sent: r.packets_sent.load(Ordering::Relaxed),
            packets_skipped_dtx: r.packets_skipped.load(Ordering::Relaxed),
            write_stalls: r.write_stalls.load(Ordering::Relaxed),
            last_error: r.last_error.lock().ok().and_then(|g| g.clone()),
        }
    } else {
        BtHapticsStatus {
            running: false,
            blocked_by_nexus: blocked,
            target_pid: 0,
            preset_id: 0,
            packets_sent: 0,
            packets_skipped_dtx: 0,
            write_stalls: 0,
            last_error: None,
        }
    }
}

#[tauri::command]
pub fn bt_haptics_start(target_pid: Option<u32>, preset_id: Option<u32>) -> Result<BtHapticsStatus, String> {
    if crate::nexus::is_sidecar_running() {
        return Err(
            "VisorNexusEngine ya está gestionando el DualSense (usa Audio-a-Háptica HD desde Nexus para evitar choques HID)."
                .into(),
        );
    }
    stop_internal();

    let pid = target_pid.unwrap_or(0);
    let preset = preset_id.unwrap_or(0);
    let mut cfg: HapticsConfig = preset_config(preset);
    cfg.rumble_mix = 0.0; // En modo nativo sin Nexus no interceptamos rumble del juego.

    let stop = Arc::new(AtomicBool::new(false));
    let packets_sent = Arc::new(AtomicU32::new(0));
    let packets_skipped = Arc::new(AtomicU32::new(0));
    let write_stalls = Arc::new(AtomicU32::new(0));
    let last_error = Arc::new(Mutex::new(None));

    let s2 = stop.clone();
    let ps2 = packets_sent.clone();
    let psk2 = packets_skipped.clone();
    let ws2 = write_stalls.clone();
    let err2 = last_error.clone();

    let join = std::thread::Builder::new()
        .name("bt-haptics-native".into())
        .spawn(move || win::run_loop(pid, cfg, s2, ps2, psk2, ws2, err2))
        .map_err(|e| format!("No se pudo lanzar el hilo de háptica BT: {e}"))?;

    *RUNNER.lock().unwrap() = Some(ActiveRunner {
        stop,
        join: Some(join),
        target_pid: pid,
        preset_id: preset,
        packets_sent,
        packets_skipped,
        write_stalls,
        last_error,
    });

    Ok(bt_haptics_status())
}

#[tauri::command]
pub fn bt_haptics_stop() -> BtHapticsStatus {
    stop_internal();
    bt_haptics_status()
}

#[tauri::command]
pub fn bt_haptics_test_pattern() -> Result<(), String> {
    if crate::nexus::is_sidecar_running() {
        return Err(
            "VisorNexusEngine está activo: usa el botón «Probar háptica (3 s)» de Nexus."
                .into(),
        );
    }
    stop_internal();
    std::thread::Builder::new()
        .name("bt-haptics-test".into())
        .spawn(|| {
            let _ = win::run_test_pattern();
        })
        .map_err(|e| format!("No se pudo lanzar el test BT: {e}"))?;
    Ok(())
}
