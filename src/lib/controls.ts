import { create } from "zustand";
import type { Intent } from "@/features/player/intents";

/**
 * Appendix F, I62: the player's keys and the pad's player buttons, remapped, in Settings, Controller.
 *
 * The letter keys the player owns can each be given another key; Space, the arrows, Esc and ? stay as they are, as
 * the ways every player is driven. On the pad, the six function buttons (X, Y, the bumpers and the triggers) can
 * trade what they do; A, B, Menu and View stay, because choosing, going back, the menus and full screen must always
 * be where ADR-0041 and ADR-0043 put them. Giving a key or button something another one does swaps the two, so
 * nothing is ever left without a way to reach it.
 *
 * A per-machine convenience, like the rest of Settings, Controller (ADR-0042): in the WebView's own storage, every
 * read and write guarded, the defaults always a working state.
 */

export type KeyAction =
  | "pause"
  | "back10"
  | "forward10"
  | "mute"
  | "fullscreen"
  | "frame_back"
  | "frame_forward"
  | "slower"
  | "faster"
  | "subtitles"
  | "subs_earlier"
  | "subs_later"
  | "next_subtitles"
  | "repeat"
  | "screens"
  | "together"
  | "next_episode"
  | "previous_episode"
  | "stats"
  | "screenshot";

export const KEY_ACTIONS: { id: KeyAction; does: string; key: string; intent: Intent }[] = [
  { id: "pause", does: "Play or pause (Space too)", key: "k", intent: { kind: "toggle_pause" } },
  { id: "back10", does: "Back 10 s", key: "j", intent: { kind: "seek", seconds: -10 } },
  { id: "forward10", does: "Forward 10 s", key: "l", intent: { kind: "seek", seconds: 10 } },
  { id: "mute", does: "Mute", key: "m", intent: { kind: "mute" } },
  { id: "fullscreen", does: "Full screen", key: "f", intent: { kind: "fullscreen" } },
  { id: "frame_back", does: "One frame back", key: ",", intent: { kind: "frame", forward: false } },
  { id: "frame_forward", does: "One frame forward", key: ".", intent: { kind: "frame", forward: true } },
  { id: "slower", does: "Slower", key: "[", intent: { kind: "speed", faster: false } },
  { id: "faster", does: "Faster", key: "]", intent: { kind: "speed", faster: true } },
  { id: "subtitles", does: "Subtitles", key: "c", intent: { kind: "subtitles_menu" } },
  { id: "subs_earlier", does: "Subtitles earlier", key: "g", intent: { kind: "subtitle_delay", ms: -100 } },
  { id: "subs_later", does: "Subtitles later", key: "h", intent: { kind: "subtitle_delay", ms: 100 } },
  { id: "next_subtitles", does: "Try the next subtitles", key: "t", intent: { kind: "subtitle_next" } },
  { id: "repeat", does: "Repeat a part", key: "r", intent: { kind: "repeat" } },
  { id: "screens", does: "Play on another screen", key: "d", intent: { kind: "screens" } },
  { id: "together", does: "Watch together", key: "w", intent: { kind: "together" } },
  { id: "next_episode", does: "Next episode", key: "n", intent: { kind: "episode", next: true } },
  { id: "previous_episode", does: "Previous episode", key: "p", intent: { kind: "episode", next: false } },
  { id: "stats", does: "Statistics", key: "i", intent: { kind: "stats" } },
  { id: "screenshot", does: "Save the frame (with Shift, without subtitles)", key: "s", intent: { kind: "screenshot", subtitles: true } },
];

/** Keys that stay as they are: every player is driven by them. */
export const FIXED_KEYS = [" ", "ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Escape", "?"];

export type PadFunction = "subtitles" | "sound" | "back30" | "forward30" | "previous_episode" | "next_episode";

/** W3C standard layout: X 2, Y 3, LB 4, RB 5, LT 6, RT 7. */
export const PAD_BUTTONS: { button: number; name: string }[] = [
  { button: 3, name: "Y" },
  { button: 2, name: "X" },
  { button: 4, name: "LB" },
  { button: 5, name: "RB" },
  { button: 6, name: "LT" },
  { button: 7, name: "RT" },
];

export const PAD_FUNCTIONS: { id: PadFunction; does: string; intent: Intent; button: number }[] = [
  { id: "subtitles", does: "Subtitles", intent: { kind: "subtitles_menu" }, button: 3 },
  { id: "sound", does: "Sound", intent: { kind: "audio_menu" }, button: 2 },
  { id: "previous_episode", does: "Previous episode", intent: { kind: "episode", next: false }, button: 4 },
  { id: "next_episode", does: "Next episode", intent: { kind: "episode", next: true }, button: 5 },
  { id: "back30", does: "Back 30 s", intent: { kind: "seek", seconds: -30 }, button: 6 },
  { id: "forward30", does: "Forward 30 s", intent: { kind: "seek", seconds: 30 }, button: 7 },
];

export interface Controls {
  /** Only the keys changed from their defaults. */
  keys: Partial<Record<KeyAction, string>>;
  /** Only the buttons changed from their defaults. */
  pad: Partial<Record<number, PadFunction>>;
}

