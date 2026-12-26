import { memo, useCallback, useEffect, useRef, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { commands, type LiveAsk, type LiveChannelView } from "@/lib/ipc";
import { useArtworkOn } from "@/features/home/TitleCard";
import { useScreenHints, type Hint } from "@/design-system/focus/FocusLayer";
import { ok, useChannels } from "./data";
import { done } from "./guide";
import type { Chosen } from "./LiveScreen";
import { useCameBack, type Watch } from "./watch";
import { time, useNow } from "./when";
import { useRows } from "./windowing";

/**
 * Every channel, a line each, with what is on and what comes next (Phase 25, E1). Only the lines near the screen are in
 * the page, so five thousand scroll as fifty do. A channel that did not answer says so in its line rather than being
 * taken away: it may be back tonight (E5).
 */

const LINE = 68;
const HINTS: Hint[] = [
  ["A", "Watch"],
  ["X", "More"],
  ["B", "Back"],
  ["LT", "Page"],
  ["RT", "Page"],
  ["Y", "Search"],
];

export function ChannelList({ ask, onWatch, onChoose }: { ask: LiveAsk; onWatch: Watch; onChoose: (c: Chosen) => void }) {
  const list = useRef<HTMLUListElement>(null);
  // How many there are is known once the first have come; until then the list is one screen long.
  const [count, setCount] = useState(0);
  const { from, to } = useRows(list, count, LINE);
  const { total, at, error } = useChannels(ask, from, to);
  useEffect(() => {
    if (total !== null) setCount(total);
  }, [total]);
  const now = useNow();
  useScreenHints(HINTS);

  // The triggers move a screen of them, and the keyboard's Page keys do.
  const [wanted, setWanted] = useState<number | null>(null);
  const page = useCallback(
    (next: boolean) => {
      const at = Number((document.activeElement?.closest("[data-line]") as HTMLElement | null)?.dataset["line"] ?? from);
      const to = Math.max(0, Math.min(count - 1, at + (next ? 8 : -8)));
      setWanted(to);
      const main = list.current?.closest("main");
      main?.scrollBy({ top: (to - at) * LINE });
    },
    [count, from],
  );
  useEffect(() => {
    const el = list.current;
    if (!el) return;
    const onJump = (e: Event) => page((e as CustomEvent<{ next: boolean }>).detail.next);
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "PageDown" && e.key !== "PageUp") return;
      e.preventDefault();
      page(e.key === "PageDown");
    };
    el.addEventListener("pad-jump", onJump);
    el.addEventListener("keydown", onKey);
    return () => {
      el.removeEventListener("pad-jump", onJump);
      el.removeEventListener("keydown", onKey);
    };
  }, [page]);
  useEffect(() => {
    if (wanted === null) return;
    const line = list.current?.querySelector<HTMLElement>(`[data-line="${wanted}"] button`);
    if (!line) return;
    line.focus({ preventScroll: true });
    setWanted(null);
    // At every drawing until then: its place, or its channel, may still be on the way.
  });
  useCameBack(ask, (row) => {
    const el = list.current;
    const main = el?.closest("main");
    if (!el || !main) return;
    // In the page's own pixels, whatever TV mode's zoom. Moved only if the channel is not on the screen already.
    const scale = el.getBoundingClientRect().width / (el.offsetWidth || 1) || 1;
    const top = (el.getBoundingClientRect().top - main.getBoundingClientRect().top) / scale + row * LINE;
    if (top < 0 || top + 2 * LINE > main.clientHeight) main.scrollTop += top - main.clientHeight / 3;
    setWanted(row);
  });

  if (error) return <p className="mt-8 text-sm text-danger">{error.message}</p>;
  if (total === 0) return <Nothing ask={ask} />;
  const lines = Array.from({ length: Math.max(0, to - from) }, (_, i) => from + i).filter((i) => i < Math.max(count, 12));
  return (
    <ul ref={list} data-pad-grid aria-label="Channels" className="relative" style={{ height: Math.max(count, 12) * LINE }}>
      {lines.map((i) => {
        const c = at(i);
        return (
          <li key={i} data-line={i} className="absolute inset-x-0 border-b border-line-subtle" style={{ top: i * LINE, height: LINE }}>
            {c ? <Channel channel={c} now={now} onWatch={onWatch} onChoose={onChoose} /> : <Waiting />}
          </li>
        );
      })}
    </ul>
  );
}

function Waiting() {
  return (
    <div aria-hidden className="flex h-full items-center gap-4 pl-[60px]">
      <div className="h-11 w-11 rounded-sm bg-raised" />
      <div className="h-3 w-40 rounded-sm bg-raised" />
    </div>
  );
}

