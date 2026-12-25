//! Copias .zip de las partidas de un juego: crear (con huella para no repetir copias iguales), listar,
//! podar las automaticas y restaurar (antes se guarda una copia de lo que hay).
//!
//! Dentro del .zip: `copia.json` (juego, fecha, tipo, huella y ubicaciones), los archivos de la ubicacion `i`
//! bajo `e<i>/` (relativos a su carpeta fija, el «ancla») y las claves del registro como `e<i>.reg`.
use super::{glob, literal_prefix, registry, strip_verbatim, LocKind, SaveEnv, MATCH_CAP};
use crate::backup::safe_rel;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use walkdir::WalkDir;

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

pub const COPY_JSON: &str = "copia.json";
/// Notas y copias fijadas de un juego, junto a los .zip (por nombre de archivo).
pub const META_FILE: &str = "copias.json";
/// Copias automaticas que se conservan por juego (las manuales, las fijadas y las previas a restaurar no se borran solas).
pub const KEEP_AUTO: usize = 10;
/// Limite de tamano de `copia.json` al leer un `.zip` (8 MB).
const MAX_MANIFEST_BYTES: u64 = 8 * 1024 * 1024;
/// Limite maximo total descomprimido al restaurar una copia (2 GB) para frenar zip bombs.
pub const MAX_RESTORE_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// Limite maximo de entradas al restaurar una copia.
pub const MAX_RESTORE_ENTRIES: usize = 50_000;

struct TempDirGuard(PathBuf);
impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CopyKind {
    /// Al cerrar el juego.
    Auto,
    /// Pedida por el usuario.
    Manual,
    /// Lo que habia justo antes de restaurar otra copia.
    Antes,
}

impl CopyKind {
    fn suffix(self) -> &'static str {
        match self {
            CopyKind::Auto => "auto",
            CopyKind::Manual => "manual",
            CopyKind::Antes => "antes-de-restaurar",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct CopyFileMeta {
    pub size: u64,
    pub mtime_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CopyEntry {
    /// Ubicacion tal y como se detecto (puede tener comodines).
    pub path: String,
    pub kind: LocKind,
    /// Carpeta a la que son relativos sus archivos en el .zip.
    pub anchor: String,
    /// `Some(true)` si la ubicacion es una carpeta, `Some(false)` si es archivo o patron de archivos.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_dir: Option<bool>,
    /// Clave logica independiente del equipo (p. ej. `<base>/save`, `<steamUserdata>/<appid>/remote`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logical_key: Option<String>,
    /// Etiquetas de Ludusavi/motor (`save`, `config`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CopyManifest {
    pub version: u32,
    pub game_id: String,
    pub game_name: String,
    pub created_ms: i64,
    pub kind: CopyKind,
    pub fingerprint: String,
    pub entries: Vec<CopyEntry>,
    pub files: usize,
    pub bytes: u64,
    /// Huella basada unicamente en nombres y contenido SHA-256 (inmune a mtime/DOS/zonas horarias).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_fingerprint: Option<String>,
    /// Metadatos exactos en UTC y SHA-256 por cada entrada del `.zip`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub file_meta: BTreeMap<String, CopyFileMeta>,
    /// Metodo de compresion usado (`"deflate"` | `"zstd"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compression: Option<String>,
}

/// Una copia en disco, para la lista.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SaveCopy {
    pub file: String,
    pub created_ms: i64,
    pub kind: CopyKind,
    /// Tamano del .zip.
    pub size: u64,
    pub files: usize,
    /// Nota del usuario ("" = sin nota).
    pub note: String,
    /// Fijada: la poda no la borra.
    pub pinned: bool,
    /// Huella SHA-256 de contenido (inmune a mtime/DOS).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_fingerprint: Option<String>,
    /// Equipo de origen ("" = este equipo).
    pub source: String,
    /// Ultima vez que esta copia se aplico/restauro al juego (0 = nunca explicitamente).
    pub applied_ms: i64,
}

fn is_zero_i64(v: &i64) -> bool {
    *v == 0
}

/// Nota, fijado, origen y ultima aplicacion de una copia, tal y como se guardan en `copias.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct CopyMeta {
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub applied_ms: i64,
}
type MetaMap = BTreeMap<String, CopyMeta>;

fn meta_load(dir: &Path) -> MetaMap {
    fs::read_to_string(dir.join(META_FILE)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn meta_save(dir: &Path, m: &MetaMap) -> Result<()> {
    let part = dir.join(format!("{META_FILE}.part"));
    fs::write(&part, serde_json::to_vec_pretty(m)?)?;
    fs::rename(&part, dir.join(META_FILE))?;
    Ok(())
}

fn file_key(zip: &Path) -> String {
    zip.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Cambia la nota o el fijado de una copia (el que venga con valor).
pub fn set_meta(dir: &Path, zip: &Path, note: Option<&str>, pinned: Option<bool>) -> Result<()> {
    if zip.parent() != Some(dir) || !zip.is_file() {
        bail!("esa copia ya no existe");
    }
    let mut m = meta_load(dir);
    let e = m.entry(file_key(zip)).or_default();
    if let Some(n) = note {
        e.note = n.trim().to_string();
    }
    if let Some(p) = pinned {
        e.pinned = p;
    }
    if *e == CopyMeta::default() {
        m.remove(&file_key(zip));
    }
    meta_save(dir, &m)
}

/// Registra el equipo de origen de una copia en `copias.json`.
pub fn set_source(dir: &Path, zip: &Path, source: &str) -> Result<()> {
    if zip.parent() != Some(dir) || !zip.is_file() {
        bail!("esa copia ya no existe");
    }
    let mut m = meta_load(dir);
    let e = m.entry(file_key(zip)).or_default();
    e.source = source.trim().to_string();
    if *e == CopyMeta::default() {
        m.remove(&file_key(zip));
    }
    meta_save(dir, &m)
}

/// Registra que `zip` fue aplicada/restaurada al disco en `applied_ms`.
pub fn mark_applied(dir: &Path, zip: &Path, applied_ms: i64) -> Result<()> {
    if zip.parent() != Some(dir) || !zip.is_file() {
        bail!("esa copia ya no existe");
    }
    let mut m = meta_load(dir);
    let e = m.entry(file_key(zip)).or_default();
    e.applied_ms = applied_ms;
    meta_save(dir, &m)
}

fn legacy_source_from_note(note: &str) -> String {
    note.trim()
        .strip_prefix("Desde ")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .unwrap_or_default()
}

/// Borra una copia y sus datos. Solo archivos .zip de la carpeta del juego.
pub fn delete_copy(dir: &Path, zip: &Path) -> Result<()> {
    if zip.parent() != Some(dir) || !zip.extension().map(|x| x.eq_ignore_ascii_case("zip")).unwrap_or(false) {
        bail!("esa copia no es de este juego");
    }
    fs::remove_file(zip).with_context(|| format!("no se pudo borrar {}", zip.display()))?;
    let mut m = meta_load(dir);
    if m.remove(&file_key(zip)).is_some() {
        meta_save(dir, &m)?;
    }
    Ok(())
}

/// Carpeta de las copias de un juego: `<raiz>/<Nombre> [<final del id>]`.
pub fn game_dir(root: &Path, game_id: &str, game_name: &str) -> PathBuf {
    let tail: String = game_id.chars().rev().take(6).collect::<Vec<_>>().into_iter().rev().filter(|c| c.is_ascii_alphanumeric()).collect();
    root.join(format!("{} [{tail}]", crate::games::sanitize_folder_name(game_name)))
}

struct Item {
    abs: PathBuf,
    zip_name: String,
    size: u64,
    mtime: i64,
}

/// Opciones adicionales al crear una copia (exclusiones glob, compresion Zstd y metadatos de entorno para `logical_key`).
#[derive(Default)]
pub struct CopyOptions<'a> {
    pub exclusions: &'a [String],
    pub zstd: bool,
    pub env: Option<&'a SaveEnv>,
    pub game_dir: Option<&'a Path>,
}

/// Archivos de las ubicaciones y entradas para `copia.json`. Las claves de registro se exportan a `tmp`.
fn collect(locs: &[(String, LocKind)], tmp: &Path, opts: &CopyOptions<'_>) -> Result<(Vec<CopyEntry>, Vec<Item>)> {
    let mut entries = Vec::new();
    let mut items = Vec::new();
    for (path, kind) in locs {
        let i = entries.len();
        match kind {
            LocKind::Registry => {
                if !registry::exists(path) {
                    continue;
                }
                let f = tmp.join(format!("e{i}.reg"));
                registry::export(path, &f)?;
                let md = fs::metadata(&f)?;
                items.push(Item { abs: f, zip_name: format!("e{i}.reg"), size: md.len(), mtime: 0 });
                entries.push(CopyEntry {
                    path: path.clone(),
                    kind: *kind,
                    anchor: String::new(),
                    is_dir: None,
                    logical_key: None,
                    tags: Vec::new(),
                });
            }
            LocKind::Path => {
                let clean_path = strip_verbatim(Path::new(path)).to_string_lossy().into_owned();
                let matches = glob::expand(&clean_path, MATCH_CAP);
                if matches.is_empty() {
                    continue;
                }
                let has_magic = glob::has_magic(&clean_path);
                let is_dir_flag = !has_magic && Path::new(&clean_path).is_dir();
                let anchor = strip_verbatim(&anchor_of(&clean_path, is_dir_flag));
                let before = items.len();
                for m in matches {
                    if fs::symlink_metadata(&m).map(|md| md.file_type().is_symlink()).unwrap_or(false) {
                        continue;
                    }
                    let m_clean = strip_verbatim(&m);
                    for e in WalkDir::new(&m_clean)
                        .follow_links(false)
                        .into_iter()
                        .flatten()
                        .filter(|e| !e.file_type().is_symlink() && e.file_type().is_file())
                    {
                        let Ok(rel) = e.path().strip_prefix(&anchor) else { continue };
                        let rel = rel.to_string_lossy().replace('\\', "/");
                        if super::is_excluded_rel(&rel, opts.exclusions) {
                            continue;
                        }
                        let md = e.metadata()?;
                        items.push(Item {
                            abs: e.path().to_path_buf(),
                            zip_name: format!("e{i}/{rel}"),
                            size: md.len(),
                            mtime: crate::scan::mtime_ms(&md),
                        });
                    }
                }
                if items.len() > before {
                    let logical_key = opts
                        .env
                        .and_then(|e| super::logical_key_for(&anchor.to_string_lossy(), e, opts.game_dir));
                    entries.push(CopyEntry {
                        path: clean_path,
                        kind: *kind,
                        anchor: anchor.to_string_lossy().into_owned(),
                        is_dir: Some(is_dir_flag),
                        logical_key,
                        tags: Vec::new(),
                    });
                }
            }
        }
    }
    items.sort_by(|a, b| a.zip_name.cmp(&b.zip_name));
    items.dedup_by(|a, b| a.zip_name == b.zip_name);
    Ok((entries, items))
}

/// Carpeta fija de una ubicacion: hasta el primer comodin, la propia carpeta o la carpeta del archivo.
fn anchor_of(path: &str, is_dir: bool) -> PathBuf {
    if glob::has_magic(path) {
        literal_prefix(path)
    } else if is_dir {
        PathBuf::from(path)
    } else {
        Path::new(path).parent().map(Path::to_path_buf).unwrap_or_default()
    }
}

/// Fecha local de un archivo como fecha de entrada del .zip (None si no cabe en el formato).
fn zip_time(ms: i64) -> Option<zip::DateTime> {
    use chrono::{Datelike, TimeZone, Timelike};
    if ms <= 0 {
        return None;
    }
    let d = chrono::Local.timestamp_millis_opt(ms).single()?;
    zip::DateTime::from_date_and_time(u16::try_from(d.year()).ok()?, d.month() as u8, d.day() as u8, d.hour() as u8, d.minute() as u8, d.second() as u8).ok()
}

/// Fecha de una entrada del .zip en ms (0 si no tiene una real: las copias antiguas guardan 1980).
fn entry_ms(t: Option<zip::DateTime>) -> i64 {
    use chrono::TimeZone;
    let Some(t) = t.filter(|t| t.year() > 1980) else { return 0 };
    chrono::Local
        .with_ymd_and_hms(t.year() as i32, t.month() as u32, t.day() as u32, t.hour() as u32, t.minute() as u32, t.second() as u32)
        .single()
        .map(|d| d.timestamp_millis())
        .unwrap_or(0)
}

/// Huella del contenido: nombres, tamanos y fechas; las claves del registro, por su contenido.
fn fingerprint(items: &[Item]) -> Result<String> {
    let mut h = Sha256::new();
    for it in items {
        h.update(it.zip_name.as_bytes());
        h.update(it.size.to_le_bytes());
        if it.zip_name.ends_with(".reg") && !it.zip_name.contains('/') {
            h.update(fs::read(&it.abs)?);
        } else {
            h.update(it.mtime.to_le_bytes());
        }
    }
    Ok(format!("{:x}", h.finalize()))
}

fn sha256_file_hex(p: &Path) -> Result<String> {
    let mut f = File::open(p)?;
    let mut h = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(format!("{:x}", h.finalize()))
}

pub fn read_manifest(zip: &Path) -> Result<CopyManifest> {
    let mut z = zip::ZipArchive::new(File::open(zip).with_context(|| format!("abriendo {}", zip.display()))?).context("no es un .zip valido")?;
    let entry = z.by_name(COPY_JSON).context("no es una copia de partidas del visor")?;
    let mut buf = Vec::new();
    entry.take(MAX_MANIFEST_BYTES + 1).read_to_end(&mut buf)?;
    if buf.len() as u64 > MAX_MANIFEST_BYTES {
        bail!("copia.json supera el límite permitido ({MAX_MANIFEST_BYTES} bytes)");
    }
    serde_json::from_slice(&buf).context("copia.json no se entiende")
}

/// Huella (`fingerprint`) guardada en `copia.json`, si el `.zip` es una copia valida del visor.
pub fn fingerprint_of(zip: &Path) -> Option<String> {
    read_manifest(zip).ok().map(|m| m.fingerprint)
}

/// Huella por contenido (`contentFingerprint`) guardada en `copia.json`, si existe.
pub fn content_fingerprint_of(zip: &Path) -> Option<String> {
    read_manifest(zip).ok().and_then(|m| m.content_fingerprint)
}

/// Devuelve `(fingerprint, content_fingerprint)` de un `.zip` en una sola lectura.
pub fn manifest_fingerprints(zip: &Path) -> Option<(String, Option<String>)> {
    read_manifest(zip).ok().map(|m| (m.fingerprint, m.content_fingerprint))
}

/// Calcula la huella de contenido actual en disco de unas ubicaciones (sin escribir `.zip`).
pub fn current_content_fingerprint(locs: &[(String, LocKind)], tmp_root: &Path) -> Result<Option<String>> {
    current_content_fingerprint_with_exclusions(locs, tmp_root, &[])
}

/// Calcula la huella de contenido SHA-256 sobre una lista ya ordenada y deduplicada de `Item`.
fn compute_items_content_fingerprint(items: &[Item]) -> Result<String> {
    let mut ch = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    for it in items {
        let zname = it.zip_name.replace('\\', "/");
        if zname.ends_with(".reg") && !zname.contains('/') {
            let raw = fs::read(&it.abs)?;
            let norm = registry::normalize_reg_bytes(&raw);
            ch.update(zname.as_bytes());
            ch.update(&norm);
        } else {
            let mut f = File::open(&it.abs)?;
            let mut fh = Sha256::new();
            let mut written = 0u64;
            loop {
                let n = f.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                fh.update(&buf[..n]);
                written += n as u64;
            }
            let digest = fh.finalize();
            ch.update(zname.as_bytes());
            ch.update(written.to_le_bytes());
            ch.update(digest);
        }
    }
    Ok(format!("{:x}", ch.finalize()))
}

/// Como `current_content_fingerprint`, aplicando filtros de exclusion glob.
pub fn current_content_fingerprint_with_exclusions(
    locs: &[(String, LocKind)],
    tmp_root: &Path,
    exclusions: &[String],
) -> Result<Option<String>> {
    let tmp = tmp_root.join(format!(".tmp-fp-{}-{}", std::process::id(), TMP_SEQ.fetch_add(1, Ordering::Relaxed)));
    fs::create_dir_all(&tmp)?;
    let _guard = TempDirGuard(tmp.clone());
    let opts = CopyOptions { exclusions, zstd: false, env: None, game_dir: None };
    let (_, items) = collect(locs, &tmp, &opts)?;
    if items.is_empty() {
        return Ok(None);
    }
    Ok(Some(compute_items_content_fingerprint(&items)?))
}

/// Copias de la carpeta, la mas reciente primero.
pub fn list(dir: &Path) -> Vec<SaveCopy> {
    let Ok(rd) = fs::read_dir(dir) else { return Vec::new() };
    let meta = meta_load(dir);
    let mut v: Vec<SaveCopy> = rd
        .flatten()
        .filter(|e| e.path().extension().map(|x| x.eq_ignore_ascii_case("zip")).unwrap_or(false))
        .filter_map(|e| {
            let m = read_manifest(&e.path()).ok()?;
            let mt = meta.get(&file_key(&e.path())).cloned().unwrap_or_default();
            let source = if mt.source.is_empty() { legacy_source_from_note(&mt.note) } else { mt.source };
            Some(SaveCopy {
                file: e.path().to_string_lossy().into_owned(),
                created_ms: m.created_ms,
                kind: m.kind,
                size: e.metadata().map(|md| md.len()).unwrap_or(0),
                files: m.files,
                note: mt.note,
                pinned: mt.pinned,
                content_fingerprint: m.content_fingerprint,
                source,
                applied_ms: mt.applied_ms,
            })
        })
        .collect();
    v.sort_by(|a, b| b.created_ms.cmp(&a.created_ms).then(b.file.cmp(&a.file)));
    v
}

/// Busca una copia existente en `copies` que coincida por `content_fingerprint`.
/// Prefiere copias no-`Antes` y, entre ellas, la mas recientemente aplicada o creada.
pub fn find_copy_by_content_fp_in<'a>(copies: &'a [SaveCopy], content_fp: &str) -> Option<&'a SaveCopy> {
    if content_fp.trim().is_empty() {
        return None;
    }
    copies
        .iter()
        .filter(|c| c.content_fingerprint.as_deref() == Some(content_fp))
        .max_by_key(|c| (c.kind != CopyKind::Antes, c.applied_ms, c.created_ms))
}

/// Busca una copia existente en `dir` que coincida por `content_fingerprint`.
pub fn find_copy_by_content_fp(dir: &Path, content_fp: &str) -> Option<SaveCopy> {
    let copies = list(dir);
    find_copy_by_content_fp_in(&copies, content_fp).cloned()
}

/// Copia mas reciente segun creacion o ultima aplicacion (ignorando `Antes` salvo que se haya aplicado explicitamente).
pub fn latest_active_in(copies: &[SaveCopy]) -> Option<&SaveCopy> {
    copies
        .iter()
        .filter(|c| c.kind != CopyKind::Antes || c.applied_ms > 0)
        .max_by_key(|c| (c.created_ms.max(c.applied_ms), c.applied_ms, c.kind != CopyKind::Antes))
        .or_else(|| copies.first())
}

/// Copia activa actual: si se conoce el `content_fingerprint` en disco y coincide con una copia del historial,
/// devuelve esa; si no, la mas reciente por creacion o ultima aplicacion (sin elegir un `Antes` por error).
pub fn active_copy(dir: &Path, current_content_fp: Option<&str>) -> Option<SaveCopy> {
    let copies = list(dir);
    if let Some(cfp) = current_content_fp {
        if let Some(found) = find_copy_by_content_fp_in(&copies, cfp) {
            return Some(found.clone());
        }
    }
    latest_active_in(&copies).cloned()
}

/// Lo que se va a copiar.
pub struct CopyReq<'a> {
    pub dir: &'a Path,
    pub game_id: &'a str,
    pub game_name: &'a str,
    pub locs: &'a [(String, LocKind)],
    pub kind: CopyKind,
    pub now_ms: i64,
    /// Nombre del archivo segun la hora local (`AAAA-MM-DD_HHMMSS`).
    pub stamp: &'a str,
    /// No crear la copia si el contenido es igual al de la ultima.
    pub skip_if_same: bool,
}

