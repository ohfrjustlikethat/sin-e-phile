import { clock } from "./intents";

/** Appendix F, I09: a part of the film played over and over. One control, pressed at its start, at its end, and to stop. */
export interface Repeat {
  from: number;
  to: number | null;
}

/** A part shorter than this is a press too soon rather than a part. */
export const SHORTEST_S = 1;

/** What the press at `at` seconds does: its start, its end, or no more of it. */
export function pressed(now: Repeat | null, at: number): Repeat | null {
  if (now === null) return { from: at, to: null };
  if (now.to !== null) return null;
  // Pressed before the start, or right on it: that is where the part starts.
  return at - now.from < SHORTEST_S ? { from: at, to: null } : { from: now.from, to: at };
}

/** How it stands, for the menu's row and the note the shortcut shows. */
export function repeatWords(r: Repeat | null): string {
  if (r === null) return "Off";
  return r.to === null ? `From ${clock(r.from)}` : `${clock(r.from)} to ${clock(r.to)}`;
}
