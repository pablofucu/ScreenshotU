//! Prompts, esquema JSON v2 y utilidades puras de IA (Gemini con cascada automática + DeepSeek).
//! Solo lógica pura (sin red ni Tauri) para probarlo todo en `visor-core`. Las llamadas HTTP viven en `src/ai.rs`.
use super::phrases::{
    ChainPiece, CtxLine, Explanation, GraphBand, GraphChunk, GraphDecomp, GraphGroup, GraphPiece, TranslationGraph,
    GRAPH_REV,
};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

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
        "description": "Desglose Diseño A OBLIGATORIO en todo verbo conjugado o construcción gramatical con >=2 capas/piezas (pasado, ている/ていた, てくれる/あげる/てもらう, causativo, pasivo, potencial, negativo, condicional, んだ/のだ, わけじゃない, 気がする, ことにした, だろう, etc.). Mínimo 2 pieces; máximo 3 decomps en toda la caja (prioriza los 2-3 más ricos si hay más).",
        "required": ["base_jp", "base_es", "pieces"],
        "properties": {
            "base_jp": { "type": "STRING", "description": "Forma de diccionario o patrón base (ej. '言う', '作る', '怖い + なる', 'わけじゃない')." },
            "base_es": { "type": "STRING", "description": "Significado base en español (ej. 'decir', 'hacer', 'entrar miedo')." },
            "pieces": {
                "type": "ARRAY",
                "description": "Mínimo 2 piezas en orden de izquierda a derecha. La concatenación exacta de pieces[].jp debe igualar chunk.jp.",
                "items": piece_schema
            }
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
            "jp": { "type": "STRING", "description": "Texto japonés SIN repetir la partícula que pongas en 'particle'. Si tiene 'decomp', incluye TODA la cadena verbal/gramatical junta empezando por la raíz del verbo (igual a la suma exacta de pieces[].jp). Si omitted=true, palabra implícita (ej. '私は')." },
            "omitted": { "type": "BOOLEAN" },
            "omitted_es": { "type": "STRING", "nullable": true, "description": "Solo si omitted=true: etiqueta en español entre paréntesis, ej. '(Yo)', '(A mí)', '(Eso)'." },
            "particle": { "type": "STRING", "nullable": true, "description": "Partícula pegada al final de este sustantivo/bloque (ej. 'は','が','を','に','で','と','の','から'), o null. NUNCA la repitas en 'jp' ni crees un chunk cuya 'jp' sea solo la partícula." },
            "particle_color": { "type": "STRING", "nullable": true, "enum": particle_color_enum },
            "color": { "type": "STRING", "enum": color_enum },
            "gloss": { "type": "STRING", "nullable": true, "description": "Significado breve en español bajo el bloque (OBLIGATORIAMENTE null si tiene 'decomp' o si omitted=true)." },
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
            "chunks": { "type": "ARRAY", "description": "Piezas de la banda en orden japonés de izquierda a derecha (incluyendo omitidos clave). Mantén cada verbo conjugado junto con todos sus auxiliares y cierres en UN solo chunk.", "items": chunk_schema },
            "notes": { "type": "ARRAY", "description": "0-2 apuntes rápidos complementarios (o solo para frases sin verbos conjugados, como interjecciones). NUNCA uses notes para sustituir el 'decomp' de un verbo.", "items": { "type": "STRING" } }
        }
    });

    json!({
        "type": "OBJECT",
        "required": ["version", "translation", "scene", "bands"],
        "properties": {
            "version": { "type": "INTEGER", "description": "Siempre 2." },
            "translation": { "type": "STRING", "description": "Traducción natural completa al español de España." },
            "scene": { "type": "STRING", "description": "1-2 frases aclarando quién habla, a quién, referencias del contexto y tono emocional." },
            "bands": { "type": "ARRAY", "description": "1 banda si es una frase corta o media (<=7 bloques); 2-3 bandas si hay varias oraciones o una oración compuesta larga con varias cláusulas.", "items": band_schema }
        }
    })
}

