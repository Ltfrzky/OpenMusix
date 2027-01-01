<script lang="ts">
  import type { LyricLine, RomanDisplay, Style, Track } from "../lib/types";
  import RomanText from "./RomanText.svelte";
  import { lineLook } from "./focusLook";

  let {
    lines,
    index,
    positionMs = 0,
    style,
    track,
    message,
    plainText,
    roman = null,
    display = "below",
    plainOverflows = $bindable(false),
  }: {
    lines: LyricLine[];
    index: number;
    positionMs?: number;
    style: Style;
    track: Track;
    message: string | null;
    plainText: string | null;
    roman?: (string | null)[] | null;
    display?: RomanDisplay;
    /** True while the plain lyrics are too tall to fit, so their position must be kept current. */
    plainOverflows?: boolean;
  } = $props();

  const plainRows = $derived(plainText ? plainText.split(/\r?\n/) : []);

  let els: HTMLElement[] = $state([]);
  let column: HTMLDivElement | undefined = $state();
  let offset = $state(0);
  const anchor = $derived(Math.max(0, index));

  // Center the active line: translate the column so its middle sits at 50%.
  $effect(() => {
    const el = els[anchor];
    const col = column;
    if (!el || !col) return;
    let active = true;
    const measure = () => {
      if (active) offset = -(el.offsetTop + el.offsetHeight / 2);
    };
    measure();
    const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(measure);
    observer?.observe(col);
    observer?.observe(el);
    document.fonts?.ready.then(measure);
    return () => {
      active = false;
      observer?.disconnect();
    };
  });

  // Plain lyrics too tall to sit between the fades keep the title in place and scroll under it.
  const SAFE_HEIGHT = 0.72; // the mask fades out the top and bottom 14%
  let stage: HTMLDivElement | undefined = $state();
  let info: HTMLDivElement | undefined = $state();
  let plainWindow: HTMLDivElement | undefined = $state();
  let plain: HTMLParagraphElement | undefined = $state();
  let overflow = $state(0); // px of plain lyrics that do not fit
  const progress = $derived(track.durationMs ? Math.min(1, Math.max(0, positionMs / track.durationMs)) : 0);
  const scrolled = $derived(overflow * progress);

  $effect(() => {
    const [root, block, win, text] = [stage, info, plainWindow, plain];
    if (!root || !block || !win || !text) {
      overflow = 0;
      plainOverflows = false;
      return;
    }
    let active = true;
    const measure = () => {
      if (!active) return;
      // Both terms are independent of the tall layout, so switching to it cannot flip the result back.
      overflow = Math.max(0, win.offsetTop + text.offsetHeight - root.clientHeight * SAFE_HEIGHT);
      plainOverflows = overflow > 0;
    };
    measure();
    const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(measure);
    for (const el of [root, block, win, text]) observer?.observe(el);
    document.fonts?.ready.then(measure);
    return () => {
      active = false;
      observer?.disconnect();
    };
  });

  function look(i: number): string {
    if (index < 0 && i === 0) return "transform: scale(0.82); opacity: 0.55";
    const { scale, opacity } = lineLook(i, anchor, style.lineCount);
    return `transform: scale(${scale}); opacity: ${opacity}`;
  }
</script>