/// Crea la copia (con compresion Zstd nivel 3 por defecto). `Ok(None)` si no hay nada que copiar o (con `skip_if_same`) nada cambio.
pub fn create(req: &CopyReq) -> Result<Option<SaveCopy>> {
    create_with_options(req, &CopyOptions { exclusions: &[], zstd: true, env: None, game_dir: None })
}

/// Crea la copia con opciones explicitas (exclusiones glob, Zstd/Deflate y entorno para `logical_key`).
pub fn create_with_options(req: &CopyReq, copy_opts: &CopyOptions<'_>) -> Result<Option<SaveCopy>> {
    fs::create_dir_all(req.dir).with_context(|| format!("creando {}", req.dir.display()))?;
    let tmp = req.dir.join(format!(".tmp-{}-{}", std::process::id(), req.now_ms));
    fs::create_dir_all(&tmp)?;
    let r = create_in(req, &tmp, copy_opts);
    let _ = fs::remove_dir_all(&tmp);
    r
}

fn create_in(req: &CopyReq, tmp: &Path, copy_opts: &CopyOptions<'_>) -> Result<Option<SaveCopy>> {
    let (entries, items) = collect(req.locs, tmp, copy_opts)?;
    if items.is_empty() {
        return Ok(None);
    }
    let fp = fingerprint(&items)?;
    if req.skip_if_same {
        let existing = list(req.dir);
        if !existing.is_empty() {
            let content_fp = compute_items_content_fingerprint(&items)?;
            let is_dup = if req.kind == CopyKind::Antes {
                existing.iter().any(|c| {
                    c.content_fingerprint.as_deref() == Some(content_fp.as_str())
                        || read_manifest(Path::new(&c.file)).map(|m| m.fingerprint == fp).unwrap_or(false)
                })
            } else {
                let ref_copies: Vec<&SaveCopy> = [latest_active_in(&existing), existing.first()]
                    .into_iter()
                    .flatten()
                    .collect();
                ref_copies.into_iter().any(|c| {
                    c.content_fingerprint.as_deref() == Some(content_fp.as_str())
                        || read_manifest(Path::new(&c.file)).map(|m| m.fingerprint == fp).unwrap_or(false)
                })
            };
            if is_dup {
                return Ok(None);
            }
        }
    }
    let mut name = format!("{}-{}.zip", req.stamp, req.kind.suffix());
    let mut n = 2;
    while req.dir.join(&name).exists() {
        name = format!("{}-{}-{n}.zip", req.stamp, req.kind.suffix());
        n += 1;
    }
    let dest = req.dir.join(&name);
    let part = req.dir.join(format!("{name}.part"));
    let files_count = items.iter().filter(|i| i.zip_name.contains('/')).count();
    let total_bytes: u64 = items.iter().map(|i| i.size).sum();
    let r = (|| -> Result<CopyManifest> {
        let mut z = zip::ZipWriter::new(File::create(&part)?);
        let (method, comp_label) = if copy_opts.zstd {
            (zip::CompressionMethod::Zstd, "zstd")
        } else {
            (zip::CompressionMethod::Deflated, "deflate")
        };
        let mut opts = zip::write::SimpleFileOptions::default()
            .compression_method(method)
            .large_file(true);
        if copy_opts.zstd {
            opts = opts.compression_level(Some(3));
        }
        let mut content_hasher = Sha256::new();
        let mut file_meta: BTreeMap<String, CopyFileMeta> = BTreeMap::new();
        let mut buf = [0u8; 64 * 1024];
        for it in &items {
            let zname = it.zip_name.replace('\\', "/");
            // La fecha del archivo original queda en el .zip (para compararla al restaurar en clientes antiguos).
            let o = match zip_time(it.mtime) {
                Some(t) => opts.last_modified_time(t),
                None => opts,
            };
            z.start_file(zname.as_str(), o)?;
            if zname.ends_with(".reg") && !zname.contains('/') {
                let raw = fs::read(&it.abs).with_context(|| format!("no se pudo leer {}", it.abs.display()))?;
                z.write_all(&raw)?;
                let norm = registry::normalize_reg_bytes(&raw);
                let digest = Sha256::digest(&norm);
                content_hasher.update(zname.as_bytes());
                content_hasher.update(&norm);
                file_meta.insert(
                    zname,
                    CopyFileMeta {
                        size: raw.len() as u64,
                        mtime_ms: it.mtime,
                        sha256: Some(format!("{digest:x}")),
                    },
                );
            } else {
                let mut f = File::open(&it.abs).with_context(|| format!("no se pudo leer {} (¿el juego sigue abierto?)", it.abs.display()))?;
                let mut fh = Sha256::new();
                let mut written = 0u64;
                loop {
                    let k = f.read(&mut buf)?;
                    if k == 0 {
                        break;
                    }
                    z.write_all(&buf[..k])?;
                    fh.update(&buf[..k]);
                    written += k as u64;
                }
                let digest = fh.finalize();
                content_hasher.update(zname.as_bytes());
                content_hasher.update(written.to_le_bytes());
                content_hasher.update(digest);
                file_meta.insert(
                    zname,
                    CopyFileMeta {
                        size: written,
                        mtime_ms: it.mtime,
                        sha256: Some(format!("{digest:x}")),
                    },
                );
            }
        }
        let man = CopyManifest {
            version: 1,
            game_id: req.game_id.into(),
            game_name: req.game_name.into(),
            created_ms: req.now_ms,
            kind: req.kind,
            fingerprint: fp,
            entries,
            files: files_count,
            bytes: total_bytes,
            content_fingerprint: Some(format!("{:x}", content_hasher.finalize())),
            file_meta,
            compression: Some(comp_label.into()),
        };
        z.start_file(COPY_JSON, opts)?;
        z.write_all(&serde_json::to_vec_pretty(&man)?)?;
        let mut out_file = z.finish()?;
        out_file.flush()?;
        drop(out_file);
        fs::rename(&part, &dest)?;
        Ok(man)
    })();
    let man = match r {
        Ok(m) => m,
        Err(e) => {
            let _ = fs::remove_file(&part);
            return Err(e);
        }
    };
    let size = fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
    Ok(Some(SaveCopy {
        file: dest.to_string_lossy().into_owned(),
        created_ms: man.created_ms,
        kind: man.kind,
        size,
        files: man.files,
        note: String::new(),
        pinned: false,
        content_fingerprint: man.content_fingerprint,
        source: String::new(),
        applied_ms: 0,
    }))
}

/// Borra las copias automaticas mas antiguas por encima de `keep` (las fijadas no cuentan ni se borran). Devuelve cuantas borro.
pub fn prune(dir: &Path, keep: usize) -> usize {
    list(dir).into_iter().filter(|c| c.kind == CopyKind::Auto && !c.pinned).skip(keep).filter(|c| fs::remove_file(&c.file).is_ok()).count()
}

