//! Limitador de tasa GCRA (Generic Cell Rate Algorithm).
//!
//! Cada `reserve(n)` adelanta el "tiempo teórico de llegada" (TAT) en `n / tasa`
//! y devuelve cuánto hay que esperar para no superar la tasa, permitiendo una
//! ráfaga de ~100 ms. Es justo entre conexiones (todas comparten el mismo TAT)
//! y la media no deriva aunque `sleep` se pase de largo, porque la ráfaga absorbe
//! la granularidad del temporizador de Windows (~15 ms).

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::time::Instant;

/// Tamaño máximo de bloque leído por iteración.
#[cfg_attr(not(test), allow(dead_code))]
pub const MAX_CHUNK: usize = 64 * 1024;
/// Ráfaga mínima en bytes (para tasas muy bajas).
const MIN_BURST_BYTES: u64 = 16 * 1024;

pub struct Limiter {
    /// Bytes por segundo; 0 = sin límite.
    rate: AtomicU64,
    tat: Mutex<Option<Instant>>,
}

fn burst_bytes(rate: u64) -> u64 {
    (rate / 10).max(MIN_BURST_BYTES)
}

impl Limiter {
    pub fn new(limit: Option<u64>) -> Self {
        Self {
            rate: AtomicU64::new(limit.unwrap_or(0)),
            tat: Mutex::new(None),
        }
    }

    pub fn set_limit(&self, limit: Option<u64>) {
        let r = limit.unwrap_or(0);
        if self.rate.swap(r, Ordering::Relaxed) != r {
            // Reinicia el planificador para que el cambio se note al instante.
            *self.tat.lock().unwrap() = None;
        }
    }

    pub fn limit(&self) -> Option<u64> {
        let r = self.rate.load(Ordering::Relaxed);
        (r > 0).then_some(r)
    }

    /// Bloque recomendado para que una sola lectura no supere la ráfaga.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn chunk_size(&self) -> usize {
        match self.limit() {
            None => MAX_CHUNK,
            Some(r) => (burst_bytes(r) as usize).min(MAX_CHUNK),
        }
    }

    /// Reserva `n` bytes y devuelve el tiempo que hay que esperar antes de entregarlos.
    pub fn reserve(&self, n: usize) -> Duration {
        let rate = self.rate.load(Ordering::Relaxed);
        if rate == 0 || n == 0 {
            return Duration::ZERO;
        }
        let now = Instant::now();
        let burst = Duration::from_secs_f64(burst_bytes(rate) as f64 / rate as f64);
        let cost = Duration::from_secs_f64(n as f64 / rate as f64);
        let mut guard = self.tat.lock().unwrap();
        let base = match *guard {
            Some(t) if t > now => t,
            _ => now,
        };
        let tat = base + cost;
        *guard = Some(tat);
        tat.checked_sub(burst)
            .map(|allow_at| allow_at.saturating_duration_since(now))
            .unwrap_or(Duration::ZERO)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::AtomicU64;

    async fn run_consumers(rate: u64, consumers: usize, secs: u64) -> u64 {
        let lim = Arc::new(Limiter::new(Some(rate)));
        let total = Arc::new(AtomicU64::new(0));
        let end = Instant::now() + Duration::from_secs(secs);
        let mut handles = Vec::new();
        for _ in 0..consumers {
            let lim = lim.clone();
            let total = total.clone();
            handles.push(tokio::spawn(async move {
                loop {
                    let n = lim.chunk_size();
                    let w = lim.reserve(n);
                    tokio::time::sleep(w).await;
                    if Instant::now() >= end {
                        break;
                    }
                    total.fetch_add(n as u64, Ordering::Relaxed);
                }
            }));
        }
        for h in handles {
            h.await.unwrap();
        }
        total.load(Ordering::Relaxed)
    }

    fn assert_close(got: u64, expected: u64, tol: f64) {
        let err = (got as f64 - expected as f64).abs() / expected as f64;
        assert!(err <= tol, "got {got}, expected {expected} (err {:.2}%)", err * 100.0);
    }

    #[tokio::test(start_paused = true)]
    async fn single_consumer_matches_rate() {
        let rate = 2_000_000;
        let got = run_consumers(rate, 1, 20).await;
        assert_close(got, rate * 20, 0.03);
    }

    #[tokio::test(start_paused = true)]
    async fn many_consumers_share_rate() {
        for consumers in [4, 16] {
            let rate = 500_000;
            let got = run_consumers(rate, consumers, 20).await;
            assert_close(got, rate * 20, 0.03);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn low_rate_is_respected() {
        let rate = 100_000;
        let got = run_consumers(rate, 3, 30).await;
        assert_close(got, rate * 30, 0.03);
    }

    #[test]
    fn unlimited_never_waits() {
        let lim = Limiter::new(None);
        assert_eq!(lim.reserve(10_000_000), Duration::ZERO);
        assert_eq!(lim.chunk_size(), MAX_CHUNK);
    }
}
