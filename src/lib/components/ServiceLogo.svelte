<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { BRAND_PATHS } from "$lib/brandPaths";

  let {
    id,
    name = "",
    color = "#666",
    size = 26,
  }: { id: string | null | undefined; name?: string; color?: string; size?: number } = $props();

  // Fondo y color del logo para cada plataforma conocida.
  const BRANDS: Record<string, { bg: string; fg: string; path?: string; img?: string; text?: string; textSize?: number }> = {
    netflix: { bg: "#000", fg: "#E50914", path: BRAND_PATHS.netflix },
    hbomax: { bg: "#000", fg: "#fff", img: "/logos/hbomax.png" },
    appletv: { bg: "#000", fg: "#fff", path: BRAND_PATHS.appletv },
    crunchyroll: { bg: "#FF5E00", fg: "#fff", path: BRAND_PATHS.crunchyroll },
    dazn: { bg: "#0c0c0c", fg: "#f2f2ee", path: BRAND_PATHS.dazn },
    // Logos aportados por el usuario (static/logos).
    prime: { bg: "#0a7aff", fg: "#fff", img: "/logos/prime.png" },
    disney: { bg: "#0a3a4a", fg: "#fff", img: "/logos/disney.png" },
    skyshowtime: { bg: "#8a2a9f", fg: "#fff", img: "/logos/skyshowtime.png" },
  };

  let brand = $derived(id ? BRANDS[id] : undefined);
  let initial = $derived((name || id || "?").trim().charAt(0).toUpperCase());
  let isGlobal = $derived(!id || id === "global");
</script>

{#if isGlobal}
  <span class="logo global" style="width:{size}px;height:{size}px" title={t("common.all")}>
    <img src="/favicon.png" alt="" width={size} height={size} />
  </span>
{:else if brand}
  <span class="logo" style="width:{size}px;height:{size}px;background:{brand.bg};color:{brand.fg}" title={name}>
    {#if brand.img}
      <img src={brand.img} alt="" width={size} height={size} />
    {:else if brand.path}
      <svg viewBox="0 0 24 24" width={size * 0.66} height={size * 0.66} fill="currentColor" aria-hidden="true"><path d={brand.path} /></svg>
    {:else}
      <span class="txt" style="font-size:{size * (brand.textSize ?? 0.4)}px">{brand.text}</span>
    {/if}
  </span>
{:else}
  <span class="logo" style="width:{size}px;height:{size}px;background:{color}" title={name}>
    <span class="txt" style="font-size:{size * 0.46}px">{initial}</span>
  </span>
{/if}

<style>
  .logo {
    display: inline-grid;
    place-items: center;
    flex: none;
    border-radius: 28%;
    overflow: hidden;
    box-shadow: 0 0 0 1px rgba(255, 255, 255, 0.08) inset, 0 2px 6px rgba(0, 0, 0, 0.35);
    transition: transform 0.2s cubic-bezier(0.34, 1.56, 0.64, 1);
    color: #fff;
  }
  .logo:hover {
    transform: scale(1.08) rotate(-3deg);
  }
  .logo img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .txt {
    font-weight: 800;
    letter-spacing: -0.02em;
    line-height: 1;
    font-family: "Segoe UI Variable Display", "Segoe UI", system-ui;
  }
</style>
