// @vitest-environment jsdom
import { afterEach, expect, test, vi } from "vitest";
import { act, cleanup, fireEvent, render, within } from "@testing-library/svelte";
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

const portHint = "OBS and the Spotify redirect use this port. Default 7878.";

async function submitPort(view: ReturnType<typeof render<typeof SettingsView>>, method: "Apply" | "Enter") {
  if (method === "Enter") await fireEvent.keyDown(view.getByLabelText("Local port"), { key: "Enter" });
  else await fireEvent.click(view.getByText("Apply"));
}

test.each([
  ["Apply", null], ["Apply", "Port 9000 is already in use."],
  ["Enter", null], ["Enter", "Port 9000 is already in use."],
] as const)("%s keeps focus on the port input through an optimistic save returning %s", async (method, result) => {
  let resolve!: (value: string | null) => void;
  const onSave = vi.fn(() => new Promise<string | null>((r) => { resolve = r; }));
  const view = render(SettingsView, { settings, onSave });
  const input = view.getByLabelText("Local port");
  const apply = view.getByRole("button", { name: "Apply" }) as HTMLButtonElement;
  await fireEvent.input(input, { target: { value: "9000" } });
  (method === "Apply" ? apply : input).focus();
  const focus = vi.spyOn(input, "focus");
  const submission = submitPort(view, method);
  // jsdom does not blur disabled buttons: require an explicit, synchronous handoff.
  if (method === "Apply") expect(focus).toHaveBeenCalled();
  expect(document.activeElement).toBe(input);
  await submission;
  expect(onSave).toHaveBeenCalledWith({ port: 9000 });
  await view.rerender({ settings: { ...settings, port: 9000 } });
  expect(apply.disabled).toBe(true);
  expect(document.activeElement).toBe(input);
  if (result) await view.rerender({ settings });
  await act(() => resolve(result));
  expect(document.activeElement).toBe(input);
  if (result) {
    const alert = view.getByRole("alert");
    expect(alert.textContent).toBe(result);
    expect(input.getAttribute("aria-describedby")).toBe(alert.id);
    expect(apply.disabled).toBe(false);
  } else {
    expect(view.getByText(/Now on 9000/).getAttribute("role")).toBe("status");
  }
});

test.each([null, "Port 9000 is already in use."])("a port save returning %s does not reclaim focus moved elsewhere", async (result) => {
  let resolve!: (value: string | null) => void;
  const view = render(SettingsView, { settings, onSave: () => new Promise<string | null>((r) => { resolve = r; }) });
  const input = view.getByLabelText("Local port");
  const apply = view.getByRole("button", { name: "Apply" });
  const other = view.getByRole("checkbox", { name: "Start at login" });
  await fireEvent.input(input, { target: { value: "9000" } });
  apply.focus();
  await fireEvent.click(apply);
  await view.rerender({ settings: { ...settings, port: 9000 } });
  other.focus();
  expect(document.activeElement).toBe(other);
  if (result) await view.rerender({ settings });
  await act(() => resolve(result));
  expect(document.activeElement).toBe(other);
});

test.each([
  [100, "Apply"], [70000, "Apply"], [100, "Enter"], [70000, "Enter"],
] as const)("port %i submitted with %s announces an error that editing clears", async (port, method) => {
  const onSave = vi.fn(async () => null);
  const view = render(SettingsView, { settings, onSave });
  const input = view.getByLabelText("Local port");
  expect(input.hasAttribute("aria-invalid")).toBe(false);
  expect(input.hasAttribute("aria-describedby")).toBe(false);
  await fireEvent.input(input, { target: { value: String(port) } });
  await submitPort(view, method);
  const alert = await view.findByRole("alert");
  expect(alert.textContent).toBe("Choose port 80, or a port between 1024 and 65535.");
  expect(alert.classList.contains("err")).toBe(true);
  expect(input.getAttribute("aria-invalid")).toBe("true");
  expect(alert.id).not.toBe("");
  expect(input.getAttribute("aria-describedby")).toBe(alert.id);
  expect(view.queryByText(portHint)).toBeNull();
  expect(onSave).not.toHaveBeenCalled();
  await fireEvent.input(input, { target: { value: "9000" } });
  expect(view.queryByRole("alert")).toBeNull();
  expect(input.hasAttribute("aria-invalid")).toBe(false);
  expect(input.hasAttribute("aria-describedby")).toBe(false);
  expect(view.getByText(portHint)).toBeTruthy();
});

