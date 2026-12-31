<script lang="ts">
  import { sanitizeCustomCss, MAX_CUSTOM_CSS_BYTES } from "../overlay/customCss";
  import { onMount } from "svelte";
  import type { Align, Background, Karaoke, Mode, Style, TextEffect } from "../lib/types";
  import { BUNDLED_FONTS, PRESETS } from "../lib/presets";
  import { api } from "./api";

  let { mode, liveMode, style, onModeChange, onChange }: { mode: Mode; liveMode: Mode; style: Style; onModeChange: (m: Mode) => void; onChange: (s: Style) => void } = $props();

  let systemFonts: string[] = $state([]);
  onMount(async () => {
    try {
      systemFonts = (await api.systemFonts()).filter((f) => !BUNDLED_FONTS.includes(f));
    } catch {
      systemFonts = [];
    }
  });

  const cssReport = $derived(sanitizeCustomCss(style.customCss ?? ""));
  const cssTooLarge = $derived(new TextEncoder().encode(style.customCss ?? "").length > MAX_CUSTOM_CSS_BYTES);
  const set = <K extends keyof Style>(k: K, v: Style[K]) => onChange({ ...style, [k]: v, preset: k === "preset" ? (v as string) : "custom" });
  const applyPreset = (id: keyof typeof PRESETS) => onChange({ ...PRESETS[id], customCss: style.customCss });
  const presetNames: Record<keyof typeof PRESETS, string> = { spotlight: "Spotlight", glass: "Glass card", neon: "Neon" };
  const effects: { id: TextEffect; label: string }[] = [
    { id: "none", label: "None" },
    { id: "shadow", label: "Shadow" },
    { id: "outline", label: "Outline" },
  ];
  const aligns: { id: Align; icon: string }[] = [
    { id: "left", icon: "format_align_left" },
    { id: "center", icon: "format_align_center" },
    { id: "right", icon: "format_align_right" },
  ];
  const backgrounds: { id: Background; label: string }[] = [
    { id: "transparent", label: "Transparent" },
    { id: "panel", label: "Panel" },
  ];
  const modes: Mode[] = ["focus", "widget"];
  function move(e: KeyboardEvent, index: number) {
    let next: number;
    switch (e.key) {
      case "ArrowRight": next = (index + 1) % modes.length; break;
      case "ArrowLeft": next = (index - 1 + modes.length) % modes.length; break;
      case "Home": next = 0; break;
      case "End": next = modes.length - 1; break;
      default: return;
    }
    e.preventDefault();
    const button = e.currentTarget as HTMLButtonElement;
    (button.parentElement?.children[next] as HTMLButtonElement).focus();
    onModeChange(modes[next]);
  }
</script>

