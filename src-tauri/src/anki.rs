//! Anki v2 con cola local offline (`anki_cards` en `visor.db`), sincronización silenciosa hacia AnkiConnect + AnkiWeb
//! y compatibilidad total con los mazos `Japonés::Vocabulario` (Click Card) y `Japonés::Frases` (Gráfico v2).
//!
//! Flujo principal:
//! - Mientras lees una novela visual, **Anki no necesita estar abierto**: cada tarjeta se guarda al instante en
//!   `anki_cards` congelando captura, audio MP3/WAV y `TranslationGraph` v2.
//! - Si la frase aún no tenía `TranslationGraph` v2 y `anki_auto_graph` está activo, se genera en segundo plano con
//!   Gemini/DeepSeek y se guarda tanto en `phrases` como en la tarjeta encolada.
//! - Si AnkiConnect ya está respondiendo, se vuelca al instante y se programa un `sync` con debounce hacia AnkiWeb.
//! - Al cerrar la novela (`on_exit`) o al pulsar «Sincronizar ahora», si quedan tarjetas pendientes, Visor abre
//!   `anki.exe` minimizado, sube las tarjetas con su media, llama a `sync` (AnkiWeb → AnkiDroid) y cierra Anki si lo
//!   abrió Visor.
use crate::glossary;
use crate::state::AppState;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use visor_core::config::AnkiMap;
use visor_core::jp::anki::{build_add_note, guess_map, NoteInput};
use visor_core::jp::anki_tpl::{self, OWN_MODEL};
use visor_core::jp::cards::{
    self, card_id, card_tags, deck_for_kind, CardKind, CardStatus, QueueSummary, QueuedCard,
};
use visor_core::jp::phrases::Phrase;

static SYNC_LOCK: Mutex<()> = Mutex::new(());
static SYNCING: AtomicBool = AtomicBool::new(false);
static DEBOUNCE_SEQ: AtomicU64 = AtomicU64::new(0);

fn cfg(app: &AppHandle) -> visor_core::Config {
    app.state::<AppState>().config.lock().unwrap().clone()
}

fn db(app: &AppHandle) -> std::sync::Arc<visor_core::db::Db> {
    app.state::<AppState>().db.clone()
}

/// Llamada a AnkiConnect (versión 6). Devuelve `result` o el texto del error.
fn call(url: &str, action: &str, params: Value) -> Result<Value, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(2))
        .timeout(Duration::from_secs(30))
        .build();
    let resp = agent
        .post(url)
        .send_json(json!({ "action": action, "version": 6, "params": params }))
        .map_err(|e| match e {
            ureq::Error::Status(c, _) => format!("AnkiConnect respondió {c}"),
            ureq::Error::Transport(t) => format!(
                "AnkiConnect no responde en {url} (las tarjetas se guardan en la cola local hasta sincronizar). ({t})"
            ),
        })?;
    let v: Value = resp.into_json().map_err(|e| format!("Respuesta ilegible de AnkiConnect: {e}"))?;
    match v.get("error") {
        Some(Value::String(e)) => Err(friendly(e)),
        _ => Ok(v.get("result").cloned().unwrap_or(Value::Null)),
    }
}

fn is_connect_up(url: &str) -> bool {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_millis(600))
        .timeout(Duration::from_secs(2))
        .build();
    agent
        .post(url)
        .send_json(json!({ "action": "version", "version": 6, "params": {} }))
        .is_ok()
}

/// Crea el mazo si no existe (AnkiConnect `createDeck`; soporta submazos `Padre::Hijo`).
fn ensure_deck(url: &str, deck: &str) -> Result<(), String> {
    if strings(&call(url, "deckNames", json!({}))?).iter().any(|d| d == deck) {
        return Ok(());
    }
    call(url, "createDeck", json!({ "deck": deck })).map(|_| ())
}

/// Crea el tipo de nota propio («Visor · Japonés») si no existe, le añade los campos nuevos (`Escena`, `PistaFrase`,
/// `GraficoJSON`, `Nota`) y actualiza su plantilla v2 automáticamente si aún tenía la plantilla antigua.
fn ensure_model(url: &str, style: &str) -> Result<(), String> {
    if !strings(&call(url, "modelNames", json!({}))?).iter().any(|m| m == OWN_MODEL) {
        return call(url, "createModel", anki_tpl::create_model_params(style)).map(|_| ());
    }
    let have = strings(&call(url, "modelFieldNames", json!({ "modelName": OWN_MODEL }))?);
    let mut added_any = false;
    for (i, f) in anki_tpl::FIELDS.iter().filter(|f| !have.iter().any(|h| h == *f)).enumerate() {
        call(
            url,
            "modelFieldAdd",
            json!({ "modelName": OWN_MODEL, "fieldName": f, "index": have.len() + i }),
        )?;
        added_any = true;
    }
    let tpls = call(url, "modelTemplates", json!({ "modelName": OWN_MODEL })).ok();
    let front = tpls.as_ref().and_then(|t| t["Tarjeta"]["Front"].as_str()).unwrap_or("");
    let back = tpls.as_ref().and_then(|t| t["Tarjeta"]["Back"].as_str()).unwrap_or("");
    let needs_tpl_update = added_any
        || (tpls.is_some()
            && (!back.contains("vg-vlist")
                || !front.contains("AudioPalabra")
                || !back.contains("AudioFraseArchivo")));
    if needs_tpl_update {
        // Conserva el diseño que ya tenía la plantilla en Anki para no pisarlo con un valor antiguo de config.json.
        let target_style = anki_tpl::detect_style(front, back).unwrap_or(style);
        let (tpl, css) = anki_tpl::update_model_params(target_style);
        call(url, "updateModelTemplates", tpl)?;
        call(url, "updateModelStyling", css)?;
    }
    Ok(())
}

/// Aplica el diseño elegido al tipo de nota propio (lo crea o añade campos si hace falta).
fn apply_style(url: &str, style: &str) -> Result<(), String> {
    ensure_model(url, style)?;
    let (tpl, css) = anki_tpl::update_model_params(style);
    call(url, "updateModelTemplates", tpl)?;
    call(url, "updateModelStyling", css).map(|_| ())
}

/// Envía una `NoteInput` a AnkiConnect (`addNote`) usando el tipo propio o uno externo.
fn add_note_rpc(c: &visor_core::Config, deck: &str, model: &str, input: &NoteInput) -> Result<i64, String> {
    ensure_deck(&c.anki_url, deck)?;
    let params = if model.is_empty() || model == OWN_MODEL {
        ensure_model(&c.anki_url, &c.anki_style)?;
        anki_tpl::build_own_note(deck, input)
    } else {
        build_add_note(deck, model, &c.anki_map, input)
    };
    call(&c.anki_url, "addNote", params)?
        .as_i64()
        .ok_or_else(|| "Anki no devolvió el id de la nota.".to_string())
}

fn friendly(e: &str) -> String {
    let l = e.to_lowercase();
    if l.contains("duplicate") {
        "Esa nota ya existe en Anki (duplicada).".into()
    } else if l.contains("model was not found") || l.contains("model not found") {
        "El tipo de nota no existe en Anki: elígelo en Ajustes › Lectura.".into()
    } else if l.contains("deck was not found") || l.contains("deck not found") {
        "El mazo no existe en Anki: elígelo en Ajustes › Lectura.".into()
    } else if l.contains("field") {
        format!("Algún campo del mapeo no existe en el tipo de nota ({e}). Revisa Ajustes › Lectura.")
    } else {
        format!("Anki: {e}")
    }
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect())
        .unwrap_or_default()
}

