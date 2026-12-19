import { invoke } from "@tauri-apps/api/core";
import type { Limit } from "./format";

export interface Rule {
  id: string;
  enabled: boolean;
  scope: string;
  days: boolean[];
  start: number;
  end: number;
  limit: Limit;
  /** Máximo del rango aleatorio (`limit` es el mínimo); null = límite fijo. */
  limitMax?: Limit;
  /** ± minutos que se desplazan al azar el inicio y el fin cada día. */
  jitter?: number;
}

export interface Service {
  id: string;
  name: string;
  color: string;
  /** Dominios añadidos por el usuario. */
  domains: string[];
  /** Dominios predeterminados que el usuario ha desactivado. */
  disabledDefaults?: string[];
  defaultLimit: Limit;
}

export interface Config {
  enabled: boolean;
  globalDefault: Limit;
  rules: Rule[];
  services: Service[];
  autostart: boolean;
  openOnStreamfab: boolean;
  notifyStreamfab: boolean;
  notifyChanges: boolean;
  closeToTray: boolean;
  streamfabDir: string | null;
  streamfabPreviousLine: string | null;
  firstRunDone: boolean;
  language: "es" | "en";
  randomSeed?: string;
}

export interface Effective {
  limit: Limit;
  ruleId: string | null;
}

export interface NextChange {
  at: string;
  dayOffset: number;
  limit: Limit;
}

export interface ConnTraffic {
  id: number;
  host: string;
  port: number;
  serviceId: string | null;
  down: number;
  downTotal: number;
  upTotal: number;
  ageSecs: number;
}

export interface SfStatus {
  running: boolean;
  dir: string | null;
  processes: number;
  oldProxy: boolean;
  canRestore: boolean;
}

export interface EngineStatus {
  state: "running" | "idle" | "error";
  error: string | null;
  admin: boolean;
  flows: number;
  dropped: number;
}

export interface Tick {
  t: number;
  down: number;
  up: number;
  activeConns: number;
  enabled: boolean;
  global: Effective;
  /** Límite que se aplica de verdad al tráfico actual (general o de módulo). */
  applied: {
    limit: Limit;
    fromServices: boolean;
    services: { id: string; limit: Limit; ruleId: string | null }[];
    ruleId: string | null;
    down: number;
  };
  next: NextChange | null;
  services: { id: string; down: number; limit: Limit; ruleId: string | null }[];
  conns: ConnTraffic[];
  streamfab: SfStatus;
  engine: EngineStatus;
}

export interface HistPoint {
  t: number;
  down: number;
  limit: Limit;
}

/** Un minuto del historial: velocidad media, pico (de 5 s) y límite que debía aplicarse. */
export interface UsagePoint {
  t: number;
  avg: number;
  max: number;
  limit: Limit;
}

/** Id del total de StreamFab en el historial. */
export const USAGE_TOTAL = "*";

export interface HostInfo {
  host: string;
  serviceId: string | null;
  bytes: number;
  conns: number;
  lastSeen: number;
  active: boolean;
}

export interface Snapshot {
  config: Config;
  tick: Tick | null;
  history: HistPoint[];
  /** Dominios predeterminados de cada módulo. */
  builtinDomains: Record<string, string[]>;
}

/** false al abrir la interfaz en un navegador normal (vista previa con datos simulados). */
export const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
const mock = () => import("./mock");

export const api = {
  snapshot: async () => (inTauri ? invoke<Snapshot>("get_snapshot") : (await mock()).mockSnapshot()),
  saveConfig: async (config: Config) =>
    inTauri ? invoke<Config>("save_config", { config }) : (await mock()).mockSave(config),
  hosts: async () => (inTauri ? invoke<HostInfo[]>("get_hosts") : (await mock()).mockHosts()),
  usage: async (service: string, hours: number) =>
    inTauri ? invoke<UsagePoint[]>("get_usage_history", { service, hours }) : (await mock()).mockUsage(service, hours),
  streamfabRestore: async () => (inTauri ? invoke<void>("streamfab_restore") : undefined),
};
