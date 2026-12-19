//! Tokenizador japones (lindera + IPADIC embebido o UniDic externo + diccionario de usuario por juego)
//! con furigana alineado y soporte para furigana nativo del motor.
//!
//! Decisiones:
//! - `pos`: 名詞->`n` (los 形容動詞語幹 / 形状詞 como 静か ->`a`), 動詞->`v`, 形容詞->`a`, 副詞->`adv`, 助詞->`p`,
//!   助動詞->`aux`, 感動詞->`i`, el resto (記号, 接続詞, 連体詞, 接頭詞, フィラー, espacios) ->`x`.
//! - Fusion: un verbo o adjetivo (incluidos los -na como 静かだった) absorbe lo que lo conjuga: auxiliares
//!   (助動詞), verbos no independientes o sufijos (いる, くれる, れる...), las particulas て/で, y otro verbo
//!   cuando el anterior esta en forma 連用 (verbos compuestos: 降り続く).
//! - Otras fusiones: sustantivo サ変 + する (kanji o katakana: 勉強して, キスする), prefijo お/ご/御 + sustantivo
//!   (お茶), cifras seguidas (２０２４), contadores (三人, 二日, 二つ), nombre propio + honorifico (美雪ちゃん)
//!   y, tras un verbo o adjetivo, las particulas ば y たり/だり (行けば, 食べたり).
//! - Furigana: prioridad al furigana nativo del juego (`RubySpan`), luego lectura de Lindera alineada con
//!   okurigana (con memoizacion y `ヶ`/`ヵ` tratados como kanji), y respaldo en `Dict` para desconocidas.
//!   Katakana, latin y palabras sin kanji no llevan ruby.
use super::filters::RubySpan;
use super::{Character, Dict, ReaderLine, Tok};
use anyhow::{anyhow, Result};
use lindera::dictionary::{load_dictionary, load_fs_dictionary, Dictionary, DictionaryBuilder, Metadata};
use lindera::mode::Mode;
use lindera::segmenter::Segmenter;
use std::borrow::Cow;
use std::collections::HashSet;
use std::path::Path;

/// Morfema original (sin fusionar) con el indice del `Tok` fusionado al que pertenece.
/// Sirve para que el detector de gramatica de `Dict` no tenga que trocear tokens fusionados a ciegas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Morpheme {
    pub surface: String,
    pub reading: String,
    pub base: String,
    pub pos: String,
    pub major: String,
    pub sub1: String,
    pub tok_idx: u32,
}

#[derive(Debug, Clone)]
struct DictLayout {
    name: String,
    is_unidic: bool,
    major: usize,
    sub1: usize,
    sub2: usize,
    conj_form: usize,
    base: usize,
    reading: usize,
    reading_fallback: Option<usize>,
}

impl DictLayout {
    fn from_metadata(meta: &Metadata) -> Self {
        let fields = &meta.dictionary_schema.fields;
        let idx = |names: &[&str]| -> Option<usize> {
            names.iter().find_map(|n| fields.iter().position(|f| f == n).and_then(|p| p.checked_sub(4)))
        };
        let is_unidic = meta.name.to_lowercase().contains("unidic") || idx(&["orthBase", "lForm"]).is_some();
        let major = idx(&["part_of_speech", "pos1"]).unwrap_or(0);
        let sub1 = idx(&["part_of_speech_subcategory_1", "pos2"]).unwrap_or(1);
        let sub2 = idx(&["part_of_speech_subcategory_2", "pos3"]).unwrap_or(2);
        let conj_form = idx(&["cForm", "conjugation_type"]).unwrap_or(5);
        let base = if is_unidic {
            idx(&["orthBase", "lemma"]).unwrap_or(10)
        } else {
            idx(&["base_form"]).unwrap_or(6)
        };
        let reading = if is_unidic {
            idx(&["kana", "pron", "lForm"]).unwrap_or(9)
        } else {
            idx(&["reading"]).unwrap_or(7)
        };
        let reading_fallback = if is_unidic { idx(&["lForm", "pronBase"]) } else { None };
        DictLayout { name: meta.name.clone(), is_unidic, major, sub1, sub2, conj_form, base, reading, reading_fallback }
    }
}

pub struct Tokenizer {
    dict: Dictionary,
    layout: DictLayout,
    seg: Segmenter,
}

/// Token intermedio: superficie, lectura en hiragana (si se conoce), pos simplificado y datos de fusion.
struct Raw {
    surface: String,
    reading: String,
    pos: &'static str,
    major: String,
    sub1: String,
    sub2: String,
    conj_form: String,
    /// Forma de diccionario del primer trozo (en verbos fusionados, la del verbo principal).
    base: String,
    byte_start: usize,
    byte_end: usize,
}

impl Tokenizer {
    /// Crea el tokenizador con el diccionario IPADIC embebido (es caro, hacerlo una sola vez).
    pub fn new() -> Result<Self> {
        let dict = load_dictionary("embedded://ipadic").map_err(|e| anyhow!("diccionario ipadic: {e}"))?;
        Ok(Self::from_dict(dict, None))
    }

