import { RailArrange } from "./RailArrange";
import { useRef } from "react";
import { Rail } from "@/design-system";
import { MenuCard } from "./MenuCard";
import type { HomeCard, RailView } from "@/lib/ipc";
import { useNearScreen } from "@/lib/nearScreen";
import { useUi } from "@/lib/store";

/** A rail of cards' height before its cards mount: the header, a 3:4 card 176 wide, its padding. */
const RAIL_HEIGHT = 380;

/** Rails of recommendations, whose cards can be told "not for me" (Phase 18). */
const RECOMMENDED = new Set(["taste", "taste_more", "stretch", "bridge", "blind_spot", "canon", "deep_cut"]);

/**
 * One rail of title cards: Home's, and since Phase 16 the catalogue's under Films and TV Shows. `why` is the small
 * line under the rail's name ("the most voted on IMDb").
 */
export function TitleRail({
  rail,
  lead,
  why,
  number,
  shows = false,
  arrangeable = false,
  whole = false,
}: {
  rail: RailView;
  lead: boolean;
  why: string;
  number?: number;
  /** Under TV Shows: a See all with a filter opens the TV index. */
  shows?: boolean;
  /** On Home: the rail can be pinned, moved and hidden (Appendix F, I44). */
  arrangeable?: boolean;
  /** All there is of it is in it: no See all. */
  whole?: boolean;
}) {
  const seeAll = useUi((s) => s.seeAll);
  const openDetail = useUi((s) => s.openDetail);
  // Mood shelves (Phase 18) are recommendations too.
  const recommended = RECOMMENDED.has(rail.key) || rail.key.startsWith("mood_");
  const box = useRef<HTMLElement>(null);
  const near = useNearScreen(box);
  return (
    // No padding of its own: the rail's grid holds the page margin and the index column
    // (ADR-0024). Padding here as well pushed the column in and cut the rail short (Phase 16).
    <section
      ref={box}
      aria-label={rail.title}
      data-rail-key={rail.key}
      data-rail-near={near || undefined}
      style={near ? undefined : { minHeight: RAIL_HEIGHT }}
    >
      <Rail<HomeCard>
        label={rail.title}
        why={why}
        {...(number !== undefined ? { number } : {})}
        {...(whole ? {} : { onSeeAll: () => seeAll(rail, shows) })}
        {...(arrangeable && rail.key !== "continue"
          ? { actions: <RailArrange railKey={rail.key} title={rail.title} /> }
          : {})}
        items={near ? rail.items : []}
        keyOf={(c) => String(c.id)}
        itemWidth={194}
        leadWidth={lead ? 254 : 194}
        render={(c, i) => {
          const card = {
            id: c.id,
            size: lead && i === 0 ? ("lead" as const) : ("md" as const),
            film: {
              id: String(c.id),
              title: c.title,
              year: c.year ?? 0,
              // Why it is here (a recommendation's reason, a new episode's number); otherwise who made it.
              director: c.note ?? c.made_by ?? "",
              // Its place in the rail: № 001 is the first widely loved, not "Uncatalogued".
              spine: i + 1,
              kind: c.kind,
              // Continue watching: how far into the film, or the show's episode (Phase 16).
              ...(c.progress !== null ? { progress: c.progress } : {}),
            },
            onOpen: () => openDetail(c.id),
          };
          // Every card has its menu: rating, and Continue watching's removal or a recommendation's answers.
          return (
            <MenuCard
              title={c.title}
              isShow={c.is_show}
              dismissible={recommended}
              continuing={rail.key === "continue"}
              {...card}
            />
          );
        }}
      />
    </section>
  );
}
