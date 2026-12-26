import { forwardRef, useEffect, useImperativeHandle, useMemo, useRef, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { commands } from "@/lib/ipc";
import { ok } from "../data";
import { cameraOn, cut, isWhole, type Panel } from "./guided";
import { PageImage, type Source } from "./PageImage";
import { fitted, type Size } from "./spreads";
import type { Spot, Turner } from "./turner";
import { useSize } from "./useSize";

/**
 * Guided View (Phase 26, ADR-0044): a page read one panel at a time, each brought up to fill the screen with the rest
 * of the page dimmed about it. A page whose panels are not certain is shown whole (`sinephile_reading::panels`), which
 * is what a reader wants of a page that is one picture too.
 */

interface Props {
  book: number;
  from: Source;
  sizes: Size[];
  rightToLeft: boolean;
  start: number;
  onSpot: (spot: Spot) => void;
  onClick: (across: number) => void;
  onTurn: (on: boolean) => void;
  onBroken: (page: number) => void;
}

const WHOLE_PAGE: Panel[] = [{ x: 0, y: 0, width: 1, height: 1 }];

const panelsOf = (book: number, page: number, rightToLeft: boolean) => ({
  queryKey: ["book-panels", book, page, rightToLeft] as const,
  queryFn: async (): Promise<Panel[]> =>
    (await ok(commands.bookPanels(book, page, rightToLeft))).map((p) => ({
      x: p.x ?? 0,
      y: p.y ?? 0,
      width: p.width ?? 1,
      height: p.height ?? 1,
    })),
  staleTime: Infinity,
});

export const Panels = forwardRef<Turner, Props>(function Panels(p, ref) {
  const view = useRef<HTMLDivElement>(null);
  const size = useSize(view);
  const client = useQueryClient();
  const pages = p.sizes.length;
  const [page, setPage] = useState(Math.min(p.start, Math.max(0, pages - 1)));
  // Which panel; `null` is its last, for a page come back to before it is known how many it has.
  const [at, setAt] = useState<number | null>(0);
  // The page whole, for a look at where the panel is.
  const [whole, setWhole] = useState(false);
  const found = useQuery(panelsOf(p.book, page, p.rightToLeft));
  const panels = found.data ?? (found.isError ? WHOLE_PAGE : null);
  const here = panels ? Math.min(at ?? panels.length - 1, panels.length - 1) : 0;
  const panel = whole ? undefined : panels?.[here];

  // The next two pages', before they are turned to: finding them can take a second on a slow PC.
  const known = panels !== null;
  useEffect(() => {
    if (!known) return;
    let live = true;
    void (async () => {
      for (const next of [page + 1, page + 2]) {
        if (live && next < pages) await client.prefetchQuery(panelsOf(p.book, next, p.rightToLeft));
      }
    })();
    return () => {
      live = false;
    };
  }, [client, known, p.book, page, pages, p.rightToLeft]);
  // Pressed on before the panels are known, which asks for the first of them: it is on its way. Pressed again, somebody
  // is in a hurry, and the page is what there is to step by.
  const pressed = useRef(-1);

  const { onSpot } = p;
  const last = panels ? here >= panels.length - 1 : false;
  useEffect(() => {
    // The last page is not read until its last panel is.
    if (pages > 0) onSpot({ at: page, to: last ? page : Math.min(page, pages - 2), of: pages });
  }, [page, pages, last, onSpot]);

  const drawn = useMemo(() => fitted([p.sizes[page]], size, "page"), [p.sizes, page, size]);
  const camera = panel ? cameraOn(panel, drawn, size) : { scale: 1, x: 0, y: 0 };
  const alone = !panels || isWhole(panels) || !panel;

  const turn = (on: boolean, to: number | null): boolean => {
    const next = page + (on ? 1 : -1);
    if (next < 0 || next >= pages) return false;
    setPage(next);
    setAt(to);
    setWhole(false);
    return true;
  };
  useImperativeHandle(
    ref,
    (): Turner => ({
      step: (on) => {
        if (whole) {
          setWhole(false);
          return true;
        }
        const next = here + (on ? 1 : -1);
        if (!panels && on && pressed.current !== page) {
          pressed.current = page;
          return true;
        }
        if (!panels || next < 0 || next >= panels.length) return turn(on, on ? 0 : null);
        setAt(next);
        return true;
      },
      page: (on) => turn(on, 0),
      to: (to) => {
        setPage(Math.max(0, Math.min(pages - 1, to)));
        setAt(0);
        setWhole(false);
      },
      zoom: () => {
        setWhole((w) => !w);
        return true;
      },
      close: () => false,
      // Nothing to push about: every panel is where it is to be looked at.
      sticks: () => ({ left: false, right: true }),
    }),
  );

  const start = useRef<{ x: number; y: number } | null>(null);
  const rest = useRef(0);
  const sharp = window.devicePixelRatio || 1;
  const width = drawn.width * sharp * Math.max(1, Math.ceil(camera.scale));
  const near = [page, page + 1, page - 1].filter((i) => i >= 0 && i < pages);
  return (
    <div
      ref={view}
      data-guided={panels ? `${page}:${here + 1}/${panels.length}` : `${page}:`}
      className="absolute inset-0 touch-none overflow-hidden select-none"
      onPointerDown={(e) => (start.current = { x: e.clientX, y: e.clientY })}
      onPointerUp={(e) => {
        const from = start.current;
        start.current = null;
        if (!from) return;
        const across = e.clientX - from.x;
        const box = view.current!.getBoundingClientRect();
        if (Math.abs(across) > 70) p.onTurn(across < 0 !== p.rightToLeft);
        else p.onClick((e.clientX - box.left) / Math.max(1, box.width));
      }}
      onWheel={(e) => {
        if (e.timeStamp - rest.current < 260 || Math.abs(e.deltaY) < 8) return;
        rest.current = e.timeStamp;
        p.onTurn(e.deltaY > 0);
      }}
    >
      {size.width > 0 &&
        near.map((i) => {
          const of = i === page ? drawn : fitted([p.sizes[i]], size, "page");
          return (
            <div
              key={i}
              aria-hidden={i !== page}
              className={`absolute top-1/2 left-1/2 ${i === page ? "page-fade" : "invisible"}`}
              style={{ width: of.width, height: of.height, marginLeft: -of.width / 2, marginTop: -of.height / 2 }}
            >
              <div
                className="guided relative h-full w-full"
                style={i === page ? { transform: `translate(${camera.x}px, ${camera.y}px) scale(${camera.scale})` } : undefined}
              >
                <PageImage
                  from={p.from}
                  page={i}
                  own={p.sizes[i]?.width ?? 0}
                  width={i === page ? width : of.width * sharp}
                  ahead
                  className={`absolute inset-0 block h-full w-full transition-opacity duration-[var(--dur-standard)] ${i !== page || alone ? "" : "opacity-10"}`}
                  onBroken={p.onBroken}
                />
                {i === page && (
                  <span className="guided-panel absolute inset-0 block" style={{ clipPath: panel && !alone ? cut(panel) : "inset(0)" }}>
                    <PageImage from={p.from} page={i} own={p.sizes[i]?.width ?? 0} width={width} ahead className="block h-full w-full" />
                  </span>
                )}
              </div>
            </div>
          );
        })}
    </div>
  );
});
