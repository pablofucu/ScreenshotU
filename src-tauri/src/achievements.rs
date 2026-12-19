//! Comandos Tauri, sincronizacion automatica y vigilancia en vivo para el sistema de logros.
use crate::state::AppState;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use visor_core::achievements::{
    self as core, calculate_summary, classify_game, decode_text_bytes, ensure_cached_icons,
    fetch_steam_app_name, fetch_steam_game_achievements, find_app_id_with_steam,
    find_gse_injection_targets, find_runtime_sources, find_schema_file, find_steam_schema_bin,
    find_tenoke_ini, has_steam_integration, normalize_variant, parse_ini_runtime,
    parse_runtime_json, parse_schema_json, parse_steam_schema_bin, parse_steam_user_stats_bin,
    parse_tenoke_schema, scan_local_steam_index, search_steam_app_id, steam_title_match_key,
    write_gse_schema_if_missing, Achievement, AchievementSummary, GameDetection, RuntimeKind,
    SteamBitDef,
};
use visor_core::games::{norm_key, Game};
use visor_core::saves::SaveEnv;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnlockEvent {
    pub app_id: String,
    pub achievement: Achievement,
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Sube desde carpetas tipicas de binarios (`Binaries/Win64`, `bin/Win32`, `win64_bin`...) hasta la raiz del juego
/// sin salirse nunca a carpetas contenedor (`Games`, `common`, raiz de disco).
fn effective_game_root(dir: &Path) -> PathBuf {
    const WRAPPERS: &[&str] = &[
        "win64",
        "win32",
        "win64_bin",
        "x64",
        "x86",
        "x86_64",
        "binaries",
        "bin",
        "retail",
    ];
    const CONTAINERS: &[&str] = &["games", "visual novels", "common", "steamapps"];
    let mut cur = dir.to_path_buf();
    for _ in 0..3 {
        let Some(name) = cur.file_name().and_then(|n| n.to_str()) else {
            break;
        };
        if !WRAPPERS.iter().any(|w| name.eq_ignore_ascii_case(w)) {
            break;
        }
        let Some(parent) = cur.parent() else { break };
        if parent.parent().is_none() {
            break;
        }
        let p_name = parent
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if CONTAINERS.iter().any(|c| *c == p_name) {
            break;
        }
        cur = parent.to_path_buf();
    }
    // Si es un subproyecto Unreal (`<Raiz>\<Proyecto>\Binaries\Win64`), subir un nivel si existe `<Raiz>\Engine`.
    if let Some(parent) = cur.parent() {
        if parent.parent().is_some() {
            let p_name = parent
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if !CONTAINERS.iter().any(|c| *c == p_name)
                && !cur
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case("engine"))
                && parent.join("Engine").is_dir()
            {
                cur = parent.to_path_buf();
            }
        }
    }
    cur
}

fn game_dir_of(g: &Game) -> (Option<PathBuf>, Option<PathBuf>) {
    let exe_path = g.launch.command().map(|(exe, _)| PathBuf::from(exe));
    let raw_dir = g
        .install_dir
        .as_ref()
        .map(PathBuf::from)
        .or_else(|| exe_path.as_ref().and_then(|e| e.parent().map(|p| p.to_path_buf())));
    let root_dir = raw_dir.map(|d| effective_game_root(&d));
    (root_dir, exe_path)
}

/// Resuelve el AppID y directorio raiz de instalacion de un juego de la biblioteca.
fn resolve_game_info(
    state: &AppState,
    game_id: &str,
    app_id_hint: Option<&str>,
) -> (Option<String>, Option<PathBuf>) {
    let (game_dir, exe_path, is_steam_id) = {
        let games = state.games.lock().unwrap_or_else(|e| e.into_inner());
        match games.iter().find(|g| g.id == game_id) {
            Some(g) => {
                let (d, e) = game_dir_of(g);
                (d, e, g.id.strip_prefix("steam:").map(str::to_string))
            }
            None => (None, None, game_id.strip_prefix("steam:").map(str::to_string)),
        }
    };

    if let Some(hint) = app_id_hint {
        let trimmed = hint.trim();
        if !trimmed.is_empty() {
            return (Some(trimmed.to_string()), game_dir);
        }
    }

    if let Some(id) = is_steam_id {
        return (Some(id), game_dir);
    }

    // Si el enlace ya fue reparado manualmente o por store_repair, prevalece sobre un steam_appid.txt corrupto en disco.
    let cached_link = state
        .db
        .with(|c| core::game_steam_app_get_with_source(c, game_id))
        .ok()
        .flatten();
    if let Some((ref cached_id, ref src)) = cached_link {
        if src == "store_repair" || src == "manual" {
            return (Some(cached_id.clone()), game_dir);
        }
    }

    let env = crate::saves::sys_env();
    if let Some(ref dir) = game_dir {
        if let Some(id) = find_app_id_with_steam(dir, exe_path.as_deref(), env.steam.as_deref()) {
            let _ = state
                .db
                .with(|c| core::game_steam_app_set(c, game_id, &id, "disk", now_secs()));
            return (Some(id), game_dir);
        }
    }

    if let Some((cached_id, _)) = cached_link {
        return (Some(cached_id), game_dir);
    }

    (Some(game_id.to_string()), game_dir)
}

