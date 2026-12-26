import {
  forwardRef, useCallback, useEffect, useImperativeHandle, useLayoutEffect, useMemo, useRef, useState,
} from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type BookView } from "@/lib/ipc";
import { usePadMode } from "@/design-system/focus/FocusLayer";
import { ok } from "../data";
import { blocks, firstOn, fromTheRight, rangeOf } from "./places";
import { faceOf, FACES, paperOf, setting, type Type } from "./setting";
import type { Spot, Turner } from "./turner";
import { useSize } from "./useSize";

/**
 * A book of words (Phase 26, ADR-0044), set by the reader and not by its publisher: a face, a size, a line and a paper
 * the person chose, in columns the size of the screen, or scrolled. The browser lays a part out as columns beyond the
 * screen's edge, and a page is turned by moving along them.
 *
 * What is kept is a character and not a page, so another size of type, another window, or the same book on a television
 * opens at the same words (`places.ts`). What comes from the book has been through `sinephile_reading::clean`: nothing
 * in it runs and nothing in it is fetched.
 */

interface Props {
  book: BookView;
  type: Type;
  start: number;
  onSpot: (spot: Spot) => void;
  onClick: (across: number) => void;
  /** Larger or smaller letters, from the keys and the right stick. */
  onSize: (by: number) => void;
  /** A link was followed: where from, so that there is a way back. */
  onLeft: (from: number) => void;
}

const partOf = (book: number, part: number, address: string) => ({
  queryKey: ["book-part", book, part] as const,
  queryFn: async () =>
    (await ok(commands.bookPart(book, part))).replaceAll('src="picture:', `loading="eager" src="${address}`),
  staleTime: Infinity,
});

/** The part a character is in. */
export function partAt(parts: readonly { start: number; chars: number }[], char: number): number {
  let at = 0;
  parts.forEach((p, i) => {
    if (p.start <= char && (p.chars > 0 || i === 0 || p.start < char)) at = i;
  });
  return at;
}

/** Where to land in a part: at a character of it, at something named in it, or at its end. */
type Want = { char: number } | { id: string } | "end";

