//! Prompts, esquema JSON v2 y utilidades puras de IA (Gemini con cascada automática + DeepSeek).
//! Solo lógica pura (sin red ni Tauri) para probarlo todo en `visor-core`. Las llamadas HTTP viven en `src/ai.rs`.
use super::phrases::{
    ChainPiece, CtxLine, Explanation, GraphBand, GraphChunk, GraphDecomp, GraphGroup, GraphPiece, TranslationGraph,
    GRAPH_REV,
};
use super::{GrammarHit, Tok};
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
        "description": "Desglose Diseño A OBLIGATORIO en todo verbo conjugado o construcción gramatical con >=2 capas/piezas (pasado, ている/ていた, てくれる/あげる/てもらう, てくる/てきた, causativo, pasivo, potencial, negativo, deseo たい/たかった, condicional, んだ/のだ, わけじゃない, 気がする, ことにした, たらいい, だけじゃなくて, でもある, 〜きる/きれない, ざるを得ない, に違いない, だろう, etc.). Mínimo 2 pieces; máximo 4 decomps en toda la caja (prioriza los 2-4 más ricos si hay más). NUNCA incluyas sustantivos/partículas de objeto ni adverbios previos dentro del decomp.",
        "required": ["base_jp", "base_es", "pieces"],
        "properties": {
            "base_jp": { "type": "STRING", "description": "Forma de diccionario o patrón base SIN conjugar (ej. '言う', '鳴く', '置く', '並び替える', 'たどりつく'). NUNCA copies aquí la forma ya conjugada." },
            "base_es": { "type": "STRING", "description": "Significado base en infinitivo en español (ej. 'decir', 'cantar', 'dejar', 'reordenar', 'llegar')." },
            "pieces": {
                "type": "ARRAY",
                "description": "Mínimo 2 piezas semánticas en orden de izquierda a derecha. La concatenación exacta de pieces[].jp DEBE igualar chunk.jp. NUNCA separes una vocal de conjugación (分か+ら, 鳴+い), NUNCA separes て+いた/て+いる ni た+かった.",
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
            "id": { "type": "INTEGER", "description": "Índice secuencial empezando SIEMPRE en 0 (0, 1, 2, ...)." },
            "jp": { "type": "STRING", "description": "Texto japonés SIN repetir la partícula que pongas en 'particle'. Si tiene 'decomp', incluye SOLO la cadena verbal/gramatical con sus cierres finales (igual a la suma exacta de pieces[].jp, SIN adverbios ni objetos previos). Si omitted=true, palabra implícita (ej. '私は')." },
            "omitted": { "type": "BOOLEAN" },
            "omitted_es": { "type": "STRING", "nullable": true, "description": "Solo si omitted=true: etiqueta en español entre paréntesis, ej. '(Yo)', '(A mí)', '(Eso)'." },
            "particle": { "type": "STRING", "nullable": true, "description": "Partícula pegada al final de este sustantivo/bloque (ej. 'は','が','を','に','で','と','の','から'), o null. NUNCA la repitas en 'jp' ni crees un chunk cuya 'jp' sea solo la partícula ni un chunk final suelto para 'よ'/'ね'/'よね'." },
            "particle_color": { "type": "STRING", "nullable": true, "enum": particle_color_enum },
            "color": { "type": "STRING", "enum": color_enum, "description": "En sustantivos/pronombres normales con partícula, usa SIEMPRE 'base' (el color de función va en particle_color)." },
            "gloss": { "type": "STRING", "nullable": true, "description": "Significado breve en español bajo el bloque (OBLIGATORIAMENTE null si tiene 'decomp' o si omitted=true)." },
            "explain": { "type": "STRING", "nullable": true, "description": "Micro-pista opcional muy corta (ej. 'で = dónde', 'に = a quién', 'たら = al pasar')." },
            "group": { "type": "INTEGER", "nullable": true, "description": "ID de band.groups[] si pertenece a una caja envolvente." },
            "target": { "type": "INTEGER", "nullable": true, "description": "ID del chunk de esta misma banda al que modifica (null SOLO en el core final). NO encadenes 0→1→2→3: apunta al verbo/predicado que modifican." },
            "rel": { "type": "STRING", "nullable": true, "description": "Pregunta o relación humana sobre el arco (ej. '¿cuándo?', '¿a quién?', 'pero…')." },
            "arc_color": { "type": "STRING", "nullable": true, "enum": arc_color_enum },
            "core": { "type": "BOOLEAN", "description": "true SOLO en el predicado núcleo final de la banda (nunca en omitted=true ni en una partícula suelta como 'よ'). Siempre lleva target=null." },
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
            "notes": { "type": "ARRAY", "description": "1-3 apuntes prácticos claros para explicar estructuras gramaticales menos comunes, sufijos productivos o matices de partículas que no estén ya en un decomp (ej. がてら, がち, ぶり, なんて, にでも, について, ながら, ものの, ばかり, わりに, ほど). Formato: '**patrón** = significado práctico: cómo se forma y qué matiz aporta en esta frase'. Déjalo vacío solo si no hay ninguna estructura ni matiz digno de explicar.", "items": { "type": "STRING" } }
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
        "- base: palabra base/raíz neutra sin modificar (sustantivos, pronombres y adverbios neutros, raíz verbal inicial). En sustantivos normales con partícula (駅で, 頭を, 手が, 羽依里君の), el bloque lleva color='base' y el color gramatical va SOLO en particle_color.\n",
        "- voice: tema/sujeto (は, が, って, も, なんて), elementos omitidos, poder hacer (言え, たどりつけ, 割りきれ), obligar/hacer hacer (させ/せ), pasiva/te afecta (られ), volverse (なる/なっ), favores (てくれる/てくれた/てあげる/てもらう).\n",
        "- voice2: SOLO para la 2.ª pieza voice encadenada inmediatamente tras otra voice (ej. させ [voice] + られ [voice2]).\n",
        "- desire: lugar/modo/tiempo/posesión/comparación (で, に estático/temporal, から/まで, の, より), cláusulas descriptivas, deseo/intención (たい/たく/たかった, ようとする), estado en curso presente (ている/てる/ていて), apariencia/sensación (そう/みたい/らしい/気がする/つもり/はず), adjetivos descriptivos.\n",
        "- neg: EXCLUSIVAMENTE negación y prohibición (ない, なかった [No · pasado], じゃない, じゃなかった, ん/ぬ, ず, ちゃダメ, てはいけない). Si hay negación+pasado (なかった), SIEMPRE en una sola pieza 'neg' (nunca なかっ + た). En cambio, たく (desire) va SEPARADO de なかった (neg).\n",
        "- past: objetivo/destinatario (を, に persona/objetivo/resultado, へ, と compañía/cita) y pasado afirmativo / recorrido temporal / estado pasado (た, だった, ていた/てた, てき/てきた, ていく, ておく/とく).\n",
        "- tone: causa, contraste, condición, obligación, explicación y lamento/involuntario (けど, のに, から/ので, と condicional tras verbo/ない, せいで, おかげで, たら/ば/れば/なら, ても, ながら, んだ/のだ/んだけど, てしまった/ちゃった/ちゃって SIEMPRE tone, なきゃ, だろう/でしょう).\n",
        "- focus: límite, énfasis y cierres de diálogo (だけ, しか, ばかり, さえ/すら, こそ, よ, ね, よね, ぞ, ぜ, わ, さ, なぁ, かな, かも, のか).\n\n",
        "REGLAS DE ESTRUCTURA Y DESGLOSE DE VERBOS (CRÍTICO):\n",
        "1. Bandas: usa 1 banda para frases cortas/medias (hasta ~7 bloques). Divide en 2-3 bandas ('1','2','3' para frases separadas o 'A','B' para cláusulas de una misma oración larga con coma como …た後、…, …んだけど、…, …させて、… o >8 bloques) para leer sin scroll horizontal. ",
        "kind: main (principal/narración), contrast (aclaración/contraste/causa/condición), result (consecuencia), thought (remate/pensamiento/monólogo), question (pregunta/duda), intense (exclamación/enfado/orden).\n",
        "2. Partículas NUNCA duplicadas ni sueltas: pega cada partícula en el campo 'particle' del sustantivo o bloque al que acompaña y QUÍTALA de 'jp'. ",
        "CORRECTO: {\"jp\":\"駅\",\"particle\":\"で\",\"particle_color\":\"desire\",\"color\":\"base\"}. PROHIBIDO: {\"jp\":\"駅で\",\"particle\":\"で\"}, un chunk suelto {\"jp\":\"と\",\"particle\":\"と\"} ni un chunk final suelto {\"jp\":\"よ\",\"core\":true}. Las partículas de cierre (よ, ね, よね, かな, かも, んだ, んだよ, のか) y conjunciones verbales (と condicional tras ない, けど, のに, から) van PEGADAS al final del verbo/predicado (como última pieza de su decomp o como particle si no hay decomp). Nunca devuelvas chunks vacíos (jp=\"\" con omitted=false).\n",
        "3. Frontera EXACTA del verbo (PROHIBIDO meter palabras previas ni separar auxiliares): pon TODO el verbo conjugado con sus auxiliares, negaciones y cierres en UN solo chunk con decomp (ej. 言えなかったんだよね, 置いてきたかったんだ, たどりつけないよ, 乗らないと, 並び替えられていた). ",
        "PERO NUNCA metas sustantivos, partículas de objeto ni adverbios previos dentro del chunk/decomp del verbo: PROHIBIDO meter 綺麗に, 顔を, 外に, 腕まくりを, 他人のふりを dentro del decomp (van en chunks propios apuntando al verbo).\n",
        "4. Desglose Diseño A (decomp) OBLIGATORIO: SIEMPRE que haya verbos conjugados o construcciones gramaticales de >=2 capas/piezas, DEBES incluir 'decomp' con pieces.length >= 2 ",
        "(hasta un máximo de 4 decomps en toda la caja; prioriza siempre el verbo núcleo de cada banda y los verbos o construcciones más ricos: 〜きる/きれない, わけじゃない, 気がする, ことにした, たらいい, だけじゃなくて, でもあった, ざるを得ない, に違いない, なんだろう, etc.). ",
        "base_jp DEBE ser la forma de diccionario o patrón base sin conjugar (ej. '鳴く', '置く', '分かる', '並び替える', 'たどりつく', '割りきる', 'わけじゃない', 'ことにする'), NUNCA la palabra ya conjugada. ",
        "NUNCA dejes todos los chunks con decomp=null si hay un verbo conjugado, ni sustituyas decomp por notes[]. NUNCA devuelvas un decomp de 1 sola pieza.\n",
        "5. REGLAS DE ORO PARA CORTAR pieces[] EN VERBOS (LÉELAS CON CUIDADO):\n",
        "   a) Raíz con su cambio fonético/onbin intacto (PROHIBIDO crear pasos vacíos de 1 kana): ",
        "CORRECTO: 分から [base] + なかった [neg] (PROHIBIDO 分か + ら + なかった); 鳴い [base] + ていた [past] (PROHIBIDO 鳴 + い + て + いた); 乗ら [base] + ない [neg] + と [tone] (PROHIBIDO 乗 + らない).\n",
        "   b) Unidades compuestas INDIVISIBLES (NUNCA trocees un auxiliar en piezas sin sentido propio): ",
        "ている/てる = 1 pieza (desire); ていた/てた = 1 pieza (past, 'estaba …-ando', PROHIBIDO て + いた); ",
        "てき/てきた = 1 pieza (past, 'y venir / ir haciéndose', PROHIBIDO て + き); てくれ/てくれた = 1 pieza (voice, 'por mí', PROHIBIDO て + くれ); ",
        "てしまった/ちゃった/ちゃって = 1 pieza (tone, 'sin querer', PROHIBIDO て + しまった); なかった = 1 pieza (neg); ",
        "たかった (pasado de たい, 'quería') = 1 pieza (desire, kind 'Deseo · pasado', hint 'たい → たかった'): PROHIBIDÍSIMO dividirlo en た (pasado) + かった (deseo) porque た es la raíz de たい y かった es el pasado. (En cambio たくなかった sí se corta en たく [desire] + なかった [neg].)\n",
        "   c) NO fusiones dos capas distintas en una pieza: potencial + negativo SIEMPRE separados — ",
        "たどりつけないよ = たどりつけ [voice: poder llegar, hint 'たどりつく → たどりつけ'] + ない [neg: no poder] + よ [focus: cierre] (PROHIBIDO たどりつ + けない); ",
        "忘れられない = 忘れ [base] + られ [voice: poder] + ない [neg: no]; 割りきれない = 割りきれ [voice: poder resolver] + ない [neg: no].\n",
        "   d) Concatenación EXACTA: la suma de pieces[].jp DEBE igualar chunk.jp carácter a carácter, con gloss=null.\n",
        "   e) piece.es acumulado con dif real: conserva el sentido del paso anterior y rodea con **...** ÚNICAMENTE las palabras recién añadidas (sin borrar el verbo ni poner toda la frase en negrita). ",
        "Sin jerga filológica: piece.why en 1 línea práctica con japonés en **negrita**.\n",
        "6. Omitidos (elipsis): añade un chunk con omitted=true, color='voice', arc_color='voice', gloss=null, core=false, omitted_es='(Yo)'/'(A mí)'/'(Eso)' cuando falte un sujeto u objeto clave. Un chunk omitted=true NUNCA puede llevar core=true.\n",
        "7. Grupos (groups): agrupa cláusulas relativas ('desc'), bloques de contraste/causa ('contrast') o citas ('quote'). Los chunks de un mismo grupo deben ir contiguos.\n",
        "8. Arcos kakari-uke REALES (IDs desde 0): numera chunks 0, 1, 2… en cada banda. Solo el verbo/predicado núcleo final lleva core=true (y SIEMPRE target=null, rel=null, arc_color=null). ",
        "PROHIBIDO encadenar 0→1→2→3→4 al chunk vecino: los sujetos (は/が), objetos (を), lugares/modos (で/に) y adverbios apuntan directamente al verbo/predicado que modifican (normalmente el core). ",
        "arc_color hereda el color de la partícula o pieza desde la que nace (o 'neg' si modifica a una negación, 'base' si es enlace neutro). rel debe ser una pregunta/pista corta ('¿cuándo?', '¿a quién?', 'pero…').\n",
        "9. Estructuras gramaticales menos comunes y matices (notes[]): SIEMPRE que aparezca una construcción, sufijo o combinación de partículas poco habitual o con matiz importante que no tenga su propio decomp ",
        "(ej. 〜がてら, 〜がち, 〜ぶり, 〜なんて, 〜にでも, 〜について, 〜にとって, 〜ながら, 〜ものの, 〜っぽい, 〜っぱなし, 〜ばかり, 〜しか〜ない, 〜ほど, 〜わりに, 〜という, 〜わけではない, 〜かねない, 〜ざるを得ない), ",
        "añade 1-3 notas claras y útiles en notes[] con el formato: '**patrón** = significado natural: cómo se forma y qué matiz exacto aporta en esta frase'. ",
        "Evita glosas vagas de 2 palabras: explica el matiz real para que un estudiante entienda por qué el personaje usa esa estructura y no otra más simple.\n\n",
        "EJEMPLO DE REFERENCIA 1 (potencial + negativo pasado + tono + cierre):\n",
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
        "]}}],\"notes\":[]}]}\n\n",
        "EJEMPLO 2 (adverbio fuera del verbo + pasiva + ていた unido; y てき + たかった unido):\n",
        "Entrada: [narración] 都会に置いてきたかったんだ。\n",
        "{\"version\":2,\"translation\":\"Quería dejarlo en la ciudad.\",",
        "\"scene\":\"La narradora confiesa en tono íntimo por qué dejó atrás su pasado.\",",
        "\"bands\":[{\"id\":\"1\",\"kind\":\"thought\",\"role\":\"Idea central\",",
        "\"raw\":\"都会に置いてきたかったんだ。\",",
        "\"es\":\"Quería dejarlo en la ciudad.\",",
        "\"groups\":[],\"chunks\":[",
        "{\"id\":0,\"jp\":\"私は\",\"omitted\":true,\"omitted_es\":\"(Yo)\",\"particle\":null,\"particle_color\":null,\"color\":\"voice\",\"gloss\":null,\"explain\":null,\"group\":null,\"target\":2,\"rel\":\"¿quién?\",\"arc_color\":\"voice\",\"core\":false,\"decomp\":null},",
        "{\"id\":1,\"jp\":\"都会\",\"omitted\":false,\"omitted_es\":null,\"particle\":\"に\",\"particle_color\":\"desire\",\"color\":\"base\",\"gloss\":\"en la ciudad\",\"explain\":\"に = dónde queda\",\"group\":null,\"target\":2,\"rel\":\"¿dónde?\",\"arc_color\":\"desire\",\"core\":false,\"decomp\":null},",
        "{\"id\":2,\"jp\":\"置いてきたかったんだ\",\"omitted\":false,\"omitted_es\":null,\"particle\":null,\"particle_color\":null,\"color\":\"base\",\"gloss\":null,\"explain\":null,\"group\":null,\"target\":null,\"rel\":null,\"arc_color\":null,\"core\":true,\"decomp\":{\"base_jp\":\"置く\",\"base_es\":\"dejar\",\"pieces\":[",
        "{\"jp\":\"置い\",\"color\":\"base\",\"mini\":\"dejar\",\"kind\":\"Base\",\"hint\":\"置く → 置い\",\"es\":\"**dejar**\",\"why\":\"Raíz de **置く** lista para enlazar.\"},",
        "{\"jp\":\"てき\",\"color\":\"past\",\"mini\":\"y venirme\",\"kind\":\"Dejar y venir\",\"hint\":\"de てくる\",\"es\":\"dejar **y venirme**\",\"why\":\"**てくる** añade el matiz de dejar algo atrás al venir aquí.\"},",
        "{\"jp\":\"たかった\",\"color\":\"desire\",\"mini\":\"quería\",\"kind\":\"Deseo · pasado\",\"hint\":\"たい → たかった\",\"es\":\"**quería** dejarlo y venirme\",\"why\":\"Pasado de **たい**: expresa un deseo que tenías entonces.\"},",
        "{\"jp\":\"んだ\",\"color\":\"tone\",\"mini\":\"es que…\",\"kind\":\"Confesión\",\"hint\":\"= のだ\",\"es\":\"**es que** quería dejarlo y venirme\",\"why\":\"**んだ** explica el motivo profundo de lo que acaba de contar.\"}",
        "]}}],\"notes\":[]}]}"
    )
}

