//! StreamFab: procesos, carpeta de instalación, conexiones TCP y su ajuste de proxy.

use std::collections::HashSet;
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::PathBuf;
use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::NetworkManagement::IpHelper::GetExtendedTcpTable;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};

const KEY: &str = "NetProxy=";
pub const DIRECT_LINE: &str = "0|0||0||";
const MAIN_EXES: [&str; 2] = ["streamfab64.exe", "streamfab.exe"];

/// (pid, nombre del ejecutable en minúsculas) de todos los procesos.
pub fn processes() -> Vec<(u32, String)> {
    let mut out = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut entry) != 0;
        while ok {
            let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
            out.push((entry.th32ProcessID, String::from_utf16_lossy(&entry.szExeFile[..len]).to_ascii_lowercase()));
            ok = Process32NextW(snap, &mut entry) != 0;
        }
        CloseHandle(snap);
    }
    out
}

/// Ruta completa del ejecutable de un proceso (en minúsculas).
pub fn process_path(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(h);
        (ok != 0).then(|| String::from_utf16_lossy(&buf[..len as usize]).to_ascii_lowercase())
    }
}

/// Estado de StreamFab: si está abierto, su carpeta y los PID de todos los
/// procesos que se ejecutan desde esa carpeta (StreamFab64, QCef, ffmpeg...).
pub struct Snapshot {
    pub running: bool,
    pub dir: Option<String>,
    pub pids: HashSet<u32>,
}

pub fn snapshot(known_dir: Option<&str>) -> Snapshot {
    let procs = processes();
    let main = procs.iter().find(|(_, n)| MAIN_EXES.contains(&n.as_str()));
    let mut dir = known_dir.map(|d| d.to_string());
    if let Some((pid, _)) = main {
        if let Some(path) = process_path(*pid) {
            if let Some(i) = path.rfind('\\') {
                dir = Some(path[..=i].to_string());
            }
        }
    }
    let mut pids = HashSet::new();
    if let (Some(d), true) = (&dir, main.is_some()) {
        // Sólo se consulta la ruta de los procesos cuyo nombre existe en la carpeta.
        let names: HashSet<String> = std::fs::read_dir(d)
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .map(|e| e.file_name().to_string_lossy().to_ascii_lowercase())
                    .filter(|n| n.ends_with(".exe"))
                    .collect()
            })
            .unwrap_or_default();
        for (pid, name) in &procs {
            if names.contains(name) && process_path(*pid).is_some_and(|p| p.starts_with(d.as_str())) {
                pids.insert(*pid);
            }
        }
    }
    Snapshot { running: main.is_some(), dir, pids }
}

pub fn is_running() -> bool {
    processes().iter().any(|(_, n)| MAIN_EXES.contains(&n.as_str()))
}

pub fn is_elevated() -> bool {
    unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() != 0 }
}

/// Conexión TCP establecida: (local, puerto local, remota, puerto remoto, pid).
pub type TcpConn = (IpAddr, u16, IpAddr, u16, u32);

fn tcp_table(af: u32) -> Vec<u8> {
    let mut size = 0u32;
    unsafe {
        GetExtendedTcpTable(std::ptr::null_mut(), &mut size, 0, af, 5 /* OWNER_PID_ALL */, 0);
        let mut buf = vec![0u8; size as usize + 4096];
        size = buf.len() as u32;
        if GetExtendedTcpTable(buf.as_mut_ptr() as *mut _, &mut size, 0, af, 5, 0) != 0 {
            return Vec::new();
        }
        buf.truncate(size as usize);
        buf
    }
}

