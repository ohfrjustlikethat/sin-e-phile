import { useEffect, useRef, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type HomeArrangement } from "@/lib/ipc";

/**
 * Appendix F, I44: Home per profile. A rail's "Arrange" opens its choices in the rail's own header (no popover to
 * lose focus to, the D-pad reaches each): pin it to the top, move a pinned rail up or down, hide it. Hidden rails come
 * back from Settings, Profile.
 */
export const ARRANGEMENT_KEY = ["home-arrangement"] as const;
const EMPTY: HomeArrangement = { hidden: [], pinned: [] };

export function useArrangement() {
  const client = useQueryClient();
  const query = useQuery({
    queryKey: ARRANGEMENT_KEY,
    queryFn: async () => {
      const r = await commands.homeArrangement();
      return r.status === "ok" ? r.data : EMPTY;
    },
  });
  const save = useMutation({
    mutationFn: async (next: HomeArrangement) => {
      const r = await commands.setHomeArrangement(next);
      if (r.status === "error") throw new Error(r.error);
    },
    onMutate: (next) => client.setQueryData(ARRANGEMENT_KEY, next),
    onSettled: () => {
      void client.invalidateQueries({ queryKey: ARRANGEMENT_KEY });
      void client.invalidateQueries({ queryKey: ["home"] });
    },
  });
  // `ready`: a change made before the arrangement is read would save over it.
  return { arrangement: query.data ?? EMPTY, ready: query.isSuccess, save: (next: HomeArrangement) => save.mutate(next) };
}

/** Pinned keys with `key` moved by `by` places. */
export function moved(pinned: string[], key: string, by: -1 | 1): string[] {
  const at = pinned.indexOf(key);
  const to = at + by;
  if (at < 0 || to < 0 || to >= pinned.length) return pinned;
  const next = [...pinned];
  [next[at], next[to]] = [next[to]!, next[at]!];
  return next;
}

export function RailArrange({ railKey, title }: { railKey: string; title: string }) {
  const { arrangement, ready, save } = useArrangement();
  const [open, setOpen] = useState(false);
  const first = useRef<HTMLButtonElement>(null);
  const toggle = useRef<HTMLButtonElement>(null);
  const pinned = arrangement.pinned.includes(railKey);
  const at = arrangement.pinned.indexOf(railKey);
  useEffect(() => {
    if (open) first.current?.focus();
  }, [open]);
  const close = () => {
    setOpen(false);
    requestAnimationFrame(() => toggle.current?.focus());
  };
  const set = (next: HomeArrangement) => save(next);

  if (!open) {
    return (
      <button
        ref={toggle}
        type="button"
        aria-label={`Arrange ${title}`}
        disabled={!ready}
        onClick={() => setOpen(true)}
        className="label transition-colors hover:text-ink disabled:opacity-40"
      >
        Arrange
      </button>
    );
  }
  const item = "label transition-colors hover:text-ink disabled:opacity-40";
  return (
    <div
      role="group"
      aria-label={`Arrange ${title}`}
      className="flex items-baseline gap-4"
      onKeyDown={(e) => {
        if (e.key === "Escape") {
          e.preventDefault();
          e.stopPropagation();
          close();
        }
      }}
    >
      <button
        ref={first}
        type="button"
        className={item}
        onClick={() =>
          set({
            ...arrangement,
            pinned: pinned ? arrangement.pinned.filter((k) => k !== railKey) : [...arrangement.pinned, railKey],
          })
        }
      >
        {pinned ? "Unpin" : "Pin to top"}
      </button>
      {pinned && (
        <>
          <button
            type="button"
            className={item}
            disabled={at <= 0}
            onClick={() => set({ ...arrangement, pinned: moved(arrangement.pinned, railKey, -1) })}
          >
            Move up
          </button>
          <button
            type="button"
            className={item}
            disabled={at >= arrangement.pinned.length - 1}
            onClick={() => set({ ...arrangement, pinned: moved(arrangement.pinned, railKey, 1) })}
          >
            Move down
          </button>
        </>
      )}
      <button
        type="button"
        className={item}
        onClick={() =>
          set({
            hidden: [...arrangement.hidden.filter((h) => h.key !== railKey), { key: railKey, title }],
            pinned: arrangement.pinned.filter((k) => k !== railKey),
          })
        }
      >
        Hide from Home
      </button>
      <button type="button" className="label text-ink transition-colors" onClick={close}>
        Done
      </button>
    </div>
  );
}

/** Settings, Profile: the rails hidden from Home, each to show again, and Home's own order back. */
export function HomeArrangementSettings({ name }: { name: string }) {
  const { arrangement, ready, save } = useArrangement();
  if (!ready) return null;
  if (arrangement.hidden.length === 0 && arrangement.pinned.length === 0) {
    return (
      <p className="text-[13px] text-ink-muted">
        {name}'s Home is in its own order, with every rail. Each rail's Arrange pins, moves or hides it.
      </p>
    );
  }
  return (
    <div className="flex flex-col gap-2">
      {arrangement.hidden.map((h) => (
        <div key={h.key} className="flex items-baseline justify-between gap-4 border-b border-line-subtle py-2 text-[14px]">
          <span className="text-ink">{h.title}</span>
          <button
            type="button"
            className="label transition-colors hover:text-ink"
            onClick={() => save({ ...arrangement, hidden: arrangement.hidden.filter((x) => x.key !== h.key) })}
          >
            Show on Home again
          </button>
        </div>
      ))}
      {arrangement.pinned.length > 0 && (
        <div className="flex items-baseline justify-between gap-4 py-2 text-[14px]">
          <span className="text-ink-muted">
            {arrangement.pinned.length} {arrangement.pinned.length === 1 ? "rail" : "rails"} pinned to the top
          </span>
          <button
            type="button"
            className="label transition-colors hover:text-ink"
            onClick={() => save({ ...arrangement, pinned: [] })}
          >
            Put Home back in its own order
          </button>
        </div>
      )}
    </div>
  );
}