pub fn queue_summary(app: &AppHandle, game_id: Option<&str>) -> QueueSummary {
    db(app)
        .with(|c| cards::cards_summary(c, game_id))
        .unwrap_or_default()
}

/// Estado de Anki + cola local para la cabecera, el overlay y el modal de ajuste.
pub fn state(app: &AppHandle) -> Value {
    let c = cfg(app);
    let q = queue_summary(app, None);
    let syncing = SYNCING.load(Ordering::Relaxed);
    let dw = deck_for_kind(&c, CardKind::Word, None);
    let ds = deck_for_kind(&c, CardKind::Sentence, None);
    if let Some(host) = crate::client::host_name(app) {
        let model = if c.anki_model.is_empty() { OWN_MODEL.to_string() } else { c.anki_model.clone() };
        let models = if c.anki_model.is_empty() || c.anki_model == OWN_MODEL {
            vec![OWN_MODEL.to_string()]
        } else {
            vec![OWN_MODEL.to_string(), c.anki_model.clone()]
        };
        return json!({
            "ok": true,
            "clientHost": host,
            "deck": ds,
            "deckWords": dw,
            "deckSentences": ds,
            "wordHint": c.anki_word_hint,
            "autoGraph": c.anki_auto_graph,
            "syncOnExit": c.anki_sync_on_exit,
            "model": model,
            "decks": vec![dw, ds],
            "models": models,
            "queue": q,
            "syncing": syncing,
        });
    }
    let model_of = |list: &[String]| {
        if !c.anki_model.is_empty() && list.contains(&c.anki_model) {
            c.anki_model.clone()
        } else {
            OWN_MODEL.to_string()
        }
    };
    let r = call(&c.anki_url, "version", json!({})).and_then(|_| {
        Ok((
            strings(&call(&c.anki_url, "deckNames", json!({}))?),
            strings(&call(&c.anki_url, "modelNames", json!({}))?),
        ))
    });
    match r {
        Ok((mut decks, mut models)) => {
            for d in [&dw, &ds] {
                if !decks.iter().any(|x| x == d) {
                    decks.push(d.clone());
                }
            }
            if !models.iter().any(|x| x == OWN_MODEL) {
                models.insert(0, OWN_MODEL.to_string());
            }
            json!({
                "ok": true,
                "deck": ds,
                "deckWords": dw,
                "deckSentences": ds,
                "wordHint": c.anki_word_hint,
                "autoGraph": c.anki_auto_graph,
                "syncOnExit": c.anki_sync_on_exit,
                "model": model_of(&models),
                "decks": decks,
                "models": models,
                "queue": q,
                "syncing": syncing,
            })
        }
        Err(e) => {
            let decks = vec![dw.clone(), ds.clone()];
            let models = if c.anki_model.is_empty() || c.anki_model == OWN_MODEL {
                vec![OWN_MODEL.to_string()]
            } else {
                vec![OWN_MODEL.to_string(), c.anki_model.clone()]
            };
            json!({
                "ok": false,
                "deck": ds,
                "deckWords": dw,
                "deckSentences": ds,
                "wordHint": c.anki_word_hint,
                "autoGraph": c.anki_auto_graph,
                "syncOnExit": c.anki_sync_on_exit,
                "model": if c.anki_model.is_empty() { OWN_MODEL.to_string() } else { c.anki_model.clone() },
                "decks": decks,
                "models": models,
                "queue": q,
                "syncing": syncing,
                "error": e,
            })
        }
    }
}

/// Publica el estado de Anki, la cola y el Cuaderno unificado a las páginas de lectura y a la app principal.
pub fn broadcast_state(app: &AppHandle) {
    let s = state(app);
    crate::reader::server::set_extra("anki", s.clone());
    crate::reader::server::send(json!({ "type": "anki", "state": s }));
    push_notebook(app, false);
    let _ = app.emit("anki-queue-changed", &s);
}

/// Envía las tarjetas del Cuaderno unificado (Palabras + Frases) a la página de lectura / overlay.
pub fn push_notebook(app: &AppHandle, scope_all: bool) {
    let game_id = if scope_all {
        None
    } else {
        crate::novel::current_game().map(|(id, _)| id)
    };
    let cards_vec = db(app)
        .with(|c| cards::cards_list(c, game_id.as_deref(), None, None))
        .unwrap_or_default();
    let summary = queue_summary(app, game_id.as_deref());
    let all_summary = queue_summary(app, None);
    let payload = json!({
        "cards": cards_vec,
        "summary": summary,
        "allSummary": all_summary,
        "scopeAll": scope_all || game_id.is_none(),
    });
    if !scope_all {
        crate::reader::server::set_extra("notebook", payload.clone());
    }
    crate::reader::server::send(json!({
        "type": "notebook",
        "cards": payload["cards"],
        "summary": payload["summary"],
        "allSummary": payload["allSummary"],
        "scopeAll": payload["scopeAll"],
    }));
}

pub fn ws_notebook_delete(app: &AppHandle, id: String, scope_all: bool) {
    let ok = db(app).with(|c| cards::card_delete(c, &id)).unwrap_or(false);
    if ok {
        let s = state(app);
        crate::reader::server::set_extra("anki", s.clone());
        crate::reader::server::send(json!({ "type": "anki", "state": s }));
        push_notebook(app, scope_all);
        let _ = app.emit("anki-queue-changed", &s);
        crate::reader::server::send(json!({ "type": "toast", "msg": "Tarjeta borrada del cuaderno" }));
    }
}

pub fn ws_notebook_requeue(app: &AppHandle, id: String, scope_all: bool) {
    let ok = db(app)
        .with(|c| cards::card_requeue(c, &id, glossary::now_ms()))
        .unwrap_or(false);
    if ok {
        let s = state(app);
        crate::reader::server::set_extra("anki", s.clone());
        crate::reader::server::send(json!({ "type": "anki", "state": s }));
        push_notebook(app, scope_all);
        let _ = app.emit("anki-queue-changed", &s);
        crate::reader::server::send(json!({ "type": "toast", "msg": "Tarjeta re-encolada para sincronizar" }));
    }
}

/* ------------------------------------------------------------------ */
/* Guardado instantáneo en cola local (1 toque o modal de ajuste)     */
/* ------------------------------------------------------------------ */

