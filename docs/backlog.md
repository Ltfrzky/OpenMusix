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

### B-8 · Done · Spotify refinement is lost for multi-artist tracks
- **Type:** Bug · **Priority:** P2 · **Effort:** M
- **Rationale:** `merge` (`src-tauri/src/playback/merger.rs:26`) uses Spotify's data only when `track_key(spotify) == track_key(pc)`, an exact `artist|title` match. The Web API source joins every artist (`playback/spotify.rs`, `parse_currently_playing`: `"A, B"`). OS sources often report only the primary artist; the macOS AppleScript fallback reads `artist of t` (`macos_parse.rs:116`). For a song like "Song" by A feat. B, the keys `a|song` and `a, b|song` differ, so the PC wins and the user loses the timing and art that "Connect Spotify" promises, with no sign in the UI. *Verify on device which OS sources report only one artist. The code path is certain; how often it happens depends on the player.*
- **Acceptance criteria:**
  - "Same track" means the cleaned titles are equal and artist keys overlap at whole-word boundaries or share a credited name, using the shared `artists_overlap` helper from the lyrics guard. Existing exact track-key matches are preserved, including empty artists.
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

## Sprint 4

Audit of `feat/improvement-loop` @ `50bd5da` (2026-11-30), after Sprints 1–3. Every item is covered by `cargo test` or Vitest and needs no real player or OBS. Items run in dependency order: the first six are independent of each other (any order, or in parallel); F-5 is last because it touches settings data. **RISKY** items need the extra review pass.

| ID | Title | Type | Pri | Effort | Risk |
|----|-------|------|-----|--------|------|
| B-9 | `/api/get` results skip the title/artist check, against the README promise | Bug | P1 | S | |
| B-10 | Local `.lrc` files saved as UTF-16 show garbage | Bug | P1 | S | |
| B-11 | `/nowplaying.txt` prints `" - Title"` when the artist is empty | Bug | P2 | S | |
| I-7 | One bad settings field resets every setting, per-song offsets included | Improvement | P1 | M | RISKY |
| I-8 | Search LRCLIB again with the primary artist for multi-artist tracks | Improvement | P2 | S | |
| I-9 | Prune expired lyrics-cache files | Improvement | P2 | S | |
| F-5 | Saved songs list: review and forget per-song offsets and hidden lyrics | Feature | P2 | M | RISKY |

### B-9 · Done · Sprint 4 · `/api/get` results skip the title/artist check, against the README promise
- **Type:** Bug · **Priority:** P1 · **Effort:** S · **Risk:** not risky (a rejected record falls through to the already-strict `/api/search` step)
- **Rationale:** The README promises "A match must agree on title, artist and duration". `passes_guard` (`src-tauri/src/lyrics/matching.rs:38-47`) returns `true` for `/api/get` records as soon as the duration is within 3 s; the title/artist comparison only runs when `from_search` is true. LRCLIB's `/api/get` can return a different record than the one asked for (e.g. a cover or karaoke upload with the same length), and F-2's own rationale lists this gap. `lrclib.rs:88-89` then publishes it. The existing tests only cover names for `from_search = true` (`search_requires_title_match`).
- **Proposed change:** Apply the same name rules to both paths: cleaned titles equal, and artist keys non-empty with one containing the other. Keep the duration rule as is. A `/api/get` record that fails the names falls through to `/api/search`, which applies the same guard, so legitimate matches are not lost.
- **Acceptance criteria:**
  - `passes_guard(q, rec("Other", "A", 200.0), false)` is `false` when the query title is `Song`. A record with an unrelated artist is rejected too. `Song` / `Artist` vs `Song` / `Artist, Guest` still passes.
  - The `None`-duration branch is unchanged.
  - Cargo tests: matching tests in `matching.rs`; a wiremock test in `lrclib.rs` where `/api/get` returns a different title with a matching duration and `/api/search` returns `[]` → `NotFound`. Existing `lrclib` and `matching` tests still pass.

### B-10 · Done · Sprint 4 · Local `.lrc` files saved as UTF-16 show garbage
- **Type:** Bug · **Priority:** P1 · **Effort:** S · **Risk:** not risky
- **Rationale:** `find_local` (`src-tauri/src/lyrics/local.rs:33-35`) reads every file with `String::from_utf8_lossy`. Windows Notepad's "Unicode" save writes UTF-16 LE with a BOM. That text decodes to NUL-separated characters, `parse_lrc` finds no stamps, and the file is shown as a `PlainOnly` block of garbage that also hides the downloaded lyrics (local files win, `lyrics/mod.rs:48`). Separately, `read_dir` order is arbitrary (`local.rs:23`), so if two files match the same song (`ACDC - X.lrc` and `AC_DC - X.lrc`, both allowed since B-4) the winner can change between runs.
- **Proposed change:** Decode in a small `decode_lrc(bytes) -> String` helper: UTF-8 BOM, UTF-16 LE/BE BOM, then UTF-8, then lossy as the last resort. Legacy code pages (GBK, Shift-JIS) are out of scope unless `encoding_rs` (already in `Cargo.lock`) is added as a direct dependency. Sort matching candidates by file name so the pick is deterministic.
- **Acceptance criteria:**
  - Cargo tests: UTF-16 LE and UTF-16 BE files with a BOM parse to the same `Synced` lines as the UTF-8 file. A UTF-8 file with a BOM still parses. A UTF-16 file with no timestamps becomes `PlainOnly` with readable text.
  - Cargo test: with two matching files in the folder, `find_local` always returns the one that sorts first.
  - The README "Your own lyrics" section says files may be UTF-8 or UTF-16 (one sentence).

### B-11 · Done · Sprint 4 · `/nowplaying.txt` prints `" - Title"` when the artist is empty
- **Type:** Bug · **Priority:** P2 · **Effort:** S · **Risk:** not risky
- **Rationale:** `nowplaying_text` (`src-tauri/src/server.rs:123-128`) always formats `"{artist} - {title}"`. The Windows source accepts an empty artist (it only rejects an empty title, `playback/windows.rs`, `read`), so an OBS Text source shows `" - Song"`. A title containing a line break (some web players) also splits the OBS Text source into two lines.
- **Proposed change:** A pure `now_playing_line(&Track) -> String`: `Artist - Title`, only the title when the artist is blank, empty when the title is blank; whitespace runs and line breaks collapse to single spaces.
- **Acceptance criteria:**
  - Cargo unit tests: empty artist → `Title`; both present → `Artist - Title`; a title with a line break → one line; blank title → empty.
  - The existing `nowplaying_endpoints_are_uncached_utf8_and_guarded` test still passes (`A - 夜に駆ける`). One endpoint test covers an empty artist.

### I-7 · Done · Sprint 4 · One bad settings field resets every setting, per-song offsets included — **RISKY** (settings data)
- **Type:** Improvement · **Priority:** P1 · **Effort:** M · **Risk:** RISKY: touches settings loading and persisted data
- **Rationale:** `SettingsStore::load` (`src-tauri/src/settings.rs:241-257`) deserializes the whole file in one go. A single field with an unexpected value, such as an unknown enum string after a downgrade (`"mode": "grid"`), a string where a number belongs, or a hand-edited typo, makes `from_slice` fail. The whole file is then replaced by `Settings::default()`, and the old file survives only as a single `.bak` that the next failure overwrites. The user loses hotkeys, styles, the Spotify client id, and every per-song offset and hidden song. `Styles` already merges field by field (`:129-151`), so the pattern exists; the top level doesn't use it.
- **Proposed change:** On a deserialize error, parse the file as a JSON object and apply it key by key on top of `Settings::default()` (the `merge_onto` approach), keeping each valid field and dropping only the bad ones (log which). Invalid JSON keeps the current behaviour (defaults plus `.bak`). Write the `.bak` copy for the partially bad case too. Do not change the on-disk format or the `track_keys_migrated` flow.
- **Acceptance criteria:**
  - Cargo tests: a file with `"mode": "grid"` plus valid `trackOffsetsMs` and `port: 9000` loads with the default mode and the other fields intact. `"port": "abc"` falls back for that field only. A fully valid file loads exactly as before. Invalid JSON still gives defaults and a `.bak`.
  - Migration still runs on the salvaged settings (a legacy file with `trackKeysMigrated` missing and one bad field still migrates the valid keys).
  - A salvaged load is persisted once so the bad value doesn't warn on every start. Existing `settings` tests pass.

### I-8 · Done · Sprint 4 · Search LRCLIB again with the primary artist for multi-artist tracks
- **Type:** Improvement · **Priority:** P2 · **Effort:** S · **Risk:** not risky (the guard is unchanged; the extra request happens only on a miss)
- **Rationale:** `lookup` (`src-tauri/src/lyrics/lrclib.rs:74-101`) sends the artist string unchanged to `/api/get` and `/api/search`. Spotify's source joins every artist (`playback/spotify.rs:61`, `"A, B"`), and many OS players do the same (`A & B`, `A; B`). The guard already accepts a record whose artist is contained in the query (`matching.rs:44`), so the only thing missing is a query that can return it. When LRCLIB indexes the song under the main artist only, `artist_name=A, B` finds nothing and the song gets `NotFound`, which is cached for 7 days (`cache.rs:9`). *The code path is certain; how often LRCLIB misses depends on the song, so verify with the mock, not the live service.*
- **Proposed change:** If both lookups found nothing (not on a network error) and the artist contains a separator (`,`, `&`, `;`, ` x `, ` feat. `), run one more `/api/search` with the first artist only. The result still goes through `passes_guard(.., true)`, so the extra query can only add records whose artist overlaps. A pure `primary_artist(&str) -> Option<String>` returns `None` when there is no separator.
- **Acceptance criteria:**
  - Cargo tests for `primary_artist`: `A, B` → `A`; `A & B` → `A`; `AC/DC` → `None`. The fallback runs only after the full-name lookups miss and never replaces them (`Simon & Garfunkel` stays correct because the full name is tried first).
  - Wiremock test: the full-name search returns `[]`, the primary-artist search returns a matching synced record → `Synced`. Another test: a record with an unrelated artist from the second search is rejected by the guard. A single-artist track makes no extra request (`expect(n)` on the mock).
  - A network error on any step still returns `Err` and is not cached.

### I-9 · Done · Sprint 4 · Prune expired lyrics-cache files
- **Type:** Improvement · **Priority:** P2 · **Effort:** S · **Risk:** not risky (cache only; failures are ignored)
- **Rationale:** `LyricsCache::get` (`src-tauri/src/lyrics/cache.rs:44-56`) treats an entry older than its TTL (7 days for `NotFound`, 30 days otherwise) as a miss but never deletes it, and nothing else does except the manual "Clear lyrics cache". The folder only grows, one file per song ever played.
- **Proposed change:** `LyricsCache::prune(now) -> usize` removes files that are expired by the same TTL rules, plus unreadable or corrupt ones. Run it once on a background task at startup. Failures are logged and ignored.
- **Acceptance criteria:**
  - Cargo tests with a fake `now`: a `NotFound` entry at 8 days is removed, one at 6 days stays; a synced entry at 31 days is removed, one at 29 days stays; a corrupt `.json` is removed; a fresh `.tmp` file is left alone; a missing directory returns 0.
  - `get` results for surviving entries are unchanged. Existing cache tests pass.

