// Mirrors of the Rust JSON shapes (camelCase). Keep in sync with src-tauri/src/{model,settings,hub,lyrics}.rs.
export type Mode = "focus" | "widget";
export type Source = "system" | "spotify";
export type TextEffect = "none" | "outline" | "shadow";
export type Align = "left" | "center" | "right";
export type Karaoke = "off" | "words" | "estimated";
export type Background = "transparent" | "panel";
export type RomanLang = "zh" | "ja" | "ko";
export type RomanDisplay = "below" | "replace";

export interface Romanize {
  enabled: boolean;
  display: RomanDisplay;
}

export interface Track {
  title: string;
  artist: string;
  album: string | null;
  durationMs: number | null;
  artUrl: string | null;
}

export interface NowPlaying {
  track: Track;
  positionMs: number;
  sampledAt: number;
  isPlaying: boolean;
  source: Source;
}

export interface LyricWord {
  timeMs: number;
  text: string;
}

export interface LyricLine {
  words?: LyricWord[];
  timeMs: number;
  text: string;
}

export type LyricsResult =
  | { kind: "synced"; value: LyricLine[] }
  | { kind: "plainOnly"; value: string }
  | { kind: "instrumental" }
  | { kind: "notFound" };

export type LyricsStatus = { status: "loading" } | { status: "error" } | { status: "ready"; result: LyricsResult };

export interface Style {
  preset: string;
  fontFamily: string;
  fontSizePx: number;
  textColor: string;
  highlightColor: string;
  dimColor: string;
  effect: TextEffect;
  align: Align;
  lineCount: number;
  showArt: boolean;
  background: Background;
  karaoke: Karaoke;
  customCss: string;
}

export interface Styles {
  focus: Style;
  widget: Style;
}

export interface Snapshot {
  nowPlaying: NowPlaying | null;
  lyrics: LyricsStatus;
  trackKey: string | null;
  mode: Mode;
  styles: Styles;
  globalOffsetMs: number;
  trackOffsetMs: number;
  lyricsHidden: boolean;
  showPlainLyrics: boolean;
  hideWhenIdle: boolean;
  romanize: Romanize;
  /** Romanized text parallel to the lyric lines; null when off or not computed. */
  roman: (string | null)[] | null;
  romanMissing: RomanLang[];
}

export interface Settings {
  apiToken: string;
  port: number;
  hotkey: string;
  nudgeEarlierHotkey: string;
  nudgeLaterHotkey: string;
  hideLyricsHotkey: string;
  mode: Mode;
  globalOffsetMs: number;
  trackOffsetsMs: Record<string, number>;
  hiddenTracks: string[];
  styles: Styles;
  showPlainLyrics: boolean;
  hideWhenIdle: boolean;
  startWithWindows: boolean;
  minimizeToTray: boolean;
  floatingWindow: boolean;
  spotifyClientId: string | null;
  romanize: Romanize;
}

export type ServerStatus =
  | { state: "running"; port: number }
  | { state: "portInUse"; port: number }
  | { state: "failed"; port: number; message: string };

export type PackState =
  | { state: "notInstalled" }
  | { state: "installing"; pct: number }
  | { state: "installed" }
  | { state: "builtIn" }
  | { state: "updateAvailable" }
  | { state: "broken" };

export type PackInfo = { id: RomanLang; label: string; size: number } & PackState;
