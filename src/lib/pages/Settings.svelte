<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { api } from "$lib/api";
  import Icon from "$lib/components/Icon.svelte";
  import Switch from "$lib/components/Switch.svelte";
  import { store } from "$lib/store.svelte";

  let cfg = $derived(store.config!);
  let tick = $derived(store.tick);
  let sf = $derived(tick?.streamfab);
  let eng = $derived(tick?.engine);
  let message = $state<{ ok: boolean; text: string } | null>(null);

  async function restore() {
    try {
      await api.streamfabRestore();
      message = { ok: true, text: t("set.restored") };
    } catch (e) {
      message = { ok: false, text: String(e) };
    }
  }

  const set = <K extends keyof typeof cfg>(k: K, v: (typeof cfg)[K]) => store.update((c) => (c[k] = v), 0);
</script>

<div class="stack">
  <div class="card">
    <div class="card-head">
      <div>
        <h2>{t("set.status")}</h2>
        <p class="small muted">{t("set.statusHint")}</p>
      </div>
    </div>

    <div class="checks">
      <div class="check">
        {#if eng?.admin}
          <span class="ok"><Icon name="check" size={15} /></span><span>{t("set.admin")}</span>
        {:else}
          <span class="bad"><Icon name="x" size={15} /></span><span>{t("set.noAdmin")}</span>
        {/if}
      </div>
      <div class="check">
        <span class={sf?.running ? "ok" : "idle"}><Icon name="power" size={14} /></span>
        <span>
          {sf?.running ? t("set.sfOpen", { n: sf.processes }) : t("set.sfClosed")}
        </span>
      </div>
      <div class="check">
        {#if eng?.state === "running"}
          <span class="ok"><Icon name="check" size={15} /></span>
          <span>{t("set.active", { n: eng.flows })}{#if eng.dropped > 0}{t("set.dropped", { n: eng.dropped })}{/if}</span>
        {:else if eng?.state === "error"}
          <span class="bad"><Icon name="x" size={15} /></span><span>{eng.error}</span>
        {:else}
          <span class="idle"><Icon name="clock" size={14} /></span><span>{t("set.idle")}</span>
        {/if}
      </div>
      {#if sf?.dir}
        <div class="check">
          <span class="idle"><Icon name="layers" size={14} /></span>
          <span class="muted small">{t("set.folder")} <code>{sf.dir}</code></span>
        </div>
      {/if}
    </div>

    {#if sf?.oldProxy}
      <div class="warnbox">
        <Icon name="alert" size={16} />
        <div class="grow">
          <b>{t("set.oldProxyTitle")}</b>
          <p class="small">{@html t("set.oldProxyHint")}</p>
        </div>
        <button class="btn sm" disabled={!sf.canRestore} onclick={restore} title={sf.running ? t("set.closeSfFirst") : ""}>
          {t("set.removeProxy")}
        </button>
      </div>
    {/if}
    {#if message}
      <p class="msg" class:err={!message.ok}>{message.text}</p>
    {/if}
    <p class="small muted note">
      <Icon name="info" size={14} />
      {t("set.how")}
    </p>
  </div>

  <div class="card">
    <h2 class="title">{t("set.general")}</h2>
    <div class="opts">
      <div class="opt">
        <div class="grow"><b>{t("set.language")}</b><p class="small muted">{t("set.languageHint")}</p></div>
        <div class="seg-ctl">
          <button class:on={cfg.language !== "en"} onclick={() => set("language", "es")}>Español</button>
          <button class:on={cfg.language === "en"} onclick={() => set("language", "en")}>English</button>
        </div>
      </div>
      <div class="opt">
        <div class="grow"><b>{t("set.autostart")}</b><p class="small muted">{t("set.autostartHint")}</p></div>
        <Switch checked={cfg.autostart} onchange={(v) => set("autostart", v)} label={t("set.autostart")} />
      </div>
      <div class="opt">
        <div class="grow"><b>{t("set.notifySf")}</b><p class="small muted">{t("set.notifySfHint")}</p></div>
        <Switch checked={cfg.notifyStreamfab} onchange={(v) => set("notifyStreamfab", v)} label={t("set.notifySf")} />
      </div>
      <div class="opt">
        <div class="grow"><b>{t("set.openOnSf")}</b><p class="small muted">{t("set.openOnSfHint")}</p></div>
        <Switch checked={cfg.openOnStreamfab} onchange={(v) => set("openOnStreamfab", v)} label={t("set.openOnSf")} />
      </div>
      <div class="opt">
        <div class="grow"><b>{t("set.notifyChanges")}</b><p class="small muted">{t("set.notifyChangesHint")}</p></div>
        <Switch checked={cfg.notifyChanges} onchange={(v) => set("notifyChanges", v)} label={t("set.notifyChanges")} />
      </div>
      <div class="opt">
        <div class="grow"><b>{t("set.closeToTray")}</b><p class="small muted">{t("set.closeToTrayHint")}</p></div>
        <Switch checked={cfg.closeToTray} onchange={(v) => set("closeToTray", v)} label={t("set.closeToTray")} />
      </div>
    </div>
  </div>

</div>

<style>
  .stack {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .title {
    margin-bottom: 6px;
  }
  .checks {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-bottom: 16px;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .check > span:first-child {
    width: 24px;
    height: 24px;
    border-radius: 7px;
    display: grid;
    place-items: center;
    flex: none;
  }
  .ok {
    background: var(--green-soft);
    color: var(--green);
  }
  .bad {
    background: var(--red-soft);
    color: var(--red);
  }
  .idle {
    background: var(--panel-2);
    color: var(--faint);
  }
  .msg {
    margin-top: 10px;
    color: var(--green);
    font-size: 13px;
  }
  .msg.err {
    color: var(--red);
  }
  .note {
    display: flex;
    gap: 8px;
    align-items: flex-start;
    margin-top: 14px;
  }
  .warnbox {
    display: flex;
    gap: 12px;
    align-items: center;
    padding: 12px 14px;
    border-radius: 12px;
    background: var(--yellow-soft);
    color: var(--yellow);
    margin-bottom: 6px;
  }
  .warnbox p {
    color: var(--muted);
    margin-top: 2px;
  }
  code {
    font-family: "Cascadia Mono", Consolas, monospace;
    color: var(--text);
  }
  .seg-ctl {
    display: inline-flex;
    padding: 3px;
    border-radius: 10px;
    background: var(--bg-2);
    border: 1px solid var(--border);
  }
  .seg-ctl button {
    padding: 6px 14px;
    border-radius: 7px;
    font-weight: 500;
    color: var(--muted);
    transition: background 0.2s, color 0.2s, transform 0.2s var(--ease-spring);
  }
  .seg-ctl button:hover {
    color: var(--text);
  }
  .seg-ctl button:active {
    transform: scale(0.95);
  }
  .seg-ctl button.on {
    background: var(--accent);
    color: #1a0d03;
  }
  .opts {
    display: flex;
    flex-direction: column;
  }
  .opt {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 12px 0;
    border-bottom: 1px solid #202026;
  }
  .opt:last-child {
    border-bottom: none;
  }
  .opt b {
    font-weight: 600;
  }
</style>