### F-5 · Done · Sprint 4 · Saved songs list: review and forget per-song offsets and hidden lyrics — **RISKY** (settings data)
- **Type:** Feature · **Priority:** P2 · **Effort:** M · **Risk:** RISKY: edits persisted settings data from a new command
- **Rationale:** Per-song timing and "hide lyrics" are stored under `trackOffsetsMs` and `hiddenTracks`, but the panel can only touch the song that's playing now (`OffsetControls.svelte`, `hideLyrics` in `App.svelte`). A song hidden by mistake can't be un-hidden until it plays again, old nudges pile up forever, and there is no overview. The generic settings path can't remove keys either: `apply_patch` (`src-tauri/src/commands.rs:30-49`) merges objects recursively, so a patch of `trackOffsetsMs: {}` leaves every entry in place.
- **Proposed change:** A new command `forget_track(key: String)` that removes the key from `track_offsets_ms` and `hidden_tracks`, then calls `sync_settings`. A pure `forget_track_in(&mut Settings, &str)` helper holds the logic. In Settings, add a "Saved songs" card that lists the union of both collections (artist and title read from the key, the offset in ms, a "lyrics hidden" tag) with a Forget button per row and a "Forget all" button that asks for confirmation. Hide the card when the list is empty.
- **Acceptance criteria:**
  - Cargo tests: forgetting a key removes it from both collections and leaves the others; an unknown key is a no-op; after `sync_settings` the snapshot for the current track shows `track_offset_ms == 0` and `lyrics_hidden == false`.
  - Vitest: the card lists songs from `trackOffsetsMs` and `hiddenTracks`, renders nothing for empty settings, calls `forget_track` with the row's key, and shows an inline error when the call rejects (the I-6 pattern). "Forget all" calls it once per key, and only after confirming.
  - No change to the settings file format or the migration code.

## Sprint 5

Audit of `feat/improvement-loop` @ `5f6e775` (2026-11-30), after Sprints 1–4. Every item is covered by `cargo test` or Vitest and needs no real player or OBS. Independent items come first, and each item lists the files it touches. I-12 and B-13 both edit `app.rs` (different functions), and B-13 and F-6 both edit `commands.rs`, so run those pairs one after the other. **RISKY** items need the extra review pass. B-8 stays open (it needs a real player).

| ID | Title | Type | Pri | Effort | Risk | Files |
|----|-------|------|-----|--------|------|-------|
| B-12 | An empty or unreadable local `.lrc` hides the downloaded lyrics | Bug | P1 | S | | `lyrics/local.rs` |
| I-11 | One malformed LRCLIB record fails the whole lookup | Improvement | P2 | S | | `lyrics/matching.rs`, `lyrics/lrclib.rs` |
| I-10 | Salvage settings per array element and per style field | Improvement | P1 | M | RISKY | `settings.rs` |
| I-12 | Keep retrying lyrics after "Lyrics offline" instead of giving up | Improvement | P2 | S | RISKY | `app.rs` |
| B-13 | A busy port typed in Settings takes the working overlay offline | Bug | P1 | M | RISKY | `commands.rs`, `app.rs` |
| F-6 | Save the current synced lyrics as an editable local `.lrc` | Feature | P2 | M | | `lyrics/export.rs` (new), `lyrics/mod.rs`, `commands.rs`, `lib.rs`, `panel/api.ts`, `panel/NowPlayingCard.svelte` |

### B-12 · Done · Sprint 5 · An empty or unreadable local `.lrc` hides the downloaded lyrics
- **Type:** Bug · **Priority:** P1 · **Effort:** S · **Risk:** not risky (only changes which local file is used; the no-match path is the existing LRCLIB flow)
- **Files:** `src-tauri/src/lyrics/local.rs` (tests; one wiremock test in `lyrics/mod.rs`)
- **Rationale:** `find_local` (`src-tauri/src/lyrics/local.rs:48-55`) returns the first name match without checking its content. A blank file (a new text document renamed to `Artist - Song.lrc`, or a file holding only `[ti:]`/`[ar:]` tags) has no timed lines, so line 52 returns `PlainOnly("")`. Local files win (`lyrics/mod.rs:48`), so the overlay shows "No synced lyrics" and the working LRCLIB lyrics are never fetched. Separately, `std::fs::read(&p).ok()?` at `local.rs:48` returns `None` from the whole function when one matching file can't be read (locked by an editor, permission error), so a second matching file is never tried.
- **Proposed change:** In the loop, `continue` instead of returning when the file can't be read, or when its text is blank after trimming (no timed lines and no plain text). Keep returning `PlainOnly` for a non-blank file without timestamps, as today. If no candidate qualifies the function returns `None`, which falls through to the cache and LRCLIB.
- **Acceptance criteria:**
  - Cargo tests in `local.rs`: an empty file and a whitespace-only file named for the song give `None`; a file with only `[ar:X]` tags gives `None`; a plain-text file still gives `PlainOnly` with its text.
  - Cargo test: two matching files where the first sorted name is empty and the second has lines returns the second's `Synced` lines.
  - Cargo test: an unreadable match is skipped and the next match is used (create a directory named `A - S.lrc` so `read` fails on every OS, next to a valid `AC DC - S.lrc` style second match).
  - Cargo test in `lyrics/mod.rs`: with an empty local file and a wiremock LRCLIB that returns synced lyrics, `resolve` returns those lyrics.

### I-11 · Done · Sprint 5 · One malformed LRCLIB record fails the whole lookup
- **Type:** Improvement · **Priority:** P2 · **Effort:** S · **Risk:** not risky (the guard is unchanged; a skipped record can only remove candidates)
- **Files:** `src-tauri/src/lyrics/matching.rs`, `src-tauri/src/lyrics/lrclib.rs`
- **Rationale:** `fetch` (`src-tauri/src/lyrics/lrclib.rs:69-79`) deserializes the response straight into `Vec<LrclibRecord>`. The record type (`lyrics/matching.rs:10-21`) requires `id`, `track_name` and `artist_name`, and gives `duration` only `#[serde(default)]`, which covers a missing key but not an explicit `null`. One odd record in a `/api/search` array (`"duration": null`, `"artistName": null`) makes the whole body fail to parse, which becomes `LyricsError::Network` (`lrclib.rs:78`). That is retried three times (`app.rs:86`), ends as "Lyrics offline", and is never cached, so the song keeps failing even when the other results are fine. *The code path is certain; how often LRCLIB sends such a record is unknown, so verify with the mock, not the live service.*
- **Proposed change:** Parse the body as `serde_json::Value` (an array for search, a single object for `/api/get`) and convert each element with a tolerant `LrclibRecord::from_value(&Value) -> Option<LrclibRecord>`: a missing or `null` `duration` becomes `0.0`; a `null` `trackName` or `artistName` skips the record. Skipped elements are logged with `tracing::debug!`. A body that isn't JSON, or isn't an array for search, is still a `Network` error.
- **Acceptance criteria:**
  - Cargo tests in `matching.rs`: `from_value` accepts `"duration": null` (gives `0.0`), rejects `"trackName": null`, and parses a normal record exactly as before.
  - Wiremock tests in `lrclib.rs`: a `/api/search` array with one `duration: null` record and one valid matching record returns the valid record's lyrics. An array whose only record is malformed returns `NotFound`, not `Err`. A body of `not json` still returns `Err(Network)`; a 503 is unchanged.
  - Existing `lrclib` and `matching` tests pass.

### I-10 · Done · Sprint 5 · Salvage settings per array element and per style field — **RISKY** (settings data)
- **Type:** Improvement · **Priority:** P1 · **Effort:** M · **Risk:** RISKY: touches settings loading and persisted data
- **Files:** `src-tauri/src/settings.rs`
- **Rationale:** I-7's `salvage_settings` (`src-tauri/src/settings.rs:234-256`) recurses only into JSON objects (`:242`). Arrays are treated as one value, so a single bad entry in `hiddenTracks` (a number or `null` from a hand edit or a future format) makes the array fail, and line 249 drops the entire hidden list. Every song the user hid because of wrong lyrics would show its lyrics again on the next start. A second gap sits next to it: `Styles::deserialize` (`:144-149`) calls `merge_onto`, whose `serde_json::from_value(v).unwrap_or(base)` (`:136`) throws away the *whole* style when one field is bad, e.g. `"effect": "glow"` or `"fontSizePx": "big"` resets the user's focus font, colours, size and line count to defaults. That path never errors, so I-7's salvage never sees it.
- **Proposed change:** (1) In `salvage_settings`, when a value is an array and the whole array is rejected, retry it element by element: keep each element that still deserializes, drop the others, and log the path and the number dropped (never the contents). (2) Make `merge_onto` apply the patch key by key onto the default, with the same try-and-keep approach as `field`, so only the bad key falls back. No change to the file format, `track_keys_migrated`, or the `.bak` and rewrite-once behaviour from I-7. The migration still runs after the salvage, as it does now.
- **Acceptance criteria:**
  - Cargo tests: `hiddenTracks: ["a|b", 5, null, "c|d"]` loads as `["a|b", "c|d"]` with `trackOffsetsMs` and `port` intact. A file with only valid arrays loads unchanged. `trackOffsetsMs` with one bad value keeps the others (already true; keep as a regression test).
  - Cargo tests: `styles.focus` with `"effect":"glow"` keeps its other fields (`fontFamily`, `fontSizePx`, `lineCount`) and uses the default only for `effect`; `styles.widget` is untouched; a valid style round-trips exactly; a non-object `styles.focus` gives the default focus style.
  - Cargo test: after a salvaged load the file is rewritten once, `.bak` holds the original bytes, and a second load needs no recovery (the I-7 pattern).
  - Cargo test: legacy migration still runs on salvaged hidden keys (`artist|song(tv size)` mixed with a bad element). Existing `settings` tests pass.

