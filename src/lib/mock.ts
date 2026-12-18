// Datos simulados para previsualizar la interfaz en un navegador normal (fuera de Tauri).
import type { Config, HostInfo, Snapshot, Tick, UsagePoint } from "./api";

const services = [
  { id: "prime", name: "Prime Video", color: "#00a8e1", domains: [], defaultLimit: 2_000_000 },
  { id: "netflix", name: "Netflix", color: "#e50914", domains: ["midominio.com"], disabledDefaults: ["nflximg.net"], defaultLimit: 3_000_000 },
  { id: "disney", name: "Disney+", color: "#113ccf", domains: [], defaultLimit: null },
  { id: "hbomax", name: "HBO Max", color: "#7b2ff7", domains: [], defaultLimit: null },
  { id: "appletv", name: "Apple TV", color: "#a2aaad", domains: [], defaultLimit: null },
  { id: "skyshowtime", name: "SkyShowTime", color: "#c13aa5", domains: [], defaultLimit: null },
  { id: "crunchyroll", name: "Crunchyroll", color: "#ff5e00", domains: [], defaultLimit: null },
  { id: "dazn", name: "DAZN", color: "#f2f2ee", domains: [], defaultLimit: null },
];

const builtinDomains: Record<string, string[]> = {
  prime: ["aiv-cdn.net", "aiv-delivery.net", "primevideo.com", "amazonvideo.com", "pv-cdn.net", "akamaized.com", "akamaized.net", "akamaihd.net"],
  netflix: ["nflxvideo.net", "netflix.com", "nflxso.net", "nflxext.com", "nflximg.net"],
  disney: ["dssott.com", "disney-plus.net", "disneyplus.com", "bamgrid.com", "dssedge.com"],
  hbomax: ["hbomax.com", "max.com", "hbomaxcdn.com", "hbo.com", "discomax.com"],
  appletv: ["tv.apple.com", "play.itunes.apple.com", "play-edge.itunes.apple.com", "hls.itunes.apple.com", "aod.itunes.apple.com"],
  skyshowtime: ["skyshowtime.com", "skyshowtime.net"],
  crunchyroll: ["crunchyroll.com", "vrv.co"],
  dazn: ["dazn.com", "dazndn.com", "indazn.com"],
};

let config: Config = {
  enabled: true,
  globalDefault: 5_000_000,
  rules: [
    { id: "a", enabled: true, scope: "global", days: [true, true, true, true, true, true, true], start: 19 * 60, end: 20 * 60, limit: 20_000_000 },
    { id: "b", enabled: true, scope: "global", days: [true, true, true, true, true, true, true], start: 20 * 60, end: 21 * 60, limit: 2_000_000 },
    { id: "c", enabled: true, scope: "global", days: [true, true, true, true, true, false, false], start: 1 * 60, end: 7 * 60, limit: null },
  ],
  services,
  autostart: true,
  openOnStreamfab: false,
  notifyStreamfab: true,
  notifyChanges: true,
  closeToTray: true,
  streamfabDir: "e:\\program files\\streamfab\\",
  streamfabPreviousLine: "0|0||0||",
  firstRunDone: true,
  language: "en",
};

function tick(t: number): Tick {
  const limit = config.enabled ? config.globalDefault : null;
  const base = limit ?? 7_600_000;
  const down = Math.max(0, base * (0.93 + 0.06 * Math.sin(t / 2300)) + (Math.random() - 0.5) * base * 0.05);
  return {
    t,
    down,
    up: down * 0.02,
    activeConns: 3,
    enabled: config.enabled,
    global: { limit, ruleId: null },
    applied: { limit: 5_000_000, fromServices: true, services: [{ id: "prime", limit: 2_000_000, ruleId: null }, { id: "netflix", limit: 3_000_000, ruleId: null }], ruleId: null, down: down * 0.8 },
    next: { at: "19:00", dayOffset: 0, limit: 20_000_000 },
    services: services.map((s) => ({ id: s.id, down: s.id === "netflix" ? down * 0.8 : 0, limit: s.defaultLimit, ruleId: null })),
    conns: [
      { id: 1, host: "ipv4-c014-mad001-ix.1.oca.nflxvideo.net", port: 443, serviceId: "netflix", down: down * 0.8, downTotal: 812_000_000, upTotal: 1_200_000, ageSecs: 312 },
      { id: 2, host: "d1x2y3.cloudfront.net", port: 443, serviceId: null, down: down * 0.2, downTotal: 92_000_000, upTotal: 300_000, ageSecs: 41 },
      { id: 3, host: "api.streamfab.com", port: 443, serviceId: null, down: 0, downTotal: 12_000, upTotal: 4_000, ageSecs: 8 },
    ],
    streamfab: { running: true, dir: "e:\\program files\\streamfab\\", processes: 10, oldProxy: true, canRestore: false },
    engine: { state: "running", error: null, admin: true, flows: 3, dropped: 0 },
  };
}

export function mockSnapshot(): Snapshot {
  const now = Date.now();
  const history = Array.from({ length: 200 }, (_, i) => {
    const t = now - (200 - i) * 500;
    return { t, down: tick(t).down, limit: config.globalDefault };
  });
  return { config, tick: tick(now), history, builtinDomains };
}

export function startMockTicks(cb: (t: Tick) => void) {
  setInterval(() => cb(tick(Date.now())), 500);
}

export function mockSave(c: Config) {
  config = c;
  return c;
}

/** Historial simulado: descargas a ratos durante el día, cerca del límite del módulo. */
export function mockUsage(service: string, hours: number): UsagePoint[] {
  const svc = services.find((s) => s.id === service);
  const limit = svc?.defaultLimit ?? config.globalDefault;
  const now = Math.floor(Date.now() / 60_000) * 60_000;
  const seed = [...service].reduce((a, c) => a + c.charCodeAt(0), 0);
  const out: UsagePoint[] = [];
  for (let t = now - hours * 3_600_000; t <= now; t += 60_000) {
    const m = t / 60_000;
    const on = Math.sin(m / 97 + seed) + Math.sin(m / 23 + seed * 3) > 0.4;
    if (!on) continue;
    const cap = limit ?? 7_000_000;
    const avg = Math.max(50_000, cap * (0.9 + 0.08 * Math.sin(m / 3)) - (m % 41 === 0 ? cap * 0.6 : 0));
    out.push({ t, avg, max: Math.min(cap * 1.05, avg * 1.1), limit });
  }
  return out;
}

export function mockHosts(): HostInfo[] {
  return tick(Date.now()).conns.map((c) => ({ host: c.host, serviceId: c.serviceId, bytes: c.downTotal, conns: 4, lastSeen: Date.now(), active: true }));
}
