// @vitest-environment jsdom
import { afterEach, expect, test, vi } from "vitest";
import { cleanup, render } from "@testing-library/svelte";
afterEach(() => { cleanup(); vi.useRealTimers(); vi.unstubAllGlobals(); });
import Overlay from "./Overlay.svelte";
import Monitor from "../panel/Monitor.svelte";
import { PRESETS } from "../lib/presets";
import type { LyricsStatus, Snapshot } from "../lib/types";

function snap(lyrics: LyricsStatus, over: Partial<Snapshot> = {}): Snapshot {
  return {
    nowPlaying: { track: { title: "Song", artist: "Artist", album: null, durationMs: 200000, artUrl: null }, positionMs: 0, sampledAt: Date.now(), isPlaying: true, source: "system" },
    lyrics, trackKey: "artist|song", mode: "focus", styles: { focus: PRESETS.spotlight, widget: PRESETS.glass },
    globalOffsetMs: 0, trackOffsetMs: 0, lyricsHidden: false, showPlainLyrics: false, hideWhenIdle: false,
    romanize: { enabled: false, display: "below" }, roman: null, romanMissing: [], ...over,
  };
}
const synced: LyricsStatus = { status: "ready", result: { kind: "synced", value: [{ timeMs: 0, text: "First line" }, { timeMs: 99999, text: "Later" }] } };

test.each([false, true])("custom CSS is inert, filtered and updated live (monitor=%s)", async (monitor) => {
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  let snapshot = snap(synced);
  snapshot.styles = { focus: { ...PRESETS.spotlight, customCss: '.om-line { color: red }' }, widget: { ...PRESETS.glass, customCss: '.om-widget { color: blue }' } };
  const view = monitor
    ? render(Monitor, { snapshot, mode: "focus", artBase: "" })
    : render(Overlay, { snapshot });
  const scope = monitor ? view.container.querySelector(".source")!.shadowRoot! : view.container;
  const element = scope.querySelector(".om-root style")!;
  expect(element.textContent).toBe('.om-line { color: red }');
  const malicious = '</style><script>window.pwned = true</script>';
  snapshot = { ...snapshot, styles: { ...snapshot.styles, focus: { ...snapshot.styles.focus, customCss: malicious } } };
  await view.rerender({ snapshot: { ...snapshot } });
  expect(scope.querySelector(".om-root style")).toBe(element);
  expect(element.textContent).toBe(malicious);
  expect(scope.querySelector("script")).toBeNull();
  snapshot = { ...snapshot, styles: { ...snapshot.styles, focus: { ...snapshot.styles.focus, customCss: '@import "remote.css"; .om-line { background: url(HTTPS://host/x) }' } } };
  await view.rerender({ snapshot: { ...snapshot } });
  expect(element.textContent).toBe('  .om-line { background:   }');
  snapshot = { ...snapshot, styles: { ...snapshot.styles, focus: { ...snapshot.styles.focus, customCss: "" } } };
  await view.rerender({ snapshot: { ...snapshot } });
  expect(scope.querySelector(".om-root style")).toBeNull();
  view.unmount();
  expect(element.isConnected).toBe(false);
});