export const Words = forwardRef<Turner, Props>(function Words(p, ref) {
  const { book, type, onSpot, onLeft, onSize } = p;
  const view = useRef<HTMLDivElement>(null);
  const flow = useRef<HTMLDivElement>(null);
  const size = useSize(view);
  const pad = usePadMode();
  const client = useQueryClient();
  const set = useMemo(() => setting(type, size, pad ? 1.25 : 1), [type, size, pad]);
  const parts = book.words;
  const [part, setPart] = useState(() => partAt(parts, p.start));
  const want = useRef<Want>({ char: p.start - (parts[partAt(parts, p.start)]?.start ?? 0) });
  const html = useQuery(partOf(book.book, part, book.address));
  const [page, setPage] = useState(0);
  const [pages, setPages] = useState(1);
  const [glide, setGlide] = useState(false);
  // Laid out and at its place: before that, what is on the page is somewhere else in the book.
  const [ready, setReady] = useState(false);
  const all = useRef<HTMLElement[]>([]);
  const rtl = fromTheRight(book.language);

  // The next part and the one before, before they are turned to.
  useEffect(() => {
    for (const i of [part + 1, part - 1]) {
      if (parts[i]) void client.prefetchQuery(partOf(book.book, i, book.address));
    }
  }, [client, book.book, book.address, part, parts]);

  const stride = set.column + set.gap;
  /** The column something is in. */
  const columnOf = useCallback(
    (rect: DOMRect | undefined): number => {
      const box = flow.current?.getBoundingClientRect();
      if (!rect || !box) return 0;
      const along = rtl ? box.right - rect.right : rect.left - box.left;
      return Math.max(0, Math.floor((along + set.gap / 2) / stride));
    },
    [rtl, stride, set.gap],
  );
  const rectOf = (at: Range | HTMLElement, last = false): DOMRect | undefined => {
    const rects = at.getClientRects();
    return rects[last ? rects.length - 1 : 0] ?? at.getBoundingClientRect();
  };

  const placed = useRef(false);
  // The page a new layout puts the place on, until that page is the one showing.
  const laid = useRef<number | null>(null);
  useLayoutEffect(() => {
    const el = flow.current;
    const box = view.current;
    if (!el || !box || html.data === undefined || size.width === 0) return;
    all.current = blocks(el);
    const to = want.current;
    const found =
      to === "end" ? undefined : "id" in to ? el.querySelector<HTMLElement>(`#${CSS.escape(to.id)}`) : rangeOf(all.current, to.char);
    setGlide(false);
    if (set.scrolled) {
      const top = (found && (rectOf(found)?.top ?? 0) - el.getBoundingClientRect().top) ?? 0;
      box.scrollTop = to === "end" ? box.scrollHeight : top <= set.line ? 0 : top;
      setPages(1);
      setPage((laid.current = 0));
    } else {
      const columns = Math.max(1, Math.round((el.scrollWidth + set.gap) / stride));
      const count = Math.ceil(columns / set.columns);
      setPages(count);
      const column = to === "end" ? columns - 1 : found ? columnOf(rectOf(found)) : 0;
      setPage((laid.current = Math.min(count - 1, Math.floor(column / set.columns))));
    }
    placed.current = true;
    setReady(true);
  }, [html.data, set, size, stride, columnOf]);

  // What is on the page now, said to whoever keeps the place. The place is the first of it, unless the page was only
  // laid out anew: then it stays at the words it was at, or every change of the window would take it a little back.
  const say = useCallback((scrolled = false) => {
    if (laid.current !== null && laid.current !== page) return;
    laid.current = null;
    const here = parts[part];
    const el = flow.current;
    const box = view.current;
    if (!placed.current || !here || !el || !box) return;
    let first: number | null;
    let after: number | null;
    if (set.scrolled) {
      const seen = box.getBoundingClientRect();
      first = firstOn(all.current, (at, whole) => (rectOf(at, whole)?.bottom ?? 0) <= seen.top + set.above / 2);
      after = firstOn(all.current, (at, whole) => (rectOf(at, whole)?.top ?? 0) < seen.bottom - set.line);
    } else {
      const from = page * set.columns;
      first = firstOn(all.current, (at, whole) => columnOf(rectOf(at, whole)) < from);
      after = page + 1 >= pages ? null : firstOn(all.current, (at, whole) => columnOf(rectOf(at, whole)) < from + set.columns);
    }
    const was = want.current;
    const stays =
      !scrolled && was !== "end" && "char" in was && was.char >= (first ?? 0) && (after === null || was.char < after);
    const at = here.start + Math.min(stays ? was.char : (first ?? 0), here.chars);
    const end = part === parts.length - 1 ? book.chars : here.start + here.chars;
    const to = after === null ? end : here.start + after;
    want.current = { char: at - here.start };
    onSpot({ at, to: Math.max(at, to), of: book.chars });
  }, [parts, part, set, page, pages, columnOf, book.chars, onSpot]);
  useEffect(() => {
    if (ready) say();
  }, [ready, say]);

  const open = useCallback(
    (to: number, at: Want): boolean => {
      if (!parts[to]) return false;
      want.current = at;
      if (to !== part) {
        placed.current = false;
        setReady(false);
        setPart(to);
        return true;
      }
      // The same part: where it is, is known now.
      const el = flow.current;
      const box = view.current;
      if (!el || !box) return false;
      const found =
        at === "end" ? undefined : "id" in at ? el.querySelector<HTMLElement>(`#${CSS.escape(at.id)}`) : rangeOf(all.current, at.char);
      setGlide(false);
      if (set.scrolled) {
        const top = found ? (rectOf(found)?.top ?? 0) - el.getBoundingClientRect().top : 0;
        box.scrollTop = at === "end" ? box.scrollHeight : top <= set.line ? 0 : top;
        say();
      } else setPage(at === "end" ? pages - 1 : Math.min(pages - 1, Math.floor((found ? columnOf(rectOf(found)) : 0) / set.columns)));
      return true;
    },
    [parts, part, set, pages, columnOf, say],
  );
  const to = useCallback(
    (char: number) => {
      const at = partAt(parts, Math.max(0, Math.min(book.chars, char)));
      return open(at, { char: char - (parts[at]?.start ?? 0) });
    },
    [parts, book.chars, open],
  );

  // A part with nothing in it (a blank leaf the publisher left) is passed over.
  const beside = useCallback(
    (on: boolean): number | null => {
      for (let i = part + (on ? 1 : -1); parts[i]; i += on ? 1 : -1) {
        const next = parts[i + 1];
        if (parts[i]!.chars > 0 || (next ? next.start : book.chars) > parts[i]!.start) return i;
      }
      return null;
    },
    [part, parts, book.chars],
  );

  const turn = useCallback(
    (on: boolean): boolean => {
      const box = view.current;
      if (set.scrolled && box) {
        const by = (on ? 1 : -1) * (box.clientHeight - set.line * 2);
        const top = Math.max(0, Math.min(box.scrollHeight - box.clientHeight, box.scrollTop + by));
        if (Math.abs(top - box.scrollTop) > 2) {
          const reduce = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
          box.scrollTo({ top, behavior: reduce ? "auto" : "smooth" });
          return true;
        }
      } else if (page + (on ? 1 : -1) >= 0 && page + (on ? 1 : -1) < pages) {
        setGlide(true);
        setPage(page + (on ? 1 : -1));
        return true;
      }
      const next = beside(on);
      return next !== null && open(next, on ? { char: 0 } : "end");
    },
    [set, page, pages, beside, open],
  );

  const rest = useRef({ size: 0, scroll: 0 });
  useImperativeHandle(
    ref,
    (): Turner => ({
      step: turn,
      nudge: (on) => {
        const box = view.current;
        if (!set.scrolled || !box) return turn(on);
        const room = on ? box.scrollHeight - box.clientHeight - box.scrollTop : box.scrollTop;
        if (room < 2) return turn(on);
        box.scrollBy({ top: (on ? 4 : -4) * set.line, behavior: "smooth" });
        return true;
      },
      page: turn,
      to: (char) => void to(char),
      zoom: (by) => {
        onSize(by);
        return true;
      },
      close: () => false,
      sticks: ({ left, right }, dtMs) => {
        const box = view.current;
        if (set.scrolled && box) {
          const by = ((left.y + right.y) * 1_600 * dtMs) / 1000 + rest.current.scroll;
          const whole = Math.trunc(by);
          rest.current.scroll = by - whole;
          if (whole !== 0) box.scrollTop += whole;
          return { left: true, right: true };
        }
        // Up is larger, a step at a time: every step sets the whole part again.
        rest.current.size = right.y === 0 ? 0 : rest.current.size - dtMs;
        if (right.y !== 0 && rest.current.size <= 0) {
          rest.current.size = 180;
          onSize(right.y < 0 ? 1 : -1);
        }
        return { left: false, right: true };
      },
    }),
    [turn, to, onSize, set],
  );

  // Followed: a note, looked at where it is called; or a place in the book, with the way back kept.
  const [note, setNote] = useState<{ html: string; to: string } | null>(null);
  useEffect(() => setNote(null), [part, page]);
  const follow = useCallback(
    (link: string) => {
      const colon = link.indexOf(":");
      const index = Number(colon < 0 ? link : link.slice(0, colon));
      const here = want.current;
      onLeft((parts[part]?.start ?? 0) + (typeof here === "object" && "char" in here ? here.char : 0));
      setNote(null);
      open(index, colon < 0 ? { char: 0 } : { id: link.slice(colon + 1) });
    },
    [onLeft, open, part, parts],
  );
  const press = async (e: React.MouseEvent) => {
    const link = (e.target as HTMLElement).closest<HTMLElement>("a[data-to]");
    const box = view.current?.getBoundingClientRect();
    if (link?.dataset["to"]) {
      const to = link.dataset["to"];
      const words = await noteAt(to, link.textContent ?? "", (i) => client.fetchQuery(partOf(book.book, i, book.address)));
      if (words) setNote({ html: words, to });
      else follow(to);
      return;
    }
    if ((e.target as HTMLElement).closest("button")) return;
    // Words being chosen, to be copied, are not a page being turned.
    if (window.getSelection()?.isCollapsed === false) return;
    if (note) setNote(null);
    else if (box) p.onClick((e.clientX - box.left) / Math.max(1, box.width));
  };

  const wheel = useRef(0);
  const face = FACES[faceOf(type)];
  const width = set.columns * set.column + (set.columns - 1) * set.gap;
  const next = beside(true);
  const scrolling = useRef(0);
  return (
    <div
      ref={view}
      data-words
      data-paper={paperOf(type)}
      data-page-of={`${page + 1}/${pages}`}
      className={`paper absolute inset-0 ${set.scrolled ? "overflow-x-hidden overflow-y-auto [scrollbar-width:none] [&::-webkit-scrollbar]:hidden" : "overflow-hidden"}`}
      onClick={(e) => void press(e)}
      onScroll={() => {
        window.clearTimeout(scrolling.current);
        scrolling.current = window.setTimeout(() => say(true), 120);
      }}
      onWheel={(e) => {
        if (e.ctrlKey) {
          if (e.timeStamp - wheel.current > 90) onSize(e.deltaY < 0 ? 1 : -1);
          wheel.current = e.timeStamp;
        } else if (!set.scrolled && e.timeStamp - wheel.current > 220 && Math.abs(e.deltaY) > 4) {
          wheel.current = e.timeStamp;
          turn(e.deltaY > 0);
        }
      }}
    >
      <div
        className={set.scrolled ? "mx-auto" : "words-page absolute left-1/2 -translate-x-1/2"}
        style={set.scrolled ? { width, paddingTop: set.above, paddingBottom: set.above } : { top: set.above, width, height: set.height }}
      >
        <div
          ref={flow}
          lang={book.language ?? undefined}
          dir={rtl ? "rtl" : undefined}
          className={`words ${ready ? "" : "invisible"} ${type.justified ? "words-justified" : ""}`}
          style={{
            fontFamily: face.family,
            fontSize: set.size,
            lineHeight: `${set.line}px`,
            ["--column" as string]: `${set.height}px`,
            ...(set.scrolled
              ? {}
              : {
                  height: set.height,
                  columnCount: set.columns,
                  columnGap: set.gap,
                  columnFill: "auto",
                  transform: `translateX(${(rtl ? 1 : -1) * page * set.columns * stride}px)`,
                  transition: glide ? "transform 240ms var(--ease-standard)" : "none",
                }),
          }}
          dangerouslySetInnerHTML={useMemo(() => ({ __html: html.data ?? "" }), [html.data])}
        />
        {set.scrolled && ready && next !== null && (
          <button type="button" className="paper-button mx-auto mt-16 block" onClick={() => open(next, { char: 0 })}>
            Go on
          </button>
        )}
      </div>
      {html.isError && <p className="absolute inset-0 grid place-items-center text-[14px]">{html.error.message}</p>}
      {note && (
        <div
          role="dialog"
          aria-label="Note"
          className="paper paper-note absolute bottom-16 left-1/2 max-h-[44%] -translate-x-1/2 overflow-y-auto px-6 py-5"
          style={{ width: Math.min(size.width - 48, set.column + 48), fontFamily: face.family, fontSize: set.size * 0.88, lineHeight: 1.5 }}
        >
          <div className="words" dangerouslySetInnerHTML={{ __html: note.html }} />
          <button type="button" className="paper-button mt-4" onClick={() => follow(note.to)}>
            Go to it
          </button>
        </div>
      )}
    </div>
  );
});

