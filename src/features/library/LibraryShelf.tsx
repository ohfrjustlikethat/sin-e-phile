import { useEffect } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { TitleRail } from "@/features/home/TitleRail";
import { onEvent } from "@/lib/events";
import { commands } from "@/lib/ipc";
import { BrowseIndex } from "./BrowseIndex";

/**
 * The Films and TV Shows pages (Phase 16; the index since Phase 19, ADR-0058): Continue watching of this page's kind
 * first, then the whole catalogue as one index, filtered on the left, sorted and paged. What is on this PC is one of
 * its filters, so neither tab is ever empty and any title opens its page with streams (the author's brief item 9).
 */

async function ok<T>(p: Promise<{ status: "ok"; data: T } | { status: "error"; error: string }>) {
  const r = await p;
  if (r.status === "error") throw new Error(r.error);
  return r.data;
}

export const LIBRARY_TITLES = (shows: boolean) => ["library-titles", shows];
export const CATALOGUE_RAILS = (shows: boolean) => ["catalogue-rails", shows];
export const CONTINUE = (shows: boolean) => ["continue-watching", shows];

export function LibraryShelf({ shows }: { shows: boolean }) {
  // At the very top, only this page's kind (the author's round 8); not there when there is nothing to continue.
  const going = useQuery({ queryKey: CONTINUE(shows), queryFn: () => ok(commands.continueWatching(shows)) });
  // A finished scan, or a file that changed: what is on this PC shows at once, as Home does.
  const client = useQueryClient();
  useEffect(() => {
    const again = () => void client.invalidateQueries({ queryKey: ["browse"] });
    const offs = [
      onEvent<number>("library-changed", again),
      onEvent<{ phase: string }>("library-scan", (e) => {
        if (e.phase === "done") again();
      }),
    ];
    return () => offs.forEach((off) => off());
  }, [client]);

  return (
    <div className="flex flex-col gap-12 pb-24">
      {(going.data?.length ?? 0) > 0 && (
        <div className="pt-10">
          <TitleRail
            rail={{ key: "continue", title: "Continue watching", items: going.data! }}
            lead={false}
            why=""
            shows={shows}
          />
        </div>
      )}
      {/* ADR-0058: the catalogue as one index, filtered, sorted and paged; what is on this PC is one of its filters. */}
      <BrowseIndex shows={shows} />
    </div>
  );
}
