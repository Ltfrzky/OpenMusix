<script lang="ts">
  import type { Settings } from "../lib/types";
  let { port, token, onSave }: { port: number; token: string; onSave: (patch: Partial<Settings>) => Promise<string | null> } = $props();
  const url = $derived(`ws://127.0.0.1:${port}/api/v1/ws?token=${encodeURIComponent(token ?? "")}`);
  let note = $state<string | null>(null);
  let noteError = $state(false);
  let busy = $state(false);
  let revealed = $state(false);
  async function copy(value: string) {
    if (busy) return;
    try { await navigator.clipboard.writeText(value); note = "Copied."; noteError = false; }
    catch { note = "Copy failed. Select the API URL and copy it manually."; noteError = true; }
  }
  async function regenerate() {
    busy = true;
    try {
      const bytes = crypto.getRandomValues(new Uint8Array(32));
      const apiToken = Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
      const error = await onSave({ apiToken });
      noteError = error !== null;
      note = error ?? "Token regenerated. Existing token clients were disconnected; update their URLs before reconnecting.";
    } catch { note = "Could not regenerate the API token. Try again."; noteError = true; }
    finally { busy = false; }
  }
</script>

<section class="card">
  <header>
    <h2>WebSocket API</h2>
    <p class="hint">Read-only v1 events for overlays and bots. Keep this token private. Browser clients need it; clients without an Origin do not.</p>
  </header>
  <div class="creds">
    <label for="api-token">API token</label>
    <input id="api-token" type={revealed ? "text" : "password"} readonly value={token ?? ""} />
    <label for="api-url">API URL</label>
    <input id="api-url" type={revealed ? "text" : "password"} readonly value={url} />
  </div>
  <div class="inline">
    <button class="btn" aria-pressed={revealed} onclick={() => revealed = !revealed}><span class="icon" aria-hidden="true">{revealed ? "visibility_off" : "visibility"}</span>{revealed ? "Hide" : "Show"} API credentials</button>
    <button class="btn" disabled={busy} onclick={() => copy(url)}><span class="icon" aria-hidden="true">link</span>Copy API URL</button>
    <button class="btn" disabled={busy} onclick={() => copy(token)}><span class="icon" aria-hidden="true">content_copy</span>Copy token</button>
    <button class="btn" onclick={regenerate} disabled={busy}><span class="icon" aria-hidden="true">refresh</span>Regenerate token</button>
  </div>
  {#if noteError}
    <p class="hint err" role="alert">{note}</p>
  {:else if note}
    <p class="hint" role="status">{note}</p>
  {/if}
</section>

<style>
  .creds {
    display: grid;
    grid-template-columns: 90px minmax(0, 1fr);
    align-items: center;
    gap: var(--sp-2) var(--sp-3);
    margin-bottom: var(--sp-3);
  }
  .creds label {
    color: var(--ink-2);
    font-size: 13px;
  }
  .inline {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--sp-3);
  }
  .inline .btn {
    min-height: 37px;
    font-size: 14px;
  }
  [role="status"],
  [role="alert"] {
    margin-top: var(--sp-2);
  }
</style>
