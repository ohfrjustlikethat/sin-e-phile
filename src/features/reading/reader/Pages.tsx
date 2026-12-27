import { forwardRef, useCallback, useEffect, useImperativeHandle, useLayoutEffect, useMemo, useRef, useState } from "react";
import { PageImage, type Source } from "./PageImage";
import {
  begun, CLOSEST, fitted, held, shape, spreadOf, spreads, stepped, WHOLE, zoomed, type Fit, type Look, type Size,
} from "./spreads";
import type { Spot, Turner } from "./turner";
import { useSize } from "./useSize";

/**
 * Pages of pictures, one at a time or two side by side (Phase 26). The spread before and the two after are laid out
 * beneath, unseen, so that a page turned to is there already.
 *
 * Moving about a page (the wheel, a drag, the pad's sticks) writes the transform itself: the page is one picture on the
 * graphics card and only its place changes, so it follows the hand at the screen's own pace on any machine.
 */

/** How much closer one press comes. */
const CLOSER = 1.35;
/** What a push of the right stick, or a double click, comes to first. */
const LENS = 2;
/** Points a second the picture moves under a stick held all the way, and how fast it comes closer. */
const PAN = 2_600;
/** A drag this long across a page that fits turns it. */
const SWIPE = 70;
/** The wheel turns this far for a page, and rests this long before the next. */
const WHEEL_PAGE = 60;
const WHEEL_REST_MS = 220;

interface Props {
  from: Source;
  sizes: Size[];
  double: boolean;
  alone: boolean;
  rightToLeft: boolean;
  fit: Fit;
  /** The page to begin at. */
  start: number;
  onSpot: (spot: Spot) => void;
  /** A click that neither turned a page nor moved one, and how far across the view it was. */
  onClick: (across: number) => void;
  /** Turned by a drag or the wheel: false at an end. */
  onTurn: (on: boolean) => void;
  onBroken: (page: number) => void;
}