<section class="card">
  <header>
    <div class="titlebar">
      <h2>Look · {mode === "focus" ? "Focus" : "Widget"}</h2>
      <div class="editing">
        <span class="caption" aria-hidden="true">Editing</span>
        <div class="seg mini" role="tablist" aria-label="Edit layout style">
          {#each modes as m, i}
            <button role="tab" aria-selected={mode === m} tabindex={mode === m ? 0 : -1} onkeydown={(e) => move(e, i)} class:active={mode === m} onclick={() => onModeChange(m)}>{#if liveMode === m}<span class="live-dot" title="Live layout" aria-hidden="true"></span>{/if}{m === "focus" ? "Focus" : "Widget"}</button>
          {/each}
        </div>
      </div>
    </div>
    <p class="hint">{mode === liveMode ? "Changes apply to the live overlay right away." : `Applies to ${mode === "focus" ? "Focus" : "Widget"} sources; the live layout is ${liveMode === "focus" ? "Focus" : "Widget"}.`}</p>
  </header>

  <div class="presets">
    {#each Object.keys(PRESETS) as id (id)}
      {@const p = PRESETS[id as keyof typeof PRESETS]}
      <button class="preset" class:active={style.preset === id} onclick={() => applyPreset(id as keyof typeof PRESETS)}>
        {presetNames[id as keyof typeof PRESETS]}
        <span class="swatch" aria-hidden="true" style="font-family: '{p.fontFamily} Variable'; color: {p.highlightColor}; text-shadow: {id === 'neon' ? '0 0 12px ' + p.highlightColor : 'none'}">Aa</span>
        {#if style.preset === id}<span class="check icon" aria-hidden="true">check</span>{/if}
      </button>
    {/each}
  </div>

  <div class="grid">
    <label class="field row wide">
      <span>Font</span>
      <select value={style.fontFamily} onchange={(e) => set("fontFamily", e.currentTarget.value)}>
        <optgroup label="Bundled">
          {#each BUNDLED_FONTS as f (f)}<option value={f}>{f}</option>{/each}
        </optgroup>
        {#if systemFonts.length}
          <optgroup label="Installed on this PC">
            {#each systemFonts as f (f)}<option value={f}>{f}</option>{/each}
          </optgroup>
        {/if}
      </select>
    </label>

    <label class="field slide wide">
      <span>Size</span>
      <input type="range" min="12" max="120" value={style.fontSizePx} style="--fill: {((style.fontSizePx - 12) / 108) * 100}%" oninput={(e) => set("fontSizePx", Number(e.currentTarget.value))} />
      <output class="num">{style.fontSizePx}px</output>
    </label>

    <label class="field slide wide">
      <span>Lines shown</span>
      <input type="range" min="1" max="9" value={style.lineCount} style="--fill: {((style.lineCount - 1) / 8) * 100}%" oninput={(e) => set("lineCount", Number(e.currentTarget.value))} />
      <output class="num">{style.lineCount}</output>
    </label>

    <div class="colors wide">
      <label class="color"><span class="well"><input type="color" value={style.highlightColor} oninput={(e) => set("highlightColor", e.currentTarget.value)} /><span class="paint" style="background: {style.highlightColor}"></span></span><span>Current line</span></label>
      <label class="color"><span class="well"><input type="color" value={style.textColor} oninput={(e) => set("textColor", e.currentTarget.value)} /><span class="paint" style="background: {style.textColor}"></span></span><span>Text</span></label>
      <label class="color"><span class="well"><input type="color" value={toHex(style.dimColor)} oninput={(e) => set("dimColor", withAlpha(e.currentTarget.value, alphaOf(style.dimColor, 0.45)))} /><span class="paint" style="background: {style.dimColor}"></span></span><span>Other lines</span></label>
    </div>

    <div class="field row wide">
      <span>Text effect</span>
      <div class="seg" role="group" aria-label="Text effect">
        {#each effects as e (e.id)}
          <button aria-pressed={style.effect === e.id} class:active={style.effect === e.id} onclick={() => set("effect", e.id)}>{e.label}</button>
        {/each}
      </div>
    </div>

    <div class="field">
      <span>Align</span>
      <div class="seg" role="group" aria-label="Align">
        {#each aligns as a (a.id)}
          <button aria-pressed={style.align === a.id} class:active={style.align === a.id} onclick={() => set("align", a.id)} aria-label="Align {a.id}"><span class="icon">{a.icon}</span></button>
        {/each}
      </div>
    </div>

    <div class="field">
      <span>Background</span>
      <div class="seg" role="group" aria-label="Background">
        {#each backgrounds as b (b.id)}
          <button aria-pressed={style.background === b.id} class:active={style.background === b.id} onclick={() => set("background", b.id)}>{b.label}</button>
        {/each}
      </div>
    </div>

    <label class="field wide">
      <span>Karaoke</span>
      <select aria-label="Karaoke" value={style.karaoke} onchange={(e) => set("karaoke", e.currentTarget.value as Karaoke)}>
        <option value="off">Off</option>
        <option value="words">Word timestamps</option>
        <option value="estimated">Estimated when untimed</option>
      </select>
      <span class="hint">Word timestamps come from Enhanced LRC files. Estimated fill spreads untimed words evenly.</span>
    </label>

    {#if mode === "widget"}
      <label class="switch wide">
        <span>Show album art</span>
        <input type="checkbox" checked={style.showArt} onchange={(e) => set("showArt", e.currentTarget.checked)} />
      </label>
    {/if}
    <div class="field wide">
      <label for="custom-css">Custom CSS</label>
      <textarea id="custom-css" aria-label="Custom CSS" rows="7" spellcheck="false"
        value={style.customCss} oninput={(e) => set("customCss", e.currentTarget.value)}></textarea>
      <span class="hint">Up to 32 KB per layout. Applies live to the preview and overlay.</span>
      {#if cssReport.imports || cssReport.urls}
        <span class="hint" role="status">Dropped {cssReport.imports} @import rule(s) and {cssReport.urls} disallowed resource value(s).</span>
      {/if}
      {#if cssTooLarge}<span class="hint err" role="alert">Custom CSS exceeds 32 KB and will not be applied or saved.</span>{/if}
      <button type="button" class="btn reset-css" onclick={() => set("customCss", "")} disabled={!style.customCss}>Reset CSS</button>
    </div>
  </div>
</section>

<script lang="ts" module>
  /** Best-effort conversion of `#rgb`, `#rrggbb`, `#rrggbbaa` or `rgba(r,g,b,a)` to `#rrggbb` for <input type=color>. */
  export function toHex(c: string): string {
    if (/^#[0-9a-f]{6}([0-9a-f]{2})?$/i.test(c)) return c.slice(0, 7);
    if (/^#[0-9a-f]{3}$/i.test(c)) return "#" + [...c.slice(1)].map((x) => x + x).join("");
    const m = c.match(/rgba?\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)/i);
    if (!m) return "#ffffff";
    return "#" + m.slice(1, 4).map((n) => Number(n).toString(16).padStart(2, "0")).join("");
  }
  /** Read explicit alpha, using the fallback only for colours without alpha. */
  export function alphaOf(c: string, fallback = 1): number {
    if (/^#[0-9a-f]{8}$/i.test(c)) return parseInt(c.slice(7), 16) / 255;
    const m = c.match(/^rgba\(\s*\d+\s*,\s*\d+\s*,\s*\d+\s*,\s*(\d*\.?\d+)\s*\)$/i);
    return m ? Number(m[1]) : fallback;
  }
  export function withAlpha(hex: string, a: number): string {
    const n = parseInt(hex.slice(1), 16);
    return `rgba(${(n >> 16) & 255},${(n >> 8) & 255},${n & 255},${a})`;
  }
</script>

<style>
  .titlebar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
  }
  .presets {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: var(--sp-2);
    margin-bottom: var(--sp-4);
  }
  .preset {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    min-height: 68px;
    padding: var(--sp-2);
    border: 0;
    border-radius: var(--r-sm);
    background: var(--booth-high);
    box-shadow: inset 0 0 0 1px var(--rule-strong);
    color: var(--ink-1);
    font: 600 13.5px var(--font-ui);
    cursor: pointer;
    transition-property: box-shadow, scale, background-color;
    transition-duration: 150ms;
  }
  .preset:active {
    scale: 0.96;
  }
  .preset.active {
    background: rgba(235, 103, 99, 0.12);
    box-shadow: inset 0 0 0 1.5px var(--tally);
  }
  .check {
    position: absolute;
    top: 5px;
    right: 5px;
    width: 18px;
    height: 18px;
    display: grid;
    place-items: center;
    border-radius: 50%;
    background: var(--tally);
    color: var(--tally-ink);
    font-size: 14px;
    font-variation-settings: "FILL" 0, "wght" 700, "opsz" 20;
  }
  .swatch {
    font-size: 26px;
    line-height: 1.15;
    font-weight: 600;
  }
  .grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 14px var(--sp-3);
  }
  textarea {
    width: 100%;
    box-sizing: border-box;
    resize: vertical;
    padding: var(--sp-2) var(--sp-3);
    border: 0;
    border-radius: var(--r-sm);
    background: rgba(0, 0, 0, 0.18);
    box-shadow: inset 0 0 0 1px var(--rule-field);
    color: var(--ink-1);
    font: 12px/1.5 ui-monospace, "Cascadia Code", Consolas, monospace;
  }
  .wide {
    grid-column: 1 / -1;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .field > span:not(.err),
  .field > label {
    color: var(--ink-1);
    font-size: 14px;
    font-weight: 500;
  }
  .field.row {
    display: grid;
    grid-template-columns: 116px minmax(0, 1fr);
    align-items: center;
    gap: var(--sp-3);
  }
  .field.slide {
    display: grid;
    grid-template-columns: 116px minmax(0, 1fr) 52px;
    align-items: center;
    gap: var(--sp-3);
  }
  .field.slide output {
    text-align: right;
    font-size: 14px;
  }
  .field > .hint:not(.err) {
    color: var(--ink-3);
    font-size: 12.5px;
    font-weight: 400;
  }
  .colors {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: var(--sp-2);
    margin-top: 4px;
  }
  .color {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    font-size: 13.5px;
    color: var(--ink-2);
    cursor: pointer;
  }
  .editing {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }
  .caption {
    color: var(--ink-3);
    font-size: 12px;
  }
  .live-dot {
    width: 6px;
    height: 6px;
    margin-right: 5px;
    border-radius: 50%;
    background: var(--live);
  }
  .seg.mini button {
    display: inline-flex;
    align-items: center;
  }
  /* The native picker shows only opaque hex; paint the real (possibly translucent) colour on top. */
  .well {
    position: relative;
    display: inline-grid;
    flex: none;
    width: 25px;
    height: 25px;
    border-radius: 6px;
    background: var(--booth-raised);
  }
  .paint {
    position: absolute;
    inset: 0;
    border-radius: 6px;
    box-shadow: inset 0 0 0 1px var(--rule-field);
    pointer-events: none;
  }
  /* The picker stays clickable and focusable but invisible, so the paint shows the true colour. */
  .well input[type="color"] {
    opacity: 0;
  }
  .well:has(input:focus-visible) {
    outline: 2px solid var(--tally);
    outline-offset: 2px;
  }
  .color input[type="color"] {
    width: 25px;
    height: 25px;
    border-radius: 6px;
    overflow: hidden;
    box-shadow: inset 0 0 0 1px var(--rule-strong);
  }
  .color input[type="color"]::-webkit-color-swatch-wrapper {
    padding: 0;
  }
  .color input[type="color"]::-webkit-color-swatch {
    border: 0;
    border-radius: 6px;
  }
  .seg {
    display: flex;
    border-radius: var(--r-sm);
    background: rgba(255, 255, 255, 0.03);
    box-shadow: inset 0 0 0 1px var(--rule-strong);
  }
  .seg button {
    flex: 1;
    min-height: 32px;
    border: 0;
    border-radius: var(--r-sm);
    background: transparent;
    color: var(--ink-2);
    font: 500 13px var(--font-ui);
    cursor: pointer;
    display: grid;
    place-items: center;
    transition-property: background-color, color;
    transition-duration: 150ms;
  }
  .seg button.active {
    background: rgba(235, 103, 99, 0.2);
    color: var(--ink-1);
    box-shadow: inset 0 0 0 1px var(--tally);
  }
  .seg.mini button {
    min-height: 26px;
    padding: 0 10px;
    font-size: 12px;
  }
  .switch span {
    color: var(--ink-1);
    font-size: 14px;
    font-weight: 500;
  }
  .reset-css {
    align-self: flex-start;
  }
</style>
