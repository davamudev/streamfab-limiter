<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import Icon from "$lib/components/Icon.svelte";
  import Switch from "$lib/components/Switch.svelte";
  import { fmtLimit } from "$lib/format";
  import Connections from "$lib/pages/Connections.svelte";
  import Dashboard from "$lib/pages/Dashboard.svelte";
  import Schedule from "$lib/pages/Schedule.svelte";
  import Services from "$lib/pages/Services.svelte";
  import Settings from "$lib/pages/Settings.svelte";
  import { inTauri } from "$lib/api";
  import logo from "$lib/logo.svg";
  import { store } from "$lib/store.svelte";
  import { getVersion } from "@tauri-apps/api/app";
  import { onMount } from "svelte";
  import { fly } from "svelte/transition";

  let PAGES = $derived([
    { id: "dashboard", label: t("nav.dashboard"), icon: "gauge", title: t("nav.dashboard") },
    { id: "schedule", label: t("nav.schedule"), icon: "clock", title: t("nav.schedule") },
    { id: "services", label: t("nav.services"), icon: "layers", title: t("title.services") },
    { id: "connections", label: t("nav.connections"), icon: "activity", title: t("nav.connections") },
    { id: "settings", label: t("nav.settings"), icon: "settings", title: t("nav.settings") },
  ]);

  let page = $state("dashboard");
  let loadError = $state<string | null>(null);
  let tick = $derived(store.tick);
  let current = $derived(PAGES.find((p) => p.id === page)!);
  let needsSetup = $derived(!!tick && (tick.engine.state === "error" || tick.streamfab.oldProxy));
  let engineLabel = $derived(
    !tick ? "" : tick.engine.state === "running" ? t("engine.running") : tick.engine.state === "error" ? t("engine.error") : t("engine.idle"),
  );
  let engineColor = $derived(
    tick?.engine.state === "running" ? "var(--green)" : tick?.engine.state === "error" ? "var(--red)" : "var(--faint)",
  );

  let version = $state("");
  $effect(() => {
    document.documentElement.lang = store.config?.language ?? "en";
  });
  let pageIndex = $derived(PAGES.findIndex((p) => p.id === page));

  onMount(() => {
    store.init().catch((e) => (loadError = String(e)));
    if (inTauri) getVersion().then((v) => (version = v));
    else version = "dev";
  });
</script>

