<script lang="ts">
  import type { Settings } from "../lib/types";
  let { port, token, onSave }: { port: number; token: string; onSave: (patch: Partial<Settings>) => Promise<string | null> } = $props();
  const url = $derived(`ws://127.0.0.1:${port}/api/v1/ws?token=${encodeURIComponent(token ?? "")}`);
  let note = $state<string | null>(null);
  let busy = $state(false);
  let revealed = $state(false);
  async function copy(value: string) {
    if (busy) return;
    try { await navigator.clipboard.writeText(value); note = "Copied."; }
    catch { note = "Copy failed. Select the API URL and copy it manually."; }
  }
  async function regenerate() {
    busy = true;
    try {
      const bytes = crypto.getRandomValues(new Uint8Array(32));
      const apiToken = Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
      note = await onSave({ apiToken }) ?? "Token regenerated. Existing token clients were disconnected; update their URLs before reconnecting.";
    } catch { note = "Could not regenerate the API token. Try again."; }
    finally { busy = false; }
  }
</script>

<section class="card">
  <header><h2>WebSocket API</h2></header>
  <p class="hint">Read-only v1 events for overlays and bots. Keep this token private. Browser clients need it; clients without an Origin do not.</p>
  <label for="api-token">API token</label>
  <input id="api-token" type={revealed ? "text" : "password"} readonly value={token ?? ""} />
  <label for="api-url">API URL</label>
  <input id="api-url" type={revealed ? "text" : "password"} readonly value={url} />
  <div class="inline">
    <button class="btn" aria-pressed={revealed} onclick={() => revealed = !revealed}>{revealed ? "Hide" : "Show"} API credentials</button>
    <button class="btn" disabled={busy} onclick={() => copy(url)}>Copy API URL</button>
    <button class="btn" disabled={busy} onclick={() => copy(token)}>Copy token</button>
    <button class="btn" onclick={regenerate} disabled={busy}>Regenerate token</button>
  </div>
  {#if note}<p class="hint" role="status">{note}</p>{/if}
</section>
