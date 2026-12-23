//! Prompts, esquema JSON v2 y utilidades puras de IA (Gemini con cascada automática + DeepSeek).
//! Solo lógica pura (sin red ni Tauri) para probarlo todo en `visor-core`. Las llamadas HTTP viven en `src/ai.rs`.
use super::phrases::{
    ChainPiece, CtxLine, Explanation, GraphBand, GraphChunk, GraphDecomp, GraphGroup, GraphPiece, TranslationGraph,
};
use serde_json::{json, Value};
use std::collections::HashSet;

pub const PROVIDER_GEMINI: &str = "gemini";
pub const PROVIDER_DEEPSEEK: &str = "deepseek";

pub const API_URL: &str = "https://api.deepseek.com/chat/completions";
pub const DEFAULT_MODEL: &str = "deepseek-chat";

pub const GEMINI_API_BASE: &str = "https://generativelanguage.googleapis.com/v1beta/models";
pub const DEFAULT_GEMINI_MODEL: &str = "gemini-3.8-flash";

/// Cascada por defecto de modelos gratuitos / rápidos de Gemini (actualizable en vivo con `GET /v1beta/models`).
pub const DEFAULT_GEMINI_CASCADE: &[&str] = &[
    "gemini-3.8-flash",
    "gemini-4-hydrogen",
    "gemini-3.6-flash",
    "gemini-3.5-flash",
    "gemini-3.5-flash-lite",
    "gemini-3.1-flash-lite",
    "gemini-2.5-flash",
    "gemini-2.5-flash-lite",
];

pub fn normalize_provider(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        PROVIDER_DEEPSEEK => PROVIDER_DEEPSEEK,
        _ => PROVIDER_GEMINI,
    }
}

