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

/// Instrucciones del sistema en formato compacto v2 (8 colores oficiales, partículas, verbos, arcos y bandas).
/// Pone `es` (traducción) y `sc` (contexto) primero para poder mostrarlos en streaming en < 1 s.
/// Rust hidrata automáticamente los campos deterministas (`version`, `id`, `raw`, `core`, `particle_color`, `arc_color`).
pub fn graph_system_prompt() -> &'static str {
    concat!(
        "Eres traductor y profesor visual de novelas visuales japonesas para hispanohablantes (español de España). ",
        "Devuelve ÚNICAMENTE un objeto JSON válido y compacto, SIN texto fuera del JSON y OMITIENDO claves nulas, vacías o por defecto.\n\n",
        "FORMATO JSON COMPACTO (respeta SIEMPRE este orden de claves para streaming rápido):\n",
        "{\n",
        "  \"es\": \"Traducción natural completa al español de España.\",\n",
        "  \"sc\": \"1 frase breve: quién habla, a quién, contexto y tono emocional.\",\n",
        "  \"b\": [\n",
        "    {\n",
        "      \"k\": \"main|contrast|result|thought|question|intense\",\n",
        "      \"rl\": \"Etiqueta corta de rol (solo si hay >=2 bandas, ej. 'Idea central', '↳ Contraste', '↳ Remate')\",\n",
        "      \"es\": \"Traducción de esta banda (solo si hay >=2 bandas; con 1 banda omítelo)\",\n",
        "      \"gr\": [[\"desc|contrast|quote\", \"Etiqueta breve (ej. Describe a 先輩)\"]],\n",
        "      \"c\": [\n",
        "        {\"om\": \"(Yo)\", \"jp\": \"私は\", \"to\": 3, \"r\": \"¿quién?\"},\n",
        "        {\"jp\": \"駅\", \"p\": \"で\", \"g\": \"estación\", \"gr\": 0, \"to\": 2, \"r\": \"¿dónde?\"},\n",
        "        {\"jp\": \"帰っちゃったんだ\", \"d\": {\n",
        "          \"b\": [\"帰る\", \"volver\"],\n",
        "          \"p\": [\n",
        "            [\"帰っ\", \"base\", \"volver\", \"Raíz\", \"帰る → 帰っ\", \"volver\", \"Raíz de **帰る**.\"],\n",
        "            [\"ちゃった\", \"tone\", \"sin querer\", \"Lamento · pasado\", \"= てしまった\", \"**acabó** volviendo\", \"Expresa pena o algo involuntario.\"],\n",
        "            [\"んだ\", \"tone\", \"explico\", \"Explicación\", \"= のだ\", \"**es que** acabó volviendo\", \"Matiz explicativo.\"]\n",
        "          ]\n",
        "        }}\n",
        "      ],\n",
        "      \"n\": [\"Apunte breve opcional (0-2) si no hay decomp; japonés en **negrita**.\"]\n",
        "    }\n",
        "  ]\n",
        "}\n\n",
        "8 CLAVES DE COLOR OFICIALES:\n",
        "- base (por defecto: omite \"c\" si es base): sustantivos/adverbios neutros y raíz verbal inicial.\n",
        "- voice: tema/sujeto (は, が, って, も, なんて), omitidos, poder hacer (言え), obligar (させ), pasiva (られ), volverse (なる), favores (てくれる/あげる/もらう).\n",
        "- voice2: SOLO 2.ª pieza voice encadenada tras otra voice (ej. させ [voice] + られ [voice2]).\n",
        "- desire: lugar/modo/tiempo/posesión/comparación (で, に estático/temporal, から/まで, の, より), descripciones, deseo (たい), estado (ている/てる), apariencia (そう/みたい/らしい/はず/つもり).\n",
        "- neg: SOLO negación/prohibición (ない, なかった [No · pasado], じゃない, ん/ぬ, ず, ちゃダメ). Si hay negación+pasado (なかった), SIEMPRE neg.\n",
        "- past: objeto/destinatario (を, に persona/objetivo/resultado, へ, と) y pasado afirmativo / recorrido (た, だった, てきた, ていく, ておく/とく).\n",
        "- tone: causa, contraste, condición, obligación, explicación y lamento (けど, のに, から/ので, たら/ば/なら, ても, ながら, んだ/のだ, てしまった/ちゃった SIEMPRE tone, なきゃ).\n",
        "- focus: límite, énfasis y cierres (だけ, しか, ばかり, さえ, こそ, よ, ね, よね, ぞ, ぜ, わ, さ, なぁ, かな, かも).\n\n",
        "REGLAS:\n",
        "1. Bandas (\"b\"): 1 banda en frases cortas/normales; 2-3 bandas si hay varias oraciones o una oración compuesta larga.\n",
        "2. Bloques (\"c\"): en orden japonés (izq → der). Claves opcionales por bloque:\n",
        "   - \"jp\": texto japonés sin la partícula (si va en \"p\").\n",
        "   - \"p\": partícula (ej. \"は\", \"を\", \"で\"). El color de partícula se infiere solo; añade \"pc\":\"desire\" SOLO en に estático/temporal o casos ambiguos.\n",
        "   - \"c\": color del bloque (omítelo si es \"base\").\n",
        "   - \"g\": significado breve en español (omítelo si lleva \"d\" o \"om\").\n",
        "   - \"ex\": micro-pista opcional muy corta (ej. \"で = dónde\", \"たら = al pasar\").\n",
        "   - \"om\": añade bloque omitido (ej. {\"om\":\"(Yo)\",\"jp\":\"私は\",\"to\":3,\"r\":\"¿quién?\"}) SOLO cuando falte un sujeto/objeto clave.\n",
        "   - \"gr\": índice 0..M-1 de \"gr\"[] si pertenece a una caja envolvente (chunks del mismo grupo deben ir contiguos).\n",
        "   - \"to\": índice 0..N-1 del chunk de esta misma banda al que apunta el arco (omítelo en el núcleo final).\n",
        "   - \"r\": pregunta/pista humana corta del arco (ej. \"¿cuándo?\", \"¿a quién?\", \"pero…\"). \"ac\" (color arco) se hereda solo; ponlo solo si difiere (ej. \"neg\").\n",
        "3. Desglose Diseño A (\"d\"): ponlo SOLO en verbos/construcciones realmente difíciles (máximo 3 en toda la caja).\n",
        "   - \"b\": [\"forma_diccionario\", \"significado_base\"].\n",
        "   - \"p\": lista de piezas [jp, color, mini (1-2 palabras), kind (nombre humano sin jerga), hint (pista corta o \"\"), es (sentido acumulado rodeando con **...** EXACTAMENTE lo recién añadido), why (1 línea práctica, japonés en **negrita**)].\n",
        "   - La concatenación EXACTA de p[][0] debe igualar chunk.jp."
    )
}

