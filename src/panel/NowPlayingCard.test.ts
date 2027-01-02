// @vitest-environment jsdom
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { cleanup, fireEvent, render, waitFor } from "@testing-library/svelte";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { PRESETS } from "../lib/presets";
import type { PackInfo, Snapshot } from "../lib/types";
import NowPlayingCard from "./NowPlayingCard.svelte";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => {}) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));
const events: Record<string, (event: { payload: any }) => void> = {};
const unlisten = vi.fn();
beforeEach(() => {
  vi.mocked(invoke).mockReset();
  vi.mocked(listen).mockReset().mockImplementation(async (name, cb) => {
    events[String(name)] = ({ payload }) => cb({ event: String(name), id: 0, payload });
    return unlisten;
  });
  unlisten.mockClear();
  for (const name of Object.keys(events)) delete events[name];
});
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

test("reload errors are announced and clear on retry and track change", async () => {
  vi.mocked(invoke).mockRejectedValueOnce("Reload unavailable");
  const { getByRole, queryByRole, rerender } = render(NowPlayingCard, { snapshot, artBase: "" });
  await fireEvent.click(getByRole("button", { name: "Reload" }));
  expect(getByRole("alert").textContent).toBe("Reload unavailable");
  await rerender({ snapshot: { ...snapshot }, artBase: "" });
  expect(getByRole("alert").textContent).toBe("Reload unavailable");
  let finish!: () => void;
  vi.mocked(invoke).mockImplementationOnce(() => new Promise<void>((resolve) => { finish = resolve; }));
  await fireEvent.click(getByRole("button", { name: "Reload" }));
  expect(queryByRole("alert")).toBeNull();
  finish();
  await waitFor(() => expect((getByRole("button", { name: "Reload" }) as HTMLButtonElement).disabled).toBe(false));
  vi.mocked(invoke).mockRejectedValueOnce("Reload unavailable");
  await fireEvent.click(getByRole("button", { name: "Reload" }));
  expect(getByRole("alert").textContent).toBe("Reload unavailable");
  await rerender({ snapshot: { ...snapshot, trackKey: "artist|next" }, artBase: "" });
  expect(queryByRole("alert")).toBeNull();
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
  expect(vi.mocked(invoke).mock.calls.filter(([command]) => command === "save_lyrics_as_local")).toEqual([["save_lyrics_as_local"]]);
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

const romanSnapshot: Snapshot = { ...snapshot, romanize: { enabled: true, display: "below" }, romanMissing: ["ja"] };
const japanese = (state: PackInfo["state"] = "notInstalled", pct = 0): PackInfo =>
  ({ id: "ja", label: "Japanese", size: 15000000, state, pct } as PackInfo);
const settle = () => new Promise((r) => setTimeout(r, 0));

function packCommands(packs: PackInfo[] = [japanese()]) {
  vi.mocked(invoke).mockImplementation(async (command) => command === "list_packs" ? packs : undefined);
}

test("mounting during an install shows progress, follows events and cancels", async () => {
  packCommands([japanese("installing", 23)]);
  const view = render(NowPlayingCard, { snapshot: romanSnapshot, artBase: "" });
  await waitFor(() => expect(view.getByText("23%")).toBeTruthy());
  expect(view.queryByRole("button", { name: "Install" })).toBeNull();
  expect(view.getByText("23%").closest('[aria-live], [role="status"]')).toBeNull();
  events["pack-progress"]({ payload: { id: "ja", pct: 47 } });
  await waitFor(() => expect(view.getByText("47%")).toBeTruthy());
  const cancel = view.getByRole("button", { name: "Cancel Japanese pack install" });
  cancel.focus();
  await fireEvent.click(cancel);
  expect(invoke).toHaveBeenCalledWith("cancel_pack_install", { id: "ja" });
  expect(view.getByRole("button", { name: "Cancel Japanese pack install" })).toBe(document.activeElement);
  expect(view.getByText("47%")).toBeTruthy();
  events["packs-changed"]({ payload: [japanese("installing", 65)] });
  await waitFor(() => expect(view.getByText("65%")).toBeTruthy());
  events["packs-changed"]({ payload: [japanese("installed")] });
  await waitFor(() => expect((view.getByRole("button", { name: "Install" }) as HTMLButtonElement).disabled).toBe(false));
  view.unmount();
  await settle();
  expect(unlisten).toHaveBeenCalledTimes(2);
});

test("a stale list cannot overwrite progress", async () => {
  let finish!: (packs: PackInfo[]) => void;
  vi.mocked(invoke).mockImplementation(() => new Promise((r) => { finish = r; }));
  const view = render(NowPlayingCard, { snapshot: romanSnapshot, artBase: "" });
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("list_packs"));
  events["pack-progress"]({ payload: { id: "ja", pct: 52 } });
  finish([japanese()]);
  await waitFor(() => expect(view.getByText("52%")).toBeTruthy());
});

test("progress for one language keeps the listed state of another", async () => {
  let finish!: (packs: PackInfo[]) => void;
  vi.mocked(invoke).mockImplementation(() => new Promise((r) => { finish = r; }));
  const view = render(NowPlayingCard, { snapshot: { ...romanSnapshot, romanMissing: ["ja", "zh"] }, artBase: "" });
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("list_packs"));
  events["pack-progress"]({ payload: { id: "zh", pct: 52 } });
  finish([japanese("installing", 23), { id: "zh", label: "Chinese", size: 1, state: "installing", pct: 5 }]);
  await waitFor(() => expect(view.getByText("23%")).toBeTruthy());
  expect(view.getByText("52%")).toBeTruthy();
  expect(view.getByRole("button", { name: "Cancel Japanese pack install" })).toBeTruthy();
  expect(view.getByRole("button", { name: "Cancel Chinese pack install" })).toBeTruthy();
  expect(view.queryByRole("button", { name: "Install" })).toBeNull();
});

