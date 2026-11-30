import type { Mode, Style } from "../lib/types";
import { BUNDLED_FONTS, PRESETS } from "../lib/presets";

const SHADOW = "0 2px 14px rgba(0,0,0,0.55), 0 1px 3px rgba(0,0,0,0.65)";
const OUTLINE = "-1.5px -1.5px 0 #000, 1.5px -1.5px 0 #000, -1.5px 1.5px 0 #000, 1.5px 1.5px 0 #000, 0 0 10px rgba(0,0,0,0.45)";

// Reject injection before asking the browser to validate colour syntax.
const UNSAFE_COLOR = /[;{}<>"'\\\x00-\x1f\x7f-\x9f]|url\(|var\(|expression/i;
const NUMBER = String.raw`[+-]?(?:\d*\.\d+|\d+)%?`;
const HUE = String.raw`[+-]?(?:\d*\.\d+|\d+)(?:deg|grad|rad|turn)?`;
const CHANNELS = (first: string) => String.raw`(?:\s*${first}\s*,\s*${NUMBER}\s*,\s*${NUMBER}(?:\s*,\s*${NUMBER})?|\s*${first}\s+${NUMBER}\s+${NUMBER}(?:\s*\/\s*${NUMBER})?)\s*`;
const NAMED_COLORS = "black|silver|gray|grey|white|maroon|red|purple|fuchsia|green|lime|olive|yellow|navy|blue|teal|aqua|orange|rebeccapurple|transparent|currentcolor";
const COLOR = new RegExp(String.raw`^(?:#(?:[\da-f]{3,4}|[\da-f]{6}|[\da-f]{8})|${NAMED_COLORS}|rgba?\(${CHANNELS(NUMBER)}\)|hsla?\(${CHANNELS(HUE)}\))$`, "i");
const safeColor = (value: string, fallback: string) => {
  if (UNSAFE_COLOR.test(value)) return fallback;
  const valid = typeof CSS !== "undefined" && typeof CSS.supports === "function"
    ? CSS.supports("color", value)
    : COLOR.test(value);
  return valid ? value : fallback;
};

export function fontStack(family: string): string {
  const f = family.replace(/[";{}\\<\x00-\x1f\x7f-\x9f]/g, "");
  const primary = BUNDLED_FONTS.includes(f) ? `"${f} Variable", "${f}"` : `"${f}"`;
  return `${primary}, "Segoe UI", system-ui, sans-serif`;
}

/** CSS custom properties consumed by the overlay views. Karaoke fills from --om-dim to --om-hl.
 * `fit` caps text to the window height (floating window). */
export function styleVars(s: Style, opts: { fit?: boolean; mode?: Mode } = {}): Record<string, string> {
  const fallback = opts.mode === "widget" ? PRESETS.glass : PRESETS.spotlight;
  return {
    "--om-font": fontStack(s.fontFamily),
    "--om-size": opts.fit ? `min(${s.fontSizePx}px, 11vh)` : `${s.fontSizePx}px`,
    "--om-text": safeColor(s.textColor, fallback.textColor),
    "--om-hl": safeColor(s.highlightColor, fallback.highlightColor),
    "--om-dim": safeColor(s.dimColor, fallback.dimColor),
    "--om-align": s.align,
    "--om-origin": s.align === "left" ? "left center" : s.align === "right" ? "right center" : "center center",
    "--om-shadow": s.effect === "shadow" ? SHADOW : s.effect === "outline" ? OUTLINE : "none",
  };
}

export function cssText(vars: Record<string, string>): string {
  return Object.entries(vars).map(([k, v]) => `${k}: ${v}`).join("; ");
}
