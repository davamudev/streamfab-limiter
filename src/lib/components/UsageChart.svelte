<script lang="ts">
  import { api, type UsagePoint } from "$lib/api";
  import { lang, locale, t } from "$lib/i18n.svelte";
  import { fmtBytes, fmtDuration, fmtLimit, fmtSpeed, toMB } from "$lib/format";
  import type { Limit } from "$lib/format";

  let { service, color = "#ff7a1a", height = 150 }: { service: string; color?: string; height?: number } = $props();

  const RANGES = [
    { hours: 6, binMin: 1, key: "usage.h6" },
    { hours: 24, binMin: 5, key: "usage.h24" },
    { hours: 168, binMin: 30, key: "usage.d7" },
  ] as const;
  const MIN = 60_000;

  // raw: sin proxy, para que `range === r` compare la misma referencia de RANGES.
  let range = $state.raw<(typeof RANGES)[number]>(RANGES[1]);
  let points = $state<UsagePoint[]>([]);
  let loaded = $state(false);
  let failed = $state(false);
  let now = $state(Date.now());
  let width = $state(600);
  let hover = $state<number | null>(null);
  let canvas: HTMLCanvasElement;

  const padL = 44, padR = 8, padT = 10, padB = 22;

  interface Bin {
    t: number;
    avg: number;
    max: number;
    limit: Limit;
    active: number;
  }

  /** Agrupa los minutos en barras (1, 5 o 30 min según el periodo). */
  let view = $derived.by(() => {
    const binMs = range.binMin * MIN;
    const end = Math.ceil((now + 1) / binMs) * binMs;
    const start = end - range.hours * 3_600_000;
    const n = Math.round((end - start) / binMs);
    const bins: Bin[] = Array.from({ length: n }, (_, i) => ({ t: start + i * binMs, avg: 0, max: 0, limit: null, active: 0 }));
    for (const p of points) {
      const i = Math.floor((p.t - start) / binMs);
      if (i < 0 || i >= n) continue;
      const b = bins[i];
      b.avg += p.avg;
      b.max = Math.max(b.max, p.max);
      b.limit = p.limit;
      b.active++;
    }
    // Media de la barra contando como 0 los minutos sin tráfico (la última, sólo los ya transcurridos).
    for (const b of bins) {
      const elapsed = Math.max(1, Math.min(range.binMin, Math.ceil((now - b.t) / MIN)));
      if (b.active) b.avg /= elapsed;
    }
    const activeMin = points.filter((p) => p.t >= start).length;
    const total = points.filter((p) => p.t >= start).reduce((a, p) => a + p.avg * 60, 0);
    return { bins, start, end, binMs, activeMin, total };
  });

  async function load() {
    try {
      points = await api.usage(service, range.hours);
      failed = false;
    } catch {
      failed = true;
    } finally {
      now = Date.now();
      loaded = true;
    }
  }

  /** Cada cuánto se piden datos nuevos (el backend incluye el minuto en curso). */
  const REFRESH_MS = 5_000;

  $effect(() => {
    void range;
    void service;
    load();
    // Sin consultas mientras la ventana está oculta; al volver se recarga al momento.
    const id = setInterval(() => {
      if (!document.hidden) load();
    }, REFRESH_MS);
    const onVisible = () => {
      if (!document.hidden) load();
    };
    document.addEventListener("visibilitychange", onVisible);
    return () => {
      clearInterval(id);
      document.removeEventListener("visibilitychange", onVisible);
    };
  });

  function niceMax(v: number) {
    const mag = Math.pow(10, Math.floor(Math.log10(v)));
    for (const s of [1, 2, 2.5, 5, 10]) if (s * mag >= v) return s * mag;
    return 10 * mag;
  }

  const timeFmt = () => new Intl.DateTimeFormat(locale(), { hour: "2-digit", minute: "2-digit" });
  const dayFmt = () => new Intl.DateTimeFormat(locale(), { weekday: "short", day: "numeric" });

  function draw() {
    if (!canvas) return;
    const { bins, start, end } = view;
    const dpr = window.devicePixelRatio || 1;
    canvas.width = Math.round(width * dpr);
    canvas.height = Math.round(height * dpr);
    const ctx = canvas.getContext("2d")!;
    ctx.scale(dpr, dpr);
    ctx.clearRect(0, 0, width, height);
    const w = width - padL - padR;
    const h = height - padT - padB;

    let maxV = 0.5;
    for (const b of bins) {
      if (!b.active) continue;
      maxV = Math.max(maxV, toMB(b.avg));
      if (b.limit !== null) maxV = Math.max(maxV, toMB(b.limit));
    }
    const yMax = niceMax(maxV * 1.12);
    const x = (tt: number) => padL + ((tt - start) / (end - start)) * w;
    const y = (mb: number) => padT + h - (mb / yMax) * h;
    const nf = new Intl.NumberFormat(locale(), { maximumFractionDigits: 1 });

    // Rejilla horizontal
    ctx.font = "11px 'Segoe UI', system-ui";
    ctx.textAlign = "right";
    ctx.textBaseline = "middle";
    for (let i = 0; i <= 3; i++) {
      const v = (yMax / 3) * i;
      const yy = Math.round(y(v)) + 0.5;
      ctx.strokeStyle = i === 0 ? "#34343d" : "#23232a";
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.moveTo(padL, yy);
      ctx.lineTo(padL + w, yy);
      ctx.stroke();
      ctx.fillStyle = "#6b6b76";
      ctx.fillText(nf.format(v), padL - 8, yy);
    }

    // Marcas de tiempo: cada hora (6 h), cada 3 h (24 h) o cada día (7 días).
    ctx.textAlign = "center";
    ctx.textBaseline = "alphabetic";
    const days = range.hours > 24;
    const step = days ? 24 : range.hours === 6 ? 1 : 3;
    const first = new Date(start);
    first.setMinutes(0, 0, 0);
    if (days) first.setHours(0);
    const tf = timeFmt(), df = dayFmt();
    // Se avanza hora a hora (cambios de horario incluidos) y se filtra por el paso.
    for (let d = new Date(first); d.getTime() <= end; days ? d.setDate(d.getDate() + 1) : d.setHours(d.getHours() + 1)) {
      if (!days && d.getHours() % step !== 0) continue;
      const xx = Math.round(x(d.getTime())) + 0.5;
      if (xx < padL || xx > padL + w) continue;
      ctx.strokeStyle = "#1f1f25";
      ctx.beginPath();
      ctx.moveTo(xx, padT);
      ctx.lineTo(xx, padT + h);
      ctx.stroke();
      const label = days ? df.format(d) : tf.format(d);
      const lx = days ? x(d.getTime() + 12 * 3_600_000) : xx;
      if (lx > padL + 14 && lx < padL + w - 14) {
        ctx.fillStyle = "#5d5d68";
        ctx.fillText(label, lx, height - 6);
      }
    }

    // Barras de velocidad media
    const bw = w / bins.length;
    bins.forEach((b, i) => {
      if (!b.active) return;
      const top = y(toMB(b.avg));
      ctx.globalAlpha = hover === i ? 1 : 0.8;
      ctx.fillStyle = color;
      ctx.fillRect(padL + i * bw + (bw > 3 ? 0.5 : 0), top, Math.max(1, bw - (bw > 3 ? 1 : 0)), padT + h - top);
    });
    ctx.globalAlpha = 1;

    // Límite esperado (sólo donde hubo descarga)
    ctx.setLineDash([5, 4]);
    ctx.strokeStyle = "rgba(236,236,241,0.6)";
    ctx.lineWidth = 1.3;
    ctx.beginPath();
    let prev: { i: number; y: number } | null = null;
    bins.forEach((b, i) => {
      if (!b.active || b.limit === null) {
        prev = null;
        return;
      }
      const yy = Math.round(y(toMB(b.limit))) + 0.5;
      if (prev && prev.i === i - 1) {
        ctx.lineTo(padL + i * bw, prev.y);
        ctx.lineTo(padL + i * bw, yy);
      } else {
        ctx.moveTo(padL + i * bw, yy);
      }
      ctx.lineTo(padL + (i + 1) * bw, yy);
      prev = { i, y: yy };
    });
    ctx.stroke();
    ctx.setLineDash([]);

    // Columna bajo el cursor
    if (hover !== null) {
      ctx.fillStyle = "rgba(255,255,255,0.06)";
      ctx.fillRect(padL + hover * bw, padT, Math.max(1, bw), h);
    }
  }

  $effect(() => {
    void view;
    void width;
    void hover;
    void color;
    void lang();
    draw();
  });

  function onMove(e: MouseEvent) {
    const r = canvas.getBoundingClientRect();
    const px = e.clientX - r.left - padL;
    const w = width - padL - padR;
    hover = px < 0 || px > w ? null : Math.min(view.bins.length - 1, Math.floor((px / w) * view.bins.length));
  }

  let tip = $derived.by(() => {
    if (hover === null) return null;
    const b = view.bins[hover];
    const tf = timeFmt();
    const from = new Date(b.t);
    const to = new Date(b.t + view.binMs);
    const day = range.hours > 24 ? `${dayFmt().format(from)} · ` : "";
    const label = range.binMin === 1 ? `${day}${tf.format(from)}` : `${day}${tf.format(from)}–${tf.format(to)}`;
    const left = padL + ((hover + 0.5) / view.bins.length) * (width - padL - padR);
    return { b, label, left, flip: left > width - 170 };
  });
