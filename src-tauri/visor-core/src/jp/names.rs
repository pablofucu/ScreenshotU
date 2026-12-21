//! Reconocimiento del personaje que habla: patrones en la linea, filtro morfologico, hilo de nombre,
//! alias, ignorados y lista de personajes.
use super::{filters, Character, NovelPrefs, Tokenizer};
use std::time::{Duration, Instant};

const MAX_NAME_LEN: usize = 18;

/// Caracter permitido dentro de un nombre: letras/kanji/kana/cifras, `ー`, `・` (nombres extranjeros),
/// `＝`, `＆`/`&`, `/`/`／`, `＋`/`+`, numeros circulados y espacio interno (p. ej. `桜井 美雪`).
fn name_char_ok(c: char) -> bool {
    if c == ' ' || c == '\u{3000}' {
        return true;
    }
    if c.is_whitespace() {
        return false;
    }
    if matches!(c, 'ー' | '・' | '＝' | '＆' | '&' | '/' | '／' | '＋' | '+') {
        return true;
    }
    if c.is_ascii_punctuation() {
        return false;
    }
    !matches!(
        c,
        '、' | '。' | '，' | '．' | '！' | '？' | '…' | '「' | '」' | '『' | '』' | '（' | '）' | '【' | '】'
            | '［' | '］' | '〈' | '〉' | '《' | '》' | '〔' | '〕' | '＜' | '＞' | '≪' | '≫' | '：' | '；'
            | '“' | '”' | '‘' | '’' | '―' | '─' | '〜' | '～' | '＂' | '＇'
    )
}

/// Quita una acotacion corta al final del nombre (`美雪（電話）` -> `美雪`, `美雪(声)` -> `美雪`).
pub fn strip_voice_note(name: &str) -> &str {
    let t = name.trim();
    for (open, close) in [('（', '）'), ('(', ')')] {
        if let Some(rest) = t.strip_suffix(close) {
            if let Some(pos) = rest.rfind(open) {
                let base = rest[..pos].trim();
                let note = rest[pos + open.len_utf8()..].trim();
                if !base.is_empty() && !note.is_empty() && note.chars().count() <= 8 {
                    return base;
                }
            }
        }
    }
    t
}

/// Normaliza espacios internos de un nombre (colapsa espacios seguidos y recorta bordes).
fn clean_name(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_space = false;
    for c in s.trim().chars() {
        if c == ' ' || c == '\u{3000}' {
            if !prev_space {
                out.push(c);
                prev_space = true;
            }
        } else {
            out.push(c);
            prev_space = false;
        }
    }
    out
}

/// Un nombre valido: de 1 a 18 caracteres sin signos de frase (se admiten espacios internos, `・`,
/// `？？？`, y una nota corta entre parentesis como `美雪（電話）`). Un nombre de 2+ caracteres que acabe
/// en particula inequivoca (`は が を に で へ`) se rechaza: es casi seguro narracion (`彼は「…」`).
fn valid_name(n: &str) -> bool {
    let t = n.trim();
    if t.is_empty() {
        return false;
    }
    let total_len = t.chars().count();
    if total_len > MAX_NAME_LEN {
        return false;
    }
    if t.chars().all(|c| c == '？' || c == '?') {
        return true;
    }
    // Admitir nota de voz corta al final (`美雪（電話）`), validando la base y la nota por separado.
    let base = strip_voice_note(t);
    if base.len() != t.len() {
        return valid_name(base);
    }
    let chars: Vec<char> = t.chars().collect();
    // Sin mas de 2 espacios internos ni solo espacios/simbolos.
    let spaces = chars.iter().filter(|c| **c == ' ' || **c == '\u{3000}').count();
    if spaces > 2 || chars.iter().all(|c| *c == ' ' || *c == '\u{3000}' || matches!(*c, 'ー' | '・' | '＝' | '＆' | '&' | '/' | '／' | '＋' | '+')) {
        return false;
    }
    if !chars.iter().all(|c| name_char_ok(*c)) {
        return false;
    }
    if chars.len() >= 2 && matches!(chars[chars.len() - 1], 'は' | 'が' | 'を' | 'に' | 'で' | 'へ') {
        return false;
    }
    true
}

