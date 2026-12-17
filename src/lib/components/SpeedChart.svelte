<script lang="ts">
  import { lang, locale, t } from "$lib/i18n.svelte";
  import type { HistPoint } from "$lib/api";
  import { toMB } from "$lib/format";

  let { points, height = 170 }: { points: HistPoint[]; height?: number } = $props();

  let canvas: HTMLCanvasElement;
  let width = $state(600);
  const WINDOW_MS = 120_000;
  

  function niceMax(v: number) {
    const steps = [1, 2, 2.5, 5, 10];
    const mag = Math.pow(10, Math.floor(Math.log10(v)));
    for (const s of steps) if (s * mag >= v) return s * mag;
    return 10 * mag;
  }

  function draw() {
    if (!canvas) return;
    const dpr = window.devicePixelRatio || 1;
    canvas.width = Math.round(width * dpr);
    canvas.height = Math.round(height * dpr);
    const nf = new Intl.NumberFormat(locale(), { maximumFractionDigits: 1 });
    const ctx = canvas.getContext("2d")!;
    ctx.scale(dpr, dpr);
    ctx.clearRect(0, 0, width, height);

    const padL = 44, padR = 8, padT = 22, padB = 20;
    const w = width - padL - padR;
    const h = height - padT - padB;
    const now = points.length ? points[points.length - 1].t : Date.now();
    const t0 = now - WINDOW_MS;
    const visible = points.filter((p) => p.t >= t0);

    let maxV = 1;
    for (const p of visible) {
      maxV = Math.max(maxV, toMB(p.down));
      if (p.limit !== null) maxV = Math.max(maxV, toMB(p.limit));
    }
    const yMax = niceMax(maxV * 1.12);
    const x = (t: number) => padL + ((t - t0) / WINDOW_MS) * w;
    const y = (mb: number) => padT + h - (mb / yMax) * h;

    // Rejilla
    ctx.font = "11px 'Segoe UI', system-ui";
    ctx.textAlign = "right";
    ctx.textBaseline = "middle";
    for (let i = 0; i <= 4; i++) {
      const v = (yMax / 4) * i;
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
    ctx.textAlign = "left";
    ctx.textBaseline = "alphabetic";
    ctx.fillStyle = "#5d5d68";
    ctx.fillText("MB/s", 4, 11);
    ctx.textAlign = "center";
    ctx.fillText(t("chart.ago"), padL + 30, height - 4);
    ctx.fillText(t("chart.now"), padL + w - 16, height - 4);

    if (visible.length < 2) return;

    // Área de velocidad
    const grad = ctx.createLinearGradient(0, padT, 0, padT + h);
    grad.addColorStop(0, "rgba(255,122,26,0.38)");
    grad.addColorStop(1, "rgba(255,122,26,0.02)");
    ctx.beginPath();
    ctx.moveTo(x(visible[0].t), y(0));
    for (const p of visible) ctx.lineTo(x(p.t), y(toMB(p.down)));
    ctx.lineTo(x(visible[visible.length - 1].t), y(0));
    ctx.closePath();
    ctx.fillStyle = grad;
    ctx.fill();

    ctx.beginPath();
    visible.forEach((p, i) => (i ? ctx.lineTo(x(p.t), y(toMB(p.down))) : ctx.moveTo(x(p.t), y(toMB(p.down)))));
    ctx.strokeStyle = "#ff8a33";
    ctx.lineWidth = 2;
    ctx.lineJoin = "round";
    ctx.stroke();

    // Línea de límite (escalonada)
    ctx.setLineDash([5, 4]);
    ctx.strokeStyle = "rgba(236,236,241,0.55)";
    ctx.lineWidth = 1.3;
    ctx.beginPath();
    let drawing = false;
    let prevY = 0;
    for (const p of visible) {
      if (p.limit === null) {
        drawing = false;
        continue;
      }
      const yy = y(toMB(p.limit));
      if (!drawing) {
        ctx.moveTo(x(p.t), yy);
        drawing = true;
      } else {
        ctx.lineTo(x(p.t), prevY);
        ctx.lineTo(x(p.t), yy);
      }
      prevY = yy;
    }
    ctx.stroke();
    ctx.setLineDash([]);
  }

  $effect(() => {
    void points;
    void width;
    void lang();
    draw();
  });
</script>

<div class="chart" bind:clientWidth={width} style="height:{height}px">
  <canvas bind:this={canvas} style="width:{width}px;height:{height}px"></canvas>
</div>

<style>
  .chart {
    width: 100%;
    position: relative;
  }
  canvas {
    display: block;
  }
</style>
