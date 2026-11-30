<script lang="ts">
  import type { Karaoke, LyricLine } from "../lib/types";
  import { karaokeWords, wordProgress } from "./karaoke";

  let { line, karaoke, positionMs, endMs }: {
    line: LyricLine;
    karaoke: Karaoke;
    positionMs: number;
    endMs: number | null;
  } = $props();

  const words = $derived(karaokeWords(line, karaoke, endMs));
</script>

{#if words.length}{#each words as word, i (i)}{#if word.text}<span class="om-word" style:--word-progress={wordProgress(positionMs, word.timeMs, words[i + 1]?.timeMs ?? endMs)}>{word.text}</span>{/if}{/each}{:else}{line.text}{/if}

<style>
  .om-word {
    background-image: linear-gradient(to right,
      var(--om-hl) 0%, var(--om-hl) calc(var(--word-progress) * 100%),
      var(--om-dim) calc(var(--word-progress) * 100%), var(--om-dim) 100%);
    background-clip: text;
    -webkit-background-clip: text;
    color: transparent;
  }
</style>
