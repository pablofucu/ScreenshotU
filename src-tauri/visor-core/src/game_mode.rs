//! Motor puro del Modo partida (plan `docs/planes/juego-primero.md`, parte B).
//!
//! Clasifica procesos en marcha, calcula el plan de acciones (detener Wallpaper Engine, dar prioridad al juego,
//! bajar, pausar o cerrar programas de fondo) y el plan inverso para restaurar todo al acabar la partida o tras un
//! cierre inesperado. Todo es logica pura sin llamadas al sistema, para poder probarlo con `cargo test -p visor-core`.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

/// Nivel de intervencion sobre un programa de fondo durante la partida.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ActionLevel {
    /// No tocarlo.
    Ignore,
    /// Prioridad baja (`BELOW_NORMAL`) y EcoQoS.
    Lower,
    /// Suspender el proceso y recortar su memoria (`EmptyWorkingSet`). Nunca para audio, voz ni streaming.
    Pause,
    /// Cierre amable (`WM_CLOSE`, nunca matar). Solo si la persona lo marca; opcionalmente se vuelve a abrir al salir.
    Close,
}

/// Configuracion del Modo partida (vive dentro de `Config`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GameModeConfig {
    /// Activa el Modo partida al lanzar juegos.
    pub enabled: bool,
    /// Detiene Wallpaper Engine (`-control stop`) al empezar y lo reanuda (`-control play`) al acabar.
    pub stop_wallpaper: bool,
    /// Sube el proceso del juego a prioridad `ABOVE_NORMAL` y sin EcoQoS.
    pub boost_game: bool,
    /// Al acabar la partida, vuelve a abrir los programas que se cerraron (si la persona no los abrio ya).
    pub relaunch_closed: bool,
    /// Reglas por nombre de ejecutable en minusculas (p. ej. `"brave.exe"` -> `Pause`).
    /// Nunca pueden anular la lista de intocables.
    pub rules: BTreeMap<String, ActionLevel>,
    /// Ids de juegos en los que el Modo partida esta desactivado.
    pub disabled_games: Vec<String>,
}

impl Default for GameModeConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            stop_wallpaper: true,
            boost_game: true,
            relaunch_closed: true,
            rules: BTreeMap::new(),
            disabled_games: Vec::new(),
        }
    }
}

/// Foto minima de un proceso en marcha.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcSnapshot {
    pub pid: u32,
    pub parent_pid: Option<u32>,
    /// Nombre del ejecutable (p. ej. `"brave.exe"`).
    pub name: String,
    /// Ruta completa del ejecutable, si el sistema la expone.
    pub exe: Option<String>,
    /// Memoria privada o working set en bytes.
    pub memory_bytes: u64,
    /// Marca de creacion del proceso (FILETIME en Windows, 0 si desconocida). Evita tocar un PID reciclado.
    pub created_at: u64,
}

/// Proceso objetivo de una accion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessTarget {
    pub pid: u32,
    pub name: String,
    pub exe: Option<String>,
    pub memory_bytes: u64,
    pub created_at: u64,
}

/// Plan de acciones a aplicar al empezar la partida.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionPlan {
    pub active: bool,
    /// Ruta del ejecutable de Wallpaper Engine a detener, si procede.
    pub wallpaper_exe: Option<String>,
    /// PIDs del juego a los que dar prioridad `ABOVE_NORMAL`.
    pub boost_game_pids: Vec<u32>,
    pub lower: Vec<ProcessTarget>,
    pub pause: Vec<ProcessTarget>,
    pub close: Vec<ProcessTarget>,
}

/// Proceso guardado en disco antes de modificarlo, para restaurarlo con seguridad.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedProc {
    pub pid: u32,
    pub name: String,
    pub created_at: u64,
    pub prev_priority: u32,
}

/// Aplicacion cerrada amablemente durante la partida.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClosedApp {
    pub name: String,
    pub exe: String,
    pub relaunch: bool,
}

/// Estado aplicado que se persiste en disco (`partida-restaurar.json`) ANTES de tocar nada.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppliedState {
    pub wallpaper_exe: Option<String>,
    pub boosted: Vec<SavedProc>,
    pub lowered: Vec<SavedProc>,
    pub paused: Vec<SavedProc>,
    pub closed: Vec<ClosedApp>,
}