/** A link this short is a note's mark: "12", "*", "[3]". */
const MARK = /^[\s[(]*(\d{1,4}|[*†‡§]{1,3}|[a-z])[\s\])]*$/i;
/** And a note is no longer than this. */
const NOTE = 1_500;

/** The words of the note a link leads to, or `null` when it leads to a place in the book. */
export async function noteAt(to: string, mark: string, partHtml: (part: number) => Promise<string>): Promise<string | null> {
  const colon = to.indexOf(":");
  if (colon < 0 || !MARK.test(mark)) return null;
  const html = await partHtml(Number(to.slice(0, colon))).catch(() => null);
  if (html === null) return null;
  const page = new DOMParser().parseFromString(html, "text/html");
  const at = page.getElementById(to.slice(colon + 1));
  // The mark's own place is often an empty anchor or a number within the note: the note is what holds it.
  const note = at?.closest("li, dd, p, blockquote, tr") ?? at?.closest("div") ?? at;
  const words = note?.textContent?.trim() ?? "";
  if (!note || words.length < 2 || words.length > NOTE) return null;
  // The way back up is in the reader, not in the note.
  note.querySelectorAll("a[data-to]").forEach((a) => a.removeAttribute("data-to"));
  note.querySelectorAll("[id]").forEach((el) => el.removeAttribute("id"));
  note.removeAttribute("id");
  return note.outerHTML;
}
