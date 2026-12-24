/**
 * Seamless resume (ADR-0044; Phase 19, E12): what the last run left, so this one starts there.
 *
 * The page, its trail, scroll and focus come back through the store and the scroll memory, which keep themselves in
 * local storage. This keeps the rest: whether the last run ended cleanly (a run marks itself running and a clean close
 * unmarks it, so a mark still there at launch means it crashed or was killed), and the film that was playing, so a
 * relaunch can offer it at its place (the position itself is the backend's, saved as it plays).
 *
 * Every read and write is guarded: storage can be missing or full, and continuity is a courtesy, never a way to fail.
 */

const KEY = "sin-e-phile.session";

export interface Film {
  mediaItemId: number;
  title: string;
}

interface Session {
  running: boolean;
  playing: Film | null;
}

/** What the last run left. */
export interface Resumed {
  /** It ended without closing: a crash, or the process was killed. */
  crashed: boolean;
  /** A film was playing when it ended: offered at its place. */
  film: Film | null;
}

function read(): Session | null {
  try {
    const raw = localStorage.getItem(KEY);
    if (!raw) return null;
    const s = JSON.parse(raw) as Partial<Session>;
    const p = s.playing;
    const film = p && typeof p.mediaItemId === "number" && typeof p.title === "string" ? p : null;
    return { running: s.running === true, playing: film };
  } catch {
    return null;
  }
}

function write(s: Session): void {
  try {
    localStorage.setItem(KEY, JSON.stringify(s));
  } catch {
    /* storage unavailable: no continuity this time */
  }
}

/** At launch, once: what the last run left; this run is marked running. The film is kept until it is resumed or
 * declined (`forgetFilm`), so a second crash before then still offers it. */
export function startSession(): Resumed {
  const before = read();
  write({ running: true, playing: before?.playing ?? null });
  return { crashed: before?.running === true, film: before?.playing ?? null };
}

/** The film now playing, or none: kept as it changes. */
export function recordPlaying(film: Film | null): void {
  const s = read();
  write({ running: s?.running ?? true, playing: film });
}

/** A clean close: the next launch is not a crash. What was playing stays, to be offered. */
export function endSession(): void {
  const s = read();
  write({ running: false, playing: s?.playing ?? null });
}

/** The offer was taken or declined. */
export function forgetFilm(): void {
  const s = read();
  write({ running: s?.running ?? true, playing: null });
}

/**
 * Record a clean close whichever way the window goes: Tauri's close request (in the app's own window, where a page's
 * unload events cannot be relied on as the webview is torn down), and the page hiding or unloading (a browser, a
 * reload). Returns the way to stop listening.
 */
export function watchForClose(): () => void {
  window.addEventListener("pagehide", endSession);
  window.addEventListener("beforeunload", endSession);
  let unlisten: (() => void) | null = null;
  let stopped = false;
  if (typeof window !== "undefined" && "__TAURI_INTERNALS__" in window) {
    void import("@tauri-apps/api/window")
      .then(({ getCurrentWindow }) => getCurrentWindow().onCloseRequested(() => endSession()))
      .then((off) => {
        if (stopped) off();
        else unlisten = off;
      })
      .catch(() => {});
  }
  return () => {
    stopped = true;
    window.removeEventListener("pagehide", endSession);
    window.removeEventListener("beforeunload", endSession);
    unlisten?.();
  };
}