### I-12 · Done · Sprint 5 · Keep retrying lyrics after "Lyrics offline" instead of giving up — **RISKY** (races / async task lifetime)
- **Type:** Improvement · **Priority:** P2 · **Effort:** S · **Risk:** RISKY: a longer-lived background task guarded by the lookup generation
- **Files:** `src-tauri/src/app.rs`
- **Rationale:** `resolve_until` stops after the three delays in `RETRY_DELAYS` (5 + 15 + 45 s, `src-tauri/src/app.rs:86`) and returns `LyricsStatus::Error` (`lyrics/mod.rs:78`). The pipeline has already recorded the song as resolved (`app.rs:162`), and `needs_resolve` (`:90-102`) only fires on a new key or a duration change. So a song that starts while Wi-Fi is still coming up (the case the comment on `RETRY_DELAYS` describes), or while LRCLIB is down for a few minutes, stays on "Lyrics offline" until the user presses Reload or the song changes, even though the network came back a minute later.
- **Proposed change:** After the retry schedule is exhausted and `Error` is published, the lookup task keeps checking: wait `ERROR_RECHECK` (60 s), stop if the generation changed (`is_current()`), otherwise try one `resolve`; on success publish it exactly like a normal result (generation-guarded, then `refresh_roman`). Stop after a fixed number of rechecks (for example 20) so a long outage doesn't poll forever. The interval and cap are parameters of `run_pipeline_with_delays` so tests can use milliseconds. The existing generation counter is the only guard; add no new shared state.
- **Acceptance criteria:**
  - Cargo test with wiremock and a short recheck interval: LRCLIB returns 503 for the first calls, then lyrics. The hub shows `Error`, then `Ready`, with no new playback event.
  - Cargo test: a track change while waiting for a recheck means the old task never publishes (the new track's status is untouched), and the request count on the mock stops growing for the old track.
  - Cargo test: the cap is respected (the mock sees at most the initial attempts plus the capped rechecks) and `Error` stays published afterwards.
  - Existing pipeline tests (callers of `run_pipeline_with_delays(..., &[])`) pass, with the new parameters defaulted or set to zero rechecks.

### B-13 · Done · Sprint 5 · A busy port typed in Settings takes the working overlay offline — **RISKY** (HTTP server lifecycle, settings)
- **Type:** Bug · **Priority:** P1 · **Effort:** M · **Risk:** RISKY: stops and rebinds the overlay server and rewrites a persisted setting
- **Files:** `src-tauri/src/commands.rs`, `src-tauri/src/app.rs` (`restart_server` only)
- **Rationale:** In `update_settings` a port change calls `ctx.restart_server` (`src-tauri/src/commands.rs:184-189`). `AppCtx::restart_server` (`app.rs:71-81`) first drops the old listener, then binds the new port. If the new port is taken (`PortInUse`) or reserved, the server is left stopped, the new port stays saved, and the command returns an error through `apply_port_restart` (`commands.rs:112-125`). The overlay that was working on the old port is now dead, and an OBS browser source mid-stream goes dark because of a typo. The other side effects already roll back on failure (`apply_toggle` for autostart and the floating window, `apply_hotkey` for hotkeys, `commands.rs:74-105`); the port is the only one that doesn't. Smaller, same file: `apply_nudge` (`commands.rs:19`) adds `delta` with plain `+`, so an IPC call with `deltaMs: i32::MAX` on a song that already has an offset overflows (a panic in debug builds, a wrap to the wrong sign in release).
- **Proposed change:** Split a test-friendly `rebind(&self) -> ServerStatus` out of `restart_server` (the event emit stays in `restart_server`). In `update_settings`, if the status after a port change isn't `Running`, restore `port` to the old value in settings, rebind on the old port, emit the resulting status, and return an error such as `Port 8080 is already in use. Staying on 7878.` The panel already reloads settings after a failed save, so the field snaps back. Skip the floating-window refresh on this path (nothing changed for it). Also use `saturating_add` in `apply_nudge`.
- **Acceptance criteria:**
  - Cargo test with a real `TcpListener` holding port B: starting on free port A, changing to B returns an error, `settings.port == A`, the server status is `Running { port: A }`, and an HTTP request to A still gets `/nowplaying.txt`. Changing to a free port C still works and persists C.
  - Cargo test: after a failed change, `get_server_status` shows `Running` on the old port, never `PortInUse`.
  - Existing `apply_port_restart` tests pass; the floating window is only reconnected on success.
  - Cargo test: `apply_nudge(&mut map, "k", i32::MAX)` and `i32::MIN` clamp to ±2000 with no panic.

### F-6 · Done · Sprint 5 · Save the current synced lyrics as an editable local `.lrc`
- **Type:** Feature · **Priority:** P2 · **Effort:** M · **Risk:** not risky (writes one new file in the lyrics folder and never overwrites)
- **Files:** `src-tauri/src/lyrics/export.rs` (new), `src-tauri/src/lyrics/mod.rs` (module line and one method), `src-tauri/src/commands.rs`, `src-tauri/src/lib.rs` (register the command), `src/panel/api.ts`, `src/panel/NowPlayingCard.svelte` and its test
- **Rationale:** The only fix for lyrics that are slightly wrong (a missing line, a typo) is to write a `.lrc` from scratch (README, "Your own lyrics"), because the app has no way to turn the lyrics it already downloaded into a file. "Hide lyrics" (F-2) and per-song timing (F-3) only cover the case where the whole result is wrong. A Save button gives users a correct starting file, and local files already win (`lyrics/mod.rs:48`).
- **Proposed change:** A new `lyrics/export.rs` with pure helpers: `format_lrc(&[LyricLine]) -> String` (`[mm:ss.xx]text`, one per line) and `lrc_file_name(&Track) -> String` (`<clean artist> - <clean title>.lrc`, with the illegal characters `\ / : * ? " < > |` replaced by `_`, trailing dots and spaces trimmed, length capped). `LyricsService::export_local(&Track, &[LyricLine]) -> io::Result<PathBuf>` creates the folder and writes with `create_new`, so an existing file is an error and is never overwritten. A command `save_lyrics_as_local` uses the hub's current track and synced lyrics (an error for plain, instrumental, loading, or nothing playing). The Now Playing card shows a "Save as .lrc" button next to Reload, only for synced lyrics, with an inline success note or error (the I-6 pattern). The existing "Open lyrics folder" action in Settings stays as is. Add one README sentence under "Your own lyrics".
- **Acceptance criteria:**
  - Cargo tests: `format_lrc` output parses back through `parse_lrc` to identical lines (including 0 ms, a line over 10 minutes, and empty text). `lrc_file_name` strips illegal characters for `AC/DC` and `Who Are You?` and trims a trailing `.`.
  - Cargo test (the round trip that matters): after `export_local`, `find_local` for the same track returns the same `Synced` lines, including for `AC/DC`.
  - Cargo tests: a second export for the same track fails and leaves the first file byte-identical; exporting plain or instrumental lyrics is rejected.
  - Vitest: the button is hidden unless lyrics are synced, calls the command once, shows the success note, and shows an inline error when the call rejects.


## Sprint 6

Audit of `feat/improvement-loop` @ `0eada32` (2026-11-30), after Sprints 1–5. Focus: the overlay (`src/overlay`, `src/lib`), panel components earlier sprints skipped (StyleEditor, OffsetControls, ModeToggle, SettingsView), title normalization, the Spotify poller, and one small read-only HTTP feature. Every item is covered by `cargo test` or Vitest and needs no real player or OBS. The seven items touch different files, so they can run in any order; independent, non-risky items come first. **RISKY** items need the extra review pass. B-8 stays open (it needs a real player).

| ID | Title | Type | Pri | Effort | Risk | Files |
|----|-------|------|-----|--------|------|-------|
| B-14 | Focus "Lines shown" shows one extra line for even values | Bug | P1 | S | | `overlay/FocusView.svelte`, `overlay/focusLook.ts` (new) |
| B-16 | Picking the "Other lines" colour resets its transparency | Bug | P2 | S | | `panel/StyleEditor.svelte` |
| I-13 | Overlay survives bad style values and bad endpoint input | Improvement | P2 | S | | `overlay/styleVars.ts`, `overlay/endpoints.ts`, `lib/ws.ts` |
| I-15 | Keyboard and screen-reader gaps in Timing, layout toggle and Settings | Improvement | P2 | S | | `panel/OffsetControls.svelte`, `panel/ModeToggle.svelte`, `panel/SettingsView.svelte` |
| B-15 | Nested brackets leave a stray `)` in the cleaned title | Bug | P1 | S | RISKY | `normalize.rs` |
| I-14 | A stale Spotify sample keeps the overlay "playing" after the connection drops | Improvement | P2 | M | RISKY | `playback/spotify.rs` |
| F-7 | `/currentline.txt`: the current lyric line as plain text for OBS | Feature | P2 | M | RISKY | `server.rs`, `panel/ObsUrl.svelte`, `README.md` |

### B-14 · Done · Sprint 6 · Focus "Lines shown" shows one extra line for even values
- **Type:** Bug · **Priority:** P1 · **Effort:** S · **Risk:** not risky (presentation only; no timing change)
- **Files:** `src/overlay/FocusView.svelte`, `src/overlay/focusLook.ts` (new pure helper) with a Vitest file, `src/overlay/FocusView.test.ts`
- **Rationale:** `FocusView` derives `half = floor(lineCount / 2)` (`src/overlay/FocusView.svelte:31`) and hides a line only when `|i - anchor| > half` (`:56`). That shows `2 * half + 1` lines, always an odd number: the slider's 2 shows 3 lines, 4 shows 5, 6 shows 7, 8 shows 9. The label says "Lines shown" (`src/panel/StyleEditor.svelte:80`), and the Widget view does it right (`WidgetView.svelte:30` slices exactly `lineCount`). No overlay test mentions `lineCount`, so it was never checked.
- **Proposed change:** Move the look rule into a pure `lineLook(i, anchor, lineCount) -> { scale, opacity }` in `focusLook.ts` and show exactly `lineCount` lines around the current one: `before = floor((n - 1) / 2)` lines above and `after = n - 1 - before` below (2 = current plus next, 4 = one above and two below; odd values are unchanged). Lines outside that window get `scale(0.6); opacity: 0`. Keep the existing scale and opacity steps by distance and the `index < 0` special case for the first line. `FocusView` calls the helper; no markup change.
- **Acceptance criteria:**
  - Vitest on `lineLook`: for n = 1..9, over a long list with the current line in the middle, exactly n lines have opacity above 0; for odd n the window is symmetric; for n = 2 the visible lines are the current and the next.
  - Vitest on `FocusView`: with `lineCount: 4` and 20 lines exactly four `.om-line` elements have non-zero opacity; with `lineCount: 7` seven (unchanged).
  - Existing `FocusView` tests pass; the preset line counts (7, 3, 5) look the same as before.

### B-16 · Done · Sprint 6 · Picking the "Other lines" colour resets its transparency
- **Type:** Bug · **Priority:** P2 · **Effort:** S · **Risk:** not risky (one colour string)
- **Files:** `src/panel/StyleEditor.svelte` (module script and the picker), new `src/panel/StyleEditor.test.ts`
- **Rationale:** The "Other lines" picker calls `withAlpha(e.currentTarget.value, 0.45)` (`src/panel/StyleEditor.svelte:87`) with a fixed alpha, but the built-in looks use others (Glass 0.55, Neon 0.4, `src/lib/presets.ts`). Touching the colour on Glass drops its dim lines from 0.55 to 0.45, and `set` (`:18`) flips the preset to "custom". `toHex` (`:126-132`) also falls back to white for anything but `#rgb`, `#rrggbb` or `rgb(a)`, so a hand-edited `#rrggbbaa` or `hsl(...)` shows a white swatch and the next edit silently replaces the value.
- **Proposed change:** Add `alphaOf(c: string): number` (the alpha in `rgba(...)` or `#rrggbbaa`, else 1) and let `toHex` read `#rrggbbaa`. The picker keeps the current alpha, `withAlpha(hex, alphaOf(style.dimColor))`, and uses 0.45 only when the current value has no alpha. No change to the saved format.
- **Acceptance criteria:**
  - Vitest on the helpers: `alphaOf("rgba(244,244,245,0.55)")` is 0.55, `alphaOf("#fff")` is 1, `alphaOf("#ffffff80")` is about 0.5; `toHex("#11223344")` is `#112233`; the existing `toHex` and `withAlpha` cases still pass.
  - Vitest on the component: with the Glass look, changing "Other lines" calls `onChange` with `rgba(r,g,b,0.55)`; with a colour that has no alpha it uses 0.45.

### I-13 · Done · Sprint 6 · Overlay survives bad style values and bad endpoint input
- **Type:** Improvement · **Priority:** P2 · **Effort:** S · **Risk:** not risky (frontend only; falls back to values the overlay already uses)
- **Files:** `src/overlay/styleVars.ts`, `src/overlay/endpoints.ts`, `src/lib/ws.ts`, and their Vitest files
- **Rationale:** Three crash or garble paths, none tested:
  1. `cssText` (`src/overlay/styleVars.ts:27-29`) joins values with `; ` into an inline `style` attribute. `textColor`, `highlightColor`, `dimColor` and `fontFamily` are free strings; `Style::clamp` (`src-tauri/src/settings.rs:110-113`) only limits size and line count. A hand-edited colour such as `red; position: fixed; inset: 0`, or a font name containing `;`, `}` or a backslash, restyles unrelated parts of the overlay, and an invalid colour renders black text on an OBS scene. `fontStack` (`styleVars.ts:7-11`) strips only `"`.
  2. `overlayEndpoints` (`src/overlay/endpoints.ts:4`) takes `?port=` unchecked. In the floating window (app origin) `?port=abc` gives `ws://127.0.0.1:abc/ws`, and `new WebSocket(url)` in `connectSnapshots` (`src/lib/ws.ts:12`) throws a `SyntaxError` inside `open()`, so no retry is ever scheduled and the window stays blank.
  3. The same `open()` has no `try/catch`, so any constructor throw (bad URL, blocked scheme) ends reconnection for good.
- **Proposed change:** In `styleVars`, accept a colour only if it matches a conservative pattern (`#rgb[a]`, `#rrggbb[aa]`, `rgb()/rgba()/hsl()/hsla()` with numeric arguments, or a bare CSS name of letters) and otherwise fall back to the matching preset value for that mode; strip `;`, `{`, `}`, `\`, `<` and control characters from font family names. In `overlayEndpoints`, use the query port only if it is an integer from 1 to 65535, else 7878. In `connectSnapshots`, wrap `new WebSocket` in `try/catch` and treat a throw like a close (report disconnected, schedule the backoff retry).
- **Acceptance criteria:**
  - Vitest: `styleVars` with `textColor: "red; position:fixed"` returns the preset colour; `#FF8800` and `rgba(1,2,3,0.5)` come back unchanged; a font family `Evil";}body{x` yields a stack with no `;` or `}`; no returned value contains `;`. Existing `styleVars` tests pass.
  - Vitest: `overlayEndpoints` with app origin and `?port=abc`, `?port=0`, `?port=70000` or `?port=8080abc` uses 7878; `?port=8080` uses 8080; served pages are unchanged.
  - Vitest: with a `WebSocket` stub that throws on the first construction and works on the second, `connectSnapshots` reports disconnected, retries after the backoff delay (fake timers), then connects and delivers a snapshot; `dispose` stops further retries.

### I-15 · Done · Sprint 6 · Keyboard and screen-reader gaps in Timing, layout toggle and Settings
- **Type:** Improvement · **Priority:** P2 · **Effort:** S · **Risk:** not risky (panel markup and handlers only)
- **Files:** `src/panel/OffsetControls.svelte`, `src/panel/ModeToggle.svelte`, `src/panel/SettingsView.svelte`, and their Vitest files
- **Rationale:**
  - The only way to reset the "All songs" offset is a double-click on the slider (`src/panel/OffsetControls.svelte:42`); keyboard and touch users cannot, and nothing says it exists. The sliders expose only a bare number to screen readers, while the visible text is "+100 ms" (the `fmt` helper at `:11`). The per-song nudge is a coarse ±100 ms (`:50-51`), too large for fine alignment.
  - `ModeToggle` declares `role="radiogroup"` and `role="radio"` (`src/panel/ModeToggle.svelte:12-14`) but both buttons keep the default tab stop and there is no arrow-key handling a radio group is expected to have.
  - `SettingsView.run` starts a 2 s timeout for every message and never cancels the previous one (`src/panel/SettingsView.svelte:81-89`), so two quick actions ("Opened", then "Cache cleared") clear the second message early; the `toast` span (`:139`) has no live region, so screen readers never announce it. `portNote` (`:51`) keeps the old "Now on 9000…" text after the user edits the field again.
- **Proposed change:** Add a "Reset" button beside the "All songs" value (disabled at 0; keep the double-click). Give both sliders `aria-valuetext` equal to the displayed text. Add ±20 ms buttons beside ±100, using the existing `nudge_track_offset` command (no backend change). In `ModeToggle`, use a roving tabindex (the selected option `tabindex=0`, the other `-1`) with Left/Right/Up/Down to move and select. In `SettingsView`, keep one timer, clear it before starting a new one and on destroy, give the toast `role="status"`, and clear `portNote` when the draft changes. Do not touch `StyleEditor.svelte` (B-16 owns it).
- **Acceptance criteria:**
  - Vitest: clicking "Reset" calls `onGlobal(0)`; the button is disabled at 0; the slider has `aria-valuetext="+150 ms"` for 150; the ±20 buttons invoke `nudge_track_offset` with `deltaMs` ±20 and are disabled with no track.
  - Vitest: in `ModeToggle`, ArrowRight on Focus calls `onChange("widget")`; Focus has `tabindex="-1"` and Widget `0` once Widget is selected; ArrowLeft wraps; other keys do nothing.
  - Vitest (fake timers): two actions 1 s apart keep the second message visible until 2 s after the second one; the toast has `role="status"`; editing the port field clears an earlier "Now on …" note.
  - Existing OffsetControls, App and SettingsView tests pass.

### B-15 · Done · Sprint 6 · Nested brackets leave a stray `)` in the cleaned title — **RISKY** (track keys)
- **Type:** Bug · **Priority:** P1 · **Effort:** S · **Risk:** RISKY: `clean_title` feeds `track_key`, so a changed result changes the key behind saved offsets, hidden songs and the lyrics cache
- **Files:** `src-tauri/src/normalize.rs`
- **Rationale:** `BRACKETS` (`src-tauri/src/normalize.rs:7-8`, applied at `:54`) is `\s*[\(\[（［][^\)\]）］]*[\)\]）］]`, which cannot match across an inner closing bracket. For `Song (Live (Remastered))` it removes ` (Live (Remastered)` and leaves the last `)`, so `clean_title` returns `Song )`. The LRCLIB query, the title guard and the saved key (`artist|song )`) all use the broken text. Real titles that nest: `Song (feat. X (JP))`, `曲名（TV Size（Anime Ver.））`, `Song [Live (2019)]`. The tests (`:111-133`) cover one level only.
- **Proposed change:** Replace the regex strip with a small scanner `strip_brackets(&str) -> String` that removes a bracketed group including nested groups, tracking depth with a counter, and leaves an unmatched opener or closer untouched (`Song (` and `Song )` are not mangled). Keep the current whitespace behaviour (the leading `\s*` goes with the group) and the "keep the original if nothing is left" rule. `clean_stored_track_key` (`:79`) calls the same helper so stored and live keys come from one function. No settings migration: a saved offset or hidden flag for a nested-bracket title was keyed with the stray `)` and will no longer match; it shows up in Saved songs where it can be forgotten. This is rare; say so in the PR.
- **Acceptance criteria:**
  - Cargo tests: `clean_title("Song (Live (Remastered))", "A")`, `"Song [Live (2019)]"` and `"曲名（TV Size（Anime Ver.））"` give `Song`, `Song`, `曲名`; `"Song (feat. X (JP)) - Remastered 2011"` gives `Song`; unmatched `"Song ("` and `"Song )"` come back unchanged apart from whitespace collapse; `"(Intro)"` still returns `(Intro)`.
  - Cargo test: `track_key` for `Song (Live (Remastered))` equals `track_key` for `Song`.
  - All existing `normalize`, `settings` migration and lyrics matching tests pass unchanged (single-level brackets give the same key as before).

### I-14 · Done · Sprint 6 · A stale Spotify sample keeps the overlay "playing" after the connection drops — **RISKY** (timing / source state)
- **Type:** Improvement · **Priority:** P2 · **Effort:** M · **Risk:** RISKY: changes what the poller publishes to the merge logic; a wrong rule could drop a good sample or flicker the overlay
- **Files:** `src-tauri/src/playback/spotify.rs`
- **Rationale:** The poller publishes only after a successful poll (`publish_poll`, `src-tauri/src/playback/spotify.rs:119-129`). `Failed`, `Unauthorized` and `RateLimited` only set a back-off (`:171-173`), so the last published snapshot stays in the merger. While its `is_playing` is true it keeps counting forward (`playback/merger.rs:39-41`, and the overlay clock extrapolates). With the PC idle (Spotify on a phone), a lost connection or a long 429 leaves the overlay scrolling lyrics for a song that may have stopped minutes ago, and `/nowplaying.txt` keeps naming it. A clean 204 already clears it (`parse_currently_playing`), so only the error paths linger. No test covers this.
- **Proposed change:** Track the time of the last successful poll (an `Instant` that tests can supply). Add a pure `is_stale(age: Duration, playing: bool) -> bool` with a constant `STALE_AFTER` of 45 s (about 20 missed 2 s polls; a longer `Retry-After` does not extend it). When the last published snapshot is `Some` and playing and the age exceeds `STALE_AFTER`, publish `PlaybackEvent::Spotify(None)` once (the `last` baseline becomes `Some(None)`); publish the next real sample normally when polling recovers. A paused snapshot never expires (it does not advance). The rest of the loop, including the wake and `spotify_used` logic, is unchanged.
- **Acceptance criteria:**
  - Cargo tests: `is_stale` is false just under the limit, true just over, and false when paused.
  - Cargo test (next to the existing `publish_poll` tests): after a playing sample and an outage longer than the limit, exactly one `Spotify(None)` is sent, not one per poll; a playing sample after recovery is then published and is not suppressed by the drift check.
  - Cargo test: a successful poll resets the age, so a slow but working connection never expires.
  - Existing Spotify and merger tests pass.

### F-7 · Done · Sprint 6 · `/currentline.txt`: the current lyric line as plain text for OBS — **RISKY** (new HTTP route)
- **Type:** Feature · **Priority:** P2 · **Effort:** M · **Risk:** RISKY: a new route behind the existing Host guard, plus server-side timing math
- **Files:** `src-tauri/src/server.rs`, `src/panel/ObsUrl.svelte` (one row) and its test, `README.md` (one sentence next to `/nowplaying.txt`)
- **Rationale:** F-4 added `/nowplaying.txt` for OBS Text sources, but the next thing streamers ask for is the line being sung, in their own font and effects (a text source that reads a URL, or a bot). Today that needs the WebSocket and a script. The data is already in the snapshot behind `/api/nowplaying` (`src-tauri/src/server.rs:137-150`): synced lyrics, both offsets, the clock sample and the F-2 hide flag.
- **Proposed change:** A pure `current_line(&Snapshot, now_ms) -> String` in `server.rs`: empty unless a track is playing or paused with `Ready` synced lyrics and `lyrics_hidden` is false. Position is `position_ms` plus elapsed time (only while playing) plus `global_offset_ms` plus `track_offset_ms`, clamped to at least 0, the same rule as the overlay (`src/lib/timing.ts` `effectivePosition`, without the easing). The line is the last one with `time_ms <= position` (empty before the first line), with whitespace collapsed to one line. `GET /currentline.txt` returns it with `Cache-Control: no-store`, registered inside the existing `router` below `guard_host`. No JSON variant, no CORS headers, no WebSocket change.
- **Acceptance criteria:**
  - Cargo tests on `current_line`: before the first line gives `""`; exactly at a line's time gives that line; between lines gives the earlier one; paused does not advance with `now_ms`; plain, instrumental, loading, error, hidden and nothing playing all give `""`; a positive track offset shows a line earlier (the panel's "positive shows lines earlier"); a line with newlines or tabs is collapsed to one line; a large negative offset clamps to the start.
  - Router test in the existing `server` test style: `/currentline.txt` returns 200 with the line for a Ready snapshot and an empty body when idle; a request with `Host: evil.example` gets 403.
  - Vitest: the "Now playing" block in `ObsUrl` lists a third row `http://127.0.0.1:{port}/currentline.txt` with a working copy button; the existing rows and tests are unchanged.

