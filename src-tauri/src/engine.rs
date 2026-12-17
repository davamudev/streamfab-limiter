//! Estado compartido del motor: limitadores, módulos, conexiones y estadísticas.

use crate::limiter::Limiter;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;

pub struct ServiceRt {
    pub id: String,
    domains: RwLock<Vec<String>>,
    pub limiter: Limiter,
    pub down: AtomicU64,
    /// Conexiones de este módulo que recibieron datos en el último muestreo.
    pub active: AtomicUsize,
}

impl ServiceRt {
    fn matches(&self, host: &str) -> bool {
        self.domains
            .read()
            .unwrap()
            .iter()
            .any(|d| domain_matches(host, d))
    }
}

/// `host` coincide con `domain` si es igual o es un subdominio suyo.
pub fn domain_matches(host: &str, domain: &str) -> bool {
    if domain.is_empty() {
        return false;
    }
    host == domain
        || (host.len() > domain.len()
            && host.ends_with(domain)
            && host.as_bytes()[host.len() - domain.len() - 1] == b'.')
}

pub struct ConnInfo {
    pub id: u64,
    pub host: Mutex<String>,
    pub port: u16,
    pub service: Mutex<Option<Arc<ServiceRt>>>,
    pub started: Instant,
    pub down: AtomicU64,
    pub up: AtomicU64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostInfo {
    pub host: String,
    pub service_id: Option<String>,
    pub bytes: u64,
    pub conns: u64,
    pub last_seen: i64,
    pub active: bool,
}

const MAX_RECENT_HOSTS: usize = 300;

pub struct Engine {
    pub global: Limiter,
    services: RwLock<Vec<Arc<ServiceRt>>>,
    conns: Mutex<HashMap<u64, Arc<ConnInfo>>>,
    recent: Mutex<HashMap<String, HostInfo>>,
    next_id: AtomicU64,
    pub total_down: AtomicU64,
    pub total_up: AtomicU64,
    /// Conexiones que recibieron datos en el último muestreo.
    pub active: AtomicUsize,
}

impl ConnInfo {
    pub fn host(&self) -> String {
        self.host.lock().unwrap().clone()
    }
    pub fn service(&self) -> Option<Arc<ServiceRt>> {
        self.service.lock().unwrap().clone()
    }
    pub fn service_id(&self) -> Option<String> {
        self.service.lock().unwrap().as_ref().map(|s| s.id.clone())
    }
}

pub struct ServiceDef<'a> {
    pub id: &'a str,
    pub domains: &'a [String],
}

impl Engine {
    pub fn new() -> Self {
        Self {
            global: Limiter::new(None),
            services: RwLock::new(Vec::new()),
            conns: Mutex::new(HashMap::new()),
            recent: Mutex::new(HashMap::new()),
            next_id: AtomicU64::new(1),
            total_down: AtomicU64::new(0),
            total_up: AtomicU64::new(0),
            active: AtomicUsize::new(0),
        }
    }

    /// Sincroniza la lista de módulos conservando los limitadores existentes por id.
    pub fn set_services(&self, defs: &[ServiceDef]) {
        let mut services = self.services.write().unwrap();
        let mut next = Vec::with_capacity(defs.len());
        for def in defs {
            let rt = match services.iter().find(|s| s.id == def.id) {
                Some(existing) => existing.clone(),
                None => Arc::new(ServiceRt {
                    id: def.id.to_string(),
                    domains: RwLock::new(Vec::new()),
                    limiter: Limiter::new(None),
                    down: AtomicU64::new(0),
                    active: AtomicUsize::new(0),
                }),
            };
            *rt.domains.write().unwrap() = def.domains.to_vec();
            next.push(rt);
        }
        *services = next;
    }

    pub fn set_service_limit(&self, id: &str, limit: Option<u64>) {
        if let Some(s) = self.services.read().unwrap().iter().find(|s| s.id == id) {
            s.limiter.set_limit(limit);
        }
    }

