// @vitest-environment jsdom
import { afterEach, expect, test, vi } from "vitest";
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import type { Settings } from "../lib/types";
import { PRESETS } from "../lib/presets";
import SpotifySetup from "./SpotifySetup.svelte";
import { api, onSpotifyStatus } from "./api";
import { tick } from "svelte";

vi.mock("./api", () => ({
  api: {
    spotifyStatus: vi.fn(async () => ({ connected: false })),
    spotifyConnect: vi.fn(async () => {}),
    spotifyDisconnect: vi.fn(async () => {}),
  },
  onSpotifyStatus: vi.fn(async () => () => {}),
}));
afterEach(() => { cleanup(); vi.useRealTimers(); vi.restoreAllMocks(); });
const settings: Settings = {
  apiToken: "a".repeat(64),
  port: 7878, hotkey: "Ctrl+Alt+L", nudgeEarlierHotkey: "", nudgeLaterHotkey: "", mode: "focus", globalOffsetMs: 0, trackOffsetsMs: {}, hiddenTracks: [],
  styles: { focus: PRESETS.spotlight, widget: PRESETS.glass }, showPlainLyrics: false, hideWhenIdle: false,
  startWithWindows: false, minimizeToTray: true, floatingWindow: false, spotifyClientId: null,
  romanize: { enabled: false, display: "below" },
};

test("disconnect failures appear while still connected", async () => {
  vi.mocked(api.spotifyStatus).mockResolvedValueOnce({ connected: true, clientIdSet: true, redirectUri: "" });
  vi.mocked(api.spotifyDisconnect).mockRejectedValueOnce("Disconnect unavailable");
  const { findByRole, findByText } = render(SpotifySetup, { settings, onSave: vi.fn(async () => null) });
  await fireEvent.click(await findByRole("button", { name: "Disconnect" }));
  expect(await findByText("Disconnect unavailable")).toBeTruthy();
});

test("clipboard failures appear inline", async () => {
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: vi.fn().mockRejectedValue("Clipboard unavailable") } });
  const { container, findByText } = render(SpotifySetup, { settings, onSave: vi.fn(async () => null) });
  await fireEvent.click(container.querySelector(".copyrow button")!);
  expect(await findByText("Clipboard unavailable")).toBeTruthy();
  Reflect.deleteProperty(navigator, "clipboard");
});

const clientSettings = { ...settings, spotifyClientId: "a".repeat(32) };
const retryMessage = "Spotify did not answer. Press Connect to try again.";

async function startWaiting() {
  vi.useFakeTimers();
  const view = render(SpotifySetup, { settings: clientSettings, onSave: vi.fn(async () => null) });
  await tick();
  await fireEvent.click(view.getByRole("button", { name: "Connect" }));
  await tick();
  expect((view.getByRole("button", { name: "Waiting for browser…" }) as HTMLButtonElement).disabled).toBe(true);
  return view;
}

test("Connect times out after ten minutes and allows retry", async () => {
  const view = await startWaiting();
  await vi.advanceTimersByTimeAsync(600_000 - 1);
  expect(view.queryByText(retryMessage)).toBeNull();
  await vi.advanceTimersByTimeAsync(1);
  await tick();
  expect((view.getByRole("button", { name: "Connect" }) as HTMLButtonElement).disabled).toBe(false);
  expect(view.getByRole("alert").textContent).toBe(retryMessage);
});

test("Cancel clears the wait immediately and cancels its timeout", async () => {
  const view = await startWaiting();
  await fireEvent.click(view.getByRole("button", { name: "Cancel" }));
  expect((view.getByRole("button", { name: "Connect" }) as HTMLButtonElement).disabled).toBe(false);
  await vi.advanceTimersByTimeAsync(0);
  expect(vi.getTimerCount()).toBe(0);
  await vi.advanceTimersByTimeAsync(600_000);
  await tick();
  expect(view.queryByText(retryMessage)).toBeNull();
});

test("Spotify status clears the wait and cancels its timeout", async () => {
  const view = await startWaiting();
  const receiveStatus = vi.mocked(onSpotifyStatus).mock.calls.at(-1)![0];
  receiveStatus(true);
  await tick();
  expect(view.queryByRole("button", { name: "Waiting for browser…" })).toBeNull();
  await vi.advanceTimersByTimeAsync(0);
  expect(vi.getTimerCount()).toBe(0);
  await vi.advanceTimersByTimeAsync(600_000);
  await tick();
  expect(view.queryByText(retryMessage)).toBeNull();
});

test("unmount clears both waiting and copied timeouts", async () => {
  const view = await startWaiting();
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: vi.fn().mockResolvedValue(undefined) } });
  try {
    await fireEvent.click(view.container.querySelector(".copyrow button")!);
    await vi.advanceTimersByTimeAsync(0);
    expect(vi.getTimerCount()).toBe(2);
    view.unmount();
    await vi.advanceTimersByTimeAsync(0);
    expect(vi.getTimerCount()).toBe(0);
  } finally {
    Reflect.deleteProperty(navigator, "clipboard");
  }
});

test.each(["status", "unmount"])("late connect response cannot restart waiting after %s", async (action) => {
  vi.useFakeTimers();
  let resolveConnect!: () => void;
  vi.mocked(api.spotifyConnect).mockImplementationOnce(() => new Promise<void>((resolve) => { resolveConnect = resolve; }));
  const view = render(SpotifySetup, { settings: clientSettings, onSave: vi.fn(async () => null) });
  await tick();
  await fireEvent.click(view.getByRole("button", { name: "Connect" }));
  if (action === "status") vi.mocked(onSpotifyStatus).mock.calls.at(-1)![0](true);
  else view.unmount();
  resolveConnect();
  await vi.advanceTimersByTimeAsync(0);
  await tick();
  expect(view.queryByRole("button", { name: "Waiting for browser…" })).toBeNull();
  await vi.advanceTimersByTimeAsync(0);
  expect(vi.getTimerCount()).toBe(0);
});