    /// Carga un diccionario externo de Lindera si existe en `<dir>/unidic` o `<dir>/lindera`
    /// (con `metadata.json`); si no existe o falla, usa el IPADIC embebido.
    pub fn load_from_dir(dir: &Path) -> Result<Self> {
        for sub in ["unidic", "lindera"] {
            let p = dir.join(sub);
            if p.join("metadata.json").is_file() {
                match load_fs_dictionary(&p) {
                    Ok(dict) => return Ok(Self::from_dict(dict, None)),
                    Err(e) => eprintln!("Diccionario Lindera en {}: {e}", p.display()),
                }
            }
        }
        Self::new()
    }

    fn from_dict(dict: Dictionary, user: Option<lindera::dictionary::UserDictionary>) -> Self {
        let layout = DictLayout::from_metadata(&dict.metadata);
        let seg = Segmenter::new(Mode::Normal, dict.clone(), user).keep_whitespace(true);
        Tokenizer { dict, layout, seg }
    }

    /// Nombre del diccionario cargado (`ipadic`, `unidic`, ...).
    pub fn dict_name(&self) -> &str {
        &self.layout.name
    }

    /// Crea un tokenizador ligero (reutiliza el `Dictionary` por `Arc`, sin recargar de disco) con un
    /// diccionario de usuario en memoria generado a partir de los personajes de la novela (nombres, alias y lecturas).
    pub fn with_characters(&self, characters: &[Character]) -> Self {
        let csv = build_user_dict_csv(characters);
        if csv.is_empty() {
            return Self::from_dict(self.dict.clone(), None);
        }
        let builder = DictionaryBuilder::new((*self.dict.metadata).clone());
        match builder.build_user_dict_from_reader(csv.as_bytes()) {
            Ok(ud) => Self::from_dict(self.dict.clone(), Some(ud)),
            Err(e) => {
                eprintln!("No se pudo construir el diccionario de usuario de personajes: {e}");
                Self::from_dict(self.dict.clone(), None)
            }
        }
    }

    /// Divide el texto en palabras con furigana. Si lindera falla, devuelve el texto como un solo token.
    pub fn tokens(&self, text: &str) -> Vec<Tok> {
        self.analyze(text, &[]).0
    }

    /// Analiza `text` aplicando anotaciones nativas `ruby` (si las hay) y devuelve los tokens fusionados
    /// junto con los morfemas originales etiquetados con su `tok_idx`.
    pub fn analyze(&self, text: &str, ruby: &[RubySpan]) -> (Vec<Tok>, Vec<Morpheme>) {
        if text.is_empty() {
            return (Vec::new(), Vec::new());
        }
        let mut raws = match self.seg.segment(Cow::Borrowed(text)) {
            Ok(mut toks) => toks
                .iter_mut()
                .map(|t| {
                    let surface = t.surface.to_string();
                    let byte_start = t.byte_start;
                    let byte_end = t.byte_end;
                    let d = t.details();
                    self.raw_from_details(surface, byte_start, byte_end, &d)
                })
                .collect::<Vec<_>>(),
            Err(_) => {
                let parts = apply_ruby_to_span(text, 0, text.len(), "", ruby);
                return (vec![Tok { parts, pos: "x".into(), base: None }], Vec::new());
            }
        };
        let mut morphemes: Vec<Morpheme> = raws
            .iter()
            .map(|r| Morpheme {
                surface: r.surface.clone(),
                reading: r.reading.clone(),
                base: if r.base.is_empty() { r.surface.clone() } else { r.base.clone() },
                pos: r.pos.to_string(),
                major: r.major.clone(),
                sub1: r.sub1.clone(),
                tok_idx: 0,
            })
            .collect();
        let groups = merge_conjugations(&mut raws);
        for (m, &tok_idx) in morphemes.iter_mut().zip(groups.iter()) {
            m.tok_idx = tok_idx;
        }
        let toks = raws
            .into_iter()
            .map(|r| {
                let base = (!r.base.is_empty() && r.base != r.surface).then_some(r.base);
                let parts = apply_ruby_to_span(&r.surface, r.byte_start, r.byte_end, &r.reading, ruby);
                Tok { parts, pos: r.pos.to_string(), base }
            })
            .collect();
        (toks, morphemes)
    }

    fn raw_from_details(&self, surface: String, byte_start: usize, byte_end: usize, d: &[&str]) -> Raw {
        let g = |i: usize| d.get(i).copied().filter(|s| *s != "*").unwrap_or("").to_string();
        // Entrada del diccionario de usuario de personajes (`surface,固有名詞,LECTURA`),
        // tanto si lindera devuelve 2 campos como si los rellena al esquema del diccionario principal.
        if d.first().copied() == Some("固有名詞") {
            let rd = [g(self.layout.reading), g(1)].into_iter().find(|s| !s.is_empty()).unwrap_or_default();
            let reading = if rd.is_empty() { String::new() } else { kata_to_hira(&rd) };
            return Raw {
                base: surface.clone(),
                pos: "n",
                major: "名詞".into(),
                sub1: "固有名詞".into(),
                sub2: "人名".into(),
                conj_form: String::new(),
                reading,
                surface,
                byte_start,
                byte_end,
            };
        }
        let mut major = g(self.layout.major);
        let mut sub1 = g(self.layout.sub1);
        let sub2 = g(self.layout.sub2);
        let conj_form = g(self.layout.conj_form);
        // En UniDic, los adjetivos -na son `形状詞` (en IPADIC `名詞,形容動詞語幹`).
        if major == "形状詞" {
            major = "名詞".into();
            sub1 = "形容動詞語幹".into();
        }
        // Normalizar algunas subcategorias de UniDic para reutilizar las reglas de fusion.
        if self.layout.is_unidic {
            if sub1 == "数詞" {
                sub1 = "数".into();
            } else if sub1 == "非自立可能" {
                sub1 = "非自立".into();
            } else if sub2 == "サ変可能" {
                sub1 = "サ変接続".into();
            }
        }
        let mut base = g(self.layout.base);
        // En UniDic, `lemma` a veces lleva desambiguador (`為る-する`): preferir la parte anterior al guion.
        if self.layout.is_unidic {
            if let Some((head, _)) = base.split_once('-') {
                if !head.is_empty() {
                    base = head.to_string();
                }
            }
        }
        let rd_raw = {
            let primary = g(self.layout.reading);
            if !primary.is_empty() {
                primary
            } else if let Some(fb) = self.layout.reading_fallback {
                g(fb)
            } else {
                String::new()
            }
        };
        let reading = if rd_raw.is_empty() { String::new() } else { kata_to_hira(&rd_raw) };
        let pos = simple_pos(&major, &sub1, &surface);
        Raw { base, pos, major, sub1, sub2, conj_form, reading, surface, byte_start, byte_end }
    }

