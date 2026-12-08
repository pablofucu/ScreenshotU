//! Una sola instancia del visor. La primera crea un mutex con nombre y se queda escuchando un evento;
//! las siguientes activan ese evento (la primera se pone delante en el monitor del raton) y salen.
//! Un reinicio propio (`app.restart()`) marca `VISOR_RESTARTING`: el proceso nuevo espera a que el viejo
//! suelte el mutex en vez de salir.
//! La clave depende de los datos: el visor de prueba (`test_data`) o uno con `VISOR_CONFIG_DIR` conviven
//! con el normal.

/// Variable que hereda el proceso nuevo de un reinicio propio.
pub const RESTARTING: &str = "VISOR_RESTARTING";

/// Reinicia el visor sin que el proceso nuevo se tome por una segunda instancia.
pub fn restart(app: &tauri::AppHandle) -> ! {
    std::env::set_var(RESTARTING, "1");
    app.restart()
}

#[cfg(windows)]
mod imp {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
    use windows::Win32::System::Threading::{CreateEventW, CreateMutexW, SetEvent, WaitForSingleObject, INFINITE};

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn names(key: &str) -> (Vec<u16>, Vec<u16>) {
        (wide(&format!("Local\\VisorCapturas-{key}")), wide(&format!("Local\\VisorCapturas-{key}-mostrar")))
    }

    /// `Some(evento)` = esta es la instancia que vale; `None` = ya hay otra (se le ha avisado) y hay que salir.
    pub fn acquire(key: &str, restarting: bool) -> Option<isize> {
        let (mutex, event) = names(key);
        // Tras un reinicio el proceso viejo tarda un momento en cerrarse: hasta 10 s de margen.
        let tries = if restarting { 100 } else { 1 };
        for i in 0..tries {
            let Ok(h) = (unsafe { CreateMutexW(None, false, PCWSTR(mutex.as_ptr())) }) else {
                // Sin mutex no se puede saber: mejor abrir que no abrir nada.
                return open_event(&event);
            };
            if unsafe { GetLastError() } != ERROR_ALREADY_EXISTS {
                // El mutex se queda abierto toda la vida del proceso; Windows lo suelta al salir.
                return open_event(&event);
            }
            let _ = unsafe { CloseHandle(h) };
            if i + 1 < tries {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }
        if restarting {
            // El viejo no se ha cerrado: se abre igualmente para no quedarse sin visor.
            return open_event(&event);
        }
        if let Some(e) = open_event(&event) {
            let _ = unsafe { SetEvent(HANDLE(e as *mut _)) };
        }
        None
    }

    fn open_event(name: &[u16]) -> Option<isize> {
        // Automatico: cada aviso despierta una vez al que escucha.
        unsafe { CreateEventW(None, false, false, PCWSTR(name.as_ptr())) }.ok().map(|h| h.0 as isize)
    }

    pub fn wait(event: isize) -> bool {
        unsafe { WaitForSingleObject(HANDLE(event as *mut _), INFINITE) }.0 == 0
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn acquire(_: &str, _: bool) -> Option<isize> {
        Some(0)
    }
    pub fn wait(_: isize) -> bool {
        false
    }
}

fn key() -> String {
    use std::hash::{Hash, Hasher};
    let own = std::env::var("VISOR_CONFIG_DIR").ok().or_else(|| {
        crate::is_test_env().then(|| {
            std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.to_string_lossy().to_lowercase())).unwrap_or_default()
        })
    });
    match own {
        None => "principal".into(),
        Some(s) => {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            s.hash(&mut h);
            format!("{:016x}", h.finish())
        }
    }
}

/// Al arrancar. `None` = ya habia un visor abierto (se ha puesto delante) y este proceso debe salir.
pub fn acquire() -> Option<isize> {
    let restarting = std::env::var_os(RESTARTING).is_some();
    if restarting {
        std::env::remove_var(RESTARTING);
    }
    imp::acquire(&key(), restarting)
}

/// Escucha los avisos de otras instancias: cada uno pone "main" delante en el monitor del raton.
pub fn listen(app: tauri::AppHandle, event: isize) {
    let _ = std::thread::Builder::new().name("una-instancia".into()).spawn(move || {
        while imp::wait(event) {
            crate::tray::summon_at_cursor(&app);
        }
    });
}