test.each(["list", "listener"])("%s failure leaves Install available", async (failure) => {
  packCommands([japanese("installing", 20)]);
  if (failure === "list") vi.mocked(invoke).mockRejectedValue("offline");
  else vi.mocked(listen).mockRejectedValueOnce("offline");
  const view = render(NowPlayingCard, { snapshot: romanSnapshot, artBase: "" });
  await settle();
  if (failure === "listener") events["pack-progress"]?.({ payload: { id: "ja", pct: 30 } });
  await settle();
  expect((view.getByRole("button", { name: "Install" }) as HTMLButtonElement).disabled).toBe(false);
  expect(view.queryByRole("alert")).toBeNull();
});

test("listeners resolving after destroy are removed", async () => {
  const finish: (() => void)[] = [];
  vi.mocked(listen).mockImplementation(() => new Promise((r) => { finish.push(() => r(unlisten)); }));
  const view = render(NowPlayingCard, { snapshot: romanSnapshot, artBase: "" });
  view.unmount();
  finish.forEach((resolve) => resolve());
  await settle();
  expect(unlisten).toHaveBeenCalledTimes(2);
  expect(invoke).not.toHaveBeenCalled();
});

test("install is immediate and per language; cancel suppresses the install rejection", async () => {
  let reject!: (e: string) => void;
  vi.mocked(invoke).mockImplementation(async (command) => {
    if (command === "list_packs") return [japanese()];
    if (command === "install_pack") return new Promise((_, r) => { reject = r; });
  });
  const view = render(NowPlayingCard, { snapshot: { ...romanSnapshot, romanMissing: ["ja", "zh"] }, artBase: "" });
  await settle();
  const install = view.getAllByRole("button", { name: "Install" })[0];
  install.focus();
  await fireEvent.click(install);
  expect(view.getByText("0%")).toBeTruthy();
  expect(view.getByRole("button", { name: "Cancel Japanese pack install" })).toBe(document.activeElement);
  expect((view.getByRole("button", { name: "Install" }) as HTMLButtonElement).disabled).toBe(false);
  await fireEvent.click(view.getByRole("button", { name: "Cancel Japanese pack install" }));
  await settle();
  expect(view.getByRole("button", { name: "Cancel Japanese pack install" })).toBeTruthy();
  expect(view.getByText("0%")).toBeTruthy();
  reject("download cancelled");
  await settle();
  expect(view.queryByRole("alert")).toBeNull();
  expect(view.getAllByRole("button", { name: "Install" })).toHaveLength(2);
});

test("install errors are attributed, reset on retry and track change, and ignore late rejections", async () => {
  let reject!: (e: string) => void;
  vi.mocked(invoke).mockImplementation(async (command) => {
    if (command === "list_packs") return [japanese()];
    if (command === "install_pack") return new Promise((_, r) => { reject = r; });
  });
  const view = render(NowPlayingCard, { snapshot: romanSnapshot, artBase: "" });
  await settle();
  await fireEvent.click(view.getByRole("button", { name: "Install" }));
  reject("offline");
  await waitFor(() => expect(view.getByRole("alert").textContent).toContain("Japanese: offline"));
  await view.rerender({ snapshot: { ...romanSnapshot, globalOffsetMs: 100 }, artBase: "" });
  expect(view.getByRole("alert").textContent).toContain("Japanese: offline");
  await fireEvent.click(view.getByRole("button", { name: "Install" }));
  expect(view.queryByRole("alert")).toBeNull();
  await view.rerender({ snapshot: { ...romanSnapshot, trackKey: "next" }, artBase: "" });
  await view.rerender({ snapshot: romanSnapshot, artBase: "" });
  reject("old error");
  await settle();
  expect(view.queryByRole("alert")).toBeNull();
  await fireEvent.click(view.getByRole("button", { name: "Install" }));
  reject("another error");
  await waitFor(() => expect(view.getByRole("alert")).toBeTruthy());
  await view.rerender({ snapshot: { ...romanSnapshot, trackKey: "next" }, artBase: "" });
  expect(view.queryByRole("alert")).toBeNull();
});

