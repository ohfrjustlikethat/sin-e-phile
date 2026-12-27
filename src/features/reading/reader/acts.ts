import { BUTTON } from "@/lib/gamepad";
import type { BookView, ReaderLook } from "@/lib/ipc";

/** How a book of pictures is shown. */
export type Mode = "single" | "double" | "strip" | "panels";
export const MODES: Mode[] = ["single", "double", "strip", "panels"];
export const MODE_NAMES: Record<Mode, string> = {
  single: "One page",
  double: "Two pages",
  strip: "Continuous strip",
  panels: "Guided View",
};

/**
 * What a reader can be asked (Phase 26), by keyboard and by pad. "On" is the way the book is read; a side of the screen
 * is on or back according to the book, because a manga's next page is to its left.
 */
export type Act =
  /** The next place to look: a panel, the rest of a page larger than the screen, a screen of a strip, or a page. */
  | { kind: "step"; on: boolean }
  /** A few lines of what is scrolled; a step of what is not. */
  | { kind: "nudge"; on: boolean }
  | { kind: "page"; on: boolean }
  | { kind: "side"; right: boolean }
  | { kind: "ends"; last: boolean }
  | { kind: "part"; on: boolean }
  | { kind: "zoom"; by: -1 | 0 | 1 }
  | { kind: "mode"; mode: Mode }
  /** Guided View, on or off. */
  | { kind: "guided" }
  | { kind: "fit" }
  | { kind: "contents" }
  | { kind: "options" }
  | { kind: "keys" }
  | { kind: "bars" }
  | { kind: "fullscreen" }
  | { kind: "back" };

type Pressed = Pick<KeyboardEvent, "key" | "shiftKey" | "ctrlKey" | "altKey" | "metaKey">;

export function readerKey(e: Pressed): Act | null {
  if (e.altKey || e.metaKey) return null;
  if (e.ctrlKey && !["+", "=", "-", "0"].includes(e.key)) return null;
  switch (e.key) {
    case " ":
      return { kind: "step", on: !e.shiftKey };
    case "ArrowDown":
      return { kind: "nudge", on: true };
    case "ArrowUp":
      return { kind: "nudge", on: false };
    case "ArrowRight":
      return { kind: "side", right: true };
    case "ArrowLeft":
      return { kind: "side", right: false };
    case "PageDown":
      return { kind: "page", on: true };
    case "PageUp":
      return { kind: "page", on: false };
    case "Home":
      return { kind: "ends", last: false };
    case "End":
      return { kind: "ends", last: true };
    case "]":
      return { kind: "part", on: true };
    case "[":
      return { kind: "part", on: false };
    case "+":
    case "=":
      return { kind: "zoom", by: 1 };
    case "-":
      return { kind: "zoom", by: -1 };
    case "0":
      return { kind: "zoom", by: 0 };
    case "Enter":
      return { kind: "bars" };
    case "F11":
      return { kind: "fullscreen" };
    case "?":
      return { kind: "keys" };
    case "Escape":
    case "Backspace":
      return { kind: "back" };
  }
  const mode = MODES[Number(e.key) - 1];
  if (/^[1-4]$/.test(e.key) && mode) return { kind: "mode", mode };
  switch (e.key.toLowerCase()) {
    case "g":
      return { kind: "guided" };
    case "w":
      return { kind: "fit" };
    case "t":
    case "c":
      return { kind: "contents" };
    case "o":
      return { kind: "options" };
    case "f":
      return { kind: "fullscreen" };
    default:
      return null;
  }
}

/** ADR-0044's scheme: A steps, the bumpers turn a page, the triggers a chapter, Menu opens what can be changed. */
export function readerPad(button: number): Act | null {
  switch (button) {
    case BUTTON.A:
      return { kind: "step", on: true };
    case BUTTON.B:
      return { kind: "back" };
    case BUTTON.RB:
      return { kind: "page", on: true };
    case BUTTON.LB:
      return { kind: "page", on: false };
    case BUTTON.RT:
      return { kind: "part", on: true };
    case BUTTON.LT:
      return { kind: "part", on: false };
    case BUTTON.X:
      return { kind: "guided" };
    case BUTTON.Y:
      return { kind: "contents" };
    case BUTTON.MENU:
      return { kind: "options" };
    case BUTTON.VIEW:
      return { kind: "fullscreen" };
    case BUTTON.RS:
      return { kind: "zoom", by: 0 };
    case BUTTON.LS:
      return { kind: "bars" };
    default:
      return null;
  }
}

