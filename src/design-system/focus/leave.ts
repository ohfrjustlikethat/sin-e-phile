/**
 * Leaving the player (ADR-0044; Phase 19, E11): the picture shrinks into the tile it was launched from while the page
 * shows behind it. The video is a native window, so the frame on screen at the moment of leaving (`player_pause_still`)
 * is drawn over the page as an image and moved from the whole window to the tile on the focus curve (critically damped,
 * no overshoot), transform and opacity only, so the compositor runs it at 60 fps. With no tile on screen it shrinks to
 * the centre and dissolves; under reduced motion it is a 200 ms dissolve. Here because §9.0 allows transforms only in
 * `src/design-system/focus/` (ADR-0042).
 */

/** How long the shrink takes. */
export const SHRINK_MS = 350;
/** How long the dissolve under reduced motion takes. */
export const DISSOLVE_MS = 200;

const EASE = "cubic-bezier(0.22, 0.9, 0.3, 1)";

/** The tile of `mediaItemId` on screen now, if any: the poster's frame. */
export function tileOf(mediaItemId: number | null): HTMLElement | null {
  if (mediaItemId === null) return null;
  const tiles = document.querySelectorAll<HTMLElement>(`[data-focus-key="title-${mediaItemId}"] [data-poster-card] button`);
  for (const t of tiles) {
    const r = t.getBoundingClientRect();
    if (r.width > 0 && r.bottom > 0 && r.top < innerHeight && r.right > 0 && r.left < innerWidth) return t;
  }
  // Back on the film's own page: its poster is the tile.
  const poster = document.querySelector<HTMLElement>("[data-title-poster] > div");
  return poster && poster.getBoundingClientRect().width > 0 ? poster : null;
}

/** Where a picture filling the window must move and how much it must shrink to cover `to` (transform's numbers). */
export function towards(to: DOMRect, width: number, height: number): { x: number; y: number; scale: number } {
  const scale = Math.max(to.width / width, to.height / height);
  return {
    x: to.left + to.width / 2 - width / 2,
    y: to.top + to.height / 2 - height / 2,
    scale,
  };
}

/** Draw `frame` over the page and shrink it into `mediaItemId`'s tile; resolves when it has gone. */
export async function shrinkInto(frame: string, mediaItemId: number | null): Promise<void> {
  const img = document.createElement("img");
  img.src = frame;
  img.alt = "";
  img.dataset["shrink"] = "";
  Object.assign(img.style, {
    position: "fixed",
    inset: "0",
    width: "100vw",
    height: "100vh",
    objectFit: "cover",
    zIndex: "95",
    pointerEvents: "none",
    background: "#000",
  });
  document.body.appendChild(img);
  // The page under it lays itself out first (two frames), so the tile is where it will be.
  await new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r())));
  if (typeof img.animate !== "function") {
    // No Web Animations (a test's DOM): nothing to move.
    img.remove();
    return;
  }
  const reduce = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;
  let animation: Animation;
  if (reduce) {
    animation = img.animate([{ opacity: 1 }, { opacity: 0 }], { duration: DISSOLVE_MS, easing: "linear", fill: "forwards" });
  } else {
    const tile = tileOf(mediaItemId);
    if (tile) {
      const to = towards(tile.getBoundingClientRect(), innerWidth, innerHeight);
      // The tile is narrower than the window: the picture is clipped to it as it lands, then fades into it.
      const clipX = Math.max(0, (innerWidth * to.scale - tile.getBoundingClientRect().width) / 2 / to.scale);
      const clipY = Math.max(0, (innerHeight * to.scale - tile.getBoundingClientRect().height) / 2 / to.scale);
      animation = img.animate(
        [
          { transform: "translate(0, 0) scale(1)", clipPath: "inset(0px 0px 0px 0px)", opacity: 1 },
          { offset: 0.8, opacity: 1 },
          {
            transform: `translate(${to.x}px, ${to.y}px) scale(${to.scale})`,
            clipPath: `inset(${clipY}px ${clipX}px ${clipY}px ${clipX}px)`,
            opacity: 0,
          },
        ],
        { duration: SHRINK_MS, easing: EASE, fill: "forwards" },
      );
    } else {
      animation = img.animate(
        [
          { transform: "scale(1)", opacity: 1 },
          { transform: "scale(0.55)", opacity: 0 },
        ],
        { duration: SHRINK_MS, easing: EASE, fill: "forwards" },
      );
    }
  }
  try {
    await animation.finished;
  } finally {
    img.remove();
  }
}
