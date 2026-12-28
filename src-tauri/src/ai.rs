//! Traducción gráfica v2 bajo demanda con Gemini (tier gratuito con cascada automática y descubrimiento vivo de modelos,
//! Structured Outputs Schema v2 completo) y DeepSeek (API compatible con OpenAI con Schema v2 completo).
//! Las claves viven solo en la configuración de la app: las páginas de lectura nunca las reciben.
//! Cada gráfico generado se cachea en el glosario SQLite (`Phrase.graph`).
use crate::glossary;
use crate::state::AppState;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};
use visor_core::jp::phrases::{CtxLine, Explanation, TranslationGraph};
use visor_core::jp::{prompt, GrammarHit, Tok};

/// Peticiones en curso por `line_id` (evita llamadas duplicadas si se pulsa T repetidamente mientras carga).
static INFLIGHT: Mutex<Option<HashSet<u64>>> = Mutex::new(None);

/// Enfriamiento temporal por modelo Gemini (429 -> 10 min, 503/5xx -> 2 min, 404 -> 24 h).
fn cooldowns() -> &'static Mutex<HashMap<String, Instant>> {
    static C: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

struct Guard(u64);

impl Guard {
    fn new(line_id: u64) -> Option<Guard> {
        let mut g = INFLIGHT.lock().unwrap_or_else(|e| e.into_inner());
        g.get_or_insert_with(HashSet::new).insert(line_id).then_some(Guard(line_id))
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        if let Some(s) = INFLIGHT.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            s.remove(&self.0);
        }
    }
}

#[derive(Debug, Clone)]
struct AiSettings {
    provider: String,
    gemini_key: String,
    gemini_model: String,
    gemini_auto_fallback: bool,
    gemini_models: Vec<String>,
    deepseek_key: String,
    deepseek_model: String,
}

fn read_settings(app: &AppHandle) -> AiSettings {
    let st = app.state::<AppState>();
    let c = st.config.lock().unwrap();
    let provider = prompt::normalize_provider(&c.ai_provider).to_string();
    let gemini_model = if c.gemini_model.trim().is_empty() {
        prompt::DEFAULT_GEMINI_MODEL.to_string()
    } else {
        c.gemini_model.trim().to_string()
    };
    let deepseek_model = if c.deepseek_model.trim().is_empty() {
        prompt::DEFAULT_MODEL.to_string()
    } else {
        c.deepseek_model.trim().to_string()
    };
    AiSettings {
        provider,
        gemini_key: c.gemini_key.trim().to_string(),
        gemini_model,
        gemini_auto_fallback: c.gemini_auto_fallback,
        gemini_models: c.gemini_models.clone(),
        deepseek_key: c.deepseek_key.trim().to_string(),
        deepseek_model,
    }
}

/// Agente HTTP global reutilizable (mantiene pool TLS/HTTP keep-alive y timeouts amplios para razonamiento completo).
fn agent() -> &'static ureq::Agent {
    static A: OnceLock<ureq::Agent> = OnceLock::new();
    A.get_or_init(|| {
        ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(10))
            .timeout_read(Duration::from_secs(75))
            .build()
    })
}

fn send_error(line_id: u64, msg: &str) {
    crate::reader::server::send(json!({
        "type": "ai",
        "lineId": line_id,
        "kind": "graph",
        "done": true,
        "error": msg,
    }));
}

fn is_on_cooldown(model: &str) -> bool {
    let mut g = cooldowns().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(&until) = g.get(model) {
        if Instant::now() < until {
            return true;
        }
        g.remove(model);
    }
    false
}

fn set_cooldown(model: &str, dur: Duration) {
    let mut g = cooldowns().lock().unwrap_or_else(|e| e.into_inner());
    g.insert(model.to_string(), Instant::now() + dur);
}

fn clear_cooldowns() {
    if let Ok(mut g) = cooldowns().lock() {
        g.clear();
    }
}