fn tok_surface(t: &Tok) -> String {
    t.parts.iter().map(|(s, _)| s.as_str()).collect()
}

fn is_closing_particle(s: &str) -> bool {
    matches!(
        s,
        "よ" | "ね" | "よね" | "かな" | "かも" | "ぞ" | "ぜ" | "わ" | "さ" | "なぁ" | "なあ" | "っけ" | "ってば"
    )
}

fn is_verb_trailing_particle(s: &str) -> bool {
    is_closing_particle(s)
        || matches!(s, "か" | "けど" | "けれど" | "けれども" | "のに" | "ので" | "から" | "と" | "ても" | "でも" | "ながら")
}

/// Extrae pistas de verbos/predicados conjugados (superficie con sus cierres contiguos + forma de diccionario)
/// a partir de los tokens locales de Lindera para guiar a la IA en fronteras verbales y `base_jp`.
pub fn verb_hints_from_toks(toks: &[Tok]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut i = 0;
    while i < toks.len() {
        let t = &toks[i];
        let surf = tok_surface(t);
        let base = t.base.as_deref().unwrap_or("").trim();
        let is_conj_verb = (t.pos == "v" || t.pos == "a") && !base.is_empty() && surf != base;
        if is_conj_verb {
            let mut full = surf.clone();
            let mut j = i + 1;
            while j < toks.len() {
                let nxt = &toks[j];
                let ns = tok_surface(nxt);
                if nxt.pos == "aux" {
                    full.push_str(&ns);
                    j += 1;
                } else if (ns == "ん" || ns == "の")
                    && nxt.pos == "n"
                    && toks.get(j + 1).is_some_and(|after| {
                        let asurf = tok_surface(after);
                        after.pos == "aux" || matches!(asurf.as_str(), "か" | "よ" | "ね" | "よね" | "かな" | "かも")
                    })
                {
                    full.push_str(&ns);
                    j += 1;
                } else if nxt.pos == "p" && is_verb_trailing_particle(&ns) {
                    full.push_str(&ns);
                    j += 1;
                    // Tras conjunción de cláusula (と/けど/のに/から/ので/ながら) cortamos la cadena verbal.
                    if matches!(ns.as_str(), "と" | "けど" | "けれど" | "けれども" | "のに" | "ので" | "から" | "ながら") {
                        break;
                    }
                } else {
                    break;
                }
            }
            if seen.insert(full.clone()) {
                out.push((full, base.to_string()));
            }
            i = j;
            continue;
        }
        i += 1;
    }
    out
}

