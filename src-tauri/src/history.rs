//! Historial de velocidad por minuto (todo StreamFab y cada módulo), guardado en disco.
//!
//! Cada minuto con tráfico se añade como una línea JSON a `history.jsonl`; los minutos
//! sin tráfico no se guardan (en la gráfica cuentan como 0). Se conservan 7 días.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

/// Días que se conservan.
pub const RETENTION_DAYS: i64 = 7;
const MINUTE_MS: i64 = 60_000;
/// Clave del total de StreamFab dentro del historial.
pub const TOTAL: &str = "*";

/// Resumen de un minuto para un módulo (o el total).
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct Stat {
    /// Velocidad media del minuto (bytes/s).
    pub avg: u64,
    /// Máxima de los promedios de 5 s dentro del minuto (bytes/s).
    pub max: u64,
    /// Límite que debía aplicarse al final del minuto (`None` = sin límite o en pausa).
    pub limit: Option<u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Bucket {
    /// Inicio del minuto (ms, época Unix).
    pub t: i64,
    pub s: HashMap<String, Stat>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsagePoint {
    pub t: i64,
    pub avg: u64,
    pub max: u64,
    pub limit: Option<u64>,
}

#[derive(Default)]
struct Acc {
    sum: u64,
    /// Suma y nº de muestras del bloque de 5 s en curso (para un máximo menos ruidoso).
    block_sum: u64,
    block_n: u32,
    max: u64,
    limit: Option<u64>,
}

impl Acc {
    fn push(&mut self, down: u64, limit: Option<u64>) {
        self.sum += down;
        self.block_sum += down;
        self.block_n += 1;
        if self.block_n == 10 {
            self.close_block();
        }
        self.limit = limit;
    }
    fn close_block(&mut self) {
        if self.block_n > 0 {
            self.max = self.max.max(self.block_sum / self.block_n as u64);
        }
        self.block_sum = 0;
        self.block_n = 0;
    }
}

pub struct Recorder {
    path: Option<PathBuf>,
    buckets: VecDeque<Bucket>,
    minute: i64,
    samples: u32,
    acc: HashMap<String, Acc>,
}

impl Recorder {
    /// Carga el historial (descarta lo antiguo y compacta el archivo).
    pub fn load(path: Option<PathBuf>, now_ms: i64) -> Self {
        let cutoff = now_ms - RETENTION_DAYS * 24 * 60 * MINUTE_MS;
        let mut buckets: VecDeque<Bucket> = VecDeque::new();
        if let Some(text) = path.as_ref().and_then(|p| fs::read_to_string(p).ok()) {
            for line in text.lines() {
                if let Ok(b) = serde_json::from_str::<Bucket>(line) {
                    if b.t >= cutoff && buckets.back().is_none_or(|l| l.t < b.t) {
                        buckets.push_back(b);
                    }
                }
            }
        }
        let rec = Self { path, buckets, minute: 0, samples: 0, acc: HashMap::new() };
        rec.rewrite();
        rec
    }

    fn rewrite(&self) {
        let Some(path) = &self.path else { return };
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let mut out = String::new();
        for b in &self.buckets {
            if let Ok(l) = serde_json::to_string(b) {
                out.push_str(&l);
                out.push('\n');
            }
        }
        let tmp = path.with_extension("jsonl.tmp");
        if fs::write(&tmp, out).is_ok() {
            let _ = fs::rename(&tmp, path);
        }
    }

    /// Añade una muestra (cada 500 ms). `entries` incluye el total con la clave [`TOTAL`].
    pub fn record(&mut self, t_ms: i64, entries: &[(&str, u64, Option<u64>)]) {
        let minute = t_ms.div_euclid(MINUTE_MS) * MINUTE_MS;
        if minute != self.minute {
            self.flush();
            self.minute = minute;
        }
        self.samples += 1;
        for &(id, down, limit) in entries {
            self.acc.entry(id.to_string()).or_default().push(down, limit);
        }
    }

    /// Cierra el minuto en curso y lo guarda si hubo tráfico.
    pub fn flush(&mut self) {
        let acc = std::mem::take(&mut self.acc);
        let samples = std::mem::take(&mut self.samples).max(1) as u64;
        let mut s = HashMap::new();
        for (id, mut a) in acc {
            a.close_block();
            let avg = a.sum / samples;
            if avg > 0 {
                s.insert(id, Stat { avg, max: a.max.max(avg), limit: a.limit });
            }
        }
        if s.is_empty() || self.minute == 0 {
            return;
        }
        let bucket = Bucket { t: self.minute, s };
        if let Some(path) = &self.path {
            if let Ok(mut line) = serde_json::to_string(&bucket) {
                line.push('\n');
                if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
                    let _ = f.write_all(line.as_bytes());
                }
            }
        }
        self.buckets.push_back(bucket);
        let cutoff = self.minute - RETENTION_DAYS * 24 * 60 * MINUTE_MS;
        while self.buckets.front().is_some_and(|b| b.t < cutoff) {
            self.buckets.pop_front();
        }
    }

    /// Minutos con tráfico de `id` desde `from_ms`, incluido el minuto en curso.
    pub fn query(&self, id: &str, from_ms: i64) -> Vec<UsagePoint> {
        let start = self.buckets.partition_point(|b| b.t < from_ms);
        let mut out: Vec<UsagePoint> = self
            .buckets
            .range(start..)
            .filter_map(|b| b.s.get(id).map(|s| UsagePoint { t: b.t, avg: s.avg, max: s.max, limit: s.limit }))
            .collect();
        if let Some(a) = self.acc.get(id) {
            let avg = a.sum / self.samples.max(1) as u64;
            let partial = if a.block_n > 0 { a.block_sum / a.block_n as u64 } else { 0 };
            if avg > 0 && self.minute >= from_ms {
                out.push(UsagePoint { t: self.minute, avg, max: a.max.max(partial).max(avg), limit: a.limit });
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aggregates_per_minute_and_skips_idle() {
        let mut r = Recorder::load(None, 0);
        let t0 = 10 * MINUTE_MS;
        for i in 0..120 {
            r.record(t0 + i * 500, &[("disney", 2_000_000, Some(2_000_000)), ("netflix", 0, None)]);
        }
        // Minuto siguiente: Disney a la mitad del tiempo.
        for i in 0..120 {
            let v = if i < 60 { 1_000_000 } else { 0 };
            r.record(t0 + MINUTE_MS + i * 500, &[("disney", v, Some(2_000_000))]);
        }
        r.record(t0 + 2 * MINUTE_MS, &[]);
        let d = r.query("disney", 0);
        assert_eq!(d.len(), 2);
        assert_eq!(d[0].t, t0);
        assert_eq!(d[0].avg, 2_000_000);
        assert_eq!(d[0].limit, Some(2_000_000));
        assert_eq!(d[1].avg, 500_000);
        assert_eq!(d[1].max, 1_000_000);
        assert!(r.query("netflix", 0).is_empty());
    }

    #[test]
    fn persists_and_drops_old_minutes() {
        let dir = std::env::temp_dir().join(format!("sfl-hist-{}", std::process::id()));
        let path = dir.join("history.jsonl");
        let _ = fs::remove_dir_all(&dir);
        let day = 24 * 60 * MINUTE_MS;
        let mut r = Recorder::load(Some(path.clone()), 0);
        r.record(MINUTE_MS, &[("disney", 1_000, None)]);
        r.record(9 * day, &[("disney", 3_000, None)]);
        r.flush();
        let r2 = Recorder::load(Some(path.clone()), 9 * day);
        let pts = r2.query("disney", 0);
        assert_eq!(pts.len(), 1);
        assert_eq!(pts[0].avg, 3_000);
        let _ = fs::remove_dir_all(&dir);
    }
}
