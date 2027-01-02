//! Tipo de nota propio de la app para Anki («Visor · Japonés»): campos, diseños de tarjeta (plantillas y CSS) y la
//! nota lista para `addNote`. Una sola tarjeta por nota; `EsFrase` decide si es tarjeta de palabra o de frase,
//! `PistaFrase` activa el modo *Click Card* (estilo Lapis) en palabras, y `GraficoJSON` embebe el `TranslationGraph`
//! v2 (8 colores oficiales, bandas, arcos SVG kakari-uke y desglose Diseño A de verbos) con renderizado 100 % offline
//! para Anki Desktop, AnkiDroid y AnkiMobile.
use super::anki::{build_add_note, NoteInput};
use super::phrases::{Explanation, TranslationGraph};
use super::{ReaderLine, WordInfo};
use crate::config::AnkiMap;
use serde_json::{json, Value};

/// Nombre del tipo de nota que crea la app.
pub const OWN_MODEL: &str = "Visor · Japonés";

/// Campos del tipo de nota, en orden (el primero decide los duplicados). Los nuevos van al final: a un tipo de nota
/// ya creado se le añaden ahí automáticamente (`modelFieldAdd`).
pub const FIELDS: [&str; 18] = [
    "Expresion",
    "Lectura",
    "Significado",
    "Frase",
    "FraseFurigana",
    "Traduccion",
    "Captura",
    "Audio",
    "Juego",
    "EsFrase",
    "Vocabulario",
    "Explicacion",
    "Escena",
    "PistaFrase",
    "GraficoJSON",
    "Nota",
    "AudioPalabra",
    "AudioFraseArchivo",
];

/// Extrae el nombre de archivo de un campo Anki con `[sound:archivo.mp3]`.
pub fn extract_sound_filename(raw: &str) -> Option<String> {
    let start = raw.find("[sound:")? + 7;
    let rest = &raw[start..];
    let end = rest.find(']')?;
    let name = rest[..end].trim();
    if name.is_empty() {
        None
    } else {
        Some(name.to_string())
    }
}

/// Extrae la lectura de la palabra resaltada `<b>...</b>` en `FraseFurigana` (ej. `<b> 徹[とおる]</b>` -> `"とおる"`).
/// Útil como respaldo cuando `Lectura` venía vacía en tarjetas antiguas.
pub fn extract_reading_from_furigana(furi: &str) -> Option<String> {
    let b_start = furi.find("<b>")? + 3;
    let rest = &furi[b_start..];
    let b_end = rest.find("</b>")?;
    let inside = rest[..b_end].trim();
    if inside.is_empty() || !inside.contains('[') {
        return None;
    }
    let mut reading = String::new();
    let mut chars = inside.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == ' ' {
            continue;
        }
        // Si este segmento lleva `[lectura]`, tomamos solo la lectura entre corchetes.
        let mut seg = String::new();
        seg.push(ch);
        while let Some(&next) = chars.peek() {
            if next == '[' || next == ' ' {
                break;
            }
            seg.push(chars.next().unwrap());
        }
        if chars.peek() == Some(&'[') {
            chars.next();
            let mut rd = String::new();
            for c in chars.by_ref() {
                if c == ']' {
                    break;
                }
                rd.push(c);
            }
            if !rd.is_empty() {
                reading.push_str(&rd);
            } else {
                reading.push_str(&seg);
            }
        } else {
            reading.push_str(&seg);
        }
    }
    let trimmed = reading.trim();
    if trimmed.is_empty() { None } else { Some(trimmed.to_string()) }
}

/// Diseños disponibles: (id, nombre visible).
pub const STYLES: [(&str, &str); 4] = [
    ("escena", "Escena de juego"),
    ("limpio", "Limpio"),
    ("cuaderno", "Cuaderno"),
    ("contexto", "Contexto primero"),
];

pub fn style_name(id: &str) -> &'static str {
    STYLES.iter().find(|s| s.0 == id).map(|s| s.1).unwrap_or(STYLES[0].1)
}

/// Detecta qué diseño de `STYLES` tiene ya instalada una plantilla (para no pisarlo al actualizarla).
pub fn detect_style(front: &str, back: &str) -> Option<&'static str> {
    for src in [front, back] {
        for (id, _) in STYLES {
            let marker = format!(r#"class="v {id}"#);
            if src.contains(&marker) {
                return Some(id);
            }
        }
    }
    None
}

