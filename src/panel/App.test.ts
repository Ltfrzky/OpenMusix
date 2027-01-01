// @vitest-environment jsdom
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import type { ServerStatus, Snapshot } from "../lib/types";
import { PRESETS } from "../lib/presets";

const order: string[] = [];
let releaseListen: () => void = () => {};
let receiveSnapshot: (s: Snapshot) => void;
let receiveServerStatus: (s: ServerStatus) => void;
const settings = {
  apiToken: "a".repeat(64),
  port: 7878, hotkey: "Ctrl+Alt+L", nudgeEarlierHotkey: "", nudgeLaterHotkey: "", hideLyricsHotkey: "", mode: "widget", globalOffsetMs: 0, trackOffsetsMs: { "a|b": 300 }, hiddenTracks: ["other|song"],
  styles: { focus: PRESETS.spotlight, widget: PRESETS.glass }, showPlainLyrics: false, hideWhenIdle: false,
  startWithWindows: false, minimizeToTray: true, floatingWindow: false, spotifyClientId: null,
  romanize: { enabled: false, display: "below" },
};
const updateSettings = vi.fn(async (patch: object) => ({ ...settings, ...patch }));
let receiveHiddenTracks: (keys: string[]) => void;
const setTrackHidden = vi.fn(async (_key: string, _hidden: boolean) => {});
vi.mock("./api", () => ({
  api: {
    getSnapshot: vi.fn(async () => { order.push("getSnapshot"); return null; }),
    getSettings: vi.fn(async () => { order.push("getSettings"); return settings; }),
    serverStatus: vi.fn(async () => { order.push("serverStatus"); return { state: "running", port: 7878 }; }),
    systemFonts: vi.fn(async () => []),
    spotifyStatus: vi.fn(async () => ({ connected: false })),
    listPacks: vi.fn(async () => []),
    updateSettings: (p: object) => updateSettings(p),
    setTrackHidden: (key: string, hidden: boolean) => setTrackHidden(key, hidden),
    setMode: vi.fn(async () => {}),
    forgetTrack: vi.fn(async () => ({ ...settings, trackOffsetsMs: {} })),
  },
  onSnapshot: vi.fn((cb: (s: Snapshot) => void) => { receiveSnapshot = cb; return new Promise<() => void>((r) => { releaseListen = () => { order.push("listening"); r(() => {}); }; }); }),
  onServerStatus: vi.fn(async (cb: (s: ServerStatus) => void) => { receiveServerStatus = cb; return () => {}; }),
  onHiddenTracks: vi.fn(async (cb: (keys: string[]) => void) => { receiveHiddenTracks = cb; return () => {}; }),
  onSpotifyStatus: vi.fn(async () => () => {}),
  onSpotifyError: vi.fn(async () => () => {}),
  onPackProgress: vi.fn(async () => () => {}),
  onPacksChanged: vi.fn(async () => () => {}),
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => 0) }));
(globalThis as unknown as { ResizeObserver: unknown }).ResizeObserver ??= class { observe() {} unobserve() {} disconnect() {} };
import App from "./App.svelte";
import { api } from "./api";

beforeEach(() => { order.length = 0; setTrackHidden.mockReset().mockImplementation(async () => {}); updateSettings.mockReset().mockImplementation(async (patch: object) => ({ ...settings, ...patch })); });
afterEach(() => { cleanup(); vi.useRealTimers(); });
const tick = (ms = 10) => new Promise((r) => setTimeout(r, ms));

