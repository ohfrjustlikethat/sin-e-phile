import { memo, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import type { LiveAsk, LiveChannelView, ProgrammeView } from "@/lib/ipc";
import { useScreenHints, type Hint } from "@/design-system/focus/FocusLayer";
import { Logo } from "./ChannelList";
import { useChannels, useCounts, useProgrammes } from "./data";
import { NAMES, ROW, atX, beside, halfHour, onAt, reveal, ticks, xOf } from "./guide";
import type { Chosen } from "./LiveScreen";
import { useCameBack, type Watch } from "./watch";
import { day, long, time, useNow, when } from "./when";

/**
 * The guide (Phase 25, E2): a channel a row, the hours across, the present an upright line. Above it, whatever is looked
 * at said in full, as a printed listing says it, because a programme of ten minutes is forty pixels wide.
 *
 * Only what is near the window is in the page. One place in it takes the focus (a roving tabindex, as the rails have),
 * and the arrow keys and the D-pad walk it by time: down is what is on there at the hour being looked at.
 */

const HINTS: Hint[] = [
  ["A", "Watch"],
  ["X", "More"],
  ["B", "Back"],
  ["LT", "Earlier"],
  ["RT", "Later"],
  ["LB", "Day"],
  ["RB", "Day"],
];
const RULER = 34;
/** How long before now the guide begins when nothing is kept, and how long a day and a leap of the triggers are. */
const BEFORE = 2 * 3600;
const DAY = 86_400;
const LEAP = 3 * 3600;

interface At {
  row: number;
  /** The programme's start, or null for a row whose guide is empty. */
  start: number | null;
}

export function GuideGrid({ ask, onWatch, onChoose }: { ask: LiveAsk; onWatch: Watch; onChoose: (c: Chosen) => void }) {
  const box = useRef<HTMLDivElement>(null);
  const now = useNow();
  const counts = useCounts().data;
  // The guide's ends, fixed when it opens: it must not move under somebody who reads it.
  const [opened] = useState(() => Date.now() / 1000);
  const from = halfHour(opened - Math.max(BEFORE, Math.min(7, counts?.kept_days ?? 0) * DAY));
  const until = Math.max(opened + DAY, Math.min(opened + 10 * DAY, counts?.guide_until ?? 0));
  const [view, setView] = useState({ left: 0, top: 0, width: 1000, height: 520 });
  const height = useFill(box);

  const read = useCallback(() => {
    const el = box.current;
    if (!el) return;
    setView((was) => {
      const is = { left: el.scrollLeft, top: el.scrollTop, width: el.clientWidth, height: el.clientHeight };
      const same = was.left === is.left && was.top === is.top && was.width === is.width && was.height === is.height;
      return same ? was : is;
    });
  }, []);
  // Opened on the present, a sixth of the way in; and again when what is kept turns out to begin days before.
  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return;
    el.scrollLeft = Math.max(0, xOf(opened, from) - (el.clientWidth - NAMES) / 6);
    read();
  }, [opened, from, read]);
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    let queued = 0;
    const soon = () => {
      if (!queued)
        queued = requestAnimationFrame(() => {
          queued = 0;
          read();
        });
    };
    el.addEventListener("scroll", soon, { passive: true });
    const ro = new ResizeObserver(soon);
    ro.observe(el);
    return () => {
      el.removeEventListener("scroll", soon);
      ro.disconnect();
      cancelAnimationFrame(queued);
    };
  }, [read]);

  const first = Math.max(0, Math.floor(view.top / ROW) - 3);
  const last = Math.ceil((view.top + view.height) / ROW) + 3;
  const { total, at } = useChannels(ask, first, last);
  const count = total ?? 0;
  const rows = Array.from({ length: Math.max(0, Math.min(last, count) - first) }, (_, i) => first + i);
  const shown = [Math.max(from, atX(view.left, from) - 3600), Math.min(until, atX(view.left + view.width, from) + 3600)] as const;
  // Whole twenties, so that a line's step down does not ask for all of them again.
  const ids: number[] = [];
  for (let i = Math.floor(first / 20) * 20; i < Math.min(count, Math.ceil(last / 20) * 20); i++) {
    const c = at(i);
    if (c) ids.push(c.id);
  }
  const programmes = useProgrammes(ids, shown[0], shown[1]);

  // What is looked at: by focus, or by the pointer over it.
  const [here, setHere] = useState<At | null>(null);
  const [over, setOver] = useState<At | null>(null);
  /**
   * The place that is to take the focus once it is in the page. Kept here and not read from `here`: with steps in quick
   * succession an effect of the render before would send the focus back to where it was.
   */
  const wants = useRef<At | null>(null);
  /** The hour being looked at: up and down keep to it, whatever the programmes' own starts. */
  const hour = useRef(opened);
  const of = (w: At | null) => {
    const channel = w ? at(w.row) : undefined;
    if (!w || !channel) return null;
    return { channel, programme: programmes(channel.id).find((p) => p.start === w.start) ?? null };
  };
  const told = of(over) ?? of(here);

  const scrollTo = useCallback((row: number, a: number, b: number) => {
    const el = box.current;
    if (!el) return;
    const reduce = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
    el.scrollTo({
      left: Math.max(0, reveal(el.scrollLeft, el.clientWidth - NAMES, a, b)),
      top: reveal(el.scrollTop, el.clientHeight - RULER, row * ROW, (row + 1) * ROW),
      behavior: reduce ? "auto" : "smooth",
    });
  }, []);
  const land = useCallback(
    (row: number, p: ProgrammeView | null) => {
      wants.current = { row, start: p?.start ?? null };
      setHere(wants.current);
      const a = p ? xOf(Math.max(from, p.start), from) : xOf(hour.current, from);
      // Of a long one, as much as says what it is.
      scrollTo(row, a, p ? Math.min(xOf(p.stop, from), a + 420) : a);
    },
    [from, scrollTo],
  );

  /** One step. False when there is nothing that way, and the page's own focus goes on. */
  const step = (direction: string): boolean => {
    // In the channels' own column: the names above and below, and right into what is on.
    const name = document.activeElement?.closest<HTMLElement>("[data-name]");
    if (name && box.current?.contains(name)) {
      const row = Number(name.dataset["name"]) + (direction === "down" ? 1 : direction === "up" ? -1 : 0);
      const to = at(row);
      if (direction === "left" || row < 0 || row >= count) return false;
      if (direction === "right") land(row, to ? onAt(programmes(to.id), hour.current) : null);
      else {
        box.current.querySelector<HTMLElement>(`[data-name="${row}"]`)?.focus({ preventScroll: true });
        scrollTo(row, box.current.scrollLeft, box.current.scrollLeft);
      }
      return true;
    }
    // From where the last step was going, if it has not arrived yet.
    const place = wants.current ?? here;
    if (!place) return false;
    const channel = at(place.row);
    const mine = channel ? programmes(channel.id) : [];
    if (direction === "up" || direction === "down") {
      const row = place.row + (direction === "down" ? 1 : -1);
      if (row < 0 || row >= count) return false;
      const to = at(row);
      land(row, to ? onAt(programmes(to.id), hour.current) : null);
      return true;
    }
    const next = direction === "right";
    const p = place.start === null ? null : beside(mine, place.start, next);
    // What is over is worth nothing unless it was kept.
    if (p && (p.stop > now || p.kept)) {
      hour.current = Math.max(p.start, from) + 60;
      land(place.row, p);
      return true;
    }
    return next;
  };
  const leap = (seconds: number) => {
    hour.current = Math.min(until - 1800, Math.max(from, hour.current + seconds));
    const el = box.current;
    if (el) el.scrollLeft = xOf(hour.current, from) - (el.clientWidth - NAMES) / 6;
    const channel = here ? at(here.row) : undefined;
    if (!here || !channel) return;
    wants.current = { row: here.row, start: onAt(programmes(channel.id), hour.current)?.start ?? null };
    setHere(wants.current);
  };
  useCameBack(ask, (row) => land(row, null));
  const does = useRef({ step, leap });
  does.current = { step, leap };
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const onMove = (e: Event) => {
      if (does.current.step((e as CustomEvent<string>).detail)) e.preventDefault();
    };
    const onJump = (e: Event) => {
      const { by, next } = (e as CustomEvent<{ by: "letter" | "page"; next: boolean }>).detail;
      does.current.leap((by === "page" ? LEAP : DAY) * (next ? 1 : -1));
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.ctrlKey || e.altKey || e.metaKey) return;
      if (e.key.startsWith("Arrow")) {
        if (does.current.step(e.key.slice(5).toLowerCase())) e.preventDefault();
      } else if (e.key === "PageDown" || e.key === "PageUp") {
        e.preventDefault();
        does.current.leap(LEAP * (e.key === "PageDown" ? 1 : -1));
      }
    };
    el.addEventListener("pad-move", onMove);
    el.addEventListener("pad-jump", onJump);
    el.addEventListener("keydown", onKey);
    return () => {
      el.removeEventListener("pad-move", onMove);
      el.removeEventListener("pad-jump", onJump);
      el.removeEventListener("keydown", onKey);
    };
  }, []);
  // Focus follows once the place is in the page. A row whose guide came after it takes what is on at the hour.
  useEffect(() => {
    const channel = here ? at(here.row) : undefined;
    if (here && here.start === null && channel) {
      const p = onAt(programmes(channel.id), hour.current);
      if (p) {
        const found = { row: here.row, start: p.start };
        if (wants.current?.row === here.row) wants.current = found;
        return setHere(found);
      }
    }
    const to = wants.current;
    const el = to && box.current?.querySelector<HTMLElement>(`[data-at="${to.row}:${to.start ?? ""}"]`);
    if (el) {
      el.focus({ preventScroll: true });
      if (to.start !== null) wants.current = null;
    }
  });
  // The first place to take the focus: what is on now, on the first channel.
  const start = rows[0] !== undefined ? at(rows[0]) : undefined;
  const entry = here ?? (start && rows[0] !== undefined ? { row: rows[0], start: onAt(programmes(start.id), hour.current)?.start ?? null } : null);
  useScreenHints(HINTS);

  const act = useCallback(
    (channel: LiveChannelView, p: ProgrammeView | null, more: boolean) => {
      const on = p !== null && p.start <= Date.now() / 1000 && p.stop > Date.now() / 1000;
      // What is on is watched at once; anything else is asked about.
      if (!more && (on || p === null)) onWatch(channel);
      else onChoose({ channel, programme: p });
    },
    [onWatch, onChoose],
  );

  if (total === 0) return <p className="mt-8 text-sm text-ink-muted">No channel fits these filters.</p>;
  const width = NAMES + xOf(until, from);
  return (
    <div className="mt-5">
      <Told {...(told ?? { channel: null, programme: null })} now={now} />
      <Days from={from} until={until} now={now} at={atX(view.left + 1, from)} onGo={(t) => leap(t - hour.current)} />
      <div
        ref={box}
        data-pad-own
        data-pad-grid
        role="grid"
        aria-label="Guide"
        aria-rowcount={count}
        className="relative overflow-auto border border-line"
        style={{ height, scrollPaddingLeft: NAMES, scrollPaddingTop: RULER }}
      >
        <div className="relative" style={{ width, height: RULER + count * ROW }}>
          <div className="sticky top-0 z-20 border-b border-line bg-base" style={{ height: RULER, width }}>
            <div className="sticky left-0 z-10 h-full border-r border-line bg-base" style={{ width: NAMES }} />
            {ticks(shown[0], shown[1]).map((t) => (
              <span key={t} className="absolute top-0 flex h-full items-center border-l border-line-subtle pl-2 font-mono text-[11px] tabular-nums text-ink-faint"
                style={{ left: NAMES + xOf(t, from) }}>
                {time(t)}
              </span>
            ))}
          </div>
          {rows.map((i) => {
            const c = at(i);
            return (
              <div key={i} role="row" aria-rowindex={i + 1} className="absolute left-0 border-b border-line-subtle"
                style={{ top: RULER + i * ROW, height: ROW, width }}>
                {c && (
                  <>
                    <button type="button" tabIndex={-1} data-name={i} onClick={() => onWatch(c)}
                      onContextMenu={(e) => (e.preventDefault(), onChoose({ channel: c, programme: null }))}
                      // Said above the guide as a programme is: what is on there at the hour being looked at.
                      onFocus={() => setOver({ row: i, start: onAt(programmes(c.id), hour.current)?.start ?? null })}
                      onBlur={() => setOver(null)}
                      className={`sticky left-0 z-10 flex h-full items-center gap-3 border-r border-line bg-base px-3 text-left hover:bg-raised ${c.dead || c.gone ? "text-ink-faint" : "text-ink"}`}
                      style={{ width: NAMES }} aria-label={`Watch ${c.name}`}>
                      <span className="w-7 shrink-0 text-right font-mono text-[10.5px] tabular-nums text-ink-faint">{c.number ?? ""}</span>
                      <Logo channel={c} size={34} />
                      <span className="truncate font-display text-[13px] font-semibold tracking-[-0.01em]">{c.name}</span>
                    </button>
                    <Row index={i} channel={c} programmes={programmes(c.id)} from={from} shown0={shown[0]} shown1={shown[1]} left={view.left} now={now}
                      stop={entry?.row === i ? (entry.start ?? "none") : null} onAct={act} onOver={setOver}
                      onFocus={(start) => {
                        setHere({ row: i, start });
                        if (start !== null && !wants.current) hour.current = Math.max(start, from) + 60;
                      }} />
                  </>
                )}
              </div>
            );
          })}
          {now > from && now < until && (
            <div aria-hidden className="pointer-events-none absolute bottom-0 z-[5] w-px bg-oxblood-bright"
              style={{ left: NAMES + xOf(now, from), top: RULER }} />
          )}
        </div>
      </div>
    </div>
  );
}

