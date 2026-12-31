import { readFileSync } from "node:fs";
import { expect, test } from "vitest";

// jsdom does not lay out CSS; guard the sizing rules directly.
test("Widget caps its card at 576px and shrinks with the source without constraining custom widths", () => {
  const source = readFileSync(new URL("./WidgetView.svelte", import.meta.url), "utf8");
  const card = /\.om-widget\s*\{([^}]+)\}/.exec(source)![1];
  expect(card).toMatch(/position:\s*absolute;/);
  expect(card).toMatch(/left:\s*12px;/);
  expect(card).toMatch(/bottom:\s*12px;/);
  expect(card).toMatch(/right:\s*max\(12px,\s*calc\(100% - 588px\)\);/);
  expect(card).not.toMatch(/(?:^|[;\s])(?:width|min-width|max-width):/);
});

test("Monitor previews Widget on the full 1920x1080 canvas at the same position as Focus", () => {
  const source = readFileSync(new URL("../panel/Monitor.svelte", import.meta.url), "utf8");
  const canvas = /\.canvas\s*\{([^}]+)\}/.exec(source)![1];
  expect(canvas).toMatch(/width:\s*1920px;/);
  expect(canvas).toMatch(/height:\s*1080px;/);
  const rule = /\.source\s*\{([^}]+)\}/.exec(source)![1];
  expect(rule).toMatch(/inset:\s*0;/);
  // No per-layout override may shrink or move either preview source.
  expect(source).not.toMatch(/\.source\.(?:focus|widget)\s*\{/);
});
