# Changelog

## [0.2.0](https://github.com/Ltfrzky/OpenMusix/compare/v0.1.3...v0.2.0) (2026-12-25)


### Features

* **panel:** record arrow and numpad hotkeys and explain rejected keys ([#26](https://github.com/Ltfrzky/OpenMusix/issues/26)) ([6dcf042](https://github.com/Ltfrzky/OpenMusix/commit/6dcf04216ca7aaae23ab7126061cbb7d80f506ac))


### Bug Fixes

* **panel:** give settings and nav controls clear screen-reader names ([#25](https://github.com/Ltfrzky/OpenMusix/issues/25)) ([380ba74](https://github.com/Ltfrzky/OpenMusix/commit/380ba740069d7fd887904b8818ab7ced6f967266))
* **panel:** make remaining error messages readable and announced ([#23](https://github.com/Ltfrzky/OpenMusix/issues/23)) ([31fb123](https://github.com/Ltfrzky/OpenMusix/commit/31fb1234a1cf4535d3129b8b58ddc5298a4a01e6))
* **panel:** show real language pack install state in Now Playing ([#24](https://github.com/Ltfrzky/OpenMusix/issues/24)) ([804e80b](https://github.com/Ltfrzky/OpenMusix/commit/804e80bc827cb82baac3defef6117d642f5f1f8a))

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
