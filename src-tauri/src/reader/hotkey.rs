//! Atajo global de la tecla `T` para la pantalla de traducción visual v2 (tanto en modo 1 pantalla como 2 pantallas).
//! - Solo intercepta cuando la ventana en primer plano es la novela activa, `VisorMagpie` o `reader-overlay` (sin inputs activos).
//! - Con el gráfico cerrado: pulsar `T` abre inmediatamente (`open`).
//! - Con el gráfico abierto:
//!   * Pulsación corta (< 240 ms) → cierra y vuelve al juego (`close`).
//!   * Mantener pulsada (>= 240 ms) → abre Pantalla 2 Verbos (`holdStart`) y al soltar vuelve a Mapa (`holdEnd`).
//! - Además, en modo 1 pantalla con el gráfico abierto (overlay sin foco), intercepta `Esc`, `Tab`, `1` y `2`.
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// Si la pantalla de traducción v2 está abierta actualmente (sincronizada desde Overlay / Reader).
static TRANSLATION_OPEN: AtomicBool = AtomicBool::new(false);

/// Milisegundos a mantener `T` para abrir la Pantalla 2 (Verbos) en lugar de cerrar.
pub const HOLD_MS: u64 = 240;

pub fn is_translation_open() -> bool {
    TRANSLATION_OPEN.load(Ordering::Relaxed)
}

pub fn set_translation_open(open: bool) {
    TRANSLATION_OPEN.store(open, Ordering::SeqCst);
}

