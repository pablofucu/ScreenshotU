//! Diccionarios en formato Yomitan (`.zip` con `index.json` + `term_bank_*.json`), p. ej. JMdict o jmdict-es.
//! Se usan para poner las acepciones de las palabras principales de cada linea en la pagina de lectura.
//!
//! - `term_bank` v3: `[termino, lectura, tagsDef, reglas, puntuacion, glosario[], secuencia, tagsTermino]`;
//!   v1: `[termino, lectura, tagsDef, reglas, puntuacion, ...glosario]`.
//! - El glosario puede ser texto, `{type:"text"}` o `{type:"structured-content"}`; el contenido estructurado se
//!   aplana a texto (cada bloque `li`/`div`/... es una acepcion) y se descartan ejemplos y atribuciones.
use super::tokenize::Morpheme;
use super::{GrammarHit, KanjiInfo, Sense, Tok, WordDef, WordInfo};
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Read;
use std::path::Path;

const MAX_ENTRIES: usize = 3;
const MAX_SENSES: usize = 8;
const MAX_GLOSSES: usize = 6;
const MAX_WORDS: usize = 16;
const MAX_GRAMMAR: usize = 8;
const MAX_KANJI: usize = 6;
/// Longitud maxima (en tokens) de una secuencia gramatical o de un compuesto multi-token.
const MAX_GRAM_TOKS: usize = 4;
const MAX_GRAM_MORPHS: usize = 6;
const MAX_COMPOUND_TOKS: usize = 4;

struct Entry {
    term: String,
    reading: String,
    tags: Vec<String>,
    glosses: Vec<String>,
    score: i64,
    seq: i64,
    dict: u16,
}

#[derive(Default)]
pub struct Dict {
    entries: Vec<Entry>,
    by_term: HashMap<String, Vec<u32>>,
    by_reading: HashMap<String, Vec<u32>>,
    /// Nombre corto -> descripcion (`tag_bank`), para el `title` de las etiquetas.
    tag_notes: HashMap<String, String>,
    names: Vec<String>,
    /// Entradas de los diccionarios de gramatica (aparte, para no ensuciar las acepciones de las palabras).
    g_entries: Vec<Entry>,
    /// Termino sin «〜» inicial -> entradas de gramatica.
    g_by_term: HashMap<String, Vec<u32>>,
    /// Raiz (termino sin su ultima kana conjugable) -> terminos, para casar formas conjugadas (てくれる ~ てくれた).
    g_stems: HashMap<String, Vec<String>>,
    /// Entradas de diccionarios de nombres propios (JMnedict / ENAMDICT): aparte para no desplazar a JMdict,
    /// pero usadas como respaldo de furigana y definicion cuando no hay entrada normal.
    n_entries: Vec<Entry>,
    n_by_term: HashMap<String, Vec<u32>>,
    /// Frecuencias (`term_meta_bank` modo `freq`): termino -> (lectura, valor).
    freq: HashMap<String, Vec<(String, u32)>>,
    /// Kanji (`kanji_bank`, p. ej. KANJIDIC).
    kanji: HashMap<char, KanjiInfo>,
}

impl Dict {
    /// Carga todos los `.zip` de la carpeta (los que no sean diccionarios de terminos se ignoran).
    pub fn load_dir(dir: &Path) -> Dict {
        let mut d = Dict::default();
        let Ok(rd) = std::fs::read_dir(dir) else { return d };
        let mut zips: Vec<_> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().map(|x| x.eq_ignore_ascii_case("zip")).unwrap_or(false))
            .collect();
        zips.sort();
        // `grammar.txt` (opcional): un fragmento por linea del titulo o del nombre de archivo de los diccionarios de gramatica.
        let hints: Vec<String> = std::fs::read_to_string(dir.join("grammar.txt"))
            .map(|t| t.lines().map(|l| l.trim().to_lowercase()).filter(|l| !l.is_empty() && !l.starts_with('#')).collect())
            .unwrap_or_default();
        for z in zips {
            if let Err(e) = d.load_zip(&z, &hints) {
                eprintln!("Diccionario {}: {e}", z.display());
            }
        }
        d
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn has_grammar(&self) -> bool {
        !self.g_entries.is_empty()
    }

    pub fn names(&self) -> &[String] {
        &self.names
    }

    fn load_zip(&mut self, path: &Path, hints: &[String]) -> Result<(), String> {
        let f = std::fs::File::open(path).map_err(|e| e.to_string())?;
        let mut zip = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
        let read = |zip: &mut zip::ZipArchive<std::fs::File>, name: &str| -> Option<Value> {
            let mut s = String::new();
            zip.by_name(name).ok()?.read_to_string(&mut s).ok()?;
            serde_json::from_str(&s).ok()
        };
        let index = read(&mut zip, "index.json").ok_or("sin index.json")?;
        let title = index.get("title").and_then(Value::as_str).unwrap_or("?").to_string();
        let bank = |zip: &zip::ZipArchive<std::fs::File>, prefix: &str| -> Vec<String> {
            let mut v: Vec<String> = zip.file_names().filter(|n| n.starts_with(prefix) && n.ends_with(".json")).map(String::from).collect();
            v.sort();
            v
        };
        let terms = bank(&zip, "term_bank_");
        let metas = bank(&zip, "term_meta_bank_");
        let kanjis = bank(&zip, "kanji_bank_");
        if terms.is_empty() && metas.is_empty() && kanjis.is_empty() {
            return Ok(());
        }
        let file = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        let grammar = is_grammar_title(&title) || hints.iter().any(|h| title.to_lowercase().contains(h) || file.contains(h));
        let names_dict = !grammar && is_name_dict_title(&title, &file);
        let dict = self.names.len() as u16;
        self.names.push(title);
        for n in zip.file_names().filter(|n| n.starts_with("tag_bank_")).map(String::from).collect::<Vec<_>>() {
            if let Some(Value::Array(tags)) = read(&mut zip, &n) {
                for t in tags {
                    if let (Some(name), Some(notes)) = (t.get(0).and_then(Value::as_str), t.get(3).and_then(Value::as_str)) {
                        self.tag_notes.entry(name.to_string()).or_insert_with(|| notes.to_string());
                    }
                }
            }
        }
        for n in terms {
            let Some(Value::Array(rows)) = read(&mut zip, &n) else { continue };
            for row in rows {
                if let Some(e) = parse_row(&row, dict) {
                    if grammar {
                        self.push_grammar(e);
                    } else if names_dict {
                        self.push_name(e);
                    } else {
                        self.push(e);
                    }
                }
            }
        }
        for n in metas {
            let Some(Value::Array(rows)) = read(&mut zip, &n) else { continue };
            for row in rows {
                if let Some((term, reading, v)) = parse_freq(&row) {
                    self.freq.entry(term).or_default().push((reading, v));
                }
            }
        }
        for n in kanjis {
            let Some(Value::Array(rows)) = read(&mut zip, &n) else { continue };
            for row in rows {
                if let Some(k) = parse_kanji(&row) {
                    self.kanji.entry(k.ch.chars().next().unwrap_or(' ')).or_insert(k);
                }
            }
        }
        Ok(())
    }

    fn push_grammar(&mut self, e: Entry) {
        let i = self.g_entries.len() as u32;
        let key = gram_key(&e.term);
        if key.is_empty() {
            return;
        }
        let n = key.chars().count();
        if n >= 3 && key.chars().last().map(is_conj_end).unwrap_or(false) {
            let stem: String = key.chars().take(n - 1).collect();
            let v = self.g_stems.entry(stem).or_default();
            if !v.contains(&key) {
                v.push(key.clone());
            }
        }
        self.g_by_term.entry(key).or_default().push(i);
        self.g_entries.push(e);
    }

