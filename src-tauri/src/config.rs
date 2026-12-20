//! Configuración persistente (JSON).

use crate::schedule::{GLOBAL, MAX_JITTER, Rule};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Service {
    pub id: String,
    pub name: String,
    pub color: String,
    /// Dominios añadidos por el usuario (los predeterminados van en el código).
    pub domains: Vec<String>,
    /// Dominios predeterminados que el usuario ha desactivado.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub disabled_defaults: Vec<String>,
    /// Límite del módulo cuando no hay franja; `None` = sin límite propio.
    pub default_limit: Option<u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    pub enabled: bool,
    pub global_default: Option<u64>,
    pub rules: Vec<Rule>,
    pub services: Vec<Service>,
    pub autostart: bool,
    pub open_on_streamfab: bool,
    pub notify_streamfab: bool,
    pub notify_changes: bool,
    pub close_to_tray: bool,
    /// Carpeta de instalación de StreamFab (detectada).
    pub streamfab_dir: Option<String>,
    /// Valor de NetProxy anterior a la versión con proxy (para restaurarlo).
    pub streamfab_previous_line: Option<String>,
    pub first_run_done: bool,
    /// Versión de la lista de módulos por defecto (para migrar configuraciones antiguas).
    #[serde(default)]
    pub defaults_version: u32,
    /// "es" o "en".
    pub language: String,
    /// Semilla secreta (hex) de las franjas aleatorias; la gestiona el backend.
    pub random_seed: String,
}

pub const DEFAULTS_VERSION: u32 = 4;

/// Plataformas por defecto, en este orden: (id, nombre, color, dominios predeterminados).
const BUILTIN: &[(&str, &str, &str, &[&str])] = &[
    ("prime", "Prime Video", "#00a8e1", &["aiv-cdn.net", "aiv-delivery.net", "primevideo.com", "amazonvideo.com", "pv-cdn.net", "akamaized.com", "akamaized.net", "akamaihd.net"]),
    ("netflix", "Netflix", "#e50914", &["nflxvideo.net", "netflix.com", "nflxso.net", "nflxext.com", "nflximg.net"]),
    ("disney", "Disney+", "#113ccf", &["dssott.com", "disney-plus.net", "disneyplus.com", "bamgrid.com", "dssedge.com"]),
    ("hbomax", "HBO Max", "#7b2ff7", &["hbomax.com", "max.com", "hbomaxcdn.com", "hbo.com", "discomax.com"]),
    ("appletv", "Apple TV", "#a2aaad", &["tv.apple.com", "play.itunes.apple.com", "play-edge.itunes.apple.com", "hls.itunes.apple.com", "aod.itunes.apple.com"]),
    ("skyshowtime", "SkyShowTime", "#c13aa5", &["skyshowtime.com", "skyshowtime.net"]),
    ("crunchyroll", "Crunchyroll", "#ff5e00", &["crunchyroll.com", "vrv.co"]),
    ("dazn", "DAZN", "#f2f2ee", &["dazn.com", "dazndn.com", "indazn.com"]),
];

/// Dominios añadidos a los predeterminados en la v4 (activos también en configuraciones antiguas).
const NEW_IN_V4: &[&str] = &["akamaized.com", "akamaized.net", "akamaihd.net"];

/// Dominios predeterminados de un módulo (vacío para los módulos propios).
pub fn builtin_domains(id: &str) -> &'static [&'static str] {
    BUILTIN.iter().find(|b| b.0 == id).map(|b| b.3).unwrap_or(&[])
}

/// Dominios predeterminados de todos los módulos, para la interfaz.
pub fn builtin_domain_map() -> std::collections::HashMap<String, Vec<String>> {
    BUILTIN
        .iter()
        .map(|b| (b.0.to_string(), b.3.iter().map(|d| d.to_string()).collect()))
        .collect()
}

/// Plataformas por defecto, sin dominios propios del usuario.
pub fn default_services() -> Vec<Service> {
    BUILTIN
        .iter()
        .map(|&(id, name, color, _)| Service {
            id: id.into(),
            name: name.into(),
            color: color.into(),
            domains: Vec::new(),
            disabled_defaults: Vec::new(),
            default_limit: None,
        })
        .collect()
}

impl Service {
    /// Dominios con los que se reconoce el módulo: predeterminados activos + propios.
    pub fn effective_domains(&self) -> Vec<String> {
        let mut out: Vec<String> = builtin_domains(&self.id)
            .iter()
            .filter(|d| !self.disabled_defaults.iter().any(|x| x == *d))
            .map(|d| d.to_string())
            .collect();
        for d in &self.domains {
            if !out.contains(d) {
                out.push(d.clone());
            }
        }
        out
    }
}

