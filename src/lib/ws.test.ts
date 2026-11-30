import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { connectSnapshots } from "./ws";

class FakeSocket {
  static instances: FakeSocket[] = [];
  onopen: (() => void) | null = null;
  onclose: (() => void) | null = null;
  onmessage: ((event: { data: string }) => void) | null = null;
  onerror: (() => void) | null = null;
  close = vi.fn(() => this.onclose?.());
  constructor(public url: string) { FakeSocket.instances.push(this); }
}
const latest = () => FakeSocket.instances.at(-1)!;
beforeEach(() => {
  vi.useFakeTimers();
  FakeSocket.instances = [];
  vi.stubGlobal("WebSocket", FakeSocket);
});
afterEach(() => { vi.useRealTimers(); vi.unstubAllGlobals(); });

test("close reports disconnected; retries double to 5 seconds and reset on open", () => {
  const onStatus = vi.fn();
  const dispose = connectSnapshots("ws://localhost/ws", vi.fn(), onStatus);
  for (const delay of [500, 1000, 2000, 4000, 5000, 5000]) {
    const count = FakeSocket.instances.length;
    latest().onclose?.();
    expect(onStatus).toHaveBeenLastCalledWith(false);
    vi.advanceTimersByTime(delay - 1);
    expect(FakeSocket.instances).toHaveLength(count);
    vi.advanceTimersByTime(1);
    expect(FakeSocket.instances).toHaveLength(count + 1);
  }
  latest().onopen?.();
  expect(onStatus).toHaveBeenLastCalledWith(true);
  latest().onclose?.();
  const count = FakeSocket.instances.length;
  vi.advanceTimersByTime(499);
  expect(FakeSocket.instances).toHaveLength(count);
  vi.advanceTimersByTime(1);
  expect(FakeSocket.instances).toHaveLength(count + 1);
  dispose();
});

test("dispose cancels a pending reconnect", () => {
  const dispose = connectSnapshots("ws://localhost/ws", vi.fn());
  latest().onclose?.();
  dispose();
  vi.advanceTimersByTime(20000);
  expect(FakeSocket.instances).toHaveLength(1);
});

test("dispose closes an open socket without reconnecting", () => {
  const dispose = connectSnapshots("ws://localhost/ws", vi.fn());
  const socket = latest();
  socket.onopen?.();
  dispose();
  expect(socket.close).toHaveBeenCalledOnce();
  vi.advanceTimersByTime(20000);
  expect(FakeSocket.instances).toHaveLength(1);
});

test("only valid snapshot frames are delivered", () => {
  const receive = vi.fn();
  const dispose = connectSnapshots("ws://localhost/ws", receive);
  latest().onmessage?.({ data: "invalid" });
  latest().onmessage?.({ data: '{"type":"other"}' });
  latest().onmessage?.({ data: '{"type":"snapshot","data":{"trackKey":"a|b"}}' });
  expect(receive).toHaveBeenCalledExactlyOnceWith({ trackKey: "a|b" });
  dispose();
});


test("constructor failure reports disconnected, retries and delivers a snapshot", () => {
  let attempts = 0;
  vi.stubGlobal("WebSocket", class extends FakeSocket {
    constructor(url: string) {
      if (++attempts === 1) throw new DOMException("Blocked", "SecurityError");
      super(url);
    }
  });
  const receive = vi.fn();
  const onStatus = vi.fn();
  const dispose = connectSnapshots("ws://localhost/ws", receive, onStatus);
  expect(onStatus).toHaveBeenLastCalledWith(false);
  vi.advanceTimersByTime(499);
  expect(FakeSocket.instances).toHaveLength(0);
  vi.advanceTimersByTime(1);
  expect(FakeSocket.instances).toHaveLength(1);
  latest().onopen?.();
  expect(onStatus).toHaveBeenLastCalledWith(true);
  latest().onmessage?.({ data: '{"type":"snapshot","data":{"trackKey":"a|b"}}' });
  expect(receive).toHaveBeenCalledExactlyOnceWith({ trackKey: "a|b" });
  latest().onclose?.();
  dispose();
  vi.advanceTimersByTime(20000);
  expect(FakeSocket.instances).toHaveLength(1);
});

test("dispose cancels retries after repeated constructor failures", () => {
  let attempts = 0;
  vi.stubGlobal("WebSocket", class {
    constructor() {
      attempts++;
      throw new SyntaxError("Invalid URL");
    }
  });
  const dispose = connectSnapshots("bad url", vi.fn());
  vi.advanceTimersByTime(499);
  expect(attempts).toBe(1);
  vi.advanceTimersByTime(1);
  expect(attempts).toBe(2);
  vi.advanceTimersByTime(999);
  expect(attempts).toBe(2);
  vi.advanceTimersByTime(1);
  expect(attempts).toBe(3);
  dispose();
  vi.advanceTimersByTime(20000);
  expect(attempts).toBe(3);
});