<div bind:this={stage} class="om-focus" class:panel={style.background === "panel"}>
  {#if lines.length}
    <div bind:this={column} class="column" style="transform: translateY({offset}px)">
      {#each lines as line, i (i)}
        <p bind:this={els[i]} class="om-line" class:current={i === index} style={look(i)}>
          <RomanText text={line.text || "♪"} roman={roman?.[i] ?? null} {display}
            {line} karaoke={i === index ? style.karaoke : "off"} {positionMs}
            endMs={lines[i + 1]?.timeMs ?? track.durationMs} />
        </p>
      {/each}
    </div>
  {:else}
    <div bind:this={info} class="info" class:tall={overflow > 0}>
      <p class="title">{track.title}</p>
      <p class="artist">{track.artist}</p>
      {#if message}<p class="message">{message}</p>{/if}
      {#if plainText}
        <div bind:this={plainWindow} class="plain-window"
          style={overflow > 0 ? `--fade-top: ${scrolled}px; --fade-bottom: ${overflow - scrolled}px` : undefined}>
          <p bind:this={plain} class="plain" style={overflow > 0 ? `transform: translateY(${0 - scrolled}px)` : undefined}>
            {#if roman}
              {#each plainRows as row, i (i)}
                <span class="plain-line"><RomanText text={row} roman={roman[i] ?? null} {display} /></span>
              {/each}
            {:else}{plainText}{/if}
          </p>
        </div>
      {/if}
    </div>
  {/if}
</div>

<style>
  .om-focus {
    position: absolute;
    inset: 0;
    text-align: var(--om-align);
    text-shadow: var(--om-shadow);
    -webkit-mask-image: linear-gradient(transparent, #000 14%, #000 86%, transparent);
    mask-image: linear-gradient(transparent, #000 14%, #000 86%, transparent);
  }
  .om-focus.panel {
    inset: 4%;
    border-radius: 28px;
    background: rgba(12, 12, 16, 0.62);
    backdrop-filter: blur(18px);
    box-shadow: 0 0 0 1px rgba(255, 255, 255, 0.06), 0 24px 60px rgba(0, 0, 0, 0.35);
  }
  .column {
    position: absolute;
    top: 50%;
    left: 6%;
    right: 6%;
    transition-property: transform;
    transition-duration: 450ms;
    transition-timing-function: cubic-bezier(0.2, 0, 0, 1);
    will-change: transform;
  }
  .om-line {
    margin: 0;
    padding: 0.14em 0;
    font-size: var(--om-size);
    font-weight: 700;
    line-height: 1.22;
    letter-spacing: -0.01em;
    color: var(--om-dim);
    text-wrap: balance;
    transform-origin: var(--om-origin);
    transition-property: transform, opacity, color;
    transition-duration: 350ms;
    transition-timing-function: cubic-bezier(0.2, 0, 0, 1);
  }
  .plain-line {
    display: block;
  }
  .om-line.current {
    color: var(--om-hl);
  }
  .info {
    position: absolute;
    top: 50%;
    left: 6%;
    right: 6%;
    transform: translateY(-50%);
  }
  .info p {
    margin: 0;
    text-wrap: balance;
  }
  .title {
    font-size: calc(var(--om-size) * 0.8);
    font-weight: 700;
    color: var(--om-hl);
  }
  .artist {
    margin-top: 0.2em !important;
    font-size: calc(var(--om-size) * 0.5);
    color: var(--om-dim);
  }
  .message {
    margin-top: 0.9em !important;
    font-size: calc(var(--om-size) * 0.45);
    color: var(--om-dim);
  }
  /* Between the fades: the title block stays put and the lyrics take what is left. */
  .info.tall {
    display: flex;
    flex-direction: column;
    top: 14%;
    bottom: 14%;
    transform: none;
  }
  .plain-window {
    margin-top: calc(var(--om-size) * 0.4);
  }
  .tall .plain-window {
    flex: 1;
    min-height: 0;
    overflow: hidden;
    /* room for the text shadow, which the clip would otherwise cut */
    margin-inline: -16px;
    padding-inline: 16px;
    /* soften an edge only while there is text hidden past it */
    --fade: calc(var(--om-size) * 0.4);
    -webkit-mask-image: linear-gradient(transparent, #000 min(var(--fade-top), var(--fade)), #000 calc(100% - min(var(--fade-bottom), var(--fade))), transparent);
    mask-image: linear-gradient(transparent, #000 min(var(--fade-top), var(--fade)), #000 calc(100% - min(var(--fade-bottom), var(--fade))), transparent);
  }
  .plain {
    font-size: calc(var(--om-size) * 0.4);
    white-space: pre-line;
    color: var(--om-text);
    text-wrap: pretty;
  }
</style>