/// Borra las copias `Antes` no fijadas mas antiguas por encima de `keep`. Devuelve cuantas borro.
pub fn prune_antes(dir: &Path, keep: usize) -> usize {
    list(dir).into_iter().filter(|c| c.kind == CopyKind::Antes && !c.pinned).skip(keep).filter(|c| fs::remove_file(&c.file).is_ok()).count()
}

/// Exporta una copia `.zip` garantizando compresion `Deflate` (compatible con el Explorador de Windows).
pub fn export_deflate(src_zip: &Path, dest_zip: &Path) -> Result<()> {
    let man = read_manifest(src_zip)?;
    if man.compression.as_deref() != Some("zstd") {
        fs::copy(src_zip, dest_zip)?;
        return Ok(());
    }
    let mut zin = zip::ZipArchive::new(File::open(src_zip)?)?;
    let part = dest_zip.with_extension("zip.part");
    let res = (|| -> Result<()> {
        let mut zout = zip::ZipWriter::new(File::create(&part)?);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .large_file(true);
        for k in 0..zin.len() {
            let mut f = zin.by_index(k)?;
            if f.is_dir() {
                continue;
            }
            let name = f.name().to_string();
            let o = match f.last_modified() {
                Some(t) => opts.last_modified_time(t),
                None => opts,
            };
            zout.start_file(name.as_str(), o)?;
            if name == COPY_JSON {
                let mut m2 = man.clone();
                m2.compression = Some("deflate".into());
                zout.write_all(&serde_json::to_vec_pretty(&m2)?)?;
            } else {
                io::copy(&mut f, &mut zout)?;
            }
        }
        let mut f = zout.finish()?;
        f.flush()?;
        drop(f);
        fs::rename(&part, dest_zip)?;
        Ok(())
    })();
    if res.is_err() {
        let _ = fs::remove_file(&part);
    }
    res
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RestoreReport {
    pub files: usize,
    pub registry: usize,
    /// Copia de lo que habia antes de restaurar (si habia algo).
    pub before: Option<SaveCopy>,
}

/// Comprueba que ni `anchor` ni ningun componente intermedio de `anchor/rel` existente en disco sea symlink/junction.
fn check_no_symlink_components(anchor: &Path, rel: &Path) -> Result<()> {
    if let Ok(md) = fs::symlink_metadata(anchor) {
        if md.file_type().is_symlink() {
            bail!("la carpeta destino es un enlace simbólico: {}", anchor.display());
        }
    }
    let mut cur = anchor.to_path_buf();
    for comp in rel.components() {
        cur.push(comp);
        if let Ok(md) = fs::symlink_metadata(&cur) {
            if md.file_type().is_symlink() {
                bail!("ruta destino atraviesa un enlace simbólico: {}", cur.display());
            }
        }
    }
    Ok(())
}

/// Copia desde `r` a `w` respetando el presupuesto `remaining` de bytes descomprimidos (proteccion contra zip bombs).
fn copy_limited(r: &mut impl Read, w: &mut impl Write, remaining: &mut u64) -> Result<u64> {
    let mut buf = [0u8; 64 * 1024];
    let mut written = 0u64;
    loop {
        let cap = (*remaining + 1).min(buf.len() as u64) as usize;
        if cap == 0 {
            bail!("la copia supera el límite de tamaño descomprimido permitido");
        }
        let n = r.read(&mut buf[..cap])?;
        if n == 0 {
            break;
        }
        if n as u64 > *remaining {
            bail!("la copia supera el límite de tamaño descomprimido permitido");
        }
        w.write_all(&buf[..n])?;
        *remaining -= n as u64;
        written += n as u64;
    }
    Ok(written)
}

/// Raices genericas del sistema/usuario donde nunca se deben borrar archivos sobrantes automaticamente.
const UNSAFE_CLEAN_NAMES: &[&str] = &[
    "users", "documents", "my games", "saved games", "roaming", "local", "locallow",
    "appdata", "programdata", "userdata", "common", "steamapps", "public", "desktop",
];

/// Devuelve `true` solo si es seguro limpiar archivos residuales dentro de `anchor` (no es raiz compartida).
pub fn is_safe_clean_anchor(anchor: &Path, env: Option<&SaveEnv>) -> bool {
    let clean = strip_verbatim(anchor);
    if !clean.is_absolute() || clean.parent().is_none() {
        return false;
    }
    let key = super::path_key(&clean.to_string_lossy());
    if key.is_empty() {
        return false;
    }
    if let Some(name) = clean.file_name().and_then(|n| n.to_str()) {
        let low = name.to_ascii_lowercase();
        if UNSAFE_CLEAN_NAMES.contains(&low.as_str()) {
            return false;
        }
    }
    if let Some(e) = env {
        let mut forbidden: Vec<PathBuf> = vec![
            e.home.clone(),
            e.documents.clone(),
            e.appdata.clone(),
            e.local_appdata.clone(),
            e.local_low.clone(),
            e.public.clone(),
            e.public_documents.clone(),
            e.saved_games.clone(),
            e.documents.join("My Games"),
            e.program_data.clone(),
            e.win_dir.clone(),
        ];
        if let Some(st) = e.steam.as_ref() {
            forbidden.push(st.clone());
            forbidden.push(st.join("userdata"));
            forbidden.push(st.join("steamapps"));
            forbidden.push(st.join("steamapps").join("common"));
        }
        for f in forbidden {
            if !f.as_os_str().is_empty() && super::path_key(&f.to_string_lossy()) == key {
                return false;
            }
        }
    }
    true
}

/// Si se restaura una base SQLite (`*.db`, `*.sqlite`, `*.sqlite3`), elimina sidecars (`-wal`, `-shm`, `-journal`)
/// que no vinieran en la copia para evitar corrupcion WAL.
fn clean_sqlite_sidecars(dest: &Path, restored_set: &HashSet<String>) {
    let Some(ext) = dest.extension().and_then(|e| e.to_str()) else { return };
    if !(ext.eq_ignore_ascii_case("db") || ext.eq_ignore_ascii_case("sqlite") || ext.eq_ignore_ascii_case("sqlite3")) {
        return;
    }
    let base = dest.to_string_lossy();
    for suffix in ["-wal", "-shm", "-journal"] {
        let sidecar = PathBuf::from(format!("{base}{suffix}"));
        if sidecar.is_file() && !restored_set.contains(&super::path_key(&sidecar.to_string_lossy())) {
            let _ = fs::remove_file(&sidecar);
        }
    }
}

/// Restaura `zip` en sus ubicaciones originales: primero guarda en `dir` una copia de lo que hay ahora y despues
/// sobrescribe (los archivos que no estan en la copia no se borran).
pub fn restore(zip: &Path, dir: &Path, now_ms: i64, stamp: &str) -> Result<RestoreReport> {
    restore_some(zip, dir, now_ms, stamp, None, None, false, None, true)
}

/// Como `restore`, permitiendo limpiar archivos nuevos no presentes en la copia (`clean_new`) en anclas seguras.
pub fn restore_with_options(
    zip: &Path,
    dir: &Path,
    now_ms: i64,
    stamp: &str,
    clean_new: bool,
    env: Option<&SaveEnv>,
) -> Result<RestoreReport> {
    restore_some(zip, dir, now_ms, stamp, None, None, clean_new, env, true)
}

/// Como `restore`, pero solo un archivo de la copia (`only` = su nombre en el .zip, como `e0/slot1.sav`). Tambien
/// se guarda antes lo que hay.
pub fn restore_one(zip: &Path, dir: &Path, now_ms: i64, stamp: &str, only: &str) -> Result<RestoreReport> {
    restore_some(zip, dir, now_ms, stamp, Some(only), None, false, None, true)
}

/// Ubicaciones de aqui y, para cada ubicacion de la copia, la carpeta de aqui donde va (None = no se restaura).
type Remap<'a> = (&'a [(String, LocKind)], &'a [Option<String>]);

struct StagedFile {
    entry_idx: usize,
    staged: PathBuf,
    dest: PathBuf,
}

struct StagedReg {
    staged: PathBuf,
    expected_key: String,
}

fn restore_some(
    zip: &Path,
    dir: &Path,
    now_ms: i64,
    stamp: &str,
    only: Option<&str>,
    remap: Option<Remap>,
    clean_new: bool,
    env: Option<&SaveEnv>,
    allow_rollback: bool,
) -> Result<RestoreReport> {
    let man = read_manifest(zip)?;
    let (locs, anchors): (Vec<(String, LocKind)>, Vec<Option<String>>) = match remap {
        Some((l, a)) => {
            // Copia de seguridad de cada destino efectivo que se va a sobrescribir (sin dejar ninguno fuera).
            let mut backup_locs: Vec<(String, LocKind)> = Vec::new();
            let mut seen_keys: HashSet<String> = HashSet::new();
            for (e, anchor) in man.entries.iter().zip(a.iter()) {
                let Some(anc) = anchor else { continue };
                let (p, k) = match e.kind {
                    LocKind::Registry => (e.path.clone(), LocKind::Registry),
                    LocKind::Path if !anc.is_empty() => (anc.clone(), LocKind::Path),
                    LocKind::Path => continue,
                };
                if seen_keys.insert(format!("{}:{}", k.as_str(), super::path_key(&p))) {
                    backup_locs.push((p, k));
                }
            }
            if backup_locs.is_empty() {
                backup_locs = l.to_vec();
            }
            (backup_locs, a.to_vec())
        }
        None => (
            man.entries.iter().map(|e| (e.path.clone(), e.kind)).collect(),
            man.entries.iter().map(|e| Some(e.anchor.clone())).collect(),
        ),
    };
    for (e, a) in man.entries.iter().zip(&anchors) {
        if let (LocKind::Path, Some(a)) = (e.kind, a) {
            if !Path::new(a).is_absolute() {
                bail!("la copia tiene una ruta no valida: {a}");
            }
        }
    }

    let mut z = zip::ZipArchive::new(File::open(zip)?)?;
    if z.len() > MAX_RESTORE_ENTRIES {
        bail!("la copia contiene demasiadas entradas ({} > {MAX_RESTORE_ENTRIES})", z.len());
    }
    if let Some(o) = only {
        if z.by_name(o).is_err() {
            bail!("ese archivo no está en la copia");
        }
    }

    // Paso 1 y 2: Validar todas las entradas y extraerlas primero a staging con limite real de bytes.
    fs::create_dir_all(dir)?;
    let stage = dir.join(format!(
        ".restore-stage-{}-{now_ms}-{}",
        std::process::id(),
        TMP_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&stage)?;
    let _stage_guard = TempDirGuard(stage.clone());

    let mut remaining = MAX_RESTORE_BYTES;
    let mut staged_files: Vec<StagedFile> = Vec::new();
    let mut staged_regs: Vec<StagedReg> = Vec::new();
    let mut restored_keys: HashSet<String> = HashSet::new();

    for k in 0..z.len() {
        let mut f = z.by_index(k)?;
        if f.is_dir() {
            continue;
        }
        let name = f.name().to_string();
        if name == COPY_JSON || only.map(|o| o != name).unwrap_or(false) {
            continue;
        }
        let (head, rest) = name.split_once('/').unwrap_or((name.as_str(), ""));
        if rest.is_empty() {
            let Some(i) = head.strip_prefix('e').and_then(|s| s.strip_suffix(".reg")).and_then(|s| s.parse::<usize>().ok()) else {
                continue;
            };
            let Some(entry) = man.entries.get(i).filter(|e| e.kind == LocKind::Registry) else {
                continue;
            };
            if anchors.get(i).and_then(|a| a.as_ref()).is_none() {
                continue;
            }
            let p = stage.join(format!("e{i}.reg"));
            let mut out = File::create(&p)?;
            copy_limited(&mut f, &mut out, &mut remaining)?;
            drop(out);
            let reg_bytes = fs::read(&p)?;
            registry::validate_reg_file(&reg_bytes, &entry.path)?;
            staged_regs.push(StagedReg { staged: p, expected_key: entry.path.clone() });
            continue;
        }
        let Some(i) = head.strip_prefix('e').and_then(|s| s.parse::<usize>().ok()) else {
            continue;
        };
        if man.entries.get(i).map(|e| e.kind) != Some(LocKind::Path) {
            continue;
        }
        let Some(anchor) = anchors.get(i).cloned().flatten() else {
            continue;
        };
        let Some(rel) = safe_rel(rest) else {
            bail!("la copia tiene una ruta no valida: {name}");
        };
        let anchor_path = strip_verbatim(Path::new(&anchor));
        check_no_symlink_components(&anchor_path, &rel)?;
        let dest = anchor_path.join(&rel);
        let staged = stage.join(format!("e{i}")).join(&rel);
        if let Some(parent) = staged.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out = File::create(&staged)?;
        copy_limited(&mut f, &mut out, &mut remaining)?;
        restored_keys.insert(super::path_key(&dest.to_string_lossy()));
        staged_files.push(StagedFile { entry_idx: i, staged, dest });
    }

    // Paso 3: Crear copia Antes justo antes de tocar cualquier destino (si no es un rollback).
    // Si el contenido actual en disco ya existe identico en el historial de `dir`, no duplicamos
    // una copia `Antes`: reutilizamos esa copia existente como respaldo de rollback.
    let (before, rollback_zip, rollback_needs_remap) = if allow_rollback {
        let cur_cfp = current_content_fingerprint(&locs, &stage).ok().flatten();
        let existing_same = cur_cfp.as_deref().and_then(|cfp| find_copy_by_content_fp(dir, cfp));
        if let Some(ex) = existing_same {
            (None, Some(PathBuf::from(ex.file)), remap.is_some())
        } else {
            let b = create(&CopyReq {
                dir,
                game_id: &man.game_id,
                game_name: &man.game_name,
                locs: &locs,
                kind: CopyKind::Antes,
                now_ms,
                stamp,
                skip_if_same: true,
            })?;
            let rb = b.as_ref().map(|c| PathBuf::from(&c.file));
            (b, rb, false)
        }
    } else {
        (None, None, false)
    };

    // Paso 4: Aplicar desde staging al destino. Si falla, hacer rollback desde `Antes` (o copia existente).
    let mut rep = RestoreReport { files: 0, registry: 0, before };
    let apply_res: Result<()> = (|| {
        for sf in &staged_files {
            if let Some(p) = sf.dest.parent() {
                fs::create_dir_all(p).with_context(|| format!("creando {}", p.display()))?;
            }
            if let Ok(md) = fs::symlink_metadata(&sf.dest) {
                if md.file_type().is_symlink() {
                    bail!("destino es un enlace simbólico: {}", sf.dest.display());
                }
            }
            fs::copy(&sf.staged, &sf.dest)
                .with_context(|| format!("no se pudo escribir {} (¿el juego sigue abierto?)", sf.dest.display()))?;
            clean_sqlite_sidecars(&sf.dest, &restored_keys);
            rep.files += 1;
        }
        for sr in &staged_regs {
            registry::import_validated(&sr.staged, &sr.expected_key)?;
            rep.registry += 1;
        }
        // Limpieza opcional de archivos residuales (newNow) solo en carpetas dedicadas y seguras.
        if clean_new && only.is_none() {
            let touched_entries: HashSet<usize> = staged_files.iter().map(|sf| sf.entry_idx).collect();
            for (i, e) in man.entries.iter().enumerate() {
                if e.kind != LocKind::Path || !touched_entries.contains(&i) {
                    continue;
                }
                if e.is_dir != Some(true) || glob::has_magic(&e.path) {
                    continue;
                }
                let Some(anchor) = anchors.get(i).and_then(|a| a.as_deref()) else { continue };
                let anchor_path = strip_verbatim(Path::new(anchor));
                if !is_safe_clean_anchor(&anchor_path, env) || !anchor_path.is_dir() {
                    continue;
                }
                for w in WalkDir::new(&anchor_path)
                    .follow_links(false)
                    .into_iter()
                    .flatten()
                    .filter(|w| !w.file_type().is_symlink() && w.file_type().is_file())
                {
                    let key = super::path_key(&w.path().to_string_lossy());
                    if !restored_keys.contains(&key) {
                        let _ = fs::remove_file(w.path());
                    }
                }
            }
        }
        Ok(())
    })();

    if let Err(err) = apply_res {
        if allow_rollback {
            if let Some(ref rb_path) = rollback_zip {
                if rollback_needs_remap {
                    if let Some((here_locs, _)) = remap {
                        if let Ok(rb_man) = read_manifest(rb_path) {
                            let rb_anchors = self::remap(&rb_man, here_locs, env, None);
                            let _ = restore_some(rb_path, dir, now_ms, stamp, None, Some((here_locs, &rb_anchors)), false, env, false);
                        }
                    }
                } else {
                    let _ = restore_some(rb_path, dir, now_ms, stamp, None, None, false, env, false);
                }
            }
        }
        return Err(err);
    }

    if allow_rollback && only.is_none() && zip.parent() == Some(dir) {
        let _ = mark_applied(dir, zip, now_ms);
    }

    Ok(rep)
}

/* ---------------------------- Copias de otro equipo ---------------------------- */
//
// Una copia hecha en otro PC guarda las carpetas de ese PC (otro usuario, otra unidad, otra carpeta del juego). Al
// importarla, cada ubicacion de la copia se lleva a la ubicacion de aqui del mismo juego cuya carpeta acaba igual
// (`…\AppData\Roaming\RenPy\Juego-123`, `…\Juego\game\saves`).

/// A donde va una ubicacion de la copia.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ImportLoc {
    /// Carpeta en el equipo donde se hizo la copia.
    pub from: String,
    /// Carpeta de aqui (None si no hay coincidencia de carpeta o si es una clave del registro).
    pub to: Option<String>,
    pub kind: LocKind,
    pub files: usize,
    /// Si esta ubicacion se restauraria (en el registro, solo si la clave esta en `here`).
    #[serde(default)]
    pub mapped: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ImportPlan {
    pub game_id: String,
    pub game_name: String,
    pub created_ms: i64,
    pub locs: Vec<ImportLoc>,
    /// Archivo mas reciente de la copia y de lo que hay aqui y se sobrescribiria (0 = ninguno).
    pub newest_copy_ms: i64,
    pub newest_local_ms: i64,
    /// Lo de aqui es mas reciente que la copia.
    pub local_newer: bool,
    /// Archivos que se restaurarian.
    pub files: usize,
}

/// Componentes de una ruta para compararlas sin importar mayusculas ni barras.
fn parts(p: &str) -> Vec<String> {
    p.replace('\\', "/").split('/').filter(|c| !c.is_empty()).map(|c| c.to_lowercase()).collect()
}

/// Cuantos componentes finales tienen en comun.
fn common_tail(a: &[String], b: &[String]) -> usize {
    a.iter().rev().zip(b.iter().rev()).take_while(|(x, y)| x == y).count()
}

/// Nombres de carpeta demasiado genericos para emparejarlos por si solos (hacen falta >= 2 componentes).
const GENERIC_TAIL_DIRS: &[&str] = &[
    "save", "saves", "savedata", "save_data", "savegame", "savegames", "saved games",
    "userdata", "userdata_save", "config", "configs", "profile", "profiles",
    "data", "default", "local storage", "indexeddb", "remote", "win64", "game", "www", "saved",
];

/// Si una ruta que quiza aun no existe parece carpeta (no un archivo con extension tipica).
fn is_likely_dir(p: &str) -> bool {
    let pp = Path::new(p);
    if pp.is_dir() {
        return true;
    }
    if pp.is_file() {
        return false;
    }
    let Some(name) = pp.file_name().and_then(|n| n.to_str()) else { return true };
    if name.contains(' ') {
        return true;
    }
    match pp.extension().and_then(|e| e.to_str()) {
        None => true,
        Some(ext) => ext.is_empty() || ext.len() > 8 || ext.chars().all(|c| c.is_ascii_digit()) || !ext.chars().all(|c| c.is_ascii_alphanumeric()),
    }
}

/// Normaliza una clave de registro para compararlas sin importar mayusculas ni barra final.
fn reg_key(p: &str) -> String {
    p.replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

/// Ultimo componente de un patron (p. ej. `save*.rvdata2`), en minusculas.
fn pattern_tail(p: &str) -> String {
    p.replace('\\', "/").rsplit('/').next().unwrap_or("").to_lowercase()
}

/// Carpeta de aqui para cada ubicacion de la copia (`Some("")` en las del registro que tambien esten en `here`).
fn remap(man: &CopyManifest, here: &[(String, LocKind)], env: Option<&SaveEnv>, game_dir: Option<&Path>) -> Vec<Option<String>> {
    let here_regs: HashSet<String> = here.iter().filter(|(_, k)| *k == LocKind::Registry).map(|(p, _)| reg_key(p)).collect();
    let here_paths: Vec<(usize, String, String)> = here
        .iter()
        .enumerate()
        .filter(|(_, (_, k))| *k == LocKind::Path)
        .map(|(i, (p, _))| {
            let clean = strip_verbatim(Path::new(p)).to_string_lossy().into_owned();
            let tail = pattern_tail(&clean);
            (i, clean, tail)
        })
        .collect();
    let mut used = HashSet::new();
    man.entries
        .iter()
        .map(|e| match e.kind {
            LocKind::Registry => here_regs.contains(&reg_key(&e.path)).then(String::new),
            LocKind::Path => {
                let src = parts(&strip_verbatim(Path::new(&e.anchor)).to_string_lossy());
                let e_has_magic = glob::has_magic(&e.path);
                let e_tail = pattern_tail(&e.path);
                let e_lkey = e.logical_key.as_deref().map(|s| s.to_ascii_lowercase());
                let best = here_paths
                    .iter()
                    .filter(|(i, _, _)| !used.contains(i))
                    .filter_map(|(i, hp, h_tail)| {
                        // Si la copia sabe que la entrada es un archivo (`is_dir == Some(false)` sin glob) y el
                        // candidato local tiene el mismo nombre (p. ej. `persistent` sin extension que aun no existe),
                        // tratar el candidato como archivo y no como directorio.
                        let cand_is_dir = match e.is_dir {
                            Some(false) if !e_has_magic && !glob::has_magic(hp) && !Path::new(hp).is_dir() && !e_tail.is_empty() && e_tail == *h_tail => {
                                false
                            }
                            Some(b) if !e_has_magic && !glob::has_magic(hp) && !Path::new(hp).exists() => b,
                            _ => is_likely_dir(hp),
                        };
                        let a = anchor_of(hp, cand_is_dir).to_string_lossy().into_owned();
                        // Prioridad alta: coincidencia exacta de `logical_key` (ej. `<base>/save` o `<steamUserdata>/<appid>/remote`).
                        if let (Some(ref want_lk), Some(ev)) = (&e_lkey, env) {
                            if let Some(cand_lk) = super::logical_key_for(&a, ev, game_dir) {
                                if cand_lk.eq_ignore_ascii_case(want_lk) {
                                    return Some((1000, *i, a));
                                }
                            }
                        }
                        let p = parts(&a);
                        let n = common_tail(&src, &p);
                        let valid_tail = if src == p || n >= 2 {
                            true
                        } else if n == 1 {
                            src.last().is_some_and(|last| !GENERIC_TAIL_DIRS.contains(&last.as_str()))
                        } else {
                            false
                        };
                        if valid_tail {
                            return Some((n * 10 + usize::from(src == p), *i, a));
                        }
                        // Archivos sueltos con comodin en la raiz del juego (p. ej. `Save*.rvdata2`).
                        if e_has_magic && !e_tail.is_empty() && e_tail == *h_tail {
                            return Some((1, *i, a));
                        }
                        None
                    })
                    .max_by_key(|(score, _, _)| *score);
                match best {
                    Some((_, i, a)) => {
                        used.insert(i);
                        Some(a)
                    }
                    None => None,
                }
            }
        })
        .collect()
}

/// Indice de ubicacion de una entrada del .zip (`e3/slot.sav`, `e1.reg`) y su ruta relativa ("" en el registro).
fn entry_loc(name: &str) -> Option<(usize, &str)> {
    let (head, rest) = name.split_once('/').unwrap_or((name, ""));
    let n = if rest.is_empty() { head.strip_prefix('e')?.strip_suffix(".reg")? } else { head.strip_prefix('e')? };
    Some((n.parse().ok()?, rest))
}

/// Lo que haria importar `zip` aqui, con las ubicaciones de este juego en este equipo (`here`).
pub fn plan_import(zip: &Path, here: &[(String, LocKind)]) -> Result<ImportPlan> {
    plan_import_with_env(zip, here, None, None)
}

/// Como `plan_import`, usando `env` y `game_dir` para resolver coincidencias por `logical_key`.
pub fn plan_import_with_env(
    zip: &Path,
    here: &[(String, LocKind)],
    env: Option<&SaveEnv>,
    game_dir: Option<&Path>,
) -> Result<ImportPlan> {
    let man = read_manifest(zip)?;
    let anchors = remap(&man, here, env, game_dir);
    let mut z = zip::ZipArchive::new(File::open(zip)?)?;
    if z.len() > MAX_RESTORE_ENTRIES {
        bail!("la copia contiene demasiadas entradas ({} > {MAX_RESTORE_ENTRIES})", z.len());
    }
    let mut counts = vec![0usize; man.entries.len()];
    let (mut newest_copy, mut newest_local) = (0i64, 0i64);
    for k in 0..z.len() {
        let f = z.by_index(k)?;
        if f.is_dir() || f.name() == COPY_JSON {
            continue;
        }
        let zname = f.name().to_string();
        let Some((i, rest)) = entry_loc(&zname).filter(|(i, _)| *i < counts.len()) else { continue };
        counts[i] += 1;
        let meta = man.file_meta.get(&zname);
        let copy_ms = meta
            .map(|m| m.mtime_ms)
            .filter(|&ms| ms > 0)
            .unwrap_or_else(|| entry_ms(f.last_modified()));
        newest_copy = newest_copy.max(copy_ms);
        // Lo mas reciente de aqui: solo los archivos que la copia sobrescribiria y cuyo contenido difiera.
        if let (Some(Some(a)), Some(rel)) = (anchors.get(i), safe_rel(rest)) {
            if !a.is_empty() {
                let local_path = Path::new(a).join(rel);
                if let Ok(md) = fs::metadata(&local_path) {
                    let same_sha = meta
                        .and_then(|m| {
                            if md.len() == m.size {
                                m.sha256.as_deref()
                            } else {
                                None
                            }
                        })
                        .is_some_and(|expected| sha256_file_hex(&local_path).ok().as_deref() == Some(expected));
                    if !same_sha {
                        newest_local = newest_local.max(crate::scan::mtime_ms(&md));
                    }
                }
            }
        }
    }
    let locs: Vec<ImportLoc> = man
        .entries
        .iter()
        .zip(&anchors)
        .zip(&counts)
        .map(|((e, a), n)| ImportLoc {
            from: e.anchor.clone(),
            to: a.clone().filter(|a| !a.is_empty()),
            kind: e.kind,
            files: *n,
            mapped: a.is_some(),
        })
        .collect();
    let files = locs.iter().filter(|l| l.mapped).map(|l| l.files).sum();
    Ok(ImportPlan {
        game_id: man.game_id,
        game_name: man.game_name,
        created_ms: man.created_ms,
        locs,
        newest_copy_ms: newest_copy,
        newest_local_ms: newest_local,
        // Dos segundos de margen para copias antiguas con fechas DOS.
        local_newer: newest_copy > 0 && newest_local > newest_copy + 2000,
        files,
    })
}

/// Restaura aqui una copia de otro equipo: antes guarda en `dir` lo que hay en las ubicaciones de aqui.
pub fn restore_import(zip: &Path, dir: &Path, here: &[(String, LocKind)], now_ms: i64, stamp: &str) -> Result<RestoreReport> {
    restore_import_with_options(zip, dir, here, now_ms, stamp, true, None)
}

/// Como `restore_import`, con control explicito de limpieza de archivos nuevos y entorno conocido.
pub fn restore_import_with_options(
    zip: &Path,
    dir: &Path,
    here: &[(String, LocKind)],
    now_ms: i64,
    stamp: &str,
    clean_new: bool,
    env: Option<&SaveEnv>,
) -> Result<RestoreReport> {
    restore_import_with_env(zip, dir, here, now_ms, stamp, clean_new, env, None)
}

/// Como `restore_import_with_options`, pasando ademas `game_dir` para emparejar por `logical_key`.
pub fn restore_import_with_env(
    zip: &Path,
    dir: &Path,
    here: &[(String, LocKind)],
    now_ms: i64,
    stamp: &str,
    clean_new: bool,
    env: Option<&SaveEnv>,
    game_dir: Option<&Path>,
) -> Result<RestoreReport> {
    let man = read_manifest(zip)?;
    let anchors = remap(&man, here, env, game_dir);
    if !anchors.iter().any(Option::is_some) {
        bail!("ninguna ubicacion de la copia casa con las de este juego en este equipo");
    }
    restore_some(zip, dir, now_ms, stamp, None, Some((here, &anchors)), clean_new, env, true)
}

/// Estado de un archivo de la copia frente a lo que hay ahora.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum FileState {
    Same,
    Changed,
    /// Esta en la copia y ahora no existe.
    OnlyCopy,
    /// Existe ahora y no esta en la copia.
    NewNow,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CopyFile {
    /// Nombre dentro del .zip (`e0/slot1.sav`, `e1.reg`): identifica el archivo para restaurarlo.
    pub entry: String,
    /// Ubicacion (indice en `CopyFiles::locs`).
    pub loc: usize,
    /// Ruta relativa a la ubicacion.
    pub name: String,
    /// Tamano y fecha en la copia (0 = no estan).
    pub size: u64,
    pub copy_ms: i64,
    /// Tamano y fecha ahora (0 = no existe).
    pub now_size: u64,
    pub now_ms: i64,
    pub state: FileState,
    pub registry: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CopyLoc {
    pub path: String,
    pub kind: LocKind,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CopyFiles {
    pub locs: Vec<CopyLoc>,
    pub files: Vec<CopyFile>,
}

/// Lee hasta llenar `buf` o hasta el final. Devuelve los bytes leidos.
fn fill(r: &mut impl Read, buf: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match r.read(&mut buf[n..])? {
            0 => break,
            k => n += k,
        }
    }
    Ok(n)
}

/// ¿El contenido de `a` es igual al del archivo `p`?
fn same_content(a: &mut impl Read, p: &Path) -> bool {
    let Ok(mut b) = File::open(p) else { return false };
    let (mut x, mut y) = (vec![0u8; 64 * 1024], vec![0u8; 64 * 1024]);
    loop {
        let (Ok(n), Ok(m)) = (fill(a, &mut x), fill(&mut b, &mut y)) else { return false };
        if n != m || x[..n] != y[..m] {
            return false;
        }
        if n == 0 {
            return true;
        }
    }
}

/// Archivos que hay ahora en una ubicacion de la copia: (ruta relativa al ancla, tamano, fecha).
fn current_files(e: &CopyEntry, exclusions: &[String]) -> Vec<(String, u64, i64)> {
    let mut out = Vec::new();
    let anchor = strip_verbatim(Path::new(&e.anchor));
    for m in glob::expand(&e.path, MATCH_CAP) {
        if fs::symlink_metadata(&m).map(|md| md.file_type().is_symlink()).unwrap_or(false) {
            continue;
        }
        let m_clean = strip_verbatim(&m);
        for w in WalkDir::new(&m_clean)
            .follow_links(false)
            .into_iter()
            .flatten()
            .filter(|w| !w.file_type().is_symlink() && w.file_type().is_file())
        {
            let Ok(rel) = w.path().strip_prefix(&anchor) else { continue };
            let rel = rel.to_string_lossy().replace('\\', "/");
            if super::is_excluded_rel(&rel, exclusions) {
                continue;
            }
            let Ok(md) = w.metadata() else { continue };
            out.push((rel, md.len(), crate::scan::mtime_ms(&md)));
        }
    }
    out
}

/// Compara los archivos de una copia con los de ahora: tamano y, si coincide, contenido.
pub fn compare(zip: &Path) -> Result<CopyFiles> {
    compare_with_exclusions(zip, &[])
}

/// Como `compare`, omitiendo archivos locales que coincidan con `exclusions`.
pub fn compare_with_exclusions(zip: &Path, exclusions: &[String]) -> Result<CopyFiles> {
    let man = read_manifest(zip)?;
    let mut z = zip::ZipArchive::new(File::open(zip)?)?;
    if z.len() > MAX_RESTORE_ENTRIES {
        bail!("la copia contiene demasiadas entradas ({} > {MAX_RESTORE_ENTRIES})", z.len());
    }
    let tmp = zip.parent().unwrap_or(Path::new(".")).join(format!(".tmp-comparar-{}-{}", std::process::id(), TMP_SEQ.fetch_add(1, Ordering::Relaxed)));
    let mut files: Vec<CopyFile> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let r = (|| -> Result<()> {
        for k in 0..z.len() {
            let mut f = z.by_index(k)?;
            if f.is_dir() || f.name() == COPY_JSON {
                continue;
            }
            let entry = f.name().to_string();
            let (head, rest) = entry.split_once('/').unwrap_or((entry.as_str(), ""));
            let meta = man.file_meta.get(&entry);
            let size = meta.map(|m| m.size).unwrap_or_else(|| f.size());
            let copy_ms = meta
                .map(|m| m.mtime_ms)
                .filter(|&ms| ms > 0)
                .unwrap_or_else(|| entry_ms(f.last_modified()));
            if rest.is_empty() {
                // Clave del registro: se exporta la de ahora y se compara el texto.
                let Some(i) = head.strip_prefix('e').and_then(|s| s.strip_suffix(".reg")).and_then(|s| s.parse::<usize>().ok()) else { continue };
                let Some(e) = man.entries.get(i).filter(|e| e.kind == LocKind::Registry) else { continue };
                let state = if !registry::exists(&e.path) {
                    FileState::OnlyCopy
                } else {
                    fs::create_dir_all(&tmp)?;
                    let p = tmp.join(&entry);
                    if registry::export(&e.path, &p).is_ok() && same_content(&mut f, &p) {
                        FileState::Same
                    } else {
                        FileState::Changed
                    }
                };
                let now_size = fs::metadata(tmp.join(&entry)).map(|m| m.len()).unwrap_or(0);
                files.push(CopyFile { entry, loc: i, name: "Clave del registro".into(), size, copy_ms, now_size, now_ms: 0, state, registry: true });
                continue;
            }
            let Some(i) = head.strip_prefix('e').and_then(|s| s.parse::<usize>().ok()) else { continue };
            let Some(e) = man.entries.get(i).filter(|e| e.kind == LocKind::Path) else { continue };
            let Some(rel) = safe_rel(rest) else { continue };
            let p = Path::new(&e.anchor).join(rel);
            let (state, now_size, now_ms) = match fs::metadata(&p) {
                Ok(md) if md.is_file() => {
                    let is_same = if md.len() != size {
                        false
                    } else if let Some(expected_sha) = meta.and_then(|m| m.sha256.as_deref()) {
                        sha256_file_hex(&p).ok().as_deref() == Some(expected_sha)
                    } else {
                        same_content(&mut f, &p)
                    };
                    let st = if is_same { FileState::Same } else { FileState::Changed };
                    (st, md.len(), crate::scan::mtime_ms(&md))
                }
                _ => (FileState::OnlyCopy, 0, 0),
            };
            seen.insert(entry.clone());
            let name = rest.to_string();
            files.push(CopyFile { entry, loc: i, name, size, copy_ms, now_size, now_ms, state, registry: false });
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(&tmp);
    r?;
    // Lo que hay ahora en esas ubicaciones y la copia no tiene.
    for (i, e) in man.entries.iter().enumerate().filter(|(_, e)| e.kind == LocKind::Path) {
        for (rel, sz, ms) in current_files(e, exclusions) {
            let entry = format!("e{i}/{rel}");
            if !seen.contains(&entry) {
                files.push(CopyFile { entry, loc: i, name: rel, size: 0, copy_ms: 0, now_size: sz, now_ms: ms, state: FileState::NewNow, registry: false });
            }
        }
    }
    files.sort_by(|a, b| a.loc.cmp(&b.loc).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Ok(CopyFiles { locs: man.entries.iter().map(|e| CopyLoc { path: e.path.clone(), kind: e.kind }).collect(), files })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(p: &Path, s: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, s).unwrap();
    }

    fn req<'a>(dir: &'a Path, locs: &'a [(String, LocKind)], kind: CopyKind, now: i64, stamp: &'a str, skip: bool) -> CopyReq<'a> {
        CopyReq { dir, game_id: "manual:abc123", game_name: "Mi: Juego", locs, kind, now_ms: now, stamp, skip_if_same: skip }
    }

    #[test]
    fn create_skip_list_prune_and_restore() {
        let d = tempfile::tempdir().unwrap();
        let game = d.path().join("juego");
        put(&game.join("save/slot1.sav"), "uno");
        put(&game.join("save/sub/slot2.sav"), "dos");
        put(&game.join("Save01.rvdata2"), "rv");
        put(&game.join("otra.txt"), "no");
        let s = |p: &Path| p.to_string_lossy().into_owned();
        let locs = vec![
            (s(&game.join("save")), LocKind::Path),
            (format!("{}/Save*.rvdata2", s(&game)), LocKind::Path),
            (s(&game.join("no-existe")), LocKind::Path),
        ];
        let out = game_dir(&d.path().join("copias"), "manual:abc123", "Mi: Juego");
        assert!(out.ends_with("Mi - Juego [abc123]"));
        let c1 = create(&req(&out, &locs, CopyKind::Manual, 1000, "2026-10-19_120000", true)).unwrap().unwrap();
        assert_eq!(c1.files, 3);
        // Sin cambios: no se repite.
        assert!(create(&req(&out, &locs, CopyKind::Auto, 2000, "2026-10-19_120001", true)).unwrap().is_none());
        // Cambia una partida: copia nueva.
        put(&game.join("save/slot1.sav"), "uno-modificado");
        let c2 = create(&req(&out, &locs, CopyKind::Auto, 3000, "2026-10-19_120002", true)).unwrap().unwrap();
        assert_eq!(list(&out).iter().map(|c| c.created_ms).collect::<Vec<_>>(), vec![3000, 1000]);
        // Nada que copiar.
        assert!(create(&req(&out, &[(s(&game.join("vacia")), LocKind::Path)], CopyKind::Manual, 4000, "x", false)).unwrap().is_none());
        // Restaurar la primera: vuelve el contenido y se guarda antes lo que habia.
        put(&game.join("save/sub/slot2.sav"), "estropeado");
        fs::remove_file(game.join("Save01.rvdata2")).unwrap();
        let rep = restore(Path::new(&c1.file), &out, 5000, "2026-10-19_120005").unwrap();
        assert_eq!((rep.files, rep.registry), (3, 0));
        assert_eq!(fs::read_to_string(game.join("save/slot1.sav")).unwrap(), "uno");
        assert_eq!(fs::read_to_string(game.join("save/sub/slot2.sav")).unwrap(), "dos");
        assert_eq!(fs::read_to_string(game.join("Save01.rvdata2")).unwrap(), "rv");
        assert_eq!(rep.before.unwrap().kind, CopyKind::Antes);
        assert!(!fs::read_dir(&out).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with(".tmp")));
        // Comparar con lo de ahora: todo igual tras restaurar, salvo lo que se toque.
        let cmp = compare(Path::new(&c1.file)).unwrap();
        assert!(cmp.files.iter().all(|f| f.state == FileState::Same));
        put(&game.join("save/slot1.sav"), "otra-vez");
        put(&game.join("save/nuevo.sav"), "n");
        fs::remove_file(game.join("Save01.rvdata2")).unwrap();
        let st = |n: &str| compare(Path::new(&c1.file)).unwrap().files.into_iter().find(|f| f.name == n).unwrap();
        assert_eq!(st("slot1.sav").state, FileState::Changed);
        assert_eq!(st("nuevo.sav").state, FileState::NewNow);
        assert_eq!(st("Save01.rvdata2").state, FileState::OnlyCopy);
        // Restaurar un solo archivo.
        let one = restore_one(Path::new(&c1.file), &out, 5500, "2026-10-19_120006", "e0/slot1.sav").unwrap();
        assert_eq!(one.files, 1);
        assert_eq!(fs::read_to_string(game.join("save/slot1.sav")).unwrap(), "uno");
        assert!(!game.join("Save01.rvdata2").exists());
        // Notas y fijado.
        set_meta(&out, Path::new(&c2.file), Some(" mi nota "), Some(true)).unwrap();
        let l = list(&out);
        let m = l.iter().find(|c| c.file == c2.file).unwrap();
        assert_eq!((m.note.as_str(), m.pinned), ("mi nota", true));
        // Podar: solo las automaticas que no estan fijadas.
        assert_eq!(prune(&out, 0), 0);
        set_meta(&out, Path::new(&c2.file), Some(""), Some(false)).unwrap();
        assert_eq!(prune(&out, 0), 1);
        assert!(!Path::new(&c2.file).exists());
        delete_copy(&out, Path::new(&c1.file)).unwrap();
        assert!(!Path::new(&c1.file).exists());
    }

    #[test]
    fn import_from_other_pc_remaps_folders() {
        let d = tempfile::tempdir().unwrap();
        let s = |p: &Path| p.to_string_lossy().into_owned();
        // PC de origen: otro usuario y otra carpeta del juego.
        let a_rp = d.path().join("pcA/Users/ana/AppData/Roaming/RenPy/Juego-1");
        let a_game = d.path().join("pcA/Games/Juego/game/saves");
        put(&a_rp.join("persistent"), "p");
        put(&a_game.join("1-1.save"), "uno");
        let a_locs = vec![(s(&a_rp), LocKind::Path), (format!("{}/*.save", s(&a_game)), LocKind::Path)];
        let out_a = d.path().join("copiasA");
        let c = create(&req(&out_a, &a_locs, CopyKind::Manual, 1000, "a", false)).unwrap().unwrap();
        // Este PC: el juego aun no se ha abierto (RenPy no existe) y esta en otra unidad.
        let b_rp = d.path().join("pcB/Users/luis/AppData/Roaming/RenPy/Juego-1");
        let b_game = d.path().join("pcB/G/Juego/game/saves");
        put(&b_game.join("1-1.save"), "viejo");
        let here = vec![(format!("{}/*.save", s(&b_game)), LocKind::Path), (s(&b_rp), LocKind::Path)];
        let plan = plan_import(Path::new(&c.file), &here).unwrap();
        assert_eq!(plan.files, 2);
        assert_eq!(plan.locs[0].to.as_deref(), Some(s(&b_rp).as_str()));
        assert_eq!(parts(plan.locs[1].to.as_deref().unwrap()), parts(&s(&b_game)));
        // Lo de aqui es mas reciente: se avisa.
        let f = File::options().write(true).open(b_game.join("1-1.save")).unwrap();
        f.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(3600)).unwrap();
        drop(f);
        assert!(plan_import(Path::new(&c.file), &here).unwrap().local_newer);
        let out_b = d.path().join("copiasB");
        let rep = restore_import(Path::new(&c.file), &out_b, &here, 2000, "b").unwrap();
        assert_eq!(rep.files, 2);
        assert_eq!(fs::read_to_string(b_rp.join("persistent")).unwrap(), "p");
        assert_eq!(fs::read_to_string(b_game.join("1-1.save")).unwrap(), "uno");
        // Antes de restaurar se guardo lo de aqui.
        assert_eq!(rep.before.unwrap().kind, CopyKind::Antes);
        // Nada casa: no se restaura.
        fs::remove_dir_all(d.path().join("pcA")).unwrap();
        let none = vec![(s(&d.path().join("pcB/otra")), LocKind::Path)];
        assert!(restore_import(Path::new(&c.file), &out_b, &none, 3000, "c").is_err());
    }

    #[test]
    fn rejects_foreign_zip() {
        let d = tempfile::tempdir().unwrap();
        let z = d.path().join("x.zip");
        let mut w = zip::ZipWriter::new(File::create(&z).unwrap());
        w.start_file("a.txt", zip::write::SimpleFileOptions::default()).unwrap();
        w.write_all(b"x").unwrap();
        w.finish().unwrap();
        assert!(restore(&z, d.path(), 1, "s").unwrap_err().to_string().contains("no es una copia"));
        assert!(list(d.path()).is_empty());
    }

    #[test]
    fn remap_rejects_generic_tail_and_handles_dots_and_wildcards() {
        let d = tempfile::tempdir().unwrap();
        let s = |p: &Path| p.to_string_lossy().into_owned();
        let src_save = d.path().join("pcA/JuegoUno/saves");
        let src_dot = d.path().join("pcA/Studio/Game v1.2");
        let src_rv = d.path().join("pcA/OldDir");
        put(&src_save.join("slot1.sav"), "a");
        put(&src_dot.join("p.dat"), "b");
        put(&src_rv.join("Save01.rvdata2"), "c");
        let locs = vec![
            (s(&src_save), LocKind::Path),
            (s(&src_dot), LocKind::Path),
            (format!("{}/Save*.rvdata2", s(&src_rv)), LocKind::Path),
        ];
        let out_a = d.path().join("outA");
        let c = create(&req(&out_a, &locs, CopyKind::Manual, 1000, "a", false)).unwrap().unwrap();
        assert_eq!(fingerprint_of(Path::new(&c.file)).is_some(), true);

        // Una carpeta generica `OtroJuego/saves` NO debe casar con `JuegoUno/saves`.
        let unrelated = d.path().join("pcB/OtroJuego/saves");
        let target_dot = d.path().join("pcB/Studio/Game v1.2");
        let target_rv = d.path().join("pcB/NewDir");
        let here = vec![
            (s(&unrelated), LocKind::Path),
            (s(&target_dot), LocKind::Path),
            (format!("{}/Save*.rvdata2", s(&target_rv)), LocKind::Path),
        ];
        let plan = plan_import(Path::new(&c.file), &here).unwrap();
        assert_eq!(plan.locs[0].to, None, "no debe casar solo por /saves");
        assert_eq!(plan.locs[1].to.as_deref(), Some(s(&target_dot).as_str()), "Game v1.2 es carpeta, no archivo");
        assert_eq!(plan.locs[2].to.as_deref().map(parts), Some(parts(&s(&target_rv))), "Save*.rvdata2 debe casar entre carpetas");
        assert_eq!(plan.files, 2);
        // Un registro ausente en `here` no se mapea.
        assert!(!is_likely_dir("C:/Game/Save01.rvdata2"));
        assert!(is_likely_dir("C:/Users/yo/AppData/LocalLow/Team/Game v1.2"));
    }

    #[test]
    fn remap_only_accepts_registry_keys_present_in_here() {
        let man = CopyManifest {
            version: 1,
            game_id: "g1".into(),
            game_name: "G".into(),
            created_ms: 1,
            kind: CopyKind::Manual,
            fingerprint: "fp".into(),
            entries: vec![CopyEntry {
                path: r"HKEY_CURRENT_USER\Software\Estudio\Juego".into(),
                kind: LocKind::Registry,
                anchor: String::new(),
                is_dir: None,
                logical_key: None,
                tags: Vec::new(),
            }],
            files: 0,
            bytes: 0,
            content_fingerprint: None,
            file_meta: BTreeMap::new(),
            compression: None,
        };
        assert_eq!(remap(&man, &[], None, None), vec![None]);
        assert_eq!(remap(&man, &[(r"hkey_current_user/software/estudio/juego".into(), LocKind::Registry)], None, None), vec![Some(String::new())]);
    }

    #[test]
    fn decide_sync_handles_all_triggers() {
        let base = SyncStateInput {
            trigger: SyncTrigger::OnConnect,
            local_exists: false,
            host_exists: false,
            local_dirty: false,
            same_fingerprint: false,
            local_newest_ms: 0,
            host_newest_ms: 0,
            host_created_ms: 0,
            last_host_created_ms: 0,
        };

        // Sin partidas en ningun sitio.
        assert_eq!(decide_sync(base), SyncAction::Noop);
        // Misma huella -> al dia.
        assert_eq!(decide_sync(SyncStateInput { local_exists: true, host_exists: true, same_fingerprint: true, ..base }), SyncAction::MarkSynced);
        // Descarga fresca o conexion sin copia local -> traer del host.
        assert_eq!(decide_sync(SyncStateInput { trigger: SyncTrigger::OnDownload, host_exists: true, ..base }), SyncAction::Pull);
        assert_eq!(decide_sync(SyncStateInput { trigger: SyncTrigger::OnConnect, host_exists: true, ..base }), SyncAction::Pull);
        // Al acabar de jugar con host vacio -> subir.
        assert_eq!(decide_sync(SyncStateInput { trigger: SyncTrigger::AfterSession, local_exists: true, local_dirty: true, ..base }), SyncAction::Push);
        // Al acabar de jugar con copia previa en host mas vieja -> subir.
        assert_eq!(
            decide_sync(SyncStateInput {
                trigger: SyncTrigger::AfterSession,
                local_exists: true,
                host_exists: true,
                local_dirty: true,
                local_newest_ms: 10_000,
                host_newest_ms: 5_000,
                ..base
            }),
            SyncAction::Push
        );
        // Al acabar de jugar si el host tiene una mas nueva -> conflicto (no pisa sin confirmar).
        assert_eq!(
            decide_sync(SyncStateInput {
                trigger: SyncTrigger::AfterSession,
                local_exists: true,
                host_exists: true,
                local_dirty: true,
                local_newest_ms: 5_000,
                host_newest_ms: 12_000,
                ..base
            }),
            SyncAction::ConflictHostNewer
        );
        // Al reconectar con cambios locales pendientes y host sin cambios nuevos -> subir.
        assert_eq!(
            decide_sync(SyncStateInput {
                trigger: SyncTrigger::OnConnect,
                local_exists: true,
                host_exists: true,
                local_dirty: true,
                local_newest_ms: 10_000,
                host_newest_ms: 8_000,
                host_created_ms: 100,
                last_host_created_ms: 100,
                ..base
            }),
            SyncAction::Push
        );
        // Al conectar sin pendientes y host mas nuevo -> traer directamente.
        assert_eq!(
            decide_sync(SyncStateInput {
                trigger: SyncTrigger::OnConnect,
                local_exists: true,
                host_exists: true,
                local_dirty: false,
                local_newest_ms: 5_000,
                host_newest_ms: 15_000,
                ..base
            }),
            SyncAction::Pull
        );
        // Al conectar sin pendientes y local mas nuevo (jugado fuera del visor) -> conflicto.
        assert_eq!(
            decide_sync(SyncStateInput {
                trigger: SyncTrigger::OnConnect,
                local_exists: true,
                host_exists: true,
                local_dirty: false,
                local_newest_ms: 15_000,
                host_newest_ms: 5_000,
                ..base
            }),
            SyncAction::ConflictLocalNewer
        );
        // Manual: sube si local es mas nuevo, baja si host es mas nuevo, conflicto si dirty y host mas nuevo.
        assert_eq!(
            decide_sync(SyncStateInput {
                trigger: SyncTrigger::Manual,
                local_exists: true,
                host_exists: true,
                local_dirty: false,
                local_newest_ms: 20_000,
                host_newest_ms: 5_000,
                ..base
            }),
            SyncAction::Push
        );
        assert_eq!(
            decide_sync(SyncStateInput {
                trigger: SyncTrigger::Manual,
                local_exists: true,
                host_exists: true,
                local_dirty: false,
                local_newest_ms: 5_000,
                host_newest_ms: 20_000,
                ..base
            }),
            SyncAction::Pull
        );
        assert_eq!(
            decide_sync(SyncStateInput {
                trigger: SyncTrigger::Manual,
                local_exists: true,
                host_exists: true,
                local_dirty: true,
                local_newest_ms: 5_000,
                host_newest_ms: 20_000,
                ..base
            }),
            SyncAction::ConflictHostNewer
        );
    }

    #[test]
    fn content_fingerprint_ignores_mtime_and_dos_rounding() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("a/save");
        let b = d.path().join("b/save");
        put(&a.join("slot1.sav"), "mismo-contenido-exacto");
        put(&b.join("slot1.sav"), "mismo-contenido-exacto");
        // Modificamos la fecha de b en +1 hora y 3 segundos para diferenciar mtime y redondeo DOS.
        let f = File::options().write(true).open(b.join("slot1.sav")).unwrap();
        f.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(3603)).unwrap();
        drop(f);

        let out_a = d.path().join("out_a");
        let out_b = d.path().join("out_b");
        let c_a = create(&req(&out_a, &[(a.to_string_lossy().into_owned(), LocKind::Path)], CopyKind::Manual, 1000, "a", false))
            .unwrap()
            .unwrap();
        let c_b = create(&req(&out_b, &[(b.to_string_lossy().into_owned(), LocKind::Path)], CopyKind::Manual, 2000, "b", false))
            .unwrap()
            .unwrap();

        let man_a = read_manifest(Path::new(&c_a.file)).unwrap();
        let man_b = read_manifest(Path::new(&c_b.file)).unwrap();
        assert_ne!(man_a.fingerprint, man_b.fingerprint, "huella legacy depende de mtime");
        assert!(man_a.content_fingerprint.is_some());
        assert_eq!(man_a.content_fingerprint, man_b.content_fingerprint, "content_fingerprint debe ignorar mtime");

        // En plan_import, si el contenido coincide exactamente por SHA-256, local_newer es false aunque mtime local sea mayor.
        let plan = plan_import(Path::new(&c_a.file), &[(b.to_string_lossy().into_owned(), LocKind::Path)]).unwrap();
        assert!(!plan.local_newer, "archivo identico por SHA-256 no debe marcarse como local_newer");
    }

    #[test]
    fn decide_sync_3way_clock_skew_and_split_brain() {
        // Reloj del host +1 hora adelantado, pero cliente jugo tras la ultima sync (local != base, host == base) -> Push.
        assert_eq!(
            decide_sync_3way(SyncState3Way {
                trigger: SyncTrigger::AfterSession,
                local_exists: true,
                host_exists: true,
                local_dirty: true,
                base_fp: Some("fp-base"),
                local_fp: Some("fp-cliente-nuevo"),
                host_fp: Some("fp-base"),
                local_newest_ms: 100_000,
                host_newest_ms: 3_700_000, // +1 hora adelantado
                host_created_ms: 3_700_000,
                last_host_created_ms: 3_700_000,
            }),
            SyncAction::Push
        );

        // OnConnect con local_dirty=true y ambos cambiaron (host != base, local != host) -> SIEMPRE ConflictDiverged,
        // aunque el reloj local sea mayor que el del host.
        assert_eq!(
            decide_sync_3way(SyncState3Way {
                trigger: SyncTrigger::OnConnect,
                local_exists: true,
                host_exists: true,
                local_dirty: true,
                base_fp: Some("fp-base"),
                local_fp: Some("fp-local"),
                host_fp: Some("fp-host"),
                local_newest_ms: 9_000_000,
                host_newest_ms: 1_000_000,
                host_created_ms: 1_000_000,
                last_host_created_ms: 500_000,
            }),
            SyncAction::ConflictDiverged
        );

        // Fallback legacy en OnConnect con local_dirty=true y host_changed sin host_newer -> conflicto, nunca Push.
        assert_eq!(
            decide_sync(SyncStateInput {
                trigger: SyncTrigger::OnConnect,
                local_exists: true,
                host_exists: true,
                local_dirty: true,
                same_fingerprint: false,
                local_newest_ms: 50_000,
                host_newest_ms: 40_000,
                host_created_ms: 200,
                last_host_created_ms: 100,
            }),
            SyncAction::ConflictDiverged
        );
    }

    #[test]
    fn restore_is_dir_false_for_extensionless_file() {
        let d = tempfile::tempdir().unwrap();
        let src_dir = d.path().join("pcA/RenPy/MiNovela");
        let src_file = src_dir.join("persistent");
        put(&src_file, "estado-persistente");

        let out_a = d.path().join("outA");
        let c = create(&req(&out_a, &[(src_file.to_string_lossy().into_owned(), LocKind::Path)], CopyKind::Manual, 1000, "a", false))
            .unwrap()
            .unwrap();
        let man = read_manifest(Path::new(&c.file)).unwrap();
        assert_eq!(man.entries[0].is_dir, Some(false));

        // En el PC destino, `persistent` aun no existe en disco.
        let dst_file = d.path().join("pcB/RenPy/MiNovela/persistent");
        let here = vec![(dst_file.to_string_lossy().into_owned(), LocKind::Path)];
        let out_b = d.path().join("outB");
        let rep = restore_import(Path::new(&c.file), &out_b, &here, 2000, "b").unwrap();
        assert_eq!(rep.files, 1);
        assert!(dst_file.is_file(), "persistent debe restaurarse como archivo, no como carpeta");
        assert_eq!(fs::read_to_string(&dst_file).unwrap(), "estado-persistente");
    }

    #[test]
    fn restore_cleans_new_now_and_sqlite_wal_safely() {
        let d = tempfile::tempdir().unwrap();
        let env = SaveEnv {
            home: d.path().join("Users/yo"),
            appdata: d.path().join("Users/yo/AppData/Roaming"),
            local_appdata: d.path().join("Users/yo/AppData/Local"),
            local_low: d.path().join("Users/yo/AppData/LocalLow"),
            documents: d.path().join("Users/yo/Documents"),
            saved_games: d.path().join("Users/yo/Saved Games"),
            public: d.path().join("Users/Public"),
            public_documents: d.path().join("Users/Public/Documents"),
            program_data: d.path().join("ProgramData"),
            win_dir: d.path().join("Windows"),
            user_name: "yo".into(),
            steam: None,
        };
        let game_save = env.appdata.join("MiEstudio/MiJuego");
        put(&game_save.join("world.db"), "sqlite-v1");
        put(&game_save.join("slot1.sav"), "v1");

        let out = d.path().join("copias");
        let c = create(&req(&out, &[(game_save.to_string_lossy().into_owned(), LocKind::Path)], CopyKind::Manual, 1000, "c1", false))
            .unwrap()
            .unwrap();

        // Despues de la copia aparecen un archivo nuevo y un sidecar WAL de SQLite.
        put(&game_save.join("slot3.sav"), "nuevo");
        put(&game_save.join("world.db-wal"), "wal-sucio");
        put(&game_save.join("world.db-shm"), "shm-sucio");

        restore_with_options(Path::new(&c.file), &out, 2000, "c2", true, Some(&env)).unwrap();
        assert!(!game_save.join("slot3.sav").exists(), "slot3.sav debe limpiarse en carpeta dedicada");
        assert!(!game_save.join("world.db-wal").exists(), "world.db-wal debe eliminarse al restaurar world.db");
        assert!(!game_save.join("world.db-shm").exists(), "world.db-shm debe eliminarse al restaurar world.db");
        assert_eq!(fs::read_to_string(game_save.join("world.db")).unwrap(), "sqlite-v1");

        // En una raiz generica como Documents, is_safe_clean_anchor es false y NO borra archivos ajenos.
        assert!(!is_safe_clean_anchor(&env.documents, Some(&env)));
        put(&env.documents.join("slot_doc.sav"), "doc1");
        let c_doc = create(&req(&out, &[(env.documents.to_string_lossy().into_owned(), LocKind::Path)], CopyKind::Manual, 3000, "c3", false))
            .unwrap()
            .unwrap();
        put(&env.documents.join("carta_personal.txt"), "no-borrar");
        restore_with_options(Path::new(&c_doc.file), &out, 4000, "c4", true, Some(&env)).unwrap();
        assert!(env.documents.join("carta_personal.txt").is_file(), "nunca debe borrar archivos en Documents");
    }

    #[test]
    fn restore_reg_validation_blocks_escape_and_cleans_key() {
        let valid_utf8 = b"Windows Registry Editor Version 5.00\r\n\r\n[HKEY_CURRENT_USER\\Software\\Estudio\\Juego]\r\n\"Vol\"=dword:00000001\r\n[HKEY_CURRENT_USER\\Software\\Estudio\\Juego\\Sub]\r\n\"A\"=\"B\"\r\n";
        assert!(registry::validate_reg_file(valid_utf8, r"HKEY_CURRENT_USER\Software\Estudio\Juego").is_ok());

        // UTF-16 LE con BOM valido.
        let txt = "Windows Registry Editor Version 5.00\r\n\r\n[HKEY_CURRENT_USER\\Software\\Estudio\\Juego]\r\n\"A\"=\"1\"\r\n";
        let mut utf16 = vec![0xFFu8, 0xFEu8];
        for u in txt.encode_utf16() {
            utf16.extend_from_slice(&u.to_le_bytes());
        }
        assert!(registry::validate_reg_file(&utf16, r"HKCU\Software\Estudio\Juego").is_ok());

        // Rechaza intento de escape hacia Run.
        let evil_run = b"Windows Registry Editor Version 5.00\r\n\r\n[HKEY_CURRENT_USER\\Software\\Estudio\\Juego]\r\n\"A\"=\"1\"\r\n[HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Run]\r\n\"Evil\"=\"calc.exe\"\r\n";
        assert!(registry::validate_reg_file(evil_run, r"HKEY_CURRENT_USER\Software\Estudio\Juego").is_err());

        // Rechaza otra clave hermana ajena.
        let sibling = b"Windows Registry Editor Version 5.00\r\n\r\n[HKEY_CURRENT_USER\\Software\\OtroEstudio\\Otro]\r\n\"A\"=\"1\"\r\n";
        assert!(registry::validate_reg_file(sibling, r"HKEY_CURRENT_USER\Software\Estudio\Juego").is_err());

        // Rechaza expected_key restringida.
        assert!(registry::validate_reg_file(evil_run, r"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run").is_err());
    }

    #[test]
    fn zip_bomb_and_symlink_protection() {
        // copy_limited rechaza datos que exceden el presupuesto real descomprimido.
        let data = vec![b'A'; 1024];
        let mut out = Vec::new();
        let mut rem = 512u64;
        assert!(copy_limited(&mut data.as_slice(), &mut out, &mut rem).is_err());

        // Dentro del limite funciona y descuenta correctamente.
        let mut out2 = Vec::new();
        let mut rem2 = 2048u64;
        assert_eq!(copy_limited(&mut data.as_slice(), &mut out2, &mut rem2).unwrap(), 1024);
        assert_eq!(rem2, 1024);

        // read_manifest rechaza copia.json que supere MAX_MANIFEST_BYTES.
        let d = tempfile::tempdir().unwrap();
        let zpath = d.path().join("huge_manifest.zip");
        {
            let mut z = zip::ZipWriter::new(File::create(&zpath).unwrap());
            let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            z.start_file(COPY_JSON, opts).unwrap();
            // 9 MB de espacios + JSON invalido (se comprime a pocos KB pero supera 8 MB al descomprimir).
            let chunk = vec![b' '; 1024 * 1024];
            for _ in 0..9 {
                z.write_all(&chunk).unwrap();
            }
            z.finish().unwrap();
        }
        assert!(read_manifest(&zpath).is_err());
    }

    #[test]
    fn glob_exclusions_omitted_in_measure_and_copy_and_zstd_export() {
        let d = tempfile::tempdir().unwrap();
        let save = d.path().join("juego/saves");
        put(&save.join("slot1.sav"), "partida-real");
        put(&save.join("Player.log"), "ruido-de-log");
        put(&save.join("CrashDumps/crash01.dmp"), "volcado");

        let excl = vec!["*.log".to_string(), "CrashDumps/**".to_string()];
        let measured = super::super::measure_with_exclusions(
            save.to_string_lossy().into_owned(),
            LocKind::Path,
            super::super::Origin::Manual,
            "Manual".into(),
            &excl,
        );
        assert_eq!(measured.files, 1, "measure debe omitir *.log y CrashDumps/**");

        let out = d.path().join("copias");
        let locs = vec![(save.to_string_lossy().into_owned(), LocKind::Path)];
        let c = create_with_options(
            &req(&out, &locs, CopyKind::Manual, 1000, "z1", false),
            &CopyOptions { exclusions: &excl, zstd: true, env: None, game_dir: None },
        )
        .unwrap()
        .unwrap();
        assert_eq!(c.files, 1, "la copia debe incluir solo slot1.sav");
        let man = read_manifest(Path::new(&c.file)).unwrap();
        assert_eq!(man.compression.as_deref(), Some("zstd"));

        // compare_with_exclusions tampoco marca los excluidos como NewNow.
        let cmp = compare_with_exclusions(Path::new(&c.file), &excl).unwrap();
        assert_eq!(cmp.files.len(), 1);
        assert_eq!(cmp.files[0].state, FileState::Same);

        // export_deflate reempaqueta de zstd a deflate para compatibilidad con el Explorador de Windows.
        let exported = d.path().join("exportado.zip");
        export_deflate(Path::new(&c.file), &exported).unwrap();
        let man_exp = read_manifest(&exported).unwrap();
        assert_eq!(man_exp.compression.as_deref(), Some("deflate"));
    }

    #[test]
    fn remap_prefers_logical_key_over_generic_tail() {
        let d = tempfile::tempdir().unwrap();
        let env_a = SaveEnv {
            home: d.path().join("pcA/Users/ana"),
            appdata: d.path().join("pcA/Users/ana/AppData/Roaming"),
            local_appdata: d.path().join("pcA/Users/ana/AppData/Local"),
            local_low: d.path().join("pcA/Users/ana/AppData/LocalLow"),
            documents: d.path().join("pcA/Users/ana/Documents"),
            saved_games: d.path().join("pcA/Users/ana/Saved Games"),
            public: d.path().join("pcA/Users/Public"),
            public_documents: d.path().join("pcA/Users/Public/Documents"),
            program_data: d.path().join("pcA/ProgramData"),
            win_dir: d.path().join("pcA/Windows"),
            user_name: "ana".into(),
            steam: None,
        };
        let env_b = SaveEnv {
            home: d.path().join("pcB/Users/luis"),
            appdata: d.path().join("pcB/Users/luis/AppData/Roaming"),
            local_appdata: d.path().join("pcB/Users/luis/AppData/Local"),
            local_low: d.path().join("pcB/Users/luis/AppData/LocalLow"),
            documents: d.path().join("pcB/Users/luis/Documents"),
            saved_games: d.path().join("pcB/Users/luis/Saved Games"),
            public: d.path().join("pcB/Users/Public"),
            public_documents: d.path().join("pcB/Users/Public/Documents"),
            program_data: d.path().join("pcB/ProgramData"),
            win_dir: d.path().join("pcB/Windows"),
            user_name: "luis".into(),
            steam: None,
        };
        let gd_a = d.path().join("pcA/CarpetaA");
        let gd_b = d.path().join("pcB/OtraCarpetaB");
        put(&gd_a.join("save/slot1.sav"), "hola");
        let out_a = d.path().join("outA");
        let locs_a = vec![(gd_a.join("save").to_string_lossy().into_owned(), LocKind::Path)];
        let c = create_with_options(
            &req(&out_a, &locs_a, CopyKind::Manual, 1000, "lk", false),
            &CopyOptions { exclusions: &[], zstd: true, env: Some(&env_a), game_dir: Some(&gd_a) },
        )
        .unwrap()
        .unwrap();
        let man = read_manifest(Path::new(&c.file)).unwrap();
        assert_eq!(man.entries[0].logical_key.as_deref(), Some("<base>/save"));

        // Sin logical_key, `CarpetaA/save` y `OtraCarpetaB/save` solo comparten `/save` (generico -> None).
        let here_b = vec![(gd_b.join("save").to_string_lossy().into_owned(), LocKind::Path)];
        let plan_with_env = plan_import_with_env(Path::new(&c.file), &here_b, Some(&env_b), Some(&gd_b)).unwrap();
        assert_eq!(plan_with_env.files, 1);
        assert!(plan_with_env.locs[0].mapped);
    }

    #[test]
    fn verify_dir_detects_ok_and_corrupt_zips() {
        let d = tempfile::tempdir().unwrap();
        let save = d.path().join("juego/saves");
        put(&save.join("slot1.sav"), "integridad-ok");
        let out = d.path().join("copias");
        let locs = vec![(save.to_string_lossy().into_owned(), LocKind::Path)];
        create(&req(&out, &locs, CopyKind::Manual, 1000, "ok", false)).unwrap().unwrap();
        fs::write(out.join("roto.zip"), b"no-es-un-zip-valido").unwrap();

        let rep = verify_dir(&out);
        assert_eq!(rep.checked, 2);
        assert_eq!(rep.ok, 1);
        assert_eq!(rep.corrupt.len(), 1);
        assert!(rep.corrupt[0].file.ends_with("roto.zip"));
    }

    #[test]
    fn restore_and_roundtrip_never_duplicates_and_tracks_active_copy() {
        let d = tempfile::tempdir().unwrap();
        let save = d.path().join("juego/saves");
        let out = d.path().join("copias");
        let locs = vec![(save.to_string_lossy().into_owned(), LocKind::Path)];

        // Copia 1 (estado A) y Copia 2 (estado B).
        put(&save.join("slot1.sav"), "estado-A");
        let c1 = create(&req(&out, &locs, CopyKind::Auto, 1000, "2026-10-19_100000", true)).unwrap().unwrap();
        put(&save.join("slot1.sav"), "estado-B");
        let c2 = create(&req(&out, &locs, CopyKind::Auto, 2000, "2026-10-19_110000", true)).unwrap().unwrap();
        assert_eq!(list(&out).len(), 2);

        // Restaurar c1 cuando el disco tiene estado-B (ya guardado en c2): NO debe crear `Antes` duplicado.
        let rep1 = restore(Path::new(&c1.file), &out, 3000, "2026-10-19_120000").unwrap();
        assert!(rep1.before.is_none(), "no debe crear copia Antes si el estado actual ya existe en el historial");
        assert_eq!(list(&out).len(), 2, "siguen existiendo exactamente 2 copias");
        assert_eq!(fs::read_to_string(save.join("slot1.sav")).unwrap(), "estado-A");

        // c1 debe quedar marcada como aplicada y ser la copia activa aunque c2 tenga created_ms mayor.
        let listed = list(&out);
        let c1_after = listed.iter().find(|c| c.file == c1.file).unwrap();
        assert_eq!(c1_after.applied_ms, 3000);
        let cur_cfp = current_content_fingerprint(&locs, d.path()).unwrap();
        assert_eq!(active_copy(&out, cur_cfp.as_deref()).unwrap().file, c1.file);
        assert_eq!(active_copy(&out, None).unwrap().file, c1.file);

        // Aunque el mtime del disco cambio al restaurar, una copia Auto con skip_if_same NO duplica c1.
        let f = File::options().write(true).open(save.join("slot1.sav")).unwrap();
        f.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(120)).unwrap();
        drop(f);
        assert!(
            create(&req(&out, &locs, CopyKind::Auto, 4000, "2026-10-19_120500", true)).unwrap().is_none(),
            "no debe crear copia Auto duplicada tras restaurar aunque cambie mtime"
        );
        assert_eq!(list(&out).len(), 2);

        // Volver a restaurar c2 (ida y vuelta): tampoco crea ningun duplicado y c2 pasa a ser la activa.
        let rep2 = restore(Path::new(&c2.file), &out, 5000, "2026-10-19_121000").unwrap();
        assert!(rep2.before.is_none());
        assert_eq!(list(&out).len(), 2);
        assert_eq!(active_copy(&out, None).unwrap().file, c2.file);

        // Si el usuario tiene cambios NO guardados (estado-C) y restaura c1, SI crea `Antes`,
        // pero la copia activa sigue siendo c1 (nunca el `Antes`).
        put(&save.join("slot1.sav"), "estado-C-sin-guardar");
        let rep3 = restore(Path::new(&c1.file), &out, 6000, "2026-10-19_122000").unwrap();
        assert_eq!(rep3.before.as_ref().unwrap().kind, CopyKind::Antes);
        assert_eq!(list(&out).len(), 3);
        assert_eq!(active_copy(&out, None).unwrap().file, c1.file);

        // set_source y compatibilidad con notas legacy "Desde <equipo>".
        set_source(&out, Path::new(&c1.file), "Portátil").unwrap();
        set_meta(&out, Path::new(&c2.file), Some("Desde Sobremesa"), None).unwrap();
        let listed2 = list(&out);
        assert_eq!(listed2.iter().find(|c| c.file == c1.file).unwrap().source, "Portátil");
        assert_eq!(listed2.iter().find(|c| c.file == c2.file).unwrap().source, "Sobremesa");
    }
}

