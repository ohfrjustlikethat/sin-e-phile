import { useEffect, useRef, useState } from "react";
import { Button, Skeleton } from "@/design-system";
import { useScreenHints, type Hint } from "@/design-system/focus/FocusLayer";
import type { WorkChoice, WorkList } from "@/lib/ipc";
import { openSettingsAt } from "@/lib/openSettings";
import { EVERY_WORK, useUi, type WorkFilter } from "@/lib/store";
import { A_PAGE, FORMS, useWorks } from "./data";
import { WorkTile } from "./WorkTile";

/**
 * Everything there is to read, in the form of the Films index (ADR-0058): filters on the left, a page of cards on the
 * right, a letter strip; LB/RB a letter and LT/RT a page while focus is in the grid (Appendix F, I45).
 */

const ORDERS: [string, string][] = [
  ["known", "Best known"],
  ["newest", "Newest"],
  ["title", "A–Z"],
];
const STRIP = "#ABCDEFGHIJKLMNOPQRSTUVWXYZ".split("");

const HINTS: Hint[] = [
  ["A", "Select"],
  ["B", "Back"],
  ["LB", "Letter"],
  ["RB", "Letter"],
  ["LT", "Page"],
  ["RT", "Page"],
  ["Y", "Search"],
];

export function WorkIndex({ asking }: { asking: boolean }) {
  const filter = useUi((s) => s.works);
  const setWorks = useUi((s) => s.setWorks);
  const [letter, setLetter] = useState<string | null>(null);
  const works = useWorks(filter, letter);
  const grid = useRef<HTMLUListElement>(null);
  const wantFocus = useRef<number | null>(null);
  useScreenHints(HINTS);
  const set = (change: Partial<WorkFilter>) => {
    setLetter(null);
    setWorks({ ...filter, page: 0, ...change });
  };
  const data = works.data ?? null;

  // A letter's page came: the list is at it, and focus goes to the first title there. Not on the page kept on the
  // screen while it comes, or the letter would be forgotten first (as in the Films index).
  const fresh = !works.isPlaceholderData;
  useEffect(() => {
    if (!data || !fresh) return;
    if (letter !== null) {
      wantFocus.current = data.focus ?? 0;
      setWorks({ ...filter, order: "title", page: data.page });
      setLetter(null);
    }
    if (wantFocus.current !== null) {
      const at = wantFocus.current;
      wantFocus.current = null;
      requestAnimationFrame(() => grid.current?.querySelectorAll<HTMLElement>("[data-focus-tile]")[at]?.focus());
    }
  }, [data, fresh, letter, filter, setWorks]);

  const goPage = (to: number) => {
    if (!data) return;
    const next = Math.max(0, Math.min(data.pages - 1, to));
    if (next === data.page) return;
    wantFocus.current = 0;
    setWorks({ ...filter, page: next });
  };
  const jumpLetter = (next: boolean) => {
    if (!data || data.letters.length === 0) return;
    const focused = (document.activeElement as HTMLElement | null)?.closest("li");
    const at = focused ? Array.from(grid.current?.children ?? []).indexOf(focused) : 0;
    const title = (data.works[Math.max(0, at)] ?? data.works[0])?.title ?? "A";
    const first = title.trim().replace(/^(the|a|an)\s+/i, "").normalize("NFD")[0]?.toUpperCase() ?? "A";
    const order = STRIP.filter((l) => data.letters.includes(l));
    const i = order.indexOf(/[A-Z]/.test(first) ? first : "#");
    const to = order[i === -1 ? 0 : i + (next ? 1 : -1)];
    if (to) setLetter(to);
  };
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

  const said = chips(filter);
  const page = data ? `Page ${data.page + 1} of ${data.pages.toLocaleString()}` : "";
  return (
    <div className="mt-8 grid gap-10" style={{ gridTemplateColumns: "220px minmax(0, 1fr)" }}>
      <Filters filter={filter} set={set} found={data} />
      <div className="min-w-0">
        {said.length > 0 && (
          <div className="mb-4 flex flex-wrap gap-2" aria-label="Filters set">
            {said.map(([key, label, without]) => (
              <button
                key={key}
                type="button"
                className="rounded-sm bg-raised px-2.5 py-1.5 text-[12.5px] text-ink hover:bg-overlay"
                onClick={() => set(without)}
                aria-label={`Remove ${label}`}
              >
                {label} <span className="text-ink-faint">×</span>
              </button>
            ))}
          </div>
        )}
        <div className="flex flex-wrap items-center gap-x-5 gap-y-2 border-y border-line py-2.5 text-[13px] text-ink-faint">
          {data && (
            <span>
              <b className="font-medium text-ink">{data.total.toLocaleString()}</b> {data.total === 1 ? "work" : "works"}
            </span>
          )}
          <span className="tabular-nums">{page}</span>
          <span className="ml-auto flex flex-wrap gap-0.5 font-mono text-[11px]" aria-label="Jump to a letter">
            {STRIP.map((l) => (
              <button
                key={l}
                type="button"
                disabled={!data?.letters.includes(l)}
                onClick={() => setLetter(l)}
                className="w-[18px] rounded-sm py-1 text-center text-ink-faint enabled:hover:bg-raised enabled:hover:text-ink disabled:opacity-35"
                aria-label={l === "#" ? "Titles that begin with a digit or a symbol" : `Titles that begin with ${l}`}
              >
                {l}
              </button>
            ))}
          </span>
        </div>
        {works.isPending ? (
          <Skeleton className="mt-6 h-[520px] w-full" />
        ) : !data ? (
          <p className="mt-8 text-sm text-ink-muted" role="alert">
            {works.error?.message}
          </p>
        ) : data.works.length === 0 && filter.here && said.length === 1 ? (
          <Nothing says="Nothing to read on this PC yet. Add the folder it is in, and it appears here as it is found.">
            <Button variant="secondary" size="sm" onClick={() => openSettingsAt("Library")}>
              Add a folder
            </Button>
          </Nothing>
        ) : data.works.length === 0 && said.length === 0 ? (
          <Nothing
            says={
              asking
                ? "The list of manga, comics and books is on its way. It takes a minute, once."
                : "The list of manga, comics and books has not been fetched yet. It comes once this PC is online."
            }
          />
        ) : data.works.length === 0 ? (
          <Nothing says="Nothing here with these filters.">
            <Button variant="secondary" size="sm" onClick={() => set({ ...EVERY_WORK, order: filter.order })}>
              Clear the filters
            </Button>
          </Nothing>
        ) : (
          <ul
            ref={grid}
            data-pad-grid
            aria-label={`Works, ${page}`}
            className="mt-6 grid gap-x-4 gap-y-7"
            style={{ gridTemplateColumns: "repeat(auto-fill, minmax(140px, 1fr))" }}
          >
            {data.works.map((w, i) => (
              <li key={w.id}>
                <WorkTile work={w} size="fill" number={data.page * A_PAGE + i + 1} />
              </li>
            ))}
          </ul>
        )}
        {data && data.pages > 1 && (
          <nav aria-label="Pages" className="mt-8 flex items-center justify-between border-t border-line pt-4 text-[13px]">
            <Button variant="ghost" size="sm" disabled={data.page === 0} onClick={() => goPage(data.page - 1)}>
              ← Previous page
            </Button>
            <span className="text-ink-faint">{page}</span>
            <Button variant="ghost" size="sm" disabled={data.page >= data.pages - 1} onClick={() => goPage(data.page + 1)}>
              Next page →
            </Button>
          </nav>
        )}
      </div>
    </div>
  );
}

