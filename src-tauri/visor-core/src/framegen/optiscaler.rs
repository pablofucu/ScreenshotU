//! Gestor de paquetes, servicio de compatibilidad, parcheador de `OptiScaler.ini` y desplegador
//! reversible de **OptiScaler** (+ `OptiPatcher.asi` opcional).
//!
//! Principios de seguridad:
//! - Bloqueo duro ante cualquier firma Anti-Cheat detectada (nunca despliega DLLs).
//! - Descarga oficial desde GitHub (`optiscaler/OptiScaler` y `optiscaler/OptiPatcher`) con calculo y
//!   verificacion SHA-256 (y proteccion contra path traversal al descomprimir).
//! - Parcheo quirurgico y verificable de `OptiScaler.ini` preservando comentarios, orden, finales de
//!   linea y claves desconocidas del usuario.
//! - Manifiesto JSON con SHA-256 de cada fichero desplegado y respaldo `.visor-bak` de cualquier DLL o
//!   INI previo del juego para garantizar desinstalacion 1-clic limpia y reparacion idempotente.

use super::router::OptiScalerPlan;
use super::scanner::GameScanReport;
use super::{FrameGenPref, OptiDllChoice, OptiFgType, OptiScalerBackupEntry, OptiScalerFileEntry, OptiScalerManifest};
use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Component, Path, PathBuf};
use walkdir::WalkDir;

pub const OPTISCALER_RELEASE_API: &str = "https://api.github.com/repos/optiscaler/OptiScaler/releases/latest";
pub const OPTIPATCHER_RELEASE_API: &str = "https://api.github.com/repos/optiscaler/OptiPatcher/releases/latest";
pub const OPTISCALER_COMPAT_URLS: &[&str] = &[
    "https://raw.githubusercontent.com/optiscaler/OptiScaler/master/docs/compatibility.json",
    "https://raw.githubusercontent.com/optiscaler/OptiScaler/main/docs/compatibility.json",
];
pub const MANIFEST_FILENAME: &str = ".visor-optiscaler-manifest.json";
pub const BACKUP_SUFFIX: &str = ".visor-bak";
const PACKAGES_INDEX_FILE: &str = "packages_index.json";
const COMPAT_CACHE_FILE: &str = "optiscaler_compat.json";
const HTTP_USER_AGENT: &str = "visor-capturas/2.16 (+https://github.com/optiscaler/OptiScaler)";
const MAX_DOWNLOAD_BYTES: u64 = 128 * 1024 * 1024;

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/* ------------------------------------------------------------------ */
/* Utilidades SHA-256 y escritura atomica                              */
/* ------------------------------------------------------------------ */

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

pub fn sha256_file(path: &Path) -> Result<String> {
    let mut file = fs::File::open(path).with_context(|| format!("No se pudo abrir {}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    Ok(out)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("tmp");
    let tmp = path.with_file_name(format!("{file_name}.visor-tmp"));
    fs::write(&tmp, bytes).with_context(|| format!("No se pudo escribir {}", tmp.display()))?;
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp, path).with_context(|| format!("No se pudo mover {} a {}", tmp.display(), path.display()))?;
    Ok(())
}

fn dir_size_bytes(dir: &Path) -> u64 {
    WalkDir::new(dir)
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| e.metadata().ok())
        .map(|m| m.len())
        .sum()
}

fn normalize_rel_path(rel: &Path) -> String {
    rel.to_string_lossy().replace('\\', "/")
}

fn sanitize_version_dir(version: &str) -> String {
    let clean: String = version
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' })
        .collect();
    if clean.is_empty() {
        "latest".into()
    } else {
        clean
    }
}

/* ------------------------------------------------------------------ */
/* OptiScalerPackageManager                                            */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum PackageKind {
    OptiScaler,
    OptiPatcher,
}

impl PackageKind {
    pub fn folder_name(self) -> &'static str {
        match self {
            PackageKind::OptiScaler => "optiscaler",
            PackageKind::OptiPatcher => "optipatcher",
        }
    }

    pub fn api_url(self) -> &'static str {
        match self {
            PackageKind::OptiScaler => OPTISCALER_RELEASE_API,
            PackageKind::OptiPatcher => OPTIPATCHER_RELEASE_API,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            PackageKind::OptiScaler => "OptiScaler",
            PackageKind::OptiPatcher => "OptiPatcher",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InstalledPackage {
    pub version: String,
    pub sha256: String,
    pub asset_name: String,
    pub dir: String,
    pub installed_ms: i64,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
struct PackagesIndex {
    optiscaler: Option<InstalledPackage>,
    optipatcher: Option<InstalledPackage>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OptiPackagesStatus {
    pub optiscaler: Option<InstalledPackage>,
    pub optipatcher: Option<InstalledPackage>,
    pub compat_updated_ms: Option<i64>,
    pub compat_entries: usize,
    pub packages_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseAsset {
    pub tag_name: String,
    pub asset_name: String,
    pub download_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest_sha256: Option<String>,
    pub size: u64,
}

pub fn framegen_root(config_dir: &Path) -> PathBuf {
    config_dir.join("framegen")
}

pub fn packages_root(config_dir: &Path) -> PathBuf {
    framegen_root(config_dir).join("packages")
}

fn load_packages_index(config_dir: &Path) -> PackagesIndex {
    let path = packages_root(config_dir).join(PACKAGES_INDEX_FILE);
    let mut idx: PackagesIndex = fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    if idx
        .optiscaler
        .as_ref()
        .is_some_and(|p| !Path::new(&p.dir).is_dir())
    {
        idx.optiscaler = None;
    }
    if idx
        .optipatcher
        .as_ref()
        .is_some_and(|p| !Path::new(&p.dir).is_dir())
    {
        idx.optipatcher = None;
    }
    idx
}

fn save_packages_index(config_dir: &Path, idx: &PackagesIndex) -> Result<()> {
    let path = packages_root(config_dir).join(PACKAGES_INDEX_FILE);
    let json = serde_json::to_vec_pretty(idx)?;
    write_atomic(&path, &json)
}

/// Estado actual de los paquetes locales de OptiScaler / OptiPatcher y de la cache de compatibilidad.
pub fn packages_status(config_dir: &Path) -> OptiPackagesStatus {
    let idx = load_packages_index(config_dir);
    let compat = load_compat_cache(config_dir);
    OptiPackagesStatus {
        optiscaler: idx.optiscaler,
        optipatcher: idx.optipatcher,
        compat_updated_ms: compat.as_ref().map(|c| c.updated_ms),
        compat_entries: compat.map(|c| c.entries.len()).unwrap_or_else(|| builtin_compat_rules().len()),
        packages_dir: packages_root(config_dir).to_string_lossy().to_string(),
    }
}

fn extract_sha256_from_text(text: &str, asset_name: &str) -> Option<String> {
    let asset_lower = asset_name.to_lowercase();
    for line in text.lines() {
        let l = line.trim();
        if !l.to_lowercase().contains(&asset_lower) {
            continue;
        }
        for tok in l.split(|c: char| !c.is_ascii_hexdigit()) {
            if tok.len() == 64 && tok.chars().all(|c| c.is_ascii_hexdigit()) {
                return Some(tok.to_lowercase());
            }
        }
    }
    None
}

/// Selecciona el asset adecuado de una respuesta JSON de GitHub Releases API.
pub fn parse_github_release(release: &serde_json::Value, kind: PackageKind) -> Result<ReleaseAsset> {
    let tag_name = release
        .get("tag_name")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| anyhow!("La respuesta de GitHub no contiene tag_name."))?
        .to_string();
    let body = release.get("body").and_then(|v| v.as_str()).unwrap_or("");
    let assets = release
        .get("assets")
        .and_then(|v| v.as_array())
        .ok_or_else(|| anyhow!("La release {tag_name} no tiene archivos adjuntos."))?;

    let mut candidates: Vec<(i32, ReleaseAsset)> = Vec::new();
    for a in assets {
        let Some(name) = a.get("name").and_then(|v| v.as_str()) else { continue };
        let Some(url) = a.get("browser_download_url").and_then(|v| v.as_str()) else { continue };
        let size = a.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
        let low = name.to_lowercase();

        // Ignorar archivos de simbolos, checksums o fuentes.
        if low.ends_with(".pdb")
            || low.ends_with(".sha256")
            || low.ends_with(".txt")
            || low.ends_with(".md")
            || low.contains("source")
            || low.contains("debug")
        {
            continue;
        }

        let score = match kind {
            PackageKind::OptiScaler => {
                if low.ends_with(".zip") {
                    100
                } else if low.ends_with(".7z") {
                    80
                } else {
                    continue;
                }
            }
            PackageKind::OptiPatcher => {
                if low.ends_with(".zip") {
                    100
                } else if low.ends_with(".asi") {
                    95
                } else if low.ends_with(".7z") {
                    80
                } else {
                    continue;
                }
            }
        };

        let digest_sha256 = a
            .get("digest")
            .and_then(|v| v.as_str())
            .and_then(|d| d.strip_prefix("sha256:").or(Some(d)))
            .map(|s| s.trim().to_lowercase())
            .filter(|s| s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit()))
            .or_else(|| extract_sha256_from_text(body, name));

        candidates.push((
            score,
            ReleaseAsset {
                tag_name: tag_name.clone(),
                asset_name: name.to_string(),
                download_url: url.to_string(),
                digest_sha256,
                size,
            },
        ));
    }

    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    candidates
        .into_iter()
        .next()
        .map(|(_, asset)| asset)
        .ok_or_else(|| anyhow!("No se encontro ningun paquete compatible en la release {tag_name} de {}.", kind.label()))
}

fn safe_archive_rel_path(raw: &str) -> Result<Option<PathBuf>> {
    let norm = raw.replace('\\', "/");
    let p = Path::new(&norm);
    let mut clean = PathBuf::new();
    for comp in p.components() {
        match comp {
            Component::Normal(seg) => clean.push(seg),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                bail!("Ruta insegura dentro del paquete: {raw}");
            }
        }
    }
    if clean.as_os_str().is_empty() {
        Ok(None)
    } else {
        Ok(Some(clean))
    }
}

fn extract_zip_safe(bytes: &[u8], dest: &Path) -> Result<()> {
    let reader = Cursor::new(bytes);
    let mut archive = zip::ZipArchive::new(reader).context("El archivo ZIP del paquete esta danado o no es valido.")?;
    fs::create_dir_all(dest)?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let Some(rel) = safe_archive_rel_path(entry.name())? else { continue };
        let out_path = dest.join(rel);
        if entry.is_dir() {
            fs::create_dir_all(&out_path)?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut out = fs::File::create(&out_path)?;
            std::io::copy(&mut entry, &mut out)?;
        }
    }
    Ok(())
}