/// Archivo `.zip` corrupto detectado por `verify_dir`.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VerifyCorrupt {
    pub file: String,
    pub error: String,
}

/// Resultado de verificar integridad CRC32/Zstd y `copia.json` de copias en disco.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VerifyReport {
    pub checked: usize,
    pub ok: usize,
    pub corrupt: Vec<VerifyCorrupt>,
    pub total_bytes: u64,
}

/// Abre un `.zip` de partidas, valida `copia.json` y descomprime cada entrada verificando CRC32 / flujo Zstd/Deflate.
pub fn verify_zip(zip: &Path) -> Result<()> {
    let _man = read_manifest(zip)?;
    let mut z = zip::ZipArchive::new(File::open(zip)?)?;
    if z.len() > MAX_RESTORE_ENTRIES {
        bail!("demasiadas entradas ({})", z.len());
    }
    let mut buf = [0u8; 64 * 1024];
    for k in 0..z.len() {
        let mut f = z.by_index(k)?;
        if f.is_dir() {
            continue;
        }
        loop {
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
        }
    }
    Ok(())
}

/// Verifica todos los `.zip` de una carpeta de juego o de toda la raiz de copias (hasta 2 niveles).
pub fn verify_dir(dir: &Path) -> VerifyReport {
    let mut rep = VerifyReport::default();
    if !dir.is_dir() {
        return rep;
    }
    for e in WalkDir::new(dir).max_depth(2).follow_links(false).into_iter().flatten() {
        if !e.file_type().is_file() {
            continue;
        }
        let p = e.path();
        if !p.extension().is_some_and(|x| x.eq_ignore_ascii_case("zip")) {
            continue;
        }
        rep.checked += 1;
        rep.total_bytes = rep.total_bytes.saturating_add(e.metadata().map(|m| m.len()).unwrap_or(0));
        match verify_zip(p) {
            Ok(()) => rep.ok += 1,
            Err(err) => rep.corrupt.push(VerifyCorrupt {
                file: p.to_string_lossy().into_owned(),
                error: format!("{err:#}"),
            }),
        }
    }
    rep
}

