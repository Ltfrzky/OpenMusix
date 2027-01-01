import { readFileSync } from "node:fs";
import { compile } from "svelte/compiler";
import { expect, test } from "vitest";

// jsdom does not lay out CSS; guard the sizing rules directly.
test("Widget geometry has zero specificity so plain custom CSS can resize, move and center the compact card", () => {
  const source = readFileSync(new URL("./WidgetView.svelte", import.meta.url), "utf8");
  const css = compile(source, { filename: "WidgetView.svelte" }).css!.code;
  const geometry = /(?:^|})\s*:where\(\.om-widget\)\s*\{([^}]+)\}/.exec(css);
  // Check compiler output: a scoped class outside :where() would beat plain custom CSS.
  expect(geometry).not.toBeNull();
  const card = geometry![1];
  expect(card).toMatch(/position:\s*absolute;/);
  expect(card).toMatch(/left:\s*12px;/);
  expect(card).toMatch(/bottom:\s*12px;/);
  expect(card).toMatch(/width:\s*min\(576px,\s*calc\(100% - 24px\)\);/);
  // The 576px includes padding, in the overlay and in the panel preview alike.
  expect(card).toMatch(/box-sizing:\s*border-box;/);
  // Lets custom auto margins center the card; an inset-derived value would collapse it under a custom `left`.
  expect(card).toMatch(/right:\s*12px;/);
  // Fit insets and custom margins without capping a wider custom `width`.
  expect(card).toMatch(/max-width:\s*-webkit-fill-available;\s*max-width:\s*stretch;/);
  expect(card).not.toMatch(/max-width:\s*\d+(?:\.\d+)?px\s*;/);
  for (const [, selector, declarations] of css.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    if (selector.includes(".om-widget") && selector.trim() !== ":where(.om-widget)") {
      expect(declarations).not.toMatch(/(?:^|;)\s*(?:position|left|right|bottom|width|box-sizing|max-width|max-height|overflow|display|flex-direction)\s*:/);
    }
  }
});

test("Widget keeps its header inside short sources and clips whole upcoming synced rows without clipping lyric shadows", () => {
  const source = readFileSync(new URL("./WidgetView.svelte", import.meta.url), "utf8");
  const css = compile(source, { filename: "WidgetView.svelte" }).css!.code;
  const card = /:where\(\.om-widget\)\s*\{([^}]+)\}/.exec(css)![1];
  // 14px, not 24px: a 12px top inset would drop the third short line on a 600x200 source.
  expect(card).toMatch(/max-height:\s*calc\(100% - 14px\);/);
  expect(card).toMatch(/overflow:\s*clip;/);
  expect(card).toMatch(/display:\s*flex;/);
  expect(card).toMatch(/flex-direction:\s*column;/);
  // A maximum, rather than a fixed height, preserves compact cards when all rows fit.
  expect(card).not.toMatch(/(?:^|;)\s*height\s*:/);

  const head = /\.head[^{}]*\{([^}]+)\}/.exec(css)![1];
  expect(head).toMatch(/flex-shrink:\s*0;/);
  const lines = /\.lines[^{}]*\{([^}]+)\}/.exec(css)![1];
  expect(lines).toMatch(/min-height:\s*0;/);
  const synced = /\.lines\.synced[^{}]*\{([^}]+)\}/.exec(css)![1];
  expect(synced).toMatch(/display:\s*flex;/);
  expect(synced).toMatch(/flex-flow:\s*column wrap;/);
  expect(synced).toMatch(/column-gap:\s*100vw;/);
  expect(synced).toMatch(/align-content:\s*flex-start;/);
  const line = /\.om-line[^{}]*\{([^}]+)\}/.exec(css)![1];
  expect(line).toMatch(/width:\s*100%;/);
  expect(line).toMatch(/box-sizing:\s*border-box;/);
  expect(line).toMatch(/flex-shrink:\s*0;/);
  // Only the card clips: the lines box must allow shadows to extend into its padding.
  expect(lines + synced).not.toMatch(/overflow(?:-[xy])?\s*:/);
  expect(lines).not.toMatch(/display:\s*flex;/);
  const [syncedBlock, fallbackBlock] = source.split('{:else if message || plainText}');
  expect(syncedBlock).toContain('class="lines synced"');
  expect(fallbackBlock).toContain('class="lines"');
  expect(fallbackBlock).not.toContain('class="lines synced"');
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
