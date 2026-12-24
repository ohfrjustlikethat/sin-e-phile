import { useEffect, useRef, useState } from "react";
import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { Button, Skeleton } from "@/design-system";
import { useScreenHints, type Hint } from "@/design-system/focus/FocusLayer";
import { commands, type BrowseAsk, type BrowseFacets, type BrowseSort } from "@/lib/ipc";
import { useUi, type BrowseFilter } from "@/lib/store";
import { TitleCard } from "@/features/home/TitleCard";
import { openSettingsAt } from "@/lib/openSettings";

/**
 * The Films and TV Shows index (Phase 19, ADR-0058): the catalogue's browsable titles, filtered on the left, sorted,
 * paged by 48, with a letter strip. LB/RB jump a letter and LT/RT a page while focus is in the grid (Appendix F, I45);
 * on the keyboard, PageUp/PageDown and a letter key. Every rail's "See all" that has a filter opens this with it set.
 * Answered in memory (`sinephile_search_engine::browse`): any question a few milliseconds, whatever the filters.
 */

async function ok<T>(p: Promise<{ status: "ok"; data: T } | { status: "error"; error: string }>) {
  const r = await p;
  if (r.status === "error") throw new Error(r.error);
  return r.data;
}

const SORTS: [BrowseSort, string][] = [
  ["most_seen", "Most seen"],
  ["highest_rated", "Highest rated"],
  ["newest", "Newest"],
  ["title", "A–Z"],
];

const STRIP = "ABCDEFGHIJKLMNOPQRSTUVWXYZ#".split("");

const HINTS: Hint[] = [
  ["A", "Select"],
  ["B", "Back"],
  ["LB", "Letter"],
  ["RB", "Letter"],
  ["LT", "Page"],
  ["RT", "Page"],
  ["Y", "Search"],
];

/** "Crime", "1990s", "France": what a filter says on its chip. */
function chips(f: BrowseFilter): [keyof BrowseFilter, string][] {
  const out: [keyof BrowseFilter, string][] = [];
  if (f.on_this_pc) out.push(["on_this_pc", "On this PC"]);
  if (f.genre) out.push(["genre", f.genre]);
  if (f.decade !== null) out.push(["decade", `${f.decade}s`]);
  if (f.country) out.push(["country", f.country]);
  if (f.movement) out.push(["movement", f.movement]);
  if (f.maker) out.push(["maker", f.maker]);
  return out;
}

