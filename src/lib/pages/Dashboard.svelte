<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import DayBar from "$lib/components/DayBar.svelte";
  import Icon from "$lib/components/Icon.svelte";
  import LimitPicker from "$lib/components/LimitPicker.svelte";
  import ServiceLogo from "$lib/components/ServiceLogo.svelte";
  import SpeedChart from "$lib/components/SpeedChart.svelte";
  import UsageChart from "$lib/components/UsageChart.svelte";
  import { USAGE_TOTAL } from "$lib/api";
  import { fmtLimit, fmtMbps, fmtSpeed, minToHHMM, nowMinute, speedParts, todayIndex } from "$lib/format";
  import { store } from "$lib/store.svelte";
  import { cubicOut } from "svelte/easing";
  import { Tween } from "svelte/motion";

  let { goto }: { goto: (page: string) => void } = $props();

  let tick = $derived(store.tick);
  let cfg = $derived(store.config!);
  // Media de los últimos 2 s para que el número no baile.
  let speed = $derived.by(() => {
    const h = store.history.slice(-4);
    return h.length ? h.reduce((a, p) => a + p.down, 0) / h.length : 0;
  });
  // Las cifras se animan al cambiar en lugar de saltar.
  const speedT = new Tween(0, { duration: 450, easing: cubicOut });
  const limitT = new Tween(0, { duration: 450, easing: cubicOut });
  $effect(() => {
    speedT.target = speed;
  });
  let sp = $derived(speedParts(speedT.current));
  let applied = $derived(tick?.applied);
  let rule = $derived(store.ruleById(applied?.ruleId));
  let limit = $derived(applied ? applied.limit : cfg.globalDefault);
  $effect(() => {
    if (limit !== null) limitT.target = limit;
  });
  let globalRules = $derived(cfg.rules.filter((r) => r.scope === "global"));
  let minute = $state(nowMinute());
  $effect(() => {
    const id = setInterval(() => (minute = nowMinute()), 30_000);
    return () => clearInterval(id);
  });
  // Uso del límite mostrado: sólo cuenta el tráfico sujeto a ese límite (p. ej. el de Disney+).
  let limitedSpeed = $derived.by(() => {
    const h = store.history.slice(-4);
    if (!applied?.fromServices) return speed;
    const ratio = tick && tick.down > 0 ? applied.down / tick.down : 1;
    return (h.length ? h.reduce((a, p) => a + p.down, 0) / h.length : 0) * Math.min(1, ratio);
  });
  let usage = $derived(tick?.enabled && limit ? Math.min(100, (limitedSpeed / limit) * 100) : 0);
  // Desglose: velocidad de los módulos que limitan y del resto de StreamFab.
  let breakdown = $derived.by(() => {
    if (!tick || !applied?.services.length) return null;
    const parts = applied.services.map((s) => ({
      id: s.id,
      down: tick!.services.find((x) => x.id === s.id)?.down ?? 0,
    }));
    const others = Math.max(0, tick.down - parts.reduce((a, p) => a + p.down, 0));
    return { parts, others };
  });
</script>

