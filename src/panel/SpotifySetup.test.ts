// @vitest-environment jsdom
import { afterEach, expect, test, vi } from "vitest";
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import type { Settings } from "../lib/types";
import { PRESETS } from "../lib/presets";
import SpotifySetup from "./SpotifySetup.svelte";
import { api, onSpotifyError, onSpotifyStatus } from "./api";
import { tick } from "svelte";
import { openUrl } from "@tauri-apps/plugin-opener";

vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn(async () => {}) }));
vi.mock("./api", () => ({
  api: {
    spotifyStatus: vi.fn(async () => ({ connected: false })),
    spotifyConnect: vi.fn(async () => {}),
    spotifyDisconnect: vi.fn(async () => {}),
  },
  onSpotifyStatus: vi.fn(async () => () => {}),
  onSpotifyError: vi.fn(async () => () => {}),
}));
afterEach(() => { cleanup(); vi.useRealTimers(); vi.restoreAllMocks(); });
const settings: Settings = {
  apiToken: "a".repeat(64),
  port: 7878, hotkey: "Ctrl+Alt+L", nudgeEarlierHotkey: "", nudgeLaterHotkey: "", hideLyricsHotkey: "", mode: "focus", globalOffsetMs: 0, trackOffsetsMs: {}, hiddenTracks: [],
  styles: { focus: PRESETS.spotlight, widget: PRESETS.glass }, showPlainLyrics: false, hideWhenIdle: false,
  startWithWindows: false, minimizeToTray: true, floatingWindow: false, spotifyClientId: null,
  romanize: { enabled: false, display: "below" },
};

