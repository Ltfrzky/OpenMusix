import { expect, test } from "vitest";
import { overlayEndpoints } from "./endpoints";

test.each([
  ["http://127.0.0.1:7878/overlay", "127.0.0.1:7878"],
  ["http://localhost:9000/overlay", "localhost:9000"],
  ["http://localtest.me/overlay", "localtest.me"],
  ["http://localtest.me:7878/overlay", "localtest.me:7878"],
  ["tauri://localhost/overlay.html?float=1&port=9000", "127.0.0.1:9000"],
  ["tauri://localhost/overlay.html", "127.0.0.1:7878"],
])("derives endpoints from %s", (url, host) => {
  expect(overlayEndpoints(new URL(url))).toEqual({ wsUrl: `ws://${host}/ws`, artBase: `http://${host}` });
});

test("HTTP sources ignore the app port query", () => {
  expect(overlayEndpoints(new URL("http://localhost:9000/overlay?port=7878")).wsUrl).toBe("ws://localhost:9000/ws");
});
test("HTTPS uses secure endpoints", () => {
  expect(overlayEndpoints(new URL("https://example.com/overlay"))).toEqual({ wsUrl: "wss://example.com/ws", artBase: "https://example.com" });
});

test.each(["http://tauri.localhost", "https://tauri.localhost", "http://localhost:1420"])("Tauri runtime at %s uses the configured server", (origin) => {
  expect(overlayEndpoints(new URL(origin + "/overlay.html?float=1&port=9000"), true))
    .toEqual({ wsUrl: "ws://127.0.0.1:9000/ws", artBase: "http://127.0.0.1:9000" });
});


test.each(["abc", "0", "70000", "8080abc", "", "1.5", "-1"])("invalid app port %s falls back to 7878", (port) => {
  for (const [origin, appOrigin] of [["tauri://localhost", false], ["https://tauri.localhost", true]] as const) {
    expect(overlayEndpoints(new URL(origin + "/overlay.html?port=" + port), appOrigin))
      .toEqual({ wsUrl: "ws://127.0.0.1:7878/ws", artBase: "http://127.0.0.1:7878" });
  }
});

test.each([1, 8080, 65535])("valid app port %i is used", (port) => {
  expect(overlayEndpoints(new URL("tauri://localhost/overlay.html?port=" + port)))
    .toEqual({ wsUrl: "ws://127.0.0.1:" + port + "/ws", artBase: "http://127.0.0.1:" + port });
});

test("served pages ignore an invalid app port", () => {
  expect(overlayEndpoints(new URL("http://localhost:9000/overlay?port=abc")))
    .toEqual({ wsUrl: "ws://localhost:9000/ws", artBase: "http://localhost:9000" });
});
