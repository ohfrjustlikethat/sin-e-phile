import { useEffect, useRef, useState } from "react";
import type { StallView } from "@/lib/ipc";

/** A stop shorter than this is not worth a word: the film was only catching its breath. */
export const STALL_MS = 3000;
/** After the film plays on, the note stays this long: a film that keeps stopping would show and hide it by turns. */
export const LINGER_MS = 8000;

const rate = (bytes: number) =>
  bytes >= 1e6 ? `${(bytes / 1e6).toFixed(1)} MB/s` : `${Math.max(1, Math.round(bytes / 1e3))} KB/s`;

/** Appendix F, I07: why a film stopped to wait for more of itself, as a person would say it. */
export function why({ coming, needed, peers }: StallView): string {
  if (peers === 0) return "Nobody is sharing it at the moment.";
  const who = peers === null ? "It" : peers === 1 ? "One person is sharing it. It" : `${peers} people are sharing it. It`;
  if (coming === null) return "More of it is on the way.";
  if (needed === null) return `${who} is coming at ${rate(coming)}.`;
  if (coming >= needed) return `${who} is coming fast enough again: a moment more.`;
  return `${who} is coming at ${rate(coming)}, and needs ${rate(needed)}.`;
}

/**
 * The stop to speak of, with its latest numbers: one that has lasted `STALL_MS`, or one that comes soon after another,
 * however short. A slow source stops a film for a second at a time, again and again, and no one of them is long.
 * `film` is what plays: what was said of the last one is not said of the next.
 */
export function useStall(stall: StallView | null, film?: string): StallView | null {
  const [shown, setShown] = useState(false);
  const last = useRef<StallView | null>(null);
  if (stall) last.current = stall;
  const stopped = stall !== null;
  const again = last.current?.again ?? false;
  useEffect(() => {
    last.current = null;
    setShown(false);
  }, [film]);
  useEffect(() => {
    if (stopped === again) {
      // It keeps stopping: at once. Or it plays on after its only stop: gone at once.
      setShown(stopped);
      return;
    }
    const t = window.setTimeout(() => setShown(stopped), stopped ? STALL_MS : LINGER_MS);
    return () => window.clearTimeout(t);
  }, [stopped, again]);
  return shown ? (stall ?? (last.current?.again ? last.current : null)) : null;
}