/// Momento que dispara una sincronizacion automatica o manual de partidas entre cliente y host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncTrigger {
    OnDownload,
    OnConnect,
    PreLaunch,
    AfterSession,
    Manual,
}

/// Datos que deciden si toca bajar, subir, marcar al dia o avisar de conflicto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyncStateInput {
    pub trigger: SyncTrigger,
    pub local_exists: bool,
    pub host_exists: bool,
    pub local_dirty: bool,
    pub same_fingerprint: bool,
    pub local_newest_ms: i64,
    pub host_newest_ms: i64,
    pub host_created_ms: i64,
    pub last_host_created_ms: i64,
}

/// Entrada completa para la maquina de estados 3-way basada en huellas de contenido (SHA-256).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyncState3Way<'a> {
    pub trigger: SyncTrigger,
    pub local_exists: bool,
    pub host_exists: bool,
    pub local_dirty: bool,
    pub base_fp: Option<&'a str>,
    pub local_fp: Option<&'a str>,
    pub host_fp: Option<&'a str>,
    pub local_newest_ms: i64,
    pub host_newest_ms: i64,
    pub host_created_ms: i64,
    pub last_host_created_ms: i64,
}

/// Accion elegida por la sincronizacion unificada de partidas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncAction {
    Noop,
    MarkSynced,
    Pull,
    Push,
    ConflictLocalNewer,
    ConflictHostNewer,
    ConflictDiverged,
}

