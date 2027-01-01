//! Novelas japonesas: une LunaHook (`texthook`), el procesado de texto (`visor_core::jp`) y la
//! pagina de lectura (`reader`). Ver `docs/referencia/novelas-japonesas.md`.
pub mod readstats;

use crate::state::AppState;
use serde::{Deserialize, Serialize};
use std::process::Child;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use visor_core::games::Game;
use visor_core::jp::known::Known;
use visor_core::db::data as dbd;
use visor_core::jp::{filters, names, tokenize, Dict, LineDeduper, NameJoiner, NovelPrefs, Tokenizer};

/// Proceso del juego al que esta conectado LunaHook.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcInfo {
    pub pid: u32,
    pub exe: String,
    pub arch: u8,
    pub connected: bool,
}

/// Un hilo de texto de LunaHook. `key` es estable entre sesiones (codigo de hook + contexto).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadInfo {
    pub key: String,
    pub name: String,
    pub code: String,
    pub lines: u32,
    pub last: String,
    pub live: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThStatus {
    pub proc: Option<ProcInfo>,
    pub threads: Vec<ThreadInfo>,
    pub selected: Option<String>,
    pub name_thread: Option<String>,
    pub game_id: Option<String>,
    pub game_name: Option<String>,
    #[serde(default)]
    pub logs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub code: String,
    pub text: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct TextEvent<'a> {
    key: &'a str,
    text: &'a str,
}

/// Lo que llega al hilo que construye las lineas de lectura.
enum Msg {
    Main(String),
    Name(String),
}

/// Partida de novela en curso.
struct Session {
    game_id: String,
    game_name: String,
    prefs: NovelPrefs,
    tx: Sender<Msg>,
    /// `true` en cuanto el hilo guardado (o elegido por el usuario) ha coincidido exactamente al menos una vez.
    exact_matched: bool,
    /// `true` en cuanto el hilo de nombre guardado (o elegido) ha coincidido exactamente al menos una vez.
    name_exact_matched: bool,
}

type CharSig = Vec<(String, Option<String>, Vec<String>)>;

static SESSION: Mutex<Option<Session>> = Mutex::new(None);
static BASE_TOKENIZER: RwLock<Option<Arc<Tokenizer>>> = RwLock::new(None);
/// Tokenizador de la partida con diccionario de usuario de personajes (se reconstruye en <1 ms al cambiar personajes).
static GAME_TOKENIZER: Mutex<Option<(CharSig, Arc<Tokenizer>)>> = Mutex::new(None);
/// Diccionarios Yomitan de `<biblioteca>/Diccionarios` (acepciones de la pagina de lectura). Se recargan bajo demanda.
static DICT: RwLock<Option<Arc<Dict>>> = RwLock::new(None);
static DICT_LOADING: AtomicBool = AtomicBool::new(false);
/// Palabras conocidas (globales): copia en memoria de la tabla `known_words`.
static KNOWN: Mutex<Option<Known>> = Mutex::new(None);
/// Navegador de la pagina de lectura: se reutiliza entre partidas mientras siga abierto.
static BROWSER: Mutex<Option<Child>> = Mutex::new(None);

fn char_sig(chars: &[visor_core::jp::Character]) -> CharSig {
    chars.iter().map(|c| (c.name.clone(), c.reading.clone(), c.aliases.clone())).collect()
}

/// Carga el tokenizador base (UniDic externo en `<Diccionarios>/unidic` si existe, o IPADIC embebido).
fn ensure_base_tokenizer(app: &AppHandle, force: bool) -> Option<Arc<Tokenizer>> {
    if !force {
        if let Some(t) = BASE_TOKENIZER.read().unwrap().clone() {
            return Some(t);
        }
    }
    let dir = dicts_dir(app);
    match Tokenizer::load_from_dir(&dir) {
        Ok(t) => {
            let arc = Arc::new(t);
            *BASE_TOKENIZER.write().unwrap() = Some(arc.clone());
            *GAME_TOKENIZER.lock().unwrap() = None;
            Some(arc)
        }
        Err(e) => {
            eprintln!("No se pudo cargar el diccionario del tokenizador: {e}");
            None
        }
    }
}

/// Tokenizador activo de la novela en curso (para convertir a moras la salida de SenseVoice).
pub fn active_tokenizer(app: &AppHandle) -> Option<Arc<Tokenizer>> {
    let chars = SESSION
        .lock()
        .unwrap()
        .as_ref()
        .map(|s| s.prefs.characters.clone())
        .unwrap_or_default();
    tokenizer_for(app, &chars)
}

/// Tokenizador activo para la partida: con diccionario de usuario de los personajes actuales.
fn tokenizer_for(app: &AppHandle, chars: &[visor_core::jp::Character]) -> Option<Arc<Tokenizer>> {
    let base = ensure_base_tokenizer(app, false)?;
    if chars.is_empty() {
        return Some(base);
    }
    let sig = char_sig(chars);
    let mut g = GAME_TOKENIZER.lock().unwrap();
    if let Some((prev_sig, tok)) = g.as_ref() {
        if *prev_sig == sig {
            return Some(tok.clone());
        }
    }
    let custom = Arc::new(base.with_characters(chars));
    *g = Some((sig, custom.clone()));
    Some(custom)
}

