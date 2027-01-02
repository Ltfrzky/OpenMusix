// @vitest-environment jsdom
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { cleanup, fireEvent, render, waitFor } from "@testing-library/svelte";
import type { PackInfo, Settings, Snapshot } from "../lib/types";
import { PRESETS } from "../lib/presets";

let packs: PackInfo[] = [];
const installPack = vi.fn(async (_id: string) => {});
const cancelPackInstall = vi.fn(async (_id: string) => {});
vi.mock("./api", () => ({
  api: {
    listPacks: vi.fn(async () => packs),
    installPack: (id: string) => installPack(id),
    removePack: vi.fn(async () => {}),
    cancelPackInstall: (id: string) => cancelPackInstall(id),
  },
  onPackProgress: vi.fn(async () => () => {}),
  onPacksChanged: vi.fn(async () => () => {}),
}));
import RomanizationSection from "./RomanizationSection.svelte";
import { api, onPackProgress, onPacksChanged } from "./api";
import NowPlayingCard from "./NowPlayingCard.svelte";

const settings: Settings = {
  apiToken: "a".repeat(64),
  port: 7878, hotkey: "Ctrl+Alt+L", nudgeEarlierHotkey: "", nudgeLaterHotkey: "", hideLyricsHotkey: "", mode: "focus", globalOffsetMs: 0, trackOffsetsMs: {}, hiddenTracks: [],
  styles: { focus: PRESETS.spotlight, widget: PRESETS.glass }, showPlainLyrics: false, hideWhenIdle: false,
  startWithWindows: false, minimizeToTray: true, floatingWindow: false, spotifyClientId: null,
  romanize: { enabled: false, display: "below" },
};
const tick = (ms = 10) => new Promise((r) => setTimeout(r, ms));

test("shows a loading status until the first pack read finishes", async () => {
  let resolve!: (value: PackInfo[]) => void;
  vi.mocked(api.listPacks).mockImplementationOnce(() => new Promise((r) => { resolve = r; }));
  const view = render(RomanizationSection, { settings, onSave: async () => null });
  expect(view.getByText("Loading language packs...").getAttribute("aria-live")).toBe("polite");
  await tick();
  resolve(packs);
  expect(await view.findByText("Chinese (pinyin)")).toBeTruthy();
  await waitFor(() => expect(view.queryByText("Loading language packs...")).toBeNull());
});

test("a rejected pack read shows a plain error and Retry recovers without registering listeners again", async () => {
  vi.mocked(api.listPacks).mockRejectedValueOnce(new Error("internal read failure"));
  const view = render(RomanizationSection, { settings, onSave: async () => null });
  expect((await view.findByRole("alert")).textContent).toContain("Couldn't load language packs. Check your connection and try again.");
  expect(view.queryByText(/internal read failure/)).toBeNull();
  await waitFor(() => expect(view.queryByText("Loading language packs...")).toBeNull());
  const registrations = [vi.mocked(onPackProgress).mock.calls.length, vi.mocked(onPacksChanged).mock.calls.length];
  const retry = view.getByRole("button", { name: "Retry" });
  retry.focus();
  expect(document.activeElement).toBe(retry);
  await fireEvent.click(retry);
  expect(await view.findByText("Chinese (pinyin)")).toBeTruthy();
  expect(view.queryByRole("alert")).toBeNull();
  await waitFor(() => expect(document.activeElement).toBe(view.getByText("Language packs")));
  expect(vi.mocked(onPackProgress).mock.calls.length).toBe(registrations[0]);
  expect(vi.mocked(onPacksChanged).mock.calls.length).toBe(registrations[1]);
});

