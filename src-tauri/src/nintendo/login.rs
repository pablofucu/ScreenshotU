//! Ventana de inicio de sesion de Nintendo. Abre la pagina de login en una ventana propia (sin
//! permisos de Tauri), intercepta la redireccion `npf…://auth` y canjea el codigo. Si la ventana no
//! sirve (captcha, bloqueo del webview), `nintendo_login_paste` acepta la URL copiada a mano.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use visor_core::nintendo::pkce::Pkce;
use visor_core::nintendo::{LoginProfile, ALBUM_LOGIN, HISTORY_LOGIN};

use super::auth;

const LABEL: &str = "nintendo-login";
/// Evento con el resultado del login (`LoginResult`).
pub const EVENT: &str = "nintendo-login-result";

static PENDING: Mutex<Option<Pkce>> = Mutex::new(None);
/// `finish` ya ha cerrado la ventana y emite el resultado: al destruirse no hay que avisar de cancelacion.
static FINISHING: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Serialize)]
pub struct LoginResult {
    pub ok: bool,
    pub message: String,
    /// Era el login del album (si no, el del historial de juego).
    pub album: bool,
}

fn pending() -> std::sync::MutexGuard<'static, Option<Pkce>> {
    PENDING.lock().unwrap_or_else(|e| e.into_inner())
}

fn log(msg: &str) {
    eprintln!("[nintendo-login] {msg}");
}

/// Canjea la URL de vuelta, avisa a la interfaz y cierra la ventana.
fn finish(app: &AppHandle, redirect: String) {
    // Marca el canje antes de la red para evitar que cerrar la ventana a medias emita "cancelado" en paralelo.
    if FINISHING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    let res = std::thread::Builder::new().name("nintendo-login-finish".into()).spawn(move || {
        let pkce = pending().clone();
        let result = match pkce {
            None => LoginResult { ok: false, message: "No hay un inicio de sesion en curso".into(), album: false },
            Some(p) => {
                let album = p.profile == ALBUM_LOGIN;
                match auth::connect(&p, &redirect) {
                    Ok(_) => {
                        *pending() = None;
                        if !album {
                            super::reset_session();
                        }
                        LoginResult { ok: true, message: "Cuenta conectada".into(), album }
                    }
                    Err(e) => LoginResult { ok: false, message: e.to_string(), album },
                }
            }
        };
        log(&format!("resultado: ok={} {}", result.ok, result.message));
        if let Some(w) = app.get_webview_window(LABEL) {
            let _ = w.close();
        }
        let _ = app.emit(EVENT, result);
    });
    if let Err(e) = res {
        FINISHING.store(false, Ordering::SeqCst);
        log(&format!("no se pudo iniciar el canje: {e}"));
    }
}

/// Abre la ventana de login de Nintendo.
#[tauri::command]
pub fn nintendo_login_start(app: AppHandle) -> Result<(), String> {
    start(app, HISTORY_LOGIN)
}

/// Abre la ventana de login con la identidad del album (app Nintendo Switch Online).
#[tauri::command]
pub fn nintendo_album_login_start(app: AppHandle) -> Result<(), String> {
    start(app, ALBUM_LOGIN)
}

fn start(app: AppHandle, profile: LoginProfile) -> Result<(), String> {
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.set_focus();
        return Ok(());
    }
    let album = profile == ALBUM_LOGIN;
    let pkce = Pkce::for_profile(profile);
    let url = pkce.login_url();
    *pending() = Some(pkce);
    FINISHING.store(false, Ordering::SeqCst);
    let parsed: tauri::Url = url.parse().map_err(|e| format!("URL de login invalida: {e}"))?;
    // `build` debe llamarse desde un hilo secundario (ver quickmenu::prewarm).
    let a = app.clone();
    std::thread::Builder::new()
        .name("nintendo-login".into())
        .spawn(move || {
            let nav = a.clone();
            let built = WebviewWindowBuilder::new(&a, LABEL, WebviewUrl::External(parsed))
                .title("Conectar cuenta de Nintendo")
                .inner_size(520.0, 760.0)
                .center()
                .on_navigation(move |u| {
                    let s = u.as_str();
                    if s.starts_with(profile.redirect_uri) {
                        log("redireccion capturada");
                        finish(&nav, s.to_string());
                        return false;
                    }
                    log(&format!("navega a {}", u.host_str().unwrap_or(u.scheme())));
                    true
                })
                .build();
            match built {
                Ok(w) => {
                    log("ventana abierta");
                    // Cerrada sin terminar: la interfaz recibe ok=false y deja de esperar.
                    let ev = a.clone();
                    w.on_window_event(move |e| {
                        if matches!(e, tauri::WindowEvent::Destroyed) && !FINISHING.swap(false, Ordering::SeqCst) {
                            *pending() = None;
                            log("ventana cerrada sin terminar");
                            let _ = ev.emit(EVENT, LoginResult { ok: false, message: "Inicio de sesión cancelado".into(), album });
                        }
                    });
                }
                Err(e) => {
                    log(&format!("no se pudo abrir la ventana: {e}"));
                    let _ = a.emit(EVENT, LoginResult { ok: false, message: format!("No se pudo abrir la ventana: {e}"), album });
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Alternativa: el usuario pega la URL `npf…://auth#session_token_code=…` copiada del boton «Seleccionar esta cuenta».
#[tauri::command]
pub fn nintendo_login_paste(app: AppHandle, url: String) -> Result<(), String> {
    if pending().is_none() {
        return Err("Empieza primero el inicio de sesion".into());
    }
    finish(&app, url.trim().to_string());
    Ok(())
}

#[derive(Debug, Serialize)]
pub struct Status {
    pub connected: bool,
}

#[tauri::command]
pub fn nintendo_status() -> Status {
    Status { connected: auth::is_connected() }
}

#[tauri::command]
pub fn nintendo_logout() -> Result<(), String> {
    let res = auth::disconnect().map_err(|e| e.to_string());
    super::reset_session();
    res
}
