import { useEffect, useRef, useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Button, EmptyState, Select, Skeleton, TypographicCard } from "@/design-system";
import { POSTER } from "@/design-system/focus/transition";
import { ListsAction } from "@/features/detail/ListsAction";
import { ICONS, RoundAction } from "@/features/detail/RoundAction";
import { TitleRail } from "@/features/home/TitleRail";
import { RateRow } from "@/features/ratings/TitleRating";
import { commands, type FromSources, type WorkCard, type WorkPart, type WorkView } from "@/lib/ipc";
import { openSettingsAt } from "@/lib/openSettings";
import { languageName } from "@/lib/playbackChoice";
import { toast } from "@/lib/toast";
import { useUi } from "@/lib/store";
import { FORM_NAMES, idOf, ok, READING, useFromSources, useLikeIt, useWork } from "./data";
import { audienceSaid } from "./WorkIndex";
import { WorkRail } from "./WorkRail";

/**
 * A work's page (Phase 26), in the form of a film's: what it is, one wide button that opens it where it was left, its
 * parts, and what goes with it: the films and shows made from it, what is like it to watch and to read.
 */
export function WorkScreen({ id }: { id: number }) {
  const work = useWork(id);
  const client = useQueryClient();
  const openBook = useUi((s) => s.openBook);
  // What the person's own sources have is put among what is here as soon as they have said.
  const sources = useFromSources(id);
  const offered = sources.data?.asked ? sources.data : null;
  const v = work.data && offered ? { ...work.data, parts: offered.parts.filter(matters), next: offered.next } : (work.data ?? null);
  const like = useLikeIt(id).data;

  // As on a film's page: the wide button has the focus as the page opens, unless something else has it.
  const main = useRef<HTMLButtonElement>(null);
  const loaded = v !== null;
  const opensSomething = Boolean(v?.next);
  useEffect(() => {
    const at = document.activeElement;
    if (loaded && (!at || at === document.body)) main.current?.focus();
  }, [loaded, opensSomething, id]);

  const again = () => {
    for (const key of [READING, ["watchlisted", id], ["watchlist"], ["home"], ["watch-stats"]]) {
      void client.invalidateQueries({ queryKey: key });
    }
  };
  const save = useMutation({ mutationFn: (on: boolean) => ok(commands.setWatchlisted(id, on)), onSettled: again });
  const mark = useMutation({
    mutationFn: async ({ part, read }: { part: WorkPart | null; read: boolean }) =>
      ok(commands.markRead(part ? await idOf(id, part) : id, part === null, read)),
    onSettled: again,
    onError: (e) => toast(`Not marked: ${e.message}`, "danger"),
  });

  const open = (part: WorkPart) => {
    if (part.id > 0) return openBook(part.id);
    void idOf(id, part)
      .then(openBook)
      .catch((e: Error) => toast(`Not opened: ${e.message}`, "danger"));
  };
  const speak = async (language: string) => {
    const said = await commands.fromSources(id, language);
    if (said.status === "ok") client.setQueryData([...READING, "from-sources", id], said.data);
  };

  if (work.isPending) {
    return (
      <div className="flex items-start gap-14 px-16 pt-14">
        <Skeleton className="h-14 flex-1" />
        <div className="hidden w-[300px] shrink-0 lg:block" style={{ viewTransitionName: POSTER }}>
          <div className="aspect-[2/3] rounded-sm border border-line-subtle bg-surface" />
        </div>
      </div>
    );
  }
  if (!v) return <EmptyState title="Not found" body={work.error?.message ?? "This work is no longer in the catalogue."} />;

  const { card, next } = v;
  const here = v.parts.filter(owned);
  const finished = v.parts.length > 0 && v.parts.every((p) => p.standing === "finished") && !partWay(v);
  const opens = v.parts.find((p) => p.id === next?.part);
  const left = opens?.standing === "begun" && opens.progress !== null ? Math.max(1, Math.round(opens.progress * 100)) : null;
  // The button says which it is; what it is called goes under it.
  const [which, called] = apartName(next?.name ?? "");
  // One file that is the whole of it needs no name of its own.
  const only = v.parts.length === 1;
  const byline = [
    v.makers.map((m) => m.name).join(", ") || null,
    card.year ? (v.ended && v.ended !== card.year ? `${card.year}–${v.ended}` : card.year) : null,
    FORM_NAMES[card.form],
  ].filter(Boolean);

  return (
    <article className="relative">
      <div className="relative flex items-start gap-14 px-16 pt-6 pb-20">
        <div className="min-w-0 max-w-[1100px] flex-1">
          <h1 className="font-serif text-[64px] leading-[0.98] tracking-[-0.015em] text-ink">{card.title}</h1>
          <p className="label mt-5">{byline.join(" · ")}</p>
          <RateRow id={id} />

          <div className="mt-10 max-w-[560px]">
            {next ? (
              <>
                <Button
                  ref={main}
                  variant="primary"
                  size="lg"
                  data-pad-down="work-save"
                  className="h-16 w-full text-[17px]"
                  onClick={() => (opens ? open(opens) : openBook(next.part))}
                >
                  {next.begun ? "Go on" : opens?.standing === "finished" ? "Read again" : "Read"}
                  {!only && `: ${which}`}
                </Button>
                <p className="mt-3 text-sm text-ink-muted">
                  {called && <span className="mr-3 text-ink">{called}</span>}
                  {left !== null ? `${left}% of the way through${only ? "" : ` ${which}`}` : whatIsHere(v)}
                </p>
              </>
            ) : (
              <NotHere work={v} sources={offered} asking={sources.isPending} button={main} />
            )}
          </div>

          <div className="mt-8 flex flex-wrap gap-6" aria-label="Actions">
            <RoundAction
              id="work-save"
              label={v.saved ? "Saved to read" : "Save to read"}
              icon={ICONS.watchlist(v.saved)}
              on={v.saved}
              pressed={v.saved}
              disabled={save.isPending}
              onClick={() => save.mutate(!v.saved)}
            />
            <ListsAction id={id} />
            {v.parts.length > 0 && (
              <RoundAction
                label={finished ? "Read" : "Mark as read"}
                icon={ICONS.watched}
                on={finished}
                pressed={finished}
                disabled={mark.isPending}
                onClick={() => mark.mutate({ part: null, read: !finished })}
              />
            )}
          </div>

          {v.about && (
            <div className="mt-12 max-w-[68ch]">
              <p className="text-[17px] leading-[1.65] text-ink-muted">{v.about}</p>
              {v.article && (
                // The licence asks for the source to be named with the words (CC BY-SA 4.0).
                <p className="mt-3 text-[12px] text-ink-faint">
                  From “{articleName(v.article)}” on Wikipedia, by its writers, under CC BY-SA 4.0
                </p>
              )}
            </div>
          )}

          {!only && v.parts.length > 0 && (
            <Parts
              parts={v.parts}
              sources={offered}
              onOpen={open}
              onLanguage={(l) => void speak(l)}
              onMark={(part) => mark.mutate({ part, read: part.standing !== "finished" })}
            />
          )}
          {here.length > 0 && <FixWork id={id} title={card.title} files={here.length} />}
        </div>
        <aside className="hidden w-[300px] shrink-0 lg:block">
          <Cover card={card} />
          <Facts v={v} here={here.length} />
        </aside>
      </div>
      <div className="flex flex-col pb-16">
        {v.on_screen.length > 0 && (
          <TitleRail rail={{ key: "on_screen", title: "On the screen", items: v.on_screen }} lead={false} why="Made from it" whole />
        )}
        {like && like.to_watch.length > 0 && (
          <TitleRail rail={{ key: "like_to_watch", title: "Like it, to watch", items: like.to_watch }} lead={false} why="By what it is about, and by who loves it" whole />
        )}
        {like && like.to_read.length > 0 && <WorkRail name="Like it, to read" why="By what it is about, and by who loves it" works={like.to_read} />}
      </div>
    </article>
  );
}

