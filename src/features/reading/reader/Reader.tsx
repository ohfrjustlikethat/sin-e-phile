import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { usePageName } from "@/app/BackBar";
import { Button, ProgressBar } from "@/design-system";
import { play } from "@/design-system/focus/feedback";
import { useScreenHints, type Hint } from "@/design-system/focus/FocusLayer";
import { ShortcutsPanel } from "@/features/player/PlayerPanels";
import { setWindowFullscreen } from "@/lib/fullscreen";
import { BUTTON, claimButtons, claimSticks } from "@/lib/gamepad";
import { onEvent } from "@/lib/events";
import { commands, type BookComing, type BookView, type ReaderLook } from "@/lib/ipc";
import { megabytes } from "@/lib/size";
import { useUi } from "@/lib/store";
import { ok } from "../data";
import { MODE_NAMES, readerKey, readerMove, readerPad, READER_SHORTCUTS, shown as asShown, type Act } from "./acts";
import { After } from "./After";
import { BarButton, BottomBar, Foot, TopBar } from "./Bars";
import { Contents } from "./Contents";
import { PictureOptions, WordOptions } from "./Options";
import { Pages } from "./Pages";
import { Panels } from "./Panels";
import "./reader.css";
import { paperOf, SIZES, type Type } from "./setting";
import { roomForTwo, type Size } from "./spreads";
import { Strip } from "./Strip";
import { kept, type Spot, type Turner } from "./turner";
import { useSize } from "./useSize";
import { Words } from "./Words";

/**
 * The reader (SPEC.md Phase 26, ADR-0044): one place for everything that is read. A book of pictures is shown a page,
 * two, a strip or a panel at a time; a book of words is set in type. Whichever it is answers the same few requests
 * (`turner.ts`), so the keys, the pad, the bars, the place kept and what comes after the last page are said once, here.
 */

const NEXT: Hint = ["RT", "Next part"];
const PICTURE_HINTS: Hint[] = [
  ["A", "On"],
  ["B", "Back"],
  ["LB", "Page"],
  ["RB", "Page"],
  NEXT,
  ["X", "Guided View"],
  ["Y", "Contents"],
  ["Menu", "How it is shown"],
];
const WORD_HINTS: Hint[] = [
  ["A", "On"],
  ["B", "Back"],
  NEXT,
  ["Y", "Contents"],
  ["Menu", "How it is set"],
];
/** Something is over the page, and has the pad: a panel, or what comes after the last page. */
const PANEL_HINTS: Hint[] = [
  ["A", "Select"],
  ["B", "Close"],
];
const END_HINTS: Hint[] = [
  ["A", "Select"],
  ["LB", "Last page"],
  ["B", "Back"],
];

/** How long the bars stay when nobody asked for them, and the pointer when nobody moves it. */
const BARS_MS = 3_000;
const POINTER_MS = 2_000;
/** Nobody reads one page for longer than this: they have left. */
const AWAY_MS = 5 * 60_000;
/** Within this of the top or the bottom, a pointer is on its way to a bar. */
const EDGE = 90;

