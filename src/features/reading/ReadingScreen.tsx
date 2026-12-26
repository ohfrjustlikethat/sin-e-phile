import { useRef } from "react";
import { Button, PosterCard, Skeleton, Tabs } from "@/design-system";
import { openSettingsAt } from "@/lib/openSettings";
import { usePageHeight } from "@/lib/pageHeight";
import type { ReadingHome, WorkCard } from "@/lib/ipc";
import { EVERY_WORK, useUi, type ReadingTab } from "@/lib/store";
import { FORM_NAMES, goOn, useReadingChanges, useReadingHome } from "./data";
import { WorkIndex } from "./WorkIndex";
import { WorkRail } from "./WorkRail";

/**
 * Reading (SPEC.md Phase 26): manga, comics and the books films were made from, in the form of every other page
 * (ADR-0058). First what is being read, one press from its page; then what is on this PC, what was saved, and what a
 * taste in films says somebody would read. Beside it, everything there is, filtered and in order.
 */
const TABS = [
  { id: "you", label: "For you" },
  { id: "all", label: "Everything" },
];

export function ReadingScreen() {
  useReadingChanges();
  const tab = useUi((s) => s.readingTab);
  const setTab = useUi((s) => s.setReadingTab);
  const home = useReadingHome();
  const page = useRef<HTMLElement>(null);
  const height = usePageHeight(page);
  const known = home.data?.known ?? 0;
  return (
    <section
      ref={page}
      aria-label="Reading"
      className="grid"
      style={{ gridTemplateColumns: "var(--index-col) minmax(0, 1fr)", minHeight: height }}
    >
      <div className="border-r border-line-subtle" />
      <div className="min-w-0 pt-10 pr-14 pb-24 pl-8">
        <header className="flex flex-wrap items-baseline gap-4">
          <h1 className="font-display text-[40px] font-extrabold leading-none tracking-[-0.04em] text-ink">Reading</h1>
          {known > 0 && <p className="label">{known.toLocaleString()} works</p>}
        </header>
        <div className="mt-6">
          <Tabs tabs={TABS} active={tab} onChange={(id) => setTab(id as ReadingTab)} />
        </div>
        {tab === "all" ? (
          <WorkIndex asking={home.data?.asking ?? false} />
        ) : home.isPending ? (
          <Skeleton className="mt-10 h-[420px] w-full" />
        ) : home.data ? (
          <ForYou home={home.data} />
        ) : (
          <p className="mt-10 text-sm text-ink-muted" role="alert">
            {home.error?.message}
          </p>
        )}
      </div>
    </section>
  );
}

function ForYou({ home }: { home: ReadingHome }) {
  const [now, ...others] = home.going;
  const setWorks = useUi((s) => s.setWorks);
  const setTab = useUi((s) => s.setReadingTab);
  const nothing = home.shelf_total === 0;
  return (
    <>
      {now && <Now work={now} />}
      {nothing && <Begin />}
      <div className="mt-6 flex flex-col gap-4">
        {others.length > 0 && <WorkRail within going name="Also begun" works={others} />}
        {home.shelf.length > 0 && (
          <WorkRail
            within
            name="On your shelf"
            why={`${home.shelf_total.toLocaleString()} on this PC`}
            works={home.shelf}
            onSeeAll={() => {
              setWorks({ ...EVERY_WORK, here: true, order: "title" });
              setTab("all");
            }}
          />
        )}
        {home.saved.length > 0 && <WorkRail within name="Saved to read" works={home.saved} />}
        {home.rails.map((r) => {
          const said = oneReason(r.works);
          const works = said ? r.works.map((w) => ({ ...w, note: null })) : r.works;
          return <WorkRail key={r.key} within name={r.title} why={said ?? WHY[r.key] ?? ""} works={works} />;
        })}
      </div>
      {home.known === 0 && (
        <p className="mt-10 max-w-[60ch] text-sm text-ink-muted" role="status">
          {home.asking
            ? "Finding out what there is to read: manga, comics and the books films were made from. It takes a minute, once."
            : "The list of manga, comics and books has not been fetched yet. It comes once this PC is online."}
        </p>
      )}
    </>
  );
}

const WHY: Record<string, string> = {
  made_from: "Made into films and shows you rated highly",
  taste: "From what you watch",
  manga: "Known in the most languages",
  comics: "Known in the most languages",
  books: "By how many people saw the film",
};

/** The reason every one of them is here, when it is the same one: said once, over them all. */
export function oneReason(works: Pick<WorkCard, "note">[]): string | null {
  const first = works[0]?.note ?? null;
  return works.every((w) => w.note === first) ? first : null;
}

/** What is being read, large, and one press from the page it was left at. */
function Now({ work }: { work: WorkCard }) {
  const openDetail = useUi((s) => s.openDetail);
  const byline = [work.made_by, FORM_NAMES[work.form]].filter(Boolean).join(" · ");
  const percent = work.progress !== null ? Math.max(1, Math.round(work.progress * 100)) : null;
  return (
    <section aria-label="Keep reading" className="mt-10 flex items-end gap-12">
      <div className="w-[214px] shrink-0">
        {work.cover ? (
          <img src={work.cover} alt="" className="block max-h-[320px] w-full rounded-sm border border-line-subtle object-contain" />
        ) : (
          <div aria-hidden inert>
            <PosterCard size="fill" film={{ id: String(work.id), title: work.title, year: work.year ?? 0, director: work.made_by ?? "", kind: "work", form: FORM_NAMES[work.form] }} />
          </div>
        )}
      </div>
      <div className="min-w-0 flex-1 pb-1">
        <p className="border-t border-line-strong pt-3">
          <span className="spine">Keep reading</span>
        </p>
        <h2 className="mt-5 font-serif text-[clamp(40px,4.4vw,76px)] leading-[0.95] tracking-[-0.02em] text-ink">{work.title}</h2>
        {byline && <p className="label mt-4">{byline}</p>}
        {(work.note || percent !== null) && (
          <p className="mt-3 text-[16px] text-ink-muted">
            {[work.note, percent !== null ? `${percent}% read` : null].filter(Boolean).join(", ")}
          </p>
        )}
        {percent !== null && (
          <div className="mt-4 h-[3px] w-[280px] bg-line" aria-hidden>
            <span className="block h-full bg-oxblood-bright" style={{ width: `${percent}%` }} />
          </div>
        )}
        <div className="mt-7 flex gap-3" data-focus-key={`reading-now-${work.id}`}>
          <Button variant="primary" onClick={() => void goOn(work.id)}>
            Go on reading
          </Button>
          <Button variant="secondary" onClick={() => openDetail(work.id)}>
            More
          </Button>
        </div>
      </div>
    </section>
  );
}

/** Nothing here to open yet: what this page does, and the way to begin. */
function Begin() {
  return (
    <section aria-label="Your own books" className="mt-10 flex flex-wrap items-end justify-between gap-x-12 gap-y-6 border-b border-line pb-9">
      <div className="max-w-[62ch]">
        <h2 className="font-serif text-[34px] leading-[1.06] tracking-[-0.01em] text-ink">Read what is already on this PC</h2>
        <p className="mt-3 text-[15px] leading-relaxed text-ink-muted">
          Add the folder your manga, comics or books are in, and they are put in order here, each volume where it belongs.
          CBZ, CBR, CB7, PDF, EPUB, MOBI and AZW3, or a folder of pictures.
        </p>
      </div>
      <Button variant="primary" onClick={() => openSettingsAt("Library")}>
        Add a folder
      </Button>
    </section>
  );
}
