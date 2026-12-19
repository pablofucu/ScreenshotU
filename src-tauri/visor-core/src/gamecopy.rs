//! Multi-PC (fase 3b): copiar un juego entero del PC principal a un cliente.
//!
//! El host sirve la lista de archivos de la carpeta del juego (`GET /api/v1/install/list?id=`) y cada archivo
//! (`GET /api/v1/install/file?id=&f=`) con `Range`, para poder reanudar. Solo se sirve esa carpeta.
use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Archivos como mucho en una copia (una carpeta con mas no es un juego, o es un error).
pub const MAX_FILES: usize = 300_000;

/// Juego del host que se puede copiar.
#[derive(Debug, Clone)]
pub struct InstallSource {
    /// Carpeta del juego en el host.
    pub dir: PathBuf,
    /// Ejecutable relativo a `dir`.
    pub exe: String,
    pub args: String,
    /// Carpeta de trabajo relativa a `dir` (vacia = la del ejecutable).
    pub workdir: String,
    pub name: String,
    pub platform: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CopyFile {
    /// Ruta relativa con `/`.
    pub f: String,
    pub size: u64,
    pub mtime: i64,
}

/// Respuesta de `GET /api/v1/install/list`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CopyList {
    pub id: String,
    pub name: String,
    pub platform: String,
    /// Nombre de la carpeta del juego en el host.
    pub folder: String,
    pub exe: String,
    pub args: String,
    /// Carpeta de trabajo relativa a `folder` (vacia = la del ejecutable).
    pub workdir: String,
    pub total: u64,
    pub files: Vec<CopyFile>,
}

/// Archivos de `dir` (sin enlaces simbolicos), ordenados.
pub fn list_files(dir: &Path) -> Result<Vec<CopyFile>> {
    if !dir.is_dir() {
        bail!("La carpeta del juego no existe: {}", dir.display());
    }
    let mut out = Vec::new();
    for e in walkdir::WalkDir::new(dir).follow_links(false) {
        let e = e?;
        if !e.file_type().is_file() {
            continue;
        }
        let rel = e.path().strip_prefix(dir)?.to_string_lossy().replace('\\', "/");
        let md = e.metadata()?;
        out.push(CopyFile { f: rel, size: md.len(), mtime: crate::scan::mtime_ms(&md) });
        if out.len() > MAX_FILES {
            bail!("La carpeta del juego tiene demasiados archivos");
        }
    }
    out.sort_by(|a, b| a.f.cmp(&b.f));
    Ok(out)
}

/// Lista completa de un juego del host.
pub fn copy_list(id: &str, src: &InstallSource) -> Result<CopyList> {
    let files = list_files(&src.dir)?;
    Ok(CopyList {
        id: id.to_string(),
        name: src.name.clone(),
        platform: src.platform.clone(),
        folder: src.dir.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_else(|| "Juego".into()),
        exe: src.exe.clone(),
        args: src.args.clone(),
        workdir: src.workdir.clone(),
        total: files.iter().map(|f| f.size).sum(),
        files,
    })
}

/// Ruta relativa de la lista (`data/a.pak`) sin salir de la carpeta.
pub fn safe_rel(f: &str) -> Option<PathBuf> {
    crate::backup::safe_rel(f)
}

/// Archivo `f` dentro de `dir` (None si se sale de la carpeta o no es un archivo).
pub fn resolve(dir: &Path, f: &str) -> Option<PathBuf> {
    let rel = crate::backup::safe_rel(f)?;
    let p = dir.join(rel);
    let md = fs::symlink_metadata(&p).ok()?;
    if !md.is_file() {
        return None;
    }
    // Sin saltos por enlaces o uniones de carpetas fuera del juego.
    let (root, real) = (fs::canonicalize(dir).ok()?, fs::canonicalize(&p).ok()?);
    real.starts_with(&root).then_some(p)
}

/// `Range: bytes=a-` o `bytes=a-b` sobre un archivo de `len` bytes -> `(inicio, longitud)`. None = no valido.
pub fn parse_range(h: &str, len: u64) -> Option<(u64, u64)> {
    let r = h.trim().strip_prefix("bytes=")?;
    if r.contains(',') {
        return None;
    }
    let (a, b) = r.split_once('-')?;
    let (a, b) = (a.trim(), b.trim());
    if a.is_empty() {
        // Sufijo: los ultimos `b` bytes.
        let n: u64 = b.parse().ok()?;
        if n == 0 || len == 0 {
            return None;
        }
        let n = n.min(len);
        return Some((len - n, n));
    }
    let start: u64 = a.parse().ok()?;
    if start >= len {
        return None;
    }
    let end = if b.is_empty() { len - 1 } else { b.parse::<u64>().ok()?.min(len - 1) };
    if end < start {
        return None;
    }
    Some((start, end - start + 1))
}

