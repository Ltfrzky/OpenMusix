<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import type { Settings } from "../lib/types";
  import { api, onSpotifyError, onSpotifyStatus, type SpotifyStatus } from "./api";

  let { settings, onSave }: { settings: Settings; onSave: (patch: Partial<Settings>) => Promise<string | null> } = $props();

  let status = $state<SpotifyStatus | null>(null);
  let clientId = $state("");
  let error = $state<string | null>(null);
  let waiting = $state(false);
  let copied = $state(false);
  let waitingTimer: ReturnType<typeof setTimeout> | undefined;
  let copiedTimer: ReturnType<typeof setTimeout> | undefined;
  let connectAttempt = 0;
  let destroyed = false;
  let clientIdDirty = false;

  function clearWaiting() {
    connectAttempt++;
    clearTimeout(waitingTimer);
    waitingTimer = undefined;
    waiting = false;
  }

  const dashboardUrl = "https://developer.spotify.com/dashboard";
  const redirect = $derived(`http://127.0.0.1:${settings.port}/spotify/callback`);

  const savedClientId = $derived(settings.spotifyClientId ?? "");
  $effect(() => {
    const saved = savedClientId;
    untrack(() => { if (!clientIdDirty) clientId = saved; });
  });

  async function refresh() {
    try {
      const value = await api.spotifyStatus();
      if (!destroyed) status = value;
    } catch (e) {
      if (!destroyed) error = String(e);
    }
  }
  onMount(() => {
    const off = onSpotifyStatus(() => {
      clearWaiting();
      refresh();
    });
    const offError = onSpotifyError((reason) => {
      // The timer exists only once this attempt's browser tab is open, so a late
      // failure from a cancelled attempt cannot end the next one while it starts.
      if (waitingTimer === undefined) return;
      clearWaiting();
      error = `Spotify was not connected. ${reason}`;
    });
    const report = (e: unknown) => {
      if (!destroyed) error = String(e);
    };
    off.then(() => { if (!destroyed) return refresh(); }).catch(report);
    offError.catch(report);
    return () => {
      destroyed = true;
      clearWaiting();
      clearTimeout(copiedTimer);
      off.then((f) => f()).catch(() => {});
      offError.then((f) => f()).catch(() => {});
    };
  });

  async function connect() {
    if (waiting || destroyed) return;
    const attempt = ++connectAttempt;
    error = null;
    const trimmed = clientId.trim();
    if (!/^[0-9a-f]{32}$/i.test(trimmed)) {
      error = "A Client ID is 32 letters and numbers, from your app's Settings page.";
      return;
    }
    waiting = true;
    try {
      if (trimmed !== settings.spotifyClientId) {
        const draft = clientId;
        const e = await onSave({ spotifyClientId: trimmed });
        if (attempt !== connectAttempt) return;
        if (e) throw e;
        if (clientId === draft) {
          clientIdDirty = false;
          clientId = trimmed;
        }
      }
      await api.spotifyConnect();
      // The login has started, which clears the notice even if this wait was cancelled.
      if (status) status.revoked = false;
      if (attempt !== connectAttempt) return;
      waitingTimer = setTimeout(() => {
        clearWaiting();
        error = "Spotify did not answer. Press Connect to try again.";
      }, 600_000);
    } catch (e) {
      if (attempt === connectAttempt) {
        clearWaiting();
        error = String(e);
      }
    }
  }
  async function disconnect() {
    error = null;
    try {
      await api.spotifyDisconnect();
      await refresh();
    } catch (e) {
      error = String(e);
    }
  }
  async function openDashboard(event: MouseEvent) {
    // The panel webview must stay put; the address belongs in the system browser.
    event.preventDefault();
    error = null;
    try {
      await openUrl(dashboardUrl);
    } catch (e) {
      if (!destroyed) error = `Could not open the dashboard. ${e}`;
    }
  }
  async function copyRedirect() {
    error = null;
    copied = false;
    try {
      await navigator.clipboard.writeText(redirect);
      if (destroyed) return;
      copied = true;
      clearTimeout(copiedTimer);
      copiedTimer = setTimeout(() => (copied = false), 1500);
    } catch (e) {
      error = String(e);
    }
  }
</script>