const count = (n: number, one: string, many = `${one}s`) => `${n.toLocaleString()} ${n === 1 ? one : many}`;

/** What its parts are, where they are all of one kind: "volume", "chapter", "issue", or else "part". */
export function kindOf(parts: Pick<WorkPart, "name">[]): string {
  const kinds = new Set(parts.map((p) => /^(volume|chapter|issue)\b/i.exec(p.name)?.[1]?.toLowerCase() ?? "part"));
  return kinds.size === 1 ? [...kinds][0]! : "part";
}

type Known = Pick<WorkView, "parts" | "volumes" | "chapters">;

/**
 * The furthest part read that is not on this PC and has nothing read after it: where a list kept elsewhere says
 * somebody is, or a file since deleted.
 */
export function reached(v: Known): WorkPart | null {
  const last = v.parts.filter((p) => p.standing === "finished").at(-1);
  return last && !last.here ? last : null;
}

/** Whether all there is to say of a work is a place in it: chapter 162 read, of a manga that goes on, is not all of it read. */
export function partWay(v: Known): boolean {
  const at = reached(v);
  const said = at && /^(volume|chapter|issue)\s+(\d+)/i.exec(at.name);
  if (!said) return false;
  const all = said[1]!.toLowerCase() === "volume" ? v.volumes : v.chapters;
  return all === null || Number(said[2]) < all;
}