fn dicts_dir(app: &AppHandle) -> std::path::PathBuf {
    app.state::<AppState>().paths.dicts.clone()
}

fn dict() -> Option<Arc<Dict>> {
    DICT.read().unwrap().clone()
}

fn publish_dicts(app: &AppHandle) {
    let names: Vec<String> = dict().map(|d| d.names().to_vec()).unwrap_or_default();
    crate::reader::server::set_dicts(serde_json::json!({
        "names": names,
        "loading": DICT_LOADING.load(Ordering::SeqCst),
        "dir": dicts_dir(app).display().to_string(),
    }));
}

/// Carga (o recarga) los diccionarios en segundo plano. `force` = aunque ya esten cargados.
fn load_dicts(app: &AppHandle, force: bool) {
    if (!force && DICT.read().unwrap().is_some()) || DICT_LOADING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        publish_dicts(&app);
        let dir = dicts_dir(&app);
        let _ = std::fs::create_dir_all(&dir);
        let d = Dict::load_dir(&dir);
        *DICT.write().unwrap() = Some(Arc::new(d));
        DICT_LOADING.store(false, Ordering::SeqCst);
        publish_dicts(&app);
    });
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn db(app: &AppHandle) -> Arc<visor_core::db::Db> {
    app.state::<AppState>().db.clone()
}

fn load_prefs(app: &AppHandle, game_id: &str) -> NovelPrefs {
    crate::state::log_db("preferencias de novela", db(app).with(|c| dbd::novel_prefs_get(c, game_id))).unwrap_or_default()
}

fn store_prefs(app: &AppHandle, game_id: &str, prefs: &NovelPrefs) -> Result<(), String> {
    db(app).with(|c| dbd::novel_prefs_put(c, game_id, prefs)).map_err(|e| format!("No se pudieron guardar las preferencias de la novela: {e}"))
}

/// Guarda las prefs de la partida en curso y las reparte (pagina de lectura y ventana de hook).
fn update_prefs(app: &AppHandle, game_id: &str, prefs: NovelPrefs) -> Result<(), String> {
    store_prefs(app, game_id, &prefs)?;
    if let Some(s) = SESSION.lock().unwrap().as_mut().filter(|s| s.game_id == game_id) {
        s.prefs = prefs.clone();
    }
    crate::reader::server::send_prefs(&prefs);
    let _ = app.emit("novel-prefs", &prefs);
    Ok(())
}

/// Selecciona el hilo principal de texto y lo persiste inmediatamente en `NovelPrefs` para el juego activo.
pub fn select_and_save_thread(app: &AppHandle, key: String) {
    crate::texthook::select_thread(key.clone());
    let target = {
        let mut s = SESSION.lock().unwrap();
        if let Some(sess) = s.as_mut() {
            sess.exact_matched = true;
            if sess.prefs.thread_key.as_deref() != Some(key.as_str()) {
                sess.prefs.thread_key = Some(key);
                Some((sess.game_id.clone(), sess.prefs.clone()))
            } else {
                None
            }
        } else {
            None
        }
    };
    crate::reader::server::set_extra("needHook", serde_json::json!(false));
    if let Some((game_id, prefs)) = target {
        let _ = update_prefs(app, &game_id, prefs);
    }
}

/// Selecciona (o limpia) el hilo de nombre de personaje y lo persiste inmediatamente en `NovelPrefs`.
pub fn select_and_save_name_thread(app: &AppHandle, key: Option<String>) {
    crate::texthook::select_name_thread(key.clone());
    let target = {
        let mut s = SESSION.lock().unwrap();
        if let Some(sess) = s.as_mut() {
            sess.name_exact_matched = key.is_some();
            if sess.prefs.name_thread_key != key {
                sess.prefs.name_thread_key = key;
                Some((sess.game_id.clone(), sess.prefs.clone()))
            } else {
                None
            }
        } else {
            None
        }
    };
    if let Some((game_id, prefs)) = target {
        let _ = update_prefs(app, &game_id, prefs);
    }
}

/// Guarda un codigo H recien insertado en `NovelPrefs.hook_codes` para la novela activa si aun no estaba.
pub fn remember_hook_code(app: &AppHandle, code: &str) {
    let trimmed = code.trim();
    if trimmed.is_empty() {
        return;
    }
    let target = {
        let mut s = SESSION.lock().unwrap();
        if let Some(sess) = s.as_mut() {
            if !sess.prefs.hook_codes.iter().any(|c| c == trimmed) {
                sess.prefs.hook_codes.push(trimmed.to_string());
                Some((sess.game_id.clone(), sess.prefs.clone()))
            } else {
                None
            }
        } else {
            None
        }
    };
    if let Some((game_id, prefs)) = target {
        let _ = update_prefs(app, &game_id, prefs);
    }
}

