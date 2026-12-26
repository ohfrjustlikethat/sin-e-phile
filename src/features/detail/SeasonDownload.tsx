import { useEffect } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type SeasonFetchView } from "@/lib/ipc";
import { onEvent } from "@/lib/events";
import { usePlaybackChoice } from "@/lib/playbackChoice";
import { ChoiceRow } from "./ChoiceRow";
import { downloadWords, fetchWords } from "./seasonWords";

/**
 * A show's episodes on this PC (Phase 24; Appendix F, I13): the season in one press, and the next few kept here from
 * now on. Each episode is asked of the sources in turn, in the sound and quality chosen, and goes to Downloads.
 */

async function ok<T>(p: Promise<{ status: "ok"; data: T } | { status: "error"; error: string }>) {
  const r = await p;
  if (r.status === "error") throw new Error(r.error);
  return r.data;
}

const KEEP = [0, 1, 3, 5].map((n) => ({ value: String(n), label: n === 0 ? "None" : n === 1 ? "The next one" : `The next ${n}` }));

export function SeasonDownload({
  series, season, toFetch, seen, total, keep,
}: {
  series: number;
  season: number | null;
  toFetch: number;
  seen: number;
  total: number;
  keep: number;
}) {
  const client = useQueryClient();
  const { audio, preferred } = usePlaybackChoice();
  const key = ["season-fetch", series];
  const fetching = useQuery({ queryKey: key, queryFn: () => commands.seasonFetch(series) });
  useEffect(
    () =>
      onEvent<SeasonFetchView>("season-fetch", (f) => {
        client.setQueryData(["season-fetch", f.series], f);
        if (!f.running) void client.invalidateQueries({ queryKey: ["series", f.series] });
      }),
    [client],
  );
  const start = useMutation({
    mutationFn: () => ok(commands.downloadSeason(series, season, audio, preferred)),
    onSuccess: (f) => client.setQueryData(key, f),
  });
  const keeping = useMutation({
    mutationFn: (n: number) => ok(commands.keepNext(series, n, audio, preferred)),
    onSettled: () => {
      void client.invalidateQueries({ queryKey: ["series", series] });
      // Keeping a show's next episodes follows it.
      void client.invalidateQueries({ queryKey: ["followed", series] });
    },
  });
  // What is said is about the season on the page.
  const now = fetching.data?.season === season ? fetching.data : null;
  const kept = keeping.isPending ? keeping.variables : keep;
  return (
    <div className="mb-6 mt-6 flex flex-col gap-6">
      {(toFetch > 0 || now) && (
        <div className="flex flex-wrap items-baseline gap-x-5 gap-y-1">
          {toFetch > 0 && !now?.running && (
            <button
              type="button"
              disabled={start.isPending}
              onClick={() => start.mutate()}
              className="rounded-sm border border-line-strong px-4 py-2 text-[14px] text-ink hover:border-ink disabled:opacity-50"
            >
              {downloadWords(toFetch, seen, total)}
            </button>
          )}
          <p role="status" className="text-[13px] text-ink-muted">
            {start.isError ? start.error.message : now && fetchWords(now)}
          </p>
        </div>
      )}
      <ChoiceRow label="Keep here" choices={KEEP} value={String(kept)} onChange={(v) => keeping.mutate(Number(v))} />
      {kept > 0 && (
        <p className="max-w-[62ch] text-[13px] text-ink-faint">
          {kept === 1 ? "The next episode is" : `The next ${kept} episodes are`} downloaded ahead of you, and the one
          after each you finish. Those you have watched stay until you delete them in Downloads.
        </p>
      )}
    </div>
  );
}
