import { useEffect, useRef, useState, type RefObject } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Skeleton } from "@/design-system";
import { useScreenHints, type Hint } from "@/design-system/focus/FocusLayer";
import { commands } from "@/lib/ipc";
import { onEvent } from "@/lib/events";
import { SetupCard, setupKnown, useSetupFacts } from "./SetupCard";
import { RateCard } from "@/features/ratings/RateCard";
import { TitleRail } from "./TitleRail";
import { FeatureBand, type Featured } from "./FeatureBand";
import type { RailView } from "@/lib/ipc";
import { useReadingChanges, useReadingOnHome } from "@/features/reading/data";
import { WorkRail } from "@/features/reading/WorkRail";

/**
 * Home (Phases 14, 16, 18; brought to the Index form in Phase 19, ADR-0058). The feature band first, following focus;
 * then Continue watching and the discovery engine's rails as numbered sections; widely loved last, which needs only
 * the offline catalogue, so Home is never empty. Typographic title cards: a default install has no artwork, and §9.4
 * makes that state the designed one. The first rail leads with a larger card, so the page is not a grid of identical
 * tiles (§9.0).
 */

/** Rails whose cards make a good first feature: recommendations before anything else. */
const FIRST = ["taste", "stretch", "bridge", "canon", "deep_cut", "new", "loved"];

/** The card the band opens on: the first recommendation, else the first card on the page. */
function opening(rails: RailView[]): Featured | null {
  for (const key of FIRST) {
    const rail = rails.find((r) => r.key === key && r.items.length > 0);
    const card = rail?.items[0];
    if (rail && card) return { card, rail, index: 0 };
  }
  const rail = rails.find((r) => r.items.length > 0);
  const card = rail?.items[0];
  return rail && card ? { card, rail, index: 0 } : null;
}

/** The card an element belongs to, read from the page: its rail's key and its title's id. */
function cardOf(el: Element | null, rails: RailView[]): Featured | null {
  const tile = el?.closest<HTMLElement>("[data-focus-key^='title-']");
  const key = el?.closest<HTMLElement>("[data-rail-key]")?.dataset["railKey"];
  if (!tile || !key) return null;
  const id = Number(tile.dataset["focusKey"]?.slice("title-".length));
  const rail = rails.find((r) => r.key === key);
  const index = rail ? rail.items.findIndex((c) => c.id === id) : -1;
  const card = rail?.items[index];
  return rail && card ? { card, rail, index } : null;
}

async function ok<T>(p: Promise<{ status: "ok"; data: T } | { status: "error"; error: string }>) {
  const r = await p;
  if (r.status === "error") throw new Error(r.error);
  return r.data;
}

export const HOME = ["home"];

/** Home's pad hints: X on a recommended card says "not for me" (Phase 18). */
const HINTS: Hint[] = [
  ["A", "Select"],
  ["B", "Back"],
  ["X", "Not for me…"],
  ["RT", "Surprise me"],
  ["Y", "Search"],
  ["Menu", "Settings"],
];

/** A mood shelf's line (Phase 18): two moods a day, in turn. */
const MOOD = "A mood, found by what films are about rather than their genre";

const WHY: Record<string, string> = {
  new_episodes: "New in the shows you follow",
  library: "On this PC, newest first",
  // Appendix F, I41.
  playable: "Free to watch now: public-domain films from the Internet Archive",
  new: "Out this year, by your taste",
  rising: "Gaining the most ratings since the last update",
  taste: "From what you liked and what you said you love",
  taste_more: "The rest of what your taste points to: the more Comfort, the longer",
  // Phase 18's discovery rails: each card says why it is there.
  stretch: "Close to one of your tastes, one step outside it",
  bridge: "Close to two of your tastes at once",
  blind_spot: "Acclaimed, from somewhere you have never been",
  canon: "Rated 7.8 or more by 50,000 people, close to your taste",
  deep_cut: "Rated 7.5 or more by at most 15,000 people",
  watchlist: "What you saved",
  from_reading: "The films and shows made of it",
  loved: "The films most people have seen and rated",
};

/**
 * The band, following whichever card the keyboard, the pad or the pointer is on (ADR-0042). It holds the focused card
 * itself, so a move re-renders the band and nothing else: held by Home, every move re-rendered twenty rails, and the
 * cross-fade dropped frames (a 67 ms frame at Tier 0's pace, `tools/uiaudit/home.mjs`).
 */
