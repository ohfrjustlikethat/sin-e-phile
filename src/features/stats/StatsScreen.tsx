import { useState } from "react";
import { useMutation, useQuery } from "@tanstack/react-query";
import { Button, Skeleton, starWords } from "@/design-system";
import { useProfiles } from "@/features/profiles/useProfiles";
import { commands, type StatsView } from "@/lib/ipc";
import { useUi } from "@/lib/store";
import { filmCard, render, yearCard, type CardLine } from "./shareCard";

async function ok<T>(p: Promise<{ status: "ok"; data: T } | { status: "error"; error: string }>) {
  const r = await p;
  if (r.status === "error") throw new Error(r.error);
  return r.data;
}

const MONTHS = ["J", "F", "M", "A", "M", "J", "J", "A", "S", "O", "N", "D"];

function gb(bytes: number): string {
  return `${(bytes / 1024 ** 3).toFixed(bytes > 100 * 1024 ** 3 ? 0 : 1)} GB`;
}

/**
 * Watch stats (Phase 20, ADR-0043): a private page of hours watched, the directors and decades returned to, and the
 * year in film; what is on this PC by resolution and codec (Appendix F, I32); and a share card of the year or of a
 * film rated (I61), saved as an image. Kept on this PC: nothing here leaves it.
 */