/// Instrucciones del sistema con la guía definitiva de colores (8 colores, partículas, verbos Diseño A, arcos y bandas).
pub fn graph_system_prompt() -> &'static str {
    concat!(
        "Eres traductor y profesor visual de novelas visuales japonesas para hispanohablantes (español de España). ",
        "Devuelve ÚNICAMENTE un objeto JSON válido que siga el Schema v2 (version: 2) sin texto fuera del JSON.\n\n",
        "REGLAS ESTRICTAS DE COLORES (usa SIEMPRE estas 8 claves exactas):\n",
        "- base: palabra base/raíz neutra sin modificar (sustantivos, adverbios neutros, raíz verbal inicial).\n",
        "- voice: tema/sujeto (は, が, って, も, なんて), elementos omitidos, poder hacer (言え), obligar/hacer hacer (させ/せ), pasiva/te afecta (られ), volverse (なる/なっ), favores (てくれる/くれた/てあげる/てもらう).\n",
        "- voice2: SOLO para la 2.ª pieza voice encadenada inmediatamente tras otra voice (ej. させ [voice] + られ [voice2]).\n",
        "- desire: lugar/modo/tiempo/posesión/comparación (で, に estático/temporal, から/まで, の, より), cláusulas descriptivas, deseo/intención (たい/たく, ようとする), estado en curso (ている/てる/ていた/てた), apariencia/sensación (そう/みたい/らしい/気がする/つもり/はず), adjetivos descriptivos.\n",
        "- neg: EXCLUSIVAMENTE negación y prohibición (ない, なかった [No · pasado], じゃない, ん/ぬ, ず, ちゃダメ, てはいけない). Si hay negación+pasado (なかった), SIEMPRE en una sola pieza 'neg' (nunca lo dividas en なかっ + た). En cambio, たく (desire) va SEPARADO de なかった (neg).\n",
        "- past: objetivo/destinatario (を, に persona/objetivo/resultado, へ, と compañía/cita) y pasado afirmativo / recorrido temporal (た, だった, てきた, ていく, ておく/とく).\n",
        "- tone: causa, contraste, condición, obligación, explicación y lamento/involuntario (けど, のに, から/ので, せいで, おかげで, たら/ば/れば/なら, ても, ながら, んだ/のだ/んだけど, てしまった/ちゃった/ちゃって SIEMPRE tone, なきゃ, だろう/でしょう).\n",
        "- focus: límite, énfasis y cierres de diálogo (だけ, しか, ばかり, さえ/すら, こそ, よ, ね, よね, ぞ, ぜ, わ, さ, なぁ, かな, かも).\n\n",
        "REGLAS DE ESTRUCTURA Y DESGLOSE DE VERBOS (CRÍTICO):\n",
        "1. Bandas: usa 1 banda para frases cortas/medias (hasta ~7 bloques). Divide en 2-3 bandas ('1','2','3' para frases separadas o 'A','B' para cláusulas de una misma oración larga con coma como …た後、…, …んだけど、…, …させて、… o >8 bloques) para leer sin scroll horizontal. ",
        "kind: main (principal/narración), contrast (aclaración/contraste/causa/condición), result (consecuencia), thought (remate/pensamiento/monólogo), question (pregunta/duda), intense (exclamación/enfado/orden).\n",
        "2. Partículas NUNCA duplicadas ni sueltas: pega cada partícula en el campo 'particle' del sustantivo o bloque al que acompaña y QUÍTALA de 'jp'. ",
        "CORRECTO: {\"jp\":\"駅\",\"particle\":\"で\",\"particle_color\":\"desire\"}. PROHIBIDO: {\"jp\":\"駅で\",\"particle\":\"で\"} ni un chunk suelto {\"jp\":\"と\",\"particle\":\"と\"}. Nunca devuelvas chunks vacíos (jp=\"\" con omitted=false).\n",
        "3. Verbos y construcciones SIEMPRE unidos en UN solo chunk empezando por la raíz del verbo: NUNCA separes un verbo de sus auxiliares, negaciones o cierres en chunks distintos ",
        "(PROHIBIDO separar 言え + なかった + んだよね o separar 食べ de させられたくなかったんだ; pon TODO junto en UN chunk con decomp). ",
        "No metas adverbios independientes (como ちょっと, 急に) dentro del decomp.\n",
        "4. Desglose Diseño A (decomp) OBLIGATORIO: SIEMPRE que haya verbos conjugados o construcciones gramaticales de >=2 capas/piezas en la caja, DEBES incluir 'decomp' con pieces.length >= 2 ",
        "(hasta un máximo de 3 decomps en toda la caja; si hay más de 3, elige los 2-3 más ricos o principales, priorizando siempre el verbo núcleo de cada banda). ",
        "Incluso en una frase simple con un único verbo (ej. 出た = 出+た, していた = し+て+いた, 作ってくれた = 作っ+てくれ+た, はだけさせて = はだけ+させ+て, なんだろう = な+ん+だろう, わけじゃない = わけ+じゃない, ことにした = こと+に+した), descompón el verbo principal con sus capas y colores. ",
        "NUNCA dejes todos los chunks con decomp=null si hay un verbo conjugado, ni sustituyas decomp por notes[]. NUNCA devuelvas un decomp de 1 sola pieza.\n",
        "5. Calidad de pieces[] en decomp: la concatenación EXACTA de pieces[].jp debe igualar chunk.jp SIN omitir ningún carácter ni partícula interna (ej. 気がする = 気 + がする, nunca 気 + する) y gloss=null. ",
        "Separa cada capa morfológica que aporte significado o color (raíz base + voz voice/voice2 + deseo/estado desire + negación neg + pasado past + tono tone + cierre focus). ",
        "En piece.es escribe el sentido acumulado en español rodeando con **...** EXACTAMENTE las palabras recién añadidas en ese paso. ",
        "Sin jerga filológica: explicaciones prácticas de 1 línea en piece.why con japonés en **negrita**.\n",
        "6. Omitidos (elipsis): añade un chunk con omitted=true, color='voice', arc_color='voice', gloss=null, omitted_es='(Yo)'/'(A mí)'/'(Eso)' cuando falte un sujeto u objeto clave.\n",
        "7. Grupos (groups): agrupa cláusulas relativas ('desc'), bloques de contraste/causa ('contrast') o citas ('quote'). Los chunks de un mismo grupo deben ir contiguos.\n",
        "8. Arcos kakari-uke: cada chunk (salvo el core final, que lleva target=null, rel=null, arc_color=null) apunta mediante target al id de otro chunk de SU MISMA banda. ",
        "arc_color hereda el color de la partícula o pieza desde la que nace (o 'neg' si modifica a una negación, 'base' si es enlace neutro). rel debe ser una pregunta/pista corta ('¿cuándo?', '¿a quién?', 'pero…').\n",
        "9. notes[]: 0-2 apuntes breves solo como complemento opcional (o para frases puramente nominales/interjecciones sin verbos conjugados).\n\n",
        "EJEMPLO DE REFERENCIA (sigue exactamente esta cohesión de chunks, partículas limpias y decomp con colores):\n",
        "Entrada: [美咲] 昨日駅で会った先輩に、本当のことを言えなかったんだよね。\n",
        "{\"version\":2,\"translation\":\"Al senpai con el que me encontré ayer en la estación no pude decirle la verdad, ¿sabes?\",",
        "\"scene\":\"美咲 confiesa apenada que se bloqueó delante del senpai.\",",
        "\"bands\":[{\"id\":\"1\",\"kind\":\"main\",\"role\":\"Idea central\",",
        "\"raw\":\"昨日駅で会った先輩に、本当のことを言えなかったんだよね。\",",
        "\"es\":\"Al senpai con el que me encontré ayer en la estación no pude decirle la verdad, ¿sabes?\",",
        "\"groups\":[{\"id\":0,\"kind\":\"desc\",\"label\":\"Describe a 先輩\"}],\"chunks\":[",
        "{\"id\":0,\"jp\":\"私は\",\"omitted\":true,\"omitted_es\":\"(Yo)\",\"particle\":null,\"particle_color\":null,\"color\":\"voice\",\"gloss\":null,\"explain\":null,\"group\":null,\"target\":6,\"rel\":\"¿quién?\",\"arc_color\":\"voice\",\"core\":false,\"decomp\":null},",
        "{\"id\":1,\"jp\":\"昨日\",\"omitted\":false,\"omitted_es\":null,\"particle\":null,\"particle_color\":null,\"color\":\"base\",\"gloss\":\"ayer\",\"explain\":null,\"group\":0,\"target\":3,\"rel\":\"¿cuándo?\",\"arc_color\":\"desire\",\"core\":false,\"decomp\":null},",
        "{\"id\":2,\"jp\":\"駅\",\"omitted\":false,\"omitted_es\":null,\"particle\":\"で\",\"particle_color\":\"desire\",\"color\":\"base\",\"gloss\":\"en la estación\",\"explain\":\"で = dónde\",\"group\":0,\"target\":3,\"rel\":\"¿dónde?\",\"arc_color\":\"desire\",\"core\":false,\"decomp\":null},",
        "{\"id\":3,\"jp\":\"会った\",\"omitted\":false,\"omitted_es\":null,\"particle\":null,\"particle_color\":null,\"color\":\"past\",\"gloss\":\"me encontré\",\"explain\":null,\"group\":0,\"target\":4,\"rel\":\"¿qué senpai?\",\"arc_color\":\"desire\",\"core\":false,\"decomp\":null},",
        "{\"id\":4,\"jp\":\"先輩\",\"omitted\":false,\"omitted_es\":null,\"particle\":\"に\",\"particle_color\":\"past\",\"color\":\"base\",\"gloss\":\"al senpai\",\"explain\":\"に = a quién\",\"group\":null,\"target\":6,\"rel\":\"¿a quién?\",\"arc_color\":\"past\",\"core\":false,\"decomp\":null},",
        "{\"id\":5,\"jp\":\"本当のこと\",\"omitted\":false,\"omitted_es\":null,\"particle\":\"を\",\"particle_color\":\"past\",\"color\":\"base\",\"gloss\":\"la verdad\",\"explain\":\"を = el qué\",\"group\":null,\"target\":6,\"rel\":\"¿el qué?\",\"arc_color\":\"past\",\"core\":false,\"decomp\":null},",
        "{\"id\":6,\"jp\":\"言えなかったんだよね\",\"omitted\":false,\"omitted_es\":null,\"particle\":null,\"particle_color\":null,\"color\":\"base\",\"gloss\":null,\"explain\":null,\"group\":null,\"target\":null,\"rel\":null,\"arc_color\":null,\"core\":true,\"decomp\":{\"base_jp\":\"言う\",\"base_es\":\"decir\",\"pieces\":[",
        "{\"jp\":\"言え\",\"color\":\"voice\",\"mini\":\"poder\",\"kind\":\"Poder hacer\",\"hint\":\"言う → 言え\",\"es\":\"**poder** decir\",\"why\":\"En verbos en **-u**, pasar a **-e** añade «poder hacer».\"},",
        "{\"jp\":\"なかった\",\"color\":\"neg\",\"mini\":\"no pude\",\"kind\":\"No · pasado\",\"hint\":\"niega en pasado\",\"es\":\"**no pude** decir\",\"why\":\"Pasado negativo de **ない**: niega la capacidad anterior.\"},",
        "{\"jp\":\"んだ\",\"color\":\"tone\",\"mini\":\"es que…\",\"kind\":\"Desahogo\",\"hint\":\"tono confesión\",\"es\":\"**es que** no pude decirle…\",\"why\":\"Versión hablada de **のだ**: suena a explicación personal.\"},",
        "{\"jp\":\"よね\",\"color\":\"focus\",\"mini\":\"¿sabes?\",\"kind\":\"Empatía\",\"hint\":\"complicidad\",\"es\":\"es que no pude decirle, **¿sabes?**\",\"why\":\"Junta **よ + ね** para buscar que el otro te entienda.\"}",
        "]}}],\"notes\":[]}]}"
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
            "temperature": 0.25,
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
        "temperature": 0.25,
        "max_tokens": 6144,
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

/// Sanea los chunks de una banda para corregir fallos frecuentes de los LLMs:
/// - Desgloses de 1 sola pieza (sin flechas de transformación) convertidos a bloque normal conservando color y glosa.
/// - Partículas repetidas al final de `jp` (`うみちゃんは` + `は` → `うみちゃん` + `は`).
/// - Chunks sueltos cuya `jp` es igual a `particle` (`と` + `と`, `の` + `の`, `を` + `を`): se fusionan en el bloque anterior si es posible o se limpia la duplicación.
/// - Chunks vacíos (`jp == ""` con `omitted == false`) eliminados.
/// - Arcos (`target`) remapeados tras fusiones y limpiados si apuntan a un ID inexistente o a sí mismos.
fn sanitize_band_chunks(raw_chunks: Vec<GraphChunk>) -> Vec<GraphChunk> {
    let mut out: Vec<GraphChunk> = Vec::with_capacity(raw_chunks.len());
    let mut remap: HashMap<i32, i32> = HashMap::new();

    for mut ch in raw_chunks {
        // 1. Limpiar `decomp`: exige >= 2 piezas no vacías; sincroniza `jp` con la concatenación exacta.
        if let Some(mut d) = ch.decomp.take() {
            d.pieces.retain(|p| !p.jp.trim().is_empty());
            if d.pieces.len() >= 2 {
                let joined: String = d.pieces.iter().map(|p| p.jp.as_str()).collect();
                if !joined.is_empty() {
                    ch.jp = joined;
                }
                ch.gloss = None;
                // Si la partícula ya está incluida en la última pieza de `decomp`, no la duplicamos fuera.
                if let Some(p) = ch.particle.as_deref() {
                    if !p.is_empty() && ch.jp.ends_with(p) {
                        ch.particle = None;
                        ch.particle_color = None;
                    }
                }
                ch.decomp = Some(d);
            } else if let Some(only) = d.pieces.into_iter().next() {
                // Un decomp de 1 sola pieza no aporta flujo paso a paso: convertir a bloque normal limpio.
                if ch.jp.is_empty() {
                    ch.jp = only.jp;
                }
                if ch.color == "base" && only.color != "base" {
                    ch.color = only.color;
                }
                if ch.gloss.is_none() {
                    let clean_es = only.es.replace("**", "").trim().to_string();
                    let g = if !clean_es.is_empty() { clean_es } else { only.mini };
                    if !g.is_empty() {
                        ch.gloss = Some(g);
                    }
                }
            }
        }

        // 2. Descartar bloques no omitidos completamente vacíos.
        if !ch.omitted && ch.jp.is_empty() && ch.decomp.is_none() && ch.particle.is_none() {
            continue;
        }

        // 3. Partículas duplicadas en `jp` o en chunks sueltos (`と`+`と`, `うみちゃんは`+`は`).
        if !ch.omitted && ch.decomp.is_none() {
            if let Some(p) = ch.particle.clone().filter(|p| !p.is_empty()) {
                if ch.jp == p {
                    let can_merge = out.last().is_some_and(|prev| {
                        !prev.omitted
                            && prev.particle.is_none()
                            && prev.decomp.is_none()
                            && prev.group == ch.group
                            && !prev.jp.is_empty()
                    });
                    if can_merge {
                        let prev = out.last_mut().unwrap();
                        let prev_id = prev.id;
                        prev.particle = Some(p.clone());
                        prev.particle_color = ch
                            .particle_color
                            .clone()
                            .or_else(|| Some(infer_particle_color(&p).into()));
                        if prev.target == Some(ch.id) || (prev.target.is_none() && ch.target.is_some()) {
                            prev.target = ch.target;
                            if ch.rel.is_some() {
                                prev.rel = ch.rel.clone();
                            }
                            prev.arc_color = ch.arc_color.clone().or_else(|| prev.particle_color.clone());
                        }
                        if prev.explain.is_none() && ch.explain.is_some() {
                            prev.explain = ch.explain.clone();
                        }
                        if ch.core {
                            prev.core = true;
                        }
                        remap.insert(ch.id, prev_id);
                        continue;
                    } else {
                        // No se puede fusionar: dejar la partícula una sola vez sin repetirla en la pastilla.
                        if ch.color == "base" {
                            if let Some(pc) = ch.particle_color.as_deref() {
                                ch.color = pc.to_string();
                            }
                        }
                        ch.particle = None;
                        ch.particle_color = None;
                    }
                } else if let Some(stripped) = ch.jp.strip_suffix(&p) {
                    if !stripped.is_empty() {
                        ch.jp = stripped.to_string();
                    }
                }
            }
        }

        out.push(ch);
    }

    // 4. Remapear y validar arcos (`target`).
    let valid_ids: HashSet<i32> = out.iter().map(|c| c.id).collect();
    for ch in &mut out {
        if let Some(t) = ch.target {
            let resolved = remap.get(&t).copied().unwrap_or(t);
            if resolved == ch.id || !valid_ids.contains(&resolved) {
                ch.target = None;
                ch.rel = None;
                ch.arc_color = None;
            } else {
                ch.target = Some(resolved);
            }
        }
    }

    out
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

        let chunks: Vec<GraphChunk> = b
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

        let mut chunks = sanitize_band_chunks(chunks);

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
        rev: Some(GRAPH_REV),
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
        assert_eq!(b["generationConfig"]["maxOutputTokens"], 8192);
        assert!(b["generationConfig"].get("thinkingConfig").is_none());
        assert!(b["generationConfig"]["responseSchema"]["properties"]["bands"].is_object());
        // `version` no debe llevar `enum` entero en OpenAPI Gemini
        assert!(b["generationConfig"]["responseSchema"]["properties"]["version"].get("enum").is_none());
        let user = b["contents"][0]["parts"][0]["text"].as_str().unwrap();
        assert!(user.contains("[美雪] ねえ、起きてる？"));
        assert!(user.contains("[美咲] 言えなかったんだよね。"));

        // DeepSeek pide el Schema v2 completo en modo síncrono con ejemplo de referencia y margen amplio de salida
        let ds = deepseek_graph_body("deepseek-chat", &ctx(), Some("美咲"), "雪");
        assert_eq!(ds["stream"], false);
        assert_eq!(ds["max_tokens"], 6144);
        let ds_sys = ds["messages"][0]["content"].as_str().unwrap();
        assert!(ds_sys.contains("ESQUEMA JSON OBLIGATORIO"));
        assert!(ds_sys.contains("EJEMPLO DE REFERENCIA"));
        assert!(ds_sys.contains("言えなかったんだよね"));
    }

    #[test]
    fn parse_translation_graph_sanea_particulas_duplicadas_y_decomp_de_una_pieza() {
        let dirty = r#"{
          "version": 2,
          "translation": "Salí fuera con Umi-chan.",
          "scene": "Narración.",
          "bands": [{
            "id": "1",
            "kind": "main",
            "role": "Idea central",
            "raw": "うみちゃんと二人で外に出た。",
            "es": "Salí fuera con Umi-chan.",
            "groups": [],
            "chunks": [
              { "id": 1, "jp": "うみちゃん", "omitted": false, "omitted_es": null, "particle": null, "particle_color": null, "color": "base", "gloss": "Umi-chan", "explain": null, "group": null, "target": 2, "rel": null, "arc_color": null, "core": false, "decomp": null },
              { "id": 2, "jp": "と", "omitted": false, "omitted_es": null, "particle": "と", "particle_color": "past", "color": "past", "gloss": "con", "explain": "と = con", "group": null, "target": 6, "rel": "¿con quién?", "arc_color": "past", "core": false, "decomp": null },
              { "id": 3, "jp": "二人で", "omitted": false, "omitted_es": null, "particle": "で", "particle_color": "desire", "color": "base", "gloss": "los dos", "explain": null, "group": null, "target": 6, "rel": "¿cómo?", "arc_color": "desire", "core": false, "decomp": null },
              { "id": 4, "jp": "", "omitted": false, "omitted_es": null, "particle": null, "particle_color": null, "color": "voice", "gloss": null, "explain": null, "group": null, "target": null, "rel": null, "arc_color": null, "core": false, "decomp": null },
              { "id": 5, "jp": "外", "omitted": false, "omitted_es": null, "particle": "に", "particle_color": "past", "color": "base", "gloss": "fuera", "explain": null, "group": null, "target": 6, "rel": "¿a dónde?", "arc_color": "past", "core": false, "decomp": null },
              { "id": 6, "jp": "出た", "omitted": false, "omitted_es": null, "particle": null, "particle_color": null, "color": "base", "gloss": null, "explain": null, "group": null, "target": null, "rel": null, "arc_color": null, "core": true, "decomp": { "base_jp": "出る", "base_es": "salir", "pieces": [{ "jp": "出た", "color": "past", "mini": "salí", "kind": "Pasado", "hint": "", "es": "**salí**", "why": "" }] } }
            ],
            "notes": []
          }]
        }"#;
        let g = parse_translation_graph(dirty).unwrap();
        assert_eq!(g.rev, Some(GRAPH_REV));
        assert!(!g.needs_cache_refresh());
        let ch = &g.bands[0].chunks;
        // Se fusionó `と` en `うみちゃん` y se descartó el chunk vacío `id=4`
        assert_eq!(ch.len(), 4);
        assert_eq!(ch[0].jp, "うみちゃん");
        assert_eq!(ch[0].particle.as_deref(), Some("と"));
        assert_eq!(ch[0].target, Some(6));
        assert_eq!(ch[0].rel.as_deref(), Some("¿con quién?"));
        // Se quitó la `で` repetida de `二人で`
        assert_eq!(ch[1].jp, "二人");
        assert_eq!(ch[1].particle.as_deref(), Some("で"));
        // Un decomp de 1 sola pieza se convierte a chunk normal limpio con color y glosa
        assert!(ch[3].decomp.is_none());
        assert_eq!(ch[3].color, "past");
        assert_eq!(ch[3].gloss.as_deref(), Some("salí"));
    }

    #[test]
    fn needs_cache_refresh_detecta_graficos_viejos_sin_decomp_o_corruptos() {
        // Gráfico viejo sin decomp -> debe refrescarse
        let mut old_no_decomp = TranslationGraph {
            version: 2,
            translation: "Salí.".into(),
            scene: "Escena.".into(),
            bands: vec![GraphBand {
                id: "1".into(),
                chunks: vec![GraphChunk { id: 0, jp: "出た".into(), core: true, ..Default::default() }],
                ..Default::default()
            }],
            model: Some("deepseek-chat".into()),
            rev: None,
        };
        assert!(old_no_decomp.needs_cache_refresh());
        // Si ya está en la revisión actual (ej. interjección pura), no vuelve a pedirlo
        old_no_decomp.rev = Some(GRAPH_REV);
        assert!(!old_no_decomp.needs_cache_refresh());

        // Gráfico viejo con decomp válido (>=2 piezas) y sin defectos -> conserva caché
        let old_good = TranslationGraph {
            version: 2,
            translation: "No pude.".into(),
            scene: "Escena.".into(),
            bands: vec![GraphBand {
                id: "1".into(),
                chunks: vec![GraphChunk {
                    id: 0,
                    jp: "言えなかった".into(),
                    core: true,
                    decomp: Some(GraphDecomp {
                        base_jp: "言う".into(),
                        base_es: "decir".into(),
                        pieces: vec![
                            GraphPiece { jp: "言え".into(), color: "voice".into(), ..Default::default() },
                            GraphPiece { jp: "なかった".into(), color: "neg".into(), ..Default::default() },
                        ],
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            model: Some("deepseek-chat".into()),
            rev: None,
        };
        assert!(!old_good.needs_cache_refresh());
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
