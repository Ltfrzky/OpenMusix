# OpenMusix backlog

Audit of `feat/improvement-loop` @ `7fb7a82` (2026-11-29). Scope: README, `src-tauri/src` (hub, server, app pipeline, lyrics, playback, settings, commands, lrc, normalize), `src/panel`, `src/overlay`, `src/lib`, and the existing Vitest / cargo tests.

Every bug below cites the code that causes it and the input that triggers it. Items are ordered by priority, then by value. **Sprint 1** marks the six items recommended first: P0/P1 bugs plus small, high-value fixes, all effort S or M.

Legend: **P0** breaks a documented flow · **P1** visible on stream or blocks a common task · **P2** polish, robustness or perf. Effort: **S** ≤ ½ day · **M** 1–2 days · **L** > 2 days.

## Summary

| ID | Title | Type | Pri | Effort | Sprint 1 |
|----|-------|------|-----|--------|----------|
| B-1 | Port 80 (the documented TikTok fallback) cannot be set | Bug | P0 | S | ✅ |
| B-2 | Overlay connects to the wrong port when opened via `localtest.me` / `localhost` | Bug | P0 | S | ✅ |
| B-3 | Focus view stops centring the current line after layout changes | Bug | P1 | S | ✅ |
| B-4 | Local `.lrc` overrides can't match titles/artists with filename-illegal characters | Bug | P1 | S | ✅ |
| F-1 | "Reload lyrics" for the current song | Feature | P1 | S | ✅ |
| I-1 | Fade the overlay out when it loses its connection to the app | Improvement | P1 | S | ✅ |
| F-2 | "Hide lyrics for this song" (wrong-lyrics kill switch) | Feature | P1 | M | |
| B-5 | Panel sliders and colour pickers jump back while dragging | Bug | P2 | S | |
| B-6 | Failed autostart or floating-window toggles stay saved as "on" | Bug | P2 | S | |
| B-7 | "Hide when nothing is playing" has no visible effect | Bug | P2 | S | |
| B-8 | Spotify refinement is lost for multi-artist tracks | Bug | P2 | M | |
| I-2 | Stop the 60 fps overlay loop when nothing needs animating | Improvement | P2 | S | |
| I-3 | Spotify poller re-broadcasts the full snapshot every 2 s | Improvement | P2 | S | |
| I-4 | Edit Focus and Widget looks without switching the live layout | Improvement | P2 | M | |
| I-5 | Harden LRC parsing and title normalization | Improvement | P2 | S | |
| I-6 | Surface errors from fire-and-forget panel actions | Improvement | P2 | S | |
| F-3 | Global hotkeys for per-song timing nudges | Feature | P2 | M | |
| F-4 | Plain-text / JSON "now playing" endpoint for OBS Text sources and bots | Feature | P2 | S | |

---

## P0

### B-1 · Done · Port 80 (the documented TikTok fallback) cannot be set — **Sprint 1**
- **Type:** Bug · **Priority:** P0 · **Effort:** S
- **Rationale:** The README (TikTok section) and the panel (`src/panel/ObsUrl.svelte:51`, "set the port to 80 in Settings") tell TikTok LIVE Studio users to switch to port 80. But `src/panel/SettingsView.svelte:33-34` rejects any port below 1024 ("Choose a port between 1024 and 65535."), and the input has `min="1024"` (`:85`). So the documented fix can't be done. In addition, when binding fails with `PermissionDenied` (port 80 without root on Linux, or a Windows/Hyper-V excluded port range), `src-tauri/src/server.rs:206` reports it as `PortInUse`, and `PortBanner.svelte` then says "in use by another program", which is wrong.
- **Acceptance criteria:**
  - Entering `80` and pressing Apply saves the port; the server restarts on 80 and the TikTok URL shows `http://localtest.me/overlay`.
  - Other ports from 1 to 1023 are either accepted with a warning about admin/root rights or rejected with a message that names 80 as the exception. Pick one and test it.
  - A bind failure with `ErrorKind::PermissionDenied` produces a distinct status (e.g. `ServerStatus::PermissionDenied { port }`, or `Failed` with a clear message). The banner says the port needs elevated rights, is reserved by the OS, or is held exclusively by another program.
  - Vitest: `applyPort` accepts 80 and rejects 0 / 70000. Cargo: status mapping unit test.