function Nothing({ says, children }: { says: string; children?: React.ReactNode }) {
  return (
    <div className="mt-8 flex flex-wrap items-center gap-4">
      <p className="max-w-[60ch] text-sm text-ink-muted">{says}</p>
      {children}
    </div>
  );
}

/** What each filter says on its chip, and what is asked without it. */
export function chips(f: WorkFilter): [string, string, Partial<WorkFilter>][] {
  const out: [string, string, Partial<WorkFilter>][] = [];
  if (f.here) out.push(["here", "On this PC", { here: false }]);
  for (const [form, name] of FORMS) {
    if (f.forms.includes(form)) out.push([form, name, { forms: f.forms.filter((x) => x !== form) }]);
  }
  if (f.genre) out.push(["genre", f.genre, { genre: null }]);
  if (f.audience) out.push(["audience", audienceSaid(f.audience), { audience: null }]);
  if (f.decade !== null) out.push(["decade", `${f.decade}s`, { decade: null }]);
  return out;
}

/** "shōnen" is a word most people meet here first. */
const FOR: Record<string, string> = { shōnen: "boys", shōjo: "girls", seinen: "men", josei: "women", kodomo: "children" };
export const audienceSaid = (audience: string) => audience[0]!.toUpperCase() + audience.slice(1);

