//! Gestor de descarga e instalación bajo demanda del motor neural de audio (`sherpa-onnx` v1.13.8 +
//! `silero_vad_v5.onnx` + `SenseVoice-Small INT8`). Vive en `<config_dir>/audio-engine/` para no
//! engordar el instalador ni depender de Python.

use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Mutex;
use std::time::Duration;

pub const ENGINE_VERSION: &str = "v1.13.8-sv20240717";

const RUNTIME_URL: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/v1.13.8/sherpa-onnx-v1.13.8-win-x64-shared-MT-Release-no-tts-lib.tar.bz2";
const VAD_URL: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/silero_vad_v5.onnx";
const ASR_URL: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-int8-2024-07-17.tar.bz2";

const MANIFEST_FILE: &str = "engine.ready.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    pub ready: bool,
    pub installing: bool,
    pub progress: u8,
    pub stage: String,
    pub version: String,
    pub dir: String,
    pub size_mb: u32,
    pub error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct ReadyManifest {
    version: String,
}

static INSTALLING: AtomicBool = AtomicBool::new(false);
static PROGRESS: AtomicU8 = AtomicU8::new(0);
static STAGE: Mutex<String> = Mutex::new(String::new());
static LAST_ERROR: Mutex<Option<String>> = Mutex::new(None);

pub fn engine_dir(config_dir: &Path) -> PathBuf {
    config_dir.join("audio-engine")
}

pub fn dll_path(dir: &Path) -> PathBuf {
    dir.join("sherpa-onnx-c-api.dll")
}

pub fn ort_dll_path(dir: &Path) -> PathBuf {
    dir.join("onnxruntime.dll")
}

pub fn vad_model_path(dir: &Path) -> PathBuf {
    dir.join("silero_vad_v5.onnx")
}

pub fn asr_model_path(dir: &Path) -> PathBuf {
    dir.join("sensevoice.int8.onnx")
}

pub fn asr_tokens_path(dir: &Path) -> PathBuf {
    dir.join("sensevoice.tokens.txt")
}

/// Comprueba si todos los binarios y modelos del motor neural están instalados e íntegros.
pub fn is_ready(config_dir: &Path) -> bool {
    let dir = engine_dir(config_dir);
    let Ok(raw) = fs::read_to_string(dir.join(MANIFEST_FILE)) else {
        return false;
    };
    let Ok(m) = serde_json::from_str::<ReadyManifest>(&raw) else {
        return false;
    };
    if m.version != ENGINE_VERSION {
        return false;
    }
    [dll_path(&dir), ort_dll_path(&dir), vad_model_path(&dir), asr_model_path(&dir), asr_tokens_path(&dir)]
        .iter()
        .all(|p| p.is_file() && fs::metadata(p).map(|x| x.len() > 1024).unwrap_or(false))
}

fn dir_size_mb(dir: &Path) -> u32 {
    let Ok(rd) = fs::read_dir(dir) else { return 0 };
    let bytes: u64 = rd.flatten().filter_map(|e| e.metadata().ok()).filter(|m| m.is_file()).map(|m| m.len()).sum();
    (bytes / (1024 * 1024)) as u32
}

pub fn status(config_dir: &Path) -> EngineStatus {
    let dir = engine_dir(config_dir);
    EngineStatus {
        ready: is_ready(config_dir),
        installing: INSTALLING.load(Ordering::SeqCst),
        progress: PROGRESS.load(Ordering::SeqCst),
        stage: STAGE.lock().unwrap_or_else(|e| e.into_inner()).clone(),
        version: ENGINE_VERSION.to_string(),
        dir: dir.display().to_string(),
        size_mb: dir_size_mb(&dir),
        error: LAST_ERROR.lock().unwrap_or_else(|e| e.into_inner()).clone(),
    }
}

pub fn remove(config_dir: &Path) -> Result<(), String> {
    if INSTALLING.load(Ordering::SeqCst) {
        return Err("Hay una descarga en curso.".into());
    }
    let dir = engine_dir(config_dir);
    if dir.exists() {
        fs::remove_dir_all(&dir).map_err(|e| format!("No se pudo borrar la carpeta del motor de audio: {e}"))?;
    }
    *LAST_ERROR.lock().unwrap_or_else(|e| e.into_inner()) = None;
    Ok(())
}

