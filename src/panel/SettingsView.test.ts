// @vitest-environment jsdom
import { afterEach, expect, test, vi } from "vitest";
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import { PRESETS } from "../lib/presets";
import type { Settings } from "../lib/types";
import { api } from "./api";
import { tick } from "svelte";
import SettingsView from "./SettingsView.svelte";

vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => []) }));

afterEach(() => { cleanup(); vi.useRealTimers(); vi.restoreAllMocks(); });
const settings = {
  port: 7878, styles: { focus: PRESETS.spotlight, widget: PRESETS.glass },
  romanize: { enabled: false, display: "below" },
} as Settings;

test("settings updates preserve the unsaved port", async () => {
  const view = render(SettingsView, { settings, onSave: async () => null });
  const input = view.getByLabelText("Local port") as HTMLInputElement;
  await fireEvent.input(input, { target: { value: "9000" } });
  await view.rerender({ settings: { ...settings, hideWhenIdle: true } });
  expect(input.value).toBe("9000");
  await view.rerender({ settings: { ...settings, port: 8000 } });
  expect(input.value).toBe("9000");
  await fireEvent.click(view.getByText("Apply"));
  await view.rerender({ settings: { ...settings, port: 9001 } });
  expect(input.value).toBe("9001");
});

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

const UNSUPPORTED = /That key isn't supported/;

async function startRecording(onSave = vi.fn(async () => null as string | null)) {
  const view = render(SettingsView, { settings, onSave });
  const recorder = view.getByRole("button", { name: "Switch-layout hotkey" });
  await fireEvent.click(recorder);
  return { ...view, recorder, onSave };
}

test.each([
  "ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight",
  "Numpad0", "Numpad1", "Numpad2", "Numpad3", "Numpad4",
  "Numpad5", "Numpad6", "Numpad7", "Numpad8", "Numpad9",
])("records %s with modifiers", async (code) => {
  const { recorder, onSave } = await startRecording();
  await fireEvent.keyDown(recorder, { code, key: code, ctrlKey: true, altKey: true });
  expect(onSave).toHaveBeenCalledWith({ hotkey: `Ctrl+Alt+${code}` });
});

test.each([
  ["Comma", ","], ["NumpadAdd", "+"], ["Enter", "Enter"],
])("explains that %s is unsupported and keeps recording", async (code, key) => {
  const { recorder, onSave, getByRole, queryByRole } = await startRecording();
  await fireEvent.keyDown(recorder, { code, key, ctrlKey: true });
  expect(getByRole("alert").textContent).toMatch(UNSUPPORTED);
  expect(recorder.textContent).toContain("Press a shortcut");
  expect(onSave).not.toHaveBeenCalled();
  await fireEvent.keyDown(recorder, { code: "ArrowLeft", key: "ArrowLeft", ctrlKey: true });
  expect(onSave).toHaveBeenCalledWith({ hotkey: "Ctrl+ArrowLeft" });
  expect(queryByRole("alert")).toBeNull();
});

test("a new recording clears the unsupported key message", async () => {
  const { recorder, queryByRole } = await startRecording();
  await fireEvent.keyDown(recorder, { code: "Comma", key: ",", ctrlKey: true });
  await fireEvent.click(recorder);
  expect(queryByRole("alert")).toBeNull();
});

test.each([
  ["ControlLeft", "Control"], ["AltLeft", "Alt"], ["ShiftRight", "Shift"],
  ["MetaLeft", "Meta"], ["AltRight", "AltGraph"],
])("pressing only %s (%s) shows no error and keeps recording", async (code, key) => {
  const { recorder, onSave, queryByRole } = await startRecording();
  await fireEvent.keyDown(recorder, { code, key });
  expect(queryByRole("alert")).toBeNull();
  expect(recorder.textContent).toContain("Press a shortcut");
  expect(onSave).not.toHaveBeenCalled();
});