test.each(["save", "read", "recovery"])("an older %s reply cannot restore a revoked token", async (source) => {
  const view = render(App);
  releaseListen();
  await tick();
  let resolve!: (value: typeof settings) => void;
  const pending = new Promise<typeof settings>((r) => { resolve = r; });
  if (source === "read") {
    vi.mocked(api.getSettings).mockImplementationOnce(async () => await pending as Awaited<ReturnType<typeof api.getSettings>>);
    await fireEvent.click(view.getByRole("button", { name: "Settings" }));
  } else {
    if (source === "recovery") {
      updateSettings.mockRejectedValueOnce("Save failed");
      vi.mocked(api.getSettings).mockImplementationOnce(async () => await pending as Awaited<ReturnType<typeof api.getSettings>>);
    } else updateSettings.mockImplementationOnce(() => pending);
    await fireEvent.click(view.getByRole("button", { name: /Show read-along/ }));
    await tick();
  }
  await fireEvent.click(view.getByText("Regenerate token"));
  await fireEvent.click(view.getByRole("button", { name: "Regenerate and disconnect" }));
  await tick();
  const token = (view.getByLabelText("API token") as HTMLInputElement).value;
  expect(token).not.toBe(settings.apiToken);
  resolve(settings);
  await tick();
  expect((view.getByLabelText("API token") as HTMLInputElement).value).toBe(token);
});

test("snapshot is fetched only after the event listener is registered", async () => {
  render(App);
  await tick();
  expect(order).not.toContain("getSnapshot");
  releaseListen();
  await tick();
  expect(order.indexOf("listening")).toBeLessThan(order.indexOf("getSnapshot"));
});

test("moving a control sends only that field, never a stale full settings object", async () => {
  const { container } = render(App);
  releaseListen();
  await tick();
  await tick(50);
  const slider = container.querySelector("#global") as HTMLInputElement;
  await fireEvent.input(slider, { target: { value: "500" } });
  await tick(250);
  expect(updateSettings).toHaveBeenCalledTimes(1);
  expect(updateSettings).toHaveBeenCalledWith({ globalOffsetMs: 500 });
});


test.each([false, true])("an older save reply preserves a newer edit (already sent: %s)", async (sent) => {
  vi.useFakeTimers();
  let resolve!: (value: typeof settings) => void;
  updateSettings.mockImplementationOnce(() => new Promise((r) => { resolve = r; }));
  const { container } = render(App);
  releaseListen();
  await vi.advanceTimersByTimeAsync(10);
  const slider = container.querySelector("#global") as HTMLInputElement;
  await fireEvent.input(slider, { target: { value: "500" } });
  await vi.advanceTimersByTimeAsync(150);
  await fireEvent.input(slider, { target: { value: "900" } });
  if (sent) await vi.advanceTimersByTimeAsync(150);
  resolve({ ...settings, globalOffsetMs: 500 });
  await vi.advanceTimersByTimeAsync(0);
  expect(slider.value).toBe("900");
  expect(container.querySelector("output")?.textContent).toBe("+900 ms");
  await vi.advanceTimersByTimeAsync(150);
  expect(updateSettings).toHaveBeenLastCalledWith({ globalOffsetMs: 900 });
});


test("failed mode changes show an error and preserve the previous mode", async () => {
  vi.mocked(api.setMode).mockRejectedValueOnce("Mode unavailable");
  const { getByRole } = render(App);
  releaseListen();
  await tick();
  await fireEvent.click(getByRole("radio", { name: /Focus/ }));
  expect(getByRole("alert").textContent).toBe("Mode unavailable");
  expect(getByRole("radio", { name: /Widget/ }).getAttribute("aria-checked")).toBe("true");
});


const playing: Snapshot = {
  nowPlaying: { track: { title: "Song", artist: "Artist", album: null, durationMs: 200000, artUrl: null }, positionMs: 0, sampledAt: Date.now(), isPlaying: true, source: "system" },
  lyrics: { status: "ready", result: { kind: "notFound" } }, trackKey: "artist|song", mode: "focus",
  styles: settings.styles, globalOffsetMs: 0, trackOffsetMs: 0, lyricsHidden: false,
  showPlainLyrics: false, hideWhenIdle: false, romanize: { enabled: false, display: "below" }, roman: null, romanMissing: [],
} as Snapshot;

test("hide toggle changes only the current song and can restore it", async () => {
  const { getByRole } = render(App);
  releaseListen();
  await tick();
  receiveSnapshot(playing);
  await tick();
  await fireEvent.click(getByRole("checkbox", { name: "Hide lyrics for this song" }));
  expect(setTrackHidden).toHaveBeenLastCalledWith("artist|song", true);
  receiveSnapshot({ ...playing, lyricsHidden: true });
  await tick();
  await fireEvent.click(getByRole("checkbox", { name: "Hide lyrics for this song" }));
  expect(setTrackHidden).toHaveBeenLastCalledWith("artist|song", false);
  // A whole list from the panel's copy could undo a hotkey toggle.
  expect(updateSettings).not.toHaveBeenCalled();
});