### B-2 · Done · Overlay connects to the wrong port when opened via `localtest.me` / `localhost` — **Sprint 1**
- **Implementation note:** Browser sources use their page authority. Explicit Tauri runtime detection preserves the configured loopback endpoint on Windows HTTP(S) app origins and the development server, as well as non-HTTP app origins.
- **Type:** Bug · **Priority:** P0 · **Effort:** S
- **Rationale:** `src/overlay/main.ts:12-14` treats the page as "served" only when `location.hostname === "127.0.0.1"`. For every other host it builds `ws://127.0.0.1:${?port ?? 7878}/ws`. The server allows `localhost` and `localtest.me` (`server.rs:66-71`), and the panel hands out `http://localtest.me[:port]/overlay` for TikTok, which never has a `?port=`.
  - Input: port 80, URL `http://localtest.me/overlay` → WebSocket goes to `127.0.0.1:7878` → nothing listens there → the overlay stays blank. Album art also breaks, because `artBase` is `http://127.0.0.1:7878` (`main.ts:18`).
  - Input: port 9000, URL `http://localhost:9000/overlay` → same failure.
  - This only works today when the port happens to be 7878. Together with B-1, this breaks the whole TikTok fallback.
- **Acceptance criteria:**
  - Move endpoint derivation into a pure function, e.g. `overlayEndpoints(location) → { wsUrl, artBase }`, and unit-test it. Over `http:`, any host uses `location.host`, including `localtest.me` on port 80 with no port in the URL. Only non-http origins (the Tauri floating window) fall back to `127.0.0.1:${port}`.
  - Tests cover `127.0.0.1:7878`, `localhost:9000`, `localtest.me` (port 80), `localtest.me:7878`, and `tauri://localhost/overlay.html?float=1&port=9000`.
  - Manual check: with port 80, `http://localtest.me/overlay` in a browser shows live lyrics and art.

## P1

### B-3 · Done · Focus view stops centring the current line after layout changes — **Sprint 1**
- **Type:** Bug · **Priority:** P1 · **Effort:** S
- **Rationale:** `src/overlay/FocusView.svelte:33-36` measures `el.offsetTop` / `offsetHeight` inside an `$effect` that only re-runs when `anchor` or `els[anchor]` changes. Layout often changes without either changing, and then the column stays at a stale offset until the next line:
  - **Web font load:** the overlay imports Outfit/Inter/Lora (`main.ts:1-3`). The first measurement uses the fallback font, and line heights change when the real font arrives.
  - **Romanization arriving later:** `AppCtx::refresh_roman` (`src-tauri/src/app.rs:41-69`) publishes `roman` after the lyrics are already on screen. "Below" display adds a second row to every line.
  - **Style edits:** font size, alignment and line count from the StyleEditor.
  - **Resizing:** an OBS source resize, or the floating window in `fit` mode (`styleVars.ts:16`, `11vh`).
  - Effect: the active line sits off-centre, or partly under the 14 % / 86 % fade mask, during intros and long instrumental gaps, which is exactly when it stays on screen longest.
- **Acceptance criteria:**
  - Re-centre whenever the column's or the active line's size changes, e.g. with a `ResizeObserver` on `.column`, plus `document.fonts.ready`. Disconnect the observer on destroy.
  - Changing `fontSizePx`, or setting `roman` on the same lyrics without changing `index`, updates the `translateY` so the active line's centre is within 1 px of the stage centre. Test this with a stubbed `ResizeObserver` and faked `offsetTop`.
  - No regression in the existing `Overlay.test.ts` cases.

