import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type RefObject } from "react";
import { commands } from "@/lib/ipc";
import { onScaleChange } from "@/lib/scale";
import { setWindowFullscreen } from "@/lib/fullscreen";
import { onPlayerIntent, type Hand } from "./intentBus";
import type { Intent } from "./intents";

/**
 * What the film player and the live player have in common (Phase 25): the picture is a native window above the page
 * (ADR-0020), so its place and the holes cut for the bars are the page's to say; its clicks come back as events; and
 * the bars and the pointer hide while nobody moves.
 */

/** The author's answer (Phase 16): three seconds without the mouse or the pad, in a window and in full screen. */
export const HIDE_AFTER_MS = 3000;
/** Two clicks on the picture this close together are a double click (Windows' default is 500 ms). */
export const DOUBLE_CLICK_MS = 500;

export function inTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/** A backend event, for as long as the component is mounted. Inert outside the Tauri shell. */
export function useTauriEvent<T>(name: string, on: (payload: T) => void) {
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

/**
 * The keys and the pad, for as long as the player is open. One listener throughout, which asks for the newest handlers:
 * the first key after the pad was used ends TV mode, which draws the player again in the middle of that key's own
 * event. A listener put back at that moment is not called for it, and the key was lost (Phase 25, both players).
 */
export function usePlayerKeys(onKey: (e: KeyboardEvent) => void, onPad: (intent: Intent, hand?: Hand) => boolean): void {
  const now = useRef({ onKey, onPad });
  now.current = { onKey, onPad };
  useEffect(() => {
    const key = (e: KeyboardEvent) => now.current.onKey(e);
    window.addEventListener("keydown", key);
    const off = onPlayerIntent((intent, hand) => now.current.onPad(intent, hand));
    return () => {
      window.removeEventListener("keydown", key);
      off();
    };
  }, []);
}

/** Hide or show the pointer over the picture; outside the app's window (the UI audit's browser) there is none. */
function tellPointer(hidden: boolean): void {
  try {
    void commands.playerCursor(hidden).catch(() => {});
  } catch {
    // Not inside Tauri.
  }
}

/** The pointer goes with the bars, over the picture too (a native window: the host hides it there). */
export function usePointerHidden(hidden: boolean) {
  useEffect(() => tellPointer(hidden), [hidden]);
  useEffect(() => () => tellPointer(false), []);
}

/**
 * Tell the native window where to sit and which shapes to cut out (ADR-0020). Every overlay is marked `data-cutout`
 * and gets its hole by being on screen: a hand-kept list forgot the subtitles and sound menus, which opened unseen
 * beneath the video (Phase 16, measured in the real window). `hidden`: the video window is hidden and needs none.
 * `shape` is whatever the overlays depend on; when it changes the holes are cut in the same frame.
 */
export function usePictureLayout(
  stage: RefObject<HTMLDivElement | null>,
  bar: RefObject<HTMLDivElement | null>,
  hidden: boolean,
  shape: string,
) {
  const layout = useCallback(() => {
    const root = stage.current;
    const s = root?.getBoundingClientRect();
    if (!root || !s) return;
    // What sits over the bar clears it, whatever its height: with a pad its buttons add a line, and larger text more.
    const under = bar.current?.getBoundingClientRect();
    if (under) root.style.setProperty("--above-bar", `${Math.round(s.bottom - under.top) + 12}px`);
    const marked = hidden ? [] : [...root.querySelectorAll<HTMLElement>("[data-cutout]")];
    const cutouts = marked.map((el) => {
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
        `probe layout at=${performance.now().toFixed(0)} shape=${shape} holes=${cutouts
          .map((c) => `${Math.round(c.x)},${Math.round(c.y)},${Math.round(c.width)}x${Math.round(c.height)}`)
          .join(" ")}`,
      );
    }
  }, [stage, bar, hidden, shape]);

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
  }, [layout, stage]);
}

/** The bars: shown by `wake`, gone three seconds later unless something `held` keeps them. */
export function useBars(held: boolean): [boolean, () => void] {
  const [shown, setShown] = useState(true);
  const timer = useRef<number | undefined>(undefined);
  const wake = useCallback(() => {
    setShown(true);
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => {
      if (!held) setShown(false);
    }, HIDE_AFTER_MS);
  }, [held]);
  useEffect(() => {
    wake();
    return () => window.clearTimeout(timer.current);
  }, [wake]);
  return [shown, wake];
}

/**
 * The picture is mpv's own window above the page, so the page hears of clicks, movement and the wheel over it only
 * from mpv (Phase 16: "I can't click to pause"). `click` is told whether it is the second within half a second.
 */
export function usePicturePointer(on: { click: (double: boolean) => void; wheel: (up: boolean) => void; move: () => void }) {
  const last = useRef(0);
  const act = useRef(on);
  act.current = on;
  const click = useCallback(() => {
    const now = performance.now();
    const double = now - last.current < DOUBLE_CLICK_MS;
    last.current = double ? 0 : now;
    act.current.click(double);
  }, []);
  useTauriEvent<string>("player-pointer", (what) => {
    if (what === "click") click();
    else if (what === "wheel-up" || what === "wheel-down") act.current.wheel(what === "wheel-up");
    else act.current.move();
  });
  // Over the page's own parts (the bars, the panels), a movement is one only if the pointer is somewhere new: the
  // content under a still pointer changes as the bars hide, and must not count (crates/player/src/host.rs).
  const at = useRef<{ x: number; y: number } | null>(null);
  const move = useCallback((e: React.MouseEvent) => {
    if (at.current && at.current.x === e.screenX && at.current.y === e.screenY) return;
    at.current = { x: e.screenX, y: e.screenY };
    act.current.move();
  }, []);
  return { click, move };
}

/** Whether a player has the window full: a channel that takes over from a film finds it as the film left it. */
let isFull = false;

/** Full screen, and the way back (from any window state: src/lib/fullscreen.ts). */
export function useFullscreen() {
  const [on, setOn] = useState(isFull);
  const set = useCallback((to: boolean) => {
    isFull = to;
    setOn(to);
    return setWindowFullscreen(to);
  }, []);
  return { on, set };
}

/** Picture-in-picture (Ctrl+P): the window small, on top, in the corner; again restores. */
export function usePip(fullscreen: { on: boolean; set: (on: boolean) => Promise<unknown> }) {
  const from = useRef<{ x: number; y: number; w: number; h: number; maximized: boolean } | null>(null);
  const [pip, setPip] = useState(false);
  const toggle = useCallback(async () => {
    if (!inTauri()) return;
    const { getCurrentWindow, currentMonitor, PhysicalPosition, PhysicalSize, LogicalSize } = await import(
      "@tauri-apps/api/window"
    );
    const w = getCurrentWindow();
    const was = from.current;
    if (was) {
      from.current = null;
      setPip(false);
      await w.setAlwaysOnTop(false);
      await w.setMinSize(new LogicalSize(1024, 640));
      await w.setSize(new PhysicalSize(was.w, was.h));
      await w.setPosition(new PhysicalPosition(was.x, was.y));
      if (was.maximized) await w.maximize();
      return;
    }
    if (fullscreen.on) await fullscreen.set(false);
    // setSize sets the INNER size, so the inner size is what comes back; saving the outer
    // one grew the window by its frame on every round trip (found in the Phase 11 E5 run).
    const maximized = await w.isMaximized();
    if (maximized) await w.unmaximize();
    const pos = await w.outerPosition();
    const size = await w.innerSize();
    from.current = { x: pos.x, y: pos.y, w: size.width, h: size.height, maximized };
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
  return { pip, toggle };
}