test.each(["Apply", "Enter"] as const)("%s announces a save failure and clears it on retry and edit", async (method) => {
  let resolve!: (value: string | null) => void;
  const view = render(SettingsView, { settings, onSave: () => new Promise<string | null>((r) => { resolve = r; }) });
  const input = view.getByLabelText("Local port");
  await fireEvent.input(input, { target: { value: "9000" } });
  await submitPort(view, method);
  await act(() => resolve("Port 9000 is already in use."));
  const alert = await view.findByRole("alert");
  expect(alert.textContent).toBe("Port 9000 is already in use.");
  expect(alert.classList.contains("err")).toBe(true);
  expect(input.getAttribute("aria-invalid")).toBe("true");
  expect(alert.id).not.toBe("");
  expect(input.getAttribute("aria-describedby")).toBe(alert.id);
  expect(view.queryByText(portHint)).toBeNull();
  await submitPort(view, method);
  expect(view.queryByRole("alert")).toBeNull();
  expect(input.hasAttribute("aria-invalid")).toBe(false);
  expect(input.hasAttribute("aria-describedby")).toBe(false);
  await act(() => resolve("Port 9000 is already in use."));
  expect(await view.findByRole("alert")).not.toBe(alert);
  await fireEvent.input(input, { target: { value: "9001" } });
  expect(view.queryByRole("alert")).toBeNull();
  expect(input.hasAttribute("aria-invalid")).toBe(false);
  expect(input.hasAttribute("aria-describedby")).toBe(false);
  expect(view.getByText(portHint)).toBeTruthy();
});

test.each(["Apply", "Enter"] as const)("%s announces success in the already mounted port status", async (method) => {
  const view = render(SettingsView, { settings, onSave: async () => null });
  const input = view.getByLabelText("Local port");
  const field = within(input.closest(".field") as HTMLElement);
  const status = field.getByRole("status");
  expect(status.textContent).toBe("");
  await fireEvent.input(input, { target: { value: "9000" } });
  await submitPort(view, method);
  expect(field.getByRole("status")).toBe(status);
  expect(status.textContent).toBe("Now on 9000. Update the URL in your OBS Browser Source and, if connected, the Spotify redirect URI.");
  expect(status.classList.contains("err")).toBe(false);
  expect(view.queryByRole("alert")).toBeNull();
  expect(input.hasAttribute("aria-invalid")).toBe(false);
  expect(input.hasAttribute("aria-describedby")).toBe(false);
  expect(view.queryByText(portHint)).toBeNull();
  await fireEvent.input(input, { target: { value: "9001" } });
  expect(field.getByRole("status")).toBe(status);
  expect(status.textContent).toBe("");
  expect(view.getByText(portHint)).toBeTruthy();
});

test.each([null, "Port 9000 is already in use."])("a stale port save returning %s cannot replace a newer validation error", async (result) => {
  let resolve!: (value: string | null) => void;
  const view = render(SettingsView, { settings, onSave: () => new Promise<string | null>((r) => { resolve = r; }) });
  const input = view.getByLabelText("Local port");
  await fireEvent.input(input, { target: { value: "9000" } });
  await submitPort(view, "Apply");
  await fireEvent.input(input, { target: { value: "100" } });
  await submitPort(view, "Enter");
  await act(() => resolve(result));
  expect(view.getByRole("alert").textContent).toBe("Choose port 80, or a port between 1024 and 65535.");
  expect(input.getAttribute("aria-invalid")).toBe("true");
  expect(view.queryByText(/Now on 9000/)).toBeNull();
});

