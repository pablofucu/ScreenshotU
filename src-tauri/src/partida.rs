//! Modo partida (plan `docs/planes/juego-primero.md`, parte B; estudio en `docs/referencia/estudio-modo-partida.md`):
//! lo que la app aparta para que el juego tenga el PC entero, y lo devuelve al acabar.
//!
//! De momento, Wallpaper Engine. Con un juego a pantalla completa solo se pausa y sigue ocupando su RAM y su VRAM
//! (unos 0,6 GB de cada en este equipo); su orden documentada `-control stop` las suelta y `-control play` lo devuelve
//! como estaba. Lo aplicado se apunta en disco ANTES de tocar nada, para deshacerlo al arrancar si la app o el PC se
//! cerraron a media partida.
//!
//! Todo pasa en un unico hilo, en orden: lanzar el ejecutable (en un disco lento) no retrasa ni al juego ni al
//! vigilante, y un «reanudar» nunca adelanta a su «detener».
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Ruta del Wallpaper Engine que se detuvo (vacio = nada pendiente).
const STATE_FILE: &str = "partida-restaurar.txt";
const WALLPAPER_EXES: [&str; 2] = ["wallpaper64.exe", "wallpaper32.exe"];

enum Msg {
    Started(PathBuf),
    Ended(PathBuf),
}

fn worker() -> &'static Mutex<Sender<Msg>> {
    static TX: OnceLock<Mutex<Sender<Msg>>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = channel::<Msg>();
        std::thread::spawn(move || {
            for m in rx {
                match m {
                    Msg::Started(dir) => apply(&dir),
                    Msg::Ended(dir) => restore(&dir),
                }
            }
        });
        Mutex::new(tx)
    })
}

fn send(m: Msg) {
    if let Ok(tx) = worker().lock() {
        let _ = tx.send(m);
    }
}

/// Desde `launcher::start_at`, al empezar la partida.
pub fn game_started(config_dir: &Path) {
    send(Msg::Started(config_dir.to_path_buf()));
}

/// Desde el vigilante, al acabar la partida.
pub fn game_ended(config_dir: &Path) {
    send(Msg::Ended(config_dir.to_path_buf()));
}

/// Al arrancar la app: deshace lo que quedase aplicado de una partida que no termino bien.
pub fn recover(config_dir: &Path) {
    send(Msg::Ended(config_dir.to_path_buf()));
}

fn apply(dir: &Path) {
    let f = dir.join(STATE_FILE);
    if f.exists() {
        // Ya hay algo aplicado sin deshacer (otra partida a medias): se respeta lo apuntado.
        return;
    }
    let Some(exe) = running_wallpaper() else { return };
    if std::fs::write(&f, exe.to_string_lossy().as_bytes()).is_err() {
        return;
    }
    if control(&exe, "stop") {
        crate::quickmenu::log("partida: Wallpaper Engine detenido");
    } else {
        let _ = std::fs::remove_file(&f);
    }
}

fn restore(dir: &Path) {
    let f = dir.join(STATE_FILE);
    let Ok(saved) = std::fs::read_to_string(&f) else { return };
    let exe = PathBuf::from(saved.trim());
    // Solo si sigue abierto: si la persona lo cerro durante la partida, no se le vuelve a abrir.
    if running_wallpaper().is_some() && exe.is_file() && control(&exe, "play") {
        crate::quickmenu::log("partida: Wallpaper Engine reanudado");
    }
    let _ = std::fs::remove_file(&f);
}

/// Ejecutable del Wallpaper Engine en marcha, si lo hay.
fn running_wallpaper() -> Option<PathBuf> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet));
    sys.processes().values().find_map(|p| {
        let name = p.name().to_string_lossy();
        WALLPAPER_EXES.iter().any(|w| name.eq_ignore_ascii_case(w)).then(|| p.exe().map(Path::to_path_buf)).flatten()
    })
}

/// `wallpaper64.exe -control <orden>`: el proceso nuevo pasa la orden al que ya corre y se cierra.
fn control(exe: &Path, order: &str) -> bool {
    let mut cmd = std::process::Command::new(exe);
    cmd.args(["-control", order]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let Ok(mut child) = cmd.spawn() else { return false };
    let t0 = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return true,
            Ok(None) if t0.elapsed() < Duration::from_secs(15) => std::thread::sleep(Duration::from_millis(100)),
            _ => {
                let _ = child.kill();
                crate::quickmenu::log(&format!("partida: Wallpaper Engine no respondio a «{order}»"));
                return false;
            }
        }
    }
}