export function StatsScreen() {
  const { active } = useProfiles();
  const name = active?.name ?? "You";
  const [year, setYear] = useState(new Date().getFullYear());
  const stats = useQuery({ queryKey: ["watch-stats", year], queryFn: () => ok(commands.watchStats(year)) });
  const openPerson = useUi((s) => s.openPerson);
  const save = useMutation({
    mutationFn: async ({ lines, file }: { lines: CardLine[]; file: string }) => {
      const png = await render(lines);
      if (!png) throw new Error("This window cannot draw the card.");
      return ok(commands.saveShareCard(Array.from(png), file));
    },
  });
  const s = stats.data;
  // Somebody who only reads here is shown what they read, not a page of noughts above it.
  const watched = !s?.read || s.films + s.episodes + (s.hours ?? 0) > 0;
  return (
    <article className="max-w-[960px] px-16 pt-6 pb-24">
      <h1 className="font-serif text-[56px] leading-none tracking-[-0.015em] text-ink">{name}&apos;s watching</h1>
      <p className="mt-5 max-w-[60ch] text-[15px] text-ink-muted">Kept on this PC. Nothing here leaves it unless you save a card.</p>
      {stats.isPending && <Skeleton className="mt-10 h-[320px] w-full" />}
      {stats.isError && <p className="mt-10 text-sm text-danger">{stats.error.message}</p>}
      {s && (
        <>
          {watched && (
            <>
              <dl className="mt-10 grid grid-cols-3 gap-8 border-y border-line-subtle py-8">
                <Figure label="Hours watched" value={Math.round(s.hours ?? 0).toLocaleString()} />
                <Figure label="Films" value={s.films.toLocaleString()} />
                <Figure label="Episodes" value={s.episodes.toLocaleString()} />
              </dl>
              <Year s={s} year={year} setYear={setYear} name={name} onCard={(lines, file) => save.mutate({ lines, file })} />
              <section aria-label="Directors you return to" className="mt-14">
                <h2 className="label mb-4">Directors you return to</h2>
                {s.directors.length === 0 ? (
                  <p className="text-[15px] text-ink-muted">No director twice yet.</p>
                ) : (
                  <ol className="flex flex-col">
                    {s.directors.map((d, i) => (
                      <li key={d.person_id} className="flex items-baseline gap-4 border-b border-line-subtle py-2">
                        <span className="w-8 text-right font-mono text-[13px] tabular-nums text-ink-faint">{String(i + 1).padStart(2, "0")}</span>
                        <button type="button" onClick={() => openPerson(d.person_id, d.name)} className="font-serif text-[20px] text-ink hover:underline">
                          {d.name}
                        </button>
                        <span className="text-[13px] text-ink-muted">{d.films} films</span>
                      </li>
                    ))}
                  </ol>
                )}
              </section>
              <section aria-label="Decades" className="mt-14">
                <h2 className="label mb-4">The decades you watch</h2>
                <Bars items={s.decades.map((d) => [`${d.decade}s`, d.titles] as [string, number])} />
              </section>
            </>
          )}
          {s.read && <Read read={s.read} year={year} />}
          <section aria-label="On this PC" className="mt-14">
            <h2 className="label mb-4">On this PC</h2>
            {s.shelves.length === 0 ? (
              <p className="text-[15px] text-ink-muted">No films or episodes on it yet. Settings, Library adds a folder of them.</p>
            ) : (
              <table className="w-full text-left text-[14px]">
                <thead className="text-ink-muted">
                  <tr className="border-b border-line-subtle">
                    <th className="py-2 font-normal">Resolution</th>
                    <th className="py-2 font-normal">Codec</th>
                    <th className="py-2 text-right font-normal">Files</th>
                    <th className="py-2 text-right font-normal">Size</th>
                    <th className="py-2 text-right font-normal">Hours</th>
                  </tr>
                </thead>
                <tbody className="tabular-nums text-ink">
                  {s.shelves.map((x) => (
                    <tr key={`${x.resolution}-${x.codec}`} className="border-b border-line-subtle">
                      <td className="py-2">{x.resolution}</td>
                      <td className="py-2 uppercase">{x.codec}</td>
                      <td className="py-2 text-right">{x.files}</td>
                      <td className="py-2 text-right">{gb(x.bytes ?? 0)}</td>
                      <td className="py-2 text-right">{Math.round(x.hours ?? 0)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </section>
        </>
      )}
      {save.data && (
        <p role="status" className="mt-6 text-[13px] text-ink">
          Saved to {save.data}{" "}
          <button type="button" className="underline" onClick={() => void commands.showExport(save.data!)}>
            Show in Explorer
          </button>
        </p>
      )}
      {save.isError && <p role="alert" className="mt-6 text-[13px] text-danger">{save.error.message}</p>}
    </article>
  );
}

/** What was read (Phase 26), for somebody who reads here. */
function Read({ read, year }: { read: NonNullable<StatsView["read"]>; year: number }) {
  return (
    <section aria-label="Reading" className="mt-14">
      <h2 className="font-serif text-[34px] text-ink">Reading</h2>
      <dl className="mt-6 grid grid-cols-3 gap-8 border-y border-line-subtle py-8">
        <Figure label="Hours read" value={Math.round(read.hours ?? 0).toLocaleString()} />
        <Figure label="Manga, comics and books" value={read.works.toLocaleString()} />
        <Figure label="Volumes and chapters" value={read.parts.toLocaleString()} />
      </dl>
      <p className="mt-4 text-[15px] text-ink-muted">
        {read.year_parts > 0 ? `${read.year_parts.toLocaleString()} finished in ${year}. ` : ""}
        {read.makers.length > 0 ? `Most of it by ${read.makers.map((m) => `${m.name} (${m.works})`).join(", ")}.` : ""}
      </p>
    </section>
  );
}

function Figure({ label, value }: { label: string; value: string }) {
  return (
    <div>
      <dt className="label">{label}</dt>
      <dd className="mt-2 font-serif text-[48px] leading-none tabular-nums text-ink">{value}</dd>
    </div>
  );
}

/** Flat bars, oxblood on the line colour, each labelled and counted: no gradient (§9.0). */
function Bars({ items }: { items: [string, number][] }) {
  const most = Math.max(1, ...items.map((i) => i[1]));
  return (
    <ul className="flex flex-col gap-1.5">
      {items.map(([label, n]) => (
        <li key={label} className="grid items-center gap-4 text-[13px]" style={{ gridTemplateColumns: "72px 1fr 40px" }}>
          <span className="text-ink-muted">{label}</span>
          <span className="h-2 bg-line-subtle">
            <span className="block h-2 bg-oxblood-bright" style={{ width: `${(n / most) * 100}%` }} />
          </span>
          <span className="text-right tabular-nums text-ink">{n}</span>
        </li>
      ))}
    </ul>
  );
}

function Year({
  s,
  year,
  setYear,
  name,
  onCard,
}: {
  s: StatsView;
  year: number;
  setYear: (y: number) => void;
  name: string;
  onCard: (lines: CardLine[], file: string) => void;
}) {
  const y = s.year;
  const most = Math.max(1, ...y.by_month);
  return (
    <section aria-label={`${year} in film`} className="mt-14">
      <div className="flex items-baseline justify-between gap-4">
        <h2 className="font-serif text-[34px] text-ink">{year} in film</h2>
        <div className="flex gap-2">
          <Button size="sm" variant="ghost" onClick={() => setYear(year - 1)}>
            {year - 1}
          </Button>
          {year < new Date().getFullYear() && (
            <Button size="sm" variant="ghost" onClick={() => setYear(year + 1)}>
              {year + 1}
            </Button>
          )}
        </div>
      </div>
      <p className="mt-3 text-[15px] text-ink-muted">
        {y.films} {y.films === 1 ? "film" : "films"}, {y.first_time} for the first time, in {Math.round(y.hours ?? 0)} hours
        {y.episodes > 0 ? `, and ${y.episodes} episodes` : ""}.
        {y.top_genre ? ` Mostly ${y.top_genre.toLowerCase()}` : ""}
        {y.top_country ? `${y.top_genre ? "," : " Mostly"} from ${y.top_country}` : ""}
        {y.top_genre || y.top_country ? "." : ""}
        {y.oldest ? ` The oldest: ${y.oldest.title} (${y.oldest.year ?? "?"}).` : ""}
      </p>
      <ol aria-label="Films each month" className="mt-6 flex h-24 items-end gap-2">
        {y.by_month.map((n, i) => (
          <li key={i} className="flex flex-1 flex-col items-center gap-1" aria-label={`${MONTHS[i]}: ${n}`}>
            <span className="w-full bg-oxblood-bright" style={{ height: `${(n / most) * 72}px` }} />
            <span className="text-[11px] text-ink-faint">{MONTHS[i]}</span>
          </li>
        ))}
      </ol>
      {y.best.length > 0 && (
        <div className="mt-8">
          <h3 className="label mb-3">Rated highest</h3>
          <ul className="flex flex-col">
            {y.best.map((b) => (
              <li key={b.card.id} className="flex items-baseline gap-4 border-b border-line-subtle py-2">
                <span className="font-serif text-[19px] text-ink">{b.card.title}</span>
                <span className="text-[13px] text-ink-muted">{starWords(b.halves)}</span>
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() =>
                    onCard(filmCard({ title: b.card.title, year: b.card.year, madeBy: b.card.made_by, halves: b.halves, name }), b.card.title)
                  }
                >
                  Save as a card
                </Button>
              </li>
            ))}
          </ul>
        </div>
      )}
      <div className="mt-6">
        <Button
          variant="secondary"
          size="sm"
          disabled={y.films === 0}
          onClick={() =>
            onCard(
              yearCard({ name, year, films: y.films, firstTime: y.first_time, hours: y.hours ?? 0, topGenre: y.top_genre, best: y.best.map((b) => b.card.title) }),
              `${year} in film`,
            )
          }
        >
          Save {year} as a card
        </Button>
      </div>
    </section>
  );
}