/// Plan inverso para devolver el sistema a su estado anterior.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RestorePlan {
    pub resume_wallpaper: Option<String>,
    pub resume_paused: Vec<SavedProc>,
    pub restore_priority: Vec<SavedProc>,
    pub relaunch: Vec<ClosedApp>,
}

/// Resumen para Ajustes: programas abiertos ahora que se pueden gestionar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppCandidate {
    /// Nombre normalizado en minusculas (clave en `GameModeConfig::rules`).
    pub key: String,
    /// Nombre legible para mostrar en la interfaz (sin `.exe`).
    pub label: String,
    pub instances: usize,
    pub memory_bytes: u64,
    pub action: ActionLevel,
    pub custom: bool,
    /// Sugerencia de cierre para consumidores muy grandes (p. ej. emulador de Android).
    pub suggest_close: bool,
}

/// Estado resumido del Modo partida activo (para la linea del menu sobre el juego).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PartidaStatus {
    pub active: bool,
    pub wallpaper_stopped: bool,
    pub game_boosted: bool,
    pub lowered_apps: usize,
    pub paused_apps: usize,
    pub closed_apps: usize,
    /// Estimacion de memoria liberada en MB (Wallpaper Engine + pausados + cerrados).
    pub freed_mb: u64,
}

pub const WALLPAPER_EXES: [&str; 2] = ["wallpaper64.exe", "wallpaper32.exe"];

/// Normaliza un nombre de proceso para compararlo sin distinguir mayusculas.
pub fn normalize_exe(name: &str) -> String {
    name.trim().to_ascii_lowercase()
}

/// Nombre legible sin sufijo `.exe` y con inicial en mayuscula si venia todo en minusculas.
pub fn display_label(name: &str) -> String {
    let trimmed = name.trim();
    let stem = trimmed
        .strip_suffix(".exe")
        .or_else(|| trimmed.strip_suffix(".EXE"))
        .unwrap_or(trimmed);
    if stem.is_empty() {
        return trimmed.to_string();
    }
    let lower = stem.to_ascii_lowercase();
    match lower.as_str() {
        "qemu-system-x86_64" | "emulator" => "Emulador de Android".into(),
        "msedge" => "Microsoft Edge".into(),
        "code" => "VS Code".into(),
        "node" => "Node.js".into(),
        "googledrivefs" | "googledrivesync" => "Google Drive".into(),
        "onedrive" => "OneDrive".into(),
        _ => {
            if stem.chars().all(|c| !c.is_uppercase()) {
                let mut ch = stem.chars();
                match ch.next() {
                    Some(first) => first.to_uppercase().collect::<String>() + ch.as_str(),
                    None => String::new(),
                }
            } else {
                stem.to_string()
            }
        }
    }
}

