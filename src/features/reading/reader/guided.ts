import type { Size } from "./spreads";

/** A panel, as shares of its page. */
export type Panel = { x: number; y: number; width: number; height: number };

/** Where the page is moved to, to look at one panel: scaled about its middle, and moved from the view's. */
export interface Camera {
  scale: number;
  x: number;
  y: number;
}

/** What is left of the view around a panel. */
const ROOM = 0.94;
/** Closer than this many times the whole page, print is only dots. */
const NEAREST = 4.5;

/** Whether a page was left whole: its panels were not certain, or it is one picture. */
export const isWhole = (panels: readonly Panel[]): boolean => {
  const only = panels.length === 1 ? panels[0] : undefined;
  return !!only && only.width > 0.98 && only.height > 0.98;
};

/** The view of one panel; `page` is the page as it fits the view. */
export function cameraOn(panel: Panel, page: Size, view: Size): Camera {
  if (panel.width > 0.98 && panel.height > 0.98) return { scale: 1, x: 0, y: 0 };
  const scale = Math.min(
    (view.width * ROOM) / Math.max(1, panel.width * page.width),
    (view.height * ROOM) / Math.max(1, panel.height * page.height),
    NEAREST,
  );
  const middleX = (panel.x + panel.width / 2 - 0.5) * page.width;
  const middleY = (panel.y + panel.height / 2 - 0.5) * page.height;
  return { scale, x: -middleX * scale || 0, y: -middleY * scale || 0 };
}

/** The rest of the page, cut away: a little of it is left around the panel, so that a balloon over its edge is whole. */
export function cut(panel: Panel): string {
  const side = (v: number) => `${(Math.max(0, v - 0.008) * 100).toFixed(2)}%`;
  return `inset(${side(panel.y)} ${side(1 - panel.x - panel.width)} ${side(1 - panel.y - panel.height)} ${side(panel.x)})`;
}
