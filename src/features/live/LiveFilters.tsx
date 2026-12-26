import { useState } from "react";
import { Skeleton } from "@/design-system";
import type { LiveAsk, LiveCount, LiveCounts } from "@/lib/ipc";
import { Checking } from "./Checking";

/** The filter column, as the Films index has it: which channels, their categories, their countries. */
const chosen = "border-l-[3px] border-oxblood-bright pl-2.5 text-ink";
const other = "text-ink-muted hover:text-ink";

function Line({ name, count, on, onPick }: { name: string; count: number; on: boolean; onPick: () => void }) {
  return (
    <li>
      <button
        type="button"
        aria-pressed={on}
        onClick={onPick}
        className={`flex w-full items-baseline justify-between gap-2 py-[5px] text-left text-[13px] ${on ? chosen : other}`}
      >
        <span className="truncate">{name}</span>
        <span className="text-[11px] tabular-nums text-ink-faint">{count.toLocaleString()}</span>
      </button>
    </li>
  );
}

const countries = new Intl.DisplayNames(["en"], { type: "region", fallback: "code" });
/** A country by its two letters, as people name it. */
export function country(code: string): string {
  try {
    return countries.of(code) ?? code;
  } catch {
    return code;
  }
}

function Some({ title, items, shown, value, called = (of) => of, onPick }: {
  title: string;
  items: LiveCount[];
  shown: number;
  value: string | null;
  called?: (of: string) => string;
  onPick: (of: string | null) => void;
}) {
  const [all, setAll] = useState(false);
  if (items.length < 2) return null;
  // The one chosen is never folded away.
  const some = all ? items : items.filter((c, i) => i < shown || c.of === value);
  return (
    <section aria-label={title}>
      <h3 className="label mb-2 mt-6">{title}</h3>
      <ul>
        {some.map((c) => (
          <Line key={c.of} name={called(c.of)} count={c.count} on={value === c.of} onPick={() => onPick(value === c.of ? null : c.of)} />
        ))}
      </ul>
      {items.length > shown && (
        <button type="button" className="label mt-1 hover:text-ink" onClick={() => setAll((a) => !a)}>
          {all ? "Fewer" : `All ${items.length}`}
        </button>
      )}
    </section>
  );
}

export function LiveFilters({ ask, set, counts }: { ask: LiveAsk; set: (change: Partial<LiveAsk>) => void; counts: LiveCounts | null }) {
  const views: [string, string, number][] = [
    ["all", "Every channel", counts?.all ?? 0],
    ["favourites", "Favourites", counts?.favourites ?? 0],
    ["recent", "Lately watched", counts?.recent ?? 0],
  ];
  return (
    // It stays while thousands of channels go by, and scrolls by itself when it is the longer.
    <aside
      aria-label="Filters"
      className="sticky top-10 -mx-2 max-h-[calc(var(--page-h)-2.5rem)] min-w-0 self-start overflow-y-auto px-2 pb-8 text-[13px] [scrollbar-width:none]"
    >
      <h3 className="label mb-2">Show</h3>
      <ul>
        {views.map(([of, name, count]) => (
          <Line key={of} name={name} count={count} on={ask.of === of} onPick={() => set({ of })} />
        ))}
      </ul>
      <button
        type="button"
        aria-pressed={ask.hide_dead}
        onClick={() => set({ hide_dead: !ask.hide_dead })}
        className={`mt-4 text-left ${ask.hide_dead ? chosen : other}`}
      >
        Leave out those that do not answer
      </button>
      <Checking ask={ask} />
      {counts ? (
        <>
          <Some title="Category" items={counts.categories} shown={14} value={ask.category} onPick={(category) => set({ category })} />
          <Some title="Country" items={counts.countries} shown={8} value={ask.country} called={country} onPick={(country) => set({ country })} />
        </>
      ) : (
        <Skeleton className="mt-6 h-[320px] w-full" />
      )}
    </aside>
  );
}
