import type { Sticks, Taken } from "@/lib/gamepad";

/** Where the reader is: the first thing seen and the last, of how many. Pages from 0, or characters. */
export interface Spot {
  at: number;
  to: number;
  of: number;
}

/** Whether the last of it was seen. */
export const isDone = (spot: Spot, words: boolean): boolean => spot.of > 0 && spot.to >= (words ? spot.of : spot.of - 1);

/** The place as it is kept (`keep_book_place`): a page from 1, or a character; the end once the last of it was seen. */
export const kept = (spot: Spot, words: boolean): number => (isDone(spot, words) ? spot.of : words ? spot.at : spot.at + 1);

/** What the reader asks of whichever way the book is shown. */
export interface Turner {
  /** The next place to look, or the one before. False when there is none. */
  step: (on: boolean) => boolean;
  /** A few lines, where the book is scrolled. */
  nudge?: (on: boolean) => boolean;
  /** A whole page on or back. False at the end. */
  page: (on: boolean) => boolean;
  /** To a page, or a character. */
  to: (at: number) => void;
  /** Closer or further; 0 is the whole of it again. False where there is no such thing. */
  zoom: (by: -1 | 0 | 1) => boolean;
  /** Whether something is looked at closer than it fits: Back lets go of that first. */
  close: () => boolean;
  /** The pad's sticks, every frame. */
  sticks?: (held: Sticks, dtMs: number) => Taken;
}

/** How a book scrolls when somebody goes on in it: gliding, unless they want nothing to move. The rule in tokens.css does
 * not reach a scroll asked for here. */
export const gliding = (): ScrollBehavior =>
  window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth";