/** One channel's programmes, those near the window. */
const Row = memo(function Row({ index, channel, programmes, from, shown0, shown1, left, now, stop, onAct, onOver, onFocus }: {
  index: number;
  channel: LiveChannelView;
  programmes: ProgrammeView[];
  from: number;
  shown0: number;
  shown1: number;
  /** How far the guide is scrolled: a programme cut by its edge has only the rest of its width for its words. */
  left: number;
  now: number;
  /** The one that Tab reaches: its start, or "none" for the empty row itself. */
  stop: number | "none" | null;
  onAct: (channel: LiveChannelView, p: ProgrammeView | null, more: boolean) => void;
  onOver: (at: At | null) => void;
  onFocus: (start: number | null) => void;
}) {
  const near = programmes.filter((p) => p.stop > shown0 && p.start < shown1);
  if (near.length === 0) {
    return (
      <button type="button" data-at={`${index}:`} tabIndex={stop === "none" ? 0 : -1} onFocus={() => onFocus(null)} onClick={() => onAct(channel, null, false)}
        onContextMenu={(e) => (e.preventDefault(), onAct(channel, null, true))}
        className="absolute inset-y-0 flex items-center px-3 text-left text-[12px] text-ink-faint" style={{ left: NAMES, right: 0 }}>
        <span className="sticky" style={{ left: NAMES + 12 }}>No guide for this channel</span>
      </button>
    );
  }
  return near.map((p) => {
    const x = Math.max(0, xOf(p.start, from));
    const w = xOf(p.stop, from) - x;
    const on = p.start <= now && p.stop > now;
    const over = p.stop <= now;
    return (
      <button key={p.start} type="button" role="gridcell" data-at={`${index}:${p.start}`} tabIndex={stop === p.start ? 0 : -1}
        aria-label={`${p.title}, ${channel.name}, ${when(p, now)}${p.recording !== null ? ", to be recorded" : ""}`}
        onClick={() => onAct(channel, p, false)}
        onContextMenu={(e) => (e.preventDefault(), onAct(channel, p, true))}
        onFocus={() => onFocus(p.start)}
        onMouseEnter={() => onOver({ row: index, start: p.start })}
        onMouseLeave={() => onOver(null)}
        className={`absolute inset-y-0 border-l border-line-subtle text-left hover:bg-raised ${on ? "bg-surface" : ""}`}
        style={{ left: NAMES + x, width: w }}>
        {/* The words keep to what shows of a programme that began before the window, and stay above the present's line. */}
        <span className="sticky z-[6] block w-fit overflow-hidden px-2.5" style={{ left: NAMES, maxWidth: Math.max(0, w - Math.max(0, left - x)) }}>
          <span className={`block truncate text-[13px] leading-snug ${on ? "text-ink" : over && !p.kept ? "text-ink-faint" : "text-ink-muted"}`}>
            {p.recording !== null && <span aria-hidden className="mr-1.5 inline-block h-2 w-2 rounded-full bg-oxblood-bright" />}
            {p.title}
          </span>
          {w > 90 && <span className="block truncate font-mono text-[10px] tabular-nums text-ink-faint">{time(p.start)}{p.new ? " · new" : ""}</span>}
        </span>
      </button>
    );
  });
});