export const NO_CHANGES: Controls = { keys: {}, pad: {} };

/** A key as it is compared: letters without case (Shift is the screenshot's own variant), others as they are. */
export function normal(key: string): string {
  return key.length === 1 ? key.toLowerCase() : key;
}

/** Every action's key now. */
export function keysOf(c: Controls): Record<KeyAction, string> {
  return Object.fromEntries(KEY_ACTIONS.map((a) => [a.id, c.keys[a.id] ?? a.key])) as Record<KeyAction, string>;
}

/** What each of the six buttons does now. */
export function padOf(c: Controls): Record<number, PadFunction> {
  return Object.fromEntries(
    PAD_FUNCTIONS.map((f) => [f.button, c.pad[f.button] ?? f.id]),
  ) as Record<number, PadFunction>;
}

/** Whether `key` may be given to an action: one character, not one of the fixed keys. */
export function assignable(key: string): boolean {
  return key.length === 1 && !FIXED_KEYS.includes(key);
}

/** Give `action` the key `key`; an action that had it takes `action`'s old key. */
export function assignKey(c: Controls, action: KeyAction, key: string): Controls {
  if (!assignable(key)) return c;
  const now = keysOf(c);
  const wanted = normal(key);
  const old = now[action];
  const other = KEY_ACTIONS.find((a) => a.id !== action && now[a.id] === wanted);
  const next: Record<KeyAction, string> = { ...now, [action]: wanted };
  if (other) next[other.id] = old;
  return { ...c, keys: onlyChanged(next) };
}

/** Give `button` the function `fn`; the button that had it takes `button`'s old function. */
export function assignPad(c: Controls, button: number, fn: PadFunction): Controls {
  const now = padOf(c);
  const old = now[button];
  if (old === undefined) return c;
  const other = PAD_BUTTONS.find((b) => b.button !== button && now[b.button] === fn);
  const next = { ...now, [button]: fn };
  if (other && old) next[other.button] = old;
  const pad: Partial<Record<number, PadFunction>> = {};
  for (const f of PAD_FUNCTIONS) if (next[f.button] !== f.id) pad[f.button] = next[f.button];
  return { ...c, pad };
}

function onlyChanged(keys: Record<KeyAction, string>): Partial<Record<KeyAction, string>> {
  const out: Partial<Record<KeyAction, string>> = {};
  for (const a of KEY_ACTIONS) if (keys[a.id] !== a.key) out[a.id] = keys[a.id];
  return out;
}

/**
 * The player's intent for a key under these controls: an intent when the key is an action's, `null` when it is a
 * default key whose action has moved to another, and `undefined` when the key is not one of these (the player's
 * own mapping decides: Space, the arrows, Esc, ?).
 */
export function remappedKey(c: Controls, e: Pick<KeyboardEvent, "key" | "shiftKey">): Intent | null | undefined {
  if (!assignable(e.key)) return undefined;
  const pressed = normal(e.key);
  const now = keysOf(c);
  const action = KEY_ACTIONS.find((a) => now[a.id] === pressed);
  if (action) {
    if (action.id === "screenshot") return { kind: "screenshot", subtitles: !e.shiftKey };
    return action.intent;
  }
  return KEY_ACTIONS.some((a) => a.key === pressed) ? null : undefined;
}

/** The player's intent for one of the six buttons under these controls; `undefined` for any other button. */
export function remappedButton(c: Controls, button: number): Intent | undefined {
  const fn = padOf(c)[button];
  return fn ? PAD_FUNCTIONS.find((f) => f.id === fn)?.intent : undefined;
}

const STORE = "sinephile.controls";

function load(): Controls {
  try {
    const raw = window.localStorage.getItem(STORE);
    if (!raw) return NO_CHANGES;
    const parsed = JSON.parse(raw) as Partial<Controls>;
    return { keys: parsed.keys ?? {}, pad: parsed.pad ?? {} };
  } catch {
    return NO_CHANGES;
  }
}

interface Store {
  controls: Controls;
  set: (c: Controls) => void;
}

export const useControls = create<Store>((set) => ({
  controls: load(),
  set: (controls) => {
    set({ controls });
    try {
      window.localStorage.setItem(STORE, JSON.stringify(controls));
    } catch {
      /* storage unavailable: the change still holds for this run */
    }
  },
}));

/** A key as a person reads it: letters in capitals. */
export function keyLabel(key: string): string {
  return key.length === 1 ? key.toUpperCase() : key;
}

/** What was changed, in words, for the player's shortcuts list: "Mute: Q", "Y: Sound". */
export function changes(c: Controls): string[] {
  const keys = KEY_ACTIONS.filter((a) => c.keys[a.id]).map((a) => `${a.does}: ${keyLabel(c.keys[a.id]!)}`);
  const pad = PAD_BUTTONS.filter((b) => c.pad[b.button]).map(
    (b) => `${b.name}: ${PAD_FUNCTIONS.find((f) => f.id === c.pad[b.button])?.does ?? ""}`,
  );
  return [...keys, ...pad];
}