/// Pide (o recupera de caché SQLite) el gráfico de traducción v2 de una línea.
pub fn translate_graph(app: &AppHandle, line_id: u64, force_refresh: bool) {
    let app = app.clone();
    let Some(guard) = Guard::new(line_id) else { return };
    let _ = std::thread::Builder::new().name("ai-graph".into()).spawn(move || {
        let _guard = guard;
        run_graph(&app, line_id, force_refresh);
    });
}

fn run_graph(app: &AppHandle, line_id: u64, force_refresh: bool) {
    let Some(line) = crate::reader::server::line(line_id) else {
        return send_error(line_id, "Esa frase ya no está en el historial de la página.");
    };

    // 1. Caché en SQLite (instantáneo y sin gastar cuota), salvo si es un gráfico antiguo sin desglose o con defectos.
    if !force_refresh {
        if let Some(p) = glossary::find_by_line(app, line_id) {
            if let Some(graph) = &p.graph {
                if !graph.needs_cache_refresh() {
                    crate::reader::server::send(json!({
                        "type": "ai",
                        "lineId": line_id,
                        "kind": "graph",
                        "graph": graph,
                        "text": graph.translation,
                        "model": graph.model,
                        "done": true,
                    }));
                    return glossary::push_state(&p, line_id);
                }
            }
        }
    }

    // 2. Contexto: hasta 5 frases anteriores para captar bien sujetos omitidos y tono.
    let ctx: Vec<CtxLine> = crate::reader::server::lines_before(line_id, 5)
        .into_iter()
        .map(|l| CtxLine { who: l.who, text: l.text })
        .collect();

    let cfg = read_settings(app);
    match fetch_graph_blocking(app, &cfg, &ctx, line.who.as_deref(), &line.text, &line.toks, &line.grammar) {
        Ok((mut graph, switched_from)) => {
            let model_used = graph.model.clone();
            let explanation = graph.to_explanation();
            let translation = graph.translation.clone();
            if graph.version == 0 {
                graph.version = 2;
            }
            if graph.rev.is_none() {
                graph.rev = Some(visor_core::jp::phrases::GRAPH_REV);
            }
            let saved = glossary::update_line(app, line_id, |p| {
                p.translation = Some(translation.clone());
                p.explanation = Some(explanation.clone());
                p.graph = Some(graph.clone());
            });
            if let Some((p, _)) = &saved {
                let db = app.state::<AppState>().db.clone();
                let now = glossary::now_ms();
                let _ = db.with(|c| {
                    visor_core::jp::cards::cards_update_graph_for_phrase(
                        c,
                        &p.id,
                        Some(&translation),
                        Some(&explanation),
                        Some(&graph),
                        now,
                    )
                });
            }
            crate::reader::server::send(json!({
                "type": "ai",
                "lineId": line_id,
                "kind": "graph",
                "graph": graph,
                "text": translation,
                "explanation": explanation,
                "model": model_used,
                "switchedFrom": switched_from,
                "done": true,
            }));
            if let Some((p, _)) = saved {
                glossary::push_state(&p, line_id);
            }
        }
        Err(e) => send_error(line_id, &e),
    }
}

enum GeminiAttemptErr {
    /// Error definitivo de credenciales (clave inválida): no tiene sentido probar otros modelos.
    Fatal(String),
    /// Modelo agotado / saturado / no encontrado / incompatible: pasar al siguiente con cooldown.
    Skip { msg: String, cooldown: Duration, is_404: bool },
}