/** "Chapter 93: The Pier" as the number it goes by and the name it has. */
export function apartName(name: string): [string, string | null] {
  const said = /^((?:Volume|Chapter|Issue)s? [\d.–]+): (.+)$/.exec(name);
  return said ? [said[1]!, said[2]!] : [name, null];
}

/** "Chapter 162" in the middle of a sentence; anything else keeps the name it has. */
const midSentence = (name: string) => name.replace(/^(Volume|Chapter|Issue)\b/, (w) => w.toLowerCase());

/** "Tidewater", "Tidewater and Low Tide", "3 of your sources". */
function sourcesOf(parts: WorkPart[]): string {
  const names = [...new Set(parts.flatMap((p) => p.from ?? []))];
  return names.length > 2 ? `${names.length} of your sources` : names.join(" and ");
}

/** One opened once, in another language perhaps, that nobody has now and nobody read, is nothing to list. */
const matters = (p: WorkPart) => p.here || p.from !== null || p.standing !== "unread";

/** A file of the person's own: a chapter fetched to be read is here only for now. */
const owned = (p: WorkPart) => p.here && !p.fetched;

/** "All 12 volumes on this PC", or that the one file is; and how far somebody is who read on elsewhere. */
export function whatIsHere(v: Known): string {
  const all = v.parts.length;
  const here = v.parts.filter(owned);
  const at = reached(v);
  const theirs = v.parts.filter((p) => !owned(p) && p.from);
  if (theirs.length > 0) {
    const from = sourcesOf(theirs);
    const what = here.length === 0 ? `From ${from}` : `${count(here.length, kindOf(here))} on this PC, ${theirs.length.toLocaleString()} more from ${from}`;
    // Read as far as there is to read, and why the button says "again".
    const caughtUp = at && v.parts.every((p) => p.standing === "finished" || !(p.here || p.from));
    return caughtUp ? `${what}. You have read to ${midSentence(at.name)}.` : what;
  }
  // Nobody offers it now, and what was fetched of it is still to be read.
  if (here.length === 0) return `${count(v.parts.filter((p) => p.here).length, kindOf(v.parts))} still here from before`;
  if (all <= 1) return "On this PC";
  if (at) return `${count(here.length, kindOf(here))} on this PC. You have read to ${midSentence(at.name)}.`;
  if (here.length < all) return `${here.length} of ${count(all, kindOf(v.parts))} on this PC`;
  return `${all === 2 ? "Both" : `All ${all.toLocaleString()}`} ${kindOf(v.parts)}s on this PC`;
}

function articleName(address: string): string {
  try {
    return decodeURIComponent(new URL(address).pathname.split("/").at(-1) ?? "").replaceAll("_", " ");
  } catch {
    return "the article";
  }
}

