# Changelog

## [0.2.0](https://github.com/Ltfrzky/OpenMusix/compare/v0.1.3...v0.2.0) (2027-01-02)


### Features

* **hotkeys:** add a global shortcut to hide lyrics for this song ([#42](https://github.com/Ltfrzky/OpenMusix/issues/42)) ([add6ece](https://github.com/Ltfrzky/OpenMusix/commit/add6ece227abf149b1c6551c847a5441b117b4e9))
* **panel:** record arrow and numpad hotkeys and explain rejected keys ([#26](https://github.com/Ltfrzky/OpenMusix/issues/26)) ([6dcf042](https://github.com/Ltfrzky/OpenMusix/commit/6dcf04216ca7aaae23ab7126061cbb7d80f506ac))


### Bug Fixes

* **ci:** resolve Rust 1.101 clippy errors ([#32](https://github.com/Ltfrzky/OpenMusix/issues/32)) ([e9cc182](https://github.com/Ltfrzky/OpenMusix/commit/e9cc182c875c3a7937237d76c4a07de08f8cbcb9))
* **lyrics:** explain when Save as .lrc finds an existing file ([#36](https://github.com/Ltfrzky/OpenMusix/issues/36)) ([8eafa4e](https://github.com/Ltfrzky/OpenMusix/commit/8eafa4ed828d653e3314ccf40a406243c8e8cad8))
* **lyrics:** keep found lyrics when the follow-up search fails ([#28](https://github.com/Ltfrzky/OpenMusix/issues/28)) ([e0ddb76](https://github.com/Ltfrzky/OpenMusix/commit/e0ddb76e8c7a7f1c4c23dbaf2a065fb6363ad2c8))
* **lyrics:** keep lyrics on screen while a late duration is rechecked ([#44](https://github.com/Ltfrzky/OpenMusix/issues/44)) ([0aa772b](https://github.com/Ltfrzky/OpenMusix/commit/0aa772b0b9c964ce2e7f0a97aaf58494375fe27a))
* **lyrics:** keep synced lyrics when a duration recheck partly fails ([#46](https://github.com/Ltfrzky/OpenMusix/issues/46)) ([18f6ce4](https://github.com/Ltfrzky/OpenMusix/commit/18f6ce4b072f621c30047a9b220a4588f31d3807))
* **lyrics:** stop older duration re-lookups replacing newer cache ([#37](https://github.com/Ltfrzky/OpenMusix/issues/37)) ([58a206b](https://github.com/Ltfrzky/OpenMusix/commit/58a206bc8fe720e6461e9a1ea8917dfd5cad7d20))
* **lyrics:** stop older lookups overwriting reloaded cached lyrics ([#29](https://github.com/Ltfrzky/OpenMusix/issues/29)) ([53ec585](https://github.com/Ltfrzky/OpenMusix/commit/53ec58593b735a6ea4b5105467fab7511a24b30e))
* **overlay:** keep long plain lyrics readable in the Focus view ([#47](https://github.com/Ltfrzky/OpenMusix/issues/47)) ([c0542b2](https://github.com/Ltfrzky/OpenMusix/commit/c0542b287a4f6e1b5d890e3ec93d55bca0ad0b49))
* **overlay:** keep the Widget card compact on full-size sources ([#40](https://github.com/Ltfrzky/OpenMusix/issues/40)) ([23d3a75](https://github.com/Ltfrzky/OpenMusix/commit/23d3a75ee981907eb4ac7c581a7c57750ef4fc6f))
* **overlay:** keep the Widget title and current line on short sources ([#43](https://github.com/Ltfrzky/OpenMusix/issues/43)) ([a24503c](https://github.com/Ltfrzky/OpenMusix/commit/a24503ce892bd272877455cfdfbc436a487051f8))
* **panel:** announce port validation and save errors ([#34](https://github.com/Ltfrzky/OpenMusix/issues/34)) ([6a1a89f](https://github.com/Ltfrzky/OpenMusix/commit/6a1a89fe838c018f393c47a31172691cea451c39))
* **panel:** confirm before regenerating the WebSocket API token ([#48](https://github.com/Ltfrzky/OpenMusix/issues/48)) ([c440ca4](https://github.com/Ltfrzky/OpenMusix/commit/c440ca4d9c85d8d511ca37a6388d0dc0aa6a2e1b))
* **panel:** give settings and nav controls clear screen-reader names ([#25](https://github.com/Ltfrzky/OpenMusix/issues/25)) ([380ba74](https://github.com/Ltfrzky/OpenMusix/commit/380ba740069d7fd887904b8818ab7ced6f967266))
* **panel:** keep keyboard focus when applying a port ([#35](https://github.com/Ltfrzky/OpenMusix/issues/35)) ([23655c6](https://github.com/Ltfrzky/OpenMusix/commit/23655c60073f948c1c51451f178c557ed4c787a5))
* **panel:** make action errors visually distinct and announced ([#39](https://github.com/Ltfrzky/OpenMusix/issues/39)) ([5872213](https://github.com/Ltfrzky/OpenMusix/commit/58722138625d496623d39a73a5210d606764ce0b))
* **panel:** make remaining error messages readable and announced ([#23](https://github.com/Ltfrzky/OpenMusix/issues/23)) ([31fb123](https://github.com/Ltfrzky/OpenMusix/commit/31fb1234a1cf4535d3129b8b58ddc5298a4a01e6))
* **panel:** open the Spotify dashboard from the setup step link ([#41](https://github.com/Ltfrzky/OpenMusix/issues/41)) ([94dcbd4](https://github.com/Ltfrzky/OpenMusix/commit/94dcbd410bceb529d36231e132e7c70f0e7f3150))
* **panel:** show real language pack install state in Now Playing ([#24](https://github.com/Ltfrzky/OpenMusix/issues/24)) ([804e80b](https://github.com/Ltfrzky/OpenMusix/commit/804e80bc827cb82baac3defef6117d642f5f1f8a))
* **playback:** load Linux artwork when the player sends its URL late ([#31](https://github.com/Ltfrzky/OpenMusix/issues/31)) ([c4fa070](https://github.com/Ltfrzky/OpenMusix/commit/c4fa0705272eb6eee926caddd9a69fb4d7c1f2a1))
* **playback:** reject Spotify refinement for mismatched durations ([#30](https://github.com/Ltfrzky/OpenMusix/issues/30)) ([3cb85ce](https://github.com/Ltfrzky/OpenMusix/commit/3cb85ce191d45272933339a9683394ce8194d76f))
* **spotify:** say why Spotify disconnected when access is revoked ([#45](https://github.com/Ltfrzky/OpenMusix/issues/45)) ([ab5c4c7](https://github.com/Ltfrzky/OpenMusix/commit/ab5c4c70617e01cc4ecca79ececacfb246b84165))
* **spotify:** tell the panel when a Spotify login fails ([#33](https://github.com/Ltfrzky/OpenMusix/issues/33)) ([70fba90](https://github.com/Ltfrzky/OpenMusix/commit/70fba90d1b180ff9ed1f1c1fda041fc754392c8b))

## [0.1.3](https://github.com/Ltfrzky/OpenMusix/compare/v0.1.2...v0.1.3) (2026-12-24)


### Bug Fixes

* **panel:** show language pack load failures and allow retry ([#19](https://github.com/Ltfrzky/OpenMusix/issues/19)) ([d8e383c](https://github.com/Ltfrzky/OpenMusix/commit/d8e383c213bce638f4afbc7c13c8a2eee50bff8f))

## [0.1.2](https://github.com/Ltfrzky/OpenMusix/compare/v0.1.1...v0.1.2) (2026-12-06)


### Bug Fixes

* **lyrics:** keep lyric text that starts with "[" through export and reload (B-27) ([704fbab](https://github.com/Ltfrzky/OpenMusix/commit/704fbabfcf0230cc2e3d6db24aa69ef293918830))
* **packs:** keep the old pack when an update fails, and honour Cancel until the swap (I-18) ([b204911](https://github.com/Ltfrzky/OpenMusix/commit/b2049112e22f10c9715d477a50188a76c4209fa9))
* **panel:** hide "Show album art" in the Focus editor, and expose style options and tabs to keyboard and screen readers (B-23, I-19) ([b204911](https://github.com/Ltfrzky/OpenMusix/commit/b2049112e22f10c9715d477a50188a76c4209fa9))
* **playback:** show Windows artwork that arrives after the track metadata (B-26) ([704fbab](https://github.com/Ltfrzky/OpenMusix/commit/704fbabfcf0230cc2e3d6db24aa69ef293918830))
* **release:** match Cargo.lock package by tagged name value ([#15](https://github.com/Ltfrzky/OpenMusix/issues/15)) ([fda19de](https://github.com/Ltfrzky/OpenMusix/commit/fda19def19eecfd9b9b11d86b6bd78ad0cef6921))
* **release:** version tooling works on CRLF checkouts and never leaves a partial bump (B-25) ([b204911](https://github.com/Ltfrzky/OpenMusix/commit/b2049112e22f10c9715d477a50188a76c4209fa9))
* **roman:** Chinese lines with "・" no longer ask for the Japanese pack (B-29) ([704fbab](https://github.com/Ltfrzky/OpenMusix/commit/704fbabfcf0230cc2e3d6db24aa69ef293918830))
* **roman:** romanize decomposed (NFD) Korean text (B-28) ([704fbab](https://github.com/Ltfrzky/OpenMusix/commit/704fbabfcf0230cc2e3d6db24aa69ef293918830))
* **settings:** back up a settings file that fails to read instead of overwriting it with defaults (B-24) ([b204911](https://github.com/Ltfrzky/OpenMusix/commit/b2049112e22f10c9715d477a50188a76c4209fa9))
