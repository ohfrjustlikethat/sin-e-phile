import { useEffect } from "react";
import { keepPreviousData, useQueries, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type LiveAsk, type LiveChannelView, type ProgrammeView } from "@/lib/ipc";
import { onEvent } from "@/lib/events";
import { CHANNELS, HOURS, joined, stretches } from "./guide";

/** What the Live screens ask for, in one place, so that a change anywhere refreshes all of it. */

export async function ok<T>(p: Promise<{ status: "ok"; data: T } | { status: "error"; error: string }>) {
  const r = await p;
  if (r.status === "error") throw new Error(r.error);
  return r.data;
}

export const LIVE = ["live"] as const;
const SOURCES = [...LIVE, "sources"] as const;
const RECORDINGS = [...LIVE, "recordings"] as const;

/** Refresh everything of Live's when the backend says that something changed, wherever it is shown. */
export function useLiveChanges() {
  const client = useQueryClient();
  useEffect(() => {
    let queued = 0;
    // A thousand channels checked say so a thousand times.
    const soon = (key: readonly string[]) => () => {
      window.clearTimeout(queued);
      queued = window.setTimeout(() => void client.invalidateQueries({ queryKey: key }), 250);
    };
    const offs = [onEvent("live-changed", soon(LIVE)), onEvent("live-recordings", () => void client.invalidateQueries({ queryKey: RECORDINGS }))];
    return () => {
      window.clearTimeout(queued);
      offs.forEach((off) => off());
    };
  }, [client]);
}

export const useSources = () => useQuery({ queryKey: SOURCES, queryFn: () => ok(commands.liveSources()) });
export const useCounts = () => useQuery({ queryKey: [...LIVE, "counts"], queryFn: () => ok(commands.liveCounts()) });
export const useRecordings = () => useQuery({ queryKey: RECORDINGS, queryFn: () => ok(commands.liveRecordings()) });
export const useTonight = () =>
  useQuery({ queryKey: [...LIVE, "tonight"], queryFn: () => ok(commands.liveTonight()), staleTime: 10 * 60_000 });

/** Channels are asked for fifty at a time. */
const PAGE = 50;

/** The channels between two places of what is asked for, and how many there are. A row not here yet is undefined. */
export function useChannels(ask: LiveAsk, from: number, to: number) {
  const pages = stretches(from, Math.max(to, from + 1), PAGE);
  // How many there are comes with every page; the first is always one of them, or was.
  const first = useQuery({
    queryKey: [...LIVE, "page", ask, 0],
    queryFn: () => ok(commands.livePage(ask, 0, PAGE)),
    placeholderData: keepPreviousData,
    refetchInterval: 60_000,
  });
  const rest = useQueries({
    queries: pages
      .filter((p) => p > 0)
      .map((p) => ({
        queryKey: [...LIVE, "page", ask, p],
        queryFn: () => ok(commands.livePage(ask, p * PAGE, PAGE)),
        refetchInterval: 60_000,
      })),
  });
  const rows = new Map<number, LiveChannelView>();
  const hold = (page: { from: number; channels: LiveChannelView[] } | undefined) =>
    page?.channels.forEach((c, i) => rows.set(page.from + i, c));
  hold(first.data);
  rest.forEach((q) => hold(q.data));
  return { total: first.data?.total ?? null, at: (i: number) => rows.get(i), error: first.error, fresh: !first.isPlaceholderData };
}

/** What some channels show between two moments, by channel. */
export function useProgrammes(ids: number[], from: number, until: number): (channel: number) => ProgrammeView[] {
  const groups: number[][] = [];
  for (let i = 0; i < ids.length; i += CHANNELS) groups.push(ids.slice(i, i + CHANNELS));
  const asked = groups.flatMap((group) => stretches(from, until, HOURS).map((s) => ({ group, s })));
  const found = useQueries({
    queries: asked.map(({ group, s }) => ({
      queryKey: [...LIVE, "guide", group.join(), s],
      queryFn: () => ok(commands.liveGuide(group, s * HOURS, (s + 1) * HOURS)),
      staleTime: 5 * 60_000,
    })),
  });
  const parts = new Map<number, ProgrammeView[][]>();
  for (const q of found) {
    for (const row of q.data ?? []) parts.set(row.channel_id, [...(parts.get(row.channel_id) ?? []), row.programmes]);
  }
  return (channel) => joined(parts.get(channel) ?? []);
}