/* ------------------------------ cliente ------------------------------ */

fn shared_agent() -> ureq::Agent {
    // Un solo agente reutilizado con Keep-Alive: evita crear miles de conexiones TCP y agotar puertos efimeros.
    ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(5)).timeout_read(Duration::from_secs(30)).build()
}

fn get_with(agent: &ureq::Agent, addr: &str, token: &str, version: &str, path: &str) -> ureq::Request {
    agent
        .get(&format!("http://{}{path}", crate::remote_client::normalize_addr(addr)))
        .set("Authorization", &format!("Bearer {token}"))
        .set("X-Visor-Api", &crate::remote::API_REV.to_string())
        .set("X-Visor-Version", version)
}

fn err_msg(e: ureq::Error) -> anyhow::Error {
    match e {
        ureq::Error::Status(code, r) => {
            let msg = r.into_json::<serde_json::Value>().ok().and_then(|v| v["error"].as_str().map(String::from)).unwrap_or_default();
            if msg.is_empty() {
                anyhow!("El PC principal respondió {code}")
            } else {
                anyhow!(msg)
            }
        }
        ureq::Error::Transport(t) => anyhow!("No se pudo hablar con el PC principal: {t}"),
    }
}

fn enc(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Lista de archivos de un juego del host.
pub fn fetch_list(addr: &str, token: &str, version: &str, id: &str) -> Result<CopyList> {
    let agent = shared_agent();
    let r = get_with(&agent, addr, token, version, &format!("/api/v1/install/list?id={}", enc(id))).call().map_err(err_msg)?;
    r.into_json().context("lista de archivos del juego")
}

/// Progreso de una copia.
#[derive(Debug, Clone, Copy, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub done: u64,
    pub total: u64,
    pub files_done: usize,
    pub files: usize,
}

/// Archivo temporal mientras se descarga (se reanuda desde lo que tenga).
fn part_path(p: &Path) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(".visor-part");
    PathBuf::from(s)
}

/// Metadatos remotos del `.visor-part` (`mtime size`) para reanudar sin depender de los relojes.
fn part_meta_path(part: &Path) -> PathBuf {
    let mut s = part.as_os_str().to_owned();
    s.push(".meta");
    PathBuf::from(s)
}

fn part_meta_matches(part: &Path, f: &CopyFile) -> bool {
    let Ok(txt) = fs::read_to_string(part_meta_path(part)) else { return false };
    let mut it = txt.split_whitespace();
    let (Some(mt), Some(sz), None) = (it.next(), it.next(), it.next()) else { return false };
    mt.parse::<i64>().ok() == Some(f.mtime) && sz.parse::<u64>().ok() == Some(f.size)
}

fn write_part_meta(part: &Path, f: &CopyFile) {
    let _ = fs::write(part_meta_path(part), format!("{} {}", f.mtime, f.size));
}

fn clear_part_meta(part: &Path) {
    let _ = fs::remove_file(part_meta_path(part));
}

/// Bytes de `list` que ya estan en `dest` (completos o parciales validos), para calcular el espacio necesario real.
pub fn existing_bytes(list: &CopyList, dest: &Path) -> u64 {
    if !dest.is_dir() {
        return 0;
    }
    let mut sum = 0u64;
    for f in &list.files {
        let Some(rel) = safe_rel(&f.f) else { continue };
        let target = dest.join(rel);
        if let Ok(md) = fs::metadata(&target) {
            let mtime_ok = f.mtime <= 0 || (crate::scan::mtime_ms(&md) - f.mtime).abs() <= 2000;
            if md.is_file() && md.len() == f.size && mtime_ok {
                sum = sum.saturating_add(f.size);
                continue;
            }
        }
        let part = part_path(&target);
        if part_meta_matches(&part, f) {
            if let Ok(md) = fs::metadata(&part) {
                if md.is_file() && md.len() <= f.size {
                    sum = sum.saturating_add(md.len());
                }
            }
        }
    }
    sum
}

fn set_file_mtime(p: &Path, mtime_ms: i64) {
    if mtime_ms <= 0 {
        return;
    }
    if let Ok(f) = fs::OpenOptions::new().write(true).open(p) {
        let t = std::time::UNIX_EPOCH + Duration::from_millis(mtime_ms as u64);
        let _ = f.set_modified(t);
    }
}