fn ctx_text(ctx: &[CtxLine]) -> String {
    ctx.iter()
        .map(|c| match &c.who {
            Some(w) => format!("[{w}] {}", c.text),
            None => format!("[narración] {}", c.text),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn line_text(who: Option<&str>, text: &str) -> String {
    match who {
        Some(w) => format!("[{w}] {text}"),
        None => format!("[narración] {text}"),
    }
}

/// Esquema JSON v2 compatible con `responseSchema` de Gemini (`v1beta`).
/// Nota: en `responseSchema` de Gemini `enum` solo acepta strings, por eso `version` es `INTEGER` sin `enum`.
pub fn graph_json_schema() -> Value {
    let color_enum = json!(["base", "voice", "voice2", "desire", "neg", "past", "tone", "focus"]);
    let particle_color_enum = json!(["voice", "past", "desire", "tone", "focus"]);
    let arc_color_enum = json!(["base", "voice", "desire", "neg", "past", "tone", "focus"]);

    let piece_schema = json!({
        "type": "OBJECT",
        "required": ["jp", "color", "mini", "kind", "hint", "es", "why"],
        "properties": {
            "jp": { "type": "STRING", "description": "Segmento exacto de la palabra (la suma de todos debe igualar chunk.jp)." },
            "color": { "type": "STRING", "enum": color_enum },
            "mini": { "type": "STRING", "description": "Etiqueta ultra corta (1-2 palabras) pegada bajo el verbo en Pantalla 1." },
            "kind": { "type": "STRING", "description": "Nombre humano de la transformación sin jerga (ej. 'Poder hacer', 'No · pasado')." },
            "hint": { "type": "STRING", "description": "Pista corta junto a la flecha ↓ (ej. '言う → 言え', '= てしまって')." },
            "es": { "type": "STRING", "description": "Sentido acumulado en español; rodea con **...** EXACTAMENTE las palabras recién añadidas en este paso." },
            "why": { "type": "STRING", "description": "Explicación práctica de 1 línea sin filología; términos japoneses en **negrita**." }
        }
    });

    let decomp_schema = json!({
        "type": "OBJECT",
        "nullable": true,
        "description": "Desglose Diseño A. Priorizar máximo 3 en toda la caja (solo verbos/construcciones realmente difíciles).",
        "required": ["base_jp", "base_es", "pieces"],
        "properties": {
            "base_jp": { "type": "STRING" },
            "base_es": { "type": "STRING" },
            "pieces": { "type": "ARRAY", "items": piece_schema }
        }
    });

    let chunk_schema = json!({
        "type": "OBJECT",
        "required": [
            "id", "jp", "omitted", "omitted_es",
            "particle", "particle_color", "color",
            "gloss", "explain", "group",
            "target", "rel", "arc_color", "core", "decomp"
        ],
        "properties": {
            "id": { "type": "INTEGER" },
            "jp": { "type": "STRING", "description": "Texto japonés sin la partícula (si va en 'particle'). Si omitted=true, palabra japonesa implícita (ej. '私は')." },
            "omitted": { "type": "BOOLEAN" },
            "omitted_es": { "type": "STRING", "nullable": true, "description": "Solo si omitted=true: etiqueta en español entre paréntesis, ej. '(Yo)', '(A mí)', '(Eso)'." },
            "particle": { "type": "STRING", "nullable": true },
            "particle_color": { "type": "STRING", "nullable": true, "enum": particle_color_enum },
            "color": { "type": "STRING", "enum": color_enum },
            "gloss": { "type": "STRING", "nullable": true, "description": "Significado breve en español bajo el bloque (null si tiene 'decomp' o si omitted=true)." },
            "explain": { "type": "STRING", "nullable": true, "description": "Micro-pista opcional muy corta (ej. 'で = dónde', 'に = a quién', 'たら = al pasar')." },
            "group": { "type": "INTEGER", "nullable": true, "description": "ID de band.groups[] si pertenece a una caja envolvente." },
            "target": { "type": "INTEGER", "nullable": true, "description": "ID del chunk de esta misma banda al que apunta el arco (null en el núcleo final)." },
            "rel": { "type": "STRING", "nullable": true, "description": "Pregunta o relación humana sobre el arco (ej. '¿cuándo?', '¿a quién?', 'pero…')." },
            "arc_color": { "type": "STRING", "nullable": true, "enum": arc_color_enum },
            "core": { "type": "BOOLEAN" },
            "decomp": decomp_schema
        }
    });

    let group_schema = json!({
        "type": "OBJECT",
        "required": ["id", "kind", "label"],
        "properties": {
            "id": { "type": "INTEGER" },
            "kind": { "type": "STRING", "enum": ["desc", "contrast", "quote"] },
            "label": { "type": "STRING", "description": "Etiqueta humana breve (ej. 'Describe a 先輩')." }
        }
    });

    let band_schema = json!({
        "type": "OBJECT",
        "required": ["id", "kind", "role", "raw", "es", "groups", "chunks", "notes"],
        "properties": {
            "id": { "type": "STRING", "description": "'1','2','3' para frases separadas o 'A','B' para cláusulas de una misma oración." },
            "kind": { "type": "STRING", "enum": ["main", "contrast", "result", "thought", "question", "intense"] },
            "role": { "type": "STRING", "description": "Etiqueta breve de función (ej. 'Idea central', '↳ Aclaración', '↳ Consecuencia', '↳ Remate')." },
            "raw": { "type": "STRING", "description": "Texto japonés exacto correspondiente a esta banda." },
            "es": { "type": "STRING", "description": "Traducción natural en español de esta banda." },
            "groups": { "type": "ARRAY", "description": "Cajas envolventes para cláusulas relativas, bloques de contraste o citas.", "items": group_schema },
            "chunks": { "type": "ARRAY", "description": "Piezas de la banda en orden japonés de izquierda a derecha (incluyendo omitidos clave).", "items": chunk_schema },
            "notes": { "type": "ARRAY", "description": "0-2 apuntes rápidos para bandas sencillas sin 'decomp' (términos japoneses en **negrita**).", "items": { "type": "STRING" } }
        }
    });

    json!({
        "type": "OBJECT",
        "required": ["version", "translation", "scene", "bands"],
        "properties": {
            "version": { "type": "INTEGER", "description": "Siempre 2." },
            "translation": { "type": "STRING", "description": "Traducción natural completa al español de España." },
            "scene": { "type": "STRING", "description": "1-2 frases aclarando quién habla, a quién, referencias del contexto y tono emocional." },
            "bands": { "type": "ARRAY", "description": "1 banda si es una frase corta/normal; 2-3 bandas si hay varias oraciones o una oración compuesta larga.", "items": band_schema }
        }
    })
}

/// Instrucciones del sistema con la guía definitiva de colores (8 colores, partículas, verbos, arcos y bandas).
pub fn graph_system_prompt() -> &'static str {
    concat!(
        "Eres traductor y profesor visual de novelas visuales japonesas para hispanohablantes (español de España). ",
        "Devuelve ÚNICAMENTE un objeto JSON válido que siga el Schema v2 (version: 2) sin texto fuera del JSON.\n\n",
        "REGLAS ESTRICTAS DE COLORES (usa SIEMPRE estas 8 claves exactas):\n",
        "- base: palabra base/raíz neutra sin modificar (sustantivos, adverbios neutros, raíz verbal inicial).\n",
        "- voice: tema/sujeto (は, が, って, も, なんて), elementos omitidos, poder hacer (言え), obligar (させ), pasiva/te afecta (られ), volverse (なる/なっ), favores (てくれる/てあげる/てもらう).\n",
        "- voice2: SOLO para la 2.ª pieza voice encadenada inmediatamente tras otra voice (ej. させ [voice] + られ [voice2]).\n",
        "- desire: lugar/modo/tiempo/posesión/comparación (で, に estático/temporal, から/まで, の, より), cláusulas descriptivas, deseo/intención (たい/たく, ようとする), estado en curso (ている/てる), apariencia/sensación (そう/みたい/らしい/気がする/つもり/はず), adjetivos descriptivos.\n",
        "- neg: EXCLUSIVAMENTE negación y prohibición (ない, なかった [No · pasado], じゃない, ん/ぬ, ず, ちゃダメ, てはいけない). Si hay negación+pasado (なかった), SIEMPRE neg.\n",
        "- past: objetivo/destinatario (を, に persona/objetivo/resultado, へ, と compañía/cita) y pasado afirmativo / recorrido temporal (た, だった, てきた, ていく, ておく/とく).\n",
        "- tone: causa, contraste, condición, obligación, explicación y lamento/involuntario (けど, のに, から/ので, せいで, おかげで, たら/ば/なら, ても, ながら, んだ/のだ, てしまった/ちゃった/ちゃって SIEMPRE tone, なきゃ).\n",
        "- focus: límite, énfasis y cierres de diálogo (だけ, しか, ばかり, さえ/すら, こそ, よ, ね, よね, ぞ, ぜ, わ, さ, なぁ, かな, かも).\n\n",
        "REGLAS DE ESTRUCTURA:\n",
        "1. Bandas: 1 banda si es una frase corta o normal; 2-3 bandas si hay varias oraciones o una oración compuesta larga. ",
        "kind: main (principal/narración), contrast (aclaración/contraste/causa/condición), result (consecuencia), thought (remate/pensamiento/monólogo), question (pregunta/duda), intense (exclamación/enfado/orden).\n",
        "2. Omitidos (elipsis): añade un chunk con omitted=true, color='voice', arc_color='voice', gloss=null, omitted_es='(Yo)'/'(A mí)'/'(Eso)' cuando falte un sujeto u objeto clave para entender la frase.\n",
        "3. Grupos (groups): agrupa cláusulas relativas ('desc'), bloques de contraste/causa ('contrast') o citas literales ('quote'). Los chunks de un mismo grupo deben ir contiguos.\n",
        "4. Arcos kakari-uke: cada chunk (salvo el core final, que lleva target=null, rel=null, arc_color=null) apunta mediante target al id de otro chunk de SU MISMA banda. ",
        "arc_color hereda el color de la partícula o pieza desde la que nace (o 'neg' si modifica a una negación, 'base' si es enlace neutro). rel debe ser una pregunta/pista humana corta ('¿cuándo?', '¿a quién?', 'pero…').\n",
        "5. Desglose Diseño A (decomp): ponlo SOLO en verbos o construcciones realmente difíciles (máximo 3 en toda la caja). ",
        "La concatenación EXACTA de todos los pieces[].jp debe ser idéntica a chunk.jp. ",
        "En cada piece.es escribe el sentido acumulado en español rodeando con **...** EXACTAMENTE las palabras recién añadidas en ese paso. ",
        "Sin jerga filológica: explicaciones humanas de 1 línea en piece.why con japonés en **negrita**.\n",
        "6. En bandas sencillas sin decomp, puedes añadir 0-2 apuntes breves en notes[] con términos japoneses en **negrita**."
    )
}

fn graph_user_message(ctx: &[CtxLine], who: Option<&str>, text: &str) -> String {
    let mut user = String::new();
    if !ctx.is_empty() {
        user.push_str("Contexto (frases anteriores de la novela):\n");
        user.push_str(&ctx_text(ctx));
        user.push_str("\n\n");
    }
    user.push_str("Caja de diálogo actual a analizar y traducir:\n");
    user.push_str(&line_text(who, text));
    user
}

/// URL completa de `generateContent` de Gemini (con la clave por cabecera `x-goog-api-key`).
pub fn gemini_generate_url(model: &str) -> String {
    let clean = model.trim().trim_start_matches("models/");
    format!("{GEMINI_API_BASE}/{clean}:generateContent")
}

/// URL para listar los modelos disponibles de Gemini.
pub fn gemini_models_url() -> String {
    format!("{GEMINI_API_BASE}?pageSize=100")
}

/// Cuerpo de petición para Gemini (`generateContent` con Structured Outputs JSON Schema v2).
pub fn gemini_graph_body(ctx: &[CtxLine], who: Option<&str>, text: &str) -> Value {
    json!({
        "systemInstruction": {
            "parts": [{ "text": graph_system_prompt() }]
        },
        "contents": [{
            "role": "user",
            "parts": [{ "text": graph_user_message(ctx, who, text) }]
        }],
        "generationConfig": {
            "temperature": 0.3,
            "maxOutputTokens": 8192,
            "responseMimeType": "application/json",
            "responseSchema": graph_json_schema()
        }
    })
}

/// Cuerpo de petición para DeepSeek (API compatible con OpenAI, devolviendo el mismo Schema v2 en JSON).
pub fn deepseek_graph_body(model: &str, ctx: &[CtxLine], who: Option<&str>, text: &str) -> Value {
    let schema_str = serde_json::to_string(&graph_json_schema()).unwrap_or_default();
    let sys = format!("{}\n\nESQUEMA JSON OBLIGATORIO:\n{schema_str}", graph_system_prompt());
    json!({
        "model": model,
        "stream": false,
        "temperature": 0.3,
        "max_tokens": 4096,
        "response_format": { "type": "json_object" },
        "messages": [
            { "role": "system", "content": sys },
            { "role": "user", "content": graph_user_message(ctx, who, text) }
        ]
    })
}

/// Extrae el texto generado de una respuesta `generateContent` de Gemini (ignorando partes internas `thought: true`).
pub fn gemini_message_content(resp: &Value) -> Option<String> {
    let parts = resp.pointer("/candidates/0/content/parts")?.as_array()?;
    let mut out = String::new();
    for p in parts {
        if p.get("thought").and_then(Value::as_bool).unwrap_or(false) {
            continue;
        }
        if let Some(t) = p.get("text").and_then(Value::as_str) {
            out.push_str(t);
        }
    }
    let trimmed = out.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

/// Extrae la versión numérica principal (p. ej. `gemini-3.8-flash` -> `(3, 8)`, `gemini-4-hydrogen` -> `(4, 0)`).
fn gemini_version_key(id: &str) -> (u32, u32) {
    let rest = id.strip_prefix("gemini-").unwrap_or(id);
    let mut parts = rest.split('-');
    let first = parts.next().unwrap_or("");
    let mut nums = first.split('.');
    let maj = nums.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
    let min = nums.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
    (maj, min)
}

/// Prioridad de familia para uso gratuito rápido en novelas visuales (menor = mejor primero).
fn gemini_family_rank(id: &str) -> u8 {
    if id.contains("flash-lite") {
        2
    } else if id.contains("flash") || id.contains("hydrogen") {
        0
    } else if id.contains("neon") {
        1
    } else if id.contains("pro") || id.contains("carbon") || id.contains("argon") {
        3
    } else {
        4
    }
}

/// Filtra y ordena los modelos devueltos por `GET /v1beta/models` dejando solo modelos de texto válidos
/// para generar JSON estructurado, priorizando generaciones nuevas y variantes Flash/Hydrogen/Lite gratuitas.
pub fn parse_gemini_models_list(resp: &Value) -> Vec<String> {
    let Some(arr) = resp.get("models").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut ids: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    const BLOCKED: &[&str] = &[
        "embedding",
        "imagen",
        "veo",
        "tts",
        "audio",
        "live",
        "robotics",
        "computer-use",
        "aqa",
        "bisection",
        "deep-research",
        "image",
        "banana",
        "learnlm",
        "gemma",
        "gemini-1.",
        "gemini-pro-vision",
        "gemini-2.0-pro",
    ];
    for m in arr {
        let supports_gen = m
            .get("supportedGenerationMethods")
            .and_then(Value::as_array)
            .map(|ms| ms.iter().any(|x| x.as_str() == Some("generateContent")))
            .unwrap_or(false);
        if !supports_gen {
            continue;
        }
        let Some(name) = m.get("name").and_then(Value::as_str) else { continue };
        let id = name.trim().trim_start_matches("models/").to_string();
        let lower = id.to_ascii_lowercase();
        if !lower.starts_with("gemini-") {
            continue;
        }
        if BLOCKED.iter().any(|b| lower.contains(b)) {
            continue;
        }
        // Evitar copias numeradas antiguas (-001, -002) o fechas exactas si ya existe el alias estable.
        if lower.ends_with("-001") || lower.ends_with("-002") || lower.contains("-exp-") {
            continue;
        }
        if seen.insert(id.clone()) {
            ids.push(id);
        }
    }
    ids.sort_by(|a, b| {
        let la = a.to_ascii_lowercase();
        let lb = b.to_ascii_lowercase();
        let fa = gemini_family_rank(&la);
        let fb = gemini_family_rank(&lb);
        let va = gemini_version_key(&la);
        let vb = gemini_version_key(&lb);
        let pa = la.contains("preview") || la.contains("exp");
        let pb = lb.contains("preview") || lb.contains("exp");
        // Primero familia Flash/Hydrogen (0-2) antes que Pro/Carbon (3+); dentro de cada grupo, generación más nueva y estable primero.
        (fa >= 3)
            .cmp(&(fb >= 3))
            .then_with(|| vb.cmp(&va))
            .then_with(|| fa.cmp(&fb))
            .then_with(|| pa.cmp(&pb))
            .then_with(|| a.cmp(b))
    });
    ids
}

/// Construye la lista ordenada de modelos Gemini a intentar: primero `preferred`; si `auto_fallback` está activo,
/// añade los modelos vivos conocidos y la cascada por defecto sin duplicados.
pub fn build_gemini_cascade(preferred: &str, live_models: &[String], auto_fallback: bool) -> Vec<String> {
    let pref = preferred.trim().trim_start_matches("models/");
    let primary = if pref.is_empty() { DEFAULT_GEMINI_MODEL } else { pref };
    let mut out = vec![primary.to_string()];
    if !auto_fallback {
        return out;
    }
    let mut seen: HashSet<String> = HashSet::new();
    seen.insert(primary.to_ascii_lowercase());
    for m in live_models.iter().map(String::as_str).chain(DEFAULT_GEMINI_CASCADE.iter().copied()) {
        let clean = m.trim().trim_start_matches("models/");
        if !clean.is_empty() && seen.insert(clean.to_ascii_lowercase()) {
            out.push(clean.to_string());
        }
    }
    out
}

fn norm_color(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "voice" => "voice",
        "voice2" => "voice2",
        "desire" => "desire",
        "neg" => "neg",
        "past" => "past",
        "tone" => "tone",
        "focus" => "focus",
        _ => "base",
    }
    .into()
}

fn norm_particle_color(raw: Option<&str>) -> Option<String> {
    let r = raw?.trim().to_ascii_lowercase();
    let v = match r.as_str() {
        "voice" => "voice",
        "past" => "past",
        "desire" => "desire",
        "tone" => "tone",
        "focus" => "focus",
        _ => "focus",
    };
    Some(v.into())
}

fn norm_arc_color(raw: Option<&str>) -> Option<String> {
    let r = raw?.trim().to_ascii_lowercase();
    let v = match r.as_str() {
        "voice" | "voice2" => "voice",
        "desire" => "desire",
        "neg" => "neg",
        "past" => "past",
        "tone" => "tone",
        "focus" => "focus",
        _ => "base",
    };
    Some(v.into())
}

fn norm_band_kind(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "contrast" => "contrast",
        "result" => "result",
        "thought" => "thought",
        "question" => "question",
        "intense" => "intense",
        _ => "main",
    }
    .into()
}

fn norm_group_kind(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "contrast" => "contrast",
        "quote" => "quote",
        _ => "desc",
    }
    .into()
}

