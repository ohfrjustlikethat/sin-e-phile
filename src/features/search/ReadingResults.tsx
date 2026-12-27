import { WorkTile } from "@/features/reading/WorkTile";
import type { SearchHit, WorkCard, WorksFound } from "@/lib/ipc";

/** What a search found to read (Phase 26), beside what it found to watch. */

/**
 * Whether what there is to read goes first: something to read was asked for, or is called just what was typed, and no
 * film is.
 */
export function readingFirst(found: WorksFound | null, hits: SearchHit[]): boolean {
  if (!found || found.works.length === 0) return false;
  return hits.length === 0 || (found.meant && hits[0]?.why !== "exact_title");
}

export function ReadingResults({
  works,
  few,
  firstId,
  onOpen,
  onKeyDown,
}: {
  works: WorkCard[];
  /** How many of them; the "To read" chip shows them all. */
  few?: number | undefined;
  /** The id of the first card's button, when these are what the field goes down to. */
  firstId?: string | undefined;
  onOpen: (id: number) => void;
  onKeyDown: (e: React.KeyboardEvent) => void;
}) {
  return (
    <section aria-label="To read">
      <h2 className="label mb-5 border-t border-line-strong pt-3">To read</h2>
      <ol onKeyDown={onKeyDown} className="grid grid-cols-3 gap-x-5 gap-y-8 sm:grid-cols-4 lg:grid-cols-6 xl:grid-cols-8">
        {works.slice(0, few).map((w, i) => (
          <li key={w.id}>
            <WorkTile work={w} size="fill" number={i + 1} buttonId={i === 0 ? firstId : undefined} onOpen={() => onOpen(w.id)} />
          </li>
        ))}
      </ol>
    </section>
  );
}
