//! Franjas horarias: límite efectivo por ámbito y próximo cambio.
//!
//! Una franja puede ser aleatoria: su límite salta a un valor al azar dentro de
//! `limit..=limit_max` y cada valor dura también un tiempo al azar (de 1 minuto a
//! media franja, más a menudo corto que largo), y su inicio y su fin
//! se desplazan hasta `jitter` minutos cada día. Los valores salen de una semilla
//! secreta (generada en la primera ejecución) combinada con la fecha: no siguen
//! ningún patrón de un día a otro, pero no cambian al reiniciar la app.

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, Timelike};
use serde::{Deserialize, Serialize};

pub const GLOBAL: &str = "global";

/// Redondeo de los límites aleatorios (bytes/s).
const RANDOM_STEP: u64 = 10_000;
/// Duración máxima de un tramo de valor, como tope absoluto (minutos).
const MAX_STEP_MINUTES: u64 = 90;
pub const MAX_JITTER: u16 = 180;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub id: String,
    pub enabled: bool,
    /// "global" o el id de un módulo.
    pub scope: String,
    /// Lunes..domingo.
    pub days: [bool; 7],
    /// Minutos desde medianoche (0..1440). Si `end <= start` la franja cruza la medianoche.
    pub start: u16,
    pub end: u16,
    /// Bytes/s; `None` = sin límite. En una franja aleatoria es el mínimo del rango.
    pub limit: Option<u64>,
    /// Máximo del rango aleatorio; `None` = límite fijo.
    #[serde(default)]
    pub limit_max: Option<u64>,
    /// Desplazamiento máximo (± minutos) del inicio y del fin, distinto cada día.
    #[serde(default)]
    pub jitter: u16,
}