fn emit_action(action: &'static str) {
    if action == "open" {
        TRANSLATION_OPEN.store(true, Ordering::SeqCst);
    } else if action == "close" {
        TRANSLATION_OPEN.store(false, Ordering::SeqCst);
    }
    crate::reader::server::send(json!({ "type": "tAction", "action": action }));
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::sync::atomic::{AtomicU32, AtomicU64};
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_1, VK_2, VK_CONTROL, VK_ESCAPE, VK_F, VK_LEFT, VK_LWIN, VK_MENU, VK_RETURN, VK_RIGHT,
        VK_RWIN, VK_SHIFT, VK_T, VK_TAB, VK_W,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetForegroundWindow, GetMessageW, GetWindowThreadProcessId, PeekMessageW,
        PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx, HC_ACTION, KBDLLHOOKSTRUCT, MSG, PM_NOREMOVE,
        WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_QUIT, WM_SYSKEYDOWN, WM_SYSKEYUP,
    };

    struct HookCtx {
        pids: Arc<Mutex<Vec<u32>>>,
        t_down: bool,
        opened_this_press: bool,
        hold_fired: bool,
        hold_gen: u64,
        down_at: Option<Instant>,
    }

    static CTX: OnceLock<Mutex<Option<HookCtx>>> = OnceLock::new();
    static THREAD_ID: AtomicU32 = AtomicU32::new(0);
    static RUNNING: AtomicBool = AtomicBool::new(false);
    static HOLD_GEN: AtomicU64 = AtomicU64::new(0);

    fn ctx_lock() -> &'static Mutex<Option<HookCtx>> {
        CTX.get_or_init(|| Mutex::new(None))
    }

    fn modifier_down() -> bool {
        unsafe {
            let down = |vk: i32| ((GetAsyncKeyState(vk) as u16) & 0x8000) != 0;
            down(VK_CONTROL.0 as i32)
                || down(VK_MENU.0 as i32)
                || down(VK_SHIFT.0 as i32)
                || down(VK_LWIN.0 as i32)
                || down(VK_RWIN.0 as i32)
        }
    }

    fn non_shift_modifier_down() -> bool {
        unsafe {
            let down = |vk: i32| ((GetAsyncKeyState(vk) as u16) & 0x8000) != 0;
            down(VK_CONTROL.0 as i32)
                || down(VK_MENU.0 as i32)
                || down(VK_LWIN.0 as i32)
                || down(VK_RWIN.0 as i32)
        }
    }

    fn shift_down() -> bool {
        unsafe { ((GetAsyncKeyState(VK_SHIFT.0 as i32) as u16) & 0x8000) != 0 }
    }

    /// Comprueba si el foco actual pertenece al juego, a `VisorMagpie` o al propio `reader-overlay`.
    fn foreground_is_game_or_overlay(pids: &Arc<Mutex<Vec<u32>>>) -> bool {
        if crate::quickmenu::is_open() || crate::reader::overlay::is_allow_focus() {
            return false;
        }
        let fg = unsafe { GetForegroundWindow() };
        if fg.is_invalid() || fg.0.is_null() {
            return false;
        }
        let fg_raw = fg.0 as usize as u64;
        if let Some(ov_hwnd) = crate::reader::overlay::window_hwnd_u64() {
            if ov_hwnd != 0 && fg_raw == ov_hwnd {
                return true;
            }
        }
        let mut fg_pid = 0u32;
        unsafe {
            let _ = GetWindowThreadProcessId(fg, Some(&mut fg_pid));
        }
        if fg_pid == 0 {
            return false;
        }
        if crate::magpie::sidecar_pid() == Some(fg_pid) {
            return true;
        }
        pids.lock().map(|g| g.contains(&fg_pid)).unwrap_or(false)
    }

    fn spawn_hold_watcher(gen: u64) {
        let _ = std::thread::Builder::new().name("t-hold".into()).spawn(move || {
            std::thread::sleep(Duration::from_millis(HOLD_MS));
            if HOLD_GEN.load(Ordering::SeqCst) != gen {
                return;
            }
            let fire = {
                let mut g = ctx_lock().lock().unwrap_or_else(|e| e.into_inner());
                match g.as_mut() {
                    Some(c) if c.t_down && c.hold_gen == gen && !c.opened_this_press && !c.hold_fired && is_translation_open() => {
                        c.hold_fired = true;
                        true
                    }
                    _ => false,
                }
            };
            if fire {
                emit_action("holdStart");
            }
        });
    }

    unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code == HC_ACTION as i32 {
            let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
            let vk = kb.vkCode as u16;
            let msg = wparam.0 as u32;
            let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
            let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;

            if vk == VK_T.0 && (is_down || is_up) {
                let mut consume = false;
                let mut action_to_emit: Option<&'static str> = None;
                let mut start_hold: Option<u64> = None;

                if let Ok(mut guard) = ctx_lock().lock() {
                    if let Some(c) = guard.as_mut() {
                        if is_down {
                            if c.t_down {
                                // Auto-repetición mientras `T` sigue pulsada: consumir sin redisparar.
                                consume = true;
                            } else if !modifier_down() && foreground_is_game_or_overlay(&c.pids) {
                                consume = true;
                                c.t_down = true;
                                c.hold_fired = false;
                                c.down_at = Some(Instant::now());
                                if !is_translation_open() {
                                    c.opened_this_press = true;
                                    action_to_emit = Some("open");
                                } else {
                                    c.opened_this_press = false;
                                    let gen = HOLD_GEN.fetch_add(1, Ordering::SeqCst) + 1;
                                    c.hold_gen = gen;
                                    start_hold = Some(gen);
                                }
                            }
                        } else if is_up && c.t_down {
                            consume = true;
                            HOLD_GEN.fetch_add(1, Ordering::SeqCst);
                            let was_open_press = c.opened_this_press;
                            let was_hold = c.hold_fired;
                            let elapsed_ms = c.down_at.map(|t| t.elapsed().as_millis() as u64).unwrap_or(0);
                            c.t_down = false;
                            c.opened_this_press = false;
                            c.hold_fired = false;
                            c.down_at = None;

                            if was_open_press {
                                // Se acaba de abrir al bajar T: al soltar se queda abierta.
                            } else if was_hold || elapsed_ms >= HOLD_MS {
                                action_to_emit = Some("holdEnd");
                            } else if is_translation_open() {
                                action_to_emit = Some("close");
                            }
                        }
                    }
                }

                if let Some(gen) = start_hold {
                    spawn_hold_watcher(gen);
                }
                if let Some(act) = action_to_emit {
                    emit_action(act);
                }
                if consume {
                    return LRESULT(1);
                }
            } else if vk == VK_F.0 && is_down && !non_shift_modifier_down() {
                // F (guardado directo de frase sin abrir traductor) y Shift+F (abrir modal de ajuste de onda),
                // activos tanto con el traductor cerrado como abierto en 1 o 2 pantallas.
                let ok = ctx_lock()
                    .lock()
                    .ok()
                    .and_then(|g| g.as_ref().map(|c| foreground_is_game_or_overlay(&c.pids)))
                    .unwrap_or(false);
                if ok {
                    emit_action(if shift_down() { "adjustSentence" } else { "saveSentence" });
                    return LRESULT(1);
                }
            } else if is_down
                && is_translation_open()
                && crate::reader::overlay::is_visible()
                && !modifier_down()
            {
                // Con el gráfico abierto a pantalla completa en modo 1 pantalla, el foco sigue en el juego:
                // capturamos Esc, Tab, 1, 2, W (elegir palabra), ←/→ y Enter (F ya se captura arriba siempre).
                let act = match vk {
                    x if x == VK_ESCAPE.0 => Some("close"),
                    x if x == VK_TAB.0 => Some("toggleScreen"),
                    x if x == VK_1.0 => Some("screenMap"),
                    x if x == VK_2.0 => Some("screenVerbs"),
                    x if x == VK_W.0 => Some("pickWord"),
                    x if x == VK_LEFT.0 => Some("wordPrev"),
                    x if x == VK_RIGHT.0 => Some("wordNext"),
                    x if x == VK_RETURN.0 => Some("confirmWord"),
                    _ => None,
                };
                if let Some(a) = act {
                    let ok = ctx_lock()
                        .lock()
                        .ok()
                        .and_then(|g| g.as_ref().map(|c| foreground_is_game_or_overlay(&c.pids)))
                        .unwrap_or(false);
                    if ok {
                        emit_action(a);
                        return LRESULT(1);
                    }
                }
            }
        }
        CallNextHookEx(None, code, wparam, lparam)
    }

    pub fn start(pids: Arc<Mutex<Vec<u32>>>) {
        {
            let mut g = ctx_lock().lock().unwrap_or_else(|e| e.into_inner());
            *g = Some(HookCtx {
                pids,
                t_down: false,
                opened_this_press: false,
                hold_fired: false,
                hold_gen: 0,
                down_at: None,
            });
        }
        if RUNNING.swap(true, Ordering::SeqCst) {
            return;
        }
        let spawned = std::thread::Builder::new().name("reader-t-hotkey".into()).spawn(|| unsafe {
            let tid = GetCurrentThreadId();
            THREAD_ID.store(tid, Ordering::SeqCst);
            let mut dummy = MSG::default();
            let _ = PeekMessageW(&mut dummy, None, 0, 0, PM_NOREMOVE);
            let module = GetModuleHandleW(None).ok().map(|m| m.into());
            let Ok(hook) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), module, 0) else {
                THREAD_ID.store(0, Ordering::SeqCst);
                RUNNING.store(false, Ordering::SeqCst);
                return;
            };
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                DispatchMessageW(&msg);
            }
            let _ = UnhookWindowsHookEx(hook);
            THREAD_ID.store(0, Ordering::SeqCst);
            RUNNING.store(false, Ordering::SeqCst);
        });
        if spawned.is_err() {
            RUNNING.store(false, Ordering::SeqCst);
        }
    }

    pub fn stop() {
        TRANSLATION_OPEN.store(false, Ordering::SeqCst);
        HOLD_GEN.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut g) = ctx_lock().lock() {
            *g = None;
        }
        let tid = THREAD_ID.load(Ordering::SeqCst);
        if tid != 0 {
            unsafe {
                let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    pub fn start(_pids: Arc<Mutex<Vec<u32>>>) {}
    pub fn stop() {
        TRANSLATION_OPEN.store(false, Ordering::SeqCst);
    }
}

pub fn start(pids: Arc<Mutex<Vec<u32>>>) {
    imp::start(pids);
}

pub fn stop() {
    imp::stop();
}