</script>

<div class="usage">
  <div class="top">
    <span class="small muted summary">
      {#if !loaded}
        &nbsp;
      {:else if failed}
        {t("usage.loadError")}
      {:else if view.activeMin === 0}
        {t("usage.none")}
      {:else}
        {t("usage.summary", {
          d: fmtDuration(view.activeMin * 60),
          v: fmtBytes(view.total),
          avg: fmtSpeed(view.total / (view.activeMin * 60)),
        })}
      {/if}
    </span>
    <div class="seg" role="group">
      {#each RANGES as r}
        <button class:on={range === r} onclick={() => (range === r ? load() : (range = r))}>{t(r.key)}</button>
      {/each}
    </div>
  </div>

  <div class="chart" bind:clientWidth={width} style="height:{height}px">
    <canvas
      bind:this={canvas}
      style="width:{width}px;height:{height}px"
      onmousemove={onMove}
      onmouseleave={() => (hover = null)}
    ></canvas>
    {#if tip}
      <div class="tip small" class:flip={tip.flip} style="left:{tip.left}px">
        <b>{tip.label}</b>
        {#if tip.b.active}
          <span>{t("usage.avg")}: <span class="tabular">{fmtSpeed(tip.b.avg)}</span></span>
          <span>{t("usage.peak")}: <span class="tabular">{fmtSpeed(tip.b.max)}</span></span>
          <span>{t("usage.limit")}: <span class="tabular">{fmtLimit(tip.b.limit)}</span></span>
          {#if range.binMin > 1}
            <span class="faint">{t("usage.active")}: {fmtDuration(tip.b.active * 60)}</span>
          {/if}
        {:else}
          <span class="faint">{t("usage.idle")}</span>
        {/if}
      </div>
    {/if}
  </div>

  <div class="legend small muted">
    <span><i class="sw" style="background:{color}"></i>{t("usage.legendAvg")}</span>
    <span><i class="sw limit"></i>{t("usage.limit")}</span>
  </div>
</div>

<style>
  .usage {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .top {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .summary {
    flex: 1;
  }
  .seg {
    display: inline-flex;
    padding: 2px;
    border-radius: 8px;
    background: var(--bg-2);
    border: 1px solid var(--border);
  }
  .seg button {
    padding: 3px 10px;
    border-radius: 6px;
    font-size: 12px;
    color: var(--muted);
  }
  .seg button:hover:not(.on) {
    color: var(--text);
  }
  .seg button.on {
    background: var(--border-2);
    color: var(--text);
    font-weight: 600;
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.35);
  }
  .chart {
    width: 100%;
    position: relative;
  }
  canvas {
    display: block;
    cursor: crosshair;
  }
  .tip {
    position: absolute;
    top: 4px;
    transform: translateX(10px);
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 7px 10px;
    border-radius: 8px;
    background: var(--panel-2);
    border: 1px solid var(--border-2);
    box-shadow: 0 6px 18px rgba(0, 0, 0, 0.35);
    pointer-events: none;
    white-space: nowrap;
  }
  .tip.flip {
    transform: translateX(calc(-100% - 10px));
  }
  .legend {
    display: flex;
    gap: 14px;
  }
  .legend span {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .sw {
    display: inline-block;
    width: 14px;
    height: 3px;
    border-radius: 2px;
  }
  .sw.limit {
    background: repeating-linear-gradient(90deg, #bbb 0 4px, transparent 4px 7px);
  }
</style>