fn graph_user_message(ctx: &[CtxLine], who: Option<&str>, text: &str) -> String {
    let mut user = String::new();
    if !ctx.is_empty() {
        user.push_str("Contexto previo:\n");
        user.push_str(&ctx_text(ctx));
        user.push_str("\n\n");
    }
    user.push_str("Frase a traducir y analizar:\n");
    user.push_str(&line_text(who, text));
    user
}

/// URL completa de `generateContent` de Gemini (con la clave por cabecera `x-goog-api-key`).
pub fn gemini_generate_url(model: &str) -> String {
    let clean = model.trim().trim_start_matches("models/");
    format!("{GEMINI_API_BASE}/{clean}:generateContent")
}

/// URL de streaming SSE de Gemini (`streamGenerateContent?alt=sse`).
pub fn gemini_stream_url(model: &str) -> String {
    let clean = model.trim().trim_start_matches("models/");
    format!("{GEMINI_API_BASE}/{clean}:streamGenerateContent?alt=sse")
}

/// URL para listar los modelos disponibles de Gemini.
pub fn gemini_models_url() -> String {
    format!("{GEMINI_API_BASE}?pageSize=100")
}

/// Configuración de razonamiento interno (`thinkingConfig`) adaptada a cada familia Gemini:
/// - Familia 3.x / 4.x (`gemini-3.8-flash`, `gemini-4-hydrogen`, `gemini-3.5-flash-lite`...): `thinkingLevel: "low"`
///   (por defecto vienen en `medium`/`high`, que dispara latencia y gasta cuota gratuita).
/// - Familia 2.5 Flash / Flash-Lite: `thinkingBudget: 0` (apagado).
/// - Familia 2.5 Pro: `thinkingBudget: 128` (mínimo permitido).
/// - Modelos 2.0 o sin pensamiento: `None` (evita 400 INVALID_ARGUMENT).
pub fn gemini_thinking_config(model: &str) -> Option<Value> {
    let lower = model.trim().trim_start_matches("models/").to_ascii_lowercase();
    let (maj, min) = gemini_version_key(&lower);
    if maj >= 3 {
        Some(json!({ "thinkingLevel": "low" }))
    } else if maj == 2 && min >= 5 {
        if lower.contains("pro") {
            Some(json!({ "thinkingBudget": 128 }))
        } else {
            Some(json!({ "thinkingBudget": 0 }))
        }
    } else {
        None
    }
}

