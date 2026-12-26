import { useEffect, useState, type RefObject } from "react";
import { commands } from "@/lib/ipc";

/** How long the pointer or focus rests on a card before its preview starts (Phase 19's goal, D96). */
export const DWELL_MS = 400;
/** How long each frame shows before the next. */
export const FRAME_MS = 900;
/** Frames a preview holds (`sinephile_player::preview::FRAMES`). */
export const FRAMES = 6;

/**
 * Phase 22, D96: a film on this PC previewed in its card. After a {@link DWELL_MS} rest on the card (pointer or focus),
 * a still from the film, then the rest of its frames one after another, until the pointer or focus leaves; with
 * reduced motion, the still alone. `null` while there is nothing to show, so the card shows its poster. Frames are cut
 * the first time a film is previewed (170 to 210 ms for a still at Tier 0) and kept.
 */
export function usePreview(id: number, enabled: boolean, box: RefObject<HTMLElement | null>): string | null {
  const [frame, setFrame] = useState<string | null>(null);
  useEffect(() => {
    const el = box.current;
    if (!enabled || !el) return;
    let resting = false;
    let alive = true;
    let dwell: number | undefined;
    let cycle: number | undefined;
    const still = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;
    const start = () => {
      if (resting) return;
      resting = true;
      dwell = window.setTimeout(() => {
        void (async () => {
          const frames: string[] = [];
          for (let i = 0; i < (still ? 1 : FRAMES); i++) {
            const r = await commands.previewFrame(id, i);
            if (!alive || !resting) return;
            if (r.status !== "ok" || !r.data) break;
            frames.push(r.data);
            if (i === 0) setFrame(r.data);
          }
          if (frames.length < 2) return;
          let n = 0;
          cycle = window.setInterval(() => {
            n = (n + 1) % frames.length;
            setFrame(frames[n] ?? null);
          }, FRAME_MS);
        })();
      }, DWELL_MS);
    };
    const stop = () => {
      resting = false;
      window.clearTimeout(dwell);
      window.clearInterval(cycle);
      setFrame(null);
    };
    el.addEventListener("pointerenter", start);
    el.addEventListener("pointerleave", stop);
    el.addEventListener("focusin", start);
    el.addEventListener("focusout", stop);
    return () => {
      alive = false;
      stop();
      el.removeEventListener("pointerenter", start);
      el.removeEventListener("pointerleave", stop);
      el.removeEventListener("focusin", start);
      el.removeEventListener("focusout", stop);
    };
  }, [id, enabled, box]);
  return frame;
}
