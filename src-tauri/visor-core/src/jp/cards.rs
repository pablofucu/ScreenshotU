//! Cola local y modelo de tarjetas para Anki (`anki_cards` en `visor.db`, migración #31).
//!
//! Separa las tarjetas (de palabra o de frase) del glosario bruto `phrases`:
//! - Permite sacar varias tarjetas de palabra + una de frase de la misma línea sin pisarse.
//! - Guarda la tarjeta al instante en local sin depender de tener Anki abierto.
//! - Conserva captura, audio MP3/WAV y el `TranslationGraph` v2 estructurado.
//! - Controla el ciclo de sincronización (`pending` -> `synced` | `error`) hacia AnkiConnect / AnkiWeb.
use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::jp::phrases::{Explanation, TranslationGraph};
use crate::jp::{GrammarHit, ReaderLine, Tok, WordInfo};

/// Migración #31: tabla `anki_cards` para la cola local y el historial de tarjetas sincronizadas con Anki.
pub const SCHEMA: &str = r#"
CREATE TABLE anki_cards (
    id               TEXT PRIMARY KEY,
    game_id          TEXT NOT NULL,
    game_name        TEXT NOT NULL,
    phrase_id        TEXT NOT NULL,
    kind             TEXT NOT NULL,
    deck             TEXT NOT NULL,
    model            TEXT NOT NULL DEFAULT '',
    word_base        TEXT,
    word_tok         INTEGER,
    word_json        TEXT,
    who              TEXT,
    text             TEXT NOT NULL,
    toks_json        TEXT NOT NULL DEFAULT '[]',
    words_json       TEXT NOT NULL DEFAULT '[]',
    grammar_json     TEXT NOT NULL DEFAULT '[]',
    translation      TEXT,
    explanation_json TEXT,
    graph_json       TEXT,
    shot             TEXT,
    audio            TEXT,
    audio_kind       TEXT NOT NULL DEFAULT 'none',
    word_hint        INTEGER NOT NULL DEFAULT 1,
    note             TEXT NOT NULL DEFAULT '',
    tags_json        TEXT NOT NULL DEFAULT '[]',
    status           TEXT NOT NULL DEFAULT 'pending',
    anki_note_id     INTEGER,
    last_error       TEXT,
    created_at       INTEGER NOT NULL,
    updated_at       INTEGER NOT NULL,
    synced_at        INTEGER
);
CREATE INDEX anki_cards_status ON anki_cards(status, created_at);
CREATE INDEX anki_cards_game   ON anki_cards(game_id, created_at);
CREATE INDEX anki_cards_phrase ON anki_cards(phrase_id);
"#;

/// Migración #32: sincronización multi-PC de `anki_cards` desde clientes hacia el PC principal.
pub const SYNC_SCHEMA: &str = r#"
ALTER TABLE anki_cards ADD COLUMN host_synced_ms INTEGER;
ALTER TABLE anki_cards ADD COLUMN source_device TEXT NOT NULL DEFAULT '';
CREATE INDEX anki_cards_host_sync ON anki_cards(host_synced_ms);
"#;

/// Migración #33: audio propio de pronunciación de la palabra (`word_audio` + origen `jpod101`/`tts`/`synth`).
pub const WORD_AUDIO_SCHEMA: &str = r#"
ALTER TABLE anki_cards ADD COLUMN word_audio TEXT;
ALTER TABLE anki_cards ADD COLUMN word_audio_source TEXT NOT NULL DEFAULT '';
"#;

pub const DEFAULT_DECK_WORDS: &str = "Japonés::Vocabulario";
pub const DEFAULT_DECK_SENTENCES: &str = "Japonés::Frases";

/// Tipo de tarjeta: de palabra en contexto o de frase completa.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum CardKind {
    Word,
    Sentence,
}

impl CardKind {
    pub fn as_str(self) -> &'static str {
        match self {
            CardKind::Word => "word",
            CardKind::Sentence => "sentence",
        }
    }

    pub fn from_str(s: &str) -> Self {
        if s.eq_ignore_ascii_case("word") {
            CardKind::Word
        } else {
            CardKind::Sentence
        }
    }
}

/// Estado de sincronización con Anki.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum CardStatus {
    Pending,
    Synced,
    Error,
}

impl CardStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            CardStatus::Pending => "pending",
            CardStatus::Synced => "synced",
            CardStatus::Error => "error",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "synced" => CardStatus::Synced,
            "error" => CardStatus::Error,
            _ => CardStatus::Pending,
        }
    }
}

