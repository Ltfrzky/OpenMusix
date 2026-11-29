import { readFileSync } from "node:fs";
import { expect, test } from "vitest";

test("B-1 accepts each cause of permission-denied port binding", () => {
  const backlog = readFileSync(new URL("../docs/backlog.md", import.meta.url), "utf8");
  const criterion = backlog.split("\n").find((line) => line.includes("A bind failure with `ErrorKind::PermissionDenied`"));
  expect(criterion).toContain("needs elevated rights");
  expect(criterion).toContain("reserved by the OS");
  expect(criterion).toContain("held exclusively by another program");
});
