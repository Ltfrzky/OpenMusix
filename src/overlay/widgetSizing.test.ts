import { readFileSync } from "node:fs";
import { expect, test } from "vitest";

// jsdom does not lay out CSS; guard the sizing rules directly.
test("Widget card is 576px at most, shrinks with the source and keeps its width when custom CSS moves it", () => {
  const source = readFileSync(new URL("./WidgetView.svelte", import.meta.url), "utf8");
  const card = /\.om-widget\s*\{([^}]+)\}/.exec(source)![1];
  expect(card).toMatch(/position:\s*absolute;/);
  expect(card).toMatch(/left:\s*12px;/);
  expect(card).toMatch(/bottom:\s*12px;/);
  expect(card).toMatch(/width:\s*min\(576px,\s*calc\(100% - 24px\)\);/);
  // The 576px includes padding, in the overlay and in the panel preview alike.
  expect(card).toMatch(/box-sizing:\s*border-box;/);
  // Lets custom auto margins center the card; an inset-derived value would collapse it under a custom `left`.
  expect(card).toMatch(/right:\s*12px;/);
  // A max-width would clamp a wider custom `width`.
  expect(card).not.toMatch(/max-width:/);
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