fn is_numeric_app_id(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn has_only_raw_names(list: &[Achievement]) -> bool {
    !list.is_empty()
        && list
            .iter()
            .all(|a| a.display_name.trim().is_empty() || a.display_name == a.api_name)
        && list.iter().all(|a| a.description.trim().is_empty())
}

fn file_mtime_secs(p: &Path) -> i64 {
    std::fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or_else(now_secs)
}

/// Fallos recientes al pedir esquemas a Steam Web API (evita reintentar en cada apertura).
static SCHEMA_FAILED: std::sync::Mutex<Vec<(String, i64)>> = std::sync::Mutex::new(Vec::new());
const SCHEMA_RETRY_SECS: i64 = 3600;

fn parse_runtime_source(
    src: &core::RuntimeSource,
    steam_defs: Option<&[SteamBitDef]>,
) -> HashMap<String, (bool, Option<i64>)> {
    match src.kind {
        RuntimeKind::GseJson => std::fs::read(&src.path)
            .ok()
            .map(|b| decode_text_bytes(&b))
            .and_then(|txt| parse_runtime_json(&txt).ok())
            .unwrap_or_default(),
        RuntimeKind::Ini => std::fs::read(&src.path)
            .ok()
            .map(|b| decode_text_bytes(&b))
            .map(|txt| parse_ini_runtime(&txt))
            .unwrap_or_default(),
        RuntimeKind::SteamUserStatsBin => {
            let Some(defs) = steam_defs else {
                return HashMap::new();
            };
            std::fs::read(&src.path)
                .ok()
                .and_then(|b| parse_steam_user_stats_bin(&b, defs).ok())
                .unwrap_or_default()
        }
    }
}

/// Sincroniza un juego concreto (progreso en todas las fuentes + esquema local/Steam + inyeccion GSE).
fn sync_one_game(
    state: &AppState,
    env: &SaveEnv,
    game_id: &str,
    app_id: &str,
    game_dir: Option<&Path>,
    allow_network: bool,
) -> Vec<Achievement> {
    let dir_ref = game_dir.unwrap_or_else(|| Path::new("."));
    let icon_cache_root = state.cache_dir.join("ach_icons");

    // 1. Esquema binario local de Steam (necesario para decodificar UserGameStats_*.bin y util como respaldo)
    let steam_defs: Option<Vec<SteamBitDef>> = find_steam_schema_bin(app_id, env).and_then(|p| {
        let bytes = std::fs::read(p).ok()?;
        parse_steam_schema_bin(app_id, &bytes).ok().map(|(_, defs)| defs)
    });

    // 2. Leer TODOS los runtime files encontrados (GSE, Goldberg, RUNE, CODEX, SkidRow, Steam .bin)
    let sources = find_runtime_sources(app_id, dir_ref, env);
    for src in &sources {
        let map = parse_runtime_source(src, steam_defs.as_deref());
        if map.is_empty() {
            continue;
        }
        let fallback_ts = file_mtime_secs(&src.path);
        let ev_str = src.path.to_string_lossy();
        let _ = state.db.with(|c| {
            for (api_name, (earned, time_opt)) in map {
                if earned {
                    let ts = time_opt.unwrap_or(fallback_ts);
                    let _ = core::unlock_record(c, app_id, &api_name, ts, src.source_label, Some(&ev_str));
                }
            }
            Ok::<_, anyhow::Error>(())
        });
    }

    // 3. Cargar esquema local de disco si existe (`steam_settings/achievements.json`)
    let mut has_local_json_schema = false;
    if let Some(dir) = game_dir {
        if let Some(schema_path) = find_schema_file(dir) {
            if let Ok(bytes) = std::fs::read(&schema_path) {
                let content = decode_text_bytes(&bytes);
                let base = schema_path.parent();
                if let Ok(schema_list) = parse_schema_json(app_id, &content, base) {
                    if !schema_list.is_empty() {
                        if !has_only_raw_names(&schema_list) {
                            has_local_json_schema = true;
                        }
                        if allow_network {
                            fetch_missing_icons(app_id, base, &schema_list);
                        }
                        let _ = state.db.with(|c| core::achievements_save(c, app_id, &schema_list));
                    }
                }
            }
        } else if let Some(tenoke_path) = find_tenoke_ini(dir) {
            if let Ok(bytes) = std::fs::read(&tenoke_path) {
                let txt = decode_text_bytes(&bytes);
                let list = parse_tenoke_schema(app_id, &txt, Some(&icon_cache_root.join(app_id)));
                if !list.is_empty() {
                    let _ = state.db.with(|c| core::achievements_save(c, app_id, &list));
                }
            }
        }
    }

    // Si hay esquema binario de Steam y aun no tenemos esquema JSON, guardarlo como base local offline
    if !has_local_json_schema {
        if let Some(ref defs) = steam_defs {
            if !defs.is_empty() {
                let steam_list: Vec<Achievement> = defs.iter().map(|d| d.achievement.clone()).collect();
                let _ = state.db.with(|c| core::achievements_save(c, app_id, &steam_list));
            }
        }
    }

    // 4. Si falta esquema completo (p.ej. Pukey Goddess Shot Trick, RUNE, CODEX, SkidRow, TENOKE) -> Steam Web API
    let db_now = state
        .db
        .with(|c| core::achievements_load(c, app_id))
        .unwrap_or_default();

    let need_api_schema = allow_network
        && is_numeric_app_id(app_id)
        && !has_local_json_schema
        && (db_now.is_empty() || has_only_raw_names(&db_now))
        && {
            let now = now_secs();
            let recently_failed = SCHEMA_FAILED
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .iter()
                .any(|(a, t)| a == app_id && now - *t < SCHEMA_RETRY_SECS);
            !recently_failed && state.db.with(|c| core::schema_fetch_is_stale(c, app_id, now))
        };

    if need_api_schema {
        match fetch_steam_game_achievements(app_id, Some(&icon_cache_root)) {
            Ok((api_list, rarities)) => {
                let now = now_secs();
                let _ = state
                    .db
                    .with(|c| core::schema_fetch_store(c, app_id, api_list.len(), now));
                if !rarities.is_empty() {
                    if let Ok(id_num) = app_id.parse::<i64>() {
                        let _ = state.db.with(|c| core::rarity_store(c, id_num, &rarities, now));
                    }
                }
                if !api_list.is_empty() {
                    let _ = state.db.with(|c| core::achievements_save(c, app_id, &api_list));
                }
            }
            Err(e) => {
                eprintln!("[logros] no se pudo obtener esquema Steam de {app_id}: {e}");
                let mut failed = SCHEMA_FAILED.lock().unwrap_or_else(|e| e.into_inner());
                failed.retain(|(a, _)| a != app_id);
                failed.push((app_id.to_string(), now_secs()));
            }
        }
    }

    // 5. Inyeccion automatica de `achievements.json` en todas las carpetas Goldberg/GSE elegibles
    //    (incluye Goldberg clasico 1,1-2,0 MB, gbe_fork >= 3,5 MB y achievements.json vacios de 0 bytes).
    if let Some(dir) = game_dir {
        let targets = find_gse_injection_targets(dir);
        if !targets.is_empty() {
            let schema_for_gse = state
                .db
                .with(|c| core::achievements_load(c, app_id))
                .unwrap_or_default();
            if !schema_for_gse.is_empty() {
                for settings_dir in targets {
                    match write_gse_schema_if_missing(&settings_dir, app_id, &schema_for_gse) {
                        Ok(true) => eprintln!(
                            "[logros] inyectado achievements.json ({} logros) en {}",
                            schema_for_gse.len(),
                            settings_dir.display()
                        ),
                        Ok(false) => {}
                        Err(e) => eprintln!(
                            "[logros] no se pudo inyectar achievements.json en {}: {e}",
                            settings_dir.display()
                        ),
                    }
                }
            }
        }
    }

    // 6. Cargar lista final desde SQLite + cachear iconos pendientes + rarezas
    let mut list = state
        .db
        .with(|c| core::achievements_load(c, app_id))
        .unwrap_or_default();

    if list.is_empty() && app_id != game_id {
        if let Ok(l2) = state.db.with(|c| core::achievements_load(c, game_id)) {
            if !l2.is_empty() {
                list = l2;
            }
        }
    }

    if allow_network && !list.is_empty() && is_numeric_app_id(app_id) {
        ensure_cached_icons(app_id, &icon_cache_root, &mut list);
    }

    state.db.with(|c| core::apply_rarity(c, app_id, &mut list));
    list
}

/// Sincroniza schema y runtime desde disco/Steam hacia la base SQLite y devuelve `(app_id, logros)`.
pub fn sync_achievements_from_disk(
    state: &AppState,
    game_id: &str,
    app_id_opt: Option<&str>,
) -> Result<(String, Vec<Achievement>), String> {
    let (app_id, game_dir) = resolve_game_info(state, game_id, app_id_opt);
    let app_id = app_id.ok_or_else(|| "No se pudo determinar el AppID del juego".to_string())?;
    let env = crate::saves::sys_env();
    let list = sync_one_game(state, &env, game_id, &app_id, game_dir.as_deref(), true);
    Ok((app_id, list))
}

#[tauri::command]
pub async fn get_game_achievements(
    app: AppHandle,
    game_id: String,
    app_id: Option<String>,
) -> Result<Vec<Achievement>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let (resolved_id, mut list) = sync_achievements_from_disk(&state, &game_id, app_id.as_deref())?;
        for a in &mut list {
            a.icon = inline_icon(a.icon.take());
            a.icon_gray = inline_icon(a.icon_gray.take());
        }
        if !list.is_empty() {
            refresh_rarity_in_background(&app, &resolved_id);
        }
        Ok(list)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Logro de la semana para el resumen: el del nucleo mas el juego de la biblioteca al que pertenece.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WeekAch {
    pub game_id: String,
    pub display_name: String,
    pub icon: Option<String>,
    /// Segundos epoch.
    pub unlocked_at: i64,
    pub pct: Option<f32>,
}

/// AppID -> id de juego, calculado una vez mientras no cambie la lista de juegos ni sus rutas.
type GamesSig = Vec<(String, Option<String>, Option<String>)>;
static APP_TO_GAME: std::sync::Mutex<Option<(GamesSig, HashMap<String, String>)>> = std::sync::Mutex::new(None);

fn invalidate_app_to_game_cache() {
    *APP_TO_GAME.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn game_for_app(state: &AppState, app_id: &str) -> Option<String> {
    let valid_library_ids: HashSet<String> = {
        let mut set = HashSet::new();
        let games = state.games.lock().unwrap_or_else(|e| e.into_inner());
        for g in games.iter() {
            set.insert(g.id.clone());
        }
        let titles = state.lib_titles.lock().unwrap_or_else(|e| e.into_inner());
        for t in titles.iter() {
            set.insert(t.key.clone());
        }
        set
    };

    let sig: GamesSig = {
        let games = state.games.lock().unwrap_or_else(|e| e.into_inner());
        games
            .iter()
            .map(|g| (g.id.clone(), g.install_dir.clone(), g.launch.command().map(|(exe, _)| exe.to_string())))
            .collect()
    };

    // 1. Lo barato primero: el id del juego ya es el AppID o `steam:<AppID>`.
    let steam = format!("steam:{app_id}");
    if let Some((id, _, _)) = sig.iter().find(|(id, _, _)| *id == steam || id == app_id) {
        return Some(id.clone());
    }

    // 2. Enlaces persistidos en SQLite (solo si el juego sigue dentro de la biblioteca actual).
    if let Ok(links) = state.db.with(core::game_steam_app_all) {
        if let Some((gid, _)) = links
            .iter()
            .find(|(gid, aid)| aid.as_str() == app_id && (valid_library_ids.is_empty() || valid_library_ids.contains(*gid)))
        {
            return Some(gid.clone());
        }
    }

    if let Some(hit) = APP_TO_GAME
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .filter(|(s, _)| *s == sig)
        .map(|(_, m)| m.get(app_id).cloned())
    {
        if hit.is_some() {
            return hit;
        }
    }

    // 3. Construir desde disco fuera del lock de APP_TO_GAME.
    let mut map = HashMap::new();
    for (id, _, _) in &sig {
        if let (Some(app), _) = resolve_game_info(state, id, None) {
            map.entry(app).or_insert_with(|| id.clone());
        }
    }
    let out = map.get(app_id).cloned();
    *APP_TO_GAME.lock().unwrap_or_else(|e| e.into_inner()) = Some((sig, map));
    out
}

/// Logros desbloqueados entre `from_ms` y `to_ms` (resumen semanal). Solo lee la BD.
/// Los logros de juegos que no estan en la biblioteca se descartan.
#[tauri::command]
pub async fn week_achievements(app: AppHandle, from_ms: i64, to_ms: i64) -> Result<Vec<WeekAch>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let list = state
            .db
            .with(|c| core::unlocks_between(c, from_ms.div_euclid(1000), to_ms.div_euclid(1000)))
            .map_err(|e| e.to_string())?;
        let mut out = Vec::with_capacity(list.len());
        for u in list {
            let Some(game_id) = game_for_app(&state, &u.app_id) else { continue };
            out.push(WeekAch { game_id, display_name: u.display_name, icon: inline_icon(u.icon), unlocked_at: u.unlocked_at, pct: u.pct });
        }
        Ok(out)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Resumen de logros de un juego concreto de la biblioteca para la vitrina global.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameAchOverview {
    pub game_id: String,
    pub app_id: String,
    pub total: usize,
    pub unlocked: usize,
    pub rare_unlocked: usize,
    pub last_unlocked_at: Option<i64>,
    /// `[conseguidos, total]` por nivel: 0 legendario … 4 comun, 5 sin rareza.
    pub levels: [[usize; 2]; 6],
}

/// Logro individual dentro de las listas recientes o más raros de la vitrina global.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalAchItem {
    pub game_id: String,
    pub app_id: String,
    pub api_name: String,
    pub display_name: String,
    pub description: String,
    pub icon: Option<String>,
    pub unlocked_at: i64,
    pub pct: Option<f32>,
}

/// Vitrina global de logros (solo juegos de la biblioteca actual).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AchievementsOverview {
    pub total_unlocked: usize,
    pub total_achievements: usize,
    pub completed_games: usize,
    pub rare_unlocked: usize,
    pub games: Vec<GameAchOverview>,
    pub recent: Vec<GlobalAchItem>,
    pub rarest: Vec<GlobalAchItem>,
}