<section class="card">
  <header>
    <div class="title">
      <h2>Connect Spotify</h2>
      <span class="tag">Optional</span>
      <span class="tag premium">Requires Spotify Premium</span>
    </div>
    <p class="hint">OpenMusix already works with any player. Connecting Spotify sharpens timing and adds album art, even when Spotify plays on another device.</p>
  </header>

  {#if status?.connected}
    <div class="connected">
      <span class="led"></span>
      <p>Connected. The badge on the Live tab shows <strong>Spotify</strong> while its timing is in use.</p>
      <button class="btn ghost" onclick={disconnect}>Disconnect</button>
    </div>
  {:else}
    {#if status?.revoked && !waiting}
      <p class="hint err revoked" role="alert">Spotify access expired or was revoked. Press Connect again.</p>
    {/if}
    <ol>
      <li>Open <a class="mono" href={dashboardUrl} draggable="false" onclick={openDashboard} onauxclick={(e) => e.preventDefault()}>developer.spotify.com/dashboard</a>, sign in and choose <strong>Create app</strong>.</li>
      <li>
        Add this exact Redirect URI:
        <span class="copyrow">
          <code>{redirect}</code>
          <button class="btn" aria-label="Copy redirect URI" onclick={copyRedirect}><span class="icon" aria-hidden="true">{copied ? "check" : "content_copy"}</span></button>
        </span>
      </li>
      <li>Under "Which API/SDKs are you planning to use?", tick <strong>Web API</strong> and save.</li>
      <li>Copy the app's <strong>Client ID</strong> and paste it here.</li>
    </ol>
    <div class="connect">
      <input type="text" aria-label="Client ID" placeholder="Client ID" spellcheck="false" bind:value={clientId} oninput={() => (clientIdDirty = true)} onkeydown={(e) => e.key === "Enter" && connect()} />
      <button class="btn tally" onclick={connect} disabled={waiting}>{waiting ? "Waiting for browser…" : "Connect"}</button>
      {#if waiting}<button class="btn ghost" onclick={clearWaiting}>Cancel</button>{/if}
    </div>
    {#if waiting}<p class="hint">Approve OpenMusix in the browser tab that just opened.</p>{/if}
  {/if}
  {#if error}<p class="hint err" role="alert">{error}</p>{/if}
</section>

<style>
  .title {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    flex-wrap: wrap;
  }
  .title {
    gap: var(--sp-2);
  }
  .title h2 {
    margin-right: 4px;
  }
  .tag {
    height: 24px;
    padding: 0 10px;
    display: inline-flex;
    align-items: center;
    border-radius: 999px;
    font-size: 12.5px;
    font-weight: 500;
    color: var(--ink-2);
    box-shadow: inset 0 0 0 1px var(--rule-strong);
  }
  .tag.premium {
    color: var(--tally-bright);
    background: rgba(235, 103, 99, 0.1);
    box-shadow: inset 0 0 0 1px var(--tally);
  }
  ol {
    counter-reset: step;
    list-style: none;
    margin: 0 0 var(--sp-4);
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
    color: var(--ink-1);
    font-size: 14px;
    line-height: 1.45;
  }
  li {
    counter-increment: step;
    position: relative;
    padding-left: 40px;
  }
  li::before {
    content: counter(step);
    position: absolute;
    left: 0;
    top: 0;
    width: 24px;
    height: 24px;
    display: grid;
    place-items: center;
    border-radius: 50%;
    background: var(--tally);
    color: var(--tally-ink);
    font-size: 12px;
    font-weight: 700;
  }
  strong {
    color: var(--ink-1);
    font-weight: 600;
  }
  .mono,
  code {
    font-family: ui-monospace, "Cascadia Code", Consolas, monospace;
    font-size: 12px;
    color: var(--ink-1);
    user-select: text;
  }
  ol .mono {
    font-family: inherit;
    font-size: inherit;
    color: var(--tally-bright);
    text-decoration: underline;
    text-underline-offset: 3px;
    border-radius: 3px;
    overflow-wrap: anywhere;
    cursor: pointer;
    transition: color 150ms var(--ease);
  }
  ol a.mono:hover {
    color: var(--ink-1);
  }
  ol a.mono:focus-visible {
    outline: 2px solid var(--tally);
    outline-offset: 2px;
  }
  .copyrow {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    margin-top: var(--sp-2);
  }
  .copyrow {
    position: relative;
  }
  .copyrow code {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
    padding: 7px 44px 7px var(--sp-3);
    border-radius: var(--r-sm);
    background: rgba(0, 0, 0, 0.18);
    box-shadow: inset 0 0 0 1px var(--rule-field);
    font-size: 13px;
  }
  .copyrow .btn {
    position: absolute;
    right: 4px;
    width: 30px;
    min-height: 26px;
    padding: 0;
    background: transparent;
    box-shadow: none;
  }
  .connect {
    display: flex;
    gap: var(--sp-3);
    padding-left: 40px;
  }
  .connect input {
    min-height: 34px;
  }
  .connect .btn.tally {
    min-width: 100px;
    font-size: 14px;
    font-weight: 600;
  }
  .connect input {
    font-family: ui-monospace, "Cascadia Code", Consolas, monospace;
  }
  .connected {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
  }
  .connected p {
    flex: 1;
    color: var(--ink-2);
    font-size: 13px;
  }
  .led {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--live);
    box-shadow: 0 0 8px var(--live);
  }
  .err {
    margin-top: var(--sp-2);
  }
  .revoked {
    margin: 0 0 var(--sp-4);
  }
</style>