/* ------------------------------------------------------------------ */
/* Ciclo de vida                                                        */
/* ------------------------------------------------------------------ */

/// Se llama en un hilo propio al lanzar un juego de la categoria de novelas japonesas.
pub fn on_launch(app: AppHandle, game: Game, pids: Arc<Mutex<Vec<u32>>>) {
    let prefs = load_prefs(&app, &game.id);
    let (tx, rx) = mpsc::channel::<Msg>();
    *SESSION.lock().unwrap() = Some(Session {
        game_id: game.id.clone(),
        game_name: game.name.clone(),
        prefs: prefs.clone(),
        tx,
        exact_matched: false,
        name_exact_matched: false,
    });
    {
        let app2 = app.clone();
        std::thread::spawn(move || line_worker(app2, rx));
    }
    // Diccionario en segundo plano, para que la primera linea no espere.
    {
        let app_tok = app.clone();
        std::thread::spawn(move || {
            ensure_base_tokenizer(&app_tok, false);
        });
    }
    load_dicts(&app, false);

    if let Err(e) = crate::reader::server::start(&app) {
        let _ = app.emit("th-log", format!("Pagina de lectura: {e}"));
    }
    crate::shots::clear();
    crate::anki::ensure_running(&app);
    crate::reader::server::set_extra(
        "audioEngine",
        serde_json::to_value(crate::audio::pkg::status(&app.state::<AppState>().config_dir)).unwrap_or_default(),
    );
    // Sin hilo guardado (primera vez con este juego) la pagina de lectura abre sola la configuracion del texthook.
    crate::reader::server::set_extra("needHook", serde_json::json!(prefs.thread_key.is_none()));
    crate::reader::server::set_session(Some(game.name.clone()), Some(prefs.clone()));
    crate::anki::push_notebook(&app, false);
    let device = app.state::<crate::state::AppState>().active.lock().unwrap().as_ref().map(|a| a.device.clone()).unwrap_or_default();
    readstats::start(&app, &game.id, &game.name, &device);

    // Esperar al proceso del juego (el vigilante de `launcher` va rellenando los PIDs).
    let started = Instant::now();
    let pid = loop {
        if let Some(p) = pids.lock().unwrap().first().copied() {
            break Some(p);
        }
        if started.elapsed() > Duration::from_secs(90) || !session_is(&game.id) {
            break None;
        }
        std::thread::sleep(Duration::from_millis(300));
    };
    let Some(pid) = pid else { return };
    // Arrancar el bufer circular retroactivo de audio del proceso del juego (180 s en RAM).
    crate::audio::start_session(&app, pid);
    // El hilo guardado se elige antes de conectar para no perder las primeras lineas.
    if let Some(k) = prefs.thread_key.clone() {
        crate::texthook::select_thread(k);
    }
    crate::texthook::select_name_thread(prefs.name_thread_key.clone());
    if let Err(e) = crate::texthook::attach(&app, pid, &game.id, &game.name, &prefs.hook_codes) {
        crate::texthook::push_log(&app, e);
    }

    // Dar tiempo a que el juego abra su ventana para saber en que monitor esta.
    std::thread::sleep(Duration::from_secs(3));
    if !session_is(&game.id) {
        return;
    }
    // Atajo global `T` para el gráfico de traducción v2 (activo tanto en 1 pantalla como en 2 pantallas).
    crate::reader::hotkey::start(pids.clone());

    let use_overlay = crate::reader::overlay::should_use_overlay(&app.state::<AppState>());
    if use_overlay {
        if !prefs.out.reader {
            crate::reader::server::set_extra("needHook", serde_json::json!(true));
        }
        let mut list = pids.lock().unwrap().clone();
        if !list.contains(&pid) {
            list.push(pid);
        }
        if let Err(e) = crate::reader::overlay::show(&app, list) {
            let _ = app.emit("th-log", format!("Overlay de lectura: {e}"));
        }
        return;
    }
    let r = crate::reader::monitor::reading_monitor(Some(pid));
    // La configuracion del texthook va dentro de la pagina de lectura; la ventana aparte solo sale si no se usa la pagina.
    if prefs.out.reader {
        open_browser(&app, (r.x, r.y, r.w, r.h));
    } else {
        open_hook_window(&app, (r.x, r.y, r.w, r.h));
    }
    // La ventana de lectura roba el foco al abrirse: se devuelve al juego para que no salga la barra de tareas.
    let ours = crate::launcher::main_hwnd(&app);
    for _ in 0..4 {
        std::thread::sleep(Duration::from_millis(1500));
        if !session_is(&game.id) {
            return;
        }
        crate::display::refocus_game(ours, &pids);
    }
}

