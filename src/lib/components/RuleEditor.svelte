<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import type { Rule } from "$lib/api";
  import { dayShort, fromMB, hhmmToMin, minToHHMM, toMB } from "$lib/format";
  import { overlapping } from "$lib/schedule";
  import { store } from "$lib/store.svelte";
  import Icon from "./Icon.svelte";
  import LimitPicker from "./LimitPicker.svelte";
  import Switch from "./Switch.svelte";

  let { rule, isNew, onclose }: { rule: Rule; isNew: boolean; onclose: () => void } = $props();

  // Copia inicial a propósito: se edita un borrador y sólo se guarda al pulsar Guardar.
  // svelte-ignore state_referenced_locally
  let draft = $state<Rule>({
    limitMax: null,
    jitter: 0,
    ...(structuredClone($state.snapshot(rule)) as Rule),
  });
  let random = $derived(draft.limit !== null && draft.limitMax != null);
  let badRange = $derived(random && draft.limitMax! <= draft.limit!);

  function setRandom(on: boolean) {
    if (on) {
      const min = draft.limit ?? 1_500_000;
      draft.limit = min;
      draft.limitMax = Math.round((min * 4) / 3 / 10_000) * 10_000;
    } else {
      draft.limitMax = null;
    }
  }
  const mbValue = (v: number | null | undefined) => (v == null ? "" : Number(toMB(v).toFixed(2)));
  const readMB = (e: Event) => fromMB(Math.max(0.01, Number((e.currentTarget as HTMLInputElement).value) || 0.01));
  const readInt = (e: Event, min: number, max: number) =>
    Math.min(max, Math.max(min, Math.round(Number((e.currentTarget as HTMLInputElement).value) || 0)));
  let conflicts = $derived(overlapping(draft, store.config?.rules ?? []));
  let noDays = $derived(!draft.days.some(Boolean));

  const quick = (days: boolean[]) => (draft.days = days);

  function save() {
    store.update((c) => {
      const i = c.rules.findIndex((r) => r.id === draft.id);
      const copy = $state.snapshot(draft) as Rule;
      if (i >= 0) c.rules[i] = copy;
      else c.rules.push(copy);
    }, 0);
    onclose();
  }

  function remove() {
    store.update((c) => (c.rules = c.rules.filter((r) => r.id !== draft.id)), 0);
    onclose();
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && onclose()} />