/// Maquina de estados 3-way: aplica causalidad por huellas de contenido antes que relojes.
/// Si falta `base_fp` o alguna huella de contenido (copias antiguas), cae al criterio legacy corregido.
pub fn decide_sync_3way(i: SyncState3Way<'_>) -> SyncAction {
    fn clean_fp(o: Option<&str>) -> Option<&str> {
        o.map(str::trim).filter(|s| !s.is_empty())
    }
    let base_fp = clean_fp(i.base_fp);
    let local_fp = clean_fp(i.local_fp);
    let host_fp = clean_fp(i.host_fp);

    if !i.host_exists && !i.local_exists {
        return SyncAction::Noop;
    }
    if i.local_exists && i.host_exists {
        if let (Some(l), Some(h)) = (local_fp, host_fp) {
            if l == h {
                return SyncAction::MarkSynced;
            }
        }
    }
    if i.host_exists && !i.local_exists {
        return SyncAction::Pull;
    }
    if !i.host_exists && i.local_exists {
        return if i.local_dirty || matches!(i.trigger, SyncTrigger::AfterSession | SyncTrigger::Manual) {
            SyncAction::Push
        } else {
            SyncAction::Noop
        };
    }

    // Ambos existen y difieren (o alguna huella no esta disponible).
    if let (Some(b), Some(l), Some(h)) = (base_fp, local_fp, host_fp) {
        if l == b && h == b {
            return SyncAction::MarkSynced;
        }
        if l == b && h != b {
            return if i.local_dirty { SyncAction::ConflictDiverged } else { SyncAction::Pull };
        }
        if l != b && h == b {
            return SyncAction::Push;
        }
        // Ambos cambiaron respecto a la base comun: conflicto siempre, sin pisar nunca automaticamente.
        return SyncAction::ConflictDiverged;
    }

    // Fallback legacy cuando no hay base comun o copias antiguas sin content_fingerprint.
    decide_sync(SyncStateInput {
        trigger: i.trigger,
        local_exists: i.local_exists,
        host_exists: i.host_exists,
        local_dirty: i.local_dirty,
        same_fingerprint: matches!((local_fp, host_fp), (Some(l), Some(h)) if l == h),
        local_newest_ms: i.local_newest_ms,
        host_newest_ms: i.host_newest_ms,
        host_created_ms: i.host_created_ms,
        last_host_created_ms: i.last_host_created_ms,
    })
}