test("a failed hide restores the checkbox and shows the error", async () => {
  setTrackHidden.mockRejectedValueOnce("Disk full");
  const view = render(App);
  releaseListen();
  await tick();
  receiveSnapshot(playing);
  await tick();
  const checkbox = view.getByRole("checkbox", { name: "Hide lyrics for this song" }) as HTMLInputElement;
  await fireEvent.click(checkbox);
  await tick();
  expect(checkbox.checked).toBe(false);
  expect(view.getByText("Disk full")).toBeTruthy();
});

test("a hotkey toggle updates open Saved songs and survives hiding another song", async () => {
  const view = render(App);
  releaseListen();
  await tick();
  receiveSnapshot(playing);
  await fireEvent.click(view.getByRole("button", { name: "Settings" }));
  await tick();
  expect(view.queryByRole("button", { name: "Forget artist - song" })).toBeNull();

  receiveHiddenTracks(["artist|song", "other|song"]);
  await tick();
  expect(view.getByRole("button", { name: "Forget artist - song" })).toBeTruthy();

  receiveSnapshot({ ...playing, trackKey: "c|d" });
  await fireEvent.click(view.getByRole("button", { name: "Live" }));
  await fireEvent.click(view.getByRole("checkbox", { name: "Hide lyrics for this song" }));
  expect(setTrackHidden).toHaveBeenLastCalledWith("c|d", true);
  expect(updateSettings).not.toHaveBeenCalled();
});

test("an older settings reply cannot undo a hotkey toggle", async () => {
  const view = render(App);
  releaseListen();
  await tick();
  let resolve!: () => void;
  vi.mocked(api.getSettings).mockImplementationOnce(() => new Promise((done) => { resolve = () => done(settings as Awaited<ReturnType<typeof api.getSettings>>); }));
  await fireEvent.click(view.getByRole("button", { name: "Settings" }));
  receiveHiddenTracks(["artist|song"]);
  resolve();
  await tick();
  expect(view.getByRole("button", { name: "Forget artist - song" })).toBeTruthy();
  expect(view.queryByRole("button", { name: "Forget other - song" })).toBeNull();
});

test("a hidden-tracks event wins over a pending Forget reply", async () => {
  type Saved = Awaited<ReturnType<typeof api.getSettings>>;
  let resolve!: (saved: Saved) => void;
  vi.mocked(api.forgetTrack).mockImplementationOnce(() => new Promise((done) => { resolve = done; }));
  const view = render(App);
  releaseListen();
  await tick();
  receiveSnapshot(playing);
  await fireEvent.click(view.getByRole("button", { name: "Settings" }));
  await fireEvent.click(view.getByRole("button", { name: "Forget a - b" }));
  receiveHiddenTracks(["artist|song"]);
  receiveSnapshot({ ...playing, lyricsHidden: true });
  await tick();
  resolve({ ...settings, trackOffsetsMs: {} } as Saved);
  await tick();
  expect(view.getByRole("button", { name: "Forget artist - song" })).toBeTruthy();
  expect(view.queryByRole("button", { name: "Forget other - song" })).toBeNull();
  expect(view.queryByRole("button", { name: "Forget a - b" })).toBeNull();
  await fireEvent.click(view.getByRole("button", { name: "Live" }));
  expect((view.getByRole("checkbox", { name: "Hide lyrics for this song" }) as HTMLInputElement).checked).toBe(true);
});

