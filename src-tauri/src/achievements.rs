//! Comandos Tauri y vigilancia en vivo para el sistema de logros.
use crate::snap;
use crate::state::AppState;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use visor_core::achievements::{
    self as core, calculate_summary, classify_game, find_app_id, find_runtime_files,
    find_schema_file, normalize_variant, parse_runtime_json, parse_schema_json,
    Achievement, AchievementSummary, GameDetection,
};
use visor_core::games::Game;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnlockEvent {
    pub app_id: String,
    pub achievement: Achievement,
    pub has_capture: bool,
}

/// Resuelve el AppID y directorio de instalacion de un juego.
fn resolve_game_info(state: &AppState, game_id: &str, app_id_hint: Option<&str>) -> (Option<String>, Option<PathBuf>) {
    if let Some(hint) = app_id_hint {
        if !hint.trim().is_empty() {
            return (Some(hint.trim().to_string()), None);
        }
    }

    let games = state.games.lock().unwrap();
    let game = games.iter().find(|g| g.id == game_id);

    if let Some(g) = game {
        let exe_path = g.launch.command().map(|(exe, _)| PathBuf::from(exe));
        let game_dir = g
            .install_dir
            .as_ref()
            .map(PathBuf::from)
            .or_else(|| exe_path.as_ref().and_then(|e| e.parent().map(|p| p.to_path_buf())));

        if let Some(ref dir) = game_dir {
            if let Some(id) = find_app_id(dir, exe_path.as_deref()) {
                return (Some(id), game_dir);
            }
        }

        if let Some(rest) = g.id.strip_prefix("steam:") {
            return (Some(rest.to_string()), game_dir);
        }

        return (Some(game_id.to_string()), game_dir);
    }

    (Some(game_id.to_string()), None)
}

