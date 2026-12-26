import type { Intent } from "./intents";

/**
 * A tiny bus so inputs other than the keyboard — the Xbox controller (ADR-0041) — can
 * drive the player without knowing about it. The player subscribes while it is on
 * screen; nothing is delivered when it is not.
 */

/** The pad's D-pad and A, which are the film's while it plays and the pause screen's while it is paused. */
export type Hand = "dpad" | "a";
/** Returns `false` to decline an intent (the player's menu is open, or it is the mini
 * player), so the caller falls back to ordinary navigation. */
type Listener = (intent: Intent, hand?: Hand) => boolean | void;
const listeners = new Set<Listener>();

export function onPlayerIntent(l: Listener): () => void {
  listeners.add(l);
  return () => listeners.delete(l);
}

/** Returns whether the player took it, so a caller can fall back otherwise. */
export function sendPlayerIntent(intent: Intent, hand?: Hand): boolean {
  let taken = false;
  listeners.forEach((l) => {
    if (l(intent, hand) !== false) taken = true;
  });
  return taken;
}
