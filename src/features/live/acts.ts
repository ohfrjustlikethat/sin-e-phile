import { keyIntent, type Intent } from "@/features/player/intents";
import type { Hand } from "@/features/player/intentBus";
import type { LiveStateView } from "@/lib/ipc";

/**
 * What a person can ask of a channel (Phase 25), by keyboard and by pad. The keys and buttons are the film player's
 * wherever they can mean the same; where a channel has no such thing they are what a television's remote has: channel up
 * and down, a number typed, the list, record.
 */
export type LiveAct =
  | { kind: "channel"; up: boolean }
  | { kind: "digit"; digit: number }
  | { kind: "enter" }
  | { kind: "list" }
  | { kind: "record" }
  | { kind: "live" }
  | { kind: "panel" }
  | { kind: "keys" }
  /** The film player's own: pause, seek, volume, full screen, the mini player and the rest. */
  | { kind: "player"; intent: Intent };

/** The film's keys that say something about a file, and nothing about a channel. */
const FILMS: Intent["kind"][] = ["frame", "speed", "skip", "subtitle_next", "subtitle_delay", "audio_delay"];

export function liveKey(e: Pick<KeyboardEvent, "key" | "shiftKey" | "ctrlKey" | "altKey" | "metaKey">): LiveAct | null {
  if (!e.ctrlKey && !e.altKey && !e.metaKey) {
    if (/^[0-9]$/.test(e.key)) return { kind: "digit", digit: Number(e.key) };
    // Windows' own remote sends Page Up and Page Down for its channel buttons.
    if (e.key === "PageUp" || e.key === "PageDown") return { kind: "channel", up: e.key === "PageUp" };
    if (e.key === "End") return { kind: "live" };
    if (e.key === "Enter") return { kind: "enter" };
    // Beside a film it moves the subtitles; here it is the guide.
    if (e.key === "g" || e.key === "G") return { kind: "list" };
  }
  const intent = keyIntent(e);
  if (!intent) return null;
  // C is where the subtitles are chosen, as it is for a film.
  return intent.kind === "subtitles_menu" ? { kind: "panel" } : fromIntent(intent);
}

/** The pad's buttons, as the film player's mapping (and whatever was moved in Settings) gives them. */
export function livePad(intent: Intent, hand?: Hand): LiveAct | null {
  if (hand === "dpad" && intent.kind === "volume") return { kind: "channel", up: intent.delta > 0 };
  if (intent.kind === "subtitles_menu") return { kind: "list" };
  if (intent.kind === "audio_menu") return { kind: "record" };
  return fromIntent(intent);
}

function fromIntent(intent: Intent): LiveAct | null {
  switch (intent.kind) {
    case "episode":
      return { kind: "channel", up: intent.next };
    case "repeat":
      return { kind: "record" };
    case "player_menu":
    case "audio_menu":
      return { kind: "panel" };
    case "shortcuts":
      return { kind: "keys" };
    default:
      return FILMS.includes(intent.kind) ? null : { kind: "player", intent };
  }
}

const key = (key: string, mods: { shiftKey?: boolean; ctrlKey?: boolean } = {}) => ({
  key,
  shiftKey: false,
  ctrlKey: false,
  altKey: false,
  metaKey: false,
  ...mods,
});