fn call_gemini_once(key: &str, model: &str, body: &Value) -> Result<TranslationGraph, GeminiAttemptErr> {
    let url = prompt::gemini_generate_url(model);
    let resp = agent()
        .post(&url)
        .set("x-goog-api-key", key)
        .set("Content-Type", "application/json")
        .send_json(body.clone());
    match resp {
        Ok(r) => {
            let v: Value = r.into_json().map_err(|e| GeminiAttemptErr::Skip {
                msg: format!("Respuesta ilegible de Gemini ({model}): {e}"),
                cooldown: Duration::from_secs(30),
                is_404: false,
            })?;
            let content = prompt::gemini_message_content(&v).ok_or_else(|| GeminiAttemptErr::Skip {
                msg: format!("Gemini ({model}) devolvió una respuesta vacía."),
                cooldown: Duration::from_secs(60),
                is_404: false,
            })?;
            let mut graph = prompt::parse_translation_graph(&content).map_err(|e| GeminiAttemptErr::Skip {
                msg: format!("JSON incompleto de {model}: {e}"),
                cooldown: Duration::from_secs(30),
                is_404: false,
            })?;
            graph.model = Some(model.to_string());
            Ok(graph)
        }
        Err(ureq::Error::Status(code, resp)) => {
            let retry_after = resp
                .header("Retry-After")
                .and_then(|h| h.trim().parse::<u64>().ok())
                .map(|s| Duration::from_secs(s.clamp(30, 1800)));
            let raw_body = resp.into_string().unwrap_or_default();
            let detail = serde_json::from_str::<Value>(&raw_body)
                .ok()
                .and_then(|v| v.pointer("/error/message").and_then(Value::as_str).map(String::from));
            let lower_body = raw_body.to_ascii_lowercase();
            let key_invalid = code == 401
                || lower_body.contains("api_key_invalid")
                || lower_body.contains("api key not valid")
                || lower_body.contains("invalid api key");
            if key_invalid {
                return Err(GeminiAttemptErr::Fatal(prompt::gemini_http_error_text(401, model)));
            }
            let base_msg = prompt::gemini_http_error_text(code, model);
            let msg = match detail {
                Some(d) if !matches!(code, 429 | 404) => format!("{base_msg} ({d})"),
                _ => base_msg,
            };
            match code {
                429 => Err(GeminiAttemptErr::Skip {
                    msg,
                    cooldown: retry_after.unwrap_or(Duration::from_secs(600)),
                    is_404: false,
                }),
                404 => Err(GeminiAttemptErr::Skip {
                    msg,
                    cooldown: Duration::from_secs(24 * 3600),
                    is_404: true,
                }),
                400 | 403 => Err(GeminiAttemptErr::Skip {
                    msg,
                    cooldown: Duration::from_secs(3600),
                    is_404: false,
                }),
                500..=599 => Err(GeminiAttemptErr::Skip {
                    msg,
                    cooldown: Duration::from_secs(120),
                    is_404: false,
                }),
                _ => Err(GeminiAttemptErr::Skip {
                    msg,
                    cooldown: Duration::from_secs(120),
                    is_404: false,
                }),
            }
        }
        Err(ureq::Error::Transport(t)) => Err(GeminiAttemptErr::Skip {
            msg: format!("Tiempo agotado o fallo de red en Gemini ({model}): {t}"),
            cooldown: Duration::from_secs(60),
            is_404: false,
        }),
    }
}

/// Consulta `GET /v1beta/models` en Google AI Studio y actualiza `config.gemini_models` en disco.
pub fn fetch_and_store_gemini_models(app: &AppHandle, key_override: Option<&str>) -> Result<Vec<String>, String> {
    let key = match key_override {
        Some(k) if !k.trim().is_empty() => k.trim().to_string(),
        _ => read_settings(app).gemini_key,
    };
    if key.is_empty() {
        return Err("Falta la clave de Gemini: ponla en Ajustes › Lectura.".into());
    }
    let resp = agent()
        .get(&prompt::gemini_models_url())
        .set("x-goog-api-key", &key)
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(code, _) => prompt::gemini_http_error_text(code, "lista de modelos"),
            ureq::Error::Transport(t) => format!("Sin conexión con Gemini: {t}"),
        })?;
    let v: Value = resp.into_json().map_err(|e| format!("Lista de modelos ilegible: {e}"))?;
    let models = prompt::parse_gemini_models_list(&v);
    if models.is_empty() {
        return Err("Gemini no devolvió ningún modelo compatible con texto.".into());
    }
    clear_cooldowns();
    let st = app.state::<AppState>();
    let mut cfg = st.config.lock().unwrap();
    if let Some(k) = key_override.map(str::trim).filter(|k| !k.is_empty()) {
        cfg.gemini_key = k.to_string();
    }
    cfg.gemini_models = models.clone();
    // Si el modelo elegido no está en la lista viva (por ej. retirado), selecciona el primero disponible.
    if !models.iter().any(|m| m.eq_ignore_ascii_case(&cfg.gemini_model)) {
        cfg.gemini_model = models[0].clone();
    }
    let _ = cfg.save(&st.local_config_file());
    Ok(models)
}

