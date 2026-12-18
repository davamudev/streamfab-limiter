import { listen } from "@tauri-apps/api/event";
import { api, inTauri, type Config, type HistPoint, type Rule, type Service, type Tick } from "./api";

const HISTORY_LEN = 240;

class AppStore {
  config = $state<Config | null>(null);
  tick = $state<Tick | null>(null);
  history = $state<HistPoint[]>([]);
  /** Dominios predeterminados de cada módulo (vienen del backend). */
  builtin = $state<Record<string, string[]>>({});
  error = $state<string | null>(null);
  saving = $state(false);

  #timer: ReturnType<typeof setTimeout> | null = null;
  #version = 0;

  async init() {
    const snap = await api.snapshot();
    this.config = snap.config;
    this.tick = snap.tick;
    this.history = snap.history;
    this.builtin = snap.builtinDomains ?? {};
    const onTick = (t: Tick) => {
      this.tick = t;
      const limit = t.enabled ? t.applied.limit : null;
      const next = [...this.history, { t: t.t, down: t.down, limit }];
      this.history = next.length > HISTORY_LEN ? next.slice(-HISTORY_LEN) : next;
    };
    if (!inTauri) {
      (await import("./mock")).startMockTicks(onTick);
      return;
    }
    await listen<Tick>("tick", (e) => onTick(e.payload));
    await listen<Config>("config", (e) => {
      if (!this.#timer) this.config = e.payload;
    });
  }

  /** Modifica la configuración al instante y la guarda (con un pequeño retardo). */
  update(mutate: (c: Config) => void, delay = 250) {
    if (!this.config) return;
    const c = $state.snapshot(this.config) as Config;
    mutate(c);
    this.config = c;
    this.#version++;
    if (this.#timer) clearTimeout(this.#timer);
    this.#timer = setTimeout(() => this.#flush(), delay);
  }

  async #flush() {
    this.#timer = null;
    if (!this.config) return;
    const version = this.#version;
    this.saving = true;
    try {
      const saved = await api.saveConfig($state.snapshot(this.config) as Config);
      if (version === this.#version) this.config = saved;
      this.error = null;
    } catch (e) {
      this.error = String(e);
    } finally {
      this.saving = false;
    }
  }

  /** Dominios con los que se reconoce un módulo: predeterminados activos + propios. */
  effectiveDomains(s: Service): string[] {
    const off = s.disabledDefaults ?? [];
    const out = (this.builtin[s.id] ?? []).filter((d) => !off.includes(d));
    for (const d of s.domains) if (!out.includes(d)) out.push(d);
    return out;
  }

  serviceName(id: string | null | undefined) {
    if (!id || id === "global") return "Todo StreamFab";
    return this.config?.services.find((s) => s.id === id)?.name ?? id;
  }

  serviceColor(id: string | null | undefined) {
    if (!id || id === "global") return "var(--accent)";
    return this.config?.services.find((s) => s.id === id)?.color ?? "var(--muted)";
  }

  ruleById(id: string | null | undefined): Rule | undefined {
    return id ? this.config?.rules.find((r) => r.id === id) : undefined;
  }
}

export const store = new AppStore();
