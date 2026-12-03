// @vitest-environment jsdom
import { afterEach, expect, test, vi } from "vitest";
import { cleanup, fireEvent, render, within } from "@testing-library/svelte";
import { PRESETS } from "../lib/presets";
import StyleEditor, { alphaOf, toHex, withAlpha } from "./StyleEditor.svelte";

vi.mock("./api", () => ({ api: { systemFonts: async () => [] } }));
afterEach(cleanup);

test.each([
  ["Text effect", "effect", "none", "shadow", "None", "Shadow"],
  ["Text effect", "effect", "shadow", "outline", "Shadow", "Outline"],
  ["Text effect", "effect", "outline", "none", "Outline", "None"],
  ["Align", "align", "left", "center", "Align left", "Align center"],
  ["Align", "align", "center", "right", "Align center", "Align right"],
  ["Align", "align", "right", "left", "Align right", "Align left"],
  ["Background", "background", "transparent", "panel", "Transparent", "Panel"],
  ["Background", "background", "panel", "transparent", "Panel", "Transparent"],
] as const)("%s exposes %s=%s and updates the pressed option", async (name, key, value, next, label, nextLabel) => {
  const onChange = vi.fn();
  const style = { ...PRESETS.spotlight, [key]: value };
  const props = { mode: "focus" as const, liveMode: "focus" as const, onModeChange: () => {}, onChange };
  const view = render(StyleEditor, { ...props, style });
  const group = within(view.getByRole("group", { name }));
  expect(group.getAllByRole("button", { pressed: true })).toHaveLength(1);
  expect(group.getByRole("button", { name: label }).getAttribute("aria-pressed")).toBe("true");
  expect(group.getAllByRole("button", { pressed: false })).toHaveLength(group.getAllByRole("button").length - 1);
  await fireEvent.click(group.getByRole("button", { name: nextLabel }));
  expect(onChange).toHaveBeenCalledExactlyOnceWith({ ...style, preset: "custom", [key]: next });
  await view.rerender({ ...props, style: { ...style, preset: "custom", [key]: next } });
  expect(group.getAllByRole("button", { pressed: true })).toHaveLength(1);
  expect(group.getByRole("button", { name: nextLabel }).getAttribute("aria-pressed")).toBe("true");
  expect(group.getByRole("button", { name: label }).getAttribute("aria-pressed")).toBe("false");
});

test.each([
  ["focus", "ArrowRight", "widget"],
  ["widget", "ArrowLeft", "focus"],
  ["focus", "ArrowLeft", "widget"],
  ["widget", "ArrowRight", "focus"],
  ["widget", "Home", "focus"],
  ["focus", "End", "widget"],
  ["focus", "Home", "focus"],
  ["widget", "End", "widget"],
] as const)("style tabs move from %s with %s to %s", async (mode, key, next) => {
  const onModeChange = vi.fn();
  const props = { liveMode: "focus" as const, style: PRESETS.spotlight, onModeChange, onChange: vi.fn() };
  const view = render(StyleEditor, { ...props, mode });
  const tabs = {
    focus: view.getByRole("tab", { name: "Focus" }),
    widget: view.getByRole("tab", { name: "Widget" }),
  };
  expect(tabs.focus.tabIndex).toBe(mode === "focus" ? 0 : -1);
  expect(tabs.widget.tabIndex).toBe(mode === "widget" ? 0 : -1);
  tabs[mode].focus();
  expect(await fireEvent.keyDown(tabs[mode], { key })).toBe(false);
  expect(onModeChange).toHaveBeenCalledExactlyOnceWith(next);
  expect(document.activeElement).toBe(tabs[next]);
  await view.rerender({ ...props, mode: next });
  expect(tabs.focus.tabIndex).toBe(next === "focus" ? 0 : -1);
  expect(tabs.widget.tabIndex).toBe(next === "widget" ? 0 : -1);
  expect(tabs[next].getAttribute("aria-selected")).toBe("true");
  expect(props.onChange).not.toHaveBeenCalled();
});

test("unhandled style tab keys leave selection and focus unchanged", async () => {
  const onModeChange = vi.fn();
  const view = render(StyleEditor, {
    mode: "focus", liveMode: "focus", style: PRESETS.spotlight, onModeChange, onChange: () => {},
  });
  const focus = view.getByRole("tab", { name: "Focus" });
  focus.focus();
  expect(await fireEvent.keyDown(focus, { key: "Tab" })).toBe(true);
  expect(onModeChange).not.toHaveBeenCalled();
  expect(document.activeElement).toBe(focus);
});

test("album art is editable only for Widget and survives switching tabs", async () => {
  const onChange = vi.fn();
  const onModeChange = vi.fn();
  let style = { ...PRESETS.glass, showArt: false };
  const props = { liveMode: "focus" as const, onModeChange, onChange };
  const view = render(StyleEditor, { ...props, mode: "focus", style });
  expect(view.queryByRole("checkbox", { name: "Show album art" })).toBeNull();
  await fireEvent.click(view.getByRole("tab", { name: "Widget" }));
  expect(onModeChange).toHaveBeenLastCalledWith("widget");
  await view.rerender({ ...props, mode: "widget", style });
  const control = view.getByRole("checkbox", { name: "Show album art" }) as HTMLInputElement;
  expect(control.checked).toBe(false);
  await fireEvent.click(control);
  expect(onChange).toHaveBeenCalledExactlyOnceWith({ ...style, preset: "custom", showArt: true });
  style = { ...style, preset: "custom", showArt: true };
  await view.rerender({ ...props, mode: "focus", style });
  expect(view.queryByRole("checkbox", { name: "Show album art" })).toBeNull();
  await view.rerender({ ...props, mode: "widget", style });
  expect((view.getByRole("checkbox", { name: "Show album art" }) as HTMLInputElement).checked).toBe(true);
  expect(onChange).toHaveBeenCalledTimes(1);
});

