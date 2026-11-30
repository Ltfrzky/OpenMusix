// @vitest-environment jsdom
import { afterEach, expect, test, vi } from "vitest";
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import ApiAccess from "./ApiAccess.svelte";

afterEach(() => { cleanup(); vi.restoreAllMocks(); });

test("shows token and copies configured API URL", async () => {
  const writeText = vi.fn(async () => {});
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
  const view = render(ApiAccess, { port: 9000, token: "a".repeat(64), onSave: async () => null });
  expect((view.getByLabelText("API token") as HTMLInputElement).value).toBe("a".repeat(64));
  await fireEvent.click(view.getByText("Copy API URL"));
  expect(writeText).toHaveBeenCalledWith(`ws://127.0.0.1:9000/api/v1/ws?token=${"a".repeat(64)}`);
  await fireEvent.click(view.getByText("Copy token"));
  expect(writeText).toHaveBeenLastCalledWith("a".repeat(64));
});

test("regeneration saves 256 random bits and reports failure without changing displayed token", async () => {
  const onSave = vi.fn(async () => "Disk full");
  const random = vi.spyOn(crypto, "getRandomValues");
  const view = render(ApiAccess, { port: 7878, token: "a".repeat(64), onSave });
  await fireEvent.click(view.getByText("Regenerate token"));
  expect(random).toHaveBeenCalled();
  expect(onSave).toHaveBeenCalledWith({ apiToken: expect.stringMatching(/^[a-f0-9]{64}$/) });
  expect(view.getByRole("status").textContent).toBe("Disk full");
  expect((view.getByLabelText("API token") as HTMLInputElement).value).toBe("a".repeat(64));
});

test("clipboard failure offers manual copy and successful save shows the new token via props", async () => {
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: vi.fn().mockRejectedValue(new Error()) } });
  const onSave = vi.fn(async (_patch: { apiToken?: string }) => null);
  const view = render(ApiAccess, { port: 7878, token: "a".repeat(64), onSave });
  await fireEvent.click(view.getByText("Copy API URL"));
  expect(view.getByRole("status").textContent).toContain("Copy failed");
  await fireEvent.click(view.getByText("Regenerate token"));
  const token = onSave.mock.calls[0]?.[0];
  await view.rerender({ port: 7878, token: token!.apiToken!, onSave });
  expect(view.getByRole("status").textContent).toContain("Token regenerated");
});