---

## Sprint 7

Audit of `feat/improvement-loop-2` @ `ce6ccee` (2026-11-30), after Sprints 1–6. Focus: the Spotify poller's response handling, cover-art handling in the playback sources and the art route, LRCLIB artist matching, two panel components (`App.svelte` start-up, `SpotifySetup.svelte`), and the wall-clock-dependent tests. Every item is covered by `cargo test` or Vitest and needs no real player, OBS or network (LRCLIB and art servers are wiremock). The six items touch different files, so they can run in any order; non-risky items come first. **RISKY** items need the extra review pass. B-8 stays open (it needs a real player). Leftover nits checked and not planned: the salvage O(n²) cost (`settings.rs` `salvage_settings`) only runs on a corrupt file and only matters at thousands of saved songs, and a safe test would need a timing bound; the nested-bracket repair with leading stray closers (`normalize.rs` `repair_nested_bracket_key`) cannot occur because the old regex only left trailing closers; the lyrics error recheck does not re-broadcast an identical Error (`Hub::modify` skips unchanged snapshots, `hub.rs:75-81`). The flaky-test nit is real and is I-17.

| ID | Title | Type | Pri | Effort | Risk | Files |
|----|-------|------|-----|--------|------|-------|
| B-19 | Connect Spotify can stay on "Waiting for browser…" forever | Bug | P1 | S | | `panel/SpotifySetup.svelte`, `panel/SpotifySetup.test.ts` |
| B-20 | A short artist name matches any longer artist that contains it | Bug | P2 | S | | `lyrics/matching.rs` |
| I-16 | A failed panel start-up shows "Loading…" forever | Improvement | P2 | S | | `panel/App.svelte`, `panel/App.test.ts` |
| I-17 | Make wall-clock-dependent Rust tests deterministic | Improvement | P2 | S | | `app.rs`, `roman/packs.rs`, `playback/spotify.rs`, `playback/system.rs` (tests only) |
| B-17 | An unreadable Spotify reply is treated as "nothing playing" | Bug | P1 | S | RISKY | `playback/spotify.rs` |
| B-18 | Cover art is served with any claimed MIME type and downloaded without a size cap | Bug | P2 | M | RISKY | `playback/system.rs`, `server.rs` |