test.each([
  ["Nudge lyrics earlier (+100 ms)", "nudgeEarlierHotkey"],
  ["Nudge lyrics later (−100 ms)", "nudgeLaterHotkey"],
  ["Hide / show lyrics for this song", "hideLyricsHotkey"],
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

test("the hide lyrics shortcut is off by default", () => {
  const view = render(SettingsView, { settings: { ...settings, hideLyricsHotkey: "" }, onSave: async () => null });
  expect(view.getByRole("button", { name: "Hide / show lyrics for this song" }).textContent).toContain("Not set");
  expect(view.getByRole("button", { name: "Clear Hide / show lyrics for this song" })).toHaveProperty("disabled", true);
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
  const { getByRole, getByText } = render(SettingsView, { settings, onSave: async () => null });
  await fireEvent.click(getByRole("button", { name: /Open lyrics folder/ }));
  const status = getByText("Opened");
  expect(status.getAttribute("role")).toBe("status");
  await vi.advanceTimersByTimeAsync(1000);
  await fireEvent.click(getByRole("button", { name: /Clear lyrics cache/ }));
  await vi.advanceTimersByTimeAsync(1000);
  await tick();
  expect(status.textContent).toBe("Cache cleared");
  await vi.advanceTimersByTimeAsync(999);
  await tick();
  expect(status.textContent).toBe("Cache cleared");
  await vi.advanceTimersByTimeAsync(1);
  await tick();
  expect(status.textContent).toBe("");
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
  const { getByRole, getByText } = render(SettingsView, { settings, onSave: async () => null });
  await fireEvent.click(getByRole("button", { name: /Open lyrics folder/ }));
  await fireEvent.click(getByRole("button", { name: /Clear lyrics cache/ }));
  resolve();
  await tick();
  expect(getByText("Cache cleared").getAttribute("role")).toBe("status");
});

test.each([
  ["openLyricsFolder", "Open lyrics folder"],
  ["clearCache", "Clear lyrics cache"],
] as const)("%s failures stay announced until the next action", async (method, label) => {
  vi.useFakeTimers();
  const action = vi.spyOn(api, method).mockResolvedValueOnce(undefined).mockRejectedValueOnce("Lyrics action failed");
  const view = render(SettingsView, { settings, onSave: async () => null });
  const button = view.getByRole("button", { name: new RegExp(label) });
  await fireEvent.click(button);
  const status = view.getByText(method === "clearCache" ? "Cache cleared" : "Opened");
  await vi.advanceTimersByTimeAsync(1000);
  await fireEvent.click(button);
  const alert = view.getByRole("alert");
  expect(alert.textContent).toBe("Lyrics action failed");
  expect(alert.classList.contains("hint")).toBe(true);
  expect(alert.classList.contains("err")).toBe(true);
  expect(alert.parentElement?.classList.contains("actions")).toBe(true);
  expect(status.isConnected).toBe(true);
  expect(status.textContent).toBe("");
  await vi.advanceTimersByTimeAsync(5000);
  await tick();
  expect(view.getByRole("alert")).toBe(alert);
  let resolve!: () => void;
  action.mockImplementationOnce(() => new Promise<void>((r) => { resolve = r; }));
  await fireEvent.click(button);
  expect(view.queryByRole("alert")).toBeNull();
  await act(() => resolve());
  expect(status.isConnected).toBe(true);
  expect(status.textContent).toBe(method === "clearCache" ? "Cache cleared" : "Opened");
  expect(status.classList.contains("err")).toBe(false);
  await vi.advanceTimersByTimeAsync(2000);
  await tick();
  expect(status.textContent).toBe("");
});

test("a stale action failure cannot replace the latest success", async () => {
  let reject!: (reason: unknown) => void;
  vi.spyOn(api, "openLyricsFolder").mockImplementationOnce(() => new Promise<void>((_resolve, r) => { reject = r; }));
  vi.spyOn(api, "clearCache").mockResolvedValue(undefined);
  const view = render(SettingsView, { settings, onSave: async () => null });
  await fireEvent.click(view.getByRole("button", { name: /Open lyrics folder/ }));
  await fireEvent.click(view.getByRole("button", { name: /Clear lyrics cache/ }));
  await act(() => reject("Old failure"));
  expect(view.queryByRole("alert")).toBeNull();
  expect(view.getByText("Cache cleared").getAttribute("role")).toBe("status");
});
