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
  styles: { focus: PRESETS.spotlight, widget: PRESETS.glass }, globalOffsetMs: 0, trackOffsetMs: 0, lyricsHidden: false,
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
  const { getByRole, getByText, queryByText, rerender } = render(NowPlayingCard, { snapshot, artBase: "" });
  await fireEvent.click(getByRole("button", { name: "Reload" }));
  expect(getByText("Reload unavailable")).toBeTruthy();
  await rerender({ snapshot: { ...snapshot }, artBase: "" });
  expect(getByText("Reload unavailable")).toBeTruthy();
  await rerender({ snapshot: { ...snapshot, trackKey: "artist|next" }, artBase: "" });
  expect(queryByText("Reload unavailable")).toBeNull();
});


test("late reload errors do not follow a track change", async () => {
  let reject!: (error: string) => void;
  vi.mocked(invoke).mockImplementationOnce(() => new Promise((_, r) => { reject = r; }));
  const { getByRole, queryByText, rerender } = render(NowPlayingCard, { snapshot, artBase: "" });
  await fireEvent.click(getByRole("button", { name: "Reload" }));
  await rerender({ snapshot: { ...snapshot, trackKey: "artist|next" }, artBase: "" });
  reject("Reload unavailable");
  await new Promise((r) => setTimeout(r, 0));
  expect(queryByText("Reload unavailable")).toBeNull();
});

test("hide toggle reports the desired state and follows the snapshot", async () => {
  const onHide = vi.fn(async () => null);
  const { getByRole, rerender } = render(NowPlayingCard, { snapshot, artBase: "", onHide });
  await fireEvent.click(getByRole("checkbox", { name: "Hide lyrics for this song" }));
  expect(onHide).toHaveBeenLastCalledWith(true);
  await rerender({ snapshot: { ...snapshot, lyricsHidden: true }, artBase: "", onHide });
  expect((getByRole("checkbox") as HTMLInputElement).checked).toBe(true);
  await fireEvent.click(getByRole("checkbox"));
  expect(onHide).toHaveBeenLastCalledWith(false);
});

test("hide errors are shown and idle has no toggle", async () => {
  const onHide = vi.fn(async () => "Could not save");
  const { getByRole, queryByRole, rerender } = render(NowPlayingCard, { snapshot, artBase: "", onHide });
  await fireEvent.click(getByRole("checkbox"));
  expect(getByRole("alert").textContent).toBe("Could not save");
  expect((getByRole("checkbox") as HTMLInputElement).checked).toBe(false);
  await rerender({ snapshot: { ...snapshot, nowPlaying: null }, artBase: "", onHide });
  expect(queryByRole("checkbox")).toBeNull();
});

const synced: Snapshot = { ...snapshot, lyrics: { status: "ready", result: { kind: "synced", value: [{ timeMs: 0, text: "hi" }] } } };

test("save is only available for synced lyrics with a current track", async () => {
  const { queryByRole, rerender } = render(NowPlayingCard, { snapshot, artBase: "" });
  for (const lyrics of [
    { status: "loading" }, { status: "error" },
    { status: "ready", result: { kind: "plainOnly", value: "words" } },
    { status: "ready", result: { kind: "instrumental" } },
    { status: "ready", result: { kind: "notFound" } },
  ] as Snapshot["lyrics"][]) {
    await rerender({ snapshot: { ...snapshot, lyrics }, artBase: "" });
    expect(queryByRole("button", { name: "Save as .lrc" })).toBeNull();
  }
  await rerender({ snapshot: { ...synced, nowPlaying: null }, artBase: "" });
  expect(queryByRole("button", { name: "Save as .lrc" })).toBeNull();
  await rerender({ snapshot: synced, artBase: "" });
  expect(queryByRole("button", { name: "Save as .lrc" })).toBeTruthy();
});

test("save calls the command once while pending and reports the saved path", async () => {
  let resolve!: (path: string) => void;
  vi.mocked(invoke).mockImplementationOnce(() => new Promise<string>((r) => { resolve = r; }));
  const { getByRole, queryByRole, rerender } = render(NowPlayingCard, { snapshot: synced, artBase: "" });
  const button = getByRole("button", { name: "Save as .lrc" }) as HTMLButtonElement;
  await fireEvent.click(button);
  expect(button.disabled).toBe(true);
  await fireEvent.click(button);
  expect(invoke).toHaveBeenCalledExactlyOnceWith("save_lyrics_as_local");
  resolve("lyrics/Artist - Song.lrc");
  await new Promise((r) => setTimeout(r, 0));
  expect(getByRole("status").textContent).toContain("Saved to lyrics/Artist - Song.lrc");
  expect(button.disabled).toBe(false);
  await rerender({ snapshot: { ...synced, trackKey: "artist|next" }, artBase: "" });
  expect(queryByRole("status")).toBeNull();
});

test("save errors are inline and clear on track change", async () => {
  vi.mocked(invoke).mockRejectedValueOnce("File already exists");
  const { getByRole, queryByRole, rerender } = render(NowPlayingCard, { snapshot: synced, artBase: "" });
  await fireEvent.click(getByRole("button", { name: "Save as .lrc" }));
  expect(getByRole("alert").textContent).toBe("File already exists");
  await rerender({ snapshot: { ...synced, trackKey: "artist|next" }, artBase: "" });
  expect(queryByRole("alert")).toBeNull();
});

test.each([
  { success: true, returnToTrack: false }, { success: false, returnToTrack: false },
  { success: true, returnToTrack: true }, { success: false, returnToTrack: true },
])("late save results do not follow a track change ($success, return: $returnToTrack)", async ({ success, returnToTrack }) => {
  let finish!: () => void;
  vi.mocked(invoke).mockImplementationOnce(() => new Promise<string>((resolve, reject) => {
    finish = () => success ? resolve("old.lrc") : reject("Old error");
  }));
  const { getByRole, queryByRole, rerender } = render(NowPlayingCard, { snapshot: synced, artBase: "" });
  await fireEvent.click(getByRole("button", { name: "Save as .lrc" }));
  await rerender({ snapshot: { ...synced, trackKey: "artist|next" }, artBase: "" });
  if (returnToTrack) await rerender({ snapshot: synced, artBase: "" });
  finish();
  await new Promise((r) => setTimeout(r, 0));
  expect(queryByRole("alert")).toBeNull();
  expect(queryByRole("status")).toBeNull();
});
