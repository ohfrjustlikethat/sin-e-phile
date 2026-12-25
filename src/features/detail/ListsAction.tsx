import { useEffect, useRef, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button, Input } from "@/design-system";
import { LISTS, ok, useLists } from "@/features/watchlist/lists";
import { commands } from "@/lib/ipc";
import { useUi } from "@/lib/store";
import { RoundAction } from "./RoundAction";

const stroke = { stroke: "currentColor", strokeWidth: 1.7, strokeLinecap: "round", strokeLinejoin: "round" } as const;

/** Lines with a mark before each: a list. */
const LIST_ICON = (
  <svg width="26" height="26" viewBox="0 0 26 26" fill="none">
    <path d="M10.5 8h10M10.5 13h10M10.5 18h10" {...stroke} />
    <path d="M5.5 8h.01M5.5 13h.01M5.5 18h.01" {...stroke} strokeWidth={2.6} />
  </svg>
);

/**
 * Put a title on the person's named lists, or take it off (Phase 20, 20.1): a round button beside Watchlist that
 * opens the lists, each a toggle, and a way to make a new one with the title already on it. Filled when the title
 * is on any list.
 */
export function ListsAction({ id }: { id: number }) {
  const client = useQueryClient();
  const [open, setOpen] = useState(false);
  const [name, setName] = useState("");
  const lists = useLists();
  const on = useQuery({ queryKey: ["title-lists", id], queryFn: () => ok(commands.titleLists(id)) });
  const refresh = () => {
    void client.invalidateQueries({ queryKey: ["title-lists", id] });
    void client.invalidateQueries({ queryKey: ["watchlist"] });
  };
  const toggle = useMutation({
    mutationFn: ({ list, add }: { list: number; add: boolean }) =>
      add ? ok(commands.addToList(list, id)) : ok(commands.removeFromList(list, id)),
    onSettled: refresh,
  });
  const make = useMutation({
    mutationFn: async () => {
      const list = await ok(commands.createList(name, null));
      await ok(commands.addToList(list, id));
    },
    onSuccess: () => {
      setName("");
      void client.invalidateQueries({ queryKey: LISTS });
      refresh();
    },
  });
  // Open, it is the first step of the app's one Back (Escape, Backspace, B), as the streams panel is; focus goes into
  // it for the pad, and comes back to the button when it closes.
  const button = useRef<HTMLButtonElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    panel.current?.querySelector<HTMLElement>("[role=checkbox], input")?.focus();
    useUi.setState({ panelBack: () => setOpen(false) });
    const onDown = (e: MouseEvent) => {
      if (!panel.current?.parentElement?.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener("mousedown", onDown);
    return () => {
      useUi.setState({ panelBack: null });
      document.removeEventListener("mousedown", onDown);
      button.current?.focus();
    };
  }, [open]);
  const mine = new Set(on.data ?? []);
  const count = mine.size;
  return (
    <div className="relative">
      <RoundAction
        ref={button}
        label={count > 0 ? `On ${count} ${count === 1 ? "list" : "lists"}` : "Lists"}
        icon={LIST_ICON}
        on={count > 0}
        onClick={() => setOpen((o) => !o)}
        aria-haspopup="dialog"
      />
      {open && (
        <div
          ref={panel}
          role="dialog"
          aria-label="Your lists"
          className="absolute left-0 top-[calc(100%+8px)] z-40 w-[300px] rounded-sm border border-line bg-overlay p-4"
        >
          <p className="label mb-3">Your lists</p>
          {(lists.data ?? []).length === 0 && (
            <p className="mb-3 text-[13px] text-ink-muted">No lists yet: name one below and this title starts it.</p>
          )}
          <ul className="mb-4 flex flex-col gap-1">
            {(lists.data ?? []).map((l) => {
              const has = mine.has(l.id);
              return (
                <li key={l.id}>
                  <button
                    type="button"
                    role="checkbox"
                    aria-checked={has}
                    disabled={toggle.isPending}
                    onClick={() => toggle.mutate({ list: l.id, add: !has })}
                    className="flex w-full items-center justify-between gap-3 rounded-sm px-2 py-1.5 text-left text-[14px] text-ink hover:bg-raised"
                  >
                    <span className="truncate">{l.name}</span>
                    <span aria-hidden className={`h-3.5 w-3.5 rounded-sm border ${has ? "border-ink bg-ink" : "border-line-strong"}`} />
                  </button>
                </li>
              );
            })}
          </ul>
          <form
            className="flex items-end gap-2"
            onSubmit={(e) => {
              e.preventDefault();
              if (name.trim()) make.mutate();
            }}
          >
            <Input label="A new list" value={name} onChange={(e) => setName(e.target.value)} placeholder="Silent films to see" />
            <Button type="submit" size="sm" disabled={!name.trim() || make.isPending}>
              Make it
            </Button>
          </form>
          {(toggle.isError || make.isError) && (
            <p role="alert" className="mt-2 text-sm text-danger">
              {(toggle.error ?? make.error)?.message}
            </p>
          )}
        </div>
      )}
    </div>
  );
}