/// Se llama cuando termina la partida de una novela japonesa.
pub fn on_exit(app: &AppHandle, game_id: &str) {
    {
        let mut s = SESSION.lock().unwrap();
        if s.as_ref().map(|s| s.game_id == game_id).unwrap_or(false) {
            *s = None; // al soltar el `Sender` termina el hilo de lineas
        }
    }
    readstats::finish(app);
    // Detener el bufer circular de audio y descargar el motor neural de RAM.
    crate::audio::stop_session();
    crate::reader::hotkey::stop();
    crate::reader::overlay::hide(app);
    crate::texthook::detach_all(app);
    crate::reader::server::bye();
    crate::shots::clear();
    // Si hay tarjetas pendientes en la cola local, sincronizar silenciosamente con Anki y AnkiWeb.
    crate::anki::on_novel_exit(app);
    if let Some(w) = app.get_webview_window("texthook") {
        let _ = w.close();
    }
}

/// (id, nombre) del juego de la partida en curso.
pub fn current_game() -> Option<(String, String)> {
    SESSION.lock().unwrap().as_ref().map(|s| (s.game_id.clone(), s.game_name.clone()))
}

fn session_is(game_id: &str) -> bool {
    SESSION.lock().unwrap().as_ref().map(|s| s.game_id == game_id).unwrap_or(false)
}

fn open_browser(app: &AppHandle, rect: (i32, i32, u32, u32)) {
    let mut b = BROWSER.lock().unwrap();
    if let Some(c) = b.as_mut() {
        if matches!(c.try_wait(), Ok(None)) {
            return; // sigue abierto: la pagina se reconecta sola
        }
    }
    let profile = app.state::<AppState>().config_dir.join("reader-profile");
    match crate::reader::browser::open(&crate::reader::server::url(), &profile, rect) {
        Ok(c) => *b = Some(c),
        Err(e) => {
            let _ = app.emit("th-log", e);
        }
    }
}

/// Ventana de configuracion del hook, centrada en el monitor de lectura.
fn open_hook_window(app: &AppHandle, (x, y, w, h): (i32, i32, u32, u32)) {
    if let Some(win) = app.get_webview_window("texthook") {
        let _ = win.unminimize();
        let _ = win.set_focus();
        return;
    }
    let app2 = app.clone();
    // Las ventanas se crean en el hilo principal.
    let _ = app.run_on_main_thread(move || {
        let scale = app2
            .monitor_from_point(x as f64 + 1.0, y as f64 + 1.0)
            .ok()
            .flatten()
            .map(|m| m.scale_factor())
            .unwrap_or(1.0);
        let (mw, mh) = (w as f64 / scale, h as f64 / scale);
        let (ww, wh) = ((mw * 0.9).min(1280.0), (mh * 0.9).min(760.0));
        let (px, py) = (x as f64 / scale + (mw - ww) / 2.0, y as f64 / scale + (mh - wh) / 2.0);
        let built = WebviewWindowBuilder::new(&app2, "texthook", WebviewUrl::App("hook.html".into()))
            .title("Texthook")
            .inner_size(ww, wh)
            .min_inner_size(900.0, 560.0)
            .position(px, py)
            .background_color(tauri::window::Color(236, 238, 242, 255))
            .build();
        if let Err(e) = built {
            eprintln!("No se pudo abrir la ventana de texthook: {e}");
        }
    });
}

/* ------------------------------------------------------------------ */
/* Texto                                                                */
/* ------------------------------------------------------------------ */

/// Texto bruto de un hilo recibido de LunaHook. Lo llama `texthook` desde su hilo de callbacks.
pub fn on_text(app: &AppHandle, key: &str, text: &str) {
    let (filters, tx, exact_matched, name_exact_matched) = {
        let s = SESSION.lock().unwrap();
        let Some(s) = s.as_ref() else { return };
        (s.prefs.filters.clone(), s.tx.clone(), s.exact_matched, s.name_exact_matched)
    };
    let cur_name = crate::texthook::name_thread_key();
    let cur_sel = crate::texthook::selected_key();
    let mut is_name = cur_name.as_deref() == Some(key);
    let mut is_main = !is_name && cur_sel.as_deref() == Some(key);
    let mut name_code_candidate = false;

    if is_main && !exact_matched {
        if let Some(s) = SESSION.lock().unwrap().as_mut() {
            s.exact_matched = true;
        }
    } else if is_name && !name_exact_matched {
        if let Some(s) = SESSION.lock().unwrap().as_mut() {
            s.name_exact_matched = true;
        }
    } else if !is_main && !is_name {
        // Si el hilo guardado cambio solo en el subcontexto (`ctx2`) entre ejecuciones, re-enlazarlo automaticamente.
        if !exact_matched {
            if let Some(saved) = cur_sel.as_deref() {
                if visor_core::jp::overlay::thread_key_compatible(saved, key) {
                    select_and_save_thread(app, key.to_string());
                    is_main = true;
                }
            }
        }
        if !is_main && !name_exact_matched {
            if let Some(saved_name) = cur_name.as_deref() {
                if visor_core::jp::overlay::thread_key_compatible(saved_name, key) {
                    select_and_save_name_thread(app, Some(key.to_string()));
                    is_name = true;
                } else if visor_core::jp::overlay::thread_key_same_code(saved_name, key)
                    && !cur_sel.as_deref().is_some_and(|s| visor_core::jp::overlay::thread_key_same_code(s, key))
                {
                    name_code_candidate = true;
                }
            }
        }
    }
    // Para el hilo principal conservamos `\n` si `split_name` esta activo y preservamos el furigana nativo
    // (`{漢字/かんじ}`, `<ruby>`, `｜漢字《かんじ》`) hasta `emit_line`. El evento `th-text` recibe texto limpio.
    let keep_nl = is_main && filters.split_name && filters.join_lines;
    let kept = if is_main {
        filters::apply_preserving_ruby(&filters, text, keep_nl)
    } else {
        filters::apply(&filters, text)
    };
    let clean = {
        let joined = if keep_nl { filters::join_lines(&kept) } else { kept.clone() };
        filters::extract_ruby(&joined).0
    };
    if clean.trim().is_empty() {
        // Si el hilo de nombre manda una cadena vacia (p. ej. al pasar a narracion), borra el hablante pendiente.
        if is_name {
            let _ = tx.send(Msg::Name(String::new()));
        }
        return;
    }
    // Re-enlace de respaldo para hilos de nombre cuyo `ctx` (16 bits) cambia en cada arranque (p. ej. SiglusEngine).
    if name_code_candidate && names::is_name_thread_candidate_text(&clean) {
        select_and_save_name_thread(app, Some(key.to_string()));
        is_name = true;
    }
    let _ = app.emit("th-text", TextEvent { key, text: &clean });
    if is_name {
        let _ = tx.send(Msg::Name(clean));
    } else if is_main {
        let _ = tx.send(Msg::Main(kept));
    }
}