export const Pages = forwardRef<Turner, Props>(function Pages(p, ref) {
  const view = useRef<HTMLDivElement>(null);
  const size = useSize(view);
  const all = useMemo(() => spreads(p.sizes, p.double, p.alone), [p.sizes, p.double, p.alone]);
  // The page is what is kept, not the spread: which spread it is on changes with the shape of the book and the window.
  const [page, setPage] = useState(Math.min(p.start, Math.max(0, p.sizes.length - 1)));
  const here = spreadOf(all, page);
  const spread = useMemo(() => all[here] ?? [], [all, here]);
  const content = useMemo(
    () => fitted(spread.map((i) => p.sizes[i]), size, p.fit),
    [spread, p.sizes, size, p.fit],
  );

  const moved = useRef<HTMLDivElement | null>(null);
  const look = useRef<Look>(WHOLE);
  const [zoom, setZoom] = useState(1);
  const settle = useRef(0);
  const paint = useCallback((next: Look, glide = false) => {
    look.current = next;
    const el = moved.current;
    if (el) {
      el.style.transition = glide ? "transform var(--dur-standard) var(--ease-standard)" : "none";
      el.style.transform = `translate(${next.x}px, ${next.y}px) scale(${next.zoom})`;
    }
    // Once it rests: a page drawn anew (a PDF) is asked for at the size it is looked at.
    window.clearTimeout(settle.current);
    settle.current = window.setTimeout(() => setZoom(next.zoom), 180);
  }, []);
  useEffect(() => () => window.clearTimeout(settle.current), []);

  // Which end a page is begun from: turned back to, from its end.
  const fromEnd = useRef(false);
  const rightToLeft = p.rightToLeft;
  const before = useRef<number | null>(null);
  useLayoutEffect(() => {
    if (size.width === 0) return;
    const turned = before.current !== here;
    before.current = here;
    paint(turned ? begun(content, size, rightToLeft, fromEnd.current) : held(look.current, content, size));
    fromEnd.current = false;
  }, [here, content, size, rightToLeft, paint]);

  const { onSpot } = p;
  const pages = p.sizes.length;
  const last = spread.at(-1) ?? 0;
  const first = spread[0] ?? 0;
  useEffect(() => {
    if (pages > 0) onSpot({ at: first, to: last, of: pages });
  }, [first, last, pages, onSpot]);

  // Which way a page came in from, for the little it moves as it does.
  const [came, setCame] = useState<"right" | "left" | null>(null);
  const turn = useCallback(
    (on: boolean): boolean => {
      const to = all[here + (on ? 1 : -1)];
      if (!to) return false;
      fromEnd.current = !on;
      setCame(on !== rightToLeft ? "right" : "left");
      setPage(to[0] ?? 0);
      return true;
    },
    [all, here, rightToLeft],
  );

  useImperativeHandle(
    ref,
    (): Turner => ({
      step: (on) => {
        // Looked at closer by hand, a step is still to the next page: the parts of it were the person's to choose.
        const next = look.current.zoom > 1.01 ? null : stepped(look.current, content, size, rightToLeft, on);
        if (!next) return turn(on);
        paint(next, true);
        return true;
      },
      page: (on) => {
        const done = turn(on);
        // A whole page back is to its beginning.
        fromEnd.current = false;
        return done;
      },
      to: (at) => {
        setCame(null);
        setPage(Math.max(0, Math.min(pages - 1, at)));
      },
      zoom: (by) => {
        const to = by === 0 ? (look.current.zoom > 1.01 ? 1 : LENS) : look.current.zoom * (by > 0 ? CLOSER : 1 / CLOSER);
        paint(zoomed(look.current, to, { x: 0, y: 0 }, content, size), true);
        return true;
      },
      close: () => {
        if (look.current.zoom <= 1.01) return false;
        paint(begun(content, size, rightToLeft, false), true);
        return true;
      },
      sticks: ({ left, right }, dtMs) => {
        const pushing = right.x !== 0 || right.y !== 0;
        const now = look.current;
        if (pushing && now.zoom <= 1.01 && content.width <= size.width + 1 && content.height <= size.height + 1) {
          // The first push comes closer, towards where the stick points.
          paint(zoomed(now, LENS, { x: (right.x * size.width) / 2, y: (right.y * size.height) / 2 }, content, size), true);
          return { left: false, right: true };
        }
        const close = now.zoom > 1.01;
        const x = right.x + (close ? left.x : 0);
        const y = right.y + (close ? left.y : 0);
        if (x !== 0 || y !== 0) {
          const by = (PAN * dtMs) / 1000;
          paint(held({ ...now, x: now.x - x * by, y: now.y - y * by }, content, size));
        }
        return { left: close, right: true };
      },
    }),
    [content, size, rightToLeft, turn, pages, paint],
  );

  // The pointer: a click, a drag about a page looked at closer, or a swipe across one that fits; two fingers come closer.
  const fingers = useRef(new Map<number, { x: number; y: number }>());
  const drag = useRef({ x: 0, y: 0, far: false, apart: 0 });
  const middle = (e: { clientX: number; clientY: number }) => {
    const box = view.current!.getBoundingClientRect();
    return { x: e.clientX - box.left - box.width / 2, y: e.clientY - box.top - box.height / 2 };
  };
  const apart = () => {
    const [a, b] = [...fingers.current.values()];
    return a && b ? Math.hypot(a.x - b.x, a.y - b.y) : 0;
  };
  const down = (e: React.PointerEvent) => {
    if (e.button !== 0) return;
    e.currentTarget.setPointerCapture?.(e.pointerId);
    fingers.current.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (fingers.current.size === 1) drag.current = { x: e.clientX, y: e.clientY, far: false, apart: 0 };
    else drag.current = { ...drag.current, far: true, apart: apart() };
  };
  const overflows = () =>
    look.current.zoom > 1.01 || content.width > size.width + 1 || content.height > size.height + 1;
  const move = (e: React.PointerEvent) => {
    const was = fingers.current.get(e.pointerId);
    if (!was) return;
    fingers.current.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (fingers.current.size > 1) {
      const now = apart();
      if (drag.current.apart > 0 && now > 0) {
        paint(zoomed(look.current, (look.current.zoom * now) / drag.current.apart, middle(e), content, size));
      }
      drag.current.apart = now;
      return;
    }
    if (Math.hypot(e.clientX - drag.current.x, e.clientY - drag.current.y) > 6) drag.current.far = true;
    if (!drag.current.far || !overflows()) return;
    const at = look.current;
    paint(held({ ...at, x: at.x + e.clientX - was.x, y: at.y + e.clientY - was.y }, content, size));
  };
  const up = (e: React.PointerEvent) => {
    if (!fingers.current.delete(e.pointerId) || fingers.current.size > 0) return;
    const across = e.clientX - drag.current.x;
    if (!drag.current.far) {
      const box = view.current!.getBoundingClientRect();
      p.onClick((e.clientX - box.left) / Math.max(1, box.width));
    } else if (!overflows() && Math.abs(across) > SWIPE && Math.abs(across) > Math.abs(e.clientY - drag.current.y)) {
      p.onTurn(across < 0 !== rightToLeft);
    }
  };

  const wheel = useRef({ sum: 0, at: 0 });
  const turnBy = useRef(p.onTurn);
  turnBy.current = p.onTurn;
  useEffect(() => {
    const el = view.current;
    if (!el) return;
    // Not React's: a listener that may stop the browser's own zoom has to say that it is not passive.
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const lines = e.deltaMode === 1 ? 24 : 1;
      if (e.ctrlKey) {
        const by = Math.exp((-e.deltaY * lines) / 320);
        paint(zoomed(look.current, look.current.zoom * by, middle(e), content, size));
        return;
      }
      const now = look.current;
      const dx = (e.shiftKey ? e.deltaY : e.deltaX) * lines;
      const dy = (e.shiftKey ? 0 : e.deltaY) * lines;
      const next = held({ ...now, x: now.x - dx, y: now.y - dy }, content, size);
      if (Math.abs(next.x - now.x) > 0.5 || Math.abs(next.y - now.y) > 0.5) {
        paint(next);
        wheel.current = { sum: 0, at: e.timeStamp };
        return;
      }
      if (now.zoom > 1.01) return;
      // Nothing more of this page that way: the next, once the wheel has said so for long enough to mean it.
      const w = wheel.current;
      if (e.timeStamp - w.at < WHEEL_REST_MS && w.sum === 0) return void (w.at = e.timeStamp);
      w.sum += dy || dx;
      if (Math.abs(w.sum) < WHEEL_PAGE) return;
      turnBy.current(w.sum > 0);
      wheel.current = { sum: 0, at: e.timeStamp };
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => el.removeEventListener("wheel", onWheel);
  }, [content, size, paint]);

  const near = [here, here + 1, here - 1, here + 2].filter((i) => all[i]);
  const sharp = window.devicePixelRatio || 1;
  return (
    <div
      ref={view}
      data-pages
      className="absolute inset-0 touch-none overflow-hidden select-none"
      onPointerDown={down}
      onPointerMove={move}
      onPointerUp={up}
      onPointerCancel={(e) => fingers.current.delete(e.pointerId)}
      onDoubleClick={(e) => {
        const across = (e.clientX - view.current!.getBoundingClientRect().left) / Math.max(1, size.width);
        if (across < 0.3 || across > 0.7) return;
        const close = look.current.zoom > 1.01;
        paint(zoomed(look.current, close ? 1 : LENS, middle(e), content, size), true);
      }}
    >
      {size.width > 0 &&
        near.map((i) => {
          const shownNow = i === here;
          const of = all[i]!;
          const whole = shownNow ? content : fitted(of.map((n) => p.sizes[n]), size, p.fit);
          return (
            <div
              key={of[0]}
              data-spread={shownNow ? of.join("-") : undefined}
              aria-hidden={!shownNow}
              className={`absolute top-1/2 left-1/2 ${shownNow ? "" : "invisible"}`}
              style={{ width: whole.width, height: whole.height, marginLeft: -whole.width / 2, marginTop: -whole.height / 2 }}
            >
              <div
                ref={shownNow ? moved : undefined}
                className="h-full w-full"
                style={{ willChange: shownNow ? "transform" : undefined }}
              >
                <div className={`flex h-full w-full ${rightToLeft ? "flex-row-reverse" : ""} ${shownNow && came ? `page-from-${came}` : ""}`}>
                  {of.map((n) => {
                    const share = whole.height * shape(p.sizes[n]);
                    return (
                      <div key={n} className="h-full shrink-0" style={{ width: share }}>
                        <PageImage
                          from={p.from}
                          page={n}
                          own={p.sizes[n]?.width ?? 0}
                          width={share * sharp * (shownNow ? Math.min(zoom, CLOSEST) : 1)}
                          className="block h-full w-full"
                          ahead
                          onBroken={p.onBroken}
                        />
                      </div>
                    );
                  })}
                </div>
              </div>
            </div>
          );
        })}
    </div>
  );
});