test("preview CSS cannot hide panel buttons and keeps built-in styles and font links", async () => {
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  const builtin = document.createElement("style");
  builtin.textContent = '.om-line { font-size: 44px; font-family: "Outfit Variable" }';
  const fonts = document.createElement("link");
  fonts.rel = "stylesheet";
  fonts.href = "/assets/fonts.css";
  document.head.append(builtin, fonts);
  const button = document.createElement("button");
  button.textContent = "Reset CSS";
  document.body.append(button);
  try {
    const snapshot = snap(synced, { styles: {
      focus: { ...PRESETS.spotlight, customCss: 'button{display:none!important}' }, widget: PRESETS.glass,
    } });
    const view = render(Monitor, { snapshot, mode: "focus", artBase: "" });
    const root = view.container.querySelector(".source")!.shadowRoot!;
    expect(root.querySelector(".om-root style")?.textContent).toBe('button{display:none!important}');
    expect(root.querySelector(".om-focus .om-line")).not.toBeNull();
    expect(root.querySelector('link[rel="stylesheet"]')?.getAttribute("href")).toBe("/assets/fonts.css");
    expect([...root.querySelectorAll("style")].some((style) => style.textContent === builtin.textContent)).toBe(true);
    expect(view.container.querySelector(".om-root style")).toBeNull();
    expect(getComputedStyle(button).display).not.toBe("none");
    expect([...document.styleSheets].some((sheet) => [...sheet.cssRules].some((rule) => rule.cssText.includes("button") && rule.cssText.includes("display: none")))).toBe(false);
    builtin.textContent = '.om-line { font-size: 48px }';
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect([...root.querySelectorAll("style")].some((style) => style.textContent === builtin.textContent)).toBe(true);
    view.unmount();
  } finally { button.remove(); builtin.remove(); fonts.remove(); }
});

test("custom CSS follows pinned layout and empty defaults add no style", async () => {
  const snapshot = snap(synced);
  const view = render(Overlay, { snapshot });
  expect(view.container.querySelector(".om-root style")).toBeNull();
  const styles = { focus: { ...PRESETS.spotlight, customCss: '.om-focus { color: red }' }, widget: { ...PRESETS.glass, customCss: '.om-widget { color: blue }' } };
  await view.rerender({ snapshot: { ...snapshot, styles }, pinnedMode: "widget" });
  expect(view.container.querySelectorAll(".om-root style")).toHaveLength(1);
  expect(view.container.querySelector("style")?.textContent).toBe(styles.widget.customCss);
  await view.rerender({ snapshot: { ...snapshot, styles }, pinnedMode: "focus" });
  expect(view.container.querySelectorAll(".om-root style")).toHaveLength(1);
  expect(view.container.querySelector("style")?.textContent).toBe(styles.focus.customCss);
  const element = view.container.querySelector(".om-root style")!;
  view.unmount();
  expect(element.isConnected).toBe(false);
});

test("focus renders synced lines", () => {
  const { container, getByText } = render(Overlay, { snapshot: snap(synced) });
  expect(container.querySelector(".om-focus")).not.toBeNull();
  expect(getByText("First line")).toBeTruthy();
});
test("pinned mode overrides snapshot mode", () => {
  const { container } = render(Overlay, { snapshot: snap(synced), pinnedMode: "widget" });
  expect(container.querySelector(".om-widget")).not.toBeNull();
  expect(container.querySelector(".om-focus")).toBeNull();
});
test("instrumental label", () => {
  const { getByText } = render(Overlay, { snapshot: snap({ status: "ready", result: { kind: "instrumental" } }) });
  expect(getByText("♪ Instrumental")).toBeTruthy();
});
test("plain hidden by default", () => {
  const { getByText, queryByText } = render(Overlay, { snapshot: snap({ status: "ready", result: { kind: "plainOnly", value: "plain words" } }) });
  expect(getByText("No synced lyrics")).toBeTruthy();
  expect(queryByText("plain words")).toBeNull();
});
test("plain shown when enabled", () => {
  const { getByText } = render(Overlay, { snapshot: snap({ status: "ready", result: { kind: "plainOnly", value: "plain words" } }, { showPlainLyrics: true }) });
  expect(getByText("plain words")).toBeTruthy();
});
test("error shows no lyrics text", () => {
  const { queryByText, container } = render(Overlay, { snapshot: snap({ status: "error" }) });
  expect(queryByText("First line")).toBeNull();
  expect(container.querySelector(".om-line")).toBeNull();
});
test("idle hidden when hideWhenIdle", () => {
  const { container } = render(Overlay, { snapshot: snap(synced, { nowPlaying: null, hideWhenIdle: true }) });
  expect(container.querySelector(".om-root")).toBeNull();
});