/// Agrega logros de toda la biblioteca desde SQLite (totales por juego, recientes y más raros).
#[tauri::command]
pub async fn achievements_overview(app: AppHandle) -> Result<AchievementsOverview, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let raw = state
            .db
            .with(|c| core::global_overview(c, 200, 200))
            .map_err(|e| e.to_string())?;

        let mut app_to_game: HashMap<String, Option<String>> = HashMap::new();
        let mut resolve = |app_id: &str| -> Option<String> {
            app_to_game
                .entry(app_id.to_string())
                .or_insert_with(|| game_for_app(&state, app_id))
                .clone()
        };

        let mut by_game: HashMap<String, GameAchOverview> = HashMap::new();
        for a in raw.apps {
            let Some(game_id) = resolve(&a.app_id) else { continue };
            let candidate = GameAchOverview {
                game_id: game_id.clone(),
                app_id: a.app_id,
                total: a.total,
                unlocked: a.unlocked,
                rare_unlocked: a.rare_unlocked,
                last_unlocked_at: a.last_unlocked_at,
                levels: a.levels,
            };
            match by_game.get_mut(&game_id) {
                Some(prev) => {
                    prev.total += candidate.total;
                    prev.unlocked += candidate.unlocked;
                    prev.rare_unlocked += candidate.rare_unlocked;
                    prev.last_unlocked_at = match (prev.last_unlocked_at, candidate.last_unlocked_at) {
                        (Some(a), Some(b)) => Some(a.max(b)),
                        (a, b) => a.or(b),
                    };
                    for i in 0..6 {
                        prev.levels[i][0] += candidate.levels[i][0];
                        prev.levels[i][1] += candidate.levels[i][1];
                    }
                    if candidate.unlocked > 0 && prev.app_id != candidate.app_id {
                        if candidate.unlocked >= prev.unlocked - candidate.unlocked {
                            prev.app_id = candidate.app_id;
                        }
                    }
                }
                None => {
                    by_game.insert(game_id, candidate);
                }
            }
        }

        let mut games: Vec<GameAchOverview> = by_game.into_values().collect();
        games.sort_by(|a, b| {
            let pct_a = if a.total > 0 { (a.unlocked * 1000) / a.total } else { 0 };
            let pct_b = if b.total > 0 { (b.unlocked * 1000) / b.total } else { 0 };
            b.unlocked
                .cmp(&a.unlocked)
                .then_with(|| pct_b.cmp(&pct_a))
                .then_with(|| b.last_unlocked_at.cmp(&a.last_unlocked_at))
                .then_with(|| a.game_id.cmp(&b.game_id))
        });

        let total_unlocked = games.iter().map(|g| g.unlocked).sum();
        let total_achievements = games.iter().map(|g| g.total).sum();
        let completed_games = games.iter().filter(|g| g.total > 0 && g.unlocked >= g.total).count();
        let rare_unlocked = games.iter().map(|g| g.rare_unlocked).sum();
        refresh_rarity_many_in_background(&app, games.iter().map(|g| g.app_id.clone()).collect());

        let mut recent = Vec::new();
        for u in raw.recent {
            if recent.len() >= 24 {
                break;
            }
            let Some(game_id) = resolve(&u.app_id) else { continue };
            recent.push(GlobalAchItem {
                game_id,
                app_id: u.app_id,
                api_name: u.api_name,
                display_name: u.display_name,
                description: u.description,
                icon: inline_icon(u.icon),
                unlocked_at: u.unlocked_at,
                pct: u.pct,
            });
        }

        let mut rarest = Vec::new();
        for u in raw.rarest {
            if rarest.len() >= 18 {
                break;
            }
            let Some(game_id) = resolve(&u.app_id) else { continue };
            rarest.push(GlobalAchItem {
                game_id,
                app_id: u.app_id,
                api_name: u.api_name,
                display_name: u.display_name,
                description: u.description,
                icon: inline_icon(u.icon),
                unlocked_at: u.unlocked_at,
                pct: u.pct,
            });
        }

        Ok(AchievementsOverview {
            total_unlocked,
            total_achievements,
            completed_games,
            rare_unlocked,
            games,
            recent,
            rarest,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Sincronizacion automatica en segundo plano de todos los juegos presentes en la biblioteca.
pub fn spawn_library_sync(app: &AppHandle) {
    let state = app.state::<AppState>();
    if state.ach_sync_busy.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    let _ = std::thread::Builder::new().name("ach-lib-sync".into()).spawn(move || {
        struct SyncGuard<'a>(&'a AppState);
        impl Drop for SyncGuard<'_> {
            fn drop(&mut self) {
                self.0.ach_sync_busy.store(false, Ordering::SeqCst);
            }
        }
        let state = app.state::<AppState>();
        let _guard = SyncGuard(&state);

        // Esperar brevemente tras el escaneo y nunca competir con una partida activa.
        std::thread::sleep(Duration::from_millis(1200));
        if crate::quiet::in_game() {
            return;
        }

        let env = crate::saves::sys_env();
        let idx = scan_local_steam_index(&env);
        let mut cached_names = state.db.with(core::steam_app_name_all).unwrap_or_default();

        // Construir mapa nombre normalizado -> AppID desde fuentes locales (manifests, cache y Steam Store)
        let mut name_to_app: HashMap<String, String> = HashMap::new();
        let mut add_name = |name: &str, app_id: &str| {
            let k1 = norm_key(name);
            if !k1.is_empty() {
                name_to_app.entry(k1).or_insert_with(|| app_id.to_string());
            }
            let k2 = steam_title_match_key(name);
            if k2.len() >= 3 {
                name_to_app.entry(k2).or_insert_with(|| app_id.to_string());
            }
        };

        for (aid, name, install_dir) in &idx.manifests {
            add_name(name, aid);
            add_name(install_dir, aid);
            if !cached_names.contains_key(aid) && !name.is_empty() {
                let _ = state.db.with(|c| core::steam_app_name_set(c, aid, name, now_secs()));
                cached_names.insert(aid.clone(), name.clone());
            }
        }

        for (aid, name) in &cached_names {
            if !name.is_empty() {
                add_name(name, aid);
            }
        }

        // Para carpetas de emuladores (CODEX/RUNE/GSE/SkidRow) sin nombre en cache, preferir Steam Store
        // (evita codenames internos de Valve como "Popcorn", "Tres", "S&amp;G", "Jaws" en UserGameStatsSchema_*.bin).
        for aid in &idx.emu_save_apps {
            if cached_names.contains_key(aid) {
                continue;
            }
            if crate::quiet::in_game() {
                return;
            }
            let mut resolved_name = String::new();
            if let Ok(Some(store_name)) = fetch_steam_app_name(aid) {
                resolved_name = store_name;
                std::thread::sleep(Duration::from_millis(120));
            } else if let Some(schema_path) = find_steam_schema_bin(aid, &env) {
                if let Ok(bytes) = std::fs::read(&schema_path) {
                    if let Ok((Some(gname), _)) = parse_steam_schema_bin(aid, &bytes) {
                        resolved_name = gname;
                    }
                }
            }
            if !resolved_name.is_empty() {
                add_name(&resolved_name, aid);
            }
            let _ = state.db.with(|c| core::steam_app_name_set(c, aid, &resolved_name, now_secs()));
            cached_names.insert(aid.clone(), resolved_name);
        }

        for aid in &idx.steam_stat_apps {
            if cached_names.contains_key(aid) {
                continue;
            }
            if let Some(schema_path) = find_steam_schema_bin(aid, &env) {
                if let Ok(bytes) = std::fs::read(&schema_path) {
                    if let Ok((Some(gname), _)) = parse_steam_schema_bin(aid, &bytes) {
                        add_name(&gname, aid);
                        let _ = state.db.with(|c| core::steam_app_name_set(c, aid, &gname, now_secs()));
                        cached_names.insert(aid.clone(), gname);
                    }
                }
            }
        }

        // Recoger SOLO titulos que estan en la biblioteca actual
        let games_map: HashMap<String, (Option<PathBuf>, Option<PathBuf>)> = {
            let games = state.games.lock().unwrap_or_else(|e| e.into_inner());
            games.iter().map(|g| (g.id.clone(), game_dir_of(g))).collect()
        };
        let lib_titles = state.lib_titles.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let existing_links = state.db.with(core::game_steam_app_all_with_source).unwrap_or_default();

        let match_by_title = |name: &str, folder: &str| -> Option<String> {
            let candidates = [name, folder];
            for cand in candidates {
                for key in [norm_key(cand), steam_title_match_key(cand)] {
                    if key.len() >= 3 {
                        if let Some(aid) = name_to_app.get(&key) {
                            return Some(aid.clone());
                        }
                    }
                }
                for sep in ['/', '&'] {
                    if cand.contains(sep) {
                        for part in cand.split(sep) {
                            for pk in [norm_key(part), steam_title_match_key(part)] {
                                if pk.len() >= 3 {
                                    if let Some(aid) = name_to_app.get(&pk) {
                                        return Some(aid.clone());
                                    }
                                }
                            }
                        }
                    }
                }
            }
            None
        };

        // (game_key, app_id, title_name, game_dir, link_source)
        let mut targets: Vec<(String, String, String, Option<PathBuf>, String)> = Vec::new();
        let mut seen_keys = HashSet::new();

        for t in &lib_titles {
            if t.platform.eq_ignore_ascii_case("switch") {
                continue;
            }
            if !seen_keys.insert(t.key.clone()) {
                continue;
            }
            let (game_dir, exe_path) = t
                .game_id
                .as_ref()
                .and_then(|gid| games_map.get(gid))
                .cloned()
                .unwrap_or((None, None));

            let existing = existing_links.get(&t.key);
            let mut resolved: Option<(String, String)> = if let Some(aid) = t.key.strip_prefix("steam:") {
                Some((aid.to_string(), "steam".to_string()))
            } else if let Some((aid, src)) = existing.filter(|(_, s)| s == "store_repair" || s == "manual") {
                Some((aid.clone(), src.clone()))
            } else if let Some(aid) = game_dir
                .as_deref()
                .and_then(|d| find_app_id_with_steam(d, exe_path.as_deref(), env.steam.as_deref()))
            {
                Some((aid, "disk".to_string()))
            } else if let Some((aid, src)) = existing {
                Some((aid.clone(), src.clone()))
            } else {
                None
            };

            if resolved.is_none() {
                if let Some(aid) = match_by_title(&t.name, &t.folder) {
                    resolved = Some((aid, "auto".to_string()));
                }
            }

            // Si el juego tiene DLL de Steam/emulador en disco pero ningun steam_appid.txt/.ini,
            // resolver su AppID oficial en Steam Store una sola vez.
            if resolved.is_none()
                && game_dir.as_deref().is_some_and(has_steam_integration)
                && !crate::quiet::in_game()
            {
                if let Ok(Some((aid, official_name))) = search_steam_app_id(&t.name) {
                    let _ = state.db.with(|c| core::steam_app_name_set(c, &aid, &official_name, now_secs()));
                    resolved = Some((aid, "store_search".to_string()));
                }
                std::thread::sleep(Duration::from_millis(120));
            }

            if let Some((aid, src)) = resolved {
                if existing.map(|(a, _)| a.as_str()) != Some(aid.as_str()) {
                    let _ = state.db.with(|c| core::game_steam_app_set(c, &t.key, &aid, &src, now_secs()));
                }
                targets.push((t.key.clone(), aid, t.name.clone(), game_dir, src));
            }
        }

        // Tambien juegos en `games` sin `lib_titles` (si los hubiera antes de montar carpetas)
        for (gid, (game_dir, exe_path)) in &games_map {
            if !seen_keys.insert(gid.clone()) {
                continue;
            }
            let existing = existing_links.get(gid);
            let resolved = if let Some(aid) = gid.strip_prefix("steam:") {
                Some((aid.to_string(), "steam".to_string()))
            } else if let Some((aid, src)) = existing.filter(|(_, s)| s == "store_repair" || s == "manual") {
                Some((aid.clone(), src.clone()))
            } else if let Some(aid) = game_dir
                .as_deref()
                .and_then(|d| find_app_id_with_steam(d, exe_path.as_deref(), env.steam.as_deref()))
            {
                Some((aid, "disk".to_string()))
            } else {
                existing.cloned()
            };
            if let Some((aid, src)) = resolved {
                if existing.map(|(a, _)| a.as_str()) != Some(aid.as_str()) {
                    let _ = state.db.with(|c| core::game_steam_app_set(c, gid, &aid, &src, now_secs()));
                }
                targets.push((gid.clone(), aid, String::new(), game_dir.clone(), src));
            }
        }

        invalidate_app_to_game_cache();
        let mut synced_any = false;
        for (key, aid, title_name, dir, src) in targets {
            if crate::quiet::in_game() {
                return;
            }
            let mut list = sync_one_game(&state, &env, &key, &aid, dir.as_deref(), true);

            // Auto-reparacion: si un `steam_appid.txt` en disco (p. ej. 436675 o 87510) devolvio 0 logros
            // y el juego no es una demo, verificar si el AppID es invalido en Steam Store y buscar el real.
            if list.is_empty()
                && src == "disk"
                && !title_name.is_empty()
                && !title_name.to_ascii_lowercase().contains("demo")
            {
                let store_name = fetch_steam_app_name(&aid).ok().flatten();
                let title_clean = steam_title_match_key(&title_name);
                let id_looks_invalid = match store_name {
                    None => true,
                    Some(ref sn) => {
                        let sn_clean = steam_title_match_key(sn);
                        !sn_clean.is_empty()
                            && !title_clean.is_empty()
                            && sn_clean != title_clean
                            && !sn_clean.contains(&title_clean)
                            && !title_clean.contains(&sn_clean)
                    }
                };
                if id_looks_invalid {
                    if let Ok(Some((real_aid, official_name))) = search_steam_app_id(&title_name) {
                        if real_aid != aid {
                            let _ = state
                                .db
                                .with(|c| core::steam_app_name_set(c, &real_aid, &official_name, now_secs()));
                            let repaired = sync_one_game(&state, &env, &key, &real_aid, dir.as_deref(), true);
                            if !repaired.is_empty() {
                                eprintln!(
                                    "[logros] reparado AppID de '{title_name}': {aid} -> {real_aid} ({} logros)",
                                    repaired.len()
                                );
                                let _ = state.db.with(|c| {
                                    core::game_steam_app_set(c, &key, &real_aid, "store_repair", now_secs())
                                });
                                invalidate_app_to_game_cache();
                                list = repaired;
                            }
                        }
                    }
                    std::thread::sleep(Duration::from_millis(120));
                }
            }

            if !list.is_empty() {
                synced_any = true;
            }
        }
        if synced_any {
            let _ = app.emit("achievements-rarity-updated", serde_json::json!({ "appId": null }));
        }
    });
}