/// Sincroniza schema y runtime desde disco hacia la base SQLite y devuelve la lista de logros.
pub fn sync_achievements_from_disk(
    state: &AppState,
    game_id: &str,
    app_id_opt: Option<&str>,
) -> Result<(String, Vec<Achievement>), String> {
    let (app_id, game_dir) = resolve_game_info(state, game_id, app_id_opt);
    let app_id = app_id.ok_or_else(|| "No se pudo determinar el AppID del juego".to_string())?;

    // 1. Intentar cargar schema de disco si existe directorio
    if let Some(ref dir) = game_dir {
        if let Some(schema_path) = find_schema_file(dir) {
            if let Ok(content) = std::fs::read_to_string(&schema_path) {
                let base = schema_path.parent();
                if let Ok(schema_list) = parse_schema_json(&app_id, &content, base) {
                    if !schema_list.is_empty() {
                        fetch_missing_icons(&app_id, base, &schema_list);
                        let _ = state.db.with(|c| core::achievements_save(c, &app_id, &schema_list));
                    }
                }
            }
        }
    }

    // 2. Leer runtime files conocidos
    let dir_ref = game_dir.as_deref().unwrap_or_else(|| Path::new("."));
    let runtimes = find_runtime_files(&app_id, dir_ref);

    for rf in &runtimes {
        if let Ok(content) = std::fs::read_to_string(rf) {
            if let Ok(map) = parse_runtime_json(&content) {
                let ev_str = rf.to_string_lossy();
                for (api_name, (earned, time_opt)) in map {
                    if earned {
                        let ts = time_opt.unwrap_or_else(|| {
                            std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map(|d| d.as_secs() as i64)
                                .unwrap_or(0)
                        });
                        let _ = state.db.with(|c| {
                            core::unlock_record(c, &app_id, &api_name, ts, "gse", Some(&ev_str))
                        });
                    }
                }
            }
        }
    }

    // 3. Cargar lista actualizada de la base SQLite
    let mut list = state
        .db
        .with(|c| core::achievements_load(c, &app_id))
        .unwrap_or_default();

    // Fallback: si no habia con app_id y app_id != game_id, intentar por game_id
    if list.is_empty() && app_id != game_id {
        if let Ok(l2) = state.db.with(|c| core::achievements_load(c, game_id)) {
            if !l2.is_empty() {
                list = l2;
            }
        }
    }

    // 4. Rareza global (cache de Steam); sin datos no cambia nada.
    state.db.with(|c| core::apply_rarity(c, &app_id, &mut list));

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

fn game_for_app(state: &AppState, app_id: &str) -> Option<String> {
    let sig: GamesSig = {
        let games = state.games.lock().unwrap_or_else(|e| e.into_inner());
        games
            .iter()
            .map(|g| (g.id.clone(), g.install_dir.clone(), g.launch.command().map(|(exe, _)| exe.to_string())))
            .collect()
    };
    // Lo barato primero: el id del juego ya es el AppID o `steam:<AppID>`.
    let steam = format!("steam:{app_id}");
    if let Some((id, _, _)) = sig.iter().find(|(id, _, _)| *id == steam || id == app_id) {
        return Some(id.clone());
    }
    if let Some(hit) = APP_TO_GAME
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .filter(|(s, _)| *s == sig)
        .map(|(_, m)| m.get(app_id).cloned())
    {
        return hit;
    }
    // Construir fuera del lock de APP_TO_GAME para no retener el mutex durante E/S de disco.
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

/// Logros desbloqueados entre `from_ms` y `to_ms` (resumen semanal). Solo lee la BD: no sincroniza con el disco.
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

/// Vitrina global de logros (solo BD, sin leer el disco de cada juego).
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
                        // Conserva el app_id con mayor actividad si hay varios.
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

/// AppIDs cuya rareza se esta descargando ahora mismo (evita hilos duplicados si se abre la ficha varias veces).
static RARITY_BUSY: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
/// Ultimo fallo de red por AppID (segundos epoch): se reintenta como pronto a la hora, no en cada apertura.
static RARITY_FAILED: std::sync::Mutex<Vec<(String, i64)>> = std::sync::Mutex::new(Vec::new());
const RARITY_RETRY_SECS: i64 = 3600;

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Guardia RAII que garantiza liberar `app_id` de `RARITY_BUSY` incluso ante pánico.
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
/// aparte (sin bloquear el comando) y la guarda en `ach_rarity`. Sin red o con error se conserva la cache anterior.
/// Al llegar datos nuevos emite `achievements-rarity-updated` con `{ appId }`.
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

/// Lo mismo para varios juegos a la vez (el centro de logros): un solo hilo reclama cada juego justo antes de
/// pedirlo y avisa una vez al final, con `appId` nulo, si alguno trajo datos.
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

/// Si hay que pedir la rareza de este juego (caducada, sin fallo reciente y nadie pidiendola ya), lo marca como
/// en curso y devuelve su AppID numerico junto al guardia RAII que lo libera al terminar.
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

/// Pide y guarda la rareza de un juego ya reclamado con [`claim_rarity`]. `true` si llegaron datos.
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

/// Descarga los porcentajes globales. Steam renombro el metodo en 2026 (`...ForGame` ya da 404 «method not
/// found»); el nuevo es `...ForApp`, con la misma respuesta. Un 400/403 (juego sin logros o desconocido) cuenta como
/// "sin datos" correcto; el 404 (metodo desaparecido), el 429 y el resto de fallos (sin red, 5xx, JSON roto) se
/// devuelven como error para conservar la cache y no marcar el juego como consultado.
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

/// Rutas de iconos que ya fallaron en esta sesion (404, sin red...) para no reintentarlas cada vez que se abre la ficha.
static ICON_FAILED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// Los iconos del schema de Goldberg se nombran por el hash de Steam (`<sha1>.jpg`) y a menudo la carpeta
/// `achievement_images` esta vacia: los que faltan se bajan de la CDN de Steam a su misma ruta. Al ejecutarse en
/// cada sincronizacion cubre tanto los juegos nuevos como los antiguos.
fn fetch_missing_icons(app_id: &str, base_dir: Option<&Path>, list: &[Achievement]) {
    if app_id.is_empty() || !app_id.bytes().all(|b| b.is_ascii_digit()) {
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

/// La webview no puede leer rutas del disco fuera de la cache (scope de assets): los iconos que son
/// ficheros locales se mandan como `data:`; las URL y los `data:` ya existentes se dejan igual.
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

        let summary = calculate_summary(&resolved_id, &list, variant, chrono::Local::now());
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
    let gdir = Path::new(&game_dir);
    let epath = exe_path.as_deref().map(Path::new);
    Ok(classify_game(gdir, epath))
}

/// Hilo de vigilancia de logros mientras un juego está en ejecucion.
pub fn on_launch(app: AppHandle, game: Game) {
    let st = app.state::<AppState>();
    let (app_id, game_dir) = resolve_game_info(&st, &game.id, None);
    let app_id = match app_id {
        Some(id) => id,
        None => return,
    };

    let dir_owned = game_dir.unwrap_or_else(|| PathBuf::from("."));
    let mut known_unlocks: HashMap<String, i64> = HashMap::new();

    // Cargar logros ya desbloqueados previamente
    if let Ok(existing) = st.db.with(|c| core::achievements_load(c, &app_id)) {
        for a in existing {
            if a.earned {
                known_unlocks.insert(a.api_name, a.unlocked_at.unwrap_or(0));
            }
        }
    }

    let running = Arc::new(AtomicBool::new(true));
    let r_clone = running.clone();
    let (app_clone, game_id_clone) = (app.clone(), game.id.clone());

    // Loop de comprobacion cada 2 segundos mientras el juego este activo
    std::thread::spawn(move || {
        // Durante la partida no se relee nada que no haya cambiado: la lista de ficheros se busca cada 10 s y cada
        // fichero solo se lee cuando cambian su fecha o su tamano.
        let mut files: Vec<std::path::PathBuf> = Vec::new();
        let mut stamps: HashMap<std::path::PathBuf, (Option<std::time::SystemTime>, u64)> = HashMap::new();
        let mut round: u32 = 0;
        while r_clone.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(2000));
            let is_alive = app_clone
                .state::<AppState>()
                .active
                .lock()
                .unwrap()
                .as_ref()
                .map(|a| a.id == game_id_clone)
                .unwrap_or(false);

            if !is_alive {
                break;
            }

            // Comprobar runtime files
            if round % 5 == 0 {
                files = find_runtime_files(&app_id, &dir_owned);
            }
            round = round.wrapping_add(1);
            for rf in files.clone() {
                let stamp = std::fs::metadata(&rf).ok().map(|m| (m.modified().ok(), m.len()));
                if let Some(s) = stamp {
                    if stamps.get(&rf) == Some(&s) {
                        continue;
                    }
                    stamps.insert(rf.clone(), s);
                }
                if let Ok(content) = std::fs::read_to_string(&rf) {
                    if let Ok(map) = parse_runtime_json(&content) {
                        for (api_name, (earned, time_opt)) in map {
                            if earned && !known_unlocks.contains_key(&api_name) {
                                let ts = time_opt.unwrap_or_else(|| {
                                    std::time::SystemTime::now()
                                        .duration_since(std::time::UNIX_EPOCH)
                                        .map(|d| d.as_secs() as i64)
                                        .unwrap_or(0)
                                });
                                known_unlocks.insert(api_name.clone(), ts);

                                // 1. Registrar desbloqueo en la base de datos
                                let ev_str = rf.to_string_lossy();
                                let _ = app_clone.state::<AppState>().db.with(|c| {
                                    core::unlock_record(c, &app_id, &api_name, ts, "gse", Some(&ev_str))
                                });

                                // 2. Captura automatica segun el contrato de integracion
                                snap::trigger(&app_clone);

                                // 3. Aviso sobre el juego y evento para la interfaz. Sin esquema solo se sabe el nombre interno.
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
                                    source: "gse".into(),
                                    stat_current: None,
                                    stat_max: None,
                                    rarity_tier: 0,
                                    rarity_pct: None,
                                };

                                // El esquema da nombre, descripcion e icono; la sincronizacion trae tambien la rareza.
                                let st2 = app_clone.state::<AppState>();
                                let mut ach = sync_achievements_from_disk(&st2, &game_id_clone, None)
                                    .ok()
                                    .and_then(|(_, l)| l.into_iter().find(|a| a.api_name == api_name))
                                    .unwrap_or(fallback);
                                ach.icon = inline_icon(ach.icon.take());
                                ach.icon_gray = inline_icon(ach.icon_gray.take());
                                st2.db.with(|c| core::apply_rarity(c, &app_id, std::slice::from_mut(&mut ach)));
                                crate::achpop::show(&app_clone, &ach);

                                let _ = app_clone.emit(
                                    "achievement-unlocked",
                                    UnlockEvent {
                                        app_id: app_id.clone(),
                                        achievement: ach,
                                        has_capture: true,
                                    },
                                );
                            }
                        }
                    }
                }
            }
        }
    });
}