test.each([onPackProgress, onPacksChanged])("Retry recovers a failed listener registration without duplicating the other listener (%#)", async (failedListener) => {
  const otherListener = failedListener === onPackProgress ? onPacksChanged : onPackProgress;
  vi.mocked(failedListener).mockRejectedValueOnce(new Error("internal listener failure"));
  const view = render(RomanizationSection, { settings, onSave: async () => null });
  expect((await view.findByRole("alert")).textContent).toContain("Couldn't load language packs");
  expect(view.queryByText(/internal listener failure/)).toBeNull();
  const failedCount = vi.mocked(failedListener).mock.calls.length;
  const otherCount = vi.mocked(otherListener).mock.calls.length;
  const readCount = vi.mocked(api.listPacks).mock.calls.length;
  await fireEvent.click(view.getByRole("button", { name: "Retry" }));
  expect(await view.findByText("Chinese (pinyin)")).toBeTruthy();
  expect(view.queryByRole("alert")).toBeNull();
  expect(vi.mocked(failedListener).mock.calls.length).toBe(failedCount + 1);
  expect(vi.mocked(otherListener).mock.calls.length).toBe(otherCount);
  expect(vi.mocked(api.listPacks).mock.calls.length).toBe(readCount + 1);
});

test("Retry reuses a pending listener and cleans up both listeners on unmount", async () => {
  const offProgress = vi.fn();
  const offChanged = vi.fn();
  let resolve!: (off: () => void) => void;
  vi.mocked(onPackProgress).mockImplementationOnce(() => new Promise((r) => { resolve = r; }));
  vi.mocked(onPacksChanged).mockRejectedValueOnce(new Error("offline")).mockResolvedValueOnce(offChanged);
  const view = render(RomanizationSection, { settings, onSave: async () => null });
  await view.findByRole("alert");
  const progressCount = vi.mocked(onPackProgress).mock.calls.length;
  const readCount = vi.mocked(api.listPacks).mock.calls.length;
  await fireEvent.click(view.getByRole("button", { name: "Retry" }));
  await tick();
  expect(vi.mocked(onPackProgress).mock.calls.length).toBe(progressCount);
  expect(vi.mocked(api.listPacks).mock.calls.length).toBe(readCount);
  resolve(offProgress);
  expect(await view.findByText("Chinese (pinyin)")).toBeTruthy();
  expect(view.queryByRole("alert")).toBeNull();
  view.unmount();
  await tick();
  expect(offProgress).toHaveBeenCalledTimes(1);
  expect(offChanged).toHaveBeenCalledTimes(1);
});

test("a pack-changed event during a delayed Retry read is not overwritten", async () => {
  vi.mocked(api.listPacks).mockRejectedValueOnce(new Error("offline"));
  const view = render(RomanizationSection, { settings, onSave: async () => null });
  await view.findByRole("alert");
  let resolve!: (value: PackInfo[]) => void;
  vi.mocked(api.listPacks).mockImplementationOnce(() => new Promise((r) => { resolve = r; }));
  await fireEvent.click(view.getByRole("button", { name: "Retry" }));
  await tick();
  const readCount = vi.mocked(api.listPacks).mock.calls.length;
  const retry = view.getByRole("button", { name: "Retry" }) as HTMLButtonElement;
  expect(retry.disabled).toBe(true);
  await fireEvent.click(retry);
  expect(vi.mocked(api.listPacks).mock.calls.length).toBe(readCount);
  vi.mocked(onPacksChanged).mock.calls.at(-1)![0](packs.map((p) => p.id === "zh" ? { ...p, state: "installed" } : p));
  resolve(packs);
  await tick();
  expect(view.queryByText("Download")).toBeNull();
  expect(view.getAllByText("Remove")).toHaveLength(2);
  expect(view.queryByRole("alert")).toBeNull();
  expect(view.queryByText("Loading language packs...")).toBeNull();
});

