import { useEffect, useRef } from "react";
import { Button, StarRating } from "@/design-system";
import type { BookView } from "@/lib/ipc";
import { useTitleRating } from "@/features/ratings/useRating";
import { useUi } from "@/lib/store";
import { useLikeIt } from "../data";
import { WorkTile } from "../WorkTile";

/**
 * After the last page: the next part, a press away; or, when that was the last there is, how it was, and what else is
 * like it.
 */
export function After({
  book,
  asked,
  onNext,
  onLeave,
  focused,
}: {
  book: BookView;
  /** The person's own sources were asked for what comes after. */
  asked: boolean;
  onNext: () => void;
  onLeave: () => void;
  focused: boolean;
}) {
  const box = useRef<HTMLDivElement>(null);
  const { halves, set } = useTitleRating(book.work);
  const next = book.after;
  useEffect(() => {
    if (focused) box.current?.querySelector<HTMLElement>("[data-first]")?.focus();
  }, [focused]);
  const like = (useLikeIt(book.work, !next).data?.to_read ?? []).slice(0, 4);
  return (
    <div ref={box} role="group" aria-label="After the last page" data-reader-chrome className="mx-auto flex max-w-[760px] flex-col items-center px-8 py-16 text-center">
      <p className="label">The end of {book.name}</p>
      <h2 className="mt-4 font-serif text-[46px] leading-[1.02] tracking-[-0.015em] text-ink">
        {next ? next.name : book.title}
      </h2>
      {next ? (
        <>
          {next.cover && (
            <img src={next.cover} alt="" className="mt-8 h-[260px] rounded-sm border border-line-subtle object-contain" />
          )}
          <div className="mt-9 flex gap-3">
            <Button data-first variant="primary" size="lg" onClick={onNext}>
              Go on reading
            </Button>
            <Button size="lg" onClick={onLeave}>
              Leave it there
            </Button>
          </div>
        </>
      ) : (
        <>
          <p className="mt-4 text-[14px] text-ink-muted">{asked ? "That is all there is of it for now." : "That is all of it that is on this PC."}</p>
          <div className="mt-7 flex items-center gap-4">
            <StarRating value={halves} onChange={set} />
          </div>
          <div className="mt-9">
            <Button data-first variant="primary" size="lg" onClick={onLeave}>
              Back to {book.title}
            </Button>
          </div>
          {like.length > 0 && (
            <section aria-label="To read next" className="mt-14 w-full text-left">
              <h3 className="label mb-4 border-t border-line-strong pt-3">To read next</h3>
              <ul className="grid grid-cols-4 gap-4">
                {like.map((w) => (
                  <li key={w.id}>
                    <WorkTile work={w} size="fill" onOpen={() => useUi.getState().openDetail(w.id)} />
                  </li>
                ))}
              </ul>
            </section>
          )}
        </>
      )}
    </div>
  );
}
