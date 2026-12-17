//! Extrae el nombre del servidor (SNI) de un TLS ClientHello sin descifrar nada.

#[derive(Debug, PartialEq)]
pub enum Sni {
    Found(String),
    /// Faltan bytes para decidir.
    Incomplete,
    /// No es TLS o no lleva SNI.
    NotFound,
}

struct Cursor<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(n)?;
        let s = self.buf.get(self.pos..end)?;
        self.pos = end;
        Some(s)
    }
    fn u8(&mut self) -> Option<usize> {
        self.take(1).map(|b| b[0] as usize)
    }
    fn u16(&mut self) -> Option<usize> {
        self.take(2).map(|b| u16::from_be_bytes([b[0], b[1]]) as usize)
    }
    fn u24(&mut self) -> Option<usize> {
        self.take(3)
            .map(|b| ((b[0] as usize) << 16) | ((b[1] as usize) << 8) | b[2] as usize)
    }
}

fn parse_client_hello(body: &[u8]) -> Option<Option<String>> {
    let mut c = Cursor { buf: body, pos: 0 };
    if c.u8()? != 0x01 {
        return Some(None); // no es ClientHello
    }
    let _len = c.u24()?;
    c.take(2)?; // versión
    c.take(32)?; // random
    let sid = c.u8()?;
    c.take(sid)?;
    let cs = c.u16()?;
    c.take(cs)?;
    let comp = c.u8()?;
    c.take(comp)?;
    let ext_len = c.u16()?;
    let ext_end = c.pos + ext_len;
    while c.pos + 4 <= ext_end {
        let typ = c.u16()?;
        let len = c.u16()?;
        let data = c.take(len)?;
        if typ == 0x0000 {
            let mut s = Cursor { buf: data, pos: 0 };
            let list_len = s.u16()?;
            let list_end = (s.pos + list_len).min(data.len());
            while s.pos + 3 <= list_end {
                let name_type = s.u8()?;
                let name_len = s.u16()?;
                let name = s.take(name_len)?;
                if name_type == 0 {
                    return Some(
                        std::str::from_utf8(name)
                            .ok()
                            .map(|n| n.trim_end_matches('.').to_ascii_lowercase()),
                    );
                }
            }
            return Some(None);
        }
    }
    Some(None)
}

pub fn parse(buf: &[u8]) -> Sni {
    if buf.is_empty() {
        return Sni::Incomplete;
    }
    if buf[0] != 0x16 {
        return Sni::NotFound;
    }
    if buf.len() < 5 {
        return Sni::Incomplete;
    }
    let rec_len = u16::from_be_bytes([buf[3], buf[4]]) as usize;
    let available = &buf[5..buf.len().min(5 + rec_len)];
    match parse_client_hello(available) {
        Some(Some(name)) if !name.is_empty() => Sni::Found(name),
        Some(_) => Sni::NotFound,
        None if buf.len() < 5 + rec_len => Sni::Incomplete,
        None => Sni::NotFound,
    }
}

#[cfg(test)]
pub(crate) fn build_client_hello(host: &str) -> Vec<u8> {
    let name = host.as_bytes();
    let mut sni = Vec::new();
    sni.extend(((name.len() + 3) as u16).to_be_bytes()); // list len
    sni.push(0);
    sni.extend((name.len() as u16).to_be_bytes());
    sni.extend(name);

    let mut exts = Vec::new();
    // Una extensión cualquiera antes del SNI (supported_versions).
    exts.extend([0x00, 0x2b, 0x00, 0x03, 0x02, 0x03, 0x04]);
    exts.extend(0u16.to_be_bytes());
    exts.extend((sni.len() as u16).to_be_bytes());
    exts.extend(&sni);

    let mut hello = Vec::new();
    hello.extend([0x03, 0x03]);
    hello.extend([0xAB; 32]);
    hello.push(32);
    hello.extend([0xCD; 32]);
    hello.extend(4u16.to_be_bytes());
    hello.extend([0x13, 0x01, 0x13, 0x02]);
    hello.extend([1, 0]);
    hello.extend((exts.len() as u16).to_be_bytes());
    hello.extend(&exts);

    let mut hs = vec![0x01];
    hs.extend(&(hello.len() as u32).to_be_bytes()[1..]);
    hs.extend(&hello);

    let mut rec = vec![0x16, 0x03, 0x01];
    rec.extend((hs.len() as u16).to_be_bytes());
    rec.extend(&hs);
    rec
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_sni() {
        let ch = build_client_hello("Rr5---sn-h5q7.GoogleVideo.com");
        assert_eq!(parse(&ch), Sni::Found("rr5---sn-h5q7.googlevideo.com".into()));
    }

    #[test]
    fn incomplete_then_found() {
        let ch = build_client_hello("ipv4-c001.1.oca.nflxvideo.net");
        for cut in [1, 3, 5, 40, ch.len() - 1] {
            assert_eq!(parse(&ch[..cut]), Sni::Incomplete, "cut {cut}");
        }
        assert!(matches!(parse(&ch), Sni::Found(_)));
    }

    #[test]
    fn not_tls() {
        assert_eq!(parse(b"GET / HTTP/1.1\r\n"), Sni::NotFound);
    }
}