export function BrowseIndex({ shows }: { shows: boolean }) {
  const kind = shows ? "tv" : "films";
  const filter = useUi((s) => s.browse[kind]);
  const setFilter = useUi((s) => s.setBrowse);
  const openDetail = useUi((s) => s.openDetail);
  const [letter, setLetter] = useState<string | null>(null);
  const grid = useRef<HTMLUListElement>(null);
  const wantFocus = useRef<number | null>(null);
  useScreenHints(HINTS);

  const ask: BrowseAsk = { shows, ...filter, letter };
  const page = useQuery({
    queryKey: ["browse", ask],
    queryFn: () => ok(commands.browse(ask)),
    placeholderData: keepPreviousData,
    // Not built yet (the first seconds after launch): ask again until it is.
    refetchInterval: (q) => (q.state.data === null ? 1000 : false),
  });
  const facets = useQuery({
    queryKey: ["browse-facets", shows],
    queryFn: () => ok(commands.browseFacets(shows)),
    refetchInterval: (q) => (q.state.data === null ? 1000 : false),
    staleTime: 60_000,
  });

  const set = (change: Partial<BrowseFilter>) => {
    setLetter(null);
    setFilter(kind, { ...filter, page: 0, ...change });
  };
  const data = page.data ?? null;

  // A letter's page arrives: the page becomes it, and focus goes to the letter's first title. Not on the page shown
  // while it loads (the one before, kept on screen), or the letter would be forgotten before its page came.
  const fresh = !page.isPlaceholderData;
  useEffect(() => {
    if (!data || !fresh) return;
    if (letter !== null) {
      wantFocus.current = data.focus ?? 0;
      setFilter(kind, { ...filter, sort: "title", page: data.page });
      setLetter(null);
    }
    if (wantFocus.current !== null) {
      const at = wantFocus.current;
      wantFocus.current = null;
      requestAnimationFrame(() => grid.current?.querySelectorAll<HTMLElement>("li button")[at]?.focus());
    }
  }, [data, fresh, letter, filter, kind, setFilter]);

  const goPage = (to: number) => {
    if (!data) return;
    const next = Math.max(0, Math.min(data.pages - 1, to));
    if (next === data.page) return;
    wantFocus.current = 0;
    setFilter(kind, { ...filter, page: next });
  };
  const jumpLetter = (next: boolean) => {
    if (!data || data.letters.length === 0) return;
    const firstOnPage = data.cards[0]?.title.trim().replace(/^(the|a|an)\s+/i, "")[0]?.toUpperCase() ?? "A";
    const here = /[A-Z]/.test(firstOnPage) ? firstOnPage : "#";
    const order = STRIP.filter((l) => data.letters.includes(l));
    const i = order.indexOf(here);
    const to = order[i === -1 ? 0 : Math.max(0, Math.min(order.length - 1, i + (next ? 1 : -1)))];
    if (to) setLetter(to);
  };

  // The pad's bumpers and triggers, sent here by App while focus is in the grid (I45).
  useEffect(() => {
    const el = grid.current;
    if (!el) return;
    const onJump = (e: Event) => {
      const { by, next } = (e as CustomEvent<{ by: "letter" | "page"; next: boolean }>).detail;
      if (by === "page") goPage((data?.page ?? 0) + (next ? 1 : -1));
      else jumpLetter(next);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.ctrlKey || e.altKey || e.metaKey) return;
      if (e.key === "PageDown" || e.key === "PageUp") {
        e.preventDefault();
        goPage((data?.page ?? 0) + (e.key === "PageDown" ? 1 : -1));
      } else if (/^[a-z]$/i.test(e.key) && data?.letters.includes(e.key.toUpperCase())) {
        e.preventDefault();
        setLetter(e.key.toUpperCase());
      }
    };
    el.addEventListener("pad-jump", onJump);
    el.addEventListener("keydown", onKey);
    return () => {
      el.removeEventListener("pad-jump", onJump);
      el.removeEventListener("keydown", onKey);
    };
  });

  const name = shows ? "TV Shows" : "Films";
  const sortName = SORTS.find(([s]) => s === filter.sort)?.[1] ?? "Most seen";
  return (
    <section aria-label={`${name}, the index`} className="grid" style={{ gridTemplateColumns: "var(--index-col) 1fr" }}>
      <div className="border-r border-line-subtle" />
      <div className="grid min-w-0 gap-10 pt-10 pr-14 pl-8" style={{ gridTemplateColumns: "220px minmax(0, 1fr)" }}>
        <Filters shows={shows} filter={filter} set={set} facets={facets.data ?? null} />
        <div className="min-w-0">
          <header className="flex flex-wrap items-baseline gap-4">
            <h1 className="font-display text-[40px] font-extrabold leading-none tracking-[-0.04em] text-ink">{name}</h1>
            {data && (
              <p className="label">
                {data.total.toLocaleString()} {data.total === 1 ? "title" : "titles"}
              </p>
            )}
          </header>
          {chips(filter).length > 0 && (
            <div className="mt-4 flex flex-wrap gap-2" aria-label="Filters set">
              {chips(filter).map(([key, label]) => (
                <button
                  key={key}
                  type="button"
                  className="rounded-sm bg-raised px-2.5 py-1.5 text-[12.5px] text-ink hover:bg-overlay"
                  onClick={() => set({ [key]: key === "on_this_pc" ? false : key === "decade" ? null : null } as Partial<BrowseFilter>)}
                  aria-label={`Remove ${label}`}
                >
                  {label} <span className="text-ink-faint">×</span>
                </button>
              ))}
            </div>
          )}
          <div className="mt-5 flex flex-wrap items-center gap-x-5 gap-y-2 border-y border-line py-2.5 text-[13px] text-ink-faint">
            <span>
              Sorted by <b className="font-medium text-ink">{sortName}</b>
            </span>
            {data && (
              <span className="tabular-nums">
                Page {data.page + 1} of {data.pages.toLocaleString()}
              </span>
            )}
            <span className="ml-auto flex flex-wrap gap-0.5 font-mono text-[11px]" aria-label="Jump to a letter">
              {STRIP.map((l) => {
                const here = data?.letters.includes(l) ?? false;
                return (
                  <button
                    key={l}
                    type="button"
                    disabled={!here}
                    onClick={() => setLetter(l)}
                    className="w-[18px] rounded-sm py-1 text-center text-ink-faint enabled:hover:bg-raised enabled:hover:text-ink disabled:opacity-35"
                    aria-label={l === "#" ? "Titles starting with a digit or a symbol" : `Titles starting with ${l}`}
                  >
                    {l}
                  </button>
                );
              })}
            </span>
          </div>
          {data === null || page.isPending ? (
            data === null && !page.isPending ? (
              <p className="mt-8 text-sm text-ink-muted">
                Preparing the index: reading the catalogue's browsable titles, a few seconds after the app starts.
              </p>
            ) : (
              <Skeleton className="mt-6 h-[520px] w-full" />
            )
          ) : data.cards.length === 0 && filter.on_this_pc && chips(filter).length === 1 ? (
            // Not a dead end: the way to add the folder they are in is here.
            <div className="mt-8 flex flex-wrap items-center gap-4">
              <p className="text-sm text-ink-muted">
                {shows ? "No shows on this PC yet." : "No films on this PC yet."} Add the folder they are in, and they
                appear here as they are found.
              </p>
              <Button variant="secondary" size="sm" onClick={() => openSettingsAt("Library")}>
                Add a folder
              </Button>
            </div>
          ) : data.cards.length === 0 ? (
            <div className="mt-8 flex flex-wrap items-center gap-4">
              <p className="text-sm text-ink-muted">Nothing here with these filters.</p>
              <Button variant="secondary" size="sm" onClick={() => set({ ...EMPTY_FILTER, sort: filter.sort })}>
                Clear the filters
              </Button>
            </div>
          ) : (
            <ul
              ref={grid}
              data-pad-grid
              aria-label={`${name}, page ${data.page + 1}`}
              className="mt-6 grid gap-x-4 gap-y-7"
              style={{ gridTemplateColumns: "repeat(auto-fill, minmax(140px, 1fr))" }}
            >
              {data.cards.map((c, i) => (
                <li key={c.id}>
                  <TitleCard
                    id={c.id}
                    size="fill"
                    film={{
                      id: String(c.id),
                      title: c.title,
                      year: c.year ?? 0,
                      director: c.made_by ?? "",
                      spine: data.page * 48 + i + 1,
                      kind: c.kind,
                    }}
                    onOpen={() => openDetail(c.id)}
                  />
                </li>
              ))}
            </ul>
          )}
          {data && data.pages > 1 && (
            <nav aria-label="Pages" className="mt-8 flex items-center justify-between border-t border-line pt-4 text-[13px]">
              <Button variant="ghost" size="sm" disabled={data.page === 0} onClick={() => goPage(data.page - 1)}>
                ← Previous page
              </Button>
              <span className="text-ink-faint">LB / RB a letter · LT / RT a page</span>
              <Button variant="ghost" size="sm" disabled={data.page >= data.pages - 1} onClick={() => goPage(data.page + 1)}>
                Next page →
              </Button>
            </nav>
          )}
        </div>
      </div>
    </section>
  );
}