/// Lista inmutable de procesos intocables: sistema, antivirus, audio, streaming, escaladores,
/// controladores de grafica, lanzadores de juegos y la propia app. La persona no puede quitar nada de aqui.
pub fn is_untouchable(exe_name: &str) -> bool {
    let n = normalize_exe(exe_name);
    if n.is_empty() {
        return true;
    }
    // Prefijos del sistema, drivers o herramientas criticas.
    const PREFIXES: [&str; 12] = [
        "nvdisplay",
        "nvcontainer",
        "nvidia",
        "nvsphelper",
        "nvtelemetry",
        "igfx",
        "voicemeeter",
        "presentmon",
        "lunahook",
        "playnite",
        "pcsx2",
        "ppsspp",
    ];
    if PREFIXES.iter().any(|p| n.starts_with(p)) {
        return true;
    }

    matches!(
        n.as_str(),
        // Nucleo y shell de Windows
        "system"
            | "system idle process"
            | "idle"
            | "registry"
            | "memcompression"
            | "memory compression"
            | "smss.exe"
            | "csrss.exe"
            | "wininit.exe"
            | "services.exe"
            | "lsass.exe"
            | "lsaiso.exe"
            | "svchost.exe"
            | "dwm.exe"
            | "winlogon.exe"
            | "fontdrvhost.exe"
            | "sihost.exe"
            | "taskhostw.exe"
            | "explorer.exe"
            | "ctfmon.exe"
            | "conhost.exe"
            | "dllhost.exe"
            | "runtimebroker.exe"
            | "searchhost.exe"
            | "searchindexer.exe"
            | "startmenuexperiencehost.exe"
            | "shellexperiencehost.exe"
            | "textinputhost.exe"
            | "applicationframehost.exe"
            | "spoolsv.exe"
            | "wudfhost.exe"
            | "dashost.exe"
            | "wlanext.exe"
            | "msiexec.exe"
            | "trustedinstaller.exe"
            | "tiworker.exe"
            | "wuauclt.exe"
            | "usocoreworker.exe"
            | "taskmgr.exe"
            // Antivirus y seguridad
            | "msmpeng.exe"
            | "nissrv.exe"
            | "securityhealthservice.exe"
            | "securityhealthsystray.exe"
            | "smartscreen.exe"
            // Audio, voz, grabacion y streaming (nunca cortar llamadas ni el stream a la tablet)
            | "audiodg.exe"
            | "sunshine.exe"
            | "sunshinesvc.exe"
            | "apollo.exe"
            | "apollosvc.exe"
            | "magpie.exe"
            | "visormagpie.exe"
            | "hyperhdr.exe"
            | "ds4windows.exe"
            | "eartrumpet.exe"
            | "discord.exe"
            | "discordptb.exe"
            | "discordcanary.exe"
            | "ts3client_win64.exe"
            | "teamspeak.exe"
            | "mumble.exe"
            | "obs64.exe"
            | "obs32.exe"
            // Grafica AMD / Intel
            | "amdrsserv.exe"
            | "radeonsoftware.exe"
            // Lanzadores y emuladores
            | "steam.exe"
            | "steamservice.exe"
            | "steamwebhelper.exe"
            | "epicgameslauncher.exe"
            | "epicwebhelper.exe"
            | "galaxyclient.exe"
            | "eadesktop.exe"
            | "eabackgroundservice.exe"
            | "ubisoftconnect.exe"
            | "upc.exe"
            | "battle.net.exe"
            | "eden.exe"
            | "yuzu.exe"
            | "ryujinx.exe"
            | "cemu.exe"
            | "dolphin.exe"
            | "rpcs3.exe"
            | "retroarch.exe"
            // Propia app, WebView2 (gestionado por quiet.rs) y herramientas de lectura
            | "visor-capturas.exe"
            | "visor_capturas.exe"
            | "msedgewebview2.exe"
            | "anki.exe"
            // Wallpaper Engine se gestiona aparte con `-control stop` / `-control play`
            | "wallpaper64.exe"
            | "wallpaper32.exe"
            | "ui32.exe"
    )
}

/// Accion por defecto para programas conocidos cuando la persona no ha fijado una regla propia.
/// Nunca devuelve `Close`: nada se cierra sin que la persona lo marque explicitamente.
pub fn default_action(exe_name: &str) -> ActionLevel {
    let n = normalize_exe(exe_name);
    if is_untouchable(&n) {
        return ActionLevel::Ignore;
    }
    match n.as_str() {
        // Probados como seguros para pausar + recortar memoria (sin voz ni audio activo).
        "telegram.exe" | "whatsapp.exe" => ActionLevel::Pause,
        // Navegadores, apps Chromium/Electron, sincronizacion y servidores locales: bajar prioridad + EcoQoS.
        "brave.exe"
        | "chrome.exe"
        | "msedge.exe"
        | "firefox.exe"
        | "opera.exe"
        | "vivaldi.exe"
        | "claude.exe"
        | "antigravity.exe"
        | "code.exe"
        | "cursor.exe"
        | "node.exe"
        | "onedrive.exe"
        | "dropbox.exe"
        | "googledrivefs.exe"
        | "googledrivesync.exe"
        | "spotify.exe"
        | "qemu-system-x86_64.exe"
        | "emulator.exe" => ActionLevel::Lower,
        _ => ActionLevel::Ignore,
    }
}

/// Consumidores muy grandes que conviene sugerir para «Cerrar» en Ajustes (sin marcarlos solos).
pub fn suggest_close(exe_name: &str) -> bool {
    matches!(
        normalize_exe(exe_name).as_str(),
        "qemu-system-x86_64.exe" | "emulator.exe"
    )
}