### B-4 · Done · Local `.lrc` overrides can't match titles/artists with filename-illegal characters — **Sprint 1**
- **Type:** Bug · **Priority:** P1 · **Effort:** S
- **Rationale:** `src-tauri/src/lyrics/local.rs:9-18` compares `match_key(clean_artist(a))` and `match_key(clean_title(ti, a))` from the file stem with the track's metadata, character for character. Windows filenames can't contain `\ / : * ? " < > |`, so the matching file can never be created for, e.g., artist `AC/DC`, title `Who Are You?`, `Re: Stacks`, or `"Heroes"`. The README's "Your own lyrics" feature silently does nothing for these songs.
- **Acceptance criteria:**
  - Before comparing, both sides go through a `filename_key` that drops or replaces the characters `\ / : * ? " < > |`, e.g. `AC/DC` ≡ `ACDC` ≡ `AC_DC`.
  - Cargo tests: `ACDC - Thunderstruck.lrc` (and `AC_DC - …`) matches track `AC/DC` / `Thunderstruck`. `The Who - Who Are You.lrc` matches `Who Are You?`. Existing local tests still pass.
  - The README's "Your own lyrics" section says how to name files for such songs (one sentence).

### F-1 · Done · "Reload lyrics" for the current song — **Sprint 1**
- **Type:** Feature · **Priority:** P1 · **Effort:** S
- **Rationale:** Lyrics resolve once per track: `needs_resolve` (`src-tauri/src/app.rs:90-104`) returns false for the same key and duration. Three cases leave the user stuck until the song changes:
  - A `.lrc` dropped into the lyrics folder (README: "They win over downloaded lyrics") doesn't apply to the song that's playing.
  - `clear_lyrics_cache` (`commands.rs:216-218`) only deletes files and doesn't re-resolve.
  - After the 5/15/45 s retries (`app.rs:85`), `LyricsStatus::Error` is final for that track, so a Wi-Fi blip at song start costs the whole song. The panel shows "Lyrics offline" (`NowPlayingCard.svelte:29`) with no way out.
- **Acceptance criteria:**
  - New command `reload_lyrics`: bumps the pipeline generation, deletes the cache entry for the current `track_key`, sets lyrics to `Loading`, and runs `resolve_until` again (local folder → LRCLIB).
  - The NowPlayingCard shows a "Reload" button next to the lyrics chip whenever a track is playing. It is disabled while the status is `loading`.
  - Dropping `Artist - Title.lrc` for the current song and pressing Reload shows the local lyrics without skipping the track.
  - Cargo test: reload after `Error` publishes `Ready` once the mock LRCLIB recovers. A stale reload result is discarded if the track changed meanwhile.

### I-1 · Done · Fade the overlay out when it loses its connection to the app — **Sprint 1**
- **Type:** Improvement · **Priority:** P1 · **Effort:** S
- **Rationale:** `src/overlay/OverlayApp.svelte:10` calls `connectSnapshots` without the `onStatus` callback (`src/lib/ws.ts:4,15,26`), and the snapshot is never cleared. If OpenMusix crashes, quits, or changes port mid-stream, OBS keeps the last snapshot. `PlaybackClock` keeps counting forward from the last sample (`timing.ts:20-23`), so lyrics keep scrolling with no song behind them, then freeze on the last line.
- **Acceptance criteria:**
  - After 3 s disconnected, the overlay fades out using the existing idle transition. The first snapshot after reconnecting restores it.
  - The floating window behaves the same way.
  - Vitest for `ws.ts`, with a fake WebSocket and fake timers:
    - `onStatus(false)` fires on close.
    - The reconnect delay doubles from 500 ms up to 5 s and resets on open.
    - Dispose stops reconnecting.
  - A component test shows the overlay hidden 3 s after a simulated disconnect.