/// Una tarjeta guardada en la cola/historial local de Visor.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct QueuedCard {
    pub id: String,
    pub game_id: String,
    pub game_name: String,
    pub phrase_id: String,
    pub kind: CardKind,
    pub deck: String,
    pub model: String,
    pub word_base: Option<String>,
    pub word_tok: Option<u32>,
    pub word: Option<WordInfo>,
    pub who: Option<String>,
    pub text: String,
    pub toks: Vec<Tok>,
    pub words: Vec<WordInfo>,
    pub grammar: Vec<GrammarHit>,
    pub translation: Option<String>,
    pub explanation: Option<Explanation>,
    pub graph: Option<TranslationGraph>,
    pub shot: Option<String>,
    pub audio: Option<String>,
    /// `"clip"` | `"synth"` | `"none"`
    pub audio_kind: String,
    /// Audio MP3 de pronunciación propia de la palabra (en `glossary/media/`, solo tarjetas de palabra).
    pub word_audio: Option<String>,
    /// Origen de `word_audio`: `"jpod101"` | `"tts"` | `"synth"` | `""`.
    pub word_audio_source: String,
    /// `true` = estilo *Click Card* (en tarjetas de palabra, muestra la frase al tocar pista).
    pub word_hint: bool,
    pub note: String,
    pub tags: Vec<String>,
    pub status: CardStatus,
    pub anki_note_id: Option<i64>,
    pub last_error: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub synced_at: Option<i64>,
    /// Marca de subida al PC principal (en modo cliente: `None` = falta subir al host).
    pub host_synced_ms: Option<i64>,
    /// Dispositivo cliente de origen (`""` si se creó en este equipo).
    pub source_device: String,
}

impl Default for QueuedCard {
    fn default() -> Self {
        Self {
            id: String::new(),
            game_id: String::new(),
            game_name: String::new(),
            phrase_id: String::new(),
            kind: CardKind::Sentence,
            deck: DEFAULT_DECK_SENTENCES.into(),
            model: String::new(),
            word_base: None,
            word_tok: None,
            word: None,
            who: None,
            text: String::new(),
            toks: Vec::new(),
            words: Vec::new(),
            grammar: Vec::new(),
            translation: None,
            explanation: None,
            graph: None,
            shot: None,
            audio: None,
            audio_kind: "none".into(),
            word_audio: None,
            word_audio_source: String::new(),
            word_hint: true,
            note: String::new(),
            tags: Vec::new(),
            status: CardStatus::Pending,
            anki_note_id: None,
            last_error: None,
            created_at: 0,
            updated_at: 0,
            synced_at: None,
            host_synced_ms: None,
            source_device: String::new(),
        }
    }
}

impl QueuedCard {
    /// Reconstruye una `ReaderLine` sintética para alimentar `NoteInput` al enviar a Anki.
    pub fn to_reader_line(&self) -> ReaderLine {
        ReaderLine {
            id: 0,
            at: self.created_at,
            who: self.who.clone(),
            color: None,
            text: self.text.clone(),
            toks: self.toks.clone(),
            words: self.words.clone(),
            grammar: self.grammar.clone(),
        }
    }
}

/// Resumen rápido de la cola para cabeceras y badges de la interfaz.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct QueueSummary {
    pub pending: usize,
    pub synced: usize,
    pub error: usize,
    pub total: usize,
    pub words: usize,
    pub sentences: usize,
}

/// ID determinista de una tarjeta: hash FNV-1a 64 bits de `game_id\0phrase_id\0kind\0word_base`.
/// Así una misma frase puede tener 1 tarjeta de frase y N tarjetas de palabras distintas sin colisionar.
pub fn card_id(game_id: &str, phrase_id: &str, kind: CardKind, word_base: Option<&str>) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut feed = |s: &str| {
        for b in s.bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h ^= 0;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    };
    feed(game_id);
    feed(phrase_id);
    feed(kind.as_str());
    feed(word_base.unwrap_or("").trim());
    format!("{h:016x}")
}

/// Mazo por defecto según el tipo de tarjeta (respeta un override manual si se indicó).
pub fn deck_for_kind(cfg: &Config, kind: CardKind, override_deck: Option<&str>) -> String {
    if let Some(d) = override_deck.map(str::trim).filter(|d| !d.is_empty()) {
        return d.to_string();
    }
    match kind {
        CardKind::Word => {
            let d = cfg.anki_deck_words.trim();
            if !d.is_empty() {
                d.to_string()
            } else {
                DEFAULT_DECK_WORDS.to_string()
            }
        }
        CardKind::Sentence => {
            let d = cfg.anki_deck_sentences.trim();
            if !d.is_empty() {
                d.to_string()
            } else {
                DEFAULT_DECK_SENTENCES.to_string()
            }
        }
    }
}

