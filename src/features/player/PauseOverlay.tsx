import { useCallback, useEffect, useLayoutEffect, useRef, useState, type RefObject } from "react";
import { commands, type OnScreenView, type PauseDetails, type PersonView, type TitleView } from "@/lib/ipc";
import { clock } from "./intents";

/**
 * The pause overlay — SPEC.md Phase 11's signature feature, laid out as ADR-0043 chose:
 * the dimmed frame on the left with the title and Resume, a panel from the right with the
 * cast, who made it, its rating and more like this. A cast member opens their filmography
 * in the panel; a title leaves the player for its page.
 *
 * Everything shown was fetched when playback started (`details`), so pausing only paints. The one thing that comes
 * after is who is on screen (Phase 23, Tier 2), at the top of the panel; the whole cast is below it either way.
 */

const CREW_LABEL: Record<string, string> = {
  director: "Directed by",
  creator: "Created by",
  writer: "Written by",
  composer: "Music by",
  cinematographer: "Photographed by",
  editor: "Edited by",
};

interface Props {
  /** The film's title, or for an episode its show's (Phase 16). */
  title: string;
  /** For an episode: "Season 1 · Episode 2 — Traces to Nowhere". */
  episode?: string | null;
  /** For an episode: "Next: S1 E3". */
  next?: string | null;
  still: string | null;
  position: number | null;
  duration: number | null;
  chapter: string | null;
  details: PauseDetails | undefined;
  /** Phase 23: who is in this frame, left to right, once that is known; often no one. */
  onScreen?: OnScreenView[];
  /** Filled in while the panel can go one step back by itself (someone's films, back to the cast). */
  stepBack?: RefObject<(() => boolean) | null>;
  onResume: () => void;
  /** A click on the still picture: as a click on the playing film, it plays (Phase 16). */
  onPicture?: () => void;
  onOpen: (id: number) => void;
}

