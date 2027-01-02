//! `POST /api/v1/call`: ejecuta desde la tablet los mismos comandos que la interfaz llama con `invoke`.
//!
//! `dispatch` recibe el nombre del comando y los argumentos tal como los manda el JS (claves en camelCase, que es
//! como Tauri convierte los parametros snake_case de Rust) y llama a la funcion del comando. Lo que no esta aqui
//! da `CALL_NOT_ALLOWED` (403): ventanas y atajos del PC (`window_monitor`, `hotkey_suspend`, `exit_app`...),
//! copias de seguridad y biblioteca, abrir carpetas o elegir rutas del PC, texthook, Anki, el lector de novelas y
//! los datos del propio servidor remoto.
use crate::state::AppState;
use crate::{achievements, anki, glossary, novel, releases, saves, sgdb};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Manager};
use visor_core::remote::{CALL_BAD_ARGS, CALL_NOT_ALLOWED};

type Res = Result<Value, String>;

/// Argumento `k` (si falta se trata como `null`, asi que los `Option` quedan en `None`).
fn arg<T: DeserializeOwned>(args: &Value, k: &str) -> Result<T, String> {
    let v = args.get(k).cloned().unwrap_or(Value::Null);
    serde_json::from_value(v).map_err(|e| format!("{CALL_BAD_ARGS} ({k}): {e}"))
}

/// Resultado de un comando como JSON (`()` -> `null`).
fn out<T: Serialize>(r: Result<T, String>) -> Res {
    r.and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string()))
}

/// Valor que no puede fallar.
fn val<T: Serialize>(v: T) -> Res {
    out(Ok::<T, String>(v))
}

/// Para los comandos `async` de Tauri: se esperan en el hilo de la peticion.
fn block<F: std::future::Future>(f: F) -> F::Output {
    tauri::async_runtime::block_on(f)
}

/// Ejecuta `f` en el hilo principal (lo que toca la ventana o la pantalla principal) y espera su resultado.
fn on_main<T: Send + 'static>(app: &AppHandle, f: impl FnOnce(AppHandle) -> T + Send + 'static) -> Result<T, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    let app2 = app.clone();
    app.run_on_main_thread(move || {
        let _ = tx.send(f(app2));
    })
    .map_err(|e| e.to_string())?;
    rx.recv_timeout(std::time::Duration::from_secs(30)).map_err(|_| "El visor no respondió a tiempo".to_string())
}