### B-19 · Done · Sprint 7 · Connect Spotify can stay on "Waiting for browser…" forever
- **Type:** Bug · **Priority:** P1 · **Effort:** S · **Risk:** not risky (panel state only; no backend change)
- **Files:** `src/panel/SpotifySetup.svelte`, `src/panel/SpotifySetup.test.ts`
- **Rationale:** `connect()` sets `waiting = true` after `spotify_connect` returns (`src/panel/SpotifySetup.svelte:43`), and the Connect button is `disabled={waiting}` (`:101`). The only thing that clears `waiting` is the `spotify-status` event (`:23`), which the backend emits only when the connected flag changes (`lib.rs:114-120` forwards `watch_connected`). A user who clicks Deny, closes the browser tab, or whose token exchange fails never produces that event: `SpotifyAuth::finish` returns an error page for `error=access_denied` and for a failed token request (`spotify_auth.rs:203-205`, `:235`) without changing `connected`. The button then stays disabled showing "Waiting for browser…" until the panel is restarted, and the hint keeps telling the user to approve in a tab that may be gone. The backend gives up on the login after 600 s (`spotify_auth.rs:211`), so the panel should too.
- **Proposed change:** Keep one timer for the waiting state: after 10 minutes (the backend's own limit) set `waiting = false` and show "Spotify did not answer. Press Connect to try again." Add a "Cancel" button next to the waiting text that clears `waiting` and the timer immediately. Clear the timer when the status event arrives and on destroy. Also clear the `copied` timeout on destroy (`:63`). No change to the backend or to the connect flow.
- **Acceptance criteria:**
  - Vitest (fake timers, mocked `api.spotifyConnect`): after Connect with a valid 32-character id the button reads "Waiting for browser…" and is disabled; advancing 10 minutes re-enables "Connect" and shows the retry message; "Cancel" re-enables it at once without waiting.
  - Vitest: firing the `spotify-status` callback while waiting clears the waiting state and the timer (no message after the 10 minutes elapse).
  - Existing `SpotifySetup` tests pass.

### B-20 · Done · Sprint 7 · A short artist name matches any longer artist that contains it
- **Type:** Bug · **Priority:** P2 · **Effort:** S · **Risk:** not risky in the listed sense, but it changes which lyrics are accepted, so the guard tests below are the review focus
- **Files:** `src-tauri/src/lyrics/matching.rs` (plus its test module)
- **Rationale:** With a known duration the guard accepts a record when the title matches and `qa.contains(&ra) || ra.contains(&qa)` (`src-tauri/src/lyrics/matching.rs:60`). That is a plain substring test on the lower-cased artist strings, so playing "Heaven" by Sia accepts an "Asia" record of the same title within 3 s (`"asia".contains("sia")`), "Ra" matches "Sara", "Eve" matches "Steve Lacy", and so on. The intent (tests at `:121-123`) is a multi-artist record that includes the query artist, such as "Artist, Guest". Only different-name cases are tested today, never a name that is a substring of another.
- **Proposed change:** Add a pure `artists_overlap(qa, ra) -> bool` that splits each key on the same separators `primary_artist` uses in `lrclib.rs` (`,`, `&`, `;`, ` x `, ` feat. `, plus ` and `) into names, trims them, and returns true when any query name equals any record name; as a fallback accept whole-word containment (`"the beatles"` vs `"beatles"`, matched on word boundaries, never inside a word). Keep the unknown-duration path (exact equality) unchanged. `passes_guard` calls the helper.
- **Acceptance criteria:**
  - Cargo tests: `Sia` vs `Asia`, `Ra` vs `Sara`, `Eve` vs `Steve Lacy` are rejected; `Artist` vs `Artist, Guest`, `Artist, Guest` vs `Artist`, `Simon & Garfunkel` vs `Simon`, `The Beatles` vs `Beatles` and `米津玄師` vs `米津玄師, Foo` are accepted; empty keys are still rejected.
  - All existing `matching` and `lrclib` tests pass unchanged (including `search_artist_containment` and the primary-artist search tests).

### I-16 · Done · Sprint 7 · A failed panel start-up shows "Loading…" forever
- **Type:** Improvement · **Priority:** P2 · **Effort:** S · **Risk:** not risky (panel start-up only)
- **Files:** `src/panel/App.svelte`, `src/panel/App.test.ts`
- **Rationale:** `onMount` fires three promises with no rejection handler: `api.getSettings().then(...)`, `snapOff.then(() => api.getSnapshot())...` and `serverOff.then(() => api.serverStatus())...` (`src/panel/App.svelte:33-35`). If `get_settings` rejects (IPC not ready, a command error), the page stays on `<p class="hint">Loading…</p>` (`:176`) forever with no message and no retry; the rejection is only an unhandled-promise warning in the console. `actionError` (`:16`, shown at `:173`) already exists for exactly this kind of failure but is not used here. A rejected snapshot or server-status read silently leaves the preview and the "Overlay offline" label stale.
- **Proposed change:** Give each start-up read a `.catch` that sets `actionError` (for settings, the message "Could not load settings: …"), and when settings failed to load render a "Retry" button in place of "Loading…" that repeats the three reads and clears the error on success. Keep the listener-first ordering that avoids lost events (`:30-31`).
- **Acceptance criteria:**
  - Vitest (in the existing `App.test.ts` mock setup): with `getSettings` rejecting once, the panel shows an alert containing the error and a "Retry" button, not "Loading…"; clicking Retry with a succeeding mock shows the Live tab and clears the alert.
  - Vitest: a rejecting `getSnapshot` or `serverStatus` shows the alert and does not stop settings from loading.
  - All existing `App` tests (including the listener-before-read ordering test) pass.

### I-17 · Done · Sprint 7 · Make wall-clock-dependent Rust tests deterministic
- **Type:** Improvement · **Priority:** P2 · **Effort:** S · **Risk:** not risky (test code only; no production change)
- **Files:** `src-tauri/src/app.rs` (tests), `src-tauri/src/roman/packs.rs` (tests), `src-tauri/src/playback/spotify.rs` (tests), `src-tauri/src/playback/system.rs` (tests)
- **Rationale:** Four test groups rely on real elapsed time and can fail on a loaded CI machine:
  1. `offline_lyrics_recover_without_playback_event` and `stale_in_flight_recheck_cannot_replace_reloaded_lyrics` (`src-tauri/src/app.rs:403`, `:450`) recheck every 60 ms for 3 rounds, then call `server.reset()` and mount the recovery mock. If a recheck lands between `reset()` and the mount, wiremock answers 404 for both LRCLIB calls, the lookup returns `NotFound` (not an error), the loop stops, and the later `Synced` assertion fails; if the gap exceeds about 180 ms all rechecks are used up.
  2. `second_install_is_busy`, `installing_state_is_listed` and `cancel_mid_download` (`src-tauri/src/roman/packs.rs:493-547`) serve the zip after a 300 ms delay and probe it after `sleep(50 ms)`; a slow start can finish or never begin the install before the probe.
  3. `missing_credential_disconnects_instead_of_spinning` (`src-tauri/src/playback/spotify.rs:307`) sleeps 300 ms and then asserts the poller has already read the OS keychain and disconnected.
  4. `wait_returns_on_timeout_without_events` asserts `elapsed < 500 ms` for a 40 ms wait (`src-tauri/src/playback/system.rs:176`).
  The negative waits (`sleep(250/300 ms)` then "nothing changed") can only fail toward a false pass and are left alone.
- **Proposed change:** (1) mount the recovery response from the start behind a first-call 503 (`up_to_n_times(1)` on the failing mock, then the success mock), so there is no reset gap; keep the short interval. (2) have the delayed server signal when the request arrived (a counter on `received_requests()` polled with a timeout, as `offline_rechecks_respect_cap` already does) instead of sleeping 50 ms. (3) poll `auth.is_connected()` every 10 ms with a 5 s timeout instead of one fixed sleep. (4) drop the upper-bound assertion (keep the `Rescan` result). Replace any fixed positive wait with "poll until true or time out".
- **Acceptance criteria:**
  - `cargo test --manifest-path src-tauri/Cargo.toml` passes, and the affected tests pass 50 times in a row (`cargo test <name> -- --test-threads=1` in a loop, or `--nocapture` repeated) with no failure.
  - No remaining test asserts that a positive condition holds after a fixed sleep under 1 s; the changed tests still fail if the behaviour they cover is removed (recheck cap, cancel, busy, stale-recheck guard).
  - No production code changes (`git diff` touches only `#[cfg(test)]` modules).

### B-17 · Done · Sprint 7 · An unreadable Spotify reply is treated as "nothing playing" — **RISKY** (timing / source state)
- **Type:** Bug · **Priority:** P1 · **Effort:** S · **Risk:** RISKY: changes what the poller publishes to the merge logic and the back-off it applies; a wrong rule could keep stale data or flicker the overlay
- **Files:** `src-tauri/src/playback/spotify.rs`
- **Rationale:** For a 200 reply `poll_once` reads the body with `resp.text().await.unwrap_or_default()` and always returns `Poll::Ok(parse_currently_playing(...))` (`src-tauri/src/playback/spotify.rs:102-104`). `parse_currently_playing` returns `None` both for a real "nothing / ad / episode" reply and for a body that is not JSON (`serde_json::from_str(body).ok()?`, `:50`; the `garbage_is_none` test at `:299` locks that in). So a body cut off mid-transfer, a captive-portal or proxy HTML page returned with status 200, or a body read error all count as a successful poll of "nothing playing": the poller publishes `Spotify(None)` (clearing the song and its Spotify timing), resets the staleness clock (`publish_success`, `:131-139`) and polls again in 2 s, instead of keeping the last good sample and backing off. This is the same class of outage I-14 handled for network errors, but through a path that looks like success. Separately, a `Retry-After` of any size is honoured in full and ignores wake-ups while rate limited (`:108-113`, `wait_for_next_poll` at `:190`): a bad header of `86400` stops Spotify polling for a day.
- **Proposed change:** Make the reply classification a pure function `classify_reply(status, body: Result<String, _>, retry_after: Option<&str>, sampled_at) -> Poll` (or equivalent) with three outcomes for a 200: valid JSON that is not a track (ad, episode, `item: null`) stays `Poll::Ok(None)`; a body that fails to read or fails to parse as JSON becomes `Poll::Failed` (the existing 10 s back-off, no publish, no reset of the staleness clock, so the 45 s expiry from I-14 still applies); a valid track is `Poll::Ok(Some(..))`. A 204 stays `Poll::Ok(None)`. Cap the parsed `Retry-After` at 120 s (keep the 30 s default and the existing minimum of 1 s). `parse_currently_playing` keeps its signature for existing callers and tests.
- **Acceptance criteria:**
  - Cargo tests on the classifier: 200 with `{oops`, with an empty string and with `<html>` gives `Failed`; 200 with an ad or `item: null` JSON gives `Ok(None)`; 200 with the sample track gives `Ok(Some)`; 204 gives `Ok(None)`; `Retry-After: 5` gives 5, `86400` gives 120, `abc` or missing gives 30; a body-read error gives `Failed`.
  - Cargo test next to the existing `publish_poll` tests: a `Failed` classification does not publish and does not update `last_success`, so a playing sample followed by repeated unreadable replies expires after `STALE_AFTER` exactly as in the I-14 test.
  - Existing Spotify, merger and I-14 tests pass unchanged.

### B-18 · Done · Sprint 7 · Cover art is served with any claimed MIME type and downloaded without a size cap — **RISKY** (HTTP route / security)
- **Type:** Bug · **Priority:** P2 · **Effort:** M · **Risk:** RISKY: changes what the local HTTP server sends and what the media sources accept; a wrong allow-list would blank covers, a missing one leaves script-capable content on the overlay origin
- **Files:** `src-tauri/src/playback/system.rs`, `src-tauri/src/server.rs`
- **Rationale:** Cover images come from outside the app: a browser tab's media-session artwork on Windows, an MPRIS `mpris:artUrl` (file or http), the macOS adapter, or a Spotify CDN URL. `art_from_bytes` keeps whatever MIME string it is given, defaulting to `image/png` only when empty (`src-tauri/src/playback/system.rs:57-65`), and `fetch_http_art` passes the remote `Content-Type` through (`:76-83`). The route then replies with that string verbatim and no `X-Content-Type-Options` (`src-tauri/src/server.rs:112-120`). A page that publishes artwork served as `text/html` or `image/svg+xml` becomes an HTML or SVG document at `http://127.0.0.1:<port>/art/<key>`, the same origin as the overlay and its WebSocket, if anyone opens that URL (the key is a content hash shown in the overlay's `<img src>`). Separately `fetch_http_art` checks `content_length` only when the server sends one (`system.rs:74`), then `resp.bytes()` buffers the whole body (`:83`) before `art_from_bytes` rejects anything over 8 MB, so a chunked response can use unbounded memory. Nothing tests either path.
- **Proposed change:** In `system.rs` add `image_mime(bytes, claimed) -> Option<&'static str>`: sniff the leading bytes for PNG, JPEG, GIF, WebP and BMP and return that type; if the bytes are none of those, reject the art (`art_from_bytes` returns `None`; SVG is not accepted). The claimed MIME is only a hint and is never echoed. In `fetch_http_art`, read the body chunk by chunk (`resp.chunk()`) and stop with `None` once the total passes `MAX_ART_BYTES`, extracted as `read_capped` so it can be tested without a network. In `server.rs`, add `X-Content-Type-Options: nosniff` to the art response. No change to the key format or the `/art/{key}` route shape.
- **Acceptance criteria:**
  - Cargo tests: PNG, JPEG, GIF, WebP and BMP magic bytes give the matching type whatever MIME was claimed; `<html>…</html>`, `<svg …>` and random bytes with a claimed `image/png` give `None`; the art key for identical bytes is unchanged; the 8 MB limit still holds.
  - Cargo test on `read_capped` with a chunk stream that exceeds the cap without a length hint: returns `None` after reading no more than the cap plus one chunk; a stream under the cap returns all bytes.
  - Router test in the existing `server` style: after `hub.set_art` with a PNG, `/art/{key}` returns `image/png` and `x-content-type-options: nosniff`; unknown keys still return 404.
  - Existing `system`, `server` and Linux/macOS parser tests pass.

