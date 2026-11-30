<script lang="ts">
  import type { Karaoke, LyricLine, RomanDisplay } from "../lib/types";
  import WordText from "./WordText.svelte";

  /** One lyric line with its romanization: under it, or in its place. */
  let { text, roman, display, line, karaoke = "off", positionMs = 0, endMs = null }: {
    text: string;
    roman: string | null;
    display: RomanDisplay;
    line?: LyricLine;
    karaoke?: Karaoke;
    positionMs?: number;
    endMs?: number | null;
  } = $props();
</script>

{#if roman && display === "replace"}{roman}{:else}{#if line?.text && karaoke !== "off"}<WordText {line} {karaoke} {positionMs} {endMs} />{:else}{text}{/if}{#if roman}<span class="om-roman">{roman}</span>{/if}{/if}

<style>
  .om-roman {
    display: block;
    font-size: 0.55em;
    font-weight: 500;
    opacity: 0.7;
  }
</style>