/** The list that `?` shows. Each row carries a key and what it must do, so that the list cannot say what is not so. */
export const LIVE_SHORTCUTS: { keys: string; pad: string | null; does: string; sample: ReturnType<typeof key>; act: LiveAct }[] = [
  { keys: "Page Up / Page Down", pad: "D-pad ↑ / ↓", does: "Channel up or down", sample: key("PageUp"), act: { kind: "channel", up: true } },
  { keys: "N / P", pad: "RB / LB", does: "Channel up or down", sample: key("p"), act: { kind: "channel", up: false } },
  { keys: "0 to 9", pad: null, does: "A channel by its number (Enter goes to it at once)", sample: key("7"), act: { kind: "digit", digit: 7 } },
  { keys: "Space or K", pad: "A", does: "Pause, and go on from there", sample: key(" "), act: { kind: "player", intent: { kind: "toggle_pause" } } },
  { keys: "← / →", pad: "D-pad ← / →", does: "Back or forward in what is kept, 5 s (10 s on the pad)", sample: key("ArrowLeft"), act: { kind: "player", intent: { kind: "seek", seconds: -5 } } },
  { keys: "J / L", pad: "LT / RT", does: "Back or forward 10 s (30 s on the pad)", sample: key("j"), act: { kind: "player", intent: { kind: "seek", seconds: -10 } } },
  { keys: "End", pad: null, does: "Back to live", sample: key("End"), act: { kind: "live" } },
  { keys: "R", pad: "X", does: "Record what is on, or stop recording it", sample: key("r"), act: { kind: "record" } },
  { keys: "O or C", pad: "Menu", does: "Picture, sound, subtitles and the sleep timer", sample: key("c"), act: { kind: "panel" } },
  { keys: "G", pad: "Y", does: "The channels, over the picture", sample: key("g"), act: { kind: "list" } },
  { keys: "↑ / ↓", pad: null, does: "Volume", sample: key("ArrowUp"), act: { kind: "player", intent: { kind: "volume", delta: 5 } } },
  { keys: "M", pad: null, does: "Mute", sample: key("m"), act: { kind: "player", intent: { kind: "mute" } } },
  { keys: "F", pad: "View", does: "Full screen", sample: key("f"), act: { kind: "player", intent: { kind: "fullscreen" } } },
  { keys: "S", pad: null, does: "Save the picture to Pictures", sample: key("s"), act: { kind: "player", intent: { kind: "screenshot", subtitles: true } } },
  { keys: "I", pad: null, does: "Statistics", sample: key("i"), act: { kind: "player", intent: { kind: "stats" } } },
  { keys: "Ctrl + M", pad: null, does: "Keep watching in a corner while you browse", sample: key("m", { ctrlKey: true }), act: { kind: "player", intent: { kind: "mini" } } },
  { keys: "Ctrl + P", pad: null, does: "Picture in picture, over other windows", sample: key("p", { ctrlKey: true }), act: { kind: "player", intent: { kind: "pip" } } },
  { keys: "?", pad: null, does: "This list", sample: key("?"), act: { kind: "keys" } },
  { keys: "Esc", pad: "B", does: "Back", sample: key("Escape"), act: { kind: "player", intent: { kind: "back" } } },
];

/** The channel's state with its three places as numbers (a Rust f64 is `number | null` here: NaN has no JSON). */
export type LiveNow = Omit<LiveStateView, "from" | "to" | "at"> & { from: number; to: number; at: number };
export const numbers = (s: LiveStateView): LiveNow => ({ ...s, from: s.from ?? 0, to: s.to ?? 0, at: s.at ?? 0 });

/** Within this many seconds of the present, it is live. */
export const LIVE_S = 20;

/** The bar's two ends, and where the picture is, in seconds since 1970. */
export interface Bar {
  from: number;
  until: number;
  at: number;
  /** What can be gone to, from and to. The end is the present. */
  kept: [number, number];
  live: boolean;
}

/**
 * The bar of a channel is its programme's, from its start to its end, as a television's is; with no guide it is what is
 * kept, half an hour at least, so that it does not race along in the first minutes. The player's own seconds are turned
 * into the clock's by the end of what it has, which is the present.
 */
export function bar(
  s: { from: number; to: number; at: number },
  now: number,
  programme: { start: number; stop: number } | null,
): Bar {
  const at = now - (s.to - s.at);
  const kept: [number, number] = [now - (s.to - s.from), now];
  const ends = programme ?? { start: Math.min(kept[0], now - 1800), stop: now };
  return { from: ends.start, until: ends.stop, at, kept, live: s.to - s.at < LIVE_S };
}

/** The player's second for a moment on the bar, within what is kept; null at the present. */
export function toSeek(s: { from: number; to: number }, now: number, wall: number): number | null {
  const at = s.to - (now - wall);
  return at >= s.to - 3 ? null : Math.max(s.from, at);
}

/** "2 min behind", "1 h 05 behind". */
export function behind(seconds: number): string {
  const m = Math.floor(seconds / 60);
  if (m < 1) return `${Math.round(seconds)} s behind`;
  return m < 60 ? `${m} min behind` : `${Math.floor(m / 60)} h ${String(m % 60).padStart(2, "0")} behind`;
}