fn download_one(
    agent: &ureq::Agent,
    addr: &str,
    token: &str,
    version: &str,
    game_id: &str,
    f: &CopyFile,
    dest: &Path,
    cancel: &AtomicBool,
    buf: &mut [u8],
    on_bytes: &impl Fn(u64),
) -> Result<()> {
    if cancel.load(Ordering::Relaxed) {
        bail!("Copia cancelada");
    }
    let rel = crate::backup::safe_rel(&f.f).ok_or_else(|| anyhow!("ruta no válida en la lista: {}", f.f))?;
    let target = dest.join(rel);
    if let Ok(md) = fs::metadata(&target) {
        // Si ya existe con el mismo tamano y fecha compatible (margen 2 s por sistemas de archivos), se omite.
        let mtime_ok = f.mtime <= 0 || (crate::scan::mtime_ms(&md) - f.mtime).abs() <= 2000;
        if md.is_file() && md.len() == f.size && mtime_ok {
            on_bytes(f.size);
            return Ok(());
        }
    }
    if let Some(d) = target.parent() {
        fs::create_dir_all(d).with_context(|| format!("no se pudo crear {}", d.display()))?;
    }
    let part = part_path(&target);
    let mut credited = 0u64;
    let mut last_err: Option<anyhow::Error> = None;
    for attempt in 0..3 {
        if cancel.load(Ordering::Relaxed) {
            bail!("Copia cancelada");
        }
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(300 * attempt as u64));
        }
        let mut have = match fs::metadata(&part) {
            Ok(md) if md.is_file() && part_meta_matches(&part, f) && md.len() <= f.size => md.len(),
            _ => 0,
        };
        if have < f.size || f.size == 0 {
            let path = format!("/api/v1/install/file?id={}&f={}", enc(game_id), enc(&f.f));
            let mut req = get_with(agent, addr, token, version, &path);
            if have > 0 {
                req = req.set("Range", &format!("bytes={have}-"));
            }
            let r = match req.call() {
                Ok(r) => r,
                Err(e) => {
                    last_err = Some(err_msg(e));
                    continue;
                }
            };
            let mut out = if r.status() == 206 && have > 0 {
                fs::OpenOptions::new().append(true).open(&part)?
            } else {
                have = 0;
                write_part_meta(&part, f);
                fs::File::create(&part)?
            };
            if have > credited {
                on_bytes(have - credited);
                credited = have;
            }
            let mut rd = r.into_reader();
            let mut got = have;
            let mut io_failed = false;
            loop {
                if cancel.load(Ordering::Relaxed) {
                    let _ = out.flush();
                    bail!("Copia cancelada");
                }
                match rd.read(buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        out.write_all(&buf[..n])?;
                        got += n as u64;
                        if got > credited {
                            on_bytes((got - credited).min(f.size.saturating_sub(credited)));
                            credited = got.min(f.size);
                        }
                    }
                    Err(e) => {
                        let _ = out.flush();
                        last_err = Some(anyhow!("error leyendo {}: {e}", f.f));
                        io_failed = true;
                        break;
                    }
                }
            }
            out.flush()?;
            drop(out);
            if io_failed {
                continue;
            }
            if got != f.size {
                clear_part_meta(&part);
                last_err = Some(anyhow!("{} llegó incompleto ({got} de {} bytes)", f.f, f.size));
                continue;
            }
        }
        if target.exists() {
            fs::remove_file(&target).with_context(|| format!("no se pudo reemplazar {}", target.display()))?;
        }
        fs::rename(&part, &target)?;
        clear_part_meta(&part);
        set_file_mtime(&target, f.mtime);
        if f.size > credited {
            on_bytes(f.size - credited);
        }
        return Ok(());
    }
    Err(last_err.unwrap_or_else(|| anyhow!("No se pudo descargar {}", f.f)))
}