/** No filter, the most seen first: where the index starts. */
export const EMPTY_FILTER: BrowseFilter = {
  genre: null,
  decade: null,
  country: null,
  movement: null,
  maker: null,
  on_this_pc: false,
  sort: "most_seen",
  page: 0,
};

/** The filter column: sort, on this PC, genre, decade, country, director, movement. */
function Filters({
  shows,
  filter,
  set,
  facets,
}: {
  shows: boolean;
  filter: BrowseFilter;
  set: (change: Partial<BrowseFilter>) => void;
  facets: BrowseFacets | null;
}) {
  const [more, setMore] = useState<Record<string, boolean>>({});
  const list = (key: "genre" | "country" | "movement", title: string, items: { name: string; count: number }[], shown: number) => (
    <section aria-label={title}>
      <h3 className="label mb-2 mt-6">{title}</h3>
      <ul>
        {(more[key] ? items : items.slice(0, shown)).map((f) => {
          const on = filter[key] === f.name;
          return (
            <li key={f.name}>
              <button
                type="button"
                aria-pressed={on}
                onClick={() => set({ [key]: on ? null : f.name } as Partial<BrowseFilter>)}
                className={[
                  "flex w-full items-baseline justify-between gap-2 py-[5px] text-left text-[13px]",
                  on ? "text-ink shadow-[inset_3px_0_0_var(--oxblood-bright)] pl-2.5" : "text-ink-muted hover:text-ink",
                ].join(" ")}
              >
                <span className="truncate">{f.name}</span>
                <span className="text-[11px] tabular-nums text-ink-faint">{f.count.toLocaleString()}</span>
              </button>
            </li>
          );
        })}
      </ul>
      {items.length > shown && (
        <button type="button" className="label mt-1 hover:text-ink" onClick={() => setMore((m) => ({ ...m, [key]: !m[key] }))}>
          {more[key] ? "Fewer" : `All ${items.length}`}
        </button>
      )}
    </section>
  );
  return (
    <aside aria-label="Filters" className="min-w-0 text-[13px]">
      <section aria-label="Sort">
        <h3 className="label mb-2">Sort</h3>
        <div role="radiogroup" aria-label="Sort" className="flex flex-col">
          {SORTS.map(([s, label]) => (
            <button
              key={s}
              type="button"
              role="radio"
              aria-checked={filter.sort === s}
              onClick={() => set({ sort: s })}
              className={[
                "py-[5px] text-left",
                filter.sort === s ? "text-ink shadow-[inset_3px_0_0_var(--oxblood-bright)] pl-2.5" : "text-ink-muted hover:text-ink",
              ].join(" ")}
            >
              {label}
            </button>
          ))}
        </div>
      </section>
      <section aria-label="Where" className="mt-6">
        <button
          type="button"
          aria-pressed={filter.on_this_pc}
          onClick={() => set({ on_this_pc: !filter.on_this_pc })}
          className={filter.on_this_pc ? "text-ink shadow-[inset_3px_0_0_var(--oxblood-bright)] pl-2.5" : "text-ink-muted hover:text-ink"}
        >
          Only what is on this PC
        </button>
      </section>
      {!facets ? (
        <Skeleton className="mt-6 h-[320px] w-full" />
      ) : (
        <>
          {list("genre", "Genre", facets.genres, 10)}
          <section aria-label="Decade">
            <h3 className="label mb-2 mt-6">Decade</h3>
            <div className="flex flex-wrap gap-1.5">
              {facets.decades
                .filter((d) => Number(d.name) >= 1910)
                .map((d) => {
                  const decade = Number(d.name);
                  const on = filter.decade === decade;
                  return (
                    <button
                      key={d.name}
                      type="button"
                      aria-pressed={on}
                      onClick={() => set({ decade: on ? null : decade })}
                      className={[
                        "rounded-full border px-2.5 py-1 text-[12px]",
                        on ? "border-ink text-ink" : "border-line-strong text-ink-muted hover:text-ink",
                      ].join(" ")}
                    >
                      {d.name}s
                    </button>
                  );
                })}
            </div>
          </section>
          {list("country", "Country", facets.countries, 8)}
          <MakerField shows={shows} value={filter.maker} set={(maker) => set({ maker })} />
          {facets.movements.length > 0 && list("movement", "Movement", facets.movements, 6)}
        </>
      )}
      <p className="label mt-8 leading-relaxed normal-case tracking-normal">
        Language, collections, awards and curated lists: the catalogue does not hold them yet.
      </p>
    </aside>
  );
}

