import { useQuery, useQueryClient, useMutation } from "@tanstack/react-query";
import { commands, type ListViews, type MoodChoice, type ShownView } from "@/lib/ipc";
import { ok, type ListId } from "./lists";

/**
 * Smart views over a list (Phase 20, 20.2; docs/specs/smart-views.md): which titles each view holds and why, in
 * words. The choosing is the backend's (sinephile_taste::views); this says it.
 */

export type ViewKey = "order" | "available" | "tonight" | "mood" | "hard" | "new";

export const VIEW_NAMES: Record<ViewKey, string> = {
  order: "Your order",
  available: "Available now",
  tonight: "Short enough for tonight",
  mood: "Matches your mood",
  hard: "Hard to find",
  new: "Newly available",
};

/** Minutes past midnight on this machine's clock: the backend asks the page, which knows the viewer's time zone. */
export function minuteOfDay(now: Date = new Date()): number {
  return now.getHours() * 60 + now.getMinutes();
}

export function clock(minutes: number): string {
  const h = Math.floor(minutes / 60) % 24;
  const m = minutes % 60;
  return `${String(h).padStart(2, "0")}:${String(m).padStart(2, "0")}`;
}

function day(at: string | null): string {
  if (!at) return "";
  return new Date(at).toLocaleDateString(undefined, { day: "numeric", month: "long" });
}

/** Why a title is in its view, as the line under it says. */
export function whyLine(s: ShownView, moods: MoodChoice[], mood: string | null): string {
  switch (s.why) {
    case "here":
      return "On this PC";
    case "downloaded":
      return "Downloaded";
    case "free":
      return "Free to stream";
    case "sources": {
      const n = s.streams ?? 0;
      return `${n} ${n === 1 ? "copy" : "copies"} found, ${day(s.at)}`;
    }
    case "none_found":
      return `No source had it on ${day(s.at)}`;
    case "fits":
      return `${s.minutes ?? 0} min · done by ${clock(s.done_by ?? 0)}`;
    case "mood":
      return `Close to “${moods.find((m) => m.key === mood)?.title ?? "the mood"}”`;
    case "found":
      return `Found on ${day(s.at)}`;
    default:
      return "";
  }
}

/** The titles a view holds, in its order; `null` for the list's own order. */
export function inView(views: ListViews | undefined, view: ViewKey): ShownView[] | null {
  if (!views || view === "order") return null;
  switch (view) {
    case "available":
      return views.available;
    case "tonight":
      return views.tonight;
    case "mood":
      return views.mood ?? [];
    case "hard":
      return views.hard;
    case "new":
      return views.newly;
  }
}

export function useViews(list: ListId, mood: string | null) {
  return useQuery({
    queryKey: ["watchlist", "views", list ?? "watchlist", mood],
    queryFn: () => ok(commands.listViews(list, mood, minuteOfDay())),
    // The clock moves Tonight; the daily check moves the rest.
    staleTime: 60_000,
    refetchInterval: 60_000,
  });
}

export function useTonightEnds() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (minutes: number) => ok(commands.setTonightEnds(minutes)),
    onSettled: () => void client.invalidateQueries({ queryKey: ["watchlist", "views"] }),
  });
}

/** What a view says when it holds nothing. */
export function emptyLine(view: ViewKey, views: ListViews | undefined, mood: string | null): string {
  switch (view) {
    case "available":
      return "Nothing on this list plays without a search yet. The sources are asked about each title daily.";
    case "tonight":
      return `Nothing on this list fits before ${clock(views?.tonight_ends ?? 1410)}.`;
    case "mood":
      if (mood === null) return "Choose a mood above.";
      return views?.mood === null
        ? "Matching a mood needs search by meaning, which is not set up yet: Settings, Search."
        : "Nothing on this list is close to that mood.";
    case "hard":
      return "Every title the sources were asked about was found.";
    case "new":
      return "Nothing on this list has become available in the last two weeks.";
    default:
      return "";
  }
}
