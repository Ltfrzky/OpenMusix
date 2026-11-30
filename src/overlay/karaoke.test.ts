import { expect, test } from "vitest";
import { karaokeWords, wordProgress } from "./karaoke";

test("estimated timing preserves text, uses equal word intervals, and prefers real stamps", () => {
  const line = { timeMs: 12000, text: "One two  three" };
  const words = karaokeWords(line, "estimated", 15000);
  expect(words.map((w) => w.timeMs)).toEqual([12000, 13000, 14000]);
  expect(words.map((w) => w.text).join("")).toBe(line.text);
  const stamped = { ...line, words: [{ timeMs: 12500, text: line.text }] };
  expect(karaokeWords(stamped, "estimated", 15000)).toBe(stamped.words);
  expect(karaokeWords(stamped, "off", 15000)).toEqual([]);
  expect(karaokeWords(line, "words", 15000)).toEqual([]);
  expect(karaokeWords({ timeMs: 0, text: "" }, "estimated", null)).toEqual([]);
});

test.each([
  [11999, 12000, 12400, 0], [12000, 12000, 12400, 0],
  [12200, 12000, 12400, 0.5], [12400, 12000, 12400, 1],
  [99999, 12000, 12400, 1], [12000, 12000, 12000, 1],
  [11999, 12000, null, 0], [12000, 12000, null, 1],
  [12000, 12000, 11000, 1],
])("progress at %i within %i..%s is %s", (position, start, end, expected) => {
  expect(wordProgress(position, start, end)).toBe(expected);
});