/// Indica si el usuario ha marcado `name` como ignorado (falso positivo descartado).
pub fn is_ignored(prefs: &NovelPrefs, name: &str) -> bool {
    let t = name.trim();
    let base = strip_voice_note(t);
    prefs.ignored_names.iter().any(|x| {
        let x = x.trim();
        !x.is_empty() && (x == t || x == base)
    })
}

/// Busca el personaje que coincide por nombre principal o por cualquiera de sus alias.
pub fn find_character<'a>(prefs: &'a NovelPrefs, name: &str) -> Option<&'a Character> {
    let t = name.trim();
    if t.is_empty() {
        return None;
    }
    if let Some(c) = prefs.characters.iter().find(|c| c.name == t || c.aliases.iter().any(|a| a.trim() == t)) {
        return Some(c);
    }
    let base = strip_voice_note(t);
    if base != t {
        return prefs.characters.iter().find(|c| c.name == base || c.aliases.iter().any(|a| a.trim() == base));
    }
    None
}

/// Nombre canonico de `raw`: si coincide con un alias de un personaje conocido, devuelve su nombre principal.
pub fn canonical_name<'a>(prefs: &'a NovelPrefs, raw: &'a str) -> &'a str {
    let t = raw.trim();
    if let Some(c) = prefs.characters.iter().find(|c| c.name == t || c.aliases.iter().any(|a| a.trim() == t)) {
        return c.name.as_str();
    }
    t
}

fn accept_candidate(name: &str, prefs: Option<&NovelPrefs>, tok: Option<&Tokenizer>) -> bool {
    let t = name.trim();
    if t.is_empty() {
        return false;
    }
    if let Some(p) = prefs {
        if is_ignored(p, t) {
            return false;
        }
        if find_character(p, t).is_some() {
            return true;
        }
    }
    if !valid_name(t) {
        return false;
    }
    if let Some(tk) = tok {
        let base = strip_voice_note(t);
        if !tk.name_candidate_ok(base) {
            return false;
        }
    }
    true
}

fn resolve_name(raw: &str, prefs: Option<&NovelPrefs>) -> String {
    let cleaned = clean_name(raw);
    match prefs {
        Some(p) => canonical_name(p, &cleaned).to_string(),
        None => cleaned,
    }
}

/// Comprueba que tras el cierre de comilla solo haya puntuacion expresiva o nuevos bocadillos,
/// no prosa narrativa tipo `美雪「うん」と言った`. Tambien admite citas interrumpidas sin cierre (`美雪「待っ――`).
fn dialogue_tail_ok(rest: &str, close: char) -> bool {
    if rest.chars().count() < 2 {
        return false;
    }
    let Some(last_close) = rest.rfind(close) else {
        // Linea cortada / interrumpida sin cierre (p. ej. `美雪「ちょっと待っ――`).
        return true;
    };
    let after = &rest[last_close + close.len_utf8()..];
    if after.is_empty() {
        return true;
    }
    after.chars().all(|c| {
        c.is_whitespace()
            || matches!(
                c,
                '！' | '？' | '!' | '?' | '…' | '‥' | '。' | '―' | '─' | '～' | '〜' | '♪' | '♡' | '♥' | '☆' | '★' | 'っ'
            )
    })
}