fn strip_json_envelope(content: &str) -> &str {
    let t = content.trim();
    let t = t.strip_prefix("```json").or_else(|| t.strip_prefix("```")).unwrap_or(t);
    let t = t.strip_suffix("```").unwrap_or(t).trim();
    match (t.find('{'), t.rfind('}')) {
        (Some(a), Some(b)) if b > a => &t[a..=b],
        _ => t,
    }
}

/// Parsea y normaliza el JSON del gráfico de traducción v2 devuelto por Gemini o DeepSeek.
pub fn parse_translation_graph(content: &str) -> Result<TranslationGraph, String> {
    let raw = strip_json_envelope(content);
    let v: Value = serde_json::from_str(raw).map_err(|e| format!("La respuesta de la IA no es JSON válido: {e}"))?;
    let s = |obj: &Value, k: &str| obj.get(k).and_then(Value::as_str).unwrap_or("").trim().to_string();
    let s_opt = |obj: &Value, k: &str| {
        obj.get(k)
            .and_then(Value::as_str)
            .map(|x| x.trim().to_string())
            .filter(|x| !x.is_empty())
    };
    let i_opt = |obj: &Value, k: &str| obj.get(k).and_then(Value::as_i64).map(|x| x as i32);

    let translation = s(&v, "translation");
    let scene = s(&v, "scene");
    let bands_arr = v.get("bands").and_then(Value::as_array).ok_or("Falta la lista de bandas en la respuesta de la IA.")?;
    let mut bands = Vec::with_capacity(bands_arr.len());
    for (bidx, b) in bands_arr.iter().enumerate() {
        let id = {
            let x = s(b, "id");
            if x.is_empty() { (bidx + 1).to_string() } else { x }
        };
        let kind = norm_band_kind(&s(b, "kind"));
        let role = {
            let x = s(b, "role");
            if x.is_empty() { "Idea central".into() } else { x }
        };
        let raw_jp = s(b, "raw");
        let es = s(b, "es");
        let groups: Vec<GraphGroup> = b
            .get("groups")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .enumerate()
                    .map(|(gi, g)| GraphGroup {
                        id: i_opt(g, "id").unwrap_or(gi as i32),
                        kind: norm_group_kind(&s(g, "kind")),
                        label: s(g, "label"),
                    })
                    .collect()
            })
            .unwrap_or_default();

        let chunks: Vec<GraphChunk> = b
            .get("chunks")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .enumerate()
                    .map(|(ci, c)| {
                        let omitted = c.get("omitted").and_then(Value::as_bool).unwrap_or(false);
                        let particle = s_opt(c, "particle");
                        let particle_color = if particle.is_some() {
                            norm_particle_color(c.get("particle_color").and_then(Value::as_str))
                        } else {
                            None
                        };
                        let target = i_opt(c, "target");
                        let arc_color = if target.is_some() {
                            norm_arc_color(c.get("arc_color").and_then(Value::as_str))
                        } else {
                            None
                        };
                        let decomp = c.get("decomp").filter(|d| d.is_object()).and_then(|d| {
                            let pieces: Vec<GraphPiece> = d
                                .get("pieces")
                                .and_then(Value::as_array)
                                .map(|pa| {
                                    pa.iter()
                                        .filter_map(|p| {
                                            let jp = s(p, "jp");
                                            if jp.is_empty() {
                                                return None;
                                            }
                                            Some(GraphPiece {
                                                jp,
                                                color: norm_color(&s(p, "color")),
                                                mini: s(p, "mini"),
                                                kind: s(p, "kind"),
                                                hint: s(p, "hint"),
                                                es: s(p, "es"),
                                                why: s(p, "why"),
                                            })
                                        })
                                        .collect()
                                })
                                .unwrap_or_default();
                            if pieces.is_empty() {
                                return None;
                            }
                            Some(GraphDecomp {
                                base_jp: s(d, "base_jp"),
                                base_es: s(d, "base_es"),
                                pieces,
                            })
                        });
                        GraphChunk {
                            id: i_opt(c, "id").unwrap_or(ci as i32),
                            jp: s(c, "jp"),
                            omitted,
                            omitted_es: if omitted { s_opt(c, "omitted_es") } else { None },
                            particle,
                            particle_color,
                            color: if omitted { "voice".into() } else { norm_color(&s(c, "color")) },
                            gloss: if omitted || decomp.is_some() { None } else { s_opt(c, "gloss") },
                            explain: s_opt(c, "explain"),
                            group: i_opt(c, "group"),
                            target,
                            rel: if target.is_some() { s_opt(c, "rel") } else { None },
                            arc_color,
                            core: c.get("core").and_then(Value::as_bool).unwrap_or(false),
                            decomp,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();

        let notes: Vec<String> = b
            .get("notes")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(|x| x.trim().to_string())
                    .filter(|x| !x.is_empty())
                    .collect()
            })
            .unwrap_or_default();

        if !chunks.is_empty() || !es.is_empty() || !raw_jp.is_empty() {
            bands.push(GraphBand { id, kind, role, raw: raw_jp, es, groups, chunks, notes });
        }
    }

    if translation.is_empty() && bands.is_empty() {
        return Err("La IA devolvió un gráfico de traducción vacío.".into());
    }
    let final_translation = if translation.is_empty() {
        bands.iter().map(|b| b.es.as_str()).filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ")
    } else {
        translation
    };
    Ok(TranslationGraph {
        version: 2,
        translation: final_translation,
        scene,
        bands,
        model: None,
    })
}

