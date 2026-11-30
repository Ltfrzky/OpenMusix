import { expect, test } from "vitest";
import { lineLook } from "./focusLook";

const indices = Array.from({ length: 21 }, (_, i) => i);

test.each([1, 2, 3, 4, 5, 6, 7, 8, 9])("lineCount %i shows exactly that many lines", (n) => {
  expect(indices.filter((i) => lineLook(i, 10, n).opacity > 0)).toHaveLength(n);
});

test.each([1, 3, 5, 7, 9])("odd lineCount %i keeps a symmetric window", (n) => {
  for (let d = 0; d <= 10; d++) {
    expect(lineLook(10 - d, 10, n)).toEqual(lineLook(10 + d, 10, n));
  }
});

test("two lines means the current and next line", () => {
  expect(indices.filter((i) => lineLook(i, 10, 2).opacity > 0)).toEqual([10, 11]);
});

test("four lines means one above and two below the current line", () => {
  expect(indices.filter((i) => lineLook(i, 10, 4).opacity > 0)).toEqual([9, 10, 11, 12]);
});

test.each([3, 5, 7])("preset lineCount %i keeps the existing scale and opacity steps", (n) => {
  const steps = [
    { scale: 1, opacity: 1 },
    { scale: 0.82, opacity: 0.55 },
    { scale: 0.7, opacity: 0.35 },
    { scale: 0.6, opacity: 0.2 },
  ];
  const hidden = { scale: 0.6, opacity: 0 };
  for (let d = 0; d <= 4; d++) {
    const expected = d <= Math.floor(n / 2) ? steps[d] : hidden;
    expect(lineLook(10 - d, 10, n)).toEqual(expected);
    expect(lineLook(10 + d, 10, n)).toEqual(expected);
  }
});
