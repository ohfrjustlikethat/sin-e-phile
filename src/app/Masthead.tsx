import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { DESTINATIONS, type Destination, useUi } from "@/lib/store";
import { inProgress } from "@/features/downloads/format";
import { useDownloads } from "@/features/downloads/useDownloads";
import { surpriseMe } from "@/features/home/surprise";
import { ScanProgress } from "./ScanProgress";
import { RoomChip } from "@/features/together";
import { PrivateMark } from "@/features/profiles/PrivateSession";
import { ProfileAvatar } from "@/features/profiles/ProfileAvatar";
import { useProfiles } from "@/features/profiles/useProfiles";

/**
 * The masthead — SPEC.md §3.1 and §9.4, ADR-0037.
 *
 * ONE bar is both the window's title bar and the app's navigation. It replaced a left
 * rail plus a separate title strip, which together gave the app the silhouette of an
 * admin dashboard: MUBI and the Criterion Channel, the two references §9.0 names
 * first, both navigate from a single horizontal masthead and give the width to the
 * work.
 *
 * - The destinations are WORDS, not icons. An icon row is the dashboard tell.
 * - Search is a labelled button showing its key. It used to be reachable only by `/`,
 *   `Ctrl+F` and the palette, none of which appear on screen.
 * - Oxblood marks the active destination and nothing else here (§9.1: intent only).
 * - Empty space is the drag region, so the bar still moves the window.
 *
 * Downloads (Phase 13) is a word too, with the number in progress beside it, shown only
 * when there is one. The profile's avatar (Phase 14) opens Who's watching?. Surprise me
 * (Phase 18) is a word just left of Search, where the author asked for it (ADR-0056).
 */

export const LABELS: Record<Destination, string> = {
  home: "Home",
  films: "Films",
  tv: "TV Shows",
  watchlist: "Watchlist",
  live: "Live",
  reading: "Reading",
};

/** The last of the masthead's fits: 0 is all of it with room to spare. */
const TIGHTEST = 4;