/// Sincroniza al instante los logros del juego recien cerrado.
pub fn sync_after_session(app: &AppHandle, game: &Game) {
    let app = app.clone();
    let game_id = game.id.clone();
    let _ = std::thread::Builder::new().name("ach-post-game".into()).spawn(move || {
        let state = app.state::<AppState>();
        if let Ok((resolved_id, list)) = sync_achievements_from_disk(&state, &game_id, None) {
            if !list.is_empty() {
                let _ = app.emit("achievements-rarity-updated", serde_json::json!({ "appId": resolved_id }));
            }
        }
    });
}

/// AppIDs cuya rareza se esta descargando ahora mismo (evita hilos duplicados si se abre la ficha varias veces).
static RARITY_BUSY: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
/// Ultimo fallo de red por AppID (segundos epoch): se reintenta como pronto a la hora, no en cada apertura.
static RARITY_FAILED: std::sync::Mutex<Vec<(String, i64)>> = std::sync::Mutex::new(Vec::new());
const RARITY_RETRY_SECS: i64 = 3600;

/// Guardia RAII que garantiza liberar `app_id` de `RARITY_BUSY` incluso ante panico.
struct RarityBusyGuard(String);

impl Drop for RarityBusyGuard {
    fn drop(&mut self) {
        RARITY_BUSY.lock().unwrap_or_else(|e| e.into_inner()).retain(|a| a != &self.0);
    }
}