/// Cuerpo de la petición clásica de traducción (streaming DeepSeek; se conserva por compatibilidad en tests).
pub fn translate_body(model: &str, ctx: &[CtxLine], who: Option<&str>, text: &str) -> Value {
    let sys = "Eres traductor de novelas visuales japonesas al español de España. Traduce SOLO la frase indicada, de forma natural y \
fiel al tono y al registro del personaje; el contexto previo es únicamente para entender quién habla y de qué. \
Responde únicamente con la traducción: sin comillas, sin notas, sin el nombre del personaje.";
    let mut user = String::new();
    if !ctx.is_empty() {
        user.push_str("Contexto (frases anteriores):\n");
        user.push_str(&ctx_text(ctx));
        user.push_str("\n\n");
    }
    user.push_str("Frase a traducir:\n");
    user.push_str(&line_text(who, text));
    json!({
        "model": model,
        "stream": true,
        "temperature": 1.0,
        "max_tokens": 600,
        "messages": [
            { "role": "system", "content": sys },
            { "role": "user", "content": user },
        ],
    })
}

/// Cuerpo de la petición clásica de explicación (JSON DeepSeek; conservado para compatibilidad).
pub fn explain_body(model: &str, ctx: &[CtxLine], who: Option<&str>, text: &str, known_translation: Option<&str>) -> Value {
    let sys = "Eres profesor de japonés para hispanohablantes que leen novelas visuales. Explica la frase indicada con detalle pero \
sin rodeos. Responde SOLO con un objeto JSON con estas claves:\n\
- \"translation\": traducción natural al español.\n\
- \"literal\": traducción literal, empezando por «Lit.: » y entre comillas angulares «…».\n\
- \"chain\": lista de piezas de la frase en orden, cada una {\"kind\": \"v\"|\"g\"|\"n\", \"piece\": texto japonés, \"meaning\": significado o función en español, breve}. \
\"v\" = vocabulario, \"g\" = gramática (formas verbales, partículas con función, auxiliares), \"n\" = otra cosa (expresión fija, nombre).\n\
- \"notes\": lista de notas breves en español sobre matices, registro, hablante, gramática o vocabulario difícil; puedes resaltar términos japoneses con **negrita**.\n\
No añadas nada fuera del JSON.";
    let mut user = String::new();
    if !ctx.is_empty() {
        user.push_str("Contexto (frases anteriores):\n");
        user.push_str(&ctx_text(ctx));
        user.push_str("\n\n");
    }
    user.push_str("Frase a explicar:\n");
    user.push_str(&line_text(who, text));
    if let Some(t) = known_translation.filter(|t| !t.trim().is_empty()) {
        user.push_str("\n\nTraducción ya aceptada (úsala tal cual en \"translation\"): ");
        user.push_str(t.trim());
    }
    json!({
        "model": model,
        "stream": false,
        "temperature": 0.7,
        "max_tokens": 1500,
        "response_format": { "type": "json_object" },
        "messages": [
            { "role": "system", "content": sys },
            { "role": "user", "content": user },
        ],
    })
}

