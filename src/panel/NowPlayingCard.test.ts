// @vitest-environment jsdom
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import { invoke } from "@tauri-apps/api/core";
import { PRESETS } from "../lib/presets";
import type { Snapshot } from "../lib/types";
import NowPlayingCard from "./NowPlayingCard.svelte";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => {}) }));
beforeEach(() => vi.mocked(invoke).mockReset());
afterEach(cleanup);
const snapshot: Snapshot = {
  nowPlaying: { track: { title: "Song", artist: "Artist", album: null, artUrl: null, durationMs: 200000 },
    positionMs: 0, sampledAt: 0, isPlaying: true, source: "system" },
  trackKey: "artist|song", lyrics: { status: "error" }, mode: "focus",
  styles: { focus: PRESETS.spotlight, widget: PRESETS.glass }, globalOffsetMs: 0, trackOffsetMs: 0,
  showPlainLyrics: false, hideWhenIdle: false, romanize: { enabled: false, display: "below" },
  roman: null, romanMissing: [],
};

test("reload retries the current song and disables while loading", async () => {
  const { getByRole, rerender } = render(NowPlayingCard, { snapshot, artBase: "" });
  await fireEvent.click(getByRole("button", { name: "Reload" }));
  expect(invoke).toHaveBeenCalledWith("reload_lyrics");
  await rerender({ snapshot: { ...snapshot, lyrics: { status: "loading" } }, artBase: "" });
  expect((getByRole("button", { name: "Reload" }) as HTMLButtonElement).disabled).toBe(true);
});

test("idle has no reload button", () => {
  const { queryByRole } = render(NowPlayingCard, { snapshot: { ...snapshot, nowPlaying: null }, artBase: "" });
  expect(queryByRole("button", { name: "Reload" })).toBeNull();
});

test("reload errors are shown", async () => {
  vi.mocked(invoke).mockRejectedValueOnce("Reload unavailable");
  const { getByRole, getByText } = render(NowPlayingCard, { snapshot, artBase: "" });
  await fireEvent.click(getByRole("button", { name: "Reload" }));
  expect(getByText("Reload unavailable")).toBeTruthy();
});