### F-2 · Done · "Hide lyrics for this song" (wrong-lyrics kill switch) — **Sprint 2**
- **Type:** Feature · **Priority:** P1 · **Effort:** M
- **Rationale:** The guard (`lyrics/matching.rs:34-52`) is strict, but `/api/get` results are accepted on duration alone (`from_search = false`, `:43-46`). Covers, karaoke uploads, and community records with wrong text can still get through. A streamer who sees wrong (or explicit) lyrics on air has no quick fix today: the per-song nudge only shifts timing.
- **Acceptance criteria:**
  - Settings gain `hiddenTracks: string[]` (keyed like `trackOffsetsMs`, by `track_key`), persisted and clamped like other settings.
  - The panel has a "Hide lyrics for this song" toggle on the NowPlayingCard. When on, the snapshot carries a flag, and the overlay shows only title/artist, like NotFound, for that track, now and on future plays.
  - Toggling it off restores the lyrics without a new lookup.
  - Cargo test for the project/serialize round trip. Vitest: the overlay renders no `.om-line` when the flag is set.

## P2

### B-5 · Done · Panel sliders and colour pickers jump back while dragging — **Sprint 2**
- **Type:** Bug · **Priority:** P2 · **Effort:** S
- **Rationale:** `saveSoon` (`src/panel/App.svelte:51-61`) debounces edits by 150 ms, then calls `save(p)`, and `save` overwrites local state with the backend's response (`:44`). If the user keeps dragging after the debounce fires, the reply for the older value arrives after the local state has moved on. `settings` snaps back to the old value, so the controlled `<input type=range>` thumb (`OffsetControls.svelte:31`, `StyleEditor.svelte:68-74`) jumps under the cursor until the next debounce. The overlay and preview flicker between values too.
  - Repro: drag "All songs" slowly with short pauses.
- **Acceptance criteria:**
  - When a save response arrives, fields still in `pending`, or edited after that request was sent, keep their local values.
  - Vitest with fake timers and a deferred `update_settings` mock: edit A → timer fires → edit B before A resolves → resolve A → `settings.globalOffsetMs` stays B.
  - The existing "sends only that field" test still passes.

### B-6 · Done · Failed autostart or floating-window toggles stay saved as "on" — **Sprint 2**
- **Type:** Bug · **Priority:** P2 · **Effort:** S
- **Rationale:** `update_settings` (`src-tauri/src/commands.rs:81-122`) saves the patch first, then applies side effects. A failed hotkey is rolled back (`:99-105`), but a failed `autolaunch().enable()` (`:107-111`) or `floating_window()` (`:112-114`) only returns `Err`. The panel then reloads settings (`App.svelte:47`), which still say `startWithWindows: true` / `floatingWindow: true`. So the switch shows "on" although nothing happened, and the window is retried on every later toggle.
- **Acceptance criteria:**
  - On a side-effect failure, the field is restored to its old value (as for the hotkey) and the error is returned. The reloaded settings show the old value.
  - Extract a testable helper, e.g. `apply_side_effects(old, new, effects: &impl Effects)`, with a fake that fails. A cargo test asserts the rollback for autostart and the floating window.

### B-7 · Done · "Hide when nothing is playing" has no visible effect — **Sprint 2**
- **Type:** Bug · **Priority:** P2 · **Effort:** S
- **Rationale:** In `src/overlay/Overlay.svelte`, when `nowPlaying` is `null` the root already gets `class:idle` (`:68`), which sets `opacity: 0` (`:98-101`), and it renders nothing inside (`{#if np}` at `:74`). `hideWhenIdle` (`:65`) only removes a div that is already empty and invisible, so the Settings switch ("Hide the overlay when nothing is playing", `SettingsView.svelte:96`) changes nothing on stream. Meanwhile a paused player, the common "idle" case (a paused browser tab still owns the media session), keeps the overlay at 45 % opacity indefinitely (`:95-97`).
- **Acceptance criteria:**
  - With the switch on, the overlay also hides when playback has been paused for at least 5 s, and reappears as soon as playback resumes. With it off, the current behaviour stays: dimmed while paused, faded out when idle.
  - The Settings label matches the behaviour, e.g. "Hide the overlay when paused or nothing is playing".
  - Vitest with fake timers: paused + switch on → `.om-root` gone after 5 s and back on `isPlaying: true`.

