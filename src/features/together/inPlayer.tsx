import { useEffect, useRef } from "react";
import { list } from "./room";

/** How long the page and the film may differ before the page goes by the film: longer than a press takes to arrive. */
export const SETTLE_MS = 500;

/**
 * A friend pauses and plays the film here too (Phase 27), and the pause screen is the page's own: it comes up and goes
 * by what the film really does. A difference is waited out first, because every press of one's own is one for a moment.
 */
export function useRoomPause({ on, real, shown, waits, pause, resume }: {
  /** In a room, with a film open here. */
  on: boolean;
  /** The film is paused, as the player last said. */
  real: boolean;
  /** The page shows it as paused. */
  shown: boolean;
  /** Everybody waits for somebody whose film is loading. */
  waits: boolean;
  pause: () => void;
  resume: () => void;
}) {
  const now = useRef({ pause, resume });
  now.current = { pause, resume };
  const differs = on && real !== shown && !(real && waits);
  useEffect(() => {
    if (!differs) return;
    const t = window.setTimeout(() => (real ? now.current.pause() : now.current.resume()), SETTLE_MS);
    return () => window.clearTimeout(t);
  }, [differs, real]);
}

/** Over the picture while everybody waits, in the corner the other notes use. */
export function WaitNote({ names }: { names: string[] }) {
  return (
    <div
      data-cutout
      role="status"
      aria-label="Waiting for a friend"
      className="absolute bottom-[var(--above-bar,96px)] left-3 w-[min(420px,44%)] rounded-sm bg-surface px-5 py-4"
    >
      <p className="text-[17px] text-ink">Waiting for {list(names)}</p>
      <p className="mt-1 text-[13px] text-ink-muted">Their film is loading. It goes on by itself when it has.</p>
    </div>
  );
}