const zh: LyricsStatus = { status: "ready", result: { kind: "synced", value: [{ timeMs: 0, text: "你好" }] } };
const on = (display: "below" | "replace") => ({ romanize: { enabled: true, display }, roman: ["nǐ hǎo"] as (string | null)[] });

test("renders roman under the line", () => {
  const { getByText } = render(Overlay, { snapshot: snap(zh, on("below")) });
  expect(getByText("你好")).toBeTruthy();
  expect(getByText("nǐ hǎo").classList.contains("om-roman")).toBe(true);
});
test("replace shows only roman", () => {
  const { getByText, queryByText } = render(Overlay, { snapshot: snap(zh, on("replace")) });
  expect(queryByText("你好")).toBeNull();
  expect(getByText("nǐ hǎo")).toBeTruthy();
});
test("replace falls back to original for null", () => {
  const { getByText } = render(Overlay, { snapshot: snap(zh, { romanize: { enabled: true, display: "replace" }, roman: [null] }) });
  expect(getByText("你好")).toBeTruthy();
});
test("null roman renders as today", () => {
  const { container } = render(Overlay, { snapshot: snap(zh) });
  expect(container.querySelector(".om-roman")).toBeNull();
});
test("plain lyrics romanized per line", () => {
  const plain: LyricsStatus = { status: "ready", result: { kind: "plainOnly", value: "你好\n再见" } };
  const { container } = render(Overlay, { snapshot: snap(plain, { showPlainLyrics: true, romanize: { enabled: true, display: "below" }, roman: ["nǐ hǎo", null] }) });
  expect(container.querySelectorAll(".plain-line").length).toBe(2);
  expect(container.querySelectorAll(".om-roman").length).toBe(1);
});
test("widget view also renders roman", () => {
  const { container } = render(Overlay, { snapshot: snap(zh, on("below")), pinnedMode: "widget" });
  expect(container.querySelector(".om-roman")?.textContent).toBe("nǐ hǎo");
});


test("hideWhenIdle hides after five paused seconds and restores on resume", async () => {
  vi.useFakeTimers();
  const playing = snap(synced, { hideWhenIdle: true });
  const paused = { ...playing, nowPlaying: { ...playing.nowPlaying!, isPlaying: false } };
  const { container, rerender } = render(Overlay, { snapshot: paused });
  await vi.advanceTimersByTimeAsync(4999);
  expect(container.querySelector(".om-root.paused")).not.toBeNull();
  await rerender({ snapshot: { ...paused } });
  await vi.advanceTimersByTimeAsync(1);
  expect(container.querySelector(".om-root")).toBeNull();
  await rerender({ snapshot: playing });
  expect(container.querySelector(".om-root")).not.toBeNull();
});

test("pause timeout is cancelled on resume and pause remains dimmed when disabled", async () => {
  vi.useFakeTimers();
  const playing = snap(synced, { hideWhenIdle: true });
  const paused = { ...playing, nowPlaying: { ...playing.nowPlaying!, isPlaying: false } };
  const { container, rerender } = render(Overlay, { snapshot: paused });
  await vi.advanceTimersByTimeAsync(4000);
  await rerender({ snapshot: playing });
  await vi.advanceTimersByTimeAsync(2000);
  expect(container.querySelector(".om-root")).not.toBeNull();
  await rerender({ snapshot: { ...paused, hideWhenIdle: false } });
  await vi.advanceTimersByTimeAsync(6000);
  expect(container.querySelector(".om-root.paused")).not.toBeNull();
});


function animationFrames() {
  const raf = vi.fn((cb: FrameRequestCallback) => setTimeout(() => cb(performance.now()), 16));
  vi.stubGlobal("requestAnimationFrame", raf);
  vi.stubGlobal("cancelAnimationFrame", (id: number) => clearTimeout(id));
  return raf;
}