test.each(["startup", "settings"])("a hidden-tracks event during loading survives a stale %s reply", async (source) => {
  type Saved = Awaited<ReturnType<typeof api.getSettings>>;
  let resolveStartup!: (saved: Saved) => void;
  let resolveSettings!: (saved: Saved) => void;
  vi.mocked(api.getSettings).mockImplementationOnce(() => new Promise((done) => { resolveStartup = done; }));
  const view = render(App);
  releaseListen();
  await tick();
  if (source === "settings") {
    vi.mocked(api.getSettings).mockImplementationOnce(() => new Promise((done) => { resolveSettings = done; }));
  }
  await fireEvent.click(view.getByRole("button", { name: source === "settings" ? "Settings" : "Live" }));
  receiveHiddenTracks(["artist|song"]);
  await tick();
  (source === "settings" ? resolveSettings : resolveStartup)(settings as Saved);
  await tick();
  if (source === "startup") {
    // Inspect the installed startup state without replacing it with another settings read.
    vi.mocked(api.getSettings).mockImplementationOnce(() => new Promise(() => {}));
    await fireEvent.click(view.getByRole("button", { name: "Settings" }));
  }
  expect(view.getByRole("button", { name: "Forget artist - song" })).toBeTruthy();
  expect(view.queryByRole("button", { name: "Forget other - song" })).toBeNull();
  if (source === "settings") {
    resolveStartup(settings as Saved);
    await tick();
    expect(view.getByRole("button", { name: "Forget artist - song" })).toBeTruthy();
  }
});

test("style tabs preview and edit independently of the live layout", async () => {
  vi.useFakeTimers();
  vi.mocked(api.setMode).mockClear();
  const { getByRole, getByText, container } = render(App);
  releaseListen();
  await vi.advanceTimersByTimeAsync(10);
  expect(getByText("Changes apply to the live overlay right away.")).toBeTruthy();
  expect(getByRole("tab", { name: "Widget" }).getAttribute("aria-selected")).toBe("true");
  await fireEvent.click(getByRole("tab", { name: "Focus" }));
  expect(container.querySelector(".monitor .source.focus")).toBeTruthy();
  expect(getByRole("radio", { name: /Widget/ }).getAttribute("aria-checked")).toBe("true");
  receiveSnapshot({
    nowPlaying: null, trackKey: null, mode: "focus", styles: settings.styles,
    lyrics: { status: "loading" }, globalOffsetMs: 0, trackOffsetMs: 0,
    lyricsHidden: false, showPlainLyrics: false, hideWhenIdle: false,
    romanize: { enabled: false, display: "below" }, roman: null, romanMissing: [],
  });
  await vi.advanceTimersByTimeAsync(0);
  await fireEvent.click(getByRole("tab", { name: "Widget" }));
  expect(container.querySelector(".monitor .source.widget")).toBeTruthy();
  expect(getByText("Applies to Widget sources; the live layout is Focus.")).toBeTruthy();
  await fireEvent.input(getByRole("heading", { name: "Look · Widget" }).closest("section")!.querySelector("input[type=range]")!, { target: { value: "36" } });
  await vi.advanceTimersByTimeAsync(150);
  expect(updateSettings).toHaveBeenLastCalledWith({ styles: { focus: settings.styles.focus, widget: { ...settings.styles.widget, fontSizePx: 36, preset: "custom" } } });
  expect(api.setMode).not.toHaveBeenCalled();
  expect(getByRole("radio", { name: /Focus/ }).getAttribute("aria-checked")).toBe("true");
});


function liveSnapshot(mode: "focus" | "widget" = "widget"): Snapshot {
  return {
    nowPlaying: null, trackKey: null, mode, styles: settings.styles,
    lyrics: { status: "loading" }, globalOffsetMs: 0, trackOffsetMs: 0,
    lyricsHidden: false, showPlainLyrics: false, hideWhenIdle: false,
    romanize: { enabled: false, display: "below" }, roman: null, romanMissing: [],
  };
}

test("mode changes are optimistic and roll back with a live snapshot", async () => {
  let reject!: (error: string) => void;
  vi.mocked(api.setMode).mockImplementationOnce(() => new Promise((_, r) => { reject = r; }));
  const { getByRole } = render(App);
  releaseListen();
  await tick();
  receiveSnapshot(liveSnapshot());
  await tick();
  await fireEvent.click(getByRole("radio", { name: /Focus/ }));
  expect(getByRole("radio", { name: /Focus/ }).getAttribute("aria-checked")).toBe("true");
  reject("Mode unavailable");
  await tick();
  expect(getByRole("radio", { name: /Widget/ }).getAttribute("aria-checked")).toBe("true");
  expect(getByRole("alert").textContent).toBe("Mode unavailable");
});

