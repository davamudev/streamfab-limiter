//! Análisis mínimo de paquetes IPv4/IPv6 + TCP/UDP.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

pub const TCP: u8 = 6;
pub const UDP: u8 = 17;
pub const SYN: u8 = 0x02;
pub const ACK: u8 = 0x10;

#[derive(Debug)]
pub struct Packet {
    pub proto: u8,
    pub src: IpAddr,
    pub dst: IpAddr,
    pub src_port: u16,
    pub dst_port: u16,
    pub total_len: usize,
    /// Desplazamiento de la cabecera TCP/UDP.
    pub l4_off: usize,
    pub payload_off: usize,
    pub payload_len: usize,
    /// Sólo TCP.
    pub flags: u8,
    pub window: u16,
    /// Opción "window scale" (sólo en SYN).
    pub wscale: Option<u8>,
}

/// Longitud total del paquete que empieza en `p` (para separar lotes).
pub fn packet_len(p: &[u8]) -> Option<usize> {
    match p.first()? >> 4 {
        4 if p.len() >= 20 => Some(u16::from_be_bytes([p[2], p[3]]) as usize),
        6 if p.len() >= 40 => Some(40 + u16::from_be_bytes([p[4], p[5]]) as usize),
        _ => None,
    }
}

pub fn parse(p: &[u8]) -> Option<Packet> {
    let (proto, src, dst, l4_off, total_len) = match p.first()? >> 4 {
        4 => {
            if p.len() < 20 {
                return None;
            }
            let ihl = ((p[0] & 0x0f) as usize) * 4;
            let total = u16::from_be_bytes([p[2], p[3]]) as usize;
            let frag = u16::from_be_bytes([p[6], p[7]]);
            if frag & 0x3fff != 0 {
                return None; // fragmentos: se dejan pasar sin tocar
            }
            let src = IpAddr::V4(Ipv4Addr::new(p[12], p[13], p[14], p[15]));
            let dst = IpAddr::V4(Ipv4Addr::new(p[16], p[17], p[18], p[19]));
            (p[9], src, dst, ihl, total)
        }
        6 => {
            if p.len() < 40 {
                return None;
            }
            let total = 40 + u16::from_be_bytes([p[4], p[5]]) as usize;
            let mut s = [0u8; 16];
            let mut d = [0u8; 16];
            s.copy_from_slice(&p[8..24]);
            d.copy_from_slice(&p[24..40]);
            (p[6], IpAddr::V6(Ipv6Addr::from(s)), IpAddr::V6(Ipv6Addr::from(d)), 40, total)
        }
        _ => return None,
    };
    let total_len = total_len.min(p.len());
    let l4 = p.get(l4_off..total_len)?;
    match proto {
        TCP => {
            if l4.len() < 20 {
                return None;
            }
            let doff = ((l4[12] >> 4) as usize) * 4;
            if doff < 20 || doff > l4.len() {
                return None;
            }
            let flags = l4[13];
            let mut wscale = None;
            if flags & SYN != 0 {
                let opts = &l4[20..doff];
                let mut i = 0;
                while i < opts.len() {
                    match opts[i] {
                        0 => break,
                        1 => i += 1,
                        kind => {
                            let len = *opts.get(i + 1)? as usize;
                            if len < 2 || i + len > opts.len() {
                                break;
                            }
                            if kind == 3 && len == 3 {
                                wscale = Some(opts[i + 2].min(14));
                            }
                            i += len;
                        }
                    }
                }
            }
            Some(Packet {
                proto,
                src,
                dst,
                src_port: u16::from_be_bytes([l4[0], l4[1]]),
                dst_port: u16::from_be_bytes([l4[2], l4[3]]),
                total_len,
                l4_off,
                payload_off: l4_off + doff,
                payload_len: l4.len() - doff,
                flags,
                window: u16::from_be_bytes([l4[14], l4[15]]),
                wscale,
            })
        }
        UDP => {
            if l4.len() < 8 {
                return None;
            }
            Some(Packet {
                proto,
                src,
                dst,
                src_port: u16::from_be_bytes([l4[0], l4[1]]),
                dst_port: u16::from_be_bytes([l4[2], l4[3]]),
                total_len,
                l4_off,
                payload_off: l4_off + 8,
                payload_len: l4.len() - 8,
                flags: 0,
                window: 0,
                wscale: None,
            })
        }
        _ => None,
    }
}

/// Sobrescribe la ventana TCP (hay que recalcular la suma de comprobación después).
pub fn set_tcp_window(p: &mut [u8], l4_off: usize, window: u16) {
    p[l4_off + 14..l4_off + 16].copy_from_slice(&window.to_be_bytes());
}

#[cfg(test)]
pub fn build_tcp_v4(src: [u8; 4], dst: [u8; 4], sport: u16, dport: u16, flags: u8, window: u16, wscale: Option<u8>, payload: &[u8]) -> Vec<u8> {
    let mut tcp = Vec::new();
    tcp.extend(sport.to_be_bytes());
    tcp.extend(dport.to_be_bytes());
    tcp.extend([0u8; 8]);
    let opts: Vec<u8> = match wscale {
        Some(s) => vec![2, 4, 0x05, 0xb4, 1, 3, 3, s], // MSS + NOP + WS
        None => vec![],
    };
    tcp.push((((20 + opts.len()) / 4) as u8) << 4);
    tcp.push(flags);
    tcp.extend(window.to_be_bytes());
    tcp.extend([0u8; 4]);
    tcp.extend(&opts);
    tcp.extend(payload);
    let mut ip = vec![0x45, 0];
    ip.extend(((20 + tcp.len()) as u16).to_be_bytes());
    ip.extend([0, 0, 0x40, 0, 64, TCP, 0, 0]);
    ip.extend(src);
    ip.extend(dst);
    ip.extend(tcp);
    ip
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_syn_with_wscale() {
        let p = build_tcp_v4([10, 0, 0, 2], [45, 57, 91, 1], 50000, 443, SYN, 64240, Some(8), &[]);
        assert_eq!(packet_len(&p), Some(p.len()));
        let x = parse(&p).unwrap();
        assert_eq!((x.src_port, x.dst_port, x.flags, x.window, x.wscale), (50000, 443, SYN, 64240, Some(8)));
        assert_eq!(x.payload_len, 0);
    }

    #[test]
    fn parses_payload_and_rewrites_window() {
        let mut p = build_tcp_v4([10, 0, 0, 2], [45, 57, 91, 1], 50000, 443, ACK, 1000, None, b"hello");
        let x = parse(&p).unwrap();
        assert_eq!(x.payload_len, 5);
        assert_eq!(&p[x.payload_off..x.payload_off + 5], b"hello");
        set_tcp_window(&mut p, x.l4_off, 77);
        assert_eq!(parse(&p).unwrap().window, 77);
    }
}