<div class="backdrop" role="presentation" onclick={(e) => e.target === e.currentTarget && onclose()}>
  <div class="modal" role="dialog" aria-modal="true">
    <div class="head">
      <h2>{isNew ? t("rule.new") : t("rule.edit")}</h2>
      <button class="btn ghost sm" onclick={onclose} aria-label={t("common.close")}><Icon name="x" /></button>
    </div>

    <label class="field">
      <span>{t("rule.appliesTo")}</span>
      <select bind:value={draft.scope}>
        <option value="global">{t("common.all")}</option>
        {#each store.config?.services ?? [] as s}
          <option value={s.id}>{t("rule.only", { name: s.name })}</option>
        {/each}
      </select>
    </label>

    <div class="field">
      <span>{t("rule.days")}</span>
      <div class="days">
        {#each dayShort() as d, i}
          <button class="day" class:on={draft.days[i]} onclick={() => (draft.days[i] = !draft.days[i])}>{d}</button>
        {/each}
        <span class="sep"></span>
        <button class="btn ghost sm" onclick={() => quick([true, true, true, true, true, true, true])}>{t("rule.all")}</button>
        <button class="btn ghost sm" onclick={() => quick([true, true, true, true, true, false, false])}>{t("rule.weekdays")}</button>
        <button class="btn ghost sm" onclick={() => quick([false, false, false, false, false, true, true])}>{t("rule.weekend")}</button>
      </div>
    </div>

    <div class="field">
      <span>{t("rule.time")}</span>
      <div class="row">
        <label class="time">{t("rule.from")} <input type="time" value={minToHHMM(draft.start)} onchange={(e) => (draft.start = hhmmToMin(e.currentTarget.value))} /></label>
        <label class="time">{t("rule.to")} <input type="time" value={minToHHMM(draft.end)} onchange={(e) => (draft.end = hhmmToMin(e.currentTarget.value))} /></label>
        {#if draft.end <= draft.start}
          <span class="chip">{draft.end === draft.start ? t("rule.fullDay") : t("rule.nextDay")}</span>
        {/if}
      </div>
    </div>

    <div class="field">
      <span>{t("rule.maxSpeed")}</span>
      <div class="toggle">
        <Switch checked={random} onchange={setRandom} label={t("rule.random")} />
        <div>
          <b>{t("rule.random")}</b>
          <div class="small muted">{t("rule.randomDesc")}</div>
        </div>
      </div>
      {#if random}
        <div class="row wrap">
          <label class="time">
            {t("rule.between")}
            <input class="num" type="number" min="0.01" step="0.1" value={mbValue(draft.limit)} onchange={(e) => (draft.limit = readMB(e))} />
            {t("rule.and")}
            <input class="num" type="number" min="0.01" step="0.1" value={mbValue(draft.limitMax)} onchange={(e) => (draft.limitMax = readMB(e))} />
            MB/s
          </label>
        </div>
        {#if badRange}<div class="small" style="color:var(--yellow)">{t("rule.badRange")}</div>{/if}
      {:else}
        <LimitPicker value={draft.limit} onchange={(v) => (draft.limit = v)} compact />
      {/if}
    </div>

    {#if draft.start !== draft.end}
    <div class="field">
      <span>{t("rule.jitter")}</span>
      <label class="time">
        ±
        <input class="num" type="number" min="0" max="180" step="5" value={draft.jitter} onchange={(e) => (draft.jitter = readInt(e, 0, 180))} />
        {t("rule.minutes")}
      </label>
      <div class="small muted">{t("rule.jitterDesc")}</div>
    </div>
    {/if}

    {#if conflicts.length}
      <div class="warn">
        <Icon name="alert" size={16} />
        <span>
          {t(conflicts.length === 1 ? "rule.overlap1" : "rule.overlapN", {
            n: conflicts.length,
            list: conflicts.map((c) => `${minToHHMM(c.start)}–${minToHHMM(c.end)}`).join(", "),
          })}
        </span>
      </div>
    {/if}

    <div class="foot">
      {#if !isNew}
        <button class="btn danger" onclick={remove}><Icon name="trash" size={16} /> {t("common.delete")}</button>
      {/if}
      <span class="grow"></span>
      <button class="btn" onclick={onclose}>{t("common.cancel")}</button>
      <button class="btn primary" onclick={save} disabled={noDays || badRange}>
        <Icon name="check" size={16} /> {isNew ? t("common.add") : t("common.save")}
      </button>
    </div>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: rgba(5, 5, 8, 0.62);
    backdrop-filter: blur(3px);
    display: grid;
    place-items: center;
    z-index: 50;
    animation: fade 0.15s ease;
  }
  .modal {
    width: min(600px, calc(100vw - 40px));
    max-height: calc(100vh - 40px);
    overflow: auto;
    background: var(--panel);
    border: 1px solid var(--border-2);
    border-radius: 16px;
    padding: 20px 22px;
    display: flex;
    flex-direction: column;
    gap: 18px;
    box-shadow: 0 24px 60px rgba(0, 0, 0, 0.5);
    animation: pop 0.18s ease;
  }
  .head,
  .foot {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .head {
    justify-content: space-between;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .field > span {
    font-size: 12px;
    font-weight: 600;
    color: var(--muted);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }
  .days {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
  .day {
    width: 36px;
    height: 36px;
    border-radius: 10px;
    background: var(--bg-2);
    border: 1px solid var(--border-2);
    font-weight: 600;
    color: var(--muted);
    transition: all 0.15s;
  }
  .day.on {
    background: var(--accent);
    border-color: var(--accent);
    color: #1a0d03;
  }
  .sep {
    width: 8px;
  }
  .time {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--muted);
  }
  .toggle {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .wrap {
    flex-wrap: wrap;
    gap: 10px 20px;
  }
  .num {
    width: 76px;
  }
  .warn {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    padding: 10px 12px;
    border-radius: 10px;
    background: var(--yellow-soft);
    color: var(--yellow);
    font-size: 13px;
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
  @keyframes pop {
    from {
      transform: translateY(8px) scale(0.98);
      opacity: 0;
    }
  }
</style>