/** Nothing of it here: said plainly, with the one thing that helps. The app sells nothing and names no shop. */
function NotHere({
  work,
  sources,
  asking,
  button,
}: {
  work: WorkView;
  sources: FromSources | null;
  asking: boolean;
  button: React.RefObject<HTMLButtonElement | null>;
}) {
  const at = reached(work);
  // Asking takes seconds only where there is somebody to ask, and is not worth a word before that.
  const [slow, setSlow] = useState(false);
  useEffect(() => {
    if (!asking) return setSlow(false);
    const t = window.setTimeout(() => setSlow(true), 400);
    return () => window.clearTimeout(t);
  }, [asking]);
  if (slow) {
    return (
      <p role="status" className="border-t border-line-strong pt-4 text-[15px] text-ink-muted">
        Not on this PC. Asking your sources for it.
      </p>
    );
  }
  const said = !sources ? "" : sources.silent.length > 0 ? ` ${unanswered(sources.silent)}` : " Your sources do not have it.";
  return (
    <div className="flex flex-wrap items-center gap-x-6 gap-y-3 border-t border-line-strong pt-4">
      <p className="min-w-0 flex-1 basis-[280px] text-[15px] leading-relaxed text-ink-muted">
        {at ? `You have read ${/^(Volume|Chapter|Issue)/.test(at.name) ? `to ${midSentence(at.name)}` : at.name}. ` : ""}Not on
        this PC.{said} When a file of it is in one of your folders, it opens from here.
      </p>
      <Button ref={button} variant="secondary" data-pad-down="work-save" onClick={() => openSettingsAt("Library")}>
        Your folders
      </Button>
    </div>
  );
}

const unanswered = (names: string[]) => (names.length === 1 ? `${names[0]} did not answer.` : `${names.length} of your sources did not answer.`);

function Cover({ card }: { card: WorkCard }) {
  return (
    <div aria-hidden className="pt-2" style={{ viewTransitionName: POSTER }}>
      {card.cover ? (
        <img src={card.cover} alt="" className="block w-full rounded-sm border border-line-subtle" />
      ) : (
        <div className="aspect-[2/3] overflow-hidden rounded-sm border border-line-subtle bg-surface">
          <TypographicCard
            size="lead"
            film={{ id: String(card.id), title: card.title, year: card.year ?? 0, director: card.made_by ?? "", kind: "work", form: FORM_NAMES[card.form] }}
          />
        </div>
      )}
    </div>
  );
}

function Facts({ v, here }: { v: WorkView; here: number }) {
  const openSearch = (name: string) => {
    const ui = useUi.getState();
    ui.setSearchQuery(name);
    ui.searchNow();
  };
  const plain = v.makers.filter((m) => !m.did);
  const rows: [string, React.ReactNode][] = [];
  const names = (makers: WorkView["makers"]) =>
    makers.map((m, i) => (
      <span key={m.name}>
        {i > 0 && ", "}
        <button type="button" className="text-left hover:underline" onClick={() => openSearch(m.name)}>
          {m.name}
        </button>
      </span>
    ));
  for (const did of ["Story", "Art"]) {
    const who = v.makers.filter((m) => m.did === did);
    if (who.length) rows.push([did, names(who)]);
  }
  if (plain.length) rows.push(["By", names(plain)]);
  if (v.audience) rows.push(["Written for", audienceSaid(v.audience)]);
  if (v.genres.length) rows.push(["Genres", v.genres.join(", ")]);
  if (v.volumes) rows.push(["Volumes", v.volumes.toLocaleString()]);
  if (v.chapters) rows.push(["Chapters", v.chapters.toLocaleString()]);
  if (here > 0 && here < v.parts.length && !reached(v)) rows.push(["On this PC", `${here} of ${v.parts.length}`]);
  if (rows.length === 0) return null;
  return (
    <dl data-title-facts className="mt-6 grid grid-cols-[96px_1fr] gap-x-4 gap-y-2.5 text-[13px]">
      {rows.map(([k, said]) => (
        <div key={k} className="contents">
          <dt className="text-ink-faint">{k}</dt>
          <dd className="text-ink">{said}</dd>
        </div>
      ))}
    </dl>
  );
}

