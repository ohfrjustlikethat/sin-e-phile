import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type ListEntryView } from "@/lib/ipc";

/**
 * A profile's lists (Phase 20, 20.1): the Watchlist (`null`) and named lists by id. Every key starts with
 * ["watchlist"], so whatever already invalidated the Watchlist (the title page, Watched) refreshes every list too.
 */

export async function ok<T>(p: Promise<{ status: "ok"; data: T } | { status: "error"; error: string }>) {
  const r = await p;
  if (r.status === "error") throw new Error(r.error);
  return r.data;
}

export type ListId = number | null;

export const LISTS = ["watchlist", "lists"] as const;
export const entriesKey = (list: ListId) => ["watchlist", "entries", list ?? "watchlist"] as const;
const HOME = ["home"];

export function useLists() {
  return useQuery({ queryKey: LISTS, queryFn: () => ok(commands.lists()) });
}

export function useEntries(list: ListId) {
  return useQuery({ queryKey: entriesKey(list), queryFn: () => ok(commands.listEntries(list)) });
}

/** `to` places `from` among the others: the order after a move, as the list will store it. */
export function moved(entries: ListEntryView[], id: number, to: number): ListEntryView[] {
  const from = entries.findIndex((e) => e.card.id === id);
  const it = entries[from];
  if (!it) return entries;
  const rest = entries.filter((_, i) => i !== from);
  rest.splice(Math.max(0, Math.min(rest.length, to)), 0, it);
  return rest;
}

/** Move a title on a list, shown at once and stored after; a failure puts the stored order back. */
export function useMove(list: ListId) {
  const client = useQueryClient();
  const key = entriesKey(list);
  return useMutation({
    mutationFn: ({ id, to }: { id: number; to: number }) => ok(commands.moveInList(list, id, to)),
    onMutate: async ({ id, to }) => {
      await client.cancelQueries({ queryKey: key });
      const before = client.getQueryData<ListEntryView[]>(key);
      if (before) client.setQueryData(key, moved(before, id, to));
      return { before };
    },
    onError: (_e, _v, context) => {
      if (context?.before) client.setQueryData(key, context.before);
    },
    onSettled: () => {
      void client.invalidateQueries({ queryKey: key });
      // Home's watchlist rail follows the Watchlist's order.
      if (list === null) void client.invalidateQueries({ queryKey: HOME });
    },
  });
}

/** Priority and note for one title on a list; its tags, which are the profile's for that title everywhere. */
export function useEdit(list: ListId) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: async (e: { id: number; priority: number; note: string | null; tags?: string[] }) => {
      await ok(commands.setListEntry(list, e.id, e.priority, e.note));
      if (e.tags) await ok(commands.setTitleTags(e.id, e.tags));
    },
    onSettled: () => void client.invalidateQueries({ queryKey: ["watchlist"] }),
  });
}

/** Take a title off a list: the Watchlist's own command for it, or the named list's. */
export function useRemove(list: ListId) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (id: number) =>
      list === null ? ok(commands.setWatchlisted(id, false)) : ok(commands.removeFromList(list, id)),
    onSettled: (_r, _e, id) => {
      void client.invalidateQueries({ queryKey: ["watchlist"] });
      void client.invalidateQueries({ queryKey: ["watchlisted", id] });
      void client.invalidateQueries({ queryKey: ["title-lists", id] });
      if (list === null) void client.invalidateQueries({ queryKey: HOME });
    },
  });
}

/** "Noir, date night" to ["Noir", "date night"]: commas part tags, blanks are dropped. */
export function parseTags(text: string): string[] {
  const seen = new Set<string>();
  return text
    .split(",")
    .map((t) => t.trim())
    .filter((t) => t && !seen.has(t.toLowerCase()) && seen.add(t.toLowerCase()));
}

export const PRIORITY_WORDS = ["No priority", "Low priority", "Priority", "Top priority"] as const;
