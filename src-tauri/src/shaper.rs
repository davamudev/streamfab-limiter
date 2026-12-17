//! Motor WinDivert: limita la bajada de los procesos de StreamFab sin proxy.
//!
//! Para cada conexión de StreamFab:
//! 1. **Ventana TCP**: en los ACK que envía el PC se reduce la ventana de recepción
//!    anunciada, de modo que el servidor sólo puede enviar al ritmo del límite.
//! 2. **Cola de retardo**: los paquetes entrantes se entregan según un limitador
//!    GCRA (sin descartar), lo que fija el ritmo exacto y suaviza picos.
//! 3. **Descarte** sólo como último recurso si la cola de una conexión crece sin
//!    control (no debería ocurrir con la ventana limitada).

use crate::engine::{ConnInfo, Engine};
use crate::packet::{self, ACK, Packet, SYN, TCP, UDP};
use crate::sni;
use crate::windivert::{self as wd, Address, Handle, Lib};
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const NET_FILTER: &str = "!loopback and ((tcp and (tcp.SrcPort == 443 or tcp.DstPort == 443 or tcp.SrcPort == 80 or tcp.DstPort == 80)) or (udp and (udp.SrcPort == 443 or udp.DstPort == 443)))";
const FLOW_FILTER: &str = "!loopback and (tcp or udp)";
const MSS: f64 = 1460.0;
/// RTT mínimo usado para calcular la ventana (absorbe el retardo del propio limitador).
const MIN_RTT: Duration = Duration::from_millis(50);
/// Margen de la ventana sobre lo estrictamente necesario; la cola fija el ritmo exacto.
const WINDOW_HEADROOM: f64 = 1.5;
const MAX_HELLO: usize = 16 * 1024;
const PENDING_TTL: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Key {
    local: IpAddr,
    lport: u16,
    remote: IpAddr,
    rport: u16,
    proto: u8,
}

/// Datos del establecimiento de conexión, que llegan antes de saber el proceso.
struct Handshake {
    our_wscale: Option<u8>,
    synack_seen: bool,
    peer_wscale: bool,
    syn_at: Option<Instant>,
    rtt: Option<Duration>,
    hello: Vec<u8>,
    hello_done: bool,
    seen: Instant,
}

impl Handshake {
    fn new(now: Instant) -> Self {
        Self {
            our_wscale: None,
            synack_seen: false,
            peer_wscale: false,
            syn_at: None,
            rtt: None,
            hello: Vec::new(),
            hello_done: false,
            seen: now,
        }
    }

    /// Desplazamiento de escala de nuestra ventana, si se vio el handshake completo.
    fn shift(&self) -> Option<u8> {
        match (self.our_wscale, self.synack_seen) {
            (Some(s), true) => Some(if self.peer_wscale { s } else { 0 }),
            (None, true) if self.syn_at.is_some() => Some(0),
            _ => None,
        }
    }

    /// Acumula el ClientHello; devuelve el SNI cuando está completo.
    fn feed_hello(&mut self, payload: &[u8]) -> Option<String> {
        if self.hello_done {
            return None;
        }
        self.hello.extend_from_slice(payload);
        match sni::parse(&self.hello) {
            sni::Sni::Found(name) => {
                self.hello_done = true;
                self.hello = Vec::new();
                Some(name)
            }
            sni::Sni::Incomplete if self.hello.len() < MAX_HELLO => None,
            _ => {
                self.hello_done = true;
                self.hello = Vec::new();
                None
            }
        }
    }
}

struct Flow {
    conn: Arc<ConnInfo>,
    hs: Handshake,
    queued: usize,
    last_release: Instant,
}

struct Queued {
    at: Instant,
    seq: u64,
    data: Vec<u8>,
    addr: Address,
    key: Key,
    conn: Arc<ConnInfo>,
    /// Lleva datos (cuenta para las estadísticas).
    counts: bool,
}

impl PartialEq for Queued {
    fn eq(&self, o: &Self) -> bool {
        self.at == o.at && self.seq == o.seq
    }
}
impl Eq for Queued {}
impl PartialOrd for Queued {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Queued {
    // Montículo de mínimos: el que antes deba salir, primero.
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        o.at.cmp(&self.at).then(o.seq.cmp(&self.seq))
    }
}

struct Shared {
    engine: Arc<Engine>,
    net: Handle,
    stop: AtomicBool,
    targets: RwLock<HashSet<u32>>,
    flows: Mutex<HashMap<Key, Flow>>,
    pending: Mutex<HashMap<Key, Handshake>>,
    queue: Mutex<BinaryHeap<Queued>>,
    cv: Condvar,
    seq: AtomicU64,
    dropped: AtomicU64,
}