/// Guarda una tarjeta (palabra o frase) en la cola local `anki_cards` sin requerir Anki abierto.
/// - `audio = "auto"` (guardado en 1 toque): extrae el clip del búfer retroactivo si aún no estaba cacheado.
/// - `audio = "clip" | "rec"`: usa el clip extraído/recortado del búfer.
/// - `audio = "synth"`: genera/usa voz sintética Windows.
/// - `audio = "none"`: sin audio.
/// Tras responder instantáneamente con `ankiResult`, si falta `TranslationGraph` y `autoGraph` está activo,
/// lo genera en segundo plano y luego intenta volcar a AnkiConnect si ya está abierto.
pub fn send_note(app: &AppHandle, req: Value) {
    let app = app.clone();
    let _ = std::thread::Builder::new().name("anki-save".into()).spawn(move || {
        let line_id = req.get("lineId").and_then(Value::as_u64).unwrap_or(0);
        let word_str = req.get("word").and_then(Value::as_str).map(String::from);
        let quick = req.get("quick").and_then(Value::as_bool).unwrap_or(false);
        match enqueue_line_card(&app, &req, line_id) {
            Ok(outcome) => {
                let q = queue_summary(&app, None);
                crate::reader::server::send(json!({
                    "type": "ankiResult",
                    "lineId": line_id,
                    "word": outcome.word_base.clone().or(word_str),
                    "ok": true,
                    "queued": true,
                    "quick": quick,
                    "cardId": outcome.card_id,
                    "deck": outcome.deck,
                    "kind": outcome.kind.as_str(),
                    "hasAudio": outcome.has_audio,
                    "hasWordAudio": outcome.has_word_audio,
                    "wordAudioSource": outcome.word_audio_source,
                    "audioVerdict": outcome.audio_verdict,
                    "audioReason": outcome.audio_reason,
                    "audioScore": outcome.audio_score,
                    "audioDurationMs": outcome.audio_duration_ms,
                    "audioTranscript": outcome.audio_transcript,
                    "hasGraph": outcome.has_graph,
                    "queue": q,
                }));
                push_notebook(&app, false);
                let _ = app.emit("anki-queue-changed", json!({ "queue": q }));
                // Enriquecimiento en segundo plano (gráfico v2 si faltaba) + volcado oportunista si Anki está abierto.
                spawn_post_save_pipeline(app.clone(), outcome);
            }
            Err(e) => {
                crate::reader::server::send(json!({
                    "type": "ankiResult",
                    "lineId": line_id,
                    "word": word_str,
                    "ok": false,
                    "quick": quick,
                    "error": e,
                }));
            }
        }
    });
}

struct EnqueueOutcome {
    card_id: String,
    game_id: String,
    phrase_id: String,
    line_id: u64,
    kind: CardKind,
    deck: String,
    word_base: Option<String>,
    has_audio: bool,
    has_word_audio: bool,
    word_audio_source: String,
    audio_verdict: Option<String>,
    audio_reason: Option<String>,
    audio_score: f32,
    audio_duration_ms: u32,
    audio_transcript: String,
    has_graph: bool,
    need_bg_graph: bool,
}

/// Determina la lectura de una palabra desde su entrada de diccionario o, si falta, desde los furigana del token.
fn word_reading_for(line: &visor_core::jp::ReaderLine, word: &visor_core::jp::WordInfo) -> Option<String> {
    if let Some(rd) = word.defs.first().map(|d| d.reading.trim()).filter(|r| !r.is_empty()) {
        return Some(rd.to_string());
    }
    let tok = line.toks.get(word.tok as usize)?;
    let mut rd = String::new();
    let mut had_furi = false;
    for (surf, furi) in &tok.parts {
        if let Some(f) = furi.as_deref().filter(|s| !s.is_empty()) {
            rd.push_str(f);
            had_furi = true;
        } else {
            rd.push_str(surf);
        }
    }
    let trimmed = rd.trim();
    if had_furi && !trimmed.is_empty() {
        Some(trimmed.to_string())
    } else {
        None
    }
}

fn enqueue_line_card(app: &AppHandle, req: &Value, line_id: u64) -> Result<EnqueueOutcome, String> {
    let line = crate::reader::server::line(line_id).ok_or("Esa frase ya no está en el historial de la página.")?;
    let c = cfg(app);
    let tok = req.get("tok").and_then(Value::as_u64).map(|t| t as u32);
    let word = tok
        .and_then(|t| line.words.iter().find(|w| w.tok == t))
        .or_else(|| {
            let b = req.get("word").and_then(Value::as_str)?;
            line.words.iter().find(|w| w.base == b)
        })
        .cloned();
    let kind = if word.is_some() { CardKind::Word } else { CardKind::Sentence };
    let deck = deck_for_kind(&c, kind, req.get("deck").and_then(Value::as_str));
    let model = req
        .get("model")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .map(String::from)
        .unwrap_or_else(|| c.anki_model.clone());
    let word_hint = req
        .get("wordHint")
        .and_then(Value::as_bool)
        .unwrap_or(c.anki_word_hint);
    let want_graph = req
        .get("autoGraph")
        .and_then(Value::as_bool)
        .unwrap_or(c.anki_auto_graph);
    let user_note = req.get("note").and_then(Value::as_str).unwrap_or("").trim().to_string();

    // Guardar o recuperar la frase base en el glosario.
    let (mut phrase, _) = glossary::update_line(app, line_id, |_| ())
        .ok_or("No se pudo guardar la frase en el glosario.")?;

    // Congelar captura en disco (por defecto la de esta línea o la más reciente disponible).
    let shot_line = if req.get("shotLineId").is_some() {
        req.get("shotLineId").and_then(Value::as_u64)
    } else {
        Some(line_id)
    };
    let mut shot_saved: Option<String> = None;
    if let Some(sl) = shot_line {
        if let Some(f) = crate::shots::save(app, sl, &phrase.id) {
            shot_saved = Some(f);
        }
    }
    let shot_file = shot_saved
        .clone()
        .or_else(|| phrase.shot.clone().filter(|_| shot_line.is_some()));

    // Audio: "auto" (1 toque) extrae del búfer retroactivo; "clip"/"rec" usa clip ya extraído; "synth" TTS; "none".
    let audio_mode = req.get("audio").and_then(Value::as_str).unwrap_or("auto");
    let media = glossary::media_dir(app);
    let mut saved_clip: Option<String> = None;
    let mut audio_verdict: Option<String> = None;
    let mut audio_reason: Option<String> = None;
    let mut audio_score: f32 = 0.0;
    let mut audio_duration_ms: u32 = 0;
    let mut audio_transcript = String::new();

    let (audio_file, audio_kind) = match audio_mode {
        "auto" => {
            let ex = crate::audio::extract_for_line_blocking(app, line_id);
            audio_verdict = Some(ex.verdict);
            audio_reason = ex.reason;
            audio_score = ex.score;
            audio_duration_ms = ex.duration_ms;
            audio_transcript = ex.transcript;
            if ex.has_clip {
                match crate::audio::save_clip_for_phrase(app, line_id, &phrase.id)? {
                    Some(f) => {
                        saved_clip = Some(f.clone());
                        (Some(f), "clip".to_string())
                    }
                    None => (None, "none".to_string()),
                }
            } else if let Some(existing) = phrase.audio.clone().filter(|f| media.join(f).is_file()) {
                (Some(existing), "clip".to_string())
            } else {
                (None, "none".to_string())
            }
        }
        "clip" | "rec" => {
            let from_mem = crate::audio::save_clip_for_phrase(app, line_id, &phrase.id)?;
            if let Some(f) = from_mem {
                saved_clip = Some(f.clone());
                audio_verdict = Some("voiced".into());
                (Some(f), "clip".to_string())
            } else if let Some(existing) = phrase.audio.clone().filter(|f| media.join(f).is_file()) {
                audio_verdict = Some("voiced".into());
                (Some(existing), "clip".to_string())
            } else {
                (None, "none".to_string())
            }
        }
        "synth" => {
            let f = match phrase.synth.clone().filter(|f| media.join(f).is_file()) {
                Some(f) => f,
                None => {
                    let wav = crate::voice::synthesize(&phrase.text)?;
                    let _ = std::fs::create_dir_all(&media);
                    let name = format!("synth-{}.wav", phrase.id);
                    std::fs::write(media.join(&name), wav)
                        .map_err(|e| format!("No se pudo guardar la voz sintética: {e}"))?;
                    phrase.synth = Some(name.clone());
                    let _ = glossary::update_line(app, line_id, |p| p.synth = Some(name.clone()));
                    name
                }
            };
            (Some(f), "synth".to_string())
        }
        _ => (None, "none".to_string()),
    };

    // Actualizar media en el glosario de la frase.
    if shot_saved.is_some() || saved_clip.is_some() {
        if let Some((p, _)) = glossary::update_line(app, line_id, |p| {
            if let Some(s) = &shot_saved {
                p.shot = Some(s.clone());
            }
            if let Some(a) = &saved_clip {
                p.audio = Some(a.clone());
            }
        }) {
            phrase = p;
            glossary::push_state(&phrase, line_id);
        }
    }

    // Pronunciación propia de la palabra (base de datos japonesa / respaldo TTS, cacheada en local).
    // Se resuelve siempre en tarjetas de palabra, con independencia de si la frase estaba doblada o no.
    let (word_audio_file, word_audio_source) = if let Some(w) = word.as_ref() {
        let reading = word_reading_for(&line, w);
        match crate::word_audio::resolve(app, &w.base, reading.as_deref()) {
            Some(res) => (Some(res.filename), res.source),
            None => (None, String::new()),
        }
    } else {
        (None, String::new())
    };

    let now = glossary::now_ms();
    let word_base = word.as_ref().map(|w| w.base.clone());
    let cid = card_id(&phrase.game_id, &phrase.id, kind, word_base.as_deref());
    let has_valid_graph = phrase.graph.as_ref().is_some_and(|g| !g.needs_cache_refresh());
    let need_bg_graph = want_graph && !has_valid_graph && crate::ai::explain_blocking_available(app);
    let tags = card_tags(&phrase.game_name, kind, &phrase.tags);

    let card = QueuedCard {
        id: cid.clone(),
        game_id: phrase.game_id.clone(),
        game_name: phrase.game_name.clone(),
        phrase_id: phrase.id.clone(),
        kind,
        deck: deck.clone(),
        model,
        word_base: word_base.clone(),
        word_tok: word.as_ref().map(|w| w.tok),
        word,
        who: phrase.who.clone(),
        text: phrase.text.clone(),
        toks: phrase.toks.clone(),
        words: phrase.words.clone(),
        grammar: phrase.grammar.clone(),
        translation: phrase.translation.clone(),
        explanation: phrase.explanation.clone(),
        graph: phrase.graph.clone(),
        shot: shot_file,
        audio: audio_file.clone(),
        audio_kind,
        word_audio: word_audio_file.clone(),
        word_audio_source: word_audio_source.clone(),
        word_hint,
        note: if user_note.is_empty() { phrase.note.clone() } else { user_note },
        tags,
        status: CardStatus::Pending,
        anki_note_id: None,
        last_error: None,
        created_at: now,
        updated_at: now,
        synced_at: None,
        host_synced_ms: None,
        source_device: String::new(),
    };

    db(app)
        .with(|conn| cards::card_upsert(conn, &card))
        .map_err(|e| format!("No se pudo guardar la tarjeta en la cola: {e}"))?;

    Ok(EnqueueOutcome {
        card_id: cid,
        game_id: phrase.game_id,
        phrase_id: phrase.id,
        line_id,
        kind,
        deck,
        word_base,
        has_audio: audio_file.is_some(),
        has_word_audio: word_audio_file.is_some(),
        word_audio_source,
        audio_verdict,
        audio_reason,
        audio_score,
        audio_duration_ms,
        audio_transcript,
        has_graph: has_valid_graph,
        need_bg_graph,
    })
}

