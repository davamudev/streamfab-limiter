<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import Icon from "$lib/components/Icon.svelte";
  import LimitPicker from "$lib/components/LimitPicker.svelte";
  import ServiceLogo from "$lib/components/ServiceLogo.svelte";
  import Switch from "$lib/components/Switch.svelte";
  import UsageChart from "$lib/components/UsageChart.svelte";
  import { fmtLimit, fmtSpeed } from "$lib/format";
  import { store } from "$lib/store.svelte";
  import { slide } from "svelte/transition";

  let cfg = $derived(store.config!);
  let open = $state<string | null>(null);
  let newDomain = $state<Record<string, string>>({});
  const COLORS = ["#ff7a1a", "#3ecf8e", "#4da3ff", "#c86bff", "#ff5c8a", "#f5c451", "#22c3c3"];

  const speedOf = (id: string) => store.tick?.services.find((s) => s.id === id);

  function edit(id: string, f: (s: (typeof cfg.services)[number]) => void, delay = 300) {
    store.update((c) => {
      const s = c.services.find((x) => x.id === id);
      if (s) f(s);
    }, delay);
  }

  function addDomain(id: string) {
    const d = (newDomain[id] ?? "").trim();
    if (!d) return;
    edit(id, (s) => {
      if (!s.domains.includes(d)) s.domains.push(d);
    }, 0);
    newDomain[id] = "";
  }

  function addService() {
    const id = `custom-${Date.now().toString(36)}`;
    store.update((c) => {
      c.services.push({ id, name: t("svc.newName"), color: COLORS[c.services.length % COLORS.length], domains: [], defaultLimit: null });
    }, 0);
    open = id;
  }

  function removeService(id: string) {
    store.update((c) => {
      c.services = c.services.filter((s) => s.id !== id);
      c.rules = c.rules.filter((r) => r.scope !== id);
    }, 0);
  }
</script>

<div class="card intro">
  <Icon name="info" size={18} />
  <p class="small">{@html t("svc.intro")}</p>
</div>

<div class="list">
  {#each cfg.services as s (s.id)}
    {@const live = speedOf(s.id)}
    <div class="card svc" class:expanded={open === s.id}>
      <div class="head">
        <button class="expand" onclick={() => (open = open === s.id ? null : s.id)}>
          <ServiceLogo id={s.id} name={s.name} color={s.color} size={30} />
          <span class="name">{s.name}</span>
          <span class="small faint">{t(s.domains.length === 1 ? "svc.domain1" : "svc.domainN", { n: s.domains.length })}</span>
        </button>
        <span class="tabular speed" class:active={(live?.down ?? 0) > 0}>{fmtSpeed(live?.down ?? 0)}</span>
        <span class="chip limit" class:orange={live?.limit != null}>{fmtLimit(live?.limit ?? s.defaultLimit)}</span>
        <button class="btn ghost sm" onclick={() => (open = open === s.id ? null : s.id)} aria-label={t("common.edit")}>
          <Icon name="edit" size={15} />
        </button>
      </div>

      {#if open === s.id}
        <div class="body" transition:slide={{ duration: 260 }}>
          <div class="field">
            <span>{t("usage.title")}</span>
            <UsageChart service={s.id} color={s.color} />
          </div>

          <div class="row">
            <label class="field grow">
              <span>{t("svc.name")}</span>
              <input type="text" value={s.name} oninput={(e) => edit(s.id, (x) => (x.name = e.currentTarget.value))} />
            </label>
            <label class="field">
              <span>{t("svc.color")}</span>
              <input class="color" type="color" value={s.color} oninput={(e) => edit(s.id, (x) => (x.color = e.currentTarget.value))} />
            </label>
          </div>

          <div class="field">
            <div class="row">
              <span class="grow">{t("svc.ownLimit")}</span>
              <Switch
                checked={s.defaultLimit !== null}
                onchange={(v) => edit(s.id, (x) => (x.defaultLimit = v ? 2_000_000 : null), 0)}
                label={t("svc.ownLimit")}
              />
            </div>
            {#if s.defaultLimit !== null}
              <LimitPicker value={s.defaultLimit} allowUnlimited={false} compact onchange={(v) => edit(s.id, (x) => (x.defaultLimit = v))} />
            {/if}
          </div>

          <div class="field">
            <span>{t("svc.domains")}</span>
            <div class="domains">
              {#each s.domains as d}
                <span class="domain">
                  {d}
                  <button onclick={() => edit(s.id, (x) => (x.domains = x.domains.filter((y) => y !== d)), 0)} aria-label={t("svc.remove")}>
                    <Icon name="x" size={12} />
                  </button>
                </span>
              {/each}
              <input
                type="text"
                placeholder={t("svc.example")}
                bind:value={newDomain[s.id]}
                onkeydown={(e) => e.key === "Enter" && addDomain(s.id)}
              />
              <button class="btn sm" onclick={() => addDomain(s.id)}><Icon name="plus" size={14} /> {t("common.add")}</button>
            </div>
          </div>

          <div class="row">
            <span class="grow"></span>
            <button class="btn danger sm" onclick={() => removeService(s.id)}><Icon name="trash" size={14} /> {t("svc.delete")}</button>
          </div>
        </div>
      {/if}
    </div>
  {/each}
</div>

<button class="btn add" onclick={addService}><Icon name="plus" size={16} /> {t("svc.addModule")}</button>

<style>
  .intro {
    display: flex;
    gap: 12px;
    align-items: flex-start;
    color: var(--muted);
    margin-bottom: 16px;
    padding: 14px 18px;
  }
  .intro :global(b) {
    color: var(--text);
    font-weight: 600;
  }
  .list {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .svc {
    padding: 12px 16px;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 14px;
  }
  .expand {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 12px;
    text-align: left;
  }
  .name {
    font-weight: 600;
    font-size: 15px;
  }
  .speed {
    color: var(--faint);
    min-width: 84px;
    text-align: right;
  }
  .speed.active {
    color: var(--text);
  }
  /* Ancho fijo para que velocidad, chip y botón queden en columna en todas las filas. */
  .limit {
    min-width: 96px;
    justify-content: center;
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: 16px;
    margin-top: 16px;
    padding-top: 16px;
    border-top: 1px solid var(--border);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .field > span,
  .field .row > span {
    font-size: 12px;
    font-weight: 600;
    color: var(--muted);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }
  .color {
    width: 46px;
    height: 36px;
    padding: 2px;
    border: 1px solid var(--border);
    border-radius: 9px;
    background: var(--bg-2);
  }
  .domains {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
  }
  .domain {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 4px 6px 4px 10px;
    border-radius: 8px;
    background: var(--bg-2);
    border: 1px solid var(--border);
    font-size: 13px;
    font-family: "Cascadia Mono", Consolas, monospace;
  }
  .domain button {
    display: grid;
    place-items: center;
    color: var(--faint);
    padding: 2px;
    border-radius: 4px;
  }
  .domain button:hover {
    color: var(--red);
  }
  .domains input {
    width: 170px;
    padding: 5px 9px;
  }
  .add {
    margin-top: 14px;
  }
</style>