export function Reader({ part }: { part: number }) {
  const close = useUi((s) => s.closeBook);
  const client = useQueryClient();
  const book = useQuery({
    queryKey: ["open-book", part],
    queryFn: () => ok(commands.openBook(part)),
    // Opened anew every time: where it was left has changed since.
    gcTime: 0,
    staleTime: Infinity,
    retry: false,
  });
  useEffect(() => {
    const html = document.documentElement;
    html.dataset["reading"] = "";
    return () => {
      delete html.dataset["reading"];
      delete html.dataset["readerBars"];
    };
  }, []);

  // A page that did not come: the book may have been put away (nobody turned a page for ten minutes). Opened again, it
  // is where it was. A page that is damaged stays damaged, and is asked about once.
  const again = useRef(0);
  const onBroken = useCallback(() => {
    if (!book.data || Date.now() - again.current < 5_000) return;
    again.current = Date.now();
    void commands.bookSizes(book.data.book).then((r) => {
      if (r.status === "error") void client.invalidateQueries({ queryKey: ["open-book", part] });
    });
  }, [book.data, client, part]);

  // One that failed on its way may well come the next time; a file that cannot be read never will.
  const onItsWay = useRef(false);
  const onComing = useCallback(() => void (onItsWay.current = true), []);
  if (book.isError && !book.isFetching) {
    return <Refused why={book.error.message} onBack={close} {...(onItsWay.current && { onAgain: () => void book.refetch() })} />;
  }
  if (!book.data) return <Opening part={part} onComing={onComing} onBack={close} />;
  // By the part and not by the number it is open under: put away and opened again, it is the same reading.
  return <Open key={book.data.part} given={book.data} onBroken={onBroken} />;
}

/** Before its first page: nothing, for the moment a file takes; how far it has come, for one from a source. */
function Opening({ part, onComing, onBack }: { part: number; onComing: () => void; onBack: () => void }) {
  const [coming, setComing] = useState<BookComing | null>(null);
  const [slow, setSlow] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const to = usePageName();
  useEffect(() => {
    const t = window.setTimeout(() => setSlow(true), 500);
    const off = onEvent<BookComing>("book-coming", (c) => {
      if (c.part !== part) return;
      setComing(c);
      onComing();
    });
    return () => {
      window.clearTimeout(t);
      off();
    };
  }, [part, onComing]);
  useEffect(() => {
    if (slow) button.current?.focus();
  }, [slow]);
  if (!slow) return <div className="fixed inset-0 z-30 bg-void" role="status" aria-label="Opening" />;
  const far = coming?.of ? coming.done / coming.of : 0;
  return (
    <div className="fixed inset-0 z-30 flex flex-col items-start justify-center bg-base px-16">
      <p className="label">{coming ? `${coming.name} · from ${coming.from}` : "Opening"}</p>
      <p className="mt-4 font-serif text-[38px] leading-[1.08] text-ink" role="status">
        {coming ? howFar(coming) : "One moment"}
      </p>
      <div className="mt-8 w-full max-w-[420px]">
        <ProgressBar value={far} label="How far it has come" />
      </div>
      <div className="mt-9">
        <Button ref={button} size="lg" onClick={onBack}>
          Back to {to}
        </Button>
      </div>
    </div>
  );
}

/** "8 of 20 pages", "3 of 12 MB", or only what has come where nobody said how much there is. */
export function howFar({ done, of, pages }: Pick<BookComing, "done" | "of" | "pages">): string {
  if (pages) return `${done} of ${of ?? done} pages`;
  return of ? `${megabytes(done)} of ${megabytes(of)}` : megabytes(done);
}

/** It could not be opened, and why, in words; a book locked to a shop's own reader is one of the reasons. */
function Refused({ why, onBack, onAgain }: { why: string; onBack: () => void; onAgain?: () => void }) {
  const button = useRef<HTMLButtonElement>(null);
  const to = usePageName();
  useEffect(() => button.current?.focus(), []);
  return (
    <div className="fixed inset-0 z-30 flex flex-col items-start justify-center bg-base px-16">
      <p className="label">{onAgain ? "It did not come" : "It cannot be opened"}</p>
      <p className="mt-4 max-w-[30ch] font-serif text-[38px] leading-[1.08] text-ink" role="alert">
        {why}
      </p>
      <div className="mt-9 flex gap-3">
        {onAgain && (
          <Button ref={button} variant="primary" size="lg" onClick={onAgain}>
            Try again
          </Button>
        )}
        <Button ref={onAgain ? null : button} variant={onAgain ? "secondary" : "primary"} size="lg" onClick={onBack}>
          Back to {to}
        </Button>
      </div>
    </div>
  );
}