    /// Comprueba morfologicamente si un candidato a nombre de personaje es plausible.
    /// Rechaza adverbios (`思わず`, `まるで`), conjunciones (`そして`, `すると`), determinantes (`いわゆる`),
    /// verbos conjugados (`言って`, `笑って`) o frases terminadas en particula (`彼女の`, `僕も`),
    /// pero acepta nombres propios, nombres comunes/roles (`謎の少女`, `女子生徒A`), pronombres (`僕`) y desconocidos.
    pub fn name_candidate_ok(&self, candidate: &str) -> bool {
        let t = candidate.trim();
        if t.is_empty() {
            return false;
        }
        if t.chars().all(|c| c == '？' || c == '?') {
            return true;
        }
        let Ok(mut toks) = self.seg.segment(Cow::Borrowed(t)) else {
            return true;
        };
        let parts: Vec<(String, String, String, String)> = toks
            .iter_mut()
            .filter(|tk| !tk.surface.trim().is_empty())
            .map(|tk| {
                let s = tk.surface.to_string();
                let d = tk.details();
                let raw = self.raw_from_details(s.clone(), 0, s.len(), &d);
                (s, raw.major, raw.sub1, raw.conj_form)
            })
            .collect();
        if parts.is_empty() {
            return false;
        }
        if parts.len() == 1 {
            let (_, major, _, _) = &parts[0];
            return matches!(major.as_str(), "名詞" | "" | "接頭詞" | "代名詞");
        }
        let (last_surf, last_major, last_sub1, _) = parts.last().unwrap();
        // Caso especial de nombres femeninos en hiragana acabados en の (`ゆきの`, `あやの`, `しの`):
        // IPADIC los parte en sustantivo + particula の; se admiten si todo el candidato es hiragana corto
        // y el primer trozo no es pronombre ni adverbio (`ぼくの`, `かのじょの`, `だれの`).
        let hira_no_name = parts.len() == 2
            && last_surf == "の"
            && last_major == "助詞"
            && t.chars().all(is_hiragana)
            && (2..=4).contains(&t.chars().count())
            && parts[0].1 == "名詞"
            && parts[0].2 != "代名詞";
        if hira_no_name {
            return true;
        }
        // Rechazar si termina en particula, auxiliar, conjuncion, adverbio o verbo/adjetivo.
        if matches!(last_major.as_str(), "助詞" | "助動詞" | "接続詞" | "副詞" | "連体詞" | "感動詞" | "フィラー" | "動詞" | "形容詞") {
            return false;
        }
        // Rechazar si empieza por conjuncion o adverbio seguido de particula (`そして…`, `まるで…`).
        if matches!(parts[0].1.as_str(), "接続詞" | "副詞" | "連体詞") {
            return false;
        }
        // Si el ultimo token es un simbolo, solo permitir signos validos de nombre (`・`, `？`, letras/numeros).
        if last_major == "記号" && last_sub1 != "アルファベット" {
            let s = &parts.last().unwrap().0;
            if !s.chars().all(|c| c == '？' || c == '?' || c.is_alphanumeric()) {
                return false;
            }
        }
        true
    }

    /// Mas estricto que `name_candidate_ok`: para separar `Nombre\nDiálogo sin comillas` sin romper narracion
    /// de dos lineas (`次の日\n雨が降っていた`). Exige nombre propio (`固有名詞`), desconocido en kanji/katakana
    /// o `？？？`.
    pub fn is_likely_proper_name(&self, candidate: &str) -> bool {
        let t = candidate.trim();
        if t.is_empty() {
            return false;
        }
        if t.chars().all(|c| c == '？' || c == '?') {
            return true;
        }
        if !self.name_candidate_ok(t) {
            return false;
        }
        let Ok(mut toks) = self.seg.segment(Cow::Borrowed(t)) else {
            return false;
        };
        let mut saw_proper_or_unk = false;
        for tk in toks.iter_mut() {
            if tk.surface.trim().is_empty() {
                continue;
            }
            let s = tk.surface.to_string();
            let d = tk.details();
            let raw = self.raw_from_details(s.clone(), 0, s.len(), &d);
            if raw.sub1 == "固有名詞" || (raw.major.is_empty() && s.chars().any(|c| is_kanji(c) || is_katakana(c))) {
                saw_proper_or_unk = true;
            }
        }
        saw_proper_or_unk
    }
}