/// Pasa una configuración antigua a la lista de plataformas actual conservando
/// los límites y dominios del usuario. Los módulos propios quedan al final.
fn migrate(mut cfg: Config) -> Config {
    if cfg.defaults_version < 2 {
        cfg = migrate_v2(cfg);
    }
    if cfg.defaults_version < 3 {
        // v3: YouTube deja de ser un módulo.
        cfg.services.retain(|s| s.id != "youtube");
        cfg.rules.retain(|r| r.scope != "youtube");
    }
    if cfg.defaults_version < 4 {
        // v4: los dominios predeterminados pasan al código. Los que el usuario
        // había quitado quedan desactivados; los nuevos de la v4, activos.
        for s in &mut cfg.services {
            let builtin = builtin_domains(&s.id);
            if builtin.is_empty() {
                continue;
            }
            s.disabled_defaults = builtin
                .iter()
                .filter(|d| !NEW_IN_V4.contains(d) && !s.domains.iter().any(|x| x == *d))
                .map(|d| d.to_string())
                .collect();
            s.domains.retain(|d| !builtin.contains(&d.as_str()));
        }
    }
    cfg.defaults_version = DEFAULTS_VERSION;
    cfg
}

fn migrate_v2(mut cfg: Config) -> Config {
    // Ids antiguos → nuevos.
    for s in &mut cfg.services {
        if s.id == "max" {
            s.id = "hbomax".into();
        }
    }
    for r in &mut cfg.rules {
        if r.scope == "max" {
            r.scope = "hbomax".into();
        }
    }
    let mut old = std::mem::take(&mut cfg.services);
    let mut next = Vec::new();
    for def in default_services() {
        match old.iter().position(|s| s.id == def.id) {
            Some(i) => {
                let mut s = old.remove(i);
                s.name = def.name.clone();
                s.color = def.color.clone();
                s.domains.retain(|d| d != "media-amazon.com");
                for d in builtin_domains(&def.id) {
                    if !s.domains.iter().any(|x| x == d) {
                        s.domains.push(d.to_string());
                    }
                }
                next.push(s);
            }
            None => next.push(def),
        }
    }
    next.extend(old);
    cfg.services = next;
    cfg.defaults_version = 2;
    cfg
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            global_default: Some(5_000_000),
            rules: Vec::new(),
            services: default_services(),
            autostart: true,
            open_on_streamfab: false,
            notify_streamfab: true,
            notify_changes: true,
            close_to_tray: true,
            streamfab_dir: None,
            streamfab_previous_line: None,
            first_run_done: false,
            defaults_version: DEFAULTS_VERSION,
            language: "en".into(),
            random_seed: new_seed(),
        }
    }
}

pub const MIN_LIMIT: u64 = 10_000;

/// Semilla nueva, distinta en cada instalación.
pub fn new_seed() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    h.write_u128(nanos);
    h.write_u32(std::process::id());
    format!("{:016x}", h.finish())
}

fn clean_limit(l: Option<u64>) -> Option<u64> {
    l.filter(|&v| v > 0).map(|v| v.max(MIN_LIMIT))
}

pub fn normalize_domain(d: &str) -> String {
    d.trim()
        .trim_start_matches("*.")
        .trim_start_matches('.')
        .trim_end_matches('.')
        .to_ascii_lowercase()
}

impl Config {
    /// Corrige valores fuera de rango para que el motor nunca reciba basura.
    pub fn normalize(mut self) -> Result<Self, String> {
        self.global_default = clean_limit(self.global_default);
        if self.language != "es" {
            self.language = "en".into();
        }
        let mut seen = std::collections::HashSet::new();
        self.services.retain(|s| !s.id.trim().is_empty() && seen.insert(s.id.clone()));
        for s in &mut self.services {
            s.name = s.name.trim().to_string();
            if s.name.is_empty() {
                s.name = s.id.clone();
            }
            s.default_limit = clean_limit(s.default_limit);
            let builtin = builtin_domains(&s.id);
            let mut d: Vec<String> = Vec::new();
            for x in s.domains.iter().map(|d| normalize_domain(d)) {
                if !x.is_empty() && !builtin.contains(&x.as_str()) && !d.contains(&x) {
                    d.push(x);
                }
            }
            s.domains = d;
            s.disabled_defaults.retain(|x| builtin.contains(&x.as_str()));
            s.disabled_defaults.dedup();
        }
        if u64::from_str_radix(&self.random_seed, 16).is_err() {
            self.random_seed = new_seed();
        }
        let ids: std::collections::HashSet<String> = self.services.iter().map(|s| s.id.clone()).collect();
        for r in &mut self.rules {
            r.start = r.start.min(1439);
            r.end = r.end.min(1439);
            r.limit = clean_limit(r.limit);
            r.limit_max = clean_limit(r.limit_max).filter(|&m| r.limit.is_some_and(|l| m > l));
            r.jitter = r.jitter.min(MAX_JITTER);
            if r.scope != GLOBAL && !ids.contains(&r.scope) {
                r.scope = GLOBAL.into();
            }
        }
        Ok(self)
    }

    pub fn seed(&self) -> u64 {
        u64::from_str_radix(&self.random_seed, 16).unwrap_or(0)
    }

