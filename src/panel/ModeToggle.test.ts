// @vitest-environment jsdom
import { afterEach, expect, test, vi } from "vitest";
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import ModeToggle from "./ModeToggle.svelte";

afterEach(cleanup);

test.each(["ArrowRight", "ArrowDown", "ArrowLeft", "ArrowUp"])("%s selects and focuses the next layout with wrapping", async (key) => {
  const onChange = vi.fn();
  const { getByRole, rerender } = render(ModeToggle, { mode: "focus", hotkey: "Ctrl+F", onChange });
  const focus = getByRole("radio", { name: /Focus/ });
  const widget = getByRole("radio", { name: /Widget/ });
  expect(focus.getAttribute("tabindex")).toBe("0");
  expect(widget.getAttribute("tabindex")).toBe("-1");
  focus.focus();
  await fireEvent.keyDown(focus, { key });
  expect(onChange).toHaveBeenLastCalledWith("widget");
  expect(document.activeElement).toBe(widget);
  await rerender({ mode: "widget" });
  expect(focus.getAttribute("tabindex")).toBe("-1");
  expect(widget.getAttribute("tabindex")).toBe("0");
  await fireEvent.keyDown(widget, { key });
  expect(onChange).toHaveBeenLastCalledWith("focus");
  expect(document.activeElement).toBe(focus);
});

test("other keys leave layout unchanged", async () => {
  const onChange = vi.fn();
  const { getByRole } = render(ModeToggle, { mode: "focus", hotkey: "Ctrl+F", onChange });
  await fireEvent.keyDown(getByRole("radio", { name: /Focus/ }), { key: "a" });
  expect(onChange).not.toHaveBeenCalled();
});