test.each(["installed", "installing"])("initial pack read cannot replace a newer %s event", async (state) => {
  let resolve!: (value: PackInfo[]) => void;
  vi.mocked(api.listPacks).mockImplementationOnce(() => new Promise((r) => { resolve = r; }));
  const view = render(RomanizationSection, { settings, onSave: async () => null });
  await tick();
  vi.mocked(onPacksChanged).mock.calls.at(-1)![0](packs.map((p) => p.id === "zh" ? { ...p, state: "installed" } : p));
  if (state === "installing") vi.mocked(onPackProgress).mock.calls.at(-1)![0]({ id: "zh", pct: 75 });
  resolve(packs);
  await tick();
  expect(view.queryByText("Download")).toBeNull();
  if (state === "installing") expect(view.getByText("75%")).toBeTruthy();
});

test("pack reads wait for both listeners to register", async () => {
  let resolve!: (off: () => void) => void;
  vi.mocked(onPackProgress).mockImplementationOnce(() => new Promise((r) => { resolve = r; }));
  vi.mocked(api.listPacks).mockClear();
  const view = render(RomanizationSection, { settings, onSave: async () => null });
  await tick();
  expect(view.getByText("Loading language packs...").getAttribute("aria-live")).toBe("polite");
  expect(api.listPacks).not.toHaveBeenCalled();
  resolve(() => {});
  await tick();
  expect(api.listPacks).toHaveBeenCalledTimes(1);
});

test("an older pack refresh cannot replace a newer refresh", async () => {
  const view = render(RomanizationSection, { settings, onSave: async () => null });
  await tick();
  let resolve!: (value: PackInfo[]) => void;
  vi.mocked(api.listPacks).mockImplementationOnce(() => new Promise((r) => { resolve = r; }));
  await fireEvent.click(view.getByText("Remove"));
  await tick();
  vi.mocked(api.listPacks).mockResolvedValueOnce(packs.map((p) => p.id === "ja" ? { ...p, state: "notInstalled" } : p));
  await fireEvent.click(view.getByText("Remove"));
  await tick();
  resolve(packs);
  await tick();
  expect(view.queryByText("Remove")).toBeNull();
});

beforeEach(() => {
  installPack.mockClear();
  cancelPackInstall.mockClear();
  packs = [
    { id: "zh", label: "Chinese (pinyin)", size: 300_000, state: "notInstalled" },
    { id: "ja", label: "Japanese (romaji)", size: 15_000_000, state: "installed" },
    { id: "ko", label: "Korean", size: 0, state: "builtIn" },
  ];
});
afterEach(() => cleanup());

test("switch saves the whole romanize object", async () => {
  const onSave = vi.fn(async () => null);
  const { getByLabelText } = render(RomanizationSection, { settings, onSave });
  await fireEvent.click(getByLabelText("Romanize Chinese, Japanese and Korean lyrics"));
  expect(onSave).toHaveBeenCalledWith({ romanize: { enabled: true, display: "below" } });
});

test("display radio saves replace", async () => {
  const onSave = vi.fn(async () => null);
  const s = { ...settings, romanize: { enabled: true, display: "below" as const } };
  const { getByLabelText } = render(RomanizationSection, { settings: s, onSave });
  await fireEvent.click(getByLabelText("Instead of the original"));
  expect(onSave).toHaveBeenCalledWith({ romanize: { enabled: true, display: "replace" } });
});

test("pack list shows rows and download installs", async () => {
  const { getByText, getAllByRole } = render(RomanizationSection, { settings, onSave: vi.fn(async () => null) });
  await tick();
  expect(getByText("Built-in")).toBeTruthy();
  expect(getByText("Remove")).toBeTruthy();
  expect(getByText("0.3 MB")).toBeTruthy();
  const download = getAllByRole("button").find((b) => b.textContent?.includes("Download"))!;
  await fireEvent.click(download);
  expect(installPack).toHaveBeenCalledWith("zh");
});

test("installing shows percent and cancel", async () => {
  packs[0] = { ...packs[0], state: "installing", pct: 62 };
  const { getByText } = render(RomanizationSection, { settings, onSave: vi.fn(async () => null) });
  await tick();
  expect(getByText("62%")).toBeTruthy();
  await fireEvent.click(getByText("Cancel"));
  expect(cancelPackInstall).toHaveBeenCalledWith("zh");
});

