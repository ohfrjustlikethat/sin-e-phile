import { useState } from "react";
import { Button, Input } from "@/design-system";
import { useImagesOn, useTitleImage } from "@/features/home/TitleCard";
import type { ListEntryView } from "@/lib/ipc";
import { PRIORITY_WORDS, parseTags } from "./lists";

/**
 * One title on a list (Phase 20, 20.1), as a ledger line: its place, a small picture (or its kind's flat tone without
 * artwork, I76), the title and its facts, then priority, note and tags. The title opens its page; Edit opens priority,
 * note and tags in place. A line moves by dragging it, by Alt+Up/Down on the keyboard, or, on a pad, picked up with
 * X (the context-menu key): the D-pad then moves it (src/lib/gamepad.ts, `moveHeld`) and A, B or X puts it down.
 */
export function ListRow({
  entry,
  place,
  count,
  onOpen,
  onMove,
  onSave,
  onRemove,
  dragging,
  onDragStart,
  onDropHere,
  held,
  onHold,
  why,
}: {
  entry: ListEntryView;
  place: number;
  count: number;
  onOpen: () => void;
  onMove: (to: number) => void;
  onSave: (e: { priority: number; note: string | null; tags: string[] }) => void;
  onRemove: () => void;
  dragging: boolean;
  onDragStart: () => void;
  onDropHere: () => void;
  /** Picked up to move, by pad or the context-menu key. */
  held: boolean;
  onHold: (on: boolean) => void;
  /** Why it is in the view shown, when one is. */
  why?: string | undefined;
}) {
  const { card } = entry;
  const [editing, setEditing] = useState(false);
  const [over, setOver] = useState(false);
  const facts = [card.made_by, card.year, card.runtime_minutes ? `${card.runtime_minutes} min` : null]
    .filter(Boolean)
    .join(" · ");
  return (
    <li
      data-list-row={card.id}
      data-held={held ? "" : undefined}
      draggable={!editing}
      onDragStart={(e) => {
        e.dataTransfer.effectAllowed = "move";
        e.dataTransfer.setData("text/plain", String(card.id));
        onDragStart();
      }}
      onDragOver={(e) => {
        e.preventDefault();
        setOver(true);
      }}
      onDragLeave={() => setOver(false)}
      onDrop={(e) => {
        e.preventDefault();
        setOver(false);
        onDropHere();
      }}
      className={[
        "grid items-center gap-x-5 border-b border-line-subtle py-3",
        dragging ? "opacity-40" : "",
        over ? "border-t-2 border-t-oxblood-bright" : "",
        held ? "bg-raised outline outline-1 outline-oxblood-bright" : "",
      ].join(" ")}
      style={{ gridTemplateColumns: "40px 48px minmax(0,1fr) auto" }}
    >
      <span className="text-right font-mono text-[13px] tabular-nums text-ink-faint" aria-hidden>
        {String(place + 1).padStart(2, "0")}
      </span>
      <Thumb id={card.id} title={card.title} kind={card.kind} />
      <div className="min-w-0">
        <button
          type="button"
          data-row-title
          // Coming back to the list puts focus back on this title (src/lib/scrollMemory.ts).
          data-focus-key={`title-${card.id}`}
          // Held, A puts the line down rather than opening it.
          onClick={() => (held ? onHold(false) : onOpen())}
          onKeyDown={(e) => {
            if (e.key === "ContextMenu" || (e.shiftKey && e.key === "F10")) {
              e.preventDefault();
              onHold(!held);
            } else if (e.altKey && (e.key === "ArrowUp" || e.key === "ArrowDown")) {
              e.preventDefault();
              onMove(place + (e.key === "ArrowDown" ? 1 : -1));
            }
          }}
          aria-label={`${card.title}${card.year ? `, ${card.year}` : ""}, ${place + 1} of ${count}${held ? ", picked up" : ""}`}
          className="block max-w-full truncate text-left font-serif text-[19px] leading-tight text-ink hover:underline"
        >
          {card.title}
        </button>
        <p className="mt-1 truncate text-[13px] text-ink-muted">{facts}</p>
        {why && <p className="mt-1 truncate text-[13px] text-ink">{why}</p>}
        {!editing && (entry.note || entry.tags.length > 0) && (
          <p className="mt-1.5 truncate text-[13px] text-ink-muted">
            {entry.note && <span className="text-ink">{entry.note}</span>}
            {entry.note && entry.tags.length > 0 && <span aria-hidden> · </span>}
            {entry.tags.map((t) => `#${t}`).join("  ")}
          </p>
        )}
        {editing && (
          <Editor
            entry={entry}
            onCancel={() => setEditing(false)}
            onSave={(e) => {
              onSave(e);
              setEditing(false);
            }}
          />
        )}
      </div>
      <div className="flex items-center gap-4">
        <Priority value={entry.priority} />
        {!editing && (
          <Button size="sm" variant="ghost" onClick={() => setEditing(true)} aria-label={`Edit ${card.title}`}>
            Edit
          </Button>
        )}
        <Button size="sm" variant="ghost" onClick={onRemove} aria-label={`Remove ${card.title}`}>
          Remove
        </Button>
      </div>
    </li>
  );
}