test("successful mode replies preserve a newer server snapshot", async () => {
  let resolve!: () => void;
  vi.mocked(api.setMode).mockImplementationOnce(() => new Promise<void>((r) => { resolve = r; }));
  const { getByRole } = render(App);
  releaseListen();
  await tick();
  receiveSnapshot(liveSnapshot());
  await tick();
  await fireEvent.click(getByRole("radio", { name: /Focus/ }));
  receiveSnapshot(liveSnapshot("focus"));
  await tick();
  receiveSnapshot(liveSnapshot("widget"));
  await tick();
  resolve();
  await tick();
  expect(getByRole("radio", { name: /Widget/ }).getAttribute("aria-checked")).toBe("true");
});

test("successful mode change does not flicker back before the server snapshot arrives", async () => {
  let resolve!: () => void;
  vi.mocked(api.setMode).mockImplementationOnce(() => new Promise<void>((r) => { resolve = r; }));
  const { getByRole } = render(App);
  releaseListen();
  await tick();
  receiveSnapshot(liveSnapshot());
  await tick();
  await fireEvent.click(getByRole("radio", { name: /Focus/ }));
  resolve();
  await tick();
  expect(getByRole("radio", { name: /Focus/ }).getAttribute("aria-checked")).toBe("true");
});

test("inline save errors appear once and do not follow users to Live", async () => {
  updateSettings.mockRejectedValueOnce("Port unavailable");
  const { getByRole, getByLabelText, getAllByText, queryByText } = render(App);
  releaseListen();
  await tick();
  await fireEvent.click(getByRole("button", { name: "Settings" }));
  await fireEvent.input(getByLabelText("Local port"), { target: { value: "9000" } });
  await fireEvent.click(getByRole("button", { name: "Apply" }));
  await tick();
  expect(getAllByText("Port unavailable")).toHaveLength(1);
  await fireEvent.click(getByRole("button", { name: "Live" }));
  expect(queryByText("Port unavailable")).toBeNull();
});

test.each(["floating", "debounce"])("ignored %s save errors reach the global banner", async (path) => {
  vi.useFakeTimers();
  updateSettings.mockRejectedValueOnce("Save unavailable");
  const { getByRole, container } = render(App);
  releaseListen();
  await vi.advanceTimersByTimeAsync(10);
  if (path === "floating") await fireEvent.click(getByRole("button", { name: /Show read-along/ }));
  else await fireEvent.input(container.querySelector("#global")!, { target: { value: "500" } });
  await vi.advanceTimersByTimeAsync(200);
  expect(getByRole("alert").textContent).toBe("Save unavailable");
});


test("settings toggle failures remain inline", async () => {
  updateSettings.mockRejectedValueOnce("Autostart unavailable");
  const { getByRole, getByLabelText, getAllByText, queryByText } = render(App);
  releaseListen();
  await tick();
  await fireEvent.click(getByRole("button", { name: "Settings" }));
  await fireEvent.click(getByLabelText("Start at login"));
  await tick();
  expect(getAllByText("Autostart unavailable")).toHaveLength(1);
  await fireEvent.click(getByRole("button", { name: "Live" }));
  expect(queryByText("Autostart unavailable")).toBeNull();
});


test("saved song removal updates the settings card through the dedicated command", async () => {
  const { getByRole, queryByRole } = render(App);
  releaseListen();
  await tick();
  await fireEvent.click(getByRole("button", { name: "Settings" }));
  await fireEvent.click(getByRole("button", { name: "Forget a - b" }));
  expect(api.forgetTrack).toHaveBeenCalledWith("a|b");
  expect(queryByRole("button", { name: "Forget a - b" })).toBeNull();
  expect(getByRole("button", { name: "Forget other - song" })).toBeTruthy();
  expect(updateSettings).not.toHaveBeenCalled();
});