#[tauri::command]
pub fn ai_list_gemini_models(app: AppHandle, key: Option<String>) -> Result<Vec<String>, String> {
    fetch_and_store_gemini_models(&app, key.as_deref())
}

fn call_gemini_cascade(
    app: &AppHandle,
    cfg: &AiSettings,
    ctx: &[CtxLine],
    who: Option<&str>,
    text: &str,
    toks: &[Tok],
    grammar: &[GrammarHit],
) -> Result<(TranslationGraph, Option<String>), String> {
    if cfg.gemini_key.is_empty() {
        return Err("Falta la clave de Gemini: ponla en Ajustes › Lectura.".into());
    }
    let mut live_models = cfg.gemini_models.clone();
    // Si nunca hemos consultado los modelos vivos de esta clave y el fallback está activo, los descubrimos una vez.
    if live_models.is_empty() && cfg.gemini_auto_fallback {
        if let Ok(found) = fetch_and_store_gemini_models(app, Some(&cfg.gemini_key)) {
            live_models = found;
        }
    }
    let cascade = prompt::build_gemini_cascade(&cfg.gemini_model, &live_models, cfg.gemini_auto_fallback);
    let body = prompt::gemini_graph_body_with_hints(ctx, who, text, toks, grammar);

    let mut tried_any = false;
    let mut last_err = String::new();
    let mut saw_404 = false;
    let primary = cascade.first().cloned().unwrap_or_default();

    // Primer pase: saltar modelos en cooldown; segundo pase (si todos están en cooldown): probar el principal.
    let active_list: Vec<String> = cascade.iter().filter(|m| !is_on_cooldown(m)).cloned().collect();
    let candidates = if active_list.is_empty() { cascade.clone() } else { active_list };

    for model in &candidates {
        tried_any = true;
        match call_gemini_once(&cfg.gemini_key, model, &body) {
            Ok(graph) => {
                let switched = if !model.eq_ignore_ascii_case(&primary) { Some(primary) } else { None };
                return Ok((graph, switched));
            }
            Err(GeminiAttemptErr::Fatal(e)) => return Err(e),
            Err(GeminiAttemptErr::Skip { msg, cooldown, is_404 }) => {
                set_cooldown(model, cooldown);
                last_err = msg;
                if is_404 {
                    saw_404 = true;
                }
            }
        }
    }

    // Si todos fallaron por 404 y no habíamos refrescado la lista en esta llamada, refrescamos una vez y reintentamos.
    if saw_404 && cfg.gemini_auto_fallback {
        if let Ok(fresh) = fetch_and_store_gemini_models(app, Some(&cfg.gemini_key)) {
            for model in fresh.iter().take(3) {
                if candidates.iter().any(|c| c.eq_ignore_ascii_case(model)) {
                    continue;
                }
                if let Ok(graph) = call_gemini_once(&cfg.gemini_key, model, &body) {
                    return Ok((graph, Some(primary)));
                }
            }
        }
    }

    if !tried_any {
        return Err("No hay modelos de Gemini configurados.".into());
    }
    Err(if last_err.is_empty() {
        "Todos los modelos gratuitos de Gemini están sin cuota ahora mismo. Espera unos minutos.".into()
    } else {
        last_err
    })
}

