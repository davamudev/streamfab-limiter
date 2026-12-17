<script lang="ts">
  let {
    checked,
    onchange,
    label = "",
    size = "md",
  }: { checked: boolean; onchange: (v: boolean) => void; label?: string; size?: "md" | "lg" } = $props();
</script>

<button
  class="switch {size}"
  class:on={checked}
  role="switch"
  aria-checked={checked}
  aria-label={label}
  onclick={() => onchange(!checked)}
>
  <span class="knob"></span>
</button>

<style>
  .switch {
    position: relative;
    width: 38px;
    height: 22px;
    border-radius: 999px;
    background: #33333c;
    transition: background 0.18s;
    flex: none;
  }
  .switch.lg {
    width: 48px;
    height: 27px;
  }
  .knob {
    position: absolute;
    top: 3px;
    left: 3px;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: #d6d6de;
    transition: transform 0.32s cubic-bezier(0.34, 1.56, 0.64, 1), background 0.18s, width 0.18s;
  }
  .lg .knob {
    width: 21px;
    height: 21px;
  }
  .switch:active .knob {
    width: 21px;
  }
  .lg:active .knob {
    width: 26px;
  }
  .on {
    background: var(--accent);
    box-shadow: 0 0 12px rgba(255, 122, 26, 0.35);
  }
  .on:active .knob {
    transform: translateX(11px);
  }
  .lg.on:active .knob {
    transform: translateX(16px);
  }
  .on .knob {
    transform: translateX(16px);
    background: #fff;
  }
  .lg.on .knob {
    transform: translateX(21px);
  }
</style>