pub struct DivertEngine {
    shared: Arc<Shared>,
    flow_handle: Arc<Handle>,
    threads: Vec<JoinHandle<()>>,
}

fn open_error(e: std::io::Error) -> String {
    use crate::tr;
    match e.raw_os_error() {
        Some(5) => tr(
            "Hacen falta permisos de administrador para limitar la velocidad.",
            "Administrator rights are required to limit the speed.",
        )
        .into(),
        Some(2) => tr(
            "No se encontró el driver WinDivert64.sys junto al programa.",
            "The WinDivert64.sys driver was not found next to the program.",
        )
        .into(),
        Some(577) | Some(1275) => tr(
            "Windows ha bloqueado el driver WinDivert (firma o antivirus).",
            "Windows blocked the WinDivert driver (signature or antivirus).",
        )
        .into(),
        Some(654) => tr(
            "Otro programa está usando una versión distinta de WinDivert. Ciérralo y vuelve a intentarlo.",
            "Another program is using a different version of WinDivert. Close it and try again.",
        )
        .into(),
        _ => format!("{} {e}", tr("No se pudo iniciar el limitador:", "Could not start the limiter:")),
    }
}

impl DivertEngine {
    pub fn start(engine: Arc<Engine>, lib: &Arc<Lib>, targets: HashSet<u32>) -> Result<Self, String> {
        let flow_handle = Arc::new(
            Handle::open(lib, FLOW_FILTER, wd::LAYER_FLOW, 0, wd::FLAG_SNIFF | wd::FLAG_RECV_ONLY).map_err(open_error)?,
        );
        let net = Handle::open(lib, NET_FILTER, wd::LAYER_NETWORK, 0, 0).map_err(open_error)?;
        let shared = Arc::new(Shared {
            engine,
            net,
            stop: AtomicBool::new(false),
            targets: RwLock::new(targets),
            flows: Mutex::new(HashMap::new()),
            pending: Mutex::new(HashMap::new()),
            queue: Mutex::new(BinaryHeap::new()),
            cv: Condvar::new(),
            seq: AtomicU64::new(0),
            dropped: AtomicU64::new(0),
        });

        // Conexiones que ya existían antes de arrancar (sin datos de handshake).
        let targets = shared.targets.read().unwrap().clone();
        for (local, lport, remote, rport, pid) in crate::streamfab::tcp_connections() {
            if targets.contains(&pid) {
                let key = Key { local, lport, remote, rport, proto: TCP };
                shared.add_flow(key, Handshake::new(Instant::now()));
            }
        }

        let mut threads = Vec::new();
        let s = shared.clone();
        threads.push(std::thread::Builder::new().name("sfl-net".into()).spawn(move || s.net_loop()).unwrap());
        let s = shared.clone();
        threads.push(std::thread::Builder::new().name("sfl-shaper".into()).spawn(move || s.shaper_loop()).unwrap());
        let s = shared.clone();
        let fh = flow_handle.clone();
        threads.push(std::thread::Builder::new().name("sfl-flow".into()).spawn(move || s.flow_loop(&fh)).unwrap());
        Ok(Self { shared, flow_handle, threads })
    }

    pub fn set_targets(&self, pids: HashSet<u32>) {
        *self.shared.targets.write().unwrap() = pids;
    }

    pub fn flows(&self) -> usize {
        self.shared.flows.lock().unwrap().len()
    }

    pub fn dropped(&self) -> u64 {
        self.shared.dropped.load(Ordering::Relaxed)
    }

    pub fn is_alive(&self) -> bool {
        self.threads.iter().all(|t| !t.is_finished())
    }

    pub fn stop(self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        self.shared.net.shutdown_recv();
        self.flow_handle.shutdown_recv();
        self.shared.cv.notify_all();
        for t in self.threads {
            let _ = t.join();
        }
        let flows: Vec<Flow> = self.shared.flows.lock().unwrap().drain().map(|(_, f)| f).collect();
        for f in flows {
            self.shared.engine.unregister(&f.conn);
        }
    }
}

impl Shared {
    fn add_flow(&self, key: Key, hs: Handshake) {
        if self.flows.lock().unwrap().contains_key(&key) {
            return;
        }
        let mut hs = hs;
        let conn = self.engine.register(key.remote.to_string(), key.rport, None);
        if let Some(name) = hs.feed_hello(&[]) {
            self.engine.set_host(&conn, name);
        }
        let mut flows = self.flows.lock().unwrap();
        flows.entry(key).or_insert(Flow { conn, hs, queued: 0, last_release: Instant::now() });
    }

