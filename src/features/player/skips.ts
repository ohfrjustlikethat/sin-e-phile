import type { PartView, SkipView } from "@/lib/ipc";

/**
 * Skipping an opening, a recap, or credits with something after them — SPEC.md Phase 24.
 *
 * The backend says where each is and what this person wants done about it (`player_parts`). This follows the film
 * through them: when to offer the button, and whether an offer was taken or let pass, which is what is learnt from.
 */

/** One part of the film, in seconds from its start. */
export interface Part {
  kind: string;
  from: number;
  /** Where to go to skip it; null when it runs to the end. */
  to: number | null;
  skip: SkipView;
}

export function known(parts: PartView[]): Part[] {
  return parts.flatMap((p) => (p.from === null ? [] : [{ ...p, from: p.from }]));
}

/** What the button calls each. */
const NAMES: Record<string, string> = { opening: "intro", recap: "recap", credits: "credits" };

export function partName(kind: string): string {
  return NAMES[kind] ?? kind;
}

/** Less than this left of a part, in seconds, is not worth a button. */
const WORTH = 2;
/** Reports come four times a second, so a bigger step than this is a jump someone made. */
const JUMP = 2.5;
/** Someone who comes in later than this was already past the start of it, and let nothing pass. */
const FROM_THE_START = 3;

/** A part that says where to go: credits that run to the end do not, and the next-episode card has those. */
export function partAt(parts: Part[], position: number): Part | null {
  return parts.find((p) => p.to !== null && position >= p.from - 0.1 && position < p.to - WORTH) ?? null;
}

export interface Following {
  inside: Part | null;
  /** They came in at its start, so letting it play is an answer. */
  whole: boolean;
  at: number;
}

export const NOWHERE: Following = { inside: null, whole: false, at: 0 };

export type Step = { entered: Part } | { left: Part; how: "taken" | "passed" | "back" } | null;

const same = (a: Part, b: Part) => a.kind === b.kind && a.from === b.from;

/** The film is at `position` now. */
export function follow(was: Following, parts: Part[], position: number): { now: Following; step: Step } {
  const inside = partAt(parts, position);
  const jumped = Math.abs(position - was.at) > JUMP;
  if (was.inside && inside && same(was.inside, inside)) {
    // Its end may have been found better since.
    return { now: { ...was, inside, at: position }, step: null };
  }
  if (was.inside && !inside) {
    const how = position < was.inside.from ? "back" : jumped ? "taken" : "passed";
    return { now: { inside: null, whole: false, at: position }, step: { left: was.inside, how } };
  }
  if (inside) {
    const whole = position - inside.from < FROM_THE_START;
    return { now: { inside, whole, at: position }, step: { entered: inside } };
  }
  return { now: { ...was, at: position }, step: null };
}

/** One part of one film, for remembering what was done about it. */
export function partKey(p: Part): string {
  return `${p.kind}@${p.from}`;
}