/** A director (a show's creator), typed: names the index holds, the most prolific first. */
function MakerField({ shows, value, set }: { shows: boolean; value: string | null; set: (maker: string | null) => void }) {
  const [typed, setTyped] = useState("");
  const names = useQuery({
    queryKey: ["browse-makers", typed],
    queryFn: () => ok(commands.browseMakers(typed)),
    enabled: typed.trim().length >= 2,
  });
  return (
    <section aria-label={shows ? "Creator" : "Director"}>
      <h3 className="label mb-2 mt-6">{shows ? "Creator" : "Director"}</h3>
      {value ? (
        <button type="button" className="text-ink" onClick={() => set(null)} aria-label={`Remove ${value}`}>
          {value} <span className="text-ink-faint">×</span>
        </button>
      ) : (
        <>
          <input
            type="text"
            value={typed}
            onChange={(e) => setTyped(e.target.value)}
            placeholder="Type a name"
            aria-label={shows ? "A creator's name" : "A director's name"}
            className="h-[34px] w-full rounded-sm border border-line-interactive bg-transparent px-2.5 text-[13px] text-ink placeholder:text-ink-faint"
          />
          {(names.data ?? []).length > 0 && (
            <ul className="mt-1">
              {names.data!.map((n) => (
                <li key={n}>
                  <button
                    type="button"
                    className="w-full py-[5px] text-left text-ink-muted hover:text-ink"
                    onClick={() => {
                      set(n);
                      setTyped("");
                    }}
                  >
                    {n}
                  </button>
                </li>
              ))}
            </ul>
          )}
        </>
      )}
    </section>
  );
}
