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

<section class="card timing">
  <header>
    <h2>Timing</h2>
    <p class="hint">Positive values show lines earlier.</p>
  </header>

  <div class="row">
    <label for="global">All songs</label>
    <input
      id="global"
      type="range"
      min="-2000"
      max="2000"
      step="50"
      value={globalOffsetMs}
      style="--fill: {((globalOffsetMs + 2000) / 4000) * 100}%"
      aria-valuetext={fmt(globalOffsetMs)}
      oninput={(e) => onGlobal(Number((e.currentTarget as HTMLInputElement).value))}
      ondblclick={() => onGlobal(0)}
    />
    <output class="num">{fmt(globalOffsetMs)}</output>
    <button class="btn" aria-label="Reset all songs" disabled={globalOffsetMs === 0} onclick={() => onGlobal(0)}>Reset</button>
  </div>

  <div class="row track">
    <span class="label">This song</span>
    <output class="num">{fmt(trackOffsetMs)}</output>
  </div>
  <div class="nudges">
    <button class="btn" disabled={!hasTrack} onclick={() => nudge(-100)} aria-label="−100 ms">−100</button>
    <button class="btn" disabled={!hasTrack} onclick={() => nudge(-20)} aria-label="−20 ms">−20</button>
    <button class="btn" disabled={!hasTrack} onclick={() => nudge(20)} aria-label="+20 ms">+20</button>
    <button class="btn" disabled={!hasTrack} onclick={() => nudge(100)} aria-label="+100 ms">+100</button>
    <button class="btn reset" disabled={!hasTrack || trackOffsetMs === 0} onclick={() => timing("reset_track_offset")}>Reset</button>
  </div>
  {#if error}<p class="hint err" role="alert">{error}</p>{/if}
</section>

<style>
  .timing > header {
    margin-bottom: 6px;
  }
  .row {
    display: grid;
    grid-template-columns: 96px minmax(0, 1fr) 64px auto;
    align-items: center;
    gap: var(--sp-3);
    min-height: 30px;
    padding-bottom: 8px;
    box-shadow: inset 0 -1px 0 var(--rule);
  }
  .row output {
    text-align: right;
    color: var(--ink-1);
    font-size: 14px;
  }
  .row.track {
    grid-template-columns: 1fr auto;
    margin-top: 6px;
    padding-bottom: 0;
    box-shadow: none;
  }
  label,
  .label {
    color: var(--ink-1);
    font-size: 14px;
    font-weight: 500;
  }
  .nudges {
    display: grid;
    grid-template-columns: repeat(4, 1fr) auto;
    gap: var(--sp-3);
    margin-top: 6px;
  }
  .nudges .btn {
    min-height: 30px;
    font-size: 14px;
  }
  .reset {
    margin-left: var(--sp-3);
    padding: 0 var(--sp-4);
  }
  .err {
    margin-top: var(--sp-2);
    color: var(--onair-ink);
  }
</style>
