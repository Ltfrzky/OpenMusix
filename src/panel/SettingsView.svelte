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
  let portError: string | null = $state(null);
  let portSuccess: string | null = $state(null);
  let hotkeyError: string | null = $state(null);
  type HotkeyField = "hotkey" | "nudgeEarlierHotkey" | "nudgeLaterHotkey" | "hideLyricsHotkey";
  const hotkeys: { field: HotkeyField; label: string }[] = [
    { field: "hotkey", label: "Switch-layout hotkey" },
    { field: "nudgeEarlierHotkey", label: "Nudge lyrics earlier (+100 ms)" },
    { field: "nudgeLaterHotkey", label: "Nudge lyrics later (−100 ms)" },
    { field: "hideLyricsHotkey", label: "Hide / show lyrics for this song" },
  ];
  let recording = $state<HotkeyField | null>(null);
  let toast: string | null = $state(null);
  let actionError: string | null = $state(null);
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
      portSuccess = null;
      portError = "Choose port 80, or a port between 1024 and 65535.";
      return;
    }
    if (p === settings.port) return;
    portInput?.focus();
    const revision = ++portRevision;
    portError = null;
    portSuccess = null;
    const e = await onSave({ port: p });
    if (revision !== portRevision) return;
    if (!e) portDirty = false;
    portError = e;
    portSuccess = e ? null : `Now on ${p}. Update the URL in your OBS Browser Source and, if connected, the Spotify redirect URI.`;
  }

  function keyName(e: KeyboardEvent): string | null {
    if (/^Key[A-Z]$/.test(e.code)) return e.code.slice(3);
    if (/^Digit\d$/.test(e.code)) return e.code.slice(5);
    if (/^(F\d{1,2}|Arrow(Up|Down|Left|Right)|Numpad\d)$/.test(e.code)) return e.code;
    if (["Space", "Home", "End", "PageUp", "PageDown", "Insert", "Delete"].includes(e.code)) return e.code;
    return null;
  }

  async function record(e: KeyboardEvent) {
    if (!recording) return;
    // Plain Tab must still leave the recorder, so keyboard users are never trapped.
    if (e.key === "Tab" && !e.ctrlKey && !e.altKey && !e.metaKey) {
      recording = null;
      return;
    }
    e.preventDefault();
    if (e.key === "Escape") {
      recording = null;
      return;
    }
    if (["Control", "Alt", "AltGraph", "Shift", "Meta"].includes(e.key)) return; // still holding modifiers
    const key = keyName(e);
    if (!key) {
      hotkeyError = "That key isn't supported. Use a letter, number, F-key, arrow, numpad number, Space, Home, End, Page Up, Page Down, Insert or Delete.";
      return;
    }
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
    actionError = null;
    let failed = false;
    let message: string;
    try {
      await fn();
      message = done;
    } catch (e) {
      message = String(e);
      failed = true;
    }
    if (revision !== actionRevision) return;
    clearTimeout(toastTimer);
    actionError = failed ? message : null;
    toast = failed ? null : message;
    if (!failed) toastTimer = setTimeout(() => (toast = null), 2000);
  }
</script>

