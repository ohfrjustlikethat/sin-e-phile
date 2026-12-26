import { useEffect, useState } from "react";
import type { StallView } from "@/lib/ipc";

/** A stop shorter than this is not worth a word: the film was only catching its breath. */
export const STALL_MS = 3000;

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

/** The stop to speak of: one that has lasted `STALL_MS`, with its latest numbers. */
export function useStall(stall: StallView | null): StallView | null {
  const [lasting, setLasting] = useState(false);
  const stopped = stall !== null;
  useEffect(() => {
    if (!stopped) {
      setLasting(false);
      return;
    }
    const t = window.setTimeout(() => setLasting(true), STALL_MS);
    return () => window.clearTimeout(t);
  }, [stopped]);
  return lasting ? stall : null;
}