/// Extrae términos gramaticales detectados localmente (diccionario de gramática) para guiar explicaciones.
pub fn grammar_hints_from_hits(grammar: &[GrammarHit]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for g in grammar {
        let term = g.term.trim();
        if term.is_empty() || !seen.insert(term.to_string()) {
            continue;
        }
        let gloss = g
            .defs
            .first()
            .and_then(|d| d.senses.first())
            .and_then(|s| s.glosses.first())
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        out.push((term.to_string(), gloss));
    }
    out
}

fn graph_user_message(ctx: &[CtxLine], who: Option<&str>, text: &str, toks: &[Tok], grammar: &[GrammarHit]) -> String {
    let mut user = String::new();
    if !ctx.is_empty() {
        user.push_str("Contexto (frases anteriores de la novela):\n");
        user.push_str(&ctx_text(ctx));
        user.push_str("\n\n");
    }
    user.push_str("Caja de diálogo actual a analizar y traducir:\n");
    user.push_str(&line_text(who, text));
    let hints = verb_hints_from_toks(toks);
    if !hints.is_empty() {
        user.push_str(
            "\n\nVerbos/predicados conjugados detectados localmente (úsalos como referencia exacta de frontera verbal y base_jp sin meter sustantivos ni adverbios previos dentro del decomp; si el verbo está en potencial como たどりつける/割りきれる, pon el verbo original en base_jp y separa la capa potencial en color 'voice'):\n",
        );
        for (surf, base) in hints.iter().take(6) {
            user.push_str(&format!("- {surf} (base: {base})\n"));
        }
    }
    let ghints = grammar_hints_from_hits(grammar);
    if !ghints.is_empty() {
        user.push_str(
            "\nEstructuras gramaticales detectadas en la frase (asegúrate de explicar claramente las que aporten matiz en un decomp o en notes[]):\n",
        );
        for (term, gloss) in ghints.iter().take(6) {
            if gloss.is_empty() {
                user.push_str(&format!("- {term}\n"));
            } else {
                user.push_str(&format!("- {term} ({gloss})\n"));
            }
        }
    }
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
    gemini_graph_body_with_hints(ctx, who, text, &[], &[])
}

