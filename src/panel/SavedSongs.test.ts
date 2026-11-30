// @vitest-environment jsdom
import { afterEach, expect, test, vi } from "vitest";
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import type { Settings } from "../lib/types";

const invoke = vi.fn(async () => ({}));
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...(args as [])) }));
import SavedSongs from "./SavedSongs.svelte";

const settings = {
  trackOffsetsMs: { "artist|timed": 150, "artist|both": -100 },
  hiddenTracks: ["artist|hidden", "artist|both"],
} as unknown as Settings;

afterEach(() => { cleanup(); invoke.mockReset().mockResolvedValue({}); });

test("lists the union of saved offsets and hidden songs once with their details", () => {
  const { getByText, getAllByRole } = render(SavedSongs, { settings });
  expect(getAllByRole("listitem")).toHaveLength(3);
  expect(getByText("timed")).toBeTruthy();
  expect(getByText("hidden")).toBeTruthy();
  expect(getByText("both")).toBeTruthy();
  expect(getByText("+150 ms")).toBeTruthy();
  expect(getByText("-100 ms \u00b7 lyrics hidden")).toBeTruthy();
  expect(getByText("0 ms · lyrics hidden")).toBeTruthy();
});

test("renders nothing when no songs are saved", () => {
  const { container } = render(SavedSongs, { settings: { ...settings, trackOffsetsMs: {}, hiddenTracks: [] } });
  expect(container.querySelector("section")).toBeNull();
});

test("Forget calls the dedicated command with the exact key", async () => {
  const { getByRole } = render(SavedSongs, { settings });
  await fireEvent.click(getByRole("button", { name: "Forget artist - timed" }));
  expect(invoke).toHaveBeenCalledExactlyOnceWith("forget_track", { key: "artist|timed" });
});

test("rejected removals show an inline error and can be retried", async () => {
  invoke.mockRejectedValueOnce("Could not save settings");
  const { getByRole, queryByRole } = render(SavedSongs, { settings });
  await fireEvent.click(getByRole("button", { name: "Forget artist - timed" }));
  expect(getByRole("alert").textContent).toBe("Could not save settings");
  await fireEvent.click(getByRole("button", { name: "Forget artist - timed" }));
  expect(queryByRole("alert")).toBeNull();
});

test("Forget all runs once per unique key only after confirmation, and Cancel does nothing", async () => {
  const { getByRole, queryByRole } = render(SavedSongs, { settings });
  await fireEvent.click(getByRole("button", { name: "Forget all" }));
  expect(invoke).not.toHaveBeenCalled();
  await fireEvent.click(getByRole("button", { name: "Cancel" }));
  expect(queryByRole("button", { name: "Confirm forget all" })).toBeNull();
  expect(invoke).not.toHaveBeenCalled();
  await fireEvent.click(getByRole("button", { name: "Forget all" }));
  await fireEvent.click(getByRole("button", { name: "Confirm forget all" }));
  expect(invoke.mock.calls).toEqual([
    ["forget_track", { key: "artist|both" }],
    ["forget_track", { key: "artist|hidden" }],
    ["forget_track", { key: "artist|timed" }],
  ]);
});

test("Forget all stops on a failed save and reports the error", async () => {
  invoke.mockResolvedValueOnce({}).mockRejectedValueOnce("Disk full");
  const { getByRole } = render(SavedSongs, { settings });
  await fireEvent.click(getByRole("button", { name: "Forget all" }));
  await fireEvent.click(getByRole("button", { name: "Confirm forget all" }));
  expect(invoke).toHaveBeenCalledTimes(2);
  expect(getByRole("alert").textContent).toBe("Disk full");
});
