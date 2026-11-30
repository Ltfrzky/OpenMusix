export function lineLook(i: number, anchor: number, lineCount: number): { scale: number; opacity: number } {
  const n = Math.max(1, lineCount);
  const before = Math.floor((n - 1) / 2);
  const after = n - 1 - before;
  if (i < anchor - before || i > anchor + after) return { scale: 0.6, opacity: 0 };
  const d = Math.abs(i - anchor);
  const [scale, opacity] = d === 0 ? [1, 1] : d === 1 ? [0.82, 0.55] : d === 2 ? [0.7, 0.35] : [0.6, 0.2];
  return { scale, opacity };
}
