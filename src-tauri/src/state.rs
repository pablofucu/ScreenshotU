//! Estado compartido de la aplicacion.
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8};
use std::sync::{Arc, Mutex};
use visor_core::config::Config;
use visor_core::db::Db;
use visor_core::games::{Game, Stats};
use visor_core::library::DataPaths;
use visor_core::palette::PaletteCache;
use visor_core::sgdb::SgdbStore;
use visor_core::userdata::{HiddenEntry, TitlePrefs};

/// Partida en curso lanzada desde el visor.
#[derive(Clone)]
pub struct Active {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub folder: String,
    /// Inicio de la partida (ms desde epoch).
    pub since: i64,
    /// PIDs de los procesos del juego (se actualizan mientras se vigila).
    pub pids: Arc<Mutex<Vec<u32>>>,
    /// Dispositivo que juega (`''` = este equipo; si no, el id del cliente que juega en streaming).
    pub device: String,
}

/// Registra un error de la base y devuelve el valor por defecto (para lecturas al arrancar o en hilos sin donde informar).
pub fn log_db<T: Default, E: std::fmt::Display>(what: &str, r: Result<T, E>) -> T {
    r.unwrap_or_else(|e| {
        eprintln!("visor.db ({what}): {e}");
        T::default()
    })
}

/// Escritura en la base desde un hilo donde no hay a quien devolver el error: se registra y se sigue.
pub fn log_db_err<E: std::fmt::Display>(what: &str, r: Result<(), E>) {
    if let Err(e) = r {
        eprintln!("visor.db ({what}): {e}");
    }
}

/// Referencia ligera a un titulo visible en la biblioteca para emparejar logros sin recorrer capturas.
#[derive(Debug, Clone)]
pub struct LibTitleRef {
    pub key: String,
    pub game_id: Option<String>,
    pub name: String,
    pub folder: String,
    pub platform: String,
}

/// Estado de la biblioteca al arrancar (ver `crate::library`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LibMode {
    /// Todo en la carpeta de la biblioteca.
    Library,
    /// Aun sin biblioteca: los datos siguen repartidos como antes y se pide elegirla (asistente).
    Legacy,
    /// Hay biblioteca configurada pero no se encuentra (disco desconectado...): base en memoria, no se guarda nada.
    Missing,
}

pub struct AppState {
    /// Carpeta de configuracion de Windows: `biblioteca.json` y lo propio del equipo (monitor, perfil del lector...).
    pub config_dir: PathBuf,
    /// Donde vive cada dato (la biblioteca o, antes de ella, lo de siempre).
    pub paths: DataPaths,
    pub lib_mode: LibMode,
    /// Carpeta de la biblioteca configurada (tambien en `Missing`); vacia en `Legacy`.
    pub lib_dir: PathBuf,
    /// Hay una copia de la biblioteca en marcha.
    pub lib_busy: AtomicBool,
    /// Avisos para la interfaz que nacen al arrancar (base en memoria, restauracion aplicada...). Se entregan una vez.
    pub notices: Mutex<Vec<crate::backup::Notice>>,
    pub cache_dir: PathBuf,
    /// Base SQLite compartida (`<biblioteca>/visor.db`): favoritas, juegos, estadisticas, ocultos, preferencias,
    /// sagas, SteamGridDB, novelas y glosario. Los `Mutex` de abajo son copias en memoria de lo que se lee a menudo;
    /// cada cambio se escribe tambien en la base (fila a fila). Orden de bloqueo: primero el `Mutex`, luego `db.with`.
    pub db: Arc<Db>,
    pub config: Mutex<Config>,
    pub favorites: Mutex<Vec<String>>,
    pub games: Mutex<Vec<Game>>,
    pub lib_titles: Mutex<Vec<LibTitleRef>>,
    pub ach_sync_busy: AtomicBool,
    pub stats: Mutex<Stats>,
    pub hidden: Mutex<Vec<HiddenEntry>>,
    pub prefs: Mutex<TitlePrefs>,
    pub palettes: Arc<PaletteCache>,
    pub active: Mutex<Option<Active>>,
    /// Mascara de la combinacion de captura (`capture::combo_mask`, 0 = desactivada); la lee el hilo del mando.
    pub combo_mask: AtomicU32,
    /// Lo mismo para la combinacion que cambia la salida de audio.
    pub audio_mask: AtomicU32,
    /// Lo mismo para la combinacion que abre el menu sobre el juego.
    pub overlay_mask: AtomicU32,
    /// Boton del raton que captura (`capture::mouse_button_index`, 0 = ninguno).
    pub mouse_button: AtomicU8,
    /// Boton del raton que abre el menu sobre el juego (0 = ninguno).
    pub overlay_mouse: AtomicU8,
    /// Ajustes esta esperando una combinacion del mando: el hilo del mando informa en vez de capturar.
    pub learning_pad: AtomicBool,
    /// Juego de SteamGridDB asociado a cada titulo (tabla `sgdb`).
    pub sgdb: Arc<Mutex<SgdbStore>>,
    /// Hay una descarga automatica de SteamGridDB en marcha.
    pub sgdb_busy: Arc<AtomicBool>,
    /// Hay un hilo calculando huellas del catalogo de capturas.
    pub hashing: Arc<AtomicBool>,
    /// Base de partidas de Ludusavi (se carga de la cache la primera vez que hace falta).
    pub saves_manifest: Mutex<Option<Arc<visor_core::saves::Manifest>>>,
    /// Hay una descarga de la base de Ludusavi en marcha.
    pub saves_busy: AtomicBool,
    /// Servidor para la app movil (si esta activado y se pudo abrir el puerto) y el ultimo error al abrirlo.
    pub remote: Mutex<Option<visor_core::remote::RemoteServer>>,
    pub remote_error: Mutex<Option<String>>,
}

impl AppState {
    pub fn config_file(&self) -> PathBuf {
        self.paths.config_file()
    }
    /// Fichero de configuración que siempre existe en este PC: en `LibMode::Missing` usa `config_dir/config.json`
    /// para persistir claves de IA, Magpie y atajos locales aunque falte la biblioteca.
    pub fn local_config_file(&self) -> PathBuf {
        if self.lib_mode == LibMode::Missing {
            self.config_dir.join(visor_core::library::CONFIG_FILE)
        } else {
            self.paths.config_file()
        }
    }
    pub fn palettes_file(&self) -> PathBuf {
        self.cache_dir.join("palettes.json")
    }
    /// Grafismos descargados de SteamGridDB (una carpeta por titulo).
    pub fn sgdb_dir(&self) -> PathBuf {
        self.paths.art.clone()
    }
    pub fn thumbs_dir(&self) -> PathBuf {
        self.cache_dir.join("thumbs")
    }
    /// Vistas previas de 1920 px que se sirven al movil.
    pub fn previews_dir(&self) -> PathBuf {
        self.cache_dir.join("previews")
    }
}