    fn push(&mut self, e: Entry) {
        let i = self.entries.len() as u32;
        self.by_term.entry(e.term.clone()).or_default().push(i);
        if !e.reading.is_empty() && e.reading != e.term {
            self.by_reading.entry(e.reading.clone()).or_default().push(i);
        }
        self.entries.push(e);
    }

    fn push_name(&mut self, e: Entry) {
        let i = self.n_entries.len() as u32;
        self.n_by_term.entry(e.term.clone()).or_default().push(i);
        self.n_entries.push(e);
    }

    /// Indica si `term` figura en un diccionario de nombres propios cargado (JMnedict / ENAMDICT).
    pub fn is_known_proper_name(&self, term: &str) -> bool {
        self.n_by_term.contains_key(term)
    }

    /// Entradas de `term` (si se da `reading`, primero las que coinciden con ella). Agrupa por termino+lectura.
    /// Si no existe en los diccionarios principales, consulta como respaldo los de nombres propios (JMnedict).
    pub fn lookup(&self, term: &str, reading: Option<&str>) -> Vec<WordDef> {
        let mut ids: Vec<u32> = self.by_term.get(term).cloned().unwrap_or_default();
        if ids.is_empty() && term.chars().all(is_kana) {
            ids = self.by_reading.get(&kata_to_hira(term)).cloned().unwrap_or_default();
        }
        let defs = self.defs_of(&self.entries, &ids, reading);
        if !defs.is_empty() {
            return defs;
        }
        if let Some(nids) = self.n_by_term.get(term) {
            return self.defs_of(&self.n_entries, nids, reading);
        }
        Vec::new()
    }

    /// Busca solo coincidencia exacta de termino (sin caer a `by_reading` ni a nombres propios), util para
    /// compuestos multi-token y evitar falsos positivos en hiragana.
    fn lookup_exact_term(&self, term: &str) -> Vec<WordDef> {
        match self.by_term.get(term) {
            Some(ids) => self.defs_of(&self.entries, ids, None),
            None => Vec::new(),
        }
    }

    /// Primera lectura disponible para `term` (util como respaldo de furigana cuando Lindera no conoce la palabra).
    /// Prueba primero JMdict y despues JMnedict.
    pub fn reading_of(&self, term: &str) -> Option<String> {
        if let Some(ids) = self.by_term.get(term) {
            let mut ents: Vec<&Entry> = ids.iter().map(|&i| &self.entries[i as usize]).filter(|e| !e.reading.is_empty()).collect();
            ents.sort_by_key(|e| (e.dict, -e.score, e.seq));
            if let Some(r) = ents.first().map(|e| e.reading.clone()) {
                return Some(r);
            }
        }
        let ids = self.n_by_term.get(term)?;
        let mut ents: Vec<&Entry> = ids.iter().map(|&i| &self.n_entries[i as usize]).filter(|e| !e.reading.is_empty()).collect();
        ents.sort_by_key(|e| (e.dict, -e.score, e.seq));
        ents.first().map(|e| e.reading.clone())
    }

    fn defs_of(&self, store: &[Entry], ids: &[u32], reading: Option<&str>) -> Vec<WordDef> {
        if ids.is_empty() {
            return Vec::new();
        }
        let rd = reading.map(kata_to_hira);
        let mut ents: Vec<&Entry> = ids.iter().map(|&i| &store[i as usize]).collect();
        // orden: lectura coincidente, diccionario (orden de carga), puntuacion, secuencia
        ents.sort_by_key(|e| (rd.as_deref().map(|r| kata_to_hira(&e.reading) != r).unwrap_or(false), e.dict, -e.score, e.seq));
        let mut out: Vec<WordDef> = Vec::new();
        for e in ents {
            let sense = Sense { tags: e.tags.clone(), glosses: e.glosses.iter().take(MAX_GLOSSES).cloned().collect() };
            if sense.glosses.is_empty() {
                continue;
            }
            let n = out.len();
            match out.iter_mut().find(|d| d.term == e.term && d.reading == e.reading && d.dict == self.names[e.dict as usize]) {
                Some(d) => {
                    if d.senses.len() < MAX_SENSES && !d.senses.contains(&sense) {
                        d.senses.push(sense);
                    }
                }
                None if n < MAX_ENTRIES => out.push(WordDef {
                    term: e.term.clone(),
                    reading: e.reading.clone(),
                    dict: self.names[e.dict as usize].clone(),
                    senses: vec![sense],
                }),
                None => {}
            }
        }
        out
    }

    /// Frecuencia (puesto) de un termino; si hay varias lecturas, la que coincide con `reading` o la primera.
    pub fn freq_of(&self, term: &str, reading: Option<&str>) -> Option<u32> {
        let v = self.freq.get(term)?;
        let rd = reading.map(kata_to_hira);
        rd.and_then(|r| v.iter().find(|(x, _)| kata_to_hira(x) == r)).or_else(|| v.first()).map(|(_, f)| *f)
    }

    /// Kanji de una palabra con su significado (sin repetir).
    pub fn kanji_of(&self, word: &str) -> Vec<KanjiInfo> {
        let mut out: Vec<KanjiInfo> = Vec::new();
        for c in word.chars() {
            if let Some(k) = self.kanji.get(&c) {
                if !out.iter().any(|x| x.ch == k.ch) {
                    out.push(k.clone());
                }
            }
        }
        out.truncate(MAX_KANJI);
        out
    }