/** Priority as up to three filled marks, said in words for a screen reader. */
function Priority({ value }: { value: number }) {
  return (
    <span role="img" aria-label={PRIORITY_WORDS[value] ?? PRIORITY_WORDS[0]} className="flex gap-1" title={PRIORITY_WORDS[value]}>
      {[1, 2, 3].map((n) => (
        <span
          key={n}
          className={`h-2 w-2 rounded-full ${n <= value ? "bg-oxblood-bright" : "border border-line-strong"}`}
        />
      ))}
    </span>
  );
}

function Editor({
  entry,
  onCancel,
  onSave,
}: {
  entry: ListEntryView;
  onCancel: () => void;
  onSave: (e: { priority: number; note: string | null; tags: string[] }) => void;
}) {
  const [priority, setPriority] = useState(entry.priority);
  const [note, setNote] = useState(entry.note ?? "");
  const [tags, setTags] = useState(entry.tags.join(", "));
  return (
    <form
      className="mt-3 flex flex-col gap-3"
      aria-label={`Edit ${entry.card.title}`}
      onSubmit={(e) => {
        e.preventDefault();
        onSave({ priority, note: note.trim() || null, tags: parseTags(tags) });
      }}
    >
      <div role="radiogroup" aria-label="Priority" className="flex flex-wrap gap-2">
        {PRIORITY_WORDS.map((word, n) => (
          <button
            key={word}
            type="button"
            role="radio"
            aria-checked={priority === n}
            onClick={() => setPriority(n)}
            className={[
              "rounded-sm border px-3 py-1.5 text-[12px] uppercase tracking-[0.06em]",
              priority === n ? "border-ink text-ink" : "border-line text-ink-muted hover:text-ink",
            ].join(" ")}
          >
            {word}
          </button>
        ))}
      </div>
      <Input label="Note" value={note} onChange={(e) => setNote(e.target.value)} placeholder="Why it is here, who with" />
      <Input label="Tags, parted by commas" value={tags} onChange={(e) => setTags(e.target.value)} placeholder="noir, date night" />
      <div className="flex gap-3">
        <Button type="submit" size="sm">
          Save
        </Button>
        <Button type="button" size="sm" variant="ghost" onClick={onCancel}>
          Cancel
        </Button>
      </div>
    </form>
  );
}

/** A 48 x 72 picture: the poster when pictures are on, else the kind's flat tone with the title's initial. */
function Thumb({ id, title, kind }: { id: number; title: string; kind: string }) {
  const on = useImagesOn(id);
  const poster = useTitleImage("poster", id, on);
  if (poster.data) {
    return <img src={poster.data} alt="" className="h-[72px] w-12 rounded-sm object-cover" />;
  }
  return (
    <span
      aria-hidden
      className="grid h-[72px] w-12 place-items-center rounded-sm font-serif text-[20px] text-ink-muted"
      style={{ background: `var(--tone-${kind === "anime" ? "anime" : kind === "film" ? "film" : "series"})` }}
    >
      {title.replace(/^(the|a|an)\s+/i, "")[0]?.toUpperCase()}
    </span>
  );
}
