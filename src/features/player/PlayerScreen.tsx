import { listen } from "@tauri-apps/api/event";
import { shrinkInto } from "@/design-system/focus/leave";
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import {
  commands,
  type ChapterView,
  type OnScreenView,
  type PlayerStateView,
  type PlayPlanView,
  type TrackView,
} from "@/lib/ipc";
import { useFaces } from "@/lib/onScreen";
import { useNightMode } from "@/lib/night";
import { useUi, type Playing } from "@/lib/store";
import { chapterTarget, clock, glide, keyIntent, nextSpeed, type Intent } from "./intents";
import { usePadMode } from "@/design-system/focus/FocusLayer";
import { onPlayerIntent, type Hand } from "./intentBus";
import { PauseOverlay } from "./PauseOverlay";
import { episodeLine, nextLine, shortPlace, named } from "./place";
import { ChaptersPanel, PICTURE_DEFAULT, PlayerMenu, ShortcutsPanel, StatsPanel, type Picture } from "./PlayerPanels";
import { EndCard, NextEpisodeCard } from "./WhatNext";
import { moment, playsAt, prepareNow } from "./endCard";
import { asks, nextSleep, sleepWords, useEvening } from "./evening";
import { pressed, repeatWords, type Repeat } from "./repeat";
import { SkipChip, useSkips } from "./SkipChip";
import { StallNote } from "./StallNote";
import { useStall } from "./stall";
import { known, type Part } from "./skips";
import { previewLeft, tileAt } from "./scrubPreview";
import { useMadeNotice } from "@/lib/madeSubtitles";
import { usePlaybackChoice } from "@/lib/playbackChoice";
import { setWindowFullscreen } from "@/lib/fullscreen";
import { onScaleChange } from "@/lib/scale";
import { toast } from "@/lib/toast";
import { trackLabel } from "./trackLabel";

/**
 * The player — SPEC.md Phase 8, ADR-0020 (solid chrome through cutouts) and ADR-0021
 * (a still frame under the pause overlay).
 *
 * The video is a native window above this page, so nothing here can be drawn OVER it.
 * Instead each chrome panel reports its outline, and the native window cuts that shape
 * out of itself: the page shows through exactly where a panel is. Panels are therefore
 * solid, with a hard edge and a radius the cutout matches (ADR-0020). When paused, the
 * video window is hidden and the page draws the frame as an ordinary image, so the
 * pause overlay can dim it like any HTML.
 */

/** Hide or show the pointer over the picture; outside the app's window (the UI audit's browser) there is none. */
function tellPointer(hidden: boolean): void {
  try {
    void commands.playerCursor(hidden).catch(() => {});
  } catch {
    // Not inside Tauri.
  }
}

// The author's answer (Phase 16): three seconds without the mouse or the pad, in a window and in full screen.
const HIDE_AFTER_MS = 3000;
// Two clicks on the picture this close together are a double click (Windows' default is 500 ms).
const DOUBLE_CLICK_MS = 500;

function inTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/** A backend event, for as long as the component is mounted. Inert outside the Tauri shell. */
function useTauriEvent<T>(name: string, on: (payload: T) => void) {
  const handler = useRef(on);
  handler.current = on;
  useEffect(() => {
    if (!inTauri()) return;
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    void listen<T>(name, (e) => handler.current(e.payload)).then((u) => {
      if (cancelled) u();
      else unlisten = u;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [name]);
}

/** `player-state`, four times a second, about the film playing now. */
function usePlayerState(playing: Playing | null): PlayerStateView | null {
  const [state, setState] = useState<PlayerStateView | null>(null);
  // One episode follows another without the player closing, and until the next is loaded its reports are still about
  // the last: taken for the new one's, they would skip its opening from the old place, and save that place.
  const seen = useRef<number | null>(null);
  const before = useRef<number | null>(null);
  useLayoutEffect(() => {
    before.current = seen.current;
    setState(null);
  }, [playing]);
  useTauriEvent<PlayerStateView>("player-state", (s) => {
    seen.current = s.open ?? null;
    if (before.current === null || s.open !== before.current) setState(s);
  });
  return state;
}

/** What is opening, until its first frame. An episode that follows another starts at once, and says so only if it
 * does not. */
const FOLLOWS_WITHIN_MS = 1200;
function Opening({ playing, heading, where }: { playing: Playing; heading: string; where: string | null }) {
  const [said, setSaid] = useState(!playing.follows);
  useEffect(() => {
    setSaid(!playing.follows);
    if (!playing.follows) return;
    const t = window.setTimeout(() => setSaid(true), FOLLOWS_WITHIN_MS);
    return () => window.clearTimeout(t);
  }, [playing]);
  if (!said) return null;
  return (
    <div className="absolute inset-x-0 top-[36%] flex flex-col items-center gap-4 text-center">
      <p className="label text-ink-muted">{playing.start ? `Resuming from ${clock(playing.start)}` : "Opening"}</p>
      <h1 className="max-w-[70%] font-serif text-[52px] leading-[1.02] tracking-[-0.015em]">{heading}</h1>
      {where && <p className="text-[17px] text-ink-muted">{where}</p>}
    </div>
  );
}

async function setFullscreen(on: boolean) {
  // From any window state: a maximised window kept its old height in full screen (src/lib/fullscreen.ts).
  await setWindowFullscreen(on);
}

export function PlayerScreen({ mini = false }: { mini?: boolean } = {}) {
  const playing = useUi((s) => s.playing);
  const stopPlaying = useUi((s) => s.stopPlaying);
  const openDetail = useUi((s) => s.openDetail);
  const state = usePlayerState(playing);
  // The pause overlay's data, fetched as playback starts so pausing only paints.
  const details = useQuery({
    queryKey: ["pause-details", playing?.mediaItemId],
    queryFn: async () => {
      const r = await commands.pauseDetails(playing?.mediaItemId ?? 0);
      if (r.status === "error") throw new Error(r.error);
      return r.data;
    },
    enabled: playing?.mediaItemId != null,
    staleTime: Infinity,
  });
  // Chapters, once the file is open: their titles for the overlay, their marks for the bar. And its opening, recap and
  // credits (Phase 24), which may be found while it plays.
  const [chapters, setChapters] = useState<ChapterView[]>([]);
  const [parts, setParts] = useState<Part[]>([]);
  const askParts = useCallback(() => {
    void commands.playerChapters().then((r) => setChapters(r.status === "ok" ? r.data : []));
    void commands.playerParts().then((r) => setParts(r.status === "ok" ? known(r.data) : []));
  }, []);
  useEffect(() => {
    setChapters([]);
    setParts([]);
  }, [playing]);
  useEffect(() => {
    if (state?.started) askParts();
  }, [state?.started, askParts]);
  useTauriEvent<null>("player-parts", askParts);
  // A chapter named only by its time ("00:00:00.000", as some files have) says nothing the clock does not.
  const rawChapter = state?.chapter != null ? (chapters[state.chapter]?.title ?? null) : null;
  const chapterTitle = rawChapter && !/^[\d:.]+$/.test(rawChapter.trim()) ? rawChapter : null;

  // The latest position, for saving on the way out (Phase 8 E4).
  const last = useRef<{ position: number; duration: number | null }>({ position: 0, duration: null });
  useEffect(() => {
    if (state?.position != null) last.current = { position: state.position, duration: state.duration };
  }, [state]);

  // The episodes either side (SPEC.md Phase 11): N/P and the stick clicks, and the card.
  const play = useUi((s) => s.play);
  // An episode at random that nothing can play is no loss: another is drawn, from those on this PC.
  const [atHand, setAtHand] = useState(false);
  const neighbours = useQuery({
    queryKey: ["neighbours", playing?.mediaItemId, playing?.shuffle === true, atHand],
    queryFn: async () => {
      const r = await commands.episodeNeighbours(playing?.mediaItemId ?? 0, playing?.shuffle === true, atHand);
      return r.status === "ok" ? r.data : { previous: null, next: null };
    },
    enabled: playing?.mediaItemId != null,
    staleTime: Infinity,
  });
  const { autoplay, audio, quality, preferred } = usePlaybackChoice();
  const [dismissed, setDismissed] = useState(false);
  const [finished, setFinished] = useState(false);
  // The next episode nothing here can play is not offered over this one: the end card says so instead.
  const [gone, setGone] = useState<{ id: number; why: string } | null>(null);
  useEffect(() => {
    setDismissed(false);
    setFinished(false);
    setGone(null);
    setAtHand(false);
  }, [playing]);
  const following = neighbours.data?.next ?? null;
  const missing = following !== null && gone?.id === following.id ? { next: following, why: gone.why } : null;
  const next = missing ? null : following;
  // An episode is named by its show first, then where it sits (Phase 16, the author's round 8).
  const place = details.data?.show ?? null;
  const heading = place?.title ?? playing?.title ?? "";
  const where = place ? episodeLine(place) : null;
  const barTitle = place
    ? [place.title, shortPlace(place.season, place.episode) || null, named(place.episode_title)].filter(Boolean).join(" · ")
    : (playing?.title ?? "");
  const at = state?.position ?? null;
  const length = state?.duration ?? null;
  const ends = parts.filter((p) => p.kind === "credits").at(-1);
  // Somebody who watches the credits is not asked over them: the card comes at the end.
  const credits = ends ? (ends.skip === "never" && length !== null ? { from: length, to: null } : ends) : null;
  const now = moment({ hasNext: !!next, position: at, duration: length, ended: !!state?.ended, credits, dismissed });
  const showNextCard = now === "next-episode" && !!next;
  useEffect(() => {
    // A film's credits have played: stop the video, and the end card takes the screen.
    if (now === "end-card" && !finished) {
      setFinished(true);
      void commands.playerClose();
    }
  }, [now, finished]);
  // The next episode is made ready as this one ends (Phase 24, E2), and what was asked for is not asked for twice.
  const ready = useRef<{ id: number; plan: PlayPlanView | null } | null>(null);
  const going = useRef(false);
  useEffect(() => {
    going.current = false;
  }, [playing]);
  const sleep = useEvening((s) => s.sleep);
  const setSleep = useEvening((s) => s.setSleep);
  const shuffle = playing?.shuffle === true;
  const goTo = useCallback(
    async (id: number) => {
      if (going.current) return;
      going.current = true;
      const made = ready.current?.id === id ? ready.current.plan : null;
      const r = made ? null : await commands.preparePlay(id, audio, quality, preferred);
      if (r?.status === "error") {
        // This one is still playing, or its end card is up: it is not taken away for one that cannot be played.
        going.current = false;
        if (shuffle) setAtHand(true);
        setGone({ id, why: r.error });
        setNudge(`That episode cannot be played: ${r.error}`);
        return;
      }
      const plan = made ?? r?.data;
      if (!plan) return;
      useEvening.getState().nextEpisode();
      if (useEvening.getState().sleep === "episode") setSleep(null);
      play({
        target: plan.open,
        title: plan.title,
        mediaItemId: id,
        start: shuffle ? null : plan.start,
        follows: made !== null,
        shuffle,
      });
    },
    [audio, quality, preferred, play, setSleep, shuffle],
  );
  const nextId = next?.id ?? null;
  const local = !/^https?:/i.test(playing?.target ?? "");
  const prepare =
    !dismissed &&
    sleep !== "episode" &&
    prepareNow({ hasNext: nextId !== null, position: at, duration: length, credits }, state?.buffered_until ?? null, local);
  useEffect(() => {
    if (!prepare || nextId === null || ready.current?.id === nextId) return;
    ready.current = { id: nextId, plan: null };
    void commands.prepareNext(nextId, audio, quality, preferred).then((r) => {
      if (ready.current?.id !== nextId) return;
      if (r.status === "ok") ready.current.plan = r.data;
      else {
        if (shuffle) setAtHand(true);
        setGone({ id: nextId, why: r.error });
      }
    });
  }, [prepare, nextId, audio, quality, preferred, shuffle]);
  // The card counts down over the credits, waits when autoplay is off or the sleep timer ends here, and asks when
  // nobody has touched anything for three episodes. Decided as it comes up: reaching for it is not an answer.
  const [card, setCard] = useState<{ at: number; how: "counts" | "waits" | "asks" } | null>(null);
  useEffect(() => {
    if (!showNextCard) return setCard(null);
    const evening = useEvening.getState();
    const how = !autoplay || evening.sleep === "episode" ? "waits" : asks(evening) ? "asks" : "counts";
    setCard((c) => c ?? { at: last.current.position, how });
  }, [showNextCard, autoplay]);
  const left =
    card?.how === "counts" && at !== null && length !== null
      ? Math.max(0, state?.ended ? 0 : Math.ceil(playsAt(length, credits, card.at) - at))
      : null;
  const atOnce = showNextCard && card?.how === "counts" && ends?.skip === "by_itself";
  useEffect(() => {
    if (nextId !== null && (left === 0 || atOnce)) void goTo(nextId);
  }, [left, atOnce, nextId, goTo]);
  /** The card is answered: learnt from, as the other parts' buttons are. */
  const answerNext = (yes: boolean) => {
    useEvening.getState().touch();
    if (ends && ends.to === null) void commands.noteSkip("credits", yes);
    if (yes && nextId !== null) void goTo(nextId);
    else setDismissed(true);
  };
  const nextCard = useRef<HTMLDivElement>(null);

  // Scrub thumbnails (Phase 11): made in the background for a file on this machine; asked
  // for until they exist. A stream has none, and the preview shows the time alone.
  const [hover, setHover] = useState<{ time: number; x: number; barLeft: number; barWidth: number } | null>(null);
  const sheets = useQuery({
    queryKey: ["scrub-sheets", playing?.target],
    queryFn: async () => {
      const r = await commands.scrubThumbs();
      return r.status === "ok" ? r.data : null;
    },
    enabled: !!state?.started,
    refetchInterval: (q) => (q.state.data ? false : 10_000),
  });
  const [sheetImages, setSheetImages] = useState<Record<number, string>>({});
  const asked = useRef(new Set<number>());
  useEffect(() => {
    setSheetImages({});
    asked.current = new Set();
  }, [playing]);
  const tile = hover && sheets.data ? tileAt(hover.time, sheets.data) : null;
  const wanted = tile?.sheet;
  useEffect(() => {
    if (wanted === undefined || asked.current.has(wanted)) return;
    asked.current.add(wanted);
    void commands.scrubSheet(wanted).then((r) => {
      if (r.status === "ok") setSheetImages((m) => ({ ...m, [wanted]: r.data }));
    });
  }, [wanted]);
  const preview = useRef<HTMLDivElement>(null);

  // Phase 11's controls: the pad's menu, the shortcuts list, statistics, picture,
  // the sound's timing, picture-in-picture and the mini player.
  const setMini = useUi((s) => s.setMini);
  const [panel, setPanel] = useState<"menu" | "shortcuts" | "chapters" | null>(null);
  const [stats, setStats] = useState(false);
  const [picture, setPicture] = useState<Picture>(PICTURE_DEFAULT);
  const [audioDelayMs, setAudioDelayMs] = useState(0);
  const menuPanel = useRef<HTMLDivElement>(null);
  const statsPanel = useRef<HTMLDivElement>(null);
  const shortcutsPanel = useRef<HTMLDivElement>(null);
  const pipFrom = useRef<{ x: number; y: number; w: number; h: number; maximized: boolean } | null>(null);
  const [pip, setPip] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // Every copy was tried and none would start (SPEC.md Phase 9: fallback is silent
  // until there is nothing left to fall back to).
  useTauriEvent<string>("player-failed", setError);
  // Appendix F, I20: another app holds the sound device, so this film plays without sound rather than waiting 1.3 s
  // for it. Said once, shown quietly beside the time, and tried again from the menu.
  const [soundBusy, setSoundBusy] = useState(false);
  useTauriEvent<boolean>("player-sound-busy", (busy) => {
    setSoundBusy(busy);
    if (busy) toast("Another app is using the sound device, so this is playing without sound. Try sound again is in the menu.", "neutral");
  });
  const retrySound = () =>
    void commands.playerSoundRetry().then((r) => {
      const back = r.status === "ok" && r.data;
      setSoundBusy(!back);
      toast(back ? "Sound is back." : "The sound device is still in use by another app.", "neutral");
    });
  const [still, setStill] = useState<string | null>(null);
  // Phase 23 (Tier 2, once fetched): the cast is learnt as the film plays, and a paused frame is compared with it.
  // Which pause asked, so an answer for one already left is dropped.
  const names = useFaces().data;
  const namesFaces = !!names?.allowed && !!names.ready;
  const [onScreen, setOnScreen] = useState<OnScreenView[]>([]);
  const pauses = useRef(0);
  const filmId = playing?.mediaItemId ?? null;
  const started = !!state?.started;
  useEffect(() => {
    if (namesFaces && started && filmId !== null) void commands.facesWatch(filmId);
  }, [namesFaces, started, filmId]);
  // Paused, as the page shows it: true the moment pause is pressed, before the still
  // frame arrives (Phase 11: the overlay in < 200 ms).
  const [paused, setPaused] = useState(false);
  /** Set by the pause screen: one step back inside it, if there is one. */
  const stepBack = useRef<(() => boolean) | null>(null);
  const [chrome, setChrome] = useState(true);
  const [menu, setMenu] = useState<"audio" | "sub" | null>(null);
  // A quick menu takes focus when it opens, on what is chosen now, so the pad is in it.
  useEffect(() => {
    if (!menu) return;
    const id = requestAnimationFrame(() => {
      const open = document.querySelector('[role="menu"]');
      const now = open?.querySelector<HTMLElement>('[role="menuitem"][aria-current="true"]');
      (now ?? open?.querySelector<HTMLElement>('[role="menuitem"]'))?.focus();
    });
    return () => cancelAnimationFrame(id);
  }, [menu]);
  // The last nudge, shown for a moment in the controls (G/H, LB/RB).
  const [nudge, setNudge] = useState<string | null>(null);
  useMadeNotice(setNudge);
  useEffect(() => {
    if (!nudge) return;
    const t = window.setTimeout(() => setNudge(null), 2500);
    return () => window.clearTimeout(t);
  }, [nudge]);
  const [fullscreen, setFs] = useState(false);
  // Appendix F: a part played over and over (I09), night mode (I04), and a stop to wait for the film (I07).
  const [repeat, setRepeat] = useState<Repeat | null>(null);
  const night = useNightMode();
  const stall = useStall(!paused && state?.started ? state.stall : null, playing?.target);
  const [instead, setInstead] = useState<string | null>(null);
  useEffect(() => {
    setRepeat(null);
    setInstead(null);
  }, [playing]);

  const stage = useRef<HTMLDivElement>(null);
  const top = useRef<HTMLDivElement>(null);
  const bottom = useRef<HTMLDivElement>(null);
  const hideTimer = useRef<number | undefined>(undefined);


  // Seconds actually played, for the taste model (Phase 15): paused time does not count.
  const played = useRef(0);
  const running = useRef(false);
  useEffect(() => {
    running.current = !!state?.started && !state.paused && !state.ended;
  }, [state]);
  // Phase 20 (sync rule 9): Trakt hears each start and pause with the progress; the stop goes with endViewing.
  const scrobbled = useRef<boolean | null>(null);
  useEffect(() => {
    scrobbled.current = null;
  }, [playing]);
  useEffect(() => {
    if (!playing || playing.mediaItemId === null || !state?.started || state.ended) return;
    const on = !state.paused;
    if (scrobbled.current === on) return;
    scrobbled.current = on;
    const progress = state.duration ? ((state.position ?? 0) / state.duration) * 100 : 0;
    void commands.traktScrobble(playing.mediaItemId, progress, on ? "start" : "pause");
  }, [state, playing]);
  useEffect(() => {
    played.current = 0;
    const tick = window.setInterval(() => {
      if (running.current) played.current += 1;
    }, 1000);
    return () => window.clearInterval(tick);
  }, [playing]);

  // Open on mount; save the position and close on unmount.
  const close = useCallback(() => {
    void commands.playerClose();
    void setFullscreen(false);
  }, []);
  useEffect(() => {
    if (!playing) return;
    last.current = { position: 0, duration: null };
    void commands.playerOpen(playing.target, playing.start, playing.mediaItemId).then((r) => {
      if (r.status === "error") setError(r.error);
    });
    const save = () => {
      if (playing.mediaItemId !== null && last.current.position > 0) {
        void commands.savePosition(playing.mediaItemId, last.current.position, last.current.duration);
      }
    };
    // Also every 15 s, so a crash or a closed window loses little.
    const timer = window.setInterval(save, 15_000);
    return () => {
      window.clearInterval(timer);
      save();
      // Completed, abandoned at its point, or a skim (the backend decides; Phase 15).
      if (playing.mediaItemId !== null) {
        void commands.endViewing(playing.mediaItemId, played.current, last.current.position, last.current.duration);
      }
      // One episode follows another in the same player and the same full screen.
      if (useUi.getState().playing === null) close();
    };
  }, [playing, close]);
  useEffect(
    () => () => {
      if (useUi.getState().playing !== null) close();
    },
    [close],
  );

  // Tell the native window where to sit and which shapes to cut out (ADR-0020). Every
  // overlay is marked `data-cutout` and gets its hole by being on screen: a hand-kept list
  // forgot the subtitles and sound menus, which opened unseen beneath the video (Phase 16,
  // measured in the real window). Paused, the video window is hidden and needs none.
  const layout = useCallback(() => {
    const root = stage.current;
    const s = root?.getBoundingClientRect();
    if (!root || !s) return;
    // What sits over the bar clears it, whatever its height: with a pad its buttons add a line, and larger text more.
    const bar = bottom.current?.getBoundingClientRect();
    if (bar) root.style.setProperty("--above-bar", `${Math.round(s.bottom - bar.top) + 12}px`);
    const marked = paused ? [] : [...root.querySelectorAll<HTMLElement>("[data-cutout]")];
    const cutouts = marked
      .map((el) => {
        const r = el.getBoundingClientRect();
        return {
          x: r.x,
          y: r.y,
          width: r.width,
          height: r.height,
          radius: Number.parseFloat(getComputedStyle(el).borderTopLeftRadius) || 0,
        };
      });
    void commands.playerLayout(s.x, s.y, s.width, s.height, window.devicePixelRatio, cutouts);
    if ((window as unknown as { __probe?: boolean }).__probe) {
      void commands.devLog(
        `probe layout at=${performance.now().toFixed(0)} chrome=${chrome} menu=${menu} holes=${cutouts
          .map((c) => `${Math.round(c.x)},${Math.round(c.y)},${Math.round(c.width)}x${Math.round(c.height)}`)
          .join(" ")}`,
      );
    }
  }, [chrome, paused, showNextCard, hover, panel, stats, mini, menu]);

  useLayoutEffect(() => {
    layout();
    const ro = new ResizeObserver(layout);
    if (stage.current) ro.observe(stage.current);
    window.addEventListener("resize", layout);
    // Phase 21, E5: moved to a monitor of another scale, the page may keep its CSS size, so no resize is seen; the
    // native video window must still be placed again in the new physical pixels.
    const offScale = onScaleChange(layout);
    // An overlay appearing or going away reshapes the holes in the same frame.
    let queued = 0;
    // One that grows with what it says (a stall's reason, a list opened) reshapes its own hole.
    const sizes = () => stage.current?.querySelectorAll("[data-cutout]").forEach((el) => ro.observe(el));
    sizes();
    const mo = new MutationObserver(() => {
      sizes();
      if (queued) return;
      queued = requestAnimationFrame(() => {
        queued = 0;
        layout();
      });
    });
    if (stage.current) mo.observe(stage.current, { childList: true, subtree: true });
    return () => {
      ro.disconnect();
      mo.disconnect();
      cancelAnimationFrame(queued);
      window.removeEventListener("resize", layout);
      offScale();
    };
  }, [layout, menu]);

  // Chrome auto-hide while playing.
  const wake = useCallback(() => {
    setChrome(true);
    window.clearTimeout(hideTimer.current);
    hideTimer.current = window.setTimeout(() => {
      if (!menu) setChrome(false);
    }, HIDE_AFTER_MS);
  }, [menu]);
  useEffect(() => {
    wake();
    return () => window.clearTimeout(hideTimer.current);
  }, [wake]);

  const act = useCallback((a: Parameters<typeof commands.playerAction>[0]) => {
    void commands.playerAction(a);
  }, []);
  const seekTo = useCallback((seconds: number) => act({ kind: "seek_to", seconds }), [act]);
  const skips = useSkips(playing, parts, showNextCard ? null : at, chrome, seekTo);

  const pause = useCallback(async () => {
    (window as { __pausedAt?: number }).__pausedAt = performance.now();
    setPaused(true);
    const asked = ++pauses.current;
    setOnScreen([]);
    const r = await commands.playerPauseStill();
    if (r.status !== "ok") {
      act({ kind: "pause", paused: true });
      return;
    }
    setStill(r.data);
    if (!namesFaces || filmId === null) return;
    const seen = await commands.facesOnScreen(filmId, r.data);
    if (seen.status === "ok" && pauses.current === asked) setOnScreen(seen.data);
  }, [act, namesFaces, filmId]);

  const resume = useCallback(async () => {
    pauses.current++;
    setStill(null);
    setPaused(false);
    await commands.playerResumeVideo();
  }, []);

  // Appendix F, I02: the sleep timer. The film waits where they fell asleep, and the screen goes dark as it does paused.
  const pauseNow = useRef(pause);
  pauseNow.current = pause;
  useEffect(() => {
    if (sleep === null || sleep === "episode") return;
    const t = window.setTimeout(() => {
      setSleep(null);
      if (running.current) void pauseNow.current();
      toast("Paused by the sleep timer.", "neutral");
    }, Math.max(0, sleep.at - Date.now()));
    return () => window.clearTimeout(t);
  }, [sleep, setSleep]);

  // Appendix F, I07: the film handed to Downloads, to be watched whole when it is here.
  const downloadInstead = useCallback(async () => {
    if (filmId === null) return;
    const r = await commands.downloadTitle(filmId, false, "It did not come fast enough to watch as it came", null);
    setInstead(r.status === "ok" ? "Downloading it: it will be in Downloads, and in your library when it is done." : r.error);
  }, [filmId]);

  // Leaving: the frame on screen goes with the viewer, shrinking into the tile they came from (ADR-0044, E11). Paused,
  // the still is that frame already; playing, it is asked for first (the video is a native window).
  const leave = useCallback(async () => {
    const id = playing?.mediaItemId ?? null;
    let frame = still;
    if (!frame) {
      const r = await commands.playerPauseStill().catch(() => null);
      frame = r && r.status === "ok" ? r.data : null;
    }
    stopPlaying();
    if (frame) void shrinkInto(frame, id);
  }, [playing, still, stopPlaying]);

  /** Picture-in-picture (Ctrl+P): the window small, on top, in the corner; again restores. */
  const togglePip = useCallback(async () => {
    if (!inTauri()) return;
    const { getCurrentWindow, currentMonitor, PhysicalPosition, PhysicalSize, LogicalSize } = await import(
      "@tauri-apps/api/window"
    );
    const w = getCurrentWindow();
    const from = pipFrom.current;
    if (from) {
      pipFrom.current = null;
      setPip(false);
      await w.setAlwaysOnTop(false);
      await w.setMinSize(new LogicalSize(1024, 640));
      await w.setSize(new PhysicalSize(from.w, from.h));
      await w.setPosition(new PhysicalPosition(from.x, from.y));
      if (from.maximized) await w.maximize();
      return;
    }
    if (fullscreen) {
      setFs(false);
      await setFullscreen(false);
    }
    // setSize sets the INNER size, so the inner size is what comes back; saving the outer
    // one grew the window by its frame on every round trip (found in the Phase 11 E5 run).
    const maximized = await w.isMaximized();
    if (maximized) await w.unmaximize();
    const pos = await w.outerPosition();
    const size = await w.innerSize();
    pipFrom.current = { x: pos.x, y: pos.y, w: size.width, h: size.height, maximized };
    setPip(true);
    const m = await currentMonitor();
    const sf = m?.scaleFactor ?? 1;
    const width = Math.round(480 * sf);
    const height = Math.round(270 * sf);
    await w.setMinSize(null);
    await w.setAlwaysOnTop(true);
    await w.setSize(new PhysicalSize(width, height));
    if (m) {
      await w.setPosition(
        new PhysicalPosition(
          m.position.x + m.size.width - width - Math.round(24 * sf),
          m.position.y + m.size.height - height - Math.round(72 * sf),
        ),
      );
    }
  }, [fullscreen]);

  /** Returns false to decline an intent: the mini player declines everything but its own
   * toggle (Ctrl+M back to full) so the app can be browsed; with a panel open, the D-pad
   * and A move focus within it. */
  const run = useCallback(
    (intent: Intent, hand?: Hand): boolean => {
      useEvening.getState().touch();
      if (mini) {
        if (intent.kind !== "mini") return false;
        setMini(false);
        return true;
      }
      if (panel) {
        if (intent.kind === "back" || intent.kind === "player_menu" || intent.kind === "shortcuts") {
          setPanel(null);
          return true;
        }
        if (intent.kind === "seek" || intent.kind === "volume" || intent.kind === "toggle_pause") return false;
      }
      // A quick menu (subtitles, sound) is a panel too: the D-pad moves within it and A
      // picks (Phase 16: Down in the subtitles menu used to turn the volume down).
      if (menu && (intent.kind === "seek" || intent.kind === "volume" || intent.kind === "toggle_pause")) {
        return false;
      }
      // Paused, the D-pad walks the pause screen and A presses what it is on (ADR-0043: "the D-pad moves into the
      // panel"). The triggers still move through the film.
      if (paused && !menu && hand) return false;
      // Phase 24: what the corner of the picture offers is taken with the pad's A, or Enter.
      if (intent.kind === "skip" || (intent.kind === "toggle_pause" && hand)) {
        if (showNextCard) {
          answerNext(true);
          return true;
        }
        if (skips.chip && skips.chip.kind !== "skipped") {
          skips.take();
          return true;
        }
        if (intent.kind === "skip") return false;
      }
      wake();
      const s = state;
      switch (intent.kind) {
        case "player_menu":
          setMenu(null);
          setPanel("menu");
          break;
        case "shortcuts":
          setPanel("shortcuts");
          break;
        case "stats":
          setStats((v) => !v);
          break;
        case "screenshot":
          // Appendix F, I16: the frame to Pictures, named for what plays and the moment.
          void commands.playerScreenshot(intent.subtitles, heading || "sin-e-phile").then((r) =>
            r.status === "ok"
              ? toast(`Saved ${r.data.split(/[\\/]/).pop()} to Pictures`, "neutral")
              : toast(`The screenshot could not be saved: ${r.error}`, "danger"),
          );
          break;
        case "pip":
          void togglePip();
          break;
        case "mini":
          if (paused) void resume();
          setMini(true);
          break;
        case "audio_delay": {
          const next = audioDelayMs + intent.ms;
          setAudioDelayMs(next);
          act({ kind: "audio_delay", seconds: next / 1000 });
          break;
        }
        case "toggle_pause":
          if (paused || s?.paused) void resume();
          else void pause();
          break;
        case "seek":
          if (paused) void resume();
          act({ kind: "seek_by", seconds: intent.seconds });
          break;
        case "volume": {
          const percent = Math.min(130, Math.max(0, (s?.volume ?? 100) + intent.delta));
          act({ kind: "volume", percent });
          // Said on screen: with the controls hidden, a change nobody sees reads as broken.
          setNudge(`Volume ${Math.round(percent)}%`);
          break;
        }
        case "mute":
          act({ kind: "mute", muted: !(s?.muted ?? false) });
          break;
        case "fullscreen":
          setFs((f) => {
            void setFullscreen(!f);
            return !f;
          });
          break;
        case "frame":
          act({ kind: "frame_step", forward: intent.forward });
          break;
        case "speed":
          act({ kind: "speed", speed: nextSpeed(s?.speed ?? 1, intent.faster) });
          break;
        case "subtitle_next":
          setNudge("Looking for others…");
          void commands.subtitleNext().then((r) => {
            if (r.status !== "ok") setNudge(r.error);
            else if (!r.data) setNudge("No other subtitles for this one");
            else setNudge(trackLabel({ id: 0, lang: r.data.language, title: r.data.title }));
          });
          break;
        case "repeat": {
          const now = pressed(repeat, s?.position ?? 0);
          setRepeat(now);
          act({ kind: "repeat", from: now?.to == null ? null : now.from, to: now?.to ?? null });
          setNudge(now ? `Repeat: ${repeatWords(now).toLowerCase()}` : "Playing on");
          break;
        }
        case "subtitles_menu":
          setMenu((m) => (m === "sub" ? null : "sub"));
          break;
        case "episode": {
          const target = intent.next ? neighbours.data?.next : neighbours.data?.previous;
          if (target) {
            void goTo(target.id);
            break;
          }
          // A film has no episode either side: the bumpers move by chapter (Phase 16).
          const to = chapterTarget(chapters, s?.position ?? 0, intent.next);
          if (to === null) {
            setNudge(intent.next ? "No next chapter" : "No earlier chapter");
            break;
          }
          if (paused) void resume();
          act({ kind: "seek_to", seconds: to });
          const title = chapters.find((c) => c.time === to)?.title;
          setNudge(title ? `Chapter: ${title}` : `Chapter at ${clock(to)}`);
          break;
        }
        case "subtitle_delay":
          void commands.subtitleNudge(intent.ms).then((r) => {
            const ms = r.status === "ok" ? r.data : null;
            setNudge(
              ms === null
                ? "No subtitles showing"
                : ms === 0
                  ? "Subtitles as timed"
                  : `Subtitles ${ms > 0 ? "+" : "−"}${(Math.abs(ms) / 1000).toFixed(1)} s`,
            );
          });
          break;
        case "audio_menu":
          setMenu((m) => (m === "audio" ? null : "audio"));
          break;
        case "back":
          if (showNextCard) answerNext(false);
          else if (skips.chip?.kind === "always") skips.decline();
          else if (menu) setMenu(null);
          // Someone's films, opened in the pause panel, go back to the cast first.
          else if (paused && stepBack.current?.()) break;
          else if (fullscreen) {
            setFs(false);
            void setFullscreen(false);
          } else leave();
          break;
      }
      return true;
    },
    [
      act, audioDelayMs, chapters, fullscreen, goTo, leave, menu, mini, neighbours.data, next, panel, pause, paused,
      repeat, resume, setMini, showNextCard, skips, state, togglePip, wake,
    ],
  );

  // A click on the picture pauses or plays, a double click goes full screen, and moving
  // the mouse over it shows the controls. The picture is mpv's own window above the page,
  // so the page hears of these only from mpv (Phase 16: "I can't click to pause").
  // A click on the picture plays or pauses; a second within DOUBLE_CLICK_MS also toggles full
  // screen (the author's answer). Clicks come from the native window while it plays and from the
  // still frame while paused, so the double click is recognised here, across both.
  const lastClick = useRef(0);
  const clickPicture = useCallback(() => {
    const now = performance.now();
    const double = now - lastClick.current < DOUBLE_CLICK_MS;
    lastClick.current = double ? 0 : now;
    run({ kind: "toggle_pause" });
    if (double) run({ kind: "fullscreen" });
  }, [run]);
  useTauriEvent<string>("player-pointer", (what) => {
    useEvening.getState().touch();
    if (what === "click") clickPicture();
    // Appendix F, I14: the wheel over the picture is volume, a notch five points, as the D-pad's Up and Down.
    else if (what === "wheel-up") run({ kind: "volume", delta: 5 });
    else if (what === "wheel-down") run({ kind: "volume", delta: -5 });
    else wake();
  });
  // Over the page's own parts (the bars, the panels), a movement is one only if the pointer is somewhere new: the
  // content under a still pointer changes as the bars hide, and must not count (crates/player/src/host.rs).
  const pointerAt = useRef<{ x: number; y: number } | null>(null);
  const pointerMove = useCallback(
    (e: React.MouseEvent) => {
      const at = pointerAt.current;
      if (at && at.x === e.screenX && at.y === e.screenY) return;
      pointerAt.current = { x: e.screenX, y: e.screenY };
      useEvening.getState().touch();
      wake();
    },
    [wake],
  );

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const intent = keyIntent(e);
      if (!intent) return;
      // Enter is the button's that has focus, if one has.
      if (intent.kind === "skip" && document.activeElement?.closest("button, a, input, [role='slider']")) return;
      // The app is being browsed in mini; its keys are its own (run declines all but Ctrl+M).
      if (run(intent)) e.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    const off = onPlayerIntent(run);
    return () => {
      window.removeEventListener("keydown", onKey);
      off();
    };
  }, [run, mini]);

  // Between the backend's four reports a second, the bar and clock run on smoothly while
  // the bar is shown (Phase 16: "jumpy"); `glide` keeps them honest about a stall.
  const reported = useRef({ position: 0, at: 0, speed: 1, playing: false, duration: null as number | null });
  useEffect(() => {
    reported.current = {
      position: state?.position ?? 0,
      at: performance.now(),
      speed: state?.speed ?? 1,
      playing: !!state?.started && !state.paused && !state.ended && !paused,
      duration: state?.duration ?? null,
    };
  }, [state, paused]);
  const [frameAt, setFrameAt] = useState(() => performance.now());
  const gliding = !mini && (chrome || !!menu || !!panel) && !!state?.started && !state.paused && !paused;
  useEffect(() => {
    if (!gliding) return;
    let id = requestAnimationFrame(function frame(t) {
      setFrameAt(t);
      id = requestAnimationFrame(frame);
    });
    return () => cancelAnimationFrame(id);
  }, [gliding]);
  const position = gliding ? glide(reported.current, frameAt) : (state?.position ?? 0);
  const pad = usePadMode();
  // The pointer goes with the bars, over the picture too (a native window: the host hides it there).
  const pointerHidden = !!playing && !mini && !(chrome || paused || !!menu || !!panel);
  useEffect(() => tellPointer(pointerHidden), [pointerHidden]);
  useEffect(() => () => tellPointer(false), []);
  if (!playing) return null;
  const duration = state?.duration ?? 0;
  const tracks = state?.tracks ?? [];
  const showChrome = !mini && (chrome || paused || !!menu || !!panel);

  if (mini) {
    // The mini player (ADR-0043): the video in a corner, a slim bar under it.
    return (
      <div
        className="flex h-full w-full flex-col overflow-hidden rounded-sm bg-black text-ink"
        aria-label={`Playing ${playing.title}`}
      >
        <div ref={stage} className="relative min-h-0 flex-1" />
        <div className="flex items-center gap-2 bg-surface px-3 py-2 text-[12px]">
          <span className="flex-1 truncate text-ink">{playing.title}</span>
          <button
            type="button"
            className="px-2 py-1 text-ink-muted hover:text-ink"
            onClick={() => act({ kind: "pause", paused: !state?.paused })}
          >
            {state?.paused ? "Play" : "Pause"}
          </button>
          <button type="button" className="px-2 py-1 text-ink-muted hover:text-ink" onClick={() => setMini(false)}>
            Expand
          </button>
          <button type="button" className="px-2 py-1 text-ink-muted hover:text-ink" onClick={leave} aria-label="Stop">
            ✕
          </button>
        </div>
      </div>
    );
  }

  return (
    <div
      ref={stage}
      onMouseMove={pointerMove}
      // Over the page's own parts too (I14); a panel or menu that scrolls keeps its wheel.
      onWheel={(e) => {
        if ((e.target as HTMLElement).closest('[role="menu"], [role="dialog"], [aria-label="Player menu"]')) return;
        if (e.deltaY !== 0) run({ kind: "volume", delta: e.deltaY < 0 ? 5 : -5 });
      }}
      className="relative h-full w-full overflow-hidden bg-black text-ink"
      style={{ cursor: showChrome ? "default" : "none" }}
      aria-label={`Playing ${playing.title}`}
    >
      {paused && (
        <PauseOverlay
          title={heading}
          episode={where}
          next={place && next ? nextLine(next) : null}
          still={still}
          position={position}
          duration={duration}
          chapter={chapterTitle}
          details={details.data}
          onScreen={onScreen}
          stepBack={stepBack}
          onResume={() => void resume()}
          onPicture={clickPicture}
          onOpen={(id) => {
            stopPlaying();
            openDetail(id);
          }}
        />
      )}

      {panel === "menu" && (
        <PlayerMenu
          ref={menuPanel}
          title={heading}
          tracks={tracks}
          picture={picture}
          audioDelayMs={audioDelayMs}
          soundBusy={soundBusy}
          onRetrySound={retrySound}
          speed={state?.speed ?? 1}
          onSpeed={(faster) => run({ kind: "speed", faster })}
          stats={stats}
          onAudio={(id) => act({ kind: "audio", id })}
          onSubtitles={(id) => act({ kind: "subtitles", id })}
          onSubtitleDelay={(ms) => run({ kind: "subtitle_delay", ms })}
          onAudioDelay={(ms) => run({ kind: "audio_delay", ms })}
          onPicture={(p) => {
            setPicture(p);
            act({ kind: "picture", ...p });
          }}
          onStats={() => setStats((v) => !v)}
          chapters={chapters.length}
          onChapters={() => setPanel("chapters")}
          sleep={sleepWords(sleep, Date.now())}
          repeat={repeatWords(repeat)}
          onRepeat={() => run({ kind: "repeat" })}
          night={night.on}
          onNight={night.toggle}
          onNextSubtitles={() => run({ kind: "subtitle_next" })}
          onSecondSubtitles={(id) => act({ kind: "second_subtitles", id })}
          onSleep={() => setSleep(nextSleep(sleep, Date.now(), place !== null))}
          onMini={() => {
            setPanel(null);
            setMini(true);
          }}
          onPip={() => {
            setPanel(null);
            void togglePip();
          }}
          onShortcuts={() => setPanel("shortcuts")}
          onClose={() => setPanel(null)}
        />
      )}
      {panel === "shortcuts" && <ShortcutsPanel ref={shortcutsPanel} onClose={() => setPanel(null)} />}
      {panel === "chapters" && (
        <ChaptersPanel
          chapters={chapters}
          position={position}
          onPick={(seconds) => {
            setPanel(null);
            seekTo(seconds);
          }}
          onClose={() => setPanel(null)}
        />
      )}
      {stats && <StatsPanel ref={statsPanel} />}

      {hover && showChrome && (() => {
        const w = sheets.data?.tile_width ?? 0;
        const h = sheets.data?.tile_height ?? 0;
        const img = tile ? sheetImages[tile.sheet] : undefined;
        const width = img ? w : 72;
        return (
          <div
            ref={preview}
            data-cutout
            aria-hidden
            className="absolute bottom-[var(--above-bar,96px)] overflow-hidden rounded-sm bg-surface"
            style={{ left: previewLeft(hover.x, width + 8, hover.barLeft, hover.barWidth) }}
          >
            {img && tile && (
              <div
                className="m-1"
                style={{
                  width: w,
                  height: h,
                  backgroundImage: `url(${img})`,
                  backgroundPosition: `-${tile.col * w}px -${tile.row * h}px`,
                }}
              />
            )}
            <p className="px-2 pb-1 text-center text-[12px] tabular-nums text-ink">{clock(hover.time)}</p>
          </div>
        );
      })()}

      {showNextCard && next && (
        <NextEpisodeCard
          ref={nextCard}
          next={next}
          left={left}
          still={card?.how === "asks"}
          onPlay={() => answerNext(true)}
          onDismiss={() => answerNext(false)}
        />
      )}
      {!showNextCard && !paused && !panel && <SkipChip {...skips} pad={pad} />}
      {stall && !panel && (
        <StallNote
          stall={stall}
          asked={instead}
          onDownload={filmId !== null && /^https?:/i.test(playing.target) ? () => void downloadInstead() : undefined}
        />
      )}
      {finished && playing.mediaItemId !== null && (
        <EndCard
          mediaItemId={playing.mediaItemId}
          title={playing.title}
          moreLikeThis={details.data?.more_like_this ?? []}
          episode={where}
          missing={missing}
          onAgain={async () => {
            ready.current = null;
            if (missing) await goTo(missing.next.id);
          }}
          onOpen={(id) => {
            stopPlaying();
            openDetail(id);
          }}
          onLeave={() => {
            const id = playing.mediaItemId;
            stopPlaying();
            if (id !== null) openDetail(id);
          }}
        />
      )}

      {/* Until the first frame: what is opening, not a black rectangle. The video
          window stays hidden until then (src-tauri player_open). */}
      {!paused && !error && !state?.started && <Opening playing={playing} heading={heading} where={where} />}

      {error && (
        <div className="absolute inset-0 grid place-items-center">
          <div className="max-w-md text-center">
            <p className="font-display text-[26px]">This could not be played</p>
            <p className="mt-2 text-sm text-ink-muted">{error}</p>
            <button type="button" onClick={leave} className="mt-5 text-sm underline">
              Back
            </button>
          </div>
        </div>
      )}

      {showChrome && (
        <>
          {!pip && (
          <div
            ref={top}
            data-cutout
            data-tauri-drag-region
            className="absolute inset-x-3 top-3 flex h-12 items-center gap-4 rounded-sm bg-surface px-3"
          >
            <button type="button" onClick={leave} aria-label="Back" className="grid h-8 w-8 place-items-center text-ink-muted hover:text-ink">
              <svg width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden>
                <path d="M10 3L5 8l5 5" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" />
              </svg>
            </button>
            <span data-tauri-drag-region className="truncate font-display text-[17px] font-semibold tracking-[-0.02em]">
              {barTitle}
            </span>
          </div>
          )}

          <div ref={bottom} data-cutout data-player-bar className="absolute inset-x-3 bottom-3 rounded-sm bg-surface px-4 pt-3 pb-2.5">
            <Scrub
              position={position}
              duration={duration}
              buffered={state?.buffered_until ?? null}
              chapters={chapters}
              repeat={repeat}
              onSeek={(t) => act({ kind: "seek_to", seconds: t })}
              onHover={setHover}
            />
            <div className="mt-2 flex items-center gap-3 text-[12px]">
              <button
                type="button"
                onClick={() => run({ kind: "toggle_pause" })}
                aria-label={paused || state?.paused ? "Play" : "Pause"}
                className="grid h-8 w-8 place-items-center rounded-sm hover:bg-raised"
              >
                {paused || state?.paused ? <PlayGlyph /> : <PauseGlyph />}
              </button>
              <span className="tabular-nums text-ink-muted">
                {clock(position)} / {clock(duration)}
              </span>
              <div className="flex-1" />
              {pip ? (
                // Picture-in-picture is 480 px wide: play, the time, and the way back.
                <button type="button" onClick={() => void togglePip()} className="px-2 py-1 text-ink-muted hover:text-ink">
                  Back to the window
                </button>
              ) : (
              <>
              {soundBusy && <span className="label text-ink-faint">No sound</span>}
              {(state?.speed ?? 1) !== 1 && <span className="tabular-nums">{state?.speed}×</span>}
              {nudge && (
                <span role="status" className="tabular-nums text-ink">
                  {nudge}
                </span>
              )}
              <TrackMenu label="Audio" kind="audio" open={menu === "audio"} tracks={tracks}
                onToggle={() => run({ kind: "audio_menu" })}
                onPick={(id) => { act({ kind: "audio", id: id ?? 1 }); setMenu(null); }} />
              <TrackMenu label="Subtitles" kind="sub" open={menu === "sub"} tracks={tracks}
                onToggle={() => run({ kind: "subtitles_menu" })}
                onPick={(id) => { act({ kind: "subtitles", id }); setMenu(null); }}
                onNext={() => { run({ kind: "subtitle_next" }); setMenu(null); }}
                onMore={() => run({ kind: "player_menu" })} />
              <button type="button" onClick={() => run({ kind: "mute" })} className="px-2 py-1 text-ink-muted hover:text-ink">
                {/* What the button does. The level is said once, beside it, when it changes
                    (Phase 16: two volume readouts side by side). */}
                {state?.muted ? "Unmute" : "Mute"}
              </button>
              <button type="button" onClick={() => run({ kind: "player_menu" })} className="px-2 py-1 text-ink-muted hover:text-ink">
                More
              </button>
              <button type="button" onClick={() => run({ kind: "fullscreen" })} className="px-2 py-1 text-ink-muted hover:text-ink">
                {fullscreen ? "Exit full screen" : "Full screen"}
              </button>
              </>
              )}
            </div>
            {pad && <PadHints paused={paused} skip={skips.chip?.kind === "offer"} />}
          </div>
        </>
      )}
    </div>
  );
}

function Scrub({
  position, duration, buffered, chapters, repeat, onSeek, onHover,
}: {
  position: number;
  duration: number;
  buffered: number | null;
  chapters: ChapterView[];
  repeat: Repeat | null;
  onSeek: (t: number) => void;
  /** The time under the pointer, and where the pointer is; null when it leaves. */
  onHover: (h: { time: number; x: number; barLeft: number; barWidth: number } | null) => void;
}) {
  const pct = (v: number) => (duration > 0 ? `${Math.min(100, (v / duration) * 100)}%` : "0%");
  const at = (e: React.MouseEvent<HTMLDivElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    return { time: ((e.clientX - r.left) / r.width) * duration, x: e.clientX, barLeft: r.left, barWidth: r.width };
  };
  return (
    <div
      role="slider"
      tabIndex={0}
      aria-label="Position"
      aria-valuemin={0}
      aria-valuemax={Math.round(duration)}
      aria-valuenow={Math.round(position)}
      aria-valuetext={`${clock(position)} of ${clock(duration)}`}
      onClick={(e) => onSeek(at(e).time)}
      onMouseMove={(e) => onHover(at(e))}
      onMouseLeave={() => onHover(null)}
      className="relative h-1.5 cursor-pointer rounded-sm bg-line"
    >
      {buffered != null && (
        <div className="absolute inset-y-0 left-0 rounded-sm bg-line-strong" style={{ width: pct(buffered) }} />
      )}
      <div className="absolute inset-y-0 left-0 rounded-sm bg-oxblood-bright" style={{ width: pct(position) }} />
      {/* The part played over and over (I09): a line over it, or a mark where it starts. */}
      {repeat && (
        <div
          data-repeat
          className="absolute -top-1 h-[2px] min-w-[2px] bg-ink"
          style={{ left: pct(repeat.from), width: repeat.to === null ? 0 : `calc(${pct(repeat.to)} - ${pct(repeat.from)})` }}
        />
      )}
      {/* Chapter marks (Phase 11): a gap in the bar where each chapter begins. */}
      {chapters
        .filter((c) => (c.time ?? 0) > 0)
        .map((c) => (
          <div
            key={c.time}
            data-chapter={c.title ?? ""}
            className="absolute inset-y-0 w-[3px] -translate-x-1/2 bg-surface"
            style={{ left: pct(c.time ?? 0) }}
          />
        ))}
    </div>
  );
}

function TrackMenu({
  label, kind, open, tracks, onToggle, onPick, onNext, onMore,
}: {
  label: string;
  kind: "audio" | "sub";
  open: boolean;
  tracks: TrackView[];
  onToggle: () => void;
  onPick: (id: number | null) => void;
  /** Appendix F, I11: these are wrong, the next best. */
  onNext?: () => void;
  /** Where the rest is, when what the film brought is not enough. */
  onMore?: () => void;
}) {
  const list = tracks.filter((t) => t.kind === kind);
  if (kind === "audio" && list.length < 2) return null;
  // Room at the sides for the focus ring, which the scrolling list would cut.
  const item = "flex w-full items-baseline justify-between gap-6 rounded-sm px-2.5 py-1.5 text-left hover:bg-surface";
  const now = <span className="label text-ink-faint">Now</span>;
  return (
    <div className="relative">
      <button type="button" onClick={onToggle} aria-expanded={open} className="px-2 py-1 text-ink-muted hover:text-ink">
        {label}
      </button>
      {open && (
        // A film with dozens of subtitle tracks ran off the top of the window, out of reach (the author, 2026-11-21):
        // the list keeps within the picture above the bar and scrolls; the hole in the video is the box as shown.
        <ul
          role="menu"
          data-cutout
          aria-label={label}
          className="absolute right-0 bottom-9 max-h-[60vh] w-max min-w-52 max-w-[420px] overflow-y-auto overscroll-contain rounded-sm border border-line bg-raised p-1.5"
        >
          {kind === "sub" && (
            <li>
              <button type="button" role="menuitem" aria-current={!list.some((t) => t.selected)} onClick={() => onPick(null)} className={item}>
                Off
                {!list.some((t) => t.selected) && now}
              </button>
            </li>
          )}
          {list.map((t) => (
            <li key={t.id}>
              <button type="button" role="menuitem" aria-current={t.selected} onClick={() => onPick(t.id)}
                className={`${item} ${t.selected ? "text-ink" : "text-ink-muted"}`}>
                {trackLabel(t)}
                {t.selected && now}
              </button>
            </li>
          ))}
          {list.length === 0 && <li className="px-2.5 py-1.5 text-ink-faint">None in this file</li>}
          {onNext && list.some((t) => t.selected) && (
            <li className="mt-1 border-t border-line pt-1">
              <button type="button" role="menuitem" onClick={onNext} className={`${item} text-ink-muted hover:text-ink`}>
                Wrong ones? Try the next
              </button>
            </li>
          )}
          {onMore && (
            <li>
              <button type="button" role="menuitem" onClick={onMore} className={`${item} text-ink-muted hover:text-ink`}>
                Find more…
              </button>
            </li>
          )}
        </ul>
      )}
    </div>
  );
}

/** ADR-0045's TV-standard buttons, in the bar while a pad is in use (Phase 16). Inside the
 * bar, so inside its hole: a hints footer elsewhere would sit under the video. */
const PAD_HINTS: [string, string][] = [
  ["A", "Pause"],
  ["◀▶", "Seek"],
  ["▲▼", "Volume"],
  ["Y", "Subtitles"],
  ["X", "Sound"],
  ["≡", "More"],
  ["⧉", "Full screen"],
  ["B", "Back"],
];

/** Paused, the D-pad and A are the pause screen's. */
const PAUSED_HINTS: [string, string][] = [
  ["A", "Choose"],
  ["✥", "Move"],
  ["LT RT", "Seek"],
  ...PAD_HINTS.slice(3),
];

function PadHints({ paused, skip }: { paused: boolean; skip: boolean }) {
  // While a skip is offered A takes it, and the bar says the same as its button.
  const playing = skip ? [["A", "Skip"] as [string, string], ...PAD_HINTS.slice(1)] : PAD_HINTS;
  return (
    <div aria-label="Controller buttons" role="note" className="mt-2 flex flex-wrap items-center gap-x-5 gap-y-1 text-[12px] text-ink-muted">
      {(paused ? PAUSED_HINTS : playing).map(([b, what]) => (
        <span key={what} className="flex items-center gap-1.5">
          <span className="hint-glyph" aria-hidden>
            {b}
          </span>
          {what}
        </span>
      ))}
    </div>
  );
}

function PlayGlyph() {
  return (
    <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden>
      <path d="M3 1.5v11l9-5.5z" fill="currentColor" />
    </svg>
  );
}

function PauseGlyph() {
  return (
    <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden>
      <path d="M3 1.5h3v11H3zM8 1.5h3v11H8z" fill="currentColor" />
    </svg>
  );
}