### B-8 · Spotify refinement is lost for multi-artist tracks
- **Type:** Bug · **Priority:** P2 · **Effort:** M
- **Rationale:** `merge` (`src-tauri/src/playback/merger.rs:26`) uses Spotify's data only when `track_key(spotify) == track_key(pc)`, an exact `artist|title` match. The Web API source joins every artist (`playback/spotify.rs`, `parse_currently_playing`: `"A, B"`). OS sources often report only the primary artist; the macOS AppleScript fallback reads `artist of t` (`macos_parse.rs:116`). For a song like "Song" by A feat. B, the keys `a|song` and `a, b|song` differ, so the PC wins and the user loses the timing and art that "Connect Spotify" promises, with no sign in the UI. *Verify on device which OS sources report only one artist. The code path is certain; how often it happens depends on the player.*
- **Acceptance criteria:**
  - "Same track" means the cleaned titles are equal and either artist key contains the other, the same rule as `passes_guard` with `from_search = true`. Move that rule into a shared helper.
  - Cargo test: PC `{title: "Song", artist: "A"}` plus Spotify `{title: "Song", artist: "A, B"}` → merged `source == Spotify`, using Spotify's position and duration. `pc_wins_on_different_track` still passes.

### I-2 · Done · Stop the 60 fps overlay loop when nothing needs animating — **Sprint 2**
- **Type:** Improvement · **Priority:** P2 · **Effort:** S
- **Rationale:** `src/overlay/Overlay.svelte:51-62` runs a `requestAnimationFrame` loop permanently. It runs with no synced lines (`index = -1` each frame), while paused, and while idle. Every OBS browser source and the panel preview each run one. On streaming PCs, CPU in the OBS browser process matters.
- **Acceptance criteria:**
  - The loop runs only when there are synced lines and playback is playing. Otherwise `index` is computed once and the loop stops. Alternatively, a `setTimeout` to the next line boundary replaces rAF.
  - Vitest: with `lines = []`, or `isPlaying: false`, the rAF stub isn't called again after the first frame. Line changes still happen on time (existing tests plus one timing test).

### I-3 · Done · Sprint 3 · Spotify poller re-broadcasts the full snapshot every 2 s
- **Type:** Improvement · **Priority:** P2 · **Effort:** S
- **Rationale:** `run_poller` (`src-tauri/src/playback/spotify.rs:154`) sends an event whenever the parsed snapshot differs from the previous one. `position_ms` and `sampled_at` change on every poll, so it sends every 2 s. Each event rewrites `now_playing` in the hub, which pushes the whole snapshot (all lyrics, both styles) to every WebSocket client and the panel (`server.rs:157-175`, `app.rs:181-190`). The Linux and macOS pollers already use `changed_beyond_drift` (`playback/system.rs:111-128`) to avoid this.
- **Acceptance criteria:**
  - The Spotify poller only sends when `changed_beyond_drift(last, new)` is true (track, play state, or drift > 1.5 s).
  - Cargo test: two polls 2 s apart with normal progress → one event. A seek → a second event.

### I-4 · Done · Sprint 3 · Edit Focus and Widget looks without switching the live layout
- **Type:** Improvement · **Priority:** P2 · **Effort:** M
- **Rationale:** The StyleEditor always edits `settings.styles[mode]`, where `mode` is the live layout (`src/panel/App.svelte:137`). A streamer with a pinned `?mode=widget` source who is live in Focus has to flip the live layout to restyle the widget. The flip is visible on stream for any source that follows the switch.
- **Acceptance criteria:**
  - The StyleEditor has its own Focus/Widget tab, which starts on the live mode, and the Monitor previews the tab being edited. Neither changes `settings.mode`.
  - Vitest: switching the editor tab to Widget and changing the size sends `styles.widget.fontSizePx` and doesn't call `set_mode`.

### I-5 · Done · Sprint 3 · Harden LRC parsing and title normalization
- **Type:** Improvement · **Priority:** P2 · **Effort:** S
- **Rationale:**
  - `parse_stamp` (`src-tauri/src/lrc.rs:17-22`) rejects fractions longer than 3 digits, so the stamp is dropped silently and the line disappears (input: `[00:12.3456]Hi` → no line).
  - Enhanced/A2 LRC word stamps (`[00:12.00]<00:12.00>Hel<00:12.40>lo`), common in local files, are displayed as raw text.
  - `[Offset:…]` in another case is ignored (`:42`).
  - `BRACKETS` (`normalize.rs:7-8`) runs before NFKC, so full-width brackets aren't stripped (input: `夜に駆ける（TV Size）`). The NFKC step in `match_key` only runs afterwards.