/** The D-pad's: a side, or up and down. */
export const readerMove = (direction: string): Act =>
  direction === "left" || direction === "right"
    ? { kind: "side", right: direction === "right" }
    : { kind: "step", on: direction === "down" };

const key = (k: string, more: Partial<Pressed> = {}): Pressed => ({
  key: k,
  shiftKey: false,
  ctrlKey: false,
  altKey: false,
  metaKey: false,
  ...more,
});

/** The list that `?` shows. Each row carries a key and what it must do, so that the list cannot say what is not so. */
export const READER_SHORTCUTS: { keys: string; pad: string | null; does: string; sample: Pressed; button?: number; act: Act }[] = [
  { keys: "Space", pad: "A or D-pad ↓", does: "On: the next panel, the rest of the page, or the next page", sample: key(" "), button: BUTTON.A, act: { kind: "step", on: true } },
  { keys: "Shift + Space", pad: "D-pad ↑", does: "Back the same way", sample: key(" ", { shiftKey: true }), act: { kind: "step", on: false } },
  { keys: "↓ / ↑", pad: "Left stick", does: "The same, or a few lines of a strip", sample: key("ArrowDown"), act: { kind: "nudge", on: true } },
  { keys: "← / →", pad: "D-pad ← / →", does: "The page on that side", sample: key("ArrowLeft"), act: { kind: "side", right: false } },
  { keys: "Page Down / Page Up", pad: "RB / LB", does: "A whole page on or back", sample: key("PageDown"), button: BUTTON.RB, act: { kind: "page", on: true } },
  { keys: "] / [", pad: "RT / LT", does: "The next chapter or volume, or the one before", sample: key("]"), button: BUTTON.RT, act: { kind: "part", on: true } },
  { keys: "Home / End", pad: null, does: "The first page or the last", sample: key("End"), act: { kind: "ends", last: true } },
  { keys: "+ / − or Ctrl + wheel", pad: "Right stick", does: "Closer or further; words, larger or smaller", sample: key("+"), act: { kind: "zoom", by: 1 } },
  { keys: "0", pad: "Press the right stick", does: "The whole page again", sample: key("0"), button: BUTTON.RS, act: { kind: "zoom", by: 0 } },
  { keys: "G", pad: "X", does: "Guided View, panel by panel, on or off", sample: key("g"), button: BUTTON.X, act: { kind: "guided" } },
  { keys: "1 2 3 4", pad: null, does: "One page, two, a strip, Guided View", sample: key("3"), act: { kind: "mode", mode: "strip" } },
  { keys: "W", pad: null, does: "Fit the page, its width or its height", sample: key("w"), act: { kind: "fit" } },
  { keys: "T", pad: "Y", does: "What is in it, and every page", sample: key("t"), button: BUTTON.Y, act: { kind: "contents" } },
  { keys: "O", pad: "Menu", does: "How it is shown", sample: key("o"), button: BUTTON.MENU, act: { kind: "options" } },
  { keys: "Enter", pad: "Press the left stick", does: "Show or hide the bars", sample: key("Enter"), button: BUTTON.LS, act: { kind: "bars" } },
  { keys: "F or F11", pad: "View", does: "Full screen", sample: key("f"), button: BUTTON.VIEW, act: { kind: "fullscreen" } },
  { keys: "?", pad: null, does: "This list", sample: key("?"), act: { kind: "keys" } },
  { keys: "Esc", pad: "B", does: "Back to the shelf, at this place", sample: key("Escape"), button: BUTTON.B, act: { kind: "back" } },
];

/** How a book is shown now: what somebody chose for this work, else what the book and the screen suggest. */
export interface Shown {
  mode: Mode;
  rightToLeft: boolean;
  fit: "page" | "width" | "height";
  alone: boolean;
}

export function shown(book: Pick<BookView, "strip" | "right_to_left">, look: ReaderLook, twoFit: boolean): Shown {
  const chosen = MODES.find((m) => m === look.mode);
  const fit = look.fit === "width" || look.fit === "height" ? look.fit : "page";
  return {
    mode: chosen ?? (book.strip ? "strip" : twoFit ? "double" : "single"),
    rightToLeft: look.right_to_left ?? book.right_to_left,
    fit,
    alone: look.alone ?? true,
  };
}

/** How long a page of words takes, at the pace most people read stories. */
const CHARS_A_MINUTE = 1_150;

/** "about 12 min left", or nothing for the last few lines. */
export function timeLeft(chars: number): string | null {
  const minutes = Math.round(chars / CHARS_A_MINUTE);
  if (minutes < 1) return null;
  return minutes < 60 ? `about ${minutes} min left` : `about ${Math.floor(minutes / 60)} h ${minutes % 60} min left`;
}
