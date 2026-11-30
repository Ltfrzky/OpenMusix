// @vitest-environment jsdom
import { afterEach, expect, test, vi } from "vitest";
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import { PRESETS } from "../lib/presets";
import StyleEditor, { alphaOf, toHex, withAlpha } from "./StyleEditor.svelte";

vi.mock("./api", () => ({ api: { systemFonts: async () => [] } }));
afterEach(cleanup);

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
