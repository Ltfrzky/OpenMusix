// @vitest-environment jsdom
import { afterEach, expect, test, vi } from "vitest";
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import { PRESETS } from "../lib/presets";
import type { Settings } from "../lib/types";
import SettingsView from "./SettingsView.svelte";

afterEach(cleanup);
const settings = {
  port: 7878, styles: { focus: PRESETS.spotlight, widget: PRESETS.glass },
  romanize: { enabled: false, display: "below" },
} as Settings;

test.each([80, 1024, 65535])("Apply accepts port %i", async (port) => {
  const onSave = vi.fn(async () => null);
  const { getByLabelText, getByText } = render(SettingsView, { settings, onSave });
  await fireEvent.input(getByLabelText("Local port"), { target: { value: String(port) } });
  await fireEvent.click(getByText("Apply"));
  expect(onSave).toHaveBeenCalledWith({ port });
});

test.each([0, 81, 1023, 70000])("Apply rejects port %i and names the exception", async (port) => {
  const onSave = vi.fn(async () => null);
  const { getByLabelText, getByText } = render(SettingsView, { settings, onSave });
  await fireEvent.input(getByLabelText("Local port"), { target: { value: String(port) } });
  await fireEvent.click(getByText("Apply"));
  expect(onSave).not.toHaveBeenCalled();
  expect(getByText("Choose port 80, or a port between 1024 and 65535.")).toBeTruthy();
});

test.each([
  ["Nudge lyrics earlier (+100 ms)", "nudgeEarlierHotkey"],
  ["Nudge lyrics later (−100 ms)", "nudgeLaterHotkey"],
])("records and clears %s", async (label, field) => {
  const onSave = vi.fn(async () => null);
  const { getByRole } = render(SettingsView, { settings: { ...settings, [field]: "Ctrl+Alt+F7" }, onSave });
  const recorder = getByRole("button", { name: label });
  await fireEvent.click(recorder);
  await fireEvent.keyDown(recorder, { code: "F8", key: "F8", ctrlKey: true, altKey: true });
  expect(onSave).toHaveBeenLastCalledWith({ [field]: "Ctrl+Alt+F8" });
  await fireEvent.click(getByRole("button", { name: `Clear ${label}` }));
  expect(onSave).toHaveBeenLastCalledWith({ [field]: "" });
});

test("recorder reports binding conflicts and Escape cancels recording", async () => {
  const onSave = vi.fn(async () => "Hotkey not available: already registered");
  const { getByRole, getByText } = render(SettingsView, { settings, onSave });
  const recorder = getByRole("button", { name: "Nudge lyrics earlier (+100 ms)" });
  await fireEvent.click(recorder);
  await fireEvent.keyDown(recorder, { code: "F8", key: "F8", ctrlKey: true });
  expect(getByText("Hotkey not available: already registered")).toBeTruthy();
  await fireEvent.click(recorder);
  await fireEvent.keyDown(recorder, { key: "Escape" });
  expect(onSave).toHaveBeenCalledTimes(1);
  expect(recorder.textContent).toContain("Not set");
});
