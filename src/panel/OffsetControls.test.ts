// @vitest-environment jsdom
import { afterEach, expect, test, vi } from "vitest";
import { cleanup, fireEvent, render } from "@testing-library/svelte";

const invoke = vi.fn(async () => 0);
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...(a as [])) }));
import OffsetControls from "./OffsetControls.svelte";

afterEach(() => { cleanup(); invoke.mockClear(); });

test("nudge buttons call command with ±100", async () => {
  const { getByRole } = render(OffsetControls, { globalOffsetMs: 0, trackOffsetMs: 0, hasTrack: true, onGlobal: () => {} });
  await fireEvent.click(getByRole("button", { name: "+100 ms" }));
  expect(invoke).toHaveBeenCalledWith("nudge_track_offset", { deltaMs: 100 });
  await fireEvent.click(getByRole("button", { name: "−100 ms" }));
  expect(invoke).toHaveBeenCalledWith("nudge_track_offset", { deltaMs: -100 });
});
test("nudge disabled without a track", () => {
  const { getByRole } = render(OffsetControls, { globalOffsetMs: 0, trackOffsetMs: 0, hasTrack: false, onGlobal: () => {} });
  expect((getByRole("button", { name: "+100 ms" }) as HTMLButtonElement).disabled).toBe(true);
});


test.each(["+100 ms", "Reset"])("%s errors are shown inline", async (name) => {
  invoke.mockRejectedValueOnce("Timing unavailable");
  const { getByRole } = render(OffsetControls, { globalOffsetMs: 0, trackOffsetMs: 100, hasTrack: true, onGlobal: () => {} });
  await fireEvent.click(getByRole("button", { name }));
  expect(getByRole("alert").textContent).toBe("Timing unavailable");
});

test("global reset and slider announce the displayed offset", async () => {
  const onGlobal = vi.fn();
  const { getByRole, rerender } = render(OffsetControls, { globalOffsetMs: 150, trackOffsetMs: -20, hasTrack: true, onGlobal });
  expect(getByRole("slider").getAttribute("aria-valuetext")).toBe("+150 ms");
  await fireEvent.click(getByRole("button", { name: "Reset all songs" }));
  expect(onGlobal).toHaveBeenCalledWith(0);
  await rerender({ globalOffsetMs: 0 });
  expect((getByRole("button", { name: "Reset all songs" }) as HTMLButtonElement).disabled).toBe(true);
});

test.each([20, -20])("fine nudge calls command with %i and disables without a track", async (deltaMs) => {
  const { getByRole, rerender } = render(OffsetControls, { globalOffsetMs: 0, trackOffsetMs: 0, hasTrack: true, onGlobal: () => {} });
  const name = deltaMs > 0 ? "+20 ms" : "−20 ms";
  await fireEvent.click(getByRole("button", { name }));
  expect(invoke).toHaveBeenCalledWith("nudge_track_offset", { deltaMs });
  await rerender({ hasTrack: false });
  expect((getByRole("button", { name }) as HTMLButtonElement).disabled).toBe(true);
});
