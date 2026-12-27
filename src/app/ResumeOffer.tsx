import { useState } from "react";
import { Button } from "@/design-system";
import { forgetFilm, type Film } from "@/lib/continuity";
import { useUi } from "@/lib/store";

/**
 * The film that was playing when the app last closed (ADR-0044, E12), offered once at the top of the page: Resume opens
 * it and plays from its place; Not now lets it go (it is still in Continue watching). Playing anything answers it too.
 */
export function ResumeOffer({ film }: { film: Film | null }) {
  const [shown, setShown] = useState(film !== null);
  const playing = useUi((s) => s.playing !== null);
  if (playing && shown) setShown(false);
  if (!film || !shown) return null;
  const done = () => {
    forgetFilm();
    setShown(false);
  };
  return (
    <section
      aria-label="Pick up where you left off"
      className="mx-16 mt-6 flex flex-wrap items-center gap-4 rounded-sm border border-line bg-surface px-5 py-4"
    >
      <p className="mr-auto text-[14px] text-ink-muted">
        You were watching <span className="text-ink">{film.title}</span> when the app closed.
      </p>
      <Button
        variant="primary"
        size="sm"
        onClick={() => {
          done();
          useUi.getState().openAndPlay(film.mediaItemId);
        }}
      >
        Resume
      </Button>
      <Button variant="ghost" size="sm" onClick={done}>
        Not now
      </Button>
    </section>
  );
}
