import { useEffect, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "@/design-system";
import { onEvent } from "@/lib/events";
import { toast } from "@/lib/toast";
import { commands, type DuplicateView, type HealthFileView, type HealthProgress } from "@/lib/ipc";

async function ok<T>(p: Promise<{ status: "ok"; data: T } | { status: "error"; error: string }>) {
  const r = await p;
  if (r.status === "error") throw new Error(r.error);
  return r.data;
}

const KEY = ["library-health"];

/** "episode 4", "episodes 4 and 5", "episodes 4, 5 and 7". */
export function episodesLine(n: number[]): string {
  if (n.length === 1) return `episode ${n[0]}`;
  return `episodes ${n.slice(0, -1).join(", ")} and ${n[n.length - 1]}`;
}

/**
 * Appendix F, I27, in Settings, Library: second copies of a title (and which is the better), episodes missing from a
 * season between ones here, and files that will not play. Whether a file plays is known once it is checked, which
 * "Check every file" does for the ones never probed.
 */
export function LibraryHealth() {
  const client = useQueryClient();
  const health = useQuery({ queryKey: KEY, queryFn: () => ok(commands.libraryHealth()) });
  const [progress, setProgress] = useState<HealthProgress | null>(null);
  useEffect(() => onEvent<HealthProgress>("library-health", setProgress), []);

  const checkAll = useMutation({
    mutationFn: () => ok(commands.libraryCheckFiles()),
    onSuccess: (n) => {
      setProgress(null);
      toast(`${n.toLocaleString()} ${n === 1 ? "file" : "files"} checked.`);
      void client.invalidateQueries({ queryKey: KEY });
    },
    onError: (e) => {
      setProgress(null);
      toast(e.message, "danger");
    },
  });

  const h = health.data;
  if (!h) return null;
  const clean = h.duplicates.length === 0 && h.gaps.length === 0 && h.unplayable.length === 0;

  return (
    <div role="group" aria-label="Library health" className="mt-9 flex flex-col items-start gap-3">
      <h3 className="text-[13px] text-ink">Library health</h3>
      <p className="-mt-2 text-[11px] leading-relaxed text-ink-faint">
        Second copies of a title, episodes missing between ones you have, and files that will not play.
      </p>

      {h.unprobed > 0 && (
        <div className="flex flex-col items-start gap-2">
          <p className="text-sm text-ink-muted">
            {checkAll.isPending && progress
              ? `Checking ${progress.done.toLocaleString()} of ${progress.of.toLocaleString()}…`
              : `${h.unprobed.toLocaleString()} ${h.unprobed === 1 ? "file has" : "files have"} not been checked yet, so whether ${h.unprobed === 1 ? "it plays" : "they play"} is not known.`}
          </p>
          <Button variant="secondary" size="sm" onClick={() => checkAll.mutate()} disabled={checkAll.isPending}>
            Check every file
          </Button>
        </div>
      )}

      {clean && h.unprobed === 0 && (
        <p className="text-sm text-ink-muted">Nothing to fix: no second copies, no gaps, and every file plays.</p>
      )}

      {h.duplicates.length > 0 && (
        <ul aria-label="Second copies" className="flex w-full flex-col gap-4">
          {h.duplicates.map((d) => (
            <Duplicate key={d.keep.id} d={d} />
          ))}
        </ul>
      )}

      {h.gaps.length > 0 && (
        <ul aria-label="Episodes missing" className="flex flex-col gap-1">
          {h.gaps.map((g) => (
            <li key={`${g.title}-${g.season}`} className="text-sm text-ink">
              {g.title}, season {g.season}: {episodesLine(g.missing)} {g.missing.length === 1 ? "is" : "are"} not on
              this PC.
            </li>
          ))}
        </ul>
      )}

      {h.unplayable.length > 0 && (
        <ul aria-label="Files that will not play" className="flex flex-col gap-1">
          {h.unplayable.map((f) => (
            <li key={f.id} className="text-sm text-ink">
              <span className="break-all">{f.path}</span>
              <span className="text-ink-faint">: no picture or length could be read from it.</span>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

function Duplicate({ d }: { d: DuplicateView }) {
  return (
    <li className="flex flex-col items-start gap-1.5 border-t border-line-subtle pt-3">
      <p className="text-sm text-ink">{d.title}</p>
      <p className="text-[12px] text-ink-muted">
        Keeping the better copy, {d.keep.about}: <span className="break-all text-ink-faint">{d.keep.path}</span>
      </p>
      {d.others.map((o) => (
        <OtherCopy key={o.id} copy={o} />
      ))}
    </li>
  );
}

function OtherCopy({ copy }: { copy: HealthFileView }) {
  const client = useQueryClient();
  const [asking, setAsking] = useState(false);
  const remove = useMutation({
    mutationFn: () => ok(commands.libraryRemoveCopy(copy.id)),
    onSuccess: () => {
      toast("Moved to the Recycle Bin.");
      void client.invalidateQueries({ queryKey: KEY });
    },
    onError: (e) => toast(`Not moved: ${e.message}`, "danger"),
  });
  return (
    <div className="flex flex-col items-start gap-1.5">
      <p className="text-[12px] text-ink-muted">
        The other, {copy.about}: <span className="break-all text-ink-faint">{copy.path}</span>
      </p>
      {asking ? (
        <div className="flex flex-wrap items-center gap-2">
          <span className="text-[12px] text-ink-muted">Move it to the Recycle Bin? It can be restored from there.</span>
          <Button size="sm" variant="danger" onClick={() => remove.mutate()} disabled={remove.isPending}>
            Move it
          </Button>
          <Button size="sm" variant="ghost" onClick={() => setAsking(false)}>
            Keep both
          </Button>
        </div>
      ) : (
        <Button size="sm" variant="ghost" onClick={() => setAsking(true)}>
          Move this copy to the Recycle Bin…
        </Button>
      )}
    </div>
  );
}