/// Intenta extraer un nombre rodeado de corchetes al principio de `t`: `【…】`, `［…］`, `[…]`, `＜…＞`, `≪…≫`, `『…』`.
fn split_bracket_prefix(t: &str, prefs: Option<&NovelPrefs>, tok: Option<&Tokenizer>) -> Option<(String, String)> {
    let mut it = t.chars();
    let first = it.next()?;
    let (close, require_quote_or_nl, ascii_bracket) = match first {
        '【' => ('】', false, false),
        '［' => ('］', false, false),
        '[' => (']', false, true),
        '＜' => ('＞', false, false),
        '≪' => ('≫', false, false),
        '『' => ('』', true, false),
        _ => return None,
    };
    let rest_after_open = &t[first.len_utf8()..];
    let end = rest_after_open.find(close)?;
    let raw_name = rest_after_open[..end].trim();
    let tail = &rest_after_open[end + close.len_utf8()..];
    let rest = tail.trim();
    if rest.is_empty() {
        return None;
    }
    if require_quote_or_nl {
        // `『名前』` solo como cabecera si sigue un bocadillo `「` o un salto de linea.
        if !tail.starts_with('\n') && !tail.starts_with("\r\n") && !rest.starts_with('「') {
            return None;
        }
    }
    if ascii_bracket {
        // Evitar etiquetas de motor tipo `[r]`, `[wait]`, `[color]` salvo que sea un personaje conocido.
        let known = prefs.and_then(|p| find_character(p, raw_name)).is_some();
        if !known && raw_name.is_ascii() && (raw_name.len() <= 2 || raw_name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')) {
            return None;
        }
    }
    if !accept_candidate(raw_name, prefs, tok) {
        return None;
    }
    Some((resolve_name(raw_name, prefs), rest.to_string()))
}

/// Intenta separar `Nombre\nDialogo` (antes de que `join_lines` borre los saltos de linea).
fn split_multiline(t: &str, prefs: Option<&NovelPrefs>, tok: Option<&Tokenizer>) -> Option<(String, String)> {
    let nl = t.find('\n')?;
    let line1 = t[..nl].trim();
    let rest = t[nl + 1..].trim();
    if line1.is_empty() || rest.is_empty() {
        return None;
    }
    // Quitar corchetes envolventes si la primera linea es solo `【美雪】` / `［美雪］` / `『美雪』`.
    let (cand, bracketed) = strip_outer_brackets(line1);
    if cand.is_empty() {
        return None;
    }
    if let Some(p) = prefs {
        if is_ignored(p, cand) {
            return None;
        }
    }
    let known = prefs.and_then(|p| find_character(p, cand)).is_some();
    let starts_quote = rest.starts_with('「') || rest.starts_with('『') || rest.starts_with('（') || rest.starts_with('(');
    if known || bracketed {
        if known || accept_candidate(cand, prefs, tok) {
            return Some((resolve_name(cand, prefs), rest.to_string()));
        }
        return None;
    }
    if starts_quote {
        if accept_candidate(cand, prefs, tok) {
            return Some((resolve_name(cand, prefs), rest.to_string()));
        }
        return None;
    }
    // Sin comillas ni corchetes: exigir nombre propio reconocido por Lindera (o `？？？`) para no partir narracion de 2 lineas.
    if valid_name(cand) && tok.is_some_and(|tk| tk.is_likely_proper_name(strip_voice_note(cand))) {
        return Some((resolve_name(cand, prefs), rest.to_string()));
    }
    None
}

fn strip_outer_brackets(s: &str) -> (&str, bool) {
    for (o, c) in [('【', '】'), ('［', '］'), ('[', ']'), ('＜', '＞'), ('≪', '≫'), ('『', '』')] {
        if let Some(inner) = s.strip_prefix(o).and_then(|x| x.strip_suffix(c)) {
            let inner = inner.trim();
            if !inner.is_empty() {
                return (inner, true);
            }
        }
    }
    (s, false)
}

/// Separa el nombre del personaje del dialogo. Patrones: `【名前】…`, `［名前］…`, `＜名前＞…`,
/// `名前\n…`, `名前「…」`, `名前『…』`, `名前（…）`, `名前：…` / `名前:…`.
/// Devuelve `(Some(nombre), dialogo)`; el dialogo conserva sus comillas.
pub fn split_name(text: &str) -> (Option<String>, String) {
    split_name_with(text, None, None)
}