<div class="settings">
  {#if saveError}<p class="hint err" role="alert">{saveError}</p>{/if}
  <div class="col">
  <section class="card">
    <header><h2>Overlay</h2></header>
    <div class="field">
      <label for="port">Local port</label>
      <div class="inline port">
        <input id="port" type="number" min="1" max="65535" bind:value={portDraft} bind:this={portInput} aria-invalid={portError ? "true" : undefined} aria-describedby={portError ? "port-error" : undefined} oninput={() => { portDirty = true; portError = null; portSuccess = null; portRevision++; }} onkeydown={(e) => e.key === "Enter" && applyPort()} />
        <button class="btn" onclick={applyPort} disabled={portDraft === settings.port}>Apply</button>
      </div>
      <div class="hint">
        <span role="status">{portSuccess ?? ""}</span>
        {#if portError}
          <p id="port-error" class="hint err" role="alert">{portError}</p>
        {:else if !portSuccess}
          <p class="hint">OBS and the Spotify redirect use this port. Default 7878.</p>
        {/if}
      </div>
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
    <p class="hint">Nudge and hide hotkeys are off by default. Choose shortcuts that your games and streaming tools don't use.</p>
    {#if hotkeyError}<p class="hint err" role="alert">{hotkeyError}</p>{/if}
    <label class="switch"><span>Hide the overlay when paused or nothing is playing</span><input type="checkbox" checked={settings.hideWhenIdle} onchange={(e) => saveToggle({ hideWhenIdle: e.currentTarget.checked })} /></label>
    <label class="switch"><span>Show plain lyrics when no synced version exists</span><input type="checkbox" checked={settings.showPlainLyrics} onchange={(e) => saveToggle({ showPlainLyrics: e.currentTarget.checked })} /></label>
  </section>

  <ApiAccess port={settings.port} token={settings.apiToken} {onSave} />

  <RomanizationSection {settings} {onSave} />

  <SavedSongs {settings} {onForget} />
  </div>

  <div class="col">
  {@render spotify?.()}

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
      <button class="btn" onclick={() => run(api.openLyricsFolder, "Opened")}><span class="icon" aria-hidden="true">folder_open</span>Open lyrics folder</button>
      <button class="btn" onclick={() => run(api.clearCache, "Cache cleared")}><span class="icon" aria-hidden="true">delete</span>Clear lyrics cache</button>
      <span class="hint" role="status">{toast}</span>
      {#if actionError}<span class="hint err" role="alert">{actionError}</span>{/if}
    </div>
  </section>

  </div>
</div>

<style>
  .settings {
    display: grid;
    grid-template-columns: minmax(0, 0.96fr) minmax(0, 1.04fr);
    gap: var(--sp-3);
    align-items: start;
    padding-top: 4px;
  }
  @media (max-width: 860px) {
    .settings {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  .settings > .err {
    grid-column: 1 / -1;
  }
  .col {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  .settings :global(.card) {
    padding: 16px 20px 20px;
  }
  .settings :global(.card > header h2),
  .settings :global(.card > header .title h2) {
    font-size: 26px;
  }
  .field {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
    gap: var(--sp-2) var(--sp-3);
    margin-bottom: var(--sp-4);
  }
  .field > .hint {
    grid-column: 1 / -1;
    margin-top: -2px;
  }
  label,
  .lbl,
  .switch span {
    color: var(--ink-1);
    font-size: 15px;
    font-weight: 500;
  }
  .inline {
    display: flex;
    gap: var(--sp-3);
  }
  .inline input {
    width: 124px;
    font-variant-numeric: tabular-nums;
  }
  .recorder {
    justify-content: flex-start;
    min-width: 124px;
    background: rgba(0, 0, 0, 0.18);
    box-shadow: inset 0 0 0 1px var(--rule-field);
    font-variant-numeric: tabular-nums;
    font-size: 14px;
  }
  .inline:not(:has(.recorder + .btn)) .recorder {
    min-width: 200px;
  }
  .card {
    container-type: inline-size;
  }
  /* Narrow cards stack the label above its controls instead of squeezing it. */
  @container (max-width: 440px) {
    .field {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  .recorder.recording {
    box-shadow: inset 0 0 0 1.5px var(--tally);
    color: var(--tally-bright);
  }
  .inline .btn:not(.recorder) {
    min-width: 64px;
  }
  .actions {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--sp-3);
    align-items: center;
  }
  .actions .btn {
    min-height: 37px;
    font-size: 14px;
  }
  .actions [role="status"]:empty {
    display: none;
  }
  .actions [role="status"],
  .actions [role="alert"] {
    grid-column: 1 / -1;
  }
  code {
    color: var(--ink-2);
    font-size: 12px;
  }
</style>
