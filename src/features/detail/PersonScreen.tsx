import { useQuery } from "@tanstack/react-query";
import { Skeleton } from "@/design-system";
import { useScreenHints } from "@/design-system/focus/FocusLayer";
import { commands } from "@/lib/ipc";
import { useUi } from "@/lib/store";
import { TitleCard } from "@/features/home/TitleCard";

async function ok<T>(p: Promise<{ status: "ok"; data: T } | { status: "error"; error: string }>) {
  const r = await p;
  if (r.status === "error") throw new Error(r.error);
  return r.data;
}

/** "Directed", "Written", "Starring": the part a person had, as the page says it. */
const PART: Record<string, string> = { directed: "Directed", written: "Written", starring: "With" };

/**
 * A person's page (Appendix F, I46): their films and shows in order, newest first, what they did on each, and how many
 * of them this profile has seen ("seen 4 of 23"). Opened from a name on a title's page; B goes back.
 */
export function PersonScreen() {
  const detail = useUi((s) => s.detail);
  const names = useUi((s) => s.personNames);
  const person = detail !== null && detail < 0 ? { id: -detail, name: names[-detail] ?? "" } : null;
  const openDetail = useUi((s) => s.openDetail);
  useScreenHints([
    ["A", "Select"],
    ["B", "Back"],
    ["Y", "Search"],
  ]);
  const works = useQuery({
    queryKey: ["person-works", person?.id],
    queryFn: () => ok(commands.personWorks(person?.id ?? 0)),
    enabled: person !== null,
  });
  if (!person) return null;
  const list = [...(works.data?.works ?? [])].sort(
    (a, b) => (b.card.year ?? 0) - (a.card.year ?? 0) || a.card.title.localeCompare(b.card.title),
  );
  const seen = new Set(works.data?.seen ?? []);
  const seenCount = list.filter((w) => seen.has(w.card.id)).length;
  return (
    <section aria-label={person.name} className="grid" style={{ gridTemplateColumns: "var(--index-col) 1fr" }}>
      <div className="border-r border-line-subtle" />
      <div className="min-w-0 pt-10 pr-14 pl-8 pb-24">
        <header>
          <h1 className="font-serif text-[64px] leading-[0.98] tracking-[-0.015em] text-ink">{person.name}</h1>
          {works.data && (
            <p className="label mt-4">
              {list.length} {list.length === 1 ? "title" : "titles"} · seen {seenCount} of {list.length}
            </p>
          )}
        </header>
        {works.isPending ? (
          <Skeleton className="mt-8 h-[420px] w-full" />
        ) : list.length === 0 ? (
          <p className="mt-8 text-sm text-ink-muted">The catalogue holds no films or shows of theirs.</p>
        ) : (
          <ul
            data-pad-grid
            aria-label={`${person.name}'s films and shows`}
            className="mt-8 grid gap-x-4 gap-y-7"
            style={{ gridTemplateColumns: "repeat(auto-fill, minmax(150px, 1fr))" }}
          >
            {list.map((w, i) => (
              <li key={w.card.id} data-seen={seen.has(w.card.id) || undefined}>
                <TitleCard
                  id={w.card.id}
                  size="fill"
                  film={{
                    id: String(w.card.id),
                    title: w.card.title,
                    year: w.card.year ?? 0,
                    director: [PART[w.part] ?? null, seen.has(w.card.id) ? "Seen" : null].filter(Boolean).join(" · "),
                    spine: i + 1,
                    kind: w.card.kind,
                  }}
                  onOpen={() => openDetail(w.card.id)}
                />
              </li>
            ))}
          </ul>
        )}
      </div>
    </section>
  );
}
