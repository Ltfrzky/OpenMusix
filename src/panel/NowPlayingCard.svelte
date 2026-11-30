<script lang="ts">
  import type { RomanLang, Snapshot } from "../lib/types";
  import { api } from "./api";

  let { snapshot, artBase, onHide }: {
    snapshot: Snapshot | null;
    artBase: string;
    onHide?: (hidden: boolean) => Promise<string | null>;
  } = $props();

  let hiding = $state(false);
  let hideError: string | null = $state(null);
  async function hide(input: HTMLInputElement) {
    if (!onHide) return;
    const hidden = input.checked;
    hiding = true;
    hideError = null;
    try {
      hideError = await onHide(hidden);
    } catch (e) {
      hideError = String(e);
    } finally {
      if (hideError) input.checked = snapshot?.lyricsHidden ?? false;
      hiding = false;
    }
  }

  const LANG: Record<RomanLang, string> = { zh: "Chinese", ja: "Japanese", ko: "Korean" };
  const missing = $derived(snapshot?.nowPlaying && snapshot.romanize.enabled ? snapshot.romanMissing : []);
  let installing: RomanLang | null = $state(null);
  let installError: string | null = $state(null);
  async function install(id: RomanLang) {
    installing = id;
    installError = null;
    try {
      await api.installPack(id);
    } catch (e) {
      installError = String(e);
    } finally {
      installing = null;
    }
  }

  let reloadError: string | null = $state(null);
  let reloading = $state(false);
  const trackKey = $derived(snapshot?.trackKey);
  $effect(() => {
    trackKey;
    reloadError = null;
  });
  async function reload() {
    const requestedTrack = trackKey;
    reloading = true;
    reloadError = null;
    try {
      await api.reloadLyrics();
    } catch (e) {
      if (trackKey === requestedTrack) reloadError = String(e);
    } finally {
      reloading = false;
    }
  }

  let saving = $state(false);
  let saveError: string | null = $state(null);
  let savedPath: string | null = $state(null);
  let saveGeneration = 0;
  $effect(() => {
    trackKey;
    saveGeneration += 1;
    saveError = null;
    savedPath = null;
  });
  async function saveLyrics() {
    if (saving) return;
    const requestedGeneration = saveGeneration;
    saving = true;
    saveError = null;
    savedPath = null;
    try {
      const path = await api.saveLyricsAsLocal();
      if (saveGeneration === requestedGeneration) savedPath = path;
    } catch (e) {
      if (saveGeneration === requestedGeneration) saveError = String(e);
    } finally {
      saving = false;
    }
  }

  const np = $derived(snapshot?.nowPlaying ?? null);
  const art = $derived(np?.track.artUrl ? (np.track.artUrl.startsWith("/") ? artBase + np.track.artUrl : np.track.artUrl) : null);

  const lyricsChip = $derived.by(() => {
    const l = snapshot?.lyrics;
    if (!np || !l) return null;
    if (l.status === "loading") return { label: "Searching lyrics", tone: "muted" };
    if (l.status === "error") return { label: "Lyrics offline", tone: "warn" };
    switch (l.result.kind) {
      case "synced": return { label: "Synced lyrics", tone: "live" };
      case "plainOnly": return { label: "Plain lyrics only", tone: "muted" };
      case "instrumental": return { label: "Instrumental", tone: "muted" };
      default: return { label: "No lyrics found", tone: "muted" };
    }
  });
</script>

