import { useEffect, useMemo, useRef, useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Button, EmptyState, Input, Select, Skeleton } from "@/design-system";
import { commands } from "@/lib/ipc";
import { usePageHeight } from "@/lib/pageHeight";
import { useUi } from "@/lib/store";
import { ListRow } from "./ListRow";
import { Upcoming } from "./Upcoming";
import { LISTS, ok, useEdit, useEntries, useLists, useMove, useRemove, type ListId } from "./lists";
import { clock, emptyLine, inView, useTonightEnds, useViews, VIEW_NAMES, whyLine, type ViewKey } from "./views";

/**
 * The Watchlist page (Appendix F, I39), grown into lists (Phase 20, 20.1): the Watchlist and the person's named lists
 * along the top, the chosen one below as a ledger in the person's own order, each title with a priority, a note and
 * tags. Lines move by drag, Alt+Up/Down, or on a pad by X (pick up), the D-pad, then A or B (put down); tags filter
 * the list. LB/RB keep switching tabs here: a list that took them would trap a pad cycling through the tabs.
 */

export const WATCHLIST = ["watchlist"];

/** When tonight may end: 21:00 to 01:30, every half hour. */
const TONIGHT_ENDS = Array.from({ length: 10 }, (_, i) => (21 * 60 + i * 30) % (24 * 60));

export function WatchlistScreen() {
  const [list, setList] = useState<ListId>(null);
  // Upcoming (I47): the followed shows' next episodes, a tab beside the lists rather than a list.
  const [upcoming, setUpcoming] = useState(false);
  const choose = (l: ListId) => {
    setUpcoming(false);
    setList(l);
  };
  const lists = useLists();
  const named = lists.data ?? [];
  const current = list === null ? null : named.find((l) => l.id === list);
  // A list deleted (here, or by another window) falls back to the Watchlist.
  useEffect(() => {
    if (list !== null && lists.isSuccess && !current) setList(null);
  }, [list, lists.isSuccess, current]);

  const page = useRef<HTMLElement>(null);
  const height = usePageHeight(page);

  return (
    // The same 96px | 1fr grid as Home's rails (ADR-0024), so the spine runs on.
    <section ref={page} aria-label="Watchlist" className="grid" style={{ gridTemplateColumns: "var(--index-col) 1fr", minHeight: height }}>
      <div className="border-r border-line-subtle" />
      <div className="min-w-0 pt-10 pr-14 pb-24 pl-8">
        <nav aria-label="Your lists" className="mb-8 flex flex-wrap items-center gap-x-6 gap-y-3 border-b border-line-subtle pb-4">
          <ListTab name="Watchlist" active={!upcoming && list === null} onClick={() => choose(null)} />
          {named.map((l) => (
            <ListTab key={l.id} name={l.name} count={l.count} active={!upcoming && list === l.id} onClick={() => choose(l.id)} />
          ))}
          <ListTab name="Upcoming" active={upcoming} onClick={() => setUpcoming(true)} />
          <NewList onMade={choose} />
        </nav>
        {upcoming ? (
          <Upcoming />
        ) : (
          <ListBody key={list ?? "watchlist"} list={list} name={current?.name ?? "Watchlist"} description={current?.description ?? null} />
        )}
      </div>
    </section>
  );
}

function ListTab({ name, count, active, onClick }: { name: string; count?: number; active: boolean; onClick: () => void }) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-current={active ? "page" : undefined}
      className={[
        "border-b-2 pb-1 font-display text-[15px] font-extrabold uppercase tracking-[-0.01em]",
        active ? "border-oxblood-bright text-ink" : "border-transparent text-ink-muted hover:text-ink",
      ].join(" ")}
    >
      {name}
      {count !== undefined && <span className="ml-2 font-mono text-[12px] font-normal tabular-nums text-ink-faint">{count}</span>}
    </button>
  );
}

function NewList({ onMade }: { onMade: (id: number) => void }) {
  const client = useQueryClient();
  const [open, setOpen] = useState(false);
  const [name, setName] = useState("");
  const make = useMutation({
    mutationFn: () => ok(commands.createList(name, null)),
    onSuccess: (id) => {
      void client.invalidateQueries({ queryKey: LISTS });
      setOpen(false);
      setName("");
      onMade(id);
    },
  });
  if (!open) {
    return (
      <Button size="sm" variant="ghost" onClick={() => setOpen(true)}>
        New list
      </Button>
    );
  }
  return (
    <form
      className="flex items-end gap-3"
      onSubmit={(e) => {
        e.preventDefault();
        if (name.trim()) make.mutate();
      }}
    >
      <Input label="A name for the list" value={name} autoFocus onChange={(e) => setName(e.target.value)} placeholder="Silent films to see" />
      <Button type="submit" size="sm" disabled={!name.trim() || make.isPending}>
        Make it
      </Button>
      <Button type="button" size="sm" variant="ghost" onClick={() => setOpen(false)}>
        Cancel
      </Button>
      {make.isError && <p className="text-sm text-danger">{make.error.message}</p>}
    </form>
  );
}

