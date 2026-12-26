/** Which pages stand side by side, and how large they are drawn. Nothing here touches the page. */

export interface Size {
  width: number;
  height: number;
}

export type Fit = "page" | "width" | "height";

/** A page whose size is not known yet is taken for an ordinary upright one. */
export const UPRIGHT = 0.7;

/** Width by height. */
export const shape = (s: Size | undefined): number => (s && s.width > 0 && s.height > 0 ? s.width / s.height : UPRIGHT);

/** Wider than it is tall: a double page scanned as one, which stands alone. */
const wide = (s: Size | undefined): boolean => shape(s) > 1;

/**
 * The pages shown together, in the book's order. In pairs, one that is a double page already stands alone and the
 * pairs begin again after it; `alone`, the first page does too, as a cover does, so that the pages after it face each
 * other as they do in print.
 */
export function spreads(sizes: readonly Size[], double: boolean, alone: boolean): number[][] {
  if (!double) return sizes.map((_, i) => [i]);
  const out: number[][] = [];
  let i = 0;
  if (alone && sizes.length > 0) {
    out.push([0]);
    i = 1;
  }
  while (i < sizes.length) {
    const pair = i + 1 < sizes.length && !wide(sizes[i]) && !wide(sizes[i + 1]);
    out.push(pair ? [i, i + 1] : [i]);
    i += pair ? 2 : 1;
  }
  return out;
}

/** The spread a page is on. */
export function spreadOf(all: readonly number[][], page: number): number {
  let low = 0;
  let high = all.length - 1;
  while (low < high) {
    const middle = (low + high + 1) >> 1;
    if ((all[middle]?.[0] ?? 0) <= page) low = middle;
    else high = middle - 1;
  }
  return Math.max(0, low);
}

/** Whether two pages side by side are drawn as large as one alone would be: what "Automatic" goes by. */
export function roomForTwo(sizes: readonly Size[], view: Size): boolean {
  if (sizes.length < 3 || view.height <= 0) return false;
  // The page in the middle by shape: a cover or an advertisement may be of another.
  const shapes = sizes.map(shape).sort((a, b) => a - b);
  const usual = shapes[shapes.length >> 1] ?? UPRIGHT;
  return usual <= 1 && view.width / view.height >= usual * 2 * 0.97;
}

/** How large pages side by side are, at one height, to fit the view. */
export function fitted(pages: readonly (Size | undefined)[], view: Size, fit: Fit): Size {
  const across = pages.reduce((sum, p) => sum + shape(p), 0) || UPRIGHT;
  const byWidth = view.width / across;
  const height = fit === "width" ? byWidth : fit === "height" ? view.height : Math.min(view.height, byWidth);
  return { width: height * across, height };
}

/** Where a page is looked at: how much closer than it fits, and how far its middle is from the view's. */
export interface Look {
  zoom: number;
  x: number;
  y: number;
}

export const WHOLE: Look = { zoom: 1, x: 0, y: 0 };
export const CLOSEST = 6;

const clamp = (v: number, low: number, high: number) => Math.min(high, Math.max(low, v));

/** `look`, kept to where there is something to see: no edge comes in past the view's, and what fits is in the middle. */
export function held(look: Look, content: Size, view: Size): Look {
  const zoom = clamp(look.zoom, 1, CLOSEST);
  const x = Math.max(0, (content.width * zoom - view.width) / 2);
  const y = Math.max(0, (content.height * zoom - view.height) / 2);
  return { zoom, x: clamp(look.x, -x, x) || 0, y: clamp(look.y, -y, y) || 0 };
}

/** Closer or further, about a point given from the view's middle, which stays where it is. */
export function zoomed(look: Look, to: number, at: { x: number; y: number }, content: Size, view: Size): Look {
  const zoom = clamp(to, 1, CLOSEST);
  const by = zoom / look.zoom;
  return held({ zoom, x: at.x - (at.x - look.x) * by, y: at.y - (at.y - look.y) * by }, content, view);
}

/** Where a page larger than the view is begun: at its top, on the side it is read from; from its end, going back. */
export function begun(content: Size, view: Size, rightToLeft: boolean, fromEnd: boolean): Look {
  const far = 1e9;
  const x = rightToLeft !== fromEnd ? -far : far;
  return held({ zoom: 1, x, y: fromEnd ? -far : far }, content, view);
}

/** How much of the view a step moves on by: a line or two stay, to go on from. */
const STEP = 0.86;
/** An edge left over that is not worth a step of its own. */
const SCRAP = 24;

/**
 * The next place to look on a page larger than the view, down it and then across to its other half, or `null` when it
 * has all been seen.
 */
export function stepped(look: Look, content: Size, view: Size, rightToLeft: boolean, on: boolean): Look | null {
  const dir = on ? -1 : 1;
  const down = held({ ...look, y: look.y + dir * view.height * STEP }, content, view);
  if (Math.abs(down.y - look.y) > SCRAP) return down;
  const side = (rightToLeft ? -1 : 1) * dir;
  const across = held({ ...look, x: look.x + side * view.width * STEP }, content, view);
  if (Math.abs(across.x - look.x) <= SCRAP) return null;
  return held({ ...across, y: on ? 1e9 : -1e9 }, content, view);
}