    /// Puntos gramaticales de una linea: secuencias de hasta 4 tokens consecutivos que coinciden con un termino de
    /// un diccionario de gramatica. Se prueba primero la secuencia mas larga; sin solapes. Como el tokenizador junta
    /// el verbo con sus auxiliares (行ってくれた), tambien se busca dentro de la superficie de los verbos/adjetivos.
    /// El rango devuelto es de tokens (el subrayado de la pagina cubre el token entero).
    pub fn grammar(&self, toks: &[Tok]) -> Vec<GrammarHit> {
        if self.g_by_term.is_empty() {
            return Vec::new();
        }
        let surf: Vec<String> = toks.iter().map(|t| t.parts.iter().map(|p| p.0.as_str()).collect()).collect();
        let mut out: Vec<GrammarHit> = Vec::new();
        let mut i = 0;
        while i < toks.len() && out.len() < MAX_GRAMMAR {
            let mut hit: Option<(usize, String)> = None;
            'len: for len in (1..=MAX_GRAM_TOKS.min(toks.len() - i)).rev() {
                for text in gram_texts(toks, &surf, i, len) {
                    if let Some(key) = self.match_gram(&text) {
                        hit = Some((len, key));
                        break 'len;
                    }
                }
            }
            match hit {
                Some((len, key)) => {
                    let ids = &self.g_by_term[&key];
                    let defs = self.defs_of(&self.g_entries, ids, None);
                    let term = defs.first().map(|d| d.term.clone()).unwrap_or(key);
                    out.push(GrammarHit { toks: [i as u32, (i + len - 1) as u32], term, defs });
                    i += len;
                }
                None => i += 1,
            }
        }
        out
    }

    /// Puntos gramaticales detectados sobre los morfemas originales (previos a la fusion de verbos/auxiliares).
    /// Mucho mas preciso que buscar dentro de superficies fusionadas: reconoce directamente `て+くれ+た` -> `〜てくれる`,
    /// `て+しまっ+た` -> `〜てしまう`, y formas coloquiales (`ちゃう`, `てる`, `とく`, `なきゃ`, `じゃん`).
    pub fn grammar_from_morphemes(&self, morphemes: &[Morpheme]) -> Vec<GrammarHit> {
        if self.g_by_term.is_empty() || morphemes.is_empty() {
            return Vec::new();
        }
        let mut out: Vec<GrammarHit> = Vec::new();
        let mut i = 0;
        let mut last_tok_end: i64 = -1;
        while i < morphemes.len() && out.len() < MAX_GRAMMAR {
            let mut hit: Option<(usize, String)> = None;
            'len: for len in (1..=MAX_GRAM_MORPHS.min(morphemes.len() - i)).rev() {
                for cand in morph_gram_candidates(morphemes, i, len) {
                    if let Some(key) = self.match_gram(&cand) {
                        hit = Some((len, key));
                        break 'len;
                    }
                }
            }
            match hit {
                Some((len, key)) => {
                    let t0 = morphemes[i].tok_idx;
                    let t1 = morphemes[i + len - 1].tok_idx;
                    // Evitar duplicar exactamente el mismo rango de tokens o solaparse con el hit anterior.
                    if t0 as i64 > last_tok_end {
                        let ids = &self.g_by_term[&key];
                        let defs = self.defs_of(&self.g_entries, ids, None);
                        let term = defs.first().map(|d| d.term.clone()).unwrap_or(key);
                        out.push(GrammarHit { toks: [t0, t1], term, defs });
                        last_tok_end = t1 as i64;
                    }
                    i += len;
                }
                None => i += 1,
            }
        }
        out
    }

    /// Termino de gramatica que casa con `text` entero (exacto, o por raiz con una terminacion conjugada).
    fn match_gram(&self, text: &str) -> Option<String> {
        if self.g_by_term.contains_key(text) {
            return Some(text.to_string());
        }
        let chars: Vec<char> = text.chars().collect();
        // raiz mas larga primero; el resto debe ser una terminacion en kana (た, ない, なかった, ました, かもしれません...)
        for l in (2..chars.len().min(12) + 1).rev() {
            let (stem, rest) = (chars[..l].iter().collect::<String>(), &chars[l..]);
            if rest.len() > 5 || !rest.iter().all(|c| is_kana(*c)) {
                continue;
            }
            if let Some(keys) = self.g_stems.get(&stem) {
                if let Some(k) = keys.iter().find(|k| k.chars().count() == l + 1) {
                    return Some(k.clone());
                }
            }
        }
        None
    }

    pub fn tag_note(&self, tag: &str) -> Option<&str> {
        self.tag_notes.get(tag).map(String::as_str)
    }

    /// Intenta casar una ventana multi-token (`toks[i..i+len]`) con una entrada de diccionario (compuestos
    /// que IPADIC parte como `高校`+`生`, expresiones fijas como `気`+`に`+`なる`, o prolongaciones coloquiales
    /// partidas en varios tokens como `すご`+`ー`+`い`).
    fn match_compound(&self, toks: &[Tok], surf: &[String], i: usize) -> Option<(usize, String, String, String, Vec<WordDef>)> {
        if self.is_empty() {
            return None;
        }
        let max_len = MAX_COMPOUND_TOKS.min(toks.len() - i);
        if max_len < 2 {
            return None;
        }
        for len in (2..=max_len).rev() {
            let slice = &toks[i..i + len];
            // Ningun token del compuesto puede ser puntuacion pura ni espacio (salvo `ー` que puede alargar vocales).
            if slice.iter().enumerate().any(|(k, _)| !surf[i + k].chars().any(|c| c.is_alphanumeric() || c == 'ー')) {
                continue;
            }
            // Exigir al menos una palabra de contenido (`n`, `v`, `a`, `adv`).
            if !slice.iter().any(|t| matches!(t.pos.as_str(), "n" | "v" | "a" | "adv")) {
                continue;
            }
            let combined: String = surf[i..i + len].concat();
            if combined.chars().count() < 2 {
                continue;
            }
            let last = &slice[len - 1];
            let pos = if matches!(last.pos.as_str(), "v" | "a") { last.pos.clone() } else { "n".to_string() };
            // 1) Superficie exacta (`高校生`, `生徒会長`, `目の前`, `当たり前`)
            let defs = self.lookup_exact_term(&combined);
            if !defs.is_empty() {
                return Some((len, combined.clone(), combined, pos, defs));
            }
            // 2) Superficies previas + forma de diccionario del ultimo token (`気`+`に`+`なった` -> `気になる`)
            if let Some(lb) = &last.base {
                let mut with_base: String = surf[i..i + len - 1].concat();
                with_base.push_str(lb);
                if with_base != combined {
                    let defs = self.lookup_exact_term(&with_base);
                    if !defs.is_empty() {
                        return Some((len, combined, with_base, pos, defs));
                    }
                }
            }
            // 3) Normalizacion coloquial / desconjugacion sobre ventana partida (`すご`+`ー`+`い` -> `すごい`, `待っ`+`て`+`ぇぇ` -> `待つ`)
            if combined.contains('ー') || combined.chars().any(|c| matches!(c, 'ぁ' | 'ぃ' | 'ぅ' | 'ぇ' | 'ぉ' | 'っ' | 'ッ')) {
                for cand in normalize_colloquial(&combined) {
                    let defs = self.lookup(&cand, None);
                    if !defs.is_empty() {
                        let base = defs.first().map(|d| d.term.clone()).unwrap_or(cand);
                        return Some((len, combined, base, pos, defs));
                    }
                    for deinf in deinflect_candidates(&cand) {
                        let defs = self.lookup(&deinf, None);
                        if !defs.is_empty() {
                            let base = defs.first().map(|d| d.term.clone()).unwrap_or(deinf);
                            return Some((len, combined, base, pos, defs));
                        }
                    }
                }
            }
        }
        None
    }

    /// Palabras principales de una linea (compuestos multi-token, sustantivos, verbos, adjetivos, adverbios,
    /// interjecciones) con acepciones, respaldo coloquial/desconjugacion, frecuencia y kanji.
    pub fn words(&self, toks: &[Tok]) -> Vec<WordInfo> {
        let surf: Vec<String> = toks.iter().map(|t| t.parts.iter().map(|p| p.0.as_str()).collect()).collect();
        let mut out: Vec<WordInfo> = Vec::new();
        let mut i = 0;
        while i < toks.len() && out.len() < MAX_WORDS {
            // Primero probar compuestos y expresiones multi-token (`高校生`, `気になる`, `すごーい`).
            if let Some((len, surface, base, pos, defs)) = self.match_compound(toks, &surf, i) {
                if !out.iter().any(|w| w.base == base) {
                    let freq = self.freq_of(&base, defs.first().map(|d| d.reading.as_str()));
                    let kanji = self.kanji_of(&base);
                    out.push(WordInfo { tok: i as u32, surface, base, pos, defs, freq, kanji });
                }
                i += len;
                continue;
            }
            let t = &toks[i];
            if !matches!(t.pos.as_str(), "n" | "v" | "a" | "adv" | "i") {
                i += 1;
                continue;
            }
            let surface = surf[i].clone();
            if !surface.chars().any(|c| c.is_alphanumeric()) {
                i += 1;
                continue;
            }
            let mut base = t.base.clone().unwrap_or_else(|| surface.clone());
            if out.iter().any(|w| w.base == base) {
                i += 1;
                continue;
            }
            // lectura de la superficie (solo sirve para filtrar cuando la base es la propia superficie)
            let reading: String = t.parts.iter().map(|(b, r)| r.clone().unwrap_or_else(|| b.clone())).collect();
            let rd = (base == surface && reading != surface).then_some(reading.as_str());
            let mut defs = self.lookup(&base, rd);
            if defs.is_empty() && base != surface {
                defs = self.lookup(&surface, None);
            }
            // fusiones del tokenizador que no suelen estar como entrada: 勉強する -> 勉強, お茶 -> 茶
            if defs.is_empty() {
                let stem = base
                    .strip_suffix("する")
                    .filter(|s| !s.is_empty())
                    .or_else(|| ["お", "ご", "御"].iter().find_map(|p| base.strip_prefix(p)).filter(|s| !s.is_empty()));
                if let Some(s) = stem {
                    defs = self.lookup(s, None);
                }
            }
            // Verbos compuestos fusionados no listados en JMdict (p. ej. `食べ始める` -> `食べる`).
            if defs.is_empty() && t.pos == "v" {
                if let Some((found_base, found_defs)) = self.lookup_compound_verb_fallback(&base) {
                    base = found_base;
                    defs = found_defs;
                }
            }
            // Respaldo coloquial + desconjugacion ligera (`すごーい`, `やべー`, `食べちゃった`, `行かなきゃ`, `知らん`).
            if defs.is_empty() && !self.is_empty() {
                if let Some((found_base, found_defs)) = self.lookup_colloquial_fallback(&surface, &base) {
                    if !out.iter().any(|w| w.base == found_base) {
                        base = found_base;
                        defs = found_defs;
                    } else {
                        i += 1;
                        continue;
                    }
                }
            }
            // un sustantivo en kana sin entrada suele ser un trozo suelto: fuera, salvo que no haya diccionario
            if defs.is_empty() && !self.is_empty() && !surface.chars().any(is_kanji_or_kata) {
                i += 1;
                continue;
            }
            let freq = self.freq_of(&base, defs.first().map(|d| d.reading.as_str()).or(rd));
            let kanji = self.kanji_of(&base);
            out.push(WordInfo { tok: i as u32, surface, base, pos: t.pos.clone(), defs, freq, kanji });
            i += 1;
        }
        out
    }

    fn lookup_compound_verb_fallback(&self, base: &str) -> Option<(String, Vec<WordDef>)> {
        const AUX_VERBS: [&str; 12] = ["始める", "終わる", "続ける", "出す", "込む", "切る", "合う", "直す", "過ぎる", "忘れる", "かける", "抜く"];
        for suf in AUX_VERBS {
            if let Some(head) = base.strip_suffix(suf).filter(|h| !h.is_empty()) {
                for cand in deinflect_masu_stem(head) {
                    let defs = self.lookup(&cand, None);
                    if !defs.is_empty() {
                        return Some((cand, defs));
                    }
                }
            }
        }
        None
    }

    fn lookup_colloquial_fallback(&self, surface: &str, base: &str) -> Option<(String, Vec<WordDef>)> {
        let mut seeds = Vec::new();
        seeds.push(surface.to_string());
        if base != surface {
            seeds.push(base.to_string());
        }
        for seed in seeds {
            let mut expanded = vec![seed.clone()];
            expanded.extend(normalize_colloquial(&seed));
            for form in expanded {
                let defs = self.lookup(&form, None);
                if !defs.is_empty() {
                    let term = defs.first().map(|d| d.term.clone()).unwrap_or(form);
                    return Some((term, defs));
                }
                for cand in deinflect_candidates(&form) {
                    let defs = self.lookup(&cand, None);
                    if !defs.is_empty() {
                        let term = defs.first().map(|d| d.term.clone()).unwrap_or(cand);
                        return Some((term, defs));
                    }
                }
            }
        }
        None
    }
}

