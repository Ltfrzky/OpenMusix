// @vitest-environment jsdom
import { afterEach, expect, test, vi } from "vitest";
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import type { Settings } from "../lib/types";
import { PRESETS } from "../lib/presets";
import SpotifySetup from "./SpotifySetup.svelte";
import { api } from "./api";

vi.mock("./api", () => ({
  api: {
    spotifyStatus: vi.fn(async () => ({ connected: false })),
    spotifyDisconnect: vi.fn(async () => {}),
  },
  onSpotifyStatus: vi.fn(async () => () => {}),
}));
afterEach(() => { cleanup(); vi.restoreAllMocks(); });
const settings: Settings = {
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
