import { forwardRef, useCallback, useEffect, useImperativeHandle, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { PageImage, type Source } from "./PageImage";
import type { Fit, Size } from "./spreads";
import { between, heightOf, laid, pageAt } from "./laid";
import type { Spot, Turner } from "./turner";
import { useSize } from "./useSize";

/**
 * A strip read by scrolling (Phase 26): a webtoon, or any book set one page under another. Every page has its place
 * from the start, because every page's size is known, so nothing moves as pictures come; and only those near the screen
 * are on the page at all, because two hundred decoded pictures are gigabytes.
 */

/** How many screens above and below are kept ready. */
const AHEAD = 1.5;
/** A step, as a share of the screen: the last lines seen stay, to go on from. */
const STEP = 0.82;
const NUDGE = 0.28;
/** Points a second under a stick held all the way. */
const SPEED = 3_200;
/** Between pages that were not drawn to be one strip. */
const GAP = 14;

interface Props {
  from: Source;
  sizes: Size[];
  /** Drawn as one long strip: no gap between its pages. */
  joined: boolean;
  fit: Fit;
  start: number;
  /** How far down that page, 0 to 1. */
  share: number;
  onSpot: (spot: Spot, share: number) => void;
  onClick: (across: number) => void;
  onBroken: (page: number) => void;
  /** What comes after the last page. */
  after: ReactNode;
}

export const Strip = forwardRef<Turner, Props>(function Strip(p, ref) {
  const view = useRef<HTMLDivElement>(null);
  const size = useSize(view);
  const [wide, setWide] = useState(1);
  const usual = p.fit === "width" ? size.width : Math.min(size.width, Math.max(size.height * 0.92, 520));
  const width = Math.round(Math.min(size.width, usual * wide));
  const strip = useMemo(() => laid(p.sizes, Math.max(1, width), p.joined ? 0 : GAP), [p.sizes, width, p.joined]);

  // What is at the middle of the screen is what is being read: it stays there when the strip is drawn wider.
  const middle = useRef({ page: p.start, share: p.share });
  const first = useRef(true);
  const [near, setNear] = useState<[number, number]>([p.start, p.start]);
  const { onSpot } = p;
  const pages = p.sizes.length;

  const look = useCallback(() => {
    const el = view.current;
    if (!el || size.height === 0) return;
    const top = el.scrollTop;
    const ahead = size.height * AHEAD;
    const [from, to] = between(strip, top - ahead, top + size.height + ahead);
    setNear((was) => (was[0] === from && was[1] === to ? was : [from, to]));
    const now = pageAt(strip, top + size.height / 2);
    middle.current = now;
    const end = top + size.height >= strip.height - 2;
    onSpot({ at: now.page, to: end ? pages - 1 : Math.min(now.page, pages - 2), of: pages }, now.share);
  }, [strip, size.height, onSpot, pages]);

  useLayoutEffect(() => {
    const el = view.current;
    if (!el || size.height === 0 || pages === 0) return;
    const at = heightOf(strip, middle.current);
    // Opened at a page it is at the top of the screen; drawn at another width, what is in the middle stays there.
    el.scrollTop = first.current && middle.current.share === 0 ? at : at - size.height / 2;
    first.current = false;
    look();
  }, [strip, size.height, pages, look]);

  const queued = useRef(0);
  const onScroll = () => {
    if (queued.current) return;
    queued.current = requestAnimationFrame(() => {
      queued.current = 0;
      look();
    });
  };
  useEffect(() => () => cancelAnimationFrame(queued.current), []);

  const go = useCallback((by: number, glide: boolean): boolean => {
    const el = view.current;
    if (!el) return false;
    const to = Math.max(0, Math.min(el.scrollHeight - el.clientHeight, el.scrollTop + by));
    if (Math.abs(to - el.scrollTop) < 2) return false;
    const reduce = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
    if (glide && !reduce) el.scrollTo({ top: to, behavior: "smooth" });
    else el.scrollTop = to;
    return true;
  }, []);

  const rest = useRef(0);
  useImperativeHandle(
    ref,
    (): Turner => ({
      step: (on) => go((on ? 1 : -1) * size.height * STEP, true),
      nudge: (on) => go((on ? 1 : -1) * size.height * NUDGE, true),
      page: (on) => {
        const el = view.current;
        if (!el) return false;
        const now = pageAt(strip, el.scrollTop + 1);
        // Back is to the beginning of this one first, when it is well begun.
        const to = on ? now.page + 1 : now.share > 0.1 ? now.page : now.page - 1;
        if (to < 0) return false;
        const top = to >= pages ? strip.height : (strip.tops[to] ?? 0);
        return go(top - el.scrollTop, false);
      },
      to: (at) => {
        const el = view.current;
        if (el) el.scrollTop = strip.tops[Math.max(0, Math.min(pages - 1, at))] ?? 0;
      },
      zoom: (by) => {
        setWide((w) => (by === 0 ? 1 : Math.min(3, Math.max(0.4, w * (by > 0 ? 1.15 : 1 / 1.15)))));
        return true;
      },
      close: () => false,
      sticks: ({ left, right }, dtMs) => {
        const el = view.current;
        const y = left.y + right.y;
        if (el && y !== 0) {
          // What is left of a point is kept for the next frame: a gentle push is slower than one a frame.
          const by = (y * SPEED * dtMs) / 1000 + rest.current;
          const whole = Math.trunc(by);
          rest.current = by - whole;
          el.scrollTop += whole;
        } else rest.current = 0;
        return { left: true, right: true };
      },
    }),
    [go, size.height, strip, pages],
  );

  useEffect(() => {
    const el = view.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      if (!e.ctrlKey) return;
      e.preventDefault();
      setWide((w) => Math.min(3, Math.max(0.4, w * Math.exp(-e.deltaY / 500))));
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => el.removeEventListener("wheel", onWheel);
  }, []);

  const sharp = window.devicePixelRatio || 1;
  const shownPages = [];
  for (let i = near[0]; i <= near[1] && i < pages; i += 1) shownPages.push(i);
  return (
    <div
      ref={view}
      data-strip
      onScroll={onScroll}
      onClick={(e) => {
        const box = view.current!.getBoundingClientRect();
        if (!(e.target as HTMLElement).closest("button, a")) p.onClick((e.clientX - box.left) / Math.max(1, box.width));
      }}
      className="absolute inset-0 overflow-x-hidden overflow-y-auto [overflow-anchor:none] [scrollbar-width:none] [&::-webkit-scrollbar]:hidden"
    >
      <div className="relative mx-auto" style={{ width, height: strip.height }}>
        {size.width > 0 &&
          shownPages.map((i) => (
            <div
              key={i}
              data-page={i}
              className="absolute inset-x-0"
              style={{ top: strip.tops[i], height: strip.heights[i] }}
            >
              <PageImage from={p.from} page={i} own={p.sizes[i]?.width ?? 0} width={width * sharp} className="block h-full w-full" onBroken={p.onBroken} />
            </div>
          ))}
      </div>
      <div className="relative" style={{ minHeight: size.height * 0.8 }}>
        {p.after}
      </div>
    </div>
  );
});
