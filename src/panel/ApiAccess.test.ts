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
  await fireEvent.click(view.getByRole("button", { name: "Regenerate and disconnect" }));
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
  await fireEvent.click(view.getByRole("button", { name: "Regenerate and disconnect" }));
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
  const regenerate = view.getByText("Regenerate token") as HTMLButtonElement;
  await fireEvent.click(view.getByText("Regenerate token"));
  await fireEvent.click(view.getByRole("button", { name: "Regenerate and disconnect" }));
  expect(copyUrl.disabled).toBe(true);
  expect(copyToken.disabled).toBe(true);
  expect(regenerate.disabled).toBe(false);
  expect(regenerate.getAttribute("aria-disabled")).toBe("true");
  expect(document.activeElement).toBe(regenerate);
  await fireEvent.click(regenerate);
  expect(view.queryByRole("group")).toBeNull();
  expect(onSave).toHaveBeenCalledTimes(1);
  reject(new Error("Disk full"));
  await vi.waitFor(() => expect(copyUrl.disabled).toBe(false));
  expect(copyToken.disabled).toBe(false);
  expect(document.activeElement).toBe(regenerate);
  expect(regenerate.getAttribute("aria-disabled")).toBe("false");
  expect(view.getByRole("alert").textContent).toBe("Could not regenerate the API token. Try again.");
  expect(view.getByRole("alert").classList.contains("err")).toBe(true);
});

test("opening confirmation saves nothing and focuses Cancel, including repeated clicks", async () => {
  const onSave = vi.fn(async () => null);
  const random = vi.spyOn(crypto, "getRandomValues");
  const view = render(ApiAccess, { port: 7878, token: "current", onSave });
  const regenerate = view.getByText("Regenerate token");
  await fireEvent.click(regenerate);
  const cancel = view.getByRole("button", { name: "Cancel" });
  expect(document.activeElement).toBe(cancel);
  regenerate.focus();
  await fireEvent.click(regenerate);
  expect(document.activeElement).toBe(cancel);
  expect(view.getAllByRole("group")).toHaveLength(1);
  expect(onSave).not.toHaveBeenCalled();
  expect(random).not.toHaveBeenCalled();
  expect((view.getByLabelText("API token") as HTMLInputElement).value).toBe("current");
});

test("confirm saves once even when clicked twice and restores focus before saving", async () => {
  let resolve!: (value: string | null) => void;
  const onSave = vi.fn(() => {
    expect(document.activeElement).toBe(regenerate);
    return new Promise<string | null>((r) => { resolve = r; });
  });
  const view = render(ApiAccess, { port: 7878, token: "current", onSave });
  const regenerate = view.getByText("Regenerate token") as HTMLButtonElement;
  await fireEvent.click(regenerate);
  const confirm = view.getByRole("button", { name: "Regenerate and disconnect" });
  confirm.focus();
  // Dispatch both clicks before Svelte removes the confirmation from the DOM.
  confirm.click();
  confirm.click();
  expect(onSave).toHaveBeenCalledTimes(1);
  expect(document.activeElement).toBe(regenerate);
  await vi.waitFor(() => expect(regenerate.getAttribute("aria-disabled")).toBe("true"));
  expect(regenerate.disabled).toBe(false);
  expect(view.queryByRole("group")).toBeNull();
  resolve(null);
  await vi.waitFor(() => expect(view.getByRole("status").textContent).toBe("Token regenerated. Existing token clients were disconnected; update their URLs before reconnecting."));
  expect(document.activeElement).toBe(regenerate);
});

test("Cancel closes confirmation without saving and restores focus", async () => {
  const onSave = vi.fn(async () => null);
  const view = render(ApiAccess, { port: 7878, token: "current", onSave });
  const regenerate = view.getByText("Regenerate token");
  await fireEvent.click(regenerate);
  await fireEvent.click(view.getByRole("button", { name: "Cancel" }));
  expect(view.queryByRole("group")).toBeNull();
  expect(onSave).not.toHaveBeenCalled();
  expect(document.activeElement).toBe(regenerate);
  expect((view.getByLabelText("API token") as HTMLInputElement).value).toBe("current");
});

test.each(["Cancel", "API token", "body"])("Escape from %s closes confirmation without saving and restores focus", async (target) => {
  const onSave = vi.fn(async () => null);
  const view = render(ApiAccess, { port: 7878, token: "current", onSave });
  const regenerate = view.getByText("Regenerate token");
  await fireEvent.click(regenerate);
  const element = target === "body" ? document.body : target === "API token" ? view.getByLabelText(target) : view.getByRole("button", { name: target });
  element.focus();
  await fireEvent.keyDown(element, { key: "Escape" });
  expect(view.queryByRole("group")).toBeNull();
  expect(onSave).not.toHaveBeenCalled();
  expect(document.activeElement).toBe(regenerate);
  expect((view.getByLabelText("API token") as HTMLInputElement).value).toBe("current");
});

test("ignores handled Escape and Escape outside the card", async () => {
  const onSave = vi.fn(async () => null);
  const view = render(ApiAccess, { port: 7878, token: "current", onSave });
  await fireEvent.click(view.getByText("Regenerate token"));
  const cancel = view.getByRole("button", { name: "Cancel" });
  const handled = new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true });
  handled.preventDefault();
  await fireEvent(cancel, handled);
  expect(view.getByRole("group")).toBeTruthy();
  const outside = document.createElement("button");
  document.body.append(outside);
  try {
    outside.focus();
    await fireEvent.keyDown(outside, { key: "Escape" });
    expect(view.getByRole("group")).toBeTruthy();
    expect(document.activeElement).toBe(outside);
    expect(onSave).not.toHaveBeenCalled();
  } finally { outside.remove(); }
});

test("both confirmation buttons describe the warning with a unique id per instance", async () => {
  const props = { port: 7878, token: "current", onSave: async () => null };
  const first = render(ApiAccess, props);
  render(ApiAccess, props);
  const ids: string[] = [];
  for (const regenerate of first.getAllByText("Regenerate token")) {
    await fireEvent.click(regenerate);
    const card = regenerate.closest("section")!;
    const group = card.querySelector('[role="group"]')!;
    expect(group.getAttribute("aria-label")).toBeTruthy();
    const warning = group.querySelector("p")!;
    expect(warning.textContent).toBe("Regenerate the API token? Clients using the current token will be disconnected and need the new URL.");
    expect(warning.id).not.toBe("");
    for (const button of group.querySelectorAll("button")) {
      expect(button.getAttribute("aria-describedby")).toBe(warning.id);
    }
    expect(group.querySelectorAll("button")).toHaveLength(2);
    ids.push(warning.id);
  }
  expect(new Set(ids).size).toBe(2);
});

test.each(["returned", "thrown"])("a successful copy clears a %s regeneration failure", async (failure) => {
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: vi.fn().mockResolvedValue(undefined) } });
  const onSave = vi.fn(async () => {
    if (failure === "thrown") throw new Error("Disk full");
    return "Disk full";
  });
  const view = render(ApiAccess, { port: 7878, token: "confirmed", onSave });
  await fireEvent.click(view.getByText("Regenerate token"));
  await fireEvent.click(view.getByRole("button", { name: "Regenerate and disconnect" }));
  expect(view.getByRole("alert").classList.contains("err")).toBe(true);
  await fireEvent.click(view.getByText("Copy token"));
  expect(view.queryByRole("alert")).toBeNull();
  expect(view.getByRole("status").textContent).toBe("Copied.");
  expect(view.getByRole("status").classList.contains("err")).toBe(false);
});
