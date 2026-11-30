// @vitest-environment jsdom
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { cleanup, render } from "@testing-library/svelte";
import { tick } from "svelte";
import type { Snapshot } from "../lib/types";
import { PRESETS } from "../lib/presets";

let receive: (s: Snapshot) => void;
let status: (connected: boolean) => void;
const dispose = vi.fn();
vi.mock("../lib/ws", () => ({
  connectSnapshots: (_url: string, onSnapshot: typeof receive, onStatus: typeof status) => {
    receive = onSnapshot; status = onStatus; return dispose;
  },
}));
import OverlayApp from "./OverlayApp.svelte";

const snapshot: Snapshot = {
  nowPlaying: { track: { title: "Song", artist: "Artist", album: null, artUrl: null, durationMs: 200000 },
    positionMs: 0, sampledAt: 0, isPlaying: true, source: "system" },
  trackKey: "artist|song", lyrics: { status: "ready", result: { kind: "instrumental" } }, mode: "focus",
  styles: { focus: PRESETS.spotlight, widget: PRESETS.glass }, globalOffsetMs: 0, trackOffsetMs: 0, lyricsHidden: false,
  showPlainLyrics: false, hideWhenIdle: false, romanize: { enabled: false, display: "below" },
  roman: null, romanMissing: [],
};
beforeEach(() => { vi.useFakeTimers(); dispose.mockClear(); });
afterEach(() => { cleanup(); vi.useRealTimers(); });

test.each([false, true])("disconnect fades after 3 seconds and a snapshot restores visibility (float=%s)", async (float) => {
  const { container, getByText } = render(OverlayApp, { wsUrl: "ws://localhost/ws", artBase: "", float });
  receive(snapshot);
  await tick();
  const root = () => container.querySelector(".om-root")!;
  expect(getByText("Song")).toBeTruthy();
  status(false);
  vi.advanceTimersByTime(2500);
  // Repeated failed reconnects must not restart the grace period.
  status(false);
  vi.advanceTimersByTime(499);
  await tick();
  expect(root().classList.contains("idle")).toBe(false);
  vi.advanceTimersByTime(1);
  await tick();
  expect(root().classList.contains("idle")).toBe(true);
  status(true);
  await tick();
  expect(root().classList.contains("idle")).toBe(true);
  receive(snapshot);
  await tick();
  expect(root().classList.contains("idle")).toBe(false);
});

test("a snapshot within the grace period cancels hiding; unmount disposes", async () => {
  const { container, unmount } = render(OverlayApp, { wsUrl: "ws://localhost/ws", artBase: "", float: false });
  receive(snapshot);
  status(false);
  vi.advanceTimersByTime(2000);
  receive(snapshot);
  vi.advanceTimersByTime(1500);
  await tick();
  expect(container.querySelector(".idle")).toBeNull();
  status(false);
  unmount();
  expect(dispose).toHaveBeenCalledOnce();
  status(false);
  expect(vi.getTimerCount()).toBe(0);
});