/// Mapeo fijo del tipo de nota propio.
pub fn own_map() -> AnkiMap {
    AnkiMap {
        word: "Expresion".into(),
        reading: "Lectura".into(),
        meaning: "Significado".into(),
        sentence: "Frase".into(),
        translation: "Traduccion".into(),
        shot: "Captura".into(),
        audio: "Audio".into(),
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('[', "［").replace(']', "］")
}

/// Serializa `TranslationGraph` en JSON compacto seguro para un campo HTML de Anki (`<`, `>`, `&` como escapes JSON).
pub fn graph_json_for_anki(graph: Option<&TranslationGraph>) -> String {
    let Some(g) = graph else { return String::new() };
    let Ok(raw) = serde_json::to_string(g) else { return String::new() };
    raw.replace('&', "\\u0026").replace('<', "\\u003c").replace('>', "\\u003e")
}

/// Texto corto de escena: personaje + `graph.scene` (para situar la frase en el reverso, sin duplicar el nombre).
pub fn scene_html(line: &ReaderLine, graph: Option<&TranslationGraph>) -> String {
    let who = line.who.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let sc = graph.map(|g| g.scene.trim()).filter(|s| !s.is_empty());
    match (who, sc) {
        (Some(w), Some(s)) => {
            if let Some(rest) = s.strip_prefix(w) {
                format!(r#"<b class="vx-who">{}</b>{}"#, esc(w), esc(rest))
            } else {
                format!(r#"<b class="vx-who">{}</b> · {}"#, esc(w), esc(s))
            }
        }
        (None, Some(s)) => esc(s),
        (Some(w), None) => format!(r#"<b class="vx-who">{}</b>"#, esc(w)),
        (None, None) => String::new(),
    }
}

/// La frase en el formato de furigana de Anki (` 漢字[かんじ]`), con el token `tok` en negrita.
pub fn sentence_furigana(line: &ReaderLine, tok: Option<u32>) -> String {
    if line.toks.is_empty() {
        return esc(&line.text);
    }
    let mut out = String::new();
    for (i, k) in line.toks.iter().enumerate() {
        let mut s = String::new();
        for (text, rd) in &k.parts {
            match rd.as_deref().filter(|r| !r.is_empty() && *r != text) {
                // El espacio separa el kanji del texto anterior para el filtro `furigana:` (no se ve).
                Some(r) => s.push_str(&format!(" {}[{}]", esc(text), esc(r))),
                None => s.push_str(&esc(text)),
            }
        }
        if tok == Some(i as u32) {
            out.push_str(&format!("<b>{s}</b>"));
        } else {
            out.push_str(&s);
        }
    }
    out.trim_start().to_string()
}

/// Nombre en castellano de la categoría gramatical simplificada.
fn pos_name(pos: &str) -> &'static str {
    match pos {
        "n" => "sustantivo",
        "v" => "verbo",
        "a" => "adjetivo",
        "adv" => "adverbio",
        "p" => "partícula",
        "aux" => "auxiliar",
        "i" => "interjección",
        _ => "",
    }
}

/// Ficha de la palabra: categoría, frecuencia, acepciones con sus etiquetas y los kanji con su significado.
pub fn meaning_rich(w: &WordInfo) -> String {
    let mut out = String::from(r#"<div class="vx-def">"#);
    let pos = pos_name(&w.pos);
    if !pos.is_empty() || w.freq.is_some() {
        out.push_str(r#"<div class="vx-meta">"#);
        if !pos.is_empty() {
            out.push_str(&format!(r#"<span class="vx-pos vx-p-{}">{pos}</span>"#, esc(&w.pos)));
        }
        if let Some(f) = w.freq {
            let (cls, label) = match f {
                0..=5000 => ("hi", "muy común"),
                5001..=20000 => ("mid", "común"),
                _ => ("lo", "poco común"),
            };
            out.push_str(&format!(r#"<span class="vx-freq vx-f-{cls}">{label} · #{f}</span>"#));
        }
        out.push_str("</div>");
    }
    if let Some(d) = w.defs.first() {
        out.push_str(r#"<ol class="vx-senses">"#);
        for s in d.senses.iter().take(6) {
            let tags: String = s.tags.iter().take(3).map(|t| format!("<i>{}</i>", esc(t))).collect();
            let tags = if tags.is_empty() { String::new() } else { format!(r#"<span class="vx-tags">{tags}</span>"#) };
            out.push_str(&format!(r#"<li>{tags}<span class="vx-gl">{}</span></li>"#, esc(&s.glosses.join("; "))));
        }
        out.push_str("</ol>");
    }
    if !w.kanji.is_empty() {
        out.push_str(r#"<div class="vx-kanji">"#);
        for k in w.kanji.iter().take(4) {
            let rd: Vec<&str> = k.onyomi.iter().chain(k.kunyomi.iter()).take(3).map(String::as_str).collect();
            out.push_str(&format!(
                r#"<div class="vx-k"><span class="vx-kc">{}</span><span class="vx-km">{}</span><span class="vx-kr">{}</span></div>"#,
                esc(&k.ch),
                esc(&k.meanings.iter().take(3).cloned().collect::<Vec<_>>().join(", ")),
                esc(&rd.join(" · "))
            ));
        }
        out.push_str("</div>");
    }
    out.push_str("</div>");
    out
}

/// Palabras de la frase (menos la del token `skip`) como fichas: palabra con su lectura, categoría y significado.
pub fn words_rich(line: &ReaderLine, skip: Option<u32>) -> String {
    let items: String = line
        .words
        .iter()
        .filter(|w| Some(w.tok) != skip)
        .filter_map(|w| {
            let d = w.defs.first()?;
            let gl = d.senses.first()?.glosses.iter().take(2).cloned().collect::<Vec<_>>().join("; ");
            let word = if d.reading.is_empty() || d.reading == w.base {
                esc(&w.base)
            } else {
                format!("<ruby>{}<rt>{}</rt></ruby>", esc(&w.base), esc(&d.reading))
            };
            Some(format!(
                r#"<div class="vx-w vx-p-{}"><div class="vx-wt">{word}</div><div class="vx-wg">{}</div></div>"#,
                esc(&w.pos),
                esc(&gl)
            ))
        })
        .take(12)
        .collect();
    if items.is_empty() {
        String::new()
    } else {
        format!(r#"<div class="vx-words">{items}</div>"#)
    }
}

fn norm_color_cls(c: &str) -> &'static str {
    match c {
        "voice" => "voice",
        "voice2" => "voice2",
        "desire" => "desire",
        "neg" => "neg",
        "past" => "past",
        "tone" => "tone",
        "focus" => "focus",
        _ => "base",
    }
}

/// Explicación HTML estática (respaldo sin JS y compatibilidad con vistas del navegador de Anki):
/// si hay `TranslationGraph` v2, genera el resumen coloreado con los 8 colores y desgloses verbales;
/// si no, usa la `Explanation` clásica y los puntos de gramática detectados.
pub fn explanation_rich(line: &ReaderLine, ex: Option<&Explanation>, graph: Option<&TranslationGraph>) -> String {
    let mut out = String::new();
    if let Some(g) = graph {
        for band in &g.bands {
            out.push_str(r#"<div class="vx-chain">"#);
            for ch in &band.chunks {
                if ch.omitted {
                    if let Some(oe) = &ch.omitted_es {
                        out.push_str(&format!(r#"<span class="vx-c vx-cg-voice"><b>{}</b><small>omitido</small></span>"#, esc(oe)));
                    }
                    continue;
                }
                let cls = norm_color_cls(&ch.color);
                let mut jp = esc(&ch.jp);
                if let Some(p) = ch.particle.as_deref().filter(|p| !p.is_empty()) {
                    jp.push_str(&format!(r#"<i class="vx-pt vx-cg-{}">{}</i>"#, norm_color_cls(ch.particle_color.as_deref().unwrap_or("focus")), esc(p)));
                }
                let sub = if let Some(d) = &ch.decomp {
                    d.pieces.last().map(|p| p.es.replace("**", "")).unwrap_or_else(|| d.base_es.clone())
                } else {
                    ch.gloss.clone().unwrap_or_default()
                };
                out.push_str(&format!(r#"<span class="vx-c vx-cg-{cls}"><b>{jp}</b><small>{}</small></span>"#, esc(&sub)));
            }
            out.push_str("</div>");
            for n in &band.notes {
                if !n.trim().is_empty() {
                    out.push_str(&format!(r#"<div class="vx-bnote">{}</div>"#, esc(n)));
                }
            }
        }
    } else if let Some(e) = ex {
        if !e.literal.trim().is_empty() {
            out.push_str(&format!(r#"<div class="vx-lit"><span class="vx-h">Literal</span>{}</div>"#, esc(&e.literal)));
        }
        if !e.chain.is_empty() {
            out.push_str(r#"<div class="vx-chain">"#);
            for p in &e.chain {
                let k = if matches!(p.kind.as_str(), "v" | "g") { p.kind.as_str() } else { "n" };
                out.push_str(&format!(r#"<span class="vx-c vx-c-{k}"><b>{}</b><small>{}</small></span>"#, esc(&p.piece), esc(&p.meaning)));
            }
            out.push_str("</div>");
        }
        if !e.notes.is_empty() {
            let notes: String = e.notes.iter().map(|n| format!("<li>{}</li>", esc(n))).collect();
            out.push_str(&format!(r#"<ul class="vx-notes">{notes}</ul>"#));
        }
    }
    let gram: String = line
        .grammar
        .iter()
        .filter_map(|g| {
            let gl = g.defs.first()?.senses.first()?.glosses.first()?;
            Some(format!(r#"<div class="vx-g"><b>{}</b><span>{}</span></div>"#, esc(&g.term), esc(gl)))
        })
        .take(6)
        .collect();
    if !gram.is_empty() {
        out.push_str(&format!(r#"<div class="vx-gram"><span class="vx-h">Gramática</span>{gram}</div>"#));
    }
    out
}

/// Parámetros de `addNote` para el tipo de nota propio.
pub fn build_own_note(deck: &str, n: &NoteInput) -> Value {
    let mut v = build_add_note(deck, OWN_MODEL, &own_map(), n);
    let f = &mut v["note"]["fields"];
    let tok = n.word.map(|w| w.tok);
    f["Significado"] = json!(n.word.map(meaning_rich).unwrap_or_default());
    f["Vocabulario"] = json!(words_rich(n.line, tok));
    f["Explicacion"] = json!(explanation_rich(n.line, n.explanation, n.graph));
    f["FraseFurigana"] = json!(sentence_furigana(n.line, tok));
    f["Juego"] = json!(esc(n.game_name));
    f["EsFrase"] = json!(if n.word.is_none() { "1" } else { "" });
    f["Escena"] = json!(scene_html(n.line, n.graph));
    f["PistaFrase"] = json!(if n.word.is_some() && n.word_hint { "1" } else { "" });
    f["GraficoJSON"] = json!(graph_json_for_anki(n.graph));
    f["Nota"] = json!(n.note.map(|s| esc(s.trim())).unwrap_or_default());
    f["AudioPalabra"] = json!("");
    f["AudioFraseArchivo"] = json!(n.audio.as_ref().map(|(_, fname)| fname.as_str()).unwrap_or(""));

    // En «Visor · Japonés» separamos el audio de la frase (`Audio`, que también registra el archivo en Anki)
    // y el audio propio de pronunciación de la palabra (`AudioPalabra`, que auto-suena al frente y al revelar).
    let mut audio_arr: Vec<Value> = Vec::new();
    if let Some((path, filename)) = &n.audio {
        audio_arr.push(json!({ "path": path, "filename": filename, "fields": ["Audio"] }));
    }
    if n.word.is_some() {
        if let Some((path, filename)) = &n.word_audio {
            audio_arr.push(json!({ "path": path, "filename": filename, "fields": ["AudioPalabra"] }));
        }
    }
    if let Some(obj) = v["note"].as_object_mut() {
        if audio_arr.is_empty() {
            obj.remove("audio");
        } else {
            obj.insert("audio".into(), Value::Array(audio_arr));
        }
    }
    v
}

/// Parámetros de `createModel` con el diseño `style`.
pub fn create_model_params(style: &str) -> Value {
    let (front, back, css) = templates(style);
    json!({
        "modelName": OWN_MODEL,
        "inOrderFields": FIELDS,
        "css": css,
        "isCloze": false,
        "cardTemplates": [{ "Name": "Tarjeta", "Front": front, "Back": back }],
    })
}

/// Parámetros de `updateModelTemplates` y `updateModelStyling` con el diseño `style`.
pub fn update_model_params(style: &str) -> (Value, Value) {
    let (front, back, css) = templates(style);
    (
        json!({ "model": { "name": OWN_MODEL, "templates": { "Tarjeta": { "Front": front, "Back": back } } } }),
        json!({ "model": { "name": OWN_MODEL, "css": css } }),
    )
}

/// (anverso, reverso, CSS) de un diseño.
pub fn templates(style: &str) -> (String, String, String) {
    let common_js = COMMON_V2_JS.trim();
    let (front, back, css, extra_js) = match style {
        "limpio" => (LIMPIO_FRONT, LIMPIO_BACK, LIMPIO_CSS, ""),
        "cuaderno" => (CUADERNO_FRONT, CUADERNO_BACK, CUADERNO_CSS, ""),
        "contexto" => (CONTEXTO_FRONT, CONTEXTO_BACK, CONTEXTO_CSS, ""),
        _ => (ESCENA_FRONT, ESCENA_BACK, ESCENA_CSS, ESCENA_JS.trim()),
    };
    let f = if extra_js.is_empty() {
        format!("{}\n{common_js}", front.trim())
    } else {
        format!("{}\n{extra_js}\n{common_js}", front.trim())
    };
    let b = if extra_js.is_empty() {
        format!("{}\n{common_js}", back.trim())
    } else {
        format!("{}\n{extra_js}\n{common_js}", back.trim())
    };
    (f, b, format!("{}\n{}", BASE_CSS.trim(), css.trim()))
}

/* ------------------------------------------------------------------ */
/* Script compartido v2: Click Card + Renderizador GraficoJSON offline */
/* ------------------------------------------------------------------ */

const COMMON_V2_JS: &str = r#"
<script>
(function () {
  var cards = document.querySelectorAll('.v');
  var root = cards[cards.length - 1];
  if (!root || root.getAttribute('data-vx-v2')) return;
  root.setAttribute('data-vx-v2', '1');

  // Evitar que los botones retengan foco (si no, Espacio en Anki Desktop los vuelve a pulsar).
  root.querySelectorAll('button').forEach(function (b) {
    b.addEventListener('mousedown', function (e) { e.preventDefault(); });
  });

  // 1. Pista táctil Click Card (anverso de tarjetas de palabra).
  root.querySelectorAll('.vx-hint-btn').forEach(function (btn) {
    btn.addEventListener('click', function (e) {
      e.stopPropagation();
      root.classList.toggle('hint-open');
      btn.textContent = root.classList.contains('hint-open') ? 'Ocultar frase' : 'Ver frase de pista';
    });
  });

  // 1B. Reproducción bajo demanda del audio de la frase en tarjetas de palabra (HTML5 Audio: nunca auto-suena).
  var sentPlayer = null;
  var activeSaudBtn = null;
  function stopSentAudio() {
    if (sentPlayer) {
      try { sentPlayer.pause(); sentPlayer.currentTime = 0; } catch (e) {}
      sentPlayer = null;
    }
    if (activeSaudBtn) {
      activeSaudBtn.classList.remove('playing');
      activeSaudBtn = null;
    }
  }
  function playSentAudio(src, btn) {
    if (!src) return;
    var same = activeSaudBtn === btn && sentPlayer && !sentPlayer.paused;
    stopSentAudio();
    if (same) return;
    try {
      var a = new Audio(encodeURI(src));
      sentPlayer = a;
      activeSaudBtn = btn || null;
      if (activeSaudBtn) activeSaudBtn.classList.add('playing');
      var done = function () {
        if (sentPlayer === a) stopSentAudio();
      };
      a.addEventListener('ended', done);
      a.addEventListener('error', done);
      var p = a.play();
      if (p && typeof p.catch === 'function') p.catch(done);
    } catch (e) {
      stopSentAudio();
    }
  }
  root.querySelectorAll('.vx-saud-btn[data-src]').forEach(function (btn) {
    btn.addEventListener('click', function (e) {
      e.stopPropagation();
      playSentAudio(btn.getAttribute('data-src'), btn);
    });
  });

  // 1C. Tocar la palabra o su botón dedicado repite el audio principal de Anki (AudioPalabra).
  function replayPrimaryAudio() {
    stopSentAudio();
    var b = root.querySelector('.aud .replay-button, .aud .replaybutton, .aud a[href*="playsound"], .aud .soundLink, .v-audio .replay-button, .v-audio .replaybutton, .v-audio a[href*="playsound"], .v-audio .soundLink');
    if (b) b.click();
  }
  root.querySelectorAll('.vx-word-replay').forEach(function (el) {
    el.addEventListener('click', function (e) {
      e.stopPropagation();
      replayPrimaryAudio();
    });
  });

  // 2. Renderizador offline del GraficoJSON v2 (8 colores, bandas, arcos SVG kakari-uke y Diseño A).
  var dataEl = root.querySelector('.vx-gdata');
  var host = root.querySelector('.vx-graph-host');
  if (!dataEl || !host) return;
  var raw = (dataEl.textContent || '').trim();
  if (!raw) return;
  var graph;
  try { graph = JSON.parse(raw); } catch (e) { return; }
  if (!graph || !Array.isArray(graph.bands) || !graph.bands.length) return;

  var COLORS = {
    base: 'var(--g-base)',
    voice: 'var(--g-voice)',
    voice2: 'var(--g-voice2)',
    desire: 'var(--g-desire)',
    neg: 'var(--g-neg)',
    past: 'var(--g-past)',
    tone: 'var(--g-tone)',
    focus: 'var(--g-focus)'
  };
  var BAND_COLORS = {
    main: 'var(--g-voice)',
    contrast: 'var(--g-tone)',
    result: 'var(--g-past)',
    thought: 'var(--g-desire)',
    question: 'var(--g-focus)',
    intense: 'var(--g-neg)'
  };
  function cOf(k, fb) { return COLORS[k] || fb || 'var(--g-base)'; }
  function escH(s) {
    return String(s || '').replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
  }
  function boldH(s, col) {
    return escH(s).replace(/\*\*([^*]+)\*\*/g, '<strong style="color:' + col + '">$1</strong>');
  }

  // Recoger todos los verbos con desglose Diseño A (>=2 piezas).
  var verbs = [];
  graph.bands.forEach(function (b, bi) {
    (b.chunks || []).forEach(function (ch) {
      if (ch.decomp && Array.isArray(ch.decomp.pieces) && ch.decomp.pieces.length >= 2) {
        verbs.push({ band: b, bi: bi, chunk: ch, key: 'b' + bi + '-c' + ch.id });
      }
    });
  });

  var html = '<div class="vg-wrap">';
  html += '<div class="vg-tabs">' +
    '<button type="button" class="vg-tab on" data-tab="map">Mapa</button>' +
    '<button type="button" class="vg-tab" data-tab="list">Vertical</button>' +
    (verbs.length > 0 ? '<button type="button" class="vg-tab" data-tab="verbs">Verbos <span class="vg-cnt">' + verbs.length + '</span></button>' : '') +
    '</div>';

  // Vista 1: Mapa de bandas + arcos
  html += '<div class="vg-pane on" data-pane="map">';
  graph.bands.forEach(function (b, bi) {
    var bc = BAND_COLORS[b.kind] || 'var(--g-voice)';
    html += '<div class="vg-band" style="--bc:' + bc + '">';
    if (graph.bands.length > 1) {
      html += '<div class="vg-bhead"><span class="vg-bid">' + escH(b.id) + '</span><span class="vg-brole">' + escH(b.role) + '</span><span class="vg-shint">desliza →</span></div>';
    } else {
      html += '<div class="vg-bhead vg-bhead-solo"><span class="vg-shint">desliza →</span></div>';
    }
    html += '<div class="vg-scroll-wrap"><div class="vg-scroll"><div class="vg-stage" data-bi="' + bi + '"><svg class="vg-arcs" aria-hidden="true"></svg><div class="vg-row">';
    var groups = {};
    (b.groups || []).forEach(function (g) { groups[g.id] = g; });
    var chunks = b.chunks || [];
    var i = 0;
    while (i < chunks.length) {
      var ch = chunks[i];
      if (ch.group !== null && ch.group !== undefined && groups[ch.group]) {
        var gid = ch.group, grp = groups[gid];
        html += '<div class="vg-grp" data-kind="' + escH(grp.kind) + '">';
        while (i < chunks.length && chunks[i].group === gid) {
          html += renderChunk(chunks[i], bi);
          i++;
        }
        html += '<span class="vg-glabel">' + escH(grp.label) + '</span></div>';
      } else {
        html += renderChunk(ch, bi);
        i++;
      }
    }
    html += '</div></div></div></div>';
    if (Array.isArray(b.notes) && b.notes.length) {
      html += '<div class="vg-notes">' + b.notes.map(function (n) { return '<div>' + boldH(n, bc) + '</div>'; }).join('') + '</div>';
    }
    html += '</div>';
  });
  html += '</div>';

  // Vista 1B: Vertical (móvil sin scroll horizontal: mismos 8 colores, piezas y relaciones explícitas)
  html += '<div class="vg-pane" data-pane="list">';
  graph.bands.forEach(function (b, bi) {
    var bc = BAND_COLORS[b.kind] || 'var(--g-voice)';
    var byId = {};
    (b.chunks || []).forEach(function (c) { byId[c.id] = c; });
    html += '<div class="vg-band" style="--bc:' + bc + '">';
    if (graph.bands.length > 1) {
      html += '<div class="vg-bhead"><span class="vg-bid">' + escH(b.id) + '</span><span class="vg-brole">' + escH(b.role) + '</span></div>';
    }
    html += '<div class="vg-vlist">';
    (b.chunks || []).forEach(function (ch) {
      var hasV = !ch.omitted && ch.decomp && Array.isArray(ch.decomp.pieces) && ch.decomp.pieces.length >= 2;
      var cls = 'vg-li' + (ch.core ? ' core' : '') + (hasV ? ' has-v' : '') + (ch.omitted ? ' ghost' : '');
      var jump = hasV ? ' data-jump="b' + bi + '-c' + ch.id + '"' : '';
      var pillHtml = '';
      if (ch.omitted) {
        pillHtml = '<div class="vg-gcard"><span class="vg-ges">' + escH(ch.omitted_es || '(Omitido)') + '</span>' +
          (ch.jp ? '<span class="vg-gjp jp">' + escH(ch.jp) + '</span>' : '') + '</div>';
      } else {
        var pHtml = ch.particle ? '<span class="vg-pt" style="--pc:' + ((!ch.particle_color || ch.particle_color === 'base') ? 'var(--g-base-bg)' : cOf(ch.particle_color, 'var(--g-focus)')) + '">' + escH(ch.particle) + '</span>' : '';
        if (hasV) {
          var segs = ch.decomp.pieces.map(function (p) {
            var sc = cOf(p.color);
            var sb = (!p.color || p.color === 'base') ? 'var(--g-base-bg)' : sc;
            return '<span class="vg-seg" style="--sc:' + sc + ';--sb:' + sb + '"><b class="jp">' + escH(p.jp) + '</b><i>' + escH(p.mini) + '</i></span>';
          }).join('');
          pillHtml = '<div class="vg-pill"><span class="vg-segs">' + segs + '</span>' + pHtml + '</div>';
        } else {
          var hasC = ch.color && ch.color !== 'base';
          var cc = cOf(ch.color);
          var pb = ch.particle ? cOf(ch.particle_color, 'var(--g-focus)') : (hasC ? cc : 'var(--vg-bd)');
          pillHtml = '<div class="vg-pill' + (hasC ? ' has-c' : '') + '" style="--pb:' + pb + ';--cc:' + cc + '"><span class="vg-w jp" style="color:' + cc + '">' + escH(ch.jp) + '</span>' + pHtml + '</div>';
        }
      }
      var relHtml = '';
      if (ch.target !== null && ch.target !== undefined && byId[ch.target] && ch.target !== ch.id) {
        var tgt = byId[ch.target];
        var tTxt = tgt.omitted ? (tgt.omitted_es || '(Omitido)') : (tgt.jp + (tgt.particle || ''));
        var ac = cOf(ch.arc_color, 'var(--vg-mut)');
        relHtml = '<div class="vg-lrel" style="--ac:' + ac + '"><span class="vg-lrel-tag">' + escH(ch.rel || 'modifica a') + '</span><span class="vg-lrel-arr">→</span><span class="vg-lrel-tgt jp">' + escH(tTxt) + '</span></div>';
      }
      var metaParts = [];
      if (ch.gloss) metaParts.push('<span class="vg-lgl">' + escH(ch.gloss) + '</span>');
      if (ch.explain) {
        var exC = ch.particle ? cOf(ch.particle_color, 'var(--g-focus)') : (ch.color && ch.color !== 'base' ? cOf(ch.color) : 'var(--vg-mut)');
        metaParts.push('<span class="vg-lex" style="color:' + exC + '">' + escH(ch.explain) + '</span>');
      }
      if (hasV) metaParts.push('<span class="vg-vj">ver verbos →</span>');
      html += '<div class="' + cls + '"' + jump + '><div class="vg-ltop">' + pillHtml +
        '<div class="vg-lmeta">' + metaParts.join('') + '</div></div>' + relHtml + '</div>';
    });
    html += '</div>';
    if (Array.isArray(b.notes) && b.notes.length) {
      html += '<div class="vg-notes">' + b.notes.map(function (n) { return '<div>' + boldH(n, bc) + '</div>'; }).join('') + '</div>';
    }
    html += '</div>';
  });
  html += '</div>';

  // Vista 2: Verbos Diseño A
  if (verbs.length > 0) {
    html += '<div class="vg-pane" data-pane="verbs">';
    verbs.forEach(function (v) {
      var d = v.chunk.decomp, bc = BAND_COLORS[v.band.kind] || 'var(--g-voice)';
      var hero = d.pieces.map(function (p) { return '<span style="color:' + cOf(p.color) + '">' + escH(p.jp) + '</span>'; }).join('');
      html += '<div class="vg-vcard" data-vkey="' + v.key + '" style="--bc:' + bc + '">' +
        '<div class="vg-vhero"><span class="vg-vword jp">' + hero + '</span>' +
        (d.base_jp ? '<span class="vg-vbase">Base: <b class="jp">' + escH(d.base_jp) + '</b>' + (d.base_es ? ' (' + escH(d.base_es) + ')' : '') + '</span>' : '') +
        '</div><div class="vg-flow">';
      var acc = '';
      d.pieces.forEach(function (p, pi) {
        var sc = cOf(p.color);
        var sb = (!p.color || p.color === 'base') ? 'var(--g-base-bg)' : sc;
        if (pi > 0) {
          html += '<div class="vg-conn" style="--sc:' + sc + ';--sb:' + sb + '"><span class="vg-arr">↓</span>' +
            '<span class="vg-add jp">+ ' + escH(p.jp) + '</span>' +
            '<span class="vg-kind">' + escH(p.kind) + (p.hint ? ' · ' + escH(p.hint) : '') + '</span></div>';
        }
        html += '<div class="vg-step' + (pi === d.pieces.length - 1 ? ' last' : '') + '" style="--sc:' + sc + '">' +
          '<div class="vg-smain"><span class="vg-sjp jp">' + (acc ? '<span class="old">' + escH(acc) + '</span>' : '') +
          '<span class="new">' + escH(p.jp) + '</span></span><span class="vg-eq">→</span>' +
          '<span class="vg-ses">' + boldH(p.es, sc) + '</span></div>' +
          (p.why ? '<div class="vg-why">' + boldH(p.why, sc) + '</div>' : '') +
          '</div>';
        acc += p.jp;
      });
      html += '</div></div>';
    });
    html += '</div>';
  }
  html += '</div>';

  function renderChunk(ch, bi) {
    var cls = 'vg-ch' + (ch.omitted ? ' ghost' : '') + (ch.core ? ' core' : '');
    if (ch.omitted) {
      return '<div class="' + cls + '" data-cid="' + ch.id + '">' +
        '<div class="vg-gcard" data-anchor="1"><span class="vg-ges">' + escH(ch.omitted_es || '(Omitido)') + '</span>' +
        (ch.jp ? '<span class="vg-gjp jp">' + escH(ch.jp) + '</span>' : '') + '</div></div>';
    }
    var pHtml = ch.particle ? '<span class="vg-pt" style="--pc:' + ((!ch.particle_color || ch.particle_color === 'base') ? 'var(--g-base-bg)' : cOf(ch.particle_color, 'var(--g-focus)')) + '">' + escH(ch.particle) + '</span>' : '';
    if (ch.decomp && Array.isArray(ch.decomp.pieces) && ch.decomp.pieces.length >= 2) {
      var segs = ch.decomp.pieces.map(function (p) {
        var sc = cOf(p.color);
        var sb = (!p.color || p.color === 'base') ? 'var(--g-base-bg)' : sc;
        return '<span class="vg-seg" style="--sc:' + sc + ';--sb:' + sb + '"><b class="jp">' + escH(p.jp) + '</b><i>' + escH(p.mini) + '</i></span>';
      }).join('');
      return '<div class="' + cls + ' has-v" data-cid="' + ch.id + '" data-jump="b' + bi + '-c' + ch.id + '">' +
        '<div class="vg-pill" data-anchor="1"><span class="vg-segs">' + segs + '</span>' + pHtml + '</div>' +
        '<span class="vg-vj">ver verbos →</span></div>';
    }
    var hasC = ch.color && ch.color !== 'base';
    var cc = cOf(ch.color);
    var pb = ch.particle ? cOf(ch.particle_color, 'var(--g-focus)') : (hasC ? cc : 'var(--vg-bd)');
    var exC = ch.particle ? cOf(ch.particle_color, 'var(--g-focus)') : (hasC ? cc : 'var(--vg-mut)');
    return '<div class="' + cls + '" data-cid="' + ch.id + '">' +
      '<div class="vg-pill' + (hasC ? ' has-c' : '') + '" data-anchor="1" style="--pb:' + pb + ';--cc:' + cc + '"><span class="vg-w jp" style="color:' + cc + '">' + escH(ch.jp) + '</span>' + pHtml + '</div>' +
      (ch.gloss ? '<span class="vg-gl">' + escH(ch.gloss) + '</span>' : '') +
      (ch.explain ? '<span class="vg-ex" style="color:' + exC + '">' + escH(ch.explain) + '</span>' : '') +
      '</div>';
  }

  host.innerHTML = html;
  var fb = root.querySelector('.vx-graph-fallback');
  if (fb) fb.style.display = 'none';

  // Pestañas Mapa / Verbos
  var userPickedTab = false;
  function setTab(name, focusKey, manual) {
    if (manual) userPickedTab = true;
    host.querySelectorAll('.vg-tab').forEach(function (t) { t.classList.toggle('on', t.getAttribute('data-tab') === name); });
    host.querySelectorAll('.vg-pane').forEach(function (p) { p.classList.toggle('on', p.getAttribute('data-pane') === name); });
    if (name === 'map') {
      requestAnimationFrame(drawAllArcs);
    } else if (focusKey) {
      var vc = host.querySelector('.vg-vcard[data-vkey="' + focusKey + '"]');
      if (vc) { vc.scrollIntoView({ behavior: 'smooth', block: 'nearest' }); }
    }
  }
  host.querySelectorAll('.vg-tab').forEach(function (t) {
    t.addEventListener('mousedown', function (e) { e.preventDefault(); });
    t.addEventListener('click', function () { setTab(t.getAttribute('data-tab'), null, true); });
  });
  host.querySelectorAll('.vg-ch.has-v, .vg-li.has-v').forEach(function (el) {
    el.addEventListener('click', function (e) { e.stopPropagation(); setTab('verbs', el.getAttribute('data-jump'), true); });
  });

  // Dibujo de arcos SVG kakari-uke con niveles anti-solape
  function drawAllArcs() {
    var ns = 'http://www.w3.org/2000/svg';
    host.querySelectorAll('.vg-stage').forEach(function (stage) {
      var bi = Number(stage.getAttribute('data-bi'));
      var band = graph.bands[bi];
      if (!band) return;
      var row = stage.querySelector('.vg-row');
      var svg = stage.querySelector('.vg-arcs');
      if (!row || !svg) return;
      var sr0 = stage.getBoundingClientRect();
      if (sr0.width <= 0) return;

      var pos = {};
      (band.chunks || []).forEach(function (c, idx) { pos[c.id] = idx; });
      var arcs = (band.chunks || []).filter(function (c) {
        return c.target !== null && c.target !== undefined && pos[c.target] !== undefined && c.target !== c.id;
      }).map(function (c) {
        return {
          from: c.id, to: c.target, fromPos: pos[c.id], toPos: pos[c.target],
          label: c.rel || '', color: cOf(c.arc_color, 'var(--g-base)'), ghost: !!c.omitted,
          span: Math.abs(pos[c.target] - pos[c.id]), tier: 0, minX: 0, maxX: 0
        };
      });
      arcs.sort(function (a, b) { return a.span - b.span || a.fromPos - b.fromPos; });

      var incoming = {}, outgoing = {};
      arcs.forEach(function (a) {
        if (!incoming[a.to]) incoming[a.to] = [];
        incoming[a.to].push(a);
        outgoing[a.from] = true;
      });
      Object.keys(incoming).forEach(function (k) {
        incoming[k].sort(function (a, b) { return b.fromPos - a.fromPos; });
      });
      function slotRatios(a) {
        var fromR = incoming[a.from] ? 0.74 : 0.5;
        var inList = incoming[a.to] || [a];
        var idx = inList.indexOf(a);
        var hasOut = !!outgoing[a.to];
        var minR = hasOut ? 0.2 : 0.18, maxR = hasOut ? 0.56 : 0.82;
        var toR = inList.length === 1 ? (hasOut ? 0.35 : 0.5) : minR + (idx / (inList.length - 1)) * (maxR - minR);
        return [fromR, toR];
      }

      var pre = {};
      (band.chunks || []).forEach(function (c) {
        var el = row.querySelector('.vg-ch[data-cid="' + c.id + '"] [data-anchor="1"]');
        if (el) pre[c.id] = el.getBoundingClientRect();
      });
      var tiers = [];
      arcs.forEach(function (a) {
        var r1 = pre[a.from], r2 = pre[a.to];
        if (!r1 || !r2) return;
        var srts = slotRatios(a);
        var cx1 = r1.left - sr0.left + r1.width * srts[0], cx2 = r2.left - sr0.left + r2.width * srts[1];
        var mid = (cx1 + cx2) / 2, half = (a.label.length * 6.2 + 18) / 2;
        a.minX = Math.min(cx1, cx2, mid - half); a.maxX = Math.max(cx1, cx2, mid + half);
        var ti = 0;
        while (true) {
          if (!tiers[ti]) tiers[ti] = [];
          var hit = tiers[ti].some(function (o) { return !(a.maxX + 6 <= o.minX || a.minX >= o.maxX + 6); });
          if (!hit) { tiers[ti].push(a); a.tier = ti; break; }
          ti++;
        }
      });
      var maxT = arcs.length ? Math.max.apply(null, arcs.map(function (a) { return a.tier; })) : -1;
      row.style.paddingTop = maxT >= 0 ? (22 + maxT * 25 + 18) + 'px' : '8px';

      var sr = stage.getBoundingClientRect();
      svg.setAttribute('width', String(Math.ceil(row.scrollWidth)));
      svg.setAttribute('height', String(Math.ceil(row.offsetHeight)));
      svg.innerHTML = '';
      var rects = {};
      (band.chunks || []).forEach(function (c) {
        var el = row.querySelector('.vg-ch[data-cid="' + c.id + '"] [data-anchor="1"]');
        if (el) rects[c.id] = el.getBoundingClientRect();
      });
      arcs.forEach(function (a) {
        var r1 = rects[a.from], r2 = rects[a.to];
        if (!r1 || !r2) return;
        var srts = slotRatios(a);
        var x1 = r1.left - sr.left + r1.width * srts[0], y1 = r1.top - sr.top - 2;
        var x2 = r2.left - sr.left + r2.width * srts[1], y2 = r2.top - sr.top - 3;
        var peakY = Math.min(y1, y2) - (20 + a.tier * 25);
        var cy = (peakY - 0.125 * (y1 + y2)) / 0.75;
        var g = document.createElementNS(ns, 'g');
        g.setAttribute('class', 'vg-ag');
        g.setAttribute('data-f', String(a.from)); g.setAttribute('data-t', String(a.to));
        var p = document.createElementNS(ns, 'path');
        p.setAttribute('class', 'vg-ap' + (a.ghost ? ' ghost' : ''));
        p.setAttribute('d', 'M ' + x1.toFixed(1) + ',' + y1.toFixed(1) + ' C ' + x1.toFixed(1) + ',' + cy.toFixed(1) + ' ' + x2.toFixed(1) + ',' + cy.toFixed(1) + ' ' + x2.toFixed(1) + ',' + y2.toFixed(1));
        p.setAttribute('stroke', a.color);
        g.appendChild(p);
        var arr = document.createElementNS(ns, 'path');
        arr.setAttribute('d', 'M ' + (x2 - 3.5).toFixed(1) + ',' + (y2 - 5).toFixed(1) + ' L ' + x2.toFixed(1) + ',' + (y2 + 1).toFixed(1) + ' L ' + (x2 + 3.5).toFixed(1) + ',' + (y2 - 5).toFixed(1) + ' Z');
        arr.setAttribute('fill', a.color);
        g.appendChild(arr);
        if (a.label) {
          var txt = document.createElementNS(ns, 'text');
          txt.setAttribute('class', 'vg-at');
          txt.setAttribute('x', ((x1 + x2) / 2).toFixed(1));
          txt.setAttribute('y', peakY.toFixed(1));
          txt.setAttribute('fill', a.color);
          txt.textContent = a.label;
          g.appendChild(txt);
          svg.appendChild(g);
          var bb = txt.getBBox();
          var bg = document.createElementNS(ns, 'rect');
          bg.setAttribute('class', 'vg-abg');
          bg.setAttribute('x', (bb.x - 5).toFixed(1)); bg.setAttribute('y', (bb.y - 2).toFixed(1));
          bg.setAttribute('width', (bb.width + 10).toFixed(1)); bg.setAttribute('height', (bb.height + 4).toFixed(1));
          bg.setAttribute('stroke', a.color);
          g.insertBefore(bg, txt);
        } else {
          svg.appendChild(g);
        }
      });
    });
  }

  function syncScrollHints(autoSwitchMobile) {
    var anyBigOverflow = false;
    host.querySelectorAll('.vg-pane[data-pane="map"] .vg-band').forEach(function (bandEl) {
      var sc = bandEl.querySelector('.vg-scroll');
      if (!sc || sc.clientWidth <= 0) return;
      var ov = sc.scrollWidth - sc.clientWidth;
      var hasOv = ov > 8;
      bandEl.classList.toggle('has-scroll', hasOv);
      bandEl.classList.toggle('at-end', !hasOv || sc.scrollLeft + sc.clientWidth >= sc.scrollWidth - 6);
      if (ov > 28) anyBigOverflow = true;
    });
    if (autoSwitchMobile && !userPickedTab && window.innerWidth <= 520 && anyBigOverflow) {
      setTab('list', null, false);
    }
  }
  host.querySelectorAll('.vg-scroll').forEach(function (sc) {
    sc.addEventListener('scroll', function () { syncScrollHints(false); }, { passive: true });
  });

  requestAnimationFrame(function () { drawAllArcs(); syncScrollHints(true); });
  window.addEventListener('resize', function () { requestAnimationFrame(function () { drawAllArcs(); syncScrollHints(false); }); });
  root.querySelectorAll('details').forEach(function (dt) {
    dt.addEventListener('toggle', function () { if (dt.open) requestAnimationFrame(function () { drawAllArcs(); syncScrollHints(true); }); });
  });
})();
</script>
"#;

/* ------------------------------------------------------------------ */
/* CSS común (8 colores oficiales, Click Card, Gráfico v2 y móvil)     */
/* ------------------------------------------------------------------ */

const BASE_CSS: &str = r#"
.card {
  margin: 0; padding: 0; text-align: left;
  font-family: "Segoe UI", "Hiragino Sans", "Yu Gothic UI", "Noto Sans JP", sans-serif;
  --g-base: #334155; --g-base-bg: #334155; --g-voice: #0284c7; --g-voice2: #4f46e5; --g-desire: #7c3aed;
  --g-neg: #e11d48; --g-past: #d97706; --g-tone: #ea580c; --g-focus: #059669;
  --vg-bg: rgba(255,255,255,.78); --vg-card: #ffffff; --vg-bd: rgba(100,116,139,.25); --vg-ink: #1e293b; --vg-mut: #64748b;
}
.nightMode.card, .night_mode .card, .nightMode .card, .v.escena {
  --g-base: #cbd5e1; --g-base-bg: #475569; --g-voice: #38bdf8; --g-voice2: #818cf8; --g-desire: #a78bfa;
  --g-neg: #fb7185; --g-past: #fbbf24; --g-tone: #fb923c; --g-focus: #34d399;
  --vg-bg: rgba(15,23,42,.62); --vg-card: rgba(30,41,59,.88); --vg-bd: rgba(148,163,184,.24); --vg-ink: #eef2ff; --vg-mut: #94a3b8;
}
.v { box-sizing: border-box; max-width: 860px; margin: 0 auto; padding: 20px 16px 26px; line-height: 1.55; }
.v img { max-width: 100%; height: auto; display: block; }
.v ol { margin: 4px 0 0; padding-left: 22px; }
.v li { margin: 2px 0; }
.v ruby rt { font-size: .5em; opacity: .75; }
.v .jp { font-family: "Hiragino Sans", "Yu Gothic UI", "Meiryo", "Noto Sans JP", sans-serif; }
.v .v-audio { margin-top: 14px; }
.v .v-audio:empty, .v .v-game:empty, .v .vx-scene:empty, .v .vx-note:empty { display: none; }
.replay-button svg { width: 34px; height: 34px; }

/* Click Card: pista táctil en el anverso de tarjetas de palabra */
.vx-hint-wrap { margin-top: 14px; text-align: center; }
.vx-hint-btn {
  display: inline-flex; align-items: center; gap: 6px; padding: 7px 16px; border-radius: 999px;
  border: 1px solid rgba(128,128,128,.35); background: rgba(128,128,128,.12); color: inherit;
  font: 700 13px/1.2 inherit; cursor: pointer;
}
.vx-hint-sent { display: none; margin-top: 12px; }
.v.hint-open .vx-hint-sent { display: block; }

/* Botón compacto para escuchar la frase bajo demanda en tarjetas de palabra */
.vx-saud-row { margin-top: 8px; display: flex; justify-content: center; }
.vx-saud-btn {
  display: inline-flex; align-items: center; gap: 5px; padding: 4px 11px; border-radius: 999px;
  border: 1px solid rgba(128,128,128,.38); background: rgba(128,128,128,.13); color: inherit;
  font: 700 12px/1.2 inherit; cursor: pointer; transition: background .15s, border-color .15s, transform .12s;
}
.vx-saud-btn:hover { background: rgba(128,128,128,.22); }
.vx-saud-btn:active { transform: scale(.96); }
.vx-saud-btn.playing { border-color: var(--g-voice); background: color-mix(in srgb, var(--g-voice) 20%, transparent); color: var(--g-voice); }
.vx-saud-ic { font-size: 11px; line-height: 1; }
.vx-word-tap { cursor: pointer; }
.vx-waud-btn {
  display: inline-flex; align-items: center; justify-content: center; gap: 5px;
  margin-top: 6px; padding: 5px 13px; border-radius: 999px;
  border: 1px solid rgba(128,128,128,.35); background: rgba(128,128,128,.12); color: inherit;
  font: 700 12.5px/1.2 inherit; cursor: pointer;
}
.vx-waud-btn:hover { background: rgba(128,128,128,.22); }

/* Escena y nota personal */
.vx-scene {
  margin: 10px 0 6px; padding: 8px 12px; border-radius: 10px; font-size: 13.5px; text-align: left;
  background: rgba(128,128,128,.1); border-left: 3px solid var(--g-voice);
}
.vx-note {
  margin: 10px 0 0; padding: 8px 12px; border-radius: 10px; font-size: 13.5px; text-align: left;
  background: rgba(217,119,6,.12); border-left: 3px solid var(--g-past);
}

/* Ficha de palabra, vocabulario y explicación estática */
.vx-meta { display: flex; gap: 6px; flex-wrap: wrap; margin: 4px 0 8px; }
.vx-pos, .vx-freq { font-size: 12px; padding: 2px 9px; border-radius: 999px; border: 1px solid currentColor; opacity: .75; }
.vx-senses { margin: 0; padding-left: 22px; text-align: left; }
.vx-tags i { font-style: normal; font-size: 11px; padding: 0 6px; margin-right: 4px; border-radius: 4px; background: rgba(128,128,128,.18); }
.vx-kanji { display: flex; gap: 8px; flex-wrap: wrap; margin-top: 10px; }
.vx-k { display: flex; flex-direction: column; align-items: center; min-width: 72px; max-width: 120px; padding: 6px 8px; border-radius: 8px; background: rgba(128,128,128,.1); }
.vx-kc { font-size: 26px; line-height: 1.2; }
.vx-km { font-size: 12px; text-align: center; }
.vx-kr { font-size: 11px; opacity: .6; text-align: center; }
.vx-words { display: grid; grid-template-columns: repeat(auto-fill, minmax(145px, 1fr)); gap: 8px; text-align: left; }
.vx-w { padding: 8px 10px; border-radius: 8px; background: rgba(128,128,128,.1); }
.vx-wt { font-size: 18px; }
.vx-wt rt { font-size: 10px; }
.vx-wg { font-size: 13px; opacity: .75; line-height: 1.35; }
.vx-h { display: block; font-size: 11px; text-transform: uppercase; letter-spacing: .06em; opacity: .6; margin: 10px 0 4px; }
.vx-chain { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 8px; }
.vx-c { display: inline-flex; flex-direction: column; padding: 4px 9px; border-radius: 8px; background: rgba(128,128,128,.12); border-bottom: 2px solid currentColor; }
.vx-c small { font-size: 11px; opacity: .75; }
.vx-pt { font-style: normal; font-size: .85em; padding: 0 5px; margin-left: 3px; border-radius: 999px; background: rgba(128,128,128,.2); }
.vx-cg-base { border-color: var(--g-base); } .vx-cg-voice { border-color: var(--g-voice); }
.vx-cg-voice2 { border-color: var(--g-voice2); } .vx-cg-desire { border-color: var(--g-desire); }
.vx-cg-neg { border-color: var(--g-neg); } .vx-cg-past { border-color: var(--g-past); }
.vx-cg-tone { border-color: var(--g-tone); } .vx-cg-focus { border-color: var(--g-focus); }
.vx-bnote { font-size: 13px; opacity: .82; margin-top: 6px; }
.vx-notes { margin: 8px 0 0; padding-left: 20px; font-size: 14px; }
.vx-g { font-size: 14px; margin: 2px 0; }
.vx-g b { margin-right: 8px; }

/* Desplegable genérico del gráfico v2 */
.vx-gfold { margin-top: 14px; border-radius: 12px; background: var(--vg-bg); border: 1px solid var(--vg-bd); text-align: left; }
.vx-gfold > summary { list-style: none; cursor: pointer; padding: 10px 14px; font-size: 13px; font-weight: 700; opacity: .88; user-select: none; }
.vx-gfold > summary::-webkit-details-marker { display: none; }
.vx-gfold > summary::before { content: "▸"; display: inline-block; margin-right: 7px; color: var(--g-voice); transition: transform .2s; }
.vx-gfold[open] > summary::before { transform: rotate(90deg); }
.vx-gfold-in { padding: 4px 12px 12px; }

/* Renderizador interactivo Gráfico v2 (Mapa + Verbos Diseño A) */
.vg-wrap { text-align: left; color: var(--vg-ink); margin-top: 8px; }
.vg-tabs { display: inline-flex; gap: 4px; padding: 3px; border-radius: 999px; background: rgba(128,128,128,.14); margin-bottom: 10px; }
.vg-tab { border: 0; background: transparent; color: inherit; font: 700 12.5px/1 inherit; padding: 6px 13px; border-radius: 999px; cursor: pointer; opacity: .75; }
.vg-tab.on { background: var(--vg-card); opacity: 1; box-shadow: 0 1px 4px rgba(0,0,0,.18); }
.vg-cnt { display: inline-block; margin-left: 3px; padding: 1px 6px; border-radius: 999px; font-size: 11px; background: rgba(128,128,128,.2); }
.vg-pane { display: none; } .vg-pane.on { display: block; }
.vg-band { margin-bottom: 10px; padding: 10px 10px 8px; border-radius: 12px; background: var(--vg-bg); border: 1px solid var(--vg-bd); border-left: 4px solid var(--bc); }
.vg-bhead { display: flex; align-items: center; gap: 6px; margin-bottom: 6px; font-size: 12px; font-weight: 700; }
.vg-bhead-solo { display: none; justify-content: flex-end; margin-bottom: 2px; }
.vg-band.has-scroll .vg-bhead-solo { display: flex; }
.vg-shint { display: none; margin-left: auto; font-size: 10px; font-weight: 700; color: var(--g-voice); padding: 1px 7px; border-radius: 999px; background: rgba(56,189,248,.12); }
.vg-band.has-scroll:not(.at-end) .vg-shint { display: inline-flex; }
.vg-bid { width: 20px; height: 20px; border-radius: 6px; display: inline-flex; align-items: center; justify-content: center; color: #fff; background: var(--bc); font-size: 11px; }
.vg-brole { color: var(--vg-mut); }
.vg-scroll-wrap { position: relative; }
.vg-scroll-wrap::after { content: ""; position: absolute; top: 0; right: 0; bottom: 4px; width: 26px; pointer-events: none; opacity: 0; transition: opacity .2s;
  background: linear-gradient(90deg, transparent, var(--vg-card)); border-radius: 0 8px 8px 0; }
.vg-band.has-scroll:not(.at-end) .vg-scroll-wrap::after { opacity: .88; }
.vg-scroll { overflow-x: auto; -webkit-overflow-scrolling: touch; padding-bottom: 4px; }
.vg-stage { position: relative; display: inline-block; min-width: 100%; }
.vg-arcs { position: absolute; left: 0; top: 0; pointer-events: none; overflow: visible; }
.vg-ap { fill: none; stroke-width: 1.7; opacity: .82; }
.vg-ap.ghost { stroke-dasharray: 4 3; opacity: .6; }
.vg-abg { fill: var(--vg-card); rx: 6; ry: 6; stroke-width: 1; opacity: .94; }
.vg-at { font-size: 10.5px; font-weight: 700; text-anchor: middle; dominant-baseline: central; }
.vg-row { display: inline-flex; align-items: flex-start; gap: 8px; position: relative; z-index: 1; padding: 8px 2px 2px; }
.vg-grp { position: relative; display: inline-flex; align-items: flex-start; gap: 6px; padding: 6px 8px 18px; border-radius: 10px; border: 1.5px dashed var(--vg-bd); background: rgba(128,128,128,.05); }
.vg-glabel { position: absolute; left: 8px; bottom: 3px; font-size: 10px; font-weight: 700; color: var(--vg-mut); white-space: nowrap; }
.vg-ch { display: inline-flex; flex-direction: column; align-items: center; gap: 3px; flex-shrink: 0; }
.vg-ch.has-v { cursor: pointer; }
.vg-pill { display: inline-flex; align-items: stretch; border-radius: 10px; background: var(--vg-card); border: 2px solid var(--pb, var(--vg-bd)); overflow: hidden; box-shadow: 0 2px 6px rgba(0,0,0,.08); }
.vg-pill.has-c { background: color-mix(in srgb, var(--cc) 11%, var(--vg-card)); border-bottom-width: 3px; }
.vg-ch.core .vg-pill { box-shadow: 0 0 0 1.5px var(--bc), 0 3px 10px rgba(0,0,0,.14); }
.vg-w { padding: 5px 9px; font-size: 17px; font-weight: 700; line-height: 1.25; }
.vg-pt { display: inline-flex; align-items: center; padding: 0 7px; font-size: 14px; font-weight: 800; color: #fff; background: var(--pc); }
.vg-segs { display: inline-flex; align-items: stretch; }
.vg-seg { display: inline-flex; flex-direction: column; align-items: center; background: color-mix(in srgb, var(--sc) 12%, transparent); }
.vg-seg + .vg-seg { border-left: 1px dashed rgba(100,116,139,.4); }
.vg-seg b { font-size: 16px; color: var(--sc); line-height: 1.2; padding: 4px 6px 3px; }
.vg-seg i { width: 100%; text-align: center; font-style: normal; font-size: 10px; font-weight: 800; color: #fff; background: var(--sb, var(--sc)); padding: 1.5px 5px; line-height: 1.2; }
.vg-gl { font-size: 11.5px; color: var(--vg-ink); opacity: .88; max-width: 128px; text-align: center; line-height: 1.25; }
.vg-ex { font-size: 10px; font-weight: 700; opacity: .9; max-width: 128px; text-align: center; line-height: 1.2; }
.vg-vj { font-size: 10px; font-weight: 700; color: var(--g-voice); }
.vg-gcard { display: inline-flex; flex-direction: column; align-items: center; padding: 5px 9px; border-radius: 10px; border: 1.5px dashed var(--g-voice); color: var(--g-voice); background: rgba(2,132,199,.07); }
.vg-ges { font-size: 12px; font-weight: 800; }
.vg-gjp { font-size: 11px; opacity: .75; }
.vg-notes { margin-top: 6px; font-size: 12.5px; color: var(--vg-mut); display: grid; gap: 3px; }

/* Vista Vertical (móvil sin scroll horizontal) */
.vg-vlist { display: flex; flex-direction: column; gap: 7px; }
.vg-li { padding: 8px 9px; border-radius: 10px; background: var(--vg-card); border: 1px solid var(--vg-bd); display: flex; flex-direction: column; gap: 5px; }
.vg-li.core { box-shadow: inset 3px 0 0 var(--bc); }
.vg-li.has-v { cursor: pointer; }
.vg-ltop { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
.vg-lmeta { display: flex; flex-direction: column; gap: 1px; min-width: 0; flex: 1 1 110px; }
.vg-lgl { font-size: 13px; font-weight: 700; color: var(--vg-ink); line-height: 1.25; }
.vg-lex { font-size: 11px; font-weight: 600; line-height: 1.25; }
.vg-lrel { display: inline-flex; flex-wrap: wrap; align-items: center; gap: 5px; font-size: 11px; color: var(--vg-mut); padding-top: 3px; border-top: 1px dashed var(--vg-bd); }
.vg-lrel-tag { padding: 1px 7px; border-radius: 999px; font-weight: 700; color: var(--ac); border: 1px solid var(--ac); background: color-mix(in srgb, var(--ac) 12%, transparent); }
.vg-lrel-arr { color: var(--ac); font-weight: 800; }
.vg-lrel-tgt { color: var(--vg-ink); font-weight: 700; }

/* Verbos Diseño A */
.vg-vcard { margin-bottom: 10px; padding: 11px 12px; border-radius: 12px; background: var(--vg-card); border: 1px solid var(--vg-bd); border-top: 3px solid var(--bc); }
.vg-vhero { display: flex; flex-wrap: wrap; align-items: baseline; justify-content: space-between; gap: 8px; margin-bottom: 8px; }
.vg-vword { font-size: 22px; font-weight: 800; line-height: 1.3; }
.vg-vbase { font-size: 12px; padding: 2px 8px; border-radius: 999px; background: rgba(128,128,128,.12); color: var(--vg-mut); }
.vg-flow { display: flex; flex-direction: column; gap: 4px; }
.vg-conn { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; padding-left: 8px; font-size: 11.5px; }
.vg-arr { color: var(--sc); font-weight: 900; }
.vg-add { padding: 1px 7px; border-radius: 999px; font-weight: 800; color: #fff; background: var(--sb, var(--sc)); font-size: 11.5px; }
.vg-kind { color: var(--vg-mut); font-weight: 600; }
.vg-step { padding: 7px 10px; border-radius: 9px; background: color-mix(in srgb, var(--sc) 8%, var(--vg-card)); border-left: 4px solid var(--sc); }
.vg-step.last { background: color-mix(in srgb, var(--sc) 13%, var(--vg-card)); }
.vg-smain { display: flex; flex-wrap: wrap; align-items: baseline; gap: 6px; font-size: 14.5px; }
.vg-sjp { font-weight: 800; font-size: 15.5px; }
.vg-sjp .old { opacity: .55; }
.vg-sjp .new { color: var(--sc); }
.vg-eq { opacity: .45; }
.vg-why { margin-top: 3px; font-size: 12px; color: var(--vg-mut); line-height: 1.35; }

@media (max-width: 520px) {
  .v { padding: 10px 8px 20px; }
  .vx-gfold-in { padding: 4px 6px 10px; }
  .vg-band { padding: 8px 7px 7px; }
  .vg-row { gap: 5px; }
  .vg-w { font-size: 14.5px; padding: 4px 6px; }
  .vg-pt { font-size: 12.5px; padding: 0 5px; }
  .vg-seg b { font-size: 14px; padding: 3px 5px 2px; }
  .vg-seg i { font-size: 9px; padding: 1px 4px; }
  .vg-gl { font-size: 10.5px; max-width: 102px; }
  .vg-ex { font-size: 9.5px; max-width: 102px; }
  .vg-at { font-size: 9.5px; }
  .vg-vword { font-size: 19px; }
}
"#;

/* ------------------------------------------------------------------ */
/* 1. Limpio: palabra grande centrada, pista opcional; detrás gráfico  */
/* ------------------------------------------------------------------ */

const LIMPIO_FRONT: &str = r#"
<div class="v limpio">
  <div class="v-game">{{Juego}}</div>
  {{^EsFrase}}
  <div class="w jp vx-word-tap vx-word-replay">{{Expresion}}</div>
  {{#PistaFrase}}
  <div class="vx-hint-wrap">
    <button type="button" class="vx-hint-btn" tabindex="-1">Ver frase de pista</button>
    <div class="vx-hint-sent">
      <div class="s jp">{{Frase}}</div>
      {{#AudioFraseArchivo}}<div class="vx-saud-row"><button type="button" class="vx-saud-btn" data-src="{{AudioFraseArchivo}}" tabindex="-1"><span class="vx-saud-ic">♪</span><span>Escuchar frase</span></button></div>{{/AudioFraseArchivo}}
    </div>
  </div>
  {{/PistaFrase}}
  {{^PistaFrase}}
  <div class="s jp">{{Frase}}</div>
  {{#AudioFraseArchivo}}<div class="vx-saud-row"><button type="button" class="vx-saud-btn" data-src="{{AudioFraseArchivo}}" tabindex="-1"><span class="vx-saud-ic">♪</span><span>Escuchar frase</span></button></div>{{/AudioFraseArchivo}}
  {{/PistaFrase}}
  <div class="v-audio">{{AudioPalabra}}</div>
  {{/EsFrase}}
  {{#EsFrase}}
  <div class="s big jp">{{Frase}}</div>
  <div class="v-audio">{{Audio}}</div>
  {{/EsFrase}}
</div>
"#;

const LIMPIO_BACK: &str = r#"
<div class="v limpio">
  <div class="v-game">{{Juego}}</div>
  {{^EsFrase}}
  <div class="w jp vx-word-tap vx-word-replay"><ruby>{{Expresion}}<rt>{{Lectura}}</rt></ruby></div>
  <div class="s jp">{{furigana:FraseFurigana}}</div>
  {{#AudioFraseArchivo}}<div class="vx-saud-row"><button type="button" class="vx-saud-btn" data-src="{{AudioFraseArchivo}}" tabindex="-1"><span class="vx-saud-ic">♪</span><span>Escuchar frase</span></button></div>{{/AudioFraseArchivo}}
  <hr>
  <div class="def">{{Significado}}</div>
  {{#Traduccion}}<div class="tr">{{Traduccion}}</div>{{/Traduccion}}
  {{#Escena}}<div class="vx-scene">{{Escena}}</div>{{/Escena}}
  {{#Nota}}<div class="vx-note">{{Nota}}</div>{{/Nota}}
  {{#GraficoJSON}}
  <details class="vx-gfold"><summary>Mapa y verbos de la frase</summary><div class="vx-gfold-in"><div class="vx-graph-host"></div><div class="vx-graph-fallback">{{Explicacion}}</div></div></details>
  {{/GraficoJSON}}
  {{^GraficoJSON}}{{#Explicacion}}
  <details class="vx-gfold"><summary>Explicación de la frase</summary><div class="vx-gfold-in">{{Explicacion}}</div></details>
  {{/Explicacion}}{{/GraficoJSON}}
  {{#Captura}}<div class="shot">{{Captura}}</div>{{/Captura}}
  <div class="v-audio">{{AudioPalabra}}</div>
  {{/EsFrase}}
  {{#EsFrase}}
  <div class="s big jp">{{furigana:FraseFurigana}}</div>
  <hr>
  {{#Traduccion}}<div class="tr main">{{Traduccion}}</div>{{/Traduccion}}
  {{#Escena}}<div class="vx-scene">{{Escena}}</div>{{/Escena}}
  {{#Nota}}<div class="vx-note">{{Nota}}</div>{{/Nota}}
  {{#GraficoJSON}}<div class="vx-graph-host"></div>{{/GraficoJSON}}
  <div class="vx-graph-fallback">{{Explicacion}}</div>
  {{#Vocabulario}}
  <details class="vx-gfold"><summary>Vocabulario de la frase</summary><div class="vx-gfold-in words jp">{{Vocabulario}}</div></details>
  {{/Vocabulario}}
  {{#Captura}}<div class="shot">{{Captura}}</div>{{/Captura}}
  <div class="v-audio">{{Audio}}</div>
  {{/EsFrase}}
  <div class="vx-gdata" hidden>{{GraficoJSON}}</div>
</div>
"#;

const LIMPIO_CSS: &str = r#"
.card { background: #fafaf8; color: #1d1d1f; }
.nightMode.card, .night_mode .card, .nightMode .card { background: #1c1c1e; color: #ececec; }
.limpio { text-align: center; }
.limpio .v-game { font-size: 12px; letter-spacing: .08em; text-transform: uppercase; opacity: .45; margin-bottom: 14px; }
.limpio .w { font-size: 52px; font-weight: 600; line-height: 1.25; margin: 6px 0 12px; }
.limpio .w rt { font-size: 18px; }
.limpio .s { font-size: 21px; }
.limpio .s.big { font-size: 28px; margin: 16px 0; }
.limpio .s b { color: #d4572a; }
.nightMode .limpio .s b, .night_mode .limpio .s b { color: #ff8a5c; }
.limpio hr { border: 0; border-top: 1px solid rgba(128,128,128,.25); margin: 18px auto; width: 60%; }
.limpio .def { display: inline-block; text-align: left; font-size: 17px; }
.limpio .tr { margin-top: 12px; font-size: 16px; opacity: .75; font-style: italic; }
.limpio .tr.main { font-size: 20px; opacity: .95; font-style: normal; font-weight: 700; margin: 0 0 10px; }
.limpio .words { font-size: 15px; }
.limpio .shot { margin: 18px auto 0; max-width: 520px; }
.limpio .shot img { margin: 0 auto; border-radius: 10px; box-shadow: 0 4px 18px rgba(0,0,0,.18); }
"#;

/* ------------------------------------------------------------------ */
/* 2. Escena de juego: Click Card limpio o diálogo de novela visual    */
/* ------------------------------------------------------------------ */

const ESCENA_FRONT: &str = r#"
<div class="v escena{{#PistaFrase}} click-mode{{/PistaFrase}}{{#EsFrase}} is-sentence{{/EsFrase}}">
  <div class="amb">{{Captura}}</div>
  {{^EsFrase}}{{#PistaFrase}}
  <div class="word-hero">
    <div class="v-game">{{Juego}}</div>
    <div class="ask-word jp vx-word-tap vx-word-replay">{{Expresion}}</div>
    {{#AudioPalabra}}
    <div class="vx-waud-row"><button type="button" class="vx-waud-btn vx-word-replay" tabindex="-1">▶ Escuchar palabra</button></div>
    {{/AudioPalabra}}
    <div class="vx-hint-wrap">
      <button type="button" class="vx-hint-btn" tabindex="-1">Ver frase de pista</button>
    </div>
  </div>
  {{/PistaFrase}}{{/EsFrase}}
  <div class="stage{{^Captura}} noimg{{/Captura}}{{#PistaFrase}} vx-hint-sent{{/PistaFrase}}">
    <div class="bg">{{Captura}}</div>
    <div class="box">
      <div class="name">{{Juego}}</div>
      <div class="s jp tw">{{Frase}}</div>
      {{^EsFrase}}{{#AudioFraseArchivo}}
      <div class="box-saud"><button type="button" class="vx-saud-btn" data-src="{{AudioFraseArchivo}}" tabindex="-1" aria-label="Escuchar frase"><span class="vx-saud-ic">♪</span><span>Frase</span></button></div>
      {{/AudioFraseArchivo}}{{/EsFrase}}
      {{#EsFrase}}<div class="more">▼</div>{{/EsFrase}}
      {{^EsFrase}}{{^AudioFraseArchivo}}<div class="more">▼</div>{{/AudioFraseArchivo}}{{/EsFrase}}
    </div>
  </div>
  {{^EsFrase}}{{^PistaFrase}}
  <div class="ask">¿Qué significa <span class="jp vx-word-tap vx-word-replay">{{Expresion}}</span>?</div>
  {{#AudioPalabra}}<div class="vx-waud-row" style="text-align:center"><button type="button" class="vx-waud-btn vx-word-replay" tabindex="-1">▶ Escuchar palabra</button></div>{{/AudioPalabra}}
  {{/PistaFrase}}{{/EsFrase}}
  {{#EsFrase}}<div class="ask">¿Qué dice?</div>{{/EsFrase}}
  <div class="aud">{{^EsFrase}}{{AudioPalabra}}{{/EsFrase}}{{#EsFrase}}{{Audio}}{{/EsFrase}}</div>
  <div class="lb"></div>
</div>
"#;

const ESCENA_BACK: &str = r#"
<div class="v escena back{{#EsFrase}} is-sentence{{/EsFrase}}">
  <div class="amb">{{Captura}}</div>
  <div class="stage{{^Captura}} noimg{{/Captura}}">
    <div class="bg">{{Captura}}</div>
    <div class="box">
      <div class="name">{{Juego}}</div>
      <div class="s jp furi">{{furigana:FraseFurigana}}</div>
      {{#Traduccion}}<div class="trw"><div class="tr">{{Traduccion}}</div></div>{{/Traduccion}}
      {{#EsFrase}}{{#Audio}}<div class="more">♪</div>{{/Audio}}{{/EsFrase}}
      {{^EsFrase}}{{#AudioFraseArchivo}}
      <div class="box-saud"><button type="button" class="vx-saud-btn" data-src="{{AudioFraseArchivo}}" tabindex="-1" aria-label="Escuchar frase"><span class="vx-saud-ic">♪</span><span>Frase</span></button></div>
      {{/AudioFraseArchivo}}{{/EsFrase}}
    </div>
  </div>
  <div class="tools">
    <button type="button" class="t-furi" tabindex="-1">ふりがな</button>
    {{^EsFrase}}
    {{#AudioPalabra}}<button type="button" class="t-audio" tabindex="-1">▶ Palabra</button>{{/AudioPalabra}}
    {{#AudioFraseArchivo}}<button type="button" class="t-saud vx-saud-btn" data-src="{{AudioFraseArchivo}}" tabindex="-1"><span class="vx-saud-ic">♪</span><span>Frase</span></button>{{/AudioFraseArchivo}}
    {{/EsFrase}}
    {{#EsFrase}}
    {{#Audio}}<button type="button" class="t-audio" tabindex="-1">▶ Escuchar</button>{{/Audio}}
    {{/EsFrase}}
  </div>
  {{#Escena}}<div class="vx-scene">{{Escena}}</div>{{/Escena}}
  {{#Nota}}<div class="vx-note">{{Nota}}</div>{{/Nota}}
  {{^EsFrase}}
  <div class="panel">
    <div class="w jp vx-word-tap vx-word-replay"><ruby>{{Expresion}}<rt>{{Lectura}}</rt></ruby></div>
    <div class="def">{{Significado}}</div>
  </div>
  {{#GraficoJSON}}
  <details class="fold ex"><summary>Mapa y verbos de la frase</summary><div class="fold-in"><div class="vx-graph-host"></div><div class="vx-graph-fallback jp">{{Explicacion}}</div></div></details>
  {{/GraficoJSON}}
  {{^GraficoJSON}}{{#Explicacion}}
  <details class="fold ex"><summary>Explicación de la frase</summary><div class="fold-in jp">{{Explicacion}}</div></details>
  {{/Explicacion}}{{/GraficoJSON}}
  {{#Vocabulario}}
  <details class="fold"><summary>Resto de palabras de la frase</summary><div class="fold-in jp">{{Vocabulario}}</div></details>
  {{/Vocabulario}}
  {{/EsFrase}}
  {{#EsFrase}}
  {{#GraficoJSON}}<div class="panel graph-panel"><div class="ph">Mapa y verbos</div><div class="vx-graph-host"></div><div class="vx-graph-fallback jp">{{Explicacion}}</div></div>{{/GraficoJSON}}
  {{^GraficoJSON}}{{#Explicacion}}<div class="panel"><div class="ph">Explicación</div><div class="jp">{{Explicacion}}</div></div>{{/Explicacion}}{{/GraficoJSON}}
  {{#Vocabulario}}
  <details class="fold"><summary>Palabras de la frase</summary><div class="fold-in jp">{{Vocabulario}}</div></details>
  {{/Vocabulario}}
  {{/EsFrase}}
  <div class="aud">{{^EsFrase}}{{AudioPalabra}}{{/EsFrase}}{{#EsFrase}}{{Audio}}{{/EsFrase}}</div>
  <div class="lb"></div>
  <div class="vx-gdata" hidden>{{GraficoJSON}}</div>
</div>
"#;

/// Interactividad del diseño Escena (anverso y reverso).
const ESCENA_JS: &str = r#"
<script>
(function () {
  var all = document.querySelectorAll('.v.escena');
  var root = all[all.length - 1];
  if (!root || root.getAttribute('data-ok')) return;
  root.setAttribute('data-ok', '1');
  var store = {
    get: function (k) { try { return localStorage.getItem(k); } catch (e) { return null; } },
    set: function (k, v) { try { localStorage.setItem(k, v); } catch (e) {} }
  };
  var on = function (sel, ev, fn) { root.querySelectorAll(sel).forEach(function (el) { el.addEventListener(ev, fn); }); };

  var name = ((root.querySelector('.name') || root.querySelector('.v-game') || {}).textContent || '').trim();
  var h = 265;
  if (name) { h = 0; for (var i = 0; i < name.length; i++) h = (h * 31 + name.charCodeAt(i)) % 360; }
  root.style.setProperty('--h', h);

  var tw = root.querySelector('.tw');
  var calm = window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  if (tw && !calm && !root.classList.contains('click-mode')) {
    var nodes = [], walk = document.createTreeWalker(tw, NodeFilter.SHOW_TEXT), n;
    while ((n = walk.nextNode())) { nodes.push([n, n.nodeValue]); n.nodeValue = ''; }
    var ni = 0, ci = 0, timer = null;
    var finish = function () {
      clearInterval(timer);
      nodes.forEach(function (p) { p[0].nodeValue = p[1]; });
      root.classList.add('typed');
    };
    timer = setInterval(function () {
      while (ni < nodes.length && ci >= nodes[ni][1].length) { ni++; ci = 0; }
      if (ni >= nodes.length) { finish(); return; }
      ci++;
      nodes[ni][0].nodeValue = nodes[ni][1].slice(0, ci);
    }, 34);
    on('.box', 'click', finish);
  } else {
    root.classList.add('typed');
  }

  var play = function () {
    var b = root.querySelector('.aud .replay-button, .aud .replaybutton, .aud a[href*="playsound"], .aud .soundLink');
    if (b) b.click();
  };
  on('.t-audio', 'click', play);
  var playBoxSentence = function () {
    var sb = root.querySelector('.box .vx-saud-btn[data-src]');
    if (sb) { sb.click(); return true; }
    return false;
  };
  if (root.classList.contains('back')) {
    on('.box', 'click', function (e) {
      if (e.target.closest('ruby, .trw, .vx-saud-btn')) return;
      if (root.classList.contains('is-sentence')) play();
      else playBoxSentence();
    });
  } else if (!root.classList.contains('is-sentence')) {
    on('.box', 'click', function (e) {
      if (e.target.closest('.vx-saud-btn')) return;
      playBoxSentence();
    });
  }

  var KEY = 'visor-escena-furigana';
  root.classList.toggle('furi-on', store.get(KEY) === '1');
  on('.t-furi', 'click', function () {
    var v = !root.classList.contains('furi-on');
    root.classList.toggle('furi-on', v);
    store.set(KEY, v ? '1' : '0');
  });
  on('.furi ruby', 'click', function (e) { e.stopPropagation(); this.classList.toggle('on'); });
  on('.trw', 'click', function (e) { e.stopPropagation(); this.classList.add('open'); });

  var lb = root.querySelector('.lb');
  on('.bg img', 'click', function () { lb.innerHTML = ''; lb.appendChild(this.cloneNode()); lb.classList.add('open'); });
  if (lb) lb.addEventListener('click', function () { lb.classList.remove('open'); });
  on('button', 'mousedown', function (e) { e.preventDefault(); });
})();
</script>
"#;

const ESCENA_CSS: &str = r#"
.card { background: #0b0d18; color: #eef0f8; }
.escena { --h: 265; --a: hsl(var(--h) 90% 66%); --b: hsl(calc(var(--h) + 55) 95% 68%); --c: hsl(calc(var(--h) + 150) 85% 66%);
  position: relative; padding-top: 16px; }
.escena .amb { position: fixed; inset: -80px; z-index: -1; overflow: hidden; pointer-events: none; }
.escena .amb img { width: 100%; height: 100%; max-width: none; object-fit: cover; filter: blur(50px) saturate(1.9) brightness(.48); }
.escena .amb:empty { background: radial-gradient(circle at 15% 10%, hsl(var(--h) 75% 35% / .6), transparent 55%),
  radial-gradient(circle at 90% 85%, hsl(calc(var(--h) + 55) 75% 35% / .55), transparent 55%); }
.escena .word-hero { text-align: center; padding: 36px 12px 12px; }
.escena .word-hero .v-game { font-size: 12px; font-weight: 800; letter-spacing: .08em; text-transform: uppercase; color: var(--a); margin-bottom: 10px; }
.escena .ask-word { font-size: 56px; font-weight: 800; line-height: 1.2; background: linear-gradient(120deg, var(--a), var(--b), var(--c));
  -webkit-background-clip: text; background-clip: text; color: transparent; }
.escena .stage { position: relative; }
.escena .bg { border-radius: 16px; overflow: hidden; background: #000; cursor: zoom-in;
  box-shadow: 0 14px 40px rgba(0,0,0,.55), 0 0 0 1px hsl(var(--h) 80% 70% / .3); }
.escena .bg img { width: 100%; max-height: 460px; object-fit: cover; }
.escena .stage.noimg .bg { display: none; }
.escena .box { position: relative; margin: -68px 4% 0; min-height: 76px; padding: 20px 20px 18px; border-radius: 14px; border: 2px solid transparent; cursor: pointer;
  background: linear-gradient(rgba(12,14,30,.9), rgba(12,14,30,.9)) padding-box, linear-gradient(120deg, var(--a), var(--b), var(--c)) border-box;
  box-shadow: 0 12px 32px rgba(0,0,0,.5), 0 0 26px hsl(var(--h) 90% 60% / .3); backdrop-filter: blur(6px); }
.escena .stage.noimg .box { margin: 16px 0 0; padding: 28px 20px 22px; }
.escena .name { position: absolute; top: -15px; left: 16px; padding: 3px 14px; border-radius: 8px; font-size: 12px; font-weight: 800;
  letter-spacing: .05em; color: #fff; background: linear-gradient(120deg, var(--a), var(--b)); box-shadow: 0 4px 12px hsl(var(--h) 90% 45% / .5); }
.escena .name:empty { display: none; }
.escena .s { font-size: 22px; line-height: 1.8; }
.escena .s b { color: var(--b); font-weight: 800; text-shadow: 0 0 14px hsl(calc(var(--h) + 55) 95% 60% / .6); }
.escena.typed .s b { animation: esc-glow 2.6s ease-in-out infinite; }
@keyframes esc-glow { 50% { text-shadow: 0 0 24px hsl(calc(var(--h) + 55) 95% 65% / 1); } }
.escena .more { position: absolute; right: 14px; bottom: 6px; font-size: 13px; color: var(--b); opacity: 0; }
.escena.typed .more, .escena.back .more { opacity: 1; animation: esc-bob 1.1s ease-in-out infinite; }
@keyframes esc-bob { 50% { transform: translateY(3px); } }
.escena .ask { margin-top: 20px; text-align: center; font-size: 17px; color: #c9cde6; }
.escena .ask .jp { font-size: 30px; font-weight: 800; background: linear-gradient(120deg, var(--a), var(--b), var(--c));
  -webkit-background-clip: text; background-clip: text; color: transparent; }
.escena .furi ruby { cursor: pointer; }
.escena .furi rt { opacity: 0; transition: opacity .2s; color: var(--a); }
.escena.furi-on .furi rt, .escena .furi ruby.on rt { opacity: 1; }
.escena .trw { position: relative; margin-top: 10px; cursor: pointer; }
.escena .tr { font-size: 15px; color: #c8cdee; font-style: italic; filter: blur(7px); transition: filter .3s; user-select: none; }
.escena .trw::after { content: "Toca para ver la traducción"; position: absolute; inset: 0; display: flex; align-items: center; justify-content: center;
  font-size: 13px; font-weight: 700; color: var(--a); letter-spacing: .03em; }
.escena .trw.open .tr { filter: none; user-select: auto; }
.escena .trw.open::after { display: none; }
.escena .tools { display: flex; gap: 10px; justify-content: center; flex-wrap: wrap; margin-top: 16px; }
.escena .tools button { border: 1px solid transparent; border-radius: 999px; padding: 8px 18px; font: 700 14px/1 "Segoe UI", sans-serif; color: #fff;
  cursor: pointer; background: linear-gradient(120deg, var(--a), var(--b)); box-shadow: 0 4px 14px hsl(var(--h) 90% 45% / .4); }
.escena .tools .t-furi { background: rgba(255,255,255,.07); border-color: hsl(var(--h) 80% 70% / .55); box-shadow: none; }
.escena.furi-on .tools .t-furi { background: hsl(var(--h) 80% 60% / .35); }
.escena .tools .t-saud { background: rgba(255,255,255,.09); border-color: hsl(var(--h) 80% 70% / .55); box-shadow: none; padding: 8px 15px; font-size: 13.5px; }
.escena .tools .t-saud.playing { background: hsl(var(--h) 80% 60% / .38); color: #fff; border-color: var(--a); }
.escena .box-saud { display: flex; justify-content: flex-end; margin-top: 8px; }
.escena .box-saud .vx-saud-btn { background: rgba(255,255,255,.08); border-color: hsl(var(--h) 80% 70% / .48); color: #dbe4ff; padding: 3px 10px; font-size: 11.5px; }
.escena .box-saud .vx-saud-btn.playing { background: hsl(var(--h) 80% 60% / .35); border-color: var(--b); color: #fff; }
.escena .vx-waud-btn { background: rgba(255,255,255,.08); border-color: hsl(var(--h) 80% 70% / .45); color: #dbe4ff; }
.escena .vx-waud-btn:hover { background: hsl(var(--h) 80% 60% / .25); }
.escena .panel { margin-top: 14px; padding: 16px 18px; border-radius: 14px; background: rgba(18,21,40,.88);
  border: 1px solid hsl(var(--h) 60% 60% / .3); box-shadow: inset 0 3px 0 var(--b), 0 10px 28px rgba(0,0,0,.35); }
.escena .graph-panel { padding: 14px 14px 12px; }
.escena .w { font-size: 36px; font-weight: 800; color: var(--b); margin-bottom: 4px; }
.escena .w rt { color: var(--a); font-size: 15px; opacity: 1; }
.escena .def, .escena .words { font-size: 16.5px; }
.escena .def li::marker { color: var(--a); font-weight: 800; }
.escena .ph { font-size: 12px; font-weight: 800; letter-spacing: .08em; text-transform: uppercase; color: var(--a); margin-bottom: 8px; }
.escena .vx-p-n { --p: hsl(200 85% 66%); } .escena .vx-p-v { --p: hsl(340 88% 70%); } .escena .vx-p-a { --p: hsl(40 92% 62%); }
.escena .vx-p-adv { --p: hsl(150 62% 58%); } .escena .vx-p-p, .escena .vx-p-aux { --p: hsl(270 70% 74%); } .escena .vx-p-i { --p: hsl(18 88% 66%); }
.escena .vx-meta { margin: 2px 0 12px; }
.escena .vx-pos { opacity: 1; border: 0; color: #0b0d18; font-weight: 800; background: var(--p, var(--a)); }
.escena .vx-freq { opacity: 1; border: 0; font-weight: 700; background: rgba(255,255,255,.08); }
.escena .vx-f-hi { color: hsl(150 70% 62%); } .escena .vx-f-mid { color: hsl(42 92% 64%); } .escena .vx-f-lo { color: #9aa0bf; }
.escena .vx-senses { list-style: none; padding: 0; counter-reset: sn; display: grid; gap: 8px; }
.escena .vx-senses li { counter-increment: sn; position: relative; padding: 10px 14px 10px 46px; border-radius: 12px; font-size: 16px; line-height: 1.45;
  background: linear-gradient(90deg, hsl(var(--h) 70% 55% / .16), rgba(255,255,255,.03)); border: 1px solid hsl(var(--h) 70% 70% / .18); }
.escena .vx-senses li::before { content: counter(sn); position: absolute; left: 12px; top: 10px; width: 24px; height: 24px; border-radius: 50%;
  display: flex; align-items: center; justify-content: center; font-size: 13px; font-weight: 800; color: #0b0d18;
  background: linear-gradient(135deg, var(--a), var(--b)); }
.escena .vx-senses li:first-child { font-weight: 700; font-size: 17px; }
.escena .vx-tags i { background: hsl(var(--h) 70% 65% / .22); color: hsl(var(--h) 90% 82%); font-weight: 700; }
.escena .vx-kanji { margin-top: 12px; gap: 8px; }
.escena .vx-k { background: rgba(255,255,255,.05); border: 1px solid hsl(calc(var(--h) + 150) 70% 66% / .3); border-radius: 12px; padding: 8px 10px; }
.escena .vx-kc { font-size: 30px; font-weight: 800; color: var(--c); }
.escena .vx-km { color: #e3e6f7; }
.escena .vx-kr { color: #9aa0bf; opacity: 1; }
.escena .vx-words { gap: 8px; }
.escena .vx-w { background: rgba(255,255,255,.05); border-radius: 12px; padding: 9px 11px; border-left: 4px solid var(--p, var(--a)); }
.escena .vx-wt { font-size: 20px; font-weight: 700; color: var(--p, #fff); }
.escena .vx-wt rt { color: #c9cde6; font-size: 11px; font-weight: 400; }
.escena .vx-wg { color: #d5d9ef; opacity: 1; font-size: 13.5px; }
.escena .fold { margin-top: 12px; border-radius: 12px; background: rgba(14,16,32,.68); border: 1px solid rgba(255,255,255,.09); }
.escena .fold > summary { list-style: none; cursor: pointer; padding: 10px 14px; font-size: 13px; font-weight: 700; color: #b5bad6; user-select: none; }
.escena .fold > summary::-webkit-details-marker { display: none; }
.escena .fold > summary::before { content: "▸"; display: inline-block; margin-right: 8px; color: var(--a); transition: transform .2s; }
.escena .fold[open] > summary::before { transform: rotate(90deg); }
.escena .fold[open] > summary { color: #eef0ff; }
.escena .fold-in { padding: 2px 12px 14px; font-size: 14.5px; }
.escena .ex > summary::before { content: "◈"; color: var(--a); }
.escena .aud { position: absolute; width: 1px; height: 1px; overflow: hidden; opacity: 0; pointer-events: none; }
.escena .lb { position: fixed; inset: 0; z-index: 50; display: none; align-items: center; justify-content: center; padding: 20px;
  background: rgba(0,0,0,.88); cursor: zoom-out; }
.escena .lb.open { display: flex; }
.escena .lb img { max-width: 100%; max-height: 100%; border-radius: 10px; }
@media (max-width: 520px) {
  .escena .ask-word { font-size: 46px; }
  .escena .box { margin: -34px 2% 0; min-height: 64px; padding: 15px 12px 13px; }
  .escena .panel, .escena .graph-panel { padding: 10px 8px; }
  .escena .fold-in { padding: 2px 6px 10px; }
  .escena .s { font-size: 19px; }
}
"#;

/* ------------------------------------------------------------------ */
/* 3. Cuaderno: papel crema, mincho, sello rojo + gráfico v2           */
/* ------------------------------------------------------------------ */

const CUADERNO_FRONT: &str = r#"
<div class="v cuaderno">
  <div class="paper">
    <div class="stamp v-game">{{Juego}}</div>
    {{^EsFrase}}
    {{#PistaFrase}}
    <div class="tate-solo jp vx-word-tap vx-word-replay">{{Expresion}}</div>
    <div class="vx-hint-wrap">
      <button type="button" class="vx-hint-btn" tabindex="-1">Ver frase de pista</button>
      <div class="vx-hint-sent">
        <div class="s jp">{{Frase}}</div>
        {{#AudioFraseArchivo}}<div class="vx-saud-row"><button type="button" class="vx-saud-btn" data-src="{{AudioFraseArchivo}}" tabindex="-1"><span class="vx-saud-ic">♪</span><span>Escuchar frase</span></button></div>{{/AudioFraseArchivo}}
      </div>
    </div>
    {{/PistaFrase}}
    {{^PistaFrase}}
    <div class="row">
      <div class="tate jp vx-word-tap vx-word-replay">{{Expresion}}</div>
      <div class="s jp">{{Frase}}</div>
    </div>
    {{#AudioFraseArchivo}}<div class="vx-saud-row"><button type="button" class="vx-saud-btn" data-src="{{AudioFraseArchivo}}" tabindex="-1"><span class="vx-saud-ic">♪</span><span>Escuchar frase</span></button></div>{{/AudioFraseArchivo}}
    {{/PistaFrase}}
    <div class="v-audio">{{AudioPalabra}}</div>
    {{/EsFrase}}
    {{#EsFrase}}
    <div class="s big jp">{{Frase}}</div>
    <div class="v-audio">{{Audio}}</div>
    {{/EsFrase}}
  </div>
</div>
"#;

const CUADERNO_BACK: &str = r#"
<div class="v cuaderno">
  <div class="paper">
    <div class="stamp v-game">{{Juego}}</div>
    {{^EsFrase}}
    <div class="row">
      <div class="tate jp vx-word-tap vx-word-replay"><ruby>{{Expresion}}<rt>{{Lectura}}</rt></ruby></div>
      <div class="s jp">{{furigana:FraseFurigana}}</div>
    </div>
    {{#AudioFraseArchivo}}<div class="vx-saud-row"><button type="button" class="vx-saud-btn" data-src="{{AudioFraseArchivo}}" tabindex="-1"><span class="vx-saud-ic">♪</span><span>Escuchar frase</span></button></div>{{/AudioFraseArchivo}}
    <div class="notes"><div class="h">意味</div>{{Significado}}</div>
    {{#Traduccion}}<div class="notes"><div class="h">訳</div>{{Traduccion}}</div>{{/Traduccion}}
    {{#Escena}}<div class="vx-scene">{{Escena}}</div>{{/Escena}}
    {{#Nota}}<div class="vx-note">{{Nota}}</div>{{/Nota}}
    {{#GraficoJSON}}<details class="vx-gfold"><summary>Mapa y verbos</summary><div class="vx-gfold-in"><div class="vx-graph-host"></div><div class="vx-graph-fallback">{{Explicacion}}</div></div></details>{{/GraficoJSON}}
    {{#Captura}}<div class="polaroid">{{Captura}}</div>{{/Captura}}
    <div class="v-audio">{{AudioPalabra}}</div>
    {{/EsFrase}}
    {{#EsFrase}}
    <div class="s big jp">{{furigana:FraseFurigana}}</div>
    {{#Traduccion}}<div class="notes"><div class="h">訳</div>{{Traduccion}}</div>{{/Traduccion}}
    {{#Escena}}<div class="vx-scene">{{Escena}}</div>{{/Escena}}
    {{#Nota}}<div class="vx-note">{{Nota}}</div>{{/Nota}}
    {{#GraficoJSON}}<div class="vx-graph-host"></div>{{/GraficoJSON}}
    <div class="vx-graph-fallback">{{Explicacion}}</div>
    <div class="notes"><div class="h">語彙</div>{{Vocabulario}}</div>
    {{#Captura}}<div class="polaroid">{{Captura}}</div>{{/Captura}}
    <div class="v-audio">{{Audio}}</div>
    {{/EsFrase}}
    <div class="vx-gdata" hidden>{{GraficoJSON}}</div>
  </div>
</div>
"#;

const CUADERNO_CSS: &str = r#"
.card { background: #e9e2d0; color: #2b2620; }
.nightMode.card, .night_mode .card, .nightMode .card { background: #23201b; color: #e8dfcc; }
.cuaderno .paper { position: relative; padding: 24px 20px 22px; border-radius: 4px; background: #fbf7ec;
  box-shadow: 0 1px 0 #d8cfb8, 0 8px 24px rgba(60,40,10,.15);
  background-image: repeating-linear-gradient(transparent 0 31px, rgba(80,110,160,.13) 31px 32px); }
.nightMode .cuaderno .paper, .night_mode .cuaderno .paper { background-color: #2f2b24; box-shadow: none;
  background-image: repeating-linear-gradient(transparent 0 31px, rgba(200,190,160,.08) 31px 32px); }
.cuaderno .jp, .cuaderno .s { font-family: "Yu Mincho", "Hiragino Mincho ProN", "MS Mincho", "Noto Serif JP", serif; }
.cuaderno .stamp { display: table; margin: -10px -6px 8px auto; max-width: 60%; padding: 3px 9px; border: 2px solid #c0392b; border-radius: 4px;
  color: #c0392b; font-size: 12px; font-weight: 700; transform: rotate(4deg); opacity: .85; }
.cuaderno .tate-solo { text-align: center; font-size: 52px; font-weight: 700; margin: 14px 0 8px; }
.cuaderno .row { display: flex; gap: 20px; align-items: flex-start; flex-direction: row-reverse; margin-top: 10px; }
.cuaderno .tate { writing-mode: vertical-rl; font-size: 46px; font-weight: 700; line-height: 1.1; padding-left: 16px; border-left: 2px solid #c0392b; }
.cuaderno .tate rt { font-size: 16px; }
.cuaderno .s { flex: 1; font-size: 21px; line-height: 2; }
.cuaderno .s.big { font-size: 26px; margin-top: 10px; }
.cuaderno .s b { background: linear-gradient(transparent 60%, rgba(230,180,60,.55) 60%); font-weight: 700; }
.cuaderno .notes { margin-top: 16px; font-size: 16.5px; }
.cuaderno .notes .h { display: block; font-family: "Yu Mincho", serif; font-weight: 700; color: #c0392b; margin-bottom: 2px; }
.cuaderno .polaroid { margin: 20px auto 0; width: 78%; padding: 10px 10px 26px; background: #fff; transform: rotate(-1.5deg);
  box-shadow: 0 4px 14px rgba(0,0,0,.2); }
"#;

/* ------------------------------------------------------------------ */
/* 4. Contexto primero: frase / Click Card + fichas + gráfico v2       */
/* ------------------------------------------------------------------ */

const CONTEXTO_FRONT: &str = r#"
<div class="v contexto">
  {{^EsFrase}}
  {{#PistaFrase}}
  <div class="w-solo jp vx-word-tap vx-word-replay">{{Expresion}}</div>
  <div class="vx-hint-wrap">
    <button type="button" class="vx-hint-btn" tabindex="-1">Ver frase de pista</button>
    <div class="vx-hint-sent">
      <div class="s jp">{{Frase}}</div>
      {{#AudioFraseArchivo}}<div class="vx-saud-row"><button type="button" class="vx-saud-btn" data-src="{{AudioFraseArchivo}}" tabindex="-1"><span class="vx-saud-ic">♪</span><span>Escuchar frase</span></button></div>{{/AudioFraseArchivo}}
    </div>
  </div>
  {{/PistaFrase}}
  {{^PistaFrase}}
  <div class="s jp">{{Frase}}</div>
  {{#AudioFraseArchivo}}<div class="vx-saud-row"><button type="button" class="vx-saud-btn" data-src="{{AudioFraseArchivo}}" tabindex="-1"><span class="vx-saud-ic">♪</span><span>Escuchar frase</span></button></div>{{/AudioFraseArchivo}}
  <div class="target jp vx-word-tap vx-word-replay">{{Expresion}}</div>
  {{/PistaFrase}}
  <div class="hints">{{#Captura}}{{hint:Captura}}{{/Captura}}</div>
  <div class="v-audio">{{AudioPalabra}}</div>
  {{/EsFrase}}
  {{#EsFrase}}
  <div class="s jp">{{Frase}}</div>
  <div class="hints">{{#Captura}}{{hint:Captura}}{{/Captura}}</div>
  <div class="v-audio">{{Audio}}</div>
  {{/EsFrase}}
</div>
"#;

const CONTEXTO_BACK: &str = r#"
<div class="v contexto">
  <div class="s jp">{{furigana:FraseFurigana}}</div>
  {{^EsFrase}}{{#AudioFraseArchivo}}<div class="vx-saud-row"><button type="button" class="vx-saud-btn" data-src="{{AudioFraseArchivo}}" tabindex="-1"><span class="vx-saud-ic">♪</span><span>Escuchar frase</span></button></div>{{/AudioFraseArchivo}}{{/EsFrase}}
  {{#Traduccion}}<div class="tr">{{Traduccion}}</div>{{/Traduccion}}
  {{#Escena}}<div class="vx-scene">{{Escena}}</div>{{/Escena}}
  {{#Nota}}<div class="vx-note">{{Nota}}</div>{{/Nota}}
  <div class="grid">
    <div class="chip">
      {{^EsFrase}}
      <div class="w jp vx-word-tap vx-word-replay">{{Expresion}}</div>
      <div class="r jp">{{Lectura}}</div>
      <div class="def">{{Significado}}</div>
      <div class="v-audio">{{AudioPalabra}}</div>
      {{/EsFrase}}
      {{#EsFrase}}
      {{#GraficoJSON}}<div class="vx-graph-host"></div>{{/GraficoJSON}}
      <div class="vx-graph-fallback">{{Explicacion}}</div>
      <div class="v-audio">{{Audio}}</div>
      {{/EsFrase}}
    </div>
    {{#Captura}}<div class="thumb">{{Captura}}</div>{{/Captura}}
  </div>
  {{^EsFrase}}{{#GraficoJSON}}
  <details class="vx-gfold"><summary>Mapa y verbos de la frase</summary><div class="vx-gfold-in"><div class="vx-graph-host"></div><div class="vx-graph-fallback">{{Explicacion}}</div></div></details>
  {{/GraficoJSON}}{{/EsFrase}}
  {{#EsFrase}}{{#Vocabulario}}
  <details class="vx-gfold"><summary>Vocabulario de la frase</summary><div class="vx-gfold-in words jp">{{Vocabulario}}</div></details>
  {{/Vocabulario}}{{/EsFrase}}
  <div class="foot v-game">{{Juego}}</div>
  <div class="vx-gdata" hidden>{{GraficoJSON}}</div>
</div>
"#;

const CONTEXTO_CSS: &str = r#"
.card { background: #f3f5f9; color: #1b2230; }
.nightMode.card, .night_mode .card, .nightMode .card { background: #12161f; color: #e3e8f2; }
.contexto { padding-top: 28px; }
.contexto .w-solo { font-size: 50px; font-weight: 800; text-align: center; line-height: 1.25; }
.contexto .s { font-size: 27px; line-height: 1.8; text-align: center; }
.contexto .s b { font-weight: 700; color: inherit; border-bottom: 3px solid #2f80ed; padding-bottom: 1px; }
.contexto .target { margin-top: 14px; text-align: center; font-size: 15px; opacity: .55; }
.contexto .target::before { content: "→ "; }
.contexto .hints { margin-top: 20px; text-align: center; font-size: 14px; }
.contexto .hints a { color: #2f80ed; }
.contexto .hints img { margin: 10px auto 0; max-height: 260px; border-radius: 8px; }
.contexto .tr { margin-top: 10px; text-align: center; font-size: 18px; opacity: .82; }
.contexto .grid { display: flex; gap: 14px; margin-top: 18px; flex-wrap: wrap; }
.contexto .chip { flex: 1 1 260px; min-width: 0; padding: 16px 16px; border-radius: 14px; background: #fff; box-shadow: 0 2px 10px rgba(20,40,80,.08); }
.nightMode .contexto .chip, .night_mode .contexto .chip { background: #1c2230; box-shadow: none; }
.contexto .w { font-size: 30px; font-weight: 700; }
.contexto .r { font-size: 16px; color: #2f80ed; margin-bottom: 8px; }
.contexto .r:empty { display: none; }
.contexto .def, .contexto .words { font-size: 16px; }
.contexto .thumb { flex: 1 1 220px; }
.contexto .thumb img { border-radius: 14px; }
.contexto .foot { margin-top: 16px; text-align: right; font-size: 12px; opacity: .45; }
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jp::phrases::{GraphBand, GraphChunk, GraphDecomp, GraphPiece, TranslationGraph, GRAPH_REV};
    use crate::jp::{Sense, Tok, WordDef, WordInfo};

    fn line() -> ReaderLine {
        ReaderLine {
            id: 1,
            at: 0,
            who: Some("美咲".into()),
            color: None,
            text: "雪が降る".into(),
            toks: vec![
                Tok { parts: vec![("雪".into(), Some("ゆき".into()))], pos: "n".into(), base: None },
                Tok { parts: vec![("が".into(), None)], pos: "p".into(), base: None },
                Tok { parts: vec![("降".into(), Some("ふ".into())), ("る".into(), None)], pos: "v".into(), base: None },
            ],
            words: vec![WordInfo {
                tok: 2,
                surface: "降る".into(),
                base: "降る".into(),
                pos: "v".into(),
                defs: vec![WordDef {
                    term: "降る".into(),
                    reading: "ふる".into(),
                    dict: "D".into(),
                    senses: vec![Sense { tags: vec![], glosses: vec!["caer".into()] }],
                }],
                freq: None,
                kanji: vec![],
            }],
            grammar: vec![],
        }
    }

    fn sample_graph() -> TranslationGraph {
        TranslationGraph {
            version: 2,
            translation: "Cae la nieve <y hace frío>.".into(),
            scene: "Mira por la ventana.".into(),
            bands: vec![GraphBand {
                id: "1".into(),
                kind: "main".into(),
                role: "Idea central".into(),
                raw: "雪が降る".into(),
                es: "Cae la nieve.".into(),
                groups: vec![],
                chunks: vec![
                    GraphChunk {
                        id: 0,
                        jp: "雪".into(),
                        particle: Some("が".into()),
                        particle_color: Some("voice".into()),
                        color: "base".into(),
                        gloss: Some("la nieve".into()),
                        target: Some(1),
                        rel: Some("¿qué?".into()),
                        arc_color: Some("voice".into()),
                        ..Default::default()
                    },
                    GraphChunk {
                        id: 1,
                        jp: "降った".into(),
                        color: "base".into(),
                        core: true,
                        decomp: Some(GraphDecomp {
                            base_jp: "降る".into(),
                            base_es: "caer".into(),
                            pieces: vec![
                                GraphPiece { jp: "降っ".into(), color: "base".into(), mini: "caer".into(), kind: "Raíz".into(), hint: "".into(), es: "**caer**".into(), why: "".into() },
                                GraphPiece { jp: "た".into(), color: "past".into(), mini: "pasado".into(), kind: "Pasado".into(), hint: "".into(), es: "**cayó**".into(), why: "".into() },
                            ],
                        }),
                        ..Default::default()
                    },
                ],
                notes: vec![],
            }],
            model: Some("gemini-3.8-flash".into()),
            rev: Some(GRAPH_REV),
        }
    }

    #[test]
    fn furigana_de_anki() {
        let l = line();
        assert_eq!(sentence_furigana(&l, None), "雪[ゆき]が 降[ふ]る");
        assert_eq!(sentence_furigana(&l, Some(2)), "雪[ゆき]が<b> 降[ふ]る</b>");
    }

    #[test]
    fn nota_propia_v2_con_grafico_y_click_card() {
        let l = line();
        let g = sample_graph();
        let n = NoteInput {
            line: &l,
            word: Some(&l.words[0]),
            translation: Some(&g.translation),
            game_name: "Juego",
            explanation: None,
            graph: Some(&g),
            word_hint: true,
            note: Some("Mi nota"),
            tags: None,
            shot: None,
            audio: Some(("C:/frase.mp3".into(), "visor_ph1.mp3".into())),
            word_audio: Some(("C:/palabra.mp3".into(), "visor_word_1234.mp3".into())),
        };
        let v = build_own_note("Japonés::Vocabulario", &n);
        let f = &v["note"]["fields"];
        assert_eq!(v["note"]["modelName"], OWN_MODEL);
        assert_eq!((f["Expresion"].as_str(), f["Lectura"].as_str(), f["EsFrase"].as_str()), (Some("降る"), Some("ふる"), Some("")));
        assert_eq!(f["PistaFrase"].as_str(), Some("1"));
        assert_eq!(f["Nota"].as_str(), Some("Mi nota"));
        assert_eq!(f["AudioFraseArchivo"].as_str(), Some("visor_ph1.mp3"));
        let audios = v["note"]["audio"].as_array().expect("dos audios adjuntos");
        assert_eq!(audios.len(), 2);
        assert_eq!(audios[0]["fields"][0], "Audio");
        assert_eq!(audios[0]["filename"], "visor_ph1.mp3");
        assert_eq!(audios[1]["fields"][0], "AudioPalabra");
        assert_eq!(audios[1]["filename"], "visor_word_1234.mp3");
        assert!(f["Escena"].as_str().unwrap().contains("Mira por la ventana"));
        let mut g_dup = sample_graph();
        g_dup.scene = "美咲 mira por la ventana.".into();
        assert_eq!(scene_html(&l, Some(&g_dup)), r#"<b class="vx-who">美咲</b> mira por la ventana."#);
        let gjson = f["GraficoJSON"].as_str().unwrap();
        assert!(!gjson.contains('<') && !gjson.contains('>'), "GraficoJSON escapa HTML");
        let parsed: TranslationGraph = serde_json::from_str(gjson).expect("GraficoJSON sigue siendo JSON valido");
        assert_eq!(parsed.translation, g.translation);

        // Tarjeta de frase: EsFrase=1, PistaFrase="" y solo adjunta Audio (nunca AudioPalabra).
        let ns = NoteInput { word: None, ..n };
        let vs = build_own_note("Japonés::Frases", &ns);
        assert_eq!(vs["note"]["fields"]["EsFrase"], "1");
        assert_eq!(vs["note"]["fields"]["PistaFrase"], "");
        let sa = vs["note"]["audio"].as_array().expect("audio de frase");
        assert_eq!(sa.len(), 1);
        assert_eq!(sa[0]["fields"][0], "Audio");

        for k in v["note"]["fields"].as_object().unwrap().keys() {
            assert!(FIELDS.contains(&k.as_str()), "campo desconocido {k}");
        }
    }

    #[test]
    fn helpers_audio_y_lectura_para_migracion() {
        assert_eq!(extract_sound_filename("[sound:visor_e1d0.mp3]").as_deref(), Some("visor_e1d0.mp3"));
        assert_eq!(extract_sound_filename("  [sound:a.wav]  ").as_deref(), Some("a.wav"));
        assert_eq!(extract_sound_filename(""), None);
        assert_eq!(
            extract_reading_from_furigana("「……また<b> 徹[とおる]</b> 卓[たく]をしてしまったか」").as_deref(),
            Some("とおる")
        );
        assert_eq!(
            extract_reading_from_furigana("<b> 降[ふ]る</b>").as_deref(),
            Some("ふる")
        );
        assert_eq!(extract_reading_from_furigana("<b>良一</b>"), None);
    }

    #[test]
    fn plantillas_usan_solo_campos_propios() {
        for (id, _) in STYLES {
            let (front, back, _) = templates(id);
            assert!(front.contains("{{AudioPalabra}}"), "{id}: front debe reproducir AudioPalabra");
            assert!(back.contains("{{AudioPalabra}}"), "{id}: back debe repetir AudioPalabra");
            assert!(front.contains("{{AudioFraseArchivo}}"), "{id}: front debe permitir escuchar frase bajo demanda");
            assert!(back.contains("{{AudioFraseArchivo}}"), "{id}: back debe permitir escuchar frase bajo demanda");
            for t in [front, back] {
                for cap in t.split("{{").skip(1) {
                    let name = cap.split("}}").next().unwrap().trim_start_matches(['#', '^', '/']);
                    let name = name.rsplit(':').next().unwrap();
                    assert!(FIELDS.contains(&name), "{id}: campo {name}");
                }
            }
        }
    }

    #[test]
    fn detecta_estilo_desde_plantilla() {
        for (id, _) in STYLES {
            let (front, back, _) = templates(id);
            assert_eq!(detect_style(&front, ""), Some(id), "front de {id}");
            assert_eq!(detect_style("", &back), Some(id), "back de {id}");
            assert_eq!(detect_style(&front, &back), Some(id), "ambos de {id}");
        }
        assert_eq!(detect_style("<div>otro</div>", "<div>reverso</div>"), None);
    }
}