/// Cuerpo de petición para Gemini (`generateContent` o `streamGenerateContent`) con JSON compacto y `thinkingConfig` bajo.
/// No envía `responseSchema` gigante de 4 niveles para evitar latencia/bloqueos del decodificador en modelos Flash gratuitos.
pub fn gemini_graph_body_for_model(model: &str, ctx: &[CtxLine], who: Option<&str>, text: &str, with_thinking: bool) -> Value {
    let mut gen_cfg = serde_json::Map::new();
    gen_cfg.insert("temperature".into(), json!(0.25));
    gen_cfg.insert("maxOutputTokens".into(), json!(3072));
    gen_cfg.insert("responseMimeType".into(), json!("application/json"));
    if with_thinking {
        if let Some(tc) = gemini_thinking_config(model) {
            gen_cfg.insert("thinkingConfig".into(), tc);
        }
    }
    json!({
        "systemInstruction": {
            "parts": [{ "text": graph_system_prompt() }]
        },
        "contents": [{
            "role": "user",
            "parts": [{ "text": graph_user_message(ctx, who, text) }]
        }],
        "generationConfig": Value::Object(gen_cfg)
    })
}

/// Atajo con el modelo Gemini por defecto (mantiene compatibilidad de firma).
pub fn gemini_graph_body(ctx: &[CtxLine], who: Option<&str>, text: &str) -> Value {
    gemini_graph_body_for_model(DEFAULT_GEMINI_MODEL, ctx, who, text, true)
}

/// Cuerpo de petición para DeepSeek (streaming SSE + formato compacto sin volcar el esquema de 4,5 KB).
pub fn deepseek_graph_body(model: &str, ctx: &[CtxLine], who: Option<&str>, text: &str) -> Value {
    json!({
        "model": model,
        "stream": true,
        "temperature": 0.25,
        "max_tokens": 2500,
        "response_format": { "type": "json_object" },
        "messages": [
            { "role": "system", "content": graph_system_prompt() },
            { "role": "user", "content": graph_user_message(ctx, who, text) }
        ]
    })
}

/// Interpreta una línea SSE de Gemini (`streamGenerateContent?alt=sse`), ignorando partes `thought: true`.
pub fn parse_gemini_sse_line(line: &str) -> Sse {
    let line = line.trim();
    let Some(data) = line.strip_prefix("data:") else { return Sse::Skip };
    let data = data.trim();
    if data == "[DONE]" {
        return Sse::Done;
    }
    let Ok(v) = serde_json::from_str::<Value>(data) else { return Sse::Skip };
    match gemini_message_content_raw(&v) {
        Some(t) if !t.is_empty() => Sse::Delta(t),
        _ => Sse::Skip,
    }
}

/// Extrae el texto de una respuesta `generateContent` / chunk SSE de Gemini SIN hacer `.trim()` (importante para deltas SSE).
fn gemini_message_content_raw(resp: &Value) -> Option<String> {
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
    (!out.is_empty()).then_some(out)
}

