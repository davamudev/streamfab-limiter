<script lang="ts">
  import { locale, t } from "$lib/i18n.svelte";
  import { fromMB, toMB, toMbps, type Limit } from "$lib/format";

  let {
    value,
    onchange,
    compact = false,
    allowUnlimited = true,
  }: { value: Limit; onchange: (v: Limit) => void; compact?: boolean; allowUnlimited?: boolean } = $props();

  const PRESETS = [1, 2, 5, 10, 20, 50];
  const MIN = 0.1;
  const MAX = 100;
  // Escala logarítmica: 0..1000 ↔ 0,1..100 MB/s.
  const toPos = (mb: number) => Math.round((Math.log(mb / MIN) / Math.log(MAX / MIN)) * 1000);
  const fromPos = (p: number) => {
    const mb = MIN * Math.pow(MAX / MIN, p / 1000);
    return mb < 1 ? Math.round(mb * 20) / 20 : mb < 10 ? Math.round(mb * 10) / 10 : Math.round(mb);
  };

  let mb = $derived(value === null ? null : toMB(value));
  let lastMb = $state(5);
  $effect(() => {
    if (mb !== null) lastMb = mb;
  });
  let pos = $derived(toPos(Math.min(MAX, Math.max(MIN, mb ?? lastMb))));

  const set = (v: number | null) => onchange(v === null ? null : fromMB(Math.max(0.01, v)));
  let nfMbps = $derived(new Intl.NumberFormat(locale(), { maximumFractionDigits: 1 }));
</script>

<div class="picker" class:compact>
  <div class="presets">
    {#if allowUnlimited}
      <button class="preset" class:active={value === null} onclick={() => set(null)}>{t("common.unlimited")}</button>
    {/if}
    {#each PRESETS as p}
      <button class="preset" class:active={mb !== null && Math.abs(mb - p) < 0.001} onclick={() => set(p)}>
        {p} MB/s
      </button>
    {/each}
  </div>

  <div class="custom" class:dim={value === null}>
    <input
      class="slider"
      type="range"
      min="0"
      max="1000"
      value={pos}
      style="--fill:{pos / 10}%"
      oninput={(e) => set(fromPos(Number(e.currentTarget.value)))}
    />
    <div class="num">
      <input
        type="number"
        min="0.01"
        step="0.1"
        value={mb === null ? "" : Number(mb.toFixed(2))}
        placeholder="∞"
        onchange={(e) => {
          const v = parseFloat(e.currentTarget.value.replace(",", "."));
          set(Number.isFinite(v) && v > 0 ? v : null);
        }}
      />
      <span class="unit">MB/s</span>
    </div>
    <span class="mbps tabular">
      {value === null ? "—" : `≈ ${nfMbps.format(toMbps(value))} Mbps`}
    </span>
  </div>
</div>

<style>
  .picker {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .presets {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .preset {
    padding: 6px 12px;
    border-radius: 999px;
    border: 1px solid var(--border-2);
    background: var(--bg-2);
    font-size: 13px;
    font-weight: 500;
    color: var(--muted);
    transition: all 0.18s, transform 0.25s cubic-bezier(0.34, 1.56, 0.64, 1);
  }
  .preset:hover {
    color: var(--text);
    border-color: #4a4a55;
    transform: translateY(-1px);
  }
  .preset:active {
    transform: scale(0.94);
  }
  .preset.active {
    background: var(--accent-soft);
    border-color: var(--accent);
    color: var(--accent-2);
    animation: pop 0.3s cubic-bezier(0.34, 1.56, 0.64, 1);
  }
  @keyframes pop {
    50% {
      transform: scale(1.08);
    }
  }
  .compact .preset {
    padding: 4px 10px;
    font-size: 12px;
  }
  .custom {
    display: flex;
    align-items: center;
    gap: 14px;
    transition: opacity 0.15s;
  }
  .custom.dim {
    opacity: 0.55;
  }
  .slider {
    flex: 1;
    appearance: none;
    height: 6px;
    border-radius: 999px;
    background: linear-gradient(to right, var(--accent) var(--fill), #2e2e36 var(--fill));
    outline: none;
  }
  .slider::-webkit-slider-thumb {
    appearance: none;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: #fff;
    border: 3px solid var(--accent);
    box-shadow: 0 2px 6px rgba(0, 0, 0, 0.4);
    cursor: grab;
    transition: transform 0.2s cubic-bezier(0.34, 1.56, 0.64, 1), box-shadow 0.2s;
  }
  .slider:hover::-webkit-slider-thumb {
    transform: scale(1.15);
    box-shadow: 0 0 0 6px var(--accent-soft), 0 2px 6px rgba(0, 0, 0, 0.4);
  }
  .slider:active::-webkit-slider-thumb {
    cursor: grabbing;
    transform: scale(1.25);
  }
  .num {
    position: relative;
    display: flex;
    align-items: center;
  }
  .num input {
    width: 104px;
    padding-right: 46px;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .num input::-webkit-inner-spin-button {
    display: none;
  }
  .unit {
    position: absolute;
    right: 10px;
    font-size: 12px;
    color: var(--muted);
    pointer-events: none;
  }
  .mbps {
    min-width: 92px;
    font-size: 12px;
    color: var(--muted);
  }
</style>