/// Construye un CSV de 3 columnas (`superficie,固有名詞,LECTURA_KATA`) para el diccionario de usuario de Lindera.
fn build_user_dict_csv(characters: &[Character]) -> String {
    let mut seen: HashSet<String> = HashSet::new();
    let mut rows: Vec<String> = Vec::new();
    let mut push_entry = |raw: &str, reading: Option<&str>| {
        let surface = super::names::strip_voice_note(raw).trim();
        let len = surface.chars().count();
        // Omitir nombres vacios, desconocidos (`？？？`), de 1 sola letra o con comas/saltos.
        if len < 2 || surface.chars().all(|c| c == '？' || c == '?') || surface.contains('\n') || surface.contains('\r') {
            return;
        }
        if !surface.chars().any(|c| is_kanji(c) || is_kana(c)) {
            return;
        }
        if !seen.insert(surface.to_string()) {
            return;
        }
        let rd_kata = match reading.map(str::trim).filter(|r| !r.is_empty()) {
            Some(r) => hira_to_kata(r),
            None if surface.chars().all(is_kana) => hira_to_kata(surface),
            None => "*".to_string(),
        };
        rows.push(format!("{},固有名詞,{}", csv_escape(surface), csv_escape(&rd_kata)));
    };
    for c in characters {
        push_entry(&c.name, c.reading.as_deref());
        // Si el nombre tiene espacio (`桜井 美雪`), anadir tambien apellido/nombre por separado si tienen >=2 chars
        for part in super::names::strip_voice_note(&c.name).split(|ch: char| ch == ' ' || ch == '\u{3000}') {
            if part != c.name && part.chars().count() >= 2 && part.chars().any(is_kanji) {
                push_entry(part, None);
            }
        }
        for a in &c.aliases {
            push_entry(a, c.reading.as_deref());
        }
    }
    rows.join("\n")
}

fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// Rellena furigana desde `dict` para tokens con kanji cuya lectura Lindera no conocia (palabras raras o nombres propios).
pub fn fill_readings_from_dict(toks: &mut [Tok], dict: &Dict) {
    for t in toks.iter_mut() {
        let surface: String = t.parts.iter().map(|p| p.0.as_str()).collect();
        if !surface.chars().any(is_kanji) {
            continue;
        }
        // Solo si falta furigana en algun trozo con kanji (p. ej. token desconocido por IPADIC).
        let missing_kanji_ruby = t.parts.iter().any(|(s, r)| r.is_none() && s.chars().any(is_kanji));
        if !missing_kanji_ruby {
            continue;
        }
        let rd = dict
            .reading_of(&surface)
            .or_else(|| t.base.as_deref().filter(|b| *b == surface).and_then(|b| dict.reading_of(b)));
        if let Some(rd) = rd {
            let hira = kata_to_hira(&rd);
            if !hira.is_empty() {
                t.parts = furigana(&surface, &hira);
            }
        }
    }
}

/// Construye la linea final para la pagina de lectura (sin ruby nativo).
pub fn build_line(tok: &Tokenizer, id: u64, at: i64, who: Option<String>, color: Option<String>, text: &str) -> ReaderLine {
    ReaderLine { id, at, who, color, text: text.to_string(), toks: tok.tokens(text), words: Vec::new(), grammar: Vec::new() }
}

/// Construye la linea final aplicando furigana nativo del juego (`ruby`) y devolviendo tambien los morfemas
/// originales para el analisis gramatical.
pub fn build_line_with(
    tok: &Tokenizer,
    id: u64,
    at: i64,
    who: Option<String>,
    color: Option<String>,
    text: &str,
    ruby: &[RubySpan],
    dict: Option<&Dict>,
) -> (ReaderLine, Vec<Morpheme>) {
    let (mut toks, morphemes) = tok.analyze(text, ruby);
    if let Some(d) = dict {
        fill_readings_from_dict(&mut toks, d);
    }
    let line = ReaderLine { id, at, who, color, text: text.to_string(), toks, words: Vec::new(), grammar: Vec::new() };
    (line, morphemes)
}

