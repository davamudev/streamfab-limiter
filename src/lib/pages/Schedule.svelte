<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import type { Rule } from "$lib/api";
  import DayBar from "$lib/components/DayBar.svelte";
  import Icon from "$lib/components/Icon.svelte";
  import RuleEditor from "$lib/components/RuleEditor.svelte";
  import ServiceLogo from "$lib/components/ServiceLogo.svelte";
  import Switch from "$lib/components/Switch.svelte";
  import { dayNames, daysLabel, fmtLimit, fmtRuleLimit, minToHHMM, nowMinute, todayIndex } from "$lib/format";
  import { overlapping } from "$lib/schedule";
  import { store } from "$lib/store.svelte";
  import { flip } from "svelte/animate";
  import { fly } from "svelte/transition";

  let cfg = $derived(store.config!);
  let scope = $state("global");
  let editing = $state<{ rule: Rule; isNew: boolean } | null>(null);
  let scopeRules = $derived(cfg.rules.filter((r) => r.scope === scope));
  let activeRuleIds = $derived(
    new Set([store.tick?.global.ruleId, ...(store.tick?.services.map((s) => s.ruleId) ?? [])].filter(Boolean)),
  );
  let usedScopes = $derived(new Set(cfg.rules.map((r) => r.scope)));
  let minute = $state(nowMinute());
  $effect(() => {
    const id = setInterval(() => (minute = nowMinute()), 30_000);
    return () => clearInterval(id);
  });

  function newRule() {
    const last = scopeRules[scopeRules.length - 1];
    const start = last ? last.end : 19 * 60;
    editing = {
      isNew: true,
      rule: {
        id: crypto.randomUUID(),
        enabled: true,
        scope,
        days: [true, true, true, true, true, true, true],
        start,
        end: (start + 60) % 1440,
        limit: 2_000_000,
        limitMax: null,
        jitter: 0,
      },
    };
  }

  function move(rule: Rule, dir: -1 | 1) {
    store.update((c) => {
      const same = c.rules.filter((r) => r.scope === rule.scope);
      const i = same.findIndex((r) => r.id === rule.id);
      const j = i + dir;
      if (j < 0 || j >= same.length) return;
      const a = c.rules.findIndex((r) => r.id === same[i].id);
      const b = c.rules.findIndex((r) => r.id === same[j].id);
      [c.rules[a], c.rules[b]] = [c.rules[b], c.rules[a]];
    }, 0);
  }

  const toggle = (rule: Rule, v: boolean) =>
    store.update((c) => {
      const r = c.rules.find((x) => x.id === rule.id);
      if (r) r.enabled = v;
    }, 0);

  const scopeDefault = $derived(
    scope === "global" ? cfg.globalDefault : (cfg.services.find((s) => s.id === scope)?.defaultLimit ?? null),
  );
</script>

