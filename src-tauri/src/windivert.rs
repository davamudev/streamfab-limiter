//! Enlace mínimo con WinDivert 2.2 (WinDivert.dll + WinDivert64.sys junto al ejecutable).
//! Se carga dinámicamente para poder mostrar un error claro si falta la DLL.

use std::ffi::{CString, c_void};
use std::io;
use std::net::{IpAddr, Ipv6Addr};
use std::sync::Arc;

pub const LAYER_NETWORK: u32 = 0;
pub const LAYER_FLOW: u32 = 2;
pub const FLAG_SNIFF: u64 = 0x0001;
pub const FLAG_RECV_ONLY: u64 = 0x0004;
pub const EVENT_FLOW_ESTABLISHED: u8 = 1;
pub const EVENT_FLOW_DELETED: u8 = 2;
const SHUTDOWN_RECV: u32 = 1;
const PARAM_QUEUE_LENGTH: u32 = 0;
const PARAM_QUEUE_TIME: u32 = 1;
const PARAM_QUEUE_SIZE: u32 = 2;
pub const BATCH_MAX: usize = 64;

/// WINDIVERT_ADDRESS (80 bytes).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Address {
    pub timestamp: i64,
    bits: u32,
    _reserved2: u32,
    data: [u8; 64],
}

impl Default for Address {
    fn default() -> Self {
        Self { timestamp: 0, bits: 0, _reserved2: 0, data: [0; 64] }
    }
}

const _: () = assert!(std::mem::size_of::<Address>() == 80);

pub struct FlowInfo {
    pub pid: u32,
    pub local: IpAddr,
    pub remote: IpAddr,
    pub local_port: u16,
    pub remote_port: u16,
    pub protocol: u8,
}

/// WinDivert guarda las direcciones como IPv6 en orden de host (palabra 0 = menos significativa);
/// las IPv4 llegan como ::ffff:a.b.c.d.
fn decode_addr(words: [u32; 4]) -> IpAddr {
    let v = ((words[3] as u128) << 96) | ((words[2] as u128) << 64) | ((words[1] as u128) << 32) | words[0] as u128;
    let v6 = Ipv6Addr::from(v);
    match v6.to_ipv4_mapped() {
        Some(v4) => IpAddr::V4(v4),
        None => IpAddr::V6(v6),
    }
}

impl Address {
    pub fn event(&self) -> u8 {
        ((self.bits >> 8) & 0xff) as u8
    }
    pub fn outbound(&self) -> bool {
        (self.bits >> 17) & 1 == 1
    }
    pub fn flow(&self) -> FlowInfo {
        let d = &self.data;
        let u32_at = |o: usize| u32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]);
        let words = |o: usize| [u32_at(o), u32_at(o + 4), u32_at(o + 8), u32_at(o + 12)];
        FlowInfo {
            pid: u32_at(16),
            local: decode_addr(words(20)),
            remote: decode_addr(words(36)),
            local_port: u16::from_le_bytes([d[52], d[53]]),
            remote_port: u16::from_le_bytes([d[54], d[55]]),
            protocol: d[56],
        }
    }
}

type OpenFn = unsafe extern "C" fn(*const i8, u32, i16, u64) -> *mut c_void;
type RecvExFn =
    unsafe extern "C" fn(*mut c_void, *mut c_void, u32, *mut u32, u64, *mut Address, *mut u32, *mut c_void) -> i32;
type SendFn = unsafe extern "C" fn(*mut c_void, *const c_void, u32, *mut u32, *const Address) -> i32;
type ShutdownFn = unsafe extern "C" fn(*mut c_void, u32) -> i32;
type CloseFn = unsafe extern "C" fn(*mut c_void) -> i32;
type SetParamFn = unsafe extern "C" fn(*mut c_void, u32, u64) -> i32;
type ChecksumFn = unsafe extern "C" fn(*mut c_void, u32, *mut Address, u64) -> i32;

pub struct Lib {
    _lib: libloading::Library,
    open: OpenFn,
    recv_ex: RecvExFn,
    send: SendFn,
    shutdown: ShutdownFn,
    close: CloseFn,
    set_param: SetParamFn,
    checksums: ChecksumFn,
}

