/**
 * When the player offers what comes next — SPEC.md Phases 11 and 24, ADR-0043.
 *
 * - An episode with a next one: the next-episode card, as its credits start. Where nothing says where they start, in
 *   the last 30 seconds, and then the next one waits for the end: a guess must not cut the story short. Where
 *   something follows the credits, the card waits until that is over too.
 * - A film, or a last episode: the credits play in full, then the end card (ADR-0043: "credits, then a card"), so
 *   nothing interrupts them.
 */
export type Moment = "none" | "next-episode" | "end-card";

export interface Credits {
  from: number;
  /** Where they end, when something follows them. */
  to: number | null;
}

export interface Where {
  hasNext: boolean;
  position: number | null;
  duration: number | null;
  ended: boolean;
  credits: Credits | null;
  /** "Not now": this episode plays out, and its end is the end. */
  dismissed: boolean;
}

/** The seconds before the end at which the next-episode card appears, where the credits are not known. */
export const NEXT_CARD_SECONDS = 30;
/** How long the card counts down over the credits. */
export const COUNTDOWN_SECONDS = 10;

/** When the card comes, in seconds from the start. */
export function cardFrom(duration: number, credits: Credits | null): number {
  if (!credits) return duration - NEXT_CARD_SECONDS;
  return credits.to === null ? credits.from : Math.max(credits.to, duration - COUNTDOWN_SECONDS);
}

/** When the next episode starts by itself, given where the card came up. */
export function playsAt(duration: number, credits: Credits | null, shownAt: number): number {
  return credits ? Math.min(shownAt + COUNTDOWN_SECONDS, duration) : duration;
}

export function moment(w: Where): Moment {
  if (w.ended) return w.hasNext && !w.dismissed ? "next-episode" : "end-card";
  if (!w.hasNext || w.dismissed || w.position === null || !w.duration) return "none";
  return w.position >= cardFrom(w.duration, w.credits) ? "next-episode" : "none";
}

/** How long before the card the next episode is made ready. */
const READY_BEFORE = 120;
/** The end of a stream is here when what is buffered is this close to it. */
const NEARLY = 3;

/**
 * Whether to make the next episode ready now: soon enough that it starts at once, and never while this one still needs
 * the connection. `local`: this one is a file on this PC.
 */
export function prepareNow(w: Omit<Where, "ended" | "dismissed">, buffered: number | null, local: boolean): boolean {
  if (!w.hasNext || w.position === null || !w.duration) return false;
  const here = local || (buffered !== null && buffered >= w.duration - NEARLY);
  return here && w.position >= cardFrom(w.duration, w.credits) - READY_BEFORE;
}