/// Construye las lineas del hilo elegido: deduplica, sincroniza el hilo de nombre sin carreras,
/// separa el nombre, tokeniza y las reparte.
fn line_worker(app: AppHandle, rx: mpsc::Receiver<Msg>) {
    let mut dedupe = LineDeduper::new();
    let mut joiner = NameJoiner::new(8);
    let mut pending_name: Option<String> = None;
    let mut pending_started: Option<Instant> = None;
    let mut pending_first_frame: u64 = 0;
    let mut next_id: u64 = 1;
    // La linea pendiente se da por completa cuando lleva este tiempo sin cambiar.
    const SETTLE: Duration = Duration::from_millis(250);
    // Margen en el que un nombre que llega justo detras del hilo principal sigue perteneciendo a esa linea.
    const LATE_NAME: Duration = Duration::from_millis(160);
    loop {
        let wait = dedupe.pending_age().map(|a| SETTLE.saturating_sub(a)).unwrap_or(SETTLE);
        let mut ready: Vec<(Option<String>, String, u64)> = Vec::new();
        match rx.recv_timeout(wait) {
            Ok(Msg::Name(n)) => {
                let late = dedupe.has_pending()
                    && pending_name.is_none()
                    && pending_started.map(|t| t.elapsed() <= LATE_NAME).unwrap_or(false);
                if late {
                    let cleaned = names::clean_name_thread_text(&n);
                    if !cleaned.is_empty() && cleaned.chars().count() <= 24 {
                        pending_name = Some(cleaned);
                    }
                } else {
                    joiner.set_name(&n);
                }
            }
            Ok(Msg::Main(t)) => {
                let frame_now = crate::audio::current_frame();
                let dedupe_on = SESSION.lock().unwrap().as_ref().map(|s| s.prefs.filters.dedupe_lines).unwrap_or(true);
                if dedupe_on {
                    let had_pending = dedupe.has_pending();
                    if let Some(done) = dedupe.push(&t) {
                        ready.push((pending_name.take(), done, pending_first_frame));
                        pending_name = joiner.take();
                        pending_started = Some(Instant::now());
                        pending_first_frame = frame_now;
                    } else if !had_pending && dedupe.has_pending() {
                        pending_name = joiner.take();
                        pending_started = Some(Instant::now());
                        pending_first_frame = frame_now;
                    }
                } else {
                    if let Some(done) = dedupe.flush() {
                        ready.push((pending_name.take(), done, pending_first_frame));
                    }
                    pending_started = None;
                    pending_first_frame = 0;
                    ready.push((joiner.take(), t, frame_now));
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        // Aunque el juego siga repitiendo la misma linea, se emite en cuanto deja de cambiar.
        if dedupe.pending_age().map(|a| a >= SETTLE).unwrap_or(false) {
            if let Some(done) = dedupe.flush() {
                ready.push((pending_name.take(), done, pending_first_frame));
                pending_started = None;
                pending_first_frame = 0;
            }
        }
        for (thread_who, text, first_frame) in ready {
            emit_line(&app, thread_who, next_id, &text, first_frame);
            next_id += 1;
        }
    }
}

fn emit_line(app: &AppHandle, thread_who: Option<String>, id: u64, text: &str, first_frame: u64) {
    let (game_id, mut prefs) = {
        let s = SESSION.lock().unwrap();
        let Some(s) = s.as_ref() else { return };
        (s.game_id.clone(), s.prefs.clone())
    };
    let tok = tokenizer_for(app, &prefs.characters);
    let (who, raw_body) = match thread_who {
        Some(n) => {
            if names::is_ignored(&prefs, &n) {
                (None, text.to_string())
            } else {
                let canon = names::canonical_name(&prefs, &n).to_string();
                (Some(canon), text.to_string())
            }
        }
        None if prefs.filters.split_name => names::split_name_with(text, Some(&prefs), tok.as_deref()),
        None => (None, text.to_string()),
    };
    let joined_body = if prefs.filters.join_lines {
        filters::join_lines(&raw_body)
    } else {
        raw_body
    };
    let (body, ruby_spans) = filters::extract_ruby(&joined_body);
    if body.trim().is_empty() {
        return;
    }
    if let Some(n) = &who {
        if names::ensure_character(&mut prefs, n) {
            let _ = update_prefs(app, &game_id, prefs.clone());
        }
    }
    let color = who.as_deref().and_then(|n| names::color_of(&prefs, n));
    let dict_ref = dict();
    let tok = tokenizer_for(app, &prefs.characters);
    let line = match tok {
        Some(t) => {
            let (mut l, morphemes) = tokenize::build_line_with(&t, id, now_ms(), who, color, &body, &ruby_spans, dict_ref.as_deref());
            if let Some(d) = dict_ref {
                l.words = d.words(&l.toks);
                l.grammar = d.grammar_from_morphemes(&morphemes);
            }
            l
        }
        None => visor_core::jp::ReaderLine { id, at: now_ms(), who, color, text: body.clone(), toks: Vec::new(), words: Vec::new(), grammar: Vec::new() },
    };
    let _ = app.emit("th-line", &line);
    readstats::on_line(app, &line.text);
    // Registrar la linea en la linea temporal del bufer circular de audio (con su fotograma inicial exacto).
    crate::audio::on_line(&line, first_frame);
    if prefs.out.reader {
        crate::reader::server::broadcast(&line);
        // Captura del juego de esta frase (solo en memoria; se guarda al pedir Anki o ★).
        crate::shots::capture_line(app, line.id);
        // Si la frase ya esta en el glosario, la pagina recibe su estado (traduccion guardada, estrella...).
        crate::glossary::on_line(app, &line);
    }
    if prefs.out.clipboard {
        let copy = match &line.who {
            Some(n) => format!("{n}{}", line.text),
            None => line.text.clone(),
        };
        if let Ok(mut cb) = arboard::Clipboard::new() {
            let _ = cb.set_text(copy);
        }
    }
}

fn known_list() -> Vec<String> {
    KNOWN.lock().unwrap().as_ref().map(|k| k.list()).unwrap_or_default()
}

/// La pagina alterna una palabra conocida: se guarda y se reparte la lista nueva a todas las paginas.
fn toggle_known(app: &AppHandle, base: &str) {
    let list = {
        let mut g = KNOWN.lock().unwrap();
        let k = g.get_or_insert_with(Known::default);
        let on = k.toggle(base);
        readstats::on_known(app, base, on);
        crate::state::log_db_err("palabras conocidas", db(app).with(|c| dbd::known_set(c, base, on)));
        k.list()
    };
    publish_known(&list);
}

fn publish_known(list: &[String]) {
    crate::reader::server::set_extra("known", serde_json::json!(list));
    crate::reader::server::send(serde_json::json!({ "type": "known", "list": list }));
}

/// Eventos de la ventana «Texthook» que tambien recibe su panel en la pagina de lectura.
const HOOK_EVENTS: [&str; 8] = ["th-proc", "th-thread", "th-thread-removed", "th-text", "th-line", "th-search", "th-search-done", "th-log"];

/// Comando del panel de texthook de la pagina de lectura (`{"type":"hook","id","cmd","args"}`): los mismos que los
/// comandos Tauri de la ventana, respondidos con `{"type":"hookRes","id","ok","value"|"error"}`. En un hilo propio
/// porque algunos bloquean (reinyectar).
fn hook_cmd(app: &AppHandle, v: serde_json::Value) {
    use serde_json::{json, Value};
    let app = app.clone();
    std::thread::spawn(move || {
        let id = v.get("id").cloned().unwrap_or(Value::Null);
        let cmd = v.get("cmd").and_then(|c| c.as_str()).unwrap_or("");
        let args = v.get("args").cloned().unwrap_or_else(|| json!({}));
        let s = |k: &str| args.get(k).and_then(|x| x.as_str()).map(str::to_string);
        let none = |r: Result<(), String>| r.map(|_| Value::Null);
        let r: Result<Value, String> = match cmd {
            "th_status" => Ok(json!(crate::texthook::status())),
            "th_select_thread" => {
                if let Some(k) = s("key") {
                    select_and_save_thread(&app, k);
                }
                Ok(Value::Null)
            }
            "th_select_name_thread" => {
                select_and_save_name_thread(&app, s("key"));
                Ok(Value::Null)
            }
            "th_insert_code" => {
                let code = s("code").unwrap_or_default();
                let res = crate::texthook::insert_code(&code);
                if res.is_ok() {
                    remember_hook_code(&app, &code);
                }
                none(res)
            }
            "th_remove_hook" => none(crate::texthook::remove_hook(&s("key").unwrap_or_default())),
            "th_search_text" => {
                let cp = args.get("codepage").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
                let deep = args.get("deep").and_then(|x| x.as_bool()).unwrap_or(false);
                none(crate::texthook::search_text(&app, &s("text").unwrap_or_default(), cp, deep))
            }
            "th_search_cancel" => {
                crate::texthook::search_cancel(&app);
                Ok(Value::Null)
            }
            "th_reinject" => none(crate::texthook::reinject(&app)),
            "th_detach" => {
                crate::texthook::detach_all(&app);
                Ok(Value::Null)
            }
            "novel_get_prefs" => match s("gameId") {
                Some(g) => Ok(json!(novel_get_prefs(app.clone(), g))),
                None => Err("Falta el juego".into()),
            },
            "novel_save_prefs" => match (s("gameId"), args.get("prefs").cloned().map(serde_json::from_value::<NovelPrefs>)) {
                (Some(g), Some(Ok(p))) => none(update_prefs(&app, &g, p)),
                (_, Some(Err(e))) => Err(format!("Preferencias no válidas: {e}")),
                _ => Err("Faltan el juego o las preferencias".into()),
            },
            _ => Err(format!("Comando desconocido: {cmd}")),
        };
        let msg = match r {
            Ok(value) => json!({ "type": "hookRes", "id": id, "ok": true, "value": value }),
            Err(error) => json!({ "type": "hookRes", "id": id, "ok": false, "error": error }),
        };
        crate::reader::server::send(msg);
    });
}

/// Cambios de furigana/colores/tamano hechos desde la propia pagina de lectura.
pub fn init(app: &AppHandle) {
    use tauri::Listener;
    for ev in HOOK_EVENTS {
        app.listen_any(ev, move |e| {
            let payload: serde_json::Value = serde_json::from_str(e.payload()).unwrap_or(serde_json::Value::Null);
            crate::reader::server::send(serde_json::json!({ "type": "hookEvt", "event": ev, "payload": payload }));
        });
    }
    *KNOWN.lock().unwrap() = Some(Known::from_list(crate::state::log_db("palabras conocidas", db(app).with(dbd::known_load))));
    crate::reader::server::set_extra("known", serde_json::json!(known_list()));
    let app2 = app.clone();
    crate::reader::server::on_page_prefs(move |v| {
        let Some(reader) = v.get("reader").cloned() else { return };
        let Some((game_id, mut prefs)) = SESSION.lock().unwrap().as_ref().map(|s| (s.game_id.clone(), s.prefs.clone())) else { return };
        if let Ok(r) = serde_json::from_value(reader) {
            prefs.reader = r;
            let _ = update_prefs(&app2, &game_id, prefs);
        }
    });
    let app3 = app.clone();
    crate::reader::server::on_page_cmd(move |v| match v.get("type").and_then(|t| t.as_str()) {
        Some("openDicts") => {
            let dir = dicts_dir(&app3);
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::process::Command::new("explorer").arg(&dir).spawn();
        }
        Some("reloadDicts") => {
            load_dicts(&app3, true);
            let app_tok = app3.clone();
            std::thread::spawn(move || {
                ensure_base_tokenizer(&app_tok, true);
            });
        }
        Some("translate" | "translateGraph") => {
            if let Some(id) = v.get("lineId").and_then(|x| x.as_u64()) {
                let force = v.get("force").and_then(|x| x.as_bool()).unwrap_or(false);
                crate::ai::translate_graph(&app3, id, force);
            }
        }
        Some("explain") => {
            if let Some(id) = v.get("lineId").and_then(|x| x.as_u64()) {
                crate::ai::translate_graph(&app3, id, false);
            }
        }
        Some("translationState") => {
            if let Some(open) = v.get("open").and_then(|x| x.as_bool()) {
                crate::reader::hotkey::set_translation_open(open);
            }
        }
        Some("star") => {
            if let Some(id) = v.get("lineId").and_then(|x| x.as_u64()) {
                crate::glossary::toggle_star(&app3, id);
            }
        }
        Some("audioExtract") => {
            if let Some(id) = v.get("lineId").and_then(|x| x.as_u64()) {
                let force = v.get("force").and_then(|x| x.as_bool()).unwrap_or(false);
                crate::audio::extract_for_line(&app3, id, force);
            }
        }
        Some("audioTrim") => {
            if let (Some(id), Some(a), Some(b)) = (
                v.get("lineId").and_then(|x| x.as_u64()),
                v.get("startMs").and_then(|x| x.as_u64()),
                v.get("endMs").and_then(|x| x.as_u64()),
            ) {
                crate::audio::trim_for_line(&app3, id, a as u32, b as u32);
            }
        }
        Some("audioRescueExpand") => {
            if let Some(id) = v.get("lineId").and_then(|x| x.as_u64()) {
                crate::audio::expand_rescue_window(&app3, id);
            }
        }
        Some("audioEngineInstall") => {
            let line_id = v.get("lineId").and_then(|x| x.as_u64());
            crate::audio::install_engine_async(&app3, line_id);
        }
        Some("audioDiagGet") => {
            crate::audio::push_diag(&app3);
        }
        Some("synth") => {
            if let Some(id) = v.get("lineId").and_then(|x| x.as_u64()) {
                crate::audio::synth(&app3, id);
            }
        }
        Some(t @ ("glossaryList" | "phraseUpdate" | "phraseDelete" | "phraseGrade" | "phraseAnki")) => {
            if t == "glossaryList" {
                let f = v.get("filter").cloned().and_then(|f| serde_json::from_value(f).ok()).unwrap_or_default();
                crate::glossary::push_list(&app3, &f);
            } else {
                crate::glossary::on_page_cmd(&app3, t, &v);
            }
        }
        Some("hook") => hook_cmd(&app3, v.clone()),
        Some("statsGet") => readstats::push_stats(&app3),
        Some("ankiTest") => crate::anki::ensure_running(&app3),
        Some("ankiSync") => crate::anki::trigger_sync_ws(&app3),
        Some("anki" | "ankiSend") => crate::anki::send_note(&app3, v.clone()),
        Some("notebookList") => {
            let scope_all = v.get("scopeAll").and_then(|x| x.as_bool()).unwrap_or(false);
            crate::anki::push_notebook(&app3, scope_all);
        }
        Some("notebookDelete") => {
            if let Some(id) = v.get("id").and_then(|x| x.as_str()) {
                let scope_all = v.get("scopeAll").and_then(|x| x.as_bool()).unwrap_or(false);
                crate::anki::ws_notebook_delete(&app3, id.to_string(), scope_all);
            }
        }
        Some("notebookRequeue") => {
            if let Some(id) = v.get("id").and_then(|x| x.as_str()) {
                let scope_all = v.get("scopeAll").and_then(|x| x.as_bool()).unwrap_or(false);
                crate::anki::ws_notebook_requeue(&app3, id.to_string(), scope_all);
            }
        }
        Some("known") => {
            if let Some(b) = v.get("base").and_then(|b| b.as_str()) {
                toggle_known(&app3, b);
            }
        }
        Some("switchMode") => {
            if let Some(m) = v.get("mode").and_then(|m| m.as_str()) {
                let app_sw = app3.clone();
                let mode = m.to_string();
                std::thread::spawn(move || {
                    let _ = crate::reader::overlay::reader_overlay_switch_mode(app_sw, mode);
                });
            }
        }
        _ => {}
    });
}

/* ------------------------------------------------------------------ */
/* Comandos                                                             */
/* ------------------------------------------------------------------ */

#[tauri::command]
pub fn novel_get_prefs(app: AppHandle, game_id: String) -> NovelPrefs {
    if let Some(s) = SESSION.lock().unwrap().as_ref().filter(|s| s.game_id == game_id) {
        return s.prefs.clone();
    }
    load_prefs(&app, &game_id)
}

#[tauri::command]
pub fn novel_save_prefs(app: AppHandle, game_id: String, prefs: NovelPrefs) -> Result<(), String> {
    update_prefs(&app, &game_id, prefs)
}

/// Guarda la geometria y apariencia del overlay (`OverlayRect`) para la novela activa en curso.
pub fn save_active_overlay_rect(app: &AppHandle, rect: visor_core::jp::OverlayRect) -> Result<visor_core::jp::OverlayRect, String> {
    let norm = rect.normalized();
    let Some((game_id, mut prefs)) = SESSION.lock().unwrap().as_ref().map(|s| (s.game_id.clone(), s.prefs.clone())) else {
        return Ok(norm);
    };
    prefs.overlay = norm.clone();
    update_prefs(app, &game_id, prefs)?;
    Ok(norm)
}

/// Abre el lector en el navegador externo (modo doble pantalla).
pub fn open_reader_browser(app: &AppHandle) -> Result<(), String> {
    crate::reader::server::start(app)?;
    load_dicts(app, false);
    let pid = crate::texthook::status().proc.map(|p| p.pid);
    let r = crate::reader::monitor::reading_monitor(pid);
    open_browser(app, (r.x, r.y, r.w, r.h));
    Ok(())
}

#[tauri::command]
pub fn novel_open_reader(app: AppHandle) -> Result<(), String> {
    if crate::reader::overlay::should_use_overlay(&app.state::<AppState>()) {
        crate::reader::server::start(&app)?;
        load_dicts(&app, false);
        let pids = app
            .state::<AppState>()
            .active
            .lock()
            .unwrap()
            .as_ref()
            .map(|a| a.pids.lock().unwrap().clone())
            .unwrap_or_default();
        return crate::reader::overlay::show(&app, pids);
    }
    open_reader_browser(&app)
}

#[tauri::command]
pub fn novel_reader_url() -> String {
    crate::reader::server::url()
}

#[tauri::command]
pub fn novel_yomitan_css() -> String {
    include_str!("../../src/reader/yomitan-popup.css").to_string()
}
