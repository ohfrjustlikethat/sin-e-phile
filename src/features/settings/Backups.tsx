import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "@/design-system";
import { commands, type RestoredView } from "@/lib/ipc";

async function ok<T>(p: Promise<{ status: "ok"; data: T } | { status: "error"; error: string }>) {
  const r = await p;
  if (r.status === "error") throw new Error(r.error);
  return r.data;
}

const KEY = ["backups"];

function day(d: string): string {
  return new Date(`${d}T12:00:00Z`).toLocaleDateString(undefined, { weekday: "long", day: "numeric", month: "long" });
}

export function restoredLine(r: RestoredView): string {
  const parts = [`${r.watches} watches`, `${r.ratings} ratings`, `${r.watchlist} on the watchlist`, `${r.lists} lists`];
  return `${r.profile}: ${parts.join(", ")}${r.unmatched ? `; ${r.unmatched} not in this catalogue` : ""}`;
}

/**
 * Back up and restore (Appendix F, I58), in Settings, About: the launch's check of the database, a copy of every
 * profile made each day (the newest seven kept), a backup written where the person chooses, and a restore from either.
 * A restore adds what the backup holds to each profile by name; it never removes anything. Keys and PINs are never in a
 * backup: they are wrapped for this PC alone.
 */
export function Backups() {
  const client = useQueryClient();
  const view = useQuery({ queryKey: KEY, queryFn: () => ok(commands.backups()) });
  const now = useMutation({ mutationFn: () => ok(commands.backUpNow()) });
  const restore = useMutation({
    mutationFn: (path: string | null) => ok(commands.restoreBackup(path)),
    onSuccess: () => void client.invalidateQueries(),
  });
  const v = view.data;
  const problems = v?.integrity ?? null;
  return (
    <section aria-label="Backups" className="mb-10 border-b border-line-subtle pb-8">
      <h2 className="mb-2 font-serif text-[26px] text-ink">Backups</h2>
      {problems !== null && (
        <p className={`mb-3 text-[13px] ${problems.length ? "text-danger" : "text-ink-muted"}`}>
          {problems.length
            ? `The database failed its check at launch (${problems[0]}). Restore the newest copy below, or a backup of your own.`
            : "The database checked sound at launch."}
        </p>
      )}
      <p className="mb-4 max-w-[62ch] text-[13px] leading-relaxed text-ink-muted">
        Every profile&apos;s history, ratings, watchlist, lists, tags and settings, never the catalogue and never a key
        or PIN. A copy is made each day and the newest seven are kept. A restore adds a backup to each profile by its
        name, and removes nothing.
      </p>
      <div className="mb-4 flex flex-wrap gap-3">
        <Button variant="secondary" size="sm" onClick={() => now.mutate()} disabled={now.isPending}>
          Back up now…
        </Button>
        <Button variant="ghost" size="sm" onClick={() => restore.mutate(null)} disabled={restore.isPending}>
          Restore from a file…
        </Button>
      </div>
      {v && v.copies.length > 0 && (
        <ul aria-label="Daily copies" className="max-w-[640px] text-[13px]">
          {v.copies.map((c) => (
            <li key={c.day} className="flex items-baseline justify-between gap-4 border-b border-line-subtle py-1.5">
              <span className="text-ink">{day(c.day)}</span>
              <span className="tabular-nums text-ink-muted">{Math.max(1, Math.round((c.bytes ?? 0) / 1024))} KB</span>
              <Button size="sm" variant="ghost" onClick={() => restore.mutate(c.path)} disabled={restore.isPending} aria-label={`Restore the copy of ${day(c.day)}`}>
                Restore
              </Button>
            </li>
          ))}
        </ul>
      )}
      {now.data && <p role="status" className="mt-3 text-[13px] text-ink">Saved to {now.data}</p>}
      {restore.data && restore.data.length > 0 && (
        <ul role="status" className="mt-3 text-[13px] text-ink">
          {restore.data.map((r) => (
            <li key={r.profile}>{restoredLine(r)}</li>
          ))}
        </ul>
      )}
      {(now.isError || restore.isError) && (
        <p role="alert" className="mt-3 text-[13px] text-danger">
          {(now.error ?? restore.error)?.message}
        </p>
      )}
    </section>
  );
}