/// Limpia un nombre de novela para usarlo como etiqueta de Anki (sin espacios ni `::` rotos).
pub fn sanitize_tag(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_us = false;
    for ch in raw.trim().chars() {
        if ch.is_whitespace() || ch == '"' || ch == '\'' || ch == ':' {
            if !prev_us && !out.is_empty() {
                out.push('_');
                prev_us = true;
            }
        } else {
            out.push(ch);
            prev_us = false;
        }
    }
    out.trim_matches('_').to_string()
}

/// Etiquetas estándar de Anki para una tarjeta: `visor-lectura`, `tipo::...`, `novela::...` y extras sin duplicar.
pub fn card_tags(game_name: &str, kind: CardKind, extra: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(4 + extra.len());
    let mut push = |t: String| {
        if !t.is_empty() && !out.iter().any(|x| x == &t) {
            out.push(t);
        }
    };
    push("visor-lectura".into());
    push(match kind {
        CardKind::Word => "tipo::vocabulario".into(),
        CardKind::Sentence => "tipo::frase".into(),
    });
    let game_tag = sanitize_tag(game_name);
    if !game_tag.is_empty() {
        push(format!("novela::{game_tag}"));
    }
    for e in extra {
        let clean = e.trim().split_whitespace().collect::<Vec<_>>().join("_");
        push(clean);
    }
    out
}

/* ------------------------------------------------------------------ */
/* Consultas SQLite                                                   */
/* ------------------------------------------------------------------ */

const COLS: &str = "id, game_id, game_name, phrase_id, kind, deck, model, word_base, word_tok, word_json,
    who, text, toks_json, words_json, grammar_json, translation, explanation_json, graph_json,
    shot, audio, audio_kind, word_hint, note, tags_json, status, anki_note_id, last_error,
    created_at, updated_at, synced_at, host_synced_ms, source_device, word_audio, word_audio_source";

fn from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<QueuedCard> {
    let kind_s: String = r.get(4)?;
    let word_tok: Option<i64> = r.get(8)?;
    let word_json: Option<String> = r.get(9)?;
    let toks_json: String = r.get(12)?;
    let words_json: String = r.get(13)?;
    let grammar_json: String = r.get(14)?;
    let explanation_json: Option<String> = r.get(16)?;
    let graph_json: Option<String> = r.get(17)?;
    let word_hint: i64 = r.get(21)?;
    let tags_json: String = r.get(23)?;
    let status_s: String = r.get(24)?;
    Ok(QueuedCard {
        id: r.get(0)?,
        game_id: r.get(1)?,
        game_name: r.get(2)?,
        phrase_id: r.get(3)?,
        kind: CardKind::from_str(&kind_s),
        deck: r.get(5)?,
        model: r.get(6)?,
        word_base: r.get(7)?,
        word_tok: word_tok.map(|v| v as u32),
        word: word_json.as_deref().and_then(|s| serde_json::from_str(s).ok()),
        who: r.get(10)?,
        text: r.get(11)?,
        toks: serde_json::from_str(&toks_json).unwrap_or_default(),
        words: serde_json::from_str(&words_json).unwrap_or_default(),
        grammar: serde_json::from_str(&grammar_json).unwrap_or_default(),
        translation: r.get(15)?,
        explanation: explanation_json.as_deref().and_then(|s| serde_json::from_str(s).ok()),
        graph: graph_json.as_deref().and_then(|s| serde_json::from_str(s).ok()),
        shot: r.get(18)?,
        audio: r.get(19)?,
        audio_kind: r.get(20)?,
        word_audio: r.get(32)?,
        word_audio_source: r.get::<_, String>(33).unwrap_or_default(),
        word_hint: word_hint != 0,
        note: r.get(22)?,
        tags: serde_json::from_str(&tags_json).unwrap_or_default(),
        status: CardStatus::from_str(&status_s),
        anki_note_id: r.get(25)?,
        last_error: r.get(26)?,
        created_at: r.get(27)?,
        updated_at: r.get(28)?,
        synced_at: r.get(29)?,
        host_synced_ms: r.get(30)?,
        source_device: r.get::<_, String>(31).unwrap_or_default(),
    })
}