/// Aplica los `RubySpan` nativos que caen dentro del rango de bytes `[byte_start..byte_end]` de un token.
/// Si no hay ninguno, usa la alineacion estandar `furigana(surface, reading)`.
fn apply_ruby_to_span(surface: &str, byte_start: usize, byte_end: usize, reading: &str, ruby: &[RubySpan]) -> Vec<(String, Option<String>)> {
    if ruby.is_empty() {
        return furigana(surface, reading);
    }
    let overlapping: Vec<&RubySpan> = ruby.iter().filter(|sp| sp.start < byte_end && sp.end > byte_start).collect();
    if overlapping.is_empty() {
        return furigana(surface, reading);
    }
    // Caso habitual: un unico span cubre exactamente el token entero (`{世界/ここ}`).
    if overlapping.len() == 1 && overlapping[0].start <= byte_start && overlapping[0].end >= byte_end {
        let sp = overlapping[0];
        if surface.chars().any(is_kanji) {
            return furigana(surface, &sp.reading);
        }
        return vec![(surface.to_string(), Some(sp.reading.clone()))];
    }
    // Caso parcial: uno o varios spans dentro de un token fusionado (p. ej. `{滅/ほろ}ぼす`).
    let mut parts: Vec<(String, Option<String>)> = Vec::new();
    let mut cursor = byte_start;
    for sp in overlapping {
        let s = sp.start.max(byte_start);
        let e = sp.end.min(byte_end);
        if s > cursor {
            let rel_s = cursor - byte_start;
            let rel_e = s - byte_start;
            if surface.is_char_boundary(rel_s) && surface.is_char_boundary(rel_e) {
                let slice = &surface[rel_s..rel_e];
                if !slice.is_empty() {
                    parts.push((slice.to_string(), None));
                }
            }
        }
        if e > s {
            let rel_s = s - byte_start;
            let rel_e = e - byte_start;
            if surface.is_char_boundary(rel_s) && surface.is_char_boundary(rel_e) {
                let slice = &surface[rel_s..rel_e];
                if !slice.is_empty() {
                    parts.extend(furigana(slice, &sp.reading));
                }
            }
        }
        cursor = cursor.max(e);
    }
    if cursor < byte_end {
        let rel_s = cursor - byte_start;
        if surface.is_char_boundary(rel_s) {
            let slice = &surface[rel_s..];
            if !slice.is_empty() {
                parts.push((slice.to_string(), None));
            }
        }
    }
    if parts.is_empty() {
        furigana(surface, reading)
    } else {
        parts
    }
}

fn simple_pos(major: &str, sub1: &str, surface: &str) -> &'static str {
    match major {
        "名詞" => {
            if sub1 == "形容動詞語幹" {
                "a"
            } else {
                "n"
            }
        }
        "代名詞" => "n",
        "動詞" => "v",
        "形容詞" | "形状詞" => "a",
        "副詞" => "adv",
        "助詞" => "p",
        "助動詞" => "aux",
        "感動詞" => "i",
        "" => {
            // palabra desconocida: katakana/kanji suelen ser sustantivos
            if surface.chars().any(|c| is_kanji(c) || is_katakana(c)) {
                "n"
            } else {
                "x"
            }
        }
        _ => "x",
    }
}

fn is_counter_suffix(r: &Raw) -> bool {
    r.major == "名詞"
        && (r.sub2 == "助数詞" || r.sub2 == "助数詞可能" || (r.sub1 == "接尾" && matches!(r.surface.as_str(), "人" | "日" | "月" | "年" | "時" | "分" | "秒" | "回" | "歳" | "才" | "つ" | "個" | "本" | "枚" | "匹" | "冊" | "階" | "番" | "円" | "度")))
}

fn is_honorific_suffix(r: &Raw) -> bool {
    r.major == "名詞"
        && ((r.sub1 == "接尾" && r.sub2 == "人名")
            || matches!(r.surface.as_str(), "さん" | "ちゃん" | "くん" | "君" | "様" | "さま" | "殿" | "氏" | "先輩"))
}

/// Fusiones que no son de conjugacion: sustantivo サ変 + する (kanji o katakana), prefijo + sustantivo,
/// cifras seguidas, contadores (`三人`, `二日`) y nombre propio + honorifico (`美雪ちゃん`).
/// Devuelve `true` si `r` se ha unido a `prev`.
fn merge_other(prev: &mut Raw, r: &Raw) -> bool {
    let rd = |r: &Raw| if r.reading.is_empty() { kata_to_hira(&r.surface) } else { r.reading.clone() };
    // 勉強 + する / キス + する: pasa a ser un verbo; su forma de diccionario es 勉強する / キスする
    if prev.major == "名詞"
        && prev.sub1 == "サ変接続"
        && r.major == "動詞"
        && r.base == "する"
        && prev.surface.chars().any(|c| is_kanji(c) || is_katakana(c))
    {
        prev.base = format!("{}する", prev.surface);
        prev.pos = "v";
    } else if prev.major == "接頭詞"
        && (prev.sub1 == "名詞接続" || prev.sub1.is_empty())
        && matches!(prev.surface.as_str(), "お" | "ご" | "御")
        && r.major == "名詞"
        && !matches!(r.sub1.as_str(), "数" | "代名詞" | "非自立" | "接尾")
    {
        prev.base = format!("{}{}", prev.surface, if r.base.is_empty() { &r.surface } else { &r.base });
        prev.pos = "n";
    } else if prev.major == "名詞" && prev.sub1 == "数" && r.major == "名詞" && r.sub1 == "数" {
        prev.base = format!("{}{}", prev.surface, r.surface);
    } else if prev.major == "名詞" && prev.sub1 == "数" && is_counter_suffix(r) {
        // Contadores: 三 + 人 -> 三人, 二 + 日 -> 二日, 一 + つ -> 一つ
        prev.base = format!("{}{}", prev.surface, r.surface);
        prev.pos = "n";
    } else if prev.major == "名詞" && prev.sub1 == "固有名詞" && is_honorific_suffix(r) {
        // Nombre propio + honorifico (`美雪ちゃん`): conserva la base del nombre propio para no ensuciar el diccionario.
        if prev.base.is_empty() {
            prev.base = prev.surface.clone();
        }
        prev.pos = "n";
        prev.surface.push_str(&r.surface);
        let rr = rd(r);
        if !prev.reading.is_empty() {
            prev.reading.push_str(&rr);
        }
        prev.byte_end = r.byte_end;
        return true;
    } else {
        return false;
    }
    let prev_len = prev.surface.len();
    prev.surface.push_str(&r.surface);
    let rr = rd(r);
    if prev.reading.is_empty() {
        prev.reading = kata_to_hira(&prev.surface[..prev_len]);
    }
    prev.reading.push_str(&rr);
    prev.major = r.major.clone();
    prev.sub1 = r.sub1.clone();
    prev.sub2 = r.sub2.clone();
    prev.conj_form = r.conj_form.clone();
    prev.byte_end = r.byte_end;
    true
}