test("broken pack offers reinstall", async () => {
  packs[1] = { ...packs[1], state: "broken" };
  const { getByText } = render(RomanizationSection, { settings, onSave: vi.fn(async () => null) });
  await tick();
  expect(getByText("Reinstall")).toBeTruthy();
});

function snap(over: Partial<Snapshot>): Snapshot {
  return {
    nowPlaying: { track: { title: "Song", artist: "Artist", album: null, durationMs: 1, artUrl: null }, positionMs: 0, sampledAt: 0, isPlaying: true, source: "system" },
    lyrics: { status: "loading" }, trackKey: "a|s", mode: "focus", styles: { focus: PRESETS.spotlight, widget: PRESETS.glass },
    globalOffsetMs: 0, trackOffsetMs: 0, lyricsHidden: false, showPlainLyrics: false, hideWhenIdle: false,
    romanize: { enabled: true, display: "below" }, roman: null, romanMissing: [], ...over,
  };
}

test("missing pack hint appears and installs", async () => {
  const { getByText } = render(NowPlayingCard, { snapshot: snap({ romanMissing: ["ja"] }), artBase: "" });
  expect(getByText("This song is in Japanese. Install the Japanese pack to romanize it.")).toBeTruthy();
  await fireEvent.click(getByText("Install"));
  expect(installPack).toHaveBeenCalledWith("ja");
});

test("install failure from the hint is shown", async () => {
  installPack.mockRejectedValueOnce("download failed: offline");
  const { getByText, findByText } = render(NowPlayingCard, { snapshot: snap({ romanMissing: ["ja"] }), artBase: "" });
  await fireEvent.click(getByText("Install"));
  expect(await findByText("download failed: offline")).toBeTruthy();
});

test("missing pack hint hidden when romanization is off", () => {
  const { queryByText } = render(NowPlayingCard, { snapshot: snap({ romanMissing: ["ja"], romanize: { enabled: false, display: "below" } }), artBase: "" });
  expect(queryByText(/Install the Japanese pack/)).toBeNull();
});


test.each(["Download", "Remove", "Cancel"])("%s failures are announced as alerts", async (action) => {
  if (action === "Download") installPack.mockRejectedValueOnce("Download unavailable");
  if (action === "Remove") vi.mocked(api.removePack).mockRejectedValueOnce("Remove unavailable");
  if (action === "Cancel") {
    packs[0] = { ...packs[0], state: "installing", pct: 62 };
    cancelPackInstall.mockRejectedValueOnce("Cancel unavailable");
  }
  const { findByRole } = render(RomanizationSection, { settings, onSave: vi.fn(async () => null) });
  await fireEvent.click(await findByRole("button", { name: new RegExp(action) }));
  expect((await findByRole("alert")).textContent).toBe(`${action} unavailable`);
});


test("romanization save failures appear inline", async () => {
  const { getByLabelText, findByRole } = render(RomanizationSection, { settings, onSave: vi.fn(async () => "Save unavailable") });
  await fireEvent.click(getByLabelText("Romanize Chinese, Japanese and Korean lyrics"));
  expect((await findByRole("alert")).textContent).toBe("Save unavailable");
});

test.each([
  ["notInstalled", "Download"],
  ["installing", "Cancel"],
  ["installed", "Remove"],
  ["updateAvailable", "Update"],
  ["broken", "Reinstall"],
] as const)("%s buttons for two packs have distinguishable names", async (state, verb) => {
  packs = packs.slice(0, 2).map((p) => ({ id: p.id, label: p.label, size: p.size, state, pct: 1 }) as PackInfo);
  const view = render(RomanizationSection, { settings, onSave: async () => null });
  await tick();
  for (const language of ["Chinese", "Japanese"]) {
    const button = view.getByRole("button", { name: `${verb} ${language} pack` });
    expect(button.textContent).toContain(verb);
    expect(button.querySelector(".icon")?.getAttribute("aria-hidden") ?? "true").toBe("true");
  }
});