fn rarity_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(5))
        .timeout(Duration::from_secs(15))
        .build()
}

/// Si la rareza global del juego no se ha consultado en 7 dias, la baja de la API publica de Steam en un hilo
/// aparte (sin bloquear el comando) y la guarda en `ach_rarity`.
fn refresh_rarity_in_background(app: &AppHandle, app_id: &str) {
    let Some((id, guard)) = claim_rarity(app, app_id) else { return };
    let (app, app_id) = (app.clone(), app_id.to_string());
    let res = std::thread::Builder::new().name("rarity-one".into()).spawn(move || {
        let _guard = guard;
        let agent = rarity_agent();
        if fetch_and_store_rarity(&app, &agent, &app_id, id) {
            let _ = app.emit("achievements-rarity-updated", serde_json::json!({ "appId": app_id }));
        }
    });
    if res.is_err() {
        // `guard` se libera automaticamente si no se movio al hilo.
    }
}

fn refresh_rarity_many_in_background(app: &AppHandle, app_ids: Vec<String>) {
    if app_ids.is_empty() {
        return;
    }
    let app = app.clone();
    let _ = std::thread::Builder::new().name("rarity-batch".into()).spawn(move || {
        let agent = rarity_agent();
        let mut any = false;
        for app_id in app_ids {
            let Some((id, _guard)) = claim_rarity(&app, &app_id) else { continue };
            any |= fetch_and_store_rarity(&app, &agent, &app_id, id);
        }
        if any {
            let _ = app.emit("achievements-rarity-updated", serde_json::json!({ "appId": null }));
        }
    });
}

