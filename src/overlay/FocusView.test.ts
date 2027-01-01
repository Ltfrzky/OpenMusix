// @vitest-environment jsdom
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { cleanup, render } from "@testing-library/svelte";
import { tick } from "svelte";
import FocusView from "./FocusView.svelte";
import { PRESETS } from "../lib/presets";

let resize: () => void;
const disconnect = vi.fn();
const observe = vi.fn();
beforeEach(() => {
  vi.stubGlobal("ResizeObserver", class {
    constructor(cb: () => void) { resize = cb; }
    observe = observe;
    disconnect = disconnect;
  });
  disconnect.mockClear();
  observe.mockClear();
});
afterEach(() => { cleanup(); Reflect.deleteProperty(document, "fonts"); vi.unstubAllGlobals(); });

const props = {
  lines: [{ timeMs: 0, text: "First" }, { timeMs: 1000, text: "Active" }],
  index: 1, style: PRESETS.spotlight, track: { title: "Song", artist: "Artist", album: null, durationMs: null, artUrl: null },
  message: null, plainText: null,
};
function geometry(el: Element, top: number, height: number) {
  Object.defineProperties(el, {
    offsetTop: { configurable: true, value: top },
    offsetHeight: { configurable: true, value: height },
  });
}
function centered(column: HTMLElement, line: HTMLElement) {
  const offset = Number(/translateY\((-?[\d.]+)px\)/.exec(column.style.transform)![1]);
  expect(Math.abs(offset + line.offsetTop + line.offsetHeight / 2)).toBeLessThanOrEqual(1);
}

test("same-index font size and romanization changes recenter the active line", async () => {
  const { container, rerender, unmount } = render(FocusView, props);
  const column = container.querySelector(".column") as HTMLElement;
  const line = container.querySelector(".current") as HTMLElement;
  expect(observe).toHaveBeenCalledWith(column);
  expect(observe).toHaveBeenCalledWith(line);
  geometry(line, 100, 40);
  resize();
  await tick();
  centered(column, line);
  await rerender({ ...props, style: { ...props.style, fontSizePx: 80 } });
  geometry(line, 180, 70);
  resize();
  await tick();
  centered(column, line);
  await rerender({ ...props, roman: ["First roman", "Active roman"] });
  geometry(line, 240, 120);
  resize();
  await tick();
  centered(column, line);
  unmount();
  expect(disconnect).toHaveBeenCalled();
});

test("font readiness remeasures and does nothing after destroy", async () => {
  let ready!: () => void;
  Object.defineProperty(document, "fonts", { configurable: true, value: { ready: new Promise<void>((r) => { ready = r; }) } });
  const { container, unmount } = render(FocusView, props);
  const line = container.querySelector(".current") as HTMLElement;
  const column = container.querySelector(".column") as HTMLElement;
  geometry(line, 200, 60);
  ready();
  await tick();
  centered(column, line);
  const offsetTop = vi.fn(() => 500);
  Object.defineProperty(line, "offsetTop", { configurable: true, get: offsetTop });
  unmount();
  offsetTop.mockClear();
  resize();
  await tick();
  expect(offsetTop).not.toHaveBeenCalled();
});

test.each([4, 7])("lineCount %i shows exactly that many lines", (lineCount) => {
  const { container } = render(FocusView, {
    ...props,
    lines: Array.from({ length: 20 }, (_, i) => ({ timeMs: i * 1000, text: String(i) })),
    index: 10,
    style: { ...props.style, lineCount },
  });
  const lines = Array.from(container.querySelectorAll<HTMLElement>(".om-line"));
  expect(lines).toHaveLength(20);
  expect(lines.filter((line) => Number(line.style.opacity) > 0)).toHaveLength(lineCount);
});

test("before the first lyric, the first line keeps its dimmed look", () => {
  const { container } = render(FocusView, { ...props, index: -1 });
  const first = container.querySelector<HTMLElement>(".om-line")!;
  expect(first.style.transform).toBe("scale(0.82)");
  expect(first.style.opacity).toBe("0.55");
});

const plainProps = {
  ...props, lines: [], index: -1, message: "No synced lyrics", plainText: "one\ntwo",
  track: { ...props.track, durationMs: 100000 }, positionMs: 0,
};
/** Fake layout: a 1000px stage (720px between the fades) and the lyrics starting 200px into the block. */
function plainLayout(container: Element, textHeight: number) {
  Object.defineProperty(container.querySelector(".om-focus")!, "clientHeight", { configurable: true, value: 1000 });
  geometry(container.querySelector(".plain-window")!, 200, 0);
  geometry(container.querySelector(".plain")!, 0, textHeight);
  resize();
  return tick();
}
const shift = (container: Element) => container.querySelector<HTMLElement>(".plain")!.style.transform;

test("plain lyrics that fit stay centred and still", async () => {
  const { container } = render(FocusView, { ...plainProps, positionMs: 50000 });
  await plainLayout(container, 520);
  expect(container.querySelector(".info.tall")).toBeNull();
  expect(shift(container)).toBe("");
});

test.each([null, ["one roman", "two roman"]])("long plain lyrics scroll with playback (roman=%s)", async (roman) => {
  const base = { ...plainProps, roman };
  const { container, rerender } = render(FocusView, base);
  await plainLayout(container, 1520);
  expect(container.querySelector(".info.tall")).not.toBeNull();
  expect(shift(container)).toBe("translateY(0px)");
  for (const [positionMs, y] of [[-500, 0], [50000, -500], [100000, -1000], [120000, -1000]]) {
    await rerender({ ...base, positionMs });
    expect(shift(container)).toBe(`translateY(${y}px)`);
  }
});

test("long plain lyrics stay at the top without a duration", async () => {
  const { container } = render(FocusView, { ...plainProps, positionMs: 50000, track: { ...props.track, durationMs: null } });
  await plainLayout(container, 1520);
  expect(container.querySelector(".info.tall")).not.toBeNull();
  expect(shift(container)).toBe("translateY(0px)");
});

test("plain lyrics are re-measured on resize", async () => {
  const { container } = render(FocusView, { ...plainProps, positionMs: 100000 });
  await plainLayout(container, 1520);
  expect(observe).toHaveBeenCalledWith(container.querySelector(".plain"));
  await plainLayout(container, 300);
  expect(container.querySelector(".info.tall")).toBeNull();
  expect(shift(container)).toBe("");
});