<div class="grid">
  <div class="card hero">
    <div class="label">{t("dash.speed")}</div>
    <div class="big tabular">
      {sp.value}<span class="unit">{sp.unit}</span>
    </div>
    <div class="sub tabular">{fmtMbps(speedT.current)} · {t("dash.conns", { n: tick?.activeConns ?? 0 })}</div>
    {#if breakdown}
      <div class="breakdown small tabular">
        {#each breakdown.parts as p (p.id)}
          <span><ServiceLogo id={p.id} name={store.serviceName(p.id)} color={store.serviceColor(p.id)} size={14} />{fmtSpeed(p.down)}</span>
        {/each}
        {#if breakdown.others >= 20_000}<span class="faint">{t("dash.others", { v: fmtSpeed(breakdown.others) })}</span>{/if}
      </div>
    {/if}
    {#if tick?.enabled && limit}
      <div class="meter" class:full={usage > 90}><span style="width:{usage}%"></span></div>
      <div class="small faint tabular">{t("dash.ofLimit", { n: Math.round(usage) })}</div>
    {/if}
  </div>

  <div class="card hero">
    <div class="label">{t("dash.applied")}</div>
    {#if !tick?.enabled}
      <div class="big paused">{t("app.paused")}</div>
      <div class="sub">{t("dash.pausedSub")}</div>
    {:else}
      <div class="big tabular">
        {#if limit === null}{t("common.unlimited")}{:else}{speedParts(limitT.current).value}<span class="unit">MB/s</span>{/if}
      </div>
      <div class="sub tabular">{limit === null ? t("dash.noRestrictions") : fmtMbps(limit)}</div>
      <div class="row wrap">
        {#if applied?.services.length}
          {#each applied.services as s (s.id)}
            <span class="chip svc-chip">
              <ServiceLogo id={s.id} name={store.serviceName(s.id)} color={store.serviceColor(s.id)} size={18} />
              {store.serviceName(s.id)} · {fmtLimit(s.limit)}
            </span>
          {/each}
        {/if}
        {#if rule}
          <span class="chip orange"><Icon name="clock" size={13} /> {t("dash.slot", { a: minToHHMM(rule.start), b: minToHHMM(rule.end) })}</span>
        {:else if !applied?.fromServices}
          <span class="chip">{t("dash.defaultLimit")}</span>
        {/if}
        {#if tick?.next && !applied?.fromServices}
          <span class="chip">
            {tick.next.dayOffset === 0
              ? t("dash.nextToday", { at: tick.next.at })
              : tick.next.dayOffset === 1
                ? t("dash.nextTomorrow", { at: tick.next.at })
                : t("dash.nextDays", { n: tick.next.dayOffset, at: tick.next.at })}
            → {fmtLimit(tick.next.limit)}
          </span>
        {/if}
      </div>
    {/if}
  </div>

  <div class="card wide">
    <div class="card-head">
      <h2>{t("dash.last2")}</h2>
      <div class="legend small muted">
        <span><i class="sw speed"></i>{t("dash.legendSpeed")}</span>
        <span><i class="sw limit"></i>{t("dash.legendLimit")}</span>
      </div>
    </div>
    <SpeedChart points={store.history} />
  </div>

  <div class="card wide">
    <div class="card-head">
      <h2>{t("usage.title")}</h2>
    </div>
    <UsageChart service={USAGE_TOTAL} />
  </div>

  <div class="card wide">
    <div class="card-head">
      <div>
        <h2>{t("dash.defaultLimit")}</h2>
        <p class="small muted">{t("dash.defaultHint")}</p>
      </div>
    </div>
    <LimitPicker value={cfg.globalDefault} onchange={(v) => store.update((c) => (c.globalDefault = v))} />
  </div>

  <div class="card wide">
    <div class="card-head">
      <div>
        <h2>{t("dash.today")}</h2>
        <p class="small muted">
          {globalRules.length ? t("dash.todaySlots") : t("dash.todayNone")}
        </p>
      </div>
      <button class="btn sm" onclick={() => goto("schedule")}><Icon name="calendar" size={15} /> {t("dash.editSchedule")}</button>
    </div>
    <DayBar rules={globalRules} day={todayIndex()} now={minute} height={34} />
    <div class="hours small faint">
      {#each ["00", "06", "12", "18", "24"] as h}<span>{h}:00</span>{/each}
    </div>
  </div>
</div>

<style>
  .grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 16px;
  }
  .wide {
    grid-column: 1 / -1;
  }
  .hero {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-height: 168px;
  }
  .label {
    font-size: 12px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--muted);
  }
  .big {
    font-family: "Segoe UI Variable Display", "Segoe UI", system-ui;
    font-size: 46px;
    font-weight: 650;
    letter-spacing: -0.02em;
    line-height: 1.1;
    margin-top: 4px;
  }
  .big.paused {
    color: var(--muted);
  }
  .unit {
    font-size: 20px;
    font-weight: 500;
    color: var(--muted);
    margin-left: 6px;
  }
  .sub {
    color: var(--muted);
    font-size: 13px;
    margin-bottom: 6px;
  }
  .breakdown {
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
    color: var(--muted);
    margin: -2px 0 4px;
  }
  .breakdown span {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .svc-chip {
    padding: 3px 10px 3px 4px;
    color: var(--text);
  }
  .wrap {
    flex-wrap: wrap;
    gap: 6px;
    margin-top: auto;
  }
  .meter {
    margin-top: auto;
    height: 6px;
    border-radius: 999px;
    background: #26262d;
    overflow: hidden;
  }
  .meter span {
    display: block;
    height: 100%;
    border-radius: 999px;
    background: linear-gradient(90deg, var(--accent), var(--accent-2));
    transition: width 0.5s var(--ease-out);
  }
  /* Al tope del límite: franjas en movimiento, como un indicador "limitando". */
  .meter.full span {
    background:
      repeating-linear-gradient(-45deg, rgba(255, 255, 255, 0.22) 0 8px, transparent 8px 16px),
      linear-gradient(90deg, var(--accent), var(--accent-2));
    background-size: 22.6px 22.6px, 100% 100%;
    animation: stripes 0.8s linear infinite;
    box-shadow: 0 0 10px rgba(255, 122, 26, 0.45);
  }
  @keyframes stripes {
    to {
      background-position: 22.6px 0, 0 0;
    }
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
  .sw.speed {
    background: #ff8a33;
  }
  .sw.limit {
    background: repeating-linear-gradient(90deg, #bbb 0 4px, transparent 4px 7px);
  }
  .hours {
    display: flex;
    justify-content: space-between;
    margin-top: 6px;
  }
</style>