<section class="np" class:idle={!np}>
  {#if art}<img class="ambient" src={art} alt="" aria-hidden="true" />{/if}
  <div class="art">
    {#if art}
      <img src={art} alt="" />
    {:else}
      <span class="icon">music_note</span>
    {/if}
  </div>
  <div class="meta">
    {#if np}
      <h1 class="title">{np.track.title}</h1>
      <p class="artist">{np.track.artist}{np.track.album ? ` · ${np.track.album}` : ""}</p>
    {:else}
      <h1 class="title muted">Nothing playing</h1>
      <p class="artist">Play a song in Spotify, YouTube Music or any player — it shows up here.</p>
    {/if}
    <div class="tags">
      <span class="tally" class:on={np?.isPlaying}>
        <span class="dot"></span>{np ? (np.isPlaying ? "On air" : "Paused") : "Standing by"}
      </span>
      {#if np}
        <span class="source"><span class="icon" aria-hidden="true">{np.source === "spotify" ? "graphic_eq" : "desktop_windows"}</span>{np.source === "spotify" ? "Spotify" : "This PC"}</span>
      {/if}
      {#if lyricsChip}
        <span class="chip {lyricsChip.tone}">{#if lyricsChip.tone === "live"}<span class="icon" aria-hidden="true">check</span>{/if}{lyricsChip.label}</span>
      {/if}
    </div>
    {#if np}
      {#if savedPath}<p class="roman-hint" role="status">Saved to {savedPath}</p>{/if}
      {#if saveError}<p class="roman-hint err" role="alert">{saveError}</p>{/if}
      {#if reloadError}<p class="roman-hint err">{reloadError}</p>{/if}
      {#if hideError}<p class="roman-hint err" role="alert">{hideError}</p>{/if}
      {#each missing as id (id)}
        <p class="roman-hint">
          This song is in {LANG[id]}. Install the {LANG[id]} pack to romanize it.
          <button class="btn" disabled={installing !== null} onclick={() => install(id)}>Install</button>
        </p>
      {/each}
      {#if missing.length && installError}<p class="roman-hint err">{installError}</p>{/if}
    {/if}
  </div>
  {#if np}
    <div class="actions">
      {#if lyricsChip}
        <div class="buttons">
          <button class="btn" disabled={reloading || snapshot?.lyrics.status === "loading"} onclick={reload}><span class="icon" aria-hidden="true">refresh</span>Reload</button>
          {#if snapshot?.lyrics.status === "ready" && snapshot.lyrics.result.kind === "synced"}
            <button class="btn" disabled={saving} onclick={saveLyrics}><span class="icon" aria-hidden="true">download</span>Save as .lrc</button>
          {/if}
        </div>
      {/if}
      <label class="hide">
        <input type="checkbox" checked={snapshot?.lyricsHidden ?? false} disabled={hiding || !onHide || !snapshot?.trackKey} onchange={(e) => hide(e.currentTarget)} />
        Hide lyrics for this song
      </label>
    </div>
  {/if}
</section>

<style>
  .np {
    position: relative;
    isolation: isolate;
    overflow: hidden;
    flex: none;
    display: flex;
    gap: 20px;
    align-items: center;
    min-width: 0;
    min-height: 143px;
    padding: 10px 26px 10px 17px;
    border-radius: var(--r-xl);
    background:
      radial-gradient(90% 140% at 85% 30%, rgba(178, 95, 87, 0.42), transparent 70%),
      linear-gradient(100deg, #3a2430 0%, #4a2e39 55%, #5a3438 100%);
    box-shadow: inset 0 0 0 1px var(--rule), 0 18px 40px -24px rgba(0, 0, 0, 0.8);
  }
  .np.idle {
    background: linear-gradient(100deg, #2a2030, #33242f);
  }
  .ambient {
    position: absolute;
    inset: -40px;
    z-index: -1;
    width: calc(100% + 80px);
    height: calc(100% + 80px);
    object-fit: cover;
    filter: blur(34px) saturate(1.2) brightness(0.55);
  }
  .np:has(.ambient)::before {
    content: "";
    position: absolute;
    inset: 0;
    z-index: -1;
    background: linear-gradient(100deg, rgba(40, 22, 34, 0.75), rgba(70, 36, 44, 0.35));
  }
  .art {
    flex: none;
    width: 122px;
    height: 122px;
    border-radius: var(--r-md);
    background: rgba(0, 0, 0, 0.25);
    display: grid;
    place-items: center;
    overflow: hidden;
    color: var(--ink-2);
    outline: 1px solid rgba(255, 255, 255, 0.14);
    outline-offset: -1px;
    box-shadow: 0 10px 24px -10px rgba(0, 0, 0, 0.7);
  }
  .art img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .art .icon {
    font-size: 40px;
  }
  .meta {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .tags {
    display: flex;
    gap: 12px;
    align-items: center;
    flex-wrap: wrap;
    margin-top: 6px;
  }
  .tally,
  .source,
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 25px;
    padding: 0 12px;
    border-radius: 999px;
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.02em;
    text-transform: uppercase;
    color: var(--ink-2);
    background: rgba(0, 0, 0, 0.16);
    box-shadow: inset 0 0 0 1px var(--rule-strong);
  }
  .tags .icon {
    font-size: 15px;
  }
  .tally .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--ink-4);
  }
  .tally.on {
    color: #fff;
    background: var(--onair-fill);
    box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.12);
  }
  .tally.on .dot {
    background: var(--onair-ink);
  }
  .source {
    color: var(--ink-1);
  }
  .chip.live {
    color: var(--live-ink);
    background: rgba(79, 216, 151, 0.16);
    box-shadow: inset 0 0 0 1px rgba(79, 216, 151, 0.45);
  }
  .chip.warn {
    color: var(--onair-ink);
    box-shadow: inset 0 0 0 1px rgba(209, 70, 81, 0.6);
  }
  .title {
    font-size: 36px;
    font-weight: 700;
    line-height: 1.1;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .title.muted {
    color: var(--ink-2);
  }
  .artist {
    color: var(--ink-2);
    font-size: 17px;
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .idle .artist {
    white-space: normal;
    font-size: 14px;
  }
  .actions {
    flex: none;
    align-self: stretch;
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 14px;
    padding-left: 34px;
    margin: 18px 0;
    box-shadow: inset 1px 0 0 var(--rule-strong);
  }
  .buttons {
    display: flex;
    gap: 12px;
  }
  .buttons .btn {
    min-height: 33px;
    background: rgba(0, 0, 0, 0.12);
    box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.4);
  }
  .hide {
    display: flex;
    align-items: center;
    gap: 12px;
    color: var(--ink-2);
    font-size: 13px;
    cursor: pointer;
  }
  /* Short windows: give the vertical space to the preview. */
  @media (max-height: 680px) {
    .np {
      min-height: 0;
      gap: 16px;
      padding: 10px 20px 10px 12px;
    }
    .art {
      width: 76px;
      height: 76px;
    }
    .title {
      font-size: 26px;
    }
    .artist {
      font-size: 14px;
    }
    .tags {
      margin-top: 2px;
    }
    .actions {
      margin: 8px 0;
      gap: 8px;
    }
  }
  .roman-hint {
    display: flex;
    gap: var(--sp-2);
    align-items: center;
    flex-wrap: wrap;
    margin-top: 2px;
    color: var(--ink-2);
    font-size: 12px;
  }
  .roman-hint.err {
    color: var(--onair-ink);
  }
</style>
