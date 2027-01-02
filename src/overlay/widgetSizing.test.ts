// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { compile } from "svelte/compiler";
import { afterEach, expect, test, vi } from "vitest";
import { cleanup, render, waitFor } from "@testing-library/svelte";
import WidgetView from "./WidgetView.svelte";
import { PRESETS } from "../lib/presets";

afterEach(() => { cleanup(); vi.restoreAllMocks(); vi.unstubAllGlobals(); });

// jsdom does not lay out CSS; guard the sizing rules directly.
test("Widget geometry has zero specificity so plain custom CSS can resize, move and center the compact card", () => {
  const source = readFileSync(resolve("src/overlay/WidgetView.svelte"), "utf8");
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
    if (selector.includes(".om-widget") && !selector.includes(".om-widget ") && selector.trim() !== ":where(.om-widget)") {
      expect(declarations).not.toMatch(/(?:^|;)\s*(?:position|left|right|bottom|width|box-sizing|max-width|max-height|overflow|display|flex-direction)\s*:/);
    }
  }
});

test("Widget keeps its header inside short sources and clips whole upcoming synced rows without clipping card decorations", () => {
  const source = readFileSync(resolve("src/overlay/WidgetView.svelte"), "utf8");
  const css = compile(source, { filename: "WidgetView.svelte" }).css!.code;
  const card = /:where\(\.om-widget\)\s*\{([^}]+)\}/.exec(css)![1];
  // 14px, not 24px: a 12px top inset would drop the third short line on a 600x200 source.
  expect(card).toMatch(/max-height:\s*calc\(100% - 14px\);/);
  expect(card).toMatch(/display:\s*flex;/);
  expect(card).toMatch(/flex-direction:\s*column;/);
  // A maximum, rather than a fixed height, preserves compact cards when all rows fit.
  expect(card).not.toMatch(/(?:^|;)\s*height\s*:/);

  const head = /\.head[^{}]*\{([^}]+)\}/.exec(css)![1];
  expect(head).toMatch(/flex-shrink:\s*0;/);
  // Match compiled selectors exactly: all new layout rules must stay inside :where(),
  // without a Svelte scope class, and target only Widget descendants, never Focus.
  const lines = /(?:^|})\s*:where\(\.om-widget \.lines\)\s*\{([^}]+)\}/.exec(css)?.[1];
  expect(lines).toBeDefined();
  expect(lines).toMatch(/min-height:\s*0;/);
  expect(lines).toMatch(/clip-path:\s*inset\(-40px -40px -16px\);/);
  expect(lines).toMatch(/margin-top:\s*10px;/);
  expect(lines).toMatch(/position:\s*relative;/);
  expect(css).not.toMatch(/(?:column-[\w-]+|break-inside)\s*:/);
  for (const [, selector, declarations] of css.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    if (selector.includes(".om-widget") || selector.includes(".lines")) {
      expect(declarations).not.toMatch(/(?:^|;)\s*overflow(?:-[\w-]+)?\s*:/);
    }
    if (selector.includes(".om-line")) {
      expect(declarations).not.toMatch(/(?:^|;)\s*(?:width|min-width|max-width|box-sizing|flex[\w-]*)\s*:/);
    }
    if (selector.includes(".lines")) {
      expect(selector.trim()).toBe(":where(.om-widget .lines)");
      expect(declarations).not.toMatch(/(?:^|;)\s*(?:display|flex[\w-]*)\s*:/);
    }
  }
  const [syncedBlock, fallbackBlock] = source.split('{:else if message || plainText}');
  expect(syncedBlock).toContain('class="lines" use:fitLines');
  expect(syncedBlock).toMatch(/<div class="lines" use:fitLines>\s*<!--[\s\S]*?-->\s*\{#each visible[\s\S]*\{\/each\}\s*<\/div>/);
  expect(source).not.toMatch(/class="(?:flow|lines synced)"/);
  expect(fallbackBlock).toContain('class="lines"');
  expect(fallbackBlock).not.toContain('use:fitLines');
});