/// Extrae el texto generado de una respuesta `generateContent` de Gemini (ignorando partes internas `thought: true`).
pub fn gemini_message_content(resp: &Value) -> Option<String> {
    let out = gemini_message_content_raw(resp)?;
    let trimmed = out.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

/// Extrae un valor string de primer nivel (`depth == 1`) de un JSON en streaming (incluso todavía abierto/incompleto).
/// Decodifica escapes estándar (`\"`, `\\`, `\n`, `\t`, `\uXXXX`) y se detiene limpiamente si el buffer corta a mitad de un escape.
fn extract_top_level_json_string(buf: &str, keys: &[&str]) -> Option<String> {
    let bytes = buf.as_bytes();
    let len = bytes.len();
    let mut i = buf.find('{')?;
    let mut depth: i32 = 0;

    fn read_json_str(s: &str, start_quote: usize) -> (String, usize, bool) {
        let mut out = String::new();
        let mut chars = s[start_quote + 1..].char_indices();
        while let Some((rel, ch)) = chars.next() {
            if ch == '"' {
                return (out, start_quote + 1 + rel + 1, true);
            }
            if ch == '\\' {
                let Some((_, esc)) = chars.next() else {
                    // Escape truncado al final del buffer: devolvemos lo ya decodificado.
                    return (out, s.len(), false);
                };
                match esc {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '/' => out.push('/'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    'b' => out.push('\u{0008}'),
                    'f' => out.push('\u{000C}'),
                    'u' => {
                        let mut hex = String::with_capacity(4);
                        for _ in 0..4 {
                            if let Some((_, h)) = chars.next() {
                                hex.push(h);
                            } else {
                                return (out, s.len(), false);
                            }
                        }
                        if let Ok(code) = u16::from_str_radix(&hex, 16) {
                            if let Some(c) = char::from_u32(code as u32) {
                                out.push(c);
                            }
                        }
                    }
                    other => out.push(other),
                }
            } else {
                out.push(ch);
            }
        }
        (out, s.len(), false)
    }

    while i < len {
        match bytes[i] {
            b'{' | b'[' => {
                depth += 1;
                i += 1;
            }
            b'}' | b']' => {
                depth -= 1;
                i += 1;
                if depth <= 0 {
                    break;
                }
            }
            b'"' => {
                let (key_or_val, after, closed) = read_json_str(buf, i);
                i = after;
                if !closed {
                    break;
                }
                if depth == 1 {
                    // Saltar espacios y comprobar si sigue ':' (es una clave de primer nivel).
                    let mut j = i;
                    while j < len && bytes[j].is_ascii_whitespace() {
                        j += 1;
                    }
                    if j < len && bytes[j] == b':' {
                        j += 1;
                        while j < len && bytes[j].is_ascii_whitespace() {
                            j += 1;
                        }
                        if keys.iter().any(|k| *k == key_or_val) {
                            if j < len && bytes[j] == b'"' {
                                let (val, _, _) = read_json_str(buf, j);
                                let trimmed = val.trim();
                                if !trimmed.is_empty() {
                                    return Some(trimmed.to_string());
                                }
                            }
                            return None;
                        }
                        i = j;
                    }
                }
            }
            _ => i += 1,
        }
    }
    None
}

/// Extrae `(traducción_parcial, contexto_parcial)` de un buffer JSON en streaming antes de que llegue completo.
pub fn extract_partial_header(buf: &str) -> (Option<String>, Option<String>) {
    let es = extract_top_level_json_string(buf, &["es", "translation"]);
    let sc = extract_top_level_json_string(buf, &["sc", "scene"]);
    (es, sc)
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

/// Infiere el color oficial de una partícula japonesa cuando la IA lo omite en el formato compacto.
pub fn infer_particle_color(particle: &str) -> &'static str {
    let p = particle.trim();
    match p {
        "は" | "が" | "って" | "も" | "なんて" | "とは" | "だって" | "には" | "では" | "にも" | "へは" | "とはね" => "voice",
        "を" | "へ" | "と" | "に" | "へと" | "への" | "との" | "までを" => "past",
        "で" | "から" | "まで" | "の" | "より" | "にて" | "での" | "からの" | "までの" | "にとって" | "について" => "desire",
        "けど" | "けれど" | "けれども" | "けども" | "のに" | "ので" | "たら" | "ば" | "なら" | "ても" | "でも" | "ながら"
        | "し" | "せいで" | "おかげで" | "んだ" | "のだ" | "だから" | "なので" | "のにね" => "tone",
        "だけ" | "しか" | "ばかり" | "ばっかり" | "さえ" | "すら" | "こそ" | "よ" | "ね" | "よね" | "ぞ" | "ぜ"
        | "わ" | "さ" | "なぁ" | "なあ" | "かな" | "かも" | "か" | "っけ" | "ってば" | "もの" | "もん" => "focus",
        _ => {
            if p.ends_with('は') || p.ends_with('が') || p.ends_with('も') {
                "voice"
            } else if p.ends_with("けど") || p.ends_with("のに") || p.ends_with("ので") || p.ends_with("たら") || p.ends_with("ても") || p.ends_with("んだ") {
                "tone"
            } else if p.ends_with('で') || p.ends_with('の') || p.ends_with("から") || p.ends_with("まで") {
                "desire"
            } else if p.ends_with('を') || p.ends_with('へ') || p.ends_with('と') || p.ends_with('に') {
                "past"
            } else {
                "focus"
            }
        }
    }
}

fn default_band_role(kind: &str) -> &'static str {
    match kind {
        "contrast" => "↳ Contraste",
        "result" => "↳ Consecuencia",
        "thought" => "↳ Pensamiento",
        "question" => "↳ Pregunta",
        "intense" => "↳ Énfasis",
        _ => "Idea central",
    }
}

fn parse_base_pair(d: &Value) -> (String, String) {
    let s = |obj: &Value, k: &str| obj.get(k).and_then(Value::as_str).unwrap_or("").trim().to_string();
    let bjp = s(d, "base_jp");
    let bes = s(d, "base_es");
    if !bjp.is_empty() || !bes.is_empty() {
        return (bjp, bes);
    }
    if let Some(b) = d.get("b") {
        if let Some(arr) = b.as_array() {
            let jp = arr.first().and_then(Value::as_str).unwrap_or("").trim().to_string();
            let es = arr.get(1).and_then(Value::as_str).unwrap_or("").trim().to_string();
            return (jp, es);
        }
        if let Some(txt) = b.as_str() {
            let t = txt.trim();
            if let Some((a, rest)) = t.split_once('(') {
                return (a.trim().to_string(), rest.trim_end_matches(')').trim().to_string());
            }
            if let Some((a, rest)) = t.split_once('|') {
                return (a.trim().to_string(), rest.trim().to_string());
            }
            return (t.to_string(), String::new());
        }
    }
    (String::new(), String::new())
}

fn parse_graph_piece(p: &Value) -> Option<GraphPiece> {
    if let Some(arr) = p.as_array() {
        let get = |idx: usize| arr.get(idx).and_then(Value::as_str).unwrap_or("").trim().to_string();
        let jp = get(0);
        if jp.is_empty() {
            return None;
        }
        let color = norm_color(&get(1));
        let mini = get(2);
        // Soporta tanto 7 elementos [jp, color, mini, kind, hint, es, why]
        // como 6 [jp, color, mini, kind, es, why] o 5 [jp, color, mini, es, why].
        let (kind, hint, es, why) = match arr.len() {
            0..=4 => (mini.clone(), String::new(), get(3), String::new()),
            5 => (mini.clone(), String::new(), get(3), get(4)),
            6 => (get(3), String::new(), get(4), get(5)),
            _ => (get(3), get(4), get(5), get(6)),
        };
        let kind = if kind.is_empty() { mini.clone() } else { kind };
        return Some(GraphPiece { jp, color, mini, kind, hint, es, why });
    }
    if p.is_object() {
        let s = |k: &str| p.get(k).and_then(Value::as_str).unwrap_or("").trim().to_string();
        let jp = s("jp");
        if jp.is_empty() {
            return None;
        }
        let mini = s("mini");
        let kind = {
            let k = s("kind");
            if k.is_empty() { mini.clone() } else { k }
        };
        return Some(GraphPiece {
            jp,
            color: norm_color(&{
                let c = s("color");
                if c.is_empty() { s("c") } else { c }
            }),
            mini,
            kind,
            hint: s("hint"),
            es: s("es"),
            why: s("why"),
        });
    }
    None
}

/// Parsea y normaliza el JSON del gráfico de traducción v2 (tanto en formato compacto nuevo como en v2 completo),
/// hidratando en Rust todos los campos deterministas (`version`, `id`, `raw`, `core`, `particle_color`, `arc_color`, `translation`).
pub fn parse_translation_graph(content: &str) -> Result<TranslationGraph, String> {
    let raw = strip_json_envelope(content);
    let v: Value = serde_json::from_str(raw).map_err(|e| format!("La respuesta de la IA no es JSON válido: {e}"))?;
    let s_any = |obj: &Value, keys: &[&str]| -> String {
        for k in keys {
            if let Some(x) = obj.get(*k).and_then(Value::as_str) {
                let t = x.trim();
                if !t.is_empty() {
                    return t.to_string();
                }
            }
        }
        String::new()
    };
    let s_opt = |obj: &Value, keys: &[&str]| -> Option<String> {
        let t = s_any(obj, keys);
        (!t.is_empty()).then_some(t)
    };
    let i_opt = |obj: &Value, keys: &[&str]| -> Option<i32> {
        for k in keys {
            if let Some(x) = obj.get(*k).and_then(Value::as_i64) {
                return Some(x as i32);
            }
        }
        None
    };

    let translation = s_any(&v, &["translation", "es"]);
    let scene = s_any(&v, &["scene", "sc"]);
    let bands_arr = v
        .get("bands")
        .or_else(|| v.get("b"))
        .and_then(Value::as_array)
        .ok_or("Falta la lista de bandas en la respuesta de la IA.")?;
    let single_band = bands_arr.len() == 1;
    let mut bands = Vec::with_capacity(bands_arr.len());

    for (bidx, b) in bands_arr.iter().enumerate() {
        let id = {
            let x = s_any(b, &["id"]);
            if x.is_empty() { (bidx + 1).to_string() } else { x }
        };
        let kind = norm_band_kind(&s_any(b, &["kind", "k"]));
        let role = {
            let x = s_any(b, &["role", "rl"]);
            if x.is_empty() { default_band_role(&kind).into() } else { x }
        };
        let mut raw_jp = s_any(b, &["raw"]);
        let mut es = s_any(b, &["es"]);
        if es.is_empty() && single_band && !translation.is_empty() {
            es = translation.clone();
        }

        let groups: Vec<GraphGroup> = b
            .get("groups")
            .or_else(|| b.get("gr"))
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .enumerate()
                    .filter_map(|(gi, g)| {
                        if let Some(pair) = g.as_array() {
                            let gk = pair.first().and_then(Value::as_str).unwrap_or("desc");
                            let gl = pair.get(1).and_then(Value::as_str).unwrap_or("").trim().to_string();
                            if gl.is_empty() {
                                return None;
                            }
                            return Some(GraphGroup { id: gi as i32, kind: norm_group_kind(gk), label: gl });
                        }
                        if g.is_object() {
                            let gl = s_any(g, &["label", "l"]);
                            return Some(GraphGroup {
                                id: i_opt(g, &["id"]).unwrap_or(gi as i32),
                                kind: norm_group_kind(&s_any(g, &["kind", "k"])),
                                label: gl,
                            });
                        }
                        None
                    })
                    .collect()
            })
            .unwrap_or_default();

        let mut chunks: Vec<GraphChunk> = b
            .get("chunks")
            .or_else(|| b.get("c"))
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .enumerate()
                    .map(|(ci, c)| {
                        let omitted_es = s_opt(c, &["omitted_es", "om"]);
                        let omitted = c.get("omitted").and_then(Value::as_bool).unwrap_or(false) || omitted_es.is_some();
                        let particle = s_opt(c, &["particle", "p"]);
                        let particle_color = particle.as_deref().map(|p| {
                            let explicit = s_opt(c, &["particle_color", "pc"]);
                            match explicit.as_deref() {
                                Some(ex) => norm_particle_color(Some(ex)).unwrap_or_else(|| infer_particle_color(p).into()),
                                None => infer_particle_color(p).into(),
                            }
                        });
                        let decomp = c
                            .get("decomp")
                            .or_else(|| c.get("d"))
                            .filter(|d| d.is_object())
                            .and_then(|d| {
                                let pieces: Vec<GraphPiece> = d
                                    .get("pieces")
                                    .or_else(|| d.get("p"))
                                    .and_then(Value::as_array)
                                    .map(|pa| pa.iter().filter_map(parse_graph_piece).collect())
                                    .unwrap_or_default();
                                if pieces.is_empty() {
                                    return None;
                                }
                                let (base_jp, base_es) = parse_base_pair(d);
                                Some(GraphDecomp { base_jp, base_es, pieces })
                            });

                        let raw_color = s_any(c, &["color", "c"]);
                        let color = if omitted {
                            "voice".into()
                        } else if !raw_color.is_empty() {
                            norm_color(&raw_color)
                        } else {
                            "base".into()
                        };

                        let target = i_opt(c, &["target", "to"]);
                        let arc_color = if target.is_some() {
                            let explicit = s_opt(c, &["arc_color", "ac"]);
                            match explicit.as_deref() {
                                Some(ex) => norm_arc_color(Some(ex)),
                                None => {
                                    // Herencia determinista: omitido -> voice, partícula -> particle_color, bloque -> color.
                                    let inherited = if omitted {
                                        "voice"
                                    } else if let Some(pc) = particle_color.as_deref() {
                                        pc
                                    } else if let Some(d) = decomp.as_ref() {
                                        d.pieces.last().map(|p| p.color.as_str()).unwrap_or(color.as_str())
                                    } else {
                                        color.as_str()
                                    };
                                    norm_arc_color(Some(inherited))
                                }
                            }
                        } else {
                            None
                        };

                        let mut jp = s_any(c, &["jp"]);
                        if jp.is_empty() {
                            if let Some(d) = decomp.as_ref() {
                                jp = d.pieces.iter().map(|p| p.jp.as_str()).collect::<String>();
                            }
                        }

                        GraphChunk {
                            id: i_opt(c, &["id"]).unwrap_or(ci as i32),
                            jp,
                            omitted,
                            omitted_es: if omitted { omitted_es } else { None },
                            particle,
                            particle_color,
                            color,
                            gloss: if omitted || decomp.is_some() { None } else { s_opt(c, &["gloss", "g"]) },
                            explain: s_opt(c, &["explain", "ex"]),
                            group: i_opt(c, &["group", "gr"]),
                            target,
                            rel: if target.is_some() { s_opt(c, &["rel", "r"]) } else { None },
                            arc_color,
                            core: c.get("core").and_then(Value::as_bool).unwrap_or(false),
                            decomp,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();

        // Hidratar `core` si la IA omitió el booleano (formato compacto): el último bloque no omitido sin `target`.
        if !chunks.is_empty() && !chunks.iter().any(|ch| ch.core) {
            if let Some(last_core) = chunks.iter_mut().rev().find(|ch| !ch.omitted && ch.target.is_none()) {
                last_core.core = true;
            } else if let Some(last) = chunks.iter_mut().rev().find(|ch| !ch.omitted) {
                last.core = true;
            }
        }

        // Hidratar `band.raw` a partir de los chunks no omitidos si la IA lo omitió.
        if raw_jp.is_empty() {
            for ch in &chunks {
                if ch.omitted {
                    continue;
                }
                raw_jp.push_str(&ch.jp);
                if let Some(p) = &ch.particle {
                    raw_jp.push_str(p);
                }
            }
        }

        let notes: Vec<String> = b
            .get("notes")
            .or_else(|| b.get("n"))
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
    fn gemini_graph_body_lleva_json_compacto_thinking_y_contexto() {
        let b = gemini_graph_body(&ctx(), Some("美咲"), "言えなかったんだよね。");
        assert_eq!(b["generationConfig"]["responseMimeType"], "application/json");
        assert!(b["generationConfig"].get("responseSchema").is_none());
        assert_eq!(b["generationConfig"]["thinkingConfig"]["thinkingLevel"], "low");
        let user = b["contents"][0]["parts"][0]["text"].as_str().unwrap();
        assert!(user.contains("[美雪] ねえ、起きてる？"));
        assert!(user.contains("[美咲] 言えなかったんだよね。"));

        // Thinking por familia de modelo
        assert_eq!(gemini_thinking_config("gemini-3.8-flash"), Some(json!({ "thinkingLevel": "low" })));
        assert_eq!(gemini_thinking_config("gemini-4-hydrogen"), Some(json!({ "thinkingLevel": "low" })));
        assert_eq!(gemini_thinking_config("gemini-2.5-flash"), Some(json!({ "thinkingBudget": 0 })));
        assert_eq!(gemini_thinking_config("gemini-2.5-flash-lite"), Some(json!({ "thinkingBudget": 0 })));
        assert_eq!(gemini_thinking_config("gemini-2.5-pro"), Some(json!({ "thinkingBudget": 128 })));
        assert_eq!(gemini_thinking_config("gemini-2.0-flash"), None);

        // DeepSeek va en streaming sin volcar el esquema de 4,5 KB
        let ds = deepseek_graph_body("deepseek-chat", &ctx(), Some("美咲"), "雪");
        assert_eq!(ds["stream"], true);
        assert!(!ds["messages"][0]["content"].as_str().unwrap().contains("ESQUEMA JSON OBLIGATORIO"));
    }

    #[test]
    fn gemini_sse_y_cabecera_parcial_en_streaming() {
        assert_eq!(
            parse_gemini_sse_line(r#"data: {"candidates":[{"content":{"parts":[{"thought":true,"text":"hmm"},{"text":"{\"es\":\"Hola"}]}}]}"#),
            Sse::Delta("{\"es\":\"Hola".into())
        );
        assert_eq!(
            parse_gemini_sse_line(r#"data: {"candidates":[{"content":{"parts":[{"thought":true,"text":"solo pensar"}]}}]}"#),
            Sse::Skip
        );
        // Parcial todavía abierto
        let (es1, sc1) = extract_partial_header(r#"{"es":"No pude decir \"nada\""#);
        assert_eq!(es1.as_deref(), Some("No pude decir \"nada\""));
        assert_eq!(sc1, None);
        // Completo `es` y parcial `sc`
        let (es2, sc2) = extract_partial_header(r#"{"es":"Nieva mucho.","sc":"Habla con calma"#);
        assert_eq!(es2.as_deref(), Some("Nieva mucho."));
        assert_eq!(sc2.as_deref(), Some("Habla con calma"));
        // Escape truncado al final no rompe
        let (es3, _) = extract_partial_header("{\"es\":\"Hola\\");
        assert_eq!(es3.as_deref(), Some("Hola"));
        // Claves v2 clásicas también funcionan
        let (es4, sc4) = extract_partial_header(r#"{"version":2,"translation":"Vamos.","scene":"Prisa."}"#);
        assert_eq!(es4.as_deref(), Some("Vamos."));
        assert_eq!(sc4.as_deref(), Some("Prisa."));
    }

    #[test]
    fn parse_translation_graph_compacto_hidrata_todo() {
        let compact = r#"{
          "es": "La chica que conocí en la estación se fue sin querer.",
          "sc": "Explica a un amigo quién dejó el paraguas.",
          "b": [{
            "k": "main",
            "gr": [["desc", "Describe a 子"]],
            "c": [
              {"om": "(Yo)", "jp": "私は", "to": 2, "r": "¿quién?"},
              {"jp": "駅", "p": "で", "g": "estación", "gr": 0, "to": 2, "r": "¿dónde?"},
              {"jp": "会った", "c": "past", "g": "conocí", "gr": 0, "to": 3, "r": "describe"},
              {"jp": "子", "p": "が", "g": "chica", "to": 4, "r": "¿quién?"},
              {"jp": "帰っちゃった", "d": {
                "b": ["帰る", "volver"],
                "p": [
                  ["帰っ", "base", "volver", "Raíz", "帰る → 帰っ", "volver", "Raíz de **帰る**."],
                  ["ちゃった", "tone", "sin querer", "Lamento · pasado", "= てしまった", "**acabó** volviendo", "Lamento."]
                ]
              }}
            ]
          }]
        }"#;
        let g = parse_translation_graph(compact).unwrap();
        assert_eq!(g.version, 2);
        assert_eq!(g.translation, "La chica que conocí en la estación se fue sin querer.");
        assert_eq!(g.scene, "Explica a un amigo quién dejó el paraguas.");
        assert_eq!(g.bands.len(), 1);
        let band = &g.bands[0];
        assert_eq!(band.id, "1");
        assert_eq!(band.es, g.translation);
        assert_eq!(band.raw, "駅で会った子が帰っちゃった");
        assert_eq!(band.groups.len(), 1);
        assert_eq!(band.groups[0].kind, "desc");
        // Omitido
        assert!(band.chunks[0].omitted);
        assert_eq!(band.chunks[0].color, "voice");
        assert_eq!(band.chunks[0].arc_color.as_deref(), Some("voice"));
        // Partícula で inferida como desire + arc_color heredado
        assert_eq!(band.chunks[1].particle_color.as_deref(), Some("desire"));
        assert_eq!(band.chunks[1].arc_color.as_deref(), Some("desire"));
        // Partícula が inferida como voice + arc_color heredado
        assert_eq!(band.chunks[3].particle_color.as_deref(), Some("voice"));
        assert_eq!(band.chunks[3].arc_color.as_deref(), Some("voice"));
        // Núcleo final hidratado automáticamente con core=true y decomp completo
        assert!(band.chunks[4].core);
        let d = band.chunks[4].decomp.as_ref().unwrap();
        assert_eq!((d.base_jp.as_str(), d.base_es.as_str()), ("帰る", "volver"));
        assert_eq!(d.pieces.len(), 2);
        assert_eq!(d.pieces[1].hint, "= てしまった");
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