test("opening Settings refreshes songs saved since startup", async () => {
  const { getByRole } = render(App);
  releaseListen();
  await tick();
  vi.mocked(api.getSettings).mockResolvedValueOnce({ ...settings, trackOffsetsMs: { "fresh|song": 200 } } as Awaited<ReturnType<typeof api.getSettings>>);
  await fireEvent.click(getByRole("button", { name: "Settings" }));
  expect(getByRole("button", { name: "Forget fresh - song" })).toBeTruthy();
});


test.each(["refresh", "save"])("an older %s cannot restore a song just forgotten", async (source) => {
  const { getByRole, queryByRole } = render(App);
  releaseListen();
  await tick();
  let resolve!: () => void;
  if (source === "refresh") vi.mocked(api.getSettings).mockImplementationOnce(() => new Promise((done) => { resolve = () => done(settings as Awaited<ReturnType<typeof api.getSettings>>); }));
  else {
    updateSettings.mockImplementationOnce(() => new Promise((done) => { resolve = () => done(settings); }));
    await fireEvent.click(getByRole("button", { name: /Show read-along/ }));
  }
  await fireEvent.click(getByRole("button", { name: "Settings" }));
  await fireEvent.click(getByRole("button", { name: "Forget a - b" }));
  resolve();
  await tick();
  expect(queryByRole("button", { name: "Forget a - b" })).toBeNull();
});


test.each([false, true])("overlapping forgets remove both songs (newest reply first: %s)", async (newestFirst) => {
  type Saved = Awaited<ReturnType<typeof api.getSettings>>;
  let resolveA!: (saved: Saved) => void;
  let resolveB!: (saved: Saved) => void;
  vi.mocked(api.forgetTrack)
    .mockImplementationOnce(() => new Promise((done) => { resolveA = done; }))
    .mockImplementationOnce(() => new Promise((done) => { resolveB = done; }));
  const { getByRole, queryByRole } = render(App);
  releaseListen();
  await tick();
  await fireEvent.click(getByRole("button", { name: "Settings" }));
  await fireEvent.click(getByRole("button", { name: "Forget a - b" }));
  await fireEvent.click(getByRole("button", { name: "Live" }));
  await fireEvent.click(getByRole("button", { name: "Settings" }));
  await fireEvent.click(getByRole("button", { name: "Forget other - song" }));
  const replyA = () => resolveA({ ...settings, trackOffsetsMs: {} } as Saved);
  const replyB = () => resolveB({ ...settings, trackOffsetsMs: {}, hiddenTracks: [] } as Saved);
  (newestFirst ? replyB : replyA)();
  await tick();
  (newestFirst ? replyA : replyB)();
  await tick();
  expect(queryByRole("button", { name: "Forget a - b" })).toBeNull();
  expect(queryByRole("button", { name: "Forget other - song" })).toBeNull();
});

test("failed forgets still show the saved song error and allow retry", async () => {
  vi.mocked(api.forgetTrack).mockRejectedValueOnce("Could not forget song");
  const { getByRole, queryByRole } = render(App);
  releaseListen();
  await tick();
  await fireEvent.click(getByRole("button", { name: "Settings" }));
  await fireEvent.click(getByRole("button", { name: "Forget a - b" }));
  expect(getByRole("alert").textContent).toBe("Could not forget song");
  expect(getByRole("button", { name: "Forget a - b" }).hasAttribute("disabled")).toBe(false);
  await fireEvent.click(getByRole("button", { name: "Forget a - b" }));
  expect(queryByRole("button", { name: "Forget a - b" })).toBeNull();
});

test("failed startup settings show an error and can be retried", async () => {
  vi.mocked(api.getSettings).mockRejectedValueOnce("IPC unavailable");
  const { getByRole, queryByRole, queryByText, container } = render(App);
  releaseListen();
  await tick();
  expect(getByRole("alert").textContent).toContain("Could not load settings: IPC unavailable");
  expect(queryByText("Loading…")).toBeNull();
  await fireEvent.click(getByRole("button", { name: "Retry" }));
  await tick();
  expect(container.querySelector(".live")).not.toBeNull();
  expect(queryByRole("alert")).toBeNull();
  expect(queryByRole("button", { name: "Retry" })).toBeNull();
});