/// Inserta o actualiza una tarjeta en la cola. Si `id` viene vacío, se calcula determinísticamente.
pub fn card_upsert(c: &Connection, card: &QueuedCard) -> Result<String> {
    let id = if card.id.is_empty() {
        card_id(&card.game_id, &card.phrase_id, card.kind, card.word_base.as_deref())
    } else {
        card.id.clone()
    };
    let word_json = card.word.as_ref().map(serde_json::to_string).transpose()?;
    let toks_json = serde_json::to_string(&card.toks)?;
    let words_json = serde_json::to_string(&card.words)?;
    let grammar_json = serde_json::to_string(&card.grammar)?;
    let explanation_json = card.explanation.as_ref().map(serde_json::to_string).transpose()?;
    let graph_json = card.graph.as_ref().map(serde_json::to_string).transpose()?;
    let tags_json = serde_json::to_string(&card.tags)?;
    c.execute(
        &format!(
            "INSERT INTO anki_cards({COLS}) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10,
                ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20,
                ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30, ?31, ?32, ?33, ?34
            )
            ON CONFLICT(id) DO UPDATE SET
                game_name = excluded.game_name,
                deck = excluded.deck,
                model = excluded.model,
                word_base = excluded.word_base,
                word_tok = excluded.word_tok,
                word_json = excluded.word_json,
                who = excluded.who,
                text = excluded.text,
                toks_json = excluded.toks_json,
                words_json = excluded.words_json,
                grammar_json = excluded.grammar_json,
                translation = COALESCE(excluded.translation, anki_cards.translation),
                explanation_json = COALESCE(excluded.explanation_json, anki_cards.explanation_json),
                graph_json = COALESCE(excluded.graph_json, anki_cards.graph_json),
                shot = COALESCE(excluded.shot, anki_cards.shot),
                audio = COALESCE(excluded.audio, anki_cards.audio),
                audio_kind = CASE WHEN excluded.audio IS NOT NULL THEN excluded.audio_kind ELSE anki_cards.audio_kind END,
                word_audio = COALESCE(excluded.word_audio, anki_cards.word_audio),
                word_audio_source = CASE WHEN excluded.word_audio IS NOT NULL THEN excluded.word_audio_source ELSE anki_cards.word_audio_source END,
                word_hint = excluded.word_hint,
                note = excluded.note,
                tags_json = excluded.tags_json,
                status = excluded.status,
                anki_note_id = COALESCE(excluded.anki_note_id, anki_cards.anki_note_id),
                last_error = excluded.last_error,
                updated_at = excluded.updated_at,
                synced_at = COALESCE(excluded.synced_at, anki_cards.synced_at),
                host_synced_ms = excluded.host_synced_ms,
                source_device = CASE WHEN excluded.source_device != '' THEN excluded.source_device ELSE anki_cards.source_device END"
        ),
        params![
            id,
            card.game_id,
            card.game_name,
            card.phrase_id,
            card.kind.as_str(),
            card.deck,
            card.model,
            card.word_base,
            card.word_tok.map(|v| v as i64),
            word_json,
            card.who,
            card.text,
            toks_json,
            words_json,
            grammar_json,
            card.translation,
            explanation_json,
            graph_json,
            card.shot,
            card.audio,
            card.audio_kind,
            if card.word_hint { 1i64 } else { 0i64 },
            card.note,
            tags_json,
            card.status.as_str(),
            card.anki_note_id,
            card.last_error,
            card.created_at,
            card.updated_at,
            card.synced_at,
            card.host_synced_ms,
            card.source_device,
            card.word_audio,
            card.word_audio_source,
        ],
    )?;
    Ok(id)
}

pub fn card_get(c: &Connection, id: &str) -> Result<Option<QueuedCard>> {
    let mut st = c.prepare(&format!("SELECT {COLS} FROM anki_cards WHERE id = ?1"))?;
    Ok(st.query_row([id], from_row).optional()?)
}