/// Descarga en `dest` los archivos de `list` que falten o hayan cambiado. Reutiliza conexiones Keep-Alive,
/// descarga hasta 4 archivos en paralelo, reintenta fallos transitorios y reanuda los `.visor-part`.
pub fn download(
    addr: &str,
    token: &str,
    version: &str,
    list: &CopyList,
    dest: &Path,
    cancel: &AtomicBool,
    mut progress: impl FnMut(Progress) + Send,
) -> Result<()> {
    use std::sync::atomic::{AtomicU64, AtomicUsize};
    use std::sync::Mutex;

    let total_files = list.files.len();
    let total_bytes = list.total;
    if total_files == 0 {
        progress(Progress { done: 0, total: 0, files_done: 0, files: 0 });
        return Ok(());
    }
    let workers = total_files.min(4);
    let next_idx = AtomicUsize::new(0);
    let done_bytes = AtomicU64::new(0);
    let done_files = AtomicUsize::new(0);
    let first_err: Mutex<Option<anyhow::Error>> = Mutex::new(None);
    let progress_cb = Mutex::new(&mut progress);
    let emit = || {
        if let Ok(mut cb) = progress_cb.try_lock() {
            cb(Progress {
                done: done_bytes.load(Ordering::Relaxed).min(total_bytes),
                total: total_bytes,
                files_done: done_files.load(Ordering::Relaxed),
                files: total_files,
            });
        }
    };

    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| {
                let agent = shared_agent();
                let mut buf = vec![0u8; 256 * 1024];
                loop {
                    if cancel.load(Ordering::Relaxed) || first_err.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
                        break;
                    }
                    let i = next_idx.fetch_add(1, Ordering::Relaxed);
                    if i >= total_files {
                        break;
                    }
                    let f = &list.files[i];
                    let r = download_one(&agent, addr, token, version, &list.id, f, dest, cancel, &mut buf, &|delta| {
                        done_bytes.fetch_add(delta, Ordering::Relaxed);
                        emit();
                    });
                    match r {
                        Ok(()) => {
                            done_files.fetch_add(1, Ordering::Relaxed);
                            emit();
                        }
                        Err(e) => {
                            let mut g = first_err.lock().unwrap_or_else(|e| e.into_inner());
                            if g.is_none() {
                                *g = Some(e);
                            }
                            break;
                        }
                    }
                }
            });
        }
    });

    if let Some(e) = first_err.into_inner().unwrap_or_else(|e| e.into_inner()) {
        return Err(e);
    }
    progress(Progress { done: total_bytes, total: total_bytes, files_done: total_files, files: total_files });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        assert_eq!(parse_range("bytes=0-", 10), Some((0, 10)));
        assert_eq!(parse_range("bytes=4-", 10), Some((4, 6)));
        assert_eq!(parse_range("bytes=2-5", 10), Some((2, 4)));
        assert_eq!(parse_range("bytes=2-50", 10), Some((2, 8)));
        assert_eq!(parse_range("bytes=-3", 10), Some((7, 3)));
        assert_eq!(parse_range("bytes=10-", 10), None);
        assert_eq!(parse_range("bytes=5-2", 10), None);
        assert_eq!(parse_range("bytes=0-1,4-5", 10), None);
        assert_eq!(parse_range("items=0-", 10), None);
    }

    #[test]
    fn lists_and_resolves_inside_only() {
        let t = tempfile::tempdir().unwrap();
        let g = t.path().join("Juego");
        fs::create_dir_all(g.join("data")).unwrap();
        fs::write(g.join("game.exe"), b"exe").unwrap();
        fs::write(g.join("data/a.pak"), b"12345").unwrap();
        fs::write(t.path().join("fuera.txt"), b"x").unwrap();
        let src = InstallSource { dir: g.clone(), exe: "game.exe".into(), args: String::new(), workdir: String::new(), name: "Juego".into(), platform: "pc".into() };
        let l = copy_list("manual:1", &src).unwrap();
        assert_eq!(l.folder, "Juego");
        assert_eq!(l.total, 8);
        assert_eq!(l.files.iter().map(|f| f.f.as_str()).collect::<Vec<_>>(), ["data/a.pak", "game.exe"]);
        assert!(resolve(&g, "data/a.pak").is_some());
        assert!(resolve(&g, "data\\a.pak").is_some());
        assert!(resolve(&g, "../fuera.txt").is_none());
        assert!(resolve(&g, "data").is_none());
        assert!(resolve(&g, "C:/Windows/win.ini").is_none());
    }

    #[test]
    fn existing_bytes_counts_complete_and_valid_part_only() {
        let t = tempfile::tempdir().unwrap();
        let dest = t.path().join("dst");
        fs::create_dir_all(&dest).unwrap();
        let f1 = CopyFile { f: "a.bin".into(), size: 10, mtime: 1_700_000_000_000 };
        let f2 = CopyFile { f: "b.bin".into(), size: 20, mtime: 1_700_000_000_000 };
        let f3 = CopyFile { f: "c.bin".into(), size: 30, mtime: 1_700_000_000_000 };
        let list = CopyList { id: "g".into(), total: 60, files: vec![f1.clone(), f2.clone(), f3.clone()], ..Default::default() };
        // a.bin completo con mtime coincidente
        let p1 = dest.join("a.bin");
        fs::write(&p1, [0u8; 10]).unwrap();
        set_file_mtime(&p1, f1.mtime);
        // b.bin parcial con sidecar coincidente
        let p2 = part_path(&dest.join("b.bin"));
        fs::write(&p2, [0u8; 7]).unwrap();
        write_part_meta(&p2, &f2);
        // c.bin parcial con sidecar de otra version (no debe contar)
        let p3 = part_path(&dest.join("c.bin"));
        fs::write(&p3, [0u8; 15]).unwrap();
        write_part_meta(&p3, &CopyFile { mtime: 1_600_000_000_000, ..f3 });
        assert_eq!(existing_bytes(&list, &dest), 17);
    }
}
