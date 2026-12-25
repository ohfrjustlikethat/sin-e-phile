import { useMutation } from "@tanstack/react-query";
import { Button } from "@/design-system";
import { commands } from "@/lib/ipc";

async function ok<T>(p: Promise<{ status: "ok"; data: T } | { status: "error"; error: string }>) {
  const r = await p;
  if (r.status === "error") throw new Error(r.error);
  return r.data;
}

/**
 * Write this profile's history for another service (Phase 20, 20.3; docs/specs/sync.md, section 5): a Letterboxd
 * export, which Letterboxd imports and this app reads back the same, or MyAnimeList's XML for anime, which MyAnimeList
 * and AniList import. Windows asks where; the line after says where it went and what Letterboxd cannot hold.
 */
export function ExportHistory() {
  const run = useMutation({ mutationFn: (format: "letterboxd" | "myanimelist") => ok(commands.exportHistory(format)) });
  const saved = run.data;
  return (
    <div className="flex flex-col gap-3">
      <div className="flex flex-wrap gap-3">
        <Button variant="secondary" size="sm" disabled={run.isPending} onClick={() => run.mutate("letterboxd")}>
          Export for Letterboxd
        </Button>
        <Button variant="secondary" size="sm" disabled={run.isPending} onClick={() => run.mutate("myanimelist")}>
          Export for MyAnimeList or AniList
        </Button>
      </div>
      <p className="max-w-[62ch] text-[13px] text-ink-muted">
        Films go to Letterboxd with their watch days, ratings, watchlist, tags and lists. Letterboxd cannot hold the
        Watchlist&apos;s own order, priorities or notes, or a show&apos;s season ratings, so those stay here.
      </p>
      {saved && (
        <p role="status" className="text-[13px] text-ink">
          Saved to {saved}{" "}
          <button type="button" className="underline hover:text-ink" onClick={() => void commands.showExport(saved)}>
            Show in Explorer
          </button>
        </p>
      )}
      {run.isError && (
        <p role="alert" className="text-[13px] text-danger">
          {run.error.message}
        </p>
      )}
    </div>
  );
}