fn call_deepseek_graph(
    cfg: &AiSettings,
    ctx: &[CtxLine],
    who: Option<&str>,
    text: &str,
    toks: &[Tok],
    grammar: &[GrammarHit],
) -> Result<TranslationGraph, String> {
    if cfg.deepseek_key.is_empty() {
        return Err("Falta la clave de DeepSeek: ponla en Ajustes › Lectura.".into());
    }
    let body = prompt::deepseek_graph_body_with_hints(&cfg.deepseek_model, ctx, who, text, toks, grammar);
    let resp = agent()
        .post(prompt::API_URL)
        .set("Authorization", &format!("Bearer {}", cfg.deepseek_key))
        .set("Content-Type", "application/json")
        .send_json(body)
        .map_err(|e| match e {
            ureq::Error::Status(code, r) => {
                let detail = r
                    .into_string()
                    .ok()
                    .and_then(|b| serde_json::from_str::<Value>(&b).ok())
                    .and_then(|v| v.pointer("/error/message").and_then(Value::as_str).map(String::from));
                match detail {
                    Some(d) if !matches!(code, 401 | 402 | 429) => format!("{} ({d})", prompt::http_error_text(code)),
                    _ => prompt::http_error_text(code),
                }
            }
            ureq::Error::Transport(t) => format!("Sin conexión con DeepSeek: {t}"),
        })?;
    let v: Value = resp.into_json().map_err(|e| format!("Respuesta ilegible de DeepSeek: {e}"))?;
    let content = prompt::message_content(&v).ok_or("DeepSeek no devolvió contenido.")?;
    let mut graph = prompt::parse_translation_graph(&content)?;
    graph.model = Some(cfg.deepseek_model.clone());
    Ok(graph)
}

fn fetch_graph_blocking(
    app: &AppHandle,
    cfg: &AiSettings,
    ctx: &[CtxLine],
    who: Option<&str>,
    text: &str,
    toks: &[Tok],
    grammar: &[GrammarHit],
) -> Result<(TranslationGraph, Option<String>), String> {
    if cfg.provider == prompt::PROVIDER_DEEPSEEK {
        call_deepseek_graph(cfg, ctx, who, text, toks, grammar).map(|g| (g, None))
    } else {
        call_gemini_cascade(app, cfg, ctx, who, text, toks, grammar)
    }
}

/// Hay clave del proveedor de IA activo (para Anki y botones de traducción).
pub fn explain_blocking_available(app: &AppHandle) -> bool {
    let cfg = read_settings(app);
    if cfg.provider == prompt::PROVIDER_DEEPSEEK {
        !cfg.deepseek_key.is_empty()
    } else {
        !cfg.gemini_key.is_empty()
    }
}

/// Genera el `TranslationGraph` v2 completo de forma bloqueante (usando Gemini con cascada o DeepSeek).
/// Devuelve `(TranslationGraph, Explanation)` sin descartar ningún dato del gráfico.
pub fn fetch_graph_for_card_blocking(
    app: &AppHandle,
    ctx: &[CtxLine],
    who: Option<&str>,
    text: &str,
    toks: &[Tok],
    grammar: &[GrammarHit],
) -> Option<Result<(TranslationGraph, Explanation), String>> {
    if !explain_blocking_available(app) {
        return None;
    }
    let cfg = read_settings(app);
    Some(fetch_graph_blocking(app, &cfg, ctx, who, text, toks, grammar).map(|(mut g, _)| {
        if g.version == 0 {
            g.version = 2;
        }
        if g.rev.is_none() {
            g.rev = Some(visor_core::jp::phrases::GRAPH_REV);
        }
        let ex = g.to_explanation();
        (g, ex)
    }))
}

/// Explicación bloqueante heredada (deriva `Explanation` del gráfico v2 usando el proveedor activo).
#[allow(dead_code)]
pub fn explain_blocking(
    app: &AppHandle,
    ctx: &[CtxLine],
    who: Option<&str>,
    text: &str,
    _known: Option<&str>,
) -> Option<Result<Explanation, String>> {
    fetch_graph_for_card_blocking(app, ctx, who, text, &[], &[]).map(|r| r.map(|(_, ex)| ex))
}
