import { useQuery } from "@tanstack/react-query";
import { Skeleton } from "@/design-system";
import { commands } from "@/lib/ipc";
import { useUi } from "@/lib/store";
import { ok } from "./lists";

/** A day and time in the viewer's own words and zone: "Friday 27 December, 16:30". */
export function airsWhen(secs: number): string {
  return new Date(secs * 1000).toLocaleString(undefined, { weekday: "long", day: "numeric", month: "long", hour: "2-digit", minute: "2-digit" });
}

/**
 * Upcoming (Appendix F, I47): for the shows followed (by the Follow button, or by being on this PC, on the watchlist,
 * or begun), the next airings where AniList schedules them, soonest first, and the episodes new to the catalogue this
 * month. The catalogue itself has no air dates, so a show without a schedule shows only when its episodes arrive.
 */
export function Upcoming() {
  const openDetail = useUi((s) => s.openDetail);
  const q = useQuery({ queryKey: ["upcoming"], queryFn: () => ok(commands.upcoming()), staleTime: 60_000 });
  if (q.isPending) return <Skeleton className="h-[240px] w-full max-w-[1120px]" />;
  if (q.isError) return <p className="text-sm text-ink-muted">{q.error.message}</p>;
  const { next, new: fresh } = q.data;
  return (
    <div className="max-w-[1120px]">
      <h1 className="font-display text-[34px] font-extrabold leading-none tracking-[-0.02em] text-ink">Upcoming</h1>
      <p className="label mt-3">The shows you follow: on Follow, on this PC, on your watchlist, or begun</p>
      <section aria-label="Next to air" className="mt-8">
        <h2 className="label mb-3">Next to air</h2>
        {next.length === 0 ? (
          <p className="max-w-[60ch] text-[15px] text-ink-muted">
            Nothing scheduled. Dates come from AniList for anime; other shows appear below as their episodes arrive.
          </p>
        ) : (
          <ol className="border-t border-line-subtle">
            {next.map((a) => (
              <li key={`${a.card.id}-${a.episode}`} className="grid items-baseline gap-x-5 border-b border-line-subtle py-3" style={{ gridTemplateColumns: "minmax(0,16rem) minmax(0,1fr) auto" }}>
                <span className="text-[13px] tabular-nums text-ink-muted">{airsWhen(a.airs_at ?? 0)}</span>
                <button type="button" onClick={() => openDetail(a.card.id)} data-focus-key={`title-${a.card.id}`} className="truncate text-left font-serif text-[19px] text-ink hover:underline">
                  {a.card.title}
                </button>
                <span className="text-[13px] text-ink-muted">Episode {a.episode}</span>
              </li>
            ))}
          </ol>
        )}
      </section>
      <section aria-label="New this month" className="mt-10">
        <h2 className="label mb-3">New this month</h2>
        {fresh.length === 0 ? (
          <p className="text-[15px] text-ink-muted">No new episodes of your shows this month.</p>
        ) : (
          <ol className="border-t border-line-subtle">
            {fresh.map((n) => (
              <li key={n.card.id} className="flex items-baseline justify-between gap-5 border-b border-line-subtle py-3">
                <button type="button" onClick={() => openDetail(n.card.id)} data-focus-key={`title-${n.card.id}`} className="truncate text-left font-serif text-[19px] text-ink hover:underline">
                  {n.card.title}
                </button>
                <span className="text-[13px] text-ink-muted">{n.label}</span>
              </li>
            ))}
          </ol>
        )}
      </section>
    </div>
  );
}