/// Resuelve la accion efectiva de un ejecutable segun las reglas del usuario y la lista de intocables.
pub fn effective_action(exe_name: &str, cfg: &GameModeConfig) -> ActionLevel {
    let n = normalize_exe(exe_name);
    if is_untouchable(&n) {
        return ActionLevel::Ignore;
    }
    cfg.rules.get(&n).copied().unwrap_or_else(|| default_action(&n))
}

/// Recoge todos los PIDs protegidos: el visor y sus hijos, y el juego con sus hijos y ancestros.
fn protected_pids(procs: &[ProcSnapshot], own_pid: u32, game_pids: &[u32]) -> HashSet<u32> {
    let mut protected = HashSet::new();
    protected.insert(own_pid);
    for &pid in game_pids {
        protected.insert(pid);
    }

    // Descendientes del visor y del juego.
    let mut changed = true;
    while changed {
        changed = false;
        for p in procs {
            if !protected.contains(&p.pid) && p.parent_pid.map(|pp| protected.contains(&pp)).unwrap_or(false) {
                protected.insert(p.pid);
                changed = true;
            }
        }
    }

    // Ancestros del juego (p. ej. el lanzador que lo abrio), evitando subir hasta procesos inexistentes.
    let by_pid: BTreeMap<u32, Option<u32>> = procs.iter().map(|p| (p.pid, p.parent_pid)).collect();
    for &gpid in game_pids {
        let mut cur = by_pid.get(&gpid).copied().flatten();
        let mut hops = 0;
        while let Some(pp) = cur {
            if hops > 16 || !protected.insert(pp) {
                break;
            }
            cur = by_pid.get(&pp).copied().flatten();
            hops += 1;
        }
    }

    protected
}

/// Calcula el plan de acciones a aplicar al empezar una partida.
pub fn build_plan(
    procs: &[ProcSnapshot],
    own_pid: u32,
    game_pids: &[u32],
    game_id: &str,
    cfg: &GameModeConfig,
) -> ActionPlan {
    if !cfg.enabled || cfg.disabled_games.iter().any(|g| g == game_id) {
        return ActionPlan::default();
    }

    let protected = protected_pids(procs, own_pid, game_pids);

    let wallpaper_exe = if cfg.stop_wallpaper {
        procs.iter().find_map(|p| {
            let n = normalize_exe(&p.name);
            WALLPAPER_EXES
                .iter()
                .any(|w| *w == n)
                .then(|| p.exe.clone())
                .flatten()
        })
    } else {
        None
    };

    let boost_game_pids = if cfg.boost_game {
        game_pids.to_vec()
    } else {
        Vec::new()
    };

    let mut plan = ActionPlan {
        active: true,
        wallpaper_exe,
        boost_game_pids,
        lower: Vec::new(),
        pause: Vec::new(),
        close: Vec::new(),
    };

    for p in procs {
        if protected.contains(&p.pid) || p.pid == 0 {
            continue;
        }
        let act = effective_action(&p.name, cfg);
        if act == ActionLevel::Ignore {
            continue;
        }
        let target = ProcessTarget {
            pid: p.pid,
            name: normalize_exe(&p.name),
            exe: p.exe.clone(),
            memory_bytes: p.memory_bytes,
            created_at: p.created_at,
        };
        match act {
            ActionLevel::Lower => plan.lower.push(target),
            ActionLevel::Pause => plan.pause.push(target),
            ActionLevel::Close => plan.close.push(target),
            ActionLevel::Ignore => {}
        }
    }

    plan
}

/// Comprueba si un proceso guardado sigue siendo exactamente el mismo proceso (mismo PID y misma fecha de creacion).
fn matches_alive(saved: &SavedProc, alive: &[ProcSnapshot]) -> bool {
    alive.iter().any(|p| {
        p.pid == saved.pid
            && (saved.created_at == 0 || p.created_at == 0 || p.created_at == saved.created_at)
    })
}

