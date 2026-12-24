<script lang="ts">
  import type { Settings } from "../lib/types";
  import { api } from "./api";

  let { settings, onForget = api.forgetTrack }: {
    settings: Settings;
    onForget?: (key: string) => Promise<unknown>;
  } = $props();

  const songs = $derived.by(() => {
    const offsets = settings.trackOffsetsMs ?? {};
    const hidden = new Set(settings.hiddenTracks ?? []);
    return [...new Set([...Object.keys(offsets), ...hidden])].sort().map((key) => {
      const separator = key.indexOf("|");
      return {
        key,
        artist: separator < 0 ? "" : key.slice(0, separator),
        title: separator < 0 ? key : key.slice(separator + 1),
        offset: offsets[key] ?? 0,
        hidden: hidden.has(key),
      };
    });
  });
  let confirming = $state(false);
  let busy = $state(false);
  let error: string | null = $state(null);

  async function forget(keys: string[]) {
    busy = true;
    confirming = false;
    error = null;
    try {
      for (const key of keys) await onForget(key);
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }
</script>

{#if songs.length}
  <section class="card">
    <header>
      <h2>Saved songs</h2>
      <p class="hint">Forget a song to reset its timing and show its lyrics again.</p>
    </header>
    <ul>
      {#each songs as song (song.key)}
        <li>
          <div class="song">
            <strong>{song.title}</strong>
            {#if song.artist}<span class="hint">{song.artist}</span>{/if}
            <span class="hint">{song.offset > 0 ? "+" : ""}{song.offset} ms{song.hidden ? " · lyrics hidden" : ""}</span>
          </div>
          <button class="btn" disabled={busy} aria-label="Forget {song.artist} - {song.title}" onclick={() => forget([song.key])}>Forget</button>
        </li>
      {/each}
    </ul>
    {#if error}<p class="hint err" role="alert">{error}</p>{/if}
    {#if confirming}
      <p class="hint">Forget all saved song adjustments?</p>
      <div class="actions">
        <button class="btn" disabled={busy} onclick={() => forget(songs.map((song) => song.key))}>Confirm forget all</button>
        <button class="btn" disabled={busy} onclick={() => (confirming = false)}>Cancel</button>
      </div>
    {:else}
      <button class="btn" disabled={busy} onclick={() => (confirming = true)}>Forget all</button>
    {/if}
  </section>
{/if}

<style>
  ul { list-style: none; padding: 0; margin: 0 0 var(--sp-4); }
  li { display: flex; align-items: center; gap: var(--sp-3); padding: var(--sp-3) 0; border-bottom: 1px solid var(--rule); }
  .song { display: flex; flex: 1; flex-direction: column; min-width: 0; overflow-wrap: anywhere; }
  strong { font-size: 13px; font-weight: 500; }
  .actions { display: flex; gap: var(--sp-2); }
  .err { color: var(--onair-ink); }
</style>