/// En segundo plano: genera el `TranslationGraph` v2 si faltaba y, si AnkiConnect ya está abierto,
/// vuelca la cola y programa un `sync` a AnkiWeb (sin abrir Anki si está cerrado).
fn spawn_post_save_pipeline(app: AppHandle, out: EnqueueOutcome) {
    let _ = std::thread::Builder::new().name("anki-post".into()).spawn(move || {
        if out.need_bg_graph {
            if let Some(phrase) = glossary::get(&app, &out.game_id, &out.phrase_id) {
                if let Some(Ok((graph, ex))) = crate::ai::fetch_graph_for_card_blocking(
                    &app,
                    &phrase.context,
                    phrase.who.as_deref(),
                    &phrase.text,
                    &phrase.toks,
                    &phrase.grammar,
                ) {
                    let tr = graph.translation.clone();
                    if let Some(updated) = glossary::modify(&app, &out.game_id, &out.phrase_id, |p| {
                        p.translation = Some(tr.clone());
                        p.explanation = Some(ex.clone());
                        p.graph = Some(graph.clone());
                    }) {
                        glossary::push_state(&updated, out.line_id);
                    }
                    let now = glossary::now_ms();
                    let _ = db(&app).with(|c| {
                        cards::cards_update_graph_for_phrase(
                            c,
                            &out.phrase_id,
                            Some(&tr),
                            Some(&ex),
                            Some(&graph),
                            now,
                        )
                    });
                }
            }
        }
        // En un PC cliente emparejado, subimos la tarjeta y su media al PC principal (donde vive Anki).
        if crate::client::is_paired(&app) {
            let _ = crate::client::sync_anki_cards_now(&app, false);
            broadcast_state(&app);
            return;
        }
        // Si AnkiConnect ya está abierto en este momento, volcamos al instante y agendamos `sync` con debounce.
        let c = cfg(&app);
        if is_connect_up(&c.anki_url) {
            let _ = flush_pending_inner(&app, false, false);
            schedule_debounced_ankiweb_sync(app.clone());
        }
        broadcast_state(&app);
    });
}

/// Programa una llamada a `sync` (AnkiWeb) tras 18 s sin nuevas tarjetas, para agrupar minado rápido.
fn schedule_debounced_ankiweb_sync(app: AppHandle) {
    let seq = DEBOUNCE_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    let _ = std::thread::Builder::new().name("anki-sync-deb".into()).spawn(move || {
        std::thread::sleep(Duration::from_secs(18));
        if DEBOUNCE_SEQ.load(Ordering::SeqCst) != seq {
            return;
        }
        let c = cfg(&app);
        if is_connect_up(&c.anki_url) {
            let _g = SYNC_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            let _ = call(&c.anki_url, "sync", json!({}));
        }
    });
}

/// Encola una frase ya guardada en el glosario (desde el panel de Glosario de la página).
pub fn send_stored(app: &AppHandle, phrase_id: String) {
    let app = app.clone();
    let _ = std::thread::Builder::new().name("anki-stored".into()).spawn(move || {
        let r = enqueue_stored_phrase(&app, &phrase_id);
        let (msg, bad) = match r {
            Ok((deck, synced_now)) => (
                if synced_now {
                    format!("Frase enviada a Anki ({deck})")
                } else {
                    format!("Frase guardada en cola ({deck}) · se sincronizará sola")
                },
                false,
            ),
            Err(e) => (e, true),
        };
        crate::reader::server::send(json!({ "type": "toast", "msg": msg, "bad": bad }));
        glossary::push_list(&app, &Default::default());
        broadcast_state(&app);
    });
}