impl Rule {
    pub fn is_random(&self) -> bool {
        matches!((self.limit, self.limit_max), (Some(l), Some(m)) if m > l)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Effective {
    pub limit: Option<u64>,
    pub rule_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NextChange {
    /// Hora local "HH:MM".
    pub at: String,
    /// 0 = hoy, 1 = mañana...
    pub day_offset: i64,
    pub limit: Option<u64>,
}

// ---------------------------------------------------------------------------
// Azar reproducible
// ---------------------------------------------------------------------------

/// SplitMix64: mezcla rápida con buena dispersión.
fn mix(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// FNV-1a: hash estable entre ejecuciones (el de la biblioteca estándar no lo es).
fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
}

/// Número al azar para una franja, un día, un uso (`tag`) y un índice.
fn rnd(seed: u64, rule: &Rule, date: NaiveDate, tag: u64, k: u64) -> u64 {
    let mut h = mix(seed ^ fnv(&rule.id));
    h = mix(h ^ date.num_days_from_ce() as u64);
    h = mix(h ^ tag);
    mix(h ^ k)
}

/// Valor uniforme en `lo..=hi`.
fn pick(h: u64, lo: u64, hi: u64) -> u64 {
    if hi <= lo {
        lo
    } else {
        lo + h % (hi - lo + 1)
    }
}

// ---------------------------------------------------------------------------
// Ocurrencias de una franja
// ---------------------------------------------------------------------------

/// Una aparición concreta de la franja, asociada al día en que empieza.
struct Occurrence {
    date: NaiveDate,
    start: NaiveDateTime,
    end: NaiveDateTime,
}

fn duration_minutes(rule: &Rule) -> i64 {
    let (s, e) = (rule.start as i64, rule.end as i64);
    if s < e {
        e - s
    } else {
        e + 1440 - s
    }
}

fn occurrence(rule: &Rule, date: NaiveDate, seed: u64) -> Option<Occurrence> {
    if !rule.enabled || !rule.days[date.weekday().num_days_from_monday() as usize] {
        return None;
    }
    let dur = duration_minutes(rule);
    // Como mucho un tercio de la duración: la franja nunca se queda vacía.
    // Las de 24 horas no se desplazan: dejarían huecos o solapes entre días.
    let j = if rule.start == rule.end { 0 } else { (rule.jitter as i64).min(dur / 3) };
    let shift = |tag| if j > 0 { pick(rnd(seed, rule, date, tag, 0), 0, 2 * j as u64) as i64 - j } else { 0 };
    let base = date.and_hms_opt(0, 0, 0)?;
    Some(Occurrence {
        date,
        start: base + Duration::minutes(rule.start as i64 + shift(1)),
        end: base + Duration::minutes(rule.start as i64 + dur + shift(2)),
    })
}

fn active_occurrence(rule: &Rule, now: &NaiveDateTime, seed: u64) -> Option<Occurrence> {
    (0..=2)
        .filter_map(|d| occurrence(rule, now.date() - Duration::days(d), seed))
        .find(|o| o.start <= *now && *now < o.end)
}

/// Duración al azar de un tramo, entre 1 y `hi` minutos con reparto log-uniforme:
/// abundan los tramos cortos pero de vez en cuando sale uno largo.
fn step_length(h: u64, hi: u64) -> i64 {
    let u = (h >> 11) as f64 / (1u64 << 53) as f64;
    ((hi as f64 + 1.0).powf(u).floor() as i64).clamp(1, hi as i64)
}

/// Inicio de cada tramo de valor dentro de la ocurrencia (el primero es su inicio).
fn step_starts(rule: &Rule, occ: &Occurrence, seed: u64) -> Vec<NaiveDateTime> {
    let mut v = vec![occ.start];
    if !rule.is_random() {
        return v;
    }
    let hi = ((occ.end - occ.start).num_minutes().max(2) as u64 / 2).clamp(1, MAX_STEP_MINUTES);
    let mut t = occ.start;
    for k in 0.. {
        t += Duration::minutes(step_length(rnd(seed, rule, occ.date, 3, k), hi));
        if t >= occ.end {
            break;
        }
        v.push(t);
    }
    v
}

fn step_limit(rule: &Rule, occ: &Occurrence, k: usize, seed: u64) -> Option<u64> {
    match (rule.limit, rule.limit_max) {
        (Some(l), Some(m)) if m > l => {
            let n = (m - l) / RANDOM_STEP;
            Some(l + pick(rnd(seed, rule, occ.date, 4, k as u64), 0, n) * RANDOM_STEP)
        }
        _ => rule.limit,
    }
}

fn limit_at(rule: &Rule, occ: &Occurrence, now: &NaiveDateTime, seed: u64) -> Option<u64> {
    let k = step_starts(rule, occ, seed).iter().rposition(|t| t <= now).unwrap_or(0);
    step_limit(rule, occ, k, seed)
}

// ---------------------------------------------------------------------------
// API
// ---------------------------------------------------------------------------

pub fn effective(rules: &[Rule], scope: &str, default: Option<u64>, now: &NaiveDateTime, seed: u64) -> Effective {
    rules
        .iter()
        .filter(|r| r.scope == scope)
        .find_map(|r| {
            active_occurrence(r, now, seed).map(|o| Effective { limit: limit_at(r, &o, now, seed), rule_id: Some(r.id.clone()) })
        })
        .unwrap_or(Effective { limit: default, rule_id: None })
}

pub fn next_change(rules: &[Rule], scope: &str, default: Option<u64>, now: &NaiveDateTime, seed: u64) -> Option<NextChange> {
    let current = effective(rules, scope, default, now, seed).limit;
    let today = now.date();
    let mut candidates: Vec<NaiveDateTime> = Vec::new();
    for r in rules.iter().filter(|r| r.enabled && r.scope == scope) {
        for d in -2..=7 {
            if let Some(o) = occurrence(r, today + Duration::days(d), seed) {
                candidates.extend(step_starts(r, &o, seed).into_iter().chain([o.end]).filter(|t| t > now));
            }
        }
    }
    candidates.sort();
    candidates.dedup();
    candidates.into_iter().find_map(|t| {
        let e = effective(rules, scope, default, &t, seed);
        (e.limit != current).then(|| NextChange {
            at: format!("{:02}:{:02}", t.hour(), t.minute()),
            day_offset: (t.date() - today).num_days(),
            limit: e.limit,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEED: u64 = 0x1234_5678_9abc_def0;

    fn rule(id: &str, start: u16, end: u16, limit: Option<u64>) -> Rule {
        Rule {
            id: id.into(),
            enabled: true,
            scope: GLOBAL.into(),
            days: [true; 7],
            start,
            end,
            limit,
            limit_max: None,
            jitter: 0,
        }
    }

    // 2026-12-14 es lunes.
    fn at(day: u32, h: u32, m: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, day).unwrap().and_hms_opt(h, m, 0).unwrap()
    }

    fn eff(rules: &[Rule], default: Option<u64>, t: NaiveDateTime) -> Effective {
        effective(rules, GLOBAL, default, &t, SEED)
    }

    #[test]
    fn simple_ranges_and_default() {
        let rules = vec![rule("a", 19 * 60, 20 * 60, Some(20_000_000)), rule("b", 20 * 60, 21 * 60, Some(2_000_000))];
        assert_eq!(eff(&rules, Some(5), at(14, 19, 30)).limit, Some(20_000_000));
        assert_eq!(eff(&rules, Some(5), at(14, 20, 0)).limit, Some(2_000_000));
        let e = eff(&rules, Some(5), at(14, 21, 0));
        assert_eq!((e.limit, e.rule_id), (Some(5), None));
    }

    #[test]
    fn overnight_belongs_to_start_day() {
        let mut r = rule("n", 23 * 60, 7 * 60, Some(1));
        r.days = [false; 7];
        r.days[4] = true; // viernes
        let rules = vec![r];
        assert_eq!(eff(&rules, None, at(18, 23, 30)).limit, Some(1)); // vie
        assert_eq!(eff(&rules, None, at(19, 6, 59)).limit, Some(1)); // sáb madrugada
        assert_eq!(eff(&rules, None, at(19, 7, 0)).limit, None);
        assert_eq!(eff(&rules, None, at(17, 23, 30)).limit, None); // jueves
    }

    #[test]
    fn full_day_rule() {
        let rules = vec![rule("d", 8 * 60, 8 * 60, Some(3))];
        assert_eq!(eff(&rules, None, at(14, 7, 59)).limit, Some(3));
        assert_eq!(eff(&rules, None, at(14, 8, 0)).limit, Some(3));
    }

    #[test]
    fn first_rule_wins_and_scope_and_disabled() {
        let mut off = rule("off", 0, 0, Some(9));
        off.enabled = false;
        let mut svc = rule("svc", 0, 0, Some(7));
        svc.scope = "youtube".into();
        let rules = vec![off, svc, rule("x", 10 * 60, 12 * 60, Some(1)), rule("y", 11 * 60, 13 * 60, Some(2))];
        assert_eq!(eff(&rules, None, at(14, 11, 0)).limit, Some(1));
        assert_eq!(eff(&rules, None, at(14, 12, 30)).limit, Some(2));
        assert_eq!(effective(&rules, "youtube", None, &at(14, 3, 0), SEED).limit, Some(7));
    }

    #[test]
    fn next_change_found() {
        let rules = vec![rule("a", 19 * 60, 20 * 60, Some(20)), rule("b", 20 * 60, 21 * 60, Some(2))];
        let n = next_change(&rules, GLOBAL, None, &at(14, 18, 10), SEED).unwrap();
        assert_eq!((n.at.as_str(), n.day_offset, n.limit), ("19:00", 0, Some(20)));
        let n = next_change(&rules, GLOBAL, None, &at(14, 22, 0), SEED).unwrap();
        assert_eq!((n.at.as_str(), n.day_offset), ("19:00", 1));
        assert!(next_change(&[], GLOBAL, None, &at(14, 22, 0), SEED).is_none());
    }

    fn random_rule() -> Rule {
        let mut r = rule("rnd", 0, 0, Some(1_500_000));
        r.limit_max = Some(2_000_000);
        r
    }

    /// Valores minuto a minuto de un día entero.
    fn day_values(r: &Rule, day: u32, seed: u64) -> Vec<Option<u64>> {
        let rules = [r.clone()];
        (0..1440).map(|m| effective(&rules, GLOBAL, None, &at(day, m / 60, m % 60), seed).limit).collect()
    }

    #[test]
    fn random_values_stay_in_range_and_vary() {
        let r = random_rule();
        let v = day_values(&r, 15, SEED);
        assert!(v.iter().all(|x| matches!(x, Some(l) if (1_500_000..=2_000_000).contains(l) && l % RANDOM_STEP == 0)));
        let mut distinct: Vec<_> = v.clone();
        distinct.sort();
        distinct.dedup();
        assert!(distinct.len() > 10, "debería haber muchos valores distintos en un día");
        // Las duraciones también son al azar: hay tramos muy cortos y otros largos.
        let mut runs = Vec::new();
        let mut run = 1;
        for w in v.windows(2) {
            if w[0] == w[1] {
                run += 1;
            } else {
                runs.push(run);
                run = 1;
            }
        }
        assert!(runs.iter().any(|&r| r <= 3), "faltan tramos cortos: {runs:?}");
        assert!(runs.iter().any(|&r| r >= 30), "faltan tramos largos: {runs:?}");
    }

    #[test]
    fn steps_in_one_hour_slot_are_varied() {
        let mut r = rule("h", 19 * 60, 20 * 60, Some(1_000_000));
        r.limit_max = Some(2_000_000);
        let date = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
        let mut lens = Vec::new();
        for day in 0..30 {
            let o = occurrence(&r, date + Duration::days(day), SEED).unwrap();
            let s = step_starts(&r, &o, SEED);
            let mut ends = s[1..].to_vec();
            ends.push(o.end);
            lens.extend(s.iter().zip(&ends).map(|(a, b)| (*b - *a).num_minutes()));
        }
        assert!(lens.iter().all(|&l| (1..=30).contains(&l)));
        assert!(lens.iter().any(|&l| l == 1) && lens.iter().any(|&l| l >= 20));
    }

    #[test]
    fn random_is_stable_but_differs_by_day_and_seed() {
        let r = random_rule();
        assert_eq!(day_values(&r, 15, SEED), day_values(&r, 15, SEED));
        assert_ne!(day_values(&r, 15, SEED), day_values(&r, 16, SEED));
        assert_ne!(day_values(&r, 15, SEED), day_values(&r, 15, SEED ^ 1));
    }

    #[test]
    fn jitter_moves_edges_within_bounds() {
        let mut r = rule("j", 20 * 60, 22 * 60, Some(1));
        r.jitter = 20;
        let mut starts = Vec::new();
        for day in 14..=27 {
            let date = NaiveDate::from_ymd_opt(2026, 12, day).unwrap();
            let o = occurrence(&r, date, SEED).unwrap();
            let s = (o.start - date.and_hms_opt(20, 0, 0).unwrap()).num_minutes();
            let e = (o.end - date.and_hms_opt(22, 0, 0).unwrap()).num_minutes();
            assert!((-20..=20).contains(&s) && (-20..=20).contains(&e));
            starts.push(s);
            let rules = [r.clone()];
            assert_eq!(eff(&rules, None, o.start).limit, Some(1));
            assert_eq!(eff(&rules, None, o.start - Duration::minutes(1)).limit, None);
            assert_eq!(eff(&rules, None, o.end).limit, None);
        }
        starts.sort();
        starts.dedup();
        assert!(starts.len() > 3, "el inicio debería variar entre días");
    }

    #[test]
    fn full_day_rule_ignores_jitter() {
        let mut r = random_rule();
        r.jitter = 60;
        for day in 14..=27 {
            assert!(day_values(&r, day, SEED).iter().all(Option::is_some), "hueco sin franja el día {day}");
        }
    }

    #[test]
    fn next_change_inside_random_rule() {
        let r = random_rule();
        let rules = [r.clone()];
        let now = at(15, 12, 0);
        let n = next_change(&rules, GLOBAL, None, &now, SEED).unwrap();
        assert_ne!(n.limit, eff(&rules, None, now).limit);
        assert_eq!(n.day_offset, 0);
    }
}
