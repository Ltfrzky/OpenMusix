# OpenMusix WebSocket API v1

Connect to `ws://127.0.0.1:7878/api/v1/ws` (use the configured port).
The server binds only to loopback and accepts the same Host names as the overlay:
`127.0.0.1`, `localhost`, and `localtest.me`, with the configured port (optional on port 80).
`/ws` remains an internal, unstable snapshot protocol.

All browser Origins, including the app's own Origin, require `?token=TOKEN`.
Copy the URL or regenerate the per-install token in Settings or the OBS URL panel.
Missing or wrong browser tokens receive HTTP 403. Clients without an Origin need no
token. This is local access, not authentication against other programs on your PC.
Regeneration closes existing connections authenticated with a token and rejects
the old token on future connections. No-Origin clients that sent no token stay connected.
A supplied nonempty token must be valid even without an Origin; an empty query
value is treated as absent. Never publish a token URL or put it in logs or shared
overlay source.

```js
const socket = new WebSocket("ws://127.0.0.1:7878/api/v1/ws?token=YOUR_TOKEN");
socket.onmessage = ({ data }) => {
  const event = JSON.parse(data);
  if (event.type === "line") document.querySelector("#lyric").textContent = event.text;
  if (event.type === "idle" || event.type === "lyrics" || event.type === "playback") document.querySelector("#lyric").textContent = "";
};
```

Each text frame is one JSON object with a `type`. On connect: `hello`, then
`track`, `playback`, `lyrics`, and the current `line` if one exists. With no track:
`hello`, `idle`. Later only changed state events are sent, in that order, followed
by the current line on playback changes, or a changed line at a timed boundary. A new track or lyric set re-sends its current line. Intermediate
snapshots may be coalesced for slow readers. Reconnect to get current state;
there is no replay or client subscription command. Ignore unknown fields and event
types for forward compatibility within v1.

At most 32 public API connections may be open per server. Additional upgrades
receive HTTP 503 until a connection closes. This limit does not apply to `/ws`.

The API is read-only. Any incoming frame closes the connection. Incoming messages
and frames are limited to 4 KiB. Outgoing events are limited to 1 MiB each;
the WebSocket write buffer is capped at 1 MiB plus 1 KiB for framing. There is no
per-client event queue: only a latest snapshot and one outgoing frame, with a
five-second send deadline. Oversized outgoing events close the connection.
Slow or disconnected clients must reconnect.

## Events

### hello

Protocol version, once per connection.

```json
{"type":"hello","version":1}
```

### track

Metadata of the current track. `album`, `durationMs`, and `artUrl` may be null.
Art URLs are absolute HTTP URLs (including local `/art/` URLs resolved to the server).

```json
{"type":"track","title":"Song","artist":"Artist","album":null,"durationMs":3000,"artUrl":"http://127.0.0.1:7878/art/key"}
```

### playback

Raw player position in milliseconds and the Unix epoch millisecond time it was
sampled. While playing, estimate position as `positionMs + max(0, Date.now() - sampledAt)`.
Pause holds the sampled position. Offsets affect lyric timings, not the player clock.
Playback events arrive on player samples, seeks, and play/pause changes; no fixed heartbeat.

```json
{"type":"playback","isPlaying":false,"positionMs":1000,"sampledAt":10000}
```

### lyrics

Replaces the entire lyric set. `kind` is `synced`, `plain`, `loading`, `error`,
`notFound`, `instrumental`, or `hidden`. All kinds include `lines`; non-text kinds
use an empty array. Plain text is split into lines with `timeMs: null`, without words.
Hidden songs never send `line`, even if lyrics are available. Clear any current
line on `lyrics`, `track`, or `idle`, then use the next `line` if sent. Before the
first timed line there is no current line event, including after a backward seek.

Synced lines include optional F-10 `words` when provided by the lyrics source;
empty word arrays are omitted. Word times are absolute track times, not relative
to their line. Both line and word times subtract the combined global and track
offset, so a positive offset makes lyrics appear earlier. Times are signed and
may be negative; no clipping at zero. The example uses a +250 ms combined offset.

```json
{"type":"lyrics","kind":"synced","lines":[{"timeMs":750,"text":"Hello","words":[{"timeMs":750,"text":"Hel"},{"timeMs":1150,"text":"lo"}]},{"timeMs":1750,"text":"World"}]}
```

### line

Zero-based index into synced `lines`, original text, and offset-adjusted start/end
in milliseconds. `endMs` is the next line's start, or track duration for the final
line, or null if unknown. Last line remains current until track/lyrics changes.
Selection matches `/currentline.txt` (the latter additionally flattens whitespace).
Server timers emit boundaries without requiring player samples. Seek, pause,
track, offset, and hidden-state changes cancel and reschedule the timer.
On a seek before the first line, a `playback` event clears the current line;
clients should also clear on playback changes before reusing a subsequent line.

```json
{"type":"line","index":0,"text":"Hello","startMs":750,"endMs":1750}
```

### idle

No current track. Discard prior track, playback, lyrics, and line state.
Pausing a known track is `playback {isPlaying:false}`, not idle. Overlay style,
romanization, plain-lyrics visibility and hide-when-idle preferences do not affect v1.

```json
{"type":"idle"}
```