/// Igual que `gemini_graph_body`, añadiendo pistas morfológicas y gramaticales locales.
pub fn gemini_graph_body_with_hints(
    ctx: &[CtxLine],
    who: Option<&str>,
    text: &str,
    toks: &[Tok],
    grammar: &[GrammarHit],
) -> Value {
    json!({
        "systemInstruction": {
            "parts": [{ "text": graph_system_prompt() }]
        },
        "contents": [{
            "role": "user",
            "parts": [{ "text": graph_user_message(ctx, who, text, toks, grammar) }]
        }],
        "generationConfig": {
            "temperature": 0.2,
            "maxOutputTokens": 8192,
            "responseMimeType": "application/json",
            "responseSchema": graph_json_schema()
        }
    })
}

/// Cuerpo de petición para DeepSeek (API compatible con OpenAI, devolviendo el mismo Schema v2 en JSON).
pub fn deepseek_graph_body(model: &str, ctx: &[CtxLine], who: Option<&str>, text: &str) -> Value {
    deepseek_graph_body_with_hints(model, ctx, who, text, &[], &[])
}

/// Igual que `deepseek_graph_body`, añadiendo pistas morfológicas y gramaticales locales.
pub fn deepseek_graph_body_with_hints(
    model: &str,
    ctx: &[CtxLine],
    who: Option<&str>,
    text: &str,
    toks: &[Tok],
    grammar: &[GrammarHit],
) -> Value {
    let schema_str = serde_json::to_string(&graph_json_schema()).unwrap_or_default();
    let sys = format!("{}\n\nESQUEMA JSON OBLIGATORIO:\n{schema_str}", graph_system_prompt());
    json!({
        "model": model,
        "stream": false,
        "temperature": 0.2,
        "max_tokens": 6144,
        "response_format": { "type": "json_object" },
        "messages": [
            { "role": "system", "content": sys },
            { "role": "user", "content": graph_user_message(ctx, who, text, toks, grammar) }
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

/// Repara cortes morfológicos defectuosos dentro de `decomp.pieces` cometidos por los LLMs:
/// - Fusiona `て`/`で` + `いた`/`いる`/`いて` en `ていた`/`ている`/`ていて`.
/// - Fusiona `て` (base) + `き`/`きた`/`くれ`/`くれた`/`しまっ`/`しまった`.
/// - Corrige `た` + `かった` (pasado de `たい` partido al revés) en una única pieza `たかった` (`desire`).
/// - Fusiona `なかっ` + `た` en `なかった` (`neg`).
/// - Reabsorbe en la raíz (`pieces[0]`) un kana suelto de cambio fonético/onbin (`鳴+い+ていた`, `分か+ら+なかった`).
fn sanitize_decomp_pieces(base_jp: &str, mut pieces: Vec<GraphPiece>) -> Vec<GraphPiece> {
    pieces.retain(|p| !p.jp.trim().is_empty());
    if pieces.len() < 2 {
        return pieces;
    }

    // Pase 1: fusionar pares de auxiliares partidos (て+いた, て+き, た+かった, なかっ+た).
    let mut merged: Vec<GraphPiece> = Vec::with_capacity(pieces.len());
    let mut i = 0;
    while i < pieces.len() {
        if i > 0 && i + 1 < pieces.len() {
            let a = &pieces[i];
            let b = &pieces[i + 1];
            // て/で + いた/いる/いて -> ていた/ている/ていて
            if matches!(a.jp.as_str(), "て" | "で") && matches!(b.jp.as_str(), "いた" | "いる" | "いて") {
                let jp = format!("{}{}", a.jp, b.jp);
                let (color, mini, kind) = match b.jp.as_str() {
                    "いた" => ("past", "estaba", "En curso · pasado"),
                    "いて" => ("desire", "en curso", "En curso · y…"),
                    _ => ("desire", "en curso", "En curso"),
                };
                merged.push(GraphPiece {
                    jp,
                    color: color.into(),
                    mini: mini.into(),
                    kind: kind.into(),
                    hint: if !b.hint.is_empty() { b.hint.clone() } else { format!("= {} + {}", a.jp, b.jp) },
                    es: if !b.es.is_empty() { b.es.clone() } else { a.es.clone() },
                    why: if !b.why.is_empty() { b.why.clone() } else { a.why.clone() },
                });
                i += 2;
                continue;
            }
            // て/で (base) + き/きた/くれ/くれた/しまっ/しまった -> てき/てきた/てくれ/てくれた/てしまった
            if matches!(a.jp.as_str(), "て" | "で")
                && a.color == "base"
                && matches!(b.jp.as_str(), "き" | "きた" | "くれ" | "くれた" | "しまっ" | "しまった")
            {
                let mut p = b.clone();
                p.jp = format!("{}{}", a.jp, b.jp);
                merged.push(p);
                i += 2;
                continue;
            }
            // た + かった -> たかった (deseo en pasado: たい -> たかった)
            if a.jp == "た" && b.jp == "かった" {
                merged.push(GraphPiece {
                    jp: "たかった".into(),
                    color: "desire".into(),
                    mini: if !b.mini.is_empty() { b.mini.clone() } else { "quería".into() },
                    kind: "Deseo · pasado".into(),
                    hint: "たい → たかった".into(),
                    es: if !b.es.is_empty() { b.es.clone() } else { a.es.clone() },
                    why: if !b.why.is_empty() {
                        b.why.clone()
                    } else {
                        "Pasado de **たい**: expresa un deseo que tenías en aquel momento.".into()
                    },
                });
                i += 2;
                continue;
            }
            // なかっ + た -> なかった
            if a.jp == "なかっ" && b.jp == "た" {
                merged.push(GraphPiece {
                    jp: "なかった".into(),
                    color: "neg".into(),
                    mini: if !b.mini.is_empty() { b.mini.clone() } else { "no · pasado".into() },
                    kind: "No · pasado".into(),
                    hint: "ない → なかった".into(),
                    es: if !b.es.is_empty() { b.es.clone() } else { a.es.clone() },
                    why: if !b.why.is_empty() { b.why.clone() } else { a.why.clone() },
                });
                i += 2;
                continue;
            }
        }
        merged.push(pieces[i].clone());
        i += 1;
    }

    // Pase 2: absorber kana suelto de cambio fonético / onbin en la raíz verbal (ej. 鳴+い+ていた, 分か+ら+なかった).
    if merged.len() >= 3 && merged[0].color == "base" {
        let s0 = merged[0].jp.as_str();
        let s1 = merged[1].jp.as_str();
        let s2 = merged[2].jp.as_str();
        let bad_onbin = s0 != "な"
            && matches!(s1, "い" | "っ" | "ん")
            && (s2.starts_with('て')
                || s2.starts_with('で')
                || s2.starts_with('た')
                || (s2.starts_with('だ') && !(s1 == "ん" && (s2.starts_with("だ") || s2.starts_with("です"))))
                || s2.starts_with('ち'));
        let bad_mizen = matches!(s1, "ら" | "わ" | "か" | "が" | "さ" | "た" | "な" | "ば" | "ま")
            && merged[1].color == "base"
            && (s2.starts_with("ない")
                || s2.starts_with("なかっ")
                || s2 == "ず"
                || s2 == "ぬ"
                || s2.starts_with("れ")
                || s2.starts_with("せ"));
        if bad_onbin || bad_mizen {
            let kana = merged.remove(1).jp;
            merged[0].jp.push_str(&kana);
            if !base_jp.is_empty() {
                merged[0].hint = format!("{base_jp} → {}", merged[0].jp);
            }
        }
    }

    merged
}

/// Si un prefijo separado de un `decomp` acaba en una partícula simple (ej. `綺麗に`, `顔を`),
/// lo divide en `(texto_base, Some(partícula))` para no perder la pastilla de partícula.
fn split_simple_trailing_particle(prefix: &str) -> (String, Option<String>) {
    let trimmed = prefix.trim();
    for p in ["を", "に", "で", "が", "は", "と", "の"] {
        if let Some(stem) = trimmed.strip_suffix(p) {
            if !stem.is_empty() {
                return (stem.to_string(), Some(p.to_string()));
            }
        }
    }
    (trimmed.to_string(), None)
}

/// Sanea los chunks de una banda para corregir fallos frecuentes de los LLMs:
/// - Repara cortes morfológicos defectuosos dentro de `decomp.pieces` (`て+いた`, `た+かった`, `鳴+い`, `分か+ら`).
/// - Si `chunk.jp` llevaba un prefijo/adverbio fuera de `decomp.pieces` (`綺麗に並び替えられていた`), lo extrae como bloque propio sin perder texto.
/// - Desgloses de 1 sola pieza convertidos a bloque normal conservando color y glosa.
/// - Partículas repetidas al final de `jp` (`うみちゃんは` + `は` → `うみちゃん` + `は`) y chunks sueltos (`と` + `と`).
/// - Cierres sueltos (`よ`, `ね`, `よね`, `かな`…) fusionados al verbo/predicado anterior.
/// - Chunks vacíos eliminados, `omitted` nunca puede ser `core`, `core` nunca lleva `target`, y arcos remapeados/validados.
fn sanitize_band_chunks(raw_chunks: Vec<GraphChunk>) -> Vec<GraphChunk> {
    let mut out: Vec<GraphChunk> = Vec::with_capacity(raw_chunks.len() + 2);
    let mut remap: HashMap<i32, i32> = HashMap::new();
    let raw_max_id = raw_chunks.iter().map(|c| c.id).max();
    let mut next_fresh_id = raw_max_id.unwrap_or(0) + 100;

    for mut ch in raw_chunks {
        if ch.omitted {
            ch.core = false;
        }

        // 1. Limpiar y reparar `decomp`: exige >= 2 piezas no vacías; preserva prefijos/sufijos que faltaran en `pieces`.
        if let Some(mut d) = ch.decomp.take() {
            d.pieces = sanitize_decomp_pieces(&d.base_jp, d.pieces);
            if d.pieces.len() >= 2 {
                let joined: String = d.pieces.iter().map(|p| p.jp.as_str()).collect();
                if !joined.is_empty() && ch.jp != joined {
                    if let Some(prefix) = ch.jp.strip_suffix(&joined) {
                        let pref_trim = prefix.trim();
                        if !pref_trim.is_empty() {
                            let (pjp, ppart) = split_simple_trailing_particle(pref_trim);
                            let pcol = ppart.as_deref().map(|p| infer_particle_color(p).to_string());
                            let acol = pcol.clone().unwrap_or_else(|| "base".into());
                            out.push(GraphChunk {
                                id: next_fresh_id,
                                jp: pjp,
                                omitted: false,
                                omitted_es: None,
                                particle: ppart,
                                particle_color: pcol,
                                color: "base".into(),
                                gloss: None,
                                explain: None,
                                group: ch.group,
                                target: Some(ch.id),
                                rel: None,
                                arc_color: Some(acol),
                                core: false,
                                decomp: None,
                            });
                            next_fresh_id += 1;
                        }
                    } else if let Some(suffix) = ch.jp.strip_prefix(&joined) {
                        let suf_trim = suffix.trim();
                        if !suf_trim.is_empty() && ch.particle.is_none() && suf_trim.chars().count() <= 4 {
                            ch.particle = Some(suf_trim.to_string());
                            ch.particle_color = Some(infer_particle_color(suf_trim).into());
                        }
                    }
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

        // 3. Partículas de cierre sueltas al final (`よ`, `ね`, `よね`, `かな`…) -> integrarlas en el bloque previo.
        if !ch.omitted && ch.decomp.is_none() && ch.particle.is_none() && is_closing_particle(&ch.jp) {
            let can_fold = out.last().is_some_and(|prev| {
                !prev.omitted && prev.group == ch.group && prev.particle.is_none() && !prev.jp.is_empty()
            });
            if can_fold {
                let prev = out.last_mut().unwrap();
                let prev_id = prev.id;
                if let Some(d) = prev.decomp.as_mut() {
                    let mini = ch.gloss.clone().unwrap_or_else(|| ch.jp.clone());
                    let prev_es = d
                        .pieces
                        .last()
                        .map(|p| p.es.replace("**", "").trim().to_string())
                        .unwrap_or_default();
                    let es = if prev_es.is_empty() {
                        format!("**{mini}**")
                    } else {
                        format!("{prev_es}, **{mini}**")
                    };
                    let why = ch
                        .explain
                        .clone()
                        .unwrap_or_else(|| format!("**{}** cierra la frase con matiz conversacional.", ch.jp));
                    prev.jp.push_str(&ch.jp);
                    d.pieces.push(GraphPiece {
                        jp: ch.jp.clone(),
                        color: "focus".into(),
                        mini,
                        kind: "Cierre".into(),
                        hint: ch.explain.clone().unwrap_or_else(|| "cierre de diálogo".into()),
                        es,
                        why,
                    });
                } else {
                    prev.particle = Some(ch.jp.clone());
                    prev.particle_color = Some("focus".into());
                }
                if ch.core {
                    prev.core = true;
                    prev.target = None;
                    prev.rel = None;
                    prev.arc_color = None;
                } else if prev.target == Some(ch.id) {
                    prev.target = ch.target;
                    if ch.rel.is_some() {
                        prev.rel = ch.rel.clone();
                    }
                    prev.arc_color = ch.arc_color.clone().or(prev.arc_color.clone());
                }
                remap.insert(ch.id, prev_id);
                continue;
            }
        }

        // 4. Partículas duplicadas en `jp` o en chunks sueltos (`と`+`と`, `うみちゃんは`+`は`).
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

    // 5. Garantizar como mucho un único `core` (no omitido) y limpiar su `target`.
    let core_idx = out.iter().rposition(|c| c.core && !c.omitted);
    if let Some(ci) = core_idx {
        for (idx, ch) in out.iter_mut().enumerate() {
            ch.core = idx == ci;
            if idx == ci {
                ch.target = None;
                ch.rel = None;
                ch.arc_color = None;
            }
        }
    }

    // 6. Remapear y validar arcos (`target`), corrigiendo desfase off-by-one (IDs 0..N apuntando a N+1).
    let valid_ids: HashSet<i32> = out.iter().map(|c| c.id).collect();
    let max_id = out.iter().map(|c| c.id).max();
    let core_id = core_idx.map(|ci| out[ci].id);
    for ch in &mut out {
        if let Some(t) = ch.target {
            let mut resolved = remap.get(&t).copied().unwrap_or(t);
            if !valid_ids.contains(&resolved) {
                if let Some(cid) = core_id {
                    let is_off_by_one =
                        max_id.is_some_and(|mx| resolved == mx + 1) || raw_max_id.is_some_and(|mx| resolved == mx + 1);
                    if is_off_by_one && cid != ch.id {
                        resolved = cid;
                    }
                }
            }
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

    #[test]
    fn sanitize_repara_cortes_verbales_reales_de_fuyocomputadora() {
        // Caso #2 (鳴+い+て+いた) + Caso #6 (置い+て+き+た+かった+んだ) + Caso #4 (分か+ら+なかった)
        let dirty = r#"{
          "version": 2,
          "translation": "Las cigarras cantaban; quería dejarlo y no entendía.",
          "scene": "Prueba real.",
          "bands": [
            {
              "id": "1", "kind": "main", "role": "Idea central",
              "raw": "ひぐらしが鳴いていた。", "es": "Las cigarras cantaban.",
              "groups": [],
              "chunks": [
                { "id": 0, "jp": "ひぐらし", "omitted": false, "particle": "が", "particle_color": "voice", "color": "base", "gloss": "cigarra", "target": 1, "rel": "¿quién?", "arc_color": "voice", "core": false, "decomp": null },
                { "id": 1, "jp": "鳴いていた", "omitted": false, "color": "desire", "core": true, "decomp": {
                  "base_jp": "鳴く", "base_es": "cantar",
                  "pieces": [
                    { "jp": "鳴", "color": "base", "mini": "cantar", "kind": "Raíz", "hint": "", "es": "**cantar**", "why": "Raíz." },
                    { "jp": "い", "color": "desire", "mini": "en curso", "kind": "Estado", "hint": "", "es": "**estar cantando**", "why": "" },
                    { "jp": "て", "color": "desire", "mini": "en curso", "kind": "Estado", "hint": "", "es": "**estar cantando**", "why": "" },
                    { "jp": "いた", "color": "past", "mini": "pasado", "kind": "Pasado", "hint": "いる → いた", "es": "**estaba** cantando", "why": "Pasado en curso." }
                  ]
                }}
              ],
              "notes": []
            },
            {
              "id": "2", "kind": "thought", "role": "↳ Pensamiento",
              "raw": "置いてきたかったんだ。", "es": "Quería dejarlo.",
              "groups": [],
              "chunks": [
                { "id": 0, "jp": "置いてきたかったんだ", "omitted": false, "color": "desire", "core": true, "decomp": {
                  "base_jp": "置く", "base_es": "dejar",
                  "pieces": [
                    { "jp": "置い", "color": "base", "mini": "dejar", "kind": "Raíz", "hint": "", "es": "**dejar**", "why": "" },
                    { "jp": "て", "color": "base", "mini": "y…", "kind": "Enlace", "hint": "", "es": "dejar **y…**", "why": "" },
                    { "jp": "き", "color": "past", "mini": "venir", "kind": "Venir", "hint": "くる → き", "es": "dejar **y venir**", "why": "" },
                    { "jp": "た", "color": "past", "mini": "pasado", "kind": "Pasado", "hint": "", "es": "pasado", "why": "" },
                    { "jp": "かった", "color": "desire", "mini": "quería", "kind": "Deseo", "hint": "たい → たかった", "es": "**quería** dejarlo y venirme", "why": "Deseo en pasado." },
                    { "jp": "んだ", "color": "tone", "mini": "es que", "kind": "Explicación", "hint": "", "es": "**es que** quería dejarlo", "why": "" }
                  ]
                }}
              ],
              "notes": []
            },
            {
              "id": "3", "kind": "contrast", "role": "↳ Contraste",
              "raw": "分からなかった。", "es": "No entendía.",
              "groups": [],
              "chunks": [
                { "id": 0, "jp": "分からなかった", "omitted": false, "color": "neg", "core": true, "decomp": {
                  "base_jp": "分かる", "base_es": "entender",
                  "pieces": [
                    { "jp": "分か", "color": "base", "mini": "entender", "kind": "Raíz", "hint": "", "es": "**entender**", "why": "" },
                    { "jp": "ら", "color": "base", "mini": "paso", "kind": "Base negativa", "hint": "", "es": "entender", "why": "" },
                    { "jp": "なかった", "color": "neg", "mini": "no · pasado", "kind": "No · pasado", "hint": "", "es": "**no entendía**", "why": "" }
                  ]
                }}
              ],
              "notes": []
            }
          ]
        }"#;
        let g = parse_translation_graph(dirty).unwrap();
        // Band 1: 鳴 + い + て + いた -> 鳴い [base] + ていた [past]
        let p1 = &g.bands[0].chunks[1].decomp.as_ref().unwrap().pieces;
        assert_eq!(p1.iter().map(|p| p.jp.as_str()).collect::<Vec<_>>(), vec!["鳴い", "ていた"]);
        assert_eq!((p1[0].color.as_str(), p1[1].color.as_str()), ("base", "past"));
        // Band 2: 置い + て + き + た + かった + んだ -> 置い + てき + たかった [desire] + んだ
        let p2 = &g.bands[1].chunks[0].decomp.as_ref().unwrap().pieces;
        assert_eq!(p2.iter().map(|p| p.jp.as_str()).collect::<Vec<_>>(), vec!["置い", "てき", "たかった", "んだ"]);
        assert_eq!(p2[2].color, "desire");
        assert_eq!(p2[2].kind, "Deseo · pasado");
        // Band 3: 分か + ら + なかった -> 分から + なかった
        let p3 = &g.bands[2].chunks[0].decomp.as_ref().unwrap().pieces;
        assert_eq!(p3.iter().map(|p| p.jp.as_str()).collect::<Vec<_>>(), vec!["分から", "なかった"]);
    }

    #[test]
    fn sanitize_preserva_prefijo_fuera_de_decomp_cierre_suelto_y_arcos_desfasados() {
        // Caso #5 (綺麗に並び替えられていた sin 綺麗に en pieces) + Caso #1 (よ suelto como core) + Caso #12 (target=3 off-by-one) + Caso #17 (omitted core)
        let dirty = r#"{
          "version": 2,
          "translation": "Prueba de saneado integral.",
          "scene": "Escena.",
          "bands": [
            {
              "id": "A", "kind": "main", "role": "Idea central",
              "raw": "綺麗に並び替えられていた。", "es": "Había sido reordenado con esmero.",
              "groups": [],
              "chunks": [
                { "id": 0, "jp": "綺麗に並び替えられていた", "omitted": false, "color": "past", "core": true, "decomp": {
                  "base_jp": "並び替える", "base_es": "reordenar",
                  "pieces": [
                    { "jp": "並び替え", "color": "base", "mini": "reordenar", "kind": "Raíz", "hint": "", "es": "**reordenar**", "why": "" },
                    { "jp": "られ", "color": "voice", "mini": "pasiva", "kind": "Pasiva", "hint": "", "es": "**ser** reordenado", "why": "" },
                    { "jp": "て", "color": "base", "mini": "enlace", "kind": "Enlace", "hint": "", "es": "y queda", "why": "" },
                    { "jp": "いた", "color": "past", "mini": "pasado", "kind": "Pasado", "hint": "", "es": "**había sido** reordenado", "why": "" }
                  ]
                }}
              ],
              "notes": []
            },
            {
              "id": "B", "kind": "contrast", "role": "↳ Aclaración",
              "raw": "たどりつけないよ", "es": "No se puede llegar, ¿eh?",
              "groups": [],
              "chunks": [
                { "id": 0, "jp": "私は", "omitted": true, "omitted_es": "(Yo)", "target": 3, "rel": "¿quién?", "arc_color": "voice", "core": false, "decomp": null },
                { "id": 1, "jp": "たどりつけない", "omitted": false, "color": "neg", "target": 2, "rel": "¿y?", "core": false, "decomp": {
                  "base_jp": "たどりつく", "base_es": "llegar",
                  "pieces": [
                    { "jp": "たどりつけ", "color": "voice", "mini": "poder llegar", "kind": "Poder", "hint": "", "es": "**poder** llegar", "why": "" },
                    { "jp": "ない", "color": "neg", "mini": "no", "kind": "Negación", "hint": "", "es": "**no poder** llegar", "why": "" }
                  ]
                }},
                { "id": 2, "jp": "よ", "omitted": false, "color": "focus", "gloss": "¿eh?", "explain": "cierre", "core": true, "decomp": null }
              ],
              "notes": []
            },
            {
              "id": "C", "kind": "main", "role": "↳ Cierre",
              "raw": "変わるわけじゃない", "es": "No es que cambie.",
              "groups": [],
              "chunks": [
                { "id": 0, "jp": "変わるわけじゃない", "omitted": false, "color": "neg", "target": 1, "core": false, "decomp": null },
                { "id": 1, "jp": "", "omitted": true, "omitted_es": "(Eso)", "core": true, "decomp": null }
              ],
              "notes": []
            }
          ]
        }"#;
        let g = parse_translation_graph(dirty).unwrap();
        // Band A: `綺麗に` NO se pierde; se separa como bloque `綺麗` + `に` apuntando a `並び替えられていた` (y て+いた unido)
        let ba = &g.bands[0].chunks;
        assert_eq!(ba.len(), 2);
        assert_eq!(ba[0].jp, "綺麗");
        assert_eq!(ba[0].particle.as_deref(), Some("に"));
        assert_eq!(ba[0].target, Some(0));
        assert_eq!(ba[1].jp, "並び替えられていた");
        assert_eq!(
            ba[1].decomp.as_ref().unwrap().pieces.iter().map(|p| p.jp.as_str()).collect::<Vec<_>>(),
            vec!["並び替え", "られ", "ていた"]
        );

        // Band B: `よ` se absorbe en `たどりつけないよ` como pieza `focus`, y `target=3` off-by-one apunta al core `1`
        let bb = &g.bands[1].chunks;
        assert_eq!(bb.len(), 2);
        assert_eq!(bb[0].target, Some(1));
        assert_eq!(bb[1].jp, "たどりつけないよ");
        assert!(bb[1].core);
        assert!(bb[1].target.is_none());
        let p_b = &bb[1].decomp.as_ref().unwrap().pieces;
        assert_eq!(p_b.iter().map(|p| p.jp.as_str()).collect::<Vec<_>>(), vec!["たどりつけ", "ない", "よ"]);
        assert_eq!(p_b[2].color, "focus");

        // Band C: `omitted` NUNCA es `core`; el núcleo pasa al bloque real `0`
        let bc = &g.bands[2].chunks;
        assert!(bc[0].core);
        assert!(!bc[1].core);
    }

    #[test]
    fn verb_y_grammar_hints_desde_lindera_van_al_prompt() {
        use super::super::{Sense, WordDef};
        let tok = |s: &str, pos: &str, base: Option<&str>| Tok {
            parts: vec![(s.to_string(), None)],
            pos: pos.to_string(),
            base: base.map(String::from),
        };
        let toks = vec![
            tok("亀", "n", None),
            tok("に", "p", None),
            tok("でも", "p", None),
            tok("乗らない", "v", Some("乗る")),
            tok("と", "p", None),
            tok("たどりつけない", "v", Some("たどりつける")),
            tok("よ", "p", None),
            tok("。", "x", None),
            tok("置いてきたかった", "v", Some("置く")),
            tok("ん", "n", None),
            tok("だ", "aux", None),
        ];
        let vhints = verb_hints_from_toks(&toks);
        assert_eq!(
            vhints,
            vec![
                ("乗らないと".to_string(), "乗る".to_string()),
                ("たどりつけないよ".to_string(), "たどりつける".to_string()),
                ("置いてきたかったんだ".to_string(), "置く".to_string()),
            ]
        );
        let gram = vec![GrammarHit {
            toks: [1, 2],
            term: "〜にでも".into(),
            defs: vec![WordDef {
                term: "〜にでも".into(),
                reading: String::new(),
                dict: "Gram".into(),
                senses: vec![Sense { tags: vec![], glosses: vec!["o algo así".into()] }],
            }],
        }];
        let body = deepseek_graph_body_with_hints("deepseek-chat", &[], None, "test", &toks, &gram);
        let user = body["messages"][1]["content"].as_str().unwrap();
        assert!(user.contains("乗らないと (base: 乗る)"));
        assert!(user.contains("置いてきたかったんだ (base: 置く)"));
        assert!(user.contains("〜にでも (o algo así)"));
    }

    #[test]
    fn needs_cache_refresh_detecta_defectos_verbales_y_arcos_viejos() {
        let mk_old = |chunks: Vec<GraphChunk>| TranslationGraph {
            version: 2,
            translation: "t".into(),
            scene: "s".into(),
            bands: vec![GraphBand { id: "1".into(), chunks, ..Default::default() }],
            model: Some("deepseek-chat".into()),
            rev: None,
        };
        // て + いた partido -> refrescar
        assert!(mk_old(vec![GraphChunk {
            id: 0,
            jp: "なでていた".into(),
            core: true,
            decomp: Some(GraphDecomp {
                base_jp: "なでる".into(),
                base_es: "acariciar".into(),
                pieces: vec![
                    GraphPiece { jp: "なで".into(), color: "base".into(), ..Default::default() },
                    GraphPiece { jp: "て".into(), color: "desire".into(), ..Default::default() },
                    GraphPiece { jp: "いた".into(), color: "past".into(), ..Default::default() },
                ],
            }),
            ..Default::default()
        }])
        .needs_cache_refresh());

        // た + かった partido -> refrescar
        assert!(mk_old(vec![GraphChunk {
            id: 0,
            jp: "置いたかった".into(),
            core: true,
            decomp: Some(GraphDecomp {
                base_jp: "置く".into(),
                base_es: "dejar".into(),
                pieces: vec![
                    GraphPiece { jp: "置い".into(), color: "base".into(), ..Default::default() },
                    GraphPiece { jp: "た".into(), color: "past".into(), ..Default::default() },
                    GraphPiece { jp: "かった".into(), color: "desire".into(), ..Default::default() },
                ],
            }),
            ..Default::default()
        }])
        .needs_cache_refresh());

        // Prefijo faltante en pieces (綺麗に並び替えられていた vs 並び替えられていた) -> refrescar
        assert!(mk_old(vec![GraphChunk {
            id: 0,
            jp: "綺麗に並び替えられていた".into(),
            core: true,
            decomp: Some(GraphDecomp {
                base_jp: "並び替える".into(),
                base_es: "reordenar".into(),
                pieces: vec![
                    GraphPiece { jp: "並び替え".into(), color: "base".into(), ..Default::default() },
                    GraphPiece { jp: "られ".into(), color: "voice".into(), ..Default::default() },
                    GraphPiece { jp: "ていた".into(), color: "past".into(), ..Default::default() },
                ],
            }),
            ..Default::default()
        }])
        .needs_cache_refresh());

        // base_jp igual a forma conjugada -> refrescar
        assert!(mk_old(vec![GraphChunk {
            id: 0,
            jp: "約束でもあった".into(),
            core: true,
            decomp: Some(GraphDecomp {
                base_jp: "約束でもあった".into(),
                base_es: "era".into(),
                pieces: vec![
                    GraphPiece { jp: "約束".into(), color: "base".into(), ..Default::default() },
                    GraphPiece { jp: "でもあった".into(), color: "past".into(), ..Default::default() },
                ],
            }),
            ..Default::default()
        }])
        .needs_cache_refresh());
    }
}