    pub fn limit_for(&self, scope: &str) -> Option<u64> {
        if scope == GLOBAL {
            self.global_default
        } else {
            self.services.iter().find(|s| s.id == scope).and_then(|s| s.default_limit)
        }
    }
}

pub fn load(path: &Path) -> Config {
    match std::fs::read_to_string(path) {
        Ok(text) => match serde_json::from_str::<Config>(&text) {
            Ok(c) => {
                let cfg = migrate(c).normalize().unwrap_or_default();
                // Guarda enseguida una semilla recién creada para que no cambie al reiniciar.
                if !text.contains("\"randomSeed\"") {
                    let _ = save(path, &cfg);
                }
                cfg
            }
            Err(_) => {
                let _ = std::fs::copy(path, path.with_extension("json.bad"));
                Config::default()
            }
        },
        Err(_) => {
            let cfg = Config::default();
            let _ = save(path, &cfg);
            cfg
        }
    }
}

pub fn save(path: &Path, cfg: &Config) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(cfg)?)?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_old_service_list() {
        let old = r##"{"services":[
            {"id":"youtube","name":"YouTube","color":"#f00","domains":["googlevideo.com"],"defaultLimit":null},
            {"id":"netflix","name":"Netflix","color":"#e50914","domains":["nflxvideo.net","midominio.com"],"defaultLimit":2000000},
            {"id":"prime","name":"Prime Video","color":"#1fa8e0","domains":["aiv-cdn.net","media-amazon.com"],"defaultLimit":null},
            {"id":"max","name":"Max","color":"#7b5cff","domains":["max.com"],"defaultLimit":1000000}],
            "rules":[{"id":"r","enabled":true,"scope":"max","days":[true,true,true,true,true,true,true],"start":0,"end":60,"limit":5}]}"##;
        let c: Config = serde_json::from_str(old).unwrap();
        assert_eq!(c.defaults_version, 0);
        let c = migrate(c);
        let ids: Vec<&str> = c.services.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["prime", "netflix", "disney", "hbomax", "appletv", "skyshowtime", "crunchyroll", "dazn"]);
        assert_eq!(c.services[1].default_limit, Some(2_000_000));
        assert!(c.services[1].domains.contains(&"midominio.com".to_string()));
        assert!(!c.services[0].domains.contains(&"media-amazon.com".to_string()));
        assert_eq!(c.services[3].default_limit, Some(1_000_000));
        assert_eq!(c.rules[0].scope, "hbomax");
        assert_eq!(Config::default().defaults_version, DEFAULTS_VERSION);
        // Los predeterminados ya no se guardan en la configuración.
        assert_eq!(c.services[1].domains, ["midominio.com"]);
        assert!(c.services[0].disabled_defaults.is_empty());
        assert!(c.services[0].effective_domains().contains(&"akamaihd.net".to_string()));
    }

    #[test]
    fn v4_keeps_removed_defaults_disabled() {
        let old = r##"{"defaultsVersion":3,"services":[
            {"id":"netflix","name":"Netflix","color":"#e50914","domains":["nflxvideo.net","netflix.com","nflxso.net","nflxext.com","otro.com"],"defaultLimit":null},
            {"id":"prime","name":"Prime Video","color":"#00a8e1","domains":["aiv-cdn.net","aiv-delivery.net","primevideo.com","amazonvideo.com","pv-cdn.net"],"defaultLimit":null}]}"##;
        let c = migrate(serde_json::from_str(old).unwrap()).normalize().unwrap();
        assert_eq!(c.services[0].domains, ["otro.com"]);
        assert_eq!(c.services[0].disabled_defaults, ["nflximg.net"]);
        assert!(!c.services[0].effective_domains().contains(&"nflximg.net".to_string()));
        assert!(c.services[1].disabled_defaults.is_empty());
        assert!(c.services[1].effective_domains().contains(&"akamaized.net".to_string()));
    }

    #[test]
    fn roundtrip_and_normalize() {
        let mut c = Config::default();
        c.rules.push(Rule { id: "r".into(), enabled: true, scope: "nope".into(), days: [true; 7], start: 5000, end: 60, limit: Some(5), limit_max: Some(1), jitter: 999 });
        c.services[0].domains.push(" *.Example.COM. ".into());
        let c = c.normalize().unwrap();
        assert_eq!(c.rules[0].scope, GLOBAL);
        assert_eq!(c.rules[0].start, 1439);
        assert_eq!(c.rules[0].limit, Some(MIN_LIMIT));
        assert_eq!(c.rules[0].limit_max, None); // máximo por debajo del mínimo
        assert_eq!(c.rules[0].jitter, MAX_JITTER);
        assert_eq!(c.random_seed.len(), 16);
        assert!(c.services[0].domains.contains(&"example.com".to_string()));
        let json = serde_json::to_string(&c).unwrap();
        let back: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(back.rules, c.rules);
        // Campos que falten usan el valor por defecto.
        let partial: Config = serde_json::from_str("{\"port\": 40000, \"enabled\": false}").unwrap();
        assert!(!partial.enabled);
    }
}
