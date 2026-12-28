use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlatformCfg {
    pub id: String,
    /// Nombre que se muestra en la pantalla de inicio.
    pub name: String,
    /// Nombre de la carpeta dentro de la raiz (sin distinguir mayusculas).
    pub folder: String,
    /// Indice (0..6) del acento arcoiris de la plataforma.
    pub accent: u8,
    /// Glifo: "pc", "switch", "vn" o "jvn".
    pub icon: String,
}

/// Que campo del tipo de nota de Anki recibe cada dato ("" = no se envia).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AnkiMap {
    pub word: String,
    pub reading: String,
    pub meaning: String,
    pub sentence: String,
    pub translation: String,
    pub shot: String,
    pub audio: String,
}

impl Default for AnkiMap {
    fn default() -> Self {
        AnkiMap {
            word: "Word".into(),
            reading: "WordReading".into(),
            meaning: "PrimaryDefinition".into(),
            sentence: "Sentence".into(),
            translation: "SentenceTranslation".into(),
            shot: "Picture".into(),
            audio: "SentenceAudio".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    pub root: Option<String>,
    pub achievements_card_variant: u8,
    /// "grid" | "carousel"
    pub titles_view: String,
    /// Cuadricula de capturas: "grid" (continua) | "days" (agrupada por dias)
    pub shots_view: String,
    /// Orden inicial de toda lista de capturas: "recent" (mas recientes primero) | "oldest" (mas antiguas primero)
    pub shots_order: String,
    /// "art" (del juego, por defecto) | "rainbow" | "fixed"
    pub accent_mode: String,
    pub accent_fixed: u8,
    /// Tema de la interfaz: "light" | "dark" (Noche ahumada)
    pub theme: String,
    /// Juegos fijados en "En marcha" de Mi lista (ids de titulo)
    pub pinned: Vec<String>,
    pub sound: bool,
    /// Intensidad de la vibracion haptica en menus y avisos: "off" | "soft" | "normal".
    pub ui_haptics: String,
    /// Avisos puntuales (capturas, logros, racha, cambio de perfil…) por el altavoz del mando si esta por USB.
    pub pad_speaker: bool,
    pub platforms: Vec<PlatformCfg>,
    /// Atajo global de captura ("" = desactivado). Ej.: "F12", "Ctrl+F12".
    pub capture_hotkey: String,
    /// Combinacion de mando `boton+boton` (ver `capture::PAD_BUTTONS`), "off" = desactivada.
    pub capture_combo: String,
    /// Boton del raton que captura (ver `capture::MOUSE_BUTTONS`), "" = desactivado.
    pub capture_mouse: String,
    /// Con Magpie escalando un juego: "scaled" guarda lo que se ve (escalado), "source" la imagen original.
    pub capture_magpie: String,
    /// Sonido al guardar una captura.
    pub capture_sound: bool,
    /// Miniatura de la captura unos instantes sobre el juego.
    pub capture_peek: bool,
    /// Capturar solo dentro de un juego (lanzado desde el visor, conocido o en pantalla completa); fuera, no.
    pub capture_only_games: bool,
    /// Vibracion corta del mando cuando se captura con el.
    pub capture_rumble: bool,
    /// Ruta de `Magpie.exe` ("" = buscarlo solo).
    pub magpie_exe: String,
    /// Motor de escalado de Magpie: "sidecar" (integrado, por defecto) | "external" (Magpie.exe de respaldo).
    pub magpie_backend: String,
    /// Modo del lector de novelas japonesas: "auto" (1 monitor -> overlay, 2+ -> navegador) | "overlay" | "browser".
    pub reader_mode: String,
    /// Mostrar atenuados los juegos ocultos en las listas.
    pub show_hidden: bool,
    /// Clave de la API de SteamGridDB ("" = sin conexion).
    pub sgdb_key: String,
    /// Descargar solos los grafismos que falten.
    pub sgdb_auto: bool,
    /// Credenciales opcionales de Twitch/IGDB para eventos (Nintendo Direct, TGA, SGF) y juegos de Switch/consolas.
    pub igdb_client_id: String,
    pub igdb_client_secret: String,
    /// Minutos minimos de juego para crear una ficha al importar de Nintendo.
    pub nintendo_min_minutes: u32,
    /// Traer solas las capturas del album de Nintendo Switch Online (al abrir y cada hora).
    pub nintendo_album_auto: bool,
    /// La persona ha leido y aceptado el aviso del servicio externo (nxapi) del album.
    pub nintendo_album_ack: bool,
    /// Proveedor de IA para traduccion grafica ("gemini" | "deepseek").
    pub ai_provider: String,
    /// Clave de Gemini (Google AI Studio) para el grafico de traduccion v2. Solo la usa la app, nunca la pagina.
    pub gemini_key: String,
    /// Modelo principal de Gemini elegido (vacio = por defecto de la cascada).
    pub gemini_model: String,
    /// Saltar automaticamente al siguiente modelo de Gemini cuando se agote la cuota (429/503/404).
    pub gemini_auto_fallback: bool,
    /// Lista viva de modelos de Gemini consultados con la clave del usuario (vacio = cascada por defecto).
    pub gemini_models: Vec<String>,
    /// Clave de DeepSeek para traducir y explicar frases ("" = sin IA). Solo la usa la app, nunca la pagina.
    pub deepseek_key: String,
    pub deepseek_model: String,
    /// AnkiConnect: URL, mazo y tipo de nota ("" = el propio de la app, «Visor · Japonés») y mapeo de campos
    /// (solo para tipos de nota ajenos).
    pub anki_url: String,
    pub anki_deck: String,
    /// Mazo por defecto para tarjetas de palabra en contexto (`Japonés::Vocabulario`).
    pub anki_deck_words: String,
    /// Mazo por defecto para tarjetas de frase completa / gramática (`Japonés::Frases`).
    pub anki_deck_sentences: String,
    /// Estilo Click Card en tarjetas de palabra: anverso con la palabra grande y botón táctil «Ver frase» como pista.
    pub anki_word_hint: bool,
    /// Generar en segundo plano el gráfico de traducción v2 al encolar una tarjeta que todavía no lo tiene.
    pub anki_auto_graph: bool,
    /// Al cerrar la novela, si hay tarjetas pendientes, abrir Anki minimizado, subirlas, lanzar `sync` a AnkiWeb y cerrar.
    pub anki_sync_on_exit: bool,
    pub anki_model: String,
    pub anki_map: AnkiMap,
    /// Diseño de la tarjeta del tipo de nota propio (ver `jp::anki_tpl::STYLES`).
    pub anki_style: String,
    /// Abrir Anki (minimizado) al lanzar una novela japonesa si no esta abierto.
    pub anki_autostart: bool,
    /// Ruta de `anki.exe` ("" = buscarlo solo).
    pub anki_exe: String,
    /// Atajo global que empieza/para la grabacion del audio del juego ("" = desactivado).
    pub record_hotkey: String,
    /// Combinacion de mando que cambia la salida de audio de Windows (como `capture_combo`), "off" = desactivada.
    pub audio_combo: String,
    /// Atajo global que cambia a la siguiente salida de audio ("" = desactivado).
    pub audio_hotkey: String,
    /// Atajo global que abre el menu sobre el juego ("" = desactivado). Con DS4Windows, la tecla que manda el mando.
    pub overlay_hotkey: String,
    /// Combinacion de mando que abre el menu sobre el juego (como `capture_combo`), "off" = desactivada.
    pub overlay_combo: String,
    /// Boton del raton que abre el menu sobre el juego (como `capture_mouse`), "" = ninguno.
    pub overlay_mouse: String,
    /// Mantener el atajo del menu fuerza el cierre del juego.
    pub overlay_hold_force: bool,
    /// Milisegundos que hay que mantener el atajo (`trigger::HOLD_OPTIONS`).
    pub overlay_hold_ms: u64,
    /// Pausar el juego mientras el menu esta abierto.
    pub overlay_pause: bool,
    /// Copia automatica de `visor.db` al arrancar si la ultima tiene 7 dias o mas (se conservan 5).
    pub auto_backup: bool,
    /// Copia las partidas guardadas de un juego al cerrarlo (si cambiaron desde la ultima copia).
    pub saves_auto: bool,
    /// Carpeta de las copias de partidas ("" = `<config>/partidas`).
    pub saves_dir: String,
    /// Copias automaticas a conservar por juego (por defecto 10).
    pub saves_keep_auto: u32,
    /// Copias previas a restaurar (`Antes`) a conservar por juego (por defecto 5).
    pub saves_keep_antes: u32,
    /// Tamano maximo en MB para auto-backup sin confirmacion (0 = sin limite; por defecto 250).
    pub saves_max_auto_mb: u32,
    /// Incluir entradas etiquetadas como `config` al sincronizar partidas entre PCs (por defecto true).
    pub saves_sync_config: bool,
    /// Comprobar y bajar partidas mas nuevas del PC principal antes de lanzar un juego (por defecto true).
    pub saves_prelaunch_sync: bool,
    /// Intervalo en minutos para checkpoints automaticos durante la partida (0 = desactivado).
    pub saves_session_checkpoints_min: u32,
    /// Meta diaria de lectura (minutos) de las novelas visuales y de las japonesas (anillos de Inicio).
    pub goal_vn: u32,
    pub goal_jvn: u32,
    /// Metas diarias de juego (minutos); 0 = desactivada.
    pub goal_pc: u32,
    pub goal_switch: u32,
    /// Historial de metas por clave (`vn`, `jvn`, `pc`, `switch`): `[diaDesde, minutos]` en orden.
    #[serde(default)]
    pub goal_hist: std::collections::BTreeMap<String, Vec<(i64, u32)>>,
    /// Al arrancar, abrir el visor en el monitor donde esta el cursor (el del icono pulsado) en vez de en el ultimo usado.
    pub open_on_cursor: bool,
    /// Al cerrar el visor, seguir en segundo plano con icono en la bandeja (si no, se sale del todo).
    pub keep_in_tray: bool,
    /// Servidor para la app movil (ver `remote` y `docs/referencia/api-movil.md`): activado, puerto y codigo de emparejamiento
    /// (se genera la primera vez que se activa).
    pub remote_enabled: bool,
    pub remote_port: u16,
    pub remote_token: String,
    /// Identificador fijo de este PC (se genera la primera vez): la tablet lo guarda en lugar de la IP para volver
    /// a encontrarlo si cambia.
    pub remote_id: String,
    /// Nombre de este equipo para los demas dispositivos (vacio = el nombre de Windows).
    pub device_name: String,
    /// Arrancar con Windows en segundo plano (icono en la bandeja, sin ventana) para que la tablet conecte siempre.
    pub start_with_windows: bool,
    /// Ocultar el cursor del PC mientras dura un juego lanzado por streaming (en modo trackpad de Artemis hay que verlo).
    pub stream_hide_cursor: bool,
    /// Orden de la lista de juegos por categoria (id de plataforma -> "last" | "az" | "color"; ausente = "last").
    pub titles_order: std::collections::BTreeMap<String, String>,
    /// Tamano de las portadas de la lista de juegos: 0 = 5 por fila (por defecto) .. 3 = 8 por fila.
    pub titles_zoom: u8,
    /// Estilo de la pestana de las colecciones: "aurora" (por defecto) | "multi" (multicolor armonizada).
    pub collections_style: String,
    /// Estilo de movimiento de la interfaz: "cristal" (por defecto) | "burbuja".
    pub motion_style: String,
    /// «Mi lista · Juegos parados»: avisar de los juegos en «Jugando» que llevan tiempo sin jugarse.
    pub list_stalled: bool,
    /// Dias sin jugar para considerar un juego parado (7 a 180).
    pub list_stalled_days: u32,
    /// Que hacer con ellos: "ask" (preguntar) | "pending" | "dropped".
    pub list_stalled_action: String,
    /// Al lanzar un pendiente desde el visor, pasa a «Jugando».
    pub list_auto_play: bool,
    /// Estadisticas de juego: contar clics, rueda y distancia del cursor durante las partidas (solo contadores).
    pub input_mouse: bool,
    /// Lo mismo con las pulsaciones de teclado. Solo se cuentan, nunca se guarda que tecla; desactivado por defecto.
    pub input_keys: bool,
    /// No contar el tiempo jugado cuando el dispositivo esta suspendido o en reposo.
    pub playtime_ignore_suspend: bool,
    /// Minutos sin entrada antes de dejar de contar tiempo jugado (0 = no pausar; minimo 30 si esta activo).
    pub playtime_idle_minutes: u32,
    /// Modo partida: aparta programas de fondo, detiene Wallpaper Engine y da prioridad al juego.
    #[serde(default)]
    pub game_mode: crate::game_mode::GameModeConfig,
    /// Ruta manual de `LosslessScaling.exe` ("" = deteccion automatica via Steam AppID 993090).
    #[serde(default)]
    pub lossless_exe: String,
    /// Ruta manual de `PresentMon` CLI ("" = deteccion automatica en `%LOCALAPPDATA%\Programs\PresentMon`).
    #[serde(default)]
    pub presentmon_exe: String,
    /// Esquina y densidad del HUD nativo fijable (el estado fijado se reinicia a apagado en cada partida).
    #[serde(default)]
    pub hud_prefs: crate::framegen::HudPrefs,
    /// Modo de mando por defecto para Juegos PC cuando un titulo esta en «Automático» ("immersive" | "native" | "playstation").
    pub nexus_default_mode: String,
    /// Puente directo de lectura DualSense en `pad.rs` cuando no hay mando XInput (Modo nativo / PlayStation).
    pub nexus_pad_bridge: bool,
    /// Arranca automáticamente el motor de mandos Nexus al abrir Visor (en segundo plano, sin frenar el arranque).
    pub nexus_auto_start: bool,
}

pub fn default_platforms() -> Vec<PlatformCfg> {
    let p = |id: &str, name: &str, folder: &str, accent: u8, icon: &str| PlatformCfg {
        id: id.into(),
        name: name.into(),
        folder: folder.into(),
        accent,
        icon: icon.into(),
    };
    vec![
        p("pc", "Juegos PC", "PC", 4, "pc"),
        p("switch", "Juegos Switch", "Switch", 0, "switch"),
        p("vn", "Novelas visuales", "Novelas visuales", 6, "vn"),
        novels_platform(),
    ]
}

/// Id de la categoria de novelas japonesas: sus juegos se lanzan con texthook y pagina de lectura.
pub const NOVELS_PLATFORM: &str = "jvn";

/// Categoria «Novelas japonesas» (texthook + lectura con diccionario).
pub fn novels_platform() -> PlatformCfg {
    PlatformCfg {
        id: NOVELS_PLATFORM.into(),
        name: "Novelas japonesas".into(),
        folder: "Novelas japonesas".into(),
        accent: 5,
        icon: "jvn".into(),
    }
}

impl Default for Config {
    fn default() -> Self {
        Config {
            root: None,
            achievements_card_variant: 1,
            titles_view: "grid".into(),
            shots_view: "grid".into(),
            shots_order: "recent".into(),
            accent_mode: "art".into(),
            accent_fixed: 4,
            theme: "light".into(),
            pinned: Vec::new(),
            sound: false,
            ui_haptics: "normal".into(),
            pad_speaker: true,
            platforms: default_platforms(),
            capture_hotkey: "F12".into(),
            capture_combo: "back+rb".into(),
            capture_mouse: String::new(),
            capture_magpie: "scaled".into(),
            capture_sound: true,
            capture_peek: true,
            capture_only_games: true,
            capture_rumble: true,
            magpie_exe: String::new(),
            magpie_backend: crate::magpie::BACKEND_SIDECAR.into(),
            reader_mode: crate::jp::overlay::READER_MODE_AUTO.into(),
            show_hidden: false,
            sgdb_key: String::new(),
            sgdb_auto: true,
            igdb_client_id: String::new(),
            igdb_client_secret: String::new(),
            nintendo_min_minutes: 60,
            nintendo_album_auto: false,
            nintendo_album_ack: false,
            ai_provider: crate::jp::prompt::PROVIDER_GEMINI.into(),
            gemini_key: String::new(),
            gemini_model: crate::jp::prompt::DEFAULT_GEMINI_MODEL.into(),
            gemini_auto_fallback: true,
            gemini_models: Vec::new(),
            deepseek_key: String::new(),
            deepseek_model: "deepseek-chat".into(),
            anki_url: "http://127.0.0.1:8765".into(),
            anki_deck: "Japonés::Frases".into(),
            anki_deck_words: crate::jp::cards::DEFAULT_DECK_WORDS.into(),
            anki_deck_sentences: crate::jp::cards::DEFAULT_DECK_SENTENCES.into(),
            anki_word_hint: true,
            anki_auto_graph: true,
            anki_sync_on_exit: true,
            anki_model: String::new(),
            anki_map: AnkiMap::default(),
            anki_style: "escena".into(),
            anki_autostart: false,
            anki_exe: String::new(),
            record_hotkey: "F9".into(),
            audio_combo: "start+rb".into(),
            audio_hotkey: String::new(),
            overlay_hotkey: "F24".into(),
            overlay_combo: "off".into(),
            overlay_mouse: String::new(),
            overlay_hold_force: true,
            overlay_hold_ms: crate::trigger::HOLD_MS,
            overlay_pause: true,
            auto_backup: true,
            saves_auto: true,
            saves_dir: String::new(),
            saves_keep_auto: 10,
            saves_keep_antes: 5,
            saves_max_auto_mb: 250,
            saves_sync_config: true,
            saves_prelaunch_sync: true,
            saves_session_checkpoints_min: 0,
            goal_vn: 60,
            goal_jvn: 30,
            goal_pc: 60,
            goal_switch: 60,
            goal_hist: Default::default(),
            open_on_cursor: false,
            keep_in_tray: false,
            remote_enabled: false,
            remote_port: crate::remote::DEFAULT_PORT,
            remote_token: String::new(),
            remote_id: String::new(),
            device_name: String::new(),
            start_with_windows: false,
            stream_hide_cursor: true,
            titles_order: Default::default(),
            titles_zoom: 0,
            collections_style: "aurora".into(),
            motion_style: "cristal".into(),
            list_stalled: true,
            list_stalled_days: 30,
            list_stalled_action: "ask".into(),
            list_auto_play: true,
            input_mouse: true,
            input_keys: false,
            playtime_ignore_suspend: true,
            playtime_idle_minutes: 30,
            game_mode: crate::game_mode::GameModeConfig::default(),
            lossless_exe: String::new(),
            presentmon_exe: String::new(),
            hud_prefs: crate::framegen::HudPrefs::default(),
            nexus_default_mode: "immersive".into(),
            nexus_pad_bridge: true,
            nexus_auto_start: true,
        }
    }
}

impl Config {
    /// Carga la configuracion; si no existe o esta rota devuelve la de por defecto.
    pub fn load(path: &Path) -> Config {
        let mut c: Config = match fs::read_to_string(path) {
            Ok(s) => serde_json::from_str(&s).unwrap_or_else(|e| {
                // Ilegible: se aparta (en vez de pisarla con la de por defecto al guardar) y se sigue con los valores por defecto.
                eprintln!("config.json ilegible ({e}); se guarda como config.json.corrupta");
                let _ = fs::rename(path, path.with_extension("json.corrupta"));
                Config::default()
            }),
            Err(_) => Config::default(),
        };
        if c.platforms.is_empty() {
            c.platforms = default_platforms();
        }
        // Configuraciones anteriores a la categoria de novelas japonesas: se anade al final.
        if !c.platforms.iter().any(|p| p.id == NOVELS_PLATFORM) {
            c.platforms.push(novels_platform());
        }
        c.accent_fixed = c.accent_fixed.min(6);
        c.goal_vn = c.goal_vn.clamp(5, 600);
        c.goal_jvn = c.goal_jvn.clamp(5, 600);
        if c.goal_pc > 0 {
            c.goal_pc = c.goal_pc.clamp(5, 600);
        }
        if c.goal_switch > 0 {
            c.goal_switch = c.goal_switch.clamp(5, 600);
        }
        c.remote_port = c.remote_port.max(1024);
        c.remote_token = c.remote_token.trim().to_string();
        c.remote_id = c.remote_id.trim().to_string();
        c.titles_zoom = c.titles_zoom.min(3);
        if !["aurora", "multi"].contains(&c.collections_style.as_str()) {
            c.collections_style = "aurora".into();
        }
        if !["cristal", "burbuja"].contains(&c.motion_style.as_str()) {
            c.motion_style = "cristal".into();
        }
        c.list_stalled_days = c.list_stalled_days.clamp(7, 180);
        if c.playtime_idle_minutes > 0 {
            c.playtime_idle_minutes = c.playtime_idle_minutes.clamp(30, 120);
        }
        if !["ask", "pending", "dropped"].contains(&c.list_stalled_action.as_str()) {
            c.list_stalled_action = "ask".into();
        }
        if !["recent", "oldest"].contains(&c.shots_order.as_str()) {
            c.shots_order = "recent".into();
        }
        if !["art", "rainbow", "fixed"].contains(&c.accent_mode.as_str()) {
            c.accent_mode = "art".into();
        }
        if c.capture_combo != "off" && crate::capture::combo_mask(&c.capture_combo) == 0 {
            c.capture_combo = "back+rb".into();
        }
        if c.audio_combo != "off" && crate::capture::combo_mask(&c.audio_combo) == 0 {
            c.audio_combo = "start+rb".into();
        }
        if c.overlay_combo != "off" && crate::capture::combo_mask(&c.overlay_combo) == 0 {
            c.overlay_combo = "off".into();
        }
        if !c.overlay_mouse.is_empty() && crate::capture::mouse_button_index(&c.overlay_mouse) == 0 {
            c.overlay_mouse.clear();
        }
        c.overlay_hold_ms = crate::trigger::normalize_hold_ms(c.overlay_hold_ms);
        if !c.capture_mouse.is_empty() && crate::capture::mouse_button_index(&c.capture_mouse) == 0 {
            c.capture_mouse.clear();
        }
        if !["scaled", "source"].contains(&c.capture_magpie.as_str()) {
            c.capture_magpie = "scaled".into();
        }
        if ![crate::magpie::BACKEND_SIDECAR, crate::magpie::BACKEND_EXTERNAL].contains(&c.magpie_backend.as_str()) {
            c.magpie_backend = crate::magpie::BACKEND_SIDECAR.into();
        }
        c.reader_mode = crate::jp::overlay::normalize_reader_mode(&c.reader_mode).into();
        c.sgdb_key = c.sgdb_key.trim().to_string();
        c.igdb_client_id = c.igdb_client_id.trim().to_string();
        c.igdb_client_secret = c.igdb_client_secret.trim().to_string();
        c.ai_provider = crate::jp::prompt::normalize_provider(&c.ai_provider).into();
        c.gemini_key = c.gemini_key.trim().to_string();
        c.gemini_model = c.gemini_model.trim().to_string();
        if c.gemini_model.is_empty() {
            c.gemini_model = crate::jp::prompt::DEFAULT_GEMINI_MODEL.into();
        }
        c.gemini_models.retain(|m| !m.trim().is_empty());
        for m in &mut c.gemini_models {
            *m = m.trim().to_string();
        }
        c.deepseek_key = c.deepseek_key.trim().to_string();
        c.deepseek_model = c.deepseek_model.trim().to_string();
        c.anki_url = c.anki_url.trim().trim_end_matches('/').to_string();
        if c.anki_url.is_empty() {
            c.anki_url = "http://127.0.0.1:8765".into();
        }
        c.anki_deck = c.anki_deck.trim().to_string();
        c.anki_model = c.anki_model.trim().to_string();
        if !crate::jp::anki_tpl::STYLES.iter().any(|s| s.0 == c.anki_style) {
            c.anki_style = "limpio".into();
        }
        c.anki_exe = c.anki_exe.trim().to_string();
        if c.deepseek_model.is_empty() {
            c.deepseek_model = "deepseek-chat".into();
        }
        if !["immersive", "native", "playstation"].contains(&c.nexus_default_mode.as_str()) {
            c.nexus_default_mode = "immersive".into();
        }
        c
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        write_atomic(path, serde_json::to_string_pretty(self)?.as_bytes())
    }
}

pub fn load_favorites(path: &Path) -> Vec<String> {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_favorites(path: &Path, favs: &[String]) -> Result<()> {
    write_atomic(path, serde_json::to_string_pretty(favs)?.as_bytes())
}

/// Escribe en un temporal y renombra, para no dejar JSON a medias si se corta la luz.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).with_context(|| format!("creando {}", dir.display()))?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_file_gives_defaults_with_four_platforms() {
        let c = Config::load(Path::new("/no/existe/config.json"));
        assert_eq!(c.platforms.len(), 4);
        assert_eq!(c.titles_view, "grid");
        assert!(c.root.is_none());
    }

    #[test]
    fn broken_file_is_set_aside_not_overwritten() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("config.json");
        fs::write(&p, r#"{"root":"D:\Caps","sound":tr"#).unwrap();
        let c = Config::load(&p);
        assert!(c.root.is_none());
        assert!(!p.exists());
        assert!(d.path().join("config.json.corrupta").exists());
    }

    #[test]
    fn roundtrip_and_partial_json() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("c.json");
        fs::write(&p, r#"{"root":"D:\\Caps","sound":true}"#).unwrap();
        let c = Config::load(&p);
        assert_eq!(c.root.as_deref(), Some("D:\\Caps"));
        assert!(c.sound);
        assert_eq!(c.platforms.len(), 4);
        c.save(&p).unwrap();
        assert_eq!(Config::load(&p), c);
    }

    #[test]
    fn my_list_settings_default_on_and_are_clamped() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("c.json");
        let c = Config::load(&p);
        assert_eq!((c.list_stalled, c.list_stalled_days, c.list_stalled_action.as_str(), c.list_auto_play), (true, 30, "ask", true));
        fs::write(&p, r#"{"listStalledDays":1,"listStalledAction":"raro","listAutoPlay":false}"#).unwrap();
        let c = Config::load(&p);
        assert_eq!((c.list_stalled_days, c.list_stalled_action.as_str(), c.list_auto_play, c.list_stalled), (7, "ask", false, true));
        fs::write(&p, r#"{"listStalledDays":999,"listStalledAction":"dropped"}"#).unwrap();
        let c = Config::load(&p);
        assert_eq!((c.list_stalled_days, c.list_stalled_action.as_str()), (180, "dropped"));
    }

    #[test]
    fn old_config_gets_novels_platform() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("c.json");
        fs::write(&p, r#"{"platforms":[{"id":"pc","name":"PC","folder":"PC","accent":4,"icon":"pc"}]}"#).unwrap();
        let c = Config::load(&p);
        assert_eq!(c.platforms.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["pc", "jvn"]);
    }

    #[test]
    fn accent_mode_defaults_to_art_and_old_values_survive() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("c.json");
        assert_eq!(Config::load(&p).accent_mode, "art", "por defecto, el acento sale del juego");
        fs::write(&p, r#"{"accentMode":"rainbow","accentFixed":9}"#).unwrap();
        let c = Config::load(&p);
        assert_eq!((c.accent_mode.as_str(), c.accent_fixed, c.show_hidden), ("rainbow", 6, false));
        fs::write(&p, r#"{"accentMode":"raro"}"#).unwrap();
        assert_eq!(Config::load(&p).accent_mode, "art");
    }

    #[test]
    fn collections_style_defaults_to_aurora_and_rejects_unknown() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("config.json");
        assert_eq!(Config::load(&p).collections_style, "aurora");
        fs::write(&p, r#"{"collectionsStyle":"multi"}"#).unwrap();
        assert_eq!(Config::load(&p).collections_style, "multi");
        fs::write(&p, r#"{"collectionsStyle":"raro"}"#).unwrap();
        assert_eq!(Config::load(&p).collections_style, "aurora");
    }

    #[test]
    fn motion_style_defaults_to_cristal_and_rejects_unknown() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("config.json");
        assert_eq!(Config::load(&p).motion_style, "cristal");
        fs::write(&p, r#"{"motionStyle":"burbuja"}"#).unwrap();
        assert_eq!(Config::load(&p).motion_style, "burbuja");
        fs::write(&p, r#"{"motionStyle":"raro"}"#).unwrap();
        assert_eq!(Config::load(&p).motion_style, "cristal");
    }

    #[test]
    fn shots_order_defaults_to_recent_and_rejects_unknown() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("c.json");
        assert_eq!(Config::load(&p).shots_order, "recent");
        fs::write(&p, r#"{"shotsOrder":"oldest"}"#).unwrap();
        assert_eq!(Config::load(&p).shots_order, "oldest");
        fs::write(&p, r#"{"shotsOrder":"raro"}"#).unwrap();
        assert_eq!(Config::load(&p).shots_order, "recent");
    }

    #[test]
    fn capture_bindings_are_validated() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("c.json");
        let c = Config::load(&p);
        assert_eq!((c.capture_combo.as_str(), c.capture_mouse.as_str(), c.capture_magpie.as_str()), ("back+rb", "", "scaled"));
        fs::write(&p, r#"{"captureCombo":"lt+rt+y","captureMouse":"x2","captureMagpie":"source"}"#).unwrap();
        let c = Config::load(&p);
        assert_eq!((c.capture_combo.as_str(), c.capture_mouse.as_str(), c.capture_magpie.as_str()), ("lt+rt+y", "x2", "source"));
        fs::write(&p, r#"{"captureCombo":"zz","captureMouse":"left","captureMagpie":"?"}"#).unwrap();
        let c = Config::load(&p);
        assert_eq!((c.capture_combo.as_str(), c.capture_mouse.as_str(), c.capture_magpie.as_str()), ("back+rb", "", "scaled"));
        fs::write(&p, r#"{"captureCombo":"off"}"#).unwrap();
        assert_eq!(Config::load(&p).capture_combo, "off");
    }

    #[test]
    fn deepseek_defaults_and_trim() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("c.json");
        let c = Config::load(&p);
        assert_eq!((c.deepseek_key.as_str(), c.deepseek_model.as_str()), ("", "deepseek-chat"));
        fs::write(&p, r#"{"deepseekKey":"  sk-abc ","deepseekModel":"  "}"#).unwrap();
        let c = Config::load(&p);
        assert_eq!((c.deepseek_key.as_str(), c.deepseek_model.as_str()), ("sk-abc", "deepseek-chat"));
    }

    #[test]
    fn anki_defaults_and_partial_map() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("c.json");
        let c = Config::load(&p);
        assert_eq!((c.anki_url.as_str(), c.anki_map.shot.as_str()), ("http://127.0.0.1:8765", "Picture"));
        assert_eq!(c.anki_deck, "Japonés::Frases");
        assert_eq!(c.anki_deck_words, "Japonés::Vocabulario");
        assert_eq!(c.anki_deck_sentences, "Japonés::Frases");
        assert!(c.anki_word_hint && c.anki_auto_graph && c.anki_sync_on_exit);
        fs::write(&p, r#"{"ankiUrl":" http://localhost:8765/ ","ankiMap":{"word":"Expression"}}"#).unwrap();
        let c = Config::load(&p);
        assert_eq!((c.anki_url.as_str(), c.anki_map.word.as_str(), c.anki_map.audio.as_str()), ("http://localhost:8765", "Expression", "SentenceAudio"));
        fs::write(&p, r#"{"ankiUrl":"  "}"#).unwrap();
        assert_eq!(Config::load(&p).anki_url, "http://127.0.0.1:8765");
    }

    #[test]
    fn overlay_defaults_and_normalization() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("c.json");
        let c = Config::load(&p);
        assert_eq!((c.overlay_hotkey.as_str(), c.overlay_combo.as_str(), c.overlay_mouse.as_str()), ("F24", "off", ""));
        assert!(c.overlay_hold_force && c.overlay_pause);
        assert_eq!(c.overlay_hold_ms, 1500);
        fs::write(&p, r#"{"overlayHotkey":"","overlayCombo":"nada","overlayMouse":"izq","overlayHoldMs":7,"overlayPause":false}"#).unwrap();
        let c = Config::load(&p);
        assert_eq!((c.overlay_hotkey.as_str(), c.overlay_combo.as_str(), c.overlay_mouse.as_str()), ("", "off", ""));
        assert_eq!(c.overlay_hold_ms, 1500);
        assert!(!c.overlay_pause);
        fs::write(&p, r#"{"overlayCombo":"guide","overlayHoldMs":3000}"#).unwrap();
        let c = Config::load(&p);
        assert_eq!((c.overlay_combo.as_str(), c.overlay_hold_ms), ("guide", 3000));
    }

    #[test]
    fn record_hotkey_default() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("c.json");
        assert_eq!(Config::load(&p).record_hotkey, "F9");
        fs::write(&p, r#"{"recordHotkey":""}"#).unwrap();
        assert_eq!(Config::load(&p).record_hotkey, "");
    }

    #[test]
    fn remote_defaults_and_port_clamp() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("c.json");
        let c = Config::load(&p);
        assert_eq!((c.remote_enabled, c.remote_port, c.remote_token.as_str()), (false, 47811, ""));
        fs::write(&p, r#"{"remoteEnabled":true,"remotePort":80,"remoteToken":" ABCD-EFGH "}"#).unwrap();
        let c = Config::load(&p);
        assert_eq!((c.remote_enabled, c.remote_port, c.remote_token.as_str()), (true, 1024, "ABCD-EFGH"));
    }

    #[test]
    fn favorites_roundtrip() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("sub/f.json");
        save_favorites(&p, &["a.png".into(), "b.png".into()]).unwrap();
        assert_eq!(load_favorites(&p), vec!["a.png", "b.png"]);
    }

    #[test]
    fn goal_hist_defaults_empty_and_serializes_camel_case() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("c.json");
        fs::write(&p, r#"{"goalVn":45}"#).unwrap();
        let mut c = Config::load(&p);
        assert!(c.goal_hist.is_empty());
        c.goal_hist.insert("vn".into(), vec![(0, 60), (20747, 45)]);
        let json = serde_json::to_string(&c).unwrap();
        assert!(json.contains(r#""goalHist":{"vn":[[0,60],[20747,45]]}"#), "json: {json}");
        c.save(&p).unwrap();
        assert_eq!(Config::load(&p).goal_hist.get("vn").unwrap(), &vec![(0, 60), (20747, 45)]);
    }
}