fn extract_7z_via_system(bytes: &[u8], dest: &Path) -> Result<()> {
    fs::create_dir_all(dest)?;
    let tmp_7z = dest.join("_download.7z");
    fs::write(&tmp_7z, bytes)?;
    // En Windows 11, `tar.exe` (libarchive) soporta .7z nativamente; si no, intentamos 7z.exe.
    let status = std::process::Command::new("tar")
        .arg("-xf")
        .arg(&tmp_7z)
        .arg("-C")
        .arg(dest)
        .status();
    let ok = match status {
        Ok(s) if s.success() => true,
        _ => std::process::Command::new("7z")
            .arg("x")
            .arg("-y")
            .arg(format!("-o{}", dest.display()))
            .arg(&tmp_7z)
            .status()
            .map(|s| s.success())
            .unwrap_or(false),
    };
    let _ = fs::remove_file(&tmp_7z);
    if !ok {
        bail!("No se pudo descomprimir el paquete .7z (ni tar ni 7z pudieron extraerlo).");
    }
    Ok(())
}

/// Busca el directorio raiz efectivo del paquete (aplana una unica carpeta contenedora si el ZIP la incluye).
fn locate_payload_root(extracted: &Path) -> PathBuf {
    let entries: Vec<PathBuf> = fs::read_dir(extracted)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    if entries.len() == 1 && entries[0].is_dir() {
        return entries[0].clone();
    }
    extracted.to_path_buf()
}

fn find_optiscaler_core_dll(pkg_dir: &Path) -> Option<PathBuf> {
    let mut fallback_dll: Option<PathBuf> = None;
    for entry in WalkDir::new(pkg_dir).max_depth(3).into_iter().flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if name == "optiscaler.dll" || name == "nvngx.dll" {
            return Some(entry.path().to_path_buf());
        }
        if fallback_dll.is_none() && (name == "dxgi.dll" || name == "winmm.dll" || name == "version.dll") {
            fallback_dll = Some(entry.path().to_path_buf());
        }
    }
    fallback_dll
}

fn find_optipatcher_asi(pkg_dir: &Path) -> Option<PathBuf> {
    let mut fallback: Option<PathBuf> = None;
    for entry in WalkDir::new(pkg_dir).max_depth(3).into_iter().flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if name == "optipatcher.asi" {
            return Some(entry.path().to_path_buf());
        }
        if fallback.is_none() && name.ends_with(".asi") {
            fallback = Some(entry.path().to_path_buf());
        }
    }
    fallback
}

/// Instala un paquete OptiScaler u OptiPatcher a partir de bytes ya descargados (100 % comprobable sin red).
pub fn install_package_from_bytes(
    config_dir: &Path,
    kind: PackageKind,
    version: &str,
    asset_name: &str,
    bytes: &[u8],
    expected_sha256: Option<&str>,
) -> Result<InstalledPackage> {
    if bytes.is_empty() {
        bail!("El paquete descargado de {} esta vacio.", kind.label());
    }
    let actual_sha256 = sha256_hex(bytes);
    if let Some(expected) = expected_sha256 {
        let exp = expected.trim().to_lowercase();
        if !exp.is_empty() && actual_sha256 != exp {
            bail!(
                "Fallo de verificacion SHA-256 en {} ({asset_name}): esperado {exp}, obtenido {actual_sha256}.",
                kind.label()
            );
        }
    }

    let base_kind = packages_root(config_dir).join(kind.folder_name());
    let ver_dir = base_kind.join(sanitize_version_dir(version));
    let staging = base_kind.join(format!(".staging-{}", now_ms()));
    if staging.exists() {
        let _ = fs::remove_dir_all(&staging);
    }
    fs::create_dir_all(&staging)?;

    let low = asset_name.to_lowercase();
    let extract_res = if low.ends_with(".zip") {
        extract_zip_safe(bytes, &staging)
    } else if low.ends_with(".7z") {
        extract_7z_via_system(bytes, &staging)
    } else if low.ends_with(".asi") && kind == PackageKind::OptiPatcher {
        fs::write(staging.join("OptiPatcher.asi"), bytes).map_err(Into::into)
    } else {
        Err(anyhow!("Formato de paquete no soportado: {asset_name}"))
    };
    if let Err(e) = extract_res {
        let _ = fs::remove_dir_all(&staging);
        return Err(e);
    }

    let payload_root = locate_payload_root(&staging);
    match kind {
        PackageKind::OptiScaler => {
            if find_optiscaler_core_dll(&payload_root).is_none() {
                let _ = fs::remove_dir_all(&staging);
                bail!("El paquete de OptiScaler ({asset_name}) no contiene OptiScaler.dll.");
            }
        }
        PackageKind::OptiPatcher => {
            if find_optipatcher_asi(&payload_root).is_none() {
                let _ = fs::remove_dir_all(&staging);
                bail!("El paquete de OptiPatcher ({asset_name}) no contiene ningun archivo .asi.");
            }
        }
    }

    if ver_dir.exists() {
        let _ = fs::remove_dir_all(&ver_dir);
    }
    if payload_root == staging {
        fs::rename(&staging, &ver_dir)?;
    } else {
        fs::rename(&payload_root, &ver_dir)?;
        let _ = fs::remove_dir_all(&staging);
    }

    let installed = InstalledPackage {
        version: version.to_string(),
        sha256: actual_sha256,
        asset_name: asset_name.to_string(),
        dir: ver_dir.to_string_lossy().to_string(),
        installed_ms: now_ms(),
        size_bytes: dir_size_bytes(&ver_dir),
    };

    let mut idx = load_packages_index(config_dir);
    match kind {
        PackageKind::OptiScaler => idx.optiscaler = Some(installed.clone()),
        PackageKind::OptiPatcher => idx.optipatcher = Some(installed.clone()),
    }
    save_packages_index(config_dir, &idx)?;
    Ok(installed)
}

/// Descarga e instala la ultima release oficial desde GitHub (`optiscaler/OptiScaler` u `optiscaler/OptiPatcher`).
pub fn download_latest_package(config_dir: &Path, kind: PackageKind) -> Result<InstalledPackage> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(12))
        .timeout_read(std::time::Duration::from_secs(45))
        .user_agent(HTTP_USER_AGENT)
        .build();

    let resp = agent
        .get(kind.api_url())
        .set("Accept", "application/vnd.github+json")
        .call()
        .with_context(|| format!("No se pudo consultar GitHub Releases para {}.", kind.label()))?;
    let json: serde_json::Value = resp
        .into_json()
        .context("Respuesta JSON invalida de GitHub Releases.")?;
    let asset = parse_github_release(&json, kind)?;

    let dl = agent
        .get(&asset.download_url)
        .call()
        .with_context(|| format!("No se pudo descargar {} ({}).", asset.asset_name, asset.tag_name))?;
    let mut bytes = Vec::new();
    dl.into_reader()
        .take(MAX_DOWNLOAD_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_DOWNLOAD_BYTES {
        bail!("El paquete {} supera el limite maximo permitido (128 MB).", asset.asset_name);
    }

    install_package_from_bytes(
        config_dir,
        kind,
        &asset.tag_name,
        &asset.asset_name,
        &bytes,
        asset.digest_sha256.as_deref(),
    )
}

