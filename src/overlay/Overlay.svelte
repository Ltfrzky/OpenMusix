<script lang="ts">
  import type { LyricLine, Mode, Snapshot } from "../lib/types";
  import { PlaybackClock, effectivePosition } from "../lib/timing";
  import { currentLineIndex } from "../lib/lyricsIndex";
  import { cssText, styleVars } from "./styleVars";
  import { customCss } from "./customCss";
  import FocusView from "./FocusView.svelte";
  import WidgetView from "./WidgetView.svelte";

  let {
    snapshot,
    pinnedMode,
    preview = false,
    artBase = "",
    fit = false,
    disconnected = false,
  }: { snapshot: Snapshot | null; pinnedMode?: Mode; preview?: boolean; artBase?: string; fit?: boolean; disconnected?: boolean } = $props();

  const clock = new PlaybackClock();
  let index = $state(-1);
  let positionMs = $state(0);
  let plainOverflows = $state(false);

  $effect.pre(() => {
    const np = snapshot?.nowPlaying;
    if (np) {
      clock.update(
        { positionMs: np.positionMs, sampledAt: np.sampledAt, isPlaying: np.isPlaying, trackKey: snapshot?.trackKey ?? null },
        Date.now(),
      );
    }
  });

  const mode: Mode = $derived(pinnedMode ?? snapshot?.mode ?? "focus");
  const style = $derived(snapshot ? snapshot.styles[mode] : null);
  const np = $derived(snapshot?.nowPlaying ?? null);
  const paused = $derived(np !== null && !np.isPlaying);
  const trackKey = $derived(snapshot?.trackKey);
  let pausedLong = $state(false);
  $effect(() => {
    // A new song starts its own pause grace period; ordinary snapshots don't reset it.
    trackKey;
    pausedLong = false;
    if (!paused) return;
    const timer = setTimeout(() => (pausedLong = true), 5000);
    return () => clearTimeout(timer);
  });
  const result = $derived(!snapshot?.lyricsHidden && snapshot?.lyrics.status === "ready" ? snapshot.lyrics.result : null);
  const lines: LyricLine[] = $derived(result?.kind === "synced" ? result.value : []);

  /** One short status line under the song info, or null when lyrics are on screen. */
  const message = $derived.by(() => {
    if (!result) return null;
    if (result.kind === "plainOnly") return "No synced lyrics";
    if (result.kind === "instrumental") return "♪ Instrumental";
    return null;
  });
  const roman = $derived(snapshot?.romanize.enabled ? snapshot.roman : null);
  const display = $derived(snapshot?.romanize.display ?? "below");
  const plainText = $derived(result?.kind === "plainOnly" && snapshot?.showPlainLyrics ? result.value : null);
  const artUrl = $derived(np?.track.artUrl ? (np.track.artUrl.startsWith("/") ? artBase + np.track.artUrl : np.track.artUrl) : null);

  const raf: (cb: () => void) => number =
    typeof requestAnimationFrame === "function" ? requestAnimationFrame : (cb) => setTimeout(cb, 16) as unknown as number;
  const caf: (id: number) => void = typeof cancelAnimationFrame === "function" ? cancelAnimationFrame : (id) => clearTimeout(id);

  $effect(() => {
    const s = snapshot;
    const ls = lines;
    // Synced lines always follow the clock; plain text only while Focus is scrolling it.
    const scrollsPlain = mode === "focus" && plainText !== null && plainOverflows && !!s?.nowPlaying?.track.durationMs;
    const animate = !!s?.nowPlaying?.isPlaying && (ls.length > 0 || scrollsPlain) && !disconnected;
    let id = 0;
    const loop = () => {
      const position = s?.nowPlaying ? effectivePosition(clock, Date.now(), s.globalOffsetMs, s.trackOffsetMs) : 0;
      positionMs = position;
      index = s?.nowPlaying && ls.length ? currentLineIndex(ls, position) : -1;
      if (animate) id = raf(loop);
    };
    loop();
    return () => caf(id);
  });
</script>

{#if snapshot && style && !(snapshot.hideWhenIdle && (np === null || (!preview && pausedLong)))}
  <div
    use:customCss={style.customCss ?? ""}
    class="om-root"
    class:idle={disconnected || np === null}
    class:paused={np !== null && !np.isPlaying}
    class:preview
    style={cssText(styleVars(style, { fit, mode }))}
  >
    {#if np}
      {#if mode === "focus"}
        <FocusView {lines} {index} {style} {positionMs} track={np.track} {message} {plainText} {roman} {display} bind:plainOverflows />
      {:else}
        <WidgetView {lines} {index} {style} {positionMs} track={np.track} {message} {plainText} {artUrl} {roman} {display} />
      {/if}
    {/if}
  </div>
{/if}

<style>
  .om-root {
    position: absolute;
    inset: 0;
    overflow: hidden;
    font-family: var(--om-font);
    color: var(--om-text);
    -webkit-font-smoothing: antialiased;
    transition-property: opacity;
    transition-duration: 400ms;
    transition-timing-function: cubic-bezier(0.2, 0, 0, 1);
  }
  .om-root.paused {
    opacity: 0.45;
  }
  .om-root.idle {
    opacity: 0;
    transition-duration: 600ms;
  }
</style>