/** More than this and covers are a wall: a list of names, in columns, says more. */
const COVERS = 60;

/** Its volumes or chapters, each with how far it was read. X on a pad (or a right click) marks one read. */
function Parts({
  parts,
  sources,
  onOpen,
  onMark,
  onLanguage,
}: {
  parts: WorkPart[];
  sources: FromSources | null;
  onOpen: (part: WorkPart) => void;
  onMark: (part: WorkPart) => void;
  onLanguage: (language: string) => void;
}) {
  const covers = parts.length <= COVERS && parts.some((p) => p.cover);
  const there = (p: WorkPart) => p.here || p.from !== null;
  const online = parts.some((p) => !owned(p) && p.from);
  const said = (p: WorkPart) => {
    if (p.standing === "finished") return "read";
    if (!there(p)) return "not on this PC";
    if (p.progress !== null) return `${Math.max(1, Math.round(p.progress * 100))}% read`;
    // Where some are here and some are not, that is the difference worth saying.
    return !online ? "not read" : owned(p) ? "on this PC" : "";
  };
  const menu = (p: WorkPart) => ({
    onContextMenu: (e: React.MouseEvent) => {
      e.preventDefault();
      onMark(p);
    },
    onKeyDown: (e: React.KeyboardEvent) => {
      if (e.key === "ContextMenu" || (e.shiftKey && e.key === "F10")) {
        e.preventDefault();
        onMark(p);
      }
    },
  });
  return (
    <section className="mt-14" aria-label="Parts">
      <div className="mb-5 flex items-baseline justify-between border-t border-line-strong pt-3">
        <h2 className="label">{count(parts.length, kindOf(parts))}</h2>
        <span className="text-[12px] text-ink-faint">Right click, or X on a controller, marks one read or not</span>
      </div>
      {sources && (sources.languages.length > 1 || sources.silent.length > 0) && (
        <div className="mb-6 flex flex-wrap items-center gap-x-6 gap-y-3">
          {sources.languages.length > 1 && (
            <Select
              aria-label="Read in"
              value={sources.language ?? ""}
              options={sources.languages.map((l) => ({ value: l, label: languageName(l) }))}
              onChange={(e) => onLanguage(e.target.value)}
            />
          )}
          {sources.silent.length > 0 && <p className="text-[13px] text-ink-muted">{unanswered(sources.silent)}</p>}
        </div>
      )}
      {covers ? (
        <ul className="grid gap-x-4 gap-y-6" style={{ gridTemplateColumns: "repeat(auto-fill, minmax(118px, 1fr))" }}>
          {parts.map((p) => (
            <li key={p.id}>
              <button
                type="button"
                data-focus-key={`part-${p.id}`}
                aria-disabled={!there(p)}
                aria-label={[p.name, said(p)].filter(Boolean).join(", ")}
                onClick={() => there(p) && onOpen(p)}
                className={`group block w-full text-left ${there(p) ? "" : "opacity-45"}`}
                {...menu(p)}
              >
                <span className="relative block aspect-[2/3] overflow-hidden rounded-sm border border-line-subtle bg-surface group-hover:border-line-strong">
                  {p.cover ? (
                    <img
                      src={p.cover}
                      alt=""
                      loading="lazy"
                      decoding="async"
                      className={`h-full w-full object-cover ${p.standing === "finished" ? "opacity-50" : ""}`}
                    />
                  ) : (
                    <span className="grid h-full place-items-center p-3 text-center font-serif text-[18px] leading-tight text-ink">{p.name}</span>
                  )}
                  {p.progress !== null && (
                    <span className="absolute inset-x-0 bottom-0 h-[3px] bg-line">
                      <span className="block h-full bg-oxblood-bright" style={{ width: `${p.progress * 100}%` }} />
                    </span>
                  )}
                </span>
                <span className="mt-2 block truncate text-[13px] text-ink">{p.name}</span>
                <span className="block text-[11.5px] text-ink-faint">{said(p)}</span>
              </button>
            </li>
          ))}
        </ul>
      ) : (
        <ol className="gap-x-10 [column-width:300px]">
          {parts.map((p) => (
            <li key={p.id} className="break-inside-avoid">
              <button
                type="button"
                data-focus-key={`part-${p.id}`}
                aria-disabled={!there(p)}
                aria-label={[p.name, said(p)].filter(Boolean).join(", ")}
                onClick={() => there(p) && onOpen(p)}
                className={`flex w-full items-baseline justify-between gap-4 border-b border-line-subtle py-2 text-left text-[14px] ${
                  there(p) ? (p.standing === "finished" ? "text-ink-faint" : "text-ink-muted hover:text-ink") : "text-ink-faint opacity-60"
                }`}
                {...menu(p)}
              >
                <span className="truncate">{p.name}</span>
                <span className="shrink-0 text-[12px] text-ink-faint">{said(p)}</span>
              </button>
            </li>
          ))}
        </ol>
      )}
    </section>
  );
}