/// Fusiona verbos/adjetivos con lo que los conjuga (ver documentacion del modulo).
/// Devuelve para cada morfema de entrada el indice del token fusionado al que ha ido a parar.
fn merge_conjugations(raws: &mut Vec<Raw>) -> Vec<u32> {
    let mut out: Vec<Raw> = Vec::with_capacity(raws.len());
    let mut groups: Vec<u32> = Vec::with_capacity(raws.len());
    for r in raws.drain(..) {
        if let Some(prev) = out.last_mut() {
            if merge_other(prev, &r) {
                groups.push((out.len() - 1) as u32);
                continue;
            }
        }
        let absorb = match out.last() {
            Some(prev) if prev.pos == "v" || prev.pos == "a" => {
                let is_na_adj = prev.major == "名詞" && prev.sub1 == "形容動詞語幹";
                if is_na_adj {
                    // Adjetivo -na (`静か`, `綺麗`): absorbe auxiliares predicativos (`だ`, `だった`, `です`, `でした`)
                    // pero NO la particula `な` antes de un sustantivo (`静かな夜`).
                    r.major == "助動詞" && r.surface != "な"
                } else {
                    (prev.major == "動詞" || prev.major == "形容詞" || prev.major == "助動詞" || prev.sub1 == "接続助詞" || prev.sub1 == "並立助詞")
                        && can_attach(prev, &r)
                }
            }
            _ => false,
        };
        if absorb {
            let prev = out.last_mut().unwrap();
            // verbo compuesto (降り + 続く): la forma de diccionario es la del conjunto
            if r.major == "動詞" && r.sub1 == "自立" && !r.base.is_empty() {
                prev.base = format!("{}{}", prev.surface, r.base);
            }
            let prev_len = prev.surface.len();
            prev.surface.push_str(&r.surface);
            // lectura: si falta en alguno, se usa la superficie (kana) para no perder alineacion
            let rd = if r.reading.is_empty() { kata_to_hira(&r.surface) } else { r.reading.clone() };
            if prev.reading.is_empty() {
                prev.reading = kata_to_hira(&prev.surface[..prev_len]);
            }
            prev.reading.push_str(&rd);
            prev.major = r.major.clone();
            prev.sub1 = r.sub1.clone();
            prev.sub2 = r.sub2.clone();
            prev.conj_form = r.conj_form.clone();
            prev.byte_end = r.byte_end;
            groups.push((out.len() - 1) as u32);
        } else {
            out.push(r);
            groups.push((out.len() - 1) as u32);
        }
    }
    *raws = out;
    groups
}

fn can_attach(prev: &Raw, next: &Raw) -> bool {
    match next.major.as_str() {
        "助動詞" => true,
        "動詞" => next.sub1 == "非自立" || next.sub1 == "接尾" || (next.sub1 == "自立" && prev.major == "動詞" && prev.conj_form.starts_with("連用")),
        "形容詞" => next.sub1 == "非自立" || next.sub1 == "接尾",
        "助詞" => {
            prev.sub1 != "接続助詞"
                && prev.sub1 != "並立助詞"
                && ((next.sub1 == "接続助詞" && matches!(next.surface.as_str(), "て" | "で" | "ば"))
                    || (next.sub1 == "並立助詞" && matches!(next.surface.as_str(), "たり" | "だり")))
        }
        _ => false,
    }
}

pub(crate) fn is_kanji(c: char) -> bool {
    matches!(c, '\u{4E00}'..='\u{9FFF}' | '\u{3400}'..='\u{4DBF}' | '\u{F900}'..='\u{FAFF}' | '々' | '〆' | 'ヶ' | 'ヵ')
}

fn is_hiragana(c: char) -> bool {
    matches!(c, '\u{3041}'..='\u{3096}')
}

fn is_katakana(c: char) -> bool {
    matches!(c, '\u{30A1}'..='\u{30FA}' | '\u{30FC}') && !matches!(c, 'ヶ' | 'ヵ')
}

fn is_kana(c: char) -> bool {
    is_hiragana(c) || is_katakana(c) || c == 'ー'
}

pub(crate) fn kata_to_hira(s: &str) -> String {
    s.chars()
        .map(|c| if matches!(c, '\u{30A1}'..='\u{30F6}') { char::from_u32(c as u32 - 0x60).unwrap_or(c) } else { c })
        .collect()
}

fn hira_to_kata(s: &str) -> String {
    s.chars()
        .map(|c| if matches!(c, '\u{3041}'..='\u{3096}') { char::from_u32(c as u32 + 0x60).unwrap_or(c) } else { c })
        .collect()
}