fn enqueue_stored_phrase(app: &AppHandle, phrase_id: &str) -> Result<(String, bool), String> {
    let (game_id, _) = crate::novel::current_game().ok_or("No hay una partida en curso.")?;
    let mut p = glossary::get(app, &game_id, phrase_id).ok_or("No se encontró la frase.")?;
    let c = cfg(app);
    let deck = deck_for_kind(&c, CardKind::Sentence, None);
    let has_valid_graph = p.graph.as_ref().is_some_and(|g| !g.needs_cache_refresh());
    if !has_valid_graph && c.anki_auto_graph {
        if let Some(Ok((graph, ex))) = crate::ai::fetch_graph_for_card_blocking(
            app,
            &p.context,
            p.who.as_deref(),
            &p.text,
            &p.toks,
            &p.grammar,
        ) {
            p.translation = Some(graph.translation.clone());
            p.explanation = Some(ex);
            p.graph = Some(graph);
            let _ = glossary::modify(app, &game_id, phrase_id, |old| {
                old.translation = p.translation.clone();
                old.explanation = p.explanation.clone();
                old.graph = p.graph.clone();
            });
        }
    }
    let media = glossary::media_dir(app);
    let existing = |f: &Option<String>| f.clone().filter(|f| media.join(f).is_file());
    let (audio, audio_kind) = if let Some(a) = existing(&p.audio) {
        (Some(a), "clip".to_string())
    } else if let Some(s) = existing(&p.synth) {
        (Some(s), "synth".to_string())
    } else {
        (None, "none".to_string())
    };
    let now = glossary::now_ms();
    let card = QueuedCard {
        id: card_id(&p.game_id, &p.id, CardKind::Sentence, None),
        game_id: p.game_id.clone(),
        game_name: p.game_name.clone(),
        phrase_id: p.id.clone(),
        kind: CardKind::Sentence,
        deck: deck.clone(),
        model: c.anki_model.clone(),
        word_base: None,
        word_tok: None,
        word: None,
        who: p.who.clone(),
        text: p.text.clone(),
        toks: p.toks.clone(),
        words: p.words.clone(),
        grammar: p.grammar.clone(),
        translation: p.translation.clone(),
        explanation: p.explanation.clone(),
        graph: p.graph.clone(),
        shot: existing(&p.shot),
        audio,
        audio_kind,
        word_audio: None,
        word_audio_source: String::new(),
        word_hint: false,
        note: p.note.clone(),
        tags: card_tags(&p.game_name, CardKind::Sentence, &p.tags),
        status: CardStatus::Pending,
        anki_note_id: None,
        last_error: None,
        created_at: now,
        updated_at: now,
        synced_at: None,
        host_synced_ms: None,
        source_device: String::new(),
    };
    db(app)
        .with(|conn| cards::card_upsert(conn, &card))
        .map_err(|e| format!("No se pudo guardar en cola: {e}"))?;
    if crate::client::is_paired(app) {
        let synced_now = crate::client::sync_anki_cards_now(app, false).is_ok();
        return Ok((deck, synced_now));
    }
    let synced_now = if is_connect_up(&c.anki_url) {
        let _ = flush_pending_inner(app, false, false);
        schedule_debounced_ankiweb_sync(app.clone());
        true
    } else {
        false
    };
    Ok((deck, synced_now))
}

/* ------------------------------------------------------------------ */
/* Motor de sincronización silenciosa (AnkiConnect + AnkiWeb)         */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncReport {
    pub synced: usize,
    pub failed: usize,
    pub remaining: usize,
    pub ankiweb_synced: bool,
    pub message: String,
}

/// Vuelca todas las tarjetas `pending`/`error` hacia AnkiConnect.
/// - `allow_launch`: si Anki no está abierto, lo lanza minimizado en segundo plano, vuelca, lanza `sync` a AnkiWeb
///   y lo cierra ordenadamente (`guiExitAnki`) al terminar.
/// - `run_ankiweb_sync`: dispara la acción `sync` de AnkiConnect para subir los cambios a AnkiWeb (AnkiDroid).
fn flush_pending_inner(app: &AppHandle, allow_launch: bool, run_ankiweb_sync: bool) -> Result<SyncReport, String> {
    let _guard = SYNC_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let pending = db(app)
        .with(cards::cards_pending)
        .map_err(|e| format!("Error leyendo la cola de Anki: {e}"))?;
    if pending.is_empty() {
        return Ok(SyncReport {
            synced: 0,
            failed: 0,
            remaining: 0,
            ankiweb_synced: false,
            message: "No hay tarjetas pendientes de sincronizar.".into(),
        });
    }

    SYNCING.store(true, Ordering::SeqCst);
    struct ResetSync;
    impl Drop for ResetSync {
        fn drop(&mut self) {
            SYNCING.store(false, Ordering::SeqCst);
        }
    }
    let _reset = ResetSync;

    let c = cfg(app);
    let mut we_launched = false;
    if !is_connect_up(&c.anki_url) {
        if !allow_launch {
            return Err("Anki no está abierto; las tarjetas siguen guardadas en la cola local.".into());
        }
        if !anki_process_running() {
            let exe = anki_exe(&c)
                .ok_or("No se encontró anki.exe para sincronizar: indica su ruta en Ajustes › Lectura.")?;
            use std::os::windows::process::CommandExt;
            std::process::Command::new("cmd")
                .args(["/C", "start", "", "/MIN"])
                .arg(&exe)
                .creation_flags(0x0800_0000)
                .spawn()
                .map_err(|e| format!("No se pudo abrir Anki en segundo plano: {e}"))?;
            we_launched = true;
        }
        let t = std::time::Instant::now();
        while t.elapsed() < Duration::from_secs(45) && !is_connect_up(&c.anki_url) {
            std::thread::sleep(Duration::from_millis(900));
        }
        if !is_connect_up(&c.anki_url) {
            return Err("Anki tardó demasiado en arrancar AnkiConnect. Las tarjetas siguen seguras en cola.".into());
        }
    }

    let media = glossary::media_dir(app);
    let abs = |f: &str| media.join(f).to_string_lossy().into_owned();
    fn ext_of(f: &str) -> &str {
        std::path::Path::new(f).extension().and_then(|e| e.to_str()).unwrap_or("mp3")
    }

    let mut synced = 0usize;
    let mut failed = 0usize;

    for card in &pending {
        let line = card.to_reader_line();
        let shot = card
            .shot
            .as_deref()
            .filter(|f| media.join(f).is_file())
            .map(|f| (abs(f), format!("visor_{}.jpg", card.phrase_id)));
        let audio = card
            .audio
            .as_deref()
            .filter(|f| media.join(f).is_file())
            .map(|f| (abs(f), format!("visor_{}.{}", card.phrase_id, ext_of(f))));
        // Si es tarjeta de palabra y aún no tiene pronunciación (p. ej. cola anterior o cliente viejo),
        // la resolvemos en el host justo antes de subir a Anki.
        let mut word_audio_name = card
            .word_audio
            .as_deref()
            .filter(|f| media.join(f).is_file())
            .map(String::from);
        if card.kind == CardKind::Word && word_audio_name.is_none() {
            if let Some(term) = card
                .word
                .as_ref()
                .map(|w| w.base.as_str())
                .or(card.word_base.as_deref())
            {
                let reading = card.word.as_ref().and_then(|w| word_reading_for(&line, w));
                if let Some(res) = crate::word_audio::resolve(app, term, reading.as_deref()) {
                    let now_w = glossary::now_ms();
                    let _ = db(app).with(|conn| {
                        cards::card_update_word_audio(conn, &card.id, Some(&res.filename), &res.source, now_w)
                    });
                    word_audio_name = Some(res.filename);
                }
            }
        }
        let word_audio = word_audio_name.map(|f| (abs(&f), format!("visor_{f}")));
        let input = NoteInput {
            line: &line,
            word: card.word.as_ref(),
            translation: card.translation.as_deref(),
            game_name: &card.game_name,
            explanation: card.explanation.as_ref(),
            graph: card.graph.as_ref(),
            word_hint: card.word_hint,
            note: (!card.note.trim().is_empty()).then_some(card.note.as_str()),
            tags: Some(&card.tags),
            shot,
            audio,
            word_audio,
        };
        let model = if card.model.is_empty() {
            c.anki_model.as_str()
        } else {
            card.model.as_str()
        };
        let now = glossary::now_ms();
        match add_note_rpc(&c, &card.deck, model, &input) {
            Ok(note_id) => {
                synced += 1;
                let _ = db(app).with(|conn| cards::card_mark_synced(conn, &card.id, note_id, now));
                let _ = glossary::modify(app, &card.game_id, &card.phrase_id, |p| {
                    if p.anki_note_id.is_none() {
                        p.anki_note_id = Some(note_id);
                    }
                });
            }
            Err(e) => {
                // Si ya existía como duplicada en Anki, la consideramos sincronizada en vez de atascar la cola.
                if e.contains("duplicada") {
                    synced += 1;
                    let _ = db(app).with(|conn| cards::card_mark_synced(conn, &card.id, 0, now));
                } else {
                    failed += 1;
                    let _ = db(app).with(|conn| cards::card_mark_error(conn, &card.id, &e, now));
                }
            }
        }
    }

    let mut ankiweb_synced = false;
    if run_ankiweb_sync && synced > 0 {
        if call(&c.anki_url, "sync", json!({})).is_ok() {
            ankiweb_synced = true;
        }
    }

    // Si Visor abrió Anki solo para este volcado, lo cerramos ordenadamente para no dejar ventanas abiertas.
    if we_launched {
        std::thread::sleep(Duration::from_millis(1500));
        let _ = call(&c.anki_url, "guiExitAnki", json!({}));
    }

    let remaining = queue_summary(app, None).pending + queue_summary(app, None).error;
    let message = if failed == 0 && synced > 0 {
        if ankiweb_synced {
            format!("{synced} tarjeta(s) sincronizadas con Anki y AnkiWeb.")
        } else {
            format!("{synced} tarjeta(s) enviadas a Anki.")
        }
    } else if synced > 0 {
        format!("{synced} sincronizadas, {failed} con error (reintentables).")
    } else {
        format!("No se pudieron enviar {failed} tarjeta(s); siguen en la cola local.")
    };

    Ok(SyncReport { synced, failed, remaining, ankiweb_synced, message })
}