fn claim_rarity(app: &AppHandle, app_id: &str) -> Option<(i64, RarityBusyGuard)> {
    if app_id.is_empty() || !app_id.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let id = app_id.parse::<i64>().ok()?;
    let now = now_secs();
    let state = app.state::<AppState>();
    if !state.db.with(|c| core::rarity_is_stale(c, id, now)) {
        return None;
    }
    if RARITY_FAILED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .any(|(a, t)| a == app_id && now - *t < RARITY_RETRY_SECS)
    {
        return None;
    }
    let mut busy = RARITY_BUSY.lock().unwrap_or_else(|e| e.into_inner());
    if busy.iter().any(|a| a == app_id) {
        return None;
    }
    busy.push(app_id.to_string());
    Some((id, RarityBusyGuard(app_id.to_string())))
}

fn fetch_and_store_rarity(app: &AppHandle, agent: &ureq::Agent, app_id: &str, id: i64) -> bool {
    let outcome = fetch_rarity(agent, app_id);
    let state = app.state::<AppState>();
    let mut got = false;
    match outcome {
        Ok(entries) => match state.db.with(|c| core::rarity_store(c, id, &entries, now_secs())) {
            Ok(()) => got = !entries.is_empty(),
            Err(e) => eprintln!("[logros] no se pudo guardar la rareza de {app_id}: {e}"),
        },
        Err(e) => {
            eprintln!("[logros] rareza de {app_id} no disponible: {e}");
            let mut failed = RARITY_FAILED.lock().unwrap_or_else(|e| e.into_inner());
            failed.retain(|(a, _)| a != app_id);
            failed.push((app_id.to_string(), now_secs()));
        }
    }
    got
}