/// Descarga e instala de forma atómica el runtime `sherpa-onnx` y los modelos VAD + SenseVoice.
/// `on_progress` se llama con `(porcentaje 0..=100, etapa)`.
pub fn install_blocking<F>(config_dir: &Path, mut on_progress: F) -> Result<(), String>
where
    F: FnMut(u8, &str),
{
    if INSTALLING.swap(true, Ordering::SeqCst) {
        return Err("La instalación del motor de audio ya está en marcha.".into());
    }
    *LAST_ERROR.lock().unwrap_or_else(|e| e.into_inner()) = None;
    PROGRESS.store(0, Ordering::SeqCst);

    struct Guard;
    impl Drop for Guard {
        fn drop(&mut self) {
            INSTALLING.store(false, Ordering::SeqCst);
        }
    }
    let _guard = Guard;

    let mut report = |pct: u8, stage: &str| {
        PROGRESS.store(pct, Ordering::SeqCst);
        *STAGE.lock().unwrap_or_else(|e| e.into_inner()) = stage.to_string();
        on_progress(pct, stage);
    };

    let res = install_inner(config_dir, &mut report);
    if let Err(ref e) = res {
        *LAST_ERROR.lock().unwrap_or_else(|e| e.into_inner()) = Some(e.clone());
        report(0, "Error en la descarga");
    } else {
        report(100, "Motor listo");
    }
    res
}

fn install_inner(config_dir: &Path, report: &mut dyn FnMut(u8, &str)) -> Result<(), String> {
    let dir = engine_dir(config_dir);
    let tmp = config_dir.join("audio-engine-tmp");
    if tmp.exists() {
        let _ = fs::remove_dir_all(&tmp);
    }
    fs::create_dir_all(&tmp).map_err(|e| format!("No se pudo crear la carpeta temporal: {e}"))?;

    // 1. Runtime sherpa-onnx (~7.2 MB) -> 0..12 %
    report(1, "Descargando runtime sherpa-onnx (7 MB)…");
    let rt_tar = tmp.join("runtime.tar.bz2");
    download_file(RUNTIME_URL, &rt_tar, |p| {
        report(1 + (p as u16 * 9 / 100) as u8, "Descargando runtime sherpa-onnx…");
    })?;
    report(11, "Extrayendo DLLs de sherpa-onnx…");
    extract_tar_bz2_selected(&rt_tar, &tmp, |name| match name {
        "sherpa-onnx-c-api.dll" => Some("sherpa-onnx-c-api.dll"),
        "onnxruntime.dll" => Some("onnxruntime.dll"),
        "onnxruntime_providers_shared.dll" => Some("onnxruntime_providers_shared.dll"),
        _ => None,
    })?;
    let _ = fs::remove_file(&rt_tar);

    // 2. Silero VAD v5 (~2.2 MB) -> 13..18 %
    report(13, "Descargando detector de voz Silero VAD v5…");
    download_file(VAD_URL, &vad_model_path(&tmp), |p| {
        report(13 + (p as u16 * 5 / 100) as u8, "Descargando Silero VAD v5…");
    })?;

    // 3. SenseVoice-Small INT8 (~158 MB) -> 19..96 %
    report(19, "Descargando SenseVoice japonés (158 MB)…");
    let asr_tar = tmp.join("sensevoice.tar.bz2");
    download_file(ASR_URL, &asr_tar, |p| {
        report(19 + (p as u16 * 69 / 100) as u8, &format!("Descargando SenseVoice japonés ({p} %)…"));
    })?;
    report(90, "Descomprimiendo modelo SenseVoice…");
    extract_tar_bz2_selected(&asr_tar, &tmp, |name| match name {
        "model.int8.onnx" => Some("sensevoice.int8.onnx"),
        "tokens.txt" => Some("sensevoice.tokens.txt"),
        _ => None,
    })?;
    let _ = fs::remove_file(&asr_tar);

    // Verificacion de integridad basica antes de activar el directorio.
    for req in [dll_path(&tmp), ort_dll_path(&tmp), vad_model_path(&tmp), asr_model_path(&tmp), asr_tokens_path(&tmp)] {
        if !req.is_file() || fs::metadata(&req).map(|m| m.len() < 1024).unwrap_or(true) {
            let _ = fs::remove_dir_all(&tmp);
            return Err(format!("Falta un archivo tras la descarga: {}", req.file_name().unwrap_or_default().to_string_lossy()));
        }
    }

    report(97, "Activando motor neural…");
    let manifest = serde_json::to_string_pretty(&ReadyManifest { version: ENGINE_VERSION.into() }).unwrap_or_default();
    fs::write(tmp.join(MANIFEST_FILE), manifest).map_err(|e| format!("No se pudo escribir el manifiesto: {e}"))?;

    // Reemplazo limpio: movemos archivo a archivo dentro de `dir` (si estaba en uso se avisa).
    fs::create_dir_all(&dir).map_err(|e| format!("No se pudo crear {}: {e}", dir.display()))?;
    for entry in fs::read_dir(&tmp).map_err(|e| format!("Leer carpeta temporal: {e}"))?.flatten() {
        let src = entry.path();
        if !src.is_file() {
            continue;
        }
        let Some(name) = src.file_name() else { continue };
        let dst = dir.join(name);
        if dst.exists() {
            let _ = fs::remove_file(&dst);
        }
        if fs::rename(&src, &dst).is_err() {
            fs::copy(&src, &dst).map_err(|e| format!("No se pudo instalar {}: {e}", name.to_string_lossy()))?;
        }
    }
    let _ = fs::remove_dir_all(&tmp);
    Ok(())
}