/// Como `split_name`, usando las preferencias del juego (personajes conocidos, alias, ignorados) y el
/// tokenizador (para descartar falsos positivos de narracion como `思わず「…」` o `彼女の「…」`).
pub fn split_name_with(text: &str, prefs: Option<&NovelPrefs>, tok: Option<&Tokenizer>) -> (Option<String>, String) {
    let t = text.trim();
    if t.is_empty() {
        return (None, text.to_string());
    }
    // 1) Prefijos entre corchetes (`【名前】…`, `［名前］…`, `＜名前＞…`, `≪名前≫…`, `[名前]…`, `『名前』「…」`)
    if let Some((name, rest)) = split_bracket_prefix(t, prefs, tok) {
        return (Some(name), rest);
    }
    // 2) Nombre en su propia linea (`名前\n「…」` o `名前\n…`) antes de `join_lines`
    if t.contains('\n') {
        if let Some((name, rest)) = split_multiline(t, prefs, tok) {
            return (Some(name), rest);
        }
    }
    // 3) Patrones en linea: `名前「…」`, `名前『…』`, `名前（…）`, `名前：…` / `名前:…`
    let chars: Vec<char> = t.chars().collect();
    let limit = chars.len().min(MAX_NAME_LEN + 4);
    let mut in_paren = false;
    for i in 1..limit {
        let prev = chars[i - 1];
        if prev == '（' || prev == '(' {
            in_paren = true;
        } else if prev == '）' || prev == ')' {
            in_paren = false;
        }
        let c = chars[i];
        // Permitir `美雪（電話）「…」` pero tambien `美雪（心の声…）`
        let kind = match c {
            '「' if !in_paren => Some('」'),
            '『' if !in_paren => Some('』'),
            '（' if !in_paren => Some('）'),
            '：' | ':' if !in_paren => Some(' '),
            _ => None,
        };
        if let Some(close) = kind {
            let raw_name: String = chars[..i].iter().collect();
            let raw_name = raw_name.trim();
            if raw_name.is_empty() {
                break;
            }
            if close == ' ' {
                // Evitar horas (`12:30`) y esquemas (`http://...`).
                if raw_name.chars().all(|ch| ch.is_ascii_digit()) || matches!(raw_name.to_ascii_lowercase().as_str(), "http" | "https" | "ftp") {
                    break;
                }
                let rest = chars[i + 1..].iter().collect::<String>().trim().to_string();
                if rest.is_empty() || !accept_candidate(raw_name, prefs, tok) {
                    break;
                }
                return (Some(resolve_name(raw_name, prefs)), rest);
            }
            let rest: String = chars[i..].iter().collect();
            if close == '）' {
                // Pensamiento `名前（…）` vs nota de voz `名前（電話）「…」`: si sigue otra comilla tras `）`, seguir escaneando!
                if let Some(end_p) = rest.find('）') {
                    let after_p = rest[end_p + '）'.len_utf8()..].trim_start();
                    if after_p.starts_with('「') || after_p.starts_with('『') || after_p.starts_with('：') || after_p.starts_with(':') {
                        continue;
                    }
                    let inner = &rest['（'.len_utf8()..end_p];
                    if inner.chars().count() >= 3 && dialogue_tail_ok(&rest, '）') && accept_candidate(raw_name, prefs, tok) {
                        return (Some(resolve_name(raw_name, prefs)), rest);
                    }
                }
                break;
            }
            if dialogue_tail_ok(&rest, close) && accept_candidate(raw_name, prefs, tok) {
                return (Some(resolve_name(raw_name, prefs)), rest);
            }
            break;
        }
        if !in_paren && !name_char_ok(prev) && !matches!(prev, '）' | ')') && !(chars[..i].iter().all(|ch| *ch == '？' || *ch == '?')) {
            break;
        }
    }
    (None, text.to_string())
}

/// Limpia un texto procedente de un hilo de nombre: quita corchetes/comillas exteriores, deduplica
/// nombres cortos repetidos (`美雪美雪` -> `美雪`, `美美雪雪` -> `美雪`) y normaliza espacios internos.
pub fn clean_name_thread_text(text: &str) -> String {
    let mut s = clean_name(text);
    loop {
        let trimmed = s.trim();
        let next = match (trimmed.chars().next(), trimmed.chars().last()) {
            (Some('【'), Some('】'))
            | (Some('「'), Some('」'))
            | (Some('『'), Some('』'))
            | (Some('［'), Some('］'))
            | (Some('['), Some(']'))
            | (Some('＜'), Some('＞'))
            | (Some('≪'), Some('≫')) => {
                let first_len = trimmed.chars().next().unwrap().len_utf8();
                let last_len = trimmed.chars().last().unwrap().len_utf8();
                if trimmed.len() > first_len + last_len {
                    trimmed[first_len..trimmed.len() - last_len].trim().to_string()
                } else {
                    String::new()
                }
            }
            _ => break,
        };
        s = next;
    }
    if let Some(u) = filters::undouble(&s) {
        s = u;
    }
    s = filters::dedupe_name_phrase(&s);
    clean_name(&s)
}