function FollowingBand({ rails, page }: { rails: RailView[]; page: RefObject<HTMLDivElement | null> }) {
  const [featured, setFeatured] = useState<Featured | null>(null);
  useEffect(() => {
    const root = page.current;
    if (!root) return;
    const follow = (e: Event) => {
      const next = cardOf(e.target as Element, rails);
      if (next) setFeatured((was) => (was && was.card.id === next.card.id && was.rail.key === next.rail.key ? was : next));
    };
    root.addEventListener("focusin", follow);
    root.addEventListener("pointerover", follow);
    return () => {
      root.removeEventListener("focusin", follow);
      root.removeEventListener("pointerover", follow);
    };
  }, [rails, page]);
  const band = featured ?? opening(rails);
  return band ? <FeatureBand featured={band} /> : null;
}

const MADE = "from_reading";

/**
 * Films of what somebody read are as sure as any reason there is: they go after the first of what is recommended. One
 * already on a rail (somebody's list, what they are watching, what their taste points at) is not shown twice.
 */
export function withReading(rails: RailView[], films: RailView["items"]): RailView[] {
  const shown = new Set(rails.flatMap((r) => r.items.map((i) => i.id)));
  const made = films.filter((f) => !shown.has(f.id));
  if (made.length === 0) return rails;
  const at = rails.findIndex((r) => FIRST.includes(r.key));
  const rail: RailView = { key: MADE, title: "From what you read", items: made };
  return at < 0 ? [...rails, rail] : [...rails.slice(0, at + 1), rail, ...rails.slice(at + 1)];
}

export function HomeScreen() {
  // The hour: the part of the day the discovery engine learns and chooses in (Phase 18).
  const home = useQuery({
    queryKey: HOME,
    queryFn: () => ok(commands.home(new Date().getHours())),
  });
  useScreenHints(HINTS);
  // New titles from the catalogue, and anything new in the library, show at once.
  const client = useQueryClient();
  useEffect(() => {
    const again = () => void client.invalidateQueries({ queryKey: HOME });
    const offs = [
      onEvent<null>("catalogue-refreshed", again),
      onEvent<number>("library-changed", again),
      onEvent<{ phase: string }>("library-scan", (e) => {
        if (e.phase === "done") again();
      }),
    ];
    return () => offs.forEach((off) => off());
  }, [client]);
  const page = useRef<HTMLDivElement>(null);
  // Phase 22: the first time Home's rails are on screen with their titles, the backend logs how long cold start took
  // to an interactive Home (§2.3). After the paint, as frontend_ready is; once a run (the backend ignores repeats).
  const ready = home.isSuccess && home.data.length > 0;
  useEffect(() => {
    if (!ready || !("__TAURI_INTERNALS__" in window)) return;
    requestAnimationFrame(() => requestAnimationFrame(() => void commands.homeReady().catch(() => undefined)));
  }, [ready]);
  // The setup card's facts too: it sits above the rails, and arriving late it pushed them down (I74).
  const setup = useSetupFacts();
  // And what is being read, for the same reason: it is one question of the database for somebody who reads nothing.
  const reading = useReadingOnHome();
  useReadingChanges();
  if (home.isPending || !setupKnown(setup) || reading.isPending) {
    return (
      <div className="flex flex-col gap-10 px-16 pt-12">
        <Skeleton className="h-6 w-56" />
        <Skeleton className="h-[260px] w-full" />
      </div>
    );
  }
  if (home.isError) {
    return <p className="px-16 pt-12 text-sm text-ink-muted">{home.error.message}</p>;
  }
  const going = reading.data?.going ?? [];
  const rails = withReading(home.data, reading.data?.to_watch ?? []);
  // After Continue watching, where there is one: both are what somebody is in the middle of.
  const after = rails[0]?.key === "continue" ? 1 : 0;
  const numbered = (i: number) => i + 1 + (going.length > 0 && i >= after ? 1 : 0);
  const rail = (r: RailView, i: number) => (
    <TitleRail
      key={r.key}
      rail={r}
      lead={i === 0}
      number={numbered(i)}
      why={WHY[r.key] ?? (r.key.startsWith("mood_") ? MOOD : "")}
      arrangeable={r.key !== MADE}
      whole={r.key === MADE}
    />
  );
  return (
    <div ref={page} className="flex flex-col gap-12 pt-2 pb-24">
      <FollowingBand rails={rails} page={page} />
      <SetupCard facts={setup} />
      <RateCard />
      {rails.slice(0, after).map(rail)}
      {going.length > 0 && <WorkRail name="Keep reading" number={after + 1} works={going} going />}
      {rails.slice(after).map((r, i) => rail(r, i + after))}
    </div>
  );
}

