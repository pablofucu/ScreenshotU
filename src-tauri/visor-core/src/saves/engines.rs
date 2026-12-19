//! Reglas por motor: muchas novelas visuales y juegos independientes no estan en ninguna base de datos, pero
//! su motor guarda siempre en el mismo sitio. Se reconoce el motor por los archivos junto al ejecutable.
use super::{LocKind, SaveEnv};
use crate::games::norm_key;
use std::fs;
use std::path::{Path, PathBuf};

/// Carpetas que suelen ser de partidas en cualquier juego (sin distinguir mayusculas).
const SAVE_DIR_NAMES: &[&str] = &["save", "saves", "savedata", "save_data", "savegame", "savegames", "saved games", "userdata_save"];

/// Nombres demasiado genericos para buscar carpetas por nombre en AppData/Documentos.
const GENERIC_KEYS: &[&str] = &[
    "game", "games", "bin", "binaries", "win64", "win32", "x64", "x86", "release", "data", "app", "main", "start",
    "play", "launcher", "client", "setup", "install", "common", "steam", "windows", "system", "program", "demo",
];

/// Carpetas de sistema o aplicaciones conocidas que nunca contienen partidas de un juego al buscar por nombre.
const SKIP_TOP_DIRS: &[&str] = &[
    "microsoft", "windows", "google", "mozilla", "bravesoftware", "chromium", "edge", "discord", "spotify",
    "nvidia", "nvidia corporation", "amd", "intel", "temp", "tmp", "packages", "crashdumps", "d3dscache",
    "programs", "npm", "pip", "cargo", "rustup", "vscode", "code", "git", "github", "electron", "node",
    "adobe", "apple", "apple computer", "oracle", "jetbrains", "docker", "tailscale", "obs-studio", "obs",
    "telegram desktop", "whatsapp", "slack", "zoom", "teams", "onedrive", "dropbox", "icloud", "steam", "valve",
    "visor", "antigravity", "pnpm", "yarn", "cache", "caches", "logs", "thumbnails", "fontconfig",
];

/// Una ruta candidata (puede tener comodines) y el motor que la propone.
#[derive(Debug, Clone, PartialEq)]
pub struct EngineLoc {
    pub pattern: String,
    pub kind: LocKind,
    pub engine: &'static str,
}

fn s(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

fn has(dir: &Path, name: &str) -> bool {
    dir.join(name).exists()
}

fn any_ext(dir: &Path, exts: &[&str]) -> bool {
    fs::read_dir(dir)
        .map(|rd| rd.flatten().any(|e| e.path().extension().map(|x| exts.iter().any(|w| x.eq_ignore_ascii_case(w))).unwrap_or(false)))
        .unwrap_or(false)
}

/// Subcarpetas de `dir` cuyo nombre (sin el `-123456` final de Ren'Py) coincide con alguna clave.
fn dirs_named(dir: &Path, keys: &[String]) -> Vec<PathBuf> {
    let Ok(rd) = fs::read_dir(dir) else { return Vec::new() };
    let mut v: Vec<PathBuf> = rd
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            let stem = n.rsplit_once('-').filter(|(_, d)| !d.is_empty() && d.chars().all(|c| c.is_ascii_digit())).map(|(a, _)| a).unwrap_or(&n);
            let k = norm_key(stem);
            !k.is_empty() && keys.contains(&k)
        })
        .map(|e| e.path())
        .collect();
    v.sort();
    v
}

/// Comprueba si una carpeta contiene al menos un archivo (hasta 3 niveles).
fn dir_has_files(dir: &Path) -> bool {
    walkdir::WalkDir::new(dir).max_depth(3).into_iter().flatten().any(|e| e.file_type().is_file())
}

fn is_skipped_top(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    SKIP_TOP_DIRS.contains(&low.as_str()) || low.starts_with('.')
}

