import { RailArrange } from "./RailArrange";
import { useEffect, useRef, useState } from "react";
import { Rail } from "@/design-system";
import { MenuCard } from "./MenuCard";
import type { HomeCard, RailView } from "@/lib/ipc";
import { useUi } from "@/lib/store";

/** A rail of cards' height before its cards mount: the header, a 3:4 card 176 wide, its padding. */
const RAIL_HEIGHT = 380;

/**
 * True once `el` is within a screen of the viewport (and stays true). A rail's cards mount then, not before: a Home of
 * twenty rails mounted every visible card of every rail at once, 874 ms before the first screen was painted at Tier 0's
 * pace (`tools/uiaudit/home.mjs`, E1). The rail is laid out at its height from the start, so nothing moves.
 */
function useNearScreen(el: React.RefObject<HTMLElement | null>): boolean {
  const [near, setNear] = useState(false);
  useEffect(() => {
    if (near) return;
    const node = el.current;
    if (!node || typeof IntersectionObserver === "undefined") {
      setNear(true);
      return;
    }
    // Against the page's own scroller, not the window: a margin extends only the root, and the scroller clips what is
    // below it, so against the window a rail just off the screen never came near (the pad could not move down to it).
    const root = node.closest("main");
    const seen = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting)) setNear(true);
      },
      { root, rootMargin: "100% 0px" },
    );
    seen.observe(node);
    return () => seen.disconnect();
  }, [el, near]);
  return near;
}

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
}: {
  rail: RailView;
  lead: boolean;
  why: string;
  number?: number;
  /** Under TV Shows: a See all with a filter opens the TV index. */
  shows?: boolean;
  /** On Home: the rail can be pinned, moved and hidden (Appendix F, I44). */
  arrangeable?: boolean;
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
        onSeeAll={() => seeAll(rail, shows)}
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