test("success settles without an event and failing cancel reports its error", async () => {
  let installed = false;
  vi.mocked(invoke).mockImplementation(async (command) => {
    if (command === "list_packs") return [japanese(installed ? "installed" : "notInstalled")];
    if (command === "install_pack") installed = true;
  });
  const view = render(NowPlayingCard, { snapshot: romanSnapshot, artBase: "" });
  await settle();
  await fireEvent.click(view.getByRole("button", { name: "Install" }));
  await settle();
  expect(view.queryByText("0%")).toBeNull();
  expect((view.getByRole("button", { name: "Install" }) as HTMLButtonElement).disabled).toBe(false);
  events["pack-progress"]({ payload: { id: "ja", pct: 20 } });
  await settle();
  vi.mocked(invoke).mockImplementation(async (command) => {
    if (command === "cancel_pack_install") throw "Cannot cancel";
    return [japanese("installing", 20)];
  });
  await fireEvent.click(view.getByRole("button", { name: "Cancel Japanese pack install" }));
  expect(view.getByRole("alert").textContent).toContain("Japanese: Cannot cancel");
});


test.each(["installed", "builtIn"] as const)("a %s pack still offers plain Install when the hint remains", async (state) => {
  packCommands([japanese(state)]);
  const view = render(NowPlayingCard, { snapshot: romanSnapshot, artBase: "" });
  await settle();
  expect((view.getByRole("button", { name: "Install" }) as HTMLButtonElement).disabled).toBe(false);
});

test.each([false, true])("listener failure hides percentages and preserves a local install (late: %s)", async (late) => {
  let failListener!: (reason: string) => void;
  let finishInstall!: () => void;
  vi.mocked(listen).mockImplementationOnce(() => new Promise((_, reject) => { failListener = reject; }));
  vi.mocked(invoke).mockImplementation(async (command) => {
    if (command === "list_packs") return [japanese()];
    if (command === "install_pack") return new Promise<void>((resolve) => { finishInstall = resolve; });
  });
  const view = render(NowPlayingCard, { snapshot: romanSnapshot, artBase: "" });
  if (!late) {
    failListener("offline");
    await settle();
  }
  await fireEvent.click(view.getByRole("button", { name: "Install" }));
  if (late) {
    expect(view.getByText("0%")).toBeTruthy();
    failListener("offline");
    await settle();
  }
  expect(view.queryByText(/\d+%/)).toBeNull();
  expect(view.getByRole("button", { name: "Cancel Japanese pack install" })).toBeTruthy();
  expect(view.queryByRole("button", { name: "Install" })).toBeNull();
  await fireEvent.click(view.getByRole("button", { name: "Cancel Japanese pack install" }));
  expect(invoke).toHaveBeenCalledWith("cancel_pack_install", { id: "ja" });
  expect(view.getByRole("button", { name: "Cancel Japanese pack install" })).toBeTruthy();
  finishInstall();
  await waitFor(() => expect(view.getByRole("button", { name: "Install" })).toBeTruthy());
});

test("double-clicking Install does not cancel the new install", async () => {
  vi.mocked(invoke).mockImplementation(async (command) => {
    if (command === "list_packs") return [japanese()];
    if (command === "install_pack") return new Promise(() => {});
  });
  const view = render(NowPlayingCard, { snapshot: romanSnapshot, artBase: "" });
  await settle();
  const button = view.getByRole("button", { name: "Install" });
  await fireEvent.click(button, { detail: 1 });
  await fireEvent.click(button, { detail: 2 });
  expect(invoke).not.toHaveBeenCalledWith("cancel_pack_install", { id: "ja" });
  expect(view.getByRole("button", { name: "Cancel Japanese pack install" })).toBe(button);
  await fireEvent.click(button, { detail: 1 });
  expect(invoke).toHaveBeenCalledWith("cancel_pack_install", { id: "ja" });
});