    pub fn services(&self) -> Vec<Arc<ServiceRt>> {
        self.services.read().unwrap().clone()
    }

    pub fn classify(&self, host: &str) -> Option<Arc<ServiceRt>> {
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        self.services
            .read()
            .unwrap()
            .iter()
            .find(|s| s.matches(&host))
            .cloned()
    }

    pub fn register(&self, host: String, port: u16, service: Option<Arc<ServiceRt>>) -> Arc<ConnInfo> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let info = Arc::new(ConnInfo {
            id,
            host: Mutex::new(host),
            port,
            service: Mutex::new(service),
            started: Instant::now(),
            down: AtomicU64::new(0),
            up: AtomicU64::new(0),
        });
        self.conns.lock().unwrap().insert(id, info.clone());
        info
    }

    /// Cambia el host de una conexión (p. ej. al leer el SNI) y la reclasifica.
    pub fn set_host(&self, conn: &ConnInfo, host: String) {
        let service = self.classify(&host);
        *conn.host.lock().unwrap() = host;
        *conn.service.lock().unwrap() = service;
    }

    pub fn unregister(&self, conn: &ConnInfo) {
        // Orden de bloqueo: recent → conns (igual que en `hosts`), para que la
        // conexión nunca desaparezca de ambos a la vez.
        let mut recent = self.recent.lock().unwrap();
        self.conns.lock().unwrap().remove(&conn.id);
        let host = conn.host();
        let entry = recent.entry(host.clone()).or_insert_with(|| HostInfo {
            host,
            service_id: None,
            bytes: 0,
            conns: 0,
            last_seen: 0,
            active: false,
        });
        entry.service_id = conn.service_id();
        entry.bytes += conn.down.load(Ordering::Relaxed) + conn.up.load(Ordering::Relaxed);
        entry.conns += 1;
        entry.last_seen = chrono::Local::now().timestamp_millis();
        if recent.len() > MAX_RECENT_HOSTS {
            if let Some(oldest) = recent
                .values()
                .min_by_key(|h| h.last_seen)
                .map(|h| h.host.clone())
            {
                recent.remove(&oldest);
            }
        }
    }

    pub fn active_conns(&self) -> Vec<Arc<ConnInfo>> {
        self.conns.lock().unwrap().values().cloned().collect()
    }

    /// Hosts recientes y activos, del más reciente al más antiguo.
    pub fn hosts(&self) -> Vec<HostInfo> {
        let recent = self.recent.lock().unwrap();
        let mut map: HashMap<String, HostInfo> = recent.clone();
        let active = self.active_conns();
        drop(recent);
        let now = chrono::Local::now().timestamp_millis();
        for c in active {
            let host = c.host();
            let e = map.entry(host.clone()).or_insert_with(|| HostInfo {
                host,
                service_id: None,
                bytes: 0,
                conns: 0,
                last_seen: now,
                active: true,
            });
            e.service_id = c.service_id();
            e.bytes += c.down.load(Ordering::Relaxed) + c.up.load(Ordering::Relaxed);
            e.conns += 1;
            e.last_seen = now;
            e.active = true;
        }
        let mut v: Vec<HostInfo> = map.into_values().collect();
        v.sort_by(|a, b| b.active.cmp(&a.active).then(b.last_seen.cmp(&a.last_seen)));
        v
    }
}

// ---------------------------------------------------------------------------
// Muestreo de velocidades
// ---------------------------------------------------------------------------

#[derive(Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ConnTraffic {
    pub id: u64,
    pub host: String,
    pub port: u16,
    pub service_id: Option<String>,
    pub down: u64,
    pub down_total: u64,
    pub up_total: u64,
    pub age_secs: u64,
}

#[derive(Clone, Default)]
pub struct TrafficSample {
    pub down: u64,
    pub up: u64,
    pub services: HashMap<String, u64>,
    pub conns: Vec<ConnTraffic>,
    pub active_conns: usize,
}

