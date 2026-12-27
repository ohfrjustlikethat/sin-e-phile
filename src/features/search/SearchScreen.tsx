import { usePlayableIds } from "@/features/home/TitleCard";
import { useEffect, useRef, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { commands, type SearchHit, type SearchResponse, type Why, type WorkCard, type WorksFound } from "@/lib/ipc";
import { Skeleton, EmptyState } from "@/design-system";
import { TitleCard } from "@/features/home/TitleCard";
import { moveFocus, type Direction } from "@/lib/gamepad";
import { MeaningDownload } from "./MeaningDownload";
import { readingFirst, ReadingResults } from "./ReadingResults";
import { keepsFocus } from "@/lib/scrollMemory";
import { useUi } from "@/lib/store";

/**
 * Search — `SPEC.md` §15 Phase 5: "results as you type, grouped by kind, keyboard
 * navigable, with a 'why this matched' hint".
 *
 * # What the debounce is protecting
 *
 * E1 budgets 80 ms from keystroke to results, and the engine measures p95 31.3 ms —
 * but that is per QUERY, and typing "kurosawa" is eight of them. The debounce is what
 * makes "as you type" mean "as you pause", which is what a person actually perceives
 * as instant. 120 ms is below the ~150 ms at which a delay starts to feel like lag.
 *
 * # Why a stale response can never overwrite a fresh one
 *
 * Searches are async and do not come back in order: "kur" can outrun "kurosawa" when
 * the shorter query matches more rows. Each request carries a sequence number and
 * anything older than what is already displayed is dropped — otherwise the results
 * visibly flick backwards as you type, which looks like a bug in the engine rather
 * than in the screen.
 *
 * # One grid (the author, round 9)
 *
 * Results were a ranked list grouped by kind, so a search showed films and nothing else until it was scrolled.
 * Now they are one poster grid, about eight across: films first, then series, anime and episodes in the same
 * grid, each marked with its kind, every result the same size. The cards are Home's, so posters, the lettered
 * card and focus memory come with them.
 *
 * "Films first" is among results that matched equally well, not over the whole page: sorted strictly, "peaks"
 * put the Twin Peaks series after forty films that only matched in meaning, off the screen again, which was
 * the complaint (seen in the real window on a copy of the author's catalogue). Nor over titles of the very name that
 * was typed, which stay best known first: "one piece" put a show of 375,000 votes after a film of ten (Phase 27).
 */
const DEBOUNCE_MS = 120;
/** A row of cards on a wide window, and the two rows before what else was found. */
const A_ROW = 8;
const AMONG = 16;
/** What there is to read is waited for this long, so that the page is put together once. */
const WORKS_MS = 150;

/** Enough for six rows of eight. */
const LIMIT = 48;

/** The first result's button: where Down from the field goes, by key or by pad. */
const FIRST = "search-first-result";

/**
 * Why a result is here, said only where the title alone does not show it (SPEC.md §15 Phase 5's "why this
 * matched"). An exact title or matching words are visible on the card; a match in meaning or a near spelling is
 * not, and a person wonders why it is there.
 */
const WHY_NOTE: Partial<Record<Why, string>> = {
  semantic: "similar in meaning",
  both: "title and meaning",
  fuzzy: "close spelling",
  filter: "matched your filters",
};

/**
 * A person's work, when the query was their name (ADR-0057: "zendaya" found none of her films): what they did in
 * it, by name.
 */
export function personNote(why: Why, person: string | null): string | undefined {
  if (!person) return undefined;
  if (why === "starring") return `With ${person}`;
  if (why === "directed") return `Directed by ${person}`;
  if (why === "written") return `Written by ${person}`;
  return undefined;
}

/**
 * The order kinds appear in: films first because that is what most searches are for, then shows, then episodes.
 * An anime film is a film and an anime series a show: split, "anime about loneliness" put every live-action film
 * the engine ranked lower ahead of the anime films it ranked higher (seen in the release build).
 */
const KIND_GROUP: Record<string, number> = { film: 0, anime_film: 0, series: 1, anime_series: 1, episode: 2 };

/** The mark on a result that is not a film. */
const KIND_MARK: Record<string, string> = {
  anime_film: "Anime film",
  series: "Series",
  anime_series: "Anime series",
  episode: "Episode",
  live_channel: "Live channel",
};

/** How well a result matched, best first: its exact title, its words, a near spelling, its meaning. */
const TIER: Record<Why, number> = {
  exact_title: 0,
  // A person's work, ahead of words that merely matched: the engine put it there.
  starring: 1,
  directed: 1,
  written: 1,
  both: 2,
  keyword: 2,
  filter: 2,
  fuzzy: 3,
  semantic: 4,
};

/**
 * Films first among results that matched equally well; the engine's rank decides everything else (see above), and all of
 * it among titles of the name that was typed.
 * Within a tier and a kind the rank is kept, and an unknown kind goes last in its tier.
 */
export function filmsFirst(hits: SearchHit[]): SearchHit[] {
  const place = (h: SearchHit) => (h.why === "exact_title" ? 0 : (KIND_GROUP[h.kind] ?? 3));
  return [...hits].sort((a, b) => TIER[a.why] - TIER[b.why] || place(a) - place(b));
}

const ARROWS: Record<string, Direction> = {
  ArrowUp: "up",
  ArrowDown: "down",
  ArrowLeft: "left",
  ArrowRight: "right",
};

/** Display size for the query: large while it is a title, smaller as it becomes a sentence. */
function querySize(query: string): string {
  if (query.length <= 26) return "text-[46px]";
  if (query.length <= 44) return "text-[34px]";
  return "text-[26px]";
}

/** The line under the query: what kind of search just ran, in a word or two. */
function status(response: SearchResponse | null, works: number, searching: boolean): string {
  if (searching && !response) return "Searching";
  const found = response?.hits.length ?? 0;
  if (!response?.ready || found + works === 0) return "";
  const results = `${found + works} ${found + works === 1 ? "result" : "results"}`;
  const count = works > 0 && found > 0 ? `${results}, ${works} of them to read` : results;
  return `${count} · ${response.semantic ? "titles, people and meaning" : "titles and people only"}`;
}

/** What a few words can find (Appendix F, I35): a title, a person, a description, a filter, what it is not. */
export const EXAMPLES = [
  "Heat",
  "christopher nolan",
  "films about grief that aren't depressing",
  "like Wong Kar-wai but Korean",
  "Kurosawa samurai films from the 50s",
  "comedies under 90 minutes",
  "manga about cooking",
];

/** The chips under the field (Appendix F, I34): they narrow the results shown. */
interface Chips {
  kind: "films" | "series" | "read" | null;
  local: boolean;
  /** Appendix F, I41: what the built-in source serves whole, free. */
  playable: boolean;
  decade: number | null;
}
const NO_CHIPS: Chips = { kind: null, local: false, playable: false, decade: null };

/** Whether a result passes the chips; `local` is what is on this PC, `free` what plays free now. */
export function passes(hit: SearchHit, chips: Chips, local: Set<number>, free: Set<number> = new Set()): boolean {
  const series = hit.kind === "series" || hit.kind === "anime_series";
  if (chips.kind === "read") return false;
  if (chips.kind === "films" && series) return false;
  if (chips.kind === "series" && !series) return false;
  if (chips.local && !local.has(hit.id)) return false;
  if (chips.playable && !free.has(hit.id)) return false;
  if (chips.decade !== null && (hit.year === null || Math.floor(hit.year / 10) * 10 !== chips.decade)) return false;
  return true;
}

/** The films found, in a grid as wide as the page. */
function Films({
  hits,
  from = 0,
  first = false,
  person,
  onOpen,
  onKeyDown,
}: {
  hits: SearchHit[];
  from?: number;
  /** The first of them is what the field goes down to. */
  first?: boolean;
  person: string | null;
  onOpen: (id: number) => void;
  onKeyDown: (e: React.KeyboardEvent) => void;
}) {
  return (
    <ol
      aria-label={from === 0 ? "Results" : "More results"}
      onKeyDown={onKeyDown}
      className="grid grid-cols-3 gap-x-5 gap-y-8 sm:grid-cols-4 lg:grid-cols-6 xl:grid-cols-8"
    >
      {hits.map((hit, i) => (
        <li key={hit.id}>
          <TitleCard
            id={hit.id}
            size="fill"
            buttonId={i === 0 && first ? FIRST : undefined}
            film={{
              id: String(hit.id),
              title: hit.title,
              year: hit.year ?? 0,
              director: hit.made_by ?? "",
              // Its place in the results, as a rail numbers its cards (the author: never "Uncatalogued").
              spine: from + i + 1,
              tag: KIND_MARK[hit.kind],
              note: personNote(hit.why, person) ?? WHY_NOTE[hit.why],
            }}
            onOpen={() => onOpen(hit.id)}
          />
        </li>
      ))}
    </ol>
  );
}

/** And whether something to read does. */
export function reads(work: Pick<WorkCard, "here" | "year">, chips: Chips): boolean {
  if (chips.kind === "films" || chips.kind === "series" || chips.playable) return false;
  if (chips.local && work.here === 0) return false;
  return chips.decade === null || (work.year !== null && Math.floor(work.year / 10) * 10 === chips.decade);
}

/** Nothing to read is no reason for a search to fail. */
async function worksFor(text: string): Promise<WorksFound | null> {
  try {
    const r = await commands.searchWorks(text);
    return r.status === "ok" ? r.data : null;
  } catch {
    return null;
  }
}

/** A field's words selected as it arrives with the focus. Outside the component, so it runs once a visit. */
const selected = (field: HTMLInputElement | null) => {
  if (field && field === document.activeElement) field.select();
};

export function SearchScreen() {
  const openDetail = useUi((s) => s.openDetail);
  // Opened from a search: a light signal for the taste model (Phase 15). Never in the way.
  const open = (id: number) => {
    void Promise.resolve()
      .then(() => commands.recordSignal(id, "search"))
      .catch(() => {});
    openDetail(id);
  };
  // Phase 22: the query model is loaded on demand; opening search gives it a head start on the first keystroke.
  useEffect(() => {
    if (!("__TAURI_INTERNALS__" in window)) return;
    void commands.searchWarm().catch(() => undefined);
    // Nothing is asked: the list of works is read, and is there for the first word.
    void commands.searchWorks("").catch(() => undefined);
  }, []);
  // Kept while away: search keeps its words and its trail like a tab (Phase 16).
  const [query, setQuery] = useState(() => useUi.getState().searchQuery);
  // Back from a result, the focus is that result's; the field taking it would open the pad's keyboard over them all.
  const [returned] = useState(() => query !== "" && keepsFocus("search|"));
  useEffect(() => useUi.getState().setSearchQuery(query), [query]);
  const [response, setResponse] = useState<SearchResponse | null>(null);
  const [reading, setReading] = useState<WorksFound | null>(null);
  const [searching, setSearching] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // ADR-0030 layer 3: a miss is put to the sources AFTER it is on screen.
  const [asking, setAsking] = useState(false);
  const [found, setFound] = useState<{ title: string; year: number; found_by: string } | null>(
    null,
  );

  // The sequence number of the most recent response rendered. See the note above.
  const latest = useRef(0);
  const issued = useRef(0);

  useEffect(() => {
    const text = query.trim();
    setFound(null);
    setAsking(false);
    if (!text) {
      setResponse(null);
      setReading(null);
      setError(null);
      setSearching(false);
      return;
    }
    setSearching(true);
    const timer = setTimeout(() => {
      const sequence = ++issued.current;
      const asked = worksFor(text);
      commands
        .search(text, LIMIT)
        .then(async (result) => {
          const soon = await Promise.race([asked, new Promise<null>((r) => setTimeout(() => r(null), WORKS_MS))]);
          if (sequence < latest.current) return; // A slower, older query. Discard it.
          latest.current = sequence;
          setReading(soon);
          // The generated binding is a tagged Result, so a failing search cannot be
          // mistaken for an empty one — which is the distinction this whole screen is
          // careful about everywhere else.
          if (result.status === "ok") {
            setResponse(result.data);
            setError(null);
            const works = await asked;
            if (sequence < latest.current) return;
            setReading(works);
            const nothing = result.data.hits.length === 0 && !works?.works.length;
            if (result.data.ready && nothing && !result.data.catalogue_partial) {
              backfill(text, sequence);
            }
          } else {
            setResponse(null);
            setError(result.error);
          }
        })
        .finally(() => {
          if (sequence >= latest.current) setSearching(false);
        });
    }, DEBOUNCE_MS);
    return () => clearTimeout(timer);
  }, [query]);

  /**
   * The catalogue had nothing; ask the sources, and if one has the film it becomes a
   * catalogue entry (ADR-0030 layer 3) — then search again so it appears. Runs only
   * after the empty result is rendered, and is dropped if the query has moved on.
   */
  function backfill(text: string, sequence: number) {
    setAsking(true);
    void commands
      .searchBackfill(text)
      .then(async (result) => {
        if (sequence !== issued.current || result.status !== "ok" || !result.data) return;
        setFound(result.data);
        const again = await commands.search(text, LIMIT);
        if (sequence === issued.current && again.status === "ok") setResponse(again.data);
      })
      .finally(() => {
        if (sequence === issued.current) setAsking(false);
      });
  }

  const found_hits = filmsFirst(response?.hits ?? []);
  const works = response?.ready ? (reading?.works ?? []) : [];
  const [chips, setChips] = useState<Chips>(NO_CHIPS);
  // New words, new results: the chips start again.
  useEffect(() => setChips(NO_CHIPS), [query]);
  const library = useQuery({
    queryKey: ["library-ids"],
    queryFn: async () => {
      const [films, shows] = await Promise.all([commands.libraryTitles(false), commands.libraryTitles(true)]);
      const ids = [films, shows].flatMap((r) => (r.status === "ok" ? r.data.map((c) => c.id) : []));
      return new Set(ids);
    },
    enabled: chips.local,
  });
  const free = usePlayableIds();
  const hits = found_hits.filter((h) => passes(h, chips, library.data ?? new Set(), free));
  const toRead = works.filter((w) => reads(w, chips));
  const readFirst = toRead.length > 0 && readingFirst(reading, hits);
  // Called just what was typed, as a film is too: a row of them after the films that are most likely meant, not after
  // every one there is.
  const among = !readFirst && toRead.length > 0 && !!reading?.meant && hits.length > AMONG;
  const films = { person: response?.person ?? null, onOpen: open, onKeyDown: onGridKeyDown };
  const decades = [...new Set(found_hits.flatMap((h) => (h.year ? [Math.floor(h.year / 10) * 10] : [])))].sort();

  /** Down or Enter in the field goes to the first result; the arrows then move through the grid. */
  function onKeyDown(event: React.KeyboardEvent) {
    if ((event.key === "ArrowDown" || event.key === "Enter") && hits.length + toRead.length > 0) {
      event.preventDefault();
      document.getElementById(FIRST)?.focus();
    }
  }

  /** The arrow keys move through the grid as the D-pad does: to the nearest card that way, up to the field. */
  function onGridKeyDown(event: React.KeyboardEvent) {
    const direction = ARROWS[event.key];
    if (!direction) return;
    event.preventDefault();
    moveFocus(direction);
  }

  return (
    <div className="flex h-full flex-col px-16 pt-14 pb-24">
      {/*
        The query is set in the display face, large, on a single rule rather than in a
        box: what was asked is the headline of this page, and the results are the
        article under it (§9.0, the MUBI reference).
      */}
      <input
        autoFocus={!returned}
        // What was asked last is still here, and what is typed now takes its place.
        ref={selected}
        value={query}
        onChange={(e) => setQuery(e.currentTarget.value)}
        onKeyDown={onKeyDown}
        // The pad's Down (and Done on the on-screen keyboard) goes to the first result, not to the card under the
        // middle of this wide field.
        data-pad-down={FIRST}
        placeholder="A title, a director, or what it is about"
        aria-label="Search the catalogue"
        spellCheck={false}
        // The underline IS the focus indicator: it turns oxblood when focused, so the
        // global ring (a box) is replaced rather than removed. The size steps down as
        // the query grows, because a sentence-long query at 46px scrolls out of sight.
        className={`w-full max-w-[1100px] border-0 border-b-2 border-line-strong bg-transparent pb-4 font-display leading-none font-semibold tracking-[-0.035em] text-ink placeholder:text-ink-faint focus:border-oxblood-bright focus-visible:outline-none ${querySize(query)}`}
      />
      <p className="label mt-3 h-4" aria-live="polite">
        {status(response, works.length, searching)}
      </p>
      {/* At the top while nothing is typed (the author, round 8: under the results it went unseen); once there is a
          query it goes under the results, so Down from the field still reaches the first result (the pad audit). It
          hides itself once search by meaning works. */}
      {!query.trim() && (
        <div className="mt-6">
          <MeaningDownload />
        </div>
      )}
      {/* I35: what a few words can find, while nothing is typed. */}
      {!query.trim() && (
        <section aria-label="Try" className="mt-8">
          <h2 className="label mb-3">Try</h2>
          <div className="flex flex-wrap gap-2">
            {EXAMPLES.map((e) => (
              <button
                key={e}
                type="button"
                onClick={() => setQuery(e)}
                className="rounded-full border border-line-strong px-3.5 py-1.5 text-[13px] text-ink-muted hover:border-ink hover:text-ink"
              >
                {e}
              </button>
            ))}
          </div>
        </section>
      )}
      {/* I34: chips that narrow what was found. */}
      {found_hits.length + works.length > 0 && (
        <div role="group" aria-label="Narrow the results" className="mt-5 flex flex-wrap gap-2">
          {(
            [
              ["Films", chips.kind === "films", () => setChips((c) => ({ ...c, kind: c.kind === "films" ? null : "films" }))],
              ["Series", chips.kind === "series", () => setChips((c) => ({ ...c, kind: c.kind === "series" ? null : "series" }))],
              ...(works.length > 0
                ? [["To read", chips.kind === "read", () => setChips((c) => ({ ...c, kind: c.kind === "read" ? null : "read" }))]]
                : []),
              ["On this PC", chips.local, () => setChips((c) => ({ ...c, local: !c.local }))],
              ["Playable now", chips.playable, () => setChips((c) => ({ ...c, playable: !c.playable }))],
            ] as [string, boolean, () => void][]
          ).map(([label, on, toggle]) => (
            <button
              key={label}
              type="button"
              aria-pressed={on}
              onClick={toggle}
              className={[
                "rounded-full border px-3 py-1 text-[12.5px]",
                on ? "border-ink text-ink" : "border-line-strong text-ink-muted hover:text-ink",
              ].join(" ")}
            >
              {label}
            </button>
          ))}
          {decades.length > 1 &&
            decades.map((d) => (
              <button
                key={d}
                type="button"
                aria-pressed={chips.decade === d}
                onClick={() => setChips((c) => ({ ...c, decade: c.decade === d ? null : d }))}
                className={[
                  "rounded-full border px-3 py-1 text-[12.5px]",
                  chips.decade === d ? "border-ink text-ink" : "border-line-strong text-ink-muted hover:text-ink",
                ].join(" ")}
              >
                {d}s
              </button>
            ))}
        </div>
      )}

      <div className="mt-10">
        {searching && !response && (
          <div className="flex flex-col gap-3" aria-hidden>
            <Skeleton className="h-14 w-2/3" />
            <Skeleton className="h-8 w-1/2" />
            <Skeleton className="h-8 w-1/2" />
          </div>
        )}

        {error && (
          <EmptyState title="Search failed" body={`The engine returned an error: ${error}`} />
        )}

        {response && !response.ready && (
          <EmptyState
            title="Still starting up"
            body="The catalogue is opening. This takes a moment on the first search after launch."
          />
        )}

        {/*
          "Nothing found" is only ever said when it is TRUE. At 3% ingested it is a lie,
          and the backend sends `catalogue_partial` precisely so this screen cannot tell
          it — see the note on SearchResponse.
        */}
        {response?.ready && hits.length + toRead.length === 0 && !searching && (
          <EmptyState
            title={
              response.catalogue_partial
                ? "Still building the catalogue"
                : asking
                  ? "Not in the catalogue"
                  : "Nothing found"
            }
            body={
              response.catalogue_partial
                ? `${response.searchable_titles.toLocaleString()} titles are searchable so far, and more are still arriving. It may simply not be here yet.`
                : asking
                  ? "Asking your sources whether any of them has it…"
                  : "No title matches that, and none of your sources has it. Try fewer words, or describe what the film is about."
            }
          />
        )}

        {found && hits.length > 0 && (
          <p className="mb-8 text-sm text-ink-muted" role="status">
            Not in the catalogue until now: {found.found_by} has{" "}
            <span className="text-ink">
              {found.title} ({found.year})
            </span>
            , so it has been added.
          </p>
        )}

        {readFirst && <ReadingResults works={toRead} firstId={FIRST} onOpen={open} onKeyDown={onGridKeyDown} />}
        {hits.length > 0 && (
          <div className={readFirst ? "mt-14" : ""}>
            {readFirst && <h2 className="label mb-5 border-t border-line-strong pt-3">To watch</h2>}
            <Films hits={hits.slice(0, among ? AMONG : undefined)} first={!readFirst} {...films} />
          </div>
        )}
        {!readFirst && toRead.length > 0 && (
          <div className={hits.length > 0 ? "mt-14" : ""}>
            <ReadingResults
              works={toRead}
              few={among ? A_ROW : hits.length > 0 ? AMONG : undefined}
              firstId={hits.length === 0 ? FIRST : undefined}
              onOpen={open}
              onKeyDown={onGridKeyDown}
            />
          </div>
        )}
        {among && (
          <div className="mt-14">
            <h2 className="label mb-5 border-t border-line-strong pt-3">More to watch</h2>
            <Films hits={hits.slice(AMONG)} from={AMONG} {...films} />
          </div>
        )}
      </div>

      {/*
        Said plainly rather than implied, and followed by the offer. Without the
        artefact, "films about grief" matches the WORD, and a user who does not know
        that concludes the search is bad rather than unavailable (ADR-0014's degraded
        path, SPEC.md §8).
      */}
      {response?.ready && !response.semantic && (
        <div className="mt-14 flex flex-col gap-4">
          {hits.length > 0 && (
            <p className="text-sm text-ink-muted">
              Searching titles and people only — describing a film rather than naming it
              will not find much yet.
            </p>
          )}
          <MeaningDownload />
        </div>
      )}
    </div>
  );
}