/// Elimina la cache local de paquetes OptiScaler y OptiPatcher (no toca juegos ya instalados).
pub fn remove_cached_packages(config_dir: &Path) -> Result<OptiPackagesStatus> {
    let root = packages_root(config_dir);
    if root.exists() {
        fs::remove_dir_all(&root)?;
    }
    Ok(packages_status(config_dir))
}

/* ------------------------------------------------------------------ */
/* OptiScalerCompatibilityService                                      */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum CompatStatus {
    Verified,
    KnownIssues,
    Incompatible,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CompatRule {
    pub id: String,
    #[serde(default)]
    pub match_names: Vec<String>,
    #[serde(default)]
    pub steam_app_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommended_dll: Option<OptiDllChoice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommended_fg_type: Option<OptiFgType>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hudfix: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub needs_optipatcher: Option<bool>,
    pub status: CompatStatus,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OptiCompatCache {
    pub version: u32,
    pub updated_ms: i64,
    pub source: String,
    pub entries: Vec<CompatRule>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OptiCompatAdvice {
    pub status: CompatStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matched_rule: Option<String>,
    pub recommended_dll: OptiDllChoice,
    pub recommended_fg_type: OptiFgType,
    pub hudfix: bool,
    pub needs_optipatcher: bool,
    pub notes: String,
    pub from_cache: bool,
}

/// Reglas base integradas para titulos conocidos y casos frecuentes de OptiScaler (offline-first).
pub fn builtin_compat_rules() -> Vec<CompatRule> {
    vec![
        CompatRule {
            id: "cyberpunk-2077".into(),
            match_names: vec!["cyberpunk 2077".into(), "cyberpunk2077".into()],
            steam_app_ids: vec!["1091500".into()],
            recommended_dll: Some(OptiDllChoice::Winmm),
            recommended_fg_type: Some(OptiFgType::Nukems),
            hudfix: Some(false),
            needs_optipatcher: Some(false),
            status: CompatStatus::Verified,
            notes: "DLSS-G nativo soportado con Nukem FG y winmm.dll (evita conflictos con REDmod/ReShade).".into(),
        },
        CompatRule {
            id: "alan-wake-2".into(),
            match_names: vec!["alan wake 2".into(), "alanwake2".into()],
            steam_app_ids: vec![],
            recommended_dll: Some(OptiDllChoice::Dxgi),
            recommended_fg_type: Some(OptiFgType::Nukems),
            hudfix: Some(false),
            needs_optipatcher: Some(false),
            status: CompatStatus::Verified,
            notes: "Compatible en DX12 mediante dlssg-to-fsr3 (Nukem) sobre dxgi.dll.".into(),
        },
        CompatRule {
            id: "silent-hill-2".into(),
            match_names: vec!["silent hill 2".into(), "shproto".into()],
            steam_app_ids: vec!["2124490".into()],
            recommended_dll: Some(OptiDllChoice::Dxgi),
            recommended_fg_type: Some(OptiFgType::OptiFg),
            hudfix: Some(true),
            needs_optipatcher: Some(false),
            status: CompatStatus::Verified,
            notes: "Unreal Engine 5 DX12: OptiFG con HUDfix activo en Binaries/Win64.".into(),
        },
        CompatRule {
            id: "final-fantasy-xvi".into(),
            match_names: vec!["final fantasy xvi".into(), "ffxvi".into()],
            steam_app_ids: vec!["2515020".into()],
            recommended_dll: Some(OptiDllChoice::Dxgi),
            recommended_fg_type: Some(OptiFgType::OptiFg),
            hudfix: Some(true),
            needs_optipatcher: Some(false),
            status: CompatStatus::Verified,
            notes: "OptiFG recomendado en DX12 con HUDfix para evitar parpadeo en textos de interfaz.".into(),
        },
        CompatRule {
            id: "black-myth-wukong".into(),
            match_names: vec!["black myth wukong".into(), "b1-win64-shipping".into()],
            steam_app_ids: vec!["2358720".into()],
            recommended_dll: Some(OptiDllChoice::Dxgi),
            recommended_fg_type: Some(OptiFgType::OptiFg),
            hudfix: Some(true),
            needs_optipatcher: Some(false),
            status: CompatStatus::Verified,
            notes: "UE5 DX12: desplegar en b1/Binaries/Win64 con HUDfix activo.".into(),
        },
        CompatRule {
            id: "stalker-2".into(),
            match_names: vec!["stalker 2".into(), "s.t.a.l.k.e.r. 2".into(), "stalker2".into()],
            steam_app_ids: vec!["1643320".into()],
            recommended_dll: Some(OptiDllChoice::Winmm),
            recommended_fg_type: Some(OptiFgType::OptiFg),
            hudfix: Some(true),
            needs_optipatcher: Some(false),
            status: CompatStatus::Verified,
            notes: "winmm.dll evita conflictos en versiones Game Pass/WinGDK y Steam.".into(),
        },
        CompatRule {
            id: "expedition-33".into(),
            match_names: vec!["clair obscur".into(), "expedition 33".into(), "sandfall".into()],
            steam_app_ids: vec!["1903340".into()],
            recommended_dll: Some(OptiDllChoice::Dxgi),
            recommended_fg_type: Some(OptiFgType::OptiFg),
            hudfix: Some(true),
            needs_optipatcher: Some(false),
            status: CompatStatus::Verified,
            notes: "UE5 DX12: OptiFG + HUDfix en Sandfall/Binaries/Win64.".into(),
        },
    ]
}

fn compat_cache_path(config_dir: &Path) -> PathBuf {
    framegen_root(config_dir).join(COMPAT_CACHE_FILE)
}

pub fn load_compat_cache(config_dir: &Path) -> Option<OptiCompatCache> {
    let raw = fs::read_to_string(compat_cache_path(config_dir)).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn save_compat_cache(config_dir: &Path, cache: &OptiCompatCache) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(cache)?;
    write_atomic(&compat_cache_path(config_dir), &bytes)
}

/// Sincroniza la cache de compatibilidad de OptiScaler con GitHub (si el remoto no publica JSON
/// estructurado, refresca la cache local con las reglas base verificadas sin fallar).
pub fn sync_compat_cache(config_dir: &Path) -> Result<OptiCompatCache> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(8))
        .timeout_read(std::time::Duration::from_secs(15))
        .user_agent(HTTP_USER_AGENT)
        .build();

    let mut merged = builtin_compat_rules();
    let mut source = "builtin".to_string();

    for url in OPTISCALER_COMPAT_URLS {
        if let Ok(resp) = agent.get(url).call() {
            if let Ok(remote_rules) = resp.into_json::<Vec<CompatRule>>() {
                if !remote_rules.is_empty() {
                    let mut seen: HashSet<String> = remote_rules.iter().map(|r| r.id.clone()).collect();
                    let mut out = remote_rules;
                    for b in merged {
                        if seen.insert(b.id.clone()) {
                            out.push(b);
                        }
                    }
                    merged = out;
                    source = (*url).to_string();
                    break;
                }
            }
        }
    }

    let cache = OptiCompatCache {
        version: 1,
        updated_ms: now_ms(),
        source,
        entries: merged,
    };
    save_compat_cache(config_dir, &cache)?;
    Ok(cache)
}

fn norm_title(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn dll_choice_from_str(name: &str) -> OptiDllChoice {
    match name.to_lowercase().as_str() {
        "winmm.dll" | "winmm" => OptiDllChoice::Winmm,
        "version.dll" | "version" => OptiDllChoice::Version,
        _ => OptiDllChoice::Dxgi,
    }
}

/// Devuelve recomendacion de compatibilidad combinando cache local, reglas base y resultado del escaner.
pub fn advise_compat(
    config_dir: &Path,
    game_name: &str,
    steam_app_id: Option<&str>,
    scan: Option<&GameScanReport>,
) -> OptiCompatAdvice {
    if let Some(s) = scan {
        if s.has_anti_cheat() {
            let names: Vec<&str> = s.anti_cheat.iter().map(|h| h.kind.label()).collect();
            return OptiCompatAdvice {
                status: CompatStatus::Incompatible,
                matched_rule: None,
                recommended_dll: OptiDllChoice::Auto,
                recommended_fg_type: OptiFgType::NoFg,
                hudfix: false,
                needs_optipatcher: false,
                notes: format!(
                    "Anti-Cheat detectado ({}). OptiScaler esta bloqueado por seguridad; usa Lossless Scaling.",
                    names.join(", ")
                ),
                from_cache: false,
            };
        }
    }

    let cache = load_compat_cache(config_dir);
    let from_cache = cache.is_some();
    let rules = cache
        .map(|c| c.entries)
        .unwrap_or_else(builtin_compat_rules);

    let norm_game = norm_title(game_name);
    let norm_exe = scan
        .and_then(|s| s.real_exe_path.as_deref())
        .and_then(|p| Path::new(p).file_stem())
        .map(|s| norm_title(&s.to_string_lossy()))
        .unwrap_or_default();

    let matched = rules.into_iter().find(|r| {
        if let Some(app_id) = steam_app_id {
            if r.steam_app_ids.iter().any(|id| id == app_id) {
                return true;
            }
        }
        r.match_names.iter().any(|pat| {
            let np = norm_title(pat);
            !np.is_empty() && (norm_game.contains(&np) || (!norm_exe.is_empty() && norm_exe.contains(&np)))
        })
    });

    let scan_dll = scan
        .map(|s| dll_choice_from_str(s.recommended_opti_dll()))
        .unwrap_or(OptiDllChoice::Dxgi);
    let scan_fg = if scan.is_some_and(GameScanReport::has_dlssg) {
        OptiFgType::Nukems
    } else {
        OptiFgType::OptiFg
    };

    if let Some(rule) = matched {
        let mut dll = rule.recommended_dll.unwrap_or(scan_dll);
        // Si ya existe dxgi.dll o es Game Pass, priorizar winmm.dll para no colisionar.
        if dll == OptiDllChoice::Dxgi && scan.is_some_and(|s| s.existing_dxgi_dll || s.is_game_pass) {
            dll = OptiDllChoice::Winmm;
        }
        let fg_type = rule.recommended_fg_type.unwrap_or(scan_fg);
        let hudfix = rule.hudfix.unwrap_or(fg_type == OptiFgType::OptiFg);
        return OptiCompatAdvice {
            status: rule.status,
            matched_rule: Some(rule.id),
            recommended_dll: dll,
            recommended_fg_type: fg_type,
            hudfix,
            needs_optipatcher: rule.needs_optipatcher.unwrap_or(false),
            notes: rule.notes,
            from_cache,
        };
    }

    let (status, notes) = match scan {
        Some(s) if s.optiscaler_eligible() => (
            CompatStatus::Verified,
            format!(
                "Compatible por escaner local (DX12 + {}, DLL recomendada: {}).",
                s.upscalers.iter().map(|u| u.label()).collect::<Vec<_>>().join("/"),
                s.recommended_opti_dll()
            ),
        ),
        Some(s) if !s.has_native_upscaler() => (
            CompatStatus::KnownIssues,
            "No se detecto DLSS/FSR/XeSS nativo. Se recomienda Lossless Scaling para este juego.".into(),
        ),
        Some(s) if !s.dx12_hint => (
            CompatStatus::KnownIssues,
            "No se detecto DirectX 12; OptiFG requiere DX12. Lossless Scaling suele funcionar mejor aqui.".into(),
        ),
        _ => (
            CompatStatus::Unknown,
            "Sin datos locales suficientes; puedes probar instalando OptiScaler o usar Lossless Scaling.".into(),
        ),
    };

    OptiCompatAdvice {
        status,
        matched_rule: None,
        recommended_dll: scan_dll,
        recommended_fg_type: scan_fg,
        hudfix: scan_fg == OptiFgType::OptiFg,
        needs_optipatcher: false,
        notes,
        from_cache,
    }
}

/// Refina un `OptiScalerPlan` con las recomendaciones de compatibilidad solo en campos dejados en `Auto`.
pub fn apply_compat_to_plan(plan: &mut OptiScalerPlan, pref: &FrameGenPref, compat: &OptiCompatAdvice) {
    if compat.matched_rule.is_none() {
        return;
    }
    if pref.advanced.opti_dll == OptiDllChoice::Auto {
        if let Some(dll) = compat.recommended_dll.as_filename() {
            plan.dll_name = dll.to_string();
        }
    }
    if pref.advanced.opti_fg_type == OptiFgType::Auto {
        plan.fg_type = compat.recommended_fg_type;
    }
    if pref.advanced.opti_hudfix.is_none() {
        plan.hudfix = compat.hudfix;
    }
}

/* ------------------------------------------------------------------ */
/* Parcheo quirurgico y verificacion de OptiScaler.ini                 */
/* ------------------------------------------------------------------ */

fn expected_ini_entries(plan: &OptiScalerPlan) -> Vec<(&'static str, &'static str, String)> {
    let limit = match plan.framerate_limit_final {
        Some(fps) if fps > 0 => format!("{fps}.0"),
        _ => "0.0".to_string(),
    };
    let optifg_enabled = if plan.fg_type == OptiFgType::OptiFg { "true" } else { "false" };
    let hudfix = if plan.hudfix { "true" } else { "false" };
    let flip = if plan.disable_flip_metering { "true" } else { "false" };
    let spoof_hags = if plan.spoof_hags { "true" } else { "auto" };
    let asi = if plan.load_asi_plugins { "true" } else { "false" };
    vec![
        ("FrameGen", "FGType", plan.fg_type.as_ini_value().to_string()),
        ("OptiFG", "Enabled", optifg_enabled.to_string()),
        ("OptiFG", "HUDfix", hudfix.to_string()),
        ("OptiFG", "DisableFlipMetering", flip.to_string()),
        ("Menu", "OverlayMenu", "true".to_string()),
        ("Framerate", "FramerateLimit", limit),
        ("fakenvapi", "ForceReflex", plan.force_reflex.to_string()),
        ("Spoofing", "SpoofHAGS", spoof_hags.to_string()),
        ("Plugins", "LoadAsiPlugins", asi.to_string()),
        ("Log", "LogToFile", "true".to_string()),
    ]
}

fn parse_section_header(line: &str) -> Option<&str> {
    let trimmed = line.trim();
    if trimmed.starts_with('[') && trimmed.ends_with(']') && trimmed.len() >= 3 {
        Some(trimmed[1..trimmed.len() - 1].trim())
    } else {
        None
    }
}

fn parse_kv_line(line: &str) -> Option<(&str, &str)> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with(';') || trimmed.starts_with('#') || trimmed.starts_with('[') {
        return None;
    }
    let eq = trimmed.find('=')?;
    let key = trimmed[..eq].trim();
    if key.is_empty() {
        return None;
    }
    let raw_val = trimmed[eq + 1..].trim();
    // Recortar comentario en linea si existe (`; ...` o `# ...`).
    let val = raw_val
        .split([';', '#'])
        .next()
        .unwrap_or("")
        .trim();
    Some((key, val))
}

fn upsert_ini_key(lines: &mut Vec<String>, section: &str, key: &str, value: &str) {
    let mut sec_start: Option<usize> = None;
    let mut sec_end: usize = lines.len();

    for (i, line) in lines.iter().enumerate() {
        if let Some(sec) = parse_section_header(line) {
            if sec_start.is_some() {
                sec_end = i;
                break;
            }
            if sec.eq_ignore_ascii_case(section) {
                sec_start = Some(i);
            }
        }
    }

    if let Some(start) = sec_start {
        for line in &mut lines[(start + 1)..sec_end] {
            if let Some((k, _)) = parse_kv_line(line) {
                if k.eq_ignore_ascii_case(key) {
                    *line = format!("{key} = {value}");
                    return;
                }
            }
        }
        // Insertar justo antes de las lineas vacias finales de esta seccion.
        let mut insert_at = sec_end;
        while insert_at > start + 1 && lines[insert_at - 1].trim().is_empty() {
            insert_at -= 1;
        }
        lines.insert(insert_at, format!("{key} = {value}"));
    } else {
        if !lines.is_empty() && !lines.last().unwrap().trim().is_empty() {
            lines.push(String::new());
        }
        lines.push(format!("[{section}]"));
        lines.push(format!("{key} = {value}"));
    }
}

/// Parchea quirurgicamente `OptiScaler.ini` aplicando todos los parametros del `OptiScalerPlan`,
/// preservando comentarios, secciones desconocidas y estilo de saltos de linea.
pub fn patch_optiscaler_ini(existing: &str, plan: &OptiScalerPlan) -> String {
    let eol = if existing.contains("\r\n") || existing.is_empty() {
        "\r\n"
    } else {
        "\n"
    };

    let mut lines: Vec<String> = if existing.is_empty() {
        vec!["; Generado y gestionado por Visor de capturas".to_string()]
    } else {
        existing
            .split('\n')
            .map(|l| l.strip_suffix('\r').unwrap_or(l).to_string())
            .collect()
    };

    // Eliminar linea vacia final sobrante para evitar crecimiento progresivo al re-parchear.
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }

    for (sec, key, val) in expected_ini_entries(plan) {
        upsert_ini_key(&mut lines, sec, key, &val);
    }

    let mut out = lines.join(eol);
    out.push_str(eol);
    out
}