/// Comprueba si el texto limpio de un hilo parece un nombre de personaje (corto y sin marcas de dialogo).
/// Se usa al re-enlazar un hilo de nombre guardado cuando cambia el contexto (`ctx`) entre arranques.
pub fn is_name_thread_candidate_text(text: &str) -> bool {
    let raw = text.trim();
    if raw.is_empty()
        || raw.starts_with('「')
        || raw.starts_with('『')
        || raw.chars().any(|c| matches!(c, '。' | '、' | '…' | '\n' | '\r'))
    {
        return false;
    }
    let cleaned = clean_name_thread_text(raw);
    let len = cleaned.chars().count();
    len >= 1 && len <= 24 && !cleaned.chars().any(|c| matches!(c, '「' | '」' | '『' | '』' | '。' | '、' | '…' | '\n' | '\r'))
}

/// Modo «hilo de nombre»: algunos motores sacan el nombre en otro hilo. Guarda el ultimo nombre recibido
/// de ese hilo y lo entrega (una sola vez) a la siguiente linea del hilo principal si no ha caducado.
#[derive(Debug, Clone)]
pub struct NameJoiner {
    name: Option<(String, Instant)>,
    ttl: Duration,
}

impl NameJoiner {
    /// `ttl`: segundos que dura un nombre sin usar (5-8 es razonable).
    pub fn new(ttl_secs: u64) -> Self {
        NameJoiner { name: None, ttl: Duration::from_secs(ttl_secs) }
    }

    /// Texto recibido del hilo de nombre. Un texto vacio (p. ej. el motor borra la caja de nombre al pasar
    /// a narracion) limpia el nombre pendiente; uno de mas de 24 caracteres se ignora.
    pub fn set_name(&mut self, text: &str) {
        self.set_name_at(text, Instant::now());
    }

    pub fn set_name_at(&mut self, text: &str, now: Instant) {
        let n = clean_name_thread_text(text);
        if n.is_empty() {
            self.name = None;
            return;
        }
        if n.chars().count() > 24 {
            return;
        }
        self.name = Some((n, now));
    }

    /// Nombre para la siguiente linea del hilo principal (se consume). `None` si no hay o caduco.
    pub fn take(&mut self) -> Option<String> {
        self.take_at(Instant::now())
    }

    pub fn take_at(&mut self, now: Instant) -> Option<String> {
        let (n, at) = self.name.take()?;
        if now.saturating_duration_since(at) <= self.ttl {
            Some(n)
        } else {
            None
        }
    }

    /// Olvida el nombre guardado (p. ej. al cambiar el hilo de nombre).
    pub fn clear(&mut self) {
        self.name = None;
    }
}

/// Anade el personaje con `color: None` si no existe (ni como alias ni en ignorados). Devuelve `true` si se anadio.
pub fn ensure_character(prefs: &mut NovelPrefs, name: &str) -> bool {
    let t = name.trim();
    if t.is_empty() || is_ignored(prefs, t) || find_character(prefs, t).is_some() {
        return false;
    }
    prefs.characters.push(Character { name: t.to_string(), color: None, reading: None, aliases: Vec::new() });
    true
}