/// Reparte `surface` en trozos con furigana segun la lectura (hiragana).
pub(crate) fn furigana(surface: &str, reading: &str) -> Vec<(String, Option<String>)> {
    let plain = || vec![(surface.to_string(), None)];
    if reading.is_empty() || !surface.chars().any(is_kanji) {
        return plain();
    }
    // segmentos: (es_kana, texto)
    let mut segs: Vec<(bool, String)> = Vec::new();
    for c in surface.chars() {
        let k = is_kana(c);
        match segs.last_mut() {
            Some((lk, t)) if *lk == k => t.push(c),
            _ => segs.push((k, c.to_string())),
        }
    }
    let rd: Vec<char> = reading.chars().collect();
    let hira_segs: Vec<Vec<char>> = segs.iter().map(|(k, t)| if *k { kata_to_hira(t).chars().collect() } else { Vec::new() }).collect();
    let mut cuts: Vec<usize> = Vec::new(); // fin en la lectura de cada segmento
    let mut failed: HashSet<(usize, usize)> = HashSet::new();
    if align(&segs, &hira_segs, &rd, 0, 0, &mut cuts, &mut failed) {
        let mut parts = Vec::new();
        let mut start = 0;
        for (i, (k, t)) in segs.iter().enumerate() {
            let end = cuts[i];
            if *k {
                parts.push((t.clone(), None));
            } else {
                parts.push((t.clone(), Some(rd[start..end].iter().collect::<String>())));
            }
            start = end;
        }
        return parts;
    }
    // sin alineacion: ruby sobre la palabra entera (si difiere de la superficie)
    if reading == kata_to_hira(surface) {
        plain()
    } else {
        vec![(surface.to_string(), Some(reading.to_string()))]
    }
}