/// Lee el valor de `(section, key)` dentro de un `OptiScaler.ini` (insensible a mayusculas).
pub fn parse_ini_value(ini: &str, section: &str, key: &str) -> Option<String> {
    let mut cur_sec = String::new();
    for raw in ini.lines() {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if let Some(sec) = parse_section_header(line) {
            cur_sec = sec.to_string();
            continue;
        }
        if cur_sec.eq_ignore_ascii_case(section) {
            if let Some((k, v)) = parse_kv_line(line) {
                if k.eq_ignore_ascii_case(key) {
                    return Some(v.to_string());
                }
            }
        }
    }
    None
}

/// Verifica que `OptiScaler.ini` contiene todas las claves requeridas por `plan`.
/// Devuelve una lista vacia si todo coincide exactamente.
pub fn verify_optiscaler_ini(ini: &str, plan: &OptiScalerPlan) -> Vec<String> {
    let mut issues = Vec::new();
    for (sec, key, expected) in expected_ini_entries(plan) {
        match parse_ini_value(ini, sec, key) {
            Some(actual) if actual.eq_ignore_ascii_case(&expected) => {}
            Some(actual) => issues.push(format!("[{sec}] {key}: esperado '{expected}', encontrado '{actual}'")),
            None => issues.push(format!("[{sec}] {key}: falta la clave (esperado '{expected}')")),
        }
    }
    issues
}

