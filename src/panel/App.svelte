<script lang="ts">
  import { onMount } from "svelte";
  import type { Mode, ServerStatus, Settings, Snapshot, Style } from "../lib/types";
  import { api, onServerStatus, onSnapshot } from "./api";
  import NowPlayingCard from "./NowPlayingCard.svelte";
  import Monitor from "./Monitor.svelte";
  import ModeToggle from "./ModeToggle.svelte";
  import OffsetControls from "./OffsetControls.svelte";
  import ObsUrl from "./ObsUrl.svelte";
  import StyleEditor from "./StyleEditor.svelte";
  import SettingsView from "./SettingsView.svelte";
  import PortBanner from "./PortBanner.svelte";
  import SpotifySetup from "./SpotifySetup.svelte";

  let snapshot = $state<Snapshot | null>(null);
  let settings = $state<Settings | null>(null);
  let server = $state<ServerStatus | null>(null);
  let tab = $state<"live" | "settings">("live");
  let focusPort = $state(0);
  let editorMode = $state<Mode | null>(null);
  let actionError: string | null = $state(null);

  const port = $derived(settings?.port ?? 7878);
  let pendingMode = $state<Mode | null>(null);
  const mode: Mode = $derived(pendingMode ?? snapshot?.mode ?? settings?.mode ?? "focus");
  const styleMode = $derived(editorMode ?? mode);
  const artBase = $derived(`http://127.0.0.1:${port}`);

  let settingsFailed = $state(false);
  let loadStartup = $state(() => {});
  onMount(() => {
    // Register listeners first, then read current state: an event fired in between is never lost.
    const snapOff = onSnapshot((s) => (snapshot = s));
    const serverOff = onServerStatus((s) => (server = s));
    let attempt = 0;
    loadStartup = () => {
      const request = ++attempt;
      const current = () => request === attempt;
      const before = settings;
      settingsFailed = false;
      actionError = null;
      snapOff.then(async () => {
        const before = snapshot;
        const value = await api.getSnapshot();
        if (current() && snapshot === before) snapshot = value;
      }).catch((e) => {
        if (current()) actionError = `Could not load snapshot: ${String(e)}`;
      });
      serverOff.then(async () => {
        const before = server;
        const value = await api.serverStatus();
        if (current() && server === before) server = value;
      }).catch((e) => {
        if (current()) actionError = `Could not load server status: ${String(e)}`;
      });
      api.getSettings().then((s) => {
        if (current() && settings === before) settings = s;
      }).catch((e) => {
        if (current() && settings === before) {
          settingsFailed = true;
          actionError = `Could not load settings: ${String(e)}`;
        }
      });
    };
    loadStartup();
    return () => {
      attempt++;
      [snapOff, serverOff].forEach((p) => p.then((off) => off(), () => {}));
    };
  });

  // Writes send only the fields that changed: the backend also changes settings (hotkey,
  // tray, per-song nudges), and a full object from here would overwrite those changes.
  // Style and slider edits are debounced so dragging stays smooth.
  let pending: Partial<Settings> = {};
  let timer: ReturnType<typeof setTimeout> | undefined;
  let revision = 0;
  let tokenRequest = 0;
  let tokenApplied = 0;
  const edited: Partial<Record<keyof Settings, number>> = {};
  function edit(patch: Partial<Settings>) {
    if (!settings) return;
    settings = { ...settings, ...patch };
    for (const key of Object.keys(patch) as (keyof Settings)[]) edited[key] = ++revision;
  }
  function accept(saved: Settings, sent: number, tokenSent: number) {
    const local: Partial<Settings> = {};
    for (const key of Object.keys(edited) as (keyof Settings)[]) {
      if (edited[key]! > sent || key in pending) Object.assign(local, { [key]: settings![key] });
    }
    // Credentials stay confirmed, but older requests cannot restore a revoked token.
    if (tokenSent < tokenApplied) local.apiToken = settings!.apiToken;
    else tokenApplied = tokenSent;
    settings = { ...saved, ...local };
  }
  async function save(patch: Partial<Settings>): Promise<string | null> {
    if (!settings) return null;
    // Credentials must stay confirmed even if both saving and recovery fail.
    const optimistic = { ...patch };
    delete optimistic.apiToken;
    edit(optimistic);
    const sent = revision;
    const tokenSent = ++tokenRequest;
    try {
      accept(await api.updateSettings(patch), sent, tokenSent);
      return null;
    } catch (e) {
      let error = String(e);
      try {
        accept(await api.getSettings(), sent, tokenSent);
      } catch (reloadError) {
        error += ` (Could not reload settings: ${String(reloadError)})`;
      }
      return error;
    }
  }
  async function saveWithBanner(patch: Partial<Settings>) {
    actionError = null;
    actionError = await save(patch);
  }
  function saveSoon(patch: Partial<Settings>) {
    if (!settings) return;
    edit(patch);
    pending = { ...pending, ...patch };
    clearTimeout(timer);
    timer = setTimeout(() => {
      const p = pending;
      pending = {};
      saveWithBanner(p);
    }, 150);
  }

  async function setMode(m: Mode) {
    const old = mode;
    pendingMode = m;
    if (settings) settings = { ...settings, mode: m };
    actionError = null;
    const before = snapshot;
    try {
      await api.setMode(m);
      // The hub's new snapshot arrives separately; bridge the gap unless a newer one already landed.
      if (snapshot && snapshot === before) snapshot = { ...snapshot, mode: m };
    } catch (e) {
      if (settings && settings.mode === m) settings = { ...settings, mode: old };
      actionError = String(e);
    } finally {
      pendingMode = null;
    }
  }
  async function retryServer() {
    actionError = null;
    try {
      server = await api.restartServer();
    } catch (e) {
      actionError = String(e);
    }
  }
  function hideLyrics(hidden: boolean) {
    if (!settings || !snapshot?.trackKey) return Promise.resolve(null);
    const key = snapshot.trackKey;
    const others = settings.hiddenTracks.filter((k) => k !== key);
    return save({ hiddenTracks: hidden ? [...others, key] : others });
  }
  function setStyle(mode: Mode, s: Style) {
    if (!settings) return;
    saveSoon({ styles: { ...settings.styles, [mode]: s } });
  }
  let forgetIssued = 0;
  let forgetApplied = 0;
  async function forgetTrack(key: string) {
    const sent = revision;
    const tokenSent = ++tokenRequest;
    const request = ++forgetIssued;
    const saved = await api.forgetTrack(key);
    accept(saved, sent, tokenSent);
    if (request > forgetApplied) {
      forgetApplied = request;
      // Commands run serially: a later forget includes earlier removals.
      // Mark these fields edited again so older saves and refreshes cannot restore them.
      edit({ trackOffsetsMs: saved.trackOffsetsMs, hiddenTracks: saved.hiddenTracks });
    }
  }
  async function openSettings() {
    tab = "settings";
    const sent = revision;
    const tokenSent = ++tokenRequest;
    try {
      accept(await api.getSettings(), sent, tokenSent);
    } catch (e) {
      actionError = String(e);
    }
  }
  function fixPort() {
    openSettings();
    focusPort++;
  }