/// Backtracking con memoizacion de fallos: los segmentos kana son anclas que deben coincidir; los de kanji toman al menos 1 caracter.
fn align(
    segs: &[(bool, String)],
    hira: &[Vec<char>],
    rd: &[char],
    i: usize,
    j: usize,
    cuts: &mut Vec<usize>,
    failed: &mut HashSet<(usize, usize)>,
) -> bool {
    if i == segs.len() {
        return j == rd.len();
    }
    if failed.contains(&(i, j)) {
        return false;
    }
    if segs[i].0 {
        let k = &hira[i];
        if rd.len() >= j + k.len() && rd[j..j + k.len()] == k[..] {
            cuts.push(j + k.len());
            if align(segs, hira, rd, i + 1, j + k.len(), cuts, failed) {
                return true;
            }
            cuts.pop();
        }
        failed.insert((i, j));
        false
    } else {
        for end in (j + 1)..=rd.len() {
            cuts.push(end);
            if align(segs, hira, rd, i + 1, end, cuts, failed) {
                return true;
            }
            cuts.pop();
        }
        failed.insert((i, j));
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::OnceLock;

    fn tk() -> &'static Tokenizer {
        static T: OnceLock<Tokenizer> = OnceLock::new();
        T.get_or_init(|| Tokenizer::new().unwrap())
    }

    fn p(a: &str, b: Option<&str>) -> (String, Option<String>) {
        (a.to_string(), b.map(|x| x.to_string()))
    }

    #[test]
    fn alineacion() {
        assert_eq!(furigana("降り続いて", "ふりつづいて"), vec![p("降", Some("ふ")), p("り", None), p("続", Some("つづ")), p("いて", None)]);
        assert_eq!(furigana("一緒", "いっしょ"), vec![p("一緒", Some("いっしょ"))]);
        assert_eq!(furigana("ねえ", "ねえ"), vec![p("ねえ", None)]);
        assert_eq!(furigana("カメラ", "かめら"), vec![p("カメラ", None)]);
        assert_eq!(furigana("ABC", "えーびーしー"), vec![p("ABC", None)]);
        // ヶ / ヵ se tratan como kanji y no rompen la alineacion
        assert_eq!(furigana("一ヶ月", "いっかげつ"), vec![p("一ヶ月", Some("いっかげつ"))]);
        assert_eq!(furigana("三ヵ月の", "さんかげつの"), vec![p("三ヵ月", Some("さんかげつ")), p("の", None)]);
        // no encaja: ruby entero
        assert_eq!(furigana("行く", "ゆく"), vec![p("行", Some("ゆ")), p("く", None)]);
        assert_eq!(furigana("昨日", "きのう"), vec![p("昨日", Some("きのう"))]);
        assert_eq!(furigana("読む", "かく"), vec![p("読む", Some("かく"))]);
    }

    fn dump(text: &str) -> Vec<(String, String)> {
        tk().tokens(text).iter().map(|t| (t.parts.iter().map(|p| p.0.as_str()).collect::<String>(), t.pos.clone())).collect()
    }

    #[test]
    fn frase_narracion() {
        let text = "窓の外では、雪が音もなく降り続いていた。";
        let toks = tk().tokens(text);
        // el texto se conserva
        let joined: String = toks.iter().flat_map(|t| t.parts.iter().map(|p| p.0.clone())).collect();
        assert_eq!(joined, text);
        let d = dump(text);
        let verbo = toks.iter().find(|t| t.parts.iter().map(|p| p.0.as_str()).collect::<String>().starts_with("降り続")).expect(&format!("{d:?}"));
        assert_eq!(verbo.pos, "v");
        assert_eq!(verbo.parts[0], p("降", Some("ふ")));
        assert_eq!(verbo.parts[1], p("り", None));
        assert_eq!(verbo.parts[2], p("続", Some("つづ")));
        let ventana = &toks[0];
        assert_eq!(ventana.parts, vec![p("窓", Some("まど"))]);
        assert_eq!(ventana.pos, "n");
        assert!(toks.iter().any(|t| t.pos == "p"), "{d:?}");
    }

    #[test]
    fn frase_dialogo() {
        let line = build_line(tk(), 7, 1000, Some("美雪".into()), None, "「明日、駅まで一緒に行ってくれないかな」");
        assert_eq!(line.id, 7);
        let toks = &line.toks;
        let joined: String = toks.iter().flat_map(|t| t.parts.iter().map(|p| p.0.clone())).collect();
        assert_eq!(joined, line.text);
        let d = dump(&line.text);
        assert!(toks.iter().any(|t| t.parts == vec![p("一緒", Some("いっしょ"))]), "{d:?}");
        let ik = toks.iter().find(|t| t.parts[0].0 == "行").expect(&format!("{d:?}"));
        assert_eq!(ik.pos, "v");
        assert_eq!(ik.parts[0].1.as_deref(), Some("い"));
        assert_eq!(toks[0].pos, "x");
        assert!(tk().tokens("").is_empty());
    }

    fn find<'a>(toks: &'a [Tok], start: &str) -> Option<&'a Tok> {
        toks.iter().find(|t| t.parts.iter().map(|p| p.0.as_str()).collect::<String>().starts_with(start))
    }

    #[test]
    fn fusiones_extra() {
        let toks = tk().tokens("毎日勉強していた。");
        let d = dump("毎日勉強していた。");
        let v = find(&toks, "勉強").expect(&format!("{d:?}"));
        assert_eq!((v.pos.as_str(), v.base.as_deref()), ("v", Some("勉強する")), "{d:?}");
        assert_eq!(v.parts.iter().map(|p| p.0.as_str()).collect::<String>(), "勉強していた", "{d:?}");
        assert_eq!(v.parts[0], p("勉強", Some("べんきょう")));

        let toks = tk().tokens("お茶を飲めば、本を読んだりする");
        let d = dump("お茶を飲めば、本を読んだりする");
        assert!(find(&toks, "お茶").is_some_and(|t| t.pos == "n"), "{d:?}");
        assert!(find(&toks, "飲めば").is_some_and(|t| t.pos == "v" && t.base.as_deref() == Some("飲む")), "{d:?}");
        assert!(find(&toks, "読んだり").is_some_and(|t| t.pos == "v"), "{d:?}");
        // el texto se conserva
        let joined: String = toks.iter().flat_map(|t| t.parts.iter().map(|p| p.0.clone())).collect();
        assert_eq!(joined, "お茶を飲めば、本を読んだりする");
    }

    #[test]
    fn fusiones_nuevas_na_katakana_y_contadores() {
        // Adjetivo -na con auxiliar (`静かだった`), sin tragarse `な` de `静かな夜`
        let toks = tk().tokens("部屋は静かだった。静かな夜だ。");
        assert!(find(&toks, "静かだった").is_some_and(|t| t.pos == "a" && t.base.as_deref() == Some("静か")), "{toks:?}");
        assert!(find(&toks, "静かな夜").is_none());

        // Katakana サ変 + する (`キスした`)
        let toks = tk().tokens("彼女にキスした。");
        assert!(find(&toks, "キスした").is_some_and(|t| t.pos == "v" && t.base.as_deref() == Some("キスする")), "{toks:?}");

        // Contadores (`三人`)
        let toks = tk().tokens("三人で話した。");
        assert!(find(&toks, "三人").is_some_and(|t| t.pos == "n"), "{toks:?}");
    }

    #[test]
    fn furigana_nativo_y_diccionario_de_usuario() {
        // Furigana nativo (ateji + parcial dentro de verbo)
        let (clean, spans) = super::super::filters::extract_ruby("この{世界/ここ}を{滅/ほろ}ぼす");
        let (toks, _) = tk().analyze(&clean, &spans);
        let world = find(&toks, "世界").unwrap();
        assert_eq!(world.parts, vec![p("世界", Some("ここ"))]);
        let destroy = find(&toks, "滅").unwrap();
        assert_eq!(destroy.parts[0], p("滅", Some("ほろ")));

        // Diccionario de usuario con personaje de nombre inventado y lectura propia
        let chars = vec![Character {
            name: "蒼月雪奈".into(),
            color: Some("#00A0D8".into()),
            reading: Some("あおつきゆきな".into()),
            aliases: vec![],
        }];
        let custom = tk().with_characters(&chars);
        let toks = custom.tokens("蒼月雪奈ちゃんが笑った。");
        let name_tok = find(&toks, "蒼月雪奈").expect(&format!("no fusiono el personaje: {toks:?}"));
        assert_eq!(name_tok.pos, "n");
        assert_eq!(name_tok.base.as_deref(), Some("蒼月雪奈"));
        assert!(name_tok.parts.iter().any(|(s, r)| s == "蒼月雪奈" && r.as_deref() == Some("あおつきゆきな")), "{name_tok:?}");
    }

    #[test]
    fn katakana_y_latin_sin_ruby() {
        for t in tk().tokens("カメラとABC") {
            assert!(t.parts.iter().all(|p| p.1.is_none()));
        }
    }
}
