import { lang, locale, t } from "./i18n.svelte";

export type Limit = number | null;

const nf = (digits: number) =>
  new Intl.NumberFormat(locale(), { minimumFractionDigits: 0, maximumFractionDigits: digits });

/** Bytes/s → MB/s (decimal, 1 MB = 1.000.000 bytes). */
export const toMB = (bps: number) => bps / 1_000_000;
/** Bytes/s → Mbps. */
export const toMbps = (bps: number) => (bps * 8) / 1_000_000;
export const fromMB = (mb: number) => Math.round(mb * 1_000_000);

function digitsFor(v: number) {
  return v >= 100 ? 0 : v >= 10 ? 1 : v >= 1 ? 1 : 2;
}

/** "7,6" + "MB/s" (o KB/s si es muy poco). */
export function speedParts(bps: number): { value: string; unit: string } {
  const mb = toMB(bps);
  if (mb > 0 && mb < 0.1) return { value: nf(0).format(bps / 1000), unit: "KB/s" };
  return { value: nf(digitsFor(mb)).format(mb), unit: "MB/s" };
}

export function fmtSpeed(bps: number) {
  const p = speedParts(bps);
  return `${p.value} ${p.unit}`;
}

export function fmtMbps(bps: number) {
  const v = toMbps(bps);
  return `${nf(v >= 100 ? 0 : 1).format(v)} Mbps`;
}

/** Límite de una franja: fijo o rango aleatorio ("1,5–2 MB/s"). */
export function fmtRuleLimit(rule: { limit: Limit; limitMax?: Limit }) {
  if (rule.limit === null || rule.limitMax == null || rule.limitMax <= rule.limit) return fmtLimit(rule.limit);
  const a = toMB(rule.limit);
  const b = toMB(rule.limitMax);
  return `${nf(a >= 10 ? 1 : 2).format(a)}–${nf(b >= 10 ? 1 : 2).format(b)} MB/s`;
}

export function fmtLimit(limit: Limit) {
  if (limit === null) return t("common.unlimited");
  const mb = toMB(limit);
  return `${nf(mb >= 10 ? 1 : 2).format(mb)} MB/s`;
}

export function fmtBytes(b: number) {
  if (b < 1_000_000) return `${nf(0).format(b / 1000)} KB`;
  if (b < 1_000_000_000) return `${nf(1).format(b / 1_000_000)} MB`;
  return `${nf(2).format(b / 1_000_000_000)} GB`;
}

export function fmtDuration(secs: number) {
  if (secs < 60) return `${secs} s`;
  const m = Math.floor(secs / 60);
  if (m < 60) return `${m} min`;
  return `${Math.floor(m / 60)} h ${m % 60} min`;
}

export const minToHHMM = (m: number) =>
  `${String(Math.floor(m / 60) % 24).padStart(2, "0")}:${String(m % 60).padStart(2, "0")}`;

export function hhmmToMin(s: string) {
  const [h, m] = s.split(":").map(Number);
  return ((h || 0) * 60 + (m || 0)) % 1440;
}

const DAYS = {
  es: { short: ["L", "M", "X", "J", "V", "S", "D"], names: ["Lunes", "Martes", "Miércoles", "Jueves", "Viernes", "Sábado", "Domingo"] },
  en: { short: ["M", "T", "W", "T", "F", "S", "S"], names: ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"] },
};
export const dayShort = () => DAYS[lang()].short;
export const dayNames = () => DAYS[lang()].names;

export function daysLabel(days: boolean[]) {
  const n = days.filter(Boolean).length;
  if (n === 7) return t("days.every");
  if (n === 0) return t("days.none");
  if (days.slice(0, 5).every(Boolean) && !days[5] && !days[6]) return t("days.weekdays");
  if (!days.slice(0, 5).some(Boolean) && days[5] && days[6]) return t("days.weekend");
  const names = dayNames();
  return days.map((d, i) => (d ? names[i].slice(0, 3) : null)).filter(Boolean).join(" · ");
}

/** 0 = lunes. */
export const todayIndex = () => (new Date().getDay() + 6) % 7;
export const nowMinute = () => {
  const d = new Date();
  return d.getHours() * 60 + d.getMinutes();
};

/** Dominio base aproximado: últimas dos etiquetas (o tres para co.uk, com.br...). */
export function baseDomain(host: string) {
  if (/^[\d.]+$/.test(host) || host.includes(":")) return host;
  const parts = host.split(".");
  if (parts.length <= 2) return host;
  const sld = parts[parts.length - 2];
  const take = parts[parts.length - 1].length === 2 && ["co", "com", "net", "org", "gov", "ac"].includes(sld) ? 3 : 2;
  return parts.slice(-take).join(".");
}