</script>

<div class="shell">
  <nav class="rail">
    <div class="brand">
      <span class="mark" aria-hidden="true"><span class="icon">graphic_eq</span></span>
      <span class="name">OpenMusix</span>
    </div>
    <button class="nav" class:active={tab === "live"} onclick={() => (tab = "live")}><span class="icon">sensors</span>Live</button>
    <button class="nav" class:active={tab === "settings"} onclick={openSettings}><span class="icon">settings</span>Settings</button>
    <div class="grow"></div>
    <p class="status">
      <span class="led" class:ok={server?.state === "running"}></span>
      {server?.state === "running" ? `Overlay live on :${server.port}` : "Overlay offline"}
    </p>
  </nav>

  <main>
    <PortBanner status={server} onFix={fixPort} onRetry={retryServer} />

    {#if actionError}<p class="hint err" role="alert">{actionError}</p>{/if}

    {#if !settings}
      {#if settingsFailed}
        <button class="btn" onclick={loadStartup}>Retry</button>
      {:else}
        <p class="hint">Loading…</p>
      {/if}
    {:else if tab === "live"}
      <div class="live">
        <div class="stage">
          <div class="cue">
            <NowPlayingCard {snapshot} {artBase} onHide={hideLyrics} />
            <div class="cue-actions">
              <ModeToggle {mode} hotkey={settings.hotkey} onChange={setMode} />
              <button
                class="btn"
                class:tally={settings.floatingWindow}
                aria-pressed={settings.floatingWindow}
                title="Always-on-top lyrics window you can drag anywhere"
                onclick={() => saveWithBanner({ floatingWindow: !settings!.floatingWindow })}
              >
                <span class="icon">picture_in_picture</span>
                {settings.floatingWindow ? "Hide read-along" : "Show read-along"}
              </button>
            </div>
          </div>
          <Monitor {snapshot} mode={styleMode} {artBase} />
          <ObsUrl {port} apiToken={settings.apiToken} onSave={save} />
        </div>
        <aside class="controls">
          <OffsetControls
            globalOffsetMs={settings.globalOffsetMs}
            trackOffsetMs={snapshot?.trackOffsetMs ?? 0}
            hasTrack={!!snapshot?.trackKey}
            onGlobal={(ms) => saveSoon({ globalOffsetMs: ms })}
          />
          <StyleEditor mode={styleMode} liveMode={mode} style={settings.styles[styleMode]} onModeChange={(m) => (editorMode = m)} onChange={(s) => setStyle(styleMode, s)} />
        </aside>
      </div>
    {:else}
      <SettingsView {settings} onSave={save} onForget={forgetTrack} {focusPort}>
        {#snippet spotify()}
          <SpotifySetup settings={settings!} onSave={save} />
        {/snippet}
      </SettingsView>
    {/if}
  </main>
</div>

<style>
  .shell {
    display: grid;
    grid-template-columns: 200px 1fr;
    height: 100vh;
  }
  .rail {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: var(--sp-4) var(--sp-3);
    box-shadow: inset -1px 0 0 var(--rule-soft);
  }
  .brand {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: 0 var(--sp-2) var(--sp-5);
  }
  .mark {
    width: 28px;
    height: 28px;
    border-radius: var(--r-sm);
    display: grid;
    place-items: center;
    background: var(--tally);
    color: var(--tally-ink);
  }
  .name {
    font-family: var(--font-display);
    font-weight: 600;
    font-size: 16px;
    letter-spacing: -0.01em;
  }
  .nav {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    min-height: 40px;
    padding: 0 var(--sp-3);
    border: 0;
    border-radius: var(--r-sm);
    background: transparent;
    color: var(--ink-3);
    font: 500 13px var(--font-ui);
    text-align: left;
    cursor: pointer;
    transition-property: background-color, color;
    transition-duration: 150ms;
  }
  .nav:hover {
    color: var(--ink-1);
  }
  .nav.active {
    background: var(--booth-raised);
    color: var(--ink-1);
    box-shadow: inset 0 0 0 1px var(--rule-soft);
  }
  .nav.active .icon {
    color: var(--tally);
  }
  .grow {
    flex: 1;
  }
  .status {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: 0 var(--sp-2);
    font-size: 12px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .led {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--onair);
  }
  .led.ok {
    background: var(--live);
  }
  main {
    overflow: auto;
    padding: var(--sp-5);
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
  }
  .live {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 320px;
    gap: var(--sp-5);
    align-items: start;
  }
  .stage {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    min-width: 0;
  }
  .cue {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-4);
    flex-wrap: wrap;
  }
  .cue-actions {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    flex-wrap: wrap;
  }
  .controls {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
  }
</style>
