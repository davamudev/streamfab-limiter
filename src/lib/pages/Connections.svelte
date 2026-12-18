<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { api, type HostInfo } from "$lib/api";
  import Icon from "$lib/components/Icon.svelte";
  import ServiceLogo from "$lib/components/ServiceLogo.svelte";
  import { baseDomain, fmtBytes, fmtDuration, fmtSpeed } from "$lib/format";
  import { store } from "$lib/store.svelte";

  let hosts = $state<HostInfo[]>([]);
  let conns = $derived(store.tick?.conns ?? []);
  let cfg = $derived(store.config!);

  async function refresh() {
    try {
      hosts = await api.hosts();
    } catch {
      /* el backend aún no está listo */
    }
  }
  $effect(() => {
    refresh();
    const id = setInterval(refresh, 2000);
    return () => clearInterval(id);
  });

  /** Asigna el dominio base del host a un módulo (o lo quita de todos). */
  function assign(host: string, serviceId: string) {
    const pattern = baseDomain(host);
    store.update((c) => {
      for (const s of c.services) {
        s.domains = s.domains.filter((d) => d !== pattern && d !== host);
        const off = (s.disabledDefaults ?? []).filter((d) => d !== pattern);
        // Un dominio predeterminado no se borra: se desactiva en los demás módulos.
        if (s.id !== serviceId && store.builtin[s.id]?.includes(pattern)) off.push(pattern);
        s.disabledDefaults = off;
      }
      const target = c.services.find((s) => s.id === serviceId);
      if (target && !store.builtin[target.id]?.includes(pattern)) target.domains.push(pattern);
    }, 0);
  }

  const matchedBy = (host: string) =>
    cfg.services.find((s) => store.effectiveDomains(s).some((d) => host === d || host.endsWith("." + d)))?.id ?? "";
</script>

<div class="stack">
  <div class="card">
    <div class="card-head">
      <div>
        <h2>{t("conn.active")}</h2>
        <p class="small muted">{t("conn.activeHint")}</p>
      </div>
      <span class="chip">{t("conn.activeCount", { n: store.tick?.activeConns ?? 0 })}</span>
    </div>
    {#if conns.length === 0}
      <p class="empty muted">{@html t("conn.empty")}</p>
    {:else}
      <table>
        <thead>
          <tr><th>{t("conn.server")}</th><th>{t("conn.module")}</th><th class="r">{t("conn.speed")}</th><th class="r">{t("conn.downloaded")}</th><th class="r">{t("conn.duration")}</th></tr>
        </thead>
        <tbody>
          {#each conns as c (c.id)}
            <tr>
              <td class="host" title="{c.host}:{c.port}">{c.host}</td>
              <td>
                {#if c.serviceId}
                  <span class="svc"><ServiceLogo id={c.serviceId} name={store.serviceName(c.serviceId)} color={store.serviceColor(c.serviceId)} size={20} />{store.serviceName(c.serviceId)}</span>
                {:else}<span class="faint">—</span>{/if}
              </td>
              <td class="r tabular" class:hot={c.down > 0}>{fmtSpeed(c.down)}</td>
              <td class="r tabular">{fmtBytes(c.downTotal)}</td>
              <td class="r tabular muted">{fmtDuration(c.ageSecs)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    {/if}
  </div>

  <div class="card">
    <div class="card-head">
      <div>
        <h2>{t("conn.seen")}</h2>
        <p class="small muted">{@html t("conn.seenHint")}</p>
      </div>
      <button class="btn ghost sm" onclick={refresh}><Icon name="activity" size={15} /> {t("conn.refresh")}</button>
    </div>
    {#if hosts.length === 0}
      <p class="empty muted">{t("conn.noTraffic")}</p>
    {:else}
      <table>
        <thead>
          <tr><th>{t("conn.server")}</th><th class="r">{t("conn.total")}</th><th class="r">{t("conn.conns")}</th><th>{t("conn.module")}</th></tr>
        </thead>
        <tbody>
          {#each hosts as h (h.host)}
            <tr>
              <td class="host">
                {#if h.active}<i class="dot live"></i>{/if}{h.host}
              </td>
              <td class="r tabular">{fmtBytes(h.bytes)}</td>
              <td class="r tabular muted">{h.conns}</td>
              <td>
                <select value={matchedBy(h.host)} onchange={(e) => assign(h.host, e.currentTarget.value)}>
                  <option value="">{t("conn.noModule")}</option>
                  {#each cfg.services as s}<option value={s.id}>{s.name}</option>{/each}
                </select>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    {/if}
  </div>
</div>

<style>
  .stack {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 13px;
  }
  th {
    text-align: left;
    font-weight: 600;
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--faint);
    padding: 0 10px 8px;
    border-bottom: 1px solid var(--border);
  }
  td {
    padding: 8px 10px;
    border-bottom: 1px solid #202026;
  }
  tbody tr {
    transition: background 0.15s;
  }
  tbody tr:hover {
    background: rgba(255, 255, 255, 0.025);
  }
  tr:last-child td {
    border-bottom: none;
  }
  .r {
    text-align: right;
  }
  .host {
    font-family: "Cascadia Mono", Consolas, monospace;
    font-size: 12.5px;
    max-width: 380px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    user-select: text;
  }
  .svc {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .hot {
    color: var(--accent-2);
    font-weight: 600;
  }
  .live {
    display: inline-block;
    color: var(--green);
    margin-right: 8px;
  }
  select {
    padding: 4px 8px;
    font-size: 13px;
  }
  .empty {
    padding: 14px 0 4px;
  }
  .empty :global(b) {
    color: var(--text);
  }
  .card :global(code) {
    font-family: "Cascadia Mono", Consolas, monospace;
    color: var(--text);
  }
</style>
