<script lang="ts">
  import { onMount } from "svelte";
  import type { Mode, ServerStatus, Settings, Snapshot, Style } from "../lib/types";
  import { api, onHiddenTracks, onServerStatus, onSnapshot } from "./api";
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
    // Retain events even during loading, and distinguish them from local Forget reply edits.
    const hiddenOff = onHiddenTracks((hiddenTracks) => {
      latestHiddenTracks = hiddenTracks;
      hiddenEventRevision = ++revision;
      edited.hiddenTracks = hiddenEventRevision;
      if (settings) settings = { ...settings, hiddenTracks };
    });
    let attempt = 0;
    loadStartup = () => {
      const request = ++attempt;
      const current = () => request === attempt;
      const before = settings;
      const sent = revision;
      const tokenSent = ++tokenRequest;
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
      hiddenOff.then(() => api.getSettings()).then((s) => {
        if (current() && settings === before) accept(s, sent, tokenSent);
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
      [snapOff, serverOff, hiddenOff].forEach((p) => p.then((off) => off(), () => {}));
    };
  });

  // Writes send only the fields that changed: the backend also changes settings (hotkey,
  // tray, per-song nudges), and a full object from here would overwrite those changes.
  // Style and slider edits are debounced so dragging stays smooth.
  let pending: Partial<Settings> = {};
  let timer: ReturnType<typeof setTimeout> | undefined;
  let revision = 0;
  let hiddenEventRevision = 0;
  let latestHiddenTracks: string[] | null = null;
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
    if (settings) {
      for (const key of Object.keys(edited) as (keyof Settings)[]) {
        if (edited[key]! > sent || key in pending) Object.assign(local, { [key]: settings[key] });
      }
    } else if (latestHiddenTracks !== null) {
      local.hiddenTracks = latestHiddenTracks;
    }
    // Credentials stay confirmed, but older requests cannot restore a revoked token.
    if (tokenSent < tokenApplied && settings) local.apiToken = settings.apiToken;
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
  async function hideLyrics(hidden: boolean) {
    if (!snapshot?.trackKey) return null;
    try {
      await api.setTrackHidden(snapshot.trackKey, hidden);
      return null;
    } catch (e) {
      return String(e);
    }
  }
  function setStyle(mode: Mode, s: Style) {
    if (!settings) return;
    saveSoon({ styles: { ...settings.styles, [mode]: s } });
  }
  let forgetIssued = 0;
  let forgetApplied = 0;
  async function forgetTrack(key: string) {
    const sent = revision;
    const hiddenSent = hiddenEventRevision;
    const tokenSent = ++tokenRequest;
    const request = ++forgetIssued;
    const saved = await api.forgetTrack(key);
    accept(saved, sent, tokenSent);
    if (request > forgetApplied) {
      forgetApplied = request;
      // Commands run serially: a later forget includes earlier removals.
      // Mark these fields edited again so older saves and refreshes cannot restore them.
      edit({
        trackOffsetsMs: saved.trackOffsetsMs,
        ...(hiddenEventRevision === hiddenSent ? { hiddenTracks: saved.hiddenTracks } : {}),
      });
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
  <nav class="rail" aria-label="Main">
    <span class="mark" aria-hidden="true"><span class="icon">graphic_eq</span></span>
    <button class="nav" class:active={tab === "live"} aria-current={tab === "live" ? "page" : undefined} onclick={() => (tab = "live")}><span class="icon" aria-hidden="true">sensors</span>Live</button>
    <button class="nav" class:active={tab === "settings"} aria-current={tab === "settings" ? "page" : undefined} onclick={openSettings}><span class="icon" aria-hidden="true">settings</span>Settings</button>
    <div class="grow"></div>
    <span class="led" class:ok={server?.state === "running"} aria-hidden="true"></span>
  </nav>

  <main>
    <header class="topbar">
      <span class="name">OpenMusix</span>
      <p class="status">
        <span class="led" class:ok={server?.state === "running"}></span>
        {server?.state === "running" ? `Overlay live on :${server.port}` : "Overlay offline"}
      </p>
    </header>

    <PortBanner status={server} onFix={fixPort} onRetry={retryServer} />

    {#if actionError}<p class="hint err" role="alert">{actionError}</p>{/if}

    {#if !settings}
      {#if settingsFailed}
        <button class="btn" onclick={loadStartup}>Retry</button>
      {:else}
        <p class="hint">Loading…</p>
      {/if}
    {:else if tab === "live"}
      <NowPlayingCard {snapshot} {artBase} onHide={hideLyrics} />
      <div class="live">
        <div class="stage">
          <section class="card program">
            <div class="cue">
              <ModeToggle {mode} hotkey={settings.hotkey} onChange={setMode} />
              <button
                class="btn"
                class:tally={settings.floatingWindow}
                aria-pressed={settings.floatingWindow}
                title="Always-on-top lyrics window you can drag anywhere"
                onclick={() => saveWithBanner({ floatingWindow: !settings!.floatingWindow })}
              >
                <span class="icon" aria-hidden="true">{settings.floatingWindow ? "stop" : "play_arrow"}</span>
                {settings.floatingWindow ? "Hide read-along" : "Show read-along"}
              </button>
            </div>
            <Monitor {snapshot} mode={styleMode} {artBase} />
          </section>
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
    grid-template-columns: 65px 1fr;
    height: 100vh;
  }
  .rail {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 18px 0 26px;
    background: var(--rail);
    box-shadow: inset -1px 0 0 var(--rule-soft);
  }
  .mark {
    display: grid;
    place-items: center;
    height: 36px;
    margin-bottom: 20px;
    color: var(--tally-bright);
  }
  .mark .icon {
    font-size: 30px;
    font-variation-settings: "FILL" 0, "wght" 500, "opsz" 40;
  }
  .nav {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    width: 54px;
    height: 62px;
    border: 0;
    border-radius: var(--r-md);
    background: transparent;
    color: var(--ink-2);
    font: 500 11px var(--font-ui);
    cursor: pointer;
    transition-property: background-color, color;
    transition-duration: 150ms;
  }
  .nav .icon {
    font-size: 22px;
  }
  .nav:hover {
    color: var(--ink-1);
  }
  .nav.active {
    background: rgba(235, 103, 99, 0.26);
    color: var(--ink-1);
  }
  .nav.active .icon {
    color: var(--tally-bright);
  }
  .grow {
    flex: 1;
  }
  .led {
    flex: none;
    width: 9px;
    height: 9px;
    border-radius: 50%;
    background: var(--onair);
  }
  .led.ok {
    background: var(--live);
    box-shadow: 0 0 8px rgba(79, 216, 151, 0.45);
  }
  main {
    overflow: auto;
    padding: 0 10px var(--sp-4) 12px;
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
  .topbar {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    min-height: 47px;
    padding: 0 6px 0 12px;
    margin-bottom: -12px;
  }
  .name {
    font-family: var(--font-display);
    font-weight: 700;
    font-size: 24px;
    letter-spacing: -0.01em;
  }
  .status {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 15px;
    font-weight: 600;
    color: var(--ink-1);
    font-variant-numeric: tabular-nums;
  }
  .live {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(320px, 402px);
    gap: var(--sp-3);
    align-items: start;
  }
  .stage {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
    align-self: stretch;
  }
  /* Keep the preview in view while the Look controls scroll past it. */
  @media (min-height: 640px) {
    .program {
      position: sticky;
      top: 0;
      z-index: 1;
    }
  }
  .program {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 14px;
  }
  .cue {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
    flex-wrap: wrap;
  }
  .controls {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
</style>