{#if loadError}
  <div class="center"><p>{t("app.loadError", { e: loadError })}</p></div>
{:else if !store.config}
  <div class="center"><div class="spinner"></div></div>
{:else}
  <div class="app">
    <aside>
      <div class="brand">
        <img class="logo" src={logo} alt="" width="40" height="40" />
        <div>
          <div class="name">StreamFab Limiter</div>
          {#if version}<div class="ver">{version}</div>{/if}
        </div>
      </div>

      <nav>
        <span class="indicator" style="transform: translateY({pageIndex * 42}px)"></span>
        {#each PAGES as p}
          <button class="nav" class:on={page === p.id} onclick={() => (page = p.id)}>
            <Icon name={p.icon} size={18} />
            <span>{p.label}</span>
            {#if p.id === "settings" && needsSetup}<i class="badge"></i>{/if}
          </button>
        {/each}
      </nav>

      <div class="status">
        <div class="st">
          <i class="dot" class:live={tick?.streamfab.running} style="color:{tick?.streamfab.running ? 'var(--green)' : 'var(--faint)'}"></i>
          {tick?.streamfab.running ? t("sf.open") : t("sf.closed")}
        </div>
        <div class="st">
          <i class="dot" class:live={tick?.engine.state === "running"} style="color:{engineColor}"></i>
          {engineLabel}
        </div>
      </div>
    </aside>

    <main>
      <header>
        {#key page}<h1 in:fly={{ x: -8, duration: 250 }}>{current.title}</h1>{/key}
        <div class="row">
          {#if store.error}<span class="chip red" title={store.error}>{t("app.saveError")}</span>{/if}
          <span class="chip" class:orange={store.config.enabled}>
            {store.config.enabled ? fmtLimit(tick ? tick.applied.limit : store.config.globalDefault) : t("app.paused")}
          </span>
          <span class="small muted">{t("app.limiter")}</span>
          <Switch size="lg" checked={store.config.enabled} onchange={(v) => store.update((c) => (c.enabled = v), 0)} label={t("engine.running")} />
        </div>
      </header>

      {#if needsSetup && page !== "settings"}
        <button class="banner" onclick={() => (page = "settings")}>
          <Icon name="alert" size={17} />
          <span class="grow">
            {#if tick?.engine.state === "error"}
              {tick.engine.error}
            {:else}
              {t("banner.oldProxy")}
            {/if}
          </span>
          <span class="link">{t("banner.view")} <Icon name="arrowRight" size={14} /></span>
        </button>
      {/if}

      <div class="content">
        {#key page}
          <div in:fly={{ y: 8, duration: 260 }}>
            {#if page === "dashboard"}<Dashboard goto={(p) => (page = p)} />
            {:else if page === "schedule"}<Schedule />
            {:else if page === "services"}<Services />
            {:else if page === "connections"}<Connections />
            {:else}<Settings />{/if}
          </div>
        {/key}
      </div>
    </main>
  </div>
{/if}

<style>
  .app {
    display: grid;
    grid-template-columns: 210px 1fr;
    height: 100vh;
  }
  aside {
    background: var(--bg-2);
    border-right: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    padding: 18px 12px;
    gap: 22px;
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 11px;
    padding: 0 6px;
  }
  .logo {
    width: 40px;
    height: 40px;
    filter: drop-shadow(0 4px 10px rgba(255, 122, 26, 0.35));
    transition: transform 0.35s var(--ease-spring);
  }
  .brand:hover .logo {
    transform: rotate(-8deg) scale(1.06);
  }
  .name {
    font-weight: 700;
    font-size: 14px;
    line-height: 1.15;
  }
  .ver {
    font-size: 12px;
    color: var(--faint);
    margin-top: 1px;
  }
  nav {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .indicator {
    position: absolute;
    left: 0;
    right: 0;
    top: 0;
    height: 40px;
    border-radius: 9px;
    background: var(--panel-2);
    transition: transform 0.35s var(--ease-spring);
    pointer-events: none;
  }
  .indicator::before {
    content: "";
    position: absolute;
    left: 0;
    top: 10px;
    bottom: 10px;
    width: 3px;
    border-radius: 3px;
    background: var(--accent);
    box-shadow: 0 0 8px var(--accent);
  }
  .nav {
    position: relative;
    display: flex;
    align-items: center;
    gap: 12px;
    height: 40px;
    padding: 0 12px;
    border-radius: 9px;
    color: var(--muted);
    font-weight: 500;
    text-align: left;
    transition: color 0.2s, transform 0.2s var(--ease-spring);
  }
  .nav:hover {
    color: var(--text);
    transform: translateX(2px);
  }
  .nav.on {
    color: var(--text);
  }
  .nav :global(svg) {
    transition: transform 0.3s var(--ease-spring);
  }
  .nav:hover :global(svg) {
    transform: scale(1.12);
  }
  .badge {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--yellow);
    margin-left: auto;
  }
  .status {
    margin-top: auto;
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 12px;
    border-radius: 10px;
    background: var(--panel);
    border: 1px solid var(--border);
    font-size: 12px;
    color: var(--muted);
  }
  .st {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  main {
    display: flex;
    flex-direction: column;
    min-width: 0;
    overflow: hidden;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 18px 28px 14px;
  }
  .banner {
    display: flex;
    align-items: center;
    gap: 12px;
    margin: 0 28px 4px;
    padding: 11px 14px;
    border-radius: 11px;
    background: var(--yellow-soft);
    border: 1px solid rgba(245, 196, 81, 0.25);
    color: var(--yellow);
    text-align: left;
    font-size: 13px;
  }
  .link {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-weight: 600;
  }
  .content {
    flex: 1;
    overflow: auto;
    padding: 12px 28px 28px;
  }
  .center {
    height: 100vh;
    display: grid;
    place-items: center;
    color: var(--muted);
  }
  .spinner {
    width: 28px;
    height: 28px;
    border-radius: 50%;
    border: 3px solid #2a2a32;
    border-top-color: var(--accent);
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