export function PauseOverlay({
  title,
  episode,
  next,
  still,
  position,
  duration,
  chapter,
  details,
  onScreen = [],
  stepBack,
  onResume,
  onPicture,
  onOpen,
}: Props) {
  const resume = useRef<HTMLButtonElement>(null);
  const [person, setPerson] = useState<PersonView | null>(null);
  const [films, setFilms] = useState<TitleView[] | null>(null);

  // Phase 11 E1: from the pause to this frame on screen, measured in the real window.
  useLayoutEffect(() => {
    const started = (window as { __pausedAt?: number }).__pausedAt;
    requestAnimationFrame(() => {
      if (started !== undefined) (window as { __pauseMs?: number }).__pauseMs = performance.now() - started;
    });
    if (document.documentElement.dataset["input"] === "pad") resume.current?.focus();
  }, []);

  // Focus goes with the panel: to "← Cast" when someone's films open, and back to that person when they close. The
  // button that was pressed is gone either way, and focus left on nothing starts again from the top.
  const back = useRef<HTMLButtonElement>(null);
  const panel = useRef<HTMLElement>(null);
  const pressed = useRef<HTMLElement | null>(null);
  const open = (who: PersonView, from: HTMLElement) => {
    pressed.current = from;
    setPerson(who);
  };
  const close = useCallback(() => {
    if (!person) return false;
    const inOnScreen = pressed.current?.dataset["seen"] !== undefined;
    setPerson(null);
    requestAnimationFrame(() => {
      const row = `button[data-person="${person.person_id}"]`;
      const to = panel.current?.querySelector<HTMLElement>(inOnScreen ? `${row}[data-seen]` : `${row}:not([data-seen])`);
      (to ?? panel.current?.querySelector<HTMLElement>(row))?.focus();
    });
    return true;
  }, [person]);
  useEffect(() => {
    if (!stepBack) return;
    stepBack.current = close;
    return () => {
      stepBack.current = null;
    };
  }, [stepBack, close]);
  useLayoutEffect(() => {
    if (!person) return;
    panel.current?.scrollTo?.(0, 0);
    back.current?.focus();
  }, [person]);

  useEffect(() => {
    if (!person) return;
    let live = true;
    setFilms(null);
    void commands.filmography(person.person_id).then((r) => {
      if (live) setFilms(r.status === "ok" ? r.data : []);
    });
    return () => {
      live = false;
    };
  }, [person]);

  const left = position !== null && duration !== null ? Math.max(0, duration - position) : null;
  const crew = (details?.crew ?? []).reduce<Record<string, string[]>>((acc, c) => {
    const role = c.part ?? "";
    (acc[role] ??= []).push(c.name);
    return acc;
  }, {});

  // In the frame's order, each with the part the cast list gives them.
  const seen = onScreen.flatMap((o) => {
    const who = details?.cast.find((c) => c.person_id === o.person_id);
    return who ? [{ who, face: o.face }] : [];
  });

  return (
    <div className="absolute inset-0" role="dialog" aria-label="Paused">
      {still && <img src={still} alt="" className="absolute inset-0 h-full w-full object-contain transition-opacity duration-200" />}
      <div className="absolute inset-0 bg-black/60" data-testid="pause-picture" onClick={onPicture} />

      <div className="absolute top-[30%] left-[6%] flex max-w-[44%] flex-col gap-4">
        <p className="label text-ink-muted">
          Paused · {clock(position)} of {clock(duration)}
          {left !== null && ` · ${Math.round(left / 60)} min left`}
        </p>
        <h1 className="font-serif text-[52px] leading-[1.02] tracking-[-0.015em]">{title}</h1>
        {episode && <p className="text-[19px] leading-snug text-ink">{episode}</p>}
        {chapter && <p className="text-[15px] text-ink-muted">{chapter}</p>}
        {next && <p className="text-[14px] text-ink-faint">{next}</p>}
        <div>
          <button
            ref={resume}
            type="button"
            onClick={onResume}
            className="mt-2 rounded-sm border border-line-strong px-6 py-2.5 text-[12px] tracking-[0.12em] uppercase hover:bg-raised"
          >
            Resume
          </button>
        </div>
      </div>

      {/* Between the player's top and bottom bars, which stay while paused. Only for a film the
          catalogue knows: a bare file has nothing to say here, and an empty panel looks broken. */}
      {details && (
        <aside
          ref={panel}
          aria-label={details.show ? "About this show" : "About this film"}
          className="absolute top-[68px] right-3 bottom-[var(--above-bar,96px)] flex w-[min(440px,38%)] flex-col overflow-y-auto rounded-sm bg-surface px-7 py-6"
        >
          {person ? (
            <section aria-label={`${person.name}'s films`}>
              <button ref={back} type="button" onClick={close} className="label mb-5 hover:text-ink">
                ← Cast
              </button>
              <h2 className="font-serif text-[30px] leading-[1.05] tracking-[-0.01em]">{person.name}</h2>
              <ol className="mt-4 flex flex-col">
                {(films ?? []).map((f) => (
                  <li key={f.id}>
                    <button
                      type="button"
                      onClick={() => onOpen(f.id)}
                      className="flex w-full items-baseline gap-3 border-t border-line-subtle py-2 text-left hover:bg-raised"
                    >
                      <span className="w-10 shrink-0 tabular-nums text-ink-faint">{f.year ?? ""}</span>
                      <span className="flex-1 text-[14px] text-ink">{f.title}</span>
                      {f.part && <span className="text-[12px] text-ink-faint">{f.part}</span>}
                    </button>
                  </li>
                ))}
              </ol>
              {films?.length === 0 && <p className="text-sm text-ink-muted">Nothing else in the catalogue.</p>}
            </section>
          ) : (
            <>
              {seen.length > 0 && (
                <div className="make-room shrink-0">
                  <section aria-label="On screen">
                    <h2 className="label mb-4">On screen</h2>
                    <ul className="flex flex-col gap-3 pb-7">
                      {seen.map(({ who, face }) => (
                        <li key={who.person_id}>
                          <button
                            type="button"
                            data-person={who.person_id}
                            data-seen
                            onClick={(e) => open(who, e.currentTarget)}
                            className="flex w-full items-center gap-4 rounded-sm text-left hover:bg-raised"
                          >
                            <img src={face} alt="" className="h-[76px] w-[76px] shrink-0 rounded-sm object-cover" />
                            <span className="flex min-w-0 flex-col gap-1">
                              <span className="font-serif text-[23px] leading-[1.1] text-ink">{who.name}</span>
                              {who.part && <span className="truncate text-[14px] text-ink-muted">{who.part}</span>}
                            </span>
                          </button>
                        </li>
                      ))}
                    </ul>
                  </section>
                </div>
              )}
              {(details?.cast.length ?? 0) > 0 && (
                <section aria-label="Cast">
                  <h2 className="label mb-3">Cast</h2>
                  <ul className="flex flex-col">
                    {details!.cast.map((c) => (
                      <li key={`${c.person_id}-${c.part ?? ""}`}>
                        <button
                          type="button"
                          data-person={c.person_id}
                          onClick={(e) => open(c, e.currentTarget)}
                          className="flex w-full items-baseline justify-between gap-4 py-1.5 text-left hover:text-ink"
                        >
                          <span className="text-[15px] text-ink">{c.name}</span>
                          {c.part && <span className="truncate text-[13px] text-ink-faint">{c.part}</span>}
                        </button>
                      </li>
                    ))}
                  </ul>
                </section>
              )}
              {Object.keys(crew).length > 0 && (
                <section aria-label="Made by" className="mt-7 flex flex-col gap-1.5">
                  {Object.entries(crew).map(([role, names]) => (
                    <p key={role} className="text-[13px] text-ink-muted">
                      <span className="text-ink-faint">{CREW_LABEL[role] ?? role}</span> {names.join(", ")}
                    </p>
                  ))}
                </section>
              )}
              {(details?.ratings.length ?? 0) > 0 && (
                <section aria-label="Ratings" className="mt-6 flex gap-5">
                  {details!.ratings.map((r) => (
                    <p key={r.source} className="text-[13px] text-ink-muted">
                      <span className="text-ink-faint">{r.source}</span>{" "}
                      <span className="tabular-nums text-ink">{(r.score ?? 0).toFixed(1)}</span>
                      {r.votes ? <span className="text-ink-faint"> · {r.votes.toLocaleString()} votes</span> : null}
                    </p>
                  ))}
                </section>
              )}
              {(details?.more_like_this.length ?? 0) > 0 && (
                <section aria-label="More like this" className="mt-8">
                  <h2 className="label mb-3">More like this</h2>
                  <ul className="flex flex-col">
                    {details!.more_like_this.map((t) => (
                      <li key={t.id}>
                        <button
                          type="button"
                          onClick={() => onOpen(t.id)}
                          className="flex w-full items-baseline gap-3 py-1.5 text-left hover:text-ink"
                        >
                          <span className="flex-1 text-[14px] text-ink">{t.title}</span>
                          <span className="tabular-nums text-[12px] text-ink-faint">{t.year ?? ""}</span>
                        </button>
                      </li>
                    ))}
                  </ul>
                </section>
              )}
            </>
          )}
        </aside>
      )}
    </div>
  );
}
