import { expect, test } from "vitest";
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