/// Decide la direccion de sincronizacion con margen de 2 s (precision de fechas en `.zip`).
pub fn decide_sync(i: SyncStateInput) -> SyncAction {
    const SLACK_MS: i64 = 2000;
    if !i.host_exists && !i.local_exists {
        return SyncAction::Noop;
    }
    if i.same_fingerprint {
        return SyncAction::MarkSynced;
    }
    if i.host_exists && !i.local_exists {
        return SyncAction::Pull;
    }
    if !i.host_exists && i.local_exists {
        return if i.local_dirty || matches!(i.trigger, SyncTrigger::AfterSession | SyncTrigger::Manual) {
            SyncAction::Push
        } else {
            SyncAction::Noop
        };
    }
    let host_newer = i.host_newest_ms > 0 && i.local_newest_ms > 0 && i.host_newest_ms > i.local_newest_ms + SLACK_MS;
    let local_newer = i.local_newest_ms > 0 && i.host_newest_ms > 0 && i.local_newest_ms > i.host_newest_ms + SLACK_MS;
    match i.trigger {
        SyncTrigger::AfterSession => {
            if host_newer {
                SyncAction::ConflictHostNewer
            } else {
                SyncAction::Push
            }
        }
        SyncTrigger::OnDownload => {
            if i.local_dirty {
                if host_newer { SyncAction::ConflictHostNewer } else { SyncAction::Push }
            } else if local_newer {
                SyncAction::ConflictLocalNewer
            } else {
                SyncAction::Pull
            }
        }
        SyncTrigger::OnConnect | SyncTrigger::PreLaunch => {
            if i.local_dirty {
                let host_changed = i.last_host_created_ms > 0 && i.host_created_ms > i.last_host_created_ms;
                if host_changed {
                    if host_newer { SyncAction::ConflictHostNewer } else { SyncAction::ConflictDiverged }
                } else {
                    SyncAction::Push
                }
            } else if host_newer {
                SyncAction::Pull
            } else if local_newer {
                SyncAction::ConflictLocalNewer
            } else if i.last_host_created_ms > 0 && i.host_created_ms > i.last_host_created_ms {
                SyncAction::Pull
            } else {
                SyncAction::MarkSynced
            }
        }
        SyncTrigger::Manual => {
            if i.local_dirty {
                if host_newer { SyncAction::ConflictHostNewer } else { SyncAction::Push }
            } else if host_newer {
                SyncAction::Pull
            } else if local_newer {
                SyncAction::Push
            } else {
                SyncAction::MarkSynced
            }
        }
    }
}