fn download_file<F>(url: &str, dest: &Path, mut on_pct: F) -> Result<(), String>
where
    F: FnMut(u8),
{
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(20))
        .timeout_read(Duration::from_secs(60))
        .user_agent("visor-capturas/3.12")
        .build();
    let resp = agent.get(url).call().map_err(|e| format!("Error de red al descargar {url}: {e}"))?;
    let total = resp.header("content-length").and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
    let mut reader = resp.into_reader();
    let mut file = File::create(dest).map_err(|e| format!("No se pudo crear {}: {e}", dest.display()))?;
    let mut buf = [0u8; 64 * 1024];
    let mut got = 0u64;
    let mut last_pct = 255u8;
    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("Error leyendo descarga: {e}"))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).map_err(|e| format!("Error escribiendo en disco: {e}"))?;
        got += n as u64;
        if total > 0 {
            let pct = ((got * 100) / total).min(100) as u8;
            if pct != last_pct {
                last_pct = pct;
                on_pct(pct);
            }
        }
    }
    file.flush().map_err(|e| format!("Flush descarga: {e}"))?;
    Ok(())
}

fn extract_tar_bz2_selected<F>(archive_path: &Path, out_dir: &Path, pick: F) -> Result<(), String>
where
    F: Fn(&str) -> Option<&'static str>,
{
    let file = File::open(archive_path).map_err(|e| format!("No se pudo abrir el archivo comprimido: {e}"))?;
    let dec = bzip2_rs::DecoderReader::new(io::BufReader::new(file));
    let mut ar = tar::Archive::new(dec);
    for entry in ar.entries().map_err(|e| format!("Archivo tar.bz2 corrupto: {e}"))? {
        let mut entry = entry.map_err(|e| format!("Entrada tar inválida: {e}"))?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = entry.path().map_err(|e| format!("Ruta tar inválida: {e}"))?;
        let Some(fname) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if let Some(target_name) = pick(fname) {
            let dst = out_dir.join(target_name);
            let mut out = File::create(&dst).map_err(|e| format!("No se pudo extraer {target_name}: {e}"))?;
            io::copy(&mut entry, &mut out).map_err(|e| format!("Error extrayendo {target_name}: {e}"))?;
        }
    }
    Ok(())
}