/// Calcula el plan inverso para restaurar todo al acabar la partida o al arrancar tras un cierre a medias.
pub fn build_restore_plan(applied: &AppliedState, alive: &[ProcSnapshot]) -> RestorePlan {
    let resume_wallpaper = applied.wallpaper_exe.as_ref().and_then(|exe| {
        let still_running = alive.iter().any(|p| {
            let n = normalize_exe(&p.name);
            WALLPAPER_EXES.iter().any(|w| *w == n)
        });
        still_running.then(|| exe.clone())
    });

    let resume_paused: Vec<SavedProc> = applied
        .paused
        .iter()
        .filter(|s| matches_alive(s, alive))
        .cloned()
        .collect();

    let mut restore_priority: Vec<SavedProc> = applied
        .lowered
        .iter()
        .chain(applied.boosted.iter())
        .filter(|s| matches_alive(s, alive))
        .cloned()
        .collect();
    // Deduplicar por PID por si acaso.
    let mut seen = HashSet::new();
    restore_priority.retain(|s| seen.insert(s.pid));

    // Solo reabrir programas cerrados que sigan cerrados (si la persona los reabrio, no duplicarlos).
    let running_names: HashSet<String> = alive.iter().map(|p| normalize_exe(&p.name)).collect();
    let mut relaunch = Vec::new();
    let mut relaunched_exes = HashSet::new();
    for app in &applied.closed {
        if !app.relaunch || app.exe.trim().is_empty() {
            continue;
        }
        let norm = normalize_exe(&app.name);
        if !running_names.contains(&norm) && relaunched_exes.insert(app.exe.to_ascii_lowercase()) {
            relaunch.push(app.clone());
        }
    }

    RestorePlan {
        resume_wallpaper,
        resume_paused,
        restore_priority,
        relaunch,
    }
}