/// Busca subcarpetas (nivel 1 o `<Empresa>/<Juego>` en nivel 2) cuyo nombre normalizado coincida con `keys`.
fn dirs_named_nested(root: &Path, keys: &[String], max_depth: usize) -> Vec<PathBuf> {
    if keys.is_empty() || !root.is_dir() {
        return Vec::new();
    }
    let Ok(rd) = fs::read_dir(root) else { return Vec::new() };
    let mut out = Vec::new();
    for e in rd.flatten() {
        let p = e.path();
        if !p.is_dir() {
            continue;
        }
        let n = e.file_name().to_string_lossy().into_owned();
        if is_skipped_top(&n) {
            continue;
        }
        let k = norm_key(&n);
        if !k.is_empty() && keys.contains(&k) && dir_has_files(&p) {
            out.push(p);
            continue;
        }
        if max_depth >= 2 {
            let Ok(sub) = fs::read_dir(&p) else { continue };
            for se in sub.flatten() {
                let sp = se.path();
                if !sp.is_dir() {
                    continue;
                }
                let sn = se.file_name().to_string_lossy().into_owned();
                let sk = norm_key(&sn);
                if !sk.is_empty() && keys.contains(&sk) && dir_has_files(&sp) {
                    out.push(sp);
                }
            }
        }
    }
    out.sort();
    out
}

/// `name` de un `package.json` (NW.js, Electron).
fn package_name(p: &Path) -> Option<String> {
    let v: serde_json::Value = serde_json::from_slice(&fs::read(p).ok()?).ok()?;
    v.get("name")?.as_str().map(str::to_string).filter(|n| !n.trim().is_empty())
}

/// Empresa y producto de un juego de Unity (`<Juego>_Data/app.info`).
fn unity_info(root: &Path) -> Option<(String, String)> {
    let rd = fs::read_dir(root).ok()?;
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if !e.path().is_dir() || !n.to_lowercase().ends_with("_data") {
            continue;
        }
        if let Ok(txt) = fs::read_to_string(e.path().join("app.info")) {
            let mut l = txt.lines().map(str::trim);
            if let (Some(c), Some(p)) = (l.next(), l.next()) {
                if !c.is_empty() && !p.is_empty() {
                    return Some((c.to_string(), p.to_string()));
                }
            }
        }
    }
    None
}