pub struct Sampler {
    last: Instant,
    last_down: u64,
    last_up: u64,
    last_services: HashMap<String, u64>,
    last_conns: HashMap<u64, u64>,
}

impl Sampler {
    pub fn new(engine: &Engine) -> Self {
        Self {
            last: Instant::now(),
            last_down: engine.total_down.load(Ordering::Relaxed),
            last_up: engine.total_up.load(Ordering::Relaxed),
            last_services: HashMap::new(),
            last_conns: HashMap::new(),
        }
    }

    pub fn sample(&mut self, engine: &Engine, max_conns: usize) -> TrafficSample {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f64().max(0.001);
        self.last = now;
        let per_sec = |delta: u64| (delta as f64 / dt).round() as u64;

        let down = engine.total_down.load(Ordering::Relaxed);
        let up = engine.total_up.load(Ordering::Relaxed);
        let mut out = TrafficSample {
            down: per_sec(down.saturating_sub(self.last_down)),
            up: per_sec(up.saturating_sub(self.last_up)),
            ..Default::default()
        };
        self.last_down = down;
        self.last_up = up;

        let mut next_services = HashMap::new();
        for s in engine.services() {
            let v = s.down.load(Ordering::Relaxed);
            let prev = self.last_services.get(&s.id).copied().unwrap_or(v);
            out.services.insert(s.id.clone(), per_sec(v.saturating_sub(prev)));
            next_services.insert(s.id.clone(), v);
        }
        self.last_services = next_services;

        let mut next_conns = HashMap::new();
        let active = engine.active_conns();
        let mut busy_global = 0usize;
        let mut busy_services: HashMap<String, usize> = HashMap::new();
        out.active_conns = active.len();
        let mut conns: Vec<ConnTraffic> = active
            .iter()
            .map(|c| {
                let d = c.down.load(Ordering::Relaxed);
                let prev = self.last_conns.get(&c.id).copied().unwrap_or(0);
                next_conns.insert(c.id, d);
                let service_id = c.service_id();
                if d > prev {
                    busy_global += 1;
                    if let Some(id) = &service_id {
                        *busy_services.entry(id.clone()).or_default() += 1;
                    }
                }
                ConnTraffic {
                    id: c.id,
                    host: c.host(),
                    port: c.port,
                    service_id,
                    down: per_sec(d.saturating_sub(prev)),
                    down_total: d,
                    up_total: c.up.load(Ordering::Relaxed),
                    age_secs: c.started.elapsed().as_secs(),
                }
            })
            .collect();
        self.last_conns = next_conns;
        engine.active.store(busy_global, Ordering::Relaxed);
        for s in engine.services() {
            s.active.store(busy_services.get(&s.id).copied().unwrap_or(0), Ordering::Relaxed);
        }
        conns.sort_by(|a, b| b.down.cmp(&a.down).then(b.down_total.cmp(&a.down_total)));
        conns.truncate(max_conns);
        out.conns = conns;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domain_matching() {
        assert!(domain_matches("googlevideo.com", "googlevideo.com"));
        assert!(domain_matches("rr3---sn-abc.googlevideo.com", "googlevideo.com"));
        assert!(!domain_matches("notgooglevideo.com", "googlevideo.com"));
        assert!(!domain_matches("googlevideo.com.evil", "googlevideo.com"));
        assert!(!domain_matches("anything", ""));
    }

    #[test]
    fn classify_and_keep_limiters() {
        let e = Engine::new();
        let yt = vec!["googlevideo.com".to_string()];
        e.set_services(&[ServiceDef { id: "youtube", domains: &yt }]);
        e.set_service_limit("youtube", Some(1_000_000));
        assert_eq!(e.classify("RR1.GoogleVideo.com").unwrap().id, "youtube");
        assert!(e.classify("example.com").is_none());
        // Re-sincronizar conserva el limitador.
        e.set_services(&[ServiceDef { id: "youtube", domains: &yt }]);
        assert_eq!(e.classify("a.googlevideo.com").unwrap().limiter.limit(), Some(1_000_000));
    }
}