fn fetch_rarity(agent: &ureq::Agent, app_id: &str) -> Result<Vec<(String, f32)>, String> {
    let url = format!(
        "https://api.steampowered.com/ISteamUserStats/GetGlobalAchievementPercentagesForApp/v2/?gameid={app_id}"
    );
    match agent.get(&url).call() {
        Ok(resp) => {
            let mut body = String::new();
            std::io::Read::read_to_string(&mut std::io::Read::take(resp.into_reader(), 4_000_000), &mut body)
                .map_err(|e| e.to_string())?;
            core::parse_rarity_json(&body).map_err(|e| e.to_string())
        }
        Err(ureq::Error::Status(code, _)) if (400..500).contains(&code) && code != 404 && code != 429 => Ok(Vec::new()),
        Err(e) => Err(e.to_string()),
    }
}

/// Rutas de iconos que ya fallaron en esta sesion para no reintentarlas cada vez que se abre la ficha.
static ICON_FAILED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

fn fetch_missing_icons(app_id: &str, base_dir: Option<&Path>, list: &[Achievement]) {
    if !is_numeric_app_id(app_id) {
        return;
    }
    let Some(base) = base_dir else {
        return;
    };
    let mut todo: Vec<PathBuf> = Vec::new();
    for a in list {
        for p in [a.icon.as_deref(), a.icon_gray.as_deref()].into_iter().flatten() {
            if p.starts_with(r"\\") || p.starts_with("//") {
                continue;
            }
            let path = PathBuf::from(p);
            if path.components().any(|c| matches!(c, std::path::Component::ParentDir)) || !path.starts_with(base) {
                continue;
            }
            let stem_ok = path
                .file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit()));
            if stem_ok && !path.exists() && !todo.contains(&path) {
                todo.push(path);
            }
        }
    }
    {
        let failed = ICON_FAILED.lock().unwrap_or_else(|e| e.into_inner());
        todo.retain(|p| !failed.contains(&p.to_string_lossy().to_string()));
    }
    if todo.is_empty() {
        return;
    }
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(5))
        .timeout(Duration::from_secs(15))
        .build();
    let chunk = todo.len().div_ceil(8).max(1);
    std::thread::scope(|sc| {
        for part in todo.chunks(chunk) {
            let agent = &agent;
            sc.spawn(move || {
                for path in part {
                    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
                    let url = format!("https://shared.fastly.steamstatic.com/community_assets/images/apps/{app_id}/{name}");
                    let ok = (|| -> Option<()> {
                        let resp = agent.get(&url).call().ok()?;
                        let mut bytes = Vec::new();
                        std::io::Read::read_to_end(&mut std::io::Read::take(resp.into_reader(), 2_000_000), &mut bytes).ok()?;
                        if bytes.is_empty() {
                            return None;
                        }
                        std::fs::create_dir_all(path.parent()?).ok()?;
                        std::fs::write(path, bytes).ok()
                    })();
                    if ok.is_none() {
                        ICON_FAILED.lock().unwrap_or_else(|e| e.into_inner()).push(path.to_string_lossy().to_string());
                    }
                }
            });
        }
    });
}

/// Convierte iconos locales a `data:` para la webview; las URLs y `data:` ya existentes se dejan igual.
fn inline_icon(icon: Option<String>) -> Option<String> {
    const MAX_ICON_BYTES: u64 = 4 * 1024 * 1024;
    let s = icon?;
    if s.starts_with("data:") || s.starts_with("http://") || s.starts_with("https://") {
        return Some(s);
    }
    if s.starts_with(r"\\") || s.starts_with("//") {
        return None;
    }
    let path = Path::new(&s);
    if path.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
        return None;
    }
    let mime = match path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref() {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("ico") => "image/x-icon",
        Some("bmp") => "image/bmp",
        _ => return None,
    };
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_ICON_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    Some(format!("data:{mime};base64,{}", visor_core::capture::base64(&bytes)))
}

fn inline_ach_icons(a: &mut Achievement) {
    a.icon = inline_icon(a.icon.take());
    a.icon_gray = inline_icon(a.icon_gray.take());
}

#[tauri::command]
pub async fn get_achievements_summary(
    app: AppHandle,
    game_id: String,
    app_id: Option<String>,
) -> Result<Option<AchievementSummary>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let (resolved_id, list) = match sync_achievements_from_disk(&state, &game_id, app_id.as_deref()) {
            Ok(res) => res,
            Err(_) => return Ok(None),
        };

        if list.is_empty() {
            return Ok(None);
        }

        let variant = state
            .db
            .with(|c| {
                core::card_pref_get(c, &game_id)
                    .or_else(|_| core::card_pref_get(c, &resolved_id))
            })
            .unwrap_or(1);

        let mut summary = calculate_summary(&resolved_id, &list, variant, chrono::Local::now());
        if let Some(ref mut last) = summary.last_unlocked {
            inline_ach_icons(last);
        }
        for r in &mut summary.recent {
            inline_ach_icons(r);
        }
        if let Some(ref mut nxt) = summary.next_target {
            inline_ach_icons(nxt);
        }
        refresh_rarity_in_background(&app, &resolved_id);
        Ok(Some(summary))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn set_achievements_card_variant(
    app: AppHandle,
    game_id: String,
    variant: u8,
) -> Result<(), String> {
    let state = app.state::<AppState>();
    let (app_id, _) = resolve_game_info(&state, &game_id, None);
    let _: anyhow::Result<()> = state.db.with(|c| {
        core::card_pref_set(c, &game_id, variant)?;
        if let Some(ref aid) = app_id {
            if aid != &game_id {
                let _ = core::card_pref_set(c, aid, variant);
            }
        }
        Ok(())
    });
    Ok(())
}