fn parse_row(row: &Value, dict: u16) -> Option<Entry> {
    let a = row.as_array()?;
    let term = a.first()?.as_str()?.to_string();
    let reading = a.get(1).and_then(Value::as_str).unwrap_or("").to_string();
    let mut tags: Vec<String> = a.get(2).and_then(Value::as_str).unwrap_or("").split_whitespace().map(String::from).collect();
    let score = a.get(4).and_then(Value::as_i64).unwrap_or(0);
    let (gloss, seq): (Vec<&Value>, i64) = match a.get(5) {
        Some(Value::Array(g)) => (g.iter().collect(), a.get(6).and_then(Value::as_i64).unwrap_or(0)),
        _ => (a.iter().skip(5).collect(), 0),
    };
    let mut glosses = Vec::new();
    for g in gloss {
        match g {
            Value::String(s) => push_gloss(&mut glosses, s),
            Value::Object(o) => match o.get("type").and_then(Value::as_str) {
                Some("text") => push_gloss(&mut glosses, o.get("text").and_then(Value::as_str).unwrap_or("")),
                Some("structured-content") => {
                    let mut buf = String::new();
                    flatten(o.get("content").unwrap_or(&Value::Null), &mut buf, &mut tags);
                    for l in buf.split('\n') {
                        push_gloss(&mut glosses, l);
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
    tags.dedup();
    Some(Entry { term, reading, tags, glosses, score, seq, dict })
}

/// Titulo de un diccionario de gramatica por convencion («Grammar», «文法», «gramática»).
fn is_grammar_title(t: &str) -> bool {
    let l = t.to_lowercase();
    l.contains("grammar") || l.contains("gramática") || l.contains("gramatica") || t.contains("文法")
}

/// Titulo o archivo de un diccionario de nombres propios (JMnedict / ENAMDICT).
fn is_name_dict_title(t: &str, file: &str) -> bool {
    let l = t.to_lowercase();
    l.contains("jmnedict") || l.contains("enamdict") || t.contains("人名") || t.contains("固有名詞") || file.contains("jmnedict") || file.contains("enamdict")
}

/// Candidatos de gramatica construidos directamente sobre morfemas sin fusionar `morphemes[i..i+len]`.
fn morph_gram_candidates(morphemes: &[Morpheme], i: usize, len: usize) -> Vec<String> {
    let slice = &morphemes[i..i + len];
    // Descartar secuencias con puntuacion/espacios.
    if slice.iter().any(|m| !m.surface.chars().any(|c| c.is_alphanumeric() || c == 'ー')) {
        return Vec::new();
    }
    let first = &slice[0];
    if len == 1 {
        let n = first.surface.chars().count();
        let ok = match first.major.as_str() {
            "助詞" => n >= 2,
            "助動詞" => n >= 3 || matches!(first.surface.as_str(), "じゃん" | "っけ"),
            _ => matches!(first.surface.as_str(), "じゃん" | "っけ" | "ってば"),
        };
        if !ok {
            return Vec::new();
        }
        let mut out = vec![first.surface.clone()];
        if first.base != first.surface && first.base.chars().count() >= 2 {
            out.push(first.base.clone());
        }
        add_colloquial_gram_aliases(&first.surface, &mut out);
        return out;
    }
    // Secuencias de 2..=6 morfemas: deben empezar por particula, auxiliar, verbo auxiliar/sufijo o expresion gramatical.
    let starts_ok = matches!(first.major.as_str(), "助詞" | "助動詞" | "接続詞" | "副詞")
        || matches!(first.sub1.as_str(), "非自立" | "接尾" | "接続助詞")
        || first.surface.ends_with('て')
        || first.surface.ends_with('で')
        || matches!(first.surface.as_str(), "なけれ" | "なく" | "か" | "こと" | "もの" | "ため" | "よう" | "はず" | "わけ" | "つもり");
    if !starts_ok {
        return Vec::new();
    }
    let joined: String = slice.iter().map(|m| m.surface.as_str()).collect();
    let mut out = vec![joined.clone()];
    let last = &slice[len - 1];
    if last.base != last.surface && !last.base.is_empty() {
        let mut with_base: String = slice[..len - 1].iter().map(|m| m.surface.as_str()).collect();
        with_base.push_str(&last.base);
        if with_base != joined {
            out.push(with_base);
        }
    }
    // Si el primer morfema es un verbo principal que acaba en て/で, probar tambien quitando su raiz (p. ej. 食べ+てる).
    let mut extras = Vec::new();
    for s in &out {
        add_colloquial_gram_aliases(s, &mut extras);
    }
    out.extend(extras);
    out
}

/// Equivale formas gramaticales coloquiales a su forma canonica en diccionarios de gramatica.
fn add_colloquial_gram_aliases(s: &str, out: &mut Vec<String>) {
    const MAP: [(&str, &str); 14] = [
        ("てる", "ている"),
        ("てた", "ている"),
        ("てない", "ている"),
        ("でる", "でいる"),
        ("でた", "でいる"),
        ("ちゃう", "てしまう"),
        ("ちゃった", "てしまう"),
        ("ちゃって", "てしまう"),
        ("じゃう", "でしまう"),
        ("じゃった", "でしまう"),
        ("とく", "ておく"),
        ("といた", "ておく"),
        ("なきゃ", "なければならない"),
        ("なくちゃ", "なければならない"),
    ];
    for (col, std_form) in MAP {
        if s == col || s.ends_with(col) && s.len() == col.len() {
            out.push(std_form.to_string());
        }
    }
    if s == "じゃん" {
        out.push("じゃないか".to_string());
    }
}

/// Normalizacion suave de habla coloquial de VNs solo para consulta en diccionario:
/// vocales alargadas (`すごーい`, `待ってぇぇ`), `っ` enfatico (`やばっ`), fusion en `え` (`すげー`, `やべー`, `わかんねー`),
/// `〜っす` y `〜んない` (`わかんない` -> `わからない`).
pub(crate) fn normalize_colloquial(input: &str) -> Vec<String> {
    fn push_unique(out: &mut Vec<String>, orig: &str, s: String) {
        if !s.is_empty() && s != orig && !out.contains(&s) {
            out.push(s);
        }
    }
    let mut out: Vec<String> = Vec::new();
    let s = input.trim();
    if s.is_empty() {
        return out;
    }
    // 1) Quitar `っ`/`ッ` enfatico final (`やばっ` -> `やば` y `やばい`, `すごっ` -> `すごい`).
    if let Some(stem) = s.strip_suffix('っ').or_else(|| s.strip_suffix('ッ')) {
        if stem.chars().count() >= 2 {
            push_unique(&mut out, input, stem.to_string());
            push_unique(&mut out, input, format!("{stem}い"));
        }
    }
    // 2) Quitar `っす` (`すごいっす` -> `すごい`).
    if let Some(stem) = s.strip_suffix("っす") {
        if stem.chars().count() >= 2 {
            push_unique(&mut out, input, stem.to_string());
        }
    }
    // 3) Colapsar `ー` y vocales pequenas repetidas (`すごーい` -> `すごい`, `待ってぇぇ` -> `待って`, `うそぉ` -> `うそ`).
    let collapsed = collapse_prolongations(s);
    if collapsed != s {
        push_unique(&mut out, input, collapsed.clone());
        // `行こー` -> `行こう`
        if s.ends_with('ー') || s.ends_with('ぉ') {
            push_unique(&mut out, input, format!("{collapsed}う"));
        }
    }
    // 4) Fusion vocalica `あい`/`おい` -> `えー`/`ええ`/`ぇ` (`すげー`->`すごい`, `やべー`->`やばい`, `うめえ`->`うまい`, `わかんねー`->`わかんない`).
    for base in [s.to_string(), collapsed] {
        for form in expand_e_fusion(&base) {
            push_unique(&mut out, input, form);
        }
    }
    // 5) `〜んない` -> `〜らない` (`わかんない` -> `わからない`, `つまんない` -> `つまらない`).
    let snapshot = out.clone();
    for src in std::iter::once(s.to_string()).chain(snapshot) {
        if let Some(head) = src.strip_suffix("んない") {
            if !head.is_empty() {
                push_unique(&mut out, input, format!("{head}らない"));
            }
        }
        if let Some(head) = src.strip_suffix("んなかった") {
            if !head.is_empty() {
                push_unique(&mut out, input, format!("{head}らなかった"));
            }
        }
    }
    out
}

fn collapse_prolongations(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut res = String::with_capacity(s.len());
    for (idx, &c) in chars.iter().enumerate() {
        if c == 'ー' && idx > 0 && matches!(chars[idx - 1], '\u{3041}'..='\u{3096}') {
            // En hiragana `ー` es casi siempre alargamiento coloquial (`すごーい`, `ねーー`).
            continue;
        }
        if matches!(c, 'ぁ' | 'ぃ' | 'ぅ' | 'ぇ' | 'ぉ') && idx > 0 {
            continue;
        }
        res.push(c);
    }
    res
}

fn expand_e_fusion(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Some(stem) = s
        .strip_suffix('ー')
        .or_else(|| s.strip_suffix('え'))
        .or_else(|| s.strip_suffix('ぇ'))
    else {
        return out;
    };
    let Some(last) = stem.chars().last() else { return out };
    let prefix = &stem[..stem.len() - last.len_utf8()];
    if prefix.is_empty() {
        return out;
    }
    let alts: &[char] = match last {
        'け' => &['か', 'こ'],
        'げ' => &['ご', 'が'],
        'せ' => &['さ', 'そ'],
        'ぜ' => &['ざ', 'ぞ'],
        'て' => &['た', 'と'],
        'で' => &['だ', 'ど'],
        'ね' => &['な', 'の'],
        'べ' => &['ば', 'ぼ'],
        'め' => &['ま', 'も'],
        'れ' => &['ら', 'ろ'],
        'え' => &['あ', 'お'],
        _ => &[],
    };
    for &a in alts {
        out.push(format!("{prefix}{a}い"));
    }
    out
}

/// Desconjugador ligero (BFS de hasta 2 pasos) como respaldo cuando `Dict::lookup` no encuentra la forma
/// devuelta por Lindera: cubre contracciones coloquiales (`食べちゃった`, `見てる`, `買っとく`, `行かなきゃ`, `知らん`)
/// y conjugaciones basicas de verbos y adjetivos-i.
pub(crate) fn deinflect_candidates(input: &str) -> Vec<String> {
    let mut visited: HashSet<String> = HashSet::new();
    let mut queue: VecDeque<(String, u8)> = VecDeque::new();
    let mut out: Vec<String> = Vec::new();
    visited.insert(input.to_string());
    queue.push_back((input.to_string(), 0));
    while let Some((cur, depth)) = queue.pop_front() {
        if depth >= 2 {
            continue;
        }
        for next in deinflect_step(&cur) {
            if next.chars().count() < 2 {
                continue;
            }
            if visited.insert(next.clone()) {
                out.push(next.clone());
                queue.push_back((next, depth + 1));
            }
        }
    }
    out
}

fn deinflect_step(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    // 1) Contracciones coloquiales -> forma て / で / ない
    const COLLOQ: [(&str, &str); 27] = [
        ("ちゃった", "て"), ("ちゃって", "て"), ("ちゃう", "て"), ("ちゃわない", "て"), ("ちゃえば", "て"), ("ちゃえ", "て"),
        ("じゃった", "で"), ("じゃって", "で"), ("じゃう", "で"), ("じゃわない", "で"), ("じゃえば", "で"), ("じゃえ", "で"),
        ("といた", "て"), ("といて", "て"), ("とく", "て"), ("とかない", "て"),
        ("どいた", "で"), ("どいて", "で"), ("どく", "で"), ("どかない", "で"),
        ("てる", "て"), ("てた", "て"), ("てない", "て"), ("てんの", "て"), ("てんだ", "て"),
        ("でる", "で"), ("でた", "で"),
    ];
    for (suf, rep) in COLLOQ {
        if let Some(h) = s.strip_suffix(suf).filter(|h| !h.is_empty()) {
            out.push(format!("{h}{rep}"));
        }
    }
    for suf in ["なきゃ", "なくちゃ", "なけりゃ"] {
        if let Some(h) = s.strip_suffix(suf).filter(|h| !h.is_empty()) {
            out.push(format!("{h}ない"));
        }
    }
    // Negativo coloquial `〜ん` (`知らん`, `わからん`)
    if let Some(h) = s.strip_suffix('ん').filter(|h| !h.is_empty()) {
        out.push(format!("{h}ない"));
    }
    // 2) Forma て / た / たら / たり
    for suf in ["たら", "たり", "て", "た"] {
        if let Some(h) = s.strip_suffix(suf).filter(|h| !h.is_empty()) {
            if h == "行っ" {
                out.push("行く".into());
            } else if let Some(b) = h.strip_suffix('っ') {
                for r in ['う', 'つ', 'る'] {
                    out.push(format!("{b}{r}"));
                }
            } else if let Some(b) = h.strip_suffix('い') {
                out.push(format!("{b}く"));
            } else if let Some(b) = h.strip_suffix('し') {
                out.push(format!("{b}す"));
                if !b.is_empty() {
                    out.push(format!("{b}する"));
                }
            }
            out.push(format!("{h}る"));
        }
    }
    // 3) Forma で / だ / だら / だり
    for suf in ["だら", "だり", "で", "だ"] {
        if let Some(h) = s.strip_suffix(suf).filter(|h| !h.is_empty()) {
            if let Some(b) = h.strip_suffix('い') {
                out.push(format!("{b}ぐ"));
            } else if let Some(b) = h.strip_suffix('ん') {
                for r in ['む', 'ぶ', 'ぬ'] {
                    out.push(format!("{b}{r}"));
                }
            }
        }
    }
    // 4) Negativo (`ない`, `なかった`, `なくて`, `ず`, `ぬ`)
    for suf in ["なかった", "なくて", "ない", "ず", "ぬ"] {
        if let Some(h) = s.strip_suffix(suf).filter(|h| !h.is_empty()) {
            out.push(format!("{h}る"));
            if let Some(last) = h.chars().last() {
                let p = &h[..h.len() - last.len_utf8()];
                let u = match last {
                    'わ' => Some('う'), 'か' => Some('く'), 'が' => Some('ぐ'), 'さ' => Some('す'),
                    'た' => Some('つ'), 'な' => Some('ぬ'), 'ば' => Some('ぶ'), 'ま' => Some('む'), 'ら' => Some('る'),
                    _ => None,
                };
                if let Some(u) = u {
                    out.push(format!("{p}{u}"));
                }
                if last == 'く' && !p.is_empty() {
                    out.push(format!("{p}い"));
                }
            }
        }
    }
    // 5) Adjetivos -i (`かった`, `くない`, `くなかった`, `くて`, `く`, `さ`, `すぎる`)
    for suf in ["くなかった", "くない", "かった", "くて", "すぎる", "く", "さ"] {
        if let Some(h) = s.strip_suffix(suf).filter(|h| !h.is_empty()) {
            out.push(format!("{h}い"));
        }
    }
    // 6) Forma ます / たい / ながら
    for suf in ["ました", "ません", "ます", "たい", "たく", "たかった", "ながら"] {
        if let Some(h) = s.strip_suffix(suf).filter(|h| !h.is_empty()) {
            out.extend(deinflect_masu_stem(h));
        }
    }
    // 7) Pasiva / causativa (`られる`, `させる`, `れる`, `せる`)
    for suf in ["られる", "させる", "れる", "せる"] {
        if let Some(h) = s.strip_suffix(suf).filter(|h| !h.is_empty()) {
            out.push(format!("{h}る"));
            if let Some(last) = h.chars().last() {
                let p = &h[..h.len() - last.len_utf8()];
                if let Some(u) = match last {
                    'わ' => Some('う'), 'か' => Some('く'), 'が' => Some('ぐ'), 'さ' => Some('す'),
                    'た' => Some('つ'), 'な' => Some('ぬ'), 'ば' => Some('ぶ'), 'ま' => Some('む'), 'ら' => Some('る'),
                    _ => None,
                } {
                    out.push(format!("{p}{u}"));
                }
            }
        }
    }
    // 8) Condicional `ば`
    if let Some(h) = s.strip_suffix('ば').filter(|h| !h.is_empty()) {
        if let Some(b) = h.strip_suffix("けれ") {
            out.push(format!("{b}い"));
        } else if let Some(last) = h.chars().last() {
            let p = &h[..h.len() - last.len_utf8()];
            if let Some(u) = match last {
                'え' => Some('う'), 'け' => Some('く'), 'げ' => Some('ぐ'), 'せ' => Some('す'),
                'て' => Some('つ'), 'ね' => Some('ぬ'), 'べ' => Some('ぶ'), 'め' => Some('む'), 'れ' => Some('る'),
                _ => None,
            } {
                out.push(format!("{p}{u}"));
            }
        }
    }
    out
}

fn deinflect_masu_stem(h: &str) -> Vec<String> {
    let mut out = vec![format!("{h}る")];
    if let Some(last) = h.chars().last() {
        let p = &h[..h.len() - last.len_utf8()];
        if let Some(u) = match last {
            'い' => Some('う'), 'き' => Some('く'), 'ぎ' => Some('ぐ'), 'し' => Some('す'),
            'ち' => Some('つ'), 'に' => Some('ぬ'), 'び' => Some('ぶ'), 'み' => Some('む'), 'り' => Some('る'),
            _ => None,
        } {
            out.push(format!("{p}{u}"));
        }
    }
    out
}

/// Clave de busqueda de un termino de gramatica: sin marcas iniciales como «〜».
fn gram_key(term: &str) -> String {
    term.trim().trim_start_matches(|c: char| matches!(c, '〜' | '～' | '~' | '-' | '－' | '…' | '・' | '＋' | '+' | ' ')).trim().to_string()
}

fn is_conj_end(c: char) -> bool {
    matches!(c, 'る' | 'う' | 'く' | 'ぐ' | 'す' | 'つ' | 'ぬ' | 'ぶ' | 'む' | 'い')
}

/// Textos que se prueban contra el diccionario de gramatica para la secuencia `toks[i..i+len]`: la superficie junta,
/// con el ultimo token en su forma de diccionario, y partiendo de cada posicion interna del primer token si es un
/// verbo/adjetivo/auxiliar (行ってくれた -> てくれた). Una particula suelta de una letra, o un auxiliar corto, no cuentan.
fn gram_texts(toks: &[Tok], surf: &[String], i: usize, len: usize) -> Vec<String> {
    let first = &toks[i];
    let first_chars: Vec<char> = surf[i].chars().collect();
    let conj = matches!(first.pos.as_str(), "v" | "a" | "aux");
    if len == 1 {
        let n = first_chars.len();
        let ok0 = match first.pos.as_str() {
            "p" => n >= 2,
            "aux" => n >= 3,
            "v" | "a" => false, // la palabra entera no es gramatica: solo sus terminaciones
            _ => false,
        };
        let mut out = Vec::new();
        if ok0 {
            out.push(surf[i].clone());
        }
        if conj {
            for k in 1..n.saturating_sub(1) {
                out.push(first_chars[k..].iter().collect());
            }
        }
        return out;
    }
    // secuencia: solo si el primer token es particula, auxiliar, verbo/adjetivo o termina en て/で
    if !(conj || first.pos == "p" || surf[i].ends_with('て') || surf[i].ends_with('で')) {
        return Vec::new();
    }
    let mut starts: Vec<String> = vec![surf[i].clone()];
    if conj {
        for k in 1..first_chars.len() {
            starts.push(first_chars[k..].iter().collect());
        }
    } else if let Some(c) = first_chars.last().filter(|c| matches!(c, 'て' | 'で')) {
        starts.push(c.to_string());
    }
    let mid: String = surf[i + 1..i + len - 1].concat();
    let last = &toks[i + len - 1];
    let last_base = last.base.clone().unwrap_or_else(|| surf[i + len - 1].clone());
    let mut out = Vec::new();
    for f in &starts {
        out.push(format!("{f}{mid}{}", surf[i + len - 1]));
        out.push(format!("{f}{mid}{last_base}"));
    }
    out
}

/// `term_meta_bank`: `[termino, "freq", dato]` con dato = numero | `{value}` | `{reading, frequency: numero | {value}}`.
fn parse_freq(row: &Value) -> Option<(String, String, u32)> {
    let a = row.as_array()?;
    if a.get(1)?.as_str()? != "freq" {
        return None;
    }
    let term = a.first()?.as_str()?.to_string();
    let data = a.get(2)?;
    fn num(v: &Value) -> Option<u32> {
        match v {
            Value::Number(n) => n.as_f64().map(|f| f.max(0.0) as u32),
            Value::Object(o) => o.get("value").and_then(num),
            _ => None,
        }
    }
    match data {
        Value::Object(o) if o.contains_key("frequency") => {
            let reading = o.get("reading").and_then(Value::as_str).unwrap_or("").to_string();
            Some((term, reading, num(o.get("frequency")?)?))
        }
        v => Some((term, String::new(), num(v)?)),
    }
}

/// `kanji_bank`: `[caracter, onyomi, kunyomi, etiquetas, significados[], estadisticas]`.
fn parse_kanji(row: &Value) -> Option<KanjiInfo> {
    let a = row.as_array()?;
    let ch = a.first()?.as_str()?.to_string();
    if ch.chars().count() != 1 {
        return None;
    }
    let split = |v: Option<&Value>| -> Vec<String> { v.and_then(Value::as_str).unwrap_or("").split_whitespace().map(String::from).collect() };
    let meanings: Vec<String> = a.get(4)?.as_array()?.iter().filter_map(Value::as_str).map(String::from).collect();
    Some(KanjiInfo { ch, meanings, onyomi: split(a.get(1)), kunyomi: split(a.get(2)) })
}

fn push_gloss(out: &mut Vec<String>, s: &str) {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if !s.is_empty() && !out.contains(&s) {
        out.push(s);
    }
}

/// Aplana contenido estructurado: texto plano con `\n` entre bloques. Las etiquetas de categoria van a `tags`.
fn flatten(v: &Value, out: &mut String, tags: &mut Vec<String>) {
    match v {
        Value::String(s) => out.push_str(s),
        Value::Array(a) => a.iter().for_each(|x| flatten(x, out, tags)),
        Value::Object(o) => {
            let tag = o.get("tag").and_then(Value::as_str).unwrap_or("");
            let data = o.get("data");
            let dc = data.and_then(|d| d.get("content")).and_then(Value::as_str).unwrap_or("");
            if matches!(dc, "example-sentence" | "attribution" | "forms" | "xref" | "references" | "antonym" | "info-gloss" | "source-language")
                || matches!(tag, "img" | "rt" | "rp")
            {
                return;
            }
            let content = o.get("content").unwrap_or(&Value::Null);
            // etiquetas de JMdict: <span data-code="n" title="noun">noun</span>
            if tag == "span" && (data.and_then(|d| d.get("code")).is_some() || dc == "part-of-speech-info" || dc == "misc-info" || dc == "field-info") {
                let mut t = String::new();
                flatten(content, &mut t, tags);
                let t = data.and_then(|d| d.get("code")).and_then(Value::as_str).map(String::from).unwrap_or(t);
                if !t.trim().is_empty() && !tags.contains(&t) {
                    tags.push(t.trim().to_string());
                }
                return;
            }
            let block = matches!(tag, "li" | "div" | "ul" | "ol" | "p" | "tr" | "table" | "details" | "summary" | "br");
            if block {
                out.push('\n');
            }
            flatten(content, out, tags);
            if block {
                out.push('\n');
            }
        }
        _ => {}
    }
}

fn is_kana(c: char) -> bool {
    matches!(c, '\u{3041}'..='\u{3096}' | '\u{30A1}'..='\u{30FA}' | 'ー')
}

fn is_kanji_or_kata(c: char) -> bool {
    matches!(c, '\u{4E00}'..='\u{9FFF}' | '\u{3400}'..='\u{4DBF}' | '\u{F900}'..='\u{FAFF}' | '々' | '\u{30A1}'..='\u{30FA}')
}

fn kata_to_hira(s: &str) -> String {
    s.chars()
        .map(|c| if matches!(c, '\u{30A1}'..='\u{30F6}') { char::from_u32(c as u32 - 0x60).unwrap_or(c) } else { c })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn dict() -> Dict {
        let mut d = Dict::default();
        d.names.push("JMdict".into());
        for row in [
            json!(["雪", "ゆき", "n", "", 10, ["snow"], 1, ""]),
            json!(["降る", "ふる", "v5r vi", "v5", 5, [{"type": "structured-content", "content": [
                {"tag": "ul", "content": [{"tag": "li", "content": "to fall (of rain, snow, etc.)"}, {"tag": "li", "content": "to come down"}]},
                {"tag": "div", "data": {"content": "example-sentence"}, "content": "雨が降る"}
            ]}], 2, ""]),
            json!(["一緒", "いっしょ", "n vs", "", 1, ["together"], 3, ""]),
        ] {
            d.push(parse_row(&row, 0).unwrap());
        }
        d
    }

    #[test]
    fn contenido_estructurado() {
        let d = dict();
        let r = d.lookup("降る", None);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].senses[0].glosses, vec!["to fall (of rain, snow, etc.)", "to come down"]);
        assert_eq!(r[0].senses[0].tags, vec!["v5r", "vi"]);
    }

    #[test]
    fn palabras_de_linea() {
        let d = dict();
        let tk = super::super::Tokenizer::new().unwrap();
        let toks = tk.tokens("雪が降っていた。一緒に");
        let w = d.words(&toks);
        let bases: Vec<&str> = w.iter().map(|w| w.base.as_str()).collect();
        assert!(bases.contains(&"雪"), "{bases:?}");
        assert!(bases.contains(&"降る"), "{bases:?}");
        let f = w.iter().find(|w| w.base == "降る").unwrap();
        assert_eq!(f.defs[0].senses[0].glosses[0], "to fall (of rain, snow, etc.)");
        assert!(w.iter().all(|w| w.pos != "p"));
    }

    #[test]
    fn frecuencia_y_kanji() {
        assert_eq!(parse_freq(&json!(["雪", "freq", 1800])), Some(("雪".into(), "".into(), 1800)));
        assert_eq!(parse_freq(&json!(["雪", "freq", {"value": 7, "displayValue": "7㋕"}])), Some(("雪".into(), "".into(), 7)));
        assert_eq!(parse_freq(&json!(["降る", "freq", {"reading": "ふる", "frequency": {"value": 900}}])), Some(("降る".into(), "ふる".into(), 900)));
        assert_eq!(parse_freq(&json!(["雪", "pitch", 3])), None);
        let k = parse_kanji(&json!(["雪", "セツ", "ゆき", "", ["nieve", "nevada"], {}])).unwrap();
        assert_eq!((k.onyomi.clone(), k.kunyomi.clone(), k.meanings.len()), (vec!["セツ".to_string()], vec!["ゆき".to_string()], 2));
        let mut d = dict();
        d.freq.entry("雪".into()).or_default().push(("ゆき".into(), 1800));
        d.kanji.insert('雪', k);
        let tk = super::super::Tokenizer::new().unwrap();
        let w = d.words(&tk.tokens("雪が降った"));
        let yuki = w.iter().find(|w| w.base == "雪").unwrap();
        assert_eq!(yuki.freq, Some(1800));
        assert_eq!(yuki.kanji[0].ch, "雪");
        assert!(w.iter().find(|w| w.base == "降る").unwrap().freq.is_none());
    }

    fn grammar_dict() -> Dict {
        let mut d = Dict::default();
        d.names.push("Gramática".into());
        for (t, g) in [("〜てくれる", "hacer algo por mi"), ("かどうか", "si... o no"), ("まで", "hasta"), ("〜てる", "forma coloquial de ている"), ("は", "tema")] {
            d.push_grammar(parse_row(&json!([t, "", "", "", 0, [g], 1, ""]), 0).unwrap());
        }
        d
    }

    #[test]
    fn gramatica_por_secuencias() {
        let d = grammar_dict();
        assert!(d.has_grammar());
        let tk = super::super::Tokenizer::new().unwrap();
        let toks = tk.tokens("駅まで一緒に行ってくれた");
        let g = d.grammar(&toks);
        let terms: Vec<&str> = g.iter().map(|g| g.term.as_str()).collect();
        assert!(terms.contains(&"まで"), "{terms:?} {:?}", toks.iter().map(|t| (t.parts.iter().map(|p| p.0.clone()).collect::<String>(), t.pos.clone(), t.base.clone())).collect::<Vec<_>>());
        assert!(terms.contains(&"〜てくれる"), "{terms:?} {:?}", toks.iter().map(|t| (t.parts.iter().map(|p| p.0.clone()).collect::<String>(), t.pos.clone(), t.base.clone())).collect::<Vec<_>>());
        // «は» suelta (una letra) no cuenta
        let g2 = d.grammar(&tk.tokens("僕は行く"));
        assert!(g2.is_empty(), "{:?}", g2.iter().map(|g| &g.term).collect::<Vec<_>>());
        let g3 = d.grammar(&tk.tokens("来るかどうか迷う"));
        assert!(g3.iter().any(|g| g.term == "かどうか"));
        // rangos validos y sin solapes
        let toks = tk.tokens("駅まで一緒に行ってくれた");
        let mut last_end = -1i64;
        for h in d.grammar(&toks) {
            assert!(h.toks[0] as i64 > last_end && h.toks[0] <= h.toks[1] && (h.toks[1] as usize) < toks.len());
            last_end = h.toks[1] as i64;
        }
        // un diccionario sin gramatica no detecta nada
        assert!(Dict::default().grammar(&toks).is_empty());
    }

    #[test]
    fn titulos_de_gramatica() {
        assert!(is_grammar_title("Dictionary of Basic Japanese Grammar"));
        assert!(is_grammar_title("日本語文法辞典"));
        assert!(is_grammar_title("Gramática japonesa"));
        assert!(!is_grammar_title("JMdict (Spanish)"));
        assert_eq!(gram_key("〜てくれる"), "てくれる");
        assert_eq!(gram_key("～ ている"), "ている");
    }

    #[test]
    fn busqueda_por_lectura() {
        let d = dict();
        assert_eq!(d.lookup("ゆき", None)[0].term, "雪");
        assert!(d.lookup("ない", None).is_empty());
    }

    #[test]
    fn compuestos_multitoken_coloquial_y_jmnedict() {
        let mut d = dict();
        d.names.push("JMnedict".into());
        for row in [
            json!(["高校生", "こうこうせい", "n", "", 10, ["estudiante de instituto"], 10, ""]),
            json!(["気になる", "きになる", "v5r", "", 10, ["preocupar; llamar la atención"], 11, ""]),
            json!(["すごい", "すごい", "adj-i", "", 10, ["increíble"], 12, ""]),
            json!(["やばい", "やばい", "adj-i", "", 10, ["peligroso; brutal"], 13, ""]),
            json!(["食べる", "たべる", "v1", "", 10, ["comer"], 14, ""]),
            json!(["知る", "しる", "v5r", "", 10, ["saber"], 15, ""]),
            json!(["行く", "いく", "v5k-s", "", 10, ["ir"], 16, ""]),
        ] {
            d.push(parse_row(&row, 0).unwrap());
        }
        d.push_name(parse_row(&json!(["蒼月", "あおつき", "surname", "", 1, ["Aotsuki"], 100, ""]), 1).unwrap());

        let tk = super::super::Tokenizer::new().unwrap();

        // Compuesto partido por IPADIC (`高校` + `生` -> `高校生`) y expresion (`気` + `に` + `なった` -> `気になる`)
        let w = d.words(&tk.tokens("高校生が気になった"));
        let bases: Vec<&str> = w.iter().map(|x| x.base.as_str()).collect();
        assert!(bases.contains(&"高校生"), "{bases:?}");
        assert!(bases.contains(&"気になる"), "{bases:?}");

        // Coloquial alargado / contraido (`すごーい`, `やべー`, `食べちゃった`, `行かなきゃ`, `知らん`)
        let w2 = d.words(&tk.tokens("すごーい！やべー、食べちゃったし行かなきゃ知らん"));
        let bases2: Vec<&str> = w2.iter().map(|x| x.base.as_str()).collect();
        assert!(bases2.contains(&"すごい"), "{bases2:?}");
        assert!(bases2.contains(&"やばい"), "{bases2:?}");
        assert!(bases2.contains(&"食べる"), "{bases2:?}");
        assert!(bases2.contains(&"行く"), "{bases2:?}");
        assert!(bases2.contains(&"知る"), "{bases2:?}");

        // JMnedict: sirve para furigana (`reading_of`) y como respaldo de `lookup` sin pisar JMdict
        assert!(d.is_known_proper_name("蒼月"));
        assert_eq!(d.reading_of("蒼月").as_deref(), Some("あおつき"));
        assert_eq!(d.lookup("蒼月", None)[0].senses[0].glosses[0], "Aotsuki");
        // Personaje detectado sin lectura manual: el diccionario de usuario lo mantiene junto y JMnedict le pone furigana
        let custom_tk = tk.with_characters(&[super::super::Character { name: "蒼月".into(), color: None, reading: None, aliases: vec![] }]);
        let mut toks = custom_tk.tokens("蒼月が来た");
        super::super::tokenize::fill_readings_from_dict(&mut toks, &d);
        assert!(toks.iter().any(|t| t.parts.iter().any(|(s, r)| s == "蒼月" && r.as_deref() == Some("あおつき"))), "{toks:?}");
    }

    #[test]
    fn gramatica_sobre_morfemas() {
        let mut d = grammar_dict();
        for (t, g) in [("〜てしまう", "acabar haciendo"), ("〜なければならない", "tener que"), ("〜ている", "estar haciendo")] {
            d.push_grammar(parse_row(&json!([t, "", "", "", 0, [g], 1, ""]), 0).unwrap());
        }
        let tk = super::super::Tokenizer::new().unwrap();
        let (_, m1) = tk.analyze("駅まで一緒に行ってくれた", &[]);
        let g1 = d.grammar_from_morphemes(&m1);
        let terms1: Vec<&str> = g1.iter().map(|g| g.term.as_str()).collect();
        assert!(terms1.contains(&"まで"), "{terms1:?}");
        assert!(terms1.contains(&"〜てくれる"), "{terms1:?}");

        let (_, m2) = tk.analyze("全部食べてしまったし、行かなきゃ", &[]);
        let g2 = d.grammar_from_morphemes(&m2);
        let terms2: Vec<&str> = g2.iter().map(|g| g.term.as_str()).collect();
        assert!(terms2.contains(&"〜てしまう"), "{terms2:?}");
        assert!(terms2.contains(&"〜なければならない"), "{terms2:?}");
    }
}