/** True only inside the Tauri shell. See the note on `useWindowControls`. */
function inTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export function Masthead() {
  const { destination, settingsOpen, setSettingsOpen, downloadsOpen, setDownloadsOpen, goTab } = useUi();
  const rateOpen = useUi((s) => s.rateOpen);
  const searching = useUi((s) => s.tab === "search");
  const controls = useWindowControls();
  const downloads = useDownloads();
  const busy = inProgress(downloads.data ?? []).length;
  const { active } = useProfiles();
  const setPickerOpen = useUi((s) => s.setPickerOpen);

  // Each tab keeps its trail (Phase 16, the author): going to a tab shows the page it was left on, and
  // pressing the tab already showing goes to its start. Settings and Downloads close on the way.
  const go = (d: Destination) => goTab(d);

  // Compact when the full masthead does not fit (Phase 16: at 1280 wide on a 150% display,
  // and in TV mode's 125% zoom, "TV Shows" wrapped and the window buttons went off the
  // edge). Measured rather than set by a breakpoint, because TV mode zooms the page without
  // changing what a media query sees. How wide each fit is, is learnt while it is showing;
  // the roomiest that the space holds is taken. With six destinations (Phase 26) a 1280 px
  // window in TV mode needs a third, the mark without the name; with a room, a scan, downloads
  // or a private session in it too, less space between things, and at last small pictures with
  // their numbers (Phase 27). Words are the last to go, and the destinations keep theirs.
  //
  // What is in it comes and goes (a room, a scan, a download, a private session) and the bar's own size says nothing
  // of that, so its parts are watched too; and one whose width is not as it was learnt makes every other fit's unknown.
  const bar = useRef<HTMLElement>(null);
  const widths = useRef<number[]>([]);
  const [fit, setFit] = useState(0);
  const compact = fit > 0;
  const tight = fit > 2;
  const small = fit === TIGHTEST;
  useLayoutEffect(() => {
    const el = bar.current;
    if (!el) return;
    const parts = [...el.children].filter((c) => !c.hasAttribute("data-masthead-space")) as HTMLElement[];
    const measure = () => {
      const needs = parts.reduce((all, part) => all + part.offsetWidth, 0);
      if ((widths.current[fit] ?? needs) !== needs) widths.current = [];
      widths.current[fit] = needs;
      const holds = (f: number) => (widths.current[f] ?? 0) <= el.clientWidth;
      let want = 0;
      while (want < TIGHTEST && !holds(want)) want++;
      if (want !== fit) setFit(want);
    };
    measure();
    // Absent in the test DOM; the full masthead is then all there is.
    if (typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(measure);
    for (const watched of [el, ...parts]) ro.observe(watched);
    return () => ro.disconnect();
  }, [fit]);

  // Where the underline goes: under the active tab's label, its padding left out (px-4, px-2 when compact, then px-1.5).
  const tabs = useRef<HTMLUListElement>(null);
  const [line, setLine] = useState({ left: 0, width: 0 });
  const nothingActive = searching || settingsOpen || downloadsOpen || rateOpen;
  useLayoutEffect(() => {
    const measure = () => {
      const active = tabs.current?.querySelector<HTMLElement>("button[aria-current='page']");
      if (!active || nothingActive) {
        setLine((l) => ({ ...l, width: 0 }));
        return;
      }
      const pad = tight ? 6 : compact ? 8 : 16;
      setLine({ left: active.offsetLeft + pad, width: Math.max(0, active.offsetWidth - pad * 2) });
    };
    measure();
    window.addEventListener("resize", measure);
    return () => window.removeEventListener("resize", measure);
  }, [destination, compact, tight, nothingActive]);

  return (
    <header
      ref={bar}
      data-tauri-drag-region
      data-compact={(compact && !tight) || undefined}
      data-tight={tight || undefined}
      className="group/bar flex h-14 shrink-0 select-none items-stretch border-b border-line-subtle bg-void"
    >
      <button
        type="button"
        onClick={() => go("home")}
        aria-label="sin·e·phile — Home"
        className={`flex shrink-0 items-center gap-2.5 ${tight ? "px-3" : compact ? "pr-4 pl-5" : "pr-8 pl-6"}`}
      >
        <span className="h-3 w-3 rounded-sm bg-oxblood" aria-hidden />
        {fit < 2 && (
          <span className="font-display text-[17px] font-extrabold tracking-[-0.035em] text-ink">
            sin·e·phile
          </span>
        )}
      </button>

      <nav aria-label="Primary" className="relative flex">
        <ul ref={tabs} className="flex">
          {DESTINATIONS.map((d) => {
            // Nothing is active while search or settings is showing: a tab claiming
            // "Films" behind a page of search results says you are somewhere you are not.
            const active = !searching && !settingsOpen && !downloadsOpen && !rateOpen && destination === d;
            return (
              <li key={d} className="flex">
                <button
                  type="button"
                  onClick={() => go(d)}
                  aria-current={active ? "page" : undefined}
                  className={`relative whitespace-nowrap ${tight ? "px-1.5" : compact ? "px-2" : "px-4"} text-[13px] transition-colors duration-[var(--dur-standard)] ${
                    active ? "text-ink" : "text-ink-muted hover:text-ink"
                  }`}
                >
                  {LABELS[d]}
                </button>
              </li>
            );
          })}
        </ul>
        {/* One underline that moves to the active tab (Phase 19): sits ON the bar's bottom rule, so the active tab
            reads as part of the page below it; slides in 180 ms, and simply moves under reduced motion. */}
        <span
          aria-hidden
          data-tab-underline
          className="absolute -bottom-px left-0 h-0.5 bg-oxblood-bright transition-[transform,width,opacity] duration-[var(--dur-standard)] ease-[var(--ease-standard)]"
          style={{ transform: `translateX(${line.left}px)`, width: line.width, opacity: line.width > 0 ? 1 : 0 }}
        />
      </nav>

      <div data-tauri-drag-region data-masthead-space className="flex-1" />

      <div className={`flex shrink-0 items-center ${tight ? "gap-1 pr-2" : compact ? "gap-1.5 pr-3" : "gap-2 pr-3"}`}>
        <ScanProgress compact={compact} />
        <RoomChip compact={compact} small={small} />
        <button
          type="button"
          onClick={() => void surpriseMe()}
          className={`flex h-8 items-center whitespace-nowrap ${tight ? "px-1.5" : compact ? "px-2.5" : "px-3"} text-[13px] text-ink-muted transition-colors duration-[var(--dur-standard)] hover:text-ink`}
        >
          Surprise me
        </button>

        <button
          type="button"
          onClick={() => goTab("search")}
          aria-pressed={searching}
          className={`flex h-8 items-center gap-2.5 rounded-sm border px-3 text-[13px] transition-colors duration-[var(--dur-standard)] ${
            searching
              ? "border-oxblood-bright text-ink"
              : "border-line text-ink-muted hover:border-line-strong hover:text-ink"
          }`}
        >
          <svg width="14" height="14" viewBox="0 0 14 14" fill="none" aria-hidden className={tight ? "hidden" : ""}>
            <circle cx="6" cy="6" r="4.5" stroke="currentColor" strokeWidth="1.3" />
            <path d="M9.5 9.5L13 13" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" />
          </svg>
          Search
          <kbd className={`${compact ? "hidden" : ""} rounded-sm border border-line px-1.5 font-mono text-[11px] leading-[18px] text-ink-faint`}>
            /
          </kbd>
        </button>

        <button
          type="button"
          onClick={() => setDownloadsOpen(true)}
          aria-pressed={downloadsOpen}
          aria-label={busy > 0 ? `Downloads, ${busy} in progress` : "Downloads"}
          className={`flex h-8 items-center gap-2 whitespace-nowrap ${tight ? "px-1.5" : compact ? "px-2.5" : "px-3"} text-[13px] transition-colors duration-[var(--dur-standard)] ${
            downloadsOpen ? "text-ink" : "text-ink-muted hover:text-ink"
          }`}
        >
          {small ? (
            <svg width="14" height="14" viewBox="0 0 14 14" fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round" aria-hidden>
              <path d="M7 1.5v7M4 6l3 3 3-3M1.5 12h11" />
            </svg>
          ) : (
            "Downloads"
          )}
          {busy > 0 && (
            <span className="min-w-[18px] rounded-sm bg-oxblood px-1 text-center font-mono text-[11px] leading-[18px] text-ink">
              {busy}
            </span>
          )}
        </button>

        <PrivateMark small={small} />
        {active && (
          <button
            type="button"
            onClick={() => setPickerOpen(true)}
            aria-label={`${active.name}: switch profile`}
            className="grid h-8 w-8 place-items-center"
          >
            <ProfileAvatar profile={active} />
          </button>
        )}

        <button
          type="button"
          onClick={() => setSettingsOpen(true)}
          aria-label="Settings"
          aria-pressed={settingsOpen}
          className={`grid h-8 w-8 place-items-center transition-colors duration-[var(--dur-standard)] ${
            settingsOpen ? "text-ink" : "text-ink-muted hover:text-ink"
          }`}
        >
          <svg
            width="18" height="18" viewBox="0 0 20 20" fill="none" stroke="currentColor"
            strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden
          >
            <path d="M10 12.5a2.5 2.5 0 100-5 2.5 2.5 0 000 5z" />
            <path d="M16 10a6 6 0 00-.1-1l1.6-1.2-1.5-2.6-1.9.7A6 6 0 0012.4 4L12 2H8l-.4 2a6 6 0 00-1.7 1l-1.9-.8-1.5 2.6L4.1 9a6 6 0 000 2l-1.6 1.2 1.5 2.6 1.9-.7a6 6 0 001.7 1L8 18h4l.4-2a6 6 0 001.7-1l1.9.7 1.5-2.6L15.9 11c.1-.3.1-.7.1-1z" />
          </svg>
        </button>
      </div>

      <div className="flex shrink-0 border-l border-line-subtle">
        <WindowButton label="Minimise" onClick={controls.minimize} disabled={!controls.shell}>
          <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden>
            <path d="M0 5h10" stroke="currentColor" strokeWidth="1" />
          </svg>
        </WindowButton>
        <WindowButton
          label={controls.maximized ? "Restore" : "Maximise"}
          onClick={controls.toggleMaximize}
          disabled={!controls.shell}
        >
          {controls.maximized ? (
            <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden>
              <path
                d="M2.5 2.5h5v5h-5z M0.5 0.5h7v1 M8.5 1.5v6h-6"
                fill="none" stroke="currentColor" strokeWidth="1"
              />
            </svg>
          ) : (
            <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden>
              <rect x="0.5" y="0.5" width="9" height="9" fill="none" stroke="currentColor" strokeWidth="1" />
            </svg>
          )}
        </WindowButton>
        <WindowButton label="Close" danger onClick={controls.close} disabled={!controls.shell}>
          <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden>
            <path d="M0 0l10 10M10 0L0 10" stroke="currentColor" strokeWidth="1" />
          </svg>
        </WindowButton>
      </div>
    </header>
  );
}

/**
 * Minimise, maximise and close, wired only when the Tauri shell is present.
 *
 * WHY THE TAURI API IS LOADED LAZILY. `@tauri-apps/api` reads
 * `window.__TAURI_INTERNALS__.metadata` when a window handle is requested, and that
 * object does not exist outside the shell. Calling it at render time threw, the error
 * boundary caught it, and the whole app showed a crash screen in any plain browser,
 * including the headless one `tools/uiaudit` drives. So the controls are wired only
 * when the shell is present, and the bar still renders, inert, when it is not.
 */
function useWindowControls() {
  const [maximized, setMaximized] = useState(false);
  const [shell, setShell] = useState(inTauri());

  useEffect(() => {
    if (!shell) return;
    let cancelled = false;
    let cleanup: (() => void) | undefined;

    void import("@tauri-apps/api/window")
      .then(({ getCurrentWindow }) => {
        const win = getCurrentWindow();
        void win.isMaximized().then((m) => !cancelled && setMaximized(m));
        return win.onResized(() => {
          void win.isMaximized().then((m) => !cancelled && setMaximized(m));
        });
      })
      .then((unlisten) => {
        if (unlisten) cleanup = unlisten;
      })
      .catch(() => setShell(false));

    return () => {
      cancelled = true;
      cleanup?.();
    };
  }, [shell]);

  /** No-op outside the shell, so a click cannot throw. */
  const call = (method: "minimize" | "toggleMaximize" | "close") => () => {
    if (!shell) return;
    void import("@tauri-apps/api/window").then(({ getCurrentWindow }) => {
      void getCurrentWindow()[method]();
    });
  };

  return {
    shell,
    maximized,
    minimize: call("minimize"),
    toggleMaximize: call("toggleMaximize"),
    close: call("close"),
  };
}

function WindowButton({
  label,
  onClick,
  danger,
  disabled,
  children,
}: {
  label: string;
  onClick: () => void;
  danger?: boolean;
  disabled?: boolean;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      aria-label={label}
      onClick={onClick}
      disabled={disabled}
      // The window's own buttons are the mouse's: out of the Tab order, so Settings is followed by the page (E4). A pad
      // has View for full screen, a keyboard Alt+F4.
      tabIndex={-1}
      className={[
        "grid h-full w-12 place-items-center text-ink-muted transition-colors group-data-[compact]/bar:w-10 group-data-[tight]/bar:w-8",
        "disabled:cursor-default disabled:opacity-40",
        // §9.1: destructive actions use --danger, never oxblood, and the two are never
        // adjacent. Close is the only red thing in the masthead, and only on hover.
        danger
          ? "enabled:hover:bg-danger enabled:hover:text-ink"
          : "enabled:hover:bg-raised enabled:hover:text-ink",
      ].join(" ")}
    >
      {children}
    </button>
  );
}