test("disconnect failures appear while still connected", async () => {
  vi.mocked(api.spotifyStatus).mockResolvedValueOnce({ connected: true, clientIdSet: true, redirectUri: "", revoked: false });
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

const reason = "Access was denied on Spotify's page.";
const failureMessage = `Spotify was not connected. ${reason}`;
const receiveFailure = () => vi.mocked(onSpotifyError).mock.calls.at(-1)![0](reason);

test("a login failure ends the wait at once and says why", async () => {
  const view = await startWaiting();
  receiveFailure();
  await tick();
  expect((view.getByRole("button", { name: "Connect" }) as HTMLButtonElement).disabled).toBe(false);
  expect(view.getByRole("alert").textContent).toBe(failureMessage);
  await vi.advanceTimersByTimeAsync(0);
  expect(vi.getTimerCount()).toBe(0);
});

test("a login failure after Cancel is ignored", async () => {
  const view = await startWaiting();
  await fireEvent.click(view.getByRole("button", { name: "Cancel" }));
  receiveFailure();
  await tick();
  expect(view.queryByRole("alert")).toBeNull();
});

test("an earlier attempt's failure does not end an attempt that is still starting", async () => {
  const view = await startWaiting();
  await fireEvent.click(view.getByRole("button", { name: "Cancel" }));
  vi.mocked(api.spotifyConnect).mockImplementationOnce(() => new Promise<void>(() => {}));
  await fireEvent.click(view.getByRole("button", { name: "Connect" }));
  receiveFailure();
  await tick();
  expect(view.queryByRole("alert")).toBeNull();
  expect(view.getByRole("button", { name: "Waiting for browser…" })).toBeTruthy();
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

test.each(["save", "connect"])("Connect prevents duplicate attempts while %s is pending", async (stage) => {
  let resolve!: () => void;
  const pending = new Promise<void>((r) => { resolve = r; });
  const onSave = vi.fn(async () => { if (stage === "save") await pending; return null; });
  const connect = vi.mocked(api.spotifyConnect).mockClear();
  if (stage === "connect") connect.mockImplementationOnce(() => pending);
  const view = render(SpotifySetup, { settings: clientSettings, onSave });
  await tick();
  const input = view.getByPlaceholderText("Client ID");
  await fireEvent.input(input, { target: { value: "b".repeat(32) } });
  await fireEvent.keyDown(input, { key: "Enter" });
  await fireEvent.keyDown(input, { key: "Enter" });
  expect(onSave).toHaveBeenCalledTimes(1);
  expect(connect).toHaveBeenCalledTimes(stage === "connect" ? 1 : 0);
  await fireEvent.click(view.getByRole("button", { name: "Cancel" }));
  resolve();
  await tick();
  expect(view.getByRole("button", { name: "Connect" })).toBeTruthy();
  expect(connect).toHaveBeenCalledTimes(stage === "connect" ? 1 : 0);
});

test.each(["save", "connect"])("a failed %s clears waiting and allows retry", async (stage) => {
  const onSave = vi.fn(async () => stage === "save" ? "Save failed" : null);
  if (stage === "connect") vi.mocked(api.spotifyConnect).mockRejectedValueOnce("Connect failed");
  const view = render(SpotifySetup, { settings: clientSettings, onSave });
  await tick();
  await fireEvent.input(view.getByPlaceholderText("Client ID"), { target: { value: "b".repeat(32) } });
  await fireEvent.click(view.getByRole("button", { name: "Connect" }));
  await tick();
  expect(view.getByRole("alert").textContent).toContain(stage === "save" ? "Save failed" : "Connect failed");
  expect((view.getByRole("button", { name: "Connect" }) as HTMLButtonElement).disabled).toBe(false);
});

test("settings updates preserve the unsaved Client ID", async () => {
  const view = render(SpotifySetup, { settings: clientSettings, onSave: async () => null });
  const input = view.getByPlaceholderText("Client ID") as HTMLInputElement;
  await fireEvent.input(input, { target: { value: "b".repeat(32) } });
  await view.rerender({ settings: { ...clientSettings, port: 9000 } });
  expect(input.value).toBe("b".repeat(32));
  await view.rerender({ settings: { ...clientSettings, spotifyClientId: "c".repeat(32) } });
  expect(input.value).toBe("b".repeat(32));
  await fireEvent.click(view.getByRole("button", { name: "Connect" }));
  await tick();
  await view.rerender({ settings: { ...clientSettings, spotifyClientId: "d".repeat(32) } });
  expect(input.value).toBe("d".repeat(32));
});

test("status read failures appear inline, including event refreshes", async () => {
  vi.mocked(api.spotifyStatus).mockRejectedValueOnce("Status unavailable");
  const view = render(SpotifySetup, { settings, onSave: async () => null });
  expect((await view.findByRole("alert")).textContent).toContain("Status unavailable");
  vi.mocked(api.spotifyStatus).mockRejectedValueOnce("Refresh unavailable");
  vi.mocked(onSpotifyStatus).mock.calls.at(-1)![0](true);
  await tick();
  expect(await view.findByText("Refresh unavailable")).toBeTruthy();
});

test.each([false, true])("listener rejection is handled (after unmount: %s)", async (unmount) => {
  let reject!: (reason: string) => void;
  vi.mocked(onSpotifyStatus).mockImplementationOnce(() => new Promise((_resolve, r) => { reject = r; }));
  const view = render(SpotifySetup, { settings, onSave: async () => null });
  if (unmount) view.unmount();
  reject("Listener unavailable");
  await tick();
  if (!unmount) expect((await view.findByRole("alert")).textContent).toContain("Listener unavailable");
});

test("a rejected save clears waiting and preserves the Client ID draft", async () => {
  const view = render(SpotifySetup, { settings: clientSettings, onSave: vi.fn().mockRejectedValue("Save unavailable") });
  const input = view.getByPlaceholderText("Client ID") as HTMLInputElement;
  await fireEvent.input(input, { target: { value: "b".repeat(32) } });
  await fireEvent.click(view.getByRole("button", { name: "Connect" }));
  expect(await view.findByText("Save unavailable")).toBeTruthy();
  expect((view.getByRole("button", { name: "Connect" }) as HTMLButtonElement).disabled).toBe(false);
  await view.rerender({ settings: { ...clientSettings, port: 9000 } });
  expect(input.value).toBe("b".repeat(32));
});

test("listener disposal rejection is handled", async () => {
  const off = vi.fn().mockRejectedValue("Could not dispose listener");
  vi.mocked(onSpotifyStatus).mockResolvedValueOnce(off);
  const view = render(SpotifySetup, { settings, onSave: async () => null });
  await tick();
  view.unmount();
  await tick();
  expect(off).toHaveBeenCalledTimes(1);
});

test("the Client ID field has an accessible name and keeps its placeholder", async () => {
  const view = render(SpotifySetup, { settings, onSave: async () => null });
  expect(view.getByRole("textbox", { name: "Client ID" }).getAttribute("placeholder")).toBe("Client ID");
});

const dashboard = "https://developer.spotify.com/dashboard";

test("the dashboard address is a link that opens in the system browser", async () => {
  vi.mocked(openUrl).mockClear();
  const view = render(SpotifySetup, { settings, onSave: async () => null });
  const link = view.getByRole("link", { name: "developer.spotify.com/dashboard" });
  expect(link.getAttribute("href")).toBe(dashboard);
  // fireEvent returns false when the default (webview navigation) was prevented.
  expect(await fireEvent.click(link)).toBe(false);
  expect(openUrl).toHaveBeenCalledExactlyOnceWith(dashboard);
});

test("a middle click on the dashboard link cannot open a webview window", async () => {
  const view = render(SpotifySetup, { settings, onSave: async () => null });
  const link = view.getByRole("link", { name: "developer.spotify.com/dashboard" });
  expect(await fireEvent(link, new MouseEvent("auxclick", { bubbles: true, cancelable: true, button: 1 }))).toBe(false);
});

test("a failure to open the dashboard appears inline and clears on the next try", async () => {
  vi.mocked(openUrl).mockRejectedValueOnce("No browser found");
  const view = render(SpotifySetup, { settings, onSave: async () => null });
  const link = view.getByRole("link", { name: "developer.spotify.com/dashboard" });
  await fireEvent.click(link);
  expect((await view.findByRole("alert")).textContent).toBe("Could not open the dashboard. No browser found");
  await fireEvent.click(link);
  expect(view.queryByRole("alert")).toBeNull();
});

const revokedMessage = "Spotify access expired or was revoked. Press Connect again.";
const revokedStatus = { connected: false, clientIdSet: true, redirectUri: "", revoked: true };

test("a revocation from before mounting is announced and keeps the Client ID", async () => {
  vi.mocked(api.spotifyStatus).mockResolvedValueOnce(revokedStatus);
  const view = render(SpotifySetup, { settings: clientSettings, onSave: async () => null });
  expect((await view.findByRole("alert")).textContent).toBe(revokedMessage);
  expect((view.getByRole("textbox", { name: "Client ID" }) as HTMLInputElement).value).toBe("a".repeat(32));
});

test("a revocation while mounted appears on the status event", async () => {
  vi.mocked(api.spotifyStatus).mockResolvedValueOnce({ ...revokedStatus, connected: true, revoked: false });
  const view = render(SpotifySetup, { settings: clientSettings, onSave: async () => null });
  await view.findByRole("button", { name: "Disconnect" });
  vi.mocked(api.spotifyStatus).mockResolvedValueOnce(revokedStatus);
  vi.mocked(onSpotifyStatus).mock.calls.at(-1)![0](false);
  expect((await view.findByRole("alert")).textContent).toBe(revokedMessage);
});

test("no revocation notice on a fresh or disconnected card", async () => {
  vi.mocked(api.spotifyStatus).mockResolvedValueOnce({ ...revokedStatus, revoked: false });
  const view = render(SpotifySetup, { settings, onSave: async () => null });
  await tick();
  await tick();
  expect(view.queryByText(revokedMessage)).toBeNull();
});

test("starting a new login clears the revocation notice, also after Cancel", async () => {
  vi.mocked(api.spotifyStatus).mockResolvedValueOnce(revokedStatus);
  const view = render(SpotifySetup, { settings: clientSettings, onSave: async () => null });
  await view.findByText(revokedMessage);
  await fireEvent.click(view.getByRole("button", { name: "Connect" }));
  await tick();
  expect(view.queryByText(revokedMessage)).toBeNull();
  await fireEvent.click(view.getByRole("button", { name: "Cancel" }));
  expect(view.queryByText(revokedMessage)).toBeNull();
});

test("the revocation notice stays when no new login could start", async () => {
  vi.mocked(api.spotifyStatus).mockResolvedValueOnce(revokedStatus);
  vi.mocked(api.spotifyConnect).mockRejectedValueOnce("Connect failed");
  const view = render(SpotifySetup, { settings: clientSettings, onSave: async () => null });
  await view.findByText(revokedMessage);
  await fireEvent.click(view.getByRole("button", { name: "Connect" }));
  expect(await view.findByText("Connect failed")).toBeTruthy();
  expect(view.getByText(revokedMessage)).toBeTruthy();
});