const NO_LOOK: ReaderLook = { mode: null, right_to_left: null, fit: null, alone: null };
const PLAIN: Type = { face: "serif", size: 20, leading: 16, measure: 66, paper: "dark", pages: "auto", justified: false };

/** How far down its page a strip was left: finer than the page that is kept, and only of use on this screen. */
const shareKey = (part: number) => `sin-e-phile.strip.${part}`;
function shareOf(part: number, page: number): number {
  try {
    const [p, share] = (localStorage.getItem(shareKey(part)) ?? "").split(":").map(Number);
    return p === page && share !== undefined && share > 0 && share < 1 ? share : 0;
  } catch {
    return 0;
  }
}

function Open({ given, onBroken }: { given: BookView; onBroken: () => void }) {
  // What is before and after it, once the person's sources have said what they have: and the next one is fetched.
  const around = useQuery({
    queryKey: ["book-around", given.part],
    queryFn: () => ok(commands.bookAround(given.part)),
    gcTime: 0,
    staleTime: Infinity,
    retry: false,
  }).data;
  const book = useMemo(() => (around ? { ...given, before: around.before, after: around.after } : given), [given, around]);
  const words = book.pages === 0;
  const client = useQueryClient();
  const close = useUi((s) => s.closeBook);
  const openBook = useUi((s) => s.openBook);
  const to = usePageName();
  const surface = useRef<HTMLDivElement>(null);
  const view = useSize(surface);
  const turner = useRef<Turner>(null);

  // ---- what it is and how it is shown ----
  const measured = useQuery({
    queryKey: ["book-sizes", book.book],
    queryFn: async (): Promise<Size[]> => ok(commands.bookSizes(book.book)),
    enabled: !words,
    staleTime: Infinity,
    // Pages still being unpacked have no size yet. One that never gets one is damaged, and is not waited for.
    refetchInterval: (q) => (q.state.data?.some((s) => s.width === 0) && q.state.dataUpdateCount < 40 ? 500 : false),
  });
  const sizes = useMemo(() => measured.data ?? [], [measured.data]);
  const from = useMemo(() => ({ address: book.address, drawn: book.drawn }), [book.address, book.drawn]);

  const lookKey = useMemo(() => ["reader-look", book.work], [book.work]);
  const look = useQuery({ queryKey: lookKey, queryFn: () => ok(commands.readerLook(book.work)), staleTime: Infinity });
  const setLook = useCallback(
    (change: Partial<ReaderLook>) => {
      const next = { ...NO_LOOK, ...client.getQueryData<ReaderLook>(lookKey), ...change };
      client.setQueryData(lookKey, next);
      void commands.setReaderLook(book.work, next);
    },
    [client, lookKey, book.work],
  );
  const type = useQuery({ queryKey: ["reader-type"], queryFn: () => ok(commands.readerType()), staleTime: Infinity });
  const setType = useCallback(
    (change: Partial<Type>) => {
      const next = { ...PLAIN, ...client.getQueryData<Type>(["reader-type"]), ...change };
      client.setQueryData(["reader-type"], next);
      void commands.setReaderType(next);
    },
    [client],
  );
  const typeNow = useMemo<Type>(() => ({ ...PLAIN, ...type.data }), [type.data]);
  const lookNow = look.data ?? NO_LOOK;
  const how = asShown(book, lookNow, roomForTwo(sizes, view));

  // ---- where it is ----
  const begin = words ? book.at : Math.max(0, book.at - 1);
  const [spot, setSpot] = useState<Spot>({ at: begin, to: begin, of: words ? book.chars : book.pages });
  const now = useRef(spot);
  const moved = useRef(false);
  const lastAct = useRef(Date.now());
  const keeping = useRef(0);
  const onSpot = useCallback(
    (next: Spot, share?: number) => {
      const was = now.current;
      now.current = next;
      if (was.at !== next.at || was.to !== next.to) setSpot(next);
      if (next.at !== begin) moved.current = true;
      if (!moved.current) return;
      window.clearTimeout(keeping.current);
      keeping.current = window.setTimeout(() => {
        void commands.keepBookPlace(book.part, kept(now.current, words), now.current.of);
        try {
          if (share !== undefined) localStorage.setItem(shareKey(book.part), `${next.at}:${share.toFixed(4)}`);
        } catch {
          // Storage may be missing: the page is kept all the same.
        }
      }, 400);
    },
    [begin, book.part, words],
  );
  // Put down: what was read, and for how long somebody was there to read it.
  const seconds = useRef(0);
  useEffect(() => {
    const t = window.setInterval(() => {
      if (document.visibilityState === "visible" && Date.now() - lastAct.current < AWAY_MS) seconds.current += 1;
    }, 1000);
    return () => {
      window.clearInterval(t);
      window.clearTimeout(keeping.current);
      if (moved.current) {
        void commands.putBookDown(book.part, kept(now.current, words), now.current.of, seconds.current);
      }
    };
  }, [book.part, words]);

  // ---- what is over it ----
  const [panel, setPanel] = useState<"options" | "contents" | "keys" | null>(null);
  const [ended, setEnded] = useState(false);
  const [bars, setBars] = useState<"shown" | "asked" | null>("shown");
  const [said, setSaid] = useState<string | null>(null);
  const [idle, setIdle] = useState(false);
  // Where a link, the line or the contents left from: one way back.
  const [left, setLeft] = useState<number | null>(null);
  const showing = bars !== null || panel !== null;
  useEffect(() => {
    if (bars !== "shown") return;
    const t = window.setTimeout(() => setBars((b) => (b === "shown" ? null : b)), BARS_MS);
    return () => window.clearTimeout(t);
  }, [bars]);
  useEffect(() => {
    if (!said) return;
    const t = window.setTimeout(() => setSaid(null), 1_800);
    return () => window.clearTimeout(t);
  }, [said]);
  useEffect(() => {
    const html = document.documentElement;
    if (showing) html.dataset["readerBars"] = "";
    else delete html.dataset["readerBars"];
  }, [showing]);

  // The keys and the pad begin at the page, and come back to it when what was over it goes.
  const over = panel !== null || (ended && how.mode !== "strip") || (ended && words);
  const hints = words ? WORD_HINTS : PICTURE_HINTS;
  useScreenHints(panel ? PANEL_HINTS : over ? END_HINTS : book.after ? hints : hints.filter((h) => h !== NEXT));
  useEffect(() => {
    if (!over) surface.current?.focus({ preventScroll: true });
  }, [over]);

  // The screen stays lit while somebody reads: turning a page is all the sign there is of them.
  useEffect(() => {
    let lock: { release: () => Promise<void> } | null = null;
    let gone = false;
    const take = () => {
      if (document.visibilityState !== "visible") return;
      navigator.wakeLock?.request("screen").then(
        (l) => (gone ? void l.release() : (lock = l)),
        () => {},
      );
    };
    take();
    const t = window.setInterval(() => {
      if (Date.now() - lastAct.current > AWAY_MS * 2 && lock) {
        void lock.release();
        lock = null;
      }
    }, 60_000);
    document.addEventListener("visibilitychange", take);
    return () => {
      gone = true;
      window.clearInterval(t);
      document.removeEventListener("visibilitychange", take);
      void lock?.release();
    };
  }, []);

  // Full screen that the reader asked for ends with it.
  const mine = useRef(false);
  const fullscreen = useCallback(async () => {
    mine.current = await setWindowFullscreen();
  }, []);
  useEffect(
    () => () => {
      if (mine.current) void setWindowFullscreen(false);
    },
    [],
  );

  const goPart = (on: boolean) => {
    const beside = on ? book.after : book.before;
    if (beside) openBook(beside.part);
    else setSaid(on ? "There is no part after this one" : "There is no part before this one");
  };
  const atEnd = (on: boolean) => {
    if (!on) {
      setSaid(book.before ? `The beginning. ${book.before.name} is before it` : "The beginning");
      return play("edge");
    }
    moved.current = true;
    // A strip has what comes after beneath it: seen already, the next step is into it.
    if (!words && how.mode === "strip" && book.after) return openBook(book.after.part);
    setEnded(true);
  };
  const go = (at: number, leaving = true) => {
    if (leaving) setLeft(now.current.at);
    setEnded(false);
    turner.current?.to(at);
  };

  const run = (act: Act): void => {
    lastAct.current = Date.now();
    const t = turner.current;
    switch (act.kind) {
      case "side":
        return run({ kind: how.mode === "strip" && !words ? "page" : "step", on: act.right !== (words ? false : how.rightToLeft) });
      case "nudge":
      case "step":
      case "page": {
        if (ended) {
          if (act.on) {
            if (book.after) openBook(book.after.part);
          } else setEnded(false);
          return;
        }
        if (bars) setBars(null);
        const done = act.kind === "nudge" ? (t?.nudge ?? t?.step)?.(act.on) : t?.[act.kind](act.on);
        if (done) play("move");
        else if (t) atEnd(act.on);
        return;
      }
      case "ends":
        return go(act.last ? now.current.of - 1 : 0);
      case "part":
        return goPart(act.on);
      case "zoom":
        return void t?.zoom(act.by);
      case "mode":
        if (!words) {
          setLook({ mode: act.mode });
          setSaid(MODE_NAMES[act.mode]);
        }
        return;
      case "guided":
        if (words) return;
        setLook({ mode: how.mode === "panels" ? null : "panels" });
        return setSaid(how.mode === "panels" ? "Whole pages" : MODE_NAMES.panels);
      case "fit": {
        if (words || how.mode === "panels") return;
        const fits = how.mode === "strip" ? (["page", "width"] as const) : (["page", "width", "height"] as const);
        const next = fits[(fits.indexOf(how.fit as "page") + 1) % fits.length]!;
        setLook({ fit: next });
        return setSaid({ page: "The whole page", width: "The width of the screen", height: "The height of the screen" }[next]);
      }
      case "contents":
      case "options":
      case "keys":
        return setPanel((p) => (p === act.kind ? null : act.kind));
      case "bars":
        return setBars((b) => (b ? null : "asked"));
      case "fullscreen":
        return void fullscreen();
      case "back":
        if (panel) return setPanel(null);
        if (t?.close()) return;
        return close();
    }
  };

  // One listener each throughout, which asks for the newest handler: a page turned between two presses is not missed.
  const acting = useRef({ run, panel, ended });
  acting.current = { run, panel, ended };
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.defaultPrevented) return;
      const act = readerKey(e);
      if (!act) return;
      const { panel, ended } = acting.current;
      const target = e.target as HTMLElement | null;
      const held = target?.closest?.("button, input, a, select");
      // What has the focus is pressed by its own keys: a button by Space and Enter, the line by the arrows.
      if (held && (act.kind === "bars" || (act.kind === "step" && e.key === " "))) return;
      if (held instanceof HTMLInputElement && e.key.startsWith("Arrow")) return;
      if ((panel || ended) && !["back", "options", "contents", "keys", "fullscreen"].includes(act.kind)) {
        // Over the page, only what is over it is asked anything; past the end, back is to the last page.
        if (panel || act.kind === "nudge" || act.kind === "side") return;
      }
      e.preventDefault();
      acting.current.run(act);
    };
    // Before the app's own Back, which would leave a page looked at closer rather than let go of it.
    window.addEventListener("keydown", onKey, true);
    const release = claimButtons((button) => {
      const { panel, ended } = acting.current;
      if (button === BUTTON.VIEW) return acting.current.run({ kind: "fullscreen" }), true;
      const act = readerPad(button);
      if (!act) return true;
      if (panel || ended) {
        if (button === BUTTON.A) return false;
        if (panel && !["back", "options", "contents"].includes(act.kind)) return true;
      }
      acting.current.run(act);
      return true;
    });
    return () => {
      window.removeEventListener("keydown", onKey, true);
      release();
    };
  }, []);
  useEffect(() => {
    const el = surface.current;
    const onMove = (e: Event) => {
      e.preventDefault();
      acting.current.run(readerMove((e as CustomEvent<string>).detail));
    };
    el?.addEventListener("pad-move", onMove);
    return () => el?.removeEventListener("pad-move", onMove);
  }, []);
  useEffect(() => {
    if (over) return;
    return claimSticks((sticks, dt) => {
      if (sticks.left.x || sticks.left.y || sticks.right.x || sticks.right.y) lastAct.current = Date.now();
      return turner.current?.sticks?.(sticks, dt) ?? { left: false, right: false };
    });
  }, [over]);

  const onClick = useCallback((across: number) => {
    const act = acting.current.run;
    if (across < 0.3) act({ kind: "side", right: false });
    else if (across > 0.7) act({ kind: "side", right: true });
    else act({ kind: "bars" });
  }, []);
  const onStripClick = useCallback(() => acting.current.run({ kind: "bars" }), []);
  const onTurn = useCallback((on: boolean) => acting.current.run({ kind: "page", on }), []);
  const onSize = useCallback(
    (by: number) => {
      const was = client.getQueryData<Type>(["reader-type"])?.size ?? PLAIN.size;
      const size = by === 0 ? PLAIN.size : Math.min(SIZES.most, Math.max(SIZES.least, was + by));
      if (size !== was) setType({ size });
      setSaid(`Letters ${size}`);
    },
    [client, setType],
  );
  const onLeft = useCallback((at: number) => setLeft(at), []);

  // The pointer goes while nobody moves it; near an edge it is on its way to a bar.
  const still = useRef(0);
  const last = useRef({ x: 0, y: 0 });
  const onMouse = (e: React.MouseEvent) => {
    if (last.current.x === e.clientX && last.current.y === e.clientY) return;
    last.current = { x: e.clientX, y: e.clientY };
    lastAct.current = Date.now();
    setIdle(false);
    window.clearTimeout(still.current);
    still.current = window.setTimeout(() => setIdle(true), POINTER_MS);
    const near = e.clientY < EDGE || e.clientY > window.innerHeight - EDGE;
    if (near) setBars((b) => b ?? "shown");
    if (near && bars === "shown") setBars("asked");
    else if (!near && bars === "asked" && (e.target as HTMLElement).closest("[data-bar]") === null) setBars("shown");
  };
  useEffect(() => () => window.clearTimeout(still.current), []);

  const loaded = words ? type.isFetched : look.isFetched && !measured.isPending;
  const start = now.current.at;
  const after = (
    <After book={book} asked={around?.asked ?? false} focused={ended} onNext={() => book.after && openBook(book.after.part)} onLeave={close} />
  );
  const covered = ended && (words || how.mode !== "strip");
  return (
    <div className={`fixed inset-0 z-30 overflow-hidden bg-void ${idle && !showing ? "cursor-none" : ""}`} data-paper={words ? paperOf(typeNow) : undefined} onMouseMove={onMouse}>
      <div
        ref={surface}
        tabIndex={0}
        role="document"
        aria-label={`${book.title}, ${book.name}`}
        data-pad-own
        data-no-focus-ring
        data-mode={words ? "words" : how.mode}
        className={`absolute inset-0 outline-none ${covered ? "invisible" : ""}`}
      >
        {!loaded ? null : words ? (
          <>
            <Words ref={turner} book={book} type={typeNow} start={start} onSpot={onSpot} onClick={onClick} onSize={onSize} onLeft={onLeft} />
            <div className="paper contents" data-paper={paperOf(typeNow)}>
              <Foot book={book} spot={spot} />
            </div>
          </>
        ) : how.mode === "strip" ? (
          <Strip
            ref={turner}
            from={from}
            sizes={sizes}
            joined={book.strip}
            fit={how.fit}
            start={start}
            share={shareOf(book.part, start)}
            onSpot={onSpot}
            onClick={onStripClick}
            onBroken={onBroken}
            after={after}
          />
        ) : how.mode === "panels" ? (
          <Panels
            ref={turner}
            book={book.book}
            from={from}
            sizes={sizes}
            rightToLeft={how.rightToLeft}
            start={start}
            onSpot={onSpot}
            onClick={onClick}
            onTurn={onTurn}
            onBroken={onBroken}
          />
        ) : (
          <Pages
            ref={turner}
            from={from}
            sizes={sizes}
            double={how.mode === "double"}
            alone={how.alone}
            rightToLeft={how.rightToLeft}
            fit={how.fit}
            start={start}
            onSpot={onSpot}
            onClick={onClick}
            onTurn={onTurn}
            onBroken={onBroken}
          />
        )}
      </div>

      {covered && (
        <div role="dialog" aria-label="After the last page" className="absolute inset-0 z-[5] grid place-items-center overflow-y-auto bg-base">
          {after}
        </div>
      )}

      {bars && (
        <>
          <TopBar to={to} book={book} onBack={close}>
            <BarButton name="Contents" onClick={() => run({ kind: "contents" })} />
            <BarButton name={words ? "How it is set" : "How it is shown"} onClick={() => run({ kind: "options" })} />
            <BarButton name="Full screen" onClick={() => run({ kind: "fullscreen" })} />
          </TopBar>
          <BottomBar
            book={book}
            from={from}
            sizes={sizes}
            spot={spot}
            rightToLeft={!words && how.mode !== "strip" && how.rightToLeft}
            onGo={(at, done) => {
              if (left === null) setLeft(now.current.at);
              go(at, false);
              if (done) lastAct.current = Date.now();
            }}
          >
            {left !== null && left !== spot.at && (
              <BarButton
                name="Back to where I was"
                onClick={() => {
                  go(left, false);
                  setLeft(null);
                }}
              />
            )}
            {book.before && <BarButton name={`← ${book.before.name}`} onClick={() => goPart(false)} />}
            {book.after && <BarButton name={`${book.after.name} →`} onClick={() => goPart(true)} />}
          </BottomBar>
        </>
      )}

      {said && (
        <p role="status" data-reader-chrome className="pointer-events-none absolute bottom-24 left-1/2 z-10 -translate-x-1/2 rounded-sm bg-overlay px-4 py-2 text-[13px] text-ink">
          {said}
        </p>
      )}

      {panel === "contents" && (
        <Contents
          book={book}
          from={from}
          sizes={sizes}
          rightToLeft={how.rightToLeft}
          at={spot.at}
          onGo={(at) => {
            setPanel(null);
            go(at);
          }}
          onClose={() => setPanel(null)}
        />
      )}
      {panel === "options" &&
        (words ? (
          <WordOptions type={typeNow} onType={setType} onKeys={() => setPanel("keys")} onClose={() => setPanel(null)} />
        ) : (
          <PictureOptions shown={how} look={lookNow} onLook={setLook} onKeys={() => setPanel("keys")} onClose={() => setPanel(null)} />
        ))}
      {panel === "keys" && (
        <div
          data-reader-chrome
          className="absolute inset-0 z-20 bg-black/70"
          onClick={(e) => e.target === e.currentTarget && setPanel(null)}
        >
          <ShortcutsPanel onClose={() => setPanel(null)} of={READER_SHORTCUTS} />
        </div>
      )}
    </div>
  );
}