<div class="stack">
  <div class="card">
    <div class="card-head">
      <div class="tabs">
        <button class="tab" class:on={scope === "global"} onclick={() => (scope = "global")}><ServiceLogo id="global" size={18} />{t("common.all")}</button>
        {#each cfg.services as s}
          {#if usedScopes.has(s.id) || scope === s.id}
            <button class="tab" class:on={scope === s.id} onclick={() => (scope = s.id)}>
              <ServiceLogo id={s.id} name={s.name} color={s.color} size={18} />{s.name}
            </button>
          {/if}
        {/each}
        <select
          class="more"
          value=""
          onchange={(e) => {
            if (e.currentTarget.value) scope = e.currentTarget.value;
            e.currentTarget.value = "";
          }}
        >
          <option value="">{t("sched.addModule")}</option>
          {#each cfg.services.filter((s) => !usedScopes.has(s.id) && s.id !== scope) as s}
            <option value={s.id}>{s.name}</option>
          {/each}
        </select>
      </div>
      <button class="btn primary" onclick={newRule}><Icon name="plus" size={16} /> {t("sched.addSlot")}</button>
    </div>

    <div class="week">
      <div class="hours small faint">
        <span></span>
        {#each ["00", "03", "06", "09", "12", "15", "18", "21", "24"] as h}<span>{h}</span>{/each}
      </div>
      {#each dayNames() as name, d}
        <div class="day-row">
          <span class="dname small" class:today={d === todayIndex()}>{name.slice(0, 3)}</span>
          <DayBar
            rules={scopeRules}
            day={d}
            color={store.serviceColor(scope)}
            now={d === todayIndex() ? minute : null}
            onpick={(r) => (editing = { rule: r, isNew: false })}
          />
        </div>
      {/each}
    </div>
    <p class="small muted note">
      {scope === "global" ? t("sched.outsideDefault") : t("sched.outsideModule")}
      <b>{fmtLimit(scopeDefault)}</b>.
      {#if scope !== "global"}{t("sched.moduleNote")}{/if}
    </p>
  </div>

  <div class="card">
    <div class="card-head">
      <h2>{t("sched.slotsOf", { name: store.serviceName(scope) })}</h2>
      <span class="small muted">{t("sched.total", { n: scopeRules.length })}</span>
    </div>
    {#if scopeRules.length === 0}
      <div class="empty">
        <Icon name="clock" size={28} stroke={1.5} />
        <p>{@html t("sched.empty")}</p>
        <button class="btn primary" onclick={newRule}><Icon name="plus" size={16} /> {t("sched.addSlot")}</button>
      </div>
    {:else}
      <div class="list">
        {#each scopeRules as r, i (r.id)}
          {@const conflicts = overlapping(r, cfg.rules)}
          <div class="rule" class:off={!r.enabled} animate:flip={{ duration: 300 }} in:fly={{ y: 10, duration: 250 }}>
            <Switch checked={r.enabled} onchange={(v) => toggle(r, v)} label={t("sched.toggle")} />
            <div class="time tabular">{minToHHMM(r.start)} – {minToHHMM(r.end)}</div>
            <div class="grow">
              <div class="days">
                {daysLabel(r.days)}{#if r.jitter && r.start !== r.end}{" · "}{t("sched.jitter", { n: r.jitter })}{/if}
              </div>
              {#if conflicts.length && r.enabled}
                <div class="small" style="color:var(--yellow)">{t("sched.overlap")}</div>
              {/if}
            </div>
            {#if activeRuleIds.has(r.id)}<span class="chip green"><i class="dot"></i>{t("sched.activeNow")}</span>{/if}
            <span class="limit tabular">
              {#if r.limitMax}<span class="chip" title={t("sched.randomHint")}>{t("sched.random")}</span>{/if}
              {fmtRuleLimit(r)}
            </span>
            <div class="actions">
              <button class="btn ghost sm" disabled={i === 0} onclick={() => move(r, -1)} title={t("sched.up")}>↑</button>
              <button class="btn ghost sm" disabled={i === scopeRules.length - 1} onclick={() => move(r, 1)} title={t("sched.down")}>↓</button>
              <button class="btn ghost sm" onclick={() => (editing = { rule: r, isNew: false })} title={t("common.edit")}><Icon name="edit" size={15} /></button>
            </div>
          </div>
        {/each}
      </div>
    {/if}
  </div>
</div>

{#if editing}
  <RuleEditor rule={editing.rule} isNew={editing.isNew} onclose={() => (editing = null)} />
{/if}

<style>
  .stack {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .tabs {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
  }
  .tab {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 6px 12px;
    border-radius: 999px;
    color: var(--muted);
    border: 1px solid transparent;
    font-weight: 500;
  }
  .tab:hover {
    color: var(--text);
    background: var(--panel-2);
  }
  .tab.on {
    color: var(--text);
    background: var(--panel-2);
    border-color: var(--border-2);
  }
  .more {
    padding: 5px 8px;
    font-size: 13px;
    border-radius: 999px;
    color: var(--muted);
  }
  .week {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .hours,
  .day-row {
    display: grid;
    grid-template-columns: 44px 1fr;
    align-items: center;
  }
  .hours {
    grid-template-columns: 44px repeat(8, 1fr) 0;
  }
  .hours span:not(:first-child) {
    transform: translateX(-50%);
    width: fit-content;
  }
  .dname {
    color: var(--muted);
  }
  .dname.today {
    color: var(--accent-2);
    font-weight: 600;
  }
  .note {
    margin-top: 14px;
  }
  .note b {
    color: var(--text);
    font-weight: 600;
  }
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 12px;
    padding: 26px 10px;
    text-align: center;
    color: var(--muted);
  }
  .list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .rule {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 12px 14px;
    background: var(--bg-2);
    border: 1px solid var(--border);
    border-radius: 12px;
    transition: opacity 0.2s, border-color 0.2s, transform 0.2s var(--ease-out);
  }
  .rule:hover {
    border-color: var(--border-2);
    transform: translateX(2px);
  }
  .rule.off {
    opacity: 0.5;
  }
  .time {
    font-size: 17px;
    font-weight: 600;
    min-width: 128px;
  }
  .days {
    color: var(--muted);
  }
  .limit {
    font-weight: 600;
    min-width: 92px;
    text-align: right;
  }
  .actions {
    display: flex;
    gap: 2px;
  }
</style>