test.each(["getSnapshot", "serverStatus"] as const)("failed startup %s shows an error without blocking settings", async (read) => {
  vi.mocked(api[read]).mockRejectedValueOnce("Read unavailable");
  const { getByRole, container } = render(App);
  releaseListen();
  await tick();
  expect(getByRole("alert").textContent).toContain("Read unavailable");
  expect(container.querySelector(".live")).not.toBeNull();
});

test("retry repeats all startup reads and ignores an older failure", async () => {
  let rejectSnapshot!: (error: string) => void;
  vi.mocked(api.getSnapshot).mockImplementationOnce(() => new Promise((_, reject) => { rejectSnapshot = reject; }));
  vi.mocked(api.getSettings).mockRejectedValueOnce("IPC unavailable");
  vi.mocked(api.serverStatus).mockResolvedValueOnce({ state: "running", port: 9999 });
  const { getByRole, queryByRole, getByText } = render(App);
  releaseListen();
  await tick();
  await fireEvent.click(getByRole("button", { name: "Retry" }));
  await tick();
  getByText("Overlay live on :7878");
  rejectSnapshot("Old snapshot failure");
  await tick();
  expect(queryByRole("alert")).toBeNull();
});

test("a delayed startup read cannot replace a newer server status event", async () => {
  let resolveStatus!: (status: ServerStatus) => void;
  vi.mocked(api.serverStatus).mockImplementationOnce(() => new Promise((resolve) => { resolveStatus = resolve; }));
  const { getByText } = render(App);
  releaseListen();
  await tick();
  receiveServerStatus({ state: "running", port: 9000 });
  await tick();
  resolveStatus({ state: "running", port: 7878 });
  await tick();
  getByText("Overlay live on :9000");
});


test("regeneration keeps confirmed token when saving and settings recovery both reject", async () => {
  const writeText = vi.fn(async () => {});
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
  const view = render(App);
  releaseListen();
  await tick(30);
  let reject!: (reason: unknown) => void;
  updateSettings.mockImplementationOnce(() => new Promise((_resolve, r) => { reject = r; }));
  vi.mocked(api.getSettings).mockRejectedValueOnce("Reload failed");
  await fireEvent.click(view.getByText("Regenerate token"));
  await fireEvent.click(view.getByRole("button", { name: "Regenerate and disconnect" }));
  const token = view.getByLabelText("API token") as HTMLInputElement;
  expect(token.value).toBe(settings.apiToken);
  expect((view.getByText("Copy token") as HTMLButtonElement).disabled).toBe(true);
  expect((view.getByText("Copy API URL") as HTMLButtonElement).disabled).toBe(true);
  reject("Disk full");
  await tick(30);
  expect(token.value).toBe(settings.apiToken);
  await fireEvent.click(view.getByText("Copy token"));
  expect(writeText).toHaveBeenLastCalledWith(settings.apiToken);
  await fireEvent.click(view.getByText("Copy API URL"));
  expect(writeText).toHaveBeenLastCalledWith("ws://127.0.0.1:7878/api/v1/ws?token=" + settings.apiToken);
});

test("nav buttons are named by their visible words and decorative icons are hidden", async () => {
  const { getByRole, container } = render(App);
  await tick();
  expect(getByRole("button", { name: "Live" })).toBeTruthy();
  expect(getByRole("button", { name: "Settings" })).toBeTruthy();
  for (const icon of container.querySelectorAll(".rail .icon")) expect(icon.closest("[aria-hidden=true]")).toBeTruthy();
});

test("the port banner icon is hidden from screen readers", async () => {
  vi.mocked(api.serverStatus).mockResolvedValueOnce({ state: "portInUse", port: 7878 });
  const { getByRole } = render(App);
  await tick();
  expect(getByRole("alert").querySelector(".icon")?.getAttribute("aria-hidden")).toBe("true");
});