/// Color `#rrggbb` del personaje (tambien resuelve alias y notas de voz `美雪（電話）`), si tiene.
pub fn color_of(prefs: &NovelPrefs, name: &str) -> Option<String> {
    find_character(prefs, name).and_then(|c| c.color.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::OnceLock;

    fn tk() -> &'static Tokenizer {
        static T: OnceLock<Tokenizer> = OnceLock::new();
        T.get_or_init(|| Tokenizer::new().unwrap())
    }

    fn s(n: Option<&str>, d: &str) -> (Option<String>, String) {
        (n.map(|x| x.to_string()), d.to_string())
    }

    #[test]
    fn patrones() {
        assert_eq!(split_name("美雪「明日、駅まで一緒に行ってくれないかな」"), s(Some("美雪"), "「明日、駅まで一緒に行ってくれないかな」"));
        assert_eq!(split_name("美雪『ふふ』"), s(Some("美雪"), "『ふふ』"));
        assert_eq!(split_name("【美雪】明日、駅まで"), s(Some("美雪"), "明日、駅まで"));
        assert_eq!(split_name("［美雪］明日、駅まで"), s(Some("美雪"), "明日、駅まで"));
        assert_eq!(split_name("＜美雪＞明日、駅まで"), s(Some("美雪"), "明日、駅まで"));
        assert_eq!(split_name("≪美雪≫明日、駅まで"), s(Some("美雪"), "明日、駅まで"));
        assert_eq!(split_name("『美雪』「明日、駅まで」"), s(Some("美雪"), "「明日、駅まで」"));
        assert_eq!(split_name("美雪：明日、駅まで"), s(Some("美雪"), "明日、駅まで"));
        assert_eq!(split_name("Miyuki: hola"), s(Some("Miyuki"), "hola"));
        assert_eq!(split_name("ルーシー「うん」"), s(Some("ルーシー"), "「うん」"));
        assert_eq!(split_name("？？？「誰？」"), s(Some("？？？"), "「誰？」"));
        // Nombres con espacio, nakaguro, nota de voz, pensamientos, puntuacion final y lineas cortadas
        assert_eq!(split_name("桜井 美雪「おはよう」"), s(Some("桜井 美雪"), "「おはよう」"));
        assert_eq!(split_name("アリス・マーガトロイド「ふふ」"), s(Some("アリス・マーガトロイド"), "「ふふ」"));
        assert_eq!(split_name("美雪（電話）「もしもし？」"), s(Some("美雪（電話）"), "「もしもし？」"));
        assert_eq!(split_name("美雪（どうしよう…）"), s(Some("美雪"), "（どうしよう…）"));
        assert_eq!(split_name("美雪「えっ……」！"), s(Some("美雪"), "「えっ……」！"));
        assert_eq!(split_name("美雪「ちょっと待っ――"), s(Some("美雪"), "「ちょっと待っ――"));
        assert_eq!(split_name("美雪　「おはよう」"), s(Some("美雪"), "「おはよう」"));
    }

    #[test]
    fn multilinea_antes_de_join() {
        assert_eq!(split_name_with("美雪\n「おはよう」", None, Some(tk())), s(Some("美雪"), "「おはよう」"));
        assert_eq!(split_name_with("【美雪】\nおはよう", None, Some(tk())), s(Some("美雪"), "おはよう"));
        assert_eq!(split_name_with("美雪\nおはよう", None, Some(tk())), s(Some("美雪"), "おはよう"));
        // Dos lineas de narracion no deben partirse
        let nar = "次の日\n窓の外では雪が降っていた。";
        assert_eq!(split_name_with(nar, None, Some(tk())), s(None, nar));
    }

    #[test]
    fn filtro_morfologico_con_lindera() {
        let t = tk();
        // Falsos positivos tipicos de narracion
        for line in ["思わず「あっ」", "まるで「夢のようだ」", "そして「行くぞ」", "彼女の「好き」", "言って「ごめん」", "いわゆる「天才」"] {
            assert_eq!(split_name_with(line, None, Some(t)), s(None, line), "no debia detectar nombre en {line}");
        }
        // Nombres reales en hiragana que acaban en の/か/ね/な y roles con の en medio si pasan
        for (line, expected) in [
            ("あかね「おはよう」", "あかね"),
            ("はるか「待って」", "はるか"),
            ("ゆきの「寒いね」", "ゆきの"),
            ("謎の少女「誰？」", "謎の少女"),
            ("女子生徒A「きゃっ」", "女子生徒A"),
        ] {
            let (who, _) = split_name_with(line, None, Some(t));
            assert_eq!(who.as_deref(), Some(expected), "debia detectar {expected} en {line}");
        }
    }

    #[test]
    fn narracion_no_se_toca() {
        let n = "窓の外では、雪が音もなく降り続いていた。";
        assert_eq!(split_name(n), s(None, n));
        assert_eq!(split_name("「こんにちは」"), s(None, "「こんにちは」"));
        // nombre demasiado largo
        let l = "とてもとてもとても長い名前すぎるひとの「うん」";
        assert_eq!(split_name(l), s(None, l));
        // partícula: narracion
        assert_eq!(split_name("彼は「うん」"), s(None, "彼は「うん」"));
        // texto narrativo tras cierre
        assert_eq!(split_name("美雪「うん」と言った"), s(None, "美雪「うん」と言った"));
        // horas y etiquetas ascii
        assert_eq!(split_name("12:30になった"), s(None, "12:30になった"));
        assert_eq!(split_name("[r]こんにちは"), s(None, "[r]こんにちは"));
        assert_eq!(split_name(""), s(None, ""));
    }

    #[test]
    fn joiner_caduca_limpia_y_se_consume() {
        let mut j = NameJoiner::new(3);
        let t0 = Instant::now();
        j.set_name_at(" 【美雪】 ", t0);
        assert_eq!(j.take_at(t0 + Duration::from_secs(1)), Some("美雪".into()));
        assert_eq!(j.take_at(t0 + Duration::from_secs(1)), None);
        // Nombre duplicado corto (`美雪美雪` -> `美雪`), pero `ナナ` se conserva
        j.set_name_at("「美雪美雪」", t0);
        assert_eq!(j.take_at(t0), Some("美雪".into()));
        j.set_name_at("ナナ", t0);
        assert_eq!(j.take_at(t0), Some("ナナ".into()));
        // Vacio limpia el nombre pendiente (cambio a narracion)
        j.set_name_at("健", t0);
        j.set_name_at("　", t0);
        assert_eq!(j.take_at(t0), None);
        // Caducado
        j.set_name_at("健", t0);
        assert_eq!(j.take_at(t0 + Duration::from_secs(10)), None);
    }

    #[test]
    fn personajes_alias_e_ignorados() {
        let mut p = NovelPrefs::default();
        assert!(ensure_character(&mut p, "美雪"));
        assert!(!ensure_character(&mut p, "美雪"));
        p.characters[0].color = Some("#ff8800".into());
        p.characters[0].aliases = vec!["？？？".into(), "桜井 美雪".into()];
        p.ignored_names = vec!["ナレーション".into()];

        // Alias no duplica personaje y hereda color y nombre canonico
        assert!(!ensure_character(&mut p, "桜井 美雪"));
        assert_eq!(color_of(&p, "桜井 美雪"), Some("#ff8800".into()));
        assert_eq!(color_of(&p, "美雪（電話）"), Some("#ff8800".into()));
        assert_eq!(split_name_with("？？？「誰？」", Some(&p), None), s(Some("美雪"), "「誰？」"));
        // Ignorado no se detecta ni se añade
        assert!(!ensure_character(&mut p, "ナレーション"));
        assert_eq!(split_name_with("ナレーション：夜が明けた", Some(&p), None), s(None, "ナレーション：夜が明けた"));
        assert_eq!(color_of(&p, "健"), None);
    }

    #[test]
    fn detecta_candidatos_de_hilo_de_nombre() {
        assert!(is_name_thread_candidate_text("しろは"));
        assert!(is_name_thread_candidate_text("良一"));
        assert!(is_name_thread_candidate_text("？？？"));
        assert!(is_name_thread_candidate_text("【しろは】"));
        assert!(!is_name_thread_candidate_text(""));
        assert!(!is_name_thread_candidate_text("   "));
        assert!(!is_name_thread_candidate_text("「え、なんで」"));
        assert!(!is_name_thread_candidate_text("思わぬ名前が出てきた。"));
        assert!(!is_name_thread_candidate_text("あいうえおかきくけこさしすせそたちつてとなにぬねのは"));
    }
}
