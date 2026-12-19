<script lang="ts">
  import type { Rule } from "$lib/api";
  import { fmtRuleLimit, minToHHMM } from "$lib/format";
  import { segmentsForDay } from "$lib/schedule";

  let {
    rules,
    day,
    color = "var(--accent)",
    now = null,
    height = 30,
    onpick,
  }: {
    rules: Rule[];
    day: number;
    color?: string;
    now?: number | null;
    height?: number;
    onpick?: (r: Rule) => void;
  } = $props();

  // La primera regla tiene prioridad: se dibuja la última.
  let segments = $derived(rules.flatMap((r) => segmentsForDay(r, day)).reverse());
</script>

<div class="bar" style="height:{height}px">
  {#each [6, 12, 18] as h}
    <span class="tick" style="left:{(h / 24) * 100}%"></span>
  {/each}
  {#each segments as s}
    <button
      class="seg"
      style="left:{(s.start / 1440) * 100}%;width:{((s.end - s.start) / 1440) * 100}%;--c:{s.rule.limit === null ? "var(--green)" : color}"
      title="{minToHHMM(s.rule.start)}–{minToHHMM(s.rule.end)}{s.rule.jitter && s.rule.start !== s.rule.end ? ` (±${s.rule.jitter} min)` : ""} · {fmtRuleLimit(s.rule)}"
      onclick={() => onpick?.(s.rule)}
      disabled={!onpick}
    >
      {#if s.end - s.start >= 90}<span>{s.rule.limitMax ? "⚄ " : ""}{fmtRuleLimit(s.rule)}</span>{/if}
    </button>
  {/each}
  {#if now !== null}
    <span class="now" style="left:{(now / 1440) * 100}%"></span>
  {/if}
</div>

<style>
  .bar {
    position: relative;
    background: var(--bg-2);
    border: 1px solid var(--border);
    border-radius: 8px;
    overflow: hidden;
  }
  .tick {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 1px;
    background: #24242b;
  }
  .seg {
    position: absolute;
    top: 3px;
    bottom: 3px;
    border-radius: 5px;
    background: color-mix(in srgb, var(--c) 30%, transparent);
    border: 1px solid color-mix(in srgb, var(--c) 70%, transparent);
    color: #fff;
    font-size: 11px;
    font-weight: 600;
    overflow: hidden;
    white-space: nowrap;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 0 4px;
    transition: background 0.15s, transform 0.2s cubic-bezier(0.34, 1.56, 0.64, 1), box-shadow 0.2s;
    animation: grow 0.5s cubic-bezier(0.22, 1, 0.36, 1) both;
    transform-origin: left center;
  }
  .seg:not(:disabled):hover {
    background: color-mix(in srgb, var(--c) 48%, transparent);
    transform: scaleY(1.12);
    box-shadow: 0 0 12px color-mix(in srgb, var(--c) 40%, transparent);
    z-index: 1;
  }
  @keyframes grow {
    from {
      transform: scaleX(0);
      opacity: 0;
    }
  }
  .seg:disabled {
    cursor: default;
  }
  .now {
    position: absolute;
    top: -2px;
    bottom: -2px;
    width: 2px;
    background: #fff;
    box-shadow: 0 0 6px rgba(255, 255, 255, 0.7);
    border-radius: 2px;
  }
</style>