const row = (on: boolean) =>
  on ? "border-l-[3px] border-oxblood-bright pl-2.5 text-ink" : "text-ink-muted hover:text-ink";

function Filters({ filter, set, found }: { filter: WorkFilter; set: (change: Partial<WorkFilter>) => void; found: WorkList | null }) {
  const [more, setMore] = useState(false);
  const list = (title: string, items: WorkChoice[], chosen: string | null, choose: (name: string | null) => void, shown: number, says?: (n: string) => string) =>
    items.length === 0 ? null : (
      <section aria-label={title}>
        <h3 className="label mb-2 mt-6">{title}</h3>
        <ul>
          {(more ? items : items.slice(0, shown)).map((c) => (
            <li key={c.name}>
              <button
                type="button"
                aria-pressed={chosen === c.name}
                onClick={() => choose(chosen === c.name ? null : c.name)}
                className={`flex w-full items-baseline justify-between gap-2 py-[5px] text-left text-[13px] ${row(chosen === c.name)}`}
              >
                <span className="truncate">
                  {says ? audienceSaid(c.name) : c.name}
                  {says?.(c.name) && <span className="text-ink-faint"> · for {says(c.name)}</span>}
                </span>
                <span className="text-[11px] tabular-nums text-ink-faint">{c.works.toLocaleString()}</span>
              </button>
            </li>
          ))}
        </ul>
        {items.length > shown && (
          <button type="button" className="label mt-1 hover:text-ink" onClick={() => setMore((m) => !m)}>
            {more ? "Fewer" : `All ${items.length}`}
          </button>
        )}
      </section>
    );
  return (
    <aside aria-label="Filters" className="min-w-0 text-[13px]">
      <h3 className="label mb-2">Sort</h3>
      <div role="radiogroup" aria-label="Sort" className="flex flex-col">
        {ORDERS.map(([order, name]) => (
          <button
            key={order}
            type="button"
            role="radio"
            aria-checked={filter.order === order}
            onClick={() => set({ order })}
            className={`py-[5px] text-left ${row(filter.order === order)}`}
          >
            {name}
          </button>
        ))}
      </div>
      <button type="button" aria-pressed={filter.here} onClick={() => set({ here: !filter.here })} className={`mt-6 ${row(filter.here)}`}>
        Only what is on this PC
      </button>
      <section aria-label="Kind">
        <h3 className="label mb-2 mt-6">Kind</h3>
        <ul>
          {FORMS.map(([form, name]) => {
            const on = filter.forms.includes(form);
            return (
              <li key={form}>
                <button
                  type="button"
                  aria-pressed={on}
                  onClick={() => set({ forms: on ? filter.forms.filter((f) => f !== form) : [...filter.forms, form] })}
                  className={`w-full py-[5px] text-left ${row(on)}`}
                >
                  {name}
                </button>
              </li>
            );
          })}
        </ul>
      </section>
      {!found ? (
        <Skeleton className="mt-6 h-[320px] w-full" />
      ) : (
        <>
          {list("Genre", found.genres, filter.genre, (genre) => set({ genre }), 10)}
          {list("Written for", found.audiences, filter.audience, (audience) => set({ audience }), 5, (a) => FOR[a] ?? "")}
          {found.decades.length > 0 && (
            <section aria-label="Decade">
              <h3 className="label mb-2 mt-6">Decade</h3>
              <div className="flex flex-wrap gap-1.5">
                {found.decades
                  .filter((d) => more || Number(d.name) >= 1920)
                  .map((d) => {
                    const decade = Number(d.name);
                    const on = filter.decade === decade;
                    return (
                      <button
                        key={d.name}
                        type="button"
                        aria-pressed={on}
                        onClick={() => set({ decade: on ? null : decade })}
                        className={`rounded-full border px-2.5 py-1 text-[12px] ${on ? "border-ink text-ink" : "border-line-strong text-ink-muted hover:text-ink"}`}
                      >
                        {d.name}s
                      </button>
                    );
                  })}
              </div>
            </section>
          )}
        </>
      )}
      <p className="mt-8 text-[11.5px] leading-relaxed text-ink-faint">
        The list is from Wikidata, by everyone who writes it. A work it does not tell of appears once a file of it is here.
      </p>
    </aside>
  );
}