test.each(["empty", "paused", "idle", "disconnected"])("animation loop stops for %s", async (state) => {
  vi.useFakeTimers();
  const raf = animationFrames();
  const snapshot = snap(state === "empty" ? { status: "ready", result: { kind: "synced", value: [] } } : synced);
  if (state === "paused") snapshot.nowPlaying!.isPlaying = false;
  if (state === "idle") snapshot.nowPlaying = null;
  render(Overlay, { snapshot, disconnected: state === "disconnected" });
  await vi.advanceTimersByTimeAsync(16);
  const calls = raf.mock.calls.length;
  await vi.advanceTimersByTimeAsync(1000);
  expect(raf).toHaveBeenCalledTimes(calls);
});

test("playing lyrics advance on time, stop on pause, and restart on resume", async () => {
  vi.useFakeTimers();
  const raf = animationFrames();
  const lyrics: LyricsStatus = { status: "ready", result: { kind: "synced", value: [
    { timeMs: 0, text: "First" }, { timeMs: 1000, text: "Second" },
  ] } };
  const snapshot = snap(lyrics);
  const { container, rerender } = render(Overlay, { snapshot });
  await vi.advanceTimersByTimeAsync(992);
  expect(container.querySelector(".om-line.current")?.textContent?.trim()).toBe("First");
  await vi.advanceTimersByTimeAsync(16);
  expect(container.querySelector(".om-line.current")?.textContent?.trim()).toBe("Second");
  const paused = { ...snapshot, nowPlaying: { ...snapshot.nowPlaying!, positionMs: 1500, sampledAt: Date.now(), isPlaying: false } };
  await rerender({ snapshot: paused });
  const calls = raf.mock.calls.length;
  await vi.advanceTimersByTimeAsync(1000);
  expect(raf).toHaveBeenCalledTimes(calls);
  await rerender({ snapshot: { ...paused, nowPlaying: { ...paused.nowPlaying, isPlaying: true, sampledAt: Date.now() } } });
  await vi.advanceTimersByTimeAsync(16);
  expect(raf.mock.calls.length).toBeGreaterThan(calls);
});


test.each(["focus", "widget"] as const)("%s hides synced lyrics and restores them from the same snapshot", async (mode) => {
  const snapshot = snap(synced, { lyricsHidden: true, mode });
  const { container, getByText, rerender } = render(Overlay, { snapshot });
  expect(container.querySelector(".om-line")).toBeNull();
  expect(getByText("Song")).toBeTruthy();
  expect(getByText("Artist")).toBeTruthy();
  await rerender({ snapshot: { ...snapshot, lyricsHidden: false } });
  expect(getByText("First line")).toBeTruthy();
});

test.each(["focus", "widget"] as const)("%s hides plain lyrics and romanization too", (mode) => {
  const snapshot = snap({ status: "ready", result: { kind: "plainOnly", value: "wrong words" } }, {
    lyricsHidden: true, mode, showPlainLyrics: true, romanize: { enabled: true, display: "replace" }, roman: ["roman words"],
  });
  const { queryByText, container } = render(Overlay, { snapshot });
  expect(queryByText("wrong words")).toBeNull();
  expect(queryByText("roman words")).toBeNull();
  expect(queryByText("No synced lyrics")).toBeNull();
  expect(container.querySelector(".om-line")).toBeNull();
});


test("paused preview stays visible and dimmed after the idle timeout", async () => {
  vi.useFakeTimers();
  const snapshot = snap(synced, { hideWhenIdle: true });
  snapshot.nowPlaying!.isPlaying = false;
  const { container } = render(Overlay, { snapshot, preview: true });
  await vi.advanceTimersByTimeAsync(6000);
  expect(container.querySelector(".om-root.preview.paused")).not.toBeNull();
});

