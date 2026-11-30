import { afterEach, describe, expect, test, vi } from "vitest";
import { styleVars } from "./styleVars";
import { PRESETS } from "../lib/presets";

test("styleVars maps colours", () => {
  const v = styleVars(PRESETS.spotlight);
  expect(v["--om-hl"]).toBe(PRESETS.spotlight.highlightColor);
  expect(v["--om-dim"]).toBe(PRESETS.spotlight.dimColor);
  expect(v["--om-size"]).toBe("44px");
  expect(v["--om-font"]).toContain("Outfit");
});
test("outline effect yields text-stroke shadow", () => {
  expect(styleVars(PRESETS.neon)["--om-shadow"]).not.toBe("none");
  expect(styleVars({ ...PRESETS.glass, effect: "none" })["--om-shadow"]).toBe("none");
});
test("presets match rust defaults", () => {
  expect(PRESETS.spotlight).toMatchObject({ fontFamily: "Outfit", fontSizePx: 44, align: "center", lineCount: 7, effect: "shadow", background: "transparent", showArt: false });
  expect(PRESETS.glass).toMatchObject({ fontFamily: "Inter", fontSizePx: 22, align: "left", lineCount: 3, effect: "none", background: "panel", showArt: true });
});
test("fit mode caps font size to the window height", () => {
  expect(styleVars(PRESETS.spotlight, { fit: true })["--om-size"]).toBe("min(44px, 11vh)");
  expect(styleVars(PRESETS.spotlight)["--om-size"]).toBe("44px");
});


test.each(["focus", "widget"] as const)("unsafe colours fall back to the %s default", (mode) => {
  const preset = mode === "focus" ? PRESETS.spotlight : PRESETS.glass;
  const vars = styleVars({ ...preset, preset: "custom", textColor: "red; position:fixed", highlightColor: "url(evil)", dimColor: "#12345" }, { mode });
  expect(vars["--om-text"]).toBe(preset.textColor);
  expect(vars["--om-hl"]).toBe(preset.highlightColor);
  expect(vars["--om-dim"]).toBe(preset.dimColor);
  expect(Object.values(vars).every((value) => !value.includes(";"))).toBe(true);
});

test.each(["#FF8800", "#abc", "#abcd", "#11223344", "rgba(1,2,3,0.5)", "rgb(1, 2, 3)", "hsl(120,50%,50%)", "hsla(120,50%,50%,0.5)", "red"])("safe colour %s is preserved", (textColor) => {
  expect(styleVars({ ...PRESETS.spotlight, textColor })["--om-text"]).toBe(textColor);
});

test("font names cannot inject CSS declarations", () => {
  const vars = styleVars({ ...PRESETS.spotlight, fontFamily: 'Evil";}body{x' + String.fromCharCode(92, 60, 0, 10, 127) });
  expect(vars["--om-font"]).toBe('"Evilbodyx", "Segoe UI", system-ui, sans-serif');
  expect(Object.values(vars).every((value) => !value.includes(";"))).toBe(true);
});

afterEach(() => vi.unstubAllGlobals());

describe.each([true, false])("colour validation with CSS.supports available: %s", (hasSupports) => {
  const colours = ["rgb(1 2 3 / 50%)", "hsl(120 50% 50%)", "#ff000080", "rgba(1 2 3 / .5)", "hsla(120deg 50% 50% / 50%)", "transparent", "currentcolor", "red"];

  test.each([...colours, "notacolor", "red;background:url(x)"])("validates %s", (textColor) => {
    const supports = vi.fn((property: string, value: string) => property === "color" && colours.includes(value));
    vi.stubGlobal("CSS", hasSupports ? { supports } : undefined);
    expect(styleVars({ ...PRESETS.spotlight, textColor })["--om-text"]).toBe(colours.includes(textColor) ? textColor : PRESETS.spotlight.textColor);
    if (hasSupports && !textColor.includes(";")) expect(supports).toHaveBeenCalledWith("color", textColor);
  });

  test.each(["red;", "red{", "red}", "red<", "red>", 'red"', "red'", "red\\", "URL(x)", "VaR(--color)", "expression(x)", "red\n", "red\u007f", "red\u0085"])("rejects injection %j before checking support", (textColor) => {
    const supports = vi.fn(() => true);
    vi.stubGlobal("CSS", hasSupports ? { supports } : undefined);
    expect(styleVars({ ...PRESETS.spotlight, textColor })["--om-text"]).toBe(PRESETS.spotlight.textColor);
    expect(supports).not.toHaveBeenCalledWith("color", textColor);
  });
});

test("CSS.supports decides which guarded colours are valid", () => {
  vi.stubGlobal("CSS", { supports: () => false });
  expect(styleVars({ ...PRESETS.spotlight, textColor: "red" })["--om-text"]).toBe(PRESETS.spotlight.textColor);
  vi.stubGlobal("CSS", { supports: () => true });
  expect(styleVars({ ...PRESETS.spotlight, textColor: "color(display-p3 1 0 0)" })["--om-text"]).toBe("color(display-p3 1 0 0)");
});

test("falls back when CSS exists without supports", () => {
  vi.stubGlobal("CSS", {});
  expect(styleVars({ ...PRESETS.spotlight, textColor: "notacolor" })["--om-text"]).toBe(PRESETS.spotlight.textColor);
  expect(styleVars({ ...PRESETS.spotlight, textColor: "rgb(1 2 3 / 50%)" })["--om-text"]).toBe("rgb(1 2 3 / 50%)");
});


test("karaoke uses the existing sanitized colours and leaves off styling intact", () => {
  for (const karaoke of ["off", "words", "estimated"] as const) {
    expect(styleVars({ ...PRESETS.spotlight, karaoke })).toEqual(styleVars(PRESETS.spotlight));
  }
  expect(Object.values(PRESETS).every((style) => style.karaoke === "off")).toBe(true);
});