/// Lista tarjetas ordenadas de más reciente a más antigua, filtrables por juego, estado y tipo.
pub fn cards_list(
    c: &Connection,
    game_id: Option<&str>,
    status: Option<CardStatus>,
    kind: Option<CardKind>,
) -> Result<Vec<QueuedCard>> {
    let mut sql = format!("SELECT {COLS} FROM anki_cards WHERE 1=1");
    let mut args: Vec<String> = Vec::new();
    if let Some(g) = game_id.filter(|s| !s.is_empty()) {
        args.push(g.to_string());
        sql.push_str(&format!(" AND game_id = ?{}", args.len()));
    }
    if let Some(st) = status {
        args.push(st.as_str().to_string());
        sql.push_str(&format!(" AND status = ?{}", args.len()));
    }
    if let Some(k) = kind {
        args.push(k.as_str().to_string());
        sql.push_str(&format!(" AND kind = ?{}", args.len()));
    }
    sql.push_str(" ORDER BY updated_at DESC, created_at DESC");
    let mut st = c.prepare(&sql)?;
    let rows = st.query_map(rusqlite::params_from_iter(args.iter()), from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Tarjetas pendientes de subir a Anki (`pending` o `error`), de la más antigua a la más nueva.
pub fn cards_pending(c: &Connection) -> Result<Vec<QueuedCard>> {
    let mut st = c.prepare(&format!(
        "SELECT {COLS} FROM anki_cards WHERE status IN ('pending', 'error') ORDER BY created_at ASC"
    ))?;
    let rows = st.query_map([], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Marca una tarjeta como sincronizada con su `anki_note_id`.
pub fn card_mark_synced(c: &Connection, id: &str, note_id: i64, now_ms: i64) -> Result<bool> {
    let n = c.execute(
        "UPDATE anki_cards SET status = 'synced', anki_note_id = ?1, last_error = NULL, updated_at = ?2, synced_at = ?2 WHERE id = ?3",
        params![note_id, now_ms, id],
    )?;
    Ok(n > 0)
}

/// Registra un error de sincronización para reintentar más adelante.
pub fn card_mark_error(c: &Connection, id: &str, err: &str, now_ms: i64) -> Result<bool> {
    let n = c.execute(
        "UPDATE anki_cards SET status = 'error', last_error = ?1, updated_at = ?2 WHERE id = ?3",
        params![err, now_ms, id],
    )?;
    Ok(n > 0)
}

/// Enriquecimiento en segundo plano: actualiza traducción/gráfico v2 en todas las tarjetas de una frase.
pub fn cards_update_graph_for_phrase(
    c: &Connection,
    phrase_id: &str,
    translation: Option<&str>,
    explanation: Option<&Explanation>,
    graph: Option<&TranslationGraph>,
    now_ms: i64,
) -> Result<usize> {
    let ex_json = explanation.map(serde_json::to_string).transpose()?;
    let gr_json = graph.map(serde_json::to_string).transpose()?;
    let n = c.execute(
        "UPDATE anki_cards
         SET translation = COALESCE(?1, translation),
             explanation_json = COALESCE(?2, explanation_json),
             graph_json = COALESCE(?3, graph_json),
             updated_at = ?4,
             host_synced_ms = NULL
         WHERE phrase_id = ?5",
        params![translation, ex_json, gr_json, now_ms, phrase_id],
    )?;
    Ok(n)
}

/// Actualiza el audio congelado de una tarjeta (p. ej. tras completar la extracción asíncrona o recortar la onda).
pub fn card_update_audio(
    c: &Connection,
    id: &str,
    audio: Option<&str>,
    audio_kind: &str,
    now_ms: i64,
) -> Result<bool> {
    let n = c.execute(
        "UPDATE anki_cards SET audio = ?1, audio_kind = ?2, updated_at = ?3, host_synced_ms = NULL WHERE id = ?4",
        params![audio, audio_kind, now_ms, id],
    )?;
    Ok(n > 0)
}

/// Actualiza el audio de pronunciación propia de una tarjeta de palabra.
pub fn card_update_word_audio(
    c: &Connection,
    id: &str,
    word_audio: Option<&str>,
    word_audio_source: &str,
    now_ms: i64,
) -> Result<bool> {
    let n = c.execute(
        "UPDATE anki_cards SET word_audio = ?1, word_audio_source = ?2, updated_at = ?3, host_synced_ms = NULL WHERE id = ?4",
        params![word_audio, word_audio_source, now_ms, id],
    )?;
    Ok(n > 0)
}

/// Actualiza `word_audio` en las tarjetas locales ya sincronizadas con un `anki_note_id` concreto.
pub fn card_update_word_audio_by_note_id(
    c: &Connection,
    anki_note_id: i64,
    word_audio: &str,
    word_audio_source: &str,
    now_ms: i64,
) -> Result<usize> {
    let n = c.execute(
        "UPDATE anki_cards SET word_audio = ?1, word_audio_source = ?2, updated_at = ?3 WHERE anki_note_id = ?4",
        params![word_audio, word_audio_source, now_ms, anki_note_id],
    )?;
    Ok(n)
}

/// Re-encola una tarjeta sincronizada o con error para volver a subir/actualizar en Anki.
pub fn card_requeue(c: &Connection, id: &str, now_ms: i64) -> Result<bool> {
    let n = c.execute(
        "UPDATE anki_cards SET status = 'pending', last_error = NULL, updated_at = ?1, host_synced_ms = NULL WHERE id = ?2",
        params![now_ms, id],
    )?;
    Ok(n > 0)
}

/* ------------------------------------------------------------------ */
/* Sincronización Multi-PC (cliente → PC principal)                   */
/* ------------------------------------------------------------------ */

/// Nombres de archivo de media (`shot`, `audio`, `word_audio`) que acompañan a una tarjeta.
pub fn card_media_of(card: &QueuedCard) -> Vec<String> {
    let mut out = Vec::new();
    for m in [&card.shot, &card.audio, &card.word_audio].into_iter().flatten() {
        if !m.is_empty() && !out.contains(m) {
            out.push(m.clone());
        }
    }
    out
}

/// Tarjetas creadas en este PC cliente que aún no se han subido al PC principal.
pub fn cards_unsynced_to_host(c: &Connection, limit: usize) -> Result<Vec<QueuedCard>> {
    let mut st = c.prepare(&format!(
        "SELECT {COLS} FROM anki_cards WHERE source_device = '' AND host_synced_ms IS NULL ORDER BY created_at ASC LIMIT ?1"
    ))?;
    let rows = st.query_map([limit as i64], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Marca como subidas al PC principal las tarjetas con esos `id`.
pub fn cards_mark_host_synced(c: &Connection, ids: &[String], now_ms: i64) -> Result<()> {
    let tx = c.unchecked_transaction()?;
    {
        let mut st = tx.prepare("UPDATE anki_cards SET host_synced_ms = ?1 WHERE id = ?2")?;
        for id in ids {
            st.execute(params![now_ms, id])?;
        }
    }
    tx.commit()?;
    Ok(())
}

/// Guarda en el PC principal una tarjeta recibida desde un PC cliente (`device_id`).
/// Si el host ya la tenía sincronizada con Anki, conserva su estado `synced` y su `anki_note_id`
/// mientras enriquece captura/audio/gráfico que faltasen. Si era nueva o seguía pendiente, queda lista
/// en `pending` para volcarla a AnkiConnect + AnkiWeb desde el host.
pub fn card_put_from_client(c: &Connection, device_id: &str, card: &QueuedCard, now_ms: i64) -> Result<Option<String>> {
    if device_id.trim().is_empty() || card.game_id.trim().is_empty() || card.text.trim().is_empty() {
        return Ok(None);
    }
    let id = if card.id.is_empty() {
        card_id(&card.game_id, &card.phrase_id, card.kind, card.word_base.as_deref())
    } else {
        card.id.clone()
    };
    let mut merged = card.clone();
    merged.id = id.clone();
    merged.source_device = device_id.to_string();
    merged.host_synced_ms = Some(now_ms);
    if let Some(existing) = card_get(c, &id)? {
        if existing.status == CardStatus::Synced {
            merged.status = CardStatus::Synced;
            merged.anki_note_id = existing.anki_note_id;
            merged.synced_at = existing.synced_at;
            merged.last_error = None;
        } else {
            merged.status = CardStatus::Pending;
            merged.last_error = None;
        }
        if merged.translation.is_none() {
            merged.translation = existing.translation;
        }
        if merged.explanation.is_none() {
            merged.explanation = existing.explanation;
        }
        if merged.graph.is_none() {
            merged.graph = existing.graph;
        }
        if merged.shot.is_none() {
            merged.shot = existing.shot;
        }
        if merged.audio.is_none() {
            merged.audio = existing.audio;
            merged.audio_kind = existing.audio_kind;
        }
        if merged.word_audio.is_none() {
            merged.word_audio = existing.word_audio;
            merged.word_audio_source = existing.word_audio_source;
        }
        if merged.note.trim().is_empty() {
            merged.note = existing.note;
        }
    } else {
        merged.status = CardStatus::Pending;
        merged.anki_note_id = None;
        merged.synced_at = None;
        merged.last_error = None;
    }
    card_upsert(c, &merged)?;
    Ok(Some(id))
}

pub fn card_delete(c: &Connection, id: &str) -> Result<bool> {
    Ok(c.execute("DELETE FROM anki_cards WHERE id = ?1", [id])? > 0)
}

/// Contadores rápidos de la cola (globales o de un juego).
pub fn cards_summary(c: &Connection, game_id: Option<&str>) -> Result<QueueSummary> {
    let mut out = QueueSummary::default();
    let sql = if game_id.is_some() {
        "SELECT status, kind, COUNT(*) FROM anki_cards WHERE game_id = ?1 GROUP BY status, kind"
    } else {
        "SELECT status, kind, COUNT(*) FROM anki_cards GROUP BY status, kind"
    };
    let mut st = c.prepare(sql)?;
    let mut acc = |status: String, kind: String, count: i64| {
        let n = count.max(0) as usize;
        out.total += n;
        match status.as_str() {
            "synced" => out.synced += n,
            "error" => out.error += n,
            _ => out.pending += n,
        }
        if kind == "word" {
            out.words += n;
        } else {
            out.sentences += n;
        }
    };
    if let Some(g) = game_id {
        let rows = st.query_map([g], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))?;
        for row in rows {
            let (s, k, n) = row?;
            acc(s, k, n);
        }
    } else {
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))?;
        for row in rows {
            let (s, k, n) = row?;
            acc(s, k, n);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use crate::jp::phrases::{GraphBand, TranslationGraph, GRAPH_REV};
    use crate::jp::{Sense, Tok, WordDef};

    fn sample_word() -> WordInfo {
        WordInfo {
            tok: 2,
            surface: "言えなかった".into(),
            base: "言う".into(),
            pos: "v".into(),
            defs: vec![WordDef {
                term: "言う".into(),
                reading: "いう".into(),
                dict: "JMdict".into(),
                senses: vec![Sense { tags: vec!["v5u".into()], glosses: vec!["decir".into()] }],
            }],
            freq: Some(120),
            kanji: vec![],
        }
    }

    #[test]
    fn ids_separan_frase_y_varias_palabras_de_la_misma_linea() {
        let s_id = card_id("jvn:1", "p1", CardKind::Sentence, None);
        let w1_id = card_id("jvn:1", "p1", CardKind::Word, Some("言う"));
        let w2_id = card_id("jvn:1", "p1", CardKind::Word, Some("先輩"));
        assert_ne!(s_id, w1_id);
        assert_ne!(w1_id, w2_id);
        assert_eq!(w1_id, card_id("jvn:1", "p1", CardKind::Word, Some(" 言う ")));
    }

    #[test]
    fn mazos_y_etiquetas_estandar() {
        let cfg = Config::default();
        assert_eq!(deck_for_kind(&cfg, CardKind::Word, None), DEFAULT_DECK_WORDS);
        assert_eq!(deck_for_kind(&cfg, CardKind::Sentence, None), DEFAULT_DECK_SENTENCES);
        assert_eq!(deck_for_kind(&cfg, CardKind::Word, Some("Custom::Mazo")), "Custom::Mazo");
        let tags = card_tags("Otome Domain: Vol.1", CardKind::Word, &["favorita".into(), "visor-lectura".into()]);
        assert_eq!(tags, vec!["visor-lectura", "tipo::vocabulario", "novela::Otome_Domain_Vol.1", "favorita"]);
    }

    #[test]
    fn ciclo_completo_cola_sqlite() {
        let db = Db::open_memory().unwrap();
        let w = sample_word();
        let word_card = QueuedCard {
            game_id: "jvn:1".into(),
            game_name: "Okayunyumu".into(),
            phrase_id: "p1".into(),
            kind: CardKind::Word,
            deck: DEFAULT_DECK_WORDS.into(),
            word_base: Some(w.base.clone()),
            word_tok: Some(w.tok),
            word: Some(w.clone()),
            text: "本当のことを言えなかった".into(),
            toks: vec![Tok { parts: vec![("言".into(), Some("い".into()))], pos: "v".into(), base: Some("言う".into()) }],
            words: vec![w],
            word_hint: true,
            tags: card_tags("Okayunyumu", CardKind::Word, &[]),
            created_at: 1000,
            updated_at: 1000,
            ..Default::default()
        };
        let sent_card = QueuedCard {
            game_id: "jvn:1".into(),
            game_name: "Okayunyumu".into(),
            phrase_id: "p1".into(),
            kind: CardKind::Sentence,
            deck: DEFAULT_DECK_SENTENCES.into(),
            text: "本当のことを言えなかった".into(),
            tags: card_tags("Okayunyumu", CardKind::Sentence, &[]),
            created_at: 2000,
            updated_at: 2000,
            ..Default::default()
        };

        db.with(|c| {
            let wid = card_upsert(c, &word_card).unwrap();
            let sid = card_upsert(c, &sent_card).unwrap();
            assert_ne!(wid, sid);

            let sum = cards_summary(c, None).unwrap();
            assert_eq!((sum.pending, sum.synced, sum.words, sum.sentences, sum.total), (2, 0, 1, 1, 2));
            assert_eq!(cards_pending(c).unwrap().len(), 2);

            // Enriquecimiento en segundo plano con TranslationGraph v2 afecta a ambas tarjetas de la frase.
            let g = TranslationGraph {
                version: 2,
                translation: "No pude decir la verdad.".into(),
                scene: "Confesión apenada.".into(),
                bands: vec![GraphBand { id: "1".into(), kind: "main".into(), ..Default::default() }],
                model: Some("gemini-3.8-flash".into()),
                rev: Some(GRAPH_REV),
            };
            let n = cards_update_graph_for_phrase(c, "p1", Some(&g.translation), Some(&g.to_explanation()), Some(&g), 3000).unwrap();
            assert_eq!(n, 2);
            let loaded_w = card_get(c, &wid).unwrap().unwrap();
            assert_eq!(loaded_w.graph.as_ref().map(|x| x.scene.as_str()), Some("Confesión apenada."));
            assert!(loaded_w.word_hint);

            // Audio actualizado tras recorte y sincronización completa.
            assert!(card_update_audio(c, &wid, Some("audio-p1.mp3"), "clip", 3500).unwrap());
            assert!(card_mark_synced(c, &wid, 9001, 4000).unwrap());
            assert!(card_mark_error(c, &sid, "timeout", 4500).unwrap());

            let sum2 = cards_summary(c, Some("jvn:1")).unwrap();
            assert_eq!((sum2.pending, sum2.synced, sum2.error), (0, 1, 1));
            // `cards_pending` devuelve también las que fallaron para reintento.
            let pend = cards_pending(c).unwrap();
            assert_eq!(pend.len(), 1);
            assert_eq!(pend[0].id, sid);

            assert!(card_delete(c, &sid).unwrap());
            assert_eq!(cards_list(c, None, None, None).unwrap().len(), 1);
        });
    }

    #[test]
    fn sync_cliente_a_host_conserva_synced_y_reencola_modificadas() {
        let client_db = Db::open_memory().unwrap();
        let host_db = Db::open_memory().unwrap();
        let card = QueuedCard {
            game_id: "jvn:sp".into(),
            game_name: "Summer Pockets".into(),
            phrase_id: "p9".into(),
            kind: CardKind::Sentence,
            deck: DEFAULT_DECK_SENTENCES.into(),
            text: "「やれやれ。女心が分からない奴だな」".into(),
            shot: Some("shot-p9.jpg".into()),
            audio: Some("audio-p9.mp3".into()),
            audio_kind: "clip".into(),
            created_at: 1000,
            updated_at: 1000,
            ..Default::default()
        };

        let uploaded = client_db.with(|c| {
            let id = card_upsert(c, &card).unwrap();
            let pending = cards_unsynced_to_host(c, 50).unwrap();
            assert_eq!(pending.len(), 1);
            assert_eq!(card_media_of(&pending[0]), vec!["shot-p9.jpg", "audio-p9.mp3"]);
            assert!(card_update_word_audio(c, &id, Some("word_abc.mp3"), "jpod101", 1500).unwrap());
            let with_wa = card_get(c, &id).unwrap().unwrap();
            assert_eq!(with_wa.word_audio.as_deref(), Some("word_abc.mp3"));
            assert_eq!(with_wa.word_audio_source, "jpod101");
            assert_eq!(card_media_of(&with_wa), vec!["shot-p9.jpg", "audio-p9.mp3", "word_abc.mp3"]);
            cards_mark_host_synced(c, &[id.clone()], 2000).unwrap();
            assert!(cards_unsynced_to_host(c, 50).unwrap().is_empty());
            // Si luego cambia el audio localmente, vuelve a quedar pendiente de subir al host.
            assert!(card_update_audio(c, &id, Some("audio-p9-v2.mp3"), "clip", 2500).unwrap());
            let again = cards_unsynced_to_host(c, 50).unwrap();
            assert_eq!(again.len(), 1);
            again[0].clone()
        });

        host_db.with(|c| {
            let id = card_put_from_client(c, "dev-fuyo", &uploaded, 3000).unwrap().unwrap();
            let stored = card_get(c, &id).unwrap().unwrap();
            assert_eq!(stored.source_device, "dev-fuyo");
            assert_eq!(stored.status, CardStatus::Pending);
            assert_eq!(stored.host_synced_ms, Some(3000));
            // Host sincroniza con Anki y luego llega otra subida del mismo cliente: no pierde el estado Synced.
            assert!(card_mark_synced(c, &id, 7777, 4000).unwrap());
            let _ = card_put_from_client(c, "dev-fuyo", &uploaded, 5000).unwrap();
            let after = card_get(c, &id).unwrap().unwrap();
            assert_eq!(after.status, CardStatus::Synced);
            assert_eq!(after.anki_note_id, Some(7777));
        });
    }
}
