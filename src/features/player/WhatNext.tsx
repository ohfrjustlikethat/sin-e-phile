import { forwardRef, useState } from "react";
import type { EpisodeView, TitleView } from "@/lib/ipc";
import { StarRating, starWords } from "@/design-system";
import { useTitleRating } from "@/features/ratings/useRating";

/**
 * What comes next — SPEC.md Phase 11, ADR-0043.
 *
 * `NextEpisodeCard`: bottom right over the video (cut out of it like the controls), the
 * next episode and how long until it plays by itself. A plays it now, B dismisses. After three
 * episodes nobody touched it asks instead (Appendix F, I03).
 *
 * `EndCard`: after a film's credits, a calm card: what you watched, your rating, and what
 * to watch next.
 */

interface CardProps {
  next: EpisodeView;
  /** Seconds until it plays by itself; null when it waits to be asked. */
  left: number | null;
  /** Nobody has touched anything for a while: it asks. */
  still: boolean;
  onPlay: () => void;
  onDismiss: () => void;
}

/** "S2 E5", as far as it is known. */
const place = (e: EpisodeView) =>
  [e.season != null ? `S${e.season}` : null, e.episode != null ? `E${e.episode}` : null].filter(Boolean).join(" ");

export const NextEpisodeCard = forwardRef<HTMLDivElement, CardProps>(function NextEpisodeCard(
  { next, left, still, onPlay, onDismiss },
  ref,
) {
  const label = place(next);
  return (
    <div
      ref={ref}
      data-cutout
      role="dialog"
      aria-label={still ? "Still watching?" : "Next episode"}
      className="absolute right-3 bottom-[var(--above-bar,96px)] w-[360px] rounded-sm bg-surface px-5 py-4"
    >
      {still && <p className="mb-2.5 font-display text-[20px] font-semibold text-ink">Still watching?</p>}
      <p className="label text-ink-faint">Next episode{label && ` · ${label}`}</p>
      <p className="mt-1.5 truncate text-[17px] text-ink">{next.title}</p>
      <div className="mt-3 flex items-center gap-3">
        <button
          type="button"
          onClick={onPlay}
          className="rounded-sm bg-oxblood px-4 py-2 text-[12px] tracking-[0.12em] text-ink uppercase hover:bg-oxblood-hover"
        >
          {left !== null ? `Play in ${left}` : still ? "Keep watching" : "Play"}
        </button>
        <button type="button" onClick={onDismiss} className="px-3 py-2 text-[13px] text-ink-muted hover:text-ink">
          {still ? "Stop here" : "Not now"}
        </button>
      </div>
    </div>
  );
});

interface EndProps {
  mediaItemId: number;
  title: string;
  moreLikeThis: TitleView[];
  /** Which episode of `title` it was, in words; none for a film. */
  episode?: string | null;
  /** The next episode, which nothing set up here can play, and why. */
  missing?: { next: EpisodeView; why: string } | null;
  onAgain?: () => Promise<void>;
  onOpen: (id: number) => void;
  onLeave: () => void;
}

export function EndCard({ mediaItemId, title, moreLikeThis, episode, missing, onAgain, onOpen, onLeave }: EndProps) {
  // Half stars, as everywhere (ADR-0056).
  const { halves, set } = useTitleRating(mediaItemId);
  const [looking, setLooking] = useState(false);
  return (
    <div className="absolute inset-0 grid place-items-center bg-black" role="dialog" aria-label="Finished">
      <div className="w-[min(620px,86%)]">
        <p className="label text-ink-faint">You watched</p>
        <h1 className="mt-2 font-serif text-[52px] leading-[1.02] text-ink">{title}</h1>
        {episode && <p className="mt-2 text-[15px] text-ink-muted">{episode}</p>}
        <div className="mt-7">
          <p className="label mb-2 text-ink-faint">Your rating</p>
          <div className="flex items-center gap-4">
            <StarRating value={halves} onChange={set} />
            <span className="label">{halves ? starWords(halves) : "Rate"}</span>
          </div>
        </div>
        {missing && (
          <section aria-label="Next episode" className="mt-9">
            <p className="label mb-2 text-ink-faint">
              Next episode{place(missing.next) && ` · ${place(missing.next)}`}
            </p>
            <p className="text-[17px] text-ink">{missing.next.title}</p>
            <p className="mt-1 text-[14px] text-ink-muted">Not on this PC, and {missing.why}.</p>
            <button
              type="button"
              disabled={looking}
              onClick={() => {
                setLooking(true);
                void onAgain?.().finally(() => setLooking(false));
              }}
              className="mt-3 text-[13px] text-ink underline underline-offset-4"
            >
              {looking ? "Looking…" : "Look again"}
            </button>
          </section>
        )}
        {moreLikeThis.length > 0 && (
          <section aria-label="Watch next" className="mt-9">
            <p className="label mb-2 text-ink-faint">Watch next</p>
            <ul>
              {moreLikeThis.slice(0, 4).map((t) => (
                <li key={t.id}>
                  <button
                    type="button"
                    onClick={() => onOpen(t.id)}
                    className="flex w-full items-baseline gap-3 border-t border-line-subtle py-2.5 text-left hover:bg-raised"
                  >
                    <span className="flex-1 text-[15px] text-ink">{t.title}</span>
                    <span className="tabular-nums text-[12px] text-ink-faint">{t.year ?? ""}</span>
                  </button>
                </li>
              ))}
            </ul>
          </section>
        )}
        <button type="button" onClick={onLeave} className="label mt-8 hover:text-ink">
          ← Back to the {episode ? "show" : "film"}
        </button>
      </div>
    </div>
  );
}