/* ------------------------------------------------------------------ */
/* OptiScalerDeployer (despliegue, verificacion, reparacion, limpieza) */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum OptiInstallState {
    Healthy,
    IniModified,
    NeedsRepair,
    Missing,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OptiInstallHealth {
    pub state: OptiInstallState,
    pub missing_files: Vec<String>,
    pub modified_files: Vec<String>,
    pub ini_modified: bool,
    pub ini_issues: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OptiDeployOutcome {
    pub manifest: OptiScalerManifest,
    pub ini_verified: bool,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UninstallReport {
    pub removed_files: Vec<String>,
    pub restored_backups: Vec<String>,
    pub warnings: Vec<String>,
}

fn validate_dll_name(dll: &str) -> Result<String> {
    let low = dll.trim().to_lowercase();
    match low.as_str() {
        "dxgi.dll" | "winmm.dll" | "version.dll" | "nvngx.dll" => Ok(low),
        _ => bail!("Nombre de DLL de inyeccion no permitido: {dll}"),
    }
}

fn backup_existing_file(
    target_dir: &Path,
    rel_path: &str,
    backups: &mut Vec<OptiScalerBackupEntry>,
) -> Result<()> {
    let dest = target_dir.join(rel_path);
    if !dest.is_file() {
        return Ok(());
    }
    // Buscar un nombre de respaldo que no pise ningun backup previo.
    let mut candidate = format!("{rel_path}{BACKUP_SUFFIX}");
    let mut n = 1u32;
    while target_dir.join(&candidate).exists() {
        candidate = format!("{rel_path}{BACKUP_SUFFIX}.{n}");
        n += 1;
    }
    let bak_abs = target_dir.join(&candidate);
    if let Some(parent) = bak_abs.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::rename(&dest, &bak_abs).with_context(|| {
        format!(
            "No se pudo respaldar {} en {} antes de desplegar OptiScaler.",
            dest.display(),
            bak_abs.display()
        )
    })?;
    backups.push(OptiScalerBackupEntry {
        relative_path: rel_path.to_string(),
        backup_path: candidate,
    });
    Ok(())
}

fn should_skip_support_file(rel: &str) -> bool {
    let low = rel.to_lowercase();
    let file_name = Path::new(&low)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    matches!(
        file_name,
        "optiscaler.dll" | "optiscaler.ini" | "nvngx.dll" | "dxgi.dll" | "winmm.dll" | "version.dll"
    ) || file_name.ends_with(".bat")
        || file_name.ends_with(".cmd")
        || file_name.ends_with(".sh")
        || file_name.ends_with(".md")
        || file_name.ends_with(".txt")
        || file_name.ends_with(".ps1")
}

/// Despliega OptiScaler (+ `OptiPatcher.asi` si esta activado y descargado) en `target_dir`,
/// creando respaldo `.visor-bak` de cualquier fichero previo, parcheando/verificando `OptiScaler.ini`
/// y emitiendo un `OptiScalerManifest` con SHA-256 de todos los archivos desplegados.
pub fn deploy(
    config_dir: &Path,
    target_dir: &Path,
    plan: &OptiScalerPlan,
    existing_manifest: Option<&OptiScalerManifest>,
    scan: Option<&GameScanReport>,
) -> Result<OptiDeployOutcome> {
    if let Some(s) = scan {
        if s.has_anti_cheat() {
            let names: Vec<&str> = s.anti_cheat.iter().map(|h| h.kind.label()).collect();
            bail!(
                "Bloqueado por seguridad Anti-Cheat ({}): no se permite instalar OptiScaler en este juego.",
                names.join(", ")
            );
        }
    }
    if !target_dir.is_dir() {
        bail!("La carpeta de inyeccion no existe: {}", target_dir.display());
    }

    let idx = load_packages_index(config_dir);
    let opti_pkg = idx.optiscaler.ok_or_else(|| {
        anyhow!("OptiScaler no esta descargado todavia. Descargalo en Ajustes o pulsa Instalar de nuevo.")
    })?;
    let opti_pkg_dir = PathBuf::from(&opti_pkg.dir);
    let core_dll = find_optiscaler_core_dll(&opti_pkg_dir)
        .ok_or_else(|| anyhow!("No se encontro OptiScaler.dll dentro del paquete local {}.", opti_pkg.version))?;

    let dll_name = validate_dll_name(&plan.dll_name)?;
    let mut warnings = Vec::new();

    // Si ya habia una instalacion previa gestionada por el visor, limpiarla primero para restaurar
    // las DLLs originales antes de volver a respaldar y desplegar (idempotente para Reparar / cambiar DLL).
    if let Some(prev) = existing_manifest {
        let rep = uninstall(prev)?;
        warnings.extend(rep.warnings);
    }

    let mut deployed_files: Vec<OptiScalerFileEntry> = Vec::new();
    let mut backups: Vec<OptiScalerBackupEntry> = Vec::new();

    // 1) Desplegar la DLL principal con el nombre elegido (dxgi.dll / winmm.dll / version.dll).
    backup_existing_file(target_dir, &dll_name, &mut backups)?;
    let dll_dest = target_dir.join(&dll_name);
    fs::copy(&core_dll, &dll_dest)
        .with_context(|| format!("No se pudo copiar {} a {}", core_dll.display(), dll_dest.display()))?;
    deployed_files.push(OptiScalerFileEntry {
        relative_path: dll_name.clone(),
        sha256: sha256_file(&dll_dest)?,
    });

    // 2) Desplegar archivos de soporte del paquete (p. ej. D3D12_Optiscaler/, dlssg_to_fsr3...).
    for entry in WalkDir::new(&opti_pkg_dir).max_depth(4).into_iter().flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        let Ok(rel_os) = entry.path().strip_prefix(&opti_pkg_dir) else { continue };
        let rel = normalize_rel_path(rel_os);
        if should_skip_support_file(&rel) || rel.eq_ignore_ascii_case(&dll_name) {
            continue;
        }
        backup_existing_file(target_dir, &rel, &mut backups)?;
        let dest = target_dir.join(&rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(entry.path(), &dest)?;
        deployed_files.push(OptiScalerFileEntry {
            relative_path: rel,
            sha256: sha256_file(&dest)?,
        });
    }

    // 3) Construir, parchear y verificar OptiScaler.ini.
    let template_ini = fs::read_to_string(opti_pkg_dir.join("OptiScaler.ini")).unwrap_or_default();
    let patched_ini = patch_optiscaler_ini(&template_ini, plan);
    let ini_issues = verify_optiscaler_ini(&patched_ini, plan);
    if !ini_issues.is_empty() {
        bail!("Error interno verificando OptiScaler.ini: {}", ini_issues.join("; "));
    }
    backup_existing_file(target_dir, "OptiScaler.ini", &mut backups)?;
    let ini_dest = target_dir.join("OptiScaler.ini");
    write_atomic(&ini_dest, patched_ini.as_bytes())?;
    deployed_files.push(OptiScalerFileEntry {
        relative_path: "OptiScaler.ini".into(),
        sha256: sha256_hex(patched_ini.as_bytes()),
    });

    // 4) Opcional: desplegar OptiPatcher.asi si LoadAsiPlugins esta activo y el paquete existe.
    let mut optipatcher_version: Option<String> = None;
    if plan.load_asi_plugins {
        if let Some(patcher_pkg) = idx.optipatcher {
            let pdir = PathBuf::from(&patcher_pkg.dir);
            if let Some(asi_src) = find_optipatcher_asi(&pdir) {
                let rel = "plugins/OptiPatcher.asi".to_string();
                backup_existing_file(target_dir, &rel, &mut backups)?;
                let dest = target_dir.join(&rel);
                if let Some(parent) = dest.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::copy(&asi_src, &dest)?;
                deployed_files.push(OptiScalerFileEntry {
                    relative_path: rel,
                    sha256: sha256_file(&dest)?,
                });
                optipatcher_version = Some(patcher_pkg.version);
            } else {
                warnings.push("El paquete local de OptiPatcher no contiene ningun .asi.".into());
            }
        } else {
            warnings.push(
                "OptiPatcher esta activado en Avanzado, pero no esta descargado. Descargalo desde Ajustes generales."
                    .into(),
            );
        }
    }

    let manifest = OptiScalerManifest {
        target_dir: target_dir.to_string_lossy().to_string(),
        optiscaler_version: opti_pkg.version,
        optipatcher_version,
        injection_dll_name: dll_name,
        launch_args_added: Vec::new(),
        files: deployed_files,
        original_backups: backups,
        installed_ms: now_ms(),
    };

    // Guardar copia JSON del manifiesto junto al despliegue (se limpia al desinstalar).
    let manifest_json = serde_json::to_vec_pretty(&manifest)?;
    write_atomic(&target_dir.join(MANIFEST_FILENAME), &manifest_json)?;

    Ok(OptiDeployOutcome {
        manifest,
        ini_verified: true,
        warnings,
    })
}

/// Sincroniza `OptiScaler.ini` justo antes de arrancar el juego (por si cambio el monitor/Hz,
/// HAGS o el limite de FPS) y actualiza su SHA-256 en el manifiesto.
pub fn sync_ini_before_launch(manifest: &mut OptiScalerManifest, plan: &OptiScalerPlan) -> Result<bool> {
    let target_dir = Path::new(&manifest.target_dir);
    let ini_path = target_dir.join("OptiScaler.ini");
    if !ini_path.is_file() {
        return Ok(false);
    }
    let current = fs::read_to_string(&ini_path)?;
    if verify_optiscaler_ini(&current, plan).is_empty() {
        return Ok(false);
    }
    let patched = patch_optiscaler_ini(&current, plan);
    let issues = verify_optiscaler_ini(&patched, plan);
    if !issues.is_empty() {
        bail!("Error verificando OptiScaler.ini en pre-arranque: {}", issues.join("; "));
    }
    write_atomic(&ini_path, patched.as_bytes())?;
    let new_sha = sha256_hex(patched.as_bytes());
    if let Some(entry) = manifest
        .files
        .iter_mut()
        .find(|f| f.relative_path.eq_ignore_ascii_case("OptiScaler.ini"))
    {
        entry.sha256 = new_sha;
    }
    let manifest_json = serde_json::to_vec_pretty(manifest)?;
    let _ = write_atomic(&target_dir.join(MANIFEST_FILENAME), &manifest_json);
    Ok(true)
}

/// Verifica la integridad de una instalacion existente de OptiScaler frente a su manifiesto y plan.
pub fn verify_installation(manifest: &OptiScalerManifest, plan: Option<&OptiScalerPlan>) -> OptiInstallHealth {
    let target_dir = Path::new(&manifest.target_dir);
    let mut missing_files = Vec::new();
    let mut modified_files = Vec::new();
    let mut ini_modified = false;

    for entry in &manifest.files {
        let p = target_dir.join(&entry.relative_path);
        if !p.is_file() {
            missing_files.push(entry.relative_path.clone());
            continue;
        }
        match sha256_file(&p) {
            Ok(actual) if actual == entry.sha256 => {}
            Ok(_) => {
                if entry.relative_path.eq_ignore_ascii_case("OptiScaler.ini") {
                    ini_modified = true;
                } else {
                    modified_files.push(entry.relative_path.clone());
                }
            }
            Err(_) => missing_files.push(entry.relative_path.clone()),
        }
    }

    let ini_issues = match plan {
        Some(p) => match fs::read_to_string(target_dir.join("OptiScaler.ini")) {
            Ok(text) => verify_optiscaler_ini(&text, p),
            Err(_) => vec!["No se pudo leer OptiScaler.ini".into()],
        },
        None => Vec::new(),
    };

    let state = if !manifest.files.is_empty() && missing_files.len() == manifest.files.len() {
        OptiInstallState::Missing
    } else if !missing_files.is_empty() || !modified_files.is_empty() || !ini_issues.is_empty() {
        OptiInstallState::NeedsRepair
    } else if ini_modified {
        OptiInstallState::IniModified
    } else {
        OptiInstallState::Healthy
    };

    OptiInstallHealth {
        state,
        missing_files,
        modified_files,
        ini_modified,
        ini_issues,
    }
}

/// Desinstalacion 1-clic de OptiScaler usando el manifiesto: elimina todos los ficheros desplegados,
/// borra logs/manifiesto en disco, limpia subcarpetas vacias creadas y restaura todos los `.visor-bak`.
pub fn uninstall(manifest: &OptiScalerManifest) -> Result<UninstallReport> {
    let target_dir = Path::new(&manifest.target_dir);
    let mut removed_files = Vec::new();
    let mut restored_backups = Vec::new();
    let mut warnings = Vec::new();
    let mut touched_dirs: HashSet<PathBuf> = HashSet::new();

    for entry in &manifest.files {
        let p = target_dir.join(&entry.relative_path);
        if p.is_file() {
            match fs::remove_file(&p) {
                Ok(()) => {
                    removed_files.push(entry.relative_path.clone());
                    if let Some(parent) = p.parent() {
                        if parent != target_dir {
                            touched_dirs.insert(parent.to_path_buf());
                        }
                    }
                }
                Err(e) => warnings.push(format!("No se pudo borrar {}: {e}", entry.relative_path)),
            }
        }
    }

    // Limpiar tambien artefactos generados en ejecucion por OptiScaler y el manifiesto local.
    for extra in ["OptiScaler.log", MANIFEST_FILENAME] {
        let p = target_dir.join(extra);
        if p.is_file() && fs::remove_file(&p).is_ok() {
            removed_files.push(extra.to_string());
        }
    }

    // Restaurar todos los respaldos de DLLs / INI originales del juego.
    for bak in &manifest.original_backups {
        let src = target_dir.join(&bak.backup_path);
        let dst = target_dir.join(&bak.relative_path);
        if !src.is_file() {
            warnings.push(format!(
                "No se encontro el respaldo {} para restaurar {}.",
                bak.backup_path, bak.relative_path
            ));
            continue;
        }
        if dst.exists() {
            let _ = fs::remove_file(&dst);
        }
        if let Some(parent) = dst.parent() {
            let _ = fs::create_dir_all(parent);
        }
        match fs::rename(&src, &dst) {
            Ok(()) => restored_backups.push(bak.relative_path.clone()),
            Err(_) => match fs::copy(&src, &dst).and_then(|_| fs::remove_file(&src)) {
                Ok(()) => restored_backups.push(bak.relative_path.clone()),
                Err(e) => warnings.push(format!("No se pudo restaurar {}: {e}", bak.relative_path)),
            },
        }
    }

    // Eliminar subcarpetas que quedaron vacias (de mas profunda a mas superficial).
    let mut dirs: Vec<PathBuf> = touched_dirs.into_iter().collect();
    dirs.sort_by(|a, b| b.components().count().cmp(&a.components().count()));
    for d in dirs {
        let mut cur = d;
        while cur != target_dir && cur.starts_with(target_dir) {
            if fs::remove_dir(&cur).is_err() {
                break;
            }
            match cur.parent() {
                Some(p) => cur = p.to_path_buf(),
                None => break,
            }
        }
    }

    Ok(UninstallReport {
        removed_files,
        restored_backups,
        warnings,
    })
}

/// Reparacion 1-clic: reinstala limpiamente OptiScaler y re-aplica `OptiScaler.ini` sin perder backups originales.
pub fn repair(
    config_dir: &Path,
    target_dir: &Path,
    plan: &OptiScalerPlan,
    existing_manifest: Option<&OptiScalerManifest>,
    scan: Option<&GameScanReport>,
) -> Result<OptiDeployOutcome> {
    deploy(config_dir, target_dir, plan, existing_manifest, scan)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::framegen::router::RoutedPlan;
    use crate::framegen::scanner::{AntiCheatHit, AntiCheatKind, GameEngineKind, UpscalerDll};
    use crate::framegen::{FgEngine, FgMode, FpsCapPref};
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    fn make_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut w = zip::ZipWriter::new(&mut buf);
            let opts = SimpleFileOptions::default();
            for (name, data) in entries {
                w.start_file(*name, opts).unwrap();
                w.write_all(data).unwrap();
            }
            w.finish().unwrap();
        }
        buf.into_inner()
    }

    fn sample_opti_plan(target: &Path) -> OptiScalerPlan {
        OptiScalerPlan {
            injection_dir: Some(target.to_string_lossy().to_string()),
            dll_name: "dxgi.dll".into(),
            fg_type: OptiFgType::OptiFg,
            hudfix: true,
            load_asi_plugins: true,
            spoof_hags: true,
            force_reflex: 2,
            disable_flip_metering: true,
            framerate_limit_final: Some(116),
            warnings: vec![],
        }
    }

    #[test]
    fn github_release_asset_selection_and_sha256_extraction() {
        let digest = "a".repeat(64);
        let rel = serde_json::json!({
            "tag_name": "v0.7.9",
            "body": format!("Checksums:\n`{}` OptiScaler_v0.7.9.7z", "b".repeat(64)),
            "assets": [
                { "name": "OptiScaler_v0.7.9_debug.zip", "browser_download_url": "https://example/debug.zip", "size": 10 },
                { "name": "OptiScaler_v0.7.9.7z", "browser_download_url": "https://example/opti.7z", "size": 200 },
                { "name": "OptiScaler_v0.7.9.zip", "browser_download_url": "https://example/opti.zip", "size": 300, "digest": format!("sha256:{digest}") }
            ]
        });
        let asset = parse_github_release(&rel, PackageKind::OptiScaler).unwrap();
        assert_eq!(asset.tag_name, "v0.7.9");
        assert_eq!(asset.asset_name, "OptiScaler_v0.7.9.zip");
        assert_eq!(asset.digest_sha256.as_deref(), Some(digest.as_str()));

        // OptiPatcher acepta .asi directo si no hay .zip.
        let body_sha = "c".repeat(64);
        let patcher_rel = serde_json::json!({
            "tag_name": "v0.3.2",
            "body": format!("{body_sha}  OptiPatcher.asi"),
            "assets": [
                { "name": "OptiPatcher.pdb", "browser_download_url": "https://example/p.pdb", "size": 50 },
                { "name": "OptiPatcher.asi", "browser_download_url": "https://example/p.asi", "size": 120 }
            ]
        });
        let p_asset = parse_github_release(&patcher_rel, PackageKind::OptiPatcher).unwrap();
        assert_eq!(p_asset.asset_name, "OptiPatcher.asi");
        assert_eq!(p_asset.digest_sha256.as_deref(), Some(body_sha.as_str()));
    }

    #[test]
    fn package_install_verifies_sha256_and_rejects_traversal() {
        let cfg = tempfile::tempdir().unwrap();
        let good_zip = make_zip(&[
            ("OptiScaler_v0.7.9/OptiScaler.dll", b"MOCK-OPTISCALER-DLL-BYTES"),
            ("OptiScaler_v0.7.9/OptiScaler.ini", b"[Menu]\r\nOverlayMenu = false\r\n"),
            ("OptiScaler_v0.7.9/D3D12_Optiscaler/helper.dll", b"HELPER-BYTES"),
        ]);
        let good_sha = sha256_hex(&good_zip);

        // SHA-256 incorrecto se rechaza.
        let err = install_package_from_bytes(
            cfg.path(),
            PackageKind::OptiScaler,
            "v0.7.9",
            "OptiScaler_v0.7.9.zip",
            &good_zip,
            Some(&"0".repeat(64)),
        )
        .unwrap_err();
        assert!(err.to_string().contains("SHA-256"));

        // Path traversal se rechaza sin dejar restos.
        let evil_zip = make_zip(&[
            ("../escape.dll", b"EVIL"),
            ("OptiScaler.dll", b"DLL"),
        ]);
        assert!(install_package_from_bytes(
            cfg.path(),
            PackageKind::OptiScaler,
            "v0.7.9",
            "evil.zip",
            &evil_zip,
            None,
        )
        .is_err());

        // Instalacion valida registra version y SHA-256.
        let installed = install_package_from_bytes(
            cfg.path(),
            PackageKind::OptiScaler,
            "v0.7.9",
            "OptiScaler_v0.7.9.zip",
            &good_zip,
            Some(&good_sha),
        )
        .unwrap();
        assert_eq!(installed.version, "v0.7.9");
        assert_eq!(installed.sha256, good_sha);
        assert!(Path::new(&installed.dir).join("OptiScaler.dll").is_file());

        // OptiPatcher .asi directo tambien se instala.
        let patcher = install_package_from_bytes(
            cfg.path(),
            PackageKind::OptiPatcher,
            "v0.3.2",
            "OptiPatcher.asi",
            b"MOCK-ASI",
            None,
        )
        .unwrap();
        assert_eq!(patcher.version, "v0.3.2");

        let st = packages_status(cfg.path());
        assert!(st.optiscaler.is_some());
        assert!(st.optipatcher.is_some());

        let cleared = remove_cached_packages(cfg.path()).unwrap();
        assert!(cleared.optiscaler.is_none());
        assert!(cleared.optipatcher.is_none());
    }

    #[test]
    fn ini_patching_preserves_comments_unknown_keys_and_verifies() {
        let original = concat!(
            "; Comentario superior del usuario\r\n",
            "[Menu]\r\n",
            "OverlayMenu = false\r\n",
            "ShortcutKey = 0x2D\r\n",
            "\r\n",
            "[spoofing]\r\n",
            "; No tocar este comentario\r\n",
            "SpoofHAGS = auto\r\n",
            "CustomVendor = 1\r\n",
            "\r\n",
            "[CustomUserSection]\r\n",
            "KeepMe = 42\r\n",
        );
        let dir = tempfile::tempdir().unwrap();
        let plan = sample_opti_plan(dir.path());
        let patched = patch_optiscaler_ini(original, &plan);

        assert!(patched.contains("\r\n"), "Debe conservar finales CRLF");
        assert!(patched.contains("; Comentario superior del usuario"));
        assert!(patched.contains("; No tocar este comentario"));
        assert_eq!(parse_ini_value(&patched, "Menu", "ShortcutKey").as_deref(), Some("0x2D"));
        assert_eq!(parse_ini_value(&patched, "Spoofing", "CustomVendor").as_deref(), Some("1"));
        assert_eq!(parse_ini_value(&patched, "CustomUserSection", "KeepMe").as_deref(), Some("42"));
        assert_eq!(parse_ini_value(&patched, "FrameGen", "FGType").as_deref(), Some("optifg"));
        assert_eq!(parse_ini_value(&patched, "OptiFG", "Enabled").as_deref(), Some("true"));
        assert_eq!(parse_ini_value(&patched, "OptiFG", "HUDfix").as_deref(), Some("true"));
        assert_eq!(parse_ini_value(&patched, "OptiFG", "DisableFlipMetering").as_deref(), Some("true"));
        assert_eq!(parse_ini_value(&patched, "Menu", "OverlayMenu").as_deref(), Some("true"));
        assert_eq!(parse_ini_value(&patched, "Framerate", "FramerateLimit").as_deref(), Some("116.0"));
        assert_eq!(parse_ini_value(&patched, "fakenvapi", "ForceReflex").as_deref(), Some("2"));
        assert_eq!(parse_ini_value(&patched, "Spoofing", "SpoofHAGS").as_deref(), Some("true"));
        assert_eq!(parse_ini_value(&patched, "Plugins", "LoadAsiPlugins").as_deref(), Some("true"));
        assert_eq!(parse_ini_value(&patched, "Log", "LogToFile").as_deref(), Some("true"));

        assert!(verify_optiscaler_ini(&patched, &plan).is_empty());

        // Idempotencia: parchear dos veces produce exactamente el mismo INI.
        let patched2 = patch_optiscaler_ini(&patched, &plan);
        assert_eq!(patched, patched2);

        // Detectar desajuste cuando falta o se modifica una clave gestionada.
        let tampered = patched.replace("FramerateLimit = 116.0", "FramerateLimit = 60.0");
        let issues = verify_optiscaler_ini(&tampered, &plan);
        assert_eq!(issues.len(), 1);
        assert!(issues[0].contains("FramerateLimit"));

        // Plan sin limite y con Nukem -> FramerateLimit=0.0, OptiFG Enabled=false.
        let mut nukem_plan = plan.clone();
        nukem_plan.fg_type = OptiFgType::Nukems;
        nukem_plan.hudfix = false;
        nukem_plan.framerate_limit_final = None;
        let nukem_ini = patch_optiscaler_ini("", &nukem_plan);
        assert!(verify_optiscaler_ini(&nukem_ini, &nukem_plan).is_empty());
        assert_eq!(parse_ini_value(&nukem_ini, "Framerate", "FramerateLimit").as_deref(), Some("0.0"));
        assert_eq!(parse_ini_value(&nukem_ini, "OptiFG", "Enabled").as_deref(), Some("false"));
    }

    #[test]
    fn deploy_manifest_backups_verify_repair_and_clean_uninstall() {
        let cfg = tempfile::tempdir().unwrap();
        let game_dir = tempfile::tempdir().unwrap();
        let bin = game_dir.path().join("Binaries/Win64");
        fs::create_dir_all(&bin).unwrap();

        // Ficheros preexistentes del juego (p. ej. ReShade dxgi.dll + INI del usuario + ejecutable).
        let orig_dxgi = b"ORIGINAL-RESHADE-DXGI";
        let orig_ini = b"[Menu]\nUserOrig = 1\n";
        fs::write(bin.join("Game-Win64-Shipping.exe"), b"EXE").unwrap();
        fs::write(bin.join("dxgi.dll"), orig_dxgi).unwrap();
        fs::write(bin.join("OptiScaler.ini"), orig_ini).unwrap();

        let opti_zip = make_zip(&[
            ("OptiScaler.dll", b"OPTISCALER-BIN-V1"),
            ("OptiScaler.ini", b"[Menu]\nOverlayMenu = false\n"),
            ("D3D12_Optiscaler/sub.dll", b"SUB-DLL-V1"),
            ("setup_windows.bat", b"@echo off"),
        ]);
        install_package_from_bytes(cfg.path(), PackageKind::OptiScaler, "v0.7.9", "opti.zip", &opti_zip, None).unwrap();
        install_package_from_bytes(cfg.path(), PackageKind::OptiPatcher, "v0.3.2", "OptiPatcher.asi", b"PATCHER-V1", None).unwrap();

        let plan = sample_opti_plan(&bin);
        let outcome = deploy(cfg.path(), &bin, &plan, None, None).unwrap();
        assert!(outcome.ini_verified);
        assert!(outcome.warnings.is_empty());
        let mut manifest = outcome.manifest;

        assert_eq!(manifest.injection_dll_name, "dxgi.dll");
        assert_eq!(manifest.optiscaler_version, "v0.7.9");
        assert_eq!(manifest.optipatcher_version.as_deref(), Some("v0.3.2"));
        assert_eq!(manifest.original_backups.len(), 2);
        assert!(bin.join("dxgi.dll.visor-bak").is_file());
        assert!(bin.join("OptiScaler.ini.visor-bak").is_file());
        assert!(bin.join("plugins/OptiPatcher.asi").is_file());
        assert!(bin.join("D3D12_Optiscaler/sub.dll").is_file());
        assert!(!bin.join("setup_windows.bat").exists(), "Scripts .bat no deben desplegarse");
        assert!(bin.join(MANIFEST_FILENAME).is_file());
        assert_eq!(fs::read(bin.join("dxgi.dll")).unwrap(), b"OPTISCALER-BIN-V1");

        // Verificacion sana.
        let health_ok = verify_installation(&manifest, Some(&plan));
        assert_eq!(health_ok.state, OptiInstallState::Healthy);

        // Sincronizacion pre-arranque al cambiar a monitor 144 Hz (FramerateLimit 140).
        let mut plan_144 = plan.clone();
        plan_144.framerate_limit_final = Some(140);
        assert!(sync_ini_before_launch(&mut manifest, &plan_144).unwrap());
        assert_eq!(verify_installation(&manifest, Some(&plan_144)).state, OptiInstallState::Healthy);
        // Segunda llamada es no-op.
        assert!(!sync_ini_before_launch(&mut manifest, &plan_144).unwrap());

        // Reparar cambiando la DLL de dxgi.dll a winmm.dll restaura dxgi.dll original y despliega winmm.dll.
        let mut plan_winmm = plan_144.clone();
        plan_winmm.dll_name = "winmm.dll".into();
        let repaired = repair(cfg.path(), &bin, &plan_winmm, Some(&manifest), None).unwrap();
        assert_eq!(repaired.manifest.injection_dll_name, "winmm.dll");
        assert_eq!(fs::read(bin.join("dxgi.dll")).unwrap(), orig_dxgi, "El dxgi.dll original debe haberse restaurado");
        assert_eq!(fs::read(bin.join("winmm.dll")).unwrap(), b"OPTISCALER-BIN-V1");

        // Simular OptiScaler.log creado durante la partida y ejecutar desinstalacion 1-clic.
        fs::write(bin.join("OptiScaler.log"), b"log line").unwrap();
        let uninst = uninstall(&repaired.manifest).unwrap();
        assert!(uninst.warnings.is_empty());
        assert!(!bin.join("winmm.dll").exists());
        assert!(!bin.join("OptiScaler.log").exists());
        assert!(!bin.join(MANIFEST_FILENAME).exists());
        assert!(!bin.join("plugins").exists(), "Carpeta plugins vacia debe limpiarse");
        assert!(!bin.join("D3D12_Optiscaler").exists(), "Carpeta D3D12_Optiscaler vacia debe limpiarse");
        assert!(!bin.join("dxgi.dll.visor-bak").exists());
        assert!(!bin.join("OptiScaler.ini.visor-bak").exists());
        assert_eq!(fs::read(bin.join("dxgi.dll")).unwrap(), orig_dxgi);
        assert_eq!(fs::read(bin.join("OptiScaler.ini")).unwrap(), orig_ini);
        assert!(bin.join("Game-Win64-Shipping.exe").is_file());
    }

    #[test]
    fn deploy_blocked_hard_on_anticheat() {
        let cfg = tempfile::tempdir().unwrap();
        let bin = tempfile::tempdir().unwrap();
        let opti_zip = make_zip(&[("OptiScaler.dll", b"OPTI")]);
        install_package_from_bytes(cfg.path(), PackageKind::OptiScaler, "v0.7.9", "opti.zip", &opti_zip, None).unwrap();

        let ac_scan = GameScanReport {
            install_dir: bin.path().to_string_lossy().to_string(),
            real_exe_path: None,
            injection_dir: Some(bin.path().to_string_lossy().to_string()),
            engine: GameEngineKind::UnrealEngine,
            is_game_pass: false,
            dx12_hint: true,
            upscalers: vec![UpscalerDll::Dlss],
            anti_cheat: vec![AntiCheatHit {
                kind: AntiCheatKind::EasyAntiCheat,
                matched_path: "EasyAntiCheat".into(),
            }],
            existing_dxgi_dll: false,
        };
        let plan = sample_opti_plan(bin.path());
        let err = deploy(cfg.path(), bin.path(), &plan, None, Some(&ac_scan)).unwrap_err();
        assert!(err.to_string().contains("Anti-Cheat"));
        assert!(!bin.path().join("dxgi.dll").exists());
        assert!(!bin.path().join("OptiScaler.ini").exists());
    }

    #[test]
    fn compat_service_rules_cache_and_plan_refinement() {
        let cfg = tempfile::tempdir().unwrap();
        let scan = GameScanReport {
            install_dir: "C:\\Games\\CP2077".into(),
            real_exe_path: Some("C:\\Games\\CP2077\\bin\\x64\\Cyberpunk2077.exe".into()),
            injection_dir: Some("C:\\Games\\CP2077\\bin\\x64".into()),
            engine: GameEngineKind::Generic,
            is_game_pass: false,
            dx12_hint: true,
            upscalers: vec![UpscalerDll::Dlss, UpscalerDll::DlssG],
            anti_cheat: vec![],
            existing_dxgi_dll: false,
        };

        let advice = advise_compat(cfg.path(), "Cyberpunk 2077", Some("1091500"), Some(&scan));
        assert_eq!(advice.status, CompatStatus::Verified);
        assert_eq!(advice.matched_rule.as_deref(), Some("cyberpunk-2077"));
        assert_eq!(advice.recommended_dll, OptiDllChoice::Winmm);
        assert_eq!(advice.recommended_fg_type, OptiFgType::Nukems);
        assert!(!advice.hudfix);

        // Guardar y recargar cache local.
        let cache = OptiCompatCache {
            version: 1,
            updated_ms: 123456,
            source: "test".into(),
            entries: builtin_compat_rules(),
        };
        save_compat_cache(cfg.path(), &cache).unwrap();
        let loaded = load_compat_cache(cfg.path()).unwrap();
        assert_eq!(loaded.updated_ms, 123456);
        let advice_cached = advise_compat(cfg.path(), "Cyberpunk 2077", Some("1091500"), Some(&scan));
        assert!(advice_cached.from_cache);

        // apply_compat_to_plan respeta preferencias explicitas del usuario y solo ajusta campos en Auto.
        let mut plan = sample_opti_plan(cfg.path());
        let mut pref = FrameGenPref::default();
        pref.advanced.opti_dll = OptiDllChoice::Version;
        apply_compat_to_plan(&mut plan, &pref, &advice_cached);
        assert_eq!(plan.dll_name, "dxgi.dll", "No debe pisar DLL elegida manualmente por el usuario");
        assert_eq!(plan.fg_type, OptiFgType::Nukems, "Auto FGType si adopta compatibilidad");
        assert!(!plan.hudfix, "Auto HUDfix si adopta compatibilidad");
    }

    #[test]
    fn serde_enum_camel_case_contract() {
        assert_eq!(serde_json::to_string(&FgEngine::OptiScaler).unwrap(), "\"optiScaler\"");
        assert_eq!(serde_json::to_string(&FgEngine::LosslessScaling).unwrap(), "\"losslessScaling\"");
        assert_eq!(serde_json::to_string(&FgMode::Unlock30_60).unwrap(), "\"unlock30_60\"");
        assert_eq!(serde_json::to_string(&OptiFgType::OptiFg).unwrap(), "\"optiFg\"");
        assert_eq!(serde_json::to_string(&OptiFgType::NoFg).unwrap(), "\"noFg\"");
        assert_eq!(serde_json::to_string(&FpsCapPref::Manual(58)).unwrap(), "{\"kind\":\"manual\",\"fps\":58}");
        let rp = RoutedPlan::OptiScaler(sample_opti_plan(Path::new("C:\\Game")));
        let v = serde_json::to_value(&rp).unwrap();
        assert_eq!(v.get("backend").and_then(|x| x.as_str()), Some("optiScaler"));
        assert_eq!(v.get("dllName").and_then(|x| x.as_str()), Some("dxgi.dll"));
    }
}

