import { useScreenHints } from "@/design-system/focus/FocusLayer";
import { useUi } from "@/lib/store";
import { MenuCard } from "./MenuCard";

/** Rails of recommendations, whose cards can be told "not for me" (as on Home). */
const RECOMMENDED = new Set(["taste", "taste_more", "stretch", "bridge", "blind_spot", "canon", "deep_cut"]);

/**
 * A rail shown whole (Phase 19, E3): its "See all" when no filter of the index says the same — Continue watching,
 * where your taste points, the discovery rails, a mood. Everything the rail holds at once, as a grid the pad crosses
 * in a few presses, with each card's reason and its menu, instead of a row to scroll. B goes back.
 */
export function RailGrid() {
  const rail = useUi((s) => s.railOpen);
  const openDetail = useUi((s) => s.openDetail);
  useScreenHints([
    ["A", "Select"],
    ["B", "Back"],
    ["X", "Options"],
    ["Y", "Search"],
  ]);
  if (!rail) return null;
  const recommended = RECOMMENDED.has(rail.key) || rail.key.startsWith("mood_");
  return (
    <section aria-label={rail.title} className="grid" style={{ gridTemplateColumns: "var(--index-col) 1fr" }}>
      <div className="border-r border-line-subtle" />
      <div className="min-w-0 pt-10 pr-14 pl-8 pb-24">
        <header className="flex flex-wrap items-baseline gap-4">
          <h1 className="font-display text-[40px] font-extrabold leading-none tracking-[-0.04em] text-ink">{rail.title}</h1>
          <p className="label">
            {rail.items.length} {rail.items.length === 1 ? "title" : "titles"}
          </p>
        </header>
        <ul
          data-pad-grid
          className="mt-8 grid gap-x-4 gap-y-7"
          style={{ gridTemplateColumns: "repeat(auto-fill, minmax(150px, 1fr))" }}
        >
          {rail.items.map((c, i) => (
            <li key={c.id}>
              <MenuCard
                id={c.id}
                title={c.title}
                isShow={c.is_show}
                dismissible={recommended}
                continuing={rail.key === "continue"}
                size="fill"
                film={{
                  id: String(c.id),
                  title: c.title,
                  year: c.year ?? 0,
                  director: c.note ?? c.made_by ?? "",
                  spine: i + 1,
                  kind: c.kind,
                  ...(c.progress !== null ? { progress: c.progress } : {}),
                }}
                onOpen={() => openDetail(c.id)}
              />
            </li>
          ))}
        </ul>
      </div>
    </section>
  );
}