/** "Wrong work?": what the files are of, chosen by name, or something of their own that no list tells of. */
function FixWork({ id, title, files }: { id: number; title: string; files: number }) {
  const [open, setOpen] = useState(false);
  const [text, setText] = useState("");
  const [found, setFound] = useState<WorkCard[]>([]);
  const field = useRef<HTMLInputElement>(null);
  const client = useQueryClient();
  useEffect(() => {
    if (open) field.current?.focus();
  }, [open]);
  useEffect(() => {
    const words = text.trim();
    if (words.length < 2) return setFound([]);
    let live = true;
    const t = window.setTimeout(() => {
      void commands.searchWorks(words).then((r) => {
        if (live && r.status === "ok") setFound(r.data.works.filter((w) => w.id !== id).slice(0, 8));
      });
    }, 150);
    return () => {
      live = false;
      window.clearTimeout(t);
    };
  }, [text, id]);
  const choose = async (to: WorkCard | null) => {
    const r = await commands.chooseWork(id, to?.id ?? null);
    if (r.status === "error") return void toast(`Not changed: ${r.error}`, "danger");
    void client.invalidateQueries({ queryKey: READING });
    toast(to ? `Taken to be ${to.title}` : "Kept as a work of its own, by its name", "neutral");
    setOpen(false);
    if (r.data !== id) useUi.getState().openDetail(r.data);
  };
  if (!open) {
    return (
      <section aria-label="Fix the match" className="mt-12">
        <button type="button" className="label hover:text-ink" onClick={() => setOpen(true)}>
          {count(files, "file")} on this PC · wrong {title}? Fix the match
        </button>
      </section>
    );
  }
  return (
    <section aria-label="Fix the match" className="mt-12 max-w-[640px] border-t border-line-strong pt-3">
      <h2 className="label mb-3">What are these files of?</h2>
      <input
        ref={field}
        type="text"
        value={text}
        onChange={(e) => setText(e.target.value)}
        placeholder="Search for the right work"
        aria-label="Search for the right work"
        className="h-[38px] w-full rounded-sm border border-line-interactive bg-transparent px-3 text-[14px] text-ink placeholder:text-ink-faint"
      />
      <ul aria-label="Works it could be" className="mt-2">
        {found.map((w) => (
          <li key={w.id}>
            <button type="button" className="w-full py-2 text-left text-[14px] text-ink-muted hover:text-ink" onClick={() => void choose(w)}>
              {w.title}
              <span className="text-ink-faint">
                {[w.year, w.made_by, FORM_NAMES[w.form]].filter(Boolean).map((x) => ` · ${x}`)}
              </span>
            </button>
          </li>
        ))}
      </ul>
      <div className="mt-3 flex gap-3">
        <Button variant="secondary" size="sm" onClick={() => void choose(null)}>
          None of these: keep them as their own
        </Button>
        <Button variant="ghost" size="sm" onClick={() => setOpen(false)}>
          Cancel
        </Button>
      </div>
    </section>
  );
}
