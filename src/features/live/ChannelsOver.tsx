import { useEffect, useRef, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { commands, type LiveAsk, type LiveChannelView } from "@/lib/ipc";
import { Logo } from "./ChannelList";
import { LIVE, ok, useChannels } from "./data";
import { done } from "./guide";
import { useRows } from "./windowing";

/**
 * The channels, over the picture (the pad's Y, Channels in the bar): what each is showing, opened on the one being
 * watched, so that looking for something else does not mean leaving this.
 */

const LINE = 60;

export function ChannelsOver({ ask, id, now, onPick }: {
  ask: LiveAsk;
  id: number;
  now: number;
  onPick: (c: LiveChannelView) => void;
}) {
  const box = useRef<HTMLDivElement>(null);
  const list = useRef<HTMLUListElement>(null);
  const place = useQuery({
    queryKey: [...LIVE, "place", ask, id],
    queryFn: () => ok(commands.livePlace(ask, id)),
    staleTime: Infinity,
  });
  const [count, setCount] = useState(0);
  const { from, to } = useRows(list, count, LINE);
  const { total, at } = useChannels(ask, from, to);
  useEffect(() => {
    if (total !== null) setCount(total);
  }, [total]);
  // Opened on this channel, a third of the way down, with the focus on it.
  const placed = useRef(false);
  const mine = place.data ?? null;
  useEffect(() => {
    if (placed.current || count === 0 || place.isPending || !box.current) return;
    if (mine !== null) box.current.scrollTop = Math.max(0, mine * LINE - box.current.clientHeight / 3);
    const button = list.current?.querySelector<HTMLElement>(`[data-line="${mine ?? 0}"] button`);
    if (!button) return;
    button.focus({ preventScroll: true });
    placed.current = true;
  });

  const lines = Array.from({ length: Math.max(0, Math.min(to, count) - from) }, (_, i) => from + i);
  return (
    <div
      ref={box}
      data-cutout
      data-scroller
      role="dialog"
      aria-label="Channels"
      className="absolute top-[68px] bottom-[var(--above-bar,96px)] left-3 w-[min(460px,46%)] overflow-y-auto rounded-sm bg-surface p-2"
    >
      {/* The box's own margin is the focus ring's room: beyond the box is the picture, which covers it. */}
      <ul ref={list} className="relative" style={{ height: count * LINE }}>
        {lines.map((i) => {
          const c = at(i);
          return (
            <li key={i} data-line={i} className="absolute inset-x-0 border-b border-line-subtle" style={{ top: i * LINE, height: LINE }}>
              {c && (
                <button
                  type="button"
                  aria-current={c.id === id || undefined}
                  onClick={() => onPick(c)}
                  className={`flex h-full w-full items-center gap-3 px-3 text-left hover:bg-raised ${c.id === id ? "border-l-[3px] border-oxblood-bright" : "border-l-[3px] border-transparent"} ${c.dead ? "opacity-55" : ""}`}
                >
                  <span className="w-8 shrink-0 text-right font-mono text-[11px] tabular-nums text-ink-faint">{c.number ?? ""}</span>
                  <Logo channel={c} size={36} />
                  <span className="min-w-0 flex-1">
                    <span className="block truncate text-[14px] font-semibold text-ink">{c.name}</span>
                    <span className="block truncate text-[12.5px] text-ink-muted">{c.dead ?? c.now?.title ?? ""}</span>
                    {c.now && !c.dead && (
                      <span aria-hidden className="mt-1 block h-px bg-line">
                        <span className="block h-px bg-oxblood-bright" style={{ width: `${done(c.now, now) * 100}%` }} />
                      </span>
                    )}
                  </span>
                </button>
              )}
            </li>
          );
        })}
      </ul>
      {total === 0 && <p className="px-4 py-5 text-[13px] text-ink-muted">No channel fits what the list was left on.</p>}
    </div>
  );
}
