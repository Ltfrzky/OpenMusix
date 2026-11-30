<script lang="ts">
  import { onMount, untrack } from "svelte";
  import type { Settings } from "../lib/types";
  import { api, onSpotifyStatus, type SpotifyStatus } from "./api";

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
    off.then(() => { if (!destroyed) return refresh(); }).catch((e) => {
      if (!destroyed) error = String(e);
    });
    return () => {
      destroyed = true;
      clearWaiting();
      clearTimeout(copiedTimer);
      off.then((f) => f()).catch(() => {});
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
    <ol>
      <li>Open <span class="mono">developer.spotify.com/dashboard</span>, sign in and choose <strong>Create app</strong>.</li>
      <li>
        Add this exact Redirect URI:
        <span class="copyrow">
          <code>{redirect}</code>
          <button class="btn" onclick={copyRedirect}><span class="icon">{copied ? "check" : "content_copy"}</span></button>
        </span>
      </li>
      <li>Under "Which API/SDKs are you planning to use?", tick <strong>Web API</strong> and save.</li>
      <li>Copy the app's <strong>Client ID</strong> and paste it here.</li>
    </ol>
    <div class="connect">
      <input type="text" placeholder="Client ID" spellcheck="false" bind:value={clientId} oninput={() => (clientIdDirty = true)} onkeydown={(e) => e.key === "Enter" && connect()} />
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
  .tag {
    height: 20px;
    padding: 0 7px;
    display: inline-flex;
    align-items: center;
    border-radius: 6px;
    font-size: 11px;
    font-weight: 600;
    color: var(--ink-3);
    box-shadow: inset 0 0 0 1px var(--rule);
  }
  .tag.premium {
    color: var(--tally);
    box-shadow: inset 0 0 0 1px rgba(245, 181, 68, 0.3);
  }
  ol {
    margin: 0 0 var(--sp-4);
    padding-left: 20px;
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    color: var(--ink-2);
    font-size: 13px;
    line-height: 1.45;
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
  .copyrow {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    margin-top: var(--sp-2);
  }
  .copyrow code {
    flex: 1;
    padding: 8px var(--sp-3);
    border-radius: var(--r-sm);
    background: var(--booth-inset);
    box-shadow: inset 0 0 0 1px var(--rule);
  }
  .copyrow .btn {
    width: 40px;
    padding: 0;
  }
  .connect {
    display: flex;
    gap: var(--sp-2);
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
    color: var(--onair);
    margin-top: var(--sp-2);
  }
</style>
