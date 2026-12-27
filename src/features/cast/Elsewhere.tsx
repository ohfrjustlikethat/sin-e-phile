import { useRef } from "react";
import type { ElsewhereView, PlayerStateView } from "@/lib/ipc";

/** The screen the film is on, from the player's own reports; kept while the next episode is opening, which has none. */
export function useElsewhere(state: PlayerStateView | null): ElsewhereView | null {
  const last = useRef<ElsewhereView | null>(null);
  if (state) last.current = state.elsewhere ?? null;
  return last.current;
}

/**
 * What this screen shows while the film is on another one (Phase 27): where it is, over the frame it left at. The bar
 * under it is the film's as ever.
 */
export function Elsewhere({
  away, title, episode, still, paused, onHere, onPicture,
}: {
  away: ElsewhereView;
  title: string;
  episode: string | null;
  still: string | null;
  paused: boolean;
  onHere: () => void;
  onPicture: () => void;
}) {
  return (
    <div className="absolute inset-0" aria-label={`Playing on ${away.name}`}>
      {still && <img src={still} alt="" className="absolute inset-0 h-full w-full object-contain" />}
      <div className="absolute inset-0 bg-black/80" data-testid="elsewhere-picture" onClick={onPicture} />
      <div className="absolute top-[28%] left-[6%] flex max-w-[62%] flex-col gap-4">
        <p className="label text-ink-muted">{away.loading ? "Starting on" : paused ? "Paused on" : "Playing on"}</p>
        <h1 className="font-serif text-[52px] leading-[1.02] tracking-[-0.015em]">{away.name}</h1>
        <p className="text-[19px] leading-snug text-ink">{[title, episode].filter(Boolean).join(" · ")}</p>
        {away.made && (
          <p className="max-w-[52ch] text-[14px] leading-relaxed text-ink-muted">Converted as you watch, because {away.made}.</p>
        )}
        <div>
          <button
            type="button"
            onClick={onHere}
            className="mt-2 rounded-sm border border-line-strong px-6 py-2.5 text-[12px] tracking-[0.12em] uppercase hover:bg-raised"
          >
            Play here instead
          </button>
        </div>
      </div>
    </div>
  );
}