/// Resultado de leer una línea del streaming SSE.
#[derive(Debug, PartialEq)]
pub enum Sse {
    Delta(String),
    Done,
    Skip,
}

/// Interpreta una línea del cuerpo SSE (`data: {...}`).
pub fn parse_sse_line(line: &str) -> Sse {
    let line = line.trim();
    let Some(data) = line.strip_prefix("data:") else { return Sse::Skip };
    let data = data.trim();
    if data == "[DONE]" {
        return Sse::Done;
    }
    let Ok(v) = serde_json::from_str::<Value>(data) else { return Sse::Skip };
    match v.pointer("/choices/0/delta/content").and_then(Value::as_str) {
        Some(t) if !t.is_empty() => Sse::Delta(t.to_string()),
        _ => Sse::Skip,
    }
}

/// Texto de la respuesta no-streaming de OpenAI/DeepSeek (`choices[0].message.content`).
pub fn message_content(resp: &Value) -> Option<String> {
    resp.pointer("/choices/0/message/content").and_then(Value::as_str).map(String::from)
}

/// Lee la explicación clásica del texto devuelto por el modelo.
pub fn parse_explanation(content: &str) -> Result<Explanation, String> {
    let t = strip_json_envelope(content);
    let v: Value = serde_json::from_str(t).map_err(|e| format!("La respuesta de la IA no es JSON válido: {e}"))?;
    let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").trim().to_string();
    let chain: Vec<ChainPiece> = v
        .get("chain")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|c| {
                    let piece = c.get("piece").and_then(Value::as_str)?.trim().to_string();
                    if piece.is_empty() {
                        return None;
                    }
                    let kind = match c.get("kind").and_then(Value::as_str).unwrap_or("n").trim() {
                        "v" => "v",
                        "g" => "g",
                        _ => "n",
                    };
                    Some(ChainPiece { kind: kind.into(), piece, meaning: c.get("meaning").and_then(Value::as_str).unwrap_or("").trim().to_string() })
                })
                .collect()
        })
        .unwrap_or_default();
    let notes: Vec<String> = v
        .get("notes")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).collect())
        .unwrap_or_default();
    let e = Explanation { translation: s("translation"), literal: s("literal"), chain, notes };
    if e.translation.is_empty() && e.chain.is_empty() && e.notes.is_empty() {
        return Err("La IA devolvió una explicación vacía.".into());
    }
    Ok(e)
}