/// Conexiones TCP establecidas (IPv4 e IPv6) con el proceso propietario.
pub fn tcp_connections() -> Vec<TcpConn> {
    let rd = |b: &[u8], o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    let port = |b: &[u8], o: usize| u16::from_be_bytes([b[o], b[o + 1]]);
    let mut out = Vec::new();
    let t = tcp_table(2);
    if t.len() >= 4 {
        let n = rd(&t, 0) as usize;
        for i in 0..n {
            let o = 4 + i * 24;
            if o + 24 > t.len() || rd(&t, o) != 5 {
                continue;
            }
            let ip = |o: usize| IpAddr::V4(Ipv4Addr::new(t[o], t[o + 1], t[o + 2], t[o + 3]));
            out.push((ip(o + 4), port(&t, o + 8), ip(o + 12), port(&t, o + 16), rd(&t, o + 20)));
        }
    }
    let t = tcp_table(23);
    if t.len() >= 4 {
        let n = rd(&t, 0) as usize;
        for i in 0..n {
            let o = 4 + i * 56;
            if o + 56 > t.len() || rd(&t, o + 48) != 5 {
                continue;
            }
            let ip = |o: usize| {
                let mut a = [0u8; 16];
                a.copy_from_slice(&t[o..o + 16]);
                let v6 = Ipv6Addr::from(a);
                v6.to_ipv4_mapped().map(IpAddr::V4).unwrap_or(IpAddr::V6(v6))
            };
            out.push((ip(o), port(&t, o + 20), ip(o + 24), port(&t, o + 44), rd(&t, o + 52)));
        }
    }
    out
}

pub fn ini_path() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    let p = PathBuf::from(appdata).join("DVDFab").join("StreamFab").join("StreamFab.ini");
    p.exists().then_some(p)
}

fn find_value(text: &str) -> Option<String> {
    text.lines()
        .find_map(|l| l.trim_start().strip_prefix(KEY))
        .map(|v| v.trim_end_matches('\r').to_string())
}

pub fn read_netproxy() -> Option<String> {
    let bytes = std::fs::read(ini_path()?).ok()?;
    find_value(&String::from_utf8_lossy(&bytes))
}

fn replace_value(text: &str, value: &str) -> String {
    let crlf = text.contains("\r\n");
    let nl = if crlf { "\r\n" } else { "\n" };
    let mut found = false;
    let mut out: Vec<String> = text
        .split(nl)
        .map(|l| {
            if !found && l.trim_start().starts_with(KEY) {
                found = true;
                format!("{KEY}{value}")
            } else {
                l.to_string()
            }
        })
        .collect();
    if !found {
        // Insertar al final de [General] (o al final del archivo).
        let pos = out
            .iter()
            .position(|l| l.trim() == "[General]")
            .map(|i| {
                let mut j = i + 1;
                while j < out.len() && !out[j].trim_start().starts_with('[') {
                    j += 1;
                }
                while j > i + 1 && out[j - 1].trim().is_empty() {
                    j -= 1;
                }
                j
            })
            .unwrap_or(out.len());
        out.insert(pos, format!("{KEY}{value}"));
    }
    out.join(nl)
}

/// Escribe NetProxy. Sólo debe llamarse con StreamFab cerrado.
pub fn write_netproxy(value: &str) -> io::Result<()> {
    let path = ini_path().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "No se encontró StreamFab.ini"))?;
    let bytes = std::fs::read(&path)?;
    let backup = path.with_extension("ini.sfl-backup");
    if !backup.exists() {
        std::fs::write(&backup, &bytes)?;
    }
    let text = String::from_utf8_lossy(&bytes);
    let tmp = path.with_extension("ini.sfl-tmp");
    std::fs::write(&tmp, replace_value(&text, value))?;
    std::fs::rename(&tmp, &path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_replace() {
        let ini = "[General]\r\nA=1\r\nNetProxy=0|0||0||\r\nB=2\r\n[Other]\r\nC=3\r\n";
        assert_eq!(find_value(ini).as_deref(), Some("0|0||0||"));
        let out = replace_value(ini, "1|4|127.0.0.1|31080||");
        assert_eq!(out, "[General]\r\nA=1\r\nNetProxy=1|4|127.0.0.1|31080||\r\nB=2\r\n[Other]\r\nC=3\r\n");
    }

    #[test]
    fn insert_when_missing() {
        let ini = "[General]\nA=1\n\n[Other]\nC=3\n";
        assert_eq!(replace_value(ini, "x"), "[General]\nA=1\nNetProxy=x\n\n[Other]\nC=3\n");
    }
}
