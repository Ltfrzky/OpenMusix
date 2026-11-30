// @vitest-environment jsdom
import { afterEach, expect, test, vi } from "vitest";
import { obsUrl, tiktokUrl } from "./obsUrl";

test("obs url", () => {
  expect(obsUrl(7878)).toBe("http://127.0.0.1:7878/overlay");
  expect(obsUrl(9000, "widget")).toBe("http://127.0.0.1:9000/overlay?mode=widget");
  expect(obsUrl(7878, "focus")).toBe("http://127.0.0.1:7878/overlay?mode=focus");
});

test("tiktok url uses a dotted domain and drops port 80", () => {
  expect(tiktokUrl(7878)).toBe("http://localtest.me:7878/overlay");
  expect(tiktokUrl(80)).toBe("http://localtest.me/overlay");
  expect(tiktokUrl(80, "widget")).toBe("http://localtest.me/overlay?mode=widget");
});


import { cleanup, fireEvent, render } from "@testing-library/svelte";
import ObsUrl from "./ObsUrl.svelte";
afterEach(() => { cleanup(); vi.restoreAllMocks(); });

test("clipboard rejection selects the full URL for manual copying", async () => {
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: vi.fn().mockRejectedValue(new Error("Denied")) } });
  const { getByRole } = render(ObsUrl, { port: 80 });
  await fireEvent.click(getByRole("button", { name: "Copy TikTok LIVE Studio URL" }));
  expect(getByRole("alert").textContent).toContain("Copy failed");
  const input = getByRole("textbox", { name: "URL to copy" }) as HTMLInputElement;
  expect(input.value).toBe("http://localtest.me/overlay");
  expect(document.activeElement).toBe(input);
  expect(input.selectionStart).toBe(0);
  expect(input.selectionEnd).toBe(input.value.length);
});

test.each([["text", "/nowplaying.txt"], ["JSON", "/api/nowplaying"]])("copies now playing %s URL", async (label, path) => {
  const writeText = vi.fn().mockResolvedValue(undefined);
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
  const { getByRole, getByText } = render(ObsUrl, { port: 9000 });
  expect(getByText(`127.0.0.1:9000${path}`)).toBeTruthy();
  await fireEvent.click(getByRole("button", { name: `Copy now playing ${label} URL` }));
  expect(writeText).toHaveBeenCalledWith(`http://127.0.0.1:9000${path}`);
});

test("copies the current lyric line URL from the third Now playing row", async () => {
  const writeText = vi.fn().mockResolvedValue(undefined);
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
  const { getByRole, getByText } = render(ObsUrl, { port: 9000 });
  const row = getByText("127.0.0.1:9000/currentline.txt").closest("li")!;
  expect(Array.from(row.parentElement!.children).indexOf(row)).toBe(2);
  const button = getByRole("button", { name: "Copy now playing current line URL" });
  await fireEvent.click(button);
  expect(writeText).toHaveBeenCalledOnce();
  expect(writeText).toHaveBeenCalledWith("http://127.0.0.1:9000/currentline.txt");
  expect(button.textContent).toContain("check");
});