fn renpy_save_dir(root: &Path) -> Option<String> {
    let re = regex::Regex::new(r#"config\.save_directory\s*=\s*["']([^"']+)["']"#).ok()?;
    let txt = fs::read_to_string(root.join("game").join("options.rpy")).ok()?;
    re.captures(&txt).map(|c| c[1].to_string())
}

/// Motor reconocido junto al ejecutable y sus rutas de partidas. `name` es el nombre del juego.
pub fn detect(exe: &Path, name: &str, env: &SaveEnv) -> (Option<&'static str>, Vec<EngineLoc>) {
    let Some(root) = exe.parent() else { return (None, Vec::new()) };
    let raw_stem = exe.file_stem().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
    let stem = raw_stem
        .strip_suffix(".exe")
        .or_else(|| raw_stem.strip_suffix(".EXE"))
        .map(str::to_string)
        .unwrap_or(raw_stem);
    let keys: Vec<String> = [stem.as_str(), name, &root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()]
        .iter()
        .map(|k| norm_key(k))
        .filter(|k| !k.is_empty())
        .collect();
    let strict_keys: Vec<String> = keys
        .iter()
        .filter(|k| {
            !GENERIC_KEYS.contains(&k.as_str())
                && (if k.is_ascii() { k.len() >= 4 } else { k.chars().count() >= 2 })
        })
        .cloned()
        .collect();
    let local_low = env.home.join("AppData/LocalLow");
    let mut out: Vec<EngineLoc> = Vec::new();
    let mut add = |engine: &'static str, pattern: String, kind: LocKind| out.push(EngineLoc { pattern, kind, engine });
    let r = s(root);
    let engine: Option<&'static str>;

    if has(root, "renpy") && has(root, "game") {
        engine = Some("Ren'Py");
        add("Ren'Py", format!("{r}/game/saves"), LocKind::Path);
        let base = env.appdata.join("RenPy");
        match renpy_save_dir(root) {
            Some(d) => add("Ren'Py", s(&base.join(d)), LocKind::Path),
            None => {
                for d in dirs_named(&base, &keys) {
                    add("Ren'Py", s(&d), LocKind::Path);
                }
            }
        }
    } else if has(root, "www/js/rpg_core.js") || has(root, "www/js/rpg_managers.js") {
        engine = Some("RPG Maker MV");
        add("RPG Maker MV", format!("{r}/www/save"), LocKind::Path);
    } else if has(root, "js/rmmz_core.js") {
        engine = Some("RPG Maker MZ");
        add("RPG Maker MZ", format!("{r}/save"), LocKind::Path);
    } else if has(root, "RPG_RT.ldb") || has(root, "RPG_RT.lmt") {
        engine = Some("RPG Maker 2000/2003");
        add("RPG Maker 2000/2003", format!("{r}/Save*.lsd"), LocKind::Path);
    } else if has(root, "Game.ini") && (any_ext(root, &["rgss3a", "rgss2a", "rgssad"]) || has(root, "Data")) {
        engine = Some("RPG Maker XP/VX/VX Ace");
        for ext in ["rvdata2", "rvdata", "rxdata"] {
            add("RPG Maker XP/VX/VX Ace", format!("{r}/Save*.{ext}"), LocKind::Path);
        }
    } else if has(root, "Data.wolf") || has(root, "Data/BasicData") || has(root, "Data/BasicData.wolf") {
        engine = Some("Wolf RPG Editor");
        add("Wolf RPG Editor", format!("{r}/Save"), LocKind::Path);
        add("Wolf RPG Editor", format!("{r}/Data/Save"), LocKind::Path);
    } else if has(root, "data.xp3") || any_ext(root, &["xp3"]) {
        engine = Some("KiriKiri");
        add("KiriKiri", format!("{r}/savedata"), LocKind::Path);
    } else if has(root, "BGI.exe") || has(root, "BGI.gdb") || has(root, "sysgrp.arc") || has(root, "data01000.arc") {
        engine = Some("BGI / Ethornell");
        add("BGI / Ethornell", format!("{r}/savedata"), LocKind::Path);
        add("BGI / Ethornell", format!("{r}/save"), LocKind::Path);
    } else if any_ext(root, &["pfs"]) {
        engine = Some("Artemis Engine");
        add("Artemis Engine", format!("{r}/save"), LocKind::Path);
        add("Artemis Engine", format!("{r}/savedata"), LocKind::Path);
    } else if has(root, "cs2.exe") || (any_ext(root, &["int"]) && has(root, "startup.xml")) {
        engine = Some("CatSystem2");
        add("CatSystem2", format!("{r}/save"), LocKind::Path);
        add("CatSystem2", format!("{r}/savedata"), LocKind::Path);
    } else if has(root, "SiglusEngine.exe") || has(root, "Gameexe.dat") || stem.to_ascii_lowercase().starts_with("siglusengine") {
        engine = Some("SiglusEngine");
        add("SiglusEngine", format!("{r}/savedata"), LocKind::Path);
    } else if has(root, "onscripter-ru.exe") || has(root, "arc.nsa") || has(root, "nscript.dat") {
        engine = Some("ONScripter");
        add("ONScripter", format!("{r}/mysav"), LocKind::Path);
        add("ONScripter", format!("{r}/save"), LocKind::Path);
        for d in dirs_named(&env.appdata, &strict_keys) {
            add("ONScripter", s(&d), LocKind::Path);
        }
    } else if any_ext(root, &["ypf"]) {
        engine = Some("YU-RIS");
        add("YU-RIS", format!("{r}/save"), LocKind::Path);
        add("YU-RIS", format!("{r}/savedata"), LocKind::Path);
    } else if has(root, "AdvHD.exe") || has(root, "Rio.arc") {
        engine = Some("AdvHD");
        add("AdvHD", format!("{r}/save"), LocKind::Path);
        add("AdvHD", format!("{r}/savedata"), LocKind::Path);
    } else if has(root, "data.win") || has(root, "game.unx") || has(root, "audiogroup1.dat") {
        engine = Some("GameMaker");
        if !stem.is_empty() {
            add("GameMaker", s(&env.local_appdata.join(&stem)), LocKind::Path);
        }
        for d in dirs_named(&env.local_appdata, &strict_keys) {
            add("GameMaker", s(&d), LocKind::Path);
        }
    } else if let Some((company, product)) = unity_info(root) {
        engine = Some("Unity");
        add("Unity", s(&local_low.join(&company).join(&product)), LocKind::Path);
        add("Unity", format!(r"HKEY_CURRENT_USER\Software\{company}\{product}"), LocKind::Registry);
    } else if has(root, "UnityPlayer.dll") {
        engine = Some("Unity");
        for d in dirs_named_nested(&local_low, &strict_keys, 2) {
            add("Unity", s(&d), LocKind::Path);
        }
    } else if let Some((ue_root, project)) = unreal_project(root) {
        engine = Some("Unreal Engine");
        add("Unreal Engine", s(&env.local_appdata.join(&project).join("Saved/SaveGames")), LocKind::Path);
        add("Unreal Engine", s(&ue_root.join(&project).join("Saved/SaveGames")), LocKind::Path);
        add("Unreal Engine", s(&env.documents.join("My Games").join(&project).join("Saved/SaveGames")), LocKind::Path);
    } else if has(root, &format!("{stem}.pck")) {
        engine = Some("Godot");
        for d in dirs_named(&env.appdata.join("Godot/app_userdata"), &keys) {
            add("Godot", s(&d), LocKind::Path);
        }
        for d in dirs_named(&env.appdata, &keys) {
            add("Godot", s(&d), LocKind::Path);
        }
    } else if has(root, "nw.dll") || has(root, "nw_elf.dll") {
        engine = Some("NW.js");
        if let Some(n) = package_name(&root.join("package.json")) {
            let ud = env.local_appdata.join(&n).join("User Data/Default");
            add("NW.js", s(&ud.join("Local Storage")), LocKind::Path);
            add("NW.js", s(&ud.join("IndexedDB")), LocKind::Path);
        }
    } else if has(root, "resources/app.asar") || has(root, "resources/app") {
        engine = Some("Electron");
        let mut names: Vec<String> = package_name(&root.join("resources/app/package.json")).into_iter().collect();
        names.push(stem.clone());
        for n in names {
            let d = env.appdata.join(&n);
            add("Electron", s(&d.join("Local Storage")), LocKind::Path);
            add("Electron", s(&d.join("IndexedDB")), LocKind::Path);
        }
    } else {
        engine = None;
    }

    // Si se reconoce un AppID de Steam (steam_appid.txt, steam-emu o appmanifest ACF), probar Steam userdata
    // y carpetas habituales de emuladores de Steam (solo se mostraran las que existan en disco).
    if let Some(appid) = super::manifest::detect_steam_appid(exe) {
        if let Some(steam) = env.steam.as_deref() {
            add("Steam", s(&steam.join("userdata").join("*").join(appid.to_string()).join("remote")), LocKind::Path);
        }
        let emu_roots: [(&str, PathBuf); 7] = [
            ("Steam (GSE)", env.appdata.join("GSE Saves")),
            ("Steam (Goldberg)", env.appdata.join("Goldberg SteamEmu Saves")),
            ("Steam (RUNE)", env.public.join("Documents/Steam/RUNE")),
            ("Steam (CODEX)", env.public.join("Documents/Steam/CODEX")),
            ("Steam (EMPRESS)", env.public.join("Documents/EMPRESS")),
            ("Steam (SmartSteamEmu)", env.appdata.join("SmartSteamEmu")),
            ("Steam (CODEX)", env.appdata.join("Steam/CODEX")),
        ];
        for (label, base) in emu_roots {
            let candidate = base.join(appid.to_string());
            if candidate.exists() {
                add(label, s(&candidate), LocKind::Path);
            }
        }
    }

    // Carpetas con nombre de partidas junto al juego (hasta dos niveles), con o sin motor reconocido.
    for e in walkdir::WalkDir::new(root).min_depth(1).max_depth(2).into_iter().flatten() {
        if e.file_type().is_dir() && SAVE_DIR_NAMES.contains(&e.file_name().to_string_lossy().to_lowercase().as_str()) {
            out.push(EngineLoc { pattern: s(e.path()), kind: LocKind::Path, engine: "Carpeta de partidas" });
        }
    }

    // Busqueda por nombre en las carpetas habituales de Windows (hasta <Empresa>/<Juego>, solo carpetas con archivos).
    if !strict_keys.is_empty() {
        let saved_games = env.home.join("Saved Games");
        let my_games = env.documents.join("My Games");
        let roots: [(&Path, usize); 6] = [
            (&local_low, 2),
            (&env.local_appdata, 2),
            (&env.appdata, 2),
            (&my_games, 1),
            (&env.documents, 2),
            (&saved_games, 2),
        ];
        for (base, depth) in roots {
            for d in dirs_named_nested(base, &strict_keys, depth) {
                out.push(EngineLoc { pattern: s(&d), kind: LocKind::Path, engine: "Búsqueda por nombre" });
            }
        }
    }
    (engine, out)
}

/// Unreal: la carpeta con `Engine/` (el ejecutable puede estar en `<Proyecto>/Binaries/Win64`) y el proyecto.
fn unreal_project(exe_dir: &Path) -> Option<(PathBuf, String)> {
    for a in exe_dir.ancestors().take(4) {
        if !a.join("Engine").is_dir() {
            continue;
        }
        let rd = fs::read_dir(a).ok()?;
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if n != "Engine" && e.path().join("Binaries").is_dir() {
                return Some((a.to_path_buf(), n));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(p: &Path) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, b"x").unwrap();
    }

    fn env(home: &Path) -> SaveEnv {
        SaveEnv {
            home: home.to_path_buf(),
            appdata: home.join("AppData/Roaming"),
            local_appdata: home.join("AppData/Local"),
            documents: home.join("Documents"),
            public: home.join("Public"),
            program_data: home.join("ProgramData"),
            win_dir: home.join("Windows"),
            user_name: "yo".into(),
            steam: None,
        }
    }

    fn pats(v: &[EngineLoc]) -> Vec<String> {
        v.iter().map(|l| l.pattern.rsplit('/').take(2).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("/")).collect()
    }

    #[test]
    fn renpy_uses_options_or_matching_appdata_dir() {
        let d = tempfile::tempdir().unwrap();
        let g = d.path().join("DDLC");
        touch(&g.join("renpy/a.py"));
        touch(&g.join("DDLC.exe"));
        fs::create_dir_all(g.join("game")).unwrap();
        let e = env(&d.path().join("home"));
        fs::create_dir_all(e.appdata.join("RenPy/DDLC-1454445547")).unwrap();
        fs::create_dir_all(e.appdata.join("RenPy/Otro-1")).unwrap();
        let (eng, locs) = detect(&g.join("DDLC.exe"), "Doki Doki", &e);
        assert_eq!(eng, Some("Ren'Py"));
        assert_eq!(pats(&locs), vec!["game/saves", "RenPy/DDLC-1454445547"]);
        fs::write(g.join("game/options.rpy"), "define config.save_directory = \"Mio-123\"\n").unwrap();
        assert_eq!(pats(&detect(&g.join("DDLC.exe"), "x", &e).1)[1], "RenPy/Mio-123");
    }

    #[test]
    fn other_engines() {
        let d = tempfile::tempdir().unwrap();
        let e = env(&d.path().join("home"));
        let mv = d.path().join("mv");
        touch(&mv.join("www/js/rpg_core.js"));
        assert_eq!(detect(&mv.join("Game.exe"), "x", &e).0, Some("RPG Maker MV"));
        let kk = d.path().join("kk");
        touch(&kk.join("data.xp3"));
        fs::create_dir_all(kk.join("savedata")).unwrap();
        let (eng, locs) = detect(&kk.join("game.exe"), "x", &e);
        assert_eq!(eng, Some("KiriKiri"));
        // La carpeta savedata sale por el motor y por el nombre: se deduplica mas tarde.
        assert_eq!(pats(&locs), vec!["kk/savedata", "kk/savedata"]);
        let un = d.path().join("un");
        fs::create_dir_all(un.join("Juego_Data")).unwrap();
        fs::write(un.join("Juego_Data/app.info"), "Empresa\nProducto").unwrap();
        let (eng, locs) = detect(&un.join("Juego.exe"), "x", &e);
        assert_eq!(eng, Some("Unity"));
        assert!(locs[0].pattern.ends_with("AppData/LocalLow/Empresa/Producto"));
        assert_eq!((locs[1].kind, locs[1].pattern.as_str()), (LocKind::Registry, r"HKEY_CURRENT_USER\Software\Empresa\Producto"));
        let ue = d.path().join("ue");
        fs::create_dir_all(ue.join("Engine")).unwrap();
        touch(&ue.join("Proy/Binaries/Win64/Proy-Win64-Shipping.exe"));
        let (eng, locs) = detect(&ue.join("Proy/Binaries/Win64/Proy-Win64-Shipping.exe"), "x", &e);
        assert_eq!(eng, Some("Unreal Engine"));
        assert!(locs[0].pattern.ends_with("AppData/Local/Proy/Saved/SaveGames"));
        let plain = d.path().join("plain");
        fs::create_dir_all(plain.join("Saves")).unwrap();
        let (eng, locs) = detect(&plain.join("p.exe"), "x", &e);
        assert_eq!((eng, locs.len(), locs[0].engine), (None, 1, "Carpeta de partidas"));
    }

    #[test]
    fn extended_engines_steam_emus_and_name_search() {
        let d = tempfile::tempdir().unwrap();
        let mut e = env(&d.path().join("home"));
        e.steam = Some(d.path().join("Steam"));

        // GameMaker
        let gm = d.path().join("gm");
        touch(&gm.join("data.win"));
        let (eng, locs) = detect(&gm.join("Undertale.exe"), "Undertale", &e);
        assert_eq!(eng, Some("GameMaker"));
        assert!(locs.iter().any(|l| l.pattern.ends_with("AppData/Local/Undertale")));

        // Unity sin app.info (UnityPlayer.dll + búsqueda LocalLow/<Empresa>/<Juego>)
        let u2 = d.path().join("u2");
        touch(&u2.join("UnityPlayer.dll"));
        touch(&e.home.join("AppData/LocalLow/LEVEL5 Inc/LaytonWorld/save01.dat"));
        let (eng, locs) = detect(&u2.join("LaytonWorld.exe"), "LaytonWorld", &e);
        assert_eq!(eng, Some("Unity"));
        assert!(locs.iter().any(|l| l.pattern.ends_with("AppData/LocalLow/LEVEL5 Inc/LaytonWorld")));

        // Novelas visuales: BGI y SiglusEngine
        let bgi = d.path().join("bgi");
        touch(&bgi.join("BGI.gdb"));
        assert_eq!(detect(&bgi.join("game.exe"), "x", &e).0, Some("BGI / Ethornell"));
        let sig = d.path().join("sig");
        touch(&sig.join("Gameexe.dat"));
        assert_eq!(detect(&sig.join("SiglusEngine.exe"), "x", &e).0, Some("SiglusEngine"));

        // Steam AppID -> userdata y emulador GSE
        let st = d.path().join("st");
        touch(&st.join("steam_appid.txt"));
        fs::write(st.join("steam_appid.txt"), "99999").unwrap();
        touch(&e.appdata.join("GSE Saves/99999/remote/save.bin"));
        let (_, locs) = detect(&st.join("custom.exe"), "Custom", &e);
        assert!(locs.iter().any(|l| l.pattern.ends_with("Steam/userdata/*/99999/remote")));
        assert!(locs.iter().any(|l| l.pattern.ends_with("GSE Saves/99999")));

        // Búsqueda por nombre en Saved Games (ignora carpetas vacías y carpetas del sistema)
        let custom = d.path().join("custom_game");
        touch(&custom.join("LaytonSteam.exe"));
        touch(&e.home.join("Saved Games/LaytonSteam/slot1.sav"));
        fs::create_dir_all(e.appdata.join("Microsoft/LaytonSteam")).unwrap();
        touch(&e.appdata.join("Microsoft/LaytonSteam/no.dat"));
        let (_, locs) = detect(&custom.join("LaytonSteam.exe"), "LaytonSteam", &e);
        assert!(locs.iter().any(|l| l.engine == "Búsqueda por nombre" && l.pattern.ends_with("Saved Games/LaytonSteam")));
        assert!(!locs.iter().any(|l| l.pattern.contains("Microsoft")));
    }
}
