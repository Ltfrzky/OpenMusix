<script lang="ts">
  import type { Mode } from "../lib/types";

  let { mode, hotkey, onChange }: { mode: Mode; hotkey: string; onChange: (m: Mode) => void } = $props();
  const options: { id: Mode; label: string; icon: string }[] = [
    { id: "focus", label: "Focus", icon: "crop_free" },
    { id: "widget", label: "Widget", icon: "crop_landscape" },
  ];
  function move(e: KeyboardEvent, index: number) {
    const direction = e.key === "ArrowRight" || e.key === "ArrowDown" ? 1
      : e.key === "ArrowLeft" || e.key === "ArrowUp" ? -1 : 0;
    if (!direction) return;
    e.preventDefault();
    const next = (index + direction + options.length) % options.length;
    const button = e.currentTarget as HTMLButtonElement;
    (button.parentElement?.children[next] as HTMLButtonElement).focus();
    onChange(options[next].id);
  }
</script>

<div class="toggle-wrap">
  <div class="toggle" role="radiogroup" aria-label="Overlay layout">
    {#each options as o, i (o.id)}
      <button role="radio" aria-checked={mode === o.id} tabindex={mode === o.id ? 0 : -1} onkeydown={(e) => move(e, i)} class:active={mode === o.id} onclick={() => onChange(o.id)}>
        <span class="icon" aria-hidden="true">{o.icon}</span>{o.label}
      </button>
    {/each}
  </div>
  <span class="hint"><kbd>{hotkey}</kbd> switches live</span>
</div>

<style>
  .toggle-wrap {
    display: flex;
    align-items: center;
    gap: 24px;
  }
  .toggle {
    display: inline-flex;
    border-radius: var(--r-sm);
    background: rgba(255, 255, 255, 0.03);
    box-shadow: inset 0 0 0 1px var(--rule-strong);
  }
  button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 31px;
    min-width: 108px;
    justify-content: center;
    padding: 0 var(--sp-4);
    border: 0;
    border-radius: var(--r-sm);
    background: transparent;
    color: var(--ink-2);
    font: 500 13.5px var(--font-ui);
    cursor: pointer;
    transition-property: background-color, color, scale;
    transition-duration: 150ms;
    transition-timing-function: var(--ease);
  }
  button:hover {
    color: var(--ink-1);
  }
  button:active {
    scale: 0.96;
  }
  button.active {
    background: var(--tally);
    color: var(--tally-ink);
    font-weight: 600;
  }
  .hint {
    color: var(--ink-3);
    font-size: 13px;
  }
  kbd {
    font: inherit;
  }
</style>