/// Agrupa los programas abiertos ahora (sin intocables ni el visor) para la pantalla de Ajustes.
pub fn list_candidates(
    procs: &[ProcSnapshot],
    own_pid: u32,
    cfg: &GameModeConfig,
) -> Vec<AppCandidate> {
    let protected = protected_pids(procs, own_pid, &[]);
    let mut grouped: BTreeMap<String, (String, usize, u64)> = BTreeMap::new();

    for p in procs {
        if protected.contains(&p.pid) || p.pid == 0 {
            continue;
        }
        let key = normalize_exe(&p.name);
        if is_untouchable(&key) {
            continue;
        }
        let entry = grouped
            .entry(key)
            .or_insert_with(|| (display_label(&p.name), 0, 0));
        entry.1 += 1;
        entry.2 = entry.2.saturating_add(p.memory_bytes);
    }

    // Incluye tambien reglas guardadas por la persona aunque el programa este cerrado ahora,
    // para que siempre pueda verlas y quitarlas.
    for (key, _) in &cfg.rules {
        let k = normalize_exe(key);
        if !is_untouchable(&k) && !grouped.contains_key(&k) {
            grouped.insert(k.clone(), (display_label(&k), 0, 0));
        }
    }

    let mut out: Vec<AppCandidate> = grouped
        .into_iter()
        .map(|(key, (label, instances, memory_bytes))| {
            let custom = cfg.rules.contains_key(&key);
            let action = effective_action(&key, cfg);
            AppCandidate {
                suggest_close: suggest_close(&key),
                key,
                label,
                instances,
                memory_bytes,
                action,
                custom,
            }
        })
        .collect();

    // Primero los que mas memoria ocupan; a igual memoria, los que tienen accion activa y por nombre.
    out.sort_by(|a, b| {
        b.memory_bytes
            .cmp(&a.memory_bytes)
            .then_with(|| (b.action != ActionLevel::Ignore).cmp(&(a.action != ActionLevel::Ignore)))
            .then_with(|| a.label.to_ascii_lowercase().cmp(&b.label.to_ascii_lowercase()))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proc(pid: u32, parent: Option<u32>, name: &str, exe: Option<&str>, mb: u64, created: u64) -> ProcSnapshot {
        ProcSnapshot {
            pid,
            parent_pid: parent,
            name: name.into(),
            exe: exe.map(Into::into),
            memory_bytes: mb * 1024 * 1024,
            created_at: created,
        }
    }

    #[test]
    fn untouchables_cannot_be_overridden_by_user_rules() {
        let mut cfg = GameModeConfig::default();
        cfg.rules.insert("sunshine.exe".into(), ActionLevel::Close);
        cfg.rules.insert("magpie.exe".into(), ActionLevel::Pause);
        cfg.rules.insert("visormagpie.exe".into(), ActionLevel::Pause);
        cfg.rules.insert("hyperhdr.exe".into(), ActionLevel::Lower);
        cfg.rules.insert("discord.exe".into(), ActionLevel::Pause);
        cfg.rules.insert("steam.exe".into(), ActionLevel::Close);
        cfg.rules.insert("dwm.exe".into(), ActionLevel::Lower);
        cfg.rules.insert("audiodg.exe".into(), ActionLevel::Pause);
        cfg.rules.insert("visor-capturas.exe".into(), ActionLevel::Close);

        for name in [
            "sunshine.exe",
            "Sunshine.EXE",
            "magpie.exe",
            "visormagpie.exe",
            "hyperhdr.exe",
            "discord.exe",
            "steam.exe",
            "dwm.exe",
            "audiodg.exe",
            "visor-capturas.exe",
            "NVIDIA Overlay.exe",
        ] {
            assert!(is_untouchable(name), "{name} debe ser intocable");
            assert_eq!(effective_action(name, &cfg), ActionLevel::Ignore);
        }
    }

    #[test]
    fn defaults_never_close_anything_automatically() {
        for name in [
            "qemu-system-x86_64.exe",
            "claude.exe",
            "brave.exe",
            "telegram.exe",
            "whatsapp.exe",
            "node.exe",
            "desconocido.exe",
        ] {
            assert_ne!(default_action(name), ActionLevel::Close, "{name} no debe cerrarse sin permiso");
        }
        assert_eq!(default_action("telegram.exe"), ActionLevel::Pause);
        assert_eq!(default_action("brave.exe"), ActionLevel::Lower);
        assert!(suggest_close("qemu-system-x86_64.exe"));
    }

    #[test]
    fn build_plan_classifies_and_protects_game_and_app_trees() {
        let mut cfg = GameModeConfig::default();
        cfg.rules.insert("qemu-system-x86_64.exe".into(), ActionLevel::Close);

        let procs = vec![
            proc(100, None, "visor-capturas.exe", Some("C:\\visor.exe"), 120, 1),
            proc(101, Some(100), "msedgewebview2.exe", None, 200, 2),
            // Lanzador padre del juego -> protegido como ancestro aunque tuviese nombre raro
            proc(200, None, "customlauncher.exe", Some("C:\\l.exe"), 80, 3),
            proc(201, Some(200), "game.exe", Some("D:\\game.exe"), 4000, 4),
            proc(202, Some(201), "brave.exe", Some("D:\\game_helper.exe"), 50, 5), // hijo del juego -> protegido
            // Wallpaper Engine
            proc(300, None, "wallpaper64.exe", Some("C:\\we\\wallpaper64.exe"), 540, 6),
            // Programas de fondo
            proc(400, None, "brave.exe", Some("C:\\brave.exe"), 900, 7),
            proc(401, None, "Telegram.exe", Some("C:\\tg.exe"), 600, 8),
            proc(402, None, "qemu-system-x86_64.exe", Some("C:\\sdk\\qemu.exe"), 4500, 9),
            proc(403, None, "apollo.exe", Some("C:\\apollo.exe"), 100, 10),
        ];

        cfg.rules.insert("customlauncher.exe".into(), ActionLevel::Close);

        let plan = build_plan(&procs, 100, &[201], "pc/mi-juego", &cfg);
        assert!(plan.active);
        assert_eq!(plan.wallpaper_exe.as_deref(), Some("C:\\we\\wallpaper64.exe"));
        assert_eq!(plan.boost_game_pids, vec![201]);
        assert_eq!(plan.lower.iter().map(|t| t.pid).collect::<Vec<_>>(), vec![400]);
        assert_eq!(plan.pause.iter().map(|t| t.pid).collect::<Vec<_>>(), vec![401]);
        assert_eq!(plan.close.iter().map(|t| t.pid).collect::<Vec<_>>(), vec![402]);
    }

    #[test]
    fn disabled_globally_or_per_game_returns_empty_plan() {
        let mut cfg = GameModeConfig::default();
        let procs = vec![proc(400, None, "brave.exe", None, 500, 1)];

        cfg.disabled_games.push("pc/juego-a".into());
        assert!(!build_plan(&procs, 1, &[2], "pc/juego-a", &cfg).active);
        assert!(build_plan(&procs, 1, &[2], "pc/juego-b", &cfg).active);

        cfg.enabled = false;
        assert!(!build_plan(&procs, 1, &[2], "pc/juego-b", &cfg).active);
    }

    #[test]
    fn restore_plan_skips_recycled_pids_and_reopened_apps() {
        let applied = AppliedState {
            wallpaper_exe: Some("C:\\we\\wallpaper64.exe".into()),
            boosted: vec![SavedProc { pid: 201, name: "game.exe".into(), created_at: 1000, prev_priority: 32 }],
            lowered: vec![
                SavedProc { pid: 400, name: "brave.exe".into(), created_at: 2000, prev_priority: 32 },
                // PID 405 reciclado (otro created_at)
                SavedProc { pid: 405, name: "node.exe".into(), created_at: 3000, prev_priority: 32 },
            ],
            paused: vec![SavedProc { pid: 401, name: "telegram.exe".into(), created_at: 4000, prev_priority: 32 }],
            closed: vec![
                ClosedApp { name: "qemu-system-x86_64.exe".into(), exe: "C:\\sdk\\qemu.exe".into(), relaunch: true },
                ClosedApp { name: "claude.exe".into(), exe: "C:\\claude.exe".into(), relaunch: true },
            ],
        };

        let alive = vec![
            proc(300, None, "wallpaper64.exe", Some("C:\\we\\wallpaper64.exe"), 22, 500),
            proc(400, None, "brave.exe", None, 900, 2000),
            proc(405, None, "otro.exe", None, 50, 9999), // PID reciclado!
            proc(401, None, "telegram.exe", None, 100, 4000),
            // El usuario volvio a abrir Claude a mano durante la partida: no hay que duplicarlo.
            proc(500, None, "claude.exe", Some("C:\\claude.exe"), 800, 6000),
        ];

        let restore = build_restore_plan(&applied, &alive);
        assert_eq!(restore.resume_wallpaper.as_deref(), Some("C:\\we\\wallpaper64.exe"));
        assert_eq!(restore.resume_paused.len(), 1);
        assert_eq!(restore.resume_paused[0].pid, 401);
        assert_eq!(restore.restore_priority.len(), 1);
        assert_eq!(restore.restore_priority[0].pid, 400);
        assert_eq!(restore.relaunch.len(), 1);
        assert_eq!(restore.relaunch[0].name, "qemu-system-x86_64.exe");
    }

    #[test]
    fn applied_state_roundtrips_json_for_crash_recovery() {
        let applied = AppliedState {
            wallpaper_exe: Some("C:\\we\\wallpaper64.exe".into()),
            boosted: vec![SavedProc { pid: 10, name: "game.exe".into(), created_at: 42, prev_priority: 32 }],
            lowered: vec![SavedProc { pid: 20, name: "brave.exe".into(), created_at: 43, prev_priority: 32 }],
            paused: vec![SavedProc { pid: 30, name: "telegram.exe".into(), created_at: 44, prev_priority: 32 }],
            closed: vec![ClosedApp { name: "qemu-system-x86_64.exe".into(), exe: "C:\\qemu.exe".into(), relaunch: true }],
        };
        let json = serde_json::to_string(&applied).unwrap();
        let back: AppliedState = serde_json::from_str(&json).unwrap();
        assert_eq!(back, applied);
    }

    #[test]
    fn list_candidates_groups_by_exe_and_sorts_by_ram() {
        let mut cfg = GameModeConfig::default();
        cfg.rules.insert("miapp.exe".into(), ActionLevel::Pause);

        let procs = vec![
            proc(10, None, "visor-capturas.exe", None, 100, 1),
            proc(11, Some(10), "helper.exe", None, 50, 2),
            proc(20, None, "brave.exe", None, 600, 3),
            proc(21, Some(20), "brave.exe", None, 400, 4),
            proc(30, None, "qemu-system-x86_64.exe", None, 4500, 5),
            proc(40, None, "discord.exe", None, 800, 6),
        ];

        let list = list_candidates(&procs, 10, &cfg);
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].key, "qemu-system-x86_64.exe");
        assert!(list[0].suggest_close);
        assert_eq!(list[1].key, "brave.exe");
        assert_eq!(list[1].instances, 2);
        assert_eq!(list[1].memory_bytes, 1000 * 1024 * 1024);
        assert_eq!(list[2].key, "miapp.exe");
        assert_eq!(list[2].instances, 0);
        assert!(list[2].custom);
        assert_eq!(list[2].action, ActionLevel::Pause);
    }
}