test("pause correction immediately highlights the reported line without animation", async () => {
  vi.useFakeTimers();
  animationFrames();
  const snapshot = snap({ status: "ready", result: { kind: "synced", value: [
    { timeMs: 0, text: "First" }, { timeMs: 1000, text: "Second" },
  ] } });
  snapshot.nowPlaying!.positionMs = 1100;
  const { container, rerender } = render(Overlay, { snapshot });
  expect(container.querySelector(".om-line.current")?.textContent?.trim()).toBe("Second");
  await rerender({ snapshot: { ...snapshot, nowPlaying: { ...snapshot.nowPlaying!, positionMs: 950, isPlaying: false } } });
  expect(container.querySelector(".om-line.current")?.textContent?.trim()).toBe("First");
  await vi.advanceTimersByTimeAsync(1000);
  expect(container.querySelector(".om-line.current")?.textContent?.trim()).toBe("First");
});

const wordLyrics: LyricsStatus = { status: "ready", result: { kind: "synced", value: [
  { timeMs: 12000, text: "Hello", words: [{ timeMs: 12000, text: "Hel" }, { timeMs: 12400, text: "lo" }] },
  { timeMs: 14000, text: "Next" },
] } };
function progress(container: HTMLElement) {
  return [...container.querySelectorAll<HTMLElement>(".current .om-word")].map((el) => Number(el.style.getPropertyValue("--word-progress")));
}

test.each(["focus", "widget"] as const)("%s word fill follows clock, offsets, pause and seek", async (mode) => {
  vi.useFakeTimers();
  animationFrames();
  const snapshot = snap(wordLyrics, { mode, styles: {
    focus: { ...PRESETS.spotlight, karaoke: "words" }, widget: { ...PRESETS.glass, karaoke: "words" },
  } });
  snapshot.nowPlaying!.positionMs = 12000;
  const { container, rerender } = render(Overlay, { snapshot });
  expect(progress(container)).toEqual([0, 0]);
  await vi.advanceTimersByTimeAsync(200);
  expect(progress(container)[0]).toBeCloseTo(0.5, 1);
  expect(progress(container)[1]).toBe(0);
  const paused = { ...snapshot, nowPlaying: { ...snapshot.nowPlaying!, positionMs: 12200, sampledAt: Date.now(), isPlaying: false } };
  await rerender({ snapshot: paused });
  expect(progress(container)).toEqual([0.5, 0]);
  await vi.advanceTimersByTimeAsync(1000);
  expect(progress(container)).toEqual([0.5, 0]);
  await rerender({ snapshot: { ...paused, globalOffsetMs: 100, trackOffsetMs: 100 } });
  expect(progress(container)).toEqual([1, 0]);
  await rerender({ snapshot: { ...paused, nowPlaying: { ...paused.nowPlaying, positionMs: 12100 } } });
  expect(progress(container)).toEqual([0.25, 0]);
});

test.each(["focus", "widget"] as const)("%s estimated fill and words-only fallback", async (mode) => {
  vi.useFakeTimers();
  const lyrics: LyricsStatus = { status: "ready", result: { kind: "synced", value: [
    { timeMs: 12000, text: "One two" }, { timeMs: 14000, text: "Next" },
  ] } };
  const snapshot = snap(lyrics, { mode, styles: {
    focus: { ...PRESETS.spotlight, karaoke: "estimated" }, widget: { ...PRESETS.glass, karaoke: "estimated" },
  } });
  snapshot.nowPlaying = { ...snapshot.nowPlaying!, positionMs: 12500, isPlaying: false };
  const { container, rerender } = render(Overlay, { snapshot });
  expect(progress(container)).toEqual([0.5, 0]);
  expect(container.querySelector(".current")?.textContent?.trim()).toBe("One two");
  expect(container.querySelectorAll(".om-word")).toHaveLength(2);
  await rerender({ snapshot: { ...snapshot, styles: {
    focus: { ...PRESETS.spotlight, karaoke: "words" }, widget: { ...PRESETS.glass, karaoke: "words" },
  } } });
  expect(container.querySelector(".om-word")).toBeNull();
});