function ListBody({ list, name, description }: { list: ListId; name: string; description: string | null }) {
  const openDetail = useUi((s) => s.openDetail);
  const entries = useEntries(list);
  const move = useMove(list);
  const edit = useEdit(list);
  const remove = useRemove(list);
  const [tag, setTag] = useState<string | null>(null);
  const [dragged, setDragged] = useState<number | null>(null);
  const [held, setHeld] = useState<number | null>(null);
  // Smart views (Phase 20, 20.2): a filter and an order over the list, never a copy of it.
  const [view, setView] = useState<ViewKey>("order");
  const [mood, setMood] = useState<string | null>(null);
  const views = useViews(list, mood);
  const tonightEnds = useTonightEnds();
  const rows = useRef<HTMLOListElement>(null);
  // A line held is the first step of the app's one Back (Escape, Backspace, B): it is put down, the page stays.
  useEffect(() => {
    if (held === null) return;
    useUi.setState({ panelBack: () => setHeld(null) });
    return () => {
      useUi.setState({ panelBack: null });
    };
  }, [held]);

  const all = entries.data ?? [];
  const tags = useMemo(() => [...new Set(all.flatMap((e) => e.tags))].sort((a, b) => a.localeCompare(b)), [all]);
  // A view's titles in its order, each with why; then a tag narrows whatever is shown.
  const picked = inView(views.data, view);
  const why = new Map((picked ?? []).map((v) => [v.id, whyLine(v, views.data?.moods ?? [], mood)]));
  const base = picked ? picked.flatMap((v) => all.filter((e) => e.card.id === v.id)) : all;
  const shown = tag ? base.filter((e) => e.tags.some((t) => t.toLowerCase() === tag.toLowerCase())) : base;
  // With a view or a tag chosen, the order shown is not the list's: a move then would land somewhere unseen, so it waits.
  const canMove = tag === null && view === "order";

  // Move by place in the whole list, keeping focus on the title that moved.
  const moveTo = (id: number, to: number) => {
    if (!canMove || to < 0 || to >= all.length) return;
    move.mutate({ id, to });
    requestAnimationFrame(() =>
      rows.current?.querySelector<HTMLElement>(`[data-list-row="${id}"] [data-row-title]`)?.focus(),
    );
  };

  if (entries.isPending) {
    return (
      <div className="flex flex-col gap-4">
        <Skeleton className="h-6 w-56" />
        <Skeleton className="h-[260px] w-full" />
      </div>
    );
  }
  if (entries.isError) return <p className="text-sm text-ink-muted">{entries.error.message}</p>;

  return (
    // A measure for the ledger: at 1920 wide a full-width line put its priority a screen away from its title.
    <div className="max-w-[1120px]">
      <header className="mb-6 flex flex-wrap items-baseline justify-between gap-4">
        <div>
          <h1 className="font-display text-[34px] font-extrabold leading-none tracking-[-0.02em] text-ink">{name}</h1>
          <p className="label mt-3">
            {description ? `${description} · ` : ""}
            {list === null ? "Newest at the top until you move something" : "In the order you make"} · {all.length}{" "}
            {all.length === 1 ? "title" : "titles"}
          </p>
        </div>
        {list !== null && <ListControls list={list} name={name} />}
      </header>

      {all.length === 0 ? (
        list === null ? (
          <EmptyState
            title="Nothing saved yet"
            body="Open any film or show and choose “Add to watchlist”. What you save waits here, newest first."
            whatInstead="A history imported from Letterboxd, Trakt, IMDb or MyAnimeList brings its watchlist with it: Settings, Profiles."
          />
        ) : (
          <p className="max-w-[60ch] text-[15px] text-ink-muted">
            Nothing on this list yet. On any title&apos;s page, Lists puts it here.
          </p>
        )
      ) : (
        <>
          <div role="group" aria-label="Views" className="mb-4 flex flex-wrap gap-x-5 gap-y-2">
            {(Object.keys(VIEW_NAMES) as ViewKey[]).map((k) => {
              const count = k === "order" || k === "mood" ? null : (inView(views.data, k)?.length ?? null);
              return (
                <button
                  key={k}
                  type="button"
                  aria-pressed={view === k}
                  aria-label={count === null ? VIEW_NAMES[k] : `${VIEW_NAMES[k]}, ${count}`}
                  onClick={() => setView(k)}
                  className={[
                    "border-b-2 pb-0.5 text-[13px]",
                    view === k ? "border-oxblood-bright text-ink" : "border-transparent text-ink-muted hover:text-ink",
                  ].join(" ")}
                >
                  {VIEW_NAMES[k]}
                  {count !== null && <span className="ml-1.5 font-mono tabular-nums text-ink-faint">{count}</span>}
                </button>
              );
            })}
          </div>
          {view === "mood" && (
            <div role="group" aria-label="Moods" className="mb-4 flex flex-wrap gap-2">
              {(views.data?.moods ?? []).map((m) => (
                <button
                  key={m.key}
                  type="button"
                  aria-pressed={mood === m.key}
                  onClick={() => setMood(m.key)}
                  className={[
                    "rounded-sm border px-3 py-1 text-[12px]",
                    mood === m.key ? "border-ink text-ink" : "border-line text-ink-muted hover:text-ink",
                  ].join(" ")}
                >
                  {m.title}
                </button>
              ))}
            </div>
          )}
          {view === "tonight" && views.data && (
            <div className="mb-4 flex flex-wrap items-end gap-4">
              <div className="w-40">
                <Select
                  label="Tonight ends at"
                  value={String(views.data.tonight_ends)}
                  onChange={(e) => tonightEnds.mutate(Number(e.target.value))}
                  options={TONIGHT_ENDS.map((m) => ({ value: String(m), label: clock(m) }))}
                />
              </div>
              <p className="pb-2 text-[13px] text-ink-muted">
                Up to {views.data.tonight_limit} minutes now
                {views.data.tonight_unknown > 0 &&
                  ` · ${views.data.tonight_unknown} without a runtime ${views.data.tonight_unknown === 1 ? "is" : "are"} left out`}
              </p>
            </div>
          )}
          {tags.length > 0 && (
            <div role="group" aria-label="Show only a tag" className="mb-4 flex flex-wrap gap-2">
              {[null, ...tags].map((t) => (
                <button
                  key={t ?? "all"}
                  type="button"
                  aria-pressed={tag === t}
                  onClick={() => setTag(t)}
                  className={[
                    "rounded-sm border px-3 py-1 text-[12px]",
                    tag === t ? "border-ink text-ink" : "border-line text-ink-muted hover:text-ink",
                  ].join(" ")}
                >
                  {t === null ? "Every title" : `#${t}`}
                </button>
              ))}
            </div>
          )}
          <p className="mb-2 text-[12px] text-ink-faint">
            {canMove
              ? "Drag a line to move it · Alt+Up or Down · on a pad, X picks a line up, the D-pad moves it, A puts it down"
              : `Showing ${view === "order" ? "one tag" : `“${VIEW_NAMES[view]}”`}: choose ${view === "order" ? "“Every title”" : "“Your order”"} to move lines`}
          </p>
          {shown.length === 0 && view !== "order" && (
            <p className="mb-6 max-w-[60ch] text-[15px] text-ink-muted">{emptyLine(view, views.data, mood)}</p>
          )}
          <ol ref={rows} aria-label={`${name}, in order`} className="border-t border-line-subtle">
            {shown.map((e) => {
              const place = all.indexOf(e);
              return (
                <ListRow
                  key={e.card.id}
                  entry={e}
                  place={place}
                  count={all.length}
                  onOpen={() => openDetail(e.card.id)}
                  onMove={(to) => moveTo(e.card.id, to)}
                  onSave={(s) => edit.mutate({ id: e.card.id, ...s })}
                  onRemove={() => remove.mutate(e.card.id)}
                  dragging={dragged === e.card.id}
                  onDragStart={() => setDragged(e.card.id)}
                  onDropHere={() => {
                    if (dragged !== null && dragged !== e.card.id) moveTo(dragged, place);
                    setDragged(null);
                  }}
                  why={why.get(e.card.id)}
                  held={held === e.card.id}
                  onHold={(on) => setHeld(on && canMove ? e.card.id : null)}
                />
              );
            })}
          </ol>
        </>
      )}
    </div>
  );
}

