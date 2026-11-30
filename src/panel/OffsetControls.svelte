<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";

  let {
    globalOffsetMs,
    trackOffsetMs,
    hasTrack,
    onGlobal,
  }: { globalOffsetMs: number; trackOffsetMs: number; hasTrack: boolean; onGlobal: (ms: number) => void } = $props();

  const fmt = (ms: number) => `${ms > 0 ? "+" : ms < 0 ? "−" : "±"}${Math.abs(ms)} ms`;
  let error: string | null = $state(null);
  async function timing(command: string, args?: Record<string, number>) {
    error = null;
    try {
      await invoke(command, args);
    } catch (e) {
      error = String(e);
    }
  }
  const nudge = (d: number) => timing("nudge_track_offset", { deltaMs: d });
</script>

<section class="card">
  <header>
    <h2>Timing</h2>
    <p class="hint">Positive values show lines earlier.</p>
  </header>

  <div class="row">
    <label for="global">All songs</label>
    <div class="global-value">
      <output class="num">{fmt(globalOffsetMs)}</output>
      <button class="btn ghost" aria-label="Reset all songs" disabled={globalOffsetMs === 0} onclick={() => onGlobal(0)}>Reset</button>
    </div>
  </div>
  <input
    id="global"
    type="range"
    min="-2000"
    max="2000"
    step="50"
    value={globalOffsetMs}
    aria-valuetext={fmt(globalOffsetMs)}
    oninput={(e) => onGlobal(Number((e.currentTarget as HTMLInputElement).value))}
    ondblclick={() => onGlobal(0)}
  />

  <div class="row track">
    <span class="label">This song</span>
    <output class="num">{fmt(trackOffsetMs)}</output>
  </div>
  <div class="nudges">
    <button class="btn" disabled={!hasTrack} onclick={() => nudge(-100)} aria-label="−100 ms">−100</button>
    <button class="btn" disabled={!hasTrack} onclick={() => nudge(-20)} aria-label="−20 ms">−20</button>
    <button class="btn" disabled={!hasTrack} onclick={() => nudge(20)} aria-label="+20 ms">+20</button>
    <button class="btn" disabled={!hasTrack} onclick={() => nudge(100)} aria-label="+100 ms">+100</button>
    <button class="btn ghost" disabled={!hasTrack || trackOffsetMs === 0} onclick={() => timing("reset_track_offset")}>Reset</button>
  </div>
  {#if error}<p class="hint err" role="alert">{error}</p>{/if}
</section>

<style>
  .row {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    margin-bottom: var(--sp-2);
  }
  .global-value {
    display: flex;
    align-items: baseline;
    gap: var(--sp-2);
  }
  .row.track {
    margin-top: var(--sp-4);
  }
  label,
  .label {
    color: var(--ink-2);
    font-size: 13px;
  }
  .nudges {
    display: grid;
    grid-template-columns: repeat(4, 1fr) auto;
    gap: var(--sp-2);
  }
</style>