    fn is_target(&self, pid: u32) -> bool {
        if self.targets.read().unwrap().contains(&pid) {
            return true;
        }
        // Proceso nuevo (p. ej. un QCef recién creado): se comprueba si es hermano de uno conocido.
        let known: Vec<u32> = self.targets.read().unwrap().iter().copied().collect();
        let Some(path) = crate::streamfab::process_path(pid) else { return false };
        let dir = match path.rfind('\\') {
            Some(i) => &path[..=i],
            None => return false,
        };
        let is_sibling = known
            .iter()
            .filter_map(|p| crate::streamfab::process_path(*p))
            .any(|p| p.starts_with(dir));
        if is_sibling {
            self.targets.write().unwrap().insert(pid);
        }
        is_sibling
    }

    fn flow_loop(&self, handle: &Handle) {
        let mut buf = [0u8; 64];
        let mut addrs = [Address::default(); wd::BATCH_MAX];
        while !self.stop.load(Ordering::Relaxed) {
            let Ok((_, n)) = handle.recv_batch(&mut buf, &mut addrs) else { break };
            for a in &addrs[..n] {
                let f = a.flow();
                if f.protocol != TCP && f.protocol != UDP {
                    continue;
                }
                let key = Key { local: f.local, lport: f.local_port, remote: f.remote, rport: f.remote_port, proto: f.protocol };
                match a.event() {
                    wd::EVENT_FLOW_ESTABLISHED => {
                        if f.remote.is_loopback() || !self.is_target(f.pid) {
                            continue;
                        }
                        let hs = self.pending.lock().unwrap().remove(&key).unwrap_or_else(|| Handshake::new(Instant::now()));
                        self.add_flow(key, hs);
                    }
                    wd::EVENT_FLOW_DELETED => {
                        let removed = self.flows.lock().unwrap().remove(&key);
                        if let Some(fl) = removed {
                            self.engine.unregister(&fl.conn);
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    fn net_loop(&self) {
        // Cabe un lote completo de paquetes de hasta 64 KB (Windows agrupa segmentos entrantes).
        let mut buf = vec![0u8; wd::BATCH_MAX * 65_600];
        let mut addrs = [Address::default(); wd::BATCH_MAX];
        let mut last_prune = Instant::now();
        while !self.stop.load(Ordering::Relaxed) {
            let Ok((len, n)) = self.net.recv_batch(&mut buf, &mut addrs) else { break };
            let mut off = 0;
            for addr in addrs.iter_mut().take(n) {
                let Some(plen) = packet::packet_len(&buf[off..len]) else { break };
                let end = (off + plen).min(len);
                self.handle_packet(&mut buf[off..end], addr);
                off = end;
            }
            if last_prune.elapsed() > Duration::from_secs(5) {
                last_prune = Instant::now();
                let now = Instant::now();
                self.pending.lock().unwrap().retain(|_, h| now.duration_since(h.seen) < PENDING_TTL);
            }
        }
    }

    /// Límite por conexión (bytes/s) para calcular la ventana, si hay alguno.
    fn share_for(&self, conn: &ConnInfo) -> Option<f64> {
        let mut share: Option<f64> = None;
        let mut consider = |limit: Option<u64>, active: usize| {
            if let Some(l) = limit {
                let s = l as f64 / active.max(1) as f64;
                share = Some(share.map_or(s, |x: f64| x.min(s)));
            }
        };
        consider(self.engine.global.limit(), self.engine.active.load(Ordering::Relaxed));
        if let Some(svc) = conn.service() {
            consider(svc.limiter.limit(), svc.active.load(Ordering::Relaxed));
        }
        share
    }

    fn handle_packet(&self, pkt: &mut [u8], addr: &mut Address) {
        let Some(p) = packet::parse(pkt) else {
            let _ = self.net.send(pkt, addr);
            return;
        };
        let outbound = addr.outbound();
        let key = if outbound {
            Key { local: p.src, lport: p.src_port, remote: p.dst, rport: p.dst_port, proto: p.proto }
        } else {
            Key { local: p.dst, lport: p.dst_port, remote: p.src, rport: p.src_port, proto: p.proto }
        };
        let now = Instant::now();

        let mut flows = self.flows.lock().unwrap();
        let Some(flow) = flows.get_mut(&key) else {
            drop(flows);
            if p.proto == TCP {
                self.track_pending(&key, &p, pkt, outbound, now);
            }
            let _ = self.net.send(pkt, addr);
            return;
        };

        if outbound {
            if p.proto == TCP {
                self.observe_handshake(&mut flow.hs, &p, outbound, now);
                if p.payload_len > 0 && !flow.hs.hello_done {
                    if let Some(name) = flow.hs.feed_hello(&pkt[p.payload_off..p.payload_off + p.payload_len]) {
                        self.engine.set_host(&flow.conn, name);
                    }
                }
                if p.flags & ACK != 0 && p.flags & SYN == 0 {
                    self.clamp_window(flow, &p, pkt, addr);
                }
            }
            flow.conn.up.fetch_add(p.total_len as u64, Ordering::Relaxed);
            self.engine.total_up.fetch_add(p.total_len as u64, Ordering::Relaxed);
            drop(flows);
            let _ = self.net.send(pkt, addr);
            return;
        }

        // Entrante de una conexión de StreamFab.
        if p.proto == TCP {
            self.observe_handshake(&mut flow.hs, &p, outbound, now);
        }
        let len = p.total_len;
        let service = flow.conn.service();
        let global_limit = self.engine.global.limit();
        let service_limit = service.as_ref().and_then(|s| s.limiter.limit());
        let limited = global_limit.is_some() || service_limit.is_some();

        if (!limited || p.payload_len == 0) && flow.queued == 0 {
            // Sin límite (o sólo ACK/control) y nada en cola: pasa directo.
            let conn = flow.conn.clone();
            drop(flows);
            if self.net.send(pkt, addr).is_ok() && p.payload_len > 0 {
                self.account(&conn, len);
            }
            return;
        }

        // Válvula de seguridad: descartar sólo si la cola crece sin control.
        let min_limit = [global_limit, service_limit].into_iter().flatten().min().unwrap_or(u64::MAX);
        let cap = (min_limit.saturating_mul(4)).max(4 * 1024 * 1024) as usize;
        if p.payload_len > 0 && flow.queued + len > cap {
            self.dropped.fetch_add(1, Ordering::Relaxed);
            return;
        }

        let mut at = now;
        if p.payload_len > 0 && limited {
            let mut wait = self.engine.global.reserve(len);
            if let Some(s) = &service {
                wait = wait.max(s.limiter.reserve(len));
            }
            at = now + wait;
        }
        if at < flow.last_release {
            at = flow.last_release; // conservar el orden dentro de la conexión
        }
        flow.last_release = at;
        flow.queued += len;
        let item = Queued {
            at,
            seq: self.seq.fetch_add(1, Ordering::Relaxed),
            data: pkt.to_vec(),
            addr: *addr,
            key,
            conn: flow.conn.clone(),
            counts: p.payload_len > 0,
        };
        let mut q = self.queue.lock().unwrap();
        let earliest = q.peek().map_or(true, |top| at < top.at);
        q.push(item);
        drop(q);
        drop(flows);
        if earliest {
            self.cv.notify_one();
        }
    }

    fn observe_handshake(&self, hs: &mut Handshake, p: &Packet, outbound: bool, now: Instant) {
        if p.flags & SYN == 0 {
            return;
        }
        if outbound && p.flags & ACK == 0 {
            hs.our_wscale = p.wscale;
            hs.syn_at = Some(now);
        } else if !outbound && p.flags & ACK != 0 {
            hs.synack_seen = true;
            hs.peer_wscale = p.wscale.is_some();
            if let Some(t) = hs.syn_at {
                hs.rtt = Some(now.duration_since(t));
            }
        }
    }

    /// Guarda handshake y ClientHello de conexiones aún sin proceso asociado.
    fn track_pending(&self, key: &Key, p: &Packet, pkt: &[u8], outbound: bool, now: Instant) {
        let is_syn = p.flags & SYN != 0 && p.flags & ACK == 0 && outbound;
        let mut pending = self.pending.lock().unwrap();
        if is_syn {
            if pending.len() > 20_000 {
                return;
            }
            let mut hs = Handshake::new(now);
            self.observe_handshake(&mut hs, p, outbound, now);
            pending.insert(*key, hs);
            return;
        }
        if let Some(hs) = pending.get_mut(key) {
            self.observe_handshake(hs, p, outbound, now);
            if outbound && p.payload_len > 0 && !hs.hello_done && hs.hello.len() < MAX_HELLO {
                // Sólo se acumula; el SNI se resuelve al asociar la conexión.
                hs.hello.extend_from_slice(&pkt[p.payload_off..p.payload_off + p.payload_len]);
            }
        }
    }

    /// Reduce la ventana anunciada para que el servidor no supere el límite.
    fn clamp_window(&self, flow: &Flow, p: &Packet, pkt: &mut [u8], addr: &mut Address) {
        let Some(shift) = flow.hs.shift() else { return };
        let Some(share) = self.share_for(&flow.conn) else { return };
        let rtt = flow.hs.rtt.unwrap_or(MIN_RTT).max(MIN_RTT).as_secs_f64();
        let desired = (share * rtt * WINDOW_HEADROOM).max(4.0 * MSS);
        let field = (desired / f64::from(1u32 << shift)).ceil().clamp(1.0, 65535.0) as u16;
        if field < p.window {
            packet::set_tcp_window(pkt, p.l4_off, field);
            self.net.recalc_checksums(pkt, addr);
        }
    }

    fn account(&self, conn: &ConnInfo, len: usize) {
        let n = len as u64;
        conn.down.fetch_add(n, Ordering::Relaxed);
        if let Some(s) = conn.service() {
            s.down.fetch_add(n, Ordering::Relaxed);
        }
        self.engine.total_down.fetch_add(n, Ordering::Relaxed);
    }

    fn shaper_loop(&self) {
        loop {
            let mut due = Vec::new();
            {
                let mut q = self.queue.lock().unwrap();
                loop {
                    let stopping = self.stop.load(Ordering::Relaxed);
                    let now = Instant::now();
                    match q.peek() {
                        None if stopping => return,
                        None => {
                            q = self.cv.wait_timeout(q, Duration::from_millis(200)).unwrap().0;
                        }
                        Some(top) if top.at <= now || stopping => break,
                        Some(top) => {
                            let wait = top.at - now;
                            q = self.cv.wait_timeout(q, wait).unwrap().0;
                        }
                    }
                }
                let stopping = self.stop.load(Ordering::Relaxed);
                let now = Instant::now() + Duration::from_micros(500);
                while q.peek().is_some_and(|t| t.at <= now || stopping) {
                    due.push(q.pop().unwrap());
                }
            }
            for item in &due {
                let ok = self.net.send(&item.data, &item.addr).is_ok();
                if ok && item.counts {
                    self.account(&item.conn, item.data.len());
                }
            }
            let mut flows = self.flows.lock().unwrap();
            for item in due {
                if let Some(f) = flows.get_mut(&item.key) {
                    f.queued = f.queued.saturating_sub(item.data.len());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handshake_shift() {
        let now = Instant::now();
        let mut hs = Handshake::new(now);
        assert_eq!(hs.shift(), None);
        hs.our_wscale = Some(8);
        hs.syn_at = Some(now);
        assert_eq!(hs.shift(), None);
        hs.synack_seen = true;
        hs.peer_wscale = true;
        assert_eq!(hs.shift(), Some(8));
        hs.peer_wscale = false;
        assert_eq!(hs.shift(), Some(0));
    }

    #[test]
    fn hello_across_segments() {
        let ch = sni::build_client_hello("ipv4-c001.oca.nflxvideo.net");
        let mut hs = Handshake::new(Instant::now());
        let mid = ch.len() / 2;
        assert_eq!(hs.feed_hello(&ch[..mid]), None);
        assert_eq!(hs.feed_hello(&ch[mid..]).as_deref(), Some("ipv4-c001.oca.nflxvideo.net"));
        assert!(hs.hello_done);
    }

    #[test]
    fn queue_is_min_heap_and_stable() {
        let t0 = Instant::now();
        let mk = |ms: u64, seq: u64| Queued {
            at: t0 + Duration::from_millis(ms),
            seq,
            data: vec![],
            addr: Address::default(),
            key: Key { local: "1.1.1.1".parse().unwrap(), lport: 1, remote: "2.2.2.2".parse().unwrap(), rport: 2, proto: TCP },
            conn: Arc::new(Engine::new()).register("x".into(), 1, None),
            counts: false,
        };
        let mut h = BinaryHeap::new();
        h.push(mk(30, 0));
        h.push(mk(10, 1));
        h.push(mk(10, 2));
        h.push(mk(20, 3));
        let order: Vec<u64> = std::iter::from_fn(|| h.pop().map(|q| q.seq)).collect();
        assert_eq!(order, vec![1, 2, 3, 0]);
    }
}
