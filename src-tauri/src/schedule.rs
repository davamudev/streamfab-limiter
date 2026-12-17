//! Franjas horarias: límite efectivo por ámbito y próximo cambio.

use chrono::{Datelike, Duration, NaiveDateTime, Timelike};
use serde::{Deserialize, Serialize};

pub const GLOBAL: &str = "global";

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
    /// Bytes/s; `None` = sin límite.
    pub limit: Option<u64>,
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

pub fn rule_active(rule: &Rule, weekday: usize, minute: u16) -> bool {
    if !rule.enabled {
        return false;
    }
    let yesterday = (weekday + 6) % 7;
    if rule.start < rule.end {
        rule.days[weekday] && minute >= rule.start && minute < rule.end
    } else {
        (rule.days[weekday] && minute >= rule.start) || (rule.days[yesterday] && minute < rule.end)
    }
}

fn wd_min(t: &NaiveDateTime) -> (usize, u16) {
    (
        t.weekday().num_days_from_monday() as usize,
        (t.hour() * 60 + t.minute()) as u16,
    )
}

pub fn effective(rules: &[Rule], scope: &str, default: Option<u64>, now: &NaiveDateTime) -> Effective {
    let (wd, m) = wd_min(now);
    rules
        .iter()
        .filter(|r| r.scope == scope)
        .find(|r| rule_active(r, wd, m))
        .map(|r| Effective { limit: r.limit, rule_id: Some(r.id.clone()) })
        .unwrap_or(Effective { limit: default, rule_id: None })
}

pub fn next_change(rules: &[Rule], scope: &str, default: Option<u64>, now: &NaiveDateTime) -> Option<NextChange> {
    let current = effective(rules, scope, default, now).limit;
    let today = now.date();
    let mut candidates: Vec<NaiveDateTime> = Vec::new();
    for r in rules.iter().filter(|r| r.enabled && r.scope == scope) {
        for d in 0..=7 {
            let date = today + Duration::days(d);
            for m in [r.start, r.end] {
                let m = (m % 1440) as u32;
                if let Some(t) = date.and_hms_opt(m / 60, m % 60, 0) {
                    if t > *now {
                        candidates.push(t);
                    }
                }
            }
        }
    }
    candidates.sort();
    candidates.dedup();
    candidates.into_iter().find_map(|t| {
        let e = effective(rules, scope, default, &t);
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
    use chrono::NaiveDate;

    fn rule(id: &str, start: u16, end: u16, limit: Option<u64>) -> Rule {
        Rule { id: id.into(), enabled: true, scope: GLOBAL.into(), days: [true; 7], start, end, limit }
    }

    // 2026-12-14 es lunes.
    fn at(day: u32, h: u32, m: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, day).unwrap().and_hms_opt(h, m, 0).unwrap()
    }

    #[test]
    fn simple_ranges_and_default() {
        let rules = vec![rule("a", 19 * 60, 20 * 60, Some(20_000_000)), rule("b", 20 * 60, 21 * 60, Some(2_000_000))];
        assert_eq!(effective(&rules, GLOBAL, Some(5), &at(14, 19, 30)).limit, Some(20_000_000));
        assert_eq!(effective(&rules, GLOBAL, Some(5), &at(14, 20, 0)).limit, Some(2_000_000));
        let e = effective(&rules, GLOBAL, Some(5), &at(14, 21, 0));
        assert_eq!((e.limit, e.rule_id), (Some(5), None));
    }

    #[test]
    fn overnight_belongs_to_start_day() {
        let mut r = rule("n", 23 * 60, 7 * 60, Some(1));
        r.days = [false; 7];
        r.days[4] = true; // viernes
        let rules = vec![r];
        assert_eq!(effective(&rules, GLOBAL, None, &at(18, 23, 30)).limit, Some(1)); // vie
        assert_eq!(effective(&rules, GLOBAL, None, &at(19, 6, 59)).limit, Some(1)); // sáb madrugada
        assert_eq!(effective(&rules, GLOBAL, None, &at(19, 7, 0)).limit, None);
        assert_eq!(effective(&rules, GLOBAL, None, &at(17, 23, 30)).limit, None); // jueves
    }

    #[test]
    fn first_rule_wins_and_scope_and_disabled() {
        let mut off = rule("off", 0, 0, Some(9));
        off.enabled = false;
        let mut svc = rule("svc", 0, 0, Some(7));
        svc.scope = "youtube".into();
        let rules = vec![off, svc, rule("x", 10 * 60, 12 * 60, Some(1)), rule("y", 11 * 60, 13 * 60, Some(2))];
        assert_eq!(effective(&rules, GLOBAL, None, &at(14, 11, 0)).limit, Some(1));
        assert_eq!(effective(&rules, GLOBAL, None, &at(14, 12, 30)).limit, Some(2));
        assert_eq!(effective(&rules, "youtube", None, &at(14, 3, 0)).limit, Some(7));
    }

    #[test]
    fn next_change_found() {
        let rules = vec![rule("a", 19 * 60, 20 * 60, Some(20)), rule("b", 20 * 60, 21 * 60, Some(2))];
        let n = next_change(&rules, GLOBAL, None, &at(14, 18, 10)).unwrap();
        assert_eq!((n.at.as_str(), n.day_offset, n.limit), ("19:00", 0, Some(20)));
        let n = next_change(&rules, GLOBAL, None, &at(14, 22, 0)).unwrap();
        assert_eq!((n.at.as_str(), n.day_offset), ("19:00", 1));
        assert!(next_change(&[], GLOBAL, None, &at(14, 22, 0)).is_none());
    }
}
