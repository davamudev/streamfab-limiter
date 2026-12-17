import type { Rule } from "./api";

export interface Segment {
  start: number;
  end: number;
  rule: Rule;
}

/** Tramos [inicio, fin) en minutos que ocupa una regla en el día `wd` (0 = lunes). */
export function segmentsForDay(rule: Rule, wd: number): Segment[] {
  if (!rule.enabled) return [];
  const yesterday = (wd + 6) % 7;
  const out: Segment[] = [];
  if (rule.start < rule.end) {
    if (rule.days[wd]) out.push({ start: rule.start, end: rule.end, rule });
  } else {
    if (rule.days[wd]) out.push({ start: rule.start, end: 1440, rule });
    if (rule.days[yesterday] && rule.end > 0) out.push({ start: 0, end: rule.end, rule });
  }
  return out;
}

/** Reglas activas en el mismo ámbito que se solapan con `rule`. */
export function overlapping(rule: Rule, rules: Rule[]): Rule[] {
  const probe = { ...rule, enabled: true };
  return rules.filter((other) => {
    if (other.id === rule.id || other.scope === undefined || other.scope !== rule.scope || !other.enabled) return false;
    for (let wd = 0; wd < 7; wd++) {
      for (const a of segmentsForDay(probe, wd))
        for (const b of segmentsForDay(other, wd)) if (a.start < b.end && b.start < a.end) return true;
    }
    return false;
  });
}

export function durationMinutes(rule: Rule) {
  return rule.start < rule.end ? rule.end - rule.start : 1440 - rule.start + rule.end;
}