test.each([false, true])("Tab (shift: %s) ends recording without blocking focus movement", async (shiftKey) => {
  const { recorder, onSave, queryByRole } = await startRecording();
  const notPrevented = await fireEvent.keyDown(recorder, { code: "Tab", key: "Tab", shiftKey });
  expect(notPrevented).toBe(true);
  expect(recorder.textContent).toContain("Not set");
  expect(queryByRole("alert")).toBeNull();
  expect(onSave).not.toHaveBeenCalled();
});

test.each(["ctrlKey", "altKey", "metaKey"])("Tab with %s stays in the recorder", async (mod) => {
  const { recorder, getByRole } = await startRecording();
  const notPrevented = await fireEvent.keyDown(recorder, { code: "Tab", key: "Tab", [mod]: true });
  expect(notPrevented).toBe(false);
  expect(getByRole("alert").textContent).toMatch(UNSUPPORTED);
  expect(recorder.textContent).toContain("Press a shortcut");
});

test("editing the port clears the previous success note", async () => {
  const { getByLabelText, getByText, queryByText } = render(SettingsView, { settings, onSave: async () => null });
  await fireEvent.input(getByLabelText("Local port"), { target: { value: "9000" } });
  await fireEvent.click(getByText("Apply"));
  expect(getByText(/Now on 9000/)).toBeTruthy();
  await fireEvent.input(getByLabelText("Local port"), { target: { value: "9001" } });
  expect(queryByText(/Now on 9000/)).toBeNull();
});

test("a port save completing after a new edit does not restore the old note", async () => {
  let resolve!: (value: null) => void;
  const { getByLabelText, getByText, queryByText } = render(SettingsView, { settings, onSave: () => new Promise<null>((r) => { resolve = r; }) });
  await fireEvent.input(getByLabelText("Local port"), { target: { value: "9000" } });
  await fireEvent.click(getByText("Apply"));
  await fireEvent.input(getByLabelText("Local port"), { target: { value: "9001" } });
  resolve(null);
  await tick();
  expect(queryByText(/Now on 9000/)).toBeNull();
});

test("the latest action message lasts two seconds and is a live status", async () => {
  vi.useFakeTimers();
  vi.spyOn(api, "openLyricsFolder").mockResolvedValue(undefined);
  vi.spyOn(api, "clearCache").mockResolvedValue(undefined);
  const { getByRole, queryByRole } = render(SettingsView, { settings, onSave: async () => null });
  await fireEvent.click(getByRole("button", { name: /Open lyrics folder/ }));
  expect(getByRole("status").textContent).toBe("Opened");
  await vi.advanceTimersByTimeAsync(1000);
  await fireEvent.click(getByRole("button", { name: /Clear lyrics cache/ }));
  await vi.advanceTimersByTimeAsync(1000);
  await tick();
  expect(getByRole("status").textContent).toBe("Cache cleared");
  await vi.advanceTimersByTimeAsync(999);
  await tick();
  expect(getByRole("status").textContent).toBe("Cache cleared");
  await vi.advanceTimersByTimeAsync(1);
  await tick();
  expect(queryByRole("status")?.textContent ?? "").toBe("");
});

test("destroy clears the toast timer", async () => {
  vi.useFakeTimers();
  vi.spyOn(api, "openLyricsFolder").mockResolvedValue(undefined);
  const { getByRole, unmount } = render(SettingsView, { settings, onSave: async () => null });
  await fireEvent.click(getByRole("button", { name: /Open lyrics folder/ }));
  await vi.advanceTimersByTimeAsync(0);
  expect(vi.getTimerCount()).toBe(1);
  await unmount();
  expect(vi.getTimerCount()).toBe(0);
});

test("a stale action cannot replace the latest message", async () => {
  vi.useFakeTimers();
  let resolve!: () => void;
  vi.spyOn(api, "openLyricsFolder").mockImplementation(() => new Promise<void>((r) => { resolve = r; }));
  vi.spyOn(api, "clearCache").mockResolvedValue(undefined);
  const { getByRole } = render(SettingsView, { settings, onSave: async () => null });
  await fireEvent.click(getByRole("button", { name: /Open lyrics folder/ }));
  await fireEvent.click(getByRole("button", { name: /Clear lyrics cache/ }));
  resolve();
  await tick();
  expect(getByRole("status").textContent).toBe("Cache cleared");
});