/* ------------------------------------------------------------------ */
/* Ciclo de vida de la novela (sin forzar Anki abierto al jugar)      */
/* ------------------------------------------------------------------ */

/// `anki.exe`: el de Ajustes o el de las rutas de instalación habituales.
fn anki_exe(c: &visor_core::Config) -> Option<std::path::PathBuf> {
    use std::path::PathBuf;
    if !c.anki_exe.is_empty() {
        return Some(PathBuf::from(&c.anki_exe)).filter(|p| p.is_file());
    }
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    [
        env("LOCALAPPDATA").map(|p| p.join("Programs").join("Anki").join("anki.exe")),
        env("ProgramFiles").map(|p| p.join("Anki").join("anki.exe")),
        env("ProgramFiles(x86)").map(|p| p.join("Anki").join("anki.exe")),
    ]
    .into_iter()
    .flatten()
    .find(|p| p.is_file())
}

fn anki_process_running() -> bool {
    !crate::procs::pids_by_name("anki.exe").is_empty()
}

/// Al lanzar una novela: publica el estado actual de Anki y de la cola local.
/// Solo arranca Anki al abrir si el usuario activó explícitamente `anki_autostart`; en caso contrario,
/// deja Anki cerrado durante la partida y las tarjetas se encolan en `visor.db` para sincronizar al cerrar.
pub fn ensure_running(app: &AppHandle) {
    let app = app.clone();
    let _ = std::thread::Builder::new().name("anki-start".into()).spawn(move || {
        if crate::client::is_paired(&app) {
            broadcast_state(&app);
            let _ = crate::client::sync_anki_cards_now(&app, false);
            broadcast_state(&app);
            return;
        }
        let c = cfg(&app);
        if c.anki_autostart && !is_connect_up(&c.anki_url) {
            if !anki_process_running() {
                match anki_exe(&c) {
                    Some(exe) => {
                        use std::os::windows::process::CommandExt;
                        let r = std::process::Command::new("cmd")
                            .args(["/C", "start", "", "/MIN"])
                            .arg(&exe)
                            .creation_flags(0x0800_0000)
                            .spawn();
                        if let Err(e) = r {
                            let _ = app.emit("th-log", format!("No se pudo abrir Anki: {e}"));
                        }
                    }
                    None => {
                        let _ = app.emit(
                            "th-log",
                            "No se encontró anki.exe: indica su ruta en Ajustes › Lectura.".to_string(),
                        );
                    }
                }
            }
            let t = std::time::Instant::now();
            while t.elapsed() < Duration::from_secs(45) && !is_connect_up(&c.anki_url) {
                std::thread::sleep(Duration::from_millis(1200));
            }
        }
        broadcast_state(&app);
        if is_connect_up(&c.anki_url) {
            let _ = flush_pending_inner(&app, false, false);
            match repair_audio(&app, &c) {
                Ok(rep) if rep.updated_notes > 0 => {
                    schedule_debounced_ankiweb_sync(app.clone());
                }
                Ok(_) => {}
                Err(e) => {
                    let _ = app.emit("th-log", format!("Anki: no se pudo reparar el audio: {e}"));
                }
            }
            broadcast_state(&app);
        }
    });
}

/// Al cerrar la novela visual: si hay tarjetas pendientes en cola y `anki_sync_on_exit` está activo,
/// vuelca todo silenciosamente a Anki, dispara `sync` hacia AnkiWeb (AnkiDroid) y cierra Anki si lo abrió Visor.
/// En un PC cliente emparejado, sube las tarjetas al PC principal para que sea el host quien las vuelque a AnkiWeb.
pub fn on_novel_exit(app: &AppHandle) {
    let c = cfg(app);
    if !c.anki_sync_on_exit {
        return;
    }
    if crate::client::is_paired(app) {
        let has_unsynced = db(app)
            .with(|conn| cards::cards_unsynced_to_host(conn, 1))
            .map(|v| !v.is_empty())
            .unwrap_or(false);
        if !has_unsynced {
            return;
        }
        let app = app.clone();
        let _ = std::thread::Builder::new().name("anki-client-exit-sync".into()).spawn(move || {
            std::thread::sleep(Duration::from_secs(2));
            match crate::client::sync_anki_cards_now(&app, true) {
                Ok((_, msg)) => {
                    let _ = app.emit("th-log", format!("Anki (host): {msg}"));
                }
                Err(e) => {
                    let _ = app.emit("th-log", format!("Anki (cola local conservada): {e}"));
                }
            }
            broadcast_state(&app);
        });
        return;
    }
    let q = queue_summary(app, None);
    if q.pending + q.error == 0 {
        return;
    }
    let app = app.clone();
    let _ = std::thread::Builder::new().name("anki-exit-sync".into()).spawn(move || {
        // Pequeña pausa por si alguna tarjeta recién guardada está terminando su gráfico v2 en segundo plano.
        std::thread::sleep(Duration::from_secs(2));
        match flush_pending_inner(&app, true, true) {
            Ok(rep) => {
                let _ = app.emit("th-log", format!("Anki: {}", rep.message));
            }
            Err(e) => {
                let _ = app.emit("th-log", format!("Anki (cola conservada): {e}"));
            }
        }
        broadcast_state(&app);
    });
}