## Sprint 8

Planned 2026-11-30 from a review of similar projects (obs-spotify-lyrics, LyricDisplay, lyrsync, OSD Lyrics, Chorus). Every item is covered by `cargo test` or Vitest and needs no real player, OBS or network. All three items edit `settings.rs` and the overlay, so run them one after the other in the order below: F-10 first, because F-8's stable class list and F-9's `lyrics` event both include its word spans. **RISKY** items need the extra review pass. F-9 and F-10 are effort L; split either into two commits (backend, then overlay or panel) if it doesn't fit one loop iteration. The open questions from planning are decided under each item.

| ID | Title | Type | Pri | Effort | Risk | Files |
|----|-------|------|-----|--------|------|-------|
| F-10 | Word-level karaoke highlighting | Feature | P2 | L | | `lrc.rs`, `model.rs`, `lyrics/export.rs`, `settings.rs`, `overlay/FocusView.svelte`, `overlay/WidgetView.svelte`, `overlay/styleVars.ts`, `panel/StyleEditor.svelte` |
| F-8 | Custom CSS for the overlay | Feature | P2 | M | RISKY | `settings.rs`, `overlay/OverlayApp.svelte`, `overlay/Overlay.svelte`, `panel/StyleEditor.svelte`, `README.md` |
| F-9 | Public, documented WebSocket API | Feature | P2 | L | RISKY | `server.rs`, `api_ws.rs` (new), `settings.rs`, `panel/SettingsView.svelte`, `panel/ObsUrl.svelte`, `docs/websocket-api.md` (new), `README.md` |