test("Widget hides upcoming lines that do not fit and restores them on resize and lyric updates", async () => {
  let height = 80;
  let currentHeight = 120;
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockImplementation(() => height);
  vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockImplementation(function (this: HTMLElement) {
    return this === this.parentElement?.firstElementChild ? currentHeight : 40;
  });
  vi.spyOn(HTMLElement.prototype, "offsetTop", "get").mockImplementation(function (this: HTMLElement) {
    const index = [...this.parentElement!.children].indexOf(this);
    return index === 0 ? 0 : currentHeight + (index - 1) * 40;
  });
  let resize = () => {};
  const observe = vi.fn();
  const disconnect = vi.fn();
  const mutationDisconnect = vi.spyOn(MutationObserver.prototype, "disconnect");
  vi.stubGlobal("ResizeObserver", class {
    constructor(callback: () => void) { resize = callback; }
    observe = observe;
    disconnect = disconnect;
  });
  const props = {
    lines: ["Current", "Next", "Later", "Last"].map((text, i) => ({ text, timeMs: i * 1000 })),
    index: 0, style: { ...PRESETS.glass, lineCount: 3 },
    track: { title: "Song", artist: "Artist", album: null, durationMs: 10000, artUrl: null },
    message: null, plainText: null, artUrl: null,
  };
  const { container, rerender, unmount } = render(WidgetView, props);
  const rows = () => [...container.querySelectorAll<HTMLElement>(".om-line")];
  const visibility = () => rows().map((row) => row.style.visibility);
  expect(visibility()).toEqual(["", "hidden", "hidden"]);
  expect(observe).toHaveBeenCalledWith(container.querySelector(".lines"));
  for (const row of rows()) expect(observe).toHaveBeenCalledWith(row);

  currentHeight = 30;
  resize();
  expect(visibility()).toEqual(["", "", "hidden"]);
  height = 109; // Allow a one-pixel rounding difference at the bottom edge.
  resize();
  expect(visibility()).toEqual(["", "", ""]);

  height = 50;
  await rerender({ ...props, index: 1 });
  await waitFor(() => expect(visibility()).toEqual(["", "hidden", "hidden"]));
  expect(rows()[0].textContent?.trim()).toBe("Next");
  expect(observe).toHaveBeenCalledWith(rows()[2]);
  height = 110;
  await rerender({ ...props, index: 2 });
  await waitFor(() => expect(visibility()).toEqual(["", ""]));
  mutationDisconnect.mockClear();
  unmount();
  expect(disconnect).toHaveBeenCalledOnce();
  expect(mutationDisconnect).toHaveBeenCalledOnce();
  const calls = observe.mock.calls.length;
  await Promise.resolve();
  expect(observe).toHaveBeenCalledTimes(calls);
});

test("Widget can fit lines without ResizeObserver in jsdom", () => {
  vi.stubGlobal("ResizeObserver", undefined);
  const { container } = render(WidgetView, {
    lines: [{ timeMs: 0, text: "Current" }], index: 0, style: PRESETS.glass,
    track: { title: "Song", artist: "Artist", album: null, durationMs: 10000, artUrl: null },
    message: null, plainText: null, artUrl: null,
  });
  expect(container.querySelector<HTMLElement>(".om-line")!.style.visibility).toBe("");
});

test("Monitor previews Widget on the full 1920x1080 canvas at the same position as Focus", () => {
  const source = readFileSync(resolve("src/panel/Monitor.svelte"), "utf8");
  const canvas = /\.canvas\s*\{([^}]+)\}/.exec(source)![1];
  expect(canvas).toMatch(/width:\s*1920px;/);
  expect(canvas).toMatch(/height:\s*1080px;/);
  const rule = /\.source\s*\{([^}]+)\}/.exec(source)![1];
  expect(rule).toMatch(/inset:\s*0;/);
  // No per-layout override may shrink or move either preview source.
  expect(source).not.toMatch(/\.source\.(?:focus|widget)\s*\{/);
});