const Channel = memo(function Channel({ channel: c, now, onWatch, onChoose }: {
  channel: LiveChannelView;
  now: number;
  onWatch: Watch;
  onChoose: (c: Chosen) => void;
}) {
  const on = c.now && c.now.stop > now ? c.now : null;
  const said = [c.name, on ? `on now, ${on.title}` : null, c.next ? `next, ${c.next.title}` : null, c.dead ? "did not answer" : null];
  const more = () => onChoose({ channel: c, programme: on });
  return (
    <div className={`flex h-full items-center ${c.dead || c.gone ? "opacity-55" : ""}`}>
      <button
        type="button"
        aria-label={said.filter(Boolean).join(". ")}
        onClick={() => onWatch(c)}
        onContextMenu={(e) => {
          e.preventDefault();
          more();
        }}
        className="grid h-full min-w-0 flex-1 items-center gap-4 rounded-sm px-2 text-left hover:bg-raised"
        style={{ gridTemplateColumns: "36px 44px minmax(120px, 1fr) minmax(0, 1.7fr) minmax(0, 1.1fr)" }}
      >
        <span className="text-right font-mono text-[11px] tabular-nums text-ink-faint">{c.number ?? ""}</span>
        <Logo channel={c} />
        <span className="min-w-0">
          <span className="flex items-baseline gap-2">
            <span className="truncate font-display text-[15px] font-semibold tracking-[-0.01em] text-ink">{c.name}</span>
            {c.picture && <span className="shrink-0 font-mono text-[10px] text-ink-faint">{c.picture}</span>}
          </span>
          <span className="mt-0.5 block truncate text-[11.5px] text-ink-faint">{c.dead ?? c.category ?? ""}</span>
        </span>
        <span className="min-w-0">
          {on ? (
            <>
              <span className="flex items-baseline gap-2.5">
                {on.recording !== null && <span className="label shrink-0 text-oxblood-text">Rec</span>}
                <span className="truncate font-serif text-[17px] leading-tight text-ink">{on.title}</span>
                <span className="shrink-0 text-[11.5px] tabular-nums text-ink-faint">until {time(on.stop)}</span>
              </span>
              <span aria-hidden className="mt-1.5 block h-px w-full bg-line">
                <span className="block h-px bg-oxblood-bright" style={{ width: `${done(on, now) * 100}%` }} />
              </span>
            </>
          ) : (
            <span className="text-[12.5px] text-ink-faint">{c.gone ? "Its playlist no longer has it" : "No guide for this channel"}</span>
          )}
        </span>
        <span className="truncate text-[12.5px] text-ink-muted">
          {c.next && (
            <>
              <span className="mr-2 tabular-nums text-ink-faint">{time(c.next.start)}</span>
              {c.next.title}
            </>
          )}
        </span>
      </button>
      <Favourite channel={c} />
    </div>
  );
});

export function Favourite({ channel, words = false }: { channel: LiveChannelView; words?: boolean }) {
  // Shown at once; the list refreshes behind it.
  const [on, setOn] = useState(channel.favourite);
  useEffect(() => setOn(channel.favourite), [channel.favourite]);
  const said = on ? `Take ${channel.name} out of the favourites` : `Add ${channel.name} to the favourites`;
  return (
    <button
      type="button"
      aria-pressed={on}
      aria-label={said}
      title={said}
      onClick={() => {
        setOn(!on);
        void commands.liveFavourite(channel.id, !on).then((r) => r.status === "error" && setOn(on));
      }}
      className={`flex h-11 shrink-0 items-center gap-2.5 rounded-sm px-3 hover:bg-raised ${on ? "text-ink" : "text-ink-faint hover:text-ink"}`}
    >
      <svg width="16" height="16" viewBox="0 0 16 16" fill={on ? "currentColor" : "none"} aria-hidden>
        <path d="M8 1.8l1.9 4 4.3.5-3.2 3 .9 4.3L8 11.4l-3.9 2.2.9-4.3-3.2-3 4.3-.5z" stroke="currentColor" strokeWidth="1.2" strokeLinejoin="round" />
      </svg>
      {words && <span className="text-[13px]">{on ? "A favourite" : "Add to favourites"}</span>}
    </button>
  );
}

/** Its logo when this profile chose artwork (it comes from wherever the playlist says), else its first letters. */
export function Logo({ channel, size = 44 }: { channel: Pick<LiveChannelView, "id" | "name" | "has_logo">; size?: number }) {
  const on = useArtworkOn() && channel.has_logo;
  const logo = useQuery({
    queryKey: ["live-logo", channel.id],
    queryFn: () => ok(commands.liveLogo(channel.id)),
    enabled: on,
    staleTime: Infinity,
  });
  return (
    <span aria-hidden className="grid shrink-0 place-items-center overflow-hidden rounded-sm border border-line-subtle bg-surface" style={{ width: size, height: size }}>
      {logo.data ? (
        <img src={logo.data} alt="" className="h-full w-full object-contain p-1" />
      ) : (
        <span className="font-display font-extrabold uppercase tracking-[-0.04em] text-ink-muted" style={{ fontSize: size * 0.3 }}>
          {letters(channel.name)}
        </span>
      )}
    </span>
  );
}

/** "BBC One" is "BO"? No: a name that begins with its own short form keeps it ("BBC"); others give their first letters. */
export function letters(name: string): string {
  const words = name.split(/[\s.\-_]+/).filter(Boolean);
  const first = words[0] ?? "";
  if (/^[A-Z0-9]{2,4}$/.test(first)) return first;
  if (words.length === 1) return first.slice(0, 3);
  return words.slice(0, 3).map((w) => w[0]).join("");
}

function Nothing({ ask }: { ask: LiveAsk }) {
  const why =
    ask.of === "favourites" && !ask.text
      ? "No favourites yet. The star at the end of a channel's line adds it here."
      : ask.of === "recent" && !ask.text
        ? "Nothing watched yet. The channels you watch are kept here, the last one first."
        : "No channel fits these filters.";
  return <p className="mt-8 text-sm text-ink-muted">{why}</p>;
}