- **Acceptance criteria:**
  - Cargo tests: `[00:12.3456]a` → 12345 ms. `<mm:ss.xx>` inline tags are removed from the text. `[OFFSET:+500]` is honoured. `clean_title("Song（TV Size）", "A") == "Song"`.
  - All existing `lrc` and `normalize` tests still pass.

### I-6 · Done · Surface errors from fire-and-forget panel actions — **Sprint 2**
- **Type:** Improvement · **Priority:** P2 · **Effort:** S
- **Rationale:** Several panel actions ignore failures, which leaves unhandled rejections and gives the user no feedback:
  - `OffsetControls.svelte:12,44` nudge/reset (`invoke` with no catch).
  - `ObsUrl.svelte:17` `navigator.clipboard.writeText`, which can reject in the webview.
  - `App.svelte:63-66` `setMode`, which also leaves the optimistic `settings.mode` in place on failure.
- **Acceptance criteria:**
  - Each action catches errors and shows a short inline message, or reverts the optimistic state.
  - Copy failure falls back to selecting the URL text.
  - Vitest: a rejected `nudge_track_offset` mock shows an error string, and a rejected clipboard shows the fallback.

### F-3 · Done · Sprint 3 · Global hotkeys for per-song timing nudges
- **Type:** Feature · **Priority:** P2 · **Effort:** M
- **Rationale:** Streamers fix timing mid-song while in a game or OBS. Today only the layout toggle is a global shortcut (`src-tauri/src/shell.rs:60-70`). Nudging needs the panel (`OffsetControls.svelte`).
- **Acceptance criteria:**
  - Two optional settings, `nudgeEarlierHotkey` / `nudgeLaterHotkey`, are empty by default and recorded with the existing recorder UI. They call the same logic as `nudge_track_offset` (±100 ms).
  - Registration conflicts are reported and the old binding is kept, as `update_settings` already does for the hotkey.
  - Cargo test of settings defaults and round trip. Manual check: the hotkey changes `trackOffsetMs` in the snapshot while another app has focus.

### F-4 · Done · Sprint 3 · Plain-text / JSON "now playing" endpoint for OBS Text sources and bots
- **Type:** Feature · **Priority:** P2 · **Effort:** S
- **Rationale:** Streamers often want "Now playing: Artist – Title" as an OBS Text (read from file/URL) element or for a chat bot, separately from the lyrics overlay. The hub already has this data (`hub.rs` `Snapshot.now_playing`). The server only exposes the full WebSocket (`server.rs:181-191`).
- **Acceptance criteria:**
  - `GET /nowplaying.txt` returns `Artist - Title` (UTF-8, `text/plain`), or an empty body when idle. `GET /api/nowplaying` returns `{ title, artist, album, isPlaying, positionMs, durationMs }`.
  - Both endpoints sit behind the existing `guard_host` middleware and send `Cache-Control: no-store`.
  - The Live tab lists the URL with a copy button.
  - Cargo tests: 200 with the expected body, 403 with a foreign `Host`.

---

### Notes for the engineer
- Run `npm test` and `cargo test --manifest-path src-tauri/Cargo.toml`. `server::tests::overlay_served` needs `npm run build` first.
- B-1 and B-2 should ship together: each is needed for the TikTok port-80 path to work.
- Checked and found sound (no action): generation-guarded lyrics publishing (`app.rs:141-162`), cache duration guard (`lyrics/cache.rs:54-59`), settings patch merging (`commands.rs:30-50`), WebSocket origin/host guards (`server.rs:66-88`), and the plain-lyrics ↔ romanization line alignment (Rust `str::lines` vs JS `/\r?\n/`).