test.each(["focus", "widget"] as const)("%s off preserves original text and romanization; below spans only original", async (mode) => {
  const snapshot = snap(wordLyrics, { mode, ...on("below"), roman: ["Roman first", "Roman next"] });
  snapshot.nowPlaying = { ...snapshot.nowPlaying!, positionMs: 12200, isPlaying: false };
  const { container, rerender } = render(Overlay, { snapshot });
  expect(container.querySelector(".om-word")).toBeNull();
  expect(container.querySelector(".current")?.textContent?.trim()).toBe("HelloRoman first");
  await rerender({ snapshot: { ...snapshot, styles: {
    focus: { ...PRESETS.spotlight, karaoke: "words" }, widget: { ...PRESETS.glass, karaoke: "words" },
  } } });
  expect(progress(container)).toEqual([0.5, 0]);
  expect([...container.querySelectorAll(".om-roman")].map((el) => el.textContent)).toEqual(["Roman first", "Roman next"]);
  expect(container.querySelector(".om-roman .om-word")).toBeNull();
  await rerender({ snapshot: { ...snapshot, romanize: { enabled: true, display: "replace" }, styles: {
    focus: { ...PRESETS.spotlight, karaoke: "words" }, widget: { ...PRESETS.glass, karaoke: "words" },
  } } });
  expect(container.querySelector(".om-word")).toBeNull();
  expect(container.querySelector(".current")?.textContent?.trim()).toBe("Roman first");
});

test.each([["fits", 300], ["overflows", 2000]])("plain lyrics that %s animate only when they need to", async (_, textHeight) => {
  vi.useFakeTimers();
  const raf = animationFrames();
  let resize = () => {};
  vi.stubGlobal("ResizeObserver", class {
    constructor(cb: () => void) { resize = cb; }
    observe() {}
    disconnect() {}
  });
  const snapshot = snap({ status: "ready", result: { kind: "plainOnly", value: "plain words" } }, { showPlainLyrics: true });
  const { container, rerender } = render(Overlay, { snapshot });
  const fake = (selector: string, name: string, value: number) =>
    Object.defineProperty(container.querySelector(selector)!, name, { configurable: true, value });
  fake(".om-focus", "clientHeight", 1000);
  fake(".plain", "offsetHeight", textHeight);
  resize();
  await vi.advanceTimersByTimeAsync(100);
  if (textHeight < 720) {
    expect(raf).not.toHaveBeenCalled();
    return;
  }
  const y = () => Number(/-?[\d.]+(?=px)/.exec(container.querySelector<HTMLElement>(".plain")!.style.transform)![0]);
  const before = y();
  await vi.advanceTimersByTimeAsync(20000);
  expect(y()).toBeLessThan(before);

  // Offsets move the text too, and a paused song holds still.
  const paused = { ...snapshot, nowPlaying: { ...snapshot.nowPlaying!, positionMs: 100000, sampledAt: Date.now(), isPlaying: false } };
  await rerender({ snapshot: { ...paused, globalOffsetMs: 20000, trackOffsetMs: 30000 } });
  expect(y()).toBeCloseTo(-0.75 * (textHeight - 720));
  let calls = raf.mock.calls.length;
  await vi.advanceTimersByTimeAsync(1000);
  expect(raf).toHaveBeenCalledTimes(calls);

  for (const stop of [{ disconnected: true }, { pinnedMode: "widget" as const }]) {
    await rerender({ snapshot, disconnected: false, pinnedMode: "focus", ...stop });
    await vi.advanceTimersByTimeAsync(16);
    calls = raf.mock.calls.length;
    await vi.advanceTimersByTimeAsync(1000);
    expect(raf).toHaveBeenCalledTimes(calls);
  }
});