test.each(["focus", "widget"] as const)("applying a preset preserves custom CSS for %s", async (mode) => {
  const onChange = vi.fn();
  const customCss = '.om-line { letter-spacing: .1em }';
  const view = render(StyleEditor, {
    mode, liveMode: "focus", style: { ...PRESETS.spotlight, customCss }, onModeChange: () => {}, onChange,
  });
  await fireEvent.click(view.getByRole("button", { name: /Glass card/ }));
  expect(onChange).toHaveBeenCalledExactlyOnceWith({ ...PRESETS.glass, customCss });
});

test.each(["focus", "widget"] as const)("custom CSS edits and resets selected %s layout and reports drops", async (mode) => {
  const onChange = vi.fn();
  const props = { mode, liveMode: "focus" as const, style: { ...PRESETS.spotlight }, onModeChange: () => {}, onChange };
  const view = render(StyleEditor, props);
  const css = '@IMPORT "remote.css"; .om-line { background: url(//host/x) }';
  await fireEvent.input(view.getByLabelText("Custom CSS"), { target: { value: css } });
  expect(onChange).toHaveBeenLastCalledWith({ ...props.style, preset: "custom", customCss: css });
  await view.rerender({ ...props, style: { ...props.style, customCss: css } });
  expect(view.container.querySelector('[role="status"]')?.textContent).toBe("Dropped 1 @import rule(s) and 1 disallowed resource value(s).");
  await fireEvent.click(view.getByRole("button", { name: "Reset CSS" }));
  expect(onChange).toHaveBeenLastCalledWith({ ...props.style, preset: "custom", customCss: "" });
  await view.rerender(props);
  expect(view.container.querySelector('[role="status"]')).toBeNull();
});

test.each([
  ["rgba(244,244,245,0.55)", 0.55],
  ["rgba(1, 2, 3, .4)", 0.4],
  ["rgba(1,2,3,0)", 0],
  ["rgba(1,2,3,1)", 1],
  ["#fff", 1],
  ["#ffffff80", 128 / 255],
  ["#112233FF", 1],
])("alphaOf(%s) returns %s", (color, alpha) => {
  expect(alphaOf(color)).toBeCloseTo(alpha);
});

test.each([
  ["#11223344", "#112233"],
  ["#ABCDEF", "#ABCDEF"],
  ["#abc", "#aabbcc"],
  ["rgb(17, 34, 51)", "#112233"],
  ["rgba(244,244,245,0.55)", "#f4f4f5"],
  ["unrecognized", "#ffffff"],
])("toHex(%s) returns %s", (color, hex) => {
  expect(toHex(color)).toBe(hex);
});

test.each([
  ["#112233", 0.55, "rgba(17,34,51,0.55)"],
  ["#000000", 0, "rgba(0,0,0,0)"],
  ["#FFFFFF", 1, "rgba(255,255,255,1)"],
])("withAlpha(%s, %s) keeps RGB and alpha", (hex, alpha, expected) => {
  expect(withAlpha(hex, alpha)).toBe(expected);
});

test.each([
  [PRESETS.glass.dimColor, "#f4f4f5", 0.55],
  [PRESETS.neon.dimColor, "#e6fff8", 0.4],
  ["#11223380", "#112233", 128 / 255],
  ["rgba(1,2,3,0)", "#010203", 0],
  ["rgba(1,2,3,1)", "#010203", 1],
  ["#112233ff", "#112233", 1],
  ["#112233", "#112233", 0.45],
  ["#fff", "#ffffff", 0.45],
  ["rgb(1,2,3)", "#010203", 0.45],
])("Other lines preserves explicit alpha or defaults to 0.45 for %s", async (dimColor, hex, alpha) => {
  const onChange = vi.fn();
  const style = { ...PRESETS.glass, dimColor };
  const { getByLabelText } = render(StyleEditor, {
    mode: "widget", liveMode: "widget", style, onModeChange: () => {}, onChange,
  });
  const picker = getByLabelText("Other lines") as HTMLInputElement;
  expect(picker.value).toBe(hex);
  await fireEvent.input(picker, { target: { value: "#123456" } });
  expect(onChange).toHaveBeenCalledExactlyOnceWith({
    ...style, preset: "custom", dimColor: `rgba(18,52,86,${alpha})`,
  });
});


test.each(["focus", "widget"] as const)("karaoke edits only the selected %s style", async (mode) => {
  const onChange = vi.fn();
  const style = mode === "focus" ? PRESETS.spotlight : PRESETS.glass;
  const { getByLabelText, rerender } = render(StyleEditor, {
    mode, liveMode: "focus", style, onModeChange: () => {}, onChange,
  });
  const control = getByLabelText("Karaoke") as HTMLSelectElement;
  expect(control.value).toBe("off");
  for (const karaoke of ["words", "estimated", "off"] as const) {
    await fireEvent.change(control, { target: { value: karaoke } });
    expect(onChange).toHaveBeenLastCalledWith({ ...style, preset: "custom", karaoke });
    await rerender({ mode, liveMode: "focus", style: { ...style, karaoke }, onModeChange: () => {}, onChange });
    expect(control.value).toBe(karaoke);
  }
});
