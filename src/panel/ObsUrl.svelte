<script lang="ts">
  import ApiAccess from "./ApiAccess.svelte";
  import type { Settings } from "../lib/types";
  import { tick } from "svelte";
  import type { Mode } from "../lib/types";
  import { obsUrl, tiktokUrl } from "./obsUrl";

  let { port, apiToken, onSave }: { port: number; apiToken?: string; onSave?: (patch: Partial<Settings>) => Promise<string | null> } = $props();
  let copied: string | null = $state(null);
  let copyError = $state(false);
  let fallback = $state("");
  let fallbackInput: HTMLInputElement | undefined = $state();
  const tiktok = $derived(tiktokUrl(port));
  let timer: ReturnType<typeof setTimeout> | undefined;

  const rows: { id: string; mode?: Mode; label: string; size: string }[] = [
    { id: "auto", label: "Follows the switch", size: "1920 × 1080" },
    { id: "focus", mode: "focus", label: "Always Focus", size: "1920 × 1080" },
    { id: "widget", mode: "widget", label: "Always Widget", size: "600 × 200" },
  ];

  async function copy(id: string, url: string) {
    copied = null;
    copyError = false;
    fallback = "";
    clearTimeout(timer);
    try {
      await navigator.clipboard.writeText(url);
      copied = id;
      timer = setTimeout(() => (copied = null), 1600);
    } catch {
      copyError = true;
      fallback = url;
      await tick();
      fallbackInput?.focus();
      fallbackInput?.select();
    }
  }
</script>

<section class="card">
  <header>
    <h2>Add to OBS</h2>
    <p class="hint">Sources → + → Browser, paste the URL, set the size.</p>
  </header>
  <ul>
    {#each rows as r (r.id)}
      {@const url = obsUrl(port, r.mode)}
      <li>
        <div class="txt">
          <span class="label">{r.label}</span>
          <span class="url">{url.replace("http://", "")}</span>
        </div>
        <span class="size num">{r.size}</span>
        <button class="btn" onclick={() => copy(r.id, url)} aria-label="Copy {r.label} URL">
          <span class="swap">
            <span class="icon" class:shown={copied !== r.id}>content_copy</span>
            <span class="icon ok" class:shown={copied === r.id}>check</span>
          </span>
        </button>
      </li>
    {/each}
  </ul>
  <header class="sub">
    <h2>Add to TikTok LIVE Studio</h2>
    <p class="hint">
      Add source → Link. LIVE Studio refuses <code>127.0.0.1</code>, so use this address; it points back to this PC.
      {#if port !== 80}If it still says the link is invalid, set the port to 80 in Settings.{/if}
    </p>
  </header>
  <ul>
    <li>
      <div class="txt">
        <span class="label">Follows the switch</span>
        <span class="url">{tiktok.replace("http://", "")}</span>
      </div>
      <span class="size num">1920 × 1080</span>
      <button class="btn" onclick={() => copy("tiktok", tiktok)} aria-label="Copy TikTok LIVE Studio URL">
        <span class="swap">
          <span class="icon" class:shown={copied !== "tiktok"}>content_copy</span>
          <span class="icon ok" class:shown={copied === "tiktok"}>check</span>
        </span>
      </button>
    </li>
  </ul>
  <header class="sub">
    <h2>Now playing</h2>
    <p class="hint">Plain text for URL readers, JSON for bots. Empty text and JSON null when idle.</p>
  </header>
  <ul>
    {#each [{ id: "text", path: "/nowplaying.txt" }, { id: "JSON", path: "/api/nowplaying" }, { id: "current line", path: "/currentline.txt" }] as r (r.id)}
      {@const url = `http://127.0.0.1:${port}${r.path}`}
      <li>
        <div class="txt">
          <span class="label">Now playing · {r.id}</span>
          <span class="url">{url.replace("http://", "")}</span>
        </div>
        <button class="btn" onclick={() => copy(r.id, url)} aria-label="Copy now playing {r.id} URL">
          <span class="icon">{copied === r.id ? "check" : "content_copy"}</span>
        </button>
      </li>
    {/each}
  </ul>
  {#if copyError}
    <p class="hint err" role="alert">Copy failed. Press Ctrl+C to copy the selected URL.</p>
    <input aria-label="URL to copy" readonly value={fallback} bind:this={fallbackInput} />
  {/if}
</section>

{#if apiToken && onSave}<ApiAccess {port} token={apiToken} {onSave} />{/if}

<style>
  .sub {
    margin-top: var(--sp-4);
  }
  code {
    font-size: 11px;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
  }
  li {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    min-height: 31px;
    padding: 0 6px 0 14px;
    border-radius: 8px;
    background: var(--booth-high);
    box-shadow: inset 0 0 0 1px var(--rule-soft);
  }
  li + li {
    margin-top: 6px;
  }
  .txt {
    flex: 1;
    min-width: 0;
    display: grid;
    grid-template-columns: 145px minmax(0, 1fr);
    align-items: center;
    gap: var(--sp-3);
  }
  .label {
    font-size: 13px;
    font-weight: 600;
  }
  .url {
    font-size: 13px;
    color: var(--ink-1);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    user-select: text;
  }
  .size {
    color: var(--ink-2);
    font-size: 12px;
  }
  .btn {
    width: 30px;
    min-height: 26px;
    padding: 0;
    background: transparent;
    box-shadow: none;
    color: var(--ink-1);
  }
  .swap {
    position: relative;
    width: 18px;
    height: 18px;
  }
  .swap .icon {
    position: absolute;
    inset: 0;
    opacity: 0;
    scale: 0.25;
    filter: blur(4px);
    transition-property: opacity, scale, filter;
    transition-duration: 200ms;
    transition-timing-function: cubic-bezier(0.2, 0, 0, 1);
  }
  .swap .icon.shown {
    opacity: 1;
    scale: 1;
    filter: blur(0);
  }
  .ok {
    color: var(--live);
  }
</style>