/** What is looked at, in full. The room is always taken, so the guide does not move. */
function Told({ channel, programme: p, now }: { channel: LiveChannelView | null; programme: ProgrammeView | null; now: number }) {
  return (
    <div className="mb-4 h-[104px] overflow-hidden" aria-live="off">
      {p && channel ? (
        <>
          <p className="label">
            {channel.name} · {when(p, now)} · {long(p.stop - p.start)}
          </p>
          <p className="mt-1 truncate font-serif text-[28px] leading-[1.25] tracking-[-0.01em] text-ink">
            {p.title}
            {p.year !== null && <span className="ml-3 text-[17px] text-ink-faint">{p.year}</span>}
            {p.season !== null && p.episode !== null && <span className="ml-3 text-[17px] text-ink-faint">S{p.season} E{p.episode}</span>}
          </p>
          <p className="mt-2 line-clamp-2 max-w-[92ch] text-[13px] leading-relaxed text-ink-muted">
            {[p.subtitle, p.about].filter(Boolean).join(". ")}
          </p>
        </>
      ) : (
        <p className="pt-9 text-[13px] text-ink-faint">Point at a programme to read what it is.</p>
      )}
    </div>
  );
}

/** The days the guide covers, and tonight. */
function Days({ from, until, now, at, onGo }: { from: number; until: number; now: number; at: number; onGo: (at: number) => void }) {
  const evening = new Date(now * 1000).setHours(20, 0, 0, 0) / 1000;
  const days: [string, number][] = [];
  for (let t = from; t < until; t += DAY) {
    const midday = new Date(t * 1000).setHours(12, 0, 0, 0) / 1000;
    if (day(midday, now) === "Today") {
      days.push(["Now", now]);
      if (evening > now + 1800) days.push(["Tonight", evening]);
    } else if (midday < until && midday > from) {
      days.push([day(midday, now), midday > now ? evening + Math.round((midday - (evening - 8 * 3600)) / DAY) * DAY : midday]);
    }
  }
  const showing = day(at + 3600, now);
  return (
    <div role="group" aria-label="Days" className="mb-2.5 flex flex-wrap gap-x-5 gap-y-1 text-[12.5px]">
      {days.map(([name, t]) => (
        <button key={name} type="button" onClick={() => onGo(t)}
          className={`py-1 ${name === showing || (name === "Now" && showing === "Today" && at < now) ? "text-ink" : "text-ink-faint hover:text-ink"}`}>
          {name}
        </button>
      ))}
    </div>
  );
}

/** As tall as what is left of the page under it, so that the guide scrolls and the page does not. */
function useFill(el: React.RefObject<HTMLElement | null>) {
  const [height, setHeight] = useState(520);
  useLayoutEffect(() => {
    const page = el.current?.closest("main");
    if (!el.current || !page) return;
    const fit = () => {
      if (!el.current) return;
      const scale = el.current.offsetWidth > 0 ? el.current.getBoundingClientRect().width / el.current.offsetWidth : 1;
      const above = (el.current.getBoundingClientRect().top - page.getBoundingClientRect().top) / (scale || 1) + page.scrollTop;
      setHeight(Math.max(360, page.clientHeight - above - 28));
    };
    fit();
    const ro = new ResizeObserver(fit);
    ro.observe(page);
    return () => ro.disconnect();
  }, [el]);
  return height;
}
