<script lang="ts">
  import type { Settings } from "../lib/types";
  import { onDestroy, untrack, type Snippet } from "svelte";
  import { api } from "./api";
  import ApiAccess from "./ApiAccess.svelte";
  import SavedSongs from "./SavedSongs.svelte";
  import RomanizationSection from "./RomanizationSection.svelte";

  let {
    settings,
    onSave,
    focusPort = 0,
    onForget,
    spotify,
  }: { settings: Settings; onSave: (patch: Partial<Settings>) => Promise<string | null>; focusPort?: number; onForget?: (key: string) => Promise<unknown>; spotify?: Snippet } = $props();

  let portDraft = $state(0);
  let portInput: HTMLInputElement | undefined = $state();
  let portRevision = 0;
  let portDirty = false;
  let portNote: string | null = $state(null);
  let hotkeyError: string | null = $state(null);
  type HotkeyField = "hotkey" | "nudgeEarlierHotkey" | "nudgeLaterHotkey";
  const hotkeys: { field: HotkeyField; label: string }[] = [
    { field: "hotkey", label: "Switch-layout hotkey" },
    { field: "nudgeEarlierHotkey", label: "Nudge lyrics earlier (+100 ms)" },
    { field: "nudgeLaterHotkey", label: "Nudge lyrics later (−100 ms)" },
  ];
  let recording = $state<HotkeyField | null>(null);
  let toast: string | null = $state(null);
  let toastTimer: ReturnType<typeof setTimeout> | undefined;
  let actionRevision = 0;
  onDestroy(() => {
    clearTimeout(toastTimer);
    actionRevision++;
    portRevision++;
  });
  let saveError: string | null = $state(null);
  async function saveToggle(patch: Partial<Settings>) {
    saveError = await onSave(patch);
  }

  const savedPort = $derived(settings.port);
  $effect(() => {
    const saved = savedPort;
    untrack(() => { if (!portDirty) portDraft = saved; });
  });
  $effect(() => {
    if (focusPort && portInput) {
      portInput.focus();
      portInput.select();
    }
  });

  async function applyPort() {
    const p = Math.round(portDraft);
    if (!((p === 80 || p >= 1024) && p <= 65535)) {
      portNote = "Choose port 80, or a port between 1024 and 65535.";
      return;
    }
    if (p === settings.port) return;
    const revision = ++portRevision;
    const e = await onSave({ port: p });
    if (revision !== portRevision) return;
    if (!e) portDirty = false;
    portNote = e ?? `Now on ${p}. Update the URL in your OBS Browser Source and, if connected, the Spotify redirect URI.`;
  }

  function keyName(e: KeyboardEvent): string | null {
    if (/^Key[A-Z]$/.test(e.code)) return e.code.slice(3);
    if (/^Digit\d$/.test(e.code)) return e.code.slice(5);
    if (/^F\d{1,2}$/.test(e.code)) return e.code;
    if (["Space", "Home", "End", "PageUp", "PageDown", "Insert", "Delete"].includes(e.code)) return e.code;
    return null;
  }

  async function record(e: KeyboardEvent) {
    if (!recording) return;
    e.preventDefault();
    if (e.key === "Escape") {
      recording = null;
      return;
    }
    const key = keyName(e);
    if (!key) return; // still holding modifiers
    const mods = [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Super"].filter(Boolean);
    if (!mods.length) {
      hotkeyError = "Use at least one modifier (Ctrl, Alt, Shift).";
      return;
    }
    const field = recording;
    recording = null;
    hotkeyError = await onSave({ [field]: [...mods, key].join("+") });
  }

  async function run(fn: () => Promise<unknown>, done: string) {
    const revision = ++actionRevision;
    let message: string;
    try {
      await fn();
      message = done;
    } catch (e) {
      message = String(e);
    }
    if (revision !== actionRevision) return;
    clearTimeout(toastTimer);
    toast = message;
    toastTimer = setTimeout(() => (toast = null), 2000);
  }
</script>

<div class="settings">
  {#if saveError}<p class="hint err" role="alert">{saveError}</p>{/if}
  <section class="card">
    <header><h2>Overlay</h2></header>
    <div class="field">
      <label for="port">Local port</label>
      <div class="inline">
        <input id="port" type="number" min="1" max="65535" bind:value={portDraft} bind:this={portInput} oninput={() => { portDirty = true; portNote = null; portRevision++; }} onkeydown={(e) => e.key === "Enter" && applyPort()} />
        <button class="btn" onclick={applyPort} disabled={portDraft === settings.port}>Apply</button>
      </div>
      <p class="hint">{portNote ?? "OBS and the Spotify redirect use this port. Default 7878."}</p>
    </div>
    {#each hotkeys as h (h.field)}
      <div class="field">
        <span class="lbl">{h.label}</span>
        <div class="inline">
          <button class="btn recorder" class:recording={recording === h.field} aria-label={h.label} onclick={() => { recording = h.field; hotkeyError = null; }} onkeydown={record} onblur={() => (recording = null)}>
            {recording === h.field ? "Press a shortcut…" : settings[h.field] || "Not set"}
          </button>
          {#if h.field !== "hotkey"}
            <button class="btn" aria-label="Clear {h.label}" disabled={!settings[h.field]} onclick={async () => { hotkeyError = await onSave({ [h.field]: "" }); }}>Clear</button>
          {/if}
        </div>
      </div>
    {/each}
    <p class="hint">Nudge hotkeys are off by default. Choose shortcuts that your games and streaming tools don't use.</p>
    {#if hotkeyError}<p class="hint err" role="alert">{hotkeyError}</p>{/if}
    <label class="switch"><span>Hide the overlay when paused or nothing is playing</span><input type="checkbox" checked={settings.hideWhenIdle} onchange={(e) => saveToggle({ hideWhenIdle: e.currentTarget.checked })} /></label>
    <label class="switch"><span>Show plain lyrics when no synced version exists</span><input type="checkbox" checked={settings.showPlainLyrics} onchange={(e) => saveToggle({ showPlainLyrics: e.currentTarget.checked })} /></label>
  </section>

  <ApiAccess port={settings.port} token={settings.apiToken} {onSave} />

  <RomanizationSection {settings} {onSave} />

  <section class="card">
    <header><h2>App</h2></header>
    <label class="switch"><span>Start at login</span><input type="checkbox" checked={settings.startWithWindows} onchange={(e) => saveToggle({ startWithWindows: e.currentTarget.checked })} /></label>
    <label class="switch"><span>Closing the window keeps OpenMusix in the tray</span><input type="checkbox" checked={settings.minimizeToTray} onchange={(e) => saveToggle({ minimizeToTray: e.currentTarget.checked })} /></label>
  </section>

  <section class="card">
    <header>
      <h2>Lyrics</h2>
      <p class="hint">Lyrics come from LRCLIB. Drop your own files named <code>Artist - Title.lrc</code> in the lyrics folder to override them.</p>
    </header>
    <div class="actions">
      <button class="btn" onclick={() => run(api.openLyricsFolder, "Opened")}><span class="icon">folder_open</span>Open lyrics folder</button>
      <button class="btn" onclick={() => run(api.clearCache, "Cache cleared")}><span class="icon">delete_sweep</span>Clear lyrics cache</button>
      <span class="hint" role="status">{toast}</span>
    </div>
  </section>

  <SavedSongs {settings} {onForget} />

  {@render spotify?.()}
</div>

<style>
  .settings {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    max-width: 640px;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    margin-bottom: var(--sp-4);
  }
  label,
  .lbl,
  .switch span {
    color: var(--ink-2);
    font-size: 13px;
  }
  .inline {
    display: flex;
    gap: var(--sp-2);
  }
  .inline input {
    max-width: 140px;
    font-variant-numeric: tabular-nums;
  }
  .recorder {
    justify-content: flex-start;
    width: 220px;
    font-variant-numeric: tabular-nums;
  }
  .recorder.recording {
    box-shadow: inset 0 0 0 1.5px var(--tally);
    color: var(--tally);
  }
  .err {
    color: var(--onair);
  }
  .actions {
    display: flex;
    gap: var(--sp-2);
    align-items: center;
    flex-wrap: wrap;
  }
  code {
    color: var(--ink-2);
    font-size: 12px;
  }
</style>
