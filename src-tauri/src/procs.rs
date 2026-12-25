//! Snapshot ligero de procesos sin instanciar `sysinfo::System`.
//! En Windows usa `CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)` (~1 ms, sin lecturas extra por proceso).

#[derive(Debug, Clone)]
pub struct ProcEntry {
    pub pid: u32,
    pub parent_pid: u32,
    pub name: String,
}

#[cfg(windows)]
pub fn snapshot_processes() -> Vec<ProcEntry> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };

    let mut out = Vec::with_capacity(256);
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return out;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                out.push(ProcEntry {
                    pid: entry.th32ProcessID,
                    parent_pid: entry.th32ParentProcessID,
                    name: String::from_utf16_lossy(&entry.szExeFile[..len]),
                });
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    out
}

#[cfg(windows)]
pub fn pids_by_name(exe_name: &str) -> Vec<u32> {
    snapshot_processes()
        .into_iter()
        .filter(|p| p.name.eq_ignore_ascii_case(exe_name))
        .map(|p| p.pid)
        .collect()
}

#[cfg(not(windows))]
pub fn snapshot_processes() -> Vec<ProcEntry> {
    Vec::new()
}

#[cfg(not(windows))]
pub fn pids_by_name(_exe_name: &str) -> Vec<u32> {
    Vec::new()
}