pub fn dispatch(app: &AppHandle, caller: &visor_core::remote::Caller, cmd: &str, args: Value) -> Res {
    let st = || app.state::<AppState>();
    let a = &args;
    match cmd {
        /* --- biblioteca y ajustes --- */
        "get_config" => {
            // Nunca se envian claves privadas de APIs ni tokens internos del host a dispositivos remotos.
            let mut c = crate::get_config(st());
            c.sgdb_key.clear();
            c.deepseek_key.clear();
            c.gemini_key.clear();
            c.igdb_client_secret.clear();
            c.remote_token.clear();
            val(c)
        }
        "save_config" => {
            // Un cliente remoto solo puede modificar preferencias compartidas de la biblioteca (metas, Mi lista,
            // vista/orden): los ajustes locales del host (rutas, claves, atajos, red, monitor, modo partida,
            // Frame Gen, Nintendo, categorias) se preservan siempre tal cual esten en el PC principal.
            let incoming: visor_core::config::Config = arg(a, "config")?;
            let merged = {
                let state = st();
                let mut cur = state.config.lock().unwrap().clone();
                cur.achievements_card_variant = incoming.achievements_card_variant;
                cur.titles_view = incoming.titles_view;
                cur.shots_view = incoming.shots_view;
                cur.shots_order = incoming.shots_order;
                cur.accent_mode = incoming.accent_mode;
                cur.accent_fixed = incoming.accent_fixed;
                cur.theme = incoming.theme;
                cur.pinned = incoming.pinned;
                cur.sound = incoming.sound;
                cur.show_hidden = incoming.show_hidden;
                cur.sgdb_auto = incoming.sgdb_auto;
                cur.goal_vn = incoming.goal_vn;
                cur.goal_jvn = incoming.goal_jvn;
                cur.goal_pc = incoming.goal_pc;
                cur.goal_switch = incoming.goal_switch;
                cur.goal_hist = incoming.goal_hist;
                cur.titles_order = incoming.titles_order;
                cur.titles_zoom = incoming.titles_zoom;
                cur.collections_style = incoming.collections_style;
                cur.motion_style = incoming.motion_style;
                cur.list_stalled = incoming.list_stalled;
                cur.list_stalled_days = incoming.list_stalled_days;
                cur.list_stalled_action = incoming.list_stalled_action;
                cur.list_auto_play = incoming.list_auto_play;
                cur
            };
            out(crate::save_config(app.clone(), st(), merged))
        }
        "scan_library" => out(block(crate::scan_library(app.clone(), st()))),
        "cached_library" => out(block(crate::cached_library(st()))),
        "get_thumb" => out(block(crate::get_thumb(st(), arg(a, "path")?))),
        "prefetch_thumbs" => val(crate::prefetch_thumbs(app.clone(), st(), arg(a, "paths")?)),
        "get_favorites" => val(crate::get_favorites(st())),
        "set_favorite" => out(crate::set_favorite(st(), arg(a, "path")?, arg(a, "on")?)),
        "launch_stream" => {
            let id: String = arg(a, "id")?;
            let state = st();
            let mut game = state.games.lock().unwrap().iter().find(|g| g.id == id).cloned();
            if game.is_none() {
                // Aun no hay escaneo (o el juego es nuevo).
                let (_, found, _) = crate::scan_full(&state);
                game = found.iter().find(|g| g.id == id).cloned();
                *state.games.lock().unwrap() = found;
            }
            // La partida queda a nombre de quien la pide (streaming desde la tablet o desde otro PC).
            out(crate::stream::launch(app, game.ok_or("Juego no encontrado")?, caller.device_id.clone(), caller.kind.clone()))
        }
        "stream_cancel" => {
            if let Err(e) = crate::stream::can_control_session(app, &caller.device_id) {
                return Err(e);
            }
            val(crate::stream::cancel())
        }
        "close_game" => {
            if let Err(e) = crate::stream::can_control_session(app, &caller.device_id) {
                return Err(e);
            }
            out(crate::stream::close(app, arg(a, "force").unwrap_or(false)))
        }
        "launch_game" => {
            let id: String = arg(a, "id")?;
            // El lanzador toca la ventana y la pantalla principal: va en el hilo principal.
            out(on_main(app, move |app| {
                let st = app.state::<AppState>();
                crate::launch_game(app.clone(), st, id)
            })?)
        }
        "goal_notice" => val(crate::goal_notice(app.clone(), arg(a, "id")?, arg(a, "at")?, arg(a, "text")?, arg(a, "days")?, arg(a, "key")?, arg(a, "sub").ok())),
        "set_hidden" => out(crate::set_hidden(st(), arg(a, "id")?, arg(a, "name")?, arg(a, "platform")?, arg(a, "hidden")?)),
        "set_accent_override" => out(crate::set_accent_override(st(), arg(a, "id")?, arg(a, "color")?)),
        "set_sort_pref" => out(crate::set_sort_pref(st(), arg(a, "id")?, arg(a, "mode")?)),
        "set_magpie_mode" => out(crate::set_magpie_mode(app.clone(), st(), arg(a, "id")?, arg(a, "mode")?)),
        "set_title_status" => out(crate::set_title_status(st(), arg(a, "id")?, arg(a, "status")?, arg(a, "finishedMs")?, arg(a, "rating")?)),
        "set_release_date" => out(crate::set_release_date(st(), arg(a, "id")?, arg(a, "year")?, arg(a, "month")?, arg(a, "day")?)),
        /* --- calendario de lanzamientos, descubrir y lista de deseados --- */
        "releases_list" => out(releases::releases_list(app.clone(), st())),
        "releases_add" => out(block(releases::releases_add(app.clone(), st(), arg(a, "input")?))),
        "releases_update" => out(releases::releases_update(st(), arg(a, "input")?)),
        "releases_remove" => out(releases::releases_remove(st(), arg(a, "id")?)),
        "releases_search" => out(block(releases::releases_search(st(), arg(a, "query")?, arg(a, "source")?))),
        "releases_discover" => out(block(releases::releases_discover(st()))),
        "releases_refresh" => out(block(releases::releases_refresh(app.clone(), st(), arg(a, "force")?))),
        "releases_reorder_wishlist" => out(releases::releases_reorder_wishlist(st(), arg(a, "cat")?, arg(a, "ids")?)),
        "releases_reconcile_library" => out(releases::releases_reconcile_library(st(), arg(a, "steamIds")?, arg(a, "normNames")?)),
        "releases_send_to_pending" => out(releases::releases_send_to_pending(app.clone(), st(), arg(a, "id")?)),
        "game_stats" => out(crate::game_stats(st(), arg(a, "id")?)),
        "set_pending_order" => out(crate::set_pending_order(st(), arg(a, "ids")?)),
        "snooze_stalled" => out(crate::snooze_stalled(st(), arg(a, "ids")?)),
        "magpie_status" => out(block(crate::magpie_status(app.clone(), st()))),
        "get_collections" => val(crate::get_collections(st())),
        "save_collections" => out(crate::save_collections(st(), arg(a, "collections")?)),
        "convert_collections" => out(crate::convert_collections(st(), arg(a, "platforms")?)),
        "move_shots" => out(crate::move_shots(st(), arg(a, "paths")?, arg(a, "targetDir")?)),
        "trash_shots" => out(block(crate::trash_shots(st(), arg(a, "paths")?))),
        "remove_game" => out(crate::remove_game(st(), arg(a, "id")?)),
        "move_game_platform" => out(crate::move_game_platform(st(), arg(a, "id")?, arg(a, "platform")?)),
        "capture_now" => val(crate::capture_now(app.clone())),
        "suspend_pc" => {
            if let Some(active) = st().active.lock().unwrap().as_ref() {
                return Err(format!("No se puede suspender el PC principal mientras está abierto {}", active.name));
            }
            out(crate::suspend_pc())
        }
        "pc_mac" => val(crate::pc_mac()),
        /* --- menu sobre el juego (version reducida de la tablet) --- */
        "quickmenu_state" => out(block(crate::quickmenu::quickmenu_state(app.clone()))),
        "quickmenu_set_context" => { crate::quickmenu::quickmenu_set_context(arg(a, "ctx")?); val(()) }
        "quickmenu_capture" => { crate::quickmenu::quickmenu_capture(app.clone()); val(()) }
        "quickmenu_close_game" => {
            if let Err(e) = crate::stream::can_control_session(app, &caller.device_id) {
                return Err(e);
            }
            crate::stream::mark_remote_close();
            if app.state::<AppState>().active.lock().unwrap().is_some() {
                crate::quickmenu::quickmenu_close_game(app.clone());
            } else {
                let _ = crate::stream::close(app, true);
            }
            val(())
        }
        "quickmenu_trash" => out(block(crate::quickmenu::quickmenu_trash(app.clone(), st(), arg(a, "paths")?))),

        "audio_outputs" => out(block(crate::audio_outputs())),
        "set_audio_output" => out(block(crate::set_audio_output(app.clone(), arg(a, "id")?))),

        /* --- partidas guardadas --- */
        "saves_info" => out(block(saves::saves_info(st(), arg(a, "id")?))),
        "saves_set_enabled" => out(saves::saves_set_enabled(st(), arg(a, "id")?, arg(a, "path")?, arg(a, "kind")?, arg(a, "enabled")?)),
        "saves_remove" => out(saves::saves_remove(st(), arg(a, "id")?, arg(a, "path")?)),
        "saves_accept_suggestion" => out(block(saves::saves_accept_suggestion(st(), arg(a, "id")?, arg(a, "path")?))),
        "saves_dismiss_suggestion" => out(saves::saves_dismiss_suggestion(st(), arg(a, "id")?, arg(a, "path")?, arg(a, "global")?)),
        "saves_scan_last_session" => out(block(saves::saves_scan_last_session(st(), arg(a, "id")?))),
        "saves_scan_library" => out(block(saves::saves_scan_library(st(), arg(a, "backupMissing")?))),
        "saves_backup" => out(block(saves::saves_backup(st(), arg(a, "id")?))),
        "saves_restore" => out(block(saves::saves_restore(st(), arg(a, "id")?, arg(a, "file")?, a.get("cleanNew").and_then(|v| v.as_bool())))),
        "saves_restore_file" => out(block(saves::saves_restore_file(st(), arg(a, "id")?, arg(a, "file")?, arg(a, "entry")?))),
        "saves_copy_files" => out(block(saves::saves_copy_files(st(), arg(a, "id")?, arg(a, "file")?))),
        "saves_set_note" => out(saves::saves_set_note(st(), arg(a, "id")?, arg(a, "file")?, arg(a, "note")?)),
        "saves_set_pinned" => out(saves::saves_set_pinned(st(), arg(a, "id")?, arg(a, "file")?, arg(a, "pinned")?)),
        "saves_delete_copy" => out(saves::saves_delete_copy(st(), arg(a, "id")?, arg(a, "file")?)),
        "saves_status" => val(saves::saves_status(st())),
        "saves_update_manifest" => out(block(saves::saves_update_manifest(st()))),

        /* --- SteamGridDB --- */
        "sgdb_auto" => out(sgdb::sgdb_auto(app.clone(), st(), arg(a, "titles")?, arg(a, "force")?)),
        "sgdb_search" => out(block(sgdb::sgdb_search(st(), arg(a, "term")?))),
        "sgdb_images" => out(block(sgdb::sgdb_images(st(), arg(a, "gameId")?, arg(a, "kind")?, arg(a, "page")?))),
        "sgdb_info" => val(sgdb::sgdb_info(st(), arg(a, "titleId")?)),
        "sgdb_link" => val(sgdb::sgdb_link(st(), arg(a, "titleId")?, arg(a, "gameId")?, arg(a, "gameName")?, arg(a, "year")?)),
        "sgdb_apply" => out(block(sgdb::sgdb_apply(st(), arg(a, "titleId")?, arg(a, "kind")?, arg(a, "image")?))),
        "sgdb_clear" => out(sgdb::sgdb_clear(st(), arg(a, "titleId")?, arg(a, "kind")?)),

        /* --- frases, lectura y logros --- */
        "phrases_list" => val(glossary::phrases_list(app.clone(), arg(a, "gameId")?, arg(a, "filter")?)),
        "phrases_get" => val(glossary::phrases_get(app.clone(), arg(a, "gameId")?, arg(a, "id")?)),
        "phrases_update" => out(glossary::phrases_update(app.clone(), arg(a, "gameId")?, arg(a, "id")?, arg(a, "patch")?)),
        "phrases_grade" => out(glossary::phrases_grade(app.clone(), arg(a, "gameId")?, arg(a, "id")?, arg(a, "gradeN")?)),
        "phrases_delete" => val(glossary::phrases_delete(app.clone(), arg(a, "gameId")?, arg(a, "id")?)),
        "phrases_due_count" => val(glossary::phrases_due_count(app.clone(), arg(a, "gameId")?)),
        "phrases_media_dir" => val(glossary::phrases_media_dir(app.clone())),
        "anki_test" => val(block(anki::anki_test(app.clone()))),
        "anki_create_deck" => out(block(anki::anki_create_deck(app.clone()))),
        "anki_apply_style" => out(block(anki::anki_apply_style(app.clone()))),
        "anki_sync_now" => out(block(anki::anki_sync_now(app.clone()))),
        "anki_repair_word_audio" => out(block(anki::anki_repair_word_audio(app.clone()))),
        "anki_queue_list" => val(anki::anki_queue_list(
            app.clone(),
            arg(a, "gameId")?,
            arg(a, "status")?,
            arg(a, "kind")?,
        )),
        "anki_queue_summary" => val(anki::anki_queue_summary(app.clone(), arg(a, "gameId")?)),
        "anki_queue_delete" => val(anki::anki_queue_delete(app.clone(), arg(a, "id")?)),
        "anki_queue_requeue" => val(anki::anki_queue_requeue(app.clone(), arg(a, "id")?)),
        "anki_fields" => out(block(anki::anki_fields(app.clone(), arg(a, "model")?))),
        "anki_guess_map" => out(block(anki::anki_guess_map(app.clone(), arg(a, "model")?))),
        "novel_get_prefs" => val(novel::novel_get_prefs(app.clone(), arg(a, "gameId")?)),
        "novel_save_prefs" => out(novel::novel_save_prefs(app.clone(), arg(a, "gameId")?, arg(a, "prefs")?)),
        "readstats_get" => val(novel::readstats::readstats_get(app.clone(), arg(a, "gameId")?)),
        "readstats_live" => val(novel::readstats::readstats_live()),
        "get_game_achievements" => out(block(achievements::get_game_achievements(app.clone(), arg(a, "gameId")?, arg(a, "appId")?))),
        "get_achievements_summary" => out(block(achievements::get_achievements_summary(app.clone(), arg(a, "gameId")?, arg(a, "appId")?))),
        "week_achievements" => out(block(achievements::week_achievements(app.clone(), arg(a, "fromMs")?, arg(a, "toMs")?))),
        "achievements_overview" => out(block(achievements::achievements_overview(app.clone()))),
        "set_achievements_card_variant" => out(achievements::set_achievements_card_variant(app.clone(), arg(a, "gameId")?, arg(a, "variant")?)),
        "get_achievements_card_variant" => out(achievements::get_achievements_card_variant(app.clone(), arg(a, "gameId")?)),

        /* --- multi-PC: juegos instalados en los clientes y sus partidas --- */
        "match_title" => out(crate::installs::match_title(&st(), &arg::<String>(a, "platform")?, &serde_json::from_value(a.clone()).map_err(|e| format!("{CALL_BAD_ARGS}: {e}"))?)),
        "register_install" => out(crate::installs::register_install(&st(), caller, serde_json::from_value(a.clone()).map_err(|e| format!("{CALL_BAD_ARGS}: {e}"))?)),
        "unregister_install" => out(crate::installs::unregister_install(&st(), caller, &arg::<String>(a, "gameId")?)),
        "sessions_upload" => out(crate::installs::sessions_upload(&st(), caller, arg(a, "sessions")?)),
        "reads_upload" => out(crate::installs::reads_upload(&st(), caller, arg(a, "reads")?)),
        "phrases_upload" => out(crate::installs::phrases_upload(&st(), caller, arg(a, "phrases")?)),
        "phrase_media_upload" => out(crate::installs::phrase_media_upload(&st(), caller, &arg::<String>(a, "name")?, &arg::<String>(a, "data")?)),
        "anki_cards_upload" => out(crate::installs::anki_cards_upload(&app, &st(), caller, arg(a, "cards")?)),
        "anki_cards_flush" => out(crate::installs::anki_cards_flush(
            &app,
            caller,
            a.get("allowLaunch").and_then(|v| v.as_bool()).unwrap_or(false),
        )),
        _ => Err(CALL_NOT_ALLOWED.into()),
    }
}