/// Mensaje claro para un error HTTP de DeepSeek.
pub fn http_error_text(code: u16) -> String {
    match code {
        400 | 422 => format!("DeepSeek rechazó la petición ({code}). Revisa el modelo en Ajustes."),
        401 => "La clave de DeepSeek no es válida (401). Revísala en Ajustes › Lectura.".into(),
        402 => "Sin saldo en DeepSeek (402). Recarga tu cuenta en platform.deepseek.com.".into(),
        429 => "DeepSeek pide ir más despacio (429). Espera un momento y vuelve a intentarlo.".into(),
        500..=599 => format!("DeepSeek no está disponible ahora mismo ({code}). Inténtalo más tarde."),
        _ => format!("DeepSeek devolvió el error {code}."),
    }
}

/// Mensaje claro para un error HTTP de Gemini.
pub fn gemini_http_error_text(code: u16, model: &str) -> String {
    match code {
        400 => format!("Gemini rechazó la petición para {model} (400). Revisa la clave o el modelo en Ajustes › Lectura."),
        401 | 403 => "La clave de Gemini no es válida o no tiene permiso (401/403). Revísala en Ajustes › Lectura.".into(),
        404 => format!("El modelo de Gemini «{model}» no existe o fue retirado (404). Actualiza la lista de modelos en Ajustes."),
        429 => format!("Cuota gratuita de Gemini agotada en {model} (429). Espera un momento o activa el cambio automático de modelo."),
        500..=599 => format!("Gemini está saturado ahora mismo en {model} ({code}). Inténtalo de nuevo."),
        _ => format!("Gemini devolvió el error {code} ({model})."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> Vec<CtxLine> {
        vec![CtxLine { who: Some("美雪".into()), text: "ねえ、起きてる？".into() }, CtxLine { who: None, text: "雪が降っていた。".into() }]
    }

    #[test]
    fn traduccion_lleva_contexto_y_stream() {
        let b = translate_body("deepseek-chat", &ctx(), Some("僕"), "うん、起きてるよ。");
        assert_eq!(b["stream"], true);
        assert_eq!(b["model"], "deepseek-chat");
        let user = b["messages"][1]["content"].as_str().unwrap();
        assert!(user.contains("[美雪] ねえ、起きてる？") && user.contains("[narración] 雪が降っていた。"));
        assert!(user.ends_with("[僕] うん、起きてるよ。"));
        assert!(b["messages"][0]["content"].as_str().unwrap().contains("Responde únicamente con la traducción"));
        let b2 = translate_body("m", &[], None, "雪");
        assert!(!b2["messages"][1]["content"].as_str().unwrap().contains("Contexto"));
    }

    #[test]
    fn explicacion_pide_json_y_reutiliza_traduccion() {
        let b = explain_body("deepseek-chat", &ctx(), None, "雪が降る", Some("Nieva."));
        assert_eq!(b["response_format"]["type"], "json_object");
        assert_eq!(b["stream"], false);
        assert!(b["messages"][1]["content"].as_str().unwrap().contains("Traducción ya aceptada"));
        assert!(b["messages"][1]["content"].as_str().unwrap().contains("Nieva."));
        let b2 = explain_body("m", &[], None, "雪が降る", None);
        assert!(!b2["messages"][1]["content"].as_str().unwrap().contains("ya aceptada"));
        assert!(b2["messages"][0]["content"].as_str().unwrap().contains("chain"));
    }

    #[test]
    fn lineas_sse() {
        assert_eq!(parse_sse_line(r#"data: {"choices":[{"delta":{"content":"Hola"}}]}"#), Sse::Delta("Hola".into()));
        assert_eq!(parse_sse_line(r#"data: {"choices":[{"delta":{"role":"assistant","content":""}}]}"#), Sse::Skip);
        assert_eq!(parse_sse_line("data: [DONE]"), Sse::Done);
        assert_eq!(parse_sse_line(""), Sse::Skip);
        assert_eq!(parse_sse_line(": keep-alive"), Sse::Skip);
        assert_eq!(parse_sse_line("data: {roto"), Sse::Skip);
    }

    #[test]
    fn explicacion_json() {
        let raw = "```json\n{\"translation\":\"Nieva.\",\"literal\":\"Lit.: «Nieva»\",\"chain\":[{\"kind\":\"v\",\"piece\":\"降る\",\"meaning\":\"caer\"},{\"kind\":\"x\",\"piece\":\"が\"},{\"piece\":\"\"}],\"notes\":[\"**雪** = nieve\",\"\"]}\n```";
        let e = parse_explanation(raw).unwrap();
        assert_eq!(e.translation, "Nieva.");
        assert_eq!(e.chain.len(), 2);
        assert_eq!(e.chain[0].kind, "v");
        assert_eq!(e.chain[1].kind, "n");
        assert_eq!(e.notes, vec!["**雪** = nieve".to_string()]);
        let e2 = parse_explanation("Aquí tienes: {\"translation\":\"Hola\"}").unwrap();
        assert_eq!((e2.translation.as_str(), e2.chain.len()), ("Hola", 0));
        assert!(parse_explanation("no es json").is_err());
        assert!(parse_explanation("{}").is_err());
        let resp = json!({"choices":[{"message":{"content":"{\"translation\":\"x\"}"}}]});
        assert_eq!(message_content(&resp).as_deref(), Some("{\"translation\":\"x\"}"));
    }

    #[test]
    fn errores_http_claros() {
        assert!(http_error_text(401).contains("clave"));
        assert!(http_error_text(402).contains("saldo"));
        assert!(http_error_text(429).contains("despacio"));
        assert!(http_error_text(503).contains("503"));
        assert!(gemini_http_error_text(429, "gemini-3.8-flash").contains("Cuota"));
        assert!(gemini_http_error_text(404, "gemini-viejo").contains("404"));
    }

    #[test]
    fn gemini_graph_body_lleva_schema_y_contexto() {
        let b = gemini_graph_body(&ctx(), Some("美咲"), "言えなかったんだよね。");
        assert_eq!(b["generationConfig"]["responseMimeType"], "application/json");
        assert!(b["generationConfig"]["responseSchema"]["properties"]["bands"].is_object());
        // `version` no debe llevar `enum` entero en OpenAPI Gemini
        assert!(b["generationConfig"]["responseSchema"]["properties"]["version"].get("enum").is_none());
        let user = b["contents"][0]["parts"][0]["text"].as_str().unwrap();
        assert!(user.contains("[美雪] ねえ、起きてる？"));
        assert!(user.contains("[美咲] 言えなかったんだよね。"));
    }

    #[test]
    fn gemini_message_content_ignora_pensamientos() {
        let resp = json!({
            "candidates": [{
                "content": {
                    "parts": [
                        { "thought": true, "text": "pensamiento interno" },
                        { "text": "{\"version\":2,\"translation\":\"Hola\"}" }
                    ]
                }
            }]
        });
        assert_eq!(gemini_message_content(&resp).as_deref(), Some("{\"version\":2,\"translation\":\"Hola\"}"));
    }

    #[test]
    fn parse_translation_graph_y_normalizacion() {
        let raw = r#"```json
        {
          "version": 2,
          "translation": "No pude decírselo.",
          "scene": "美咲 se disculpa.",
          "bands": [{
            "id": "1",
            "kind": "main",
            "role": "Idea central",
            "raw": "言えなかったんだよね。",
            "es": "No pude decírselo.",
            "groups": [{ "id": 0, "kind": "desc", "label": "Describe a 先輩" }],
            "chunks": [
              { "id": 0, "jp": "私は", "omitted": true, "omitted_es": "(Yo)", "particle": null, "particle_color": null, "color": "desconocido", "gloss": "ignorar", "explain": null, "group": null, "target": 1, "rel": "¿quién?", "arc_color": "voice", "core": false, "decomp": null },
              {
                "id": 1, "jp": "言えなかった", "omitted": false, "omitted_es": null, "particle": null, "particle_color": null,
                "color": "base", "gloss": null, "explain": null, "group": null, "target": null, "rel": null, "arc_color": null, "core": true,
                "decomp": {
                  "base_jp": "言う", "base_es": "decir",
                  "pieces": [
                    { "jp": "言え", "color": "voice", "mini": "poder", "kind": "Poder hacer", "hint": "言う → 言え", "es": "**poder** decir", "why": "Forma potencial." },
                    { "jp": "なかった", "color": "neg", "mini": "no pude", "kind": "No · pasado", "hint": "niega", "es": "**no pude** decir", "why": "Pasado negativo." }
                  ]
                }
              }
            ],
            "notes": ["**言えなかった**: no pude decir."]
          }]
        }
        ```"#;
        let g = parse_translation_graph(raw).unwrap();
        assert_eq!(g.version, 2);
        assert_eq!(g.bands.len(), 1);
        assert_eq!(g.bands[0].chunks[0].color, "voice");
        assert!(g.bands[0].chunks[0].gloss.is_none());
        assert_eq!(g.bands[0].chunks[1].decomp.as_ref().unwrap().pieces.len(), 2);
        let exp = g.to_explanation();
        assert_eq!(exp.translation, "No pude decírselo.");
        assert!(!exp.chain.is_empty());
        assert!(!exp.notes.is_empty());
    }

    #[test]
    fn gemini_models_list_filtra_y_ordena_cascada() {
        let resp = json!({
            "models": [
                { "name": "models/text-embedding-004", "supportedGenerationMethods": ["embedContent"] },
                { "name": "models/gemini-2.5-flash-lite", "supportedGenerationMethods": ["generateContent"] },
                { "name": "models/gemini-3.8-flash", "supportedGenerationMethods": ["generateContent"] },
                { "name": "models/gemini-3.5-flash-lite", "supportedGenerationMethods": ["generateContent"] },
                { "name": "models/gemini-4-hydrogen", "supportedGenerationMethods": ["generateContent"] },
                { "name": "models/gemini-4-carbon", "supportedGenerationMethods": ["generateContent"] },
                { "name": "models/gemini-2.5-flash-tts", "supportedGenerationMethods": ["generateContent"] },
                { "name": "models/imagen-3.0-generate-002", "supportedGenerationMethods": ["generateContent"] },
                { "name": "models/gemini-3.8-flash-001", "supportedGenerationMethods": ["generateContent"] }
            ]
        });
        let list = parse_gemini_models_list(&resp);
        assert_eq!(list[0], "gemini-4-hydrogen");
        assert_eq!(list[1], "gemini-3.8-flash");
        assert!(!list.iter().any(|m| m.contains("embedding") || m.contains("tts") || m.contains("imagen") || m.ends_with("-001")));
        // Carbon (pro/heavy) va detrás de los Flash/Lite gratuitos
        let pos_carbon = list.iter().position(|m| m == "gemini-4-carbon").unwrap();
        let pos_lite = list.iter().position(|m| m == "gemini-2.5-flash-lite").unwrap();
        assert!(pos_carbon > pos_lite);

        // Cascada con preferencia
        let casc = build_gemini_cascade("gemini-3.5-flash-lite", &list, true);
        assert_eq!(casc[0], "gemini-3.5-flash-lite");
        assert_eq!(casc.iter().filter(|m| m.as_str() == "gemini-3.5-flash-lite").count(), 1);
        let single = build_gemini_cascade("gemini-3.5-flash-lite", &list, false);
        assert_eq!(single, vec!["gemini-3.5-flash-lite"]);
    }
}