### F-8 · Done · Sprint 8 · Custom CSS for the overlay — **RISKY** (user content injected into the overlay)
- **Type:** Feature · **Priority:** P2 · **Effort:** M · **Risk:** RISKY: user-supplied text reaches the overlay page
- **Seen in:** obs-spotify-lyrics: a "Simple" variables view plus a "Custom CSS" view with a live preview.
- **Rationale:** The StyleEditor offers fixed fields (`Style` in `src-tauri/src/settings.rs`: font, size, three colours, effect, align, line count, art, background). Streamers who want their own animations, shadows, spacing or brand fonts can't get them. OBS's per-source "Custom CSS" box works only in OBS. TikTok LIVE Studio's Link source and the floating window have no such box, and the CSS is lost when the source is recreated.
- **Proposed change:** Add `customCss: string` per layout (`styles.focus` / `styles.widget`) with a size cap of about 32 KB, salvaged like the other style fields (I-10). The overlay injects it as the `textContent` of one `<style>` element after the built-in styles, never via `innerHTML`. Treat the overlay's class names and CSS variables (`.om-root`, `.om-line`, the active line, the romanization row, the `styleVars.ts` variables) as a stable public contract and list them in the README. In the panel, add a CSS text area under the StyleEditor, applied live to the Monitor preview, with a Reset button.
- **Decided:** One CSS per layout (`styles.focus.customCss`, `styles.widget.customCss`), matching how every other style field works. `@import` rules and `url()` values pointing at `http:`/`https:` are removed before injection, and the panel shows a one-line note that they were dropped (remote fetches leak the viewer's IP and fail offline). `data:` URLs and local fonts still work.
- **Acceptance criteria:**
  - Vitest: `@import` and remote `url()` are stripped and reported; a `data:` URL is kept.
  - Vitest: CSS in the setting appears in a `<style>` element of the overlay; text containing `</style><script>` stays inert text; an empty setting adds nothing; changing it live updates the page without a reload.
  - Cargo tests: default is empty; round trip; an oversized value is truncated or rejected and the other style fields survive (the I-10 pattern).
  - README: a "Custom CSS" section listing the stable class names and variables, with one example.

### F-9 · Done · Sprint 8 · Public, documented WebSocket API — **RISKY** (HTTP / WebSocket surface)
- **Type:** Feature · **Priority:** P2 · **Effort:** L · **Risk:** RISKY: a new compatibility promise and a wider local network surface
- **Seen in:** obs-spotify-lyrics (`WebSocket.md`), LyricDisplay (AsyncAPI spec).
- **Rationale:** `/ws` (`src-tauri/src/server.rs:193`) pushes the full internal `Snapshot` as `{type:"snapshot", data}` on every change. Non-browser clients (no `Origin`) can already connect (`origin_allowed`, `server.rs:80`), but the format is undocumented, carries internal fields (styles, romanization, offsets), and can change at any time. Browser pages from other origins, such as a streamer's own overlay HTML or a Stream Deck or Streamer.bot web widget, are rejected. Tool builders are left with polling `/nowplaying.txt` and `/currentline.txt`, which lag behind line changes.
- **Proposed change:** A separate versioned endpoint, e.g. `/api/v1/ws`, leaving `/ws` internal. It sends small typed events with the user's offsets already applied: `hello {version}`, `track {title, artist, album, durationMs, artUrl}`, `playback {isPlaying, positionMs, sampledAt}`, `lyrics {kind, lines[{timeMs, text}]}`, `line {index, text, startMs, endMs}`, and `idle`. Document it in `docs/websocket-api.md` (or an AsyncAPI file). Browser origins are allowed only when the user adds them in Settings, or with a per-install token in the URL that is shown in the panel and can be regenerated. Clients without an origin keep working as they do today. The API is read-only; any control messages are a later, separate item.
- **Decided:** Access is by token only for v1: a random per-install token in settings, passed as `?token=…`, shown in the panel with Copy and Regenerate. A browser origin with a valid token is accepted; clients without an origin need no token, as today. An origin list can come later. The server computes the `line` event, reusing F-7's `current_line` logic (`server.rs:142`) with a timer to the next line boundary, so bots don't need their own clock.
- **Acceptance criteria:**
  - Cargo router tests: a client without an origin receives `hello`, then `track`, `playback` and `lyrics`; a foreign origin is rejected without the token and accepted with it; a wrong token gets 403; `/ws` behaviour is unchanged (existing origin tests pass).
  - Cargo tests on event building: offsets are applied to `line` and `lyrics` timings; a hidden-lyrics song sends `lyrics {kind:"hidden"}` and no `line` events; idle sends `idle`.
  - The doc file matches the serialized types (a test that serializes one of each event and compares it with the documented examples).

### F-10 · Done · Sprint 8 · Word-level karaoke highlighting
- **Type:** Feature · **Priority:** P2 · **Effort:** L · **Risk:** not risky (rendering plus parsing; line-level behaviour stays the default)
- **Seen in:** lyrsync (Enhanced LRC word timers), OSD Lyrics (karaoke-style fill).
- **Rationale:** The overlay highlights whole lines. Karaoke streams want the sung word, or a left-to-right fill, to move with the vocal. Today `parse_lrc` (`src-tauri/src/lrc.rs`) removes Enhanced LRC word stamps (`WORD_STAMPS`, added in I-5), so word timing in local files is thrown away. **Data limit:** LRCLIB serves line-level LRC only, so word timing will come from local `.lrc` files (and any future source that offers it). For other songs this has to fall back cleanly, or use an optional estimated fill that spreads each line evenly over its duration.
- **Proposed change:** Extend `LyricLine` with optional `words: Vec<{ timeMs, text }>` (skipped in JSON when empty). `parse_lrc` keeps the `<mm:ss.xx>` stamps as words instead of dropping them; `text` stays the joined plain text, so `/currentline.txt`, romanization and export keep working. In the overlay, the active line renders word spans with a `--word-progress` variable (0–1) driven by the existing playback clock, and the highlight colour fills them in. Add a style setting `karaoke: off | words | estimated`, defaulting to `off`. F-6 export writes the word stamps back.
- **Acceptance criteria:**
  - Cargo tests: `[00:12.00]<00:12.00>Hel<00:12.40>lo` gives a line with text `Hello` and two words at 12000 and 12400 ms; a line without word stamps has no words; existing `lrc` tests pass; the offset tag shifts word times too; export round-trips word stamps.
  - Vitest with a fake clock: at 12.2 s the first word is active and the second isn't; `estimated` mode on a line without words fills it in proportion to time; `off` renders exactly as today.
  - Romanization "below" still aligns line by line (word spans affect only the original text row).

## Sprint 9

Audit of `feat/improvement-loop-4` @ `bd164d2` (2026-11-30), after Sprints 1–8 planning. Two read-only bug sweeps (backend and panel) produced 11 candidates; each was re-read against the code and only three survived (the rest need an IPC reply to be reordered or delayed past a human action, or a microsecond window, or lose nothing observable; see the verdict notes below). Every item is covered by `cargo test` or Vitest and needs no real player, OBS or network. B-21 and B-22 (both done in 14a308f; I-18 was not done and moved to Sprint 10) both edit `panel/SpotifySetup.svelte` and its test file, so run B-21 first and B-22 after it; I-18 touches only `roman/packs.rs` and can run at any point, but it is **RISKY** and gets the extra review pass, so it goes last. Not planned, with reasons: stale-cache overwrite after Reload (`lyrics/mod.rs:65`; both lookups ask LRCLIB seconds apart and store the same data), `artist|title` key collision on a `|` in a name (`normalize.rs:129`; needs two tracks whose swapped halves match), pack remove/install race (`roman/packs.rs:377`; the `remove` window is microseconds), stale romanization publish (`app.rs:64`; romanize runs in ms and the later refresh starts after the earlier one), Forget reply overwriting a newer hide (`panel/App.svelte:170`; needs a hide within the IPC latency of the Forget), and the two panel read-ordering races in `RomanizationSection.svelte` and `SpotifySetup.svelte` `refresh()` (need Tauri to deliver a reply after a later event).

| ID | Title | Type | Pri | Effort | Risk | Files |
|----|-------|------|-----|--------|------|-------|
| B-21 | Pressing Connect twice opens two Spotify logins and invalidates the first | Bug | P2 | S | | `panel/SpotifySetup.svelte`, `panel/SpotifySetup.test.ts` |
| B-22 | Changing an unrelated setting erases an unapplied port or Client ID | Bug | P2 | S | | `panel/SettingsView.svelte`, `panel/SpotifySetup.svelte`, `panel/SettingsView.test.ts`, `panel/SpotifySetup.test.ts` |

### B-21 · Done · Sprint 9 · Pressing Connect twice opens two Spotify logins and invalidates the first
- **Type:** Bug · **Priority:** P2 · **Effort:** S · **Risk:** not risky (panel state only; no backend change)
- **Files:** `src/panel/SpotifySetup.svelte`, `src/panel/SpotifySetup.test.ts`
- **Rationale:** `connect()` guards on `waiting` (`src/panel/SpotifySetup.svelte:47`), but `waiting` becomes true only after `await api.spotifyConnect()` returns (`:61-63`), and when the typed Client ID differs from the saved one an `await onSave(...)` comes first (`:55-59`). A double-click, or a held Enter key in the input (`:126`), therefore starts several calls. Each `spotify_connect` calls `SpotifyAuth::begin`, which overwrites the single pending login (`src-tauri/src/spotify_auth.rs:141-145`), and then opens a browser tab (`src-tauri/src/commands.rs:722-724`). The user ends up with two or more tabs; approving the first one fails with a state mismatch, and only the last tab can complete. The `connectAttempt` check (`:57`, `:62`) hides the earlier calls' results but does not stop them from running.
- **Proposed change:** Add a `connecting` flag set synchronously at the top of `connect()` after the `waiting`/`destroyed` check, and cleared in a `finally` (also when the Client ID is invalid or the save fails). `connect()` returns at once while `connecting || waiting`. The button is `disabled={waiting || connecting}` and shows "Connecting…" while `connecting`. `clearWaiting()` and teardown also clear `connecting`. Keep the `connectAttempt` checks for late replies.
- **Acceptance criteria:**
  - Vitest (mocked `api.spotifyConnect` kept pending): calling Connect twice (two clicks, or click then Enter) results in exactly one `spotifyConnect` call; the button is disabled while it is pending.
  - Vitest: with a Client ID that differs from the saved one, two quick clicks produce one `onSave` and one `spotifyConnect`.
  - Vitest: after `spotifyConnect` rejects, the error shows and Connect works again (a second click makes a new call); an invalid Client ID shows its message and leaves Connect usable.
  - Existing `SpotifySetup` tests (waiting, timeout, cancel, status event) pass.

### B-22 · Done · Sprint 9 · Changing an unrelated setting erases an unapplied port or Client ID
- **Type:** Bug · **Priority:** P2 · **Effort:** S · **Risk:** not risky (panel input drafts only)
- **Files:** `src/panel/SettingsView.svelte`, `src/panel/SpotifySetup.svelte`, `src/panel/SettingsView.test.ts`, `src/panel/SpotifySetup.test.ts`
- **Rationale:** `$effect(() => { portDraft = settings.port; })` (`src/panel/SettingsView.svelte:41-43`) and `$effect(() => { clientId = settings.spotifyClientId ?? ""; })` (`src/panel/SpotifySetup.svelte:27-29`) read through the `settings` prop. `App.svelte` replaces the whole object on every edit and every save reply (`settings = { ...settings, ...patch }`, `src/panel/App.svelte:81`; `accept()`, `:89`), so both effects re-run on any change, such as ticking "Start at login" or a layout toggle, and reset the draft to the saved value. A user who has typed a new port but not pressed Apply, or pasted a Client ID before ticking another box, loses the text with no message.
- **Proposed change:** Track the last value each draft was synchronised from (`syncedPort`, `syncedClientId`). The effect compares the primitive field with that value and assigns the draft only when the persisted value actually changed (for example after a save, a rollback, or a backend change). Updating the tracker alongside the draft keeps "Apply" and "Connect" working: after a successful save the persisted value equals the draft, so nothing visible changes. Do not alter the validation or save flow.
- **Acceptance criteria:**
  - Vitest (`SettingsView`): type a different port, rerender with a new `settings` object that changes only another field (for example `autostart`), and the input still shows the typed port; rerender with a new `settings.port` and the input follows it.
  - Vitest (`SpotifySetup`): type a Client ID, rerender with a new `settings` object changing only `port` or another field, and the input keeps the text; rerender with a new `spotifyClientId` and the input follows it.
  - Existing port-apply, port-rollback, Connect and `focusPort` tests pass unchanged.

## Sprint 10

Bug sweep of `feat/improvement-loop-5` @ `fda19de` (2026-12-04). Two read-only sweeps (backend 7 candidates, frontend 4) were re-read against the code; five items survive, counting I-18 carried over from Sprint 9 (B-21 and B-22 were verified fixed and are marked Done above). Every item is covered by `cargo test` or Vitest and needs no real player, OBS or network. **RISKY** items (B-24, I-18) need the extra review pass. Not planned, with reasons: unreadable `settings.json` via `chmod 000` on Linux (only the Windows lock case is kept, in B-24), `file:///dev/zero` or FIFO artwork from an MPRIS player (`playback/linux.rs:48`; needs a hostile local player), unbounded `/ws` connections and stalled sends (`server.rs:228`; the endpoint is loopback and a local process that abuses it can already do worse), truncated export names colliding (`lyrics/export.rs:38`; needs two titles of more than 100 identical bytes), Linux sample timestamp skewed by slow HTTP artwork (`playback/linux.rs:93`; secondary platform, only on a track change with a multi-second artwork host), pack download without a size cap (`roman/packs.rs:312`; the SHA-256 check already rejects a wrong body and the URL is pinned), and the Widget header clipped with 3 lines plus romanization (`WidgetView.svelte:74`; medium confidence, depends on browser layout and cannot be asserted in Vitest).

**Same files (run in order):** B-23 then I-19 (`panel/StyleEditor.svelte` and its test). All other items are independent. **Suggested lanes**, none sharing a file: Lane A: B-23, then I-19. Lane B: B-24 (`settings.rs`). Lane C: I-18 (`roman/packs.rs`), then B-25 (`scripts/`, `vitest.config.ts`).

| ID | Title | Type | Pri | Effort | Risk | Files |
|----|-------|------|-----|--------|------|-------|
| B-23 | "Show album art" does nothing in the Focus editor | Bug | P2 | S | | `panel/StyleEditor.svelte`, `panel/StyleEditor.test.ts` |
| I-19 | Selected Look options and style tabs are not exposed to keyboard and screen readers | Improvement | P2 | S | | `panel/StyleEditor.svelte`, `panel/StyleEditor.test.ts` |
| B-24 | A settings file that fails to read is overwritten with defaults without a backup | Bug | P1 | S | RISKY | `settings.rs` |
| B-25 | Version tooling fails on CRLF checkouts and can leave a partial bump | Bug | P2 | S | | `scripts/version.mjs`, `scripts/versionLib.mjs` (new), `scripts/versionLib.test.mjs` (new), `vitest.config.ts` |
| I-18 | Pack install: honour Cancel until the swap, and keep the old pack if the swap fails | Improvement | P2 | M | RISKY | `roman/packs.rs` |

### B-23 · Done · Sprint 10 · "Show album art" does nothing in the Focus editor
- **Type:** Bug · **Priority:** P2 · **Effort:** S · **Risk:** not risky (panel only)
- **Files:** `src/panel/StyleEditor.svelte`, `src/panel/StyleEditor.test.ts`
- **Rationale:** The "Show album art" switch (`src/panel/StyleEditor.svelte:137-140`) is shown for both layouts, but only `WidgetView.svelte:37` reads `style.showArt`; `FocusView.svelte` never renders artwork. A streamer on Focus ticks the box, it saves, and nothing changes in the preview or the overlay.
- **Proposed change:** Render the switch only when `mode === "widget"`. Do not remove the setting, and keep the value when the user switches tabs. Rendering art in Focus is a separate feature.
- **Acceptance criteria:**
  - Vitest: with `mode="focus"` the "Show album art" control is absent; with `mode="widget"` it is present and toggling it calls `onChange` with `showArt`.
  - Existing StyleEditor tests pass.

### I-19 · Done · Sprint 10 · Selected Look options and style tabs are not exposed to keyboard and screen readers
- **Type:** Improvement · **Priority:** P2 · **Effort:** S · **Risk:** not risky (markup and key handling in the panel)
- **Files:** `src/panel/StyleEditor.svelte`, `src/panel/StyleEditor.test.ts`
- **Rationale:** Text effect, Align and Background buttons (`src/panel/StyleEditor.svelte:104`, `:113`, `:122`) mark the selection only with the CSS class `active`, so a screen reader cannot tell which is chosen. The Focus/Widget editing tabs (`:46-50`) have `role="tab"` but are each a tab stop, with no arrow-key movement, unlike `ModeToggle.svelte` (I-15).
- **Proposed change:** Give each of the three groups `role="group"` with an `aria-label` and set `aria-pressed` on every option. For the tabs, add roving `tabindex` (selected tab 0, other -1) and ArrowLeft/ArrowRight (and Home/End) handling that calls `onModeChange` and moves focus, copying `ModeToggle`.
- **Acceptance criteria:**
  - Vitest: for each group exactly one button has `aria-pressed="true"` and it follows the current style value; clicking another moves it.
  - Vitest: ArrowRight on the Focus tab calls `onModeChange("widget")`, ArrowLeft from Widget calls `onModeChange("focus")`; only the selected tab has `tabindex="0"`.
  - Existing StyleEditor tests pass.

### B-24 · Done · Sprint 10 · A settings file that fails to read is overwritten with defaults without a backup — **RISKY** (settings data loss)
- **Type:** Bug · **Priority:** P1 · **Effort:** S · **Risk:** RISKY: touches the start-up path that decides whether user data is rewritten
- **Files:** `src-tauri/src/settings.rs`
- **Rationale:** `SettingsStore::load` (`src-tauri/src/settings.rs:368-386`) treats any read error as "no file": `std::fs::read(&path).ok()` makes `rewrite` true, the match falls to `Err(_) => Settings::default()`, and the store then writes defaults over the file (`:392-396`) with no `.bak`. A brief sharing violation (an antivirus scan or a sync client holding `settings.json` on Windows) or a permission error at launch therefore wipes every saved setting, including per-song offsets and hidden songs. Only "not found" should mean defaults.
- **Proposed change:** Read the file once. On `NotFound`, use defaults and write as today. On any other error, retry up to 3 times with a short sleep, and if it still fails keep defaults in memory, log a warning, set `rewrite = false`, and mark the store so the first later `update` first copies the existing file to `settings.json.bak` (best effort) before replacing it. Do not change salvage or migration of readable files.
- **Acceptance criteria:**
  - Cargo test (temp dir): path that is a directory (read fails with a non-`NotFound` error) loads defaults, and no file or directory is replaced by `load` itself.
  - Cargo test: a missing file still loads defaults and creates the file; a valid file and a corrupt file (existing salvage and `.bak` tests) behave as before.
  - Cargo test: after a failed read, the first `update` produces `settings.json.bak` where a readable original exists, or succeeds without error when none can be copied.

### B-25 · Done · Sprint 10 · Version tooling fails on CRLF checkouts and can leave a partial bump
- **Type:** Bug · **Priority:** P2 · **Effort:** S · **Risk:** not risky (release script only)
- **Files:** `scripts/version.mjs`, `scripts/versionLib.mjs` (new), `scripts/versionLib.test.mjs` (new), `vitest.config.ts`
- **Rationale:** The Cargo.lock pattern is `name = "openmusix"\nversion = "` (`scripts/version.mjs:24`), so a Windows checkout with `core.autocrlf=true` finds zero matches and `version:check` fails. `set` writes each file as it goes (`:34-39`, `:53`), so a failure on a late file (this one is last) leaves the earlier files bumped and the tree dirty.
- **Proposed change:** Match `\r?\n` in the Cargo.lock and Cargo.toml patterns and preserve the file's own line ending when replacing. Make `set` compute every replacement first and write only if all succeed. Move the location list and the pure helpers (`versionsOf`, `setVersion` on strings) into `scripts/versionLib.mjs` so they can be tested; add `scripts/**/*.test.mjs` to the Vitest `include`.
- **Acceptance criteria:**
  - Test: LF and CRLF Cargo.lock text each yield one version match and replace it, keeping the line endings.
  - Test: when one location has no match, `set` throws and none of the other inputs is changed (no write callback runs).
  - `npm run version:check` and `npm test` still pass.

### I-18 · Done · Sprint 10 · Pack install: honour Cancel until the swap, and keep the old pack if the swap fails — **RISKY** (data on disk, Windows file locks, install races)
- **Type:** Improvement · **Priority:** P2 · **Effort:** M · **Risk:** RISKY: changes the order of file operations when a pack is replaced; a mistake could leave a pack half-installed or leak `.bak` folders, and the behaviour differs on Windows (memory-mapped Japanese data, AV scanners)
- **Files:** `src-tauri/src/roman/packs.rs`
- **Rationale:** Two gaps in `install_inner`. (1) Cancel is checked only before the checksum (`src-tauri/src/roman/packs.rs:326`). Extraction (`:334-336`) and the swap that follow never look at it, so pressing Cancel while a downloaded pack is being unzipped sets the flag (`cancel`, `:361-365`) and then the install replaces the pack, reports 100% and returns `Ok`. (2) The swap removes the installed directory before moving the new one in (`:341-346`). If `rename_with_retry` then fails (the retry exists because Windows scanners hold fresh files), `recover()` finds no pack metadata and reports "not installed": the previously working pack is gone, and the `finally` cleanup deletes the staged replacement (`:281`). An update that fails therefore turns a working pack into no pack, and the user has to download it again.
- **Proposed change:** (1) Check `cancel.is_set()` again after `extract` and `pack.json` are written, and immediately before `self.unload`; return `PackError::Cancelled` (staging is removed by the existing cleanup) and leave the installed pack untouched and loaded. (2) Move the swap into a helper `swap_dir(final, tmp, bak, rename)` that renames `final` to `<folder>.bak`, renames `tmp` to `final`, and on failure renames `.bak` back and returns the error; delete `.bak` only after the new pack loads. If `load` fails after the swap, restore the backup, reload it, and report the error instead of leaving the pack broken. `recover()` also restores a leftover `.bak` when `final` is missing (crash safety). Keep `unload` before directory operations (Windows locks memory-mapped files).
- **Acceptance criteria:**
  - Cargo test (wiremock, temp dir): an installed pack, then an update whose staged directory cannot be moved (inject a failing `rename` into `swap_dir`) returns an error and the old pack's files and `pack.json` are intact, loaded, and listed as installed (not broken, not "not installed"); no `.bak` or `.tmp` folder remains.
  - Cargo test: a replacement that fails to load restores the previous pack and returns an error.
  - Cargo test: cancel set while extraction is paused (test hook or a pre-set flag checked after extract) returns `Cancelled`, leaves the installed version and files unchanged and removes staging; a normal install and a normal update still succeed and leave no `.bak`.
  - Cargo test: `recover` with a leftover `.bak` and no final directory restores it.
  - All existing `packs` tests pass (busy, listing, cancel mid-download, checksum, bad archive).

### Notes for the engineer
- Run `npm test` and `cargo test --manifest-path src-tauri/Cargo.toml`. `server::tests::overlay_served` needs `npm run build` first.
- B-1 and B-2 should ship together: each is needed for the TikTok port-80 path to work.
- Checked and found sound (no action): generation-guarded lyrics publishing (`app.rs:141-162`), cache duration guard (`lyrics/cache.rs:54-59`), settings patch merging (`commands.rs:30-50`), WebSocket origin/host guards (`server.rs:66-88`), and the plain-lyrics ↔ romanization line alignment (Rust `str::lines` vs JS `/\r?\n/`).

## Sprint 11

Bug sweep of `main` @ `b204911` (2026-12-04). Two read-only Codex sweeps (lyrics pipeline: 3 candidates; playback and wiring: 1). All four were re-read against the code by the main session and confirmed. Every item is covered by `cargo test` and needs no real player, OBS or network. **RISKY** item: B-26 (cross-platform playback code) needs the extra review pass.

**Same files (run in order):** B-28 then B-29 (`roman/mod.rs`, `roman/script.rs`). All other items are independent. **Suggested lanes**, none sharing a file: Lane A: B-26 (`playback/windows.rs`). Lane B: B-27 (`lyrics/export.rs`). Lane C: B-28, then B-29 (`roman/ko.rs`, `roman/mod.rs`, `roman/script.rs`).

| ID | Title | Type | Pri | Effort | Risk | Files |
|----|-------|------|-----|--------|------|-------|
| B-26 | Windows permanently misses artwork that arrives after track metadata | Bug | P2 | S | RISKY | `playback/windows.rs` |
| B-27 | Exporting and reloading lyrics drops literal bracketed text | Bug | P2 | S | | `lyrics/export.rs` |
| B-28 | Decomposed (NFD) Korean gets no romanization | Bug | P3 | S | | `roman/ko.rs`, `roman/mod.rs` |
| B-29 | Chinese text with `・` asks for the Japanese pack | Bug | P3 | S | | `roman/mod.rs`, `roman/script.rs` |

### B-26 · Done · Sprint 11 · Windows permanently misses artwork that arrives after track metadata — **RISKY** (cross-platform playback code)
- **Type:** Bug · **Priority:** P2 · **Effort:** S · **Risk:** RISKY: touches playback sync on Windows; a mistake could re-read the thumbnail on every poll or event
- **Files:** `src-tauri/src/playback/windows.rs`
- **Rationale:** In `read` (`src-tauri/src/playback/windows.rs:123-126`) `last_track_id` is updated before the thumbnail is read. If the first GSMTC reading of a track has no thumbnail (or `read_thumbnail` fails transiently) and a later reading of the same track has art, `read_thumbnail` is never called again, so artwork stays blank for the whole song unless Spotify refinement supplies it.
- **Proposed change:** Keep retrying the thumbnail for the same track while the hub has no art, at most once per poll or event and giving up after a few tries (for example 5). Put the decision in a pure helper (for example `should_read_thumbnail(track_changed, has_art, tries)`) so it can be tested without GSMTC. Reset the try count on a track change. A track that already has art is not re-read.
- **Acceptance criteria:**
  - Cargo test: feeding same-track readings with no art then art, the helper asks for a read on the second reading; once art exists it does not ask again.
  - Cargo test: a track change always asks for a read and resets the count; after the maximum number of tries without art the helper stops asking.
  - Existing playback tests pass.

### B-27 · Done · Sprint 11 · Exporting and reloading lyrics drops literal bracketed text
- **Type:** Bug · **Priority:** P2 · **Effort:** S · **Risk:** not risky (pure string formatting)
- **Files:** `src-tauri/src/lyrics/export.rs`
- **Rationale:** `format_lrc` (`src-tauri/src/lyrics/export.rs:9-11`) writes `[mm:ss.xx]` immediately followed by the text, while `parse_lrc` (`src-tauri/src/lrc.rs:49-60`) consumes every leading `[...]` group as a tag. A line such as `[00:12.00] [Chorus]` or `[00:01.00] [hello] world` parses to `[Chorus]` / `[hello] world`, exports as `[00:12.00][Chorus]`, and reparses as an empty line / `world`. `[Chorus]`-style labels are common.
- **Proposed change:** In `format_lrc`, insert a single space between the stamp and the line text when that text starts with `[`, and likewise before the first word in the words branch. Plain lines export unchanged.
- **Acceptance criteria:**
  - Cargo test: parse, export, parse round-trip preserves `[hello] world` and `[Chorus]` (also for a line with word timings).
  - Cargo test: a line not starting with `[` exports with no extra space.
  - Existing export tests pass.

### B-28 · Done · Sprint 11 · Decomposed (NFD) Korean gets no romanization
- **Type:** Bug · **Priority:** P3 · **Effort:** S · **Risk:** not risky (text conversion only)
- **Files:** `src-tauri/src/roman/ko.rs`, `src-tauri/src/roman/mod.rs`
- **Rationale:** `decompose` (`src-tauri/src/roman/ko.rs:19-20`) accepts only precomposed syllables U+AC00..U+D7A3, while `script.rs:15` classifies conjoining jamo U+1100..U+11FF as Hangul and `roman/mod.rs:96` then filters the unchanged output to `None`. `"\u{1109}\u{1161}\u{1105}\u{1161}\u{11bc}"` (NFD of 사랑) therefore gets no romanization instead of `sarang`. NFD text comes from macOS filenames and tags and from some lyric sources. `unicode-normalization = "0.1"` is already a dependency.
- **Proposed change:** NFC-normalize the Hangul run before syllable decomposition, in `ko::romanize` (or at the Hangul branch in `mod.rs`). Compare the unchanged-output filter against the normalized text so bare jamo still stay unromanized.
- **Acceptance criteria:**
  - Cargo test: composed `사랑` and the decomposed form above give the same romanization (`sarang`), both directly and through `Romanizer::romanize`.
  - Cargo test: bare compatibility jamo such as `ㅋㅋㅋ` still produce no romanization.
  - Existing `ko` and `roman` tests pass.

### B-29 · Done · Sprint 11 · Chinese text with `・` asks for the Japanese pack
- **Type:** Bug · **Priority:** P3 · **Effort:** S · **Risk:** not risky (script classification)
- **Files:** `src-tauri/src/roman/mod.rs`, `src-tauri/src/roman/script.rs`
- **Rationale:** `script.rs:14` puts U+30FB `・` and U+30FC `ー` in the Kana range. `song_has_kana` (`script.rs:45-47`) already excludes them from Japanese detection, but in `roman/mod.rs:97-104` a standalone `・` run is still `Script::Kana`, so with no Japanese pack `Romanizer::romanize(&["中国・台湾"])` reports `missing` = [Zh, Ja] and the panel offers an unneeded Japanese pack.
- **Proposed change:** When the song has no real kana (the `japanese` flag is false), treat runs made only of `・` / `ー` as `Script::Other`. Do this after B-28, in the same lane.
- **Acceptance criteria:**
  - Cargo test: `中国・台湾` with no packs reports only Zh missing.
  - Cargo test: a Japanese line with `ー` (for example `ラーメン`) still reports Ja missing.
  - Existing `roman` tests pass.