/** Rename or delete a named list; delete asks once more, in place. */
function ListControls({ list, name }: { list: number; name: string }) {
  const client = useQueryClient();
  const [renaming, setRenaming] = useState(false);
  const [sure, setSure] = useState(false);
  const [text, setText] = useState(name);
  const refresh = () => void client.invalidateQueries({ queryKey: LISTS });
  const rename = useMutation({ mutationFn: () => ok(commands.renameList(list, text, null)), onSuccess: () => { setRenaming(false); refresh(); } });
  const drop = useMutation({ mutationFn: () => ok(commands.deleteList(list)), onSuccess: refresh });
  if (renaming) {
    return (
      <form className="flex items-end gap-3" onSubmit={(e) => { e.preventDefault(); if (text.trim()) rename.mutate(); }}>
        <Input label="The list's name" value={text} autoFocus onChange={(e) => setText(e.target.value)} />
        <Button type="submit" size="sm" disabled={!text.trim()}>Save</Button>
        <Button type="button" size="sm" variant="ghost" onClick={() => setRenaming(false)}>Cancel</Button>
      </form>
    );
  }
  return (
    <div className="flex gap-3">
      <Button size="sm" variant="ghost" onClick={() => setRenaming(true)}>Rename</Button>
      <Button size="sm" variant={sure ? "danger" : "ghost"} onClick={() => (sure ? drop.mutate() : setSure(true))}>
        {sure ? `Delete “${name}”? Its titles stay everywhere else` : "Delete list"}
      </Button>
    </div>
  );
}
