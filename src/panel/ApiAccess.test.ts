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
  expect(view.getByRole("alert").textContent).toBe("Disk full");
  expect(view.getByRole("alert").classList.contains("err")).toBe(true);
  expect((view.getByLabelText("API token") as HTMLInputElement).value).toBe("a".repeat(64));
});

test("clipboard failure offers manual copy and successful save shows the new token via props", async () => {
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: vi.fn().mockRejectedValue(new Error()) } });
  const onSave = vi.fn(async (_patch: { apiToken?: string }) => null);
  const view = render(ApiAccess, { port: 7878, token: "a".repeat(64), onSave });
  await fireEvent.click(view.getByText("Copy API URL"));
  expect(view.getByRole("alert").textContent).toBe("Copy failed. Select the API URL and copy it manually.");
  expect(view.getByRole("alert").classList.contains("err")).toBe(true);
  await fireEvent.click(view.getByText("Regenerate token"));
  const token = onSave.mock.calls[0]?.[0];
  await view.rerender({ port: 7878, token: token!.apiToken!, onSave });
  expect(view.getByRole("status").textContent).toContain("Token regenerated");
  expect(view.getByRole("status").classList.contains("err")).toBe(false);
  expect(view.queryByRole("alert")).toBeNull();
});


test("masks token and URL by default and toggles both without changing copy values", async () => {
  const writeText = vi.fn(async () => {});
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
  const view = render(ApiAccess, { port: 7878, token: "secret", onSave: async () => null });
  const token = view.getByLabelText("API token") as HTMLInputElement;
  const url = view.getByLabelText("API URL") as HTMLInputElement;
  expect([token.type, url.type]).toEqual(["password", "password"]);
  await fireEvent.click(view.getByRole("button", { name: "Show API credentials" }));
  expect([token.type, url.type]).toEqual(["text", "text"]);
  await fireEvent.click(view.getByRole("button", { name: "Hide API credentials" }));
  expect([token.type, url.type]).toEqual(["password", "password"]);
  await fireEvent.click(view.getByText("Copy token"));
  expect(writeText).toHaveBeenLastCalledWith("secret");
  await fireEvent.click(view.getByText("Copy API URL"));
  expect(writeText).toHaveBeenLastCalledWith("ws://127.0.0.1:7878/api/v1/ws?token=secret");
});

test("disables both copy buttons until a rejecting regenerate save settles", async () => {
  let reject!: (reason: unknown) => void;
  const onSave = vi.fn(() => new Promise<string | null>((_resolve, r) => { reject = r; }));
  const view = render(ApiAccess, { port: 7878, token: "confirmed", onSave });
  const copyUrl = view.getByText("Copy API URL") as HTMLButtonElement;
  const copyToken = view.getByText("Copy token") as HTMLButtonElement;
  await fireEvent.click(view.getByText("Regenerate token"));
  expect(copyUrl.disabled).toBe(true);
  expect(copyToken.disabled).toBe(true);
  reject(new Error("Disk full"));
  await vi.waitFor(() => expect(copyUrl.disabled).toBe(false));
  expect(copyToken.disabled).toBe(false);
  expect(view.getByRole("alert").textContent).toBe("Could not regenerate the API token. Try again.");
  expect(view.getByRole("alert").classList.contains("err")).toBe(true);
});

test.each(["returned", "thrown"])("a successful copy clears a %s regeneration failure", async (failure) => {
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: vi.fn().mockResolvedValue(undefined) } });
  const onSave = vi.fn(async () => {
    if (failure === "thrown") throw new Error("Disk full");
    return "Disk full";
  });
  const view = render(ApiAccess, { port: 7878, token: "confirmed", onSave });
  await fireEvent.click(view.getByText("Regenerate token"));
  expect(view.getByRole("alert").classList.contains("err")).toBe(true);
  await fireEvent.click(view.getByText("Copy token"));
  expect(view.queryByRole("alert")).toBeNull();
  expect(view.getByRole("status").textContent).toBe("Copied.");
  expect(view.getByRole("status").classList.contains("err")).toBe(false);
});