impl Lib {
    pub fn load() -> Result<Arc<Lib>, String> {
        let dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .ok_or("No se encontró la carpeta del programa")?;
        let dll = dir.join("WinDivert.dll");
        if !dir.join("WinDivert64.sys").exists() || !dll.exists() {
            return Err(format!("Faltan WinDivert.dll / WinDivert64.sys en {}", dir.display()));
        }
        unsafe {
            let lib = libloading::Library::new(&dll).map_err(|e| format!("No se pudo cargar WinDivert.dll: {e}"))?;
            macro_rules! sym {
                ($name:literal) => {
                    *lib.get($name).map_err(|e| format!("WinDivert.dll incompleta: {e}"))?
                };
            }
            Ok(Arc::new(Lib {
                open: sym!(b"WinDivertOpen\0"),
                recv_ex: sym!(b"WinDivertRecvEx\0"),
                send: sym!(b"WinDivertSend\0"),
                shutdown: sym!(b"WinDivertShutdown\0"),
                close: sym!(b"WinDivertClose\0"),
                set_param: sym!(b"WinDivertSetParam\0"),
                checksums: sym!(b"WinDivertHelperCalcChecksums\0"),
                _lib: lib,
            }))
        }
    }
}

pub struct Handle {
    lib: Arc<Lib>,
    h: *mut c_void,
}

// El handle de WinDivert admite recv/send concurrentes desde varios hilos.
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}

impl Handle {
    pub fn open(lib: &Arc<Lib>, filter: &str, layer: u32, priority: i16, flags: u64) -> io::Result<Handle> {
        let f = CString::new(filter).unwrap();
        let h = unsafe { (lib.open)(f.as_ptr(), layer, priority, flags) };
        if h.is_null() || h as isize == -1 {
            return Err(io::Error::last_os_error());
        }
        let handle = Handle { lib: lib.clone(), h };
        if layer == LAYER_NETWORK {
            unsafe {
                (lib.set_param)(h, PARAM_QUEUE_LENGTH, 8192);
                (lib.set_param)(h, PARAM_QUEUE_TIME, 2000);
                (lib.set_param)(h, PARAM_QUEUE_SIZE, 32 * 1024 * 1024);
            }
        }
        Ok(handle)
    }

    /// Recibe hasta `addrs.len()` paquetes concatenados en `buf`. Devuelve (bytes, nº de paquetes).
    pub fn recv_batch(&self, buf: &mut [u8], addrs: &mut [Address]) -> io::Result<(usize, usize)> {
        let mut recv_len = 0u32;
        let mut addr_len = (addrs.len() * std::mem::size_of::<Address>()) as u32;
        let ok = unsafe {
            (self.lib.recv_ex)(
                self.h,
                buf.as_mut_ptr() as *mut c_void,
                buf.len() as u32,
                &mut recv_len,
                0,
                addrs.as_mut_ptr(),
                &mut addr_len,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok((recv_len as usize, addr_len as usize / std::mem::size_of::<Address>()))
    }

    pub fn send(&self, pkt: &[u8], addr: &Address) -> io::Result<()> {
        let mut sent = 0u32;
        let ok = unsafe { (self.lib.send)(self.h, pkt.as_ptr() as *const c_void, pkt.len() as u32, &mut sent, addr) };
        if ok == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
    }

    pub fn recalc_checksums(&self, pkt: &mut [u8], addr: &mut Address) {
        unsafe {
            (self.lib.checksums)(pkt.as_mut_ptr() as *mut c_void, pkt.len() as u32, addr, 0);
        }
    }

    /// Deja de recibir (los hilos bloqueados en recv salen) pero permite seguir enviando.
    pub fn shutdown_recv(&self) {
        unsafe {
            (self.lib.shutdown)(self.h, SHUTDOWN_RECV);
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            (self.lib.close)(self.h);
        }
    }
}

/// Descarga el driver de WinDivert de memoria para que no bloquee su archivo
/// (p. ej. al actualizar). Si otro programa lo está usando, no hace nada.
pub fn unload_driver() {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("sc")
        .args(["stop", "WinDivert"])
        .creation_flags(0x0800_0000) // sin ventana
        .output();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_mapped_ipv4() {
        // ::ffff:192.168.1.10 → palabras [0xC0A8010A, 0x0000FFFF, 0, 0]
        assert_eq!(decode_addr([0xC0A8010A, 0xFFFF, 0, 0]), "192.168.1.10".parse::<IpAddr>().unwrap());
        assert_eq!(decode_addr([1, 0, 0, 0x20010db8]), "2001:db8::1".parse::<IpAddr>().unwrap());
    }

    #[test]
    fn address_bits() {
        let mut a = Address::default();
        a.bits = (2 << 0) | (1 << 8) | (1 << 17);
        assert_eq!(a.event(), 1);
        assert!(a.outbound());
    }
}