#[tauri::command]
pub fn get_achievements_card_variant(
    app: AppHandle,
    game_id: String,
) -> Result<u8, String> {
    let state = app.state::<AppState>();
    let v = state
        .db
        .with(|c| core::card_pref_get(c, &game_id))
        .unwrap_or(1);
    Ok(normalize_variant(v))
}

#[tauri::command]
pub fn detect_game_steamworks(
    game_dir: String,
    exe_path: Option<String>,
) -> Result<GameDetection, String> {
    let gdir = effective_game_root(Path::new(&game_dir));
    let epath = exe_path.as_deref().map(Path::new);
    Ok(classify_game(&gdir, epath))
}

/// Hilo de vigilancia de logros mientras un juego está en ejecucion.
pub fn on_launch(app: AppHandle, game: Game) {
    let st = app.state::<AppState>();
    let (app_id, game_dir) = resolve_game_info(&st, &game.id, None);
    let app_id = match app_id {
        Some(id) => id,
        None => return,
    };

    let env = crate::saves::sys_env();
    let dir_owned = game_dir.unwrap_or_else(|| PathBuf::from("."));

    // Sincronizar esquema y progreso previo antes de vigilar nuevos desbloqueos.
    let initial_list = sync_one_game(&st, &env, &game.id, &app_id, Some(&dir_owned), true);
    let mut known_unlocks: HashMap<String, i64> = HashMap::new();
    for a in &initial_list {
        if a.earned {
            known_unlocks.insert(a.api_name.clone(), a.unlocked_at.unwrap_or(0));
        }
    }
    if let Ok(existing) = st.db.with(|c| core::achievements_load(c, &app_id)) {
        for a in existing {
            if a.earned {
                known_unlocks.entry(a.api_name).or_insert(a.unlocked_at.unwrap_or(0));
            }
        }
    }

    let steam_defs: Option<Vec<SteamBitDef>> = find_steam_schema_bin(&app_id, &env).and_then(|p| {
        let bytes = std::fs::read(p).ok()?;
        parse_steam_schema_bin(&app_id, &bytes).ok().map(|(_, defs)| defs)
    });

    let running = Arc::new(AtomicBool::new(true));
    let r_clone = running.clone();
    let (app_clone, game_id_clone) = (app.clone(), game.id.clone());

    std::thread::spawn(move || {
        // Durante la partida no se relee nada que no haya cambiado: la lista de ficheros se busca cada 10 s y cada
        // fichero solo se lee cuando cambian su fecha o su tamano.
        let mut sources: Vec<core::RuntimeSource> = Vec::new();
        let mut stamps: HashMap<PathBuf, (Option<std::time::SystemTime>, u64)> = HashMap::new();
        let mut round: u32 = 0;

        while r_clone.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(2000));
            let is_alive = app_clone
                .state::<AppState>()
                .active
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .as_ref()
                .map(|a| a.id == game_id_clone)
                .unwrap_or(false);

            if !is_alive {
                break;
            }

            if round % 5 == 0 {
                sources = find_runtime_sources(&app_id, &dir_owned, &env);
            }
            round = round.wrapping_add(1);

            for src in sources.clone() {
                let stamp = std::fs::metadata(&src.path)
                    .ok()
                    .map(|m| (m.modified().ok(), m.len()));
                if let Some(s) = stamp {
                    if stamps.get(&src.path) == Some(&s) {
                        continue;
                    }
                    stamps.insert(src.path.clone(), s);
                }
                let map = parse_runtime_source(&src, steam_defs.as_deref());
                for (api_name, (earned, time_opt)) in map {
                    if earned && !known_unlocks.contains_key(&api_name) {
                        let ts = time_opt.unwrap_or_else(now_secs);
                        known_unlocks.insert(api_name.clone(), ts);

                        let ev_str = src.path.to_string_lossy();
                        let _ = app_clone.state::<AppState>().db.with(|c| {
                            core::unlock_record(c, &app_id, &api_name, ts, src.source_label, Some(&ev_str))
                        });

                        let fallback = Achievement {
                            app_id: app_id.clone(),
                            api_name: api_name.clone(),
                            display_name: api_name.clone(),
                            description: String::new(),
                            hidden: false,
                            icon: None,
                            icon_gray: None,
                            earned: true,
                            unlocked_at: Some(ts),
                            source: src.source_label.to_string(),
                            stat_current: None,
                            stat_max: None,
                            rarity_tier: 0,
                            rarity_pct: None,
                        };

                        let st2 = app_clone.state::<AppState>();
                        let loaded_list = st2
                            .db
                            .with(|c| core::achievements_load(c, &app_id))
                            .ok()
                            .unwrap_or_default();
                        let is_platinum = !loaded_list.is_empty()
                            && loaded_list.iter().all(|a| a.earned || a.api_name == api_name);
                        let mut ach = loaded_list
                            .into_iter()
                            .find(|a| a.api_name == api_name)
                            .unwrap_or(fallback);
                        inline_ach_icons(&mut ach);
                        st2.db.with(|c| core::apply_rarity(c, &app_id, std::slice::from_mut(&mut ach)));
                        crate::achpop::show(&app_clone, &ach);
                        let flash_kind = if is_platinum {
                            "achievement_platinum"
                        } else {
                            match ach.rarity_tier {
                                4 => "achievement_legendary",
                                3 => "achievement_epic",
                                2 => "achievement_rare",
                                1 => "achievement_uncommon",
                                _ => "achievement_common",
                            }
                        };
                        crate::nexus::flash_if_running(&app_clone, flash_kind);

                        let _ = app_clone.emit(
                            "achievement-unlocked",
                            UnlockEvent {
                                app_id: app_id.clone(),
                                achievement: ach,
                            },
                        );
                    }
                }
            }
        }
    });
}
