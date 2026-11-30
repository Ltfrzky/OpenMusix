import type { Karaoke, LyricLine, LyricWord } from "../lib/types";

/** Real word stamps take priority. Estimation divides the line equally among words. */
export function karaokeWords(line: LyricLine, mode: Karaoke, endMs: number | null): LyricWord[] {
  if (mode === "off") return [];
  if (line.words?.length) return line.words;
  if (mode !== "estimated") return [];
  const parts = line.text.match(/\S+\s*|\s+/g) ?? [];
  const duration = Math.max(0, (endMs ?? line.timeMs) - line.timeMs);
  return parts.map((text, i) => ({ text, timeMs: line.timeMs + duration * i / parts.length }));
}

/** Unknown or zero-length intervals fill at their stamp; never emit NaN or exceed 0..1. */
export function wordProgress(positionMs: number, startMs: number, endMs: number | null): number {
  if (positionMs < startMs) return 0;
  if (endMs === null || endMs <= startMs) return 1;
  return Math.min(1, (positionMs - startMs) / (endMs - startMs));
}