/// Volcado solicitado por un PC cliente tras subir tarjetas nuevas al host.
pub fn flush_from_client(app: &AppHandle, allow_launch: bool) -> Result<SyncReport, String> {
    let c = cfg(app);
    let can_launch = allow_launch && c.anki_sync_on_exit;
    let rep = match flush_pending_inner(app, can_launch, true) {
        Ok(r) => r,
        Err(_) if !can_launch => SyncReport {
            synced: 0,
            failed: 0,
            remaining: queue_summary(app, None).pending + queue_summary(app, None).error,
            ankiweb_synced: false,
            message: "Tarjetas guardadas en la cola del PC principal (se subirán al abrir Anki).".into(),
        },
        Err(e) => return Err(e),
    };
    broadcast_state(app);
    Ok(rep)
}

#[derive(Debug, Clone, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepairReport {
    pub updated_notes: usize,
    pub added_word_audio: usize,
    pub linked_sentence_audio: usize,
    pub skipped: usize,
    pub ankiweb_synced: bool,
    pub message: String,
}

/// Actualiza la plantilla `Visor · Japonés` (añadiendo `AudioPalabra` y `AudioFraseArchivo` sin pisar el diseño)
/// y migra las tarjetas de palabra antiguas para que tengan su propia pronunciación y el botón de frase bajo demanda.
fn repair_existing_anki_notes<F>(
    url: &str,
    style: &str,
    media: &std::path::Path,
    mut on_word_audio: F,
) -> Result<RepairReport, String>
where
    F: FnMut(i64, &str, &str),
{
    if !strings(&call(url, "modelNames", json!({}))?).iter().any(|m| m == OWN_MODEL) {
        return Ok(RepairReport {
            message: "Todavía no existe el tipo de nota «Visor · Japonés» en Anki.".into(),
            ..Default::default()
        });
    }
    ensure_model(url, style)?;

    let mut report = RepairReport::default();

    // Revisar todas las notas existentes del tipo propio: añadir `AudioPalabra` y enlazar `AudioFraseArchivo`.
    let note_ids: Vec<i64> = call(url, "findNotes", json!({ "query": format!(r#"note:"{OWN_MODEL}""#) }))?
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_i64).collect())
        .unwrap_or_default();

    if !note_ids.is_empty() {
        let infos = call(url, "notesInfo", json!({ "notes": note_ids }))?;
        for info in infos.as_array().cloned().unwrap_or_default() {
            let Some(nid) = info["noteId"].as_i64() else { continue };
            if info["modelName"] != OWN_MODEL {
                continue;
            }
            let field = |k: &str| info["fields"][k]["value"].as_str().unwrap_or("").trim().to_string();
            let is_sentence = !field("EsFrase").is_empty();
            if is_sentence {
                continue;
            }

            let mut patch = serde_json::Map::new();
            let audio_val = field("Audio");
            let sent_file_val = field("AudioFraseArchivo");
            let word_audio_val = field("AudioPalabra");

            if sent_file_val.is_empty() {
                if let Some(fname) = anki_tpl::extract_sound_filename(&audio_val) {
                    patch.insert("AudioFraseArchivo".into(), json!(fname));
                    report.linked_sentence_audio += 1;
                }
            }

            if word_audio_val.is_empty() {
                let expr = field("Expresion");
                let lectura = field("Lectura");
                let reading = if !lectura.is_empty() {
                    Some(lectura)
                } else {
                    anki_tpl::extract_reading_from_furigana(&field("FraseFurigana"))
                };
                if let Some(res) = crate::word_audio::resolve_in_dir(media, &expr, reading.as_deref()) {
                    let anki_name = format!("visor_{}", res.filename);
                    let abs_path = media.join(&res.filename).to_string_lossy().into_owned();
                    if call(url, "storeMediaFile", json!({ "filename": anki_name, "path": abs_path })).is_ok() {
                        patch.insert("AudioPalabra".into(), json!(format!("[sound:{anki_name}]")));
                        report.added_word_audio += 1;
                        on_word_audio(nid, &res.filename, &res.source);
                    } else {
                        report.skipped += 1;
                    }
                } else {
                    report.skipped += 1;
                }
            }

            if !patch.is_empty() {
                call(url, "updateNoteFields", json!({ "note": { "id": nid, "fields": patch } }))?;
                report.updated_notes += 1;
            }
        }
    }

    report.message = if report.updated_notes > 0 {
        format!(
            "{} tarjeta(s) actualizadas ({} con pronunciación de palabra, {} con frase en pista).",
            report.updated_notes, report.added_word_audio, report.linked_sentence_audio
        )
    } else {
        "Plantilla y tarjetas de Anki ya estaban al día.".into()
    };
    Ok(report)
}

/// Actualiza la plantilla `Visor · Japonés`, migra las tarjetas de palabra antiguas y repara el audio de frases.
fn repair_audio(app: &AppHandle, c: &visor_core::Config) -> Result<RepairReport, String> {
    let url = &c.anki_url;
    let media = glossary::media_dir(app);
    let mut report = repair_existing_anki_notes(url, &c.anki_style, &media, |nid, filename, source| {
        let now = glossary::now_ms();
        let _ = db(app).with(|conn| {
            cards::card_update_word_audio_by_note_id(conn, nid, filename, source, now)
        });
    })?;

    // 2. Reparar notas antiguas de frase que tenían audio en el glosario pero campo `Audio` vacío en Anki.
    let phrases: Vec<Phrase> = glossary::list(app, None, &Default::default())
        .into_iter()
        .filter(|p| p.anki_note_id.is_some())
        .collect();
    if !phrases.is_empty() {
        let ids: Vec<i64> = phrases.iter().filter_map(|p| p.anki_note_id).collect();
        let infos = call(url, "notesInfo", json!({ "notes": ids }))?;
        for info in infos.as_array().cloned().unwrap_or_default() {
            let (Some(nid), Some(audio)) = (info["noteId"].as_i64(), info["fields"]["Audio"]["value"].as_str()) else {
                continue;
            };
            if !audio.trim().is_empty() || info["modelName"] != OWN_MODEL {
                continue;
            }
            let Some(p) = phrases.iter().find(|p| p.anki_note_id == Some(nid)) else { continue };
            let Some(file) = [&p.audio, &p.synth].into_iter().flatten().find(|f| media.join(f).is_file()) else {
                continue;
            };
            let ext = std::path::Path::new(file).extension().and_then(|e| e.to_str()).unwrap_or("mp3");
            let name = format!("visor_{}.{ext}", p.id);
            let path = media.join(file).to_string_lossy().into_owned();
            call(url, "storeMediaFile", json!({ "filename": name, "path": path }))?;
            call(
                url,
                "updateNoteFields",
                json!({
                    "note": {
                        "id": nid,
                        "fields": {
                            "Audio": format!("[sound:{name}]"),
                            "AudioFraseArchivo": name,
                        }
                    }
                }),
            )?;
            report.updated_notes += 1;
        }
    }

    report.message = if report.updated_notes > 0 {
        format!(
            "{} tarjeta(s) actualizadas ({} con pronunciación de palabra, {} con frase en pista).",
            report.updated_notes, report.added_word_audio, report.linked_sentence_audio
        )
    } else {
        "Plantilla y tarjetas de Anki ya estaban al día.".into()
    };
    Ok(report)
}

/* ------------------------------------------------------------------ */
/* Mensajes WS desde la página de lectura / overlay                   */
/* ------------------------------------------------------------------ */

pub fn trigger_sync_ws(app: &AppHandle) {
    let app = app.clone();
    let _ = std::thread::Builder::new().name("anki-ws-sync".into()).spawn(move || {
        if let Some(host) = crate::client::host_name(&app) {
            crate::reader::server::send(json!({ "type": "toast", "msg": format!("Subiendo cola a {host} y sincronizando con AnkiWeb…") }));
            match crate::client::sync_anki_cards_now(&app, true) {
                Ok((_, msg)) => {
                    crate::reader::server::send(json!({ "type": "toast", "msg": msg, "bad": false }));
                }
                Err(e) => {
                    crate::reader::server::send(json!({ "type": "toast", "msg": e, "bad": true }));
                }
            }
            broadcast_state(&app);
            return;
        }
        crate::reader::server::send(json!({ "type": "toast", "msg": "Sincronizando cola con Anki y AnkiWeb…" }));
        match flush_pending_inner(&app, true, true) {
            Ok(rep) => {
                crate::reader::server::send(json!({ "type": "toast", "msg": rep.message, "bad": rep.failed > 0 && rep.synced == 0 }));
            }
            Err(e) => {
                crate::reader::server::send(json!({ "type": "toast", "msg": e, "bad": true }));
            }
        }
        broadcast_state(&app);
    });
}

/* ------------------------------------------------------------------ */
/* Comandos Tauri (Ajustes y pantalla de Mazos/Cola)                  */
/* ------------------------------------------------------------------ */

/// «Probar conexión»: estado de Anki y resumen de la cola local.
#[tauri::command]
pub async fn anki_test(app: AppHandle) -> Value {
    let a = app.clone();
    let s = tauri::async_runtime::spawn_blocking(move || state(&a))
        .await
        .unwrap_or_else(|_| json!({ "ok": false, "error": "Error interno" }));
    crate::reader::server::set_extra("anki", s.clone());
    crate::reader::server::send(json!({ "type": "anki", "state": s }));
    s
}

/// «Crear mazos»: crea los mazos de Vocabulario y Frases configurados y asegura el tipo de nota propio v2.
#[tauri::command]
pub async fn anki_create_deck(app: AppHandle) -> Result<String, String> {
    let c = cfg(&app);
    let dw = deck_for_kind(&c, CardKind::Word, None);
    let ds = deck_for_kind(&c, CardKind::Sentence, None);
    let dw2 = dw.clone();
    let ds2 = ds.clone();
    tauri::async_runtime::spawn_blocking(move || {
        ensure_deck(&c.anki_url, &dw2)?;
        ensure_deck(&c.anki_url, &ds2)?;
        ensure_model(&c.anki_url, &c.anki_style)
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(format!("{dw} y {ds}"))
}

/// «Diseño de tarjeta»: aplica el diseño v2 (con Click Card y GraficoJSON) al tipo de nota propio.
#[tauri::command]
pub async fn anki_apply_style(app: AppHandle) -> Result<String, String> {
    let c = cfg(&app);
    let name = anki_tpl::style_name(&c.anki_style).to_string();
    tauri::async_runtime::spawn_blocking(move || apply_style(&c.anki_url, &c.anki_style))
        .await
        .map_err(|e| e.to_string())??;
    Ok(name)
}

/// Sincroniza inmediatamente la cola local con Anki y AnkiWeb (abre Anki minimizado si está cerrado).
#[tauri::command]
pub async fn anki_sync_now(app: AppHandle) -> Result<SyncReport, String> {
    let a = app.clone();
    let rep = tauri::async_runtime::spawn_blocking(move || {
        let mut r = flush_pending_inner(&a, true, true)?;
        let c = cfg(&a);
        if is_connect_up(&c.anki_url) {
            let _guard = SYNC_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            if let Ok(repaired) = repair_audio(&a, &c) {
                if repaired.updated_notes > 0 {
                    if call(&c.anki_url, "sync", json!({})).is_ok() {
                        r.ankiweb_synced = true;
                    }
                    if r.synced == 0 {
                        r.message = repaired.message;
                    } else {
                        r.message = format!("{} · {}", r.message, repaired.message);
                    }
                }
            }
        }
        Ok::<SyncReport, String>(r)
    })
    .await
    .map_err(|e| e.to_string())??;
    broadcast_state(&app);
    Ok(rep)
}

/// Actualiza la plantilla `Visor · Japonés` y rellena `AudioPalabra` + `AudioFraseArchivo` en las tarjetas antiguas de Anki.
#[tauri::command]
pub async fn anki_repair_word_audio(app: AppHandle) -> Result<RepairReport, String> {
    let a = app.clone();
    let rep = tauri::async_runtime::spawn_blocking(move || {
        let _guard = SYNC_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let c = cfg(&a);
        let mut r = repair_audio(&a, &c)?;
        if call(&c.anki_url, "sync", json!({})).is_ok() {
            r.ankiweb_synced = true;
        }
        Ok::<RepairReport, String>(r)
    })
    .await
    .map_err(|e| e.to_string())??;
    broadcast_state(&app);
    Ok(rep)
}

#[tauri::command]
pub fn anki_queue_list(
    app: AppHandle,
    game_id: Option<String>,
    status: Option<String>,
    kind: Option<String>,
) -> Vec<QueuedCard> {
    let st = status.as_deref().map(CardStatus::from_str);
    let kd = kind.as_deref().map(CardKind::from_str);
    db(&app)
        .with(|c| cards::cards_list(c, game_id.as_deref(), st, kd))
        .unwrap_or_default()
}

#[tauri::command]
pub fn anki_queue_summary(app: AppHandle, game_id: Option<String>) -> QueueSummary {
    queue_summary(&app, game_id.as_deref())
}

#[tauri::command]
pub fn anki_queue_delete(app: AppHandle, id: String) -> bool {
    let ok = db(&app).with(|c| cards::card_delete(c, &id)).unwrap_or(false);
    if ok {
        broadcast_state(&app);
    }
    ok
}

#[tauri::command]
pub fn anki_queue_requeue(app: AppHandle, id: String) -> bool {
    let ok = db(&app)
        .with(|c| cards::card_requeue(c, &id, glossary::now_ms()))
        .unwrap_or(false);
    if ok {
        broadcast_state(&app);
    }
    ok
}

/// Campos de un tipo de nota.
#[tauri::command]
pub async fn anki_fields(app: AppHandle, model: String) -> Result<Vec<String>, String> {
    let url = cfg(&app).anki_url;
    tauri::async_runtime::spawn_blocking(move || {
        call(&url, "modelFieldNames", json!({ "modelName": model })).map(|v| strings(&v))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Mapeo de campos adivinado a partir de los campos de un tipo de nota.
#[tauri::command]
pub async fn anki_guess_map(app: AppHandle, model: String) -> Result<AnkiMap, String> {
    Ok(guess_map(&anki_fields(app, model).await?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Migración real manual sobre el AnkiConnect local (`cargo test --lib anki::tests::migrate_live_anki_now -- --ignored --nocapture`).
    #[test]
    #[ignore]
    fn migrate_live_anki_now() {
        let appdata = std::env::var_os("APPDATA").expect("APPDATA");
        let media = std::path::PathBuf::from(appdata)
            .join("app.visorcapturas.desktop")
            .join("phrases")
            .join("media");
        let url = "http://127.0.0.1:8765";
        let rep = repair_existing_anki_notes(url, "escena", &media, |nid, file, src| {
            println!("  note {nid}: word_audio={file} (src={src})");
        })
        .expect("repair_existing_anki_notes");
        println!("REPAIR: {:?}", rep);
        let synced = call(url, "sync", json!({})).is_ok();
        println!("ANKIWEB SYNC: {synced}");
    }
}
